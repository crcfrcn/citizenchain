//! 全链统一 primitives 常量与轻量类型。 / The whole chain unifies primitives constants and lightweight types.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

#[path = "account.rs"]
pub mod account_derive; // 账户地址派生 / Derivation of account address
pub mod cid; // CID 常量与号码协议 / CID constant and number protocol
#[path = "citizen.rs"]
pub mod citizen_const; // 公民发行常量 / Citizen issuance constant
pub mod constitution; // 宪法修改「章→档位」分类(第十九条) / The classification of "chapter → gear" in the constitutional amendment (Article 19)
#[path = "core.rs"]
pub mod core_const; // 核心常量 / Core constant
#[path = "count.rs"]
pub mod count_const; // 投票治理常量 / Vote to govern the constant
#[path = "fee.rs"]
pub mod fee_policy; // 费率规则常量 / Rate rule constant
pub mod genesis; // 创世常量 / Genesis constant
#[path = "skeleton.rs"]
pub mod governance_skeleton; // 固定治理骨架冻结规格(档 A) / Fixed control skeleton freezing specification (gear A)
#[path = "institution.rs"]
pub mod institution_asset;
pub use institution_asset as institution;
pub use institution_asset as institution_constraints;
pub mod multisig; // 多签共用 trait 与类型 / Multi-sign share trait and type
#[path = "pow.rs"]
pub mod pow_const; // 全节点铸块与发行常量 / Full-node block and issuing constants
pub mod sign; // QR_V1 签名消息原语 / QR_V1 Signature Message Original Language



#[cfg(test)]
#[path = "../tests/unit.rs"]
mod tests;
