//! 途遇厂家只启用 Frappe 与 ERPNext，以所属机构的 schema 运行。
#[path = "../../src/tuyuwork.rs"]
mod support;
pub mod host;
pub mod tuyuwork;

const PROFILE: crate::support::Profile = crate::support::Profile {
    application: onpsql::institution::Application::Factory,
    apps: &["frappe", "erpnext"],
    setup: &[],
};
