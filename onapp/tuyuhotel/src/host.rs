//! 酒店主机使用锁定的 Kamra 业务入口。

pub const ID: &str = "tuyuhotel";
pub const ORIGIN: &str = "https://hotel.tuyulove.com";
pub const ENTRY: &str = "/kamra";

// Kamra 岗位来自来源锁中的 DocType 权限，服务账号与平台岗位不可用作员工授权。
pub const STAFF_ROLES: &[(&str, bool)] = &[
    ("Finance", true),
    ("Front Desk", true),
    ("Hotel Admin", true),
    ("Housekeeping", true),
    ("Kamra Agent", false),
    ("Revenue Manager", true),
    ("System Manager", false),
];
