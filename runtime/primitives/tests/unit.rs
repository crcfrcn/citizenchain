//! 单元测试入口，集成测试由 Cargo 单独登记。 / Unit-test entry point. Cargo lists integration tests separately.
#[path = "country.rs"]
mod country;
#[path = "cid.rs"]
mod cid;
#[path = "constants.rs"]
mod constants;
#[path = "constitution.rs"]
mod constitution;
#[path = "genesis.rs"]
mod genesis;
#[path = "governance.rs"]
mod governance;
#[path = "sign.rs"]
mod sign;

#[path = "property.rs"]
mod property;
