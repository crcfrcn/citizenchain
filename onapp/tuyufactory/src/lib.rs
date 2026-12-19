//! 途遇厂家只启用 Frappe 与 ERPNext，以所属机构的 schema 运行。
pub mod host;
pub mod staff;

const PROFILE: frappehost::Profile = frappehost::Profile {
    application: onpsql::institution::Application::Factory,
    apps: &["frappe", "erpnext"],
    locks: &[
        include_bytes!("../sources.lock.json"),
        include_bytes!("../../platform/frappe/sources.lock.json"),
    ],
    setup: &[],
};
