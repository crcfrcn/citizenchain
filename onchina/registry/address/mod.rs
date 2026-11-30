//! 组织镇下地址查询及链上变更准备，复用随包行政地址真源。 / Organize the address inquiry under the town and the preparation for on-chain change, and reuse the real source of the package administrative address.

#[path = "chain_call.rs"]
pub(crate) mod chain_call;
#[path = "handler.rs"]
pub(crate) mod handler;
#[path = "model.rs"]
pub(crate) mod model;
#[path = "repo.rs"]
pub(crate) mod repo;
#[path = "version.rs"]
pub(crate) mod version;
