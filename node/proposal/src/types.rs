//! 定义提案编号、元数据、状态和详情的公开模型。 / Define the public model of proposal number, metadata, status and details.

use nodeupgrade::types::RuntimeUpgradeDetail;

use noderesolutionissue::types::ResolutionIssuanceDetail;

use nodedestroy::types::ResolutionDestroyDetail;

use primitives::cid::code::InstitutionCode;

use serde::Serialize;

/// 把机构码 [u8;4] 序列化为 4 字符展示串(末尾 `\0` 填充去掉),便于前端消费。 / Serialize the mechanism code [u8;4] into a 4-character display string (remove the `\0` at the end) to facilitate front-end consumption.
fn serialize_internal_code<S>(
    code: &Option<InstitutionCode>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    match code {
        Some(code) => {
            let end = code.iter().position(|&b| b == 0).unwrap_or(code.len());
            serializer.serialize_some(&String::from_utf8_lossy(&code[..end]))
        }
        None => serializer.serialize_none(),
    }
}

/// 提案展示号（双层 ID）：`ProposalDisplayId[id]` 反查值。 / Proposal display number (double-layer ID): `ProposalDisplayId[id]` reverse value check.
///
/// 主键 `proposal_id` 是全局单调 u128;展示号通过本结构持有 / The primary key `proposal_id` is global monotone u128; the display number is held through this structure
/// `(year, seq_in_year)`,渲染层把它拼成 "2026000123" 风格。 / `(year, seq_in_year)`, the rendering layer spells it into "2026000123" style.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalDisplayMeta {
    pub year: u32,
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub seq_in_year: u64,
}

/// 提案元数据（从 VotingEngine::Proposals 解码）。 / Proposal metadata (decoded from VotingEngine::Proposals).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalMeta {
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    /// 0=内部投票, 1=联合投票。 / 0 = internal vote, 1 = joint vote.
    pub kind: u8,
    /// 0=内部投票, 1=联合投票内部投票阶段, 2=联合公投阶段。 / 0 = internal voting, 1 = joint voting internal voting stage, 2 = joint referendum stage.
    pub stage: u8,
    /// 0=投票中, 1=通过, 2=否决, 3=已执行, 4=执行失败。 / 0=in voting, 1=pass, 2=veto, 3=executed, 4=failed execution.
    pub status: u8,
    /// 仅内部投票:机构码(CID institution_code),序列化为 4 字符展示串。 / Internal voting only: CID institution_code, serialized into a 4-character display string.
    #[serde(serialize_with = "serialize_internal_code")]
    pub internal_code: Option<InstitutionCode>,
    /// 发起机构唯一 CID；个人多签、公民个人或系统提案为空。 / The only CID of the initiating institution; individual multi-signature, citizen individual or system proposal is empty.
    pub actor_cid_number: Option<String>,
    /// 仅在具体资产账户或个人多签参与执行时存在。 / It only exists when a specific asset account or an individual signs more to participate in the execution.
    pub execution_account_id: Option<String>,
    /// 机构类提案关联的机构 CID 列表；个人多签提案为空。 / List of institutional CIDs associated with institutional proposals; individual multi-signed proposals are empty.
    pub subject_cid_numbers: Vec<String>,
}

/// 投票计数。 / Vote count.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteTally {
    pub yes: u32,
    pub no: u32,
}

/// 联合投票计数（权重制）。 / Joint voting counting (weight system).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JointVoteTally {
    pub yes: u32,
    pub no: u32,
}

/// 联合公投计数。 / The count of the joint referendum.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferendumVoteTally {
    pub yes: u64,
    pub no: u64,
}

/// 提案完整信息（元数据 + 业务详情 + 投票进度）。 / Complete information of the proposal (metadata + business details + voting progress).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalFullInfo {
    pub meta: ProposalMeta,
    #[serde(flatten)]
    pub business_details: nodemultisig::types::ProposalDetails,
    pub runtime_upgrade_detail: Option<RuntimeUpgradeDetail>,
    pub fee_rate_detail: Option<FeeRateProposalDetail>,
    pub resolution_issuance_detail: Option<ResolutionIssuanceDetail>,
    pub resolution_destroy_detail: Option<ResolutionDestroyDetail>,
    pub internal_tally: Option<VoteTally>,
    pub joint_tally: Option<JointVoteTally>,
    pub referendum_tally: Option<ReferendumVoteTally>,
    /// 提案创建时冻结的机构投票岗位主体；个人多签主体不在此列表中。 / The main body of the institutional voting position frozen when the proposal was created; the subject of personal multi-signature is not in this list.
    pub voter_role_subjects: Vec<VoterRoleSubject>,
    pub frozen_vote_view: Option<FrozenVoteView>,
    /// 关联机构名称（通过 `subject_cid_numbers` 反查）。 / The name of the associated institution (check back through `subject_cid_numbers`).
    pub cid_full_name: Option<String>,
}

/// 前端用于过滤可投岗位的最小岗位主体镜像。 / The front-end is used to filter the mirror image of the smallest position subject that can be submitted.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoterRoleSubject {
    pub cid_number: String,
    pub role_code: String,
}

/// 费率提案详情。 / Details of the rate proposal.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeRateProposalDetail {
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    /// 发起机构唯一 CID。 / The only CID of the initiating institution.
    pub actor_cid_number: String,
    /// 承担该费率业务的机构账户。 / The institutional account that undertakes the rate business.
    pub institution_account_id: String,
    pub new_rate_bp: u32,
}

/// 机构详情的简介卡片内容，直接从业务动作提取。 / The content of the introduction card of the institution's details is extracted directly from the business action.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalCardContent {
    pub action_label: &'static str,
    pub amount_fen: Option<String>,
    pub remark: Option<String>,
}

/// 提案列表项（轻量，用于列表展示）。 / Proposal list items (lightweight, used for list display).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalListItem {
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    pub display_id: String,
    pub kind: u8,
    pub kind_label: String,
    pub stage: u8,
    pub stage_label: String,
    pub status: u8,
    pub status_label: String,
    pub cid_full_name: Option<String>,
    /// 简要描述（转账提案：金额+备注，升级提案：reason 前 50 字）。 / Brief description (transfer proposal: amount + remarks, escalation proposal: the first 50 words of reason).
    pub summary: String,
    pub card: Option<ProposalCardContent>,
}

/// 提案分页结果。 / Proposal paging results.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalPageResult {
    pub items: Vec<ProposalListItem>,
    /// 是否还有更多。 / Is there more?
    pub has_more: bool,
    pub warning: Option<String>,
}

/// 提案业务动作（统一解码结果）。 / Proposal business action (unified decoding results).
///
/// 列表 summary 与详情 `ProposalFullInfo` 的各个 `*_detail` 字段均由它派生, / Each `*_detail` field of the list summary and details `ProposalFullInfo` is derived from it,
/// 保证两条路径对同一提案看到一致内容,避免再次出现"列表说无详情、详情页却能显示"的漂移。 / Ensure that the two paths see the same content for the same proposal, so as to avoid the drift of "the list says no details, but the details page can be displayed" again.
///
/// 每种变体用 `Box` 包裹是为了控制 enum 大小(`ResolutionIssuance` 含 Vec 较重)。 / Each variant is wrapped in `Box` to control the size of the enum (`ResolutionIssuance` contains a heavier Vec).
pub(crate) enum ProposalAction {
    Business(Box<crate::business::ProposalAction>),
    RuntimeUpgrade(Box<RuntimeUpgradeDetail>),
    ResolutionIssuance(Box<ResolutionIssuanceDetail>),
    ResolutionDestroy(Box<ResolutionDestroyDetail>),
    /// 费率提案详情展示结构已保留，链上查询接入前该动作分支暂不构造。 / The detailed display structure of the rate proposal has been retained, and the action branch will not be constructed for the time being before the on-chain query access.
    #[allow(dead_code)]
    FeeRate(Box<FeeRateProposalDetail>),
    /// 所有可能数据源都查过仍无命中,展示层回退为"无详情数据"。 / All possible data sources have been checked, but there is still no hit, and the display layer returns to "no detailed data".
    Unknown,
}

// ──── 投票状态查询 ──── / ──── Voting status inquiry ────

/// 用户投票状态。 / User voting status.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserVoteStatus {
    /// 提案 ID。 / Proposal ID.
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    /// 提案 kind（0=内部, 1=联合）。 / Proposal kind (0=internal, 1=joint).
    pub kind: u8,
    /// 提案当前阶段。 / The current stage of the proposal.
    pub stage: u8,
    /// 机构岗位票据使用的岗位码；个人多签为 null。 / The job code used in the institutional position bill; the individual's multiple signatures is null.
    pub voter_role_code: Option<String>,
    /// 该用户是否已在内部阶段投票：null=未投票, true=赞成, false=反对。 / Whether this user has voted in the internal stage: null means not voted, true means in favor, and false means against.
    pub internal_vote: Option<bool>,
    /// 该用户是否已在联合阶段投票（通过机构）：null=未投票, true=赞成, false=反对。 / Whether the user has voted in the joint stage (through the agency): null=no vote, true=yes, false=no.
    pub joint_vote: Option<bool>,
}

/// 只读最终块冻结人员票据；账户与identity绑定版本只表达当前签名绑定。 / A read-only view of personnel voting tickets frozen at a finalized block; the account and identity binding revision describe only the current signing binding.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrozenVoteView {
    pub proposal_id: String,
    pub genesis_hash: String,
    pub block_hash: String,
    pub block_number: String,
    pub end_block: String,
    pub kind: u8,
    pub stage: u8,
    pub status: u8,
    pub actor_cid_number: Option<String>,
    pub scope_error: Option<String>,
    pub roles: Vec<FrozenRoleSnapshot>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrozenRoleSnapshot {
    pub cid_number: String,
    pub role_code: String,
    pub error: Option<String>,
    pub voters: Vec<FrozenVoter>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrozenVoter {
    pub person_cid: Option<String>,
    pub account_id: Option<String>,
    pub binding_revision: Option<String>,
    pub vote: Option<bool>,
    pub vote_error: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalVoteSubmitResult {
    pub tx_hash: Option<String>,
    pub observed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FrozenVoteBinding {
    pub genesis_hash: String,
    pub proposal_id: String,
    pub cid_number: String,
    pub role_code: String,
    pub account_id: String,
    pub person_cid: String,
    pub binding_revision: String,
}

impl FrozenVoteBinding {
    pub(crate) fn same_ticket(&self, other: &Self) -> bool {
        self.genesis_hash == other.genesis_hash
            && self.proposal_id == other.proposal_id
            && self.cid_number == other.cid_number
            && self.role_code == other.role_code
            && self.person_cid == other.person_cid
    }
}
