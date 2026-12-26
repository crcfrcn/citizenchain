//! 协调决议发行提案、联合投票回调、发行防重放及审计。 / Coordinate the resolution to issue proposals, jointly vote back, issue anti-replay and audit.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod execution;
pub mod proposal;
#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
pub mod validation;
pub mod weights;

pub use pallet::*;
use voteengine::JointVoteResultCallback;

/// 模块标识前缀，用于在投票引擎 ProposalData 中识别决议发行提案。 / The module identification prefix is used to identify the resolution issuance proposal in the voting engine ProposalData.
///
/// 该值是跨端识别决议发行提案的稳定业务标签。 / This value is a stable business label for cross-end identification of resolution issuance proposals.
pub const MODULE_TAG: &[u8] = b"res-iss";

#[frame_support::pallet]
pub mod pallet {
    use crate::{proposal::RecipientAmount, weights::WeightInfo};
    use codec::Decode;
    use entitybase::InstitutionRoleAuthorizationQuery;
    use frame_support::{pallet_prelude::*, traits::Currency};
    use frame_system::pallet_prelude::*;
    use genesis::cid::country::country_cb::COUNTRY_CB;
    #[cfg(feature = "std")]
    use sp_runtime::traits::Zero;
    use sp_std::vec::Vec;
    use voteengine::JointVoteEngine;

    pub type BalanceOf<T> =
        <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;
    pub type ReasonOf<T> = BoundedVec<u8, <T as Config>::MaxReasonLen>;
    pub type AllocationOf<T> = BoundedVec<
        RecipientAmount<<T as frame_system::Config>::AccountId, BalanceOf<T>>,
        <T as Config>::MaxAllocations,
    >;

    /// 联合投票终结后的业务执行结果，用于回调时告知投票引擎写入最终执行状态。 / The business execution result after the end of the joint voting is used to inform the voting engine to write the final execution state when callback.
    pub(crate) enum FinalizeOutcome {
        ApprovedExecutionSucceeded,
        ApprovedExecutionFailed,
        Rejected,
    }

    #[pallet::config]
    pub trait Config: frame_system::Config + voteengine::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        type Currency: Currency<Self::AccountId>;

        /// 允许国家储委会或省储委会管理员发起决议发行提案。 / The National Reserve Committee or the administrator of the Provincial Reserve Committee is allowed to initiate resolutions and issue proposals.
        type ProposeOrigin: EnsureOrigin<Self::RuntimeOrigin, Success = Self::AccountId>;

        /// 统一投票引擎：本模块只创建联合提案，投票动作由投票引擎公开入口承载。 / Unified voting engine: This module only creates joint proposals, and the voting action is carried by the public entrance of the voting engine.
        type JointVoteEngine: JointVoteEngine<Self::AccountId>;
        /// 决议发行按“机构 CID + 显式岗位码 + 签名账户”校验提案权限。 / The resolution is issued according to the "Institutional CID + explicit job code + signature account" to verify the proposal authority.
        type InstitutionRoleAuthorization: InstitutionRoleAuthorizationQuery<Self::AccountId>;

        #[pallet::constant]
        type MaxReasonLen: Get<u32>;
        #[pallet::constant]
        type MaxAllocations: Get<u32>;
        #[pallet::constant]
        type MaxTotalIssuance: Get<BalanceOf<Self>>;
        #[pallet::constant]
        type MaxSingleIssuance: Get<BalanceOf<Self>>;

        type WeightInfo: crate::weights::WeightInfo;
    }

    /// 全新创世口径:创世即终态布局,storage 版本恒为 v1,不承载历史迁移。 / Brand-new Genesis caliber: Genesis is the final layout, and the storage version is always v1, which does not carry historical migration.
    const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 合法收款账户集合。决议发行只允许向该集合精确分配。 / Collection of legal collection accounts. The resolution issuance only allows precise allocation to the collection.
    #[pallet::storage]
    #[pallet::getter(fn allowed_recipients)]
    pub type AllowedRecipients<T: Config> =
        StorageValue<_, BoundedVec<T::AccountId, T::MaxAllocations>, ValueQuery>;

    /// 当前处于 Voting 状态的决议发行提案数量，用于阻止治理中途切换收款集合。 / The number of resolutions issued proposals that are currently in the Voting state is used to prevent the governance from switching the collection in the middle.
    #[pallet::storage]
    #[pallet::getter(fn voting_proposal_count)]
    pub type VotingProposalCount<T> = StorageValue<_, u32, ValueQuery>;

    /// proposal_id 是否已有短期执行记录，用于审计展示和维护排障。 / Does proposal_id have a short-term execution record for audit display and maintenance troubleshooting?
    #[pallet::storage]
    pub type Executed<T: Config> = StorageMap<_, Twox64Concat, u128, BlockNumberFor<T>, OptionQuery>;

    /// proposal_id 是否历史上执行过。该标记永久防重放，维护清理不得删除。 / Has proposal_id been executed in history? This mark is permanently anti-replayed and cannot be deleted after maintenance and cleaning.
    #[pallet::storage]
    pub type EverExecuted<T: Config> = StorageMap<_, Twox64Concat, u128, (), OptionQuery>;

    /// 决议发行累计执行量。 / The cumulative implementation of the resolution.
    #[pallet::storage]
    pub type TotalIssued<T: Config> = StorageValue<_, BalanceOf<T>, ValueQuery>;

    #[pallet::genesis_config]
    pub struct GenesisConfig<T: Config> {
        pub allowed_recipients: Vec<T::AccountId>,
    }

    impl<T: Config> Default for GenesisConfig<T> {
        fn default() -> Self {
            let allowed_recipients = COUNTRY_CB
                .iter()
                .skip(1)
                .map(|node| {
                    T::AccountId::decode(&mut &node.main_account[..])
                        .expect("COUNTRY_CB main_account must decode to AccountId")
                })
                .collect();
            Self { allowed_recipients }
        }
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            let bounded: BoundedVec<T::AccountId, T::MaxAllocations> = self
                .allowed_recipients
                .clone()
                .try_into()
                .expect("allowed_recipients must fit MaxAllocations");
            Pallet::<T>::ensure_unique_recipients(bounded.as_slice())
                .expect("allowed_recipients must not contain duplicates");
            Pallet::<T>::ensure_recipients_in_china_cb(&bounded)
                .expect("allowed_recipients must be COUNTRY_CB PRC addresses");
            AllowedRecipients::<T>::put(bounded);
        }
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        #[cfg(feature = "std")]
        fn integrity_test() {
            assert!(
                (COUNTRY_CB.len() as u32).saturating_sub(1) <= T::MaxAllocations::get(),
                "MaxAllocations must cover COUNTRY_CB recipients"
            );
            assert!(
                !T::MaxTotalIssuance::get().is_zero(),
                "MaxTotalIssuance must be greater than 0"
            );
            assert!(
                !T::MaxSingleIssuance::get().is_zero(),
                "MaxSingleIssuance must be greater than 0"
            );
            assert!(
                T::MaxSingleIssuance::get() <= T::MaxTotalIssuance::get(),
                "MaxSingleIssuance must not exceed MaxTotalIssuance"
            );
            assert!(T::MaxReasonLen::get() > 0, "MaxReasonLen must be > 0");
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 决议发行提案已创建，联合投票已发起。 / The resolution and proposal have been created, and the joint vote has been launched.
        ResolutionIssuanceProposed {
            proposal_id: u128,
            actor_cid_number: voteengine::types::CidNumber,
            proposer_role_code: voteengine::types::RoleCode,
            proposer_account_id: T::AccountId,
            total_amount: BalanceOf<T>,
            allocation_count: u32,
        },
        /// 联合投票已终结，approved 表示是否通过。 / The joint vote has ended, and approved indicates whether it is passed or not.
        JointVoteFinalized { proposal_id: u128, approved: bool },
        /// 投票通过且发行执行成功，铸币已落账。 / The vote was passed and the issuance was successfully executed, and the coins have been settled.
        IssuanceExecutionTriggered {
            proposal_id: u128,
            total_amount: BalanceOf<T>,
        },
        /// 投票通过但发行执行失败，投票引擎状态会写为 STATUS_EXECUTION_FAILED。 / If the vote is passed but the issuance execution fails, the voting engine status will be written as STATUS_EXECUTION_FAILED.
        IssuanceExecutionFailed { proposal_id: u128 },
        /// 决议发行已经执行。 / The resolution has been issued and implemented.
        ResolutionIssuanceExecuted {
            proposal_id: u128,
            total_amount: BalanceOf<T>,
            recipient_count: u32,
            reason_hash: T::Hash,
            allocations_hash: T::Hash,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        EmptyReason,
        EmptyAllocations,
        InvalidAllocationCount,
        DuplicateRecipient,
        InvalidRecipientSet,
        ZeroAmount,
        AllocationOverflow,
        TotalMismatch,
        ProposalNotFound,
        JointVoteCreateFailed,
        RecipientsNotConfigured,
        DuplicateAllowedRecipient,
        VotingProposalCountOverflow,
        VotingProposalCountUnderflow,
        ProposalDataStoreFailed,
        RecipientNotInChinaCb,
        AlreadyExecuted,
        TotalIssuedOverflow,
        ReasonTooLong,
        BelowExistentialDeposit,
        DepositFailed,
        ExceedsTotalIssuanceCap,
        ExceedsSingleIssuanceCap,
        ProposalNotFinalizable,
        InvalidActorCid,
        /// 发起人没有目标机构委员岗位的决议发行提案权限。 / The promoter does not have the authority to issue resolutions and proposals for the position of members of the target institution.
        UnauthorizedActorRole,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 创建“决议发行”联合投票提案。 / Create a "resolution issuance" joint voting proposal.
        /// 本模块只提交决议发行业务内容；人口快照、联合签名、 / This module only submits the business content of resolution issuance; population snapshots, joint signatures,
        /// 投票资格和计票流程全部由 voteengine 负责。 / VoteEngine is responsible for the voting qualification and counting process.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_issuance().saturating_add(voteengine::Pallet::<T>::proposal_publication_weight()))]
        pub fn propose_issuance(
            origin: OriginFor<T>,
            actor_cid_number: voteengine::types::CidNumber,
            proposer_role_code: voteengine::types::RoleCode,
            reason: ReasonOf<T>,
            total_amount: BalanceOf<T>,
            allocations: AllocationOf<T>,
        ) -> DispatchResult {
            let proposer_account_id = T::ProposeOrigin::ensure_origin(origin)?;
            Self::create_resolution_issuance_proposal(
                proposer_account_id,
                actor_cid_number,
                proposer_role_code,
                reason,
                total_amount,
                allocations,
            )
        }

        // call_index 2/3/4(set_allowed_recipients / clear_executed / set_paused)已删除: / call_index 2/3/4(set_allowed_recipients / clear_executed / set_paused) has been deleted:
        // 三者均以 EnsureRoot 门控,而本 runtime 无 Sudo/治理派发 Root,永久不可达=死入口。 / All three are controlled by EnsureRoot, and this runtime does not have Sudo/Governance distribution Root, which is permanently unreachable = dead entrance.
        // 收款集合按创世固定,应急运维走开发期直升 runtime(dev-direct upgrade); / Collection collection is fixed according to Genesis, and emergency operation and maintenance will be upgraded during the development period (dev-direct upgrade);
        // 不保留假的"暂停/清理/改收款"开关以免误导。留洞不复用。 / Do not keep the fake "pause/cleanup/change collection" switch to avoid misleading. Leave a hole and don't reuse it.
    }
}

impl<T: pallet::Config> JointVoteResultCallback for pallet::Pallet<T> {
    fn on_joint_vote_finalized(
        vote_proposal_id: u128,
        approved: bool,
    ) -> Result<voteengine::ProposalExecutionOutcome, sp_runtime::DispatchError> {
        let outcome = pallet::Pallet::<T>::apply_joint_vote_result(vote_proposal_id, approved)?;
        Ok(match outcome {
            pallet::FinalizeOutcome::ApprovedExecutionSucceeded => {
                voteengine::ProposalExecutionOutcome::Executed
            }
            pallet::FinalizeOutcome::ApprovedExecutionFailed => {
                voteengine::ProposalExecutionOutcome::FatalFailed
            }
            pallet::FinalizeOutcome::Rejected => voteengine::ProposalExecutionOutcome::Executed,
        })
    }
}
