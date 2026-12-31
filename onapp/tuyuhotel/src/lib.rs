//! 途遇酒店模块使用机构库内的 Kamra 站点。
#[path = "../../src/tuyuwork.rs"]
mod support;
pub mod host;
pub mod tuyuwork;

pub use crate::support::Runtime;

pub const PROFILE: crate::support::Profile = crate::support::Profile {
    application: onpsql::institution::Application::Hotel,
    apps: &["frappe", "kamra"],
    setup: &[],
};
