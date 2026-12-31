//! 酒店管理员使用原版 Kamra 工作台。员工使用自己的 Kamra 账号。
use axum::{extract::Request, response::Response};
use crate::support::Http;
use serde_json::{Value, json};

pub const WORKBENCH: &str = "/kamra";

pub use crate::support::Runtime;

pub struct Host {
    frappe: crate::support::site::Host,
}

impl Host {
    pub fn new(runtime: Runtime, store: onpsql::Store) -> Self {
        Self {
            frappe: crate::support::site::Host::new(runtime, store, crate::PROFILE),
        }
    }

    pub fn verify(&self) -> Result<(), String> {
        self.frappe.verify()?;
        if !self
            .frappe
            .runtime
            .resources
            .join("bench/sites/assets/kamra/frontend/index.html")
            .is_file()
        {
            return Err("缺少 Kamra 工作台资源".into());
        }
        Ok(())
    }

    pub async fn admin(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
        self.frappe.admin(cid, key, request).await
    }

    pub async fn logout(&self, key: &str) {
        self.frappe.logout(key).await;
    }

    pub async fn employee(
        &self,
        cid: &str,
        name: &str,
        password: &str,
    ) -> Http<crate::tuyuwork::Employee> {
        let (client, origin) = self.frappe.link(cid).await?;
        crate::tuyuwork::Employee::login(
            client,
            origin,
            self.frappe.runtime.origin.origin().ascii_serialization(),
            name,
            password,
        )
        .await
    }
}

pub fn labels() -> Value {
    json!({
        "account": "Kamra 员工账号",
        "charge": "允许记录酒店收款",
        "charging": "可记录收款",
        "basic": "酒店前台",
    })
}
