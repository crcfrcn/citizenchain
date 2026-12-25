//! 工作台 HTTPS、访问防护、后台任务与账户编码。

use crate::*;
use onpsql::database_url_targets_local_host_only;
use crate::indexer::{init_chain_genesis_hash_blocking, log_gov_projection_report, run_gov_chain_projection_command};

#[cfg(test)]
include!("../tests/security.rs");

pub(crate) mod module_diagnostics {
    use axum::{http::{header::ORIGIN, HeaderMap, StatusCode}, Json};
    use serde::{Deserialize, Serialize};
    use std::{
        io::{Seek, SeekFrom, Write},
        path::Path,
        sync::Mutex,
    };

    const LOG_NAME: &str = "onstate-module-diagnostics.log";
    const MAX_LOG_BYTES: u64 = 256 * 1024;
    static LOG_LOCK: Mutex<()> = Mutex::new(());

    #[derive(Deserialize, Serialize)]
    #[serde(rename_all = "snake_case")]
    enum FailureReason {
        HealthNetwork,
        HealthTimeout,
        HealthHttp,
        ManifestInvalid,
        ModuleMissing,
        DeclarationInvalid,
        DuplicateDeclaration,
        AssetAddress,
        StylesheetError,
        ScriptError,
        StylesheetTimeout,
        ScriptTimeout,
        AssetsTimeout,
        MetadataMissing,
        MetadataMismatch,
        ExportsMissing,
    }

    #[derive(Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct ModuleDiagnostic {
        reason: FailureReason,
        module_id: Option<String>,
        attempt: u8,
        elapsed_ms: u32,
        observed_at: u64,
        status: Option<u16>,
        trace_id: Option<uuid::Uuid>,
    }

    impl ModuleDiagnostic {
        fn valid(&self) -> bool {
            (1..=2).contains(&self.attempt)
                && self.elapsed_ms <= 60_000
                && self.status.is_none_or(|code| (100..=599).contains(&code))
                && self.module_id.as_deref().is_none_or(|id| {
                    id.len() <= 64
                        && id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                })
        }
    }

    fn append_at(base: &Path, event: &ModuleDiagnostic) -> Result<(), String> {
        let _guard = LOG_LOCK.lock().map_err(|_| "module diagnostic log lock poisoned")?;
        let directory = private::Directory::open(base, false)?;
        if let Some(file) = directory.open_file(LOG_NAME)? {
            let size = file.metadata().map_err(|e| e.to_string())?.len();
            drop(file);
            if size >= MAX_LOG_BYTES {
                std::fs::rename(base.join(LOG_NAME), base.join(format!("{LOG_NAME}.1")))
                    .or_else(|error| {
                        // Windows rename cannot replace an existing destination.
                        if cfg!(windows) && error.kind() == std::io::ErrorKind::AlreadyExists {
                            std::fs::remove_file(base.join(format!("{LOG_NAME}.1")))?;
                            std::fs::rename(base.join(LOG_NAME), base.join(format!("{LOG_NAME}.1")))
                        } else {
                            Err(error)
                        }
                    }).map_err(|e| e.to_string())?;
            }
        }
        let mut file = directory.create_file(LOG_NAME, false)?;
        file.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
        let entry = serde_json::json!({ "receivedAt": chrono::Utc::now(), "moduleLoad": event });
        writeln!(file, "{entry}").map_err(|e| e.to_string())
    }

    pub(crate) async fn record(
        headers: HeaderMap,
        Json(event): Json<ModuleDiagnostic>,
    ) -> axum::response::Response {
        use axum::response::IntoResponse;
        if headers.get(ORIGIN).and_then(|value| value.to_str().ok())
            != Some(crate::platform_url().trim_end_matches('/'))
        {
            return crate::api_error(StatusCode::FORBIDDEN, 1003, "模块诊断仅接受平台同源请求");
        }
        if !event.valid() {
            return crate::api_error(StatusCode::BAD_REQUEST, 1001, "模块诊断字段无效");
        }
        let result = tokio::task::spawn_blocking(move || {
            let base = private::national_data_dir(genesis::core_const::CHAIN_ID)?;
            append_at(&base, &event)
        }).await.map_err(|e| e.to_string()).and_then(|result| result);
        match result {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(error) => {
                tracing::warn!(%error, "write module diagnostic log failed");
                crate::api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "模块诊断日志写入失败")
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn module_diagnostics_are_structured_and_reject_fields_outside_the_contract() {
            let path = std::env::temp_dir().join(format!("onstate-module-log-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&path).unwrap();
            let path = std::fs::canonicalize(path).unwrap();
            let result = (|| {
                let event: ModuleDiagnostic = serde_json::from_value(serde_json::json!({
                    "moduleId":"registry","reason":"script_timeout","attempt":1,
                    "elapsedMs":15000,"observedAt":1700000000000_u64
                })).unwrap();
                assert!(event.valid());
                append_at(&path, &event).unwrap();
                append_at(&path, &event).unwrap();
                let log = std::fs::read_to_string(path.join(LOG_NAME)).unwrap();
                let entries: Vec<serde_json::Value> = log.lines()
                    .map(|line| serde_json::from_str(line).unwrap()).collect();
                assert_eq!(entries.len(), 2);
                assert_eq!(entries[0]["moduleLoad"]["reason"], "script_timeout");
                assert_eq!(entries[0]["moduleLoad"]["moduleId"], "registry");
                let mut invalid = serde_json::to_value(&event).unwrap();
                invalid["moduleId"] = "../registry".into();
                assert!(!serde_json::from_value::<ModuleDiagnostic>(invalid).unwrap().valid());
                let mut extra = serde_json::to_value(&event).unwrap();
                extra["body"] = "arbitrary text".into();
                assert!(serde_json::from_value::<ModuleDiagnostic>(extra).is_err());
            })();
            std::fs::remove_dir_all(path).unwrap();
            result
        }
    }
}

pub mod crypto {
    //! 组织业务无关的账户公钥和低层密码学辅助接口。 / Organization business-related account public key and low-level cryptographic auxiliary interface.

    pub mod pubkey {
        //! 校验规范账户文本并转换CC58展示地址。 / Check the specification account text and convert the CC58 display address.

        pub fn normalize_account_id(input: &str) -> Option<String> {
            let trimmed = input.trim();
            if trimmed.len() != 66 || !trimmed.starts_with("0x") {
                return None;
            }
            let hex = &trimmed[2..];
            if !hex
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                return None;
            }
            Some(trimmed.to_string())
        }

        pub fn same_account_id(left: &str, right: &str) -> bool {
            matches!(
                (normalize_account_id(left), normalize_account_id(right)),
                (Some(left), Some(right)) if left == right
            )
        }

        /// 规范账户 ID 转 CC58 展示地址(prefix=2027)。 / Standardize the account ID to CC58 display address (prefix=2027).
        #[cfg(test)]
        pub(crate) fn account_id_to_cc58(account_id: &str) -> Option<String> {
            let account_id = normalize_account_id(account_id)?;
            let pubkey_bytes = hex::decode(&account_id[2..]).ok()?;
            if pubkey_bytes.len() != 32 {
                return None;
            }
            use blake2::{digest::VariableOutput, Blake2bVar};
            let prefix: u16 = 2027;
            let first = ((prefix & 0b0000_0000_1111_1100) as u8) >> 2 | 0b01000000;
            let second = (prefix >> 8) as u8 | ((prefix & 0b0000_0000_0000_0011) as u8) << 6;
            let mut payload = vec![first, second];
            payload.extend_from_slice(&pubkey_bytes);
            let mut hasher = Blake2bVar::new(64).ok()?;
            use blake2::digest::Update;
            hasher.update(&[0x53, 0x53, 0x35, 0x38, 0x50, 0x52, 0x45]);
            hasher.update(&payload);
            let mut hash = vec![0u8; 64];
            hasher.finalize_variable(&mut hash).ok()?;
            payload.extend_from_slice(&hash[..2]);
            Some(bs58::encode(payload).into_string())
        }

        #[cfg(test)]
        #[allow(clippy::expect_used, clippy::unwrap_used)]
        mod tests {
            security_tests!(crypto_pubkey);
        }
    }
}

pub(crate) mod security_http {
    //! 提供限流、安全响应头、静态缓存及环境输入的HTTP辅助。 / Provide HTTP assistance for flow limitation, security response header, static cache and environment input.

    use axum::{
        extract::{ConnectInfo, Request, State},
        http::{header::HeaderName, HeaderMap, HeaderValue, Method, StatusCode},
        middleware,
        response::Response,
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
    /// 去中心化后 OnState 是每节点本地服务,限流落本地内存即可,无需外部 Redis。 / After decentralization, OnState is a local service for each node, which is limited to the local memory, and no external Redis is required.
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
        let limit_per_min = std::env::var("ONSTATE_RATE_LIMIT_PER_MIN")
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
        let env_mode = optional_env("ONSTATE_ENV")
            .or_else(|| optional_env("ENV"))
            .unwrap_or_else(|| "dev".to_string())
            .to_ascii_lowercase();
        let is_prod = env_mode == "prod" || env_mode == "production";
        let allow_any_in_prod = env_flag_enabled("ONSTATE_ALLOW_CORS_ANY_IN_PROD");
        let allow_all = std::env::var("ONSTATE_CORS_ALLOWED_ORIGINS")
            .ok()
            .map(|v| v.trim().to_string())
            .is_some_and(|v| v == "*");
        if allow_all {
            if is_prod && !allow_any_in_prod {
                panic!("ONSTATE_CORS_ALLOWED_ORIGINS='*' is forbidden in production");
            }
            return CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(cors_methods())
                .allow_headers(cors_headers());
        }

        let configured = std::env::var("ONSTATE_CORS_ALLOWED_ORIGINS")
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
    mod tests {
        security_tests!(security_http);
    }
}

pub(crate) mod lan {
    //! 只为宿主选择物理局域网监听地址。同机业务模块继续监听回环地址。 / Only select the physical LAN listening address for the host. The same-machine business module continues to listen to the loop address.
    use std::net::{Ipv4Addr, SocketAddr};

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Medium {
        Ethernet,
        Wifi,
    }

    struct Candidate {
        medium: Medium,
        priority: (usize, u32),
        ip: Ipv4Addr,
    }

    fn select(candidates: impl IntoIterator<Item = Candidate>) -> Option<Ipv4Addr> {
        candidates
            .into_iter()
            .filter(|candidate| candidate.ip.is_private())
            .min_by_key(|candidate| (candidate.medium, candidate.priority, candidate.ip))
            .map(|candidate| candidate.ip)
    }

    pub fn listen_address(port: u16) -> Result<SocketAddr, String> {
        select(candidates()?)
            .map(|ip| SocketAddr::from((ip, port)))
            .ok_or_else(|| "未检测到可用的有线或 Wi-Fi 局域网地址".to_string())
    }

    #[cfg(target_os = "macos")]
    fn candidates() -> Result<Vec<Candidate>, String> {
        use system_configuration::{
            core_foundation::{
                array::CFArray,
                base::{CFType, TCFType},
                boolean::CFBoolean,
                dictionary::CFDictionary,
                string::CFString,
                ConcreteCFType,
            },
            dynamic_store::{SCDynamicStore, SCDynamicStoreBuilder},
            network_configuration::{get_interfaces, SCNetworkInterfaceType},
        };

        fn property<T: ConcreteCFType>(store: &SCDynamicStore, path: &str, key: &str) -> Option<T> {
            let value = store.get(path)?.downcast_into::<CFDictionary>()?;
            // SAFETY: SystemConfiguration 状态字典的键为 CFString，值为 Core Foundation 对象。 / SAFETY: The key of the SystemConfiguration status dictionary is CFString, and the value is the Core Foundation object.
            #[allow(unsafe_code)]
            let dictionary = unsafe {
                CFDictionary::<CFString, CFType>::wrap_under_get_rule(value.as_concrete_TypeRef())
            };
            dictionary.find(CFString::new(key))?.downcast::<T>()
        }

        fn strings(store: &SCDynamicStore, path: &str, key: &str) -> Vec<String> {
            let Some(array) = property::<CFArray>(store, path, key) else {
                return Vec::new();
            };
            // SAFETY: 状态属性列表的数组元素为 Core Foundation 对象；逐个检查字符串类型。 / SAFETY: The array element of the state attribute list is the Core Foundation object; check the string type one by one.
            #[allow(unsafe_code)]
            let values = unsafe { CFArray::<CFType>::wrap_under_get_rule(array.as_concrete_TypeRef()) };
            values
                .iter()
                .filter_map(|value| value.downcast::<CFString>().map(|value| value.to_string()))
                .collect()
        }

        let store = SCDynamicStoreBuilder::new("OnState LAN")
            .build()
            .ok_or_else(|| "无法读取 macOS 网络配置".to_string())?;
        let service_order = strings(&store, "Setup:/Network/Global/IPv4", "ServiceOrder")
            .iter()
            .map(|id| {
                property::<CFString>(
                    &store,
                    &format!("Setup:/Network/Service/{id}/Interface"),
                    "DeviceName",
                )
                .map(|name| name.to_string())
            })
            .collect::<Vec<_>>();

        let mut result = Vec::new();
        for interface in get_interfaces().iter() {
            let medium = match interface.interface_type() {
                Some(SCNetworkInterfaceType::Ethernet) => Medium::Ethernet,
                Some(SCNetworkInterfaceType::IEEE80211) => Medium::Wifi,
                _ => continue,
            };
            let Some(name) = interface.bsd_name().map(|name| name.to_string()) else {
                continue;
            };
            let state = format!("State:/Network/Interface/{name}");
            if !property::<CFBoolean>(&store, &format!("{state}/Link"), "Active")
                .is_some_and(bool::from)
            {
                continue;
            }
            let priority = service_order
                .iter()
                .position(|device| device.as_deref() == Some(name.as_str()))
                .unwrap_or(usize::MAX);
            let addresses = strings(&store, &format!("{state}/IPv4"), "Addresses");
            result.extend(
                addresses
                    .iter()
                    .filter_map(|address| address.parse().ok())
                    .map(|ip| Candidate {
                        medium,
                        priority: (priority, 0),
                        ip,
                    }),
            );
        }
        Ok(result)
    }

    #[cfg(any(target_os = "linux", windows))]
    fn active_ipv4s() -> Result<Vec<(if_addrs::Interface, Ipv4Addr)>, String> {
        use std::net::IpAddr;

        let interfaces =
            if_addrs::get_if_addrs().map_err(|error| format!("无法读取本机网络接口：{error}"))?;
        Ok(interfaces
            .into_iter()
            .filter_map(|interface| {
                let IpAddr::V4(ip) = interface.ip() else {
                    return None;
                };
                (interface.is_oper_up() && !interface.is_p2p() && ip.is_private())
                    .then_some((interface, ip))
            })
            .collect())
    }

    #[cfg(target_os = "linux")]
    fn candidates() -> Result<Vec<Candidate>, String> {
        use std::{collections::HashMap, fs, path::Path};

        // 同类网卡以系统 IPv4 默认路由的 metric 排序，无默认路由时以接口索引排序。 / Similar network cards are sorted by the metric of the system IPv4 default route, and sorted by interface index when there is no default route.
        let mut metrics = HashMap::new();
        let routes = fs::read_to_string("/proc/net/route").unwrap_or_default();
        for line in routes.lines().skip(1) {
            let fields: Vec<_> = line.split_whitespace().collect();
            if let [name, "00000000", _, flags, _, _, metric, "00000000", ..] = fields.as_slice() {
                if u32::from_str_radix(flags, 16).is_ok_and(|value| value & 1 != 0) {
                    if let Ok(metric) = metric.parse::<usize>() {
                        metrics
                            .entry(*name)
                            .and_modify(|old: &mut usize| *old = (*old).min(metric))
                            .or_insert(metric);
                    }
                }
            }
        }
        Ok(active_ipv4s()?
            .into_iter()
            .filter_map(|(interface, ip)| {
                let device = Path::new("/sys/class/net").join(&interface.name);
                // 排除 veth、网桥、VPN 等虚拟设备，且要求物理链路已连接。 / Exclude veth, bridge, VPN and other virtual devices, and require that the physical link is connected.
                if !device.join("device").exists()
                    || !fs::read_to_string(device.join("type")).is_ok_and(|value| value.trim() == "1")
                    || !fs::read_to_string(device.join("carrier"))
                        .is_ok_and(|value| value.trim() == "1")
                {
                    return None;
                }
                let medium = if device.join("wireless").exists() || device.join("phy80211").exists() {
                    Medium::Wifi
                } else {
                    Medium::Ethernet
                };
                let priority = (
                    metrics
                        .get(interface.name.as_str())
                        .copied()
                        .unwrap_or(usize::MAX),
                    interface.index.unwrap_or(u32::MAX),
                );
                Some(Candidate {
                    medium,
                    priority,
                    ip,
                })
            })
            .collect())
    }

    #[cfg(windows)]
    fn candidates() -> Result<Vec<Candidate>, String> {
        use windows_sys::Win32::{
            NetworkManagement::{
                IpHelper::{
                    GetIfEntry2, GetIpInterfaceEntry, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
                    MIB_IF_ROW2, MIB_IPINTERFACE_ROW,
                },
                Ndis::MediaConnectStateConnected,
            },
            Networking::WinSock::AF_INET,
        };

        Ok(active_ipv4s()?
            .into_iter()
            .filter_map(|(interface, ip)| {
                let index = interface.index?;
                let mut row = MIB_IF_ROW2 {
                    InterfaceIndex: index,
                    ..Default::default()
                };
                // SAFETY: 接口索引由系统枚举提供，row 为正确类型的可写缓冲区。 / SAFETY: The interface index is provided by the system enumeration, and row is the correct type of writable buffer.
                #[allow(unsafe_code)]
                let result = unsafe { GetIfEntry2(&mut row) };
                // MIB_IF_ROW2 的第 0 位是 HardwareInterface，用于排除虚拟以太网。 / The 0th bit of MIB_IF_ROW2 is HardwareInterface, which is used to exclude virtual Ethernet.
                if result != 0
                    || row.InterfaceAndOperStatusFlags._bitfield & 1 == 0
                    || row.MediaConnectState != MediaConnectStateConnected
                {
                    return None;
                }
                let medium = match row.Type {
                    IF_TYPE_ETHERNET_CSMACD => Medium::Ethernet,
                    IF_TYPE_IEEE80211 => Medium::Wifi,
                    _ => return None,
                };
                let mut config = MIB_IPINTERFACE_ROW {
                    Family: AF_INET,
                    InterfaceIndex: index,
                    ..Default::default()
                };
                // SAFETY: 用 AF_INET 和同一接口索引查询；config 为正确类型的可写缓冲区。 / SAFETY: Use AF_INET and the same interface to index the query; config is the correct type of writable buffer.
                #[allow(unsafe_code)]
                let result = unsafe { GetIpInterfaceEntry(&mut config) };
                let metric = if result == 0 {
                    config.Metric as usize
                } else {
                    usize::MAX
                };
                Some(Candidate {
                    medium,
                    priority: (metric, index),
                    ip,
                })
            })
            .collect())
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    fn candidates() -> Result<Vec<Candidate>, String> {
        Err("当前系统不支持自动识别链上中国的局域网地址".into())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn candidate(medium: Medium, rank: usize, ip: [u8; 4]) -> Candidate {
            Candidate {
                medium,
                priority: (rank, 0),
                ip: ip.into(),
            }
        }

        #[test]
        fn wired_priority_precedes_wifi_and_uses_system_order() {
            assert_eq!(
                select([
                    candidate(Medium::Wifi, 0, [172, 16, 0, 3]),
                    candidate(Medium::Ethernet, 4, [192, 168, 0, 4]),
                    candidate(Medium::Ethernet, 2, [10, 0, 0, 2]),
                ]),
                Some(Ipv4Addr::new(10, 0, 0, 2))
            );
        }

        #[test]
        fn only_usable_lan_addresses_are_selected() {
            assert_eq!(
                select([
                    candidate(Medium::Ethernet, 0, [169, 254, 0, 2]),
                    candidate(Medium::Wifi, 1, [172, 16, 0, 3]),
                ]),
                Some(Ipv4Addr::new(172, 16, 0, 3))
            );
            assert_eq!(
                select([
                    candidate(Medium::Ethernet, 0, [8, 8, 8, 8]),
                    candidate(Medium::Wifi, 0, [127, 0, 0, 1]),
                ]),
                None
            );
            // 接口发现已排除 VPN；只有 VPN 或断网时不会产生候选。 / The interface has found that VPN has been excluded; only VPN will not generate candidates when the network is disconnected.
            assert_eq!(select([]), None);
        }
    }
}

pub(crate) mod tls {
    //! 固定局域网入口的公信 HTTPS：标准 ACME、DNS-01、私密文件和证书热加载。 / Public trust HTTPS of fixed LAN entrance: standard ACME, DNS-01, private files and certificate hot loading.
    //! 宿主和模块读取同一份公信证书与服务私钥，只有宿主申请和续期。 / The host and the module read the same public trust certificate and service private key, and only the host applies and renews.

    use axum_server::tls_rustls::RustlsConfig;
    use bytes::Bytes;
    use http_body_util::BodyExt;
    use instant_acme::{
        Account, AuthorizationStatus, ChallengeType, Identifier, NewAccount, NewOrder, OrderStatus,
        RetryPolicy,
    };
    use rcgen::{CertificateParams, KeyPair};
    use rustls::{
        client::danger::ServerCertVerifier,
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer, ServerName, UnixTime},
        RootCertStore, ServerConfig,
    };
    use serde::{Deserialize, Serialize};
    use std::{
        fs,
        io::{ErrorKind, Read, Write},
        path::{Path, PathBuf},
        sync::Arc,
        time::Duration,
    };
    use tokio::sync::watch;
    use zeroize::{Zeroize, Zeroizing};

    const AUTHORIZATION: &str = "dns-authorization";
    const ACCOUNT: &str = "acme-account";
    const SERVER_KEY: &str = "server-key";
    const PENDING_DNS: &str = "pending-dns";
    const PRIVATE_DIR: &str = "private";
    const SERVER_CERT: &str = "onstate-server.crt";
    const ACME_DIRECTORY: &str = "https://acme-v02.api.letsencrypt.org/directory";
    const CLOUDFLARE_API: &str = "https://api.cloudflare.com/client/v4";
    const DNS_QUERY: &str = "https://cloudflare-dns.com/dns-query";
    const CERTIFICATE_LIMIT: u64 = 64 * 1024;
    const PRIVATE_ENTRY_LIMIT: u64 = 64 * 1024;
    const RESPONSE_LIMIT: usize = 1024 * 1024;
    const RENEW_INTERVAL: Duration = Duration::from_secs(6 * 3600);

    // 将凭据存储与证书签发分开，测试仅使用临时目录和合成凭据。 / Separate the credentials storage from the certificate issuance, and only use temporary directories and synthetic credentials for testing.
    trait Vault: Send + Sync {
        fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, String>;
        fn set(&self, name: &str, value: &str) -> Result<(), String>;
        fn delete(&self, name: &str) -> Result<(), String>;
    }
    struct FileVault(PathBuf, Option<PathBuf>);

    impl FileVault {
        fn new(tls_dir: &Path) -> Self {
            Self(tls_dir.join(PRIVATE_DIR), None)
        }

        fn entry_path(&self, name: &str) -> Result<PathBuf, String> {
            if !matches!(name, AUTHORIZATION | ACCOUNT | SERVER_KEY | PENDING_DNS) {
                return Err("无效的链上中国凭据条目".into());
            }
            if name == SERVER_KEY {
                if let Some(key) = &self.1 {
                    return Ok(key.clone());
                }
            }
            if let Some(parent) = self.0.parent() {
                if fs::symlink_metadata(parent).is_ok() { private::Directory::open(parent, false)?; }
            }
            match fs::symlink_metadata(&self.0) {
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                _ => return Err("链上中国私密文件目录不可用".into()),
            }
            Ok(self.0.join(name))
        }
    }

    impl Vault for FileVault {
        fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>, String> {
            let path = self.entry_path(name)?;
            match fs::symlink_metadata(&path) {
                Ok(meta)
                    if meta.is_file()
                        && !meta.file_type().is_symlink()
                        && meta.len() <= PRIVATE_ENTRY_LIMIT => {}
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
                _ => return Err("链上中国私密文件无效".into()),
            }
            let directory = private::Directory::open(path.parent().ok_or("私密文件目录无效")?, false)?;
            let leaf = path.file_name().and_then(|value| value.to_str()).ok_or("私密文件名无效")?;
            let file = directory.open_file(leaf)?.ok_or("私密文件不存在")?;
            let mut value = Zeroizing::new(String::new());
            file.take(PRIVATE_ENTRY_LIMIT + 1).read_to_string(&mut value)
                .map_err(|_| "读取链上中国私密文件失败")?;
            if value.len() as u64 > PRIVATE_ENTRY_LIMIT {
                return Err("链上中国私密文件超出长度限制".into());
            }
            Ok(Some(value))
        }
        fn set(&self, name: &str, value: &str) -> Result<(), String> {
            let path = self.entry_path(name)?;
            if value.len() as u64 > PRIVATE_ENTRY_LIMIT {
                return Err("链上中国私密文件超出长度限制".into());
            }
            let directory = private::Directory::open(path.parent().ok_or("私密文件目录无效")?, true)?;
            let leaf = path.file_name().and_then(|value| value.to_str()).ok_or("私密文件名无效")?;
            directory.open_file(leaf)?;
            private::write_secret_bytes_atomic(&path, value.as_bytes())
                .map_err(|_| "保存链上中国私密文件失败".into())
        }
        fn delete(&self, name: &str) -> Result<(), String> {
            let path = self.entry_path(name)?;
            if !self.0.exists() { return Ok(()); }
            let _directory = private::Directory::open(&self.0, false)?;
            // 删除末级链接只移除链接，不跟随其目标。 / Unlink a leaf link without following its target.
            match fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                Err(_) => Err("清理链上中国私密文件失败".into()),
            }
        }
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct DnsAuthorization {
        zone_id: String,
        api_token: String,
    }
    impl Drop for DnsAuthorization {
        fn drop(&mut self) {
            self.api_token.zeroize();
        }
    }
    impl DnsAuthorization {
        fn validate(&self) -> Result<(), String> {
            if !valid_record_id(&self.zone_id)
                || self.api_token.is_empty()
                || self.api_token.len() > 1024
                || !self.api_token.bytes().all(|byte| byte.is_ascii_graphic())
            {
                return Err("Cloudflare 区域 ID 或办证授权格式无效".into());
            }
            Ok(())
        }
    }
    fn valid_record_id(value: &str) -> bool {
        value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
    }

    /// 域名所有者在主机执行一次；输入隐藏，不经参数、环境变量、日志或配置文件交付机密。 / The domain name owner executes it once on the host; the input is hidden, and the confidentiality is delivered without parameters, environment variables, logs or configuration files.
    pub(crate) fn authorize() -> Result<(), String> {
        authorize_in(&tls_dir()?)
    }

    fn authorize_in(directory: &Path) -> Result<(), String> {
        let zone_id =
            rpassword::prompt_password("Cloudflare 区域 ID：").map_err(|_| "读取区域 ID 失败")?;
        let api_token = rpassword::prompt_password("仅限该区域 DNS 编辑的办证授权：")
            .map_err(|_| "读取办证授权失败")?;
        let authorization = DnsAuthorization {
            zone_id: zone_id.trim().into(),
            api_token,
        };
        authorization.validate()?;
        let encoded =
            Zeroizing::new(serde_json::to_string(&authorization).map_err(|_| "编码办证授权失败")?);
        FileVault::new(directory).set(AUTHORIZATION, &encoded)?;
        println!("办证授权已保存至本机私密文件。服务会自动申请及续期证书。");
        Ok(())
    }

    /// 公开证书及独立的 private 子目录与节点数据同根。 / Public certificates and independent private subdirectories are rooted in the same root as the node data.
    pub(crate) fn tls_dir() -> Result<PathBuf, String> {
        if let Some(value) = std::env::var_os("ONSTATE_TLS_DIR").filter(|value| !value.is_empty()) {
            return Ok(PathBuf::from(value));
        }
        Ok(private::national_data_dir(genesis::core_const::CHAIN_ID)?.join("onstate-tls"))
    }
    fn public_roots() -> Arc<RootCertStore> {
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Arc::new(roots)
    }

    struct Material {
        certificate: String,
        config: Arc<ServerConfig>,
        renew_at: i64,
        expires_at: i64,
    }
    #[cfg(test)]
    fn validate_material(
        certificate: String,
        key: &str,
        roots: Arc<RootCertStore>,
        now: i64,
    ) -> Result<Material, String> {
        validate_material_for(crate::PLATFORM_HOST, certificate, key, roots, now)
    }

    fn validate_material_for(
        host: &str,
        certificate: String,
        key: &str,
        roots: Arc<RootCertStore>,
        now: i64,
    ) -> Result<Material, String> {
        let certificates = CertificateDer::pem_slice_iter(certificate.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "HTTPS 证书链格式无效")?;
        let leaf = certificates.first().ok_or("HTTPS 证书链为空")?;
        let name = ServerName::try_from(host).map_err(|_| "HTTPS 域名声明无效")?;
        let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(
            roots,
            Arc::new(rustls::crypto::ring::default_provider()),
        )
        .build()
        .map_err(|_| "创建公信证书验证器失败")?;
        let timestamp = u64::try_from(now).map_err(|_| "系统时间无效")?;
        verifier
            .verify_server_cert(
                leaf,
                &certificates[1..],
                &name,
                &[],
                UnixTime::since_unix_epoch(Duration::from_secs(timestamp)),
            )
            .map_err(|_| "HTTPS 证书未通过公信链、域名或有效期验证")?;
        let (_, parsed) =
            x509_parser::parse_x509_certificate(leaf.as_ref()).map_err(|_| "解析 HTTPS 证书失败")?;
        let start = parsed.validity().not_before.timestamp();
        let end = parsed.validity().not_after.timestamp();
        let renew_at = end - ((end - start) / 3).max(3600);
        Ok(Material {
            certificate,
            config: Arc::new(server_config(certificates, key)?),
            renew_at,
            expires_at: end,
        })
    }

    fn server_config(
        certificates: Vec<CertificateDer<'static>>,
        key: &str,
    ) -> Result<ServerConfig, String> {
        let key =
            PrivateKeyDer::from_pem_slice(key.as_bytes()).map_err(|_| "私密文件中的 HTTPS 私钥无效")?;
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|_| "HTTPS 协议配置失败")?
            .with_no_client_auth()
            .with_single_cert(certificates, key)
            .map_err(|_| "HTTPS 证书与私钥不匹配".into())
    }
    fn now() -> i64 {
        time::OffsetDateTime::now_utc().unix_timestamp()
    }

    fn read_certificate(dir: &Path) -> Result<Option<String>, String> {
        read_certificate_file(&dir.join(SERVER_CERT))
    }

    fn read_certificate_file(path: &Path) -> Result<Option<String>, String> {
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("读取公信 HTTPS 证书失败".into()),
        };
        if !metadata.is_file()
            || metadata.file_type().is_symlink()
            || metadata.len() > CERTIFICATE_LIMIT
        {
            return Err("公信 HTTPS 证书文件无效".into());
        }
        fs::read_to_string(path)
            .map(Some)
            .map_err(|_| "读取公信 HTTPS 证书失败".into())
    }

    fn load_material(
        dir: &Path,
        vault: &dyn Vault,
        roots: Arc<RootCertStore>,
    ) -> Result<Material, String> {
        let certificate = read_certificate(dir)?.ok_or("公信 HTTPS 证书尚未准备")?;
        let key = vault.get(SERVER_KEY)?.ok_or("私密文件中缺少 HTTPS 私钥")?;
        validate_material_for(crate::PLATFORM_HOST, certificate, &key, roots, now())
    }

    pub(crate) fn host_key_configured() -> Result<bool, String> {
        let Some(key) = FileVault::new(&tls_dir()?).get(SERVER_KEY)? else {
            return Ok(false);
        };
        KeyPair::from_pem(&key).map_err(|_| "已保存的链上中国主机 HTTPS 私钥无效")?;
        Ok(true)
    }

    pub(crate) fn import_host_key_from_stdin() -> Result<(), String> {
        let mut key = Zeroizing::new(String::new());
        std::io::stdin()
            .lock()
            .take(PRIVATE_ENTRY_LIMIT + 1)
            .read_to_string(&mut key)
            .map_err(|_| "读取链上中国主机 HTTPS 私钥失败")?;
        import_host_key(&tls_dir()?, &key)
    }

    fn import_host_key(dir: &Path, key: &str) -> Result<(), String> {
        if key.len() as u64 > PRIVATE_ENTRY_LIMIT {
            return Err("链上中国主机 HTTPS 私钥超出长度限制".into());
        }
        let pair = KeyPair::from_pem(key.trim()).map_err(|_| "请输入有效的 PEM 格式 HTTPS 私钥")?;
        let key = Zeroizing::new(pair.serialize_pem());
        if let Some(certificate) = read_certificate(dir)? {
            let certificates = CertificateDer::pem_slice_iter(certificate.as_bytes())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| "HTTPS 证书链格式无效")?;
            // 导入仅核对证书与私钥是否匹配，公信链、域名及有效期在启动时继续校验。 / Import only checks whether the certificate matches the private key, and the public trust chain, domain name and validity period continue to be verified at startup.
            server_config(certificates, &key)?;
        }
        FileVault::new(dir).set(SERVER_KEY, &key)
    }

    fn server_key(vault: &dyn Vault) -> Result<Zeroizing<String>, String> {
        if let Some(key) = vault.get(SERVER_KEY)? {
            KeyPair::from_pem(&key).map_err(|_| "私密文件中的 HTTPS 私钥损坏，拒绝覆盖")?;
            return Ok(key);
        }
        // 同一主机续期复用私密文件中的密钥，公开证书链单文件原子切换，不存在证书/私钥半更新。 / The same host renews and reuses the key in the private file, and the public certificate chain single file is switched atomically, and there is no certificate/private key semi-update.
        let key = Zeroizing::new(
            KeyPair::generate()
                .map_err(|_| "生成 HTTPS 私钥失败")?
                .serialize_pem(),
        );
        vault.set(SERVER_KEY, &key)?;
        Ok(key)
    }
    fn publish_certificate(dir: &Path, material: &Material) -> Result<(), String> {
        publish_certificate_file(dir, SERVER_CERT, material)
    }

    fn publish_certificate_file(dir: &Path, certificate_name: &str, material: &Material) -> Result<(), String> {
        let directory = private::Directory::open(dir, true)?;
        directory.open_file(certificate_name)?;
        let staged = dir.join(format!(".certificate-{}.next", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&staged)
                .map_err(|_| "创建待更新公开证书失败")?;
            file.write_all(material.certificate.as_bytes())
                .map_err(|_| "写入公开证书失败")?;
            file.sync_all().map_err(|_| "同步公开证书失败")?;
            fs::rename(&staged, dir.join(certificate_name)).map_err(|_| "原子更新公开证书失败")
        })();
        if result.is_err() {
            let _ = fs::remove_file(staged);
        }
        result.map_err(str::to_string)
    }

    fn https_client() -> Result<reqwest::Client, String> {
        reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| "创建办证 HTTPS 客户端失败".into())
    }
    async fn response_bytes(mut response: reqwest::Response) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "读取办证 HTTPS 响应失败")?
        {
            if bytes.len() + chunk.len() > RESPONSE_LIMIT {
                return Err("办证 HTTPS 响应过大".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
    // 仅做标准库的 HTTP 适配，协议签名、订单、nonce 和挑战状态均由 instant-acme 实现。 / Only the HTTP adaptation of the standard library, the protocol signature, order, nonce and challenge status are all realized by instant-acme.
    struct AcmeTransport(reqwest::Client);
    impl instant_acme::HttpClient for AcmeTransport {
        fn request(
            &self,
            request: axum::http::Request<instant_acme::BodyWrapper<Bytes>>,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<instant_acme::BytesResponse, instant_acme::Error>,
                    > + Send,
            >,
        > {
            let client = self.0.clone();
            Box::pin(async move {
                let (parts, body) = request.into_parts();
                let body = body
                    .collect()
                    .await
                    .unwrap_or_else(|never| match never {})
                    .to_bytes();
                let response = client
                    .request(parts.method, parts.uri.to_string())
                    .headers(parts.headers)
                    .body(body)
                    .send()
                    .await
                    .map_err(|_| {
                        instant_acme::Error::Other(std::io::Error::other("ACME HTTPS 请求失败").into())
                    })?;
                let status = response.status();
                let headers = response.headers().clone();
                let bytes = response_bytes(response).await.map_err(|_| {
                    instant_acme::Error::Other(std::io::Error::other("ACME 响应无效").into())
                })?;
                let mut response =
                    axum::http::Response::new(http_body_util::Full::new(Bytes::from(bytes)));
                *response.status_mut() = status;
                *response.headers_mut() = headers;
                Ok(response.into())
            })
        }
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PendingDns {
        zone_id: String,
        value: String,
        record_id: Option<String>,
        created_at: i64,
    }
    impl Drop for PendingDns {
        fn drop(&mut self) {
            self.value.zeroize();
        }
    }
    struct DnsProvider {
        host: String,
        client: reqwest::Client,
        authorization: DnsAuthorization,
        api: String,
    }
    impl DnsProvider {
        async fn request(
            &self,
            method: reqwest::Method,
            zone: &str,
            suffix: &str,
            body: Option<serde_json::Value>,
        ) -> Result<serde_json::Value, String> {
            if !valid_record_id(zone) {
                return Err("DNS 验证区域 ID 无效".into());
            }
            let url = format!("{}/zones/{zone}/dns_records{suffix}", self.api);
            let mut request = self
                .client
                .request(method, url)
                .bearer_auth(&self.authorization.api_token);
            if let Some(body) = body {
                request = request.json(&body);
            }
            let response = request
                .send()
                .await
                .map_err(|_| "Cloudflare DNS HTTPS 请求失败")?;
            if response.status() == reqwest::StatusCode::NOT_FOUND && suffix.starts_with('/') {
                return Ok(serde_json::Value::Null);
            }
            if !response.status().is_success() {
                return Err(format!(
                    "Cloudflare DNS 授权或请求失败（HTTP {}）",
                    response.status().as_u16()
                ));
            }
            let value: serde_json::Value = serde_json::from_slice(&response_bytes(response).await?)
                .map_err(|_| "Cloudflare DNS 响应无效")?;
            if value["success"] != true {
                return Err("Cloudflare DNS 操作未成功".into());
            }
            value
                .get("result")
                .cloned()
                .ok_or_else(|| "Cloudflare DNS 响应缺少结果".into())
        }
        async fn create(&self, pending: &PendingDns) -> Result<String, String> {
            let result = self
                .request(
                    reqwest::Method::POST,
                    &pending.zone_id,
                    "",
                    Some(serde_json::json!({
                        "type":"TXT", "name":challenge_name_for(&self.host), "content":pending.value, "ttl":60
                    })),
                )
                .await?;
            let id = result["id"]
                .as_str()
                .filter(|id| valid_record_id(id))
                .ok_or("DNS 验证记录标识无效")?;
            Ok(id.into())
        }
        async fn cleanup(&self, vault: &dyn Vault) -> Result<(), String> {
            let Some(encoded) = vault.get(PENDING_DNS)? else {
                return Ok(());
            };
            let pending: PendingDns =
                serde_json::from_str(&encoded).map_err(|_| "系统中的 DNS 清理记录无效")?;
            // 已知ID直接读取本次记录，避免列表分页遗漏；管理员修改过的记录不再由本任务删除。 / The known ID reads this record directly to avoid missing list paging; the record modified by the administrator will no longer be deleted by this task.
            if let Some(id) = &pending.record_id {
                if !valid_record_id(id) {
                    return Err("DNS 验证记录标识无效".into());
                }
                if let Ok(record) = self
                    .request(
                        reqwest::Method::GET,
                        &pending.zone_id,
                        &format!("/{id}"),
                        None,
                    )
                    .await
                {
                    if record.is_null() {
                        return vault.delete(PENDING_DNS);
                    }
                    if record["id"].as_str() != Some(id.as_str()) {
                        return Err("DNS 验证记录标识不匹配".into());
                    }
                    if record["type"] == "TXT"
                        && record["name"] == challenge_name_for(&self.host)
                        && record["content"].as_str() == Some(pending.value.as_str())
                    {
                        self.request(
                            reqwest::Method::DELETE,
                            &pending.zone_id,
                            &format!("/{id}"),
                            None,
                        )
                        .await?;
                    }
                    return vault.delete(PENDING_DNS);
                }
                // 详情请求错误时，用有界完整列表确认真实状态，不把HTTP错误当作记录已删除。 / When the detail request is wrong, confirm the real status with a bounded complete list, and do not treat the HTTP error as a record deleted.
            }
            // 创建响应中断时只能按精确名称、类型和值找回；分页不完整时不清除系统中的待办。 / When creating a response interruption, it can only be retrieved according to the exact name, type and value; when the paging is incomplete, the pending in the system is not cleared.
            let mut found = false;
            for page in 1..=10 {
                let records = self
                    .request(
                        reqwest::Method::GET,
                        &pending.zone_id,
                        &format!(
                            "?type=TXT&name={}&per_page=100&page={page}",
                            challenge_name_for(&self.host)
                        ),
                        None,
                    )
                    .await?;
                let records = records.as_array().ok_or("DNS 验证记录列表无效")?;
                for record in records {
                    if record["type"] == "TXT"
                        && record["name"] == challenge_name_for(&self.host)
                        && record["content"].as_str() == Some(pending.value.as_str())
                    {
                        let id = record["id"]
                            .as_str()
                            .filter(|id| valid_record_id(id))
                            .ok_or("DNS 验证记录标识无效")?;
                        self.request(
                            reqwest::Method::DELETE,
                            &pending.zone_id,
                            &format!("/{id}"),
                            None,
                        )
                        .await?;
                        found = true;
                    }
                }
                if found || records.len() < 100 {
                    break;
                }
                if page == 10 {
                    return Err("DNS 验证记录分页未完整读取，已保留清理待办".into());
                }
            }
            if pending.record_id.is_none() && !found && now() - pending.created_at < 120 {
                // 创建请求中断时不能假定服务器未写入；保留密钥库记录供下次准确清理。 / When the creation request is interrupted, it cannot be assumed that the server is not written; keep the key library record for the next accurate cleaning.
                return Err("DNS 验证记录创建结果未确认，下次办证将继续清理".into());
            }
            vault.delete(PENDING_DNS)
        }
    }
    fn challenge_name_for(host: &str) -> String {
        format!("_acme-challenge.{host}")
    }

    #[cfg(test)]
    fn challenge_name() -> String {
        challenge_name_for(crate::PLATFORM_HOST)
    }
    fn save_pending(vault: &dyn Vault, pending: &PendingDns) -> Result<(), String> {
        let encoded =
            Zeroizing::new(serde_json::to_string(pending).map_err(|_| "编码 DNS 验证状态失败")?);
        vault.set(PENDING_DNS, &encoded)
    }
    async fn propagated(
        client: &reqwest::Client,
        resolver: &str,
        host: &str,
        expected: &str,
    ) -> Result<(), String> {
        let name = challenge_name_for(host);
        let start = tokio::time::Instant::now();
        while start.elapsed() < Duration::from_secs(180) {
            let mut query = reqwest::Url::parse(resolver).map_err(|_| "DNS 验证查询地址无效")?;
            query
                .query_pairs_mut()
                .append_pair("name", &name)
                .append_pair("type", "TXT");
            let response = client
                .get(query)
                .header("accept", "application/dns-json")
                .send()
                .await;
            if let Ok(response) = response {
                if response.status().is_success() {
                    if let Ok(bytes) = response_bytes(response).await {
                        if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            if value["Status"] == 0
                                && value["Answer"].as_array().is_some_and(|answers| {
                                    answers.iter().any(|answer| {
                                        answer["type"] == 16
                                            && answer["name"].as_str().is_some_and(|value| {
                                                value.trim_end_matches('.') == name
                                            })
                                            && answer["data"].as_str().is_some_and(|value| {
                                                value.trim_matches('"') == expected
                                            })
                                    })
                                })
                            {
                                return Ok(());
                            }
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        Err("DNS 办证验证记录尚未生效，请检查域名授权或网络连接".into())
    }
    async fn account(
        vault: &dyn Vault,
        client: reqwest::Client,
        directory: &str,
    ) -> Result<Account, String> {
        let builder = Account::builder_with_http(Box::new(AcmeTransport(client)));
        if let Some(encoded) = vault.get(ACCOUNT)? {
            let credentials =
                serde_json::from_str(&encoded).map_err(|_| "私密文件中的 ACME 账户无效")?;
            return builder
                .from_credentials(credentials)
                .await
                .map_err(|_| "恢复 ACME 账户失败".into());
        }
        let (account, credentials) = builder
            .create(
                &NewAccount {
                    contact: &[],
                    terms_of_service_agreed: true,
                    only_return_existing: false,
                },
                directory.into(),
                None,
            )
            .await
            .map_err(|_| "创建 ACME 账户失败")?;
        let encoded =
            Zeroizing::new(serde_json::to_string(&credentials).map_err(|_| "编码 ACME 账户失败")?);
        vault.set(ACCOUNT, &encoded)?;
        Ok(account)
    }
    async fn issue_order(
        vault: &dyn Vault,
        provider: &DnsProvider,
        directory: &str,
        resolver: &str,
        roots: Arc<RootCertStore>,
    ) -> Result<Material, String> {
        provider.cleanup(vault).await?;
        let key = server_key(vault)?;
        let account = account(vault, provider.client.clone(), directory).await?;
        let identifiers = [Identifier::Dns(provider.host.clone())];
        let mut order = account
            .new_order(&NewOrder::new(&identifiers))
            .await
            .map_err(|_| "申请 ACME 证书订单失败")?;
        let mut authorizations = order.authorizations();
        while let Some(result) = authorizations.next().await {
            let mut authorization = result.map_err(|_| "读取 ACME 域名验证状态失败")?;
            match authorization.status {
                AuthorizationStatus::Valid => continue,
                AuthorizationStatus::Pending => {}
                _ => return Err("ACME 域名验证状态无效".into()),
            }
            let mut challenge = authorization
                .challenge(ChallengeType::Dns01)
                .ok_or("证书颁发机构未提供 DNS-01 验证")?;
            let mut pending = PendingDns {
                zone_id: provider.authorization.zone_id.clone(),
                value: challenge.key_authorization().dns_value(),
                record_id: None,
                created_at: now(),
            };
            save_pending(vault, &pending)?;
            pending.record_id = Some(provider.create(&pending).await?);
            save_pending(vault, &pending)?;
            propagated(&provider.client, resolver, &provider.host, &pending.value).await?;
            challenge
                .set_ready()
                .await
                .map_err(|_| "提交 ACME 域名验证失败")?;
        }
        let retry = RetryPolicy::new().timeout(Duration::from_secs(180));
        if order
            .poll_ready(&retry)
            .await
            .map_err(|_| "ACME 域名验证未通过")?
            != OrderStatus::Ready
        {
            return Err("ACME 证书订单尚未就绪".into());
        }
        let pair = KeyPair::from_pem(&key).map_err(|_| "HTTPS 私钥无效")?;
        let mut parameters = CertificateParams::new(vec![provider.host.clone()])
            .map_err(|_| "HTTPS 域名声明无效")?;
        parameters.distinguished_name = rcgen::DistinguishedName::new();
        let request = parameters
            .serialize_request(&pair)
            .map_err(|_| "生成证书签名请求失败")?;
        order
            .finalize_csr(request.der())
            .await
            .map_err(|_| "提交 ACME 证书请求失败")?;
        let certificate = order
            .poll_certificate(&retry)
            .await
            .map_err(|_| "获取 ACME 公信证书失败")?;
        validate_material_for(&provider.host, certificate, &key, roots, now())
    }

    pub(crate) async fn cancelled(receiver: &mut watch::Receiver<bool>) {
        loop {
            if *receiver.borrow() {
                return;
            }
            if receiver.changed().await.is_err() {
                return;
            }
        }
    }
    async fn issue(
        vault: &dyn Vault,
        roots: Arc<RootCertStore>,
        cancel: watch::Receiver<bool>,
    ) -> Result<Material, String> {
        issue_for(crate::PLATFORM_HOST, vault, vault, roots, cancel).await
    }

    async fn issue_for(
        host: &str,
        vault: &dyn Vault,
        authorization_vault: &dyn Vault,
        roots: Arc<RootCertStore>,
        cancel: watch::Receiver<bool>,
    ) -> Result<Material, String> {
        let encoded = authorization_vault
            .get(AUTHORIZATION)?
            .ok_or("尚未交付域名 DNS-01 办证授权")?;
        let authorization: DnsAuthorization =
            serde_json::from_str(&encoded).map_err(|_| "私密文件中的办证授权无效")?;
        authorization.validate()?;
        let provider = DnsProvider {
            host: host.into(),
            client: https_client()?,
            authorization,
            api: CLOUDFLARE_API.into(),
        };
        issue_process(vault, &provider, ACME_DIRECTORY, DNS_QUERY, roots, cancel).await
    }
    async fn issue_process(
        vault: &dyn Vault,
        provider: &DnsProvider,
        directory: &str,
        resolver: &str,
        roots: Arc<RootCertStore>,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<Material, String> {
        let result = tokio::select! {
            biased;
            _ = cancelled(&mut cancel) => Err("证书准备已取消".into()),
            result = tokio::time::timeout(Duration::from_secs(600), issue_order(vault, provider, directory, resolver, roots)) => {
                result.unwrap_or_else(|_| Err("公信证书申请超时".into()))
            }
        };
        // 失败和取消也走同一清理路径；中断或清理失败的记录保存在私密文件供下次继续。 / Failure and cancellation also follow the same cleaning path; the record of interruption or cleaning failure is saved in a private file for the next continuation.
        let cleanup = tokio::time::timeout(Duration::from_secs(30), provider.cleanup(vault))
            .await
            .unwrap_or_else(|_| Err("DNS 验证记录清理超时，已保留待办".into()));
        match (result, cleanup) {
            (Ok(material), Ok(())) => Ok(material),
            (Err(error), _) => Err(error),
            (Ok(material), Err(error)) => {
                tracing::warn!(%error, "证书已签发，DNS 验证清理保留待办，将于下次处理");
                Ok(material)
            }
        }
    }

    /// 有效证书直接使用；宿主在缺少有效公信证书时签发，模块只加载同一份证书。 / Valid certificates are used directly; the host issues a valid certificate when there is no valid certificate, and the module only loads the same certificate.
    pub(crate) async fn prepare(
        host: bool,
        cancel: watch::Receiver<bool>,
    ) -> Result<RustlsConfig, String> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let dir = tls_dir()?;
        let vault = FileVault::new(&dir);
        let material = match load_material(&dir, &vault, public_roots()) {
            Ok(material) => material,
            Err(error) if !host => return Err(error),
            Err(_) => {
                let material = issue(&vault, public_roots(), cancel).await?;
                publish_certificate(&dir, &material)?;
                material
            }
        };
        Ok(RustlsConfig::from_config(material.config))
    }

    /// 宿主后台续期，宿主和模块都轮询公开证书更新并热加载；失败不覆盖当前有效证书。 / The host is renewed in the background, and both the host and the module are polling for the public certificate update and hot loading; failure does not overwrite the current valid certificate.
    pub(crate) async fn maintain(
        config: RustlsConfig,
        host: bool,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<(), String> {
        let dir = tls_dir()?;
        let vault = FileVault::new(&dir);
        let mut loaded = load_material(&dir, &vault, public_roots())?.certificate;
        let mut next_attempt = tokio::time::Instant::now();
        loop {
            if *cancel.borrow() {
                return Ok(());
            }
            let current = load_material(&dir, &vault, public_roots())?;
            if current.certificate != loaded {
                config.reload_from_config(current.config.clone());
                loaded = current.certificate.clone();
            }
            if host && now() >= current.renew_at && tokio::time::Instant::now() >= next_attempt {
                match issue(&vault, public_roots(), cancel.clone()).await {
                    Ok(material) => match publish_certificate(&dir, &material) {
                        Ok(()) => {
                            config.reload_from_config(material.config);
                            loaded = material.certificate;
                            tracing::info!("公信 HTTPS 证书续期并热加载完成");
                        }
                        Err(error) => tracing::warn!(%error, "新证书未能保存，保留现有有效证书"),
                    },
                    Err(error) => {
                        if *cancel.borrow() {
                            return Ok(());
                        }
                        if now() >= current.expires_at {
                            return Err("公信 HTTPS 证书已过期，续期失败".into());
                        }
                        tracing::warn!(%error, "公信 HTTPS 续期失败，保留现有有效证书，稍后重试");
                    }
                }
                next_attempt = tokio::time::Instant::now() + RENEW_INTERVAL;
            }
            tokio::select! {
                _ = cancelled(&mut cancel) => return Ok(()),
                _ = tokio::time::sleep(Duration::from_secs(60)) => {},
            }
        }
    }

    /// 节点从受保护目录获取所在 DNS 区域的授权，模块共用 DNS-01 签发和续期实现。
    pub struct ApplicationCertificate {
        host: String,
        directory: PathBuf,
        vault: FileVault,
        authorization: FileVault,
    }

    const APPLICATION_ZONES: [&str; 2] = ["tuyulove.com", "crcfrcn.com"];

    impl ApplicationCertificate {
        /// 部署方一次性导入区域级授权，应用启动与续期自动使用。
        pub fn authorize(data: &Path, zone: &str) -> Result<(), String> {
            if !data.is_absolute() || !APPLICATION_ZONES.contains(&zone) {
                return Err("应用办证区域或数据目录无效".into());
            }
            authorize_in(&data.join("dns").join(zone))
        }

        pub fn new(host: &str, directory: &Path, data: &Path) -> Result<Self, String> {
            let zone = APPLICATION_ZONES.into_iter()
                .find(|zone| host.strip_suffix(zone).is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.')))
                .ok_or("应用域名没有节点办证区域")?;
            ServerName::try_from(host).map_err(|_| "应用域名声明无效")?;
            let provisioned = FileVault::new(&data.join("dns").join(zone));
            let authorization = if zone == "crcfrcn.com" && provisioned.get(AUTHORIZATION)?.is_none() {
                FileVault::new(&tls_dir()?)
            } else {
                provisioned
            };
            Ok(Self {
                host: host.into(), directory: directory.into(),
                vault: FileVault(directory.join(PRIVATE_DIR), Some(directory.join("key.pem"))),
                authorization,
            })
        }

        fn load(&self) -> Result<Material, String> {
            let certificate = read_certificate_file(&self.directory.join("cert.pem"))?
                .ok_or("应用公信 HTTPS 证书尚未准备")?;
            let key = self.vault.get(SERVER_KEY)?.ok_or("应用 HTTPS 私钥不存在")?;
            validate_material_for(&self.host, certificate, &key, public_roots(), now())
        }

        async fn renew(&self, cancel: watch::Receiver<bool>) -> Result<Material, String> {
            let material = issue_for(&self.host, &self.vault, &self.authorization, public_roots(), cancel).await?;
            publish_certificate_file(&self.directory, "cert.pem", &material)?;
            Ok(material)
        }

        pub async fn prepare(&self, cancel: watch::Receiver<bool>) -> Result<RustlsConfig, String> {
            let _ = rustls::crypto::ring::default_provider().install_default();
            let material = match self.load() {
                Ok(material) => material,
                Err(_) => self.renew(cancel).await?,
            };
            Ok(RustlsConfig::from_config(material.config))
        }

        pub async fn maintain(
            &self, config: RustlsConfig, mut cancel: watch::Receiver<bool>,
        ) -> Result<(), String> {
            let mut current = self.load()?;
            let mut next_attempt = tokio::time::Instant::now();
            loop {
                if *cancel.borrow() {
                    return Ok(());
                }
                if now() >= current.renew_at && tokio::time::Instant::now() >= next_attempt {
                    match self.renew(cancel.clone()).await {
                        Ok(material) => {
                            config.reload_from_config(material.config.clone());
                            current = material;
                        }
                        Err(_) if *cancel.borrow() => return Ok(()),
                        Err(error) if now() >= current.expires_at => return Err(error),
                        Err(error) => tracing::warn!(host = %self.host, %error, "应用证书续期失败"),
                    }
                    next_attempt = tokio::time::Instant::now() + RENEW_INTERVAL;
                }
                tokio::select! {
                    _ = cancelled(&mut cancel) => return Ok(()),
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {},
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        security_tests!(tls);
    }
}

// 宿主和同机模块只通过统一公信 HTTPS 提供服务；证书任务跟随所属进程退出。 / The host and the same-machine module only provide services through unified public HTTPS; the certificate task exits with the process to which it belongs.
fn report_startup_error(error: &str) {
    // 标准输出是本产品公开诊断通道；只交付已去除机密的产品错误。 / The standard output is the public diagnosis channel of this product; only product errors that have been removed from confidentiality are delivered.
    println!("{}", serde_json::json!({"onstate_error": error}));
}
async fn serve_console(
    listener: std::net::TcpListener,
    app: axum::Router,
    config: axum_server::tls_rustls::RustlsConfig,
    host: bool,
    stop: tokio::sync::watch::Sender<bool>,
    mut cancel: tokio::sync::watch::Receiver<bool>,
) {
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|_| panic!("HTTPS listener nonblocking configuration failed"));
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    let handle = axum_server::Handle::new();
    let shutdown = handle.clone();
    let mut renewal = tokio::spawn(crate::tls::maintain(config.clone(), host, cancel.clone()));
    let signal = tokio::spawn(async move {
        crate::tls::cancelled(&mut cancel).await;
        shutdown.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
    });
    let server = axum_server::from_tcp_rustls(listener, config)
        .unwrap_or_else(|error| panic!("HTTPS listener failed: {error}"))
        .handle(handle.clone())
        .serve(service);
    tokio::pin!(server);
    // 预留 TCP 端口不代表 HTTPS 就绪；只在证书、数据库、模块及监听都就绪后回传地址。 / Reserving the TCP port does not mean that HTTPS is ready; the address is only sent back after the certificate, database, module and listening are ready.
    let mut report_address = host && std::env::var_os("ONSTATE_PARENT_PIPE").is_some();
    let result = loop {
        tokio::select! {
            result = &mut server => break result.map_err(|_| "链上中国 HTTPS 服务异常退出".to_string()),
            result = &mut renewal => {
                handle.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
                let _ = server.await;
                break result.unwrap_or_else(|_| Err("HTTPS 证书管理任务异常退出".into()));
            }
            address = handle.listening(), if report_address => {
                report_address = false;
                if let Some(address) = address {
                    println!("{}", serde_json::json!({"onstate_listening": address}));
                }
            }
        }
    };
    let _ = stop.send(true);
    if !renewal.is_finished() {
        let _ = renewal.await;
    }
    signal.abort();
    if let Err(error) = result {
        report_startup_error(&error);
    }
}

/// 父管道先接收节点的模块请求，EOF 在初始化与运行阶段都触发关闭。
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModuleUpdate {
    module: String,
    version: String,
    request: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModuleStart {
    module: String,
    request: String,
}

pub(crate) enum ModuleRequest {
    Start(ModuleStart),
    Update(ModuleUpdate),
}

impl ModuleRequest {
    fn from_line(line: &[u8]) -> Option<Self> {
        let line = line.strip_suffix(b"\n")?;
        if let Ok(update) = serde_json::from_slice::<ModuleUpdate>(line) {
            let valid_request = update.request.len() == 32
                && update.request.bytes().all(|byte| byte.is_ascii_hexdigit());
            if valid_request {
                return Some(Self::Update(update));
            }
            return None;
        }
        let start: ModuleStart = serde_json::from_slice(line).ok()?;
        let id = &start.module;
        (start.request.len() == 32
            && start.request.bytes().all(|byte| byte.is_ascii_hexdigit())
            && !id.is_empty() && id.len() <= 64
            && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'))
            .then_some(Self::Start(start))
    }
}

pub(crate) fn parent_shutdown(
    requests: Option<tokio::sync::mpsc::Sender<ModuleRequest>>,
) -> tokio::sync::watch::Receiver<bool> {
    let (sender, receiver) = tokio::sync::watch::channel(false);
    if std::env::var_os("ONSTATE_PARENT_PIPE").is_some()
        || std::env::var_os("ONSTATE_MODULE_BIND").is_some()
    {
        std::thread::spawn(move || {
            use std::io::{BufRead, Read};
            let mut stdin = std::io::stdin().lock();
            let mut line = Vec::new();
            loop {
                line.clear();
                match (&mut stdin).take(513).read_until(b'\n', &mut line) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
                if let (Some(requests), Some(request)) = (&requests, ModuleRequest::from_line(&line)) {
                    if requests.blocking_send(request).is_err() {
                        break;
                    }
                }
            }
            let _ = sender.send(true);
        });
    }
    receiver
}

async fn start_requested(
    mut requests: tokio::sync::mpsc::Receiver<ModuleRequest>,
    catalog: Arc<modules::ModuleCatalog>,
    database_url: String,
    mut stop: tokio::sync::watch::Receiver<bool>,
) {
    let mut starts = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = crate::tls::cancelled(&mut stop) => break,
            Some(result) = starts.join_next(), if !starts.is_empty() => {
                if let Err(error) = result {
                    tracing::error!(%error, "module startup task failed");
                }
            }
            request = requests.recv() => {
                let Some(request) = request else { break; };
                let (catalog, database_url) = (catalog.clone(), database_url.clone());
                starts.spawn(async move {
                    match request {
                        ModuleRequest::Start(start) => {
                            let failure = catalog.start(&start.module, &database_url).await.err()
                                .map(|error| serde_json::json!({"stage": error.stage, "reason": error.reason}));
                            println!("{}", serde_json::json!({
                                "onstate_module": start.module, "request": start.request, "failure": failure,
                            }));
                        }
                        ModuleRequest::Update(update) => {
                            let error = catalog.replace(&update.module, &update.version, &database_url).await
                                .err().map(|error| error.chars().filter(|c| !c.is_control()).take(512).collect::<String>());
                            println!("{}", serde_json::json!({
                                "onstate_update": update.request, "error": error,
                            }));
                        }
                    }
                });
            }
        }
    }
    starts.shutdown().await;
}

/// Ctrl-C/SIGTERM与父管道共用关闭路径；失去独立启动的发送端不等于父进程退出。 / Ctrl-C/SIGTERM shares the closing path with the parent pipeline; losing the sender of independent startup does not mean that the parent process exits.
pub(crate) async fn shutdown_signal(mut parent: tokio::sync::watch::Receiver<bool>) {
    let parent_exit = async move {
        loop {
            if *parent.borrow() {
                return;
            }
            if parent.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .unwrap_or_else(|e| panic!("register terminate signal failed: {e}"));
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {}, _ = parent_exit => {} }
    }
    #[cfg(not(unix))]
    {
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = parent_exit => {} }
    }
}

// chain pull 端点(multisig_info / joint_vote / vote_eligibility)无 attestor 鉴权需求, / Chain pull endpoint (multisig_info / joint_vote / vote_eligibility) has no attestor authentication requirements,
// 全局 rate limiter 防滥用,凭证签名本身就是反伪造保护。 / Global rate limiter prevents abuse, and the voucher signature itself is anti-counterfeiting protection.

/// 宿主管理公共资源；模块只接入已有数据库并运行自己的业务。 / The host manages public resources; the module only accesses the existing database and runs its own business.
pub fn serve_modules(
    local: Option<Arc<dyn modules::model::ModuleBusiness>>,
    product_routes: fn() -> Vec<modules::model::ModuleRoute>,
) {
    if std::env::args().nth(1).as_deref() == Some("--describe") {
        let value = match &local {
            Some(module) => serde_json::to_value(module.describe()),
            None => serde_json::to_value(serde_json::json!({
                "id":"platform", "interface_version":modules::model::MODULE_INTERFACE_VERSION,
                "module_directory":modules::module_directory().unwrap_or_else(|e| panic!("{e}")),
                "deployment": { "host": PLATFORM_HOST, "port": PLATFORM_PORT, "url": platform_url() }
            })),
        }
        .unwrap_or_else(|e| panic!("describe backend failed: {e}"));
        println!("{value}");
        return;
    }
    disable_core_dumps();
    if local.is_none() {
        let operation = match std::env::args().nth(1).as_deref() {
            Some("tls-key-status") => Some(crate::tls::host_key_configured().map(|configured| {
                println!("{}", if configured { "configured" } else { "missing" });
            })),
            Some("import-tls-key") if std::env::args().len() == 2 => {
                Some(crate::tls::import_host_key_from_stdin())
            }
            Some("import-tls-key") => Some(Err("HTTPS 私钥只接受标准输入".into())),
            _ => None,
        };
        if let Some(result) = operation {
            if let Err(error) = result {
                eprintln!("{error}");
                std::process::exit(1);
            }
            return;
        }
    }
    if local.is_none() && std::env::args().nth(1).as_deref() == Some("authorize-tls") {
        if std::env::args().len() != 2 {
            eprintln!("办证授权只接受主机终端隐藏输入，禁止通过命令参数传递");
            std::process::exit(1);
        }
        crate::tls::authorize().unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(1)
        });
        return;
    }
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_target(false)
        .compact()
        .with_writer(std::io::stderr)
        .init();
    let command = parse_backend_command();
    let is_host = local.is_none();
    let (requests, module_requests) = (is_host && std::env::var_os("ONSTATE_PARENT_PIPE").is_some())
        .then(|| tokio::sync::mpsc::channel(16))
        .map_or((None, None), |(send, receive)| (Some(send), Some(receive)));
    let parent = parent_shutdown(requests);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| panic!("build tokio runtime failed: {e}"));
    let (stop, cancel) = tokio::sync::watch::channel(false);
    let signal_sender = stop.clone();
    let signal_parent = parent.clone();
    runtime.spawn(async move {
        shutdown_signal(signal_parent).await;
        let _ = signal_sender.send(true);
    });
    // 先选择并绑定监听地址，再准备证书；启动失败不初始化数据库或链任务。 / Select and bind the listening address first, and then prepare the certificate; if the startup fails, the database or chain task will not be initialized.
    let listener = if matches!(command, BackendCommand::Serve) {
        let address = if is_host && std::env::var_os("ONSTATE_PARENT_PIPE").is_some() {
            SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0))
        } else if is_host {
            lan::listen_address(PLATFORM_PORT).unwrap_or_else(|error| {
                report_startup_error(&error);
                std::process::exit(1)
            })
        } else {
            let address: SocketAddr = required_env("ONSTATE_MODULE_BIND")
                .parse()
                .unwrap_or_else(|_| panic!("invalid module bind"));
            assert!(
                address.ip().is_loopback(),
                "module listener must be loopback"
            );
            address
        };
        let listener = std::net::TcpListener::bind(address).unwrap_or_else(|error| {
            let detail = match error.kind() {
                std::io::ErrorKind::AddrInUse => format!("链上中国监听地址 {address} 已被占用"),
                std::io::ErrorKind::AddrNotAvailable => {
                    format!("链上中国监听地址 {address} 已不可用，请检查网络后重试")
                }
                _ => format!("无法监听链上中国地址 {address}：{}", error.kind()),
            };
            report_startup_error(&detail);
            std::process::exit(1)
        });
        Some(listener)
    } else {
        None
    };
    let tls_config = if listener.is_some() {
        match runtime.block_on(crate::tls::prepare(is_host, cancel.clone())) {
            Ok(config) => Some(config),
            Err(error) => {
                if *cancel.borrow() {
                    return;
                }
                report_startup_error(&error);
                std::process::exit(1)
            }
        }
    } else {
        None
    };

    let database_url = required_env("DATABASE_URL");
    if database_url
        .to_ascii_lowercase()
        .contains("sslmode=disable")
    {
        panic!("DATABASE_URL must not use sslmode=disable");
    }
    let db_is_local =
        database_url_targets_local_host_only(&database_url).unwrap_or_else(|e| panic!("{e}"));
    if !db_is_local {
        panic!("工作台只允许访问本机节点管理的 PostgreSQL 实例");
    }
    let db = Db::open(&database_url).unwrap_or_else(|e| panic!("init database failed: {e}"));
    let catalog = Arc::new(modules::ModuleCatalog::new(local.clone()));
    let state = AppState {
        db,
        rate_limiter: Arc::new(LocalRateLimiter::new()),
        modules: catalog,
    };
    if *parent.borrow() {
        return;
    }
    if is_host && matches!(command, BackendCommand::AuditChainCatalog) {
        modules::run_module_command("registry", "audit-chain-catalog", &database_url)
            .unwrap_or_else(|e| panic!("{e}"));
        return;
    }
    if run_gov_chain_projection_command(&state, command) {
        return;
    }
    init_chain_genesis_hash_blocking()
        .unwrap_or_else(|e| panic!("init chain genesis hash failed: {e}"));
    if is_host {
        let frontend = std::path::PathBuf::from(required_env("ONSTATE_FRONTEND_DIST"));
        if !frontend.is_absolute() || !frontend.join("index.html").is_file() {
            panic!("链上中国宿主缺少明确的前端发布目录");
        }
        // 首次启动无需等管理员登录。公开索引只使用创世联邦注册局的 registry 库。
        state.db.public_index().unwrap_or_else(|e| panic!("联邦注册局公开索引初始化失败: {e}"));
        if std::env::var("ONSTATE_GOV_CHAIN_AUDIT")
            .map(|v| v != "0")
            .unwrap_or(true)
        {
            crate::audit_runtime::catalog::startup_sample_audit_blocking()
                .unwrap_or_else(|e| panic!("创世机构目录链上对账失败(fail-closed): {e}"));
        } else {
            warn!("ONSTATE_GOV_CHAIN_AUDIT=0,已跳过创世机构目录链上对账(仅限开发)");
        }
    }
    if *parent.borrow() {
        return;
    }
    runtime.block_on(async {
        if is_host {
            let reserved = platform_routes()
                .into_iter().chain(product_routes())
                .map(|r| r.description)
                .collect::<Vec<_>>();
            let stopped = tokio::select! {
                biased;
                _ = shutdown_signal(parent.clone()) => true,
                result = async {
                    state.modules.discover(&reserved).await?;
                    if module_requests.is_none() {
                        state.modules.start_installed(&database_url).await;
                    }
                    Ok::<(), String>(())
                } => {
                    result.unwrap_or_else(|e| panic!("module discovery failed: {e}"));
                    false
                }
            };
            if stopped {
                while let Err(error) = state.modules.stop_all() {
                    tracing::error!(%error, "modules still stopping");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                return;
            }
        }
        if let Some(module) = &local { module.start_service(); }
        tokio::spawn(institution_workers(state.clone()));
        let app = http::assemble_routes(state.clone(), product_routes());
        let activation = module_requests.map(|requests| {
            tokio::spawn(start_requested(requests, state.modules.clone(), database_url, cancel.clone()))
        });
        serve_console(
            listener.expect("服务命令必须持有监听"),
            app,
            tls_config.expect("服务命令必须准备公信证书"),
            is_host,
            stop,
            cancel,
        )
        .await;
        if let Some(activation) = activation {
            let _ = activation.await;
        }
        // 没有确认子模块退出就不退出宿主；节点超时只返回失败，不能误报可替换文件。 / If the submodule exits without confirmation, it will not exit the host; the node timeout will only return failure and cannot misreport the replaceable file.
        while let Err(error) = state.modules.stop_all() {
            tracing::error!(%error, "modules still stopping");
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    });
    // 后台任务清理期间保留数据库连接池，最后由同步线程释放。 / The database connection pool is retained during the background task cleaning, and finally released by the synchronous thread.
    drop(runtime);
    drop(state);
}

pub(crate) fn disable_core_dumps() {
    #[cfg(unix)]
    {
        let limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // 尽力加固，避免核心转储泄露内存中的机密。 / Best-effort hardening: avoid leaking in-memory secrets through coredumps.
        // SAFETY: `limit` 是栈上有效的 `libc::rlimit`,指针在调用期间始终有效; / SAFETY: `limit` is valid `libc::rlimit` on the stack, and the pointer is always valid during the call;
        // setrlimit 只读取该结构,不保存指针,失败仅返回非 0 不产生未定义行为。 / setrlimit only reads this structure and does not retain its pointer; failure merely returns a nonzero value and causes no undefined behavior.
        #[allow(unsafe_code)]
        let rc = unsafe { libc::setrlimit(libc::RLIMIT_CORE, &limit) };
        if rc != 0 {
            warn!(
                error = %std::io::Error::last_os_error(),
                "failed to disable core dumps"
            );
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum BackendCommand {
    Serve,
    SyncGov,
    PurgeLegacyCid {
        dry_run: bool,
    },
    PurgeOrphanInstitutions {
        dry_run: bool,
        backup_path: Option<String>,
    },
    /// 创世机构目录全量链上双向比对(部署验收,注册与创世目录)。 / Two-way comparison on the full chain of Genesis institution catalog (deployment acceptance, registration and Genesis catalog).
    AuditChainCatalog,
}

pub(crate) fn parse_backend_command() -> BackendCommand {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let Some(command) = args.first().map(String::as_str) else {
        return BackendCommand::Serve;
    };
    match command {
        "serve" => BackendCommand::Serve,
        "sync-gov" => BackendCommand::SyncGov,
        "audit-chain-catalog" => BackendCommand::AuditChainCatalog,
        "purge-legacy-cid" => BackendCommand::PurgeLegacyCid {
            dry_run: args.iter().any(|arg| arg == "--dry-run"),
        },
        "purge-orphan-institutions" => {
            // 默认 dry-run(只回报不删);必须显式 --apply 才落库,--apply 与 / Default dry-run (only return without deletion); must be explicitly --apply to be dropped into the library,--apply and
            // --dry-run 同时出现按 dry-run 处理(更安全)。--backup <path> 可覆盖默认备份文件名。 / --Dry-run is processed by dry-run at the same time (more secure). --backup <path> can override the default backup file name.
            let apply = args.iter().any(|arg| arg == "--apply");
            let dry_run = !apply || args.iter().any(|arg| arg == "--dry-run");
            BackendCommand::PurgeOrphanInstitutions {
                dry_run,
                backup_path: parse_cli_option(&args, "--backup"),
            }
        }
        other => panic!("unknown onstate command: {other}"),
    }
}

fn parse_cli_option(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].trim().to_string())
        .filter(|v| !v.is_empty())
}


pub(crate) fn run_purge_legacy_cid(state: &AppState, dry_run: bool) {
    let report = state
        .db
        .purge_legacy_cid_rows(dry_run)
        .unwrap_or_else(|e| panic!("purge-legacy-cid failed: {e}"));
    let per_table = report
        .per_table_deleted
        .iter()
        .map(|(table, count)| format!("{table}={count}"))
        .collect::<Vec<_>>()
        .join(", ");
    info!(
        dry_run = report.dry_run,
        legacy_count = report.legacy_count,
        private_permanently_deleted = report.private_count,
        citizen_permanently_deleted = report.citizen_count,
        per_table = %per_table,
        "cid legacy purge finished"
    );
    if report.dry_run {
        info!("purge-legacy-cid dry-run: no rows changed; re-run without --dry-run to apply");
        return;
    }
    if report.legacy_count == 0 {
        info!("purge-legacy-cid: no legacy cid rows; skip chain projection sync");
        return;
    }
    if report.private_count > 0 || report.citizen_count > 0 {
        warn!(
            private_permanently_deleted = report.private_count,
            citizen_permanently_deleted = report.citizen_count,
            "purge-legacy-cid removed user-created PRIVATE/CITIZEN rows; they must be re-created/re-bound to get new-scheme cid"
        );
    }
    init_chain_genesis_hash_blocking()
        .unwrap_or_else(|e| panic!("purge-legacy-cid init chain genesis hash failed: {e}"));
    let projection = crate::indexer::db::government::sync_gov_chain_projection_blocking(&state.db)
        .unwrap_or_else(|e| panic!("purge-legacy-cid chain projection sync failed: {e}"));
    log_gov_projection_report("purge-legacy-cid", &projection);
}

// 一条孤儿机构记录(subjects 行 town_code 指向 china.sqlite 已退役/不存在的镇)。 / An orphanage record (subjects line town_code points to china.sqlite retired/non-existent town).
// 清理孤儿机构 CLI。 / Clean up the orphanage CLI.
// `purge-orphan-institutions [--dry-run|--apply] [--backup <path>]`,默认 dry-run。 / `purge-orphan-institutions [--dry-run|--apply] [--backup <path>]`, default dry-run.
// 孤儿 = subjects.town_code 非空 + (province_code,city_code,town_code) 不在 china.sqlite 内存树。 / Orphan = subjects.town_code non-empty + (province_code,city_code,town_code) is not in the china.sqlite memory tree.
//   - dry-run:只打印孤儿清单(onstate/town/town_code/category/institution_code/原因)+ 总数, / - dry-run: Only print the orphan list (onstate/town/town_code/category/institution_code/reason) + the total number,
//     供人工核对无一命中冻结常量号(储委会/部委)。 / For manual verification of no hit frozen constant number (preservation committee/ministry).
//   - apply:先把待删行导出到 purge_orphan_backup_<...>.sql(删除唯一回滚保证), / - apply: First export the line to be deleted to purge_orphan_backup_<... >.sql (delete the unique rollback guarantee),
//     再逐省单事务级联删(accounts→docs→audit→gov|private→ids→subjects)。 / Then delete the accounts→docs→audit→gov|private→ids→subjects.
// 红线:绝不动 cid_number;绝不删空 town_code 行(已在扫描层白名单过滤);不碰号生成/链/省市码。 / Red line: never move cid_number; never delete the empty town_code line (it has been filtered in the white list of the scanning layer); do not touch the number to generate/chain/provincial city code.
pub(crate) fn run_purge_orphan_institutions(state: &AppState, dry_run: bool, backup_path: Option<&str>) {
    let orphans = state
        .db
        .scan_orphan_institutions()
        .unwrap_or_else(|e| panic!("purge-orphan-institutions scan failed: {e}"));

    if orphans.is_empty() {
        info!(
            dry_run,
            "purge-orphan-institutions: no orphan institutions found; nothing to do"
        );
        return;
    }

    // 打印孤儿清单(dry-run 与 apply 都先打,apply 时即删除前留痕)。 / Print the orphan list (dry-run and apply are typed first, and leave a mark before deleting when applying).
    for o in &orphans {
        info!(
            cid_number = %o.cid_number,
            kind = %o.kind,
            province_code = %o.province_code,
            city_code = %o.city_code,
            town_code = %o.town_code,
            town_name = %o.town_name,
            category = %o.category,
            institution_code = %o.institution_code,
            reason = "town (province_code,city_code,town_code) not found in china.sqlite (retired/reused town code)",
            "orphan institution"
        );
    }
    info!(
        dry_run,
        orphan_total = orphans.len(),
        "purge-orphan-institutions scan finished"
    );

    if dry_run {
        info!(
            "purge-orphan-institutions dry-run: no rows changed; review the list above (verify no frozen-constant cid e.g. reserve-committee/ministry is hit) then re-run with --apply to delete"
        );
        return;
    }

    // 按省分组 + 按 kind 拆 gov/private,供逐省事务级联删与备份导出复用。 / Group by province + divide gov/private by kind, for provincial transaction cascal deletion and backup export reuse.
    let mut gov_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut private_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut all_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for o in &orphans {
        all_by_province
            .entry(o.province_code.clone())
            .or_default()
            .push(o.cid_number.clone());
        match o.kind.as_str() {
            "PRIVATE" => private_by_province
                .entry(o.province_code.clone())
                .or_default()
                .push(o.cid_number.clone()),
            // PUBLIC 及其它(默认按公权机构 gov 表处理)。 / PUBLIC and others (defaultly handled according to the gov form of the public authority).
            _ => gov_by_province
                .entry(o.province_code.clone())
                .or_default()
                .push(o.cid_number.clone()),
        }
    }

    // 1. 删除前导出待删行(删除唯一回滚保证)。 / 1. Export the line to be deleted before deleting (delete the unique rollback guarantee).
    let resolved_backup = backup_path.map(str::to_string).unwrap_or_else(|| {
        format!(
            "purge_orphan_backup_{}.sql",
            Utc::now().format("%Y%m%d%H%M%S")
        )
    });
    state
        .db
        .export_orphan_backup(&all_by_province, &resolved_backup)
        .unwrap_or_else(|e| panic!("purge-orphan-institutions backup failed: {e}"));
    info!(
        backup = %resolved_backup,
        provinces = all_by_province.len(),
        orphan_total = orphans.len(),
        "purge-orphan-institutions backup written before delete"
    );

    // 2. 逐省单事务级联删(禁止跨省一条 SQL)。 / 2. Provincial single transaction casced deletion (cross-provincial one SQL is prohibited).
    let mut deleted_total: u64 = 0;
    for province in all_by_province.keys() {
        let gov_cids = gov_by_province.get(province).cloned().unwrap_or_default();
        let private_cids = private_by_province
            .get(province)
            .cloned()
            .unwrap_or_default();
        let deleted = state
            .db
            .delete_orphan_institutions_by_province(province, &gov_cids, &private_cids)
            .unwrap_or_else(|e| panic!("purge-orphan-institutions delete failed: {e}"));
        info!(
            province_code = %province,
            gov_deleted = gov_cids.len(),
            private_deleted = private_cids.len(),
            subjects_deleted = deleted,
            "purge-orphan-institutions province purged"
        );
        deleted_total += deleted;
    }
    warn!(
        orphan_total = orphans.len(),
        subjects_deleted = deleted_total,
        backup = %resolved_backup,
        "purge-orphan-institutions applied: orphan institutions removed (rollback only via backup file)"
    );
}


// 后台任务不继承 HTTP task-local；每个机构工作器携带固定的数据库连接。
async fn institution_workers(state: AppState) {
    use onpsql::institution::Application;
    let mut active = std::collections::BTreeSet::new();
    let modules = match state.modules.local_description() {
        Some(local) => match Application::from_module(&local.id) {
            Ok(app) => vec![app],
            Err(error) => { warn!(%error, "未知工作器模块"); return; }
        },
        None => vec![Application::Registry, Application::Courtyard, Application::Judicial, Application::Legislation,
                     Application::Public],
    };
    loop {
        for &module in &modules {
            let store = state.db.store.clone();
            match tokio::task::spawn_blocking(move || store.subjects(module)).await {
                Ok(Ok(cids)) => {
                    for cid in cids {
                        let job = (module.module(), cid.clone());
                        if active.contains(&job) { continue; }
                        let db = state.db.clone();
                        let key = cid.clone();
                        let Ok(Ok(db)) = tokio::task::spawn_blocking(move || db.worker_database(&key, module)).await else {
                            warn!("机构数据库工作器暂未就绪");
                            continue;
                        };
                        let mut scoped = state.clone();
                        scoped.db = db;
                        if let Some(local) = &scoped.modules.local {
                            let setup = scoped.clone();
                            let service = local.clone();
                            if !matches!(tokio::task::spawn_blocking(move || service.startup(&setup)).await, Ok(Ok(()))) {
                                warn!("模块主体初始化失败，稍后重试");
                                continue;
                            }
                            local.spawn_workers(&scoped);
                        } else {
                            // 全链目录和交易流只由联邦注册局工作器追赶。其余模块只刷新自身绑定。
                            if matches!(module, Application::Registry)
                                && cid == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID
                            {
                                let index = scoped.db.clone();
                                if !matches!(tokio::task::spawn_blocking(move || -> Result<(), String> {
                                    if !indexer::db::government::chain_projection_matches_current_head_blocking(&index)? {
                                        let report = indexer::db::government::sync_gov_chain_projection_blocking(&index)?;
                                        log_gov_projection_report("federal-registry", &report);
                                    }
                                    Ok(())
                                }).await, Ok(Ok(()))) {
                                    warn!("联邦注册局公开索引尚未就绪，稍后重试");
                                    continue;
                                }
                                tokio::spawn(indexer::indexer_worker(scoped.db.clone()));
                            }
                            tokio::spawn(indexer::bound_institution_projection_worker(scoped.db.clone()));
                            tokio::spawn(authentication::login::revoke_stale_admin_sessions_loop(
                                scoped.db.clone(),
                            ));
                        }
                        if !matches!(module, Application::CitizenPay) {
                            tokio::spawn(transactions::handler::recover_chain_sessions_loop(scoped));
                        }
                        active.insert(job);
                    }
                }
                Ok(Err(error)) => warn!(%error, "机构数据库工作器目录暂不可用"),
                Err(error) => warn!(%error, "无法获取主体模块数据库目录"),
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}
