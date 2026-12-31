//! 途遇旅行团接入锁定的 Voyant 原版主机及员工接口。
#[path = "../../src/tuyuwork.rs"]
mod support;
pub mod host;
mod runtime;
pub mod tuyuwork;

#[cfg(test)]
#[path = "../tests/host.rs"]
mod host_tests;
