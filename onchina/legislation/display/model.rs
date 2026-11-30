//! 定义立法大屏的席位、活跃提案和看板响应模型。 / Define the seats, active proposals and kanban response models on the legislative big screen.

use serde::Serialize;

use crate::chain_read_proposal::LegProposalState;

/// 单个席位(议员)对当前提案的投票态。 / The voting status of a single seat (member) on the current proposal.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SeatView {
    /// 完整票据身份，仅供前端稳定 key 使用。 / The identity of the complete bill is only for the use of the front-end stable key.
    pub(crate) ticket_id: String,
    pub(crate) role_code: String,
    /// 人员当前有效绑定账户；没有绑定时保留冻结人员CID和票据。 / The personnel are currently validly bound to the account; if there is no binding, the frozen personnel CID and bills are kept.
    pub(crate) account_id: Option<String>,
    pub(crate) person_cid: String,
    /// 姓名只取同块identity可用资料；缺失时留空，不推造历史姓名。 / The name only takes the available information of the same block of identity; leave it blank when it is missing, and do not create a historical name.
    pub(crate) name: String,
    /// 机构岗位名称(链上 entity 任职关系)。 / Institutional job title (on-chain entity service relationship).
    #[serde(rename = "title")]
    pub(crate) role_name: String,
    /// 该席位对本提案的院内投票:`Some(true)`=赞成 / `Some(false)`=反对 / `None`=未投。 / The seat voted in the house for this proposal: `Some(true)`=in favor / `Some(false)`=no/ `None`=non.
    pub(crate) vote: Option<bool>,
}

/// 单个活跃提案的看板视图(进度投影 + 席位板 + 聚合计数)。 / Kanban view of a single active proposal (progress projection + seat board + aggregate count).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveProposalView {
    /// 提案进度只读投影(阶段/状态/计票,复用 `LegProposalState`)。 / The progress of the proposal is read-only projection (stage/status/counting, reuse `LegProposalState`).
    pub(crate) state: LegProposalState,
    /// 本机构议员对该提案的逐席投票。 / The members of this body voted on the proposal one by one.
    pub(crate) seats: Vec<SeatView>,
    /// 赞成席位数。 / The number of seats in favor.
    pub(crate) approved_count: u32,
    /// 反对席位数。 / The number of opposing seats.
    pub(crate) rejected_count: u32,
    /// 未投席位数。 / The number of uncast seats.
    pub(crate) pending_count: u32,
}

/// 大屏看板顶层快照(本节点机构 + 名册规模 + 活跃提案列表)。 / Top-level snapshot of the large-screen board (node organization + roster scale + active proposal list).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DisplayBoard {
    /// 本节点绑定机构码(如 `NRP`)。 / This node binds the institutional code (such as `NRP`).
    pub(crate) institution_code: String,
    /// 机构简称(单源 `cid_short_name`;未加载为 `None`)。 / The abbreviation of the institution (single source `cid_short_name`; not loaded as `None`).
    pub(crate) cid_short_name: Option<String>,
    /// 辖区文案(省·市;国家级为「全国」)。 / Jurisdictional copywriting (provincial and municipal; national level is "national").
    pub(crate) scope_label: String,
    /// 本机构议员岗位的有效人员任职数。 / The number of valid personnel in the position of members of the institution.
    pub(crate) roster_total: u32,
    /// 活跃立法提案看板(仅 kind=立法;无活跃提案时为空)。 / Active legislative proposal board (only kind = legislation; empty when there is no active proposal).
    pub(crate) active_proposals: Vec<ActiveProposalView>,
}
