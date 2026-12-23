//! 通过进程标准输入连接本机 PHP CGI，只有宿主处理对外 HTTPS。
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use frappehost::host::{Http, fail};
use onpsql::{
    Store,
    institution::{Application, institution_cid},
};
use private::Directory;
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::Semaphore,
};

const LIMIT: usize = 16 * 1024 * 1024;
pub const ADMIN: &str = "tuyu-system-administrator@localhost";

#[derive(Clone)]
pub struct Runtime {
    pub resources: PathBuf,
    pub data: PathBuf,
    pub origin: reqwest::Url,
}

pub struct Site {
    runtime: Runtime,
    environment: BTreeMap<String, String>,
    password: String,
    workers: Semaphore,
    queue: Option<tokio::process::Child>,
}

impl Runtime {
    pub fn secret(&self, cid: &str, name: &str) -> Result<String, String> {
        let cid = institution_cid(cid)?;
        let data = self.data.join(cid);
        let dir = Directory::open(&data, true)?;
        if let Some(file) = dir.open_file(name)? {
            let mut value = String::new();
            file.take(129)
                .read_to_string(&mut value)
                .map_err(|_| "票务凭据不可读")?;
            return if value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
                Ok(value)
            } else {
                Err("票务凭据格式无效".into())
            };
        }
        let value = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        private::write_secret_bytes_atomic(&data.join(name), value.as_bytes())?;
        Ok(value)
    }

    fn php(&self, name: &str) -> PathBuf {
        self.resources
            .join("php/bin")
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    pub fn verify(&self) -> Result<(), String> {
        if [
            self.php("php"),
            self.php("php-cgi"),
            self.resources.join("backend/public/index.php"),
            self.resources.join("backend/vendor/autoload.php"),
            self.resources.join("frontend/index.html"),
        ]
        .iter()
        .any(|path| !path.is_file())
        {
            return Err("票务运行件缺少 PHP、Laravel 依赖或原版工作台".into());
        }
        Ok(())
    }

    pub async fn open(&self, store: Store, cid: &str) -> Result<Site, String> {
        let cid = institution_cid(cid)?;
        let database_secret = self.secret(&cid, "database")?;
        let password = self.secret(&cid, "administrator")?;
        let jwt = self.secret(&cid, "jwt")?;
        let key = self.secret(&cid, "app")?;
        let sql_cid = cid.clone();
        let database = tokio::task::spawn_blocking(move || {
            let database =
                store.application_database(Application::Ticket, &sql_cid, &database_secret)?;
            store.ticket_extensions(&sql_cid)?;
            Ok::<_, String>((database, database_secret))
        })
        .await
        .map_err(|_| "票务数据库任务中断")??;
        let (database, database_secret) = database;
        let data = self.data.join(cid);
        let storage = data.join("storage");
        for directory in [
            "app",
            "app/public",
            "framework/cache/data",
            "framework/sessions",
            "framework/views",
            "logs",
            "bootstrap",
        ] {
            Directory::open(&storage.join(directory), true)?;
        }
        let app_key = format!("base64:{}", STANDARD.encode(hex_key(&key)?));
        let origin = self.origin.origin().ascii_serialization();
        let env = [
            ("APP_ENV", "production".into()),
            ("APP_DEBUG", "false".into()),
            ("APP_URL", origin.clone()),
            ("APP_FRONTEND_URL", origin.clone()),
            ("APP_KEY", app_key),
            ("JWT_SECRET", jwt),
            ("DB_HOST", database.host),
            ("DB_PORT", database.port.to_string()),
            ("DB_DATABASE", database.name),
            ("DB_USERNAME", database.role),
            ("DB_PASSWORD", database_secret),
            ("DB_SCHEMA", Application::Ticket.schema().into()),
            ("CACHE_STORE", "database".into()),
            ("FILESYSTEM_PUBLIC_DISK", "public".into()),
            ("FILESYSTEM_PRIVATE_DISK", "local".into()),
            ("SESSION_DRIVER", "database".into()),
            ("QUEUE_CONNECTION", "database".into()),
            ("MAIL_MAILER", "log".into()),
            ("LOG_CHANNEL", "single".into()),
            ("LARAVEL_STORAGE_PATH", text(&storage)?),
            (
                "APP_PACKAGES_CACHE",
                text(&storage.join("bootstrap/packages.php"))?,
            ),
            (
                "APP_SERVICES_CACHE",
                text(&storage.join("bootstrap/services.php"))?,
            ),
            (
                "APP_CONFIG_CACHE",
                text(&storage.join("bootstrap/config.php"))?,
            ),
            (
                "APP_ROUTES_CACHE",
                text(&storage.join("bootstrap/routes.php"))?,
            ),
            (
                "VIEW_COMPILED_PATH",
                text(&storage.join("framework/views"))?,
            ),
            ("TUYU_HI_EVENTS_ADMIN_PASSWORD", password.clone()),
        ]
        .into_iter()
        .map(|(key, value)| (key.into(), value))
        .collect();
        let mut site = Site {
            runtime: self.clone(),
            environment: env,
            password,
            workers: Semaphore::new(8),
            queue: None,
        };
        site.artisan(&["migrate", "--force"]).await?;
        site.artisan(&["tuyu:provision-administrator"]).await?;
        site.queue = Some(
            site.php("php")
                .args([
                    "artisan",
                    "queue:work",
                    "--sleep=1",
                    "--tries=3",
                    "--no-interaction",
                ])
                .spawn()
                .map_err(|_| "无法启动票务后台队列")?,
        );
        Ok(site)
    }
}

fn text(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "票务站点路径无效".into())
}

fn hex_key(value: &str) -> Result<Vec<u8>, String> {
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|chunk| {
            u8::from_str_radix(
                std::str::from_utf8(chunk).map_err(|_| "票务密钥编码无效")?,
                16,
            )
            .map_err(|_| "票务密钥编码无效".into())
        })
        .collect()
}

impl Site {
    fn php(&self, binary: &str) -> Command {
        let mut command = Command::new(self.runtime.php(binary));
        command
            .arg("-n")
            .current_dir(self.runtime.resources.join("backend"))
            .env_clear()
            .envs(&self.environment)
            .envs(std::env::vars_os().filter(|(key, _)| {
                matches!(
                    key.to_str(),
                    Some("SystemRoot" | "WINDIR" | "TMP" | "TEMP" | "TMPDIR" | "LANG")
                )
            }))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        command
    }

    async fn artisan(&self, arguments: &[&str]) -> Result<(), String> {
        let status = tokio::time::timeout(
            Duration::from_secs(180),
            self.php("php")
                .arg("artisan")
                .args(arguments)
                .arg("--no-interaction")
                .status(),
        )
        .await
        .map_err(|_| "票务初始化超时")?
        .map_err(|_| "PHP 初始化程序不可用")?;
        if !status.success() {
            return Err(format!("Hi.Events {} 未成功", arguments[0]));
        }
        Ok(())
    }

    pub async fn admin_token(&self) -> Http<String> {
        self.login(ADMIN, &self.password).await
    }

    pub async fn login(&self, name: &str, password: &str) -> Http<String> {
        let request = Request::post("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({"email":name,"password":password}).to_string(),
            ))
            .map_err(|_| fail(StatusCode::BAD_REQUEST, "票务账号格式无效"))?;
        let response = self.api(request, None).await?;
        if !response.status().is_success() {
            return Err(fail(
                if response.status().is_server_error() {
                    StatusCode::BAD_GATEWAY
                } else {
                    StatusCode::UNAUTHORIZED
                },
                "原版票务登录未成功",
            ));
        }
        let body = to_bytes(response.into_body(), LIMIT)
            .await
            .map_err(|_| unavailable())?;
        let reply: serde_json::Value = serde_json::from_slice(&body).map_err(|_| unavailable())?;
        reply["token"]
            .as_str()
            .filter(|token| HeaderValue::from_str(token).is_ok() && !token.is_empty())
            .map(str::to_owned)
            .ok_or_else(unavailable)
    }

    pub async fn api(&self, request: Request, token: Option<&str>) -> Http<Response> {
        let (parts, body) = request.into_parts();
        let body = to_bytes(body, LIMIT)
            .await
            .map_err(|_| fail(StatusCode::PAYLOAD_TOO_LARGE, "票务请求体过大"))?;
        let authority = self.runtime.origin.authority();
        let index = self.runtime.resources.join("backend/public/index.php");
        // 原版 Laravel 路由从站点根注册，/api 只属于节点的浏览器访问前缀。
        let browser_path = parts
            .uri
            .path_and_query()
            .map_or("/", |value| value.as_str());
        let native_path = browser_path.strip_prefix("/api/").ok_or_else(unavailable)?;
        let mut command = self.php("php-cgi");
        // 路径固定到 Laravel 入口。身份、主机和 HTTPS 信息由节点绑定。
        command
            // PHP 诊断只能进入标准错误流，响应正文保持原始 JSON。
            .args(["-d", "cgi.force_redirect=0", "-d", "expose_php=0"])
            .args(["-d", "display_errors=0", "-d", "display_startup_errors=0", "-d", "log_errors=1"])
            .env("GATEWAY_INTERFACE", "CGI/1.1")
            .env("REDIRECT_STATUS", "200")
            .env("SERVER_PROTOCOL", "HTTP/1.1")
            .env(
                "SERVER_NAME",
                self.runtime.origin.host_str().unwrap_or_default(),
            )
            .env(
                "SERVER_PORT",
                self.runtime
                    .origin
                    .port_or_known_default()
                    .unwrap_or(443)
                    .to_string(),
            )
            .env("REQUEST_SCHEME", "https")
            .env("HTTPS", "on")
            .env("REMOTE_ADDR", "127.0.0.1")
            .env("SCRIPT_FILENAME", index)
            .env("SCRIPT_NAME", "/index.php")
            .env("REQUEST_URI", format!("/{native_path}"))
            .env("REQUEST_METHOD", parts.method.as_str())
            .env("QUERY_STRING", parts.uri.query().unwrap_or_default())
            .env("HTTP_HOST", authority)
            .env("CONTENT_LENGTH", body.len().to_string())
            .env("HTTP_ACCEPT", "application/json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        for (name, env) in [
            (header::CONTENT_TYPE, "CONTENT_TYPE"),
            (header::ACCEPT_LANGUAGE, "HTTP_ACCEPT_LANGUAGE"),
        ] {
            if let Some(value) = parts
                .headers
                .get(name)
                .and_then(|value| value.to_str().ok())
            {
                command.env(env, value);
            }
        }
        if let Some(token) = token {
            command.env("HTTP_AUTHORIZATION", format!("Bearer {token}"));
        }
        let future = async {
            let _worker = self.workers.acquire().await.map_err(|_| unavailable())?;
            let mut child = command.spawn().map_err(|_| unavailable())?;
            let mut stdin = child.stdin.take().ok_or_else(unavailable)?;
            let stdout = child.stdout.take().ok_or_else(unavailable)?;
            let send = async {
                stdin.write_all(&body).await?;
                drop(stdin);
                Ok::<_, std::io::Error>(())
            };
            let receive = async {
                let mut result = Vec::new();
                stdout
                    .take((LIMIT + 1) as u64)
                    .read_to_end(&mut result)
                    .await?;
                Ok::<_, std::io::Error>(result)
            };
            let (_, result) = tokio::try_join!(send, receive).map_err(|_| unavailable())?;
            if result.len() > LIMIT || !child.wait().await.map_err(|_| unavailable())?.success() {
                return Err(unavailable());
            }
            decode(result, parts.method)
        };
        tokio::time::timeout(Duration::from_secs(45), future)
            .await
            .map_err(|_| unavailable())?
    }
}

fn unavailable() -> frappehost::host::HttpError {
    fail(StatusCode::BAD_GATEWAY, "票务运行件未返回有效响应")
}

fn decode(result: Vec<u8>, method: Method) -> Http<Response> {
    let split = result
        .windows(4)
        .position(|part| part == b"\r\n\r\n")
        .filter(|split| *split <= 64 * 1024)
        .ok_or_else(unavailable)?;
    let raw = std::str::from_utf8(&result[..split]).map_err(|_| unavailable())?;
    let mut status = StatusCode::OK;
    let mut headers = HeaderMap::new();
    for line in raw.split("\r\n") {
        let (key, value) = line.split_once(':').ok_or_else(unavailable)?;
        if key.eq_ignore_ascii_case("status") {
            status = StatusCode::from_bytes(
                value
                    .trim()
                    .as_bytes()
                    .split(|b| *b == b' ')
                    .next()
                    .unwrap_or_default(),
            )
            .map_err(|_| unavailable())?;
            continue;
        }
        let key = HeaderName::from_bytes(key.as_bytes()).map_err(|_| unavailable())?;
        if [
            header::CONTENT_TYPE,
            header::CONTENT_DISPOSITION,
            header::LOCATION,
            header::RETRY_AFTER,
        ]
        .contains(&key)
        {
            let value = HeaderValue::from_str(value.trim()).map_err(|_| unavailable())?;
            headers.append(key, value);
        }
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(result[split + 4..].to_vec())
    };
    Ok((status, headers, body).into_response())
}
