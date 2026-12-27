//! nodeon 为链上中国、链上应用和节点提供工作台认证、链访问及服务装配。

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
use std::sync::Arc;
use tracing::warn;
use uuid::Uuid;

#[cfg(any(test, feature = "test-support"))]
include!("../tests/fixtures.rs");

pub mod audit;
pub use audit::audit_runtime;
#[path = "access.rs"]
pub mod authentication;
#[path = "permission.rs"]
pub mod authorization;
mod query;
pub use query::{chain_identity, chain_runtime, chain_url};
pub mod cid;
pub use cid::citizen_region_names;
/// 文件上传限制与模块声明校验共享同一个上限。
pub const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES + 64 * 1024;

#[path = "roles.rs"]
pub mod local_roles;
pub use http::response;
pub use http::{admin_session_routes, application_routes, application_state, institution_labels, institution_operation, institution_routes, InstitutionOperation, api_error, decode_db_page_cursor, page_from_rows, DbPageCursor};
pub use http::{offset_page_from_window, upload_body_limit, valid_file_size};
pub use http::{assemble_routes, platform_routes};
#[cfg(any(test, feature = "test-support"))]
pub(crate) use http::build_routes;
#[path = "orgs.rs"]
pub mod institutions;
pub mod modules;
pub mod governance;
pub mod qr;
mod security;
pub use security::{crypto, disable_core_dumps, lan, parent_shutdown, shutdown_signal, tls, ModuleRequest};
pub(crate) use security::security_http;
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
pub mod onauth;

#[cfg(feature = "desktop-host")]
pub mod on;
#[cfg(feature = "desktop-host")]
pub mod onapp;
#[cfg(feature = "desktop-host")]
pub mod onstate;

/// HTTPS 入口唯一真源；宿主通过 --describe 向节点公开。 / HTTPS is the only true source of the entrance; the host is open to the node through --describe.
pub const PLATFORM_HOST: &str = "onstate.crcfrcn.com";
/// 公开 HTTPS 端口，节点管理的宿主使用独立回环端口。
pub const PLATFORM_PORT: u16 = 443;
/// 浏览器、Passkey 与调用方共用的完整 HTTPS 入口。 / The complete HTTPS entrance shared by the browser, Password and the caller.
pub fn platform_url() -> String {
    format!("https://{PLATFORM_HOST}/")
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

mod http;

impl AppState {
    pub fn with_modules(db: Db, modules: Arc<modules::ModuleCatalog>) -> Self {
        Self { db, rate_limiter: Arc::new(LocalRateLimiter::new()), modules }
    }
}
