//! 既有决议发行详情解析。 / There is an analysis of the details of the existing resolution issuance.

pub mod decode;
pub mod summary;
pub mod types;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

/// 构造机构治理提案，供节点工作台共享。
pub mod proposal;
