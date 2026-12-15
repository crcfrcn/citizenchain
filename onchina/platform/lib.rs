//! 提供链上中国宿主与业务模块共用的状态和公共接口。 / Provide the status and public interface shared by the Chinese host and the business module on the chain.

use axum::{
    http::StatusCode,
    middleware,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use base64::Engine as _;
use chrono::{DateTime, Utc};
use postgres::config::Host;
use serde::Serialize;
use std::{net::SocketAddr, sync::Arc};
use tracing::{info, warn};
use uuid::Uuid;

#[cfg(any(test, feature = "test-support"))]
include!("tests/support.rs");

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
pub mod codes;
pub use codes::citizen_region_names;
#[path = "db.rs"]
pub mod database;
pub(crate) use database::embedded as database_embedded;
#[path = "docs.rs"]
pub mod documents;
mod http;
mod local_roles;
pub use http::response;
pub use http::{api_error, decode_db_page_cursor, page_from_rows, DbPageCursor};
pub(crate) use http::{build_routes, offset_page_from_window, platform_routes};
pub mod indexer;
#[path = "orgs.rs"]
pub mod institutions;
pub(crate) use institutions::{institution_category_from_text, institution_category_text, institution_from_subject_row, institution_row_from_pg_row};
pub mod modules;
pub mod qr;
mod security;
pub use security::{crypto, run_backend};
pub(crate) use security::{security_http, tls};
#[cfg(test)]
pub(crate) use security::{parent_shutdown, shutdown_signal};
#[path = "tx.rs"]
pub mod transactions;
pub use transactions::chain_submit;
pub mod workspace;

use crate::codes::model::*;
pub use crate::database::Db;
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

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    rate_limiter: Arc<LocalRateLimiter>,
    pub modules: Arc<modules::ModuleCatalog>,
}

// 公共库测试选择宿主；业务包在所属测试构造实际模块。 / The public library test selects the host; the business package constructs the actual module in the test to which it belongs.
#[cfg(test)]
use testing::local_module;

#[allow(dead_code, reason = "Shared source also builds as a library")]
fn main() {
    run_backend(None);
}
