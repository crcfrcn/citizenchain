//! 餐饮主机接入原版 URY 后台和门店业务。
use axum::{extract::Request, http::StatusCode, response::Response};
pub use crate::support::{Http, fail, forward};

pub const WORKBENCH: &str = "/desk/ury";
pub const LINKS: &[(&str, &str)] = &[("顾客点餐码", "/ordering")];

pub use crate::support::Runtime;

pub struct Host {
    pub(crate) frappe: crate::support::site::Host,
}

impl Host {
    pub fn new(runtime: Runtime, store: onpsql::Store) -> Self {
        Self {
            frappe: crate::support::site::Host::new(runtime, store, crate::PROFILE),
        }
    }

    pub fn verify(&self) -> Result<(), String> {
        self.frappe.verify()
    }

    pub async fn logout(&self, key: &str) {
        self.frappe.logout(key).await;
    }

    pub async fn admin(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
        if request.uri().path() == "/ordering" {
            return self.ordering(cid, key, request).await;
        }
        self.frappe.admin(cid, key, request).await
    }

    pub async fn staff_employee(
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
        .map_err(|error| fail(StatusCode::UNAUTHORIZED, error))
    }
}
