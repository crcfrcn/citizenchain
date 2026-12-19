//! 按机构管理 Frappe 站点进程、证书和管理会话。

use crate::{Profile, Runtime, Site};
use axum::{
    Json,
    body::to_bytes,
    extract::Request,
    http::{
        StatusCode,
        header::{self, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE},
    },
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio::sync::Mutex;

pub type HttpError = (StatusCode, Json<Value>);
pub type Http<T> = Result<T, HttpError>;
pub fn fail(code: StatusCode, message: impl Into<String>) -> HttpError {
    (code, Json(json!({"message": message.into()})))
}

fn invalid(error: String) -> HttpError {
    fail(StatusCode::BAD_REQUEST, error)
}

struct Tenant {
    process: Site,
    client: reqwest::Client,
    origin: reqwest::Url,
    ready: bool,
}

pub struct Host {
    pub runtime: Runtime,
    pub store: onpsql::Store,
    profile: Profile,
    tenants: Mutex<BTreeMap<String, Arc<std::sync::Mutex<Tenant>>>>,
    sessions: Mutex<BTreeMap<String, (String, std::net::SocketAddr, String)>>,
}

impl Host {
    pub fn new(runtime: Runtime, store: onpsql::Store, profile: Profile) -> Self {
        Self {
            runtime,
            store,
            profile,
            tenants: Mutex::default(),
            sessions: Mutex::default(),
        }
    }

    pub fn verify(&self) -> Result<(), String> {
        for path in [
            self.runtime
                .resources
                .join("bench/sites/assets/assets.json"),
            self.runtime.scripts.join("runtime.py"),
        ] {
            let dir = private::Directory::open(path.parent().ok_or("应用资源路径无效")?, false)?;
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("应用资源名称无效")?;
            if dir.open_file(name)?.is_none() {
                return Err(format!("缺少应用资源 {name}"));
            }
        }
        Ok(())
    }

    pub async fn logout(&self, key: &str) {
        self.sessions.lock().await.remove(key);
    }

    pub async fn link(&self, cid: &str) -> Http<(reqwest::Client, reqwest::Url)> {
        let tenant = self.tenant(cid).await?;
        let unavailable = || fail(StatusCode::SERVICE_UNAVAILABLE, "应用站点不可用");
        let (client, origin, ready) = {
            let site = tenant.lock().map_err(|_| unavailable())?;
            (site.client.clone(), site.origin.clone(), site.ready)
        };
        if !ready {
            // 节点重启后员工也可能先连接。等 HTTPS 站点就绪再验证员工密码。
            let asset = origin
                .join("assets/assets.json")
                .map_err(|_| unavailable())?;
            let deadline = tokio::time::Instant::now() + Duration::from_secs(600);
            loop {
                if client
                    .get(asset.clone())
                    .timeout(Duration::from_secs(4))
                    .send()
                    .await
                    .is_ok_and(|response| response.status().is_success())
                {
                    tenant.lock().map_err(|_| unavailable())?.ready = true;
                    break;
                }
                if tokio::time::Instant::now() >= deadline
                    || tenant
                        .lock()
                        .map_err(|_| unavailable())?
                        .process
                        .exited()
                        .map_err(invalid)?
                {
                    return Err(unavailable());
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
        Ok((client, origin))
    }
}

impl Host {
    async fn tenant(&self, cid: &str) -> Http<Arc<std::sync::Mutex<Tenant>>> {
        let mut tenants = self.tenants.lock().await;
        if let Some(tenant) = tenants.get(cid) {
            if !tenant
                .lock()
                .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "应用进程状态不可用"))?
                .process
                .exited()
                .map_err(invalid)?
            {
                return Ok(tenant.clone());
            }
        }
        tenants.remove(cid);
        let runtime = self.runtime.clone();
        let store = self.store.clone();
        let name = cid.to_owned();
        let profile = self.profile;
        let process = tokio::task::spawn_blocking(move || runtime.start(&store, &name, profile))
            .await
            .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "无法启动应用站点"))?
            .map_err(invalid)?;
        let mut origin = self.runtime.origin.clone();
        origin
            .set_port(Some(process.address.port()))
            .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "站点端口无效"))?;
        // 回环站点使用宿主交付的同一证书，仍做 TLS 域名验证。
        let pem = std::fs::read(&self.runtime.certificate)
            .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "应用站点证书不可读"))?;
        let identity = reqwest::Certificate::from_pem(&pem)
            .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "应用站点证书无效"))?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .add_root_certificate(identity)
            .redirect(reqwest::redirect::Policy::none())
            .resolve(
                origin
                    .host_str()
                    .ok_or_else(|| fail(StatusCode::INTERNAL_SERVER_ERROR, "站点域名无效"))?,
                process.address,
            )
            // Frappe 首次生成工作台会话与页面缓存需要更长的本地响应时间。
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(75))
            .build()
            .map_err(|_| {
                fail(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "无法建立站点 HTTPS 客户端",
                )
            })?;
        let tenant = Arc::new(std::sync::Mutex::new(Tenant {
            process,
            client,
            origin,
            ready: false,
        }));
        tenants.insert(cid.to_owned(), tenant.clone());
        Ok(tenant)
    }
}

impl Host {
    pub async fn admin(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
        let tenant = self.tenant(cid).await?;
        let (client, origin, password, address) = {
            let tenant = tenant
                .lock()
                .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "应用站点不可用"))?;
            (
                tenant.client.clone(),
                tenant.origin.clone(),
                tenant.process.login_password().to_owned(),
                tenant.process.address,
            )
        };
        let existing = self
            .sessions
            .lock()
            .await
            .get(key)
            .filter(|(owner, saved, _)| owner == cid && *saved == address)
            .map(|(_, _, sid)| sid.clone());
        let sid = if let Some(sid) = existing {
            sid
        } else {
            let mut result = None;
            // 首次开库需要装入模块依赖，之后可复用机构站点。
            let deadline = tokio::time::Instant::now() + Duration::from_secs(600);
            while tokio::time::Instant::now() < deadline {
                if let Ok(sid) = crate::login(&client, &origin, &password).await {
                    tenant
                        .lock()
                        .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "应用站点不可用"))?
                        .ready = true;
                    result = Some(sid);
                    break;
                }
                if tenant
                    .lock()
                    .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "应用站点不可用"))?
                    .process
                    .exited()
                    .map_err(invalid)?
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            let sid = result
                .ok_or_else(|| fail(StatusCode::SERVICE_UNAVAILABLE, "应用站点启动或登录失败"))?;
            self.sessions
                .lock()
                .await
                .insert(key.to_owned(), (cid.to_owned(), address, sid.clone()));
            sid
        };
        forward(&client, &origin, &self.runtime.origin, Some(&sid), request).await
    }
}

pub async fn forward(
    client: &reqwest::Client,
    origin: &reqwest::Url,
    public: &reqwest::Url,
    sid: Option<&str>,
    request: Request,
) -> Http<Response> {
    let (parts, body) = request.into_parts();
    let mut target = origin.clone();
    target.set_path(parts.uri.path());
    target.set_query(parts.uri.query());
    let bytes = to_bytes(body, 16 * 1024 * 1024)
        .await
        .map_err(|_| fail(StatusCode::PAYLOAD_TOO_LARGE, "请求过大"))?;
    let mut headers = parts.headers;
    for name in [
        HOST,
        COOKIE,
        ORIGIN,
        header::CONNECTION,
        header::CONTENT_LENGTH,
        header::TRANSFER_ENCODING,
        header::AUTHORIZATION,
        header::UPGRADE,
        header::REFERER,
        header::ACCEPT_ENCODING,
    ] {
        headers.remove(name);
    }
    for field in [
        "x-frappe-site-name",
        "x-forwarded-host",
        "x-forwarded-proto",
        "x-forwarded-for",
        "forwarded",
        "x-frappe-token",
    ] {
        headers.remove(field);
    }
    let authority = public.authority();
    let mut call = client
        .request(parts.method, target)
        .headers(headers)
        .header("x-forwarded-host", authority)
        .header("x-forwarded-proto", "https")
        .header(ORIGIN, public.origin().ascii_serialization())
        .body(bytes);
    if let Some(sid) = sid {
        call = call.header(COOKIE, sid);
    }
    let upstream = call
        .send()
        .await
        .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用站点未响应"))?;
    let status = upstream.status();
    let mut headers = upstream.headers().clone();
    for name in [
        SET_COOKIE,
        header::CONNECTION,
        header::TRANSFER_ENCODING,
        header::UPGRADE,
    ] {
        headers.remove(name);
    }
    if let Some(mut redirect) = headers
        .get(LOCATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|location| reqwest::Url::parse(location).ok())
        .filter(|redirect| redirect.origin() == origin.origin())
    {
        redirect
            .set_host(public.host_str())
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用跳转地址无效"))?;
        redirect
            .set_port(public.port())
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用跳转端口无效"))?;
        headers.insert(
            LOCATION,
            redirect
                .as_str()
                .parse()
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用跳转地址无效"))?,
        );
    }
    let body = upstream
        .bytes()
        .await
        .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用响应读取失败"))?;
    Ok((status, headers, body).into_response())
}
