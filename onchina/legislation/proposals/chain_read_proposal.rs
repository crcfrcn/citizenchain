//! 读取并严格解码提案及投票元数据，投影链上阶段和计票事实。 / Read and strictly decode the proposal and voting metadata, and project the stages and counting facts on the chain.

use super::law::model::{house_ref, HouseRef};
use codec::{Decode, DecodeAll};
use onchina::chain_url;
use serde::Serialize;
use subxt::dynamic;

/// engingcore `Proposal<BlockNumber, AccountId>` 解码镜像(BlockNumber=u32 / AccountId=[u8;32])。 / Engingcore `Proposal<BlockNumber, AccountId>` decoding mirror (BlockNumber=u32 / AccountId=[u8;32]).
#[derive(Debug, Decode)]
#[allow(dead_code)] // SCALE 解码镜像:未读字段只保序,删字段会破坏 Decode 对齐。 / SCALE decoding mirror image: Unread fields only maintain order, and deleting fields will destroy Decode alignment.
pub struct OnChainProposal {
    /// 提案种类(2 = 立法,PROPOSAL_KIND_LEGISLATION)。 / Type of proposal (2 = legislation, PROPOSAL_KIND_LEGISLATION).
    pub kind: u8,
    /// 阶段(10 院内 / 11 公投 / 12 签署 / 13 会签 / 14 护宪)。 / Stage (10 in-house / 11 referendum / 12 signing / 13 signing / 14 constitutional protection).
    pub stage: u8,
    /// 状态(投票中 / 通过 / 否决)。 / Status (voting / pass / veto).
    pub status: u8,
    /// 机构码只用于提案分类/路由,不是机构归属真源。 / The agency code is only used for proposal classification/routing, not the agency belongs to the true source.
    pub internal_code: Option<[u8; 4]>,
    /// 发起机构唯一身份；个人多签、公民个人或系统提案为空。 / The only identity of the initiator; multiple signatures of individuals, citizens or system proposals are empty.
    pub actor_cid_number: Option<Vec<u8>>,
    /// 具体资产账户或个人多签执行账户，不得作为机构身份。 / A specific asset account or personal multisig execution account must not serve as an institution identity.
    pub execution_account_id: Option<[u8; 32]>,
    /// 受影响机构 CID 列表，不得替代发起机构 CID。 / The list of affected institution CIDs must not replace the initiating institution's CID.
    pub subject_cid_numbers: Vec<Vec<u8>>,
    pub start: u32,
    pub end: u32,
}

/// 代表机构身份完整保存机构CID和岗位码。 / The identity of the representative agency shall be completely preserved and the CID and post code of the institution.
type RepresentativeBody = entitybase::RoleSubject<Vec<u8>, Vec<u8>>;

/// RepresentativeRoute按实际RoleSubject编码。 / RepresentativeRoute is encoded according to the actual RoleSubject.
#[derive(Debug, Decode)]
pub enum OnChainRepresentativeRoute {
    Single(RepresentativeBody),
    Sequential(Vec<RepresentativeBody>),
}

impl OnChainRepresentativeRoute {
    fn bodies(&self) -> Vec<RepresentativeBody> {
        match self {
            Self::Single(body) => vec![body.clone()],
            Self::Sequential(bodies) => bodies.clone(),
        }
    }
}

/// `RepresentativeVoteRule` SCALE 镜像。 / `RepresentativeVoteRule` SCALE mirror image.
#[derive(Debug, Decode, Clone, Copy)]
pub enum OnChainRepresentativeRule {
    Regular,
    Major,
    Special,
}

impl OnChainRepresentativeRule {
    fn index(self) -> u8 {
        self as u8
    }
}

/// `VoteProcedure` SCALE 镜像。 / `VoteProcedure` SCALE mirror image.
#[derive(Debug, Decode, Clone, Copy)]
pub enum OnChainVoteProcedure {
    RepresentativeOnly,
    Legislation,
}

impl OnChainVoteProcedure {
    fn index(self) -> u8 {
        self as u8
    }
}

/// legislationvote `RepresentativeMeta<T>` 完整解码镜像。 / Legislationvote `RepresentativeMeta<T>` complete decoding mirror image.
#[derive(Debug, Decode)]
pub struct OnChainRepresentativeMeta {
    pub route: OnChainRepresentativeRoute,
    pub current_body: u32,
    pub rule: OnChainRepresentativeRule,
    pub procedure: OnChainVoteProcedure,
}

/// LegislationMeta完整布局，拒绝旧前缀和尾随字节。 / LegislationMeta complete layout, rejecting old prefixes and tailing bytes.
#[derive(Debug, Decode)]
#[allow(dead_code)] // SCALE 解码镜像:未读字段只保序,删字段会破坏 Decode 对齐。 / SCALE decoding mirror image: Unread fields only maintain order, and deleting fields will destroy Decode alignment.
pub struct OnChainLegislationMeta {
    pub executive: Option<RepresentativeBody>,
    pub override_signers: Vec<RepresentativeBody>,
    pub needs_guard: bool,
    pub guard: Option<RepresentativeBody>,
}

/// `VoteCountU32` 解码镜像（代表机构计票）。 / `VoteCountU32` decoding mirror image (counting votes on behalf of the agency).
#[derive(Debug, Decode, Default)]
pub struct OnChainVoteCount32 {
    pub yes: u32,
    pub no: u32,
}

/// `VoteCountU64` 解码镜像(公投计票)。 / `VoteCountU64` decoding mirror image (public vote counting).
#[derive(Debug, Decode, Default)]
pub struct OnChainVoteCount64 {
    pub yes: u64,
    pub no: u64,
}

/// 计票只读投影(院内 u32 计数统一加宽为 u64 展示)。 / The counting of votes is read-only projection (the u32 count in the courtyard is uniformly widened to u64 display).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteTally {
    pub yes: u64,
    pub no: u64,
}

/// 提案进度只读投影(供操作端进度页与大屏消费;不含计票判定,只搬运链上事实)。 / The progress of the proposal is read-only projection (for the operation terminal progress page and large-screen consumption; excluding ticket counting and judgment, only carrying the facts on the chain).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegProposalState {
    #[serde(serialize_with = "onchina::response::serialize_decimal")]
    pub proposal_id: u128,
    /// 提案种类(2 = 立法)。 / Type of proposal (2 = legislation).
    pub kind: u8,
    /// 阶段(10 院内 / 11 公投 / 12 签署 / 13 会签 / 14 护宪)。 / Stage (10 in-house / 11 referendum / 12 signing / 13 signing / 14 constitutional protection).
    pub stage: u8,
    /// 状态(投票中 / 通过 / 否决)。 / Status (voting / pass / veto).
    pub status: u8,
    /// 常规、重要、特别三类数学规则索引。 / Index of three types of mathematical rules: regular, important and special.
    pub representative_rule: u8,
    /// 当前代表机构索引。 / The current index of the representative institution.
    pub current_body: u32,
    /// 0=代表表决终局，1=继续法律专属程序。 / 0 = represent the end of voting, 1 = continue the exclusive legal procedure.
    pub vote_procedure: u8,
    pub needs_guard: bool,
    /// 代表机构路线（机构 CID）。 / Representative agency route (institution CID).
    pub representative_bodies: Vec<HouseRef>,
    /// 阶段起止块。 / Stage start and end block.
    pub start_block: u32,
    pub end_block: u32,
    /// 当前代表机构计票。 / At present, the representative agency counts votes.
    pub representative_tally: VoteTally,
    /// 公投计票(非特别案为 0/0)。 / Vote counting for the referendum (0/0 for non-special cases).
    pub referendum_tally: VoteTally,
}

/// 链上 Proposal + 分离元数据 + tally → 只读投影 `LegProposalState`。 / On-chain Proposal + Separate metadata + tally → Read-only projection `LegProposalState`.
pub fn build_leg_proposal_state(
    proposal_id: u128,
    proposal: &OnChainProposal,
    representative_meta: &OnChainRepresentativeMeta,
    legislation_meta: &OnChainLegislationMeta,
    representative_tally: &OnChainVoteCount32,
    referendum_tally: &OnChainVoteCount64,
) -> LegProposalState {
    LegProposalState {
        proposal_id,
        kind: proposal.kind,
        stage: proposal.stage,
        status: proposal.status,
        representative_rule: representative_meta.rule.index(),
        current_body: representative_meta.current_body,
        vote_procedure: representative_meta.procedure.index(),
        needs_guard: legislation_meta.needs_guard,
        representative_bodies: representative_meta
            .route
            .bodies()
            .iter()
            .map(|body| house_ref(&body.cid_number))
            .collect(),
        start_block: proposal.start,
        end_block: proposal.end,
        representative_tally: VoteTally {
            yes: representative_tally.yes as u64,
            no: representative_tally.no as u64,
        },
        referendum_tally: VoteTally {
            yes: referendum_tally.yes,
            no: referendum_tally.no,
        },
    }
}

/// 按明确存储键点查并解码，双 Map 的代表计票同时传入提案 ID 和机构索引。 / Click the clear storage key to check and decode, and the representative votes of the double Map are passed into the proposal ID and the institutional index at the same time.
async fn fetch_value<V: DecodeAll>(
    pallet: &str,
    item: &str,
    keys: Vec<dynamic::Value>,
    at: [u8; 32],
) -> Result<Option<V>, String> {
    let ws_url = chain_url::chain_ws_url()?;
    let client = chain_url::online_client(ws_url.as_str())
        .await
        .map_err(|e| format!("connect chain ws for {pallet}::{item} failed: {e}"))?;
    let storage = client.storage().at(subxt::utils::H256(at));
    let query = dynamic::storage(pallet, item, keys);
    let Some(value) = storage
        .fetch(&query)
        .await
        .map_err(|e| format!("fetch {pallet}::{item} failed: {e}"))?
    else {
        return Ok(None);
    };
    let mut raw = value.encoded();
    V::decode_all(&mut raw)
        .map(Some)
        .map_err(|e| format!("decode {pallet}::{item} failed: {e}"))
}

/// 读取法律提案完整投影（两类元数据必存，tally 缺省 0/0）。 / Read the complete projection of the legal proposal (two types of metadata must be saved, tally defaults to 0/0).
pub async fn fetch_proposal_state(proposal_id: u128) -> Result<Option<LegProposalState>, String> {
    fetch_proposal_state_at(
        proposal_id,
        onchina::chain_runtime::finalized_block_hash().await?,
    )
    .await
}
/// 在调用方固定的最终块读取完整提案，所有元数据和计票共用该块。 / Read the complete proposal in the final block fixed by the caller, and all metadata and counting share the block.
pub async fn fetch_proposal_state_at(
    proposal_id: u128,
    at: [u8; 32],
) -> Result<Option<LegProposalState>, String> {
    let proposal_key = || vec![dynamic::Value::u128(proposal_id as u128)];
    let Some(proposal) =
        fetch_value::<OnChainProposal>("VotingEngine", "Proposals", proposal_key(), at).await?
    else {
        return Ok(None);
    };
    let Some(representative_meta) = fetch_value::<OnChainRepresentativeMeta>(
        "LegislationVote",
        "RepresentativeMetas",
        proposal_key(),
        at,
    )
    .await?
    else {
        return Ok(None);
    };
    // 本接口只投影法律提案；纯代表表决没有 LegislationMetas，直接跳过。 / This interface only projects legal proposals; there is no LegislationMetas for pure representative voting, skip directly.
    let Some(legislation_meta) = fetch_value::<OnChainLegislationMeta>(
        "LegislationVote",
        "LegislationMetas",
        proposal_key(),
        at,
    )
    .await?
    else {
        return Ok(None);
    };
    let representative_tally = fetch_value::<OnChainVoteCount32>(
        "LegislationVote",
        "RepresentativeTallies",
        vec![
            dynamic::Value::u128(proposal_id as u128),
            dynamic::Value::u128(representative_meta.current_body as u128),
        ],
        at,
    )
    .await?
    .unwrap_or_default();
    let referendum_tally = fetch_value::<OnChainVoteCount64>(
        "LegislationVote",
        "LegReferendumTally",
        proposal_key(),
        at,
    )
    .await?
    .unwrap_or_default();
    Ok(Some(build_leg_proposal_state(
        proposal_id,
        &proposal,
        &representative_meta,
        &legislation_meta,
        &representative_tally,
        &referendum_tally,
    )))
}

/// 代表路线以机构CID和岗位码表达，供冻结席位读取复用同一解码器。 / The representative route is expressed in the institutional CID and job code, so that the frozen seat can be read and reused by the same decoder.
pub(crate) async fn representative_subjects_at(
    proposal_id: u128,
    at: [u8; 32],
) -> Result<Vec<RepresentativeBody>, String> {
    Ok(fetch_value::<OnChainRepresentativeMeta>(
        "LegislationVote",
        "RepresentativeMetas",
        vec![dynamic::Value::u128(proposal_id)],
        at,
    )
    .await?
    .ok_or("代表表决路线缺失")?
    .route
    .bodies())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/proposals_chain_read_proposal.rs"]
mod tests;
