//! 活动宿主使用的 Voyant 本机团队和会话接口。

pub const ID: &str = "tuyutour";
pub const ENTRY: &str = "/bookings";
pub const LOGIN: &str = "/api/auth/admin/sign-in/email";
pub const LOGOUT: &str = "/api/auth/admin/sign-out";
pub const SESSION: &str = "/api/auth/admin/get-session?disableCookieCache=true";
pub const MEMBERS: &str = "/api/v1/admin/team/members";
pub const INVITATIONS: &str = "/api/v1/admin/team/invitations";
pub const REDEEM: &str = "/api/v1/public/invitations";

// 本机团队接口实际接受的岗位。机构所有者不通过员工任职授予。
pub const STAFF_ROLES: &[(&str, bool)] = &[
    ("owner", false),
    ("admin", true),
    ("editor", true),
    ("viewer", true),
];

pub fn invitation_token(link: &str) -> Option<&str> {
    let (_, token) = link.split_once("/accept-invite?token=")?;
    (token.len() == 43 && token.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte)))
        .then_some(token)
}
