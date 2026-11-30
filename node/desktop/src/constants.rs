//! 导出桌面节点使用的全链共享常量。 / Export the whole chain sharing constant used by the desktop node.

pub const CC58_PREFIX: u16 = primitives::core_const::CC58_FORMAT;

pub const EXPECTED_CC58_PREFIX: u64 = CC58_PREFIX as u64;

/// 治理签名/机构查询等小响应上限（1 MB）。 / The upper limit of small responses such as governance signature/institutional query (1 MB).
pub const RPC_RESPONSE_LIMIT_SMALL: u64 = 1024 * 1024;

/// 挖矿统计/网络概览/设置等大响应上限（4 MB）。 / Mining statistics/network overview/settings and other large response limits (4 MB).
pub const RPC_RESPONSE_LIMIT_LARGE: u64 = 4 * 1024 * 1024;
#[cfg(test)]
#[path = "../tests/contract.rs"]
mod tests;
