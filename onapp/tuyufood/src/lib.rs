//! 途遇餐饮选择原版 URY 及其固定依赖，站点进程由共用 Frappe 运行层管理。
#[path = "../../src/tuyuwork.rs"]
mod support;
pub mod host;
mod shop;
pub mod tuyuwork;

pub use crate::support::{Runtime, login};
pub const PROFILE: crate::support::Profile = crate::support::Profile {
    application: onpsql::institution::Application::Food,
    apps: &["frappe", "erpnext", "hrms", "ury"],
    // URY 新站点使用原版 ERPNext 的 POS Invoice 模式。
    setup: &[&[
        "execute",
        "frappe.db.set_single_value",
        "--args",
        r#"["POS Settings", "invoice_type", "POS Invoice"]"#,
    ]],
};
