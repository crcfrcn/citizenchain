//! 途遇餐饮选择原版 URY 及其固定依赖，站点进程由共用 Frappe 运行层管理。
pub mod host;
#[cfg(test)]
#[macro_use]
#[path = "../tests/staff.rs"]
mod shop_test_sources;
mod shop;
pub mod tuyuwork;

pub use frappehost::{Runtime, login};
pub const PROFILE: frappehost::Profile = frappehost::Profile {
    application: onpsql::institution::Application::Food,
    apps: &["frappe", "erpnext", "hrms", "ury"],
    // URY 新站点使用原版 ERPNext 的 POS Invoice 模式。
    setup: &[&[
        "execute",
        "frappe.db.set_single_value",
        "--args",
        r#"["POS Settings", "invoice_type", "POS Invoice"]"#,
    ]],
    locks: &[
        include_bytes!("../../src/frappe/sources.lock.json"),
        include_bytes!("../sources.lock.json"),
        include_bytes!("../ury.lock.json"),
    ],
};
