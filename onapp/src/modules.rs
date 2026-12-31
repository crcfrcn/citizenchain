//! 只装载随节点打包的模块和受保护的服务配置。

use crate::web::{Http, HttpError, fail};
use axum::{extract::Request, http::{StatusCode, header}, response::Response};
use reqwest::{Certificate, Client, Url};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    future::Future,
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    pin::Pin,
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

use tokio::sync::Mutex;
use uuid::Uuid;

// 共用已有限制和 TLS 代理，只使用经扫码认证后转发的 HTTP 请求。
#[path = "tuyuwork.rs"]
mod transport;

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
    pub odoo: PathBuf,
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
            odoo: resources.join("odoo"),
            certificate: tls.join("cert.pem"),
            key: tls.join("key.pem"),
            listen,
        })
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
    fn application_api(&self, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "应用接口不存在")) })
    }
    fn odoo_path(&self, _path: &str) -> bool {
        false
    }
    fn upstream_logout(&self, _path: &str) -> bool {
        false
    }
    fn tuyuwork_labels(&self) -> Value;
    fn valid_employee(&self, name: &str) -> bool;
    fn sign_in<'a>(&'a self, _cid: &'a str, _person: &'a str, _key: &'a str)
    -> Operation<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn staff_web<'a>(&'a self, _cid: &'a str, _person: &'a str, _key: &'a str, _can_charge: bool)
    -> Operation<'a, String> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "此模块未开通员工网页")) })
    }
    fn admin<'a>(&'a self, cid: &'a str, key: &'a str, request: Request)
    -> Operation<'a, Response>;
    fn public(&self, origin: reqwest::Url, request: Request) -> Operation<'_, Response>;
    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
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
    if let Some(application) = tuyu_application(&config.module.id) {
        return Ok(Arc::new(OdooLogin::new(config, store.clone(), application)));
    }
    module_backend(config, store)
}

fn tuyu_application(id: &str) -> Option<onpsql::institution::Application> {
    use onpsql::institution::Application::{self, Factory, Food, Hotel, Ticket, Tour};
    match Application::from_module(id) {
        Ok(application @ (Food | Hotel | Ticket | Tour | Factory)) if supports(id) => Some(application),
        _ => None,
    }
}

fn module_backend(config: &Config, _store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
    match config.module.id.as_str() {
        #[cfg(feature = "offbank")]
        onapp_offbank::ID => {
            if config.module.url!=onapp_offbank::ORIGIN {return Err("清算行管理域名错误".into());}
            let cid=std::env::var("ONAPP_OFFBANK_CID").map_err(|_|"未交付本机清算行")?;
            Ok(Arc::new(onapp_offbank::Workspace::new(_store.clone(),cid)?))
        }
        #[cfg(feature = "private")]
        onapp_private::ID => Workspace::new(config, _store, nodeon::ApplicationAudience::Private),
        #[cfg(feature = "personal")]
        crate::personal::ID => Workspace::new(config, _store, nodeon::ApplicationAudience::Personal),
        _ => Err("该应用没有安装可启动的宿主".into()),
    }
}


const ODOO: &str = "/odoo";

#[derive(Clone)]
struct OdooRuntime {
    store: onpsql::Store,
    application: onpsql::institution::Application,
    resources: PathBuf,
    data: PathBuf,
    origin: Url,
    certificate: PathBuf,
    key: PathBuf,
}

impl OdooRuntime {
    fn python(&self) -> PathBuf {
        if cfg!(windows) {
            self.resources.join("python/python.exe")
        } else {
            self.resources.join("python/bin/python3")
        }
    }
}

/// 五个途遇模块共用原版 Odoo 网页会话。
struct OdooLogin {
    runtime: OdooRuntime,
    sites: Mutex<BTreeMap<String, Arc<Odoo>>>,
    sessions: Mutex<BTreeMap<String, Session>>,
}

#[derive(Clone)]
struct Session {
    cid: String,
    site: Arc<Odoo>,
    cookie: String,
    until: Instant,
}

impl OdooLogin {
    fn new(config: &Config, store: onpsql::Store, application: onpsql::institution::Application) -> Self {
        Self {
            runtime: OdooRuntime {
                store,
                application,
                resources: config.odoo.clone(),
                data: config.data.join("odoo"),
                origin: config.origin.clone(),
                certificate: config.certificate.clone(),
                key: config.key.clone(),
            },
            sites: Mutex::default(),
            sessions: Mutex::default(),
        }
    }

    async fn open(&self, cid: &str, person: &str, key: &str, staff: bool, can_charge: bool) -> Http<String> {
        let site = self.site(cid).await?;
        let (cookie, entry) = site.sign_in(person, staff, can_charge).await?;
        let now = Instant::now();
        let mut sessions = self.sessions.lock().await;
        sessions.retain(|_, session| session.until > now);
        sessions.insert(key.to_owned(), Session {
            cid: cid.to_owned(), site, cookie, until: now + Duration::from_secs(900),
        });
        Ok(entry)
    }

    async fn site(&self, cid: &str) -> Http<Arc<Odoo>> {
        let mut sites = self.sites.lock().await;
        if let Some(site) = sites.get(cid).filter(|site| site.listening()) {
            return Ok(site.clone());
        }
        let runtime = self.runtime.clone();
        let institution = cid.to_owned();
        let site = tokio::task::spawn_blocking(move || Odoo::start(&runtime, &institution))
            .await
            .map_err(|_| unavailable("Odoo 启动任务中断"))?
            .map_err(unavailable)?;
        let site = Arc::new(site);
        sites.insert(cid.to_owned(), site.clone());
        Ok(site)
    }

    pub async fn admin(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
        let path = request.uri().path();
        if path == "/web/database" || path.starts_with("/web/database/") {
            return Err(fail(StatusCode::NOT_FOUND, "Odoo 管理页没有数据库管理入口"));
        }
        if matches!(path, "/web/login" | "/web/session/authenticate") {
            return Err(fail(StatusCode::UNAUTHORIZED, "请使用公民钱包登录"));
        }
        let session = self.sessions.lock().await.get(key).cloned()
            .filter(|session| session.cid == cid && session.until > Instant::now())
            .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "请重新扫码登录"))?;
        if path == "/websocket" && request.headers().get(header::UPGRADE)
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket"))
        {
            return session.websocket(&self.runtime.origin, request).await;
        }
        let response = transport::forward(
            &session.site.client, &session.site.origin, &self.runtime.origin, Some(&session.cookie), request,
        ).await?;
        if response.status().is_redirection() && response.headers().get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| self.runtime.origin.join(value).ok())
            .is_some_and(|location| location.path() == "/web/login")
        {
            return Err(fail(StatusCode::UNAUTHORIZED, "请重新扫码登录"));
        }
        Ok(response)
    }

    pub async fn logout(&self, key: &str) {
        let session = self.sessions.lock().await.remove(key);
        if let Some(session) = session {
            if let Ok(url) = session.site.origin.join("/web/session/logout") {
                let _ = session.site.client.get(url)
                    .header(header::COOKIE, session.cookie)
                    .timeout(Duration::from_secs(4))
                    .send().await;
            }
        }
    }

}

#[derive(Clone)]
struct EmployeeSocket {
    store: onpsql::institution::TuyuWorkStore,
    key: String,
}

pub(crate) fn guard_employee_socket(request: &mut Request, store: onpsql::institution::TuyuWorkStore, key: String) {
    request.extensions_mut().insert(EmployeeSocket { store, key });
}

impl Session {
    async fn websocket(&self, public: &Url, mut request: Request) -> Http<Response> {
        let headers = request.headers();
        if *request.method() != axum::http::Method::GET
            || headers.get(header::ORIGIN).and_then(|value| value.to_str().ok())
                != Some(public.origin().ascii_serialization().as_str())
        {
            return Err(fail(StatusCode::FORBIDDEN, "Odoo 实时连接来源无效"));
        }
        let mut target = self.site.origin.join("/websocket")
            .map_err(|_| unavailable("Odoo 实时连接地址无效"))?;
        target.set_query(request.uri().query());
        let mut upstream = self.site.client.get(target)
            .header(header::CONNECTION, "upgrade")
            .header(header::UPGRADE, "websocket")
            .header(header::COOKIE, &self.cookie)
            .header(header::ORIGIN, public.origin().ascii_serialization())
            .header("x-forwarded-host", public.authority())
            .header("x-forwarded-proto", "https");
        for name in [header::SEC_WEBSOCKET_KEY, header::SEC_WEBSOCKET_VERSION, header::SEC_WEBSOCKET_PROTOCOL, header::SEC_WEBSOCKET_EXTENSIONS] {
            for value in headers.get_all(&name) {
                upstream = upstream.header(&name, value);
            }
        }
        let upstream = upstream.send().await.map_err(|_| unavailable("Odoo 实时连接未响应"))?;
        if upstream.status() != StatusCode::SWITCHING_PROTOCOLS {
            return Err(unavailable("Odoo 实时连接未能升级"));
        }
        let mut response = Response::new(axum::body::Body::empty());
        *response.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
        for name in [header::CONNECTION, header::UPGRADE, header::SEC_WEBSOCKET_ACCEPT, header::SEC_WEBSOCKET_PROTOCOL, header::SEC_WEBSOCKET_EXTENSIONS] {
            for value in upstream.headers().get_all(&name) {
                response.headers_mut().append(&name, value.clone());
            }
        }
        let rescue = request.extensions_mut().remove::<EmployeeSocket>();
        let downstream = hyper::upgrade::on(&mut request);
        let until = self.until;
        tokio::spawn(async move {
            if let Ok((browser, mut odoo)) = tokio::try_join!(
                async { downstream.await.map_err(|_| ()) },
                async { upstream.upgrade().await.map_err(|_| ()) },
            ) {
                let mut browser = hyper_util::rt::TokioIo::new(browser);
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut browser, &mut odoo) => {}
                    _ = tokio::time::sleep_until(until.into()) => {}
                    _ = employee_socket_end(rescue) => {}
                }
            }
        });
        Ok(response)
    }
}

async fn employee_socket_end(lease: Option<EmployeeSocket>) {
    let Some(lease) = lease else {
        return std::future::pending().await;
    };
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let lease = lease.clone();
        let valid = tokio::task::spawn_blocking(move ||
            lease.store.session(&lease.key, chrono::Utc::now().timestamp()).is_ok_and(|device| device.is_some())
        ).await.unwrap_or(false);
        if !valid {
            return;
        }
    }
}

impl Backend for OdooLogin {
    fn verify(&self) -> Result<(), String> {
        let runtime = &self.runtime;
        if !runtime.python().is_file()
            || !runtime.resources.join("odoo/odoo-bin").is_file()
            || !runtime.resources.join("serve.py").is_file()
        {
            return Err("缺少锁定版 Odoo 运行件".into());
        }
        Ok(())
    }

    fn workbench(&self) -> &'static str {
        ODOO
    }

    fn odoo_path(&self, path: &str) -> bool {
        [ODOO, "/web", "/mail", "/bus", "/websocket", "/pos"].iter().any(|prefix| {
            path == *prefix || path.strip_prefix(*prefix).is_some_and(|rest| rest.starts_with('/'))
        })
    }

    fn upstream_logout(&self, path: &str) -> bool {
        path == "/web/session/logout"
    }

    fn tuyuwork_labels(&self) -> Value {
        match self.runtime.application {
            #[cfg(feature = "tuyufood")]
            onpsql::institution::Application::Food => tuyufood::host::labels(),
            #[cfg(feature = "tuyuhotel")]
            onpsql::institution::Application::Hotel => tuyuhotel::host::labels(),
            #[cfg(feature = "tuyuticket")]
            onpsql::institution::Application::Ticket => tuyuticket::host::labels(),
            #[cfg(feature = "tuyutour")]
            onpsql::institution::Application::Tour => tuyutour::host::labels(),
            #[cfg(feature = "tuyufactory")]
            onpsql::institution::Application::Factory => tuyufactory::host::labels(),
            _ => Value::Null,
        }
    }

    fn valid_employee(&self, name: &str) -> bool {
        transport::valid_employee(name)
    }

    fn sign_in<'a>(&'a self, cid: &'a str, person: &'a str, key: &'a str)
    -> Operation<'a, ()> {
        Box::pin(async move { self.open(cid, person, key, false, true).await.map(|_| ()) })
    }

    fn staff_web<'a>(&'a self, cid: &'a str, person: &'a str, key: &'a str, can_charge: bool)
    -> Operation<'a, String> {
        Box::pin(async move {
            // 原版餐饮 POS 基础销售权限包含收款，现有禁止收款的配对不能取得 POS 会话。
            if !can_charge && matches!(self.runtime.application, onpsql::institution::Application::Food) {
                return Err(fail(StatusCode::FORBIDDEN, "此岗位禁止收款，无法开通原版 POS 网页"));
            }
            self.open(cid, person, key, true, can_charge).await
        })
    }

    fn admin<'a>(&'a self, cid: &'a str, key: &'a str, request: Request)
    -> Operation<'a, Response> {
        if self.odoo_path(request.uri().path()) {
            return Box::pin(self.admin(cid, key, request));
        }
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "应用接口不存在")) })
    }

    fn public(&self, _: Url, _: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "应用入口不存在")) })
    }

    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.logout(key))
    }

}

fn unavailable(message: impl Into<String>) -> HttpError {
    fail(StatusCode::BAD_GATEWAY, message)
}

struct Odoo {
    process: std::sync::Mutex<Process>,
    client: Client,
    origin: Url,
    runtime: OdooRuntime,
    config: PathBuf,
    database: String,
    database_secret: String,
    accounts: Mutex<()>,
}

struct Process(Child);

impl Process {
    fn wait(&mut self, timeout: Duration, error: &'static str) -> Result<(), &'static str> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.0.try_wait().map_err(|_| error)? {
                return if status.success() { Ok(()) } else { Err(error) };
            }
            if Instant::now() >= deadline {
                return Err(error);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

impl Odoo {
    fn listening(&self) -> bool {
        self.process.lock().is_ok_and(|mut process| matches!(process.0.try_wait(), Ok(None)))
    }

    fn start(runtime: &OdooRuntime, cid: &str) -> Result<Self, String> {
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        runtime.store.with_odoo_database(runtime.application, cid, &secret, |database| {
            Self::start_site(runtime, cid, &database, &secret).map_err(str::to_owned)
        })
    }

    fn start_site(
        runtime: &OdooRuntime,
        cid: &str,
        database: &onpsql::institution::ApplicationDatabase,
        secret: &str,
    ) -> Result<Self, &'static str> {
        let data = runtime.data.join(cid);
        private::Directory::open(&data, true).map_err(|_| "无法准备机构 Odoo 站点")?;
        let config = data.join("odoo.cfg");
        let addons = runtime.resources.join("odoo/addons");
        let hotel = runtime.resources.join("hotel");
        let storage = data.join("data");
        let options = format!(
            "[options]\ndb_host = {}\ndb_port = {}\ndb_user = {}\ndb_name = {}\naddons_path = {},{}\ndata_dir = {}\nlist_db = False\nproxy_mode = True\n",
            database.host, database.port, database.role, database.name,
            addons.display(), hotel.display(), storage.display(),
        );
        private::write_bytes_atomic(&config, options.as_bytes())
            .map_err(|_| "无法写入机构 Odoo 配置")?;
        Self::initialize(runtime, &config, &database.name, secret)?;
        let mut process = Self::launch(runtime, &config, secret, |command| {
            command.arg("--certificate").arg(&runtime.certificate)
                .arg("--key").arg(&runtime.key).arg("web");
        }, None)?;
        let stdout = process.0.stdout.take().ok_or("Odoo 进程缺少启动回执")?;
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut reply = String::new();
            let parsed = BufReader::new(stdout).take(512).read_line(&mut reply)
                .ok().and_then(|_| serde_json::from_str::<Value>(&reply).ok())
                .and_then(|reply| u16::try_from(reply.get("port")?.as_u64()?).ok())
                .filter(|port| *port != 0);
            let _ = sender.send(parsed);
        });
        let port = receiver.recv_timeout(Duration::from_secs(30))
            .ok().flatten().ok_or("Odoo 回环 HTTPS 未就绪")?;
        let mut origin = runtime.origin.clone();
        origin.set_port(Some(port)).map_err(|_| "Odoo 回环端口无效")?;
        let certificate = std::fs::read(&runtime.certificate)
            .ok().and_then(|bytes| Certificate::from_pem(&bytes).ok())
            .ok_or("Odoo 回环 TLS 证书无效")?;
        let client = Client::builder().no_proxy()
            .add_root_certificate(certificate)
            .redirect(reqwest::redirect::Policy::none())
            .resolve(origin.host_str().ok_or("Odoo 回环域名无效")?, SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
            .connect_timeout(Duration::from_secs(4)).timeout(Duration::from_secs(40))
            .build().map_err(|_| "无法建立 Odoo 回环 HTTPS 连接")?;
        Ok(Self {
            process: std::sync::Mutex::new(process),
            client,
            origin,
            runtime: runtime.clone(),
            config,
            database: database.name.clone(),
            database_secret: secret.to_owned(),
            accounts: Mutex::default(),
        })
    }

    fn launch(
        runtime: &OdooRuntime,
        config: &Path,
        secret: &str,
        args: impl FnOnce(&mut Command),
        input: Option<&str>,
    ) -> Result<Process, &'static str> {
        let mut command = command(runtime)?;
        command.arg(runtime.resources.join("serve.py"))
            .arg("--config").arg(config)
            .stdin(Stdio::piped()).stdout(Stdio::piped());
        args(&mut command);
        let mut process = Process(command.spawn().map_err(|_| "无法启动原版 Odoo")?);
        let mut stdin = process.0.stdin.take().ok_or("Odoo 子进程缺少输入")?;
        writeln!(stdin, "{secret}").map_err(|_| "无法交付 Odoo 数据库凭据")?;
        if let Some(input) = input {
            stdin.write_all(input.as_bytes()).map_err(|_| "无法提交 Odoo 账号请求")?;
        }
        drop(stdin);
        // 交给调用方的守卫在超时或错误时回收进程。
        Ok(process)
    }

    fn probe(runtime: &OdooRuntime, config: &Path, secret: &str, apps: &str) -> Result<Value, &'static str> {
        let mut process = Self::launch(runtime, config, secret, |command| {
            command.args(["probe", apps]);
        }, None)?;
        let stdout = process.0.stdout.take().ok_or("Odoo 站点检查缺少回执")?;
        process.wait(Duration::from_secs(15), "无法核对 Odoo 站点状态")?;
        serde_json::from_reader(stdout).map_err(|_| "Odoo 站点检查回执无效")
    }

    fn initialize(runtime: &OdooRuntime, config: &Path, database: &str, secret: &str) -> Result<(), &'static str> {
        use onpsql::institution::Application::{Factory, Food, Hotel, Ticket, Tour};
        let apps = match runtime.application {
            Food => "pos_restaurant",
            Hotel => "hotel,hotel_housekeeping,hotel_reservation",
            Ticket => "event",
            Tour => "calendar,sale_management",
            Factory => "mrp,sale_stock",
            _ => return Err("无效的途遇模块"),
        };
        let state = Self::probe(runtime, config, secret, apps)?;
        let hotel = matches!(runtime.application, Hotel);
        if state["installed"].as_bool() == Some(true)
            && (!hotel || state["translated"].as_bool() == Some(true))
        {
            return Ok(());
        }
        if state["installed"].as_bool() != Some(true) {
            Self::launch(runtime, config, secret, |command| {
                command.args(["cli", "server", "--no-http", "--stop-after-init", "--without-demo",
                    "--load-language=zh_CN", "--init", apps, "-d", database, "-c"]).arg(config);
                command.stdout(Stdio::null());
            }, None)?.wait(Duration::from_secs(240), "Odoo 原版模块初始化失败")?;
        }
        if hotel && state["translated"].as_bool() != Some(true) {
            let locale = runtime.resources.join("locale/hotel.zh_CN.po");
            Self::launch(runtime, config, secret, |command| {
                command.args(["cli", "i18n", "import", "-d", database, "-c"]).arg(config)
                    .args(["-l", "zh_CN", "-w"]).arg(locale).stdout(Stdio::null());
            }, None)?.wait(Duration::from_secs(60), "Odoo 酒店简中导入失败")?;
        }
        let verified = Self::probe(runtime, config, secret, apps)?;
        if verified["installed"].as_bool() != Some(true)
            || (hotel && verified["translated"].as_bool() != Some(true))
        {
            return Err("Odoo 原版站点尚未初始化完成");
        }
        Ok(())
    }

    async fn sign_in(self: &Arc<Self>, person: &str, staff: bool, can_charge: bool) -> Http<(String, String)> {
        let _account = self.accounts.lock().await;
        let prefix = if staff { "tuyuwork" } else { "citizen" };
        let login = format!("{prefix}-{:x}", Sha256::digest(person.as_bytes()));
        let (uid, password, entry) = tokio::task::spawn_blocking({
            let site = self.clone();
            let login = login.clone();
            let person = person.to_owned();
            move || site.account(&login, &person, staff, can_charge)
        }).await.map_err(|_| unavailable("Odoo 账号准备任务中断"))?.map_err(|message| {
            if message == "Odoo 员工岗位不符合禁止收款授权" {
                fail(StatusCode::FORBIDDEN, message)
            } else {
                unavailable(message)
            }
        })?;
        let url = self.origin.join("/web/session/authenticate")
            .map_err(|_| unavailable("Odoo 认证地址无效"))?;
        let response = self.client.post(url).json(&json!({
            "jsonrpc":"2.0", "method":"call", "id":1,
            "params":{"db":self.database,"login":login,"password":password},
        })).send().await.map_err(|_| unavailable("Odoo 原版认证未响应"))?;
        let cookie = response.headers().get_all(header::SET_COOKIE).iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|value| value.split(';').next())
            .find_map(|value| value.strip_prefix("session_id="))
            .filter(|value| !value.is_empty() && value.len() <= 256
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
            .map(|value| format!("session_id={value}"));
        let body = response.error_for_status().map_err(|_| unavailable("Odoo 原版认证失败"))?
            .json::<Value>().await.map_err(|_| unavailable("Odoo 认证回执无效"))?;
        if body["result"]["uid"].as_u64() != Some(uid) {
            return Err(unavailable("Odoo 未建立该人员的管理会话"));
        }
        Ok((cookie.ok_or_else(|| unavailable("Odoo 未返回网页会话"))?, entry))
    }

    fn account(&self, login: &str, person: &str, staff: bool, can_charge: bool) -> Result<(u64, String, String), &'static str> {
        let path = self.config.with_file_name("accounts");
        let directory = private::Directory::open(&path, true)
            .map_err(|_| "无法打开Odoo 受保护账号凭据目录")?;
        let mut password = String::new();
        if let Some(file) = directory.open_file(login).map_err(|_| "无法读取Odoo 账号凭据")? {
            file.take(65).read_to_string(&mut password).map_err(|_| "Odoo 账号凭据不可读")?;
        } else {
            password = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
            private::write_secret_bytes_atomic(&path.join(login), password.as_bytes())
                .map_err(|_| "无法保存Odoo 受保护账号凭据")?;
        }
        if password.len() != 64 || !password.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("Odoo 账号凭据格式无效");
        }
        // Odoo 自带 shell 以 ORM 管理账号，员工与管理端使用不同账号。
        use onpsql::institution::Application::{Food, Hotel};
        let group = match (self.runtime.application, staff) {
            (Food, true) => "point_of_sale.group_pos_user",
            (Hotel, true) => "hotel.group_hotel_user",
            (Hotel, false) => "hotel.group_hotel_manager",
            _ => "base.group_user",
        };
        let arguments = json!([login, person, password, group, staff, can_charge]).to_string();
        let code = format!(
            "import json\nlogin, person, password, group, staff, can_charge = json.loads({})\n{ACCOUNT}",
            json!(arguments),
        );
        let mut child = Self::launch(&self.runtime, &self.config, &self.database_secret, |command| {
            command.args(["cli", "shell", "--no-http", "-d"]).arg(&self.database)
                .arg("-c").arg(&self.config);
        }, Some(&code))?;
        child.wait(Duration::from_secs(35), "Odoo 无法开通或复用该人员的账号")?;
        let mut output = String::new();
        child.0.stdout.take().ok_or("Odoo 账号管理缺少回执")?
            .take(512).read_to_string(&mut output).map_err(|_| "Odoo 账号回执不可读")?;
        let receipt: Value = serde_json::from_str(&output).map_err(|_| "Odoo 账号回执无效")?;
        if receipt["charge_denied"].as_bool() == Some(true) {
            return Err("Odoo 员工岗位不符合禁止收款授权");
        }
        let uid = receipt["uid"].as_u64().filter(|id| *id > 1)
            .ok_or("Odoo 未返回Odoo 账号")?;
        let entry = match receipt["pos"].as_u64() {
            Some(0) => "/odoo/action-point_of_sale.action_pos_config_kanban".to_owned(),
            Some(config) => format!("/pos/ui/{config}"),
            None => ODOO.to_owned(),
        };
        Ok((uid, password, entry))
    }
}

fn command(runtime: &OdooRuntime) -> Result<Command, &'static str> {
    let paths = std::env::join_paths([
        runtime.resources.join("python/site-packages"),
        runtime.resources.join("odoo"),
    ]).map_err(|_| "Odoo 运行件路径无效")?;
    let mut command = Command::new(runtime.python());
    command.arg("-B").env_remove("PYTHONHOME").env_remove("PGDATABASE")
        .env("PYTHONPATH", paths).env("PYTHONNOUSERSITE", "1")
        .stdin(Stdio::null()).stderr(Stdio::null());
    Ok(command)
}

const ACCOUNT: &str = r#"from odoo import Command
users = env['res.users'].with_context(active_test=False, no_reset_password=True)
access = env.ref(group)
groups = env.ref('base.group_user') | access
user = users.search([('login', '=', login)], limit=1)
if not user:
    user = users.create({
        'login': login, 'name': person, 'password': password, 'lang': 'zh_CN',
        'group_ids': [Command.set(groups.ids)],
    })
    env.cr.commit()
if not user.active or not user.has_group(group) or (staff and user.group_ids - groups):
    raise ValueError('Inactive application account')
if staff and not can_charge:
    payments = ('account.payment', 'account.payment.register', 'account.bank.statement.line',
                'pos.payment', 'payment.transaction')
    if any(env[model].with_user(user).has_access(mode)
           for model in payments if model in env for mode in ('create', 'write', 'unlink')):
        print(json.dumps({'charge_denied': True}))
        raise SystemExit(0)
pos = None
if group == 'point_of_sale.group_pos_user':
    configs = env['pos.config'].with_user(user).search([], limit=2)
    if not configs:
        raise ValueError('No authorized point of sale')
    pos = configs.id if len(configs) == 1 else 0
print(json.dumps({'uid': user.id, 'pos': pos}))
"#;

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
    use std::{future::Future, pin::Pin};
    use super::{Backend, Operation, WORKSPACE};
    use crate::web::fail;

    impl Backend for onapp_offbank::Workspace {
        fn isolated_workspace(&self) -> bool { true }
        fn verify(&self) -> Result<(),String> { Ok(()) }
        fn workbench(&self) -> &'static str { WORKSPACE }
        fn tuyuwork_labels(&self) -> Value { Value::Null }
        fn valid_employee(&self,_:&str)->bool { false }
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
    }
}
