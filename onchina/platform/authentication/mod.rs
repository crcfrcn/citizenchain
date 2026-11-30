//! 组织管理员身份、会话、Passkey和敏感动作认证模块。 / Organize administrator identity, sessions, Passkey, and sensitive-operation authentication modules.

#[path = "action_sign.rs"]
pub mod action_sign;
/// 统一管理员安全动作入口；注册局办理调用所属模块，原有凭证规则保持不变。 / Unify the administrator's security action entrance; the registry handles the call to the module, and the original certificate rules remain unchanged.
#[path = "actions.rs"]
pub mod actions;
/// 平台管理员登录认证能力。 / Platform administrator login authentication ability.
#[path = "login.rs"]
pub mod login;
/// 管理端操作权限分级唯一入口。 / The only entrance to the management terminal operation permission classification.
#[path = "operation_auth.rs"]
pub mod operation_auth;
/// WebAuthn passkey 鉴权(Passkey / PasskeyColdSign 档 step-up)。 / WebAuthn passkey authentication (Passkey / PasskeyColdSign file step-up).
#[path = "passkey.rs"]
pub mod passkey;
/// 管理员结构化表读写，唯一持久化入口。 / Administrator structured table reading and writing, the only persistent entrance.
#[path = "repo.rs"]
pub mod repo;
/// 管理员一次性安全授权模型(扫码签名挑战与 grant)。 / Models for one-time administrator security authorization: QR-signing challenges and grants.
#[path = "security_model.rs"]
pub mod security_model;
