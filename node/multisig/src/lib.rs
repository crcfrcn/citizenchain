//! 共用机构付款调用以及历史提案详情。

pub mod proposal;
pub mod signing;
pub mod types;

#[cfg(test)]
#[path = "../tests/integration.rs"]
mod integration_tests;
