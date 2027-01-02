//! 厂家模块的员工岗位目录。

pub const ID: &str = "tuyufactory";
pub const ORIGIN: &str = "https://factory.tuyulove.com";
pub const ENTRY: &str = "/desk";

// ERPNext 来源锁中的业务岗位及保留身份。
pub const STAFF_ROLES: &[(&str, bool)] = &[
    ("Academics User", true),
    ("Accounts Manager", true),
    ("Accounts User", true),
    ("Administrator", false),
    ("All", false),
    ("Analytics", true),
    ("Auditor", true),
    ("Customer", false),
    ("Delivery Manager", true),
    ("Delivery User", true),
    ("Desk User", false),
    ("Employee", true),
    ("Employee Self Service", true),
    ("Fleet Manager", true),
    ("Fulfillment User", true),
    ("Guardian", false),
    ("HR Manager", true),
    ("HR User", true),
    ("Item Manager", true),
    ("Maintenance Manager", true),
    ("Maintenance User", true),
    ("Manufacturing Manager", true),
    ("Manufacturing User", true),
    ("Operator", true),
    ("Projects Manager", true),
    ("Projects User", true),
    ("Purchase Manager", true),
    ("Purchase Master Manager", true),
    ("Purchase User", true),
    ("Quality Manager", true),
    ("Sales Manager", true),
    ("Sales Master Manager", true),
    ("Sales User", true),
    ("Stock Manager", true),
    ("Stock User", true),
    ("Supplier", false),
    ("Support Team", true),
    ("System Manager", false),
    ("Technician", true),
    ("Website Manager", true),
];
