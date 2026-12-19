//! 途遇酒店模块使用机构库内的 Kamra 站点。
pub mod host;
pub mod staff;

pub use frappehost::Runtime;

pub const PROFILE: frappehost::Profile = frappehost::Profile {
    application: onpsql::institution::Application::Hotel,
    apps: &["frappe", "kamra"],
    setup: &[],
    locks: &[
        include_bytes!("../../platform/frappe/sources.lock.json"),
        include_bytes!("../sources.lock.json"),
    ],
};
