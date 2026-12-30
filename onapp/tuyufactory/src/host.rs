//! 管理员打开原版 ERPNext 工作台，员工用本人业务账号连接同一厂家的站点。
use crate::tuyuwork::Employee;
use axum::{extract::Request, response::Response};
pub use frappehost::Runtime;
use frappehost::host::Http;

pub const WORKBENCH: &str = "/desk";

pub struct Host(frappehost::host::Host);

impl Host {
    pub fn new(runtime: Runtime, store: onpsql::Store) -> Self {
        Self(frappehost::host::Host::new(runtime, store, crate::PROFILE))
    }

    pub fn verify(&self) -> Result<(), String> {
        self.0.verify()?;
        if !self.0.runtime.resources.join("adapter/sitecustomize.py").is_file() {
            return Err("缺少 ERPNext 的 PostgreSQL 运行适配".into());
        }
        Ok(())
    }

    pub async fn admin(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
        self.0.admin(cid, key, request).await
    }

    pub async fn logout(&self, key: &str) {
        self.0.logout(key).await;
    }

    pub async fn employee(&self, cid: &str, name: &str, password: &str) -> Http<Employee> {
        let (client, origin) = self.0.link(cid).await?;
        Employee::login(
            client,
            origin,
            self.0.runtime.origin.origin().ascii_serialization(),
            name,
            password,
        )
        .await
    }
}
