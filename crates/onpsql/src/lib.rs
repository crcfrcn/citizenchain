//! 统一节点内 PostgreSQL 生命周期、结构迁移与机构数据库访问。

pub mod db;
pub mod institution;

pub use db::{database_url_targets_local_host_only, postgres_error_text, Pool};
pub use institution::{Cluster, Store};
