//! 只装载随节点打包的模块和受保护的服务配置。

use crate::web::{Http, fail};
use axum::{extract::Request, http::StatusCode, response::Response};
use serde_json::Value;
use std::{
    future::Future,
    io::Read,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
};

pub(crate) const CITIZENPAY_MANIFEST: &str = "/api/onapp/citizenpay-manifest";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub url: String,
}

pub struct Config {
    pub module: Module,
    pub origin: reqwest::Url,
    pub assets: PathBuf,
    pub scripts: PathBuf,
    pub runtime: PathBuf,
    pub data: PathBuf,
    pub certificate: PathBuf,
    pub key: PathBuf,
    pub listen: SocketAddr,
}

pub(crate) fn manifest(resources: &Path) -> Result<Vec<Module>, String> {
    let raw = std::fs::read(resources.join("modules.json"))
        .map_err(|error| format!("无法读取应用安装清单: {error}"))?;
    serde_json::from_slice(&raw).map_err(|error| error.to_string())
}

impl Config {
    pub fn load(resources: &Path, data: &Path, id: &str) -> Result<Self, String> {
        if id.is_empty()
            || id == "."
            || id == ".."
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err("应用模块编号无效".into());
        }
        let mut matching = manifest(resources)?.into_iter().filter(|module| module.id == id);
        let module = matching.next().ok_or("找不到指定应用模块")?;
        if matching.next().is_some()
            || module.name.trim().is_empty()
            || module.icon != if id == "offbank" { "bank.svg".to_owned() } else { format!("{id}.png") }
        {
            return Err("应用安装清单无效".into());
        }
        let origin = reqwest::Url::parse(&module.url).map_err(|error| error.to_string())?;
        if origin.scheme() != "https"
            || origin.host_str().is_none()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.query().is_some()
            || origin.fragment().is_some()
            || origin.path() != "/"
        {
            return Err("模块入口必须是独立 HTTPS 域名".into());
        }
        let module_root = resources.join("modules").join(id);
        let data = data.join(id);
        let tls = data.join("tls");
        let port = origin
            .port_or_known_default()
            .ok_or("模块 HTTPS 端口无效")?;
        let listen = listener(&data, port)?;
        // 管理工作台只接受本机入口转发，禁止脱离局域网访问控制直接监听公网。
        if id=="offbank" && !listen.ip().is_loopback() {return Err("清算行管理端必须使用节点局域网入口".into());}
        Ok(Self {
            module,
            origin,
            data,
            assets: if id=="offbank" { module_root.join("frontend") } else {resources.join("frontend")},
            runtime: module_root.join("runtime"),
            scripts: module_root.join("scripts"),
            certificate: tls.join("cert.pem"),
            key: tls.join("key.pem"),
            listen,
        })
    }

    #[cfg(feature = "tuyutour")]
    pub fn tour(&self) -> tuyutour::host::Runtime {
        tuyutour::host::Runtime {
            resources: self.runtime.clone(),
            data: self.data.join("sites"),
            origin: self.origin.clone(),
            certificate: self.certificate.clone(),
            key: self.key.clone(),
        }
    }

    #[cfg(feature = "tuyuticket")]
    pub fn ticket(&self) -> tuyuticket::host::Runtime {
        tuyuticket::host::Runtime {
            resources: self.runtime.clone(),
            data: self.data.join("sites"),
            origin: self.origin.clone(),
        }
    }

    pub fn frappe(&self) -> frappehost::Runtime {
        frappehost::Runtime {
            resources: self.runtime.clone(),
            scripts: self.scripts.clone(),
            data: self.data.join("sites"),
            origin: self.origin.clone(),
            certificate: self.certificate.clone(),
            key: self.key.clone(),
        }
    }

    pub fn verify_files(&self) -> Result<(), String> {
        let mut required = vec![(self.assets.join("index.html"), "登录页面")];
        if self.listen.port() != 0 {
            required.extend([
                (self.certificate.clone(), "模块公信证书 cert.pem"),
                (self.key.clone(), "模块私钥 key.pem"),
            ]);
        }
        for (path, label) in required {
            let leaf = path
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or("模块文件无效")?;
            let directory =
                private::Directory::open(path.parent().ok_or("模块资源路径无效")?, false)
                    .map_err(|error| format!("{label}不可用: {error}"))?;
            if directory.open_file(leaf)?.is_none() {
                return Err(format!("缺少{label}"));
            }
        }
        Ok(())
    }
}

fn listener(data: &Path, public_port: u16) -> Result<SocketAddr, String> {
    if std::env::var_os("ONAPP_INGRESS").is_some() {
        return Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)));
    }
    if !data.join("listen").exists() {
        return Ok(SocketAddr::from((Ipv4Addr::UNSPECIFIED, public_port)));
    }
    // 外部 HTTPS 由节点转到内部 TLS 监听。模块仍在自己的监听端终止 TLS。
    let directory = private::Directory::open(data, false)?;
    let file = directory.open_file("listen")?.ok_or("模块监听配置已移除")?;
    let mut text = String::new();
    file.take(64)
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    let address = text
        .trim()
        .parse::<SocketAddr>()
        .map_err(|_| "模块转发监听地址无效")?;
    if text.len() >= 64 || address.ip() != Ipv4Addr::LOCALHOST || address.port() < 1024 {
        return Err("模块转发监听必须使用本机回环地址和普通端口".into());
    }
    Ok(address)
}

pub(crate) type Operation<'a, T> = Pin<Box<dyn Future<Output = Http<T>> + Send + 'a>>;

/// 宿主交付已经核验的机构和会话。业务入口、岗位与请求解释由模块提供。
pub(crate) trait Backend: Send + Sync {
    fn verify(&self) -> Result<(), String>;
    fn workbench(&self) -> &'static str;
    fn links(&self) -> &[(&'static str, &'static str)] {
        &[]
    }
    fn application_api(&self, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(crate::web::fail(StatusCode::NOT_FOUND, "应用接口不存在")) })
    }
    fn upstream_logout(&self, _path: &str) -> bool {
        false
    }
    fn staff_labels(&self) -> Value;
    fn valid_employee(&self, name: &str) -> bool;
    fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool>;
    fn admin<'a>(&'a self, cid: &'a str, key: &'a str, request: Request)
    -> Operation<'a, Response>;
    fn public(&self, origin: reqwest::Url, request: Request) -> Operation<'_, Response>;
    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
    fn employee<'a>(
        &'a self,
        cid: &'a str,
        name: &'a str,
        password: &'a str,
    ) -> Operation<'a, Arc<dyn Employee>>;
}

pub(crate) struct Reply {
    pub status: u16,
    pub body: String,
}

pub(crate) trait Employee: Send + Sync {
    fn call(&self, request: Value) -> Operation<'_, Reply>;
}

pub(crate) const WORKSPACE: &str = "/workbench";

pub(crate) fn supports(id: &str) -> bool {
    match id {
        "personal" => cfg!(feature = "personal"),
        "private" => cfg!(feature = "private"),
        "offbank" => cfg!(feature = "offbank"),
        "tuyufood" => cfg!(feature = "tuyufood"),
        "tuyuhotel" => cfg!(feature = "tuyuhotel"),
        "tuyuticket" => cfg!(feature = "tuyuticket"),
        "tuyutour" => cfg!(feature = "tuyutour"),
        "tuyufactory" => cfg!(feature = "tuyufactory"),
        _ => false,
    }
}

pub(crate) fn is_workspace(id: &str) -> bool {
    supports(id) && matches!(id, "personal" | "private" | "offbank")
}

/// 新模块在这里登记工厂，共用宿主和员工路由直接调用同一接口。
pub(crate) fn backend(config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
    match config.module.id.as_str() {
        #[cfg(feature = "offbank")]
        onapp_offbank::ID => {
            if config.module.url!=onapp_offbank::ORIGIN {return Err("清算行管理域名错误".into());}
            let cid=std::env::var("ONAPP_OFFBANK_CID").map_err(|_|"未交付本机清算行")?;
            Ok(Arc::new(onapp_offbank::Workspace::new(store.clone(),cid)?))
        }
        #[cfg(feature = "private")]
        onapp_private::ID => Workspace::new(config, store, nodeon::ApplicationAudience::Private),
        #[cfg(feature = "personal")]
        crate::personal::ID => Workspace::new(config, store, nodeon::ApplicationAudience::Personal),
        #[cfg(feature = "tuyufood")]
        "tuyufood" => Ok(Arc::new(tuyufood::host::Host::new(config.frappe(), store.clone()))),
        #[cfg(feature = "tuyufactory")]
        "tuyufactory" => Ok(Arc::new(tuyufactory::host::Host::new(config.frappe(), store.clone()))),
        #[cfg(feature = "tuyuhotel")]
        "tuyuhotel" => Ok(Arc::new(tuyuhotel::host::Host::new(config.frappe(), store.clone()))),
        #[cfg(feature = "tuyuticket")]
        "tuyuticket" => Ok(Arc::new(tuyuticket::host::Host::new(
            config.ticket(),
            store.clone(),
        ))),
        #[cfg(feature = "tuyutour")]
        "tuyutour" => Ok(Arc::new(tuyutour::host::Host::new(
            config.tour(),
            store.clone(),
        ))),
        _ => Err("该应用没有安装可启动的宿主".into()),
    }
}

#[cfg(any(feature = "private", feature = "personal"))]
struct Workspace {
    router: axum::Router,
    payments: reqwest::Client,
    pay_url: reqwest::Url,
    audience: nodeon::ApplicationAudience,
}

#[cfg(any(feature = "private", feature = "personal"))]
impl Workspace {
    fn new(config: &Config, store: &onpsql::Store, audience: nodeon::ApplicationAudience)
        -> Result<Arc<dyn Backend>, String>
    {
        if config.origin.origin().ascii_serialization() != audience.origin() {
            return Err("工作台 HTTPS 地址与业务服务合同不符".into());
        }
        let state = nodeon::application_state(store.clone())?;
        let router = match audience {
            #[cfg(feature = "personal")]
            nodeon::ApplicationAudience::Personal => crate::personal::router(state),
            #[cfg(feature = "private")]
            nodeon::ApplicationAudience::Private => onapp_private::router(state),
            #[allow(unreachable_patterns)]
            _ => return Err("工作台未安装".into()),
        };
        let payments = reqwest::Client::builder().no_proxy()
            .redirect(reqwest::redirect::Policy::none()).build().map_err(|error| error.to_string())?;
        let pay_url = reqwest::Url::parse(&nodeon::platform_url()).map_err(|error| error.to_string())?;
        Ok(Arc::new(Self { router, payments, pay_url, audience }))
    }

    async fn request(&self, mut request: Request) -> Http<Response> {
        use axum::{body::{Body, to_bytes}, http::header, response::IntoResponse};
        use tower::ServiceExt;

        let path = request.uri().path();
        let method = request.method().as_str();
        let payment = path.starts_with("/api/citizenpay/");
        let manifest = method == "GET" && path == CITIZENPAY_MANIFEST;
        let asset = method == "GET" && matches!(path, "/modules/citizenpay/module.js" | "/modules/citizenpay/module.css");
        let allowed = if manifest || asset {
            true
        } else if payment {
            self.audience.allows_citizenpay(method, path)
        } else {
            match self.audience {
                #[cfg(feature = "personal")]
                nodeon::ApplicationAudience::Personal => crate::personal::allows(method, path),
                #[cfg(feature = "private")]
                nodeon::ApplicationAudience::Private => onapp_private::allows(method, path),
                #[allow(unreachable_patterns)]
                _ => false,
            }
        };
        if !allowed {
            return Err(crate::web::fail(StatusCode::NOT_FOUND, "应用接口不存在"));
        }
        let origin = header::HeaderValue::from_static(self.audience.origin());
        request.headers_mut().insert(header::ORIGIN, origin);
        if !payment && !manifest && !asset {
            return Ok(match self.router.clone().oneshot(request).await {
                Ok(response) => response,
                Err(never) => match never {},
            });
        }

        // 公民付继续由现有共享模块处理。仅交付该公开接口需要的会话和授权头。
        let (parts, body) = request.into_parts();
        let mut url = self.pay_url.clone();
        url.set_path(if manifest { "/api/health" } else { parts.uri.path() });
        url.set_query(parts.uri.query());
        let mut outbound = self.payments.request(parts.method, url);
        for name in ["origin", "authorization", "content-type", "accept", "x-passkey-assertion", "x-cid-security-grant"] {
            if payment && let Some(value) = parts.headers.get(name) {
                outbound = outbound.header(name, value);
            }
        }
        let body = to_bytes(body, 2 * 1024 * 1024).await
            .map_err(|_| crate::web::fail(StatusCode::PAYLOAD_TOO_LARGE, "公民付请求过大"))?;
        let upstream = outbound.body(body).send().await
            .map_err(|_| crate::web::fail(StatusCode::BAD_GATEWAY, "公民付服务暂不可用"))?;
        let status = upstream.status();
        let content_type = upstream.headers().get(header::CONTENT_TYPE).cloned();
        let body = upstream.bytes().await
            .map_err(|_| crate::web::fail(StatusCode::BAD_GATEWAY, "公民付响应读取失败"))?;
        if manifest && status.is_success() {
            let mut data: Value = serde_json::from_slice(&body)
                .map_err(|_| crate::web::fail(StatusCode::BAD_GATEWAY, "公民付清单无效"))?;
            let modules = data["data"]["modules"].as_array_mut()
                .ok_or_else(|| crate::web::fail(StatusCode::BAD_GATEWAY, "公民付清单缺失"))?;
            modules.retain(|item| item["id"] == "citizenpay");
            return Ok(([(header::CACHE_CONTROL, "no-store")], axum::Json(data)).into_response());
        }
        let mut response = (status, Body::from(body)).into_response();
        if let Some(content_type) = content_type {
            response.headers_mut().insert(header::CONTENT_TYPE, content_type);
        }
        response.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
        response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, header::HeaderValue::from_static("nosniff"));
        Ok(response)
    }
}

#[cfg(any(feature = "private", feature = "personal"))]
impl Backend for Workspace {
    fn verify(&self) -> Result<(), String> { Ok(()) }
    fn workbench(&self) -> &'static str { WORKSPACE }
    fn staff_labels(&self) -> Value { Value::Null }
    fn valid_employee(&self, _: &str) -> bool { false }
    fn authorize(&self, _: &Value, _: bool) -> Http<bool> { Ok(false) }
    fn application_api(&self, request: Request) -> Operation<'_, Response> {
        Box::pin(async move { self.request(request).await })
    }
    fn admin<'a>(&'a self, _: &'a str, _: &'a str, _: Request) -> Operation<'a, Response> {
        Box::pin(async { Err(crate::web::fail(StatusCode::NOT_FOUND, "应用接口不存在")) })
    }
    fn public(&self, _: reqwest::Url, _: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(crate::web::fail(StatusCode::NOT_FOUND, "应用入口不存在")) })
    }
    fn logout<'a>(&'a self, _: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async {})
    }
    fn employee<'a>(&'a self, _: &'a str, _: &'a str, _: &'a str) -> Operation<'a, Arc<dyn Employee>> {
        Box::pin(async { Err(crate::web::fail(StatusCode::NOT_FOUND, "应用接口不存在")) })
    }
}

// 工作台只向宿主登记独立同源 API，不接通普通商户、员工设备和其他应用的代理。
#[cfg(feature="offbank")]
impl Backend for onapp_offbank::Workspace {
    fn verify(&self) -> Result<(),String> { Ok(()) }
    fn workbench(&self) -> &'static str { WORKSPACE }
    fn staff_labels(&self) -> Value { Value::Null }
    fn valid_employee(&self,_:&str)->bool { false }
    fn authorize(&self,_:&Value,_:bool)->Http<bool>{Ok(false)}
    fn application_api(&self,request:Request)->Operation<'_,Response>{
        Box::pin(async move {Ok(self.handle(request).await)})
    }
    fn admin<'a>(&'a self,_:&'a str,_:&'a str,_:Request)->Operation<'a,Response>{
        Box::pin(async{Err(fail(StatusCode::NOT_FOUND,"无此工作台入口"))})
    }
    fn public(&self,_:reqwest::Url,_:Request)->Operation<'_,Response>{
        Box::pin(async{Err(fail(StatusCode::NOT_FOUND,"访问域名无效"))})
    }
    fn logout<'a>(&'a self,_:&'a str)->Pin<Box<dyn Future<Output=()>+Send+'a>>{Box::pin(async{})}
    fn employee<'a>(&'a self,_:&'a str,_:&'a str,_:&'a str)->Operation<'a,Arc<dyn Employee>>{
        Box::pin(async{Err(fail(StatusCode::NOT_FOUND,"无此工作台入口"))})
    }
}

#[cfg(feature = "tuyufactory")]
impl Backend for tuyufactory::host::Host {
    fn verify(&self) -> Result<(), String> {
        self.verify()
    }

    fn workbench(&self) -> &'static str {
        tuyufactory::host::WORKBENCH
    }

    fn staff_labels(&self) -> Value {
        tuyufactory::staff::labels()
    }

    fn valid_employee(&self, name: &str) -> bool {
        tuyufactory::staff::valid_employee(name)
    }

    fn authorize(&self, payload: &Value, _can_charge: bool) -> Http<bool> {
        tuyufactory::staff::authorize(payload)
    }

    fn upstream_logout(&self, path: &str) -> bool {
        path == "/api/method/logout"
    }

    fn admin<'a>(
        &'a self,
        cid: &'a str,
        key: &'a str,
        request: Request,
    ) -> Operation<'a, Response> {
        Box::pin(self.admin(cid, key, request))
    }

    fn public(&self, _origin: reqwest::Url, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "此模块没有公开入口")) })
    }

    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.logout(key))
    }

    fn employee<'a>(
        &'a self,
        cid: &'a str,
        name: &'a str,
        password: &'a str,
    ) -> Operation<'a, Arc<dyn Employee>> {
        Box::pin(async move {
            Ok(Arc::new(self.employee(cid, name, password).await?) as Arc<dyn Employee>)
        })
    }
}

#[cfg(feature = "tuyufactory")]
impl Employee for tuyufactory::staff::Employee {
    fn call(&self, request: Value) -> Operation<'_, Reply> {
        Box::pin(async move {
            let call = serde_json::from_value(request)
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "厂家业务请求参数无效"))?;
            let reply = self.perform(call).await?;
            Ok(Reply { status: reply.status, body: reply.body })
        })
    }
}

#[cfg(feature = "tuyufood")]
impl Backend for tuyufood::host::Host {
    fn verify(&self) -> Result<(), String> {
        self.verify()
    }
    fn workbench(&self) -> &'static str {
        tuyufood::host::WORKBENCH
    }
    fn links(&self) -> &[(&'static str, &'static str)] {
        tuyufood::host::LINKS
    }
    fn staff_labels(&self) -> Value {
        tuyufood::staff::labels()
    }
    fn valid_employee(&self, name: &str) -> bool {
        tuyufood::staff::valid_employee(name)
    }
    fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
        tuyufood::staff::authorize(payload, can_charge)
    }

    fn admin<'a>(
        &'a self,
        cid: &'a str,
        key: &'a str,
        request: Request,
    ) -> Operation<'a, Response> {
        Box::pin(self.admin(cid, key, request))
    }

    fn public(&self, origin: reqwest::Url, request: Request) -> Operation<'_, Response> {
        Box::pin(self.public(origin, request))
    }

    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.logout(key))
    }

    fn employee<'a>(
        &'a self,
        cid: &'a str,
        name: &'a str,
        password: &'a str,
    ) -> Operation<'a, Arc<dyn Employee>> {
        Box::pin(async move {
            Ok(Arc::new(self.staff_employee(cid, name, password).await?) as Arc<dyn Employee>)
        })
    }
}

#[cfg(feature = "tuyufood")]
impl Employee for tuyufood::staff::Employee {
    fn call(&self, request: Value) -> Operation<'_, Reply> {
        Box::pin(async move {
            let input = serde_json::from_value(request)
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "业务请求参数无效"))?;
            let reply = self
                .perform(input)
                .await
                .map_err(|error| fail(StatusCode::BAD_GATEWAY, error))?;
            Ok(Reply {
                status: reply.status,
                body: reply.body,
            })
        })
    }
}

#[cfg(feature = "tuyuhotel")]
impl Backend for tuyuhotel::host::Host {
    fn verify(&self) -> Result<(), String> {
        self.verify()
    }

    fn workbench(&self) -> &'static str {
        tuyuhotel::host::WORKBENCH
    }

    fn staff_labels(&self) -> Value {
        tuyuhotel::host::labels()
    }

    fn valid_employee(&self, name: &str) -> bool {
        tuyuhotel::staff::valid_employee(name)
    }

    fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
        tuyuhotel::staff::authorize(payload, can_charge)
    }

    fn admin<'a>(
        &'a self,
        cid: &'a str,
        key: &'a str,
        request: Request,
    ) -> Operation<'a, Response> {
        Box::pin(self.admin(cid, key, request))
    }

    fn public(&self, _origin: reqwest::Url, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "此模块没有公开入口")) })
    }

    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.logout(key))
    }

    fn employee<'a>(
        &'a self,
        cid: &'a str,
        name: &'a str,
        password: &'a str,
    ) -> Operation<'a, Arc<dyn Employee>> {
        Box::pin(async move {
            Ok(Arc::new(self.employee(cid, name, password).await?) as Arc<dyn Employee>)
        })
    }
}

#[cfg(feature = "tuyuhotel")]
impl Employee for tuyuhotel::staff::Employee {
    fn call(&self, request: Value) -> Operation<'_, Reply> {
        Box::pin(async move {
            let input = serde_json::from_value(request)
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "业务请求参数无效"))?;
            let reply = self.perform(input).await?;
            Ok(Reply {
                status: reply.status,
                body: reply.body,
            })
        })
    }
}

#[cfg(feature = "tuyuticket")]
impl Backend for tuyuticket::host::Host {
    fn verify(&self) -> Result<(), String> {
        self.verify()
    }

    fn workbench(&self) -> &'static str {
        tuyuticket::host::WORKBENCH
    }

    fn upstream_logout(&self, path: &str) -> bool {
        path == "/api/auth/logout"
    }

    fn staff_labels(&self) -> Value {
        tuyuticket::host::labels()
    }

    fn valid_employee(&self, name: &str) -> bool {
        tuyuticket::staff::valid_employee(name)
    }

    fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
        tuyuticket::staff::authorize(payload, can_charge)
    }

    fn admin<'a>(
        &'a self,
        cid: &'a str,
        key: &'a str,
        request: Request,
    ) -> Operation<'a, Response> {
        Box::pin(self.admin(cid, key, request))
    }

    fn public(&self, _origin: reqwest::Url, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "此模块没有公开入口")) })
    }

    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.logout(key))
    }

    fn employee<'a>(
        &'a self,
        cid: &'a str,
        name: &'a str,
        password: &'a str,
    ) -> Operation<'a, Arc<dyn Employee>> {
        Box::pin(async move {
            Ok(Arc::new(self.employee(cid, name, password).await?) as Arc<dyn Employee>)
        })
    }
}

#[cfg(feature = "tuyuticket")]
impl Employee for tuyuticket::staff::Employee {
    fn call(&self, request: Value) -> Operation<'_, Reply> {
        Box::pin(async move {
            let call = serde_json::from_value(request)
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "业务请求参数无效"))?;
            let reply = self.perform(call).await?;
            Ok(Reply {
                status: reply.status,
                body: reply.body,
            })
        })
    }
}

#[cfg(feature = "tuyutour")]
impl Backend for tuyutour::host::Host {
    fn verify(&self) -> Result<(), String> {
        self.verify()
    }

    fn workbench(&self) -> &'static str {
        tuyutour::host::WORKBENCH
    }

    fn upstream_logout(&self, path: &str) -> bool {
        path == "/api/auth/sign-out"
    }

    fn staff_labels(&self) -> Value {
        tuyutour::host::labels()
    }

    fn valid_employee(&self, name: &str) -> bool {
        tuyutour::staff::valid_employee(name)
    }

    fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
        tuyutour::staff::authorize(payload, can_charge)
    }

    fn admin<'a>(
        &'a self,
        cid: &'a str,
        key: &'a str,
        request: Request,
    ) -> Operation<'a, Response> {
        Box::pin(self.admin(cid, key, request))
    }

    fn public(&self, _origin: reqwest::Url, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "此模块没有公开入口")) })
    }

    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.logout(key))
    }

    fn employee<'a>(
        &'a self,
        cid: &'a str,
        name: &'a str,
        password: &'a str,
    ) -> Operation<'a, Arc<dyn Employee>> {
        Box::pin(async move {
            Ok(Arc::new(self.employee(cid, name, password).await?) as Arc<dyn Employee>)
        })
    }
}

#[cfg(feature = "tuyutour")]
impl Employee for tuyutour::staff::Employee {
    fn call(&self, request: Value) -> Operation<'_, Reply> {
        Box::pin(async move {
            let call = serde_json::from_value(request)
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "业务请求参数无效"))?;
            let reply = self.perform(call).await?;
            Ok(Reply {
                status: reply.status,
                body: reply.body,
            })
        })
    }
}


#[cfg(all(test, feature = "all"))]
mod workspace_tests {
    use super::Workspace;
    use axum::http::StatusCode;
    use reqwest::Client;

    #[tokio::test]
    async fn workspace_keeps_institution_routes_local_and_forwards_only_citizenpay() {
        use axum::{Router, body::{Body, to_bytes}, extract::{Path, Request}, http::header, routing::get};
        use std::net::{Ipv4Addr, TcpListener};
        use tower::ServiceExt;

        let _ = rustls::crypto::ring::default_provider().install_default();
        let certificate = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let pem = certificate.cert.pem();
        let bind = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        bind.set_nonblocking(true).unwrap();
        let address = bind.local_addr().unwrap();
        let router = Router::new().route("/api/citizenpay/receipts", get(|request: Request| async move {
            let origin = request.headers()[header::ORIGIN].to_str().unwrap();
            let token = &request.headers()[header::AUTHORIZATION];
            match nodeon::ApplicationAudience::from_origin(origin).unwrap() {
                nodeon::ApplicationAudience::Private => assert_eq!(token, "Bearer private-app.fixture"),
                nodeon::ApplicationAudience::Personal => assert_eq!(token, "Bearer personal-app.fixture"),
            }
            assert_eq!(request.uri().query(), Some("after=one"));
            assert!(!request.headers().contains_key(header::COOKIE));
            axum::Json(serde_json::json!({"code":0,"data":["shared-receipt"]}))
        }))
            .route("/api/health", get(|request: Request| async move {
                assert!(!request.headers().contains_key(header::AUTHORIZATION));
                axum::Json(serde_json::json!({"code":0,"data":{"modules":[
                    {"id":"registry","version":"1.0.0"},{"id":"citizenpay","version":"1.0.1"}
                ]}}))
            }))
            .route("/modules/citizenpay/module.js", get(|request: Request| async move {
                assert_eq!(request.uri().query(), Some("v=fixture"));
                assert!(!request.headers().contains_key(header::COOKIE));
                ([(header::CONTENT_TYPE,"text/javascript")], "new module")
            }));
        let handle = axum_server::Handle::new();
        let tls = axum_server::tls_rustls::RustlsConfig::from_pem(
            pem.as_bytes().to_vec(), certificate.key_pair.serialize_pem().into_bytes(),
        ).await.unwrap();
        let server = tokio::spawn(axum_server::from_tcp_rustls(bind, tls).unwrap()
            .handle(handle.clone()).serve(router.into_make_service()));
        handle.listening().await.unwrap();
        let payments = Client::builder().no_proxy()
            .resolve("localhost", address).redirect(reqwest::redirect::Policy::none())
            .add_root_certificate(reqwest::Certificate::from_pem(pem.as_bytes()).unwrap()).build().unwrap();
        let mut workspace = Workspace { router: Router::new(), payments,
            pay_url: format!("https://localhost:{}/", address.port()).parse().unwrap(),
            audience: nodeon::ApplicationAudience::Private };
        for (audience, token) in [
            (nodeon::ApplicationAudience::Private, "Bearer private-app.fixture"),
            (nodeon::ApplicationAudience::Personal, "Bearer personal-app.fixture"),
        ] {
            workspace.audience = audience;
            let request = Request::builder()
                .uri("/api/citizenpay/receipts?after=one")
                .header(header::AUTHORIZATION, token)
                .header(header::COOKIE, "unrelated=fixture")
                .body(Body::empty())
                .unwrap();
            let response = workspace.request(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let payload = to_bytes(response.into_body(), 1024).await.unwrap();
            let result: serde_json::Value = serde_json::from_slice(&payload).unwrap();
            assert_eq!(result["data"][0], "shared-receipt");

            let id = match audience {
                nodeon::ApplicationAudience::Private => "private",
                nodeon::ApplicationAudience::Personal => "personal",
            };
            let origin: reqwest::Url = audience.origin().parse().unwrap();
            let host = origin.host_str().unwrap().to_owned();
            let config = super::Config {
                module: super::Module { id: id.into(), name: id.into(), icon: String::new(), url: origin.to_string() },
                origin,
                assets: Default::default(), scripts: Default::default(), runtime: Default::default(),
                data: Default::default(), certificate: Default::default(), key: Default::default(), listen: address,
            };
            let auth = crate::session::Auth {
                store: onpsql::Store::empty(), genesis: [7; 32],
                module_id: id.into(), origin: audience.origin().into(),
            };
            let institution_paths = ["accounts", "account-operations", "governance"];
            const CID: &str = "GZ018-SFGYR-201206100-2026";
            // 经过外层真实宿主与内层单 CID 提取器，隔离链和业务数据。
            let inner = institution_paths.into_iter().fold(Router::new(), |router, path| {
                router.route(&format!("/api/institutions/{{cid}}/{path}"),
                    get(|Path(cid): Path<String>| async move { cid }))
            });
            let backend = std::sync::Arc::new(Workspace {
                router: inner, payments: workspace.payments.clone(),
                pay_url: workspace.pay_url.clone(), audience,
            });
            let app = crate::web::router(crate::web::App::new(config, auth, backend));
            for path in institution_paths {
                let request = Request::get(format!("/api/institutions/{CID}/{path}"))
                    .header(header::HOST, &host).header(header::AUTHORIZATION, token)
                    .body(Body::empty()).unwrap();
                let response = app.clone().oneshot(request).await.unwrap();
                if id == "private" {
                    assert_eq!(response.status(), StatusCode::OK, "{path}");
                    assert_eq!(to_bytes(response.into_body(), 1024).await.unwrap(), CID);
                } else {
                    assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
                }
            }
            for (path, expected) in [
                (super::CITIZENPAY_MANIFEST, StatusCode::OK),
                ("/api/onapp/unknown", StatusCode::NOT_FOUND),
            ] {
                let req = Request::get(path).header(header::HOST, &host)
                    .header(header::AUTHORIZATION, token).body(Body::empty()).unwrap();
                let response = app.clone().oneshot(req).await.unwrap();
                assert_eq!(response.status(), expected, "{id} {path}");
                if expected == StatusCode::OK {
                    let payload = to_bytes(response.into_body(), 1024).await.unwrap();
                    let manifest: serde_json::Value = serde_json::from_slice(&payload).unwrap();
                    assert_eq!(manifest["data"]["modules"], serde_json::json!([{"id":"citizenpay","version":"1.0.1"}]));
                }
            }
        }

        let script = Request::builder().uri("/modules/citizenpay/module.js?v=fixture")
            .header(header::COOKIE,"fixture")
            .body(Body::empty()).unwrap();
        let script = workspace.request(script).await.unwrap();
        assert_eq!(script.headers()[header::CONTENT_TYPE],"text/javascript");
        assert_eq!(to_bytes(script.into_body(),1024).await.unwrap(),"new module");

        let registry = Request::builder().uri("/modules/registry/module.js")
            .body(Body::empty()).unwrap();
        assert_eq!(workspace.request(registry).await.unwrap_err().0, StatusCode::NOT_FOUND);

        let institution = Request::builder().method("POST").uri("/api/citizenpay/orgout/submit")
            .body(Body::empty()).unwrap();
        assert_eq!(workspace.request(institution).await.unwrap_err().0, StatusCode::NOT_FOUND);

        let archive = Request::builder().method("POST").uri("/api/private/sole").body(Body::empty()).unwrap();
        assert_eq!(workspace.request(archive).await.unwrap_err().0, StatusCode::NOT_FOUND);
        workspace.audience = nodeon::ApplicationAudience::Private;
        workspace.router = Router::new().route("/api/admin/own-institution",
            get(|| async { StatusCode::NO_CONTENT }));
        let own = Request::builder().uri("/api/admin/own-institution").body(Body::empty()).unwrap();
        assert_eq!(workspace.request(own).await.unwrap().status(), StatusCode::NO_CONTENT);
        handle.shutdown();
        server.await.unwrap().unwrap();
    }
}

/// 使用本轮独立库和真实宿主路由验证局域网边界，不连接正式节点。
#[cfg(all(test,feature="offbank"))]
#[test]
#[ignore="独立 PostgreSQL 19 模块验收"]
fn offbank_workspace_is_private_to_its_host(){
    use axum::{body::Body,http::header};
    use tower::ServiceExt;
    let dir=std::env::temp_dir().canonicalize().unwrap().join(format!("offbank-host-{}",uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    {
        let port=std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let cluster=onpsql::Cluster::start(onpsql::db::embedded::Config{
            bin:std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap().into(),data:dir.join("pgdata"),archive:None,port
        }).unwrap();
        let store=onpsql::Store::open(&cluster.maintenance_url()).unwrap();
        let origin=onapp_offbank::ORIGIN;
        let config=Config{module:Module{id:"offbank".into(),name:"清算行".into(),icon:"bank.svg".into(),url:origin.into()},
            origin:origin.parse().unwrap(),data:dir.clone(),assets:dir.clone(),runtime:dir.clone(),scripts:dir.clone(),
            certificate:dir.join("cert.pem"),key:dir.join("key.pem"),listen:"127.0.0.1:0".parse().unwrap()};
        std::fs::write(dir.join("index.html"),"<title>清算行经营工作台</title>").unwrap();
        let auth=crate::session::Auth{store:store.clone(),genesis:[1;32],module_id:"offbank".into(),origin:origin.into()};
        let service=Arc::new(onapp_offbank::Workspace::new(store,"fixture".into()).unwrap());
        let app=crate::web::App::new(config,auth,service);
        tokio::runtime::Runtime::new().unwrap().block_on(async move{
            let router=crate::web::router(app);
            for (path,host,proxy,status) in [
                ("/workbench","offbank.crcfrcn.com",false,200),
                ("/login","offbank.crcfrcn.com",false,200),
                ("/login","offbanks.crcfrcn.com",false,404),
                ("/login","offbank.crcfrcn.com",true,403),
                ("/api/offbank/overview","offbank.crcfrcn.com",false,401),
                ("/session","offbank.crcfrcn.com",false,404),
                ("/offbank/batch","offbank.crcfrcn.com",false,404),
                ("/api/staff","offbank.crcfrcn.com",false,404),
                ("/api/registration/submit","offbank.crcfrcn.com",false,404),
            ] {
                let method=if matches!(path,"/workbench"|"/login") {"GET"}else{"POST"};
                let mut req=Request::builder().method(method).uri(path).header(header::HOST,host)
                    .header(header::ORIGIN,origin).header(header::CONTENT_TYPE,"application/json");
                if proxy{req=req.header("x-forwarded-for","192.0.2.1");}
                let res=router.clone().oneshot(req.body(Body::from("{}")).unwrap()).await.unwrap();
                assert_eq!(res.status().as_u16(),status,"{host}{path}");
                if status==200{assert!(res.headers().contains_key(header::SET_COOKIE));}
            }
        });
    }
    std::fs::remove_dir_all(dir).unwrap();
}
