//! 按机构打开原版 Voyant Node 运行件，使用节点发放的数据库角色和回环 TLS。
use axum::http::StatusCode;
use base64::{Engine, engine::general_purpose::STANDARD};
use crate::support::{Http, fail};
use onpsql::{
    Store,
    institution::{Application, institution_cid},
};
use private::Directory;
use reqwest::{Client, Url, header};
use serde_json::{Value, json};
use std::{
    io::Read,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    process::{Child, Command},
    sync::Mutex,
    time::Instant,
};

pub const OPERATOR: &str = "onapp-operator@node.invalid";

#[derive(Clone)]
pub struct Runtime {
    pub resources: PathBuf,
    pub data: PathBuf,
    pub origin: Url,
    pub certificate: PathBuf,
    pub key: PathBuf,
}

pub struct Site {
    pub(crate) client: Client,
    pub(crate) origin: Url,
    pub(crate) public: Url,
    child: Mutex<Child>,
    password: String,
    cid: String,
    operator: Mutex<()>,
    store: Store,
}

impl Runtime {
    fn node(&self) -> PathBuf {
        self.resources
            .join("node/bin")
            .join(format!("node{}", std::env::consts::EXE_SUFFIX))
    }

    pub fn verify(&self) -> Result<(), String> {
        for path in [
            self.node(),
            self.resources.join("operator/server/index.mjs"),
            self.resources
                .join("operator/migrations/meta/_journal.json"),
            self.resources.join("operator/workflows/meta/_journal.json"),
        ] {
            if !path.is_file() {
                return Err("缺少固定 Voyant 运行件或迁移账本".into());
            }
        }
        Ok(())
    }

    pub fn secret(&self, cid: &str, name: &str) -> Result<String, String> {
        let data = self.data.join(institution_cid(cid)?);
        let dir = Directory::open(&data, true)?;
        if let Some(file) = dir.open_file(name)? {
            let mut value = String::new();
            file.take(129)
                .read_to_string(&mut value)
                .map_err(|_| "旅行团凭据不可读")?;
            if value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok(value);
            }
            return Err("旅行团凭据格式无效".into());
        }
        let value = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        private::write_secret_bytes_atomic(&data.join(name), value.as_bytes())?;
        Ok(value)
    }

    fn kms(&self, cid: &str) -> Result<String, String> {
        let key = self.secret(cid, "kms")?;
        let bytes = (0..key.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&key[index..index + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "旅行团加密配置无效")?;
        Ok(STANDARD.encode(bytes))
    }

    pub async fn open(&self, store: Store, cid: &str) -> Result<Site, String> {
        let cid = institution_cid(cid)?;
        self.verify()?;
        let database_secret = self.secret(&cid, "database")?;
        let session = self.secret(&cid, "session")?;
        let password = self.secret(&cid, "administrator")?;
        let candidate = self.resources.join("operator");
        let migrations = candidate.join("migrations");
        let workflows = candidate.join("workflows");
        let (database, database_secret) = {
            let store = store.clone();
            let cid = cid.clone();
            tokio::task::spawn_blocking(move || {
                let database =
                    store.application_database(Application::Tour, &cid, &database_secret)?;
                store.migrate_voyant(&cid, &migrations)?;
                store.migrate_voyant_workflows(&cid, &workflows)?;
                Ok::<_, String>((database, database_secret))
            })
            .await
            .map_err(|_| "Voyant 数据库任务中断")??
        };
        let kms = self.kms(&cid)?;
        let mut connection =
            Url::parse("postgresql://127.0.0.1/").map_err(|_| "Voyant 数据库地址无效")?;
        connection
            .set_host(Some(&database.host))
            .map_err(|_| "Voyant 数据库地址无效")?;
        connection
            .set_port(Some(database.port))
            .map_err(|_| "Voyant 数据库端口无效")?;
        connection.set_path(&format!("/{}", database.name));
        connection
            .set_username(&database.role)
            .map_err(|_| "Voyant 数据库角色无效")?;
        connection
            .set_password(Some(&database_secret))
            .map_err(|_| "Voyant 数据库配置无效")?;
        connection
            .query_pairs_mut()
            .append_pair("options", "-csearch_path=public,pg_catalog");

        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| "Voyant 回环监听不可用")?;
        let address = listener.local_addr().map_err(|_| "Voyant 回环地址不可用")?;
        let mut origin = self.origin.clone();
        origin
            .set_port(Some(address.port()))
            .map_err(|_| "Voyant 回环端口不可用")?;
        let certificate = std::fs::read(&self.certificate).map_err(|_| "Voyant 主机证书不可读")?;
        let roots = reqwest::Certificate::from_pem_bundle(&certificate)
            .map_err(|_| "Voyant 主机证书无效")?;
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .tls_certs_merge(roots)
            .resolve(
                self.origin.host_str().ok_or("Voyant 主机域名无效")?,
                address,
            )
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|_| "Voyant TLS 客户端初始化失败")?;
        let public = self.origin.origin().ascii_serialization();
        let data = self.data.join(&cid);
        Directory::open(&data.join("storage"), true)?;
        let mut command = Command::new(self.node());
        command
            .arg("--jitless")
            .arg(candidate.join("server/index.mjs"))
            .current_dir(&candidate)
            .env_clear()
            .envs(std::env::vars_os().filter(|(key, _)| {
                matches!(
                    key.to_str(),
                    Some("SystemRoot" | "WINDIR" | "TMP" | "TEMP" | "TMPDIR" | "LANG")
                )
            }))
            .env("NODE_ENV", "production")
            .env("DB_ADAPTER", "node")
            .env("DATABASE_URL", connection.as_str())
            .env("SESSION_CLAIMS_SECRET", session)
            .env("KMS_PROVIDER", "env")
            .env("KMS_ENV_KEY", kms)
            .env("VOYANT_ADMIN_AUTH_MODE", "local")
            .env("APP_URL", &public)
            .env("DASH_BASE_URL", &public)
            .env("API_BASE_URL", format!("{public}/api"))
            .env("HOST", "127.0.0.1")
            .env("NITRO_HOST", "127.0.0.1")
            .env("PORT", address.port().to_string())
            .env("NITRO_PORT", address.port().to_string())
            .env(
                "NITRO_SSL_CERT",
                std::str::from_utf8(&certificate).map_err(|_| "Voyant 主机证书编码无效")?,
            )
            .env("NITRO_SSL_KEY", read_key(&self.key)?)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        drop(listener);
        let child = command.spawn().map_err(|_| "无法启动 Voyant Node 运行件")?;
        let site = Site {
            client,
            origin,
            public: self.origin.clone(),
            child: Mutex::new(child),
            password,
            cid,
            operator: Mutex::new(()),
            store,
        };
        site.ready().await?;
        Ok(site)
    }
}

fn read_key(path: &Path) -> Result<String, String> {
    let directory = Directory::open(path.parent().ok_or("Voyant 私钥路径无效")?, false)?;
    let leaf = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Voyant 私钥路径无效")?;
    let mut key = String::new();
    directory
        .open_file(leaf)?
        .ok_or("缺少 Voyant 主机私钥")?
        .take(64 * 1024)
        .read_to_string(&mut key)
        .map_err(|_| "Voyant 主机私钥不可读")?;
    Ok(key)
}

impl Site {
    pub(crate) async fn active(&self) -> bool {
        self.child
            .lock()
            .await
            .try_wait()
            .is_ok_and(|result| result.is_none())
    }

    async fn ready(&self) -> Result<(), String> {
        let probe = self
            .origin
            .join("/api/auth/status")
            .map_err(|_| "Voyant 就绪地址无效")?;
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            if self
                .client
                .get(probe.clone())
                .timeout(Duration::from_secs(4))
                .send()
                .await
                .is_ok_and(|response| response.status().is_success())
            {
                return Ok(());
            }
            if !self.active().await || Instant::now() >= deadline {
                return Err("Voyant 在回环 TLS 上未就绪".into());
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }

    pub(crate) async fn auth(&self, path: &str, body: Value) -> Http<reqwest::Response> {
        let url = self.origin.join(path).map_err(|_| unavailable())?;
        self.client
            .post(url)
            .json(&body)
            .header(header::ORIGIN, self.public.origin().ascii_serialization())
            .send()
            .await
            .map_err(|_| unavailable())
    }

    async fn credentials(&self, name: &str, password: &str) -> Http<reqwest::Response> {
        self.auth(
            "/api/auth/sign-in/email",
            json!({"email":name,"password":password,"rememberMe":false}),
        )
        .await
    }

    pub(crate) async fn login(&self, name: &str, password: &str) -> Http<String> {
        let response = self.credentials(name, password).await?;
        self.session(name, response).await
    }

    async fn session(&self, name: &str, response: reqwest::Response) -> Http<String> {
        if !response.status().is_success() {
            let status = if response.status().is_server_error() {
                StatusCode::BAD_GATEWAY
            } else {
                StatusCode::UNAUTHORIZED
            };
            return Err(fail(status, "Voyant 原版账号登录未成功"));
        }
        let cookie = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|value| value.split(';').next())
            .find(|value| {
                value.split_once('=').is_some_and(|(name, token)| {
                    name.ends_with(".session_token") && !token.is_empty()
                })
            })
            .map(str::to_owned)
            .ok_or_else(unavailable)?;
        let status = self
            .client
            .get(
                self.origin
                    .join("/api/auth/status")
                    .map_err(|_| unavailable())?,
            )
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .map_err(|_| unavailable())?;
        if !status.status().is_success() {
            return Err(unavailable());
        }
        let profile: Value = status.json().await.map_err(|_| unavailable())?;
        if profile["authenticated"] != true || profile["userExists"] != true {
            return Err(fail(StatusCode::UNAUTHORIZED, "Voyant 员工会话未启用"));
        }
        let me = self
            .client
            .get(
                self.origin
                    .join("/api/auth/me")
                    .map_err(|_| unavailable())?,
            )
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .map_err(|_| unavailable())?;
        let me = me.error_for_status().map_err(|_| unavailable())?;
        let profile: Value = me.json().await.map_err(|_| unavailable())?;
        if !profile["email"]
            .as_str()
            .is_some_and(|email| email.eq_ignore_ascii_case(name))
        {
            return Err(fail(StatusCode::UNAUTHORIZED, "Voyant 员工账号与授权不符"));
        }
        Ok(cookie)
    }

    pub(crate) async fn admin(&self) -> Http<String> {
        let _guard = self.operator.lock().await;
        let mut sign_in = self.credentials(OPERATOR, &self.password).await?;
        if sign_in.status() == StatusCode::UNAUTHORIZED {
            self.auth(
                "/api/auth/sign-up/email",
                json!({"name":"链上应用","email":OPERATOR,"password":self.password}),
            )
            .await?
            .error_for_status()
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "Voyant 无法建立节点技术账号"))?;
            sign_in = self.credentials(OPERATOR, &self.password).await?;
        }
        if sign_in.status() != StatusCode::FORBIDDEN {
            return self.session(OPERATOR, sign_in).await;
        }
        // 原版 Better Auth 通过密码校验后才返回此状态。仅确认节点保留账号，
        // 普通员工仍按 Voyant 的邀请和邮箱校验规则认证。
        let result: Value = sign_in.json().await.map_err(|_| unavailable())?;
        if result["code"] != "EMAIL_NOT_VERIFIED" {
            return Err(fail(StatusCode::FORBIDDEN, "Voyant 拒绝节点技术账号登录"));
        }
        let store = self.store.clone();
        let cid = self.cid.clone();
        tokio::task::spawn_blocking(move || store.verify_voyant_operator(&cid))
            .await
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "Voyant 节点技术账号核验中断"))?
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "Voyant 节点技术账号与机构库记录不符"))?;
        self.login(OPERATOR, &self.password).await
    }
}

fn unavailable() -> crate::support::HttpError {
    fail(StatusCode::BAD_GATEWAY, "Voyant 运行件未返回有效响应")
}
