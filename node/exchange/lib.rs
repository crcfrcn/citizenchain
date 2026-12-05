//! 跨链转账与同钱包兑换；两项业务独立，公共RPC和签名基础复用。 / Independent transfers and same-wallet swaps share RPC and signing infrastructure.

pub mod chain;
pub mod commands;
pub mod crosschain;
pub mod transaction;
pub mod transfer;

#[cfg(test)]
#[path = "tests/automatic.rs"]
mod automatic_tests;
