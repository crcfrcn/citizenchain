//! 按多候选多席位规则计票选出获胜者，并处理席位边界平票。 / The winner is elected according to the rule of multiple candidates and multiple seats, and the seat boundary is handled equally.

use frame_support::pallet_prelude::*;
use sp_std::vec::Vec;

use crate::pallet::{
    Config, ElectionCandidateTallies, ElectionCandidates, ElectionResults, Error,
    MaxElectionCandidatesOf, Pallet,
};
use crate::types::ElectionWinner;

/// 纯函数：从候选人顺序快照和票数中选出席位。 / Pure function: select seats from the candidate sequence snapshot and number of votes.
pub(crate) fn select_winners<AccountId: Clone + PartialEq>(
    candidates: &[(engingcore::CitizenSubject<AccountId>, u32)],
    seat_count: u16,
) -> Result<Vec<ElectionWinner<AccountId>>, ()> {
    let mut remaining: Vec<(engingcore::CitizenSubject<AccountId>, u32)> = candidates.to_vec();
    let mut winners: Vec<ElectionWinner<AccountId>> = Vec::new();

    let mut seat_index = 0u16;
    while seat_index < seat_count {
        let Some(max_votes) = remaining.iter().map(|(_, votes)| *votes).max() else {
            return Err(());
        };
        if max_votes == 0 {
            return Err(());
        }

        let tied: Vec<usize> = remaining
            .iter()
            .enumerate()
            .filter_map(|(idx, (_, votes))| (*votes == max_votes).then_some(idx))
            .collect();
        let remaining_seats = seat_count.saturating_sub(seat_index) as usize;
        if tied.len() > remaining_seats {
            return Err(());
        }

        let tied_count = tied.len() as u16;
        for (offset, idx) in tied.into_iter().enumerate() {
            let (candidate_subject, votes) = remaining.remove(idx - offset);
            winners.push(ElectionWinner {
                candidate_subject,
                votes,
                seat_index: seat_index + offset as u16,
            });
        }
        seat_index = seat_index.saturating_add(tied_count);
    }

    Ok(winners)
}

impl<T: Config> Pallet<T> {
    pub(crate) fn finalize_election_result(proposal_id: u128) -> DispatchResult {
        let meta = crate::pallet::ElectionMetaStore::<T>::get(proposal_id)
            .ok_or(Error::<T>::ElectionMetaMissing)?;
        let candidates =
            ElectionCandidates::<T>::get(proposal_id).ok_or(Error::<T>::EmptyCandidateSnapshot)?;

        let candidate_votes: Vec<(engingcore::CitizenSubject<T::AccountId>, u32)> = candidates
            .iter()
            .cloned()
            .map(|candidate_subject| {
                let votes =
                    ElectionCandidateTallies::<T>::get(proposal_id, &candidate_subject.cid_number);
                (candidate_subject, votes)
            })
            .collect();

        let winners = match select_winners(&candidate_votes, meta.seat_count) {
            Ok(winners) => winners,
            Err(()) => {
                Self::deposit_event(crate::pallet::Event::<T>::ElectionRejectedByTieOrNoVotes {
                    proposal_id,
                });
                return engingcore::Pallet::<T>::set_status_and_emit(
                    proposal_id,
                    engingcore::STATUS_REJECTED,
                );
            }
        };

        let bounded: BoundedVec<ElectionWinner<T::AccountId>, MaxElectionCandidatesOf<T>> = winners
            .try_into()
            .map_err(|_| Error::<T>::TooManyCandidates)?;
        ElectionResults::<T>::insert(proposal_id, bounded);
        Self::deposit_event(crate::pallet::Event::<T>::ElectionResultReady { proposal_id });
        engingcore::Pallet::<T>::set_status_and_emit(proposal_id, engingcore::STATUS_PASSED)
    }
}
