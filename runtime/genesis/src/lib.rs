//! 全链共用常量和基础类型。 / Shared chain constants and types.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

#[cfg(feature = "phase")]
pub mod chain;

pub mod accounts; // 账户派生及通用校验 / Account derivation and validation
#[path = "../cid/mod.rs"]
pub mod cid; // CID 常量和协议 / CID constants and protocol
#[path = "core.rs"]
pub mod core_const; // 链基础常量 / Chain constants
pub mod genesis; // 创世和法律 / Genesis and law
pub use genesis::constitution;
#[path = "pow.rs"]
pub mod pow_const; // PoW 和全节点发行 / PoW and full-node issuance
pub use qr_protocol::sign; // QR_V1 签名 / QR_V1 signing

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
