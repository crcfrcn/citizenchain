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

pub(crate) const CITIZENPAY_MANIFEST: &str = "/api/onapp/host/citizenpay-manifest";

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

    #[cfg(any(feature = "tuyufood", feature = "tuyuhotel", feature = "tuyufactory"))]
    fn site<T>(&self, make: impl FnOnce(PathBuf, PathBuf, reqwest::Url, PathBuf, PathBuf) -> T) -> T {
        make(self.runtime.clone(), self.data.join("sites"), self.origin.clone(),
             self.certificate.clone(), self.key.clone())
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

pub type Operation<'a, T> = Pin<Box<dyn Future<Output = Http<T>> + Send + 'a>>;

/// 宿主交付已经核验的机构和会话。业务入口、岗位与请求解释由模块提供。
pub(crate) trait Backend: Send + Sync {
    fn verify(&self) -> Result<(), String>;
    fn isolated_workspace(&self) -> bool {
        false
    }
    fn workbench(&self) -> &'static str;
    fn links(&self) -> &[(&'static str, &'static str)] {
        &[]
    }
    fn application_api(&self, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "应用接口不存在")) })
    }
    fn upstream_logout(&self, _path: &str) -> bool {
        false
    }
    fn tuyuwork_labels(&self) -> Value;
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
        "tuyufactory" => cfg!(feature = "tuyufactory"),
        "tuyuticket" => cfg!(feature = "tuyuticket"),
        "tuyutour" => cfg!(feature = "tuyutour"),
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
        "tuyufood" => Ok(Arc::new(tuyufood::host::Host::new(config.site(tuyufood::host::Runtime::new), store.clone()))),
        #[cfg(feature = "tuyuhotel")]
        "tuyuhotel" => Ok(Arc::new(tuyuhotel::host::Host::new(config.site(tuyuhotel::host::Runtime::new), store.clone()))),
        #[cfg(feature = "tuyufactory")]
        "tuyufactory" => Ok(Arc::new(tuyufactory::host::Host::new(config.site(tuyufactory::host::Runtime::new), store.clone()))),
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
        let payment = path.starts_with("/api/onstate/citizenpay/");
        let manifest = method == "GET" && path == CITIZENPAY_MANIFEST;
        let asset = method == "GET" && matches!(path, "/modules/citizenpay/module.js" | "/modules/citizenpay/module.css");
        let allowed = if manifest || asset {
            true
        } else if payment {
            use nodeon::modules::ApplicationRoutes;
            static ROUTES: std::sync::OnceLock<Result<ApplicationRoutes, String>> = std::sync::OnceLock::new();
            ROUTES.get_or_init(|| ApplicationRoutes::from_manifest(include_str!("../../onstate/citizenpay/Cargo.toml")))
                .as_ref().is_ok_and(|routes| routes.allows(self.audience, method, path))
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
        url.set_path(if manifest { "/api/onstate/host/health" } else { parts.uri.path() });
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
    fn tuyuwork_labels(&self) -> Value { Value::Null }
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

#[cfg(all(test, feature = "all"))]
mod workspace_tests {
    application_module_tests!(proxy);
}

#[cfg(all(test,feature="offbank"))]
application_module_tests!(offbank);

#[cfg(feature = "offbank")]
mod offbank_adapter {
    use axum::{extract::Request, http::StatusCode, response::Response};
    use serde_json::Value;
    use std::{future::Future, pin::Pin, sync::Arc};
    use super::{Backend, Employee, Operation, WORKSPACE};
    use crate::web::{Http, fail};

    impl Backend for onapp_offbank::Workspace {
        fn isolated_workspace(&self) -> bool { true }
        fn verify(&self) -> Result<(),String> { Ok(()) }
        fn workbench(&self) -> &'static str { WORKSPACE }
        fn tuyuwork_labels(&self) -> Value { Value::Null }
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
}

#[cfg(feature = "tuyufood")]
mod tuyufood_adapter {
    use axum::{extract::Request, http::StatusCode, response::Response};
    use serde_json::Value;
    use std::{future::Future, pin::Pin, sync::Arc};
    use super::{Backend, Employee, Operation, Reply};
    use crate::web::{Http, fail};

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
        fn tuyuwork_labels(&self) -> Value {
            tuyufood::tuyuwork::labels()
        }
        fn valid_employee(&self, name: &str) -> bool {
            tuyufood::tuyuwork::valid_employee(name)
        }
        fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
            tuyufood::tuyuwork::authorize(payload, can_charge)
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
                Ok(Arc::new(self.employee(cid, name, password).await?) as Arc<dyn Employee>)
            })
        }
    }

    impl Employee for tuyufood::tuyuwork::Employee {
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
}

#[cfg(feature = "tuyuhotel")]
mod tuyuhotel_adapter {
    use axum::{extract::Request, http::StatusCode, response::Response};
    use serde_json::Value;
    use std::{future::Future, pin::Pin, sync::Arc};
    use super::{Backend, Employee, Operation, Reply};
    use crate::web::{Http, fail};

    impl Backend for tuyuhotel::host::Host {
        fn verify(&self) -> Result<(), String> {
            self.verify()
        }

        fn workbench(&self) -> &'static str {
            tuyuhotel::host::WORKBENCH
        }

        fn tuyuwork_labels(&self) -> Value {
            tuyuhotel::host::labels()
        }

        fn valid_employee(&self, name: &str) -> bool {
            tuyuhotel::tuyuwork::valid_employee(name)
        }

        fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
            tuyuhotel::tuyuwork::authorize(payload, can_charge)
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

    impl Employee for tuyuhotel::tuyuwork::Employee {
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
}

#[cfg(feature = "tuyuticket")]
mod tuyuticket_adapter {
    use axum::{extract::Request, http::StatusCode, response::Response};
    use serde_json::Value;
    use std::{future::Future, pin::Pin, sync::Arc};
    use super::{Backend, Employee, Operation, Reply};
    use crate::web::{Http, fail};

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

        fn tuyuwork_labels(&self) -> Value {
            tuyuticket::host::labels()
        }

        fn valid_employee(&self, name: &str) -> bool {
            tuyuticket::tuyuwork::valid_employee(name)
        }

        fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
            tuyuticket::tuyuwork::authorize(payload, can_charge)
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

    impl Employee for tuyuticket::tuyuwork::Employee {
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
}

#[cfg(feature = "tuyutour")]
mod tuyutour_adapter {
    use axum::{extract::Request, http::StatusCode, response::Response};
    use serde_json::Value;
    use std::{future::Future, pin::Pin, sync::Arc};
    use super::{Backend, Employee, Operation, Reply};
    use crate::web::{Http, fail};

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

        fn tuyuwork_labels(&self) -> Value {
            tuyutour::host::labels()
        }

        fn valid_employee(&self, name: &str) -> bool {
            tuyutour::tuyuwork::valid_employee(name)
        }

        fn authorize(&self, payload: &Value, can_charge: bool) -> Http<bool> {
            tuyutour::tuyuwork::authorize(payload, can_charge)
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

    impl Employee for tuyutour::tuyuwork::Employee {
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
}

#[cfg(feature = "tuyufactory")]
mod tuyufactory_adapter {
    use axum::{extract::Request, http::StatusCode, response::Response};
    use serde_json::Value;
    use std::{future::Future, pin::Pin, sync::Arc};
    use super::{Backend, Employee, Operation, Reply};
    use crate::web::{Http, fail};

    impl Backend for tuyufactory::host::Host {
        fn verify(&self) -> Result<(), String> {
            self.verify()
        }

        fn workbench(&self) -> &'static str {
            tuyufactory::host::WORKBENCH
        }

        fn tuyuwork_labels(&self) -> Value {
            tuyufactory::tuyuwork::labels()
        }

        fn valid_employee(&self, name: &str) -> bool {
            tuyufactory::tuyuwork::valid_employee(name)
        }

        fn authorize(&self, payload: &Value, _can_charge: bool) -> Http<bool> {
            tuyufactory::tuyuwork::authorize(payload)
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

    impl Employee for tuyufactory::tuyuwork::Employee {
        fn call(&self, request: Value) -> Operation<'_, Reply> {
            Box::pin(async move {
                let call = serde_json::from_value(request)
                    .map_err(|_| fail(StatusCode::BAD_REQUEST, "厂家业务请求参数无效"))?;
                let reply = self.perform(call).await?;
                Ok(Reply { status: reply.status, body: reply.body })
            })
        }
    }
}
