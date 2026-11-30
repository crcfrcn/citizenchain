//! 单元测试唯一入口；独立集成目标由Cargo显式注册。 / The only entrance to unit testing; the independent integration target is explicitly registered by Cargo.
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
