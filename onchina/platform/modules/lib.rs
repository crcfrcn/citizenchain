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

#[path = "../audit/handler.rs"]
pub mod audit;
#[path = "../authentication/mod.rs"]
pub mod authentication;
#[path = "../client/mod.rs"]
mod citizenapp;
#[path = "../codes/mod.rs"]
pub mod codes;

#[path = "../audit/runtime.rs"]
pub mod audit_runtime;
/// 公民 CID finalized 六读闭环快照；注册局办理、查询和投影共用。 / Citizen CID finalized six-reading closed-loop snapshot; registry processing, inquiry and projection sharing.
#[path = "../chain/identity.rs"]
pub mod chain_identity;
/// 跨业务复用的链上凭证签名、SCALE payload 与 genesis hash 对齐工具。 / Cross-business reuse of on-chain certificate signature, SCALE payload and genesis hash alignment tool.
#[path = "../chain/runtime.rs"]
pub mod chain_runtime;
#[path = "../transactions/submit.rs"]
pub mod chain_submit;
/// 链 RPC URL 统一读取入口,业务模块不得直接读环境变量。 / Chain RPC URL unified reading entrance, business modules are not allowed to read environment variables directly.
#[path = "../chain/url.rs"]
pub mod chain_url;
/// PostgreSQL 连接池和当前结构化 schema 初始化。 / PostgreSQL connection pool and current structured schema initialization.
#[path = "../database/connection.rs"]
pub mod database;
/// 内嵌私有 PostgreSQL 生命周期(onchina 自管;Card 05 零依赖部署)。 / Embedded private PostgreSQL lifecycle (onchina self-management; Card 05 zero dependency deployment).
#[path = "../database/embedded.rs"]
pub(crate) mod database_embedded;
#[path = "../security/lan.rs"]
mod lan;
/// QR_V1 协议和链上中国平台签名二维码构造。 / QR_V1 protocol and on-chain Chinese platform signature QR code structure.
#[path = "../qr/mod.rs"]
pub mod qr;
/// HTTP API 通用响应、分页和健康检查输出模型。 / HTTP API general response, paging and health check output model.
#[path = "../communication/response.rs"]
pub mod response;
#[path = "../security/http.rs"]
pub(crate) mod security_http;
/// 公信 HTTPS 证书申请、续期和热加载。 / Public trust HTTPS certificate application, renewal and hot loading.
#[path = "../security/tls.rs"]
pub(crate) mod tls;

#[path = "../authorization/mod.rs"]
pub mod authorization;
#[path = "../security/crypto.rs"]
pub mod crypto;
#[path = "../documents/mod.rs"]
pub mod documents;
#[path = "../indexer/mod.rs"]
pub mod indexer;
#[path = "../institutions/mod.rs"]
pub mod institutions;
#[path = "mod.rs"]
pub mod modules;
#[path = "../transactions/mod.rs"]
pub mod transactions;
#[path = "../workspace/mod.rs"]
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
include!("../communication/models.rs");
include!("../database/records.rs");
include!("../database/maintenance.rs");
include!("../security/server.rs");
include!("../communication/error.rs");
include!("../communication/routes.rs");

// 公共库测试选择宿主；业务包在所属测试构造实际模块。 / The public library test selects the host; the business package constructs the actual module in the test to which it belongs.
#[cfg(test)]
use testing::local_module;

/// 仅开发测试使用，正式平台和模块不编入测试入口。 / It is only for development and testing, and the official platform and modules are not included in the test entrance.
#[cfg(any(test, feature = "test-support"))]
#[path = "../tests/support.rs"]
pub mod testing;
