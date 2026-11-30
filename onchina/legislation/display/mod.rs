//! 组织只读立法大屏的链数据、看板装配和公开接口。 / Organize read-only legislative large-screen chain data, board assembly and public interface.

#[path = "chain_read.rs"]
pub(crate) mod chain_read;
/// 免登录只读 HTTP 入口(`GET /api/public/legislation/display/board`)。 / Login-free read-only HTTP entry (`GET /api/public/legislation/display/board`).
#[path = "handler.rs"]
pub(crate) mod handler;
/// 大屏看板 DTO(机构头 + 名册 + 每个活跃提案的进度与席位)。 / Large-screen billboard DTO (institution head + roster + progress and seat of each active proposal).
#[path = "model.rs"]
pub(crate) mod model;
/// 名册 × 活跃提案 × 逐席投票的聚合装配。 / Roster × Active Proposal × Converged Assembly of Vote by Seat.
#[path = "service.rs"]
pub(crate) mod service;
