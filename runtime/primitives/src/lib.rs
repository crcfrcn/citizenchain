//! 全链统一 primitives 常量与轻量类型。 / The whole chain unifies primitives constants and lightweight types.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod account_derive; // 账户地址派生 / Derivation of account address
pub mod cid; // CID 常量与号码协议 / CID constant and number protocol
pub mod citizen_const; // 公民发行常量 / Citizen issuance constant
pub mod constitution; // 宪法修改「章→档位」分类(第十九条) / The classification of "chapter → gear" in the constitutional amendment (Article 19)
pub mod core_const; // 核心常量 / Core constant
pub mod count_const; // 投票治理常量 / Vote to govern the constant
pub mod fee_policy; // 费率规则常量 / Rate rule constant
pub mod genesis; // 创世常量 / Genesis constant
pub mod governance_skeleton; // 固定治理骨架冻结规格(档 A) / Fixed control skeleton freezing specification (gear A)
pub mod institution_asset; // 机构账户资金操作白名单 trait 与动作枚举 / Whitelist of institutional account fund operation trait and action enumeration
pub mod institution_constraints; // 国家级单例身份与法定成员组成约束 / National single identity and legal member composition constraints
pub mod multisig; // 多签共用 trait 与类型 / Multi-sign share trait and type
pub mod pow_const; // 全节点铸块与发行常量 / Full-node block and issuing constants
pub mod sign; // QR_V1 签名消息原语 / QR_V1 Signature Message Original Language



#[cfg(test)]
#[path = "../tests/unit.rs"]
mod tests;
