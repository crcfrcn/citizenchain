//! 只装载随节点打包的模块和受保护的服务配置。

use crate::web::{Http, fail};
use axum::{extract::Request, http::StatusCode, response::Response};
use reqwest::Url;
use serde_json::Value;
use uuid::Uuid;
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
    fn business_entry(&self) -> Option<&'static str> {
        None
    }
    fn business_session<'a>(&'a self, _cid: &'a str, _key: &'a str) -> Operation<'a, (Uuid, &'static str)> {
        Box::pin(async { Err(fail(StatusCode::UNAUTHORIZED, "业务会话已结束")) })
    }
    fn application_api(&self, _request: Request) -> Operation<'_, Response> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "应用接口不存在")) })
    }
    fn upstream_path(&self, _path: &str) -> bool {
        false
    }
    fn upstream_logout(&self, _path: &str) -> bool {
        false
    }
    fn tuyuwork_enabled(&self) -> bool {
        false
    }
    fn staff_access(&self, _cid: &str, _person: &str) -> Http<Vec<(String, String)>> {
        Ok(Vec::new())
    }
    fn sign_in<'a>(&'a self, _cid: &'a str, _person: &'a str, _key: &'a str)
    -> Operation<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn staff_web<'a>(&'a self, _cid: &'a str, _person: &'a str, _key: &'a str)
    -> Operation<'a, String> {
        Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "此模块未开通员工网页")) })
    }
    fn admin<'a>(&'a self, cid: &'a str, key: &'a str, request: Request)
    -> Operation<'a, Response>;
    fn public(&self, origin: reqwest::Url, request: Request) -> Operation<'_, Response>;
    fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}

pub(crate) const WORKSPACE: &str = "/workbench";
pub(crate) const BUSINESS: &str = "/onapp";


pub(crate) fn supports(id: &str) -> bool {
    backend_factory(id).is_some()
}

pub(crate) fn is_workspace(id: &str) -> bool {
    supports(id) && matches!(id, "personal" | "private" | "offbank")
}

type BackendFactory = fn(&Config, &onpsql::Store) -> Result<Arc<dyn Backend>, String>;

/// 运行入口和打包验收查询同一组业务工厂。
fn backend_factory(id: &str) -> Option<BackendFactory> {
    match id {
        #[cfg(feature = "offbank")]
        onapp_offbank::ID => Some(|config, store| {
            if config.module.url != onapp_offbank::ORIGIN {
                return Err("清算行管理域名错误".into());
            }
            let cid = std::env::var("ONAPP_OFFBANK_CID").map_err(|_| "未交付本机清算行")?;
            Ok(Arc::new(onapp_offbank::Workspace::new(store.clone(), cid)?))
        }),
        #[cfg(feature = "private")]
        onapp_private::ID => Some(|config, store| Workspace::new(config, store, nodeon::ApplicationAudience::Private)),
        #[cfg(feature = "personal")]
        crate::personal::ID => Some(|config, store| Workspace::new(config, store, nodeon::ApplicationAudience::Personal)),
        #[cfg(feature = "tuyufood")]
        tuyufood::host::ID => Some(frappe_site::food),
        #[cfg(feature = "tuyuhotel")]
        tuyuhotel::host::ID => Some(frappe_site::hotel),
        #[cfg(feature = "tuyufactory")]
        tuyufactory::host::ID => Some(frappe_site::factory),
        #[cfg(feature = "private")]
        tuyuticket::host::ID => Some(native_staff::ticket),
        #[cfg(feature = "private")]
        tuyutour::host::ID => Some(native_staff::tour),
        _ => None,
    }
}

pub(crate) fn backend(config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
    let create = backend_factory(&config.module.id).ok_or("该应用没有安装可启动的宿主")?;
    create(config, store)
}

#[cfg(feature = "private")]
pub(crate) mod native_staff {
    use super::*;
    use axum::{body::{Body, to_bytes}, http::{HeaderMap, Method, header}, response::IntoResponse};
    use onpsql::institution::{Application, institution_cid};
    use serde::Deserialize;
    use serde_json::json;
    use std::{collections::BTreeMap, time::{Duration, Instant}};
    use tokio::sync::Mutex;
    use tuyuticket::host as ticket_api;
    use tuyutour::host as tour_api;

    const SESSION_AGE: Duration = Duration::from_secs(900);
    type Grants = Vec<(String, String)>;

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Module {
        Ticket,
        Tour,
    }

    impl Module {
        fn id(self) -> &'static str {
            match self { Self::Ticket => ticket_api::ID, Self::Tour => tour_api::ID }
        }

        fn entry(self) -> &'static str {
            match self { Self::Ticket => ticket_api::ENTRY, Self::Tour => tour_api::ENTRY }
        }

        fn roles(self) -> &'static [(&'static str, bool)] {
            match self { Self::Ticket => ticket_api::STAFF_ROLES, Self::Tour => tour_api::STAFF_ROLES }
        }

        pub(crate) fn role(self, grants: &[(String, String)]) -> Option<&'static str> {
            self.roles().iter().find_map(|&(role, valid)| {
                (valid && grants.iter().any(|(candidate, _)| candidate == role)).then_some(role)
            })
        }

        fn logout(self) -> &'static str {
            match self { Self::Ticket => ticket_api::LOGOUT, Self::Tour => tour_api::LOGOUT }
        }
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Credential {
        email: String,
        password: String,
        name: Option<String>,
        member_id: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Site {
        origin: String,
        account_id: Option<u64>,
        manager: Option<Credential>,
        publishable_key: Option<String>,
    }

    #[derive(Clone)]
    pub(crate) struct Scope {
        cid: String,
        person: String,
        grants: Option<Grants>,
    }

    impl Scope {
        pub(crate) fn new(cid: &str, person: &str, grants: Option<Grants>) -> Self {
            Self { cid: cid.into(), person: person.into(), grants }
        }

        pub(crate) fn permits(&self, cid: &str, grants: Option<&Grants>) -> bool {
            self.cid == cid && self.grants.as_ref() == grants
        }
    }

    #[derive(Clone)]
    struct Session {
        scope: Scope,
        origin: Url,
        cookie: header::HeaderValue,
        binding: Uuid,
        until: Instant,
    }

    #[derive(Clone)]
    struct NativeStaff {
        module: Module,
        origin: Url,
        store: onpsql::Store,
        client: reqwest::Client,
        sessions: Arc<Mutex<BTreeMap<String, Session>>>,
        team: Arc<Mutex<()>>,
    }

    pub(super) fn ticket(config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
        NativeStaff::new(Module::Ticket, config, store)
    }

    pub(super) fn tour(config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
        NativeStaff::new(Module::Tour, config, store)
    }

    pub(super) fn tour_offboarding(config: &Config, store: &onpsql::Store)
        -> Result<onapp_private::staff::Offboarding, String> {
        let backend = NativeStaff::configured(Module::Tour, config, store)?;
        Ok(Arc::new(move |cid, person| backend.schedule_offboarding(cid, person)))
    }

    fn unavailable() -> crate::web::HttpError { fail(StatusCode::BAD_GATEWAY, "业务服务暂不可用") }
    fn denied() -> crate::web::HttpError { fail(StatusCode::UNAUTHORIZED, "业务会话已结束") }
    fn forbidden() -> crate::web::HttpError { fail(StatusCode::FORBIDDEN, "员工没有当前机构岗位") }

    // 值由获准的系统钥匙串提供，仅在宿主内存中使用。
    async fn binding<T: serde::de::DeserializeOwned>(account: &str) -> Http<Option<T>> {
        #[cfg(target_os = "macos")]
        {
            let mut command = tokio::process::Command::new("/usr/bin/security");
            command.args(["find-generic-password", "-s", "citizenchain.onapp.staff", "-a", account, "-w"])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true);
            let output = tokio::time::timeout(Duration::from_secs(3), command.output()).await
                .map_err(|_| unavailable())?.map_err(|_| unavailable())?;
            if !output.status.success() { return Ok(None); }
            serde_json::from_slice(&output.stdout).map(Some).map_err(|_| unavailable())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = account;
            Err(unavailable())
        }
    }

    async fn json_data(response: reqwest::Response) -> Http<Value> {
        if response.status() == StatusCode::UNAUTHORIZED { return Err(denied()); }
        if response.status() == StatusCode::FORBIDDEN { return Err(forbidden()); }
        if !response.status().is_success() { return Err(unavailable()); }
        response.json().await.map_err(|_| unavailable())
    }

    async fn retry<F: Future<Output = Http<()>>>(mut operation: impl FnMut() -> F) -> Http<()> {
        let mut status = operation().await;
        for seconds in [1, 3] {
            if status.is_ok() { break; }
            tokio::time::sleep(Duration::from_secs(seconds)).await;
            status = operation().await;
        }
        status
    }

    impl NativeStaff {
        fn configured(module: Module, config: &Config, store: &onpsql::Store) -> Result<Self, String> {
            let client = reqwest::Client::builder().https_only(true).no_proxy()
                .redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(8))
                .build().map_err(|_| "业务 HTTPS 客户端不可用")?;
            Ok(Self {
                module, origin: config.origin.clone(), store: store.clone(), client,
                sessions: Arc::default(), team: Arc::default(),
            })
        }

        fn new(module: Module, config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
            let backend = Arc::new(Self::configured(module, config, store)?);
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                let backend = Arc::downgrade(&backend);
                runtime.spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        let Some(backend) = backend.upgrade() else { break; };
                        let sessions = backend.sessions.lock().await.clone();
                        for (key, session) in sessions {
                            let _ = backend.check(&session.scope.cid, &key).await;
                        }
                    }
                });
            }
            Ok(backend)
        }

        async fn site(&self, cid: &str) -> Http<(Site, Url)> {
            if institution_cid(cid).as_deref() != Ok(cid) { return Err(forbidden()); }
            let site: Site = binding(&format!("{}/{cid}", self.module.id())).await?
                .ok_or_else(unavailable)?;
            let origin = Url::parse(&site.origin).map_err(|_| unavailable())?;
            if origin.scheme() != "https" || origin.host_str().is_none() || origin.path() != "/"
                || !origin.username().is_empty() || origin.password().is_some() || origin.query().is_some()
                || origin.fragment().is_some() || origin.origin() == self.origin.origin()
            {
                return Err(unavailable());
            }
            Ok((site, origin))
        }

        fn request(&self, origin: &Url, method: Method, path: &str) -> Http<reqwest::RequestBuilder> {
            let target = origin.join(path).map_err(|_| unavailable())?;
            if target.origin() != origin.origin() { return Err(unavailable()); }
            Ok(self.client.request(method, target).header(header::ORIGIN, origin.origin().ascii_serialization()))
        }

        async fn tour_login(&self, origin: &Url, credential: &Credential) -> Http<header::HeaderValue> {
            let response = self.request(origin, Method::POST, tour_api::LOGIN)?
                .json(&json!({"email":credential.email,"password":credential.password,"rememberMe":false}))
                .send().await.map_err(|_| unavailable())?;
            if !response.status().is_success() { return Err(denied()); }
            let cookie = response.headers().get_all(header::SET_COOKIE).iter()
                .filter_map(|value| value.to_str().ok()?.split(';').next())
                .find(|pair| pair.split_once('=').is_some_and(|(name, value)| {
                    matches!(name, "voyant-admin.session_token" | "__Secure-voyant-admin.session_token") && !value.is_empty()
                })).ok_or_else(denied)?;
            let mut cookie = header::HeaderValue::from_str(cookie).map_err(|_| denied())?;
            cookie.set_sensitive(true);
            Ok(cookie)
        }

        async fn tour_member(&self, origin: &Url, cookie: &header::HeaderValue, email: &str) -> Http<Option<Value>> {
            let members = self.request(origin, Method::GET, tour_api::MEMBERS)?
                .header(header::COOKIE, cookie.clone()).send().await.map_err(|_| unavailable())?;
            let members = json_data(members).await?;
            Ok(members["data"].as_array().ok_or_else(unavailable)?.iter().find(|row| {
                row["email"].as_str().is_some_and(|value| value.eq_ignore_ascii_case(email))
            }).cloned())
        }

        async fn tour_invite(&self, origin: &Url, site: &Site, administrator: &header::HeaderValue,
            credential: &Credential, role: &str) -> Http<String> {
            let name = credential.name.as_deref().filter(|value| !value.trim().is_empty())
                .ok_or_else(forbidden)?;
            let invitation = self.request(origin, Method::POST, tour_api::INVITATIONS)?
                .header(header::COOKIE, administrator.clone())
                .json(&json!({"email":credential.email,"roleId":role})).send().await.map_err(|_| unavailable())?;
            let invitation = json_data(invitation).await?;
            let token = invitation["data"]["acceptUrl"].as_str().and_then(tour_api::invitation_token)
                .ok_or_else(unavailable)?;
            let mut request = self.request(origin, Method::POST, &format!("{}/{token}/redeem", tour_api::REDEEM))?;
            if let Some(key) = &site.publishable_key {
                let mut value = header::HeaderValue::from_str(key).map_err(|_| unavailable())?;
                value.set_sensitive(true);
                request = request.header("x-api-key", value);
            }
            let accepted = request.json(&json!({"name":name,"password":credential.password}))
                .send().await.map_err(|_| unavailable())?;
            let accepted = json_data(accepted).await?;
            accepted["data"]["id"].as_str().filter(|id| Uuid::parse_str(id).is_ok())
                .map(str::to_owned).ok_or_else(unavailable)
        }

        async fn ticket_login(&self, origin: &Url, site: &Site, credential: &Credential, role: &str)
            -> Http<header::HeaderValue> {
            let account = site.account_id.filter(|id| *id > 0).ok_or_else(unavailable)?;
            let response = self.request(origin, Method::POST, ticket_api::LOGIN)?
                .json(&json!({"account_id":account,"email":credential.email,"password":credential.password}))
                .send().await.map_err(|_| unavailable())?;
            if !response.status().is_success() { return Err(denied()); }
            let token = response.headers().get("x-auth-token").and_then(|value| value.to_str().ok())
                .filter(|value| !value.is_empty() && value.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || b"._-".contains(&byte)
                })).ok_or_else(denied)?;
            let mut cookie = header::HeaderValue::from_str(&format!("token={token}")).map_err(|_| denied())?;
            cookie.set_sensitive(true);
            let result = async {
                let member = self.request(origin, Method::GET, ticket_api::MEMBER)?
                    .header(header::COOKIE, cookie.clone()).send().await.map_err(|_| unavailable())?;
                let member = json_data(member).await?;
                if !ticket_api::member_matches(&member["data"], account, &credential.email, role) {
                    return Err(forbidden());
                }
                Ok(())
            }.await;
            if let Err(error) = result {
                let _ = self.sign_out(origin, &cookie).await;
                return Err(error);
            }
            Ok(cookie)
        }

        async fn tour_staff_login(&self, origin: &Url, site: &Site, credential: &Credential, role: &str, employee: bool)
            -> Http<header::HeaderValue> {
            let _team = self.team.lock().await;
            let administrator = self.tour_login(origin, site.manager.as_ref().ok_or_else(unavailable)?).await?;
            let result = async {
                let member = self.tour_member(origin, &administrator, &credential.email).await?;
                let (id, reactivate) = match member {
                    Some(ref row) => {
                        let id = row["id"].as_str().filter(|value| Uuid::parse_str(value).is_ok())
                            .ok_or_else(unavailable)?;
                        if credential.member_id.as_deref().is_some_and(|bound| bound != id) { return Err(forbidden()); }
                        let reactivate = row["status"].as_str() == Some("deactivated");
                        if reactivate && !(employee && credential.member_id.as_deref() == Some(id)) {
                            return Err(forbidden());
                        }
                        (id.to_owned(), reactivate)
                    }
                    None if employee && credential.member_id.is_none() => (
                        self.tour_invite(origin, site, &administrator, credential, role).await?, false
                    ),
                    _ => return Err(forbidden()),
                };
                if reactivate {
                    let activation = self.request(origin, Method::PUT, &format!("{}/{id}/activation", tour_api::MEMBERS))?
                        .header(header::COOKIE, administrator.clone()).send().await.map_err(|_| unavailable())?;
                    if json_data(activation).await?["data"]["status"].as_str() != Some("active") { return Err(forbidden()); }
                }
                let cookie = match self.tour_login(origin, credential).await {
                    Ok(cookie) => cookie,
                    Err(error) => {
                        if reactivate { let _ = self.tour_deactivate(origin, &administrator, &id).await; }
                        return Err(error);
                    }
                };
                let check = async {
                    let session = self.request(origin, Method::GET, tour_api::SESSION)?
                        .header(header::COOKIE, cookie.clone()).send().await.map_err(|_| unavailable())?;
                    if json_data(session).await?["user"]["id"].as_str() != Some(id.as_str()) {
                        return Err(denied());
                    }
                    if let Some(row) = member.as_ref() && row["roleId"].as_str() != Some(role) {
                        if !employee || !self.module.roles().iter().any(|&(value, assignable)| {
                            assignable && row["roleId"].as_str() == Some(value)
                        }) { return Err(forbidden()); }
                        let changed = self.request(origin, Method::PUT, &format!("{}/{id}/role", tour_api::MEMBERS))?
                            .header(header::COOKIE, administrator.clone()).json(&json!({"roleId":role}))
                            .send().await.map_err(|_| unavailable())?;
                        if json_data(changed).await?["data"]["roleId"].as_str() != Some(role) {
                            return Err(forbidden());
                        }
                    } else if member.is_none() {
                        let created = self.tour_member(origin, &administrator, &credential.email).await?
                            .ok_or_else(forbidden)?;
                        if created["id"].as_str() != Some(id.as_str()) || created["roleId"].as_str() != Some(role)
                            || created["status"].as_str() != Some("active")
                        {
                            return Err(forbidden());
                        }
                    }
                    Ok(())
                }.await;
                if let Err(error) = check {
                    if reactivate { let _ = self.tour_deactivate(origin, &administrator, &id).await; }
                    let _ = self.sign_out(origin, &cookie).await;
                    return Err(error);
                }
                Ok(cookie)
            }.await;
            let _ = self.sign_out(origin, &administrator).await;
            result
        }

        async fn open(&self, scope: Scope, key: &str, role: &str) -> Http<()> {
            if nodeon::cid::canonical_person_search_cid(&scope.person).as_deref() != Some(scope.person.as_str()) {
                return Err(forbidden());
            }
            let (site, origin) = self.site(&scope.cid).await?;
            let credential: Credential = binding(&format!("{}/{}/{}", self.module.id(), scope.cid, scope.person))
                .await?.ok_or_else(|| fail(StatusCode::FORBIDDEN, "未绑定本机构员工账号"))?;
            let cookie = match self.module {
                Module::Ticket => self.ticket_login(&origin, &site, &credential, role).await?,
                Module::Tour => self.tour_staff_login(&origin, &site, &credential, role, scope.grants.is_some()).await?,
            };
            let session = Session { scope, origin, cookie, binding: Uuid::new_v4(),
                until: Instant::now() + SESSION_AGE };
            if let Some(grants) = &session.scope.grants {
                let current = self.staff_access(&session.scope.cid, &session.scope.person);
                if current.as_ref().ok() != Some(grants) {
                    // 离任可能发生在上游开户期间，原生账号建立后再核对是否需要停用。
                    if self.module == Module::Tour && current.as_ref().ok().is_some_and(Vec::is_empty) {
                        self.schedule_offboarding(session.scope.cid.clone(), session.scope.person.clone());
                    }
                    self.schedule_revocation(session);
                    return Err(current.err().unwrap_or_else(forbidden));
                }
            }
            let old = self.sessions.lock().await.insert(key.to_owned(), session);
            if let Some(old) = old { self.schedule_revocation(old); }
            Ok(())
        }

        async fn check(&self, cid: &str, key: &str) -> Http<Session> {
            let session = self.sessions.lock().await.get(key).cloned().ok_or_else(denied)?;
            if session.scope.cid != cid { return Err(denied()); }
            let grants = session.scope.grants.as_ref().map(|_| self.staff_access(cid, &session.scope.person));
            let current = grants.as_ref().and_then(|grants| grants.as_ref().ok());
            if session.until <= Instant::now() || !session.scope.permits(cid, current) {
                let session = self.sessions.lock().await.remove(key);
                if let Some(session) = session { self.schedule_revocation(session); }
                return Err(denied());
            }
            Ok(session)
        }

        fn schedule_revocation(&self, session: Session) {
            let backend = self.clone();
            tokio::spawn(async move {
                if retry(|| backend.sign_out(&session.origin, &session.cookie)).await.is_err() {
                    eprintln!("原生业务会话注销尚未确认：{}", backend.module.id());
                }
            });
        }

        fn schedule_offboarding(&self, cid: String, person: String) {
            let backend = self.clone();
            tokio::spawn(async move {
                if retry(|| backend.offboard_tour(&cid, &person)).await.is_err() {
                    eprintln!("活动原生员工停用尚未确认");
                }
            });
        }

        async fn sign_out(&self, origin: &Url, cookie: &header::HeaderValue) -> Http<()> {
            let reply = self.request(origin, Method::POST, self.module.logout())?
                .header(header::COOKIE, cookie.clone()).send().await.map_err(|_| unavailable())?;
            if !reply.status().is_success() && reply.status() != StatusCode::UNAUTHORIZED { return Err(unavailable()); }
            let path = match self.module { Module::Ticket => ticket_api::MEMBER, Module::Tour => tour_api::SESSION };
            let check = self.request(origin, Method::GET, path)?.header(header::COOKIE, cookie.clone())
                .send().await.map_err(|_| unavailable())?;
            if matches!(check.status(), StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) { return Ok(()); }
            if self.module == Module::Tour && json_data(check).await?.is_null() { return Ok(()); }
            Err(unavailable())
        }

        async fn tour_deactivate(&self, origin: &Url, manager: &header::HeaderValue, id: &str) -> Http<()> {
            let reply = self.request(origin, Method::DELETE, &format!("{}/{id}", tour_api::MEMBERS))?
                .header(header::COOKIE, manager.clone()).send().await.map_err(|_| unavailable())?;
            if json_data(reply).await?["data"]["status"].as_str() != Some("deactivated") { return Err(unavailable()); }
            Ok(())
        }

        async fn stop_departed_member(&self, origin: &Url, manager: &header::HeaderValue,
            credential: &Credential, departed: impl FnOnce() -> Http<bool>) -> Http<()> {
            let Some(member) = self.tour_member(origin, manager, &credential.email).await? else { return Ok(()); };
            let id = member["id"].as_str().filter(|value| Uuid::parse_str(value).is_ok()).ok_or_else(unavailable)?;
            if credential.member_id.as_deref().is_some_and(|bound| bound != id) { return Err(forbidden()); }
            if member["status"].as_str() == Some("deactivated") { return Ok(()); }
            if !self.module.roles().iter().any(|&(role, assignable)| assignable && member["roleId"].as_str() == Some(role)) {
                return Err(forbidden());
            }
            if !departed()? { return Ok(()); }
            self.tour_deactivate(origin, manager, id).await
        }

        async fn offboard_tour(&self, cid: &str, person: &str) -> Http<()> {
            let departed = || self.staff_access(cid, person).map(|grants| grants.is_empty());
            if !departed()? { return Ok(()); }
            let Some(credential): Option<Credential> = binding(&format!("{}/{cid}/{person}", self.module.id())).await?
                else { return Ok(()); };
            let (site, origin) = self.site(cid).await?;
            let _team = self.team.lock().await;
            let manager = self.tour_login(&origin, site.manager.as_ref().ok_or_else(unavailable)?).await?;
            let result = self.stop_departed_member(&origin, &manager, &credential, departed).await;
            let _ = self.sign_out(&origin, &manager).await;
            result
        }

        async fn forward(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
            let (parts, body) = request.into_parts();
            let path = parts.uri.path();
            if !self.upstream_path(path) { return Err(fail(StatusCode::NOT_FOUND, "业务路径不存在")); }
            let ticket_team = path == "/api/users" || path.starts_with("/api/users/")
                && !(path == "/api/users/me" || path.starts_with("/api/users/me/"));
            if !matches!(parts.method, Method::GET | Method::HEAD)
                && (ticket_team || path.starts_with("/api/v1/admin/team/")
                    || path.starts_with("/api/auth/"))
            {
                return Err(forbidden());
            }
            let body = to_bytes(body, 16 * 1024 * 1024).await
                .map_err(|_| fail(StatusCode::PAYLOAD_TOO_LARGE, "业务请求过大"))?;
            let session = self.check(cid, key).await?;
            let mut target = session.origin.clone();
            target.set_path(path);
            if target.path() != path { return Err(fail(StatusCode::BAD_REQUEST, "业务路径无效")); }
            target.set_query(parts.uri.query());
            let mut outgoing = self.client.request(parts.method, target.clone())
                .header(header::ORIGIN, session.origin.origin().ascii_serialization())
                .header(header::COOKIE, session.cookie);
            for name in ["accept", "accept-language", "content-type", "if-none-match", "if-modified-since"] {
                if let Some(value) = parts.headers.get(name) { outgoing = outgoing.header(name, value); }
            }
            let upstream = outgoing.body(body).send().await.map_err(|_| unavailable())?;
            let status = upstream.status();
            if status == StatusCode::UNAUTHORIZED { return Err(denied()); }
            let mut headers = HeaderMap::new();
            for name in ["content-type", "content-disposition", "etag", "content-security-policy", "x-frame-options"] {
                if let Some(value) = upstream.headers().get(name) { headers.insert(name, value.clone()); }
            }
            if let Some(location) = upstream.headers().get(header::LOCATION) {
                let redirect = target.join(location.to_str().map_err(|_| unavailable())?).map_err(|_| unavailable())?;
                if redirect.origin() != target.origin() { return Err(unavailable()); }
                if matches!(redirect.path(), "/login" | "/sign-in") { return Err(denied()); }
                let mut location = redirect.path().to_owned();
                if let Some(query) = redirect.query() { location.push('?'); location.push_str(query); }
                if let Some(fragment) = redirect.fragment() { location.push('#'); location.push_str(fragment); }
                headers.insert(header::LOCATION, location.parse().map_err(|_| unavailable())?);
            }
            let body = upstream.bytes().await.map_err(|_| unavailable())?;
            Ok((status, headers, Body::from(body)).into_response())
        }
    }

    impl Backend for NativeStaff {
        fn verify(&self) -> Result<(), String> { Ok(()) }
        fn workbench(&self) -> &'static str { BUSINESS }
        fn business_entry(&self) -> Option<&'static str> { Some(self.module.entry()) }
        fn tuyuwork_enabled(&self) -> bool { true }

        fn staff_access(&self, cid: &str, person: &str) -> Http<Grants> {
            let db = nodeon::application_state(self.store.clone())
                .and_then(|state| state.db.worker_database(cid, Application::Private)).map_err(|_| unavailable())?;
            let mut grants = onapp_private::staff::authorization(&db, cid, person, self.module.id())
                .map_err(|_| unavailable())?;
            grants.retain(|(role, _)| self.module.roles().contains(&(role.as_str(), true)));
            Ok(grants)
        }

        fn sign_in<'a>(&'a self, cid: &'a str, person: &'a str, key: &'a str) -> Operation<'a, ()> {
            Box::pin(self.open(Scope::new(cid, person, None), key,
                match self.module { Module::Ticket => "ADMIN", Module::Tour => "admin" }))
        }

        fn staff_web<'a>(&'a self, cid: &'a str, person: &'a str, key: &'a str) -> Operation<'a, String> {
            Box::pin(async move {
                let grants = self.staff_access(cid, person)?;
                let role = self.module.role(&grants).ok_or_else(forbidden)?;
                self.open(Scope::new(cid, person, Some(grants)), key, role).await?;
                Ok(self.module.entry().into())
            })
        }

        fn business_session<'a>(&'a self, cid: &'a str, key: &'a str) -> Operation<'a, (Uuid, &'static str)> {
            Box::pin(async move { Ok((self.check(cid, key).await?.binding, self.module.entry())) })
        }

        fn upstream_path(&self, path: &str) -> bool {
            if path.contains('%') || path.contains('\\') || path.contains("//") { return false; }
            if self.upstream_logout(path) { return true; }
            if path.starts_with("/api/auth/") {
                return self.module == Module::Tour && matches!(path, "/api/auth/status" | "/api/auth/me"
                    | "/api/auth/shell-bootstrap" | "/api/auth/bootstrap-status" | "/api/auth/organization/list-members");
            }
            !path.starts_with("/api/onapp/") && !path.starts_with("/api/v1/public/invitations/")
        }

        fn upstream_logout(&self, path: &str) -> bool {
            path == self.module.logout() || matches!(path, "/login" | "/sign-in" | "/logout")
        }

        fn admin<'a>(&'a self, cid: &'a str, key: &'a str, request: Request) -> Operation<'a, Response> {
            Box::pin(self.forward(cid, key, request))
        }

        fn public(&self, _: Url, _: Request) -> Operation<'_, Response> {
            Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "业务域名不匹配")) })
        }

        fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
            Box::pin(async move {
                let session = self.sessions.lock().await.remove(key);
                if let Some(session) = session { self.schedule_revocation(session); }
            })
        }
    }

    #[cfg(test)]
    native_staff_tests!();
}

#[cfg(any(feature = "tuyufood", feature = "tuyuhotel", feature = "tuyufactory"))]
mod frappe_site {
    use super::*;
    use axum::{body::{Body, to_bytes}, http::{HeaderMap, header}, response::IntoResponse};
    use onpsql::institution::{Application, institution_cid};
    use std::{collections::{BTreeMap, BTreeSet}, process::Stdio, time::{Duration, Instant}};
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        process::{Child, ChildStdout, Command},
        sync::Mutex,
    };

    type Tenant = Arc<Mutex<Option<Site>>>;

    struct Profile {
        application: Application,
        origin: &'static str,
        entry: &'static str,
        assets: &'static str,
        bundle: &'static str,
        pages: &'static [&'static str],
        files: &'static [&'static str],
        staff_roles: &'static [(&'static str, bool)],
    }

    struct FrappeSite {
        profile: Profile,
        runtime: PathBuf,
        data: PathBuf,
        certificate: PathBuf,
        key: PathBuf,
        origin: Url,
        store: onpsql::Store,
        sites: Mutex<BTreeMap<String, Tenant>>,
        sessions: Mutex<BTreeMap<String, Session>>,
    }

    #[derive(Clone)]
    struct Session {
        cid: String,
        sid: String,
        staff: Option<(String, Vec<(String, String)>)>,
        entry: &'static str,
        binding: Uuid,
        until: Instant,
    }

    struct Site {
        process: Child,
        output: BufReader<ChildStdout>,
        origin: Url,
        client: reqwest::Client,
    }

    impl Site {
        async fn session_request(&mut self, request: Value) -> Http<Value> {
            let mut input = serde_json::to_vec(&request).map_err(|_| unavailable())?;
            input.push(b'\n');
            let mut line = String::new();
            let exchange = tokio::time::timeout(Duration::from_secs(15), async {
                self.process.stdin.as_mut().ok_or_else(unavailable)?
                    .write_all(&input).await.map_err(|_| unavailable())?;
                self.output.read_line(&mut line).await.map_err(|_| unavailable())?;
                serde_json::from_str(&line).map_err(|_| unavailable())
            }).await.unwrap_or_else(|_| Err(unavailable()));
            if exchange.is_err() {
                // 超时后的回执不能被下一个请求消费，关闭管道让站点收尾退出。
                drop(self.process.stdin.take());
            }
            exchange
        }

    }

    #[cfg(feature = "tuyufood")]
    pub(super) fn food(config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
        use tuyufood::host;
        open(config, store, Profile {
            application: Application::Food,
            origin: host::ORIGIN,
            entry: host::ENTRY,
            assets: "/assets/ury/",
            bundle: "/assets/ury/ury/",
            pages: &["ury", "pos", "desk", "app"],
            files: &["bench/apps/ury/ury/www/ury.html", "bench/apps/ury/ury/www/pos.html"],
            staff_roles: host::STAFF_ROLES,
        })
    }

    #[cfg(feature = "tuyuhotel")]
    pub(super) fn hotel(config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
        use tuyuhotel::host;
        open(config, store, Profile {
            application: Application::Hotel,
            origin: host::ORIGIN,
            entry: host::ENTRY,
            assets: "/assets/kamra/frontend/",
            bundle: "/assets/kamra/frontend/",
            pages: &["kamra"],
            files: &["bench/apps/kamra/kamra/www/kamra.py", "bench/sites/assets/kamra/frontend/index.html"],
            staff_roles: host::STAFF_ROLES,
        })
    }

    #[cfg(feature = "tuyufactory")]
    pub(super) fn factory(config: &Config, store: &onpsql::Store) -> Result<Arc<dyn Backend>, String> {
        use tuyufactory::host;
        open(config, store, Profile {
            application: Application::Factory,
            origin: host::ORIGIN,
            entry: host::ENTRY,
            assets: "/assets/erpnext/",
            bundle: "/assets/erpnext/dist/",
            pages: &["app", "desk"],
            files: &["bench/apps/frappe/frappe/www/desk.html", "bench/apps/erpnext/erpnext/hooks.py"],
            staff_roles: host::STAFF_ROLES,
        })
    }

    fn open(config: &Config, store: &onpsql::Store, profile: Profile) -> Result<Arc<dyn Backend>, String> {
        if config.module.url != profile.origin || config.module.id != profile.application.module() {
            return Err("模块域名与业务合同不符".into());
        }
        let resources = config.assets.parent().ok_or("业务资源路径无效")?;
        Ok(Arc::new(FrappeSite {
            profile,
            runtime: resources.join("modules").join(&config.module.id).join("runtime"),
            data: config.data.clone(),
            certificate: config.certificate.clone(),
            key: config.key.clone(),
            origin: config.origin.clone(),
            store: store.clone(),
            sites: Mutex::default(),
            sessions: Mutex::default(),
        }))
    }

    fn unavailable() -> crate::web::HttpError {
        fail(StatusCode::SERVICE_UNAVAILABLE, "业务站点暂未就绪")
    }

    fn secret(directory: &private::Directory, data: &Path, name: &str) -> Result<String, String> {
        if let Some(mut file) = directory.open_file(name)? {
            let mut value = String::new();
            file.read_to_string(&mut value).map_err(|_| "读取站点凭据失败")?;
            return if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                Ok(value)
            } else {
                Err("站点凭据格式无效".into())
            };
        }
        let value = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        private::write_secret_bytes_atomic(&data.join(name), value.as_bytes())?;
        Ok(value)
    }

    fn runtime_command(runtime: &Path, mode: &str) -> Http<Command> {
        let pg = std::env::var_os("ONAPP_PG_BIN").ok_or_else(unavailable)?;
        let paths = std::env::join_paths([PathBuf::from(pg), PathBuf::from("/usr/bin"), PathBuf::from("/bin")])
            .map_err(|_| unavailable())?;
        let mut command = Command::new(runtime.join("python/bin/python3"));
        command.arg("-IB").arg(runtime.join("runtime.py")).arg(mode)
            .env("PATH", paths).env("PYTHONHOME", runtime.join("python"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        Ok(command)
    }

    async fn revoke_from_disk(runtime: &Path, data: &Path, module: &str, site: &str, session: &Session) -> Http<()> {
        tokio::time::timeout(Duration::from_secs(15), async {
            let mut process = runtime_command(runtime, "revoke")?.kill_on_drop(true)
                .spawn().map_err(|_| unavailable())?;
            let mut input = serde_json::to_vec(&serde_json::json!({
                "module":module, "site":site, "data":data.join(&session.cid), "sid":session.sid,
            })).map_err(|_| unavailable())?;
            input.push(b'\n');
            process.stdin.take().ok_or_else(unavailable)?.write_all(&input).await.map_err(|_| unavailable())?;
            let result = process.wait_with_output().await.map_err(|_| unavailable())?;
            if !result.status.success() { return Err(unavailable()); }
            let reply: Value = serde_json::from_slice(&result.stdout).map_err(|_| unavailable())?;
            if reply["closed"].as_bool() != Some(true) { return Err(unavailable()); }
            Ok(())
        }).await.map_err(|_| unavailable())?
    }

    impl FrappeSite {
        async fn start(&self, cid: &str) -> Http<Site> {
            let cid = institution_cid(cid).map_err(|_| unavailable())?;
            let company = nodeon::chain_runtime::institution_lookup(&cid).await
                .map_err(|_| unavailable())?.ok_or_else(unavailable)?;
            let company = String::from_utf8(company.full_name_zh).map_err(|_| unavailable())?;
            if company.trim().is_empty() {
                return Err(fail(StatusCode::CONFLICT, "缺少已核实的机构名称"));
            }
            let data = self.data.join(&cid);
            let directory = private::Directory::open(&data, true).map_err(|_| unavailable())?;
            let password = secret(&directory, &data, "administrator").map_err(|_| unavailable())?;
            let database_password = secret(&directory, &data, "database").map_err(|_| unavailable())?;
            let store = self.store.clone();
            let application = self.profile.application;
            let role_password = database_password.clone();
            let database = tokio::task::spawn_blocking(move || {
                store.application_database(application, &cid, &role_password)
            }).await.map_err(|_| unavailable())?.map_err(|_| unavailable())?;
            let name = self.origin.host_str().ok_or_else(unavailable)?;
            // 站点应用清单由锁定构建产物交付，数据库归属由机构库接口核对。
            let config = serde_json::json!({
                "module": application.module(), "site": name, "origin": self.origin.origin().ascii_serialization(),
                "database": database.name, "db_user": database.role, "db_host": database.host,
                "db_port": database.port, "schema": database.schema, "db_password": database_password,
                "admin_password": password, "country": "China", "company": company, "company_abbr": "URY",
                "certificate": self.certificate, "key": self.key, "data": data,
            });
            let mut process = runtime_command(&self.runtime, "serve")?.spawn().map_err(|_| unavailable())?;
            let mut input = serde_json::to_vec(&config).map_err(|_| unavailable())?;
            input.push(b'\n');
            process.stdin.as_mut().ok_or_else(unavailable)?.write_all(&input).await.map_err(|_| unavailable())?;
            let mut line = String::new();
            let mut output = BufReader::new(process.stdout.take().ok_or_else(unavailable)?);
            tokio::time::timeout(Duration::from_secs(480), output.read_line(&mut line)).await
                .map_err(|_| unavailable())?.map_err(|_| unavailable())?;
            let port = serde_json::from_str::<Value>(&line).ok().and_then(|ready| ready["port"].as_u64())
                .and_then(|port| u16::try_from(port).ok()).filter(|port| *port >= 1024)
                .ok_or_else(unavailable)?;
            let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            let certificate = std::fs::read(&self.certificate).map_err(|_| unavailable())?;
            let client = reqwest::Client::builder().no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30)).connect_timeout(Duration::from_secs(3))
                .add_root_certificate(reqwest::Certificate::from_pem(&certificate).map_err(|_| unavailable())?)
                .resolve(name, address).build().map_err(|_| unavailable())?;
            let mut origin = self.origin.clone();
            origin.set_port(Some(port)).map_err(|_| unavailable())?;
            let probe = origin.join("/api/method/ping").map_err(|_| unavailable())?;
            tokio::time::timeout(Duration::from_secs(25), async {
                loop {
                    if process.try_wait().map_err(|_| unavailable())?.is_some() {
                        return Err(unavailable());
                    }
                    if client.get(probe.clone()).send().await.is_ok_and(|reply| reply.status().is_success()) {
                        return Ok(());
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }).await.map_err(|_| unavailable())??;
            Ok(Site { process, output, origin, client })
        }

        async fn sign_in_site(&self, cid: &str, person: &str, key: &str, staff: Option<Vec<(String, String)>>) -> Http<String> {
            let tenant = self.sites.lock().await.entry(cid.to_owned()).or_default().clone();
            let mut site = tenant.lock().await;
            if site.as_mut().is_none_or(|site| site.process.stdin.is_none() || !matches!(site.process.try_wait(), Ok(None))) {
                *site = Some(self.start(cid).await?);
            }
            let site = site.as_mut().ok_or_else(unavailable)?;
            let roles = staff.as_ref().map(|roles| roles.iter().map(|(name, _)| name).collect::<Vec<_>>());
            let identity = site.session_request(serde_json::json!({"person":person, "roles":roles})).await?;
            let sid = identity.get("sid").and_then(Value::as_str)
                .filter(|sid| (16..=128).contains(&sid.len()) && sid.bytes().all(|byte| byte.is_ascii_alphanumeric()))
                .ok_or_else(unavailable)?;
            let entry = match (self.profile.application, roles.as_deref()) {
                (Application::Food, Some(roles)) if roles.iter().any(|role|
                    matches!(role.as_str(), "URY Captain" | "URY Cashier")) => "/pos",
                (Application::Hotel, Some(roles)) if roles.iter().all(|role| role.as_str() == "Housekeeping") => "/kamra/hk",
                _ => self.profile.entry,
            };
            let session = Session {cid: cid.to_owned(), sid: sid.to_owned(), staff: staff.map(|roles| (person.to_owned(), roles)), entry, binding: Uuid::new_v4(),
                until: Instant::now() + Duration::from_secs(900)};
            let user = identity.get("user").and_then(Value::as_str).unwrap_or_default();
            let workbench = if session.staff.is_some() {
                tokio::time::timeout(Duration::from_secs(15), async {
                    let cookie = format!("sid={sid}");
                    let identity = self.business_data(site, &cookie, "frappe.auth.get_logged_user", None, Value::Null).await?;
                    let url = site.origin.join(entry).map_err(|_| unavailable())?;
                    let page = site.client.get(url).header(header::COOKIE, cookie).send().await.map_err(|_| unavailable())?;
                    if user.is_empty() || identity.as_str() != Some(user) || !page.status().is_success() {
                        return Err(unavailable());
                    }
                    Ok(())
                }).await.unwrap_or_else(|_| Err(unavailable()))
            } else {
                tokio::time::timeout(Duration::from_secs(15), self.verify_workbench(site, user, &format!("sid={sid}")))
                    .await.unwrap_or_else(|_| Err(unavailable()))
            };
            if let Err(error) = workbench {
                self.retry_revocation(session);
                return Err(error);
            }
            let mut sessions = self.sessions.lock().await;
            sessions.retain(|_, session| session.until > Instant::now());
            sessions.insert(key.to_owned(), session);
            Ok(entry.into())
        }

        async fn business_data(&self, site: &Site, cookie: &str, method: &str,
            csrf: Option<&str>, params: Value) -> Http<Value>
        {
            let mut url = site.origin.join(&format!("/api/method/{method}")).map_err(|_| unavailable())?;
            let request = if let Some(csrf) = csrf {
                site.client.post(url)
                    .header(header::ORIGIN, self.origin.origin().ascii_serialization())
                    .header("x-frappe-csrf-token", csrf)
                    .json(&params)
            } else {
                if let Some(params) = params.as_object() {
                    url.query_pairs_mut().extend_pairs(params.iter().filter_map(|(name, value)| {
                        Some((name.as_str(), value.as_str()?))
                    }));
                }
                site.client.get(url)
            };
            let response = request.header(header::COOKIE, cookie).send().await.map_err(|_| unavailable())?;
            if !response.status().is_success() { return Err(unavailable()); }
            let data: Value = response.json().await.map_err(|_| unavailable())?;
            if data.get("exc").is_some() || data.get("exc_type").is_some() { return Err(unavailable()); }
            data.get("message").cloned().ok_or_else(unavailable)
        }

        async fn first_screen(&self, site: &Site, user: &str, cookie: &str, csrf: &str, html: &str) -> Http<()> {
            if user.is_empty() { return Err(unavailable()); }
            if matches!(self.profile.application, Application::Hotel) {
                let (identity, properties) = tokio::try_join!(
                    self.business_data(site, cookie, "kamra.api.whoami", Some(csrf), serde_json::json!({})),
                    self.business_data(site, cookie, "kamra.api.my_properties", Some(csrf), serde_json::json!({})),
                )?;
                if identity["user"].as_str() != Some(user)
                    || !identity["roles"].as_array().is_some_and(|roles| roles.iter().any(|role| role == "Hotel Admin"))
                {
                    return Err(unavailable());
                }
                let property = properties.as_array().and_then(|items| items.first())
                    .and_then(|item| item["name"].as_str()).filter(|name| !name.is_empty()).ok_or_else(unavailable)?;
                let query = serde_json::json!({"property":property});
                let (modules, snapshot, dashboard) = tokio::try_join!(
                    self.business_data(site, cookie, "kamra.api.enabled_modules", Some(csrf), query.clone()),
                    self.business_data(site, cookie, "kamra.api.front_desk_snapshot", Some(csrf), query.clone()),
                    self.business_data(site, cookie, "kamra.dashboards.property_dashboard", Some(csrf), query),
                )?;
                if !modules.as_array().is_some_and(|modules| modules.iter().any(|module| module == "front-desk"))
                    || !snapshot["rooms"].is_array() || dashboard["property"].as_str() != Some(property)
                {
                    return Err(unavailable());
                }
            } else if matches!(self.profile.application, Application::Factory) {
                let identity = self.business_data(site, cookie, "frappe.auth.get_logged_user", None, Value::Null).await?;
                if identity.as_str() != Some(user) { return Err(unavailable()); }
            } else {
                // URY 的页面守卫读取原生启动角色和安装向导状态。
                let (_, boot) = html.split_once("frappe.boot = JSON.parse(").ok_or_else(unavailable)?;
                let boot = serde_json::Deserializer::from_str(boot).into_iter::<String>().next()
                    .ok_or_else(unavailable)?.map_err(|_| unavailable())?;
                let boot: Value = serde_json::from_str(&boot).map_err(|_| unavailable())?;
                let roles = boot["user"]["roles"].as_array().or_else(|| boot["user_roles"].as_array());
                if !roles.is_some_and(|roles| roles.iter().any(|role| role == "URY Manager")) {
                    return Err(unavailable());
                }
                let (identity, branches, wizard) = tokio::try_join!(
                    self.business_data(site, cookie, "frappe.auth.get_logged_user", None, Value::Null),
                    self.business_data(site, cookie, "ury.ury.api.minimal.business_setup.get_branches", Some(csrf), serde_json::json!({})),
                    self.business_data(site, cookie, "ury.ury.api.minimal.setup_organization.get_wizard_status", Some(csrf), serde_json::json!({})),
                )?;
                if identity.as_str() != Some(user) || wizard["step1_complete"].as_bool() != Some(true)
                    || wizard["step2_complete"].as_bool() != Some(true)
                {
                    return Err(unavailable());
                }
                let branch = branches.as_array().and_then(|items| items.first())
                    .and_then(|item| item["id"].as_str()).filter(|name| !name.is_empty()).ok_or_else(unavailable)?;
                let query = serde_json::json!({"branch":branch});
                let recent = serde_json::json!({"branch":branch,"limit":10});
                let (summary, charts, transactions) = tokio::try_join!(
                    self.business_data(site, cookie, "ury.ury.api.dashboard.get_dashboard_summary", None, query.clone()),
                    self.business_data(site, cookie, "ury.ury.api.dashboard.get_dashboard_charts", Some(csrf), query),
                    self.business_data(site, cookie, "ury.ury.api.dashboard.get_recent_transactions", Some(csrf), recent),
                )?;
                if !summary["today_orders"].is_number() || !charts["sales_trend"].is_array() || !transactions.is_array() {
                    return Err(unavailable());
                }
            }
            Ok(())
        }

        fn asset_path(&self, reference: &str, parent: Option<&str>) -> Option<String> {
            let path = if reference.starts_with(self.profile.assets) {
                reference.to_owned()
            } else if let Some(relative) = reference.strip_prefix("./") {
                format!("{}/{}", parent?.rsplit_once('/')?.0, relative)
            } else if reference.starts_with("assets/") {
                format!("{}{reference}", self.profile.bundle)
            } else {
                return None;
            };
            if !path.starts_with(self.profile.assets) || path[1..].split('/').any(|part| {
                part.is_empty() || matches!(part, "." | "..")
                    || !part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte))
            }) {
                return None;
            }
            let (_, extension) = path.rsplit_once('.')?;
            matches!(extension, "js" | "css" | "woff" | "woff2" | "ttf" | "svg" | "png" | "ico" |
                "jpg" | "jpeg" | "webp" | "gif" | "wasm").then_some(path)
        }

        async fn check_asset(site: &Site, cookie: &str, path: &str) -> Http<()> {
            let url = site.origin.join(path).map_err(|_| unavailable())?;
            let response = site.client.head(url).header(header::COOKIE, cookie).send().await.map_err(|_| unavailable())?;
            let content = response.headers().get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or_default();
            if !response.status().is_success() || response.headers().get(header::CONTENT_LENGTH).is_none_or(|value| value == "0")
                || (path.ends_with(".js") && !content.contains("javascript"))
                || (path.ends_with(".css") && !content.starts_with("text/css"))
            {
                return Err(unavailable());
            }
            Ok(())
        }

        async fn first_screen_assets(&self, site: &Site, cookie: &str, html: &str) -> Http<()> {
            let mut direct = BTreeSet::new();
            for tag in html.split('<').filter_map(|part| part.split_once('>').map(|(tag, _)| tag)) {
                let attr = if tag.starts_with("script ") { " src=" }
                    else if tag.starts_with("link ") { " href=" } else { continue };
                let Some((_, value)) = tag.split_once(attr) else { continue };
                let Some(quote @ ('"' | '\'')) = value.chars().next() else { continue };
                let Some((reference, _)) = value[1..].split_once(quote) else { continue };
                if let Some(path) = self.asset_path(reference, None) {
                    direct.insert(path);
                }
            }
            if ![".js", ".css"].into_iter().all(|suffix| direct.iter().any(|path| path.ends_with(suffix))) {
                return Err(unavailable());
            }

            // 站点的 /assets 指向随包文件。沿 Vite 的引用检查延迟加载模块和样式资源。
            let mut pending: Vec<_> = direct.iter().cloned().collect();
            let mut checked = BTreeSet::new();
            let mut hotel_today = false;
            while let Some(path) = pending.pop() {
                if !checked.insert(path.clone()) { continue; }
                let file = self.runtime.join("bench/sites").join(path.trim_start_matches('/'));
                let metadata = tokio::fs::metadata(&file).await.map_err(|_| unavailable())?;
                if !metadata.is_file() || metadata.len() == 0 { return Err(unavailable()); }
                let today = path.rsplit('/').next().is_some_and(|name| name.starts_with("Today-") && name.ends_with(".js"));
                if direct.contains(&path) || today { Self::check_asset(site, cookie, &path).await?; }
                hotel_today |= today;
                if path.ends_with(".js") || path.ends_with(".css") {
                    let source = tokio::fs::read_to_string(file).await.map_err(|_| unavailable())?;
                    pending.extend(source.split(|character: char| {
                        character.is_ascii_whitespace() || ['"', '\'', '(', ')', '`'].contains(&character)
                    }).filter_map(|reference| self.asset_path(reference, Some(&path))));
                }
            }
            if matches!(self.profile.application, Application::Hotel) && !hotel_today { return Err(unavailable()); }
            Ok(())
        }

        async fn verify_workbench(&self, site: &Site, user: &str, cookie: &str) -> Http<()> {
            let url = site.origin.join(self.profile.entry).map_err(|_| unavailable())?;
            let page = site.client.get(url).header(header::COOKIE, cookie).send().await.map_err(|_| unavailable())?;
            if !page.status().is_success()
                || !page.headers().get(header::CONTENT_TYPE).is_some_and(|value| value.as_bytes().starts_with(b"text/html"))
                || page.headers().get("x-frame-options").is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"deny"))
            {
                return Err(unavailable());
            }
            let body = page.bytes().await.map_err(|_| unavailable())?;
            let html = std::str::from_utf8(&body).map_err(|_| unavailable())?;
            if matches!(self.profile.application, Application::Factory) {
                return self.first_screen(site, user, cookie, "", html).await;
            }
            let csrf = html.split_once("window.csrf_token = \"").and_then(|(_, rest)| rest.split('"').next())
                .filter(|value| !value.is_empty() && *value != "None"
                    && value.bytes().all(|byte| byte.is_ascii_alphanumeric())).ok_or_else(unavailable)?;
            tokio::try_join!(
                self.first_screen(site, user, cookie, csrf, html),
                self.first_screen_assets(site, cookie, html),
            )?;
            Ok(())
        }

        async fn session(&self, cid: &str, key: &str) -> Http<Session> {
            let session = self.sessions.lock().await.get(key)
                .filter(|session| session.cid == cid && session.until > Instant::now())
                .cloned().ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "业务会话已结束"))?;
            if let Some((person, roles)) = &session.staff
                && self.staff_access(cid, person)? != *roles
            {
                self.logout(key).await;
                return Err(fail(StatusCode::UNAUTHORIZED, "员工岗位已变化，请重新登录"));
            }
            Ok(session)
        }

        fn retry_revocation(&self, session: Session) {
            let runtime = self.runtime.clone();
            let data = self.data.clone();
            let module = self.profile.application.module();
            let site = self.origin.host_str().unwrap_or_default().to_owned();
            tokio::spawn(async move {
                while Instant::now() < session.until {
                    if revoke_from_disk(&runtime, &data, module, &site, &session).await.is_ok() { return; }
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                eprintln!("原生业务注销在会话到期前未确认：{module}");
            });
        }

        async fn forward(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
            if !self.upstream_path(request.uri().path()) {
                return Err(fail(StatusCode::NOT_FOUND, "业务接口不存在"));
            }
            let tenant = self.sites.lock().await.get(cid).cloned().ok_or_else(unavailable)?;
            let (client, mut url) = {
                let site = tenant.lock().await;
                let site = site.as_ref().ok_or_else(unavailable)?;
                (site.client.clone(), site.origin.clone())
            };
            let (parts, body) = request.into_parts();
            url.set_path(parts.uri.path());
            if url.path() != parts.uri.path() {
                return Err(fail(StatusCode::BAD_REQUEST, "业务请求路径无效"));
            }
            url.set_query(parts.uri.query());
            let mut headers = HeaderMap::new();
            for name in ["accept", "accept-language", "content-type", "x-frappe-csrf-token", "if-none-match", "if-modified-since"] {
                if let Some(value) = parts.headers.get(name) {
                    headers.insert(name, value.clone());
                }
            }
            let body = to_bytes(body, 16 * 1024 * 1024).await
                .map_err(|_| fail(StatusCode::PAYLOAD_TOO_LARGE, "业务请求过大"))?;
            let sid = format!("sid={}", self.session(cid, key).await?.sid);
            let upstream = client.request(parts.method, url.clone()).headers(headers)
                .header(header::ORIGIN, self.origin.origin().ascii_serialization())
                .header(header::COOKIE, sid).body(body).send().await.map_err(|_| unavailable())?;
            let status = upstream.status();
            let mut headers = HeaderMap::new();
            for name in ["content-type", "content-disposition", "cache-control", "etag", "last-modified", "content-security-policy", "x-frame-options"] {
                if let Some(value) = upstream.headers().get(name) {
                    headers.insert(name, value.clone());
                }
            }
            if let Some(location) = upstream.headers().get(header::LOCATION).and_then(|value| value.to_str().ok()) {
                let target = url.join(location).map_err(|_| unavailable())?;
                if target.origin() != url.origin() && target.origin() != self.origin.origin() {
                    return Err(fail(StatusCode::BAD_GATEWAY, "业务跳转地址无效"));
                }
                if target.path() == "/login"
                    || matches!(self.profile.application, Application::Hotel) && target.path() == "/kamra/login"
                {
                    return Err(fail(StatusCode::UNAUTHORIZED, "业务会话已结束"));
                }
                let mut relative = target.path().to_owned();
                if let Some(query) = target.query() {
                    relative.push('?');
                    relative.push_str(query);
                }
                if let Some(fragment) = target.fragment() {
                    relative.push('#');
                    relative.push_str(fragment);
                }
                headers.insert(header::LOCATION, relative.parse().map_err(|_| unavailable())?);
            }
            let body = upstream.bytes().await.map_err(|_| unavailable())?;
            Ok((status, headers, Body::from(body)).into_response())
        }
    }

    impl Backend for FrappeSite {
        fn verify(&self) -> Result<(), String> {
            for path in ["python/bin/python3", "runtime.py", "bench/sites/apps.txt", "bench/sites/assets/assets.json"]
                .into_iter().chain(self.profile.files.iter().copied())
            {
                if !self.runtime.join(path).is_file() {
                    return Err(format!("业务安装资源缺失：{path}"));
                }
            }
            Ok(())
        }
        fn workbench(&self) -> &'static str { BUSINESS }
        fn business_entry(&self) -> Option<&'static str> { Some(self.profile.entry) }
        fn business_session<'a>(&'a self, cid: &'a str, key: &'a str) -> Operation<'a, (Uuid, &'static str)> {
            Box::pin(async move { self.session(cid, key).await.map(|session| (session.binding, session.entry)) })
        }
        fn upstream_path(&self, path: &str) -> bool {
            if matches!(path, "/api/method/login" | "/api/v1/method/login" | "/api/v2/method/login")
                || path.contains("kamra.tuyu_admin_bridge")
            {
                return false;
            }
            path.split('/').nth(1).is_some_and(|part|
                self.profile.pages.contains(&part) || matches!(part, "assets" | "api" | "files" | "private"))
        }
        fn upstream_logout(&self, path: &str) -> bool {
            matches!(path, "/api/method/logout" | "/logout")
        }
        fn staff_access(&self, cid: &str, person: &str) -> Http<Vec<(String, String)>> {
            let db = nodeon::application_state(self.store.clone())
                .and_then(|state| state.db.worker_database(cid, Application::Private))
                .map_err(|_| unavailable())?;
            let module = self.profile.application.module();
            let assignments = onapp_private::staff::authorization(&db, cid, person, module)
                .map_err(|_| unavailable())?;
            if assignments.is_empty() { return Ok(Vec::new()); }
            let roles = self.store.frappe_roles(cid, module).map_err(|_| unavailable())?;
            Ok(assignments.into_iter().filter_map(|(name, assignment)| {
                let role = roles.iter().find(|role|
                    role.name == name && role.assignable(self.profile.staff_roles))?;
                Some((name, format!("{assignment}|{}", role.revision)))
            }).collect())
        }
        fn tuyuwork_enabled(&self) -> bool { true }
        fn sign_in<'a>(&'a self, cid: &'a str, person: &'a str, key: &'a str) -> Operation<'a, ()> {
            Box::pin(async move { self.sign_in_site(cid, person, key, None).await.map(|_| ()) })
        }
        fn staff_web<'a>(&'a self, cid: &'a str, person: &'a str, key: &'a str) -> Operation<'a, String> {
            Box::pin(async move {
                let roles = self.staff_access(cid, person)?;
                if roles.is_empty() {
                    return Err(fail(StatusCode::FORBIDDEN, "员工没有当前模块岗位"));
                }
                self.sign_in_site(cid, person, key, Some(roles)).await
            })
        }
        fn admin<'a>(&'a self, cid: &'a str, key: &'a str, request: Request) -> Operation<'a, Response> {
            Box::pin(self.forward(cid, key, request))
        }
        fn public(&self, _origin: Url, _request: Request) -> Operation<'_, Response> {
            Box::pin(async { Err(fail(StatusCode::NOT_FOUND, "业务域名不匹配")) })
        }
        fn logout<'a>(&'a self, key: &'a str) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
            Box::pin(async move {
                if let Some(session) = self.sessions.lock().await.remove(key) {
                    self.retry_revocation(session);
                }
            })
        }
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
            nodeon::ApplicationAudience::Private => {
                let offboarding = native_staff::tour_offboarding(config, store)?;
                onapp_private::router(state, [
                    ("tuyufood", ("途遇餐饮", tuyufood::host::STAFF_ROLES)),
                    ("tuyuhotel", ("途遇酒店", tuyuhotel::host::STAFF_ROLES)),
                    ("tuyuticket", ("途遇票务", tuyuticket::host::STAFF_ROLES)),
                    ("tuyutour", ("途遇活动", tuyutour::host::STAFF_ROLES)),
                    ("tuyufactory", ("途遇厂家", tuyufactory::host::STAFF_ROLES)),
                ].into_iter().collect()).layer(axum::Extension(offboarding))
            }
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
