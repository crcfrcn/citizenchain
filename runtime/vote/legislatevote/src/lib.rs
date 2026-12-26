//! 协调立法代表表决、公投、行政签署、会签及护宪终审。 / Coordinate the voting, referendum, administrative signature, signature and constitutional protection final judgment of legislative representatives.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;

pub mod cleanup;
pub mod legislation;
pub mod representative;
pub mod result;
pub mod rules;
pub mod types;
pub mod weights;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

pub use pallet::*;
pub use types::{
    LegislationProcedureConfig, LegislateVoteEngine, RepresentativeBodies, RepresentativeRoute,
    RepresentativeVoteRule, VoteProcedure, MAX_REPRESENTATIVE_BODIES,
};

use frame_support::{
    ensure,
    pallet_prelude::DispatchResult,
    storage::{with_transaction, TransactionOutcome},
};
use sp_runtime::traits::{One, Saturating};
use sp_runtime::DispatchError;

use genesis::core_const::VOTING_DURATION_BLOCKS;

use voteengine::{
    pallet::{Proposals, ProposalsByExpiry},
    types::{InstitutionCode, ProposalSubjectCidNumbers, VotePlanOf},
    AuthorizationSubject, InternalProposalMutexKind, PopulationScope, Proposal,
    PROPOSAL_KIND_LEGISLATION, STAGE_LEG_CONSTITUTION_GUARD, STAGE_LEG_OVERRIDE,
    STAGE_LEG_REFERENDUM, STAGE_LEG_REPRESENTATIVE, STAGE_LEG_SIGN, STATUS_PASSED, STATUS_REJECTED,
    STATUS_VOTING,
};

use crate::rules::{representative_decided, representative_final_passed};

/// 法律全文大对象类型标记(写入 voteengine `ProposalObject`),与 legislation 对齐。 / The full text of the law is marked with the large object type (written in voteengine `ProposalObject`) and aligned with legislation.
pub const PROPOSAL_OBJECT_KIND_LAW_TEXT: u8 = 2;

/// 护宪大法官法定人数(宪法第20条):7 人。 / The quorum of constitutional protection judges (Article 20 of the Constitution): 7.
pub const CONSTITUTION_GUARD_MEMBERS: u32 = 7;

/// 修宪终审通过阈值(宪法第21条):7 人多数通过,即 4 名及以上护宪大法官赞成。 / The threshold for the final approval of the constitutional amendment (Article 21 of the Constitution): 7 people passed the majority, that is, 4 or more constitutional justices approved.
/// 口径单源在 `genesis::constitution::CONSTITUTION_GUARD_APPROVAL_THRESHOLD`(与节点守卫共用)。 / The caliber single source is in `genesis::constitution::CONSTITUTION_GUARD_APPROVAL_THRESHOLD` (shared with the node guard).
pub const CONSTITUTION_GUARD_APPROVAL_THRESHOLD: usize =
    genesis::constitution::CONSTITUTION_GUARD_APPROVAL_THRESHOLD as usize;

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;
    use frame_support::pallet_prelude::*;
    use frame_system::pallet_prelude::*;

    /// 重新创世直接使用代表表决与法律专属元数据分离的最终布局。 / Re-creation directly uses the final layout that separates the representative voting from the legal exclusive metadata.
    pub const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    /// 代表机构表决元数据。所有法律、任免、预算等立法机关表决共用这一份状态。 / The voting metadata of the representative body. All legislative bodies such as law, appointment and dismissal, budget, etc. share this status.
    #[derive(
        Encode, Decode, DecodeWithMemTracking, Clone, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
    )]
    pub struct RepresentativeMeta {
        /// 单机构或多机构顺序表决路线。 / Single-institution or multi-institution sequential voting route.
        pub route: RepresentativeRoute,
        /// 当前正在表决的机构索引。 / The index of institutions currently being voted on.
        pub current_body: u32,
        /// 常规、重要或特别三种数学门槛。 / Conventional, important or special three mathematical thresholds.
        pub rule: RepresentativeVoteRule,
        /// 代表表决完成后直接终局，或继续法律专属程序。 / After the completion of the representative vote, it will end directly, or continue the exclusive legal procedures.
        pub procedure: VoteProcedure,
    }

    /// 法律专属元数据。任免和预算提案不得创建本记录。 / Legal exclusive metadata. This record shall not be created for appointment, dismissal and budget proposals.
    #[derive(
        Encode, Decode, DecodeWithMemTracking, Clone, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
    )]
    pub struct LegislationMeta {
        /// 行政签署机构的 LR 岗位主体；任职在建案时冻结。 / The main body of the LR position of the administrative signing agency; the position is frozen when the case is established.
        pub executive: Option<crate::types::RepresentativeBody>,
        /// 省级、国家级三人会签的三个 LR 岗位主体；市级和特别案为空。 / The main body of the three LR positions signed by the provincial and national levels; the municipal and special cases are empty.
        pub override_signers: BoundedVec<crate::types::RepresentativeBody, ConstU32<3>>,
        /// 是否修宪(tier=宪法):为真时,现有流程通过后最后进护宪大法官终审(宪法第21条)。 / Whether to amend the constitution (tier = the constitution): when it is true, after the existing process is passed, it will finally enter the final judgment of the constitutional justice (Article 21 of the Constitution).
        pub needs_guard: bool,
        /// 修宪终审的护宪大法官岗位主体；非修宪为空。 / The main body of the post of the constitutional protection judge of the final trial of the constitutional amendment; non-constitutional amendment is empty.
        pub guard: Option<crate::types::RepresentativeBody>,
    }

    #[pallet::config]
    pub trait Config: frame_system::Config + voteengine::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;
        /// 只提供岗位任职事实；业务权限由调用本引擎的业务模块校验。 / Only the fact of the position is provided; the business authority is verified by the business module that calls this engine.
        type InstitutionRoleProvider: voteengine::InstitutionRoleProvider<Self::AccountId>;
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 代表机构表决元数据：proposal_id → RepresentativeMeta。 / Representative voting metadata: proposal_id → RepresentativeMeta.
    #[pallet::storage]
    pub type RepresentativeMetas<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, RepresentativeMeta, OptionQuery>;

    /// 法律专属元数据：只有 `VoteProcedure::Legislation` 提案存在。 / Legal exclusive metadata: Only the `VoteProcedure::Legislation` proposal exists.
    #[pallet::storage]
    pub type LegislationMetas<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, LegislationMeta, OptionQuery>;

    /// 国家行政签署窗口开启时的总统人员 CID。 / President's person CID when an administrative signing window opens.
    #[pallet::storage]
    pub type PresidentialSigners<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, voteengine::types::CidNumber, OptionQuery>;

    /// 每个代表机构阶段独立计票：(proposal_id, body_index) → yes/no。 / Independent counting at each stage of the representative agency: (proposal_id, body_index) → yes/no.
    #[pallet::storage]
    pub type RepresentativeTallies<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        u32,
        voteengine::VoteCountU32,
        ValueQuery,
    >;

    /// 代表表决去重：(proposal_id, (body_index, 岗位票据)) → 赞成/反对。 / The representative votes to remove weight: (proposal_id, (body_index, post bill)) → for/objection.
    /// `body_index` 隔离顺序表决阶段，岗位票据保留 CID + 岗位码 + 账户三元权限。 / `body_index` in the voting stage of the quarantine order, the post bill retains CID + post code + account three-dimensional authority.
    #[pallet::storage]
    pub type RepresentativeVotesByTicket<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        (
            u32,
            voteengine::types::InstitutionVoteTicket),
        bool,
        OptionQuery,
    >;

    /// 公投计票(特别案)。 / Vote counting in the referendum (special case).
    #[pallet::storage]
    pub type LegReferendumTally<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, voteengine::VoteCountU64, ValueQuery>;

    /// 立法公投票据：`(proposal_id, 永久公民 CID) → 完整公民主体 + 票值`。 / Legislative referendum: `(proposal_id, permanent citizen CID) → full citizen subject + vote value`.
    ///
    /// 按 CID 而不是账户去重，保证公民更换绑定账户后仍只能投一票。 / By CID instead of account, it is guaranteed that citizens can only vote for one vote after changing the binding account.
    #[pallet::storage]
    pub type LegReferendumVotesByCid<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        voteengine::types::CidNumber,
        voteengine::CitizenReferendumTicket<T::AccountId>,
        OptionQuery,
    >;

    /// 三人会签记录(省行政区/国家 STAGE_LEG_OVERRIDE):proposal_id → [(签署人, 是否赞成)], / Three-person signing record (provincial administrative district/national STAGE_LEG_OVERRIDE):proposal_id → [(signatory, yes or not)],
    /// 去重 + 集齐 3 个不同身份赞成判通过。签署人 ∈ {院长, 参议长, 众议长} 法定代表人。 / Remove weight + gather 3 different identities in favor of judgment. Signatory ∈ {President, Speaker of the Council, Speaker of the House of Representatives} Legal representative.
    #[pallet::storage]
    pub type LegOverrideSigns<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        BoundedVec<(voteengine::types::CidNumber, bool), ConstU32<3>>,
        ValueQuery,
    >;

    /// 护宪大法官终审记录(仅修宪 STAGE_LEG_CONSTITUTION_GUARD):proposal_id → [(护宪大法官, 是否赞成)]。 / The final trial record of the constitutional justice (only the constitutional amendment STAGE_LEG_CONSTITUTION_GUARD):proposal_id → [(Constitutional Protection Judge, yes or not)].
    /// 去重 + 4 名及以上赞成判通过。成员集来自 `InternalAdminProvider::constitution_guard_members`。 / Remove the weight + 4 or more in favor of the judgment. The member set comes from `InternalAdminProvider::constitution_guard_members`.
    #[pallet::storage]
    pub type LegGuardSigns<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        BoundedVec<(voteengine::types::CidNumber, bool), ConstU32<CONSTITUTION_GUARD_MEMBERS>>,
        ValueQuery,
    >;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 立法机关代表表决提案已创建。 / The proposal voted by the representatives of the legislature has been created.
        RepresentativeProposalCreated {
            proposal_id: u128,
            rule: RepresentativeVoteRule,
            bodies: u32,
            procedure: VoteProcedure,
        },
        /// 某议员/委员投出一票。 / A member/member cast a vote.
        RepresentativeVoteCast {
            proposal_id: u128,
            body_index: u32,
            who: T::AccountId,
            voter_role_code: voteengine::types::RoleCode,
            approve: bool,
        },
        /// 当前代表机构通过，推进至下一代表机构。 / The current representative agency has passed and advanced to the next representative body.
        RepresentativeBodyAdvanced { proposal_id: u128, next_body: u32 },
        /// 内部全过,推进至强制公投阶段。 / It has been passed internally and advanced to the stage of compulsory referendum.
        LegislationAdvancedToReferendum {
            proposal_id: u128,
            eligible_total: u64,
        },
        /// 一张公投票已投出。 / A public vote has been cast.
        LegislationReferendumVoteCast {
            proposal_id: u128,
            voter_subject: voteengine::CitizenSubject<T::AccountId>,
            approve: bool,
        },
        /// 内部全过(非特别案),推进至行政签署阶段。 / Internally pass (non-special cases) and advance to the administrative signing stage.
        LegislationAdvancedToSign { proposal_id: u128 },
        /// 行政首长(市长/省长/总统)已签署或否决。 / The chief executive (mayor/governor/president) has signed or vetoed.
        LegislationExecutiveSigned {
            proposal_id: u128,
            who: T::AccountId,
            approve: bool,
        },
        /// 退回立法院三人会签阶段(省行政区/国家)。 / Return to the three-person signing stage of the Legislative Yuan (provincial administrative district/country).
        LegislationAdvancedToOverride { proposal_id: u128 },
        /// 三人会签其一已签署或否决。 / Three people will sign one of them that has been signed or vetoed.
        LegislationOverrideSigned {
            proposal_id: u128,
            who: T::AccountId,
            approve: bool,
        },
        /// 修宪通过现有流程,推进至护宪大法官终审阶段。 / Through the existing process, the constitutional amendment has been advanced to the final stage of constitutional justice.
        LegislationAdvancedToGuard { proposal_id: u128 },
        /// 护宪大法官其一已表决(修宪终审)。 / One of the constitutional justices has been voted (final trial of constitutional amendment).
        LegislationGuardVoted {
            proposal_id: u128,
            who: T::AccountId,
            approve: bool,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 代表机构路线为空、重复、单机构误用顺序路线或超过上限。 / The route of the representative institution is empty, duplicated, single-institution misuses the sequential route or exceeds the upper limit.
        InvalidRepresentativeRoute,
        /// 特别门槛与直接终局程序组合非法。 / The combination of special threshold and direct end-of-game procedures is illegal.
        InvalidRepresentativeRule,
        /// 提案元数据缺失 / The proposal metadata is missing
        ProposalMetaMissing,
        /// 公投分母未设置 / The referendum denominator is not set.
        CitizenEligibleTotalNotSet,
        /// 公民身份无公投资格 / Citizenship without public investment
        CitizenNotEligible,
        /// 已投票人数达到创建时人口快照分母，拒绝分子超过 100%。 / The number of voters has reached the population snapshot denominator at the time of creation, and the rejecter exceeds 100%.
        ReferendumSnapshotExhausted,
        /// 提案不在该阶段(签署/会签 stage 校验) / The proposal is not at this stage (signing/signing stage verification)
        NotInExpectedStage,
        /// 签署人不是该机构法定代表人(行政签署) / The signatory is not the legal representative of the institution (administrative signature)
        NotLegalRepresentative,
        /// 签署人不在三人会签合法身份集合(院长/参议长/众议长) / The signatory does not sign the legal status of the three-person meeting (President/President/President of the House of Representatives)
        NotOverrideSigner,
        /// 该身份已在本提案会签过 / The identity has been signed in this proposal meeting.
        AlreadySigned,
        /// 签署人不是护宪大法官 / The signatory is not a constitutional justice.
        NotConstitutionGuard,
        /// 护宪大法官成员数不是 7 人或成员重复 / The number of members of the Constitutional Protection Judge is not 7 or the members are duplicated.
        InvalidGuardMembersLen,
        /// 机构账户无法解析到唯一 CID。 / The institutional account cannot be parsed to the unique CID.
        InvalidInstitutionCid,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        // call_index(0) 已永久废弃：特别案人口快照随提案创建在投票引擎事务内生成。 / call_index(0) has been permanently abandoned: the population snapshot of the special case is generated in the voting engine transaction with the creation of the proposal.

        /// 管理员按当前代表机构席位投票。 / The administrator votes according to the current representative seat.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::cast_representative_vote().saturating_add(voteengine::Pallet::<T>::frozen_vote_weight()).saturating_add(voteengine::Pallet::<T>::institution_cleanup_schedule_weight()))]
        pub fn cast_representative_vote(
            origin: OriginFor<T>,
            proposal_id: u128,
            voter_role_code: voteengine::types::RoleCode,
            approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_cast_representative_vote(who, proposal_id, voter_role_code, approve)
        }

        /// 公民对特别案公投投票（校验完整公民主体，并按永久 CID 去重计票）。 / Citizens vote on the referendum on special cases (check the complete subject of the citizen and recount the votes according to the permanent CID).
        #[pallet::call_index(2)]
        #[pallet::weight(<T as Config>::WeightInfo::cast_referendum_vote())]
        pub fn cast_referendum_vote(
            origin: OriginFor<T>,
            proposal_id: u128,
            approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_cast_referendum_vote(who, proposal_id, approve)
        }

        /// 行政首长(机构法定代表人:市长/省长/总统)对终审通过的非特别案签署或否决。 / The chief executive (legal representative of the institution: mayor/governor/president) signs or vetoes non-special cases passed in the final judgment.
        /// 批准=生效;否决:市行政区=否决,省行政区/国家=退回三人会签。 / Approval = effective; veto: municipal administrative district = veto, provincial administrative district/country = return three-person signature.
        #[pallet::call_index(3)]
        #[pallet::weight(
            <T as Config>::WeightInfo::executive_sign().saturating_add(T::DbWeight::get().reads(12)).max(
                Weight::from_parts(38_000_000, 67_187)
                    .saturating_add(T::DbWeight::get().reads_writes(7, 5))
            ).saturating_add(voteengine::Pallet::<T>::frozen_vote_weight().saturating_mul(1)).saturating_add(voteengine::Pallet::<T>::institution_cleanup_schedule_weight())
        )]
        pub fn executive_sign(
            origin: OriginFor<T>,
            proposal_id: u128,
            approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_executive_sign(who, proposal_id, approve)
        }

        /// 三人会签(省行政区/国家:立法院院长 + 参议长 + 众议长)签署或否决。 / Three people will sign (provincial administrative district/country: President of the Legislative Yuan + Speaker of the House of Representatives + Speaker of the House of Representatives) to sign or veto.
        /// 三人全批准=生效;任一否决=否决。 / All three people approve = take effect; any veto = veto.
        #[pallet::call_index(4)]
        #[pallet::weight(
            <T as Config>::WeightInfo::override_sign().max(
                Weight::from_parts(45_000_000, 67_187)
                    .saturating_add(T::DbWeight::get().reads_writes(10, 2))
            ).saturating_add(voteengine::Pallet::<T>::frozen_vote_weight().saturating_mul(3))
                .saturating_add(voteengine::Pallet::<T>::institution_cleanup_schedule_weight())
        )]
        pub fn override_sign(
            origin: OriginFor<T>,
            proposal_id: u128,
            approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_override_sign(who, proposal_id, approve)
        }

        /// 护宪大法官对修宪提案终审表决(宪法第21条):一人一票,4名及以上赞成→生效。 / The constitutional justice's final vote on the constitutional amendment proposal (Article 21 of the Constitution): one person, one vote, 4 or more votes in favor → effective.
        #[pallet::call_index(5)]
        #[pallet::weight(
            <T as Config>::WeightInfo::guard_vote().max(
                Weight::from_parts(35_000_000, 30_000)
                    .saturating_add(T::DbWeight::get().reads_writes(5, 1))
            ).saturating_add(voteengine::Pallet::<T>::frozen_vote_weight().saturating_mul(1)).saturating_add(voteengine::Pallet::<T>::institution_cleanup_schedule_weight())
        )]
        pub fn guard_vote(origin: OriginFor<T>, proposal_id: u128, approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_guard_vote(who, proposal_id, approve)
        }
    }
}
// 业务方法 / Business method
// trait 实现(供 voteengine 核心 + 业务壳接入) / Trait implementation (for voteengine core + business shell access)
impl<T: Config> crate::LegislateVoteEngine<T::AccountId> for Pallet<T> {
    fn create_representative_vote(
        who: T::AccountId,
        actor_cid_number: voteengine::types::CidNumber,
        vote_plan: VotePlanOf<T::AccountId>,
        route: RepresentativeRoute,
        rule: RepresentativeVoteRule,
        subject_cid_numbers: ProposalSubjectCidNumbers,
        module_tag: &[u8],
        data: sp_runtime::sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        let first_body = Self::validate_representative_route(&route)?.1;
        with_transaction(|| {
            let id = match Self::do_create_representative_proposal(
                who.clone(),
                actor_cid_number,
                vote_plan,
                route,
                rule,
                VoteProcedure::RepresentativeOnly,
                subject_cid_numbers,
                None,
            ) {
                Ok(id) => id,
                Err(err) => return TransactionOutcome::Rollback(Err(err)),
            };
            let now = <frame_system::Pallet<T>>::block_number();
            if let Err(err) =
                <voteengine::Pallet<T>>::register_proposal_data(id, module_tag, data, now)
            {
                return TransactionOutcome::Rollback(Err(err));
            }
            if <voteengine::Pallet<T>>::is_subject_voter_in_snapshot(
                id,
                AuthorizationSubject::Institution(first_body.clone()),
                &who,
            ) {
                match Self::do_cast_representative_vote(who, id, first_body.role_code, true) {
                    Ok(()) => TransactionOutcome::Commit(Ok(id)),
                    Err(err) => TransactionOutcome::Rollback(Err(err)),
                }
            } else {
                TransactionOutcome::Commit(Ok(id))
            }
        })
    }

    fn create_legislation_vote(
        who: T::AccountId,
        actor_cid_number: voteengine::types::CidNumber,
        vote_plan: VotePlanOf<T::AccountId>,
        route: RepresentativeRoute,
        rule: RepresentativeVoteRule,
        procedure: LegislationProcedureConfig,
        module_tag: &[u8],
        data: sp_runtime::sp_std::vec::Vec<u8>,
        object_data: sp_runtime::sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        let first_body = Self::validate_representative_route(&route)?.1;
        with_transaction(|| {
            let id = match Self::do_create_representative_proposal(
                who.clone(),
                actor_cid_number,
                vote_plan,
                route,
                rule,
                VoteProcedure::Legislation,
                ProposalSubjectCidNumbers::new(),
                Some(pallet::LegislationMeta {
                    executive: procedure.executive,
                    override_signers: procedure.override_signers,
                    needs_guard: procedure.needs_guard,
                    guard: procedure.guard,
                }),
            ) {
                Ok(id) => id,
                Err(err) => return TransactionOutcome::Rollback(Err(err)),
            };
            let now = <frame_system::Pallet<T>>::block_number();
            if let Err(err) =
                <voteengine::Pallet<T>>::register_proposal_data(id, module_tag, data, now)
            {
                return TransactionOutcome::Rollback(Err(err));
            }
            if let Err(err) = <voteengine::Pallet<T>>::store_proposal_object(
                id,
                PROPOSAL_OBJECT_KIND_LAW_TEXT,
                object_data,
            ) {
                return TransactionOutcome::Rollback(Err(err));
            }
            // 发起人若属表决院(国家/省两院:发起院=众议会/教委会)则自动赞成一票; / If the initiator belongs to the Voting House (National/Provincial Houses: Initiating House = House of Representatives/Teaching Committee), one vote will be automatically in favor;
            // 市行政区 市自治会/市教委会 委员提案时发起人不在表决院(市立法会),不自动投票。 / Municipal Administrative District Municipal Association/Municipal Education Committee When the member proposes, the promoter is not in the Voting House (Municipal Legislative Council) and does not vote automatically.
            if <voteengine::Pallet<T>>::is_subject_voter_in_snapshot(
                id,
                AuthorizationSubject::Institution(first_body.clone()),
                &who,
            ) {
                match Self::do_cast_representative_vote(who, id, first_body.role_code, true) {
                    Ok(()) => TransactionOutcome::Commit(Ok(id)),
                    Err(err) => TransactionOutcome::Rollback(Err(err)),
                }
            } else {
                TransactionOutcome::Commit(Ok(id))
            }
        })
    }

    /// 读取某立法提案的强制公投结果 `(eligible, yes, no)`。 / Read the mandatory referendum results of a legislative proposal `(eligible, yes, no)`.
    /// 没有提案人口快照(即非特别案)或提案不存在 → `None`。 / There is no proposed population snapshot (i.e. non-special case) or the proposal does not exist → `None`.
    /// 公投计票 `LegReferendumTally` 在提案 90 天清理前一直保留,故核心修宪写入(护宪终审同块)时可读到。 / The referendum counting `LegReferendumTally` has been retained until the proposal is cleared for 90 days, so it can be read when the core constitutional amendment is written (the same block of the constitutional protection final judgment).
    fn referendum_result(proposal_id: u128) -> Option<(u64, u64, u64)> {
        let eligible = <voteengine::Pallet<T>>::population_eligible_total_of(proposal_id)?;
        if eligible == 0 {
            return None;
        }
        let tally = pallet::LegReferendumTally::<T>::get(proposal_id);
        Some((eligible, tally.yes, tally.no))
    }

    /// 读取某修宪提案的护宪大法官终审赞成票数;无终审记录(非修宪 / 未进终审)→ `None`。 / Read the number of votes in favor of the final judgment of the constitutional protection judge of a constitutional amendment proposal; no final record (non-constitutional amendment / no final trial) → `None`.
    /// 记录 `LegGuardSigns` 在提案 90 天清理前保留,故写入版本(终审通过同块)时可读到。 / The record `LegGuardSigns` is kept 90 days before the proposal is cleared, so it can be read when it is written into the version (the same block is finally approved).
    fn guard_review_result(proposal_id: u128) -> Option<u32> {
        let signs = pallet::LegGuardSigns::<T>::get(proposal_id);
        if signs.is_empty() {
            return None;
        }
        Some(signs.iter().filter(|(_, approve)| *approve).count() as u32)
    }
}

impl<T: Config>
    voteengine::traits::LegislationProposalFinalizer<
        frame_system::pallet_prelude::BlockNumberFor<T>,
        T::AccountId,
    > for Pallet<T>
{
    fn finalize_legislation_representative_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        Self::do_finalize_representative_timeout(proposal, proposal_id)
    }

    fn finalize_legislation_referendum_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        Self::do_finalize_referendum_timeout(proposal, proposal_id)
    }

    fn finalize_legislation_sign_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        Self::do_finalize_sign_timeout(proposal, proposal_id)
    }

    fn finalize_legislation_override_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        Self::do_finalize_override_timeout(proposal, proposal_id)
    }

    fn finalize_legislation_guard_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        Self::do_finalize_guard_timeout(proposal, proposal_id)
    }
}
