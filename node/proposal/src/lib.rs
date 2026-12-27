//! 组织提案查询、业务解码、计票和冷签投票接口。 / Organize proposal inquiry, business decoding, vote counting and cold voting interfaces.

pub mod commands;
pub mod display;
pub mod query;
pub mod tally;
pub mod types;
pub mod vote;

#[cfg(test)]
#[path = "../tests/integration.rs"]
mod integration_tests;

/// 从原票据核对旧版钱包签名。
pub mod legacy_vote;
