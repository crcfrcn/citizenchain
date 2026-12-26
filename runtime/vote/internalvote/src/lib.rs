//! 按机构岗位票据执行内部投票。 / Run internal voting using institutional role tickets.

#![cfg_attr(not(feature = "std"), no_std)]

use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::{
    ensure,
    pallet_prelude::{DecodeWithMemTracking, DispatchResult},
    storage::{with_transaction, TransactionOutcome},
};
use scale_info::TypeInfo;
use sp_runtime::traits::{SaturatedConversion, Saturating};
use sp_runtime::{Debug, DispatchError};

use genesis::core_const::VOTING_DURATION_BLOCKS;

use voteengine::{
    pallet::Proposals,
    types::{
        institution_code_from_cid_number, is_personal_code, is_valid_governance_code,
        AuthorizationSubject, CidNumber, InstitutionCode, InstitutionVoteTicket, RoleCode, VotePlanOf, VotingEngineKind,
    },
    InternalProposalMutexKind, InternalVoteProvider, Proposal, PROPOSAL_KIND_INTERNAL,
    STAGE_INTERNAL, STATUS_PASSED, STATUS_REJECTED,
};

pub mod weights;

mod cleanup;
mod proposal;
mod threshold;
mod vote;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;

pub use pallet::*;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

/// 声明本次参与机构投票的岗位。 / Declares the role casting an institutional vote.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq)]
pub enum InternalVoteTicketClaim {
    #[codec(index = 1)]
    InstitutionRole(RoleCode),
}

/// 每个机构岗位票据只使用一次。 / Each institutional role ticket is used once.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq)]
pub enum InternalVoteTicket {
    #[codec(index = 2)]
    Institution(InstitutionVoteTicket),
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use frame_support::pallet_prelude::*;
    use frame_system::pallet_prelude::*;

    /// 提案编号键控存储版本，在线迁移由 Runtime 统一装配。 / The proposal number keyed storage version, and the online migration is assembled by Runtime.
    pub const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    #[pallet::config]
    pub trait Config: frame_system::Config + voteengine::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;
        /// 只读取岗位有效任职；业务权限已由业务 pallet 前置校验。 / Only read the valid position; the business authority has been pre-checked by the business pallet.
        type InstitutionRoleProvider: voteengine::InstitutionRoleProvider<Self::AccountId>;
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 内部投票记录：个人多签按账户去重，机构按机构 CID、岗位码和人员 CID 去重。 / Internal voting records: individuals sign more by account, and institutions by institution CID, job code and personnel CID.
    #[pallet::storage]
    pub type InternalVotesByTicket<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        InternalVoteTicket,
        bool,
        OptionQuery,
    >;

    #[pallet::storage]
    #[pallet::getter(fn internal_tally)]
    pub type InternalTallies<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, voteengine::VoteCountU32, ValueQuery>;

    /// 内部投票阈值快照:提案创建时锁定阈值,投票期间不受账户状态变化影响。 / Internal voting threshold snapshot: pinned threshold when the proposal is created, and the voting period is not affected by changes in the account status.
    #[pallet::storage]
    pub type InternalThresholdSnapshot<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, u32, OptionQuery>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 内部投票已投出一票。 / One vote has been cast in the internal vote.
        InternalVoteCast {
            proposal_id: u128,
            who: T::AccountId,
            /// 个人多签为 `None`；机构投票记录实际使用的岗位码。 / Individuals sign more than `None'; institutional voting records the actual job code.
            voter_role_code: Option<RoleCode>,
            approve: bool,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 内部投票的机构类型不合法。 / The type of internal voting institution is illegal.
        InvalidInternalCode,
        /// 内部投票阈值快照缺失。 / The snapshot of the internal voting threshold is missing.
        MissingThresholdSnapshot,
        /// 个人多签全员阈值与管理员快照人数不匹配。 / The threshold for all individuals does not match the number of administrator snapshots.
        InvalidThresholdSnapshot,
        /// 动态阈值不满足所属主体的范围规则。 / The dynamic threshold does not meet the scope rules of the subject.
        InvalidDynamicThreshold,
        /// 动态阈值配置缺失。 / The dynamic threshold configuration is missing.
        MissingDynamicThreshold,
    }

    use crate::weights::WeightInfo;

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 内部投票。个人多签使用管理员账户；机构使用建案时冻结的岗位任职快照。 / Internal voting. Individuals sign more to use the administrator account; the institution uses the snapshot of the position frozen when the case is built.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::cast().saturating_add(voteengine::Pallet::<T>::frozen_vote_weight()).saturating_add(voteengine::Pallet::<T>::institution_cleanup_schedule_weight()))]
        pub fn cast(
            origin: OriginFor<T>,
            proposal_id: u128,
            ticket_claim: InternalVoteTicketClaim,
            approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_internal_vote(who, proposal_id, ticket_claim, approve)
        }
    }
}
// 机构判定 helper / Institutional judgment helper

// 业务方法 / Business method
// trait 实现 / Trait realization
impl<T: Config> voteengine::InternalVoteEngine<T::AccountId> for Pallet<T> {
    fn create_institution_proposal_with_data(
        who: T::AccountId,
        institution_code: InstitutionCode,
        actor_cid_number: sp_std::vec::Vec<u8>,
        execution_account_id: Option<T::AccountId>,
        subject_cid_numbers: sp_std::vec::Vec<sp_std::vec::Vec<u8>>,
        vote_plan: voteengine::types::VotePlanOf<T::AccountId>,
        data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        Self::create_institution(
            who,
            institution_code,
            actor_cid_number,
            execution_account_id,
            subject_cid_numbers,
            vote_plan,
            data,
        )
    }

    fn active_institution_threshold(
        institution_code: InstitutionCode,
        cid_number: &[u8],
    ) -> Option<u32> {
        Self::institution_threshold(institution_code, cid_number)
    }

}

impl<T: Config>
    voteengine::traits::InternalProposalFinalizer<
        frame_system::pallet_prelude::BlockNumberFor<T>,
        T::AccountId,
    > for Pallet<T>
{
    fn finalize_internal_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        Self::do_finalize_internal_timeout(proposal, proposal_id)
    }
}

impl<T: Config> Pallet<T> {
    /// 统一20.0入口仅分流；目标实现必须再次核对提案真实主体。 / The unified 20.0 entrance is only diverted; the real subject of the proposal must be checked again to achieve the goal.
    pub fn do_internal_vote(
        who: T::AccountId,
        proposal_id: u128,
        claim: InternalVoteTicketClaim,
        approve: bool,
    ) -> DispatchResult {
        match claim {
            InternalVoteTicketClaim::InstitutionRole(role) => {
                Self::vote_institution(who, proposal_id, role, approve)
            }
        }
    }

    fn record_internal_vote(
        who: T::AccountId,
        proposal_id: u128,
        ticket: InternalVoteTicket,
        voter_role_code: Option<RoleCode>,
        approve: bool,
        eligible_total: u32,
    ) -> DispatchResult {
        ensure!(
            !InternalVotesByTicket::<T>::contains_key(proposal_id, &ticket),
            voteengine::Error::<T>::AlreadyVoted
        );

        InternalVotesByTicket::<T>::insert(proposal_id, ticket, approve);
        let tally = InternalTallies::<T>::mutate(proposal_id, |tally| {
            if approve {
                tally.yes = tally.yes.saturating_add(1);
            } else {
                tally.no = tally.no.saturating_add(1);
            }
            *tally
        });

        Self::deposit_event(Event::<T>::InternalVoteCast {
            proposal_id,
            who,
            voter_role_code,
            approve,
        });

        let threshold = InternalThresholdSnapshot::<T>::get(proposal_id)
            .ok_or(Error::<T>::MissingThresholdSnapshot)?;
        if tally.yes >= threshold {
            <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED)?;
        } else {
            let casted = tally.yes.saturating_add(tally.no);
            let remaining = eligible_total.saturating_sub(casted);
            if tally.yes.saturating_add(remaining) < threshold {
                <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)?;
            }
        }

        Ok(())
    }
    pub fn do_finalize_internal_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            proposal.stage == STAGE_INTERNAL,
            voteengine::Error::<T>::InvalidProposalStage
        );
        ensure!(
            proposal.status == voteengine::STATUS_VOTING,
            voteengine::Error::<T>::ProposalAlreadyFinalized
        );
        ensure!(
            <frame_system::Pallet<T>>::block_number() > proposal.end,
            voteengine::Error::<T>::VoteNotExpired
        );
        <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, voteengine::STATUS_REJECTED)
    }
    pub(crate) fn internal_stage_duration() -> frame_system::pallet_prelude::BlockNumberFor<T> {
        (VOTING_DURATION_BLOCKS as u64).saturated_into()
    }
    fn allocate_and_lock(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        mutex_kind: InternalProposalMutexKind,
    ) -> Result<u128, DispatchError> {
        let id = <voteengine::Pallet<T>>::allocate_proposal_id()?;
        voteengine::limit::try_add_active_proposals::<T>(proposal.subject_keys(), id)?;
        for subject in proposal.subject_keys() {
            <voteengine::Pallet<T>>::acquire_internal_proposal_mutex(id, subject, mutex_kind)?;
        }
        Ok(id)
    }
    fn finish_proposal_create(
        id: u128,
        proposal: Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        end: frame_system::pallet_prelude::BlockNumberFor<T>,
        threshold: u32,
    ) -> TransactionOutcome<Result<u128, DispatchError>> {
        InternalThresholdSnapshot::<T>::insert(id, threshold);
        if proposal.actor_cid_number.is_some() {
            voteengine::Pallet::<T>::begin_institution_publication(id, end);
        }
        Proposals::<T>::insert(id, proposal);
        if let Err(err) = <voteengine::Pallet<T>>::schedule_proposal_expiry(id, end) {
            return TransactionOutcome::Rollback(Err(err));
        }
        <voteengine::Pallet<T>>::emit_proposal_created(
            id,
            PROPOSAL_KIND_INTERNAL,
            STAGE_INTERNAL,
            end,
        );
        TransactionOutcome::Commit(Ok(id))
    }
}
