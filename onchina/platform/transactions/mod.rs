//! 平台通用链签会话和业务提交入口；保持现有单进程调用方式。 / The platform's general chain signature session and business submission entrance; maintain the existing single-process call method.
#[path = "handler.rs"]
pub mod handler;
#[path = "session.rs"]
pub mod session;
