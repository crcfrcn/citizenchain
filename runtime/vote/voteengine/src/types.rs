//! 定义提案、状态阶段、计数、执行重试、清理步骤和投票计划。 / Define the proposal, status stage, count, execution retry, cleaning steps and voting plan.

extern crate alloc;

use alloc::vec::Vec;
use codec::{Decode, Encode, MaxEncodedLen};
pub use entitybase::{AuthorizationSubject, BusinessActionId, RoleSubject};
use frame_support::{
    pallet_prelude::{BoundedVec, ConstU32, DecodeWithMemTracking},
    traits::Get,
};
use scale_info::TypeInfo;

/// 冻结提案时的人数、身份记录边界和资格日期。
#[derive(Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen)]
pub struct PopulationData {
    pub scope: identity::PopulationScope,
    pub eligible_total: u64,
    pub eligibility_revision: u64,
    pub eligibility_date: u32,
}

pub const PROPOSAL_KIND_INTERNAL: u8 = 0;
pub const PROPOSAL_KIND_JOINT: u8 = 1;
/// 立法投票 pallet 的提案类型(立法与宪法协议)。立法机构专属:单院/两院内部表决 + 特别案强制公投。 / The type of proposal of legislative voting pallet (legislation and constitutional agreement). Exclusive to the legislature: internal voting of one house/two houses + compulsory referendum on special cases.
pub const PROPOSAL_KIND_LEGISLATION: u8 = 2;
/// 公民投票模块的提案类型，职位规则由业务模块提供并写入快照。 / The citizen voting module proposal type. The business module provides position rules for the snapshot.
pub const PROPOSAL_KIND_ELECTION: u8 = 3;
// 机构码治理分类(全链唯一真源 = genesis::cid::code,见铁律) / Classification of institutional code governance (the only true source of the whole chain = genesis::cid::code, see Iron Law)
// 治理统一用 CID 机构码 [u8; 4]。 / Governance unified use CID institution code [u8; 4].
// 这里整体 re-export,使 internalvote / jointvote / 业务 pallet 仍可写 / Here as a whole re-export, so that internalvote / jointvote / business pallet can still be written
// `voteengine::types::{InstitutionCode, NRC, fixed_governance_pass_threshold, ...}`。
pub use genesis::cid::code::{
    code_bytes, fixed_governance_pass_threshold, institution_code_from_cid_number,
    is_fixed_governance_code, is_institution_code, is_personal_code, is_public_legal_code,
    is_registered_multisig_code, is_valid_governance_code, InstitutionCode, FRG, NJD, NRC, PMUL,
    PRB, PRC,
};

/// 机构 CID 号链上固定上限。所有机构类主体以 CID 作为唯一身份真源。 / Fixed upper limit on the CID chain of the institution. All institutional subjects take CID as the only identity source.
pub type CidNumber = BoundedVec<u8, ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>>;

/// 机构岗位码。上限与 entity 岗位 storage 契约一致。 / Institutional position code. The upper limit is consistent with the entity position storage contract.
pub type RoleCode =
    BoundedVec<u8, ConstU32<{ entitybase::INSTITUTION_ROLE_CODE_MAX_BYTES }>>;

/// 机构岗位的一张投票票据。 / A ballot for the position of the institution.
///
/// 票权由机构 CID、岗位码和人员 CID 确定。同一人员换绑钱包不产生新票。 / Voting rights are determined by the institutional CID, job code and personnel CID. If the same person changes the wallet, no new ticket will be generated.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct InstitutionVoteTicket {
    pub role_subject: RoleSubject<CidNumber, RoleCode>,
    pub person_cid: CidNumber,
}

/// 公民公投的一张完整票据。 / A complete bill of the citizens' referendum.
///
/// Storage 必须按 `(proposal_id, cid_number)` 去重；票据值保存投票时 / Storage must be de-weighted according to `(proposal_id, cid_number)`; when the ticket value is saved for voting
/// 的完整 CID + 签名账户主体，防止同一永久 CID 更换绑定账户后重复投票。 / The complete CID + signature account subject prevents repeated voting after the same permanent CID replaces the binding account.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct CitizenReferendumTicket<AccountId> {
    pub voter_subject: identity::CitizenSubject<AccountId>,
    pub approve: bool,
}

/// 投票引擎按提案保存的人口快照。 / A snapshot of the population saved by the voting engine according to the proposal.
///
/// 人口数据全部来自 identity；投票引擎只增加创建区块并冻结为提案历史， / The population data all comes from identity; the voting engine only adds the creation block and freezes the proposal history.
/// 不自行统计或解释人口。 / Do not count or interpret the population by yourself.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct ProposalPopulationSnapshot<BlockNumber> {
    pub population_data: PopulationData,
    pub created_at: BlockNumber,
}

/// 全链投票计划使用的固定模块标签上限。 / The upper limit of the fixed module label used in the whole chain voting plan.
///
/// `JointVoteEngine` 是跨 pallet trait，不能携带 runtime 关联类型；因此接口使用与 / `JointVoteEngine` is a cross-pallet trait and cannot carry runtime associated types; therefore, the interface uses and
/// `entitybase` 协议常量完全一致的固定上限。runtime 的 `MaxModuleTagLen` 必须 / The fixed upper limit of the `entitybase` protocol constant is completely consistent. Runtime's `MaxModuleTagLen` must
/// 保持同值，业务 owner 索引仍使用该关联类型。 / Keep the same value, and the business owner index still uses this association type.
pub type VotePlanOf<AccountId> =
    VotePlan<AccountId, ConstU32<{ entitybase::BUSINESS_MODULE_TAG_MAX_BYTES }>>;

/// 单个投票计划最多绑定的授权主体数量。 / The maximum number of authorized subjects bound by a single voting plan.
pub const MAX_VOTE_PLAN_SUBJECTS: u32 = MAX_PROPOSAL_SUBJECT_CIDS;

/// 投票引擎类型。业务模块必须静态选择，调用方不得传入或覆盖。 / Voting engine type. The business module must be statically selected, and the caller must not pass in or overwrite.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum VotingEngineKind {
    /// 机构岗位内部投票。 / Internal voting by institutional roles.
    Internal,
    /// 多个机构岗位主体参与的联合投票。 / Joint voting with the participation of the main body of multiple institutions.
    Joint,
    /// 普选或机构岗位互选。 / Universal susute or mutual election of institutional positions.
    Citizen,
    /// 代表机构、签署、公投及护宪终审组成的立法投票。 / Legislative voting composed of representative bodies, signatures, referendums and constitutional protection final judgment.
    Legislate,
}

/// 投票计划字段或主体组合不合法。 / The voting plan field or the main combination is illegal.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum VotePlanValidationError {
    /// 业务 owner 与业务动作的 module tag 不一致。 / The business owner is inconsistent with the module tag of the business action.
    ProposalOwnerMismatch,
    /// 没有任何投票主体。 / There is no voting subject.
    VoterSubjectsEmpty,
    /// 投票主体超过协议上限。 / The voting subject exceeds the upper limit of the agreement.
    TooManyVoterSubjects,
    /// 同一完整授权主体重复出现。 / The same complete authorized subject appears repeatedly.
    DuplicateVoterSubject,
    /// 发起或投票主体不属于机构岗位。 / A proposer or voter is outside institutional roles.
    AuthorizationSubjectMismatch,
}

/// 业务模块在创建提案时绑定的完整投票计划。 / The complete voting plan bound by the business module when creating the proposal.
///
/// 本类型只冻结跨模块和跨端 SCALE 字段序；本步骤不写入 storage，也不改变现有投票流程。 / This type only freezes the cross-module and cross-end SCALE field order; this step does not write to storage and does not change the existing voting process.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
#[scale_info(skip_type_params(MaxModuleTagLen))]
pub struct VotePlan<AccountId, MaxModuleTagLen>
where
    MaxModuleTagLen: Get<u32>,
{
    /// 业务模块与具体动作的稳定标识。 / Stable identification of business modules and specific actions.
    pub business_action_id: BusinessActionId<BoundedVec<u8, MaxModuleTagLen>>,
    /// 现有 ProposalOwner 业务模块标签，必须与 business_action_id.module_tag 相等。 / The existing ProposalOwner business module label must be equal to business_action_id.module_tag.
    pub proposal_owner: BoundedVec<u8, MaxModuleTagLen>,
    /// 发起提案的机构岗位主体。 / The institutional role that opens the proposal.
    pub proposer_subject: AuthorizationSubject<CidNumber, RoleCode, AccountId>,
    /// 有资格投票的机构岗位主体。 / The institutional roles eligible to vote.
    /// 普选的选民来自提案人口快照，因此 `Election` 普选计划允许为空；互选仍由 / The voters of the general election come from the proposed population snapshot, so the `Election` universal sufrage plan is allowed to be empty; mutual election is still
    /// citizenvote 强制要求至少一个机构岗位主体。 / CitizenVote requires at least one institutional position.
    pub voter_subjects: BoundedVec<
        AuthorizationSubject<CidNumber, RoleCode, AccountId>,
        ConstU32<MAX_VOTE_PLAN_SUBJECTS>,
    >,
    /// 业务模块静态选择的投票引擎。 / The voting engine of static selection of business modules.
    pub voting_engine: VotingEngineKind,
    /// 业务对象的 32 字节摘要，防止提案与执行对象错绑。 / The 32-byte summary of the business object prevents the proposal from mistying with the execution object.
    pub business_object_hash: [u8; 32],
}

impl<AccountId, MaxModuleTagLen> VotePlan<AccountId, MaxModuleTagLen>
where
    AccountId: PartialEq,
    MaxModuleTagLen: Get<u32>,
{
    /// 构造并校验投票计划，禁止空主体、重复主体和机构/个人多签混用。 / Construct and verify the voting plan, and prohibit empty subjects, duplicate subjects and institutions/individuals from signing and mixing them.
    pub fn try_new(
        business_action_id: BusinessActionId<BoundedVec<u8, MaxModuleTagLen>>,
        proposal_owner: BoundedVec<u8, MaxModuleTagLen>,
        proposer_subject: AuthorizationSubject<CidNumber, RoleCode, AccountId>,
        voter_subjects: Vec<AuthorizationSubject<CidNumber, RoleCode, AccountId>>,
        voting_engine: VotingEngineKind,
        business_object_hash: [u8; 32],
    ) -> Result<Self, VotePlanValidationError> {
        if business_action_id.module_tag != proposal_owner {
            return Err(VotePlanValidationError::ProposalOwnerMismatch);
        }
        if voter_subjects.is_empty() && voting_engine != VotingEngineKind::Citizen {
            return Err(VotePlanValidationError::VoterSubjectsEmpty);
        }
        for (index, subject) in voter_subjects.iter().enumerate() {
            if voter_subjects[..index].contains(subject) {
                return Err(VotePlanValidationError::DuplicateVoterSubject);
            }
        }
        if !matches!(&proposer_subject, AuthorizationSubject::Institution(_))
            || voter_subjects.iter().any(|subject| !matches!(subject, AuthorizationSubject::Institution(_)))
        {
            return Err(VotePlanValidationError::AuthorizationSubjectMismatch);
        }
        let voter_subjects = voter_subjects
            .try_into()
            .map_err(|_| VotePlanValidationError::TooManyVoterSubjects)?;
        Ok(Self {
            business_action_id,
            proposal_owner,
            proposer_subject,
            voter_subjects,
            voting_engine,
            business_object_hash,
        })
    }
}



/// 单个提案最多关联的机构 CID 数。联合投票需要覆盖 NRC + PRC + PRB 全体机构。 / The maximum number of institutional CIDs associated with a single proposal. Joint voting needs to cover all institutions of NRC + PRC + PRB.
pub const MAX_PROPOSAL_SUBJECT_CIDS: u32 = 256;

/// 提案关联机构 CID 集合。个人多签没有 CID,该集合必须为空。 / CID collection of the proposed affiliated institutions. There is no CID for individual multiple signatures, and the collection must be empty.
pub type ProposalSubjectCidNumbers = BoundedVec<CidNumber, ConstU32<MAX_PROPOSAL_SUBJECT_CIDS>>;

/// 内部投票 pallet 的 stage(单阶段提案)。 / Stage (single-stage proposal) of internal voting pallet.
pub const STAGE_INTERNAL: u8 = 0;
/// 联合投票 pallet 的内部投票阶段(jointinternal):国家储委会/省储委会/省储行管理员加权投票。 / Joint internal voting stage of the joint voting pallet: Weighted voting by the administrator of the National Reserve Board/Provincial Reserve Bank.
pub const STAGE_JOINT: u8 = 1;
/// 联合提案转入公民投票的阶段。 / Citizen voting stage of a joint proposal.
/// 由 citizenvote 按公民 CID 去重，并以冻结资格人数的严格过半判定通过。 / CitizenVote deduplicates by citizen CID and requires a strict majority of the frozen eligible population.
pub const STAGE_REFERENDUM: u8 = 2;

/// 立法机关代表表决阶段：单机构一段，顺序机构按 `current_body` 逐段推进。 / The voting stage of the representatives of the legislative organs: a single section, and the sequential institutions are promoted paragraph by section according to `current_body`.
pub const STAGE_LEG_REPRESENTATIVE: u8 = 10;
/// 立法投票强制公投阶段(legislatevote,特别案/核心修宪):内部全过后强制进入。 / Legislative voting compulsory referendum stage (legislatevote, special case/core constitutional amendment): forced entry after all internal entry.
/// 与联合投票 `STAGE_REFERENDUM` 区分,阈值为宪法 ≥70% 参与 + ≥70% 赞成。 / Distinguished from the joint vote `STAGE_REFERENDUM`, the threshold is ≥70% participation in the Constitution + ≥70% in favor.
pub const STAGE_LEG_REFERENDUM: u8 = 11;
/// 立法投票行政签署阶段(legislatevote,立法与宪法协议,宪法第45/46/100/106条): / Legislative voting administrative signing stage (legislatevote, legislative and constitutional agreement, Article 45/46/100/106 of the Constitution):
/// 非特别案内部全过后,由机构法定代表人签署——市长(市)/省长(省)/总统(国)。 / After the non-special case is complete, it shall be signed by the legal representative of the institution - the mayor (city)/governor (provincial)/president (country).
/// 市行政区单院无救济;省行政区/国家否决或超时进入 `STAGE_LEG_OVERRIDE`。特别案不经此阶段。 / There is no relief in the single court of the municipal administrative district; the provincial administrative district/state veto or timeout to enter `STAGE_LEG_OVERRIDE`. Special cases do not get through this stage.
pub const STAGE_LEG_SIGN: u8 = 12;
/// 立法投票三人会签救济阶段(省行政区/国家):立法院院长 + 参议长 + 众议长共同签署。 / Legislative voting three people will sign the relief stage (provincial administrative region/state): the President of the Legislative Yuan + the Speaker of the Council + the Speaker of the House of Representatives jointly sign.
/// 三人全签同意 → 生效;任一否决或会签超时 → 否决。 / All three people agree → take effect; any veto or will sign timeout → veto.
pub const STAGE_LEG_OVERRIDE: u8 = 13;
/// 立法投票护宪大法官终审阶段(立法与宪法协议 修订 2026-06-25,宪法第21条):**仅修宪(tier=宪法)**。 / Legislative voting constitutional protection justice final trial stage (legislation and constitutional agreement revision 2026-06-25, article 21 of the constitution): **only amend the constitution (tier=constitution)**.
/// 修宪在现有流程(重要案 总统签署后 / 特别案 公投后)通过后,最后进入护宪大法官表决: / After the existing process is passed (after the signing of the important case by the president / after the referendum for the special case), the constitutional amendment finally enters the vote of the Supreme Court of the Constitution:
/// 7 名护宪大法官中 4 名及以上赞成 → 生效;未获 4 名及以上赞成或 30 天超时 → 否决。 / 4 or more of the 7 constitutional protection judges agree → take effect; do not get 4 or more approve or exceed 30 days → veto.
pub const STAGE_LEG_CONSTITUTION_GUARD: u8 = 14;
/// 总统席位空缺，等候总统签署，不触发会签或终局。 / Wait for a president without triggering an override or a final outcome.
pub const STAGE_LEG_WAIT_PRESIDENT: u8 = 15;

// 公民投票。 / Citizen voting.
pub const STAGE_ELECTION_POPULAR: u8 = 20;
pub const STAGE_ELECTION_MUTUAL: u8 = 21;

pub const STATUS_VOTING: u8 = 0;
pub const STATUS_PASSED: u8 = 1;
pub const STATUS_REJECTED: u8 = 2;
/// 提案已执行完成（终态）。消费模块在业务逻辑成功后推进到该状态。 / The proposal has been implemented (final state). The consumption module is pushed to this state after the business logic is successful.
pub const STATUS_EXECUTED: u8 = 3;
/// 投票通过但业务执行失败（终态）。只由投票引擎在重试耗尽、超时或业务永久失败时写入。 / The vote was passed but the business execution failed (final state). It is only written by the voting engine when the retry is exhausted, timeout or the business fails permanently.
pub const STATUS_EXECUTION_FAILED: u8 = 4;

/// 单个提案最多串联的代表机构数量；当前宪法路线最多两个，预留扩展空间。 / The largest number of representative institutions in tandem for a single proposal; the current constitutional route is at most two, leaving room for expansion.
pub const MAX_REPRESENTATIVE_BODIES: u32 = 4;

/// 业务模块统一执行结果。 / The unified execution results of the business module.
///
/// 业务模块只表达“业务动作执行结果”，不再直接改写提案状态。 / The business module only expresses the "execution results of business actions" and no longer directly rewrites the proposal status.
/// 投票引擎根据该结果统一维护 PASSED / EXECUTED / EXECUTION_FAILED 状态。 / The voting engine maintains the PASSED / EXECUTED / EXECUTION_FAILED status according to the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum ProposalExecutionOutcome {
    /// 不是本模块提案。 / It is not the proposal of this module.
    Ignored,
    /// 业务执行成功。 / The business execution is successful.
    Executed,
    /// 暂时失败，保留 PASSED 并允许管理员手动重试。 / Temporarily failed, keep PASSED and allow the administrator to try again manually.
    RetryableFailed,
    /// 确定不可执行，进入 EXECUTION_FAILED 终态。 / Determine that it cannot be executed and enter the EXECUTION_FAILED terminal state.
    FatalFailed,
}

/// 业务模块对 `PASSED` 重试提案是否允许管理员提前取消的决策。 / The business module retests the decision of whether the proposal allows the administrator to cancel it in advance on `PASSED`.
///
/// `MODULE_TAG` 只用于路由识别，不能作为权限凭据；因此取消必须由真正 / `MODULE_TAG` is only used for routing identification and cannot be used as permission credentials; therefore, the cancellation must be really
/// 认领该提案的 callback 显式返回 `Allow`，默认实现一律 `Ignored`。 / The callback of claiming the proposal explicitly returns `Allow`, and the default implements `Ignored`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum ProposalCancelDecision {
    /// 不是本模块提案。 / It is not the proposal of this module.
    Ignored,
    /// 本模块确认该提案已不可执行，允许进入 EXECUTION_FAILED 终态。 / This module confirms that the proposal is no longer executable and allows you to enter the EXECUTION_FAILED final state.
    Allow,
}

/// 内部提案互斥类型。 / Internal proposal mutual exclusion type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum InternalProposalMutexKind {
    /// 普通内部治理事项，允许同账户多个普通事项并行。 / Ordinary internal governance matters allow multiple general matters to be carried out in parallel with the account.
    Regular,
    /// 管理员集合变更，同账户下必须独占。 / The administrator's collection is changed, and it must be exclusive under the same account.
    AdminSetMutationExclusive,
}

/// 提案主体键。机构类主体用 CID,个人多签用账户。 / The main key of the proposal. The main body of the institution uses CID, and the individual uses multiple accounts.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum ProposalSubject<AccountId> {
    /// 机构类主体:公权、私权、非法人组织等全部以 CID 为唯一身份真源。 / Institutional subjects: public rights, private rights, unincorporated organizations, etc. all take CID as the only identity source.
    InstitutionCid(CidNumber),
    /// 个人多签主体:个人多签没有 CID,继续以个人多签账户作为主体。 / Personal multi-signing subject: Individual multi-signing does not have CID, and continues to take the personal multi-signing account as the main body.
    PersonalAccount(AccountId),
}

/// 同一提案主体下的互斥状态。 / Mutual exclusion under the subject of the same proposal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct InternalProposalMutexState {
    /// 当前占用管理员集合变更独占锁的提案。 / Currently occupy the proposal of the administrator's collection to change the exclusive lock.
    pub admin_set_mutation_proposal: Option<u128>,
    /// 当前普通活跃提案数量。 / The number of ordinary active proposals at present.
    pub regular_active_count: u32,
}

impl InternalProposalMutexState {
    pub(crate) fn is_empty(&self) -> bool {
        self.admin_set_mutation_proposal.is_none() && self.regular_active_count == 0
    }
}

/// proposal_id 到互斥锁的反向绑定，用于终态/阶段切换时释放锁。 / The reverse binding of proposal_id to the mutually exclusive lock is used to release the lock when switching to the end state/stage.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct InternalProposalMutexBinding<AccountId> {
    pub subject: ProposalSubject<AccountId>,
    pub kind: InternalProposalMutexKind,
}

/// 自动执行失败后的统一重试状态。 / Unified retry status after automatic execution failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct ExecutionRetryState<BlockNumber> {
    /// 已失败的手动执行次数。自动执行失败不计入该次数。 / The number of failed manual executions. Automatic execution failure is not included in the number of times.
    pub manual_attempts: u8,
    /// 第一次自动执行失败所在区块。 / The block where the first automatic execution failed.
    pub first_auto_failed_at: BlockNumber,
    /// 超过该区块仍未执行成功，则自动转 EXECUTION_FAILED。 / If the block is not executed successfully, it will automatically turn to EXECUTION_FAILED.
    pub retry_deadline: BlockNumber,
    /// 最近一次手动执行尝试所在区块。 / The block where the last manual execution attempt is located.
    pub last_attempt_at: Option<BlockNumber>,
}

/// 已通过提案等待异步业务回调的状态。 / The state of waiting for the asynchronous business callback has passed the proposal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct PendingExecutionState<BlockNumber> {
    /// 回调返回 DispatchError 的自动失败次数。 / The number of automatic failures of the callback returns to DispatchError.
    pub attempts: u8,
    /// 下一次允许执行的区块。 / The next block allowed to be executed.
    pub next_attempt_at: BlockNumber,
}

/// 事项模块接入联合投票时，统一由投票引擎创建提案。 / When the matter module is connected to the joint voting, the voting engine creates the proposal uniformly.
/// 人口快照、联合签名、投票资格和计票数据只允许在 vote/jointvote 内处理。 / Population snapshots, joint signatures, voting qualifications and vote counting data are only allowed to be processed in vote/jointvote.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct Proposal<BlockNumber, AccountId> {
    /// 提案类型：内部投票/联合投票 / Proposal type: internal voting/joint voting
    pub kind: u8,
    /// 当前所处投票阶段：内部/联合/公民 / Current voting stage: internal/joint/citizen
    pub stage: u8,
    /// 当前提案状态：投票中/通过/否决 / Current proposal status: voting/pass/veto
    pub status: u8,
    /// 仅内部投票使用:机构码。该字段只用于分类、路由和规则判断,不是主体身份真源。 / Only internal voting use: institution code. This field is only used for classification, routing and rule judgment, not the true source of the main identity.
    pub internal_code: Option<InstitutionCode>,
    /// 发起机构唯一 CID。个人多签、公民个人或系统提案为空。 / The only CID of the initiating institution. Individual multi-signature, citizen individual or system proposal is empty.
    pub actor_cid_number: Option<CidNumber>,
    /// 只有具体资产账户或个人多签确实参与执行时才存在；不得用作机构身份。 / It only exists when a specific asset account or an individual's multi-sign is indeed involved in the implementation; it shall not be used as an institution.
    pub execution_account_id: Option<AccountId>,
    /// 提案影响的机构 CID 集合，不得替代发起机构 `actor_cid_number`。 / The CID collection of the institution influenced by the proposal shall not replace the initiating institution `actor_cid_number`.
    pub subject_cid_numbers: ProposalSubjectCidNumbers,
    /// 本阶段起始区块 / The starting block of this stage
    pub start: BlockNumber,
    /// 本阶段截止区块（超过则超时） / The cut-off block at this stage (timeout if exceeded)
    pub end: BlockNumber,
}

impl<BlockNumber, AccountId: Clone> Proposal<BlockNumber, AccountId> {
    /// 返回用于活跃上限和互斥锁的提案主体键。 / Return the main key of the proposal used for active upper limit and mutual exclusion lock.
    pub fn subject_keys(&self) -> sp_std::vec::Vec<ProposalSubject<AccountId>> {
        if let Some(cid_number) = self.actor_cid_number.clone() {
            return sp_std::vec![ProposalSubject::InstitutionCid(cid_number)];
        }
        if self.internal_code == Some(PMUL) {
            if let Some(account) = self.execution_account_id.clone() {
                return sp_std::vec![ProposalSubject::PersonalAccount(account)];
            }
        }
        sp_std::vec::Vec::new()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct VoteCountU32 {
    /// 赞成票 / Affirmative vote
    pub yes: u32,
    /// 反对票 / Vote against
    pub no: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct VoteCountU64 {
    /// 赞成票 / Affirmative vote
    pub yes: u64,
    /// 反对票 / Vote against
    pub no: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum PendingCleanupStage {
    AdminSnapshots,
    /// 清理按完整岗位主体冻结的投票人快照。 / Clean up the snapshots of voters frozen by the main body of the complete position.
    VoterSnapshots,
    /// 清理按机构冻结的岗位票据总数。 / Clean up the total number of post bills frozen by institution.
    InstitutionTicketCounts,
    /// 仅派发到提案所属 Track，禁止跨模式空扫所有 sub-pallet。 / Only distributed to the track to which the proposal belongs, and it is forbidden to scan all sub-pallets across modes.
    TrackData,
    /// 清理大对象存储（ProposalObject + ProposalObjectMeta）。 / Clean up large object storage (ProposalObject + ProposalObjectMeta).
    ProposalObject,
    /// 清理业务数据（ProposalData + ProposalMeta）和核心数据（Proposals + Tallies）。 / Clean up business data (ProposalData + ProposalMeta) and core data (Proposals + Tallies).
    /// 这是清理流程的最后一步，单次完成。 / This is the last step of the cleaning process, which is completed in one time.
    FinalCleanup,
    /// 清理联合提案转入公民投票阶段的票据。 / Clear citizen ballots for a proposal advanced from joint voting.
    #[codec(index = 7)]
    CitizenReferendum,
}

/// 延迟清理 FIFO 中的单个任务。 / Delay cleaning up a single task in FIFO.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct ScheduledCleanup<BlockNumber> {
    pub cleanup_at: BlockNumber,
    pub proposal_id: u128,
}

/// 机构提案公告状态。公投移交在后续阶段保持有效。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen)]
pub enum ProposalPublication<BlockNumber> {
    #[codec(index = 0)]
    Institution {
        /// 最后一轮机构表决的预定截止高度，独立于后续签署窗口。
        last_vote_end: BlockNumber,
        /// 仅在提案进入终态后写入；存量迁移沿用原截止高度。
        announcement_end: Option<BlockNumber>,
    },
    #[codec(index = 1)]
    CitizenReferendum,
}

/// 机构轨道与查询共用的阶段判断。护宪阶段可能承接过公投。
pub fn is_institutional_proposal_stage(kind: u8, stage: u8) -> bool {
    matches!(
        (kind, stage),
        (PROPOSAL_KIND_INTERNAL, STAGE_INTERNAL)
            | (PROPOSAL_KIND_JOINT, STAGE_JOINT)
            | (
                PROPOSAL_KIND_LEGISLATION,
                STAGE_LEG_REPRESENTATIVE | STAGE_LEG_SIGN | STAGE_LEG_OVERRIDE
                    | STAGE_LEG_WAIT_PRESIDENT
            )
    )
}

/// 只有未移交公投的机构终态提案使用机构公告截止高度。
pub fn has_institutional_announcement<BlockNumber>(
    kind: u8,
    stage: u8,
    status: u8,
    has_institution: bool,
    publication: Option<ProposalPublication<BlockNumber>>,
) -> bool {
    has_institution
        && is_institutional_proposal_stage(kind, stage)
        && matches!(status, STATUS_REJECTED | STATUS_EXECUTED | STATUS_EXECUTION_FAILED)
        && !matches!(publication, Some(ProposalPublication::CitizenReferendum))
}

pub fn institutional_announcement_end(
    kind: u8,
    stage: u8,
    status: u8,
    has_institution: bool,
    effective_deadline: Option<u32>,
    publication: Option<ProposalPublication<u32>>,
) -> Option<u32> {
    if !has_institutional_announcement(kind, stage, status, has_institution, publication) {
        return None;
    }
    effective_deadline.or(match publication {
        Some(ProposalPublication::Institution { announcement_end, .. }) => announcement_end,
        _ => None,
    })
}

/// 提案辅助元数据（由投票引擎统一存储，替代各业务模块的 ProposalCreatedAt / ProposalPassedAt）。 / Proposal auxiliary metadata (stored by the voting engine, replacing the ProposalCreatedAt / ProposalPassedAt of each business module).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct ProposalMetadata<BlockNumber> {
    /// 提案创建时的区块号 / The block number when the proposal was created
    pub created_at: BlockNumber,
    /// 提案通过时的区块号（未通过时为 None） / The block number when the proposal is approved (None when it is not approved)
    pub passed_at: Option<BlockNumber>,
}

/// 提案对象层元数据：记录统一对象存储的类型、长度与哈希。 / Proposal object layer metadata: record the type, length and hash of unified object storage.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct ProposalObjectMetadata<Hash> {
    /// 对象类型，由业务模块自行定义并在解码时识别。 / The object type is self-defined by the business module and identified during decoding.
    pub kind: u8,
    /// 对象字节长度，便于链上/链下快速判断对象规模。 / The byte length of the object is convenient for quickly judging the size of the object on/off-chain.
    pub object_len: u32,
    /// 对象内容哈希，用于执行和审计时做一致性校验。 / The object content hash is used for consistency check during execution and audit.
    pub object_hash: Hash,
}

/// 提案展示号(双层 ID 设计)。 / Proposal display number (double-layer ID design).
///
/// 主键 `proposal_id: u128` 是纯单调全局递增,溢出时拒绝分配。 / The primary key `proposal_id: u128` is a pure monotonic global increment, which rejects allocation when overflowing.
/// 展示号则按"年份 + 年内序号"组合,与主键解耦,通过单独的 / The display number is combined with "year + serial number within the year", decoupled from the primary key, and through a separate
/// `ProposalDisplayId` storage map 反查。 / `ProposalDisplayId` storage map reverse check.
///
/// 客户端渲染走 `2026-#000123` 类格式;链上和后端在创建提案时同步写入。 / The client renders the `2026-#000123` format; the on-chain and back-end write synchronously when creating the proposal.
/// 改展示格式(比如 `2026Q1-001234` 季度制)只动渲染层,主键和存储不动。 / Change the display format (such as `2026Q1-001234` quarterly system) only move the rendering layer, and the primary key and storage do not move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct ProposalDisplayMeta {
    /// 创建年份(UTC 公历)。 / Year of creation (UTC Gregorian calendar).
    pub year: u32,
    /// 年内序号(每年从 0 重置)。u64 溢出时拒绝分配。 / In-year serial number (reset from 0 every year). U64 Refuse to distribute when overflowing.
    pub seq_in_year: u64,
}
