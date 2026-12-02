//! 跨链转账和兑换复用既有节点接口与SDK；不自建账本或密码学实现。 / Cross-chain transfers and swaps reuse node interfaces and SDKs, without another ledger or cryptographic implementation.

pub mod chain;
pub mod commands;
pub mod relay;
pub mod swap;
pub mod transaction;
pub mod transfer;
