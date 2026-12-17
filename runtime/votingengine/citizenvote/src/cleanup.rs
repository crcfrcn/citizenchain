//! 按提案分块清理选举选票、选民、计票及终态数据。 / Clean up the election ballots, voters, vote counting and final data according to the proposal.

use crate::pallet::{
    ElectionCandidateTallies, ElectionCandidates, ElectionMetaStore, ElectionResults,
    ElectionTallyStore, MutualElectionVotesByTicket, PopularElectionVotesByCid,
    ReferendumTallies, ReferendumVotesByCid,
};
use crate::weights::WeightInfo;
use frame_support::{traits::Get, weights::Weight};

impl<T: crate::pallet::Config> engingcore::ElectionCleanupHandler for crate::pallet::Pallet<T> {
    fn cleanup_election_votes_chunk(proposal_id: u128, limit: u32) -> engingcore::CleanupChunkResult {
        let popular = PopularElectionVotesByCid::<T>::clear_prefix(proposal_id, limit, None);
        if popular.maybe_cursor.is_some() || popular.unique >= limit {
            return (popular.unique, true);
        }
        let remaining = limit.saturating_sub(popular.unique);
        let mutual = MutualElectionVotesByTicket::<T>::clear_prefix(proposal_id, remaining, None);
        (
            popular.unique.saturating_add(mutual.unique),
            mutual.maybe_cursor.is_some(),
        )
    }

    fn cleanup_election_voters_chunk(proposal_id: u128, limit: u32) -> engingcore::CleanupChunkResult {
        let _ = (proposal_id, limit);
        // 互选岗位快照统一由 engingcore 核心 VoterSnapshot 清理阶段处理。 / The snapshot of the mutual selection position is processed by the engingcore core VoterSnapshot cleanup stage.
        (0, false)
    }

    fn cleanup_election_tallies_chunk(
        proposal_id: u128,
        limit: u32,
    ) -> engingcore::CleanupChunkResult {
        let result = ElectionCandidateTallies::<T>::clear_prefix(proposal_id, limit, None);
        if result.maybe_cursor.is_none() {
            ElectionTallyStore::<T>::remove(proposal_id);
        }
        (result.unique, result.maybe_cursor.is_some())
    }

    fn cleanup_election_terminal(proposal_id: u128) {
        ElectionMetaStore::<T>::remove(proposal_id);
        ElectionCandidates::<T>::remove(proposal_id);
        ElectionResults::<T>::remove(proposal_id);
    }
}

impl<T: crate::pallet::Config>
    engingcore::ProposalTrackHandler<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>
    for crate::pallet::Pallet<T>
{
    fn handles(kind: u8) -> bool {
        kind == engingcore::PROPOSAL_KIND_ELECTION
    }

    fn handles_timeout(kind: u8, stage: u8) -> bool {
        Self::handles(kind) || (kind == engingcore::PROPOSAL_KIND_JOINT && stage == engingcore::STAGE_REFERENDUM)
    }

    fn prepare_referendum(proposal_id: u128) -> Option<frame_support::dispatch::DispatchResult> {
        Some(Self::freeze_referendum(proposal_id))
    }

    fn start_referendum(proposal_id: u128) -> Option<frame_support::dispatch::DispatchResult> {
        Some(Self::open_referendum(proposal_id))
    }

    fn cleanup_citizen_referendum(proposal_id: u128, limit: u32) -> Option<bool> {
        let result = ReferendumVotesByCid::<T>::clear_prefix(proposal_id, limit, None);
        let more = result.maybe_cursor.is_some();
        if !more {
            ReferendumTallies::<T>::remove(proposal_id);
        }
        Some(more)
    }

    fn citizen_referendum_cleanup_weight(limit: u32) -> Weight {
        <T as crate::pallet::Config>::WeightInfo::cleanup_referendum(limit.max(1))
            .saturating_add(T::DbWeight::get().writes(1))
    }

    fn finalize_timeout(
        proposal: &engingcore::Proposal<
            frame_system::pallet_prelude::BlockNumberFor<T>,
            T::AccountId,
        >,
        proposal_id: u128,
    ) -> Option<frame_support::dispatch::DispatchResult> {
        use engingcore::ElectionProposalFinalizer;

        if !Self::handles_timeout(proposal.kind, proposal.stage) {
            return None;
        }
        Some(match proposal.stage {
            engingcore::STAGE_REFERENDUM => Self::do_finalize_referendum_timeout(proposal, proposal_id),
            engingcore::STAGE_ELECTION_POPULAR => {
                Self::finalize_election_popular_timeout(proposal, proposal_id)
            }
            engingcore::STAGE_ELECTION_MUTUAL => {
                Self::finalize_election_mutual_timeout(proposal, proposal_id)
            }
            _ => Err(engingcore::Error::<T>::InvalidProposalStage.into()),
        })
    }

    fn cleanup_chunk(
        kind: u8,
        proposal_id: u128,
        limit: u32,
    ) -> Option<engingcore::CleanupChunkResult> {
        if !Self::handles(kind) {
            return None;
        }
        let limit = limit.max(1);
        let (votes, votes_more) =
            <Self as engingcore::ElectionCleanupHandler>::cleanup_election_votes_chunk(
                proposal_id,
                limit,
            );
        if votes_more || votes >= limit {
            return Some((votes, true));
        }
        let (voters, voters_more) =
            <Self as engingcore::ElectionCleanupHandler>::cleanup_election_voters_chunk(
                proposal_id,
                limit.saturating_sub(votes),
            );
        let removed = votes.saturating_add(voters);
        if voters_more || removed >= limit {
            return Some((removed, true));
        }
        let (tallies, tallies_more) =
            <Self as engingcore::ElectionCleanupHandler>::cleanup_election_tallies_chunk(
                proposal_id,
                limit.saturating_sub(removed),
            );
        Some((removed.saturating_add(tallies), tallies_more))
    }

    fn cleanup_terminal(kind: u8, proposal_id: u128) -> Option<()> {
        Self::handles(kind).then(|| {
            <Self as engingcore::ElectionCleanupHandler>::cleanup_election_terminal(proposal_id)
        })
    }

    fn timeout_weight(stage: u8) -> Option<Weight> {
        let candidates = T::MaxElectionCandidates::get();
        match stage {
            engingcore::STAGE_REFERENDUM => Some(<T as crate::pallet::Config>::WeightInfo::finalize_referendum_timeout()),
            engingcore::STAGE_ELECTION_POPULAR => Some(
                <T as crate::pallet::Config>::WeightInfo::cast_popular_vote(candidates),
            ),
            engingcore::STAGE_ELECTION_MUTUAL => Some(
                <T as crate::pallet::Config>::WeightInfo::cast_mutual_vote(candidates),
            ),
            u8::MAX => Some(
                <T as crate::pallet::Config>::WeightInfo::cast_popular_vote(candidates).max(
                    <T as crate::pallet::Config>::WeightInfo::cast_mutual_vote(candidates),
                ).max(<T as crate::pallet::Config>::WeightInfo::finalize_referendum_timeout()),
            ),
            _ => None,
        }
    }

    fn cleanup_chunk_weight(kind: u8, limit: u32) -> Option<Weight> {
        use crate::weights::WeightInfo;
        matches!(kind, engingcore::PROPOSAL_KIND_ELECTION | u8::MAX).then(|| {
            <T as crate::pallet::Config>::WeightInfo::cleanup_popular(limit.max(1))
                .max(<T as crate::pallet::Config>::WeightInfo::cleanup_mutual(
                    limit.max(1),
                ))
                .max(<T as crate::pallet::Config>::WeightInfo::cleanup_tallies(
                    limit.max(1),
                ))
        })
    }

    fn cleanup_terminal_weight(kind: u8) -> Option<Weight> {
        use crate::weights::WeightInfo;
        matches!(kind, engingcore::PROPOSAL_KIND_ELECTION | u8::MAX)
            .then(<T as crate::pallet::Config>::WeightInfo::cleanup_terminal)
    }
}
