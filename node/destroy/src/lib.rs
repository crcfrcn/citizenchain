//! 既有决议销毁详情解析。 / There is a detailed analysis of the destruction of the existing resolution.

pub mod decode;
pub mod summary;
pub mod types;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

/// 构造机构治理提案，供节点工作台共享。
pub mod proposal;
