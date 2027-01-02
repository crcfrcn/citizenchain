//! 票务宿主使用的 Hi.Events 账户岗位和会话接口。

pub const ID: &str = "tuyuticket";
pub const ENTRY: &str = "/manage/events";
pub const LOGIN: &str = "/api/auth/login";
pub const LOGOUT: &str = "/api/auth/logout";
pub const MEMBER: &str = "/api/users/me";

// Hi.Events 的账户角色。SUPERADMIN 属于平台范围。
pub const STAFF_ROLES: &[(&str, bool)] = &[
    ("SUPERADMIN", false),
    ("ADMIN", true),
    ("ORGANIZER", true),
    ("VIEWER", true),
];

pub fn member_matches(member: &serde_json::Value, account: u64, email: &str, role: &str) -> bool {
    member["account_id"].as_u64() == Some(account)
        && member["email"].as_str().is_some_and(|value| value.eq_ignore_ascii_case(email))
        && member["status"].as_str() == Some("ACTIVE")
        && member["role"].as_str() == Some(role)
        && member["is_impersonating"].as_bool() != Some(true)
}
