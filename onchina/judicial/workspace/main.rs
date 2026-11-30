//! 启动独立司法模块服务，连接平台公共库和本包业务。 / Launch the independent judicial module service to connect the platform public library and this package business.

use onchina::modules;
use std::sync::Arc;

mod module;
#[path = "mod.rs"]
pub(crate) mod workspace;
fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onchina::run_backend(local_module());
}
