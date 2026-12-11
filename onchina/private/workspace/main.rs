//! 启动独立私权机构服务并连接平台公共接口。 / Launch independent private institution services and connect to the public interface of the platform.

use std::sync::Arc;

mod module;
fn local_module() -> Option<Arc<dyn onchina::modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onchina::run_backend(local_module());
}
