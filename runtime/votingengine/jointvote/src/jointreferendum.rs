//! 执行联合公投写票和超时终结，按人口快照判定严格多数。 / Implement the joint referendum to write votes and timeout termination, and judge the strict majority according to the population snapshot.

use frame_support::{ensure, pallet_prelude::DispatchResult};

use engingcore::{Proposal, PROPOSAL_KIND_JOINT, STATUS_PASSED};

use super::pallet::{Config, Error, Event, Pallet, ReferendumTallies, ReferendumVotesByCid};
use super::{is_jointreferendum_vote_passed, is_jointreferendum_vote_rejected};

impl<T: Config> Pallet<T> {
    /// 联合公投：按快照返回的完整公民主体验证，并按永久 CID 去重。 / Joint referendum: Verify the complete citizen subject returned by snapshot, and de-weight it according to the permanent CID.
    pub fn do_jointreferendum_vote(
        who: T::AccountId,
        proposal_id: u128,
        approve: bool,
    ) -> DispatchResult {
        let proposal = <engingcore::Pallet<T>>::ensure_open_proposal(proposal_id)?;

        ensure!(
            proposal.kind == PROPOSAL_KIND_JOINT,
            engingcore::Error::<T>::InvalidProposalKind
        );
        ensure!(
            proposal.stage == engingcore::STAGE_REFERENDUM,
            engingcore::Error::<T>::InvalidProposalStage
        );
        let eligible_total = <engingcore::Pallet<T>>::population_eligible_total_of(proposal_id)
            .ok_or(Error::<T>::CitizenEligibleTotalNotSet)?;
        ensure!(eligible_total > 0, Error::<T>::CitizenEligibleTotalNotSet);
        let voter_subject =
            <engingcore::Pallet<T>>::voting_subject_at_population_snapshot(proposal_id, &who)
                .ok_or(Error::<T>::CitizenNotEligible)?;
        let voter_cid_number = voter_subject.cid_number.clone();

        ensure!(
            !ReferendumVotesByCid::<T>::contains_key(proposal_id, &voter_cid_number),
            engingcore::Error::<T>::AlreadyVoted
        );
        let current_tally = ReferendumTallies::<T>::get(proposal_id);
        ensure!(
            current_tally.yes.saturating_add(current_tally.no) < eligible_total,
            Error::<T>::ReferendumSnapshotExhausted
        );

        ReferendumVotesByCid::<T>::insert(
            proposal_id,
            voter_cid_number,
            engingcore::CitizenReferendumTicket {
                voter_subject: voter_subject.clone(),
                approve,
            },
        );
        let tally = ReferendumTallies::<T>::mutate(proposal_id, |tally| {
            if approve {
                tally.yes = tally.yes.saturating_add(1);
            } else {
                tally.no = tally.no.saturating_add(1);
            }
            *tally
        });

        Self::deposit_event(Event::<T>::ReferendumVoteCast {
            proposal_id,
            voter_subject,
            approve,
        });

        if is_jointreferendum_vote_passed(tally.yes, eligible_total) {
            <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED)?;
        } else if is_jointreferendum_vote_rejected(tally.no, eligible_total) {
            <engingcore::Pallet<T>>::set_status_and_emit(
                proposal_id,
                engingcore::STATUS_REJECTED,
            )?;
        }

        Ok(())
    }

    /// 联合公投超时结算:按 >50% 规则,未达阈值否决。 / Joint referendum timeout settlement: according to the >50% rule, the threshold is not reached to be rejected.
    pub fn do_finalize_jointreferendum_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            proposal.stage == engingcore::STAGE_REFERENDUM,
            engingcore::Error::<T>::InvalidProposalStage
        );
        ensure!(
            proposal.status == engingcore::STATUS_VOTING,
            engingcore::Error::<T>::ProposalAlreadyFinalized
        );
        ensure!(
            <frame_system::Pallet<T>>::block_number() > proposal.end,
            engingcore::Error::<T>::VoteNotExpired
        );
        let tally = ReferendumTallies::<T>::get(proposal_id);
        let eligible_total = <engingcore::Pallet<T>>::population_eligible_total_of(proposal_id)
            .ok_or(Error::<T>::CitizenEligibleTotalNotSet)?;
        let status = if is_jointreferendum_vote_passed(tally.yes, eligible_total) {
            STATUS_PASSED
        } else {
            engingcore::STATUS_REJECTED
        };
        <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, status)
    }
}
