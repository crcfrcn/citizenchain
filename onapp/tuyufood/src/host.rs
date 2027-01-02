//! 餐饮主机使用锁定的 URY 和 ERPNext 业务入口。

pub const ID: &str = "tuyufood";
pub const ORIGIN: &str = "https://food.tuyulove.com";
pub const ENTRY: &str = "/ury/dashboard";

// URY 岗位目录按来源锁中的两份 Role 夹具及业务单据权限登记。
pub const STAFF_ROLES: &[(&str, bool)] = &[
    ("Accounts Manager", true),
    ("Accounts User", true),
    ("Self Ordering Manager", true),
    ("System Manager", false),
    ("URY Admin", true),
    ("URY Captain", true),
    ("URY Cashier", true),
    ("URY Manager", true),
];
