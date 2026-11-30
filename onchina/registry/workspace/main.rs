//! 启动独立注册局服务并连接平台公共接口。 / Start the independent registry service and connect to the platform public interface.

use axum::{
    http::StatusCode,
    routing::{delete, get, post},
    Json,
};
use chrono::DateTime;
use onchina::*;
use onchina::{authentication, authorization, modules, transactions};
use std::sync::Arc;

pub(crate) use citizens::model::*;
pub(crate) use documents::model::*;

#[path = "../address/mod.rs"]
pub(crate) mod address;

#[path = "../citizens/mod.rs"]
pub(crate) mod citizens;

#[path = "../documents/mod.rs"]
pub(crate) mod documents;

#[path = "../institutions/mod.rs"]
pub(crate) mod institutions;

#[path = "../projection/mod.rs"]
pub(crate) mod projection;

#[path = "mod.rs"]
pub(crate) mod workspace;

mod module;
fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onchina::run_backend(local_module());
}

// 注册局专属数据库操作只由本包扩展trait提供。 / The exclusive database operation of the registry is only provided by this package extension trait.

use tracing::{info, warn};
