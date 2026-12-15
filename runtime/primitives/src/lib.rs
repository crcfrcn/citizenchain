//! 全链共用常量和基础类型。 / Shared chain constants and types.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

#[path = "account.rs"]
pub mod account_derive; // 账户派生 / Account derivation
#[path = "../cid/mod.rs"]
pub mod cid; // CID 常量和协议 / CID constants and protocol
#[path = "citizen.rs"]
pub mod citizen_const; // 公民发行 / Citizen issuance
#[path = "core.rs"]
pub mod core_const; // 链基础常量 / Chain constants
#[path = "count.rs"]
pub mod count_const; // 投票治理 / Voting rules
#[path = "fee.rs"]
pub mod fee_policy; // 费率政策 / Fee policy
pub mod genesis; // 创世和法律 / Genesis and law
pub use genesis::constitution;
#[path = "institution.rs"]
pub mod institution_asset;
pub use institution_asset as institution;
pub use institution_asset as institution_constraints;
pub use institution_asset::governance_skeleton;
pub mod roles; // 机构固定岗位规格
pub mod multisig; // 多签共用原语 / Shared multisig primitives
#[path = "pow.rs"]
pub mod pow_const; // PoW 和全节点发行 / PoW and full-node issuance
pub use qr_protocol::sign; // QR_V1 签名 / QR_V1 signing



#[cfg(test)]
#[path = "../tests/unit.rs"]
mod tests;
