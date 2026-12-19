//! 共用 Frappe 进程生命周期、HTTPS 与会话传输。
pub mod host;
pub mod session;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

#[derive(Clone)]
pub struct Runtime {
    pub resources: PathBuf,
    pub scripts: PathBuf,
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
        // Python 监督器在父管道关闭时依次停止 WSGI 和队列工作器。
        drop(self.child.stdin.take());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
        while std::time::Instant::now() < deadline {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Clone, Copy)]
pub struct Profile {
    pub application: onpsql::institution::Application,
    pub apps: &'static [&'static str],
    pub locks: &'static [&'static [u8]],
    pub setup: &'static [&'static [&'static str]],
}

impl Runtime {
    /// 独立包在宣布就绪前，用随包 Python 核对可加载性。
    pub fn check(&self, profile: Profile) -> Result<(), String> {
        let python = self
            .resources
            .join("python/bin")
            .join(format!("python3{}", std::env::consts::EXE_SUFFIX));
        let mut child = Command::new(python)
            .arg("-B")
            .arg(self.scripts.join("runtime.py"))
            .arg("--check")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        let input = serde_json::json!({
            "runtime": self.resources, "apps": profile.apps,
            "schema": profile.application.schema(), "database_host": "127.0.0.1",
            "database_port": 0, "site": "localhost",
        });
        if let Some(mut pipe) = child.stdin.take() {
            let _ = serde_json::to_writer(&mut pipe, &input);
            let _ = pipe.write_all(b"\n");
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(25);
        loop {
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                return if status.success() {
                    Ok(())
                } else {
                    Err("模块包内 Python 或工作台依赖无法加载".into())
                };
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err("模块包内 Python 检查超时".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }

    pub fn database_password(&self, cid: &str) -> Result<String, String> {
        let cid = onpsql::institution::institution_cid(cid)?;
        let data = self.data.join(cid);
        let directory = private::Directory::open(&data, true)?;
        secret(&directory, &data, "database")
    }

    pub fn start(
        &self,
        store: &onpsql::Store,
        cid: &str,
        profile: Profile,
    ) -> Result<Site, String> {
        // 先复用 onpsql 的 CID 校验，站点目录接受同一格式。
        let cid = onpsql::institution::institution_cid(cid)?;
        let data = self.data.join(&cid);
        let directory = private::Directory::open(&data, true)?;
        let password = secret(&directory, &data, "administrator")?;
        let database_password = self.database_password(&cid)?;
        let database = store.application_database(profile.application, &cid, &database_password)?;
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
        let address = listener.local_addr().map_err(|error| error.to_string())?;
        drop(listener);
        let target = self
            .resources
            .join("python/bin")
            .join(format!("python3{}", std::env::consts::EXE_SUFFIX));
        let mut revision = Sha256::new();
        for lock in profile.locks {
            revision.update(lock);
        }
        let config = serde_json::json!({
            "runtime": self.resources, "data": data,
            "schema": profile.application.schema(), "apps": profile.apps, "setup": profile.setup,
            "revision": format!("{:x}", revision.finalize()),
            "database": database.name, "database_role": database.role,
            "database_host": database.host, "database_port": database.port,
            "database_password": database_password, "administrator_password": password,
            "certificate": self.certificate, "key": self.key,
            "site": self.origin.host_str().ok_or("应用域名无效")?,
            "public_origin": self.origin.origin().ascii_serialization(),
            "port": address.port(),
        });
        let mut child = Command::new(target)
            .arg("-B")
            .arg(self.scripts.join("runtime.py"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|error| format!("启动应用运行件失败: {error}"))?;
        let write = child
            .stdin
            .as_mut()
            .ok_or("应用启动通道不可用")
            .and_then(|pipe| {
                serde_json::to_writer(&mut *pipe, &config).map_err(|_| "交付应用启动参数失败")?;
                pipe.write_all(b"\n").map_err(|_| "交付应用启动参数失败")
            });
        let site = Site {
            child,
            address,
            password,
        };
        write?;
        Ok(site)
    }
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
