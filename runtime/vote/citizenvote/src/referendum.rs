//! 冻结公投资格、开启公民阶段并结算公民选票。 / Freeze referendum eligibility, open the citizen phase, and settle citizen ballots.

use frame_support::{ensure, pallet_prelude::DispatchResult};

use voteengine::{
    PopulationScope, Proposal, Proposals, ProposalsByExpiry, PROPOSAL_KIND_JOINT, STAGE_JOINT,
    STATUS_PASSED, STATUS_VOTING,
};
use frame_support::storage::{with_transaction, TransactionOutcome};
use sp_runtime::{
    traits::{SaturatedConversion, Saturating},
    DispatchError,
};

use super::pallet::{Config, Error, Event, Pallet, ReferendumTallies, ReferendumVotesByCid};
/// 合格公民全体的严格多数。 / Strict majority of all eligible citizens.
pub(crate) fn referendum_passed(yes: u64, eligible: u64) -> bool {
    eligible != 0 && yes > eligible / 2
}

/// 剩余公民即使全部赞成也不能过半。 / A majority is impossible even if all remaining citizens approve.
pub(crate) fn referendum_rejected(no: u64, eligible: u64) -> bool {
    eligible != 0 && no >= eligible / 2 + eligible % 2
}

impl<T: Config> Pallet<T> {
    pub(crate) fn freeze_referendum(proposal_id: u128) -> DispatchResult {
        let eligible = voteengine::Pallet::<T>::create_population_snapshot(
            proposal_id,
            &PopulationScope::Country,
        )?;
        ensure!(eligible != 0, Error::<T>::CitizenEligibleTotalNotSet);
        Ok(())
    }

    pub(crate) fn open_referendum(proposal_id: u128) -> DispatchResult {
        let now = <frame_system::Pallet<T>>::block_number();
        let referendum_end = now.saturating_add(
            (genesis::core_const::VOTING_DURATION_BLOCKS as u64).saturated_into(),
        );
        with_transaction(|| {
            let eligible_total =
                match <voteengine::Pallet<T>>::population_eligible_total_of(proposal_id) {
                    Some(total) => total,
                    None => {
                        return TransactionOutcome::Rollback(Err(
                            Error::<T>::CitizenEligibleTotalNotSet.into(),
                        ))
                    }
                };
            let old_end = match Proposals::<T>::try_mutate(
                proposal_id,
                |maybe| -> Result<frame_system::pallet_prelude::BlockNumberFor<T>, DispatchError> {
                    let proposal = maybe
                        .as_mut()
                        .ok_or(voteengine::Error::<T>::ProposalNotFound)?;
                    ensure!(
                        proposal.kind == PROPOSAL_KIND_JOINT && proposal.stage == STAGE_JOINT,
                        voteengine::Error::<T>::InvalidProposalStage
                    );
                    ensure!(
                        proposal.status == STATUS_VOTING,
                        voteengine::Error::<T>::InvalidProposalStatus
                    );
                    let old_end = proposal.end;
                    proposal.stage = voteengine::STAGE_REFERENDUM;
                    proposal.start = now;
                    proposal.end = referendum_end;
                    Ok(old_end)
                },
            ) {
                Ok(v) => v,
                Err(err) => return TransactionOutcome::Rollback(Err(err)),
            };

            let old_expiry = old_end.saturating_add(sp_runtime::traits::One::one());
            ProposalsByExpiry::<T>::mutate(old_expiry, |ids| {
                ids.retain(|&id| id != proposal_id);
            });

            if let Err(err) =
                <voteengine::Pallet<T>>::schedule_proposal_expiry(proposal_id, referendum_end)
            {
                return TransactionOutcome::Rollback(Err(err));
            }
            <voteengine::Pallet<T>>::hand_off_publication_to_referendum(proposal_id);
            <voteengine::Pallet<T>>::release_internal_proposal_mutexes(proposal_id);

            <voteengine::Pallet<T>>::emit_proposal_advanced_to_referendum(
                proposal_id,
                referendum_end,
                eligible_total,
            );
            TransactionOutcome::Commit(Ok(()))
        })
    }

    /// 校验快照中的公民资格，每个永久 CID 只能投一票。 / Verify eligibility against the snapshot and accept one ballot per permanent CID.
    pub fn do_referendum_vote(
        who: T::AccountId,
        proposal_id: u128,
        approve: bool,
    ) -> DispatchResult {
        let proposal = <voteengine::Pallet<T>>::ensure_open_proposal(proposal_id)?;

        ensure!(
            proposal.kind == PROPOSAL_KIND_JOINT,
            voteengine::Error::<T>::InvalidProposalKind
        );
        ensure!(
            proposal.stage == voteengine::STAGE_REFERENDUM,
            voteengine::Error::<T>::InvalidProposalStage
        );
        let eligible_total = <voteengine::Pallet<T>>::population_eligible_total_of(proposal_id)
            .ok_or(Error::<T>::CitizenEligibleTotalNotSet)?;
        ensure!(eligible_total > 0, Error::<T>::CitizenEligibleTotalNotSet);
        let voter_subject =
            <voteengine::Pallet<T>>::voting_subject_at_population_snapshot(proposal_id, &who)
                .ok_or(Error::<T>::CitizenNotEligible)?;
        let voter_cid_number = voter_subject.cid_number.clone();

        ensure!(
            !ReferendumVotesByCid::<T>::contains_key(proposal_id, &voter_cid_number),
            voteengine::Error::<T>::AlreadyVoted
        );
        let current_tally = ReferendumTallies::<T>::get(proposal_id);
        ensure!(
            current_tally.yes.saturating_add(current_tally.no) < eligible_total,
            Error::<T>::ReferendumSnapshotExhausted
        );

        ReferendumVotesByCid::<T>::insert(
            proposal_id,
            voter_cid_number,
            voteengine::CitizenReferendumTicket {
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

        if referendum_passed(tally.yes, eligible_total) {
            <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED)?;
        } else if referendum_rejected(tally.no, eligible_total) {
            <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, voteengine::STATUS_REJECTED)?;
        }

        Ok(())
    }

    /// 截止后按冻结资格人数与赞成票数结案。 / Settle expired referendums using the frozen eligible total and the approval tally.
    pub fn do_finalize_referendum_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            proposal.stage == voteengine::STAGE_REFERENDUM,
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
        let tally = ReferendumTallies::<T>::get(proposal_id);
        let eligible_total = <voteengine::Pallet<T>>::population_eligible_total_of(proposal_id)
            .ok_or(Error::<T>::CitizenEligibleTotalNotSet)?;
        let status = if referendum_passed(tally.yes, eligible_total) {
            STATUS_PASSED
        } else {
            voteengine::STATUS_REJECTED
        };
        <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, status)
    }
}
