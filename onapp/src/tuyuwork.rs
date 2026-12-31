//! 链上应用共用的请求格式、HTTPS 转发及已分配站点的运行接口。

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

pub type HttpError = (StatusCode, Json<Value>);
pub type Http<T> = Result<T, HttpError>;
pub fn fail(code: StatusCode, message: impl Into<String>) -> HttpError {
    (code, Json(json!({"message": message.into()})))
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
        "x-forwarded-host",
        "x-forwarded-proto",
        "x-forwarded-for",
        "forwarded",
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

pub mod session {
    use serde::Deserialize;
    use serde_json::Value;
    use std::collections::BTreeMap;

    #[derive(Deserialize, Debug)]
    #[serde(deny_unknown_fields)]
    pub struct Call {
        pub path: String,
        pub method: String,
        #[serde(default)]
        pub query: BTreeMap<String, String>,
        pub body: Option<Value>,
    }

    pub struct Reply {
        pub status: u16,
        pub body: String,
    }

    pub fn valid_employee(name: &str) -> bool {
        !name.is_empty()
            && name.len() <= 140
            && !name.chars().any(char::is_control)
            && !["administrator", "guest"]
                .iter()
                .any(|user| name.eq_ignore_ascii_case(user))
    }
    #[cfg(feature = "site")]
    pub use super::employee::Session;
}

#[cfg(feature = "site")]
pub use runtime::{Profile, Runtime, login};

#[cfg(feature = "site")]
pub mod site {
    use super::{Http, HttpError, Request, Response, StatusCode, fail, forward};
    use super::runtime::{Profile, Runtime, Site, login};
    use std::{collections::BTreeMap, sync::Arc, time::Duration};
    use tokio::sync::Mutex;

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
                self.runtime.python(),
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
                    .join("api/method/ping")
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
        pub async fn asset(&self, mut request: Request) -> Http<Response> {
            let path = request.uri().path().strip_prefix("/assets")
                .ok_or_else(|| fail(StatusCode::NOT_FOUND, "资产不存在"))?;
            *request.uri_mut() = path.parse()
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "无效的资产路径"))?;
            let assets = self.runtime.resources.join("bench/sites/assets");
            match tower::ServiceExt::oneshot(tower_http::services::ServeDir::new(assets), request).await {
                Ok(response) => Ok(response.map(axum::body::Body::new)),
                Err(error) => match error {},
            }
        }

        pub async fn admin(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
            if request.uri().path().starts_with("/assets/") {
                return self.asset(request).await;
            }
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
                    if let Ok(sid) = super::login(&client, &origin, &password).await {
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
}

#[cfg(feature = "site")]
mod employee {
    use super::session::{Reply, valid_employee};
    use reqwest::{Client, Method, Url, header};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    #[derive(Clone)]
    pub struct Session {
        client: Client,
        origin: Url,
        public_origin: String,
        sid: String,
    }

    impl Session {
        pub async fn login(
            client: Client,
            origin: Url,
            public_origin: String,
            name: &str,
            password: &str,
        ) -> Result<Self, String> {
            if !valid_employee(name) {
                return Err("请使用独立员工账号".into());
            }
            let sid = super::runtime::login_as(&client, &origin, name, password).await?;
            let session = Self {
                client,
                origin,
                public_origin,
                sid,
            };
            let reply = session
                .send(
                    Method::GET,
                    "/api/method/frappe.auth.get_logged_user",
                    &BTreeMap::new(),
                    None,
                )
                .await?;
            let user = serde_json::from_str::<Value>(&reply.body).ok();
            if reply.status != 200
                || !user
                    .as_ref()
                    .and_then(|value| value["message"].as_str())
                    .is_some_and(|value| value.eq_ignore_ascii_case(name))
            {
                return Err("员工账号与配对授权不符".into());
            }
            Ok(session)
        }

        pub async fn send(
            &self,
            method: Method,
            path: &str,
            query: &BTreeMap<String, String>,
            body: Option<&Value>,
        ) -> Result<Reply, &'static str> {
            let mut url = self.origin.clone();
            url.set_path(path);
            if !query.is_empty() {
                url.query_pairs_mut().extend_pairs(query);
            }
            let mut req = self
                .client
                .request(method, url)
                .header(header::COOKIE, &self.sid)
                .header(header::ORIGIN, &self.public_origin)
                .header(header::ACCEPT, "application/json");
            if let Some(body) = body {
                req = req.json(body);
            }
            let mut response = req.send().await.map_err(|_| "应用主机响应中断")?;
            let status = response.status();
            if !status.is_success() {
                let status = match status.as_u16() {
                    401 | 403 => 403,
                    400 | 404 | 409 | 417 | 422 => 422,
                    _ => 502,
                };
                return Ok(Reply {
                    status,
                    body: json!({"message":"原应用拒绝或无法完成请求"}).to_string(),
                });
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| "业务回执读取失败")? {
                if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
                    return Err("业务回执过大");
                }
                bytes.extend_from_slice(&chunk);
            }
            let body = String::from_utf8(bytes).map_err(|_| "业务回执编码无效")?;
            Ok(Reply {
                status: status.as_u16(),
                body,
            })
        }
    }
}

#[cfg(feature = "site")]
mod runtime {
    use std::{io::{Read, Write}, net::{Ipv4Addr, SocketAddr, TcpListener}, path::{Path, PathBuf}, process::{Child, Command, Stdio}};

    #[derive(Clone)]
    pub struct Runtime {
        pub resources: PathBuf,
        pub data: PathBuf,
        pub origin: reqwest::Url,
        pub certificate: PathBuf,
        pub key: PathBuf,
    }

    pub struct Site {
        child: Child,
        pub address: SocketAddr,
        password: String,
    }

    impl Site {
        pub fn exited(&mut self) -> Result<bool, String> {
            self.child
                .try_wait()
                .map(|status| status.is_some())
                .map_err(|error| error.to_string())
        }

        pub fn login_password(&self) -> &str {
            &self.password
        }
    }

    impl Drop for Site {
        fn drop(&mut self) {
            if self.child.try_wait().ok().flatten().is_none() {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
        }
    }


    #[derive(Clone, Copy)]
    pub struct Profile {
        pub application: onpsql::institution::Application,
        pub apps: &'static [&'static str],
        pub setup: &'static [&'static [&'static str]],
    }

    impl Runtime {
        pub fn new(resources: PathBuf, data: PathBuf, origin: reqwest::Url, certificate: PathBuf, key: PathBuf) -> Self {
            Self { resources, data, origin, certificate, key }
        }

        pub fn python(&self) -> PathBuf {
            self.resources.join("python/bin").join(format!("python3{}", std::env::consts::EXE_SUFFIX))
        }

        fn command(&self, sites: &Path, profile: Profile) -> Result<Command, String> {
            let python = self.resources.join("python");
            let packages = python.join(if cfg!(windows) { "Lib/site-packages" } else { "lib/python3.14/site-packages" });
            let modules = std::iter::once(packages).chain(profile.apps.iter().map(|name| self.resources.join("bench/apps").join(name)));
            let search = std::env::join_paths(modules).map_err(|error| error.to_string())?;
            let path = std::env::join_paths(
                std::env::var_os("ONAPP_PG_BIN").into_iter().map(PathBuf::from)
                    .chain([python.join("bin"), self.resources.join("node/bin")])
                    .chain(std::env::var_os("PATH").iter().flat_map(std::env::split_paths))
            ).map_err(|error| error.to_string())?;
            let mut command = Command::new(self.python());
            command.current_dir(sites).arg("-B").env("PYTHONHOME", python).env("PYTHONPATH", search)
                .env("PYTHONNOUSERSITE", "1").env("TUYU_POSTGRES_ONLY", "1").env("PATH", path)
                .env("PGOPTIONS", format!("-c search_path={},pg_catalog", profile.application.schema()));
            Ok(command)
        }

        fn bench(&self, sites: &Path, profile: Profile, operation: &str, args: &[&str]) -> Result<String, String> {
            // 官方命令的参数走本机子进程管道，连接凭据不出现在命令行或日志。
            let mut child = self.command(sites, profile)?
                .args(["-c", "import json,runpy,sys; sys.argv=['bench','frappe',*json.load(sys.stdin)]; runpy.run_module('frappe.utils.bench_helper',run_name='__main__')"])
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
                .spawn().map_err(|error| error.to_string())?;
            let mut input = child.stdin.take().ok_or("缺少上游命令输入管道")?;
            if let Err(error) = serde_json::to_writer(&mut input, args) {
                drop(input);
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("上游命令参数交付失败：{error}"));
            }
            drop(input);
            let out = child.wait_with_output().map_err(|error| error.to_string())?;
            if !out.status.success() {
                return Err(format!("上游命令 {operation} 失败（{}）", out.status));
            }
            String::from_utf8(out.stdout).map_err(|_| "上游命令输出编码无效".into())
        }

        pub fn database_password(&self, cid: &str) -> Result<String, String> {
            let cid = onpsql::institution::institution_cid(cid)?;
            let data = self.data.join(cid);
            let directory = private::Directory::open(&data, true)?;
            secret(&directory, &data, "database")
        }

        pub fn start(&self, store: &onpsql::Store, cid: &str, profile: Profile) -> Result<Site, String> {
            let cid = onpsql::institution::institution_cid(cid)?;
            let data = self.data.join(&cid);
            let root = private::Directory::open(&data, true)?;
            let password = secret(&root, &data, "administrator")?;
            let database_password = self.database_password(&cid)?;
            let db = store.application_database(profile.application, &cid, &database_password)?;
            let bench = data.join("bench");
            let sites = bench.join("sites");
            private::Directory::open(&sites, true)?;
            private::Directory::open(&bench.join("logs"), true)?;
            private::Directory::open(&data.join("logs"), true)?;
            connect_resource(&bench.join("apps"), &self.resources.join("bench/apps"))?;
            connect_resource(&sites.join("assets"), &self.resources.join("bench/sites/assets"))?;
            let site = self.origin.host_str().filter(|host| !host.is_empty()
                && host.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-')))
                .ok_or("站点域名无效")?;
            let schema = profile.application.schema();
            let site_path = sites.join(site).join("site_config.json");
            let mut db_client = postgres::Config::new().host(&db.host).port(db.port).dbname(&db.name)
                .user(&db.role).password(&database_password).connect(postgres::NoTls)
                .map_err(|_| "无法连接机构模块数据库")?;
            let state = db_client.query_one(
                "SELECT to_regclass($1) IS NOT NULL, EXISTS(SELECT 1 FROM pg_tables WHERE schemaname=$2)",
                &[&format!("{schema}.\"tabSingles\""), &schema],
            ).map_err(|_| "无法读取机构站点状态")?;
            let (ready, existing) = (state.get::<_, bool>(0), state.get::<_, bool>(1));
            if ready {
                let config = private::Directory::open(&sites.join(site), false)?;
                let file = config.open_file("site_config.json")?.ok_or("已有机构站点缺少原配置")?;
                let stored: serde_json::Value = serde_json::from_reader(file).map_err(|_| "已有机构站点配置无效")?;
                if stored["db_name"].as_str() != Some(db.name.as_str()) || stored["db_user"].as_str() != Some(db.role.as_str()) {
                    return Err("已有站点配置与机构库不符".into());
                }
            } else if existing || site_path.exists() {
                return Err("机构站点初始化尚未完成，现有资料已保留".into());
            }
            private::write_secret_bytes_atomic(&sites.join("apps.txt"), format!("{}\n", profile.apps.join("\n")).as_bytes())?;
            let settings = serde_json::json!({
                "db_type":"postgres", "db_schema":schema, "db_host":db.host, "db_port":db.port,
                "tuyu_single_database":true, "tuyu_postgres_backend":true, "serve_default_site":true,
                "default_site":site, "allowed_referrers":[self.origin.origin().ascii_serialization()],
            });
            private::write_secret_bytes_atomic(&sites.join("common_site_config.json"), &settings.to_string().into_bytes())?;
            if !ready {
                self.bench(&sites, profile, "new-site", &[
                    "new-site", site, "--db-type", "postgres", "--db-host", &db.host,
                    "--db-port", &db.port.to_string(), "--db-name", &db.name, "--db-user", &db.role,
                    "--db-password", &database_password, "--admin-password", &password, "--no-setup-db",
                ])?;
                for application in &profile.apps[1..] {
                    self.bench(&sites, profile, "install-app", &["--site", site, "install-app", application])?;
                }
                for step in profile.setup {
                    let mut args = vec!["--site", site];
                    args.extend_from_slice(step);
                    self.bench(&sites, profile, "setup", &args)?;
                }
            }
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
            let address = listener.local_addr().map_err(|error| error.to_string())?;
            drop(listener);
            let mut command = self.command(&sites, profile)?;
            let child = command.args(["-m", "gunicorn", "--bind", &address.to_string(), "--workers", "2",
                    "--timeout", "90", "--certfile"])
                .arg(&self.certificate).arg("--keyfile").arg(&self.key).arg("frappe.app:application")
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                .spawn().map_err(|error| format!("无法启动上游站点：{error}"))?;
            Ok(Site {child, address, password})
        }
    }

    fn connect_resource(path: &Path, source: &Path) -> Result<(), String> {
        let source = source.canonicalize().map_err(|error| error.to_string())?;
        if path.canonicalize().ok().as_ref() == Some(&source) {
            return Ok(());
        }
        if std::fs::symlink_metadata(path).is_ok() {
            return Err("已有站点资源路径与随包路径不符".into());
        }
        #[cfg(unix)]
        let result = std::os::unix::fs::symlink(source, path);
        #[cfg(windows)]
        let result = std::os::windows::fs::symlink_dir(source, path);
        result.map_err(|error| error.to_string())
    }

    fn secret(directory: &private::Directory, data: &Path, name: &str) -> Result<String, String> {
        if let Some(mut file) = directory.open_file(name)? {
            let mut value = String::new();
            file.read_to_string(&mut value)
                .map_err(|error| error.to_string())?;
            if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Ok(value);
            }
            return Err("已有应用站点凭据格式无效".into());
        }
        let value = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        private::write_secret_bytes_atomic(&data.join(name), value.as_bytes())?;
        Ok(value)
    }

    pub async fn login(
        client: &reqwest::Client,
        origin: &reqwest::Url,
        password: &str,
    ) -> Result<String, String> {
        login_as(client, origin, "Administrator", password).await
    }

    pub async fn login_as(
        client: &reqwest::Client,
        origin: &reqwest::Url,
        user: &str,
        password: &str,
    ) -> Result<String, String> {
        let response = client
            .post(
                origin
                    .join("api/method/login")
                    .map_err(|error| error.to_string())?,
            )
            .form(&[("usr", user), ("pwd", password)])
            .send()
            .await
            .map_err(|_| "应用站点暂未就绪")?;
        if !response.status().is_success() {
            return Err("应用站点登录失败".into());
        }
        response
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|value| value.split(';').next())
            .find(|value| value.starts_with("sid=") && *value != "sid=Guest")
            .map(str::to_owned)
            .ok_or_else(|| "应用站点没有发放业务会话".into())
    }
}
