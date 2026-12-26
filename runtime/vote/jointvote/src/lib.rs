//! 按机构岗位票据计票并汇总成员机构的联合投票结果。 / Count role ballots and combine the outcomes of institutions in a joint vote.

#![cfg_attr(not(feature = "std"), no_std)]

use frame_support::pallet_prelude::DispatchResult;
use sp_runtime::{traits::Hash as _, DispatchError};

use genesis::cid::country::country_cb::COUNTRY_CB;
use genesis::cid::country::country_ch::COUNTRY_CH;
use genesis::core_const::{
    JOINT_VOTE_PASS_THRESHOLD, NRC_JOINT_VOTE_WEIGHT, PRB_JOINT_VOTE_WEIGHT, PRC_JOINT_VOTE_WEIGHT,
};

use voteengine::types::{CidNumber, InstitutionVoteTicket, RoleCode};
use voteengine::Proposal;

pub mod jointinternal;
pub mod weights;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;

pub use pallet::*;
/// 机构 CID → 联合投票票权（NRC=19 / PRC=1×43 / PRB=1×43，总票权=105）。 / Agency CID → Joint voting rights (NRC=19 / PRC=1×43 / PRB=1×43, total votes=105).
pub fn institution_info(cid_number: &[u8]) -> Option<u32> {
    if COUNTRY_CB
        .first()
        .map(|n| n.cid_number.as_bytes() == cid_number)
        .unwrap_or(false)
    {
        return Some(NRC_JOINT_VOTE_WEIGHT);
    }
    if COUNTRY_CB
        .iter()
        .skip(1)
        .any(|n| n.cid_number.as_bytes() == cid_number)
    {
        return Some(PRC_JOINT_VOTE_WEIGHT);
    }
    if COUNTRY_CH
        .iter()
        .any(|n| n.cid_number.as_bytes() == cid_number)
    {
        return Some(PRB_JOINT_VOTE_WEIGHT);
    }
    None
}

/// 105 票全票通过判定。 / 105 votes passed the judgment with a wide vote.
pub fn is_joint_unanimous(yes_weight: u32) -> bool {
    yes_weight >= JOINT_VOTE_PASS_THRESHOLD
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
// Pallet 主体，包括配置、存储、事件、错误和外部交易。 / pallet block(Config / storage / event / error / extrinsic)
#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use frame_support::pallet_prelude::*;
    use frame_system::pallet_prelude::*;

    /// pallet 自身 StorageVersion。 / Pallet's own StorageVersion.
    /// 全新创世即采用终态布局，storage 版本不承载历史迁移。 / The new creation adopts the final layout, and the storage version does not carry historical migration.
    pub const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    #[pallet::config]
    pub trait Config: frame_system::Config + voteengine::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;
        /// 联合提案创建时读取岗位当前有效任职，业务权限仍由业务模块校验。 / When the joint proposal is created, the current valid position of the position is read, and the business authority is still verified by the business module.
        type InstitutionRoleProvider: voteengine::InstitutionRoleProvider<Self::AccountId>;
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 联合投票内部阶段岗位票据记录：CID + 岗位码 + 账户 → 赞成/反对。 / Joint voting internal stage post bill record: CID + job code + account → yes/against.
    #[pallet::storage]
    pub type JointVotesByTicket<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        InstitutionVoteTicket,
        bool,
        OptionQuery,
    >;

    #[pallet::storage]
    #[pallet::getter(fn joint_institution_tally)]
    pub type JointInstitutionTallies<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        CidNumber,
        voteengine::VoteCountU32,
        ValueQuery,
    >;

    /// 联合投票机构级汇总:(proposal_id, 机构) → 赞成/反对。 / Joint voting agency-level summary: (proposal_id, institution) → yes/against.
    #[pallet::storage]
    pub type JointVotesByInstitution<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, u128, Blake2_128Concat, CidNumber, bool, OptionQuery>;

    #[pallet::storage]
    #[pallet::getter(fn joint_tally)]
    pub type JointTallies<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, voteengine::VoteCountU32, ValueQuery>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 联合投票中已通过冻结岗位投出一票。 / In the joint vote, one vote has been cast through the frozen position.
        JointInstitutionTicketVoteCast {
            proposal_id: u128,
            cid_number: CidNumber,
            who: T::AccountId,
            voter_role_code: RoleCode,
            approve: bool,
        },
        /// 联合投票中某机构已形成最终结果(赞成/反对)。 / In the joint vote, an institution has formed a final result (for/against).
        JointInstitutionVoteFinalized {
            proposal_id: u128,
            cid_number: CidNumber,
            approved: bool,
        },
    }

    use crate::weights::WeightInfo;

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 联合投票内部阶段由 NRC、PRC 和 PRB 的冻结岗位投票。 / The internal stage of the joint voting is voted by the frozen posts of the NRC, PRC and PRB.
        /// 业务实现挂在 [`super::jointinternal`]。 / Business implementation hangs in [`super::jointinternal`].
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::cast_role_vote().saturating_add(voteengine::Pallet::<T>::frozen_vote_weight()).saturating_add(voteengine::Pallet::<T>::institution_cleanup_schedule_weight()))]
        pub fn cast_role_vote(
            origin: OriginFor<T>,
            proposal_id: u128,
            cid_number: CidNumber,
            voter_role_code: RoleCode,
            approve: bool,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_joint_vote(who, proposal_id, cid_number, voter_role_code, approve)
        }

        // 1 已退役，公民表决使用 CitizenVote。 / Call 1 is retired; citizen ballots use CitizenVote.
    }
}
// trait 实现 — 业务方法住在 jointinternal 子模块 / Trait implementation - the business method is located in the jointinternal submodule
impl<T: Config> voteengine::JointVoteEngine<T::AccountId> for Pallet<T> {
    fn create_joint_proposal_with_data(
        who: T::AccountId,
        actor_cid_number: sp_std::vec::Vec<u8>,
        vote_plan: voteengine::types::VotePlanOf<T::AccountId>,
        data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        frame_support::storage::with_transaction(|| {
            let actor_cid_number = match CidNumber::try_from(actor_cid_number) {
                Ok(value) => value,
                Err(_) => {
                    return frame_support::storage::TransactionOutcome::Rollback(Err(
                        voteengine::Error::<T>::InvalidInstitution.into(),
                    ))
                }
            };
            let data_hash = T::Hashing::hash(data.as_slice());
            if data_hash.as_ref() != vote_plan.business_object_hash.as_slice() {
                return frame_support::storage::TransactionOutcome::Rollback(Err(
                    voteengine::Error::<T>::InvalidVotePlan.into(),
                ));
            }
            let module_tag = vote_plan.proposal_owner.clone();
            let proposal_id = match Self::do_create_joint_proposal(who, actor_cid_number, vote_plan)
            {
                Ok(id) => id,
                Err(err) => return frame_support::storage::TransactionOutcome::Rollback(Err(err)),
            };
            let now = <frame_system::Pallet<T>>::block_number();
            match <voteengine::Pallet<T>>::register_proposal_data(
                proposal_id,
                module_tag.as_slice(),
                data,
                now,
            ) {
                Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(proposal_id)),
                Err(err) => frame_support::storage::TransactionOutcome::Rollback(Err(err)),
            }
        })
    }

    fn create_joint_proposal_with_data_and_object(
        who: T::AccountId,
        actor_cid_number: sp_std::vec::Vec<u8>,
        vote_plan: voteengine::types::VotePlanOf<T::AccountId>,
        data: sp_std::vec::Vec<u8>,
        object_kind: u8,
        object_data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        frame_support::storage::with_transaction(|| {
            let actor_cid_number = match CidNumber::try_from(actor_cid_number) {
                Ok(value) => value,
                Err(_) => {
                    return frame_support::storage::TransactionOutcome::Rollback(Err(
                        voteengine::Error::<T>::InvalidInstitution.into(),
                    ))
                }
            };
            let object_hash = T::Hashing::hash(object_data.as_slice());
            if object_hash.as_ref() != vote_plan.business_object_hash.as_slice() {
                return frame_support::storage::TransactionOutcome::Rollback(Err(
                    voteengine::Error::<T>::InvalidVotePlan.into(),
                ));
            }
            let module_tag = vote_plan.proposal_owner.clone();
            let proposal_id = match Self::do_create_joint_proposal(who, actor_cid_number, vote_plan)
            {
                Ok(id) => id,
                Err(err) => return frame_support::storage::TransactionOutcome::Rollback(Err(err)),
            };
            let now = <frame_system::Pallet<T>>::block_number();
            if let Err(err) = <voteengine::Pallet<T>>::register_proposal_data(
                proposal_id,
                module_tag.as_slice(),
                data,
                now,
            ) {
                return frame_support::storage::TransactionOutcome::Rollback(Err(err));
            }
            match <voteengine::Pallet<T>>::store_proposal_object(
                proposal_id,
                object_kind,
                object_data,
            ) {
                Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(proposal_id)),
                Err(err) => frame_support::storage::TransactionOutcome::Rollback(Err(err)),
            }
        })
    }
}

impl<T: Config>
    voteengine::traits::JointProposalFinalizer<
        frame_system::pallet_prelude::BlockNumberFor<T>,
        T::AccountId,
    > for Pallet<T>
{
    fn finalize_joint_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        Self::do_finalize_joint_timeout(proposal, proposal_id)
    }

}

impl<T: Config> voteengine::traits::JointCleanupHandler for Pallet<T> {
    fn cleanup_joint_role_votes_chunk(
        proposal_id: u128,
        limit: u32,
    ) -> voteengine::traits::CleanupChunkResult {
        let result = JointVotesByTicket::<T>::clear_prefix(proposal_id, limit, None);
        (result.unique, result.maybe_cursor.is_some())
    }
    fn cleanup_joint_institution_votes_chunk(
        proposal_id: u128,
        limit: u32,
    ) -> voteengine::traits::CleanupChunkResult {
        let result = JointVotesByInstitution::<T>::clear_prefix(proposal_id, limit, None);
        (result.unique, result.maybe_cursor.is_some())
    }
    fn cleanup_joint_institution_tallies_chunk(
        proposal_id: u128,
        limit: u32,
    ) -> voteengine::traits::CleanupChunkResult {
        let result = JointInstitutionTallies::<T>::clear_prefix(proposal_id, limit, None);
        (result.unique, result.maybe_cursor.is_some())
    }
    fn cleanup_joint_terminal(proposal_id: u128) {
        JointTallies::<T>::remove(proposal_id);
    }
}

impl<T: Config>
    voteengine::ProposalTrackHandler<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>
    for Pallet<T>
{
    fn handles(kind: u8) -> bool {
        kind == voteengine::PROPOSAL_KIND_JOINT
    }

    fn finalize_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> Option<DispatchResult> {
        (Self::handles(proposal.kind) && proposal.stage == voteengine::STAGE_JOINT)
            .then(|| Self::do_finalize_joint_timeout(proposal, proposal_id))
    }

    fn cleanup_chunk(
        kind: u8,
        proposal_id: u128,
        limit: u32,
    ) -> Option<voteengine::CleanupChunkResult> {
        if !Self::handles(kind) {
            return None;
        }
        let limit = limit.max(1);
        let mut removed = 0u32;
        let result = <Self as voteengine::JointCleanupHandler>::cleanup_joint_role_votes_chunk(
            proposal_id,
            limit,
        );
        removed = removed.saturating_add(result.0);
        if result.1 || removed >= limit {
            return Some((removed, true));
        }
        let result = <Self as voteengine::JointCleanupHandler>::cleanup_joint_institution_votes_chunk(
            proposal_id,
            limit.saturating_sub(removed),
        );
        removed = removed.saturating_add(result.0);
        if result.1 || removed >= limit {
            return Some((removed, true));
        }
        let result =
            <Self as voteengine::JointCleanupHandler>::cleanup_joint_institution_tallies_chunk(
                proposal_id,
                limit.saturating_sub(removed),
            );
        removed = removed.saturating_add(result.0);
        if result.1 || removed >= limit {
            return Some((removed, true));
        }
        Some((removed, false))
    }

    fn cleanup_terminal(kind: u8, proposal_id: u128) -> Option<()> {
        Self::handles(kind)
            .then(|| <Self as voteengine::JointCleanupHandler>::cleanup_joint_terminal(proposal_id))
    }

    fn timeout_weight(stage: u8) -> Option<frame_support::weights::Weight> {
        use crate::weights::WeightInfo;
        matches!(stage, voteengine::STAGE_JOINT | u8::MAX)
            .then(<T as Config>::WeightInfo::finalize_joint_timeout)
    }

    fn cleanup_chunk_weight(kind: u8, limit: u32) -> Option<frame_support::weights::Weight> {
        use crate::weights::WeightInfo;
        matches!(kind, voteengine::PROPOSAL_KIND_JOINT | u8::MAX).then(|| {
            <T as crate::pallet::Config>::WeightInfo::cleanup_votes(limit.max(1))
                .max(<T as crate::pallet::Config>::WeightInfo::cleanup_institutions(limit.max(1)))
                .max(<T as crate::pallet::Config>::WeightInfo::cleanup_tallies(
                    limit.max(1),
                ))
        })
    }

    fn cleanup_terminal_weight(kind: u8) -> Option<frame_support::weights::Weight> {
        use crate::weights::WeightInfo;
        matches!(kind, voteengine::PROPOSAL_KIND_JOINT | u8::MAX)
            .then(<T as crate::pallet::Config>::WeightInfo::cleanup_terminal)
    }
}
