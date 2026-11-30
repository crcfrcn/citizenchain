//! 提供限流、安全响应头、静态缓存及环境输入的HTTP辅助。 / Provide HTTP assistance for flow limitation, security response header, static cache and environment input.

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{header::HeaderName, HeaderMap, HeaderValue, Method, StatusCode},
    middleware,
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use std::{
    net::{IpAddr, SocketAddr},
    sync::OnceLock,
};
use tower_http::cors::{Any, CorsLayer};

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};

use crate::*;

type Blake2b256 = Blake2b<U32>;

static TRUSTED_PROXY_IPS: OnceLock<Vec<IpAddr>> = OnceLock::new();
const RATE_LIMIT_WINDOW_MS: i64 = 60_000;

/// 进程内滑动窗口限流器。 / Slide the window flow limiter in the process.
///
/// 去中心化后 OnChina 是每节点本地服务,限流落本地内存即可,无需外部 Redis。 / After decentralization, OnChina is a local service for each node, which is limited to the local memory, and no external Redis is required.
/// 按 actor 哈希分桶,窗口内记录命中时间戳,超过 `limit_per_min` 即拒绝。 / Divide the bucket according to the actor hash, and record the hit timestamp in the window. If it exceeds `limit_per_min`, it will be rejected.
#[derive(Default)]
pub(crate) struct LocalRateLimiter {
    buckets: dashmap::DashMap<String, std::collections::VecDeque<i64>>,
}

impl LocalRateLimiter {
    /// 新建空限流器。 / Build a new empty current limiter.
    pub fn new() -> Self {
        Self::default()
    }

    /// 尝试为某 actor 占用一个时间片;窗口内已达上限时返回 false。 / Try to take a time slice for an actor; return false when the upper limit is reached in the window.
    pub(crate) fn try_acquire(&self, actor_hash: &str, limit_per_min: usize, now_ms: i64) -> bool {
        if limit_per_min == 0 {
            return false;
        }
        let cutoff = now_ms - RATE_LIMIT_WINDOW_MS;
        let mut slots = self.buckets.entry(actor_hash.to_string()).or_default();
        // 清掉滑出窗口的旧时间戳。 / Clear the old timestamp that slipped out of the window.
        while let Some(&front) = slots.front() {
            if front <= cutoff {
                slots.pop_front();
            } else {
                break;
            }
        }
        if slots.len() >= limit_per_min {
            return false;
        }
        slots.push_back(now_ms);
        true
    }
}

pub(crate) async fn global_rate_limit_middleware(
    State(state): State<AppState>,
    request: Request,
    next: middleware::Next,
) -> Response {
    let now = Utc::now();
    let limit_per_min = std::env::var("ONCHINA_RATE_LIMIT_PER_MIN")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(120);
    let actor = actor_ip_from_request(&request)
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    let now_ms = now.timestamp_millis();
    let actor_hash = hex::encode(Blake2b256::digest(actor.as_bytes()));
    if !state
        .rate_limiter
        .try_acquire(actor_hash.as_str(), limit_per_min, now_ms)
    {
        return api_error(StatusCode::TOO_MANY_REQUESTS, 1029, "rate limit exceeded");
    }

    next.run(request).await
}

/// 带内容哈希的前端产物目录前缀。必须带尾斜杠:写成 `/assets` 会让 `/assetsfoo` / Front-end artifacts directory prefix with content hash. Must have a tail slash: writing as `/assets` will make `/assetsfoo`
/// 之类路径误命中永久缓存档。 / And the path is hit by mistake and the archive is permanently delayed.
const HASHED_ASSET_PREFIX: &str = "/assets/";

/// 内容哈希产物:内容变则文件名变,永久缓存零风险。 / Content hash artifacts: If the content changes, the file name will change, and the permanent cache will be zero risk.
const CACHE_IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// 非哈希资源:允许缓存但每次必须校验。配 `ServeDir` 已发的 `Last-Modified` / Non-hash resources: cache is allowed but must be checked every time. With `ServeDir` sent `Last-Modified`
/// 走条件请求,未变即 304、响应体 0 字节;不用 `no-store` 白传全量。 / Take the conditional request, if it is not changed, it is 304, and the response body is 0 bytes; there is no need to pass the full amount without `no-store`.
const CACHE_REVALIDATE: &str = "no-cache";

/// 静态资源缓存策略单源。 / Static resource cache policy single source.
///
/// `index.html` 是内容哈希的唯一索引,一旦被缓存整套 vite 哈希失效机制就废掉: / `index.html` is the only index of the content hash. Once it is cached, the whole set of vite hash failure mechanism will be abolished:
/// 客户端永远拿不到新的 `assets/index-<hash>.js` 引用。`ServeDir` 本身不发 / The client will never get a new `assets/index-<hash>.js` reference. `ServeDir` itself does not send
/// `Cache-Control`,浏览器按 RFC 9111 走启发式缓存(新鲜期 ≈ `(Date − Last-Modified) × 10%`), / `Cache-Control`, the browser goes to the heuristic cache according to RFC 9111 (fresh period ≈ `(Date − Last-Modified) × 10%`),
/// 因此必须显式声明。 / Therefore, it must be declared explicitly.
///
/// 兜底档是 `no-cache` 而非永久缓存,这是刻意的 fail-safe:将来 dist 里出现 / The fallback cache tier is no-cache rather than permanent caching; this deliberately fails safe for future additions to dist,
/// `favicon.ico`、`robots.txt` 等**不带内容哈希**的资源时默认保守,只有明确带哈希的 / `favicon.ico`, `robots.txt` and other **resources without content hash** are conservative by default, only those with explicit hashes
/// 路径才升级。反向配置(默认永久 + 白名单校验)漏一个就永久钉死客户端,代价不对称。 / The path is only upgraded. Reverse configuration (default permanent + whitelist verification) If one is missed, the client will be permanently nailed, and the cost will be asymmetrical.
pub(crate) fn static_cache_control(path: &str) -> &'static str {
    if path.starts_with(HASHED_ASSET_PREFIX) {
        CACHE_IMMUTABLE
    } else {
        CACHE_REVALIDATE
    }
}

/// 给静态资源响应打 `Cache-Control`。只包前端静态服务,不碰 API 路由 / Put `Cache-Control` on the static resource response. Only package front-end static services, do not touch API routing
/// (静态与 API 的缓存策略分开管)。 / (The static is separated from the cache policy of the API).
pub(crate) async fn static_cache_headers(request: Request, next: middleware::Next) -> Response {
    let policy = static_cache_control(request.uri().path());
    let mut response = next.run(request).await;
    // insert 而非 append:避免出现两个 Cache-Control。 / Insert instead of append: avoid two Cache-Controls.
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static(policy),
    );
    response
}

pub(crate) fn required_env(key: &str) -> String {
    match std::env::var(key) {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => panic!("{key} is required and must be non-empty"),
    }
}

pub(crate) fn optional_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub(crate) fn build_cors_layer() -> CorsLayer {
    let env_mode = optional_env("ONCHINA_ENV")
        .or_else(|| optional_env("ENV"))
        .unwrap_or_else(|| "dev".to_string())
        .to_ascii_lowercase();
    let is_prod = env_mode == "prod" || env_mode == "production";
    let allow_any_in_prod = env_flag_enabled("ONCHINA_ALLOW_CORS_ANY_IN_PROD");
    let allow_all = std::env::var("ONCHINA_CORS_ALLOWED_ORIGINS")
        .ok()
        .map(|v| v.trim().to_string())
        .is_some_and(|v| v == "*");
    if allow_all {
        if is_prod && !allow_any_in_prod {
            panic!("ONCHINA_CORS_ALLOWED_ORIGINS='*' is forbidden in production");
        }
        return CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(cors_methods())
            .allow_headers(cors_headers());
    }

    let configured = std::env::var("ONCHINA_CORS_ALLOWED_ORIGINS")
        .ok()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .filter(|v| *v != "*")
                .filter_map(|v| HeaderValue::from_str(v).ok())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let origins = if configured.is_empty() {
        vec![
            HeaderValue::from_str(crate::platform_url().trim_end_matches('/'))
                .expect("平台 HTTPS Origin 必须合法"),
            HeaderValue::from_static("https://127.0.0.1:5179"),
            HeaderValue::from_static("https://localhost:5179"),
            HeaderValue::from_static("https://127.0.0.1:5173"),
            HeaderValue::from_static("https://localhost:5173"),
        ]
    } else {
        configured
    };
    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods(cors_methods())
        .allow_headers(cors_headers())
}

// 两种 origin 策略共享真实业务方法/请求头；不扩大生产 origin 白名单。 / Two origin strategies share real business methods/request headers; do not expand the production origin whitelist.
fn cors_methods() -> Vec<Method> {
    vec![
        Method::GET,
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::OPTIONS,
    ]
}
fn cors_headers() -> Vec<HeaderName> {
    [
        "authorization",
        "content-type",
        "x-request-id",
        "x-chain-token",
        "x-chain-request-id",
        "x-chain-nonce",
        "x-chain-timestamp",
        "x-chain-signature",
        "x-cid-security-grant",
        "x-passkey-assertion",
    ]
    .into_iter()
    .map(HeaderName::from_static)
    .collect()
}

pub(crate) async fn health(State(state): State<AppState>) -> impl IntoResponse {
    let db_ok = state
        .db
        .with_client(|conn| {
            conn.query_one("SELECT 1", &[])
                .map(|_| ())
                .map_err(|e| format!("health query failed: {e}"))
        })
        .is_ok();
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: HealthData {
            service: "onchina",
            status: if db_ok { "UP" } else { "DEGRADED" },
            checked_at: Utc::now().timestamp(),
            modules: state.modules.assets(),
            module_id: state.modules.local_description().map(|m| m.id.clone()),
            module_version: state.modules.local_description().map(|m| m.version.clone()),
        },
    })
}

// chain pull 端点(multisig_info / joint_vote / vote_eligibility)的安全模型是 / The security model of chain pull endpoint (multisig_info / joint_vote / vote_eligibility) is
// "返回签名凭证只对请求者 account_id 有效",不需要请求侧 HMAC。 / "Return the signature credentials are only valid for the requester account_id", no request-side HMAC is required.

pub(crate) fn env_flag_enabled(key: &str) -> bool {
    std::env::var(key)
        .ok()
        .map(|v| {
            let value = v.trim();
            value.eq_ignore_ascii_case("1")
                || value.eq_ignore_ascii_case("true")
                || value.eq_ignore_ascii_case("yes")
                || value.eq_ignore_ascii_case("on")
        })
        .unwrap_or(false)
}

pub(crate) fn parse_csv_env_set(key: &str) -> Vec<String> {
    std::env::var(key)
        .ok()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(|v| v.to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

fn trusted_proxy_ips() -> &'static [IpAddr] {
    TRUSTED_PROXY_IPS
        .get_or_init(|| {
            parse_csv_env_set("CID_TRUST_PROXY_IPS")
                .into_iter()
                .filter_map(|raw| raw.parse::<IpAddr>().ok())
                .collect::<Vec<_>>()
        })
        .as_slice()
}

fn peer_ip_from_request(request: &Request) -> Option<IpAddr> {
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip())
}

fn actor_ip_from_request(request: &Request) -> Option<String> {
    let trusted_ips = trusted_proxy_ips();
    let peer_ip = peer_ip_from_request(request);
    if let Some(peer) = peer_ip {
        if trusted_ips.contains(&peer) {
            return actor_ip_from_headers(request.headers()).or_else(|| Some(peer.to_string()));
        }
        return Some(peer.to_string());
    }
    actor_ip_from_headers(request.headers())
}

pub(crate) fn chain_header_value(headers: &HeaderMap, key: &str) -> Option<String> {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub fn actor_ip_from_headers(headers: &HeaderMap) -> Option<String> {
    let forwarded = chain_header_value(headers, "x-forwarded-for");
    if let Some(ff) = forwarded {
        return ff
            .split(',')
            .map(|v| v.trim())
            .find(|candidate| candidate.parse::<IpAddr>().is_ok())
            .map(|v| v.to_string());
    }
    chain_header_value(headers, "x-real-ip").filter(|candidate| candidate.parse::<IpAddr>().is_ok())
}

pub fn request_id_from_headers(headers: &HeaderMap) -> Option<String> {
    chain_header_value(headers, "x-chain-request-id")
        .or_else(|| chain_header_value(headers, "x-request-id"))
}

#[cfg(test)]
#[path = "../tests/security_http.rs"]
mod tests;
