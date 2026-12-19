//! 节点业务共同使用的认证、链访问和进程宿主。

use axum::{
    http::StatusCode,
    middleware,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use base64::Engine as _;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::{net::SocketAddr, sync::Arc};
use tracing::{info, warn};
use uuid::Uuid;

#[cfg(any(test, feature = "test-support"))]
include!("../tests/support.rs");
#[cfg(test)]
extern crate self as onstate;
#[cfg(test)]
#[path = "../../../onapp/personal/src/session.rs"]
mod personal_session_fixture;


pub mod audit;
pub use audit::audit_runtime;
#[path = "auth.rs"]
pub mod authentication;
#[path = "access.rs"]
pub mod authorization;
mod chain;
pub use chain::{chain_identity, chain_runtime, chain_url};
#[path = "client.rs"]
mod citizenapp;
pub mod cid;
pub use cid::citizen_region_names;
#[path = "docs.rs"]
pub mod documents;
mod http;
mod local_roles;
pub use http::response;
pub use http::{application_auth, application_routes, application_state, institution_labels, institution_operation, institution_routes, InstitutionOperation, api_error, decode_db_page_cursor, page_from_rows, DbPageCursor};
pub(crate) use http::{build_routes, offset_page_from_window, platform_routes};
pub mod indexer;
#[path = "orgs.rs"]
pub mod institutions;
pub(crate) use institutions::institution_category_from_text;
pub mod modules;
pub mod qr;
mod security;
pub use security::{crypto, lan::listen_address as lan_address, run_backend, tls::ApplicationCertificate};
pub(crate) use security::{security_http, tls};
#[cfg(test)]
pub(crate) use security::{parent_shutdown, shutdown_signal};
#[path = "tx.rs"]
pub mod transactions;
pub use transactions::chain_submit;
pub mod workspace;

use crate::cid::model::*;
pub use crate::institutions::Db;
pub use onpsql::db::sql;
pub use crate::response::*;
pub use crate::security_http::*;
pub use authentication::login::{parse_account_id_bytes, require_admin_any};

/// HTTPS 入口唯一真源；宿主通过 --describe 向节点公开。 / HTTPS is the only true source of the entrance; the host is open to the node through --describe.
pub const PLATFORM_HOST: &str = "onchina.crcfrcn.com";
/// 宿主在本次选中的局域网地址上监听此端口。 / The host listens to this port on the LAN address selected this time.
pub const PLATFORM_PORT: u16 = 1988;
/// 浏览器、Passkey 与调用方共用的完整 HTTPS 入口。 / The complete HTTPS entrance shared by the browser, Password and the caller.
pub fn platform_url() -> String {
    format!("https://{}:{}/", PLATFORM_HOST, PLATFORM_PORT)
}

/// 私权工作台使用独立 HTTPS 会话。
pub const PRIVATE_APPLICATION_ORIGIN: &str = "https://private.crcfrcn.com";
pub(crate) const PRIVATE_APPLICATION_TOKEN: &str = "private-app.";
pub const PERSONAL_APPLICATION_ORIGIN: &str = "https://personal.crcfrcn.com";
pub(crate) const PERSONAL_APPLICATION_TOKEN: &str = "personal-app.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplicationAudience {
    Private,
    Personal,
}

impl ApplicationAudience {
    pub fn from_origin(origin: &str) -> Option<Self> {
        match origin.trim_end_matches('/') {
            PRIVATE_APPLICATION_ORIGIN => Some(Self::Private),
            PERSONAL_APPLICATION_ORIGIN => Some(Self::Personal),
            _ => None,
        }
    }

    pub fn origin(self) -> &'static str {
        match self {
            Self::Private => PRIVATE_APPLICATION_ORIGIN,
            Self::Personal => PERSONAL_APPLICATION_ORIGIN,
        }
    }

    pub(crate) fn from_token(token: &str) -> Option<Self> {
        if token.starts_with(PRIVATE_APPLICATION_TOKEN) { Some(Self::Private) }
        else if token.starts_with(PERSONAL_APPLICATION_TOKEN) { Some(Self::Personal) }
        else { None }
    }

    /// 公民付仍使用原宿主上的公开模块接口，按应用身份限制可用操作。
    pub fn allows_citizenpay(self, method: &str, path: &str) -> bool {
        let Some(path) = path.strip_prefix("/api/citizenpay/") else { return false };
        match (self, method, path) {
            (_, "GET", "context" | "projects" | "receipts")
            | (_, "POST", "projects")
            | (Self::Personal, "POST", "payout/quote" | "payout/review" | "payout/prepare" |
                "payout/pack" | "payout/submit" | "payout/status")
            | (Self::Private, "GET", "agreements")
            | (Self::Private, "POST", "orgout/prepare" | "orgout/pack" |
                "orgout/submit" | "orgout/status" | "orgout/proposal") => true,
            _ => match path.split('/').collect::<Vec<_>>().as_slice() {
                ["projects", id, "request"] if method == "POST" => match self {
                    Self::Personal => uuid::Uuid::parse_str(id).is_ok(),
                    Self::Private => !id.is_empty(),
                },
                ["agreements", id, "terminate"] => self == Self::Private && method == "POST" && !id.is_empty(),
                ["agreements", id] => self == Self::Private && method == "GET" && !id.is_empty(),
                _ => false,
            },
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    rate_limiter: Arc<LocalRateLimiter>,
    pub modules: Arc<modules::ModuleCatalog>,
}

// 公共库测试选择宿主；业务包在所属测试构造实际模块。 / The public library test selects the host; the business package constructs the actual module in the test to which it belongs.
#[cfg(test)]
use testing::local_module;
