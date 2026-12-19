//! 机构岗位票据资格校验；个人多签投票归personal.rs。 / Qualification verification of institutional position bills; personal multiple votes belong to personal.rs.
use super::*;

impl<T: Config> Pallet<T> {
    pub(crate) fn vote_institution(
        who: T::AccountId,
        proposal_id: u128,
        role_code: RoleCode,
        approve: bool,
    ) -> DispatchResult {
        let proposal = voteengine::Pallet::<T>::ensure_open_proposal(proposal_id)?;
        ensure!(
            proposal.kind == PROPOSAL_KIND_INTERNAL,
            voteengine::Error::<T>::InvalidProposalKind
        );
        ensure!(
            proposal.stage == STAGE_INTERNAL,
            voteengine::Error::<T>::InvalidProposalStage
        );
        let cid = proposal
            .actor_cid_number
            .ok_or(voteengine::Error::<T>::NoPermission)?;
        let role_subject = voteengine::types::RoleSubject {
            cid_number: cid.clone(),
            role_code: role_code.clone(),
        };
        let subject = AuthorizationSubject::Institution(role_subject.clone());
        let person_cid =
            voteengine::Pallet::<T>::resolve_snapshot_voter(proposal_id, &subject, &who)
                .ok_or(voteengine::Error::<T>::NoPermission)?;
        ensure!(
            voteengine::Pallet::<T>::is_subject_voter_in_snapshot(proposal_id, subject, &who),
            voteengine::Error::<T>::NoPermission
        );
        let eligible_total = voteengine::Pallet::<T>::institution_ticket_count(proposal_id, cid)
            .ok_or(voteengine::Error::<T>::MissingVoterSnapshot)?;
        Self::record_internal_vote(
            who,
            proposal_id,
            InternalVoteTicket::Institution(InstitutionVoteTicket {
                role_subject,
                person_cid,
            }),
            Some(role_code),
            approve,
            eligible_total,
        )
    }
}
