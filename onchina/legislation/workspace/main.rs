//! 启动独立立法模块服务并连接平台公共接口。 / Start the independent legislative module service and connect to the platform's public interface.

use axum::routing::{get, post};
use onchina::*;
use onchina::{authentication, modules, transactions};
use std::sync::Arc;

/// 预算案（类>款>项>目）字段 schema；未来由预算业务模块接入代表机构表决。 / Budget (class> section>project>item) field schema; in the future, the budget business module will be connected to the representative body for voting.
#[path = "../budget/mod.rs"]
pub(crate) mod budget;

#[path = "../proposals/category.rs"]
pub(crate) mod category;
/// 提案进度只读投影（Proposal + 代表/法律元数据 + tally）。 / Proposal progress read-only projection (Proposal + representative/legal metadata + tally).
#[path = "../proposals/chain_read_proposal.rs"]
pub(crate) mod chain_read_proposal;
/// 大屏只读看板(Phase 3)——本节点机构名册 × 活跃提案 × 逐席投票聚合,免登录只读。 / Large-screen read-only board (Phase 3) - this node institutional roster × active proposal × seat-by-seat voting aggregation, no login-only read-only.
#[path = "../display/mod.rs"]
pub(crate) mod display;
/// 立法与表决 HTTP handler(/api/legislation/* 发起/表决/读法律/读提案)。 / Legislation and voting HTTP handler (/api/legislation/* initiate/ vote/read the law/read the proposal).
#[path = "../proposals/handler.rs"]
pub(crate) mod handler;
/// 法律案——章节条款提案 + 院内/两院表决 + 签署的链交互编码器(Phase 1)。 / Legal case - chapter clause proposal + court/two court voting + signed chain interactive encoder (Phase 1).
#[path = "../laws/mod.rs"]
pub(crate) mod law;

#[path = "../proposals/model.rs"]
pub(crate) mod model;
/// 任免案（人事任免职书）字段 schema；未来由任免业务模块接入代表机构表决。 / The field schema of the appointment and dismissal case (personnel appointment and dismissal letter); in the future, the appointment and dismissal business module will be connected to the representative body for voting.
#[path = "../personnel/mod.rs"]
pub(crate) mod personnel;

mod module;
#[path = "mod.rs"]
pub(crate) mod workspace;
fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onchina::run_backend(local_module());
}
