//! 执行修宪护宪大法官终审投票及阶段推进。 / Implement the final vote and stage promotion of the constitutional justice of constitutional amendment.

/// 护宪终审达到法定多数。 / The constitutional protection reached the legal majority in the final judgment.

pub(crate) fn decided(approve_or_reject: usize) -> bool {
    approve_or_reject >= primitives::constitution::CONSTITUTION_GUARD_APPROVAL_THRESHOLD as usize
}
use crate::*;

impl<T: Config> Pallet<T> {
    /// 成功终态统一出口:修宪(needs_guard)→ 进护宪大法官终审;否则直接 PASSED。 / Successful final unified export: constitutional amendment (needs_guard) → enter the constitutional protection judge for the final judgment; otherwise directly PASSED.
    pub(crate) fn finalize_or_guard(proposal_id: u128, needs_guard: bool) -> DispatchResult {
        if needs_guard {
            Self::advance_to_guard(proposal_id)
        } else {
            <engingcore::Pallet<T>>::set_status_and_emit(
                proposal_id,
                crate::result::approved_status(),
            )
        }
    }

    /// 修宪现有流程通过 → 进入护宪大法官终审阶段(宪法第21条)。 / The existing process of constitutional amendment has passed → entered the final stage of constitutional protection justice (Article 21 of the Constitution).
    pub(crate) fn advance_to_guard(proposal_id: u128) -> DispatchResult {
        pallet::LegGuardSigns::<T>::remove(proposal_id);
        Self::transition_stage(proposal_id, STAGE_LEG_CONSTITUTION_GUARD)?;
        Self::deposit_event(pallet::Event::<T>::LegislationAdvancedToGuard { proposal_id });
        Ok(())
    }

    /// 护宪大法官终审表决(仅修宪):7 人一人一票,4 名及以上赞成→生效;4 名及以上反对→否决。 / The final vote of the Constitutional Court Justice (only to amend the Constitution): 7 people, one vote per person, 4 or more votes in favor → take effect; 4 people or more oppose → veto.
    pub fn do_guard_vote(who: T::AccountId, proposal_id: u128, approve: bool) -> DispatchResult {
        let proposal =
            Proposals::<T>::get(proposal_id).ok_or(engingcore::Error::<T>::ProposalNotFound)?;
        ensure!(
            proposal.status == STATUS_VOTING,
            Error::<T>::NotInExpectedStage
        );
        ensure!(
            proposal.stage == STAGE_LEG_CONSTITUTION_GUARD,
            Error::<T>::NotInExpectedStage
        );
        let meta = pallet::LegislationMetas::<T>::get(proposal_id)
            .ok_or(Error::<T>::ProposalMetaMissing)?;
        let guard_subject = meta.guard.ok_or(Error::<T>::NotConstitutionGuard)?;
        let authorization_subject = AuthorizationSubject::Institution(guard_subject);
        let members_len = <engingcore::Pallet<T>>::subject_voters_len(
            proposal_id,
            authorization_subject.clone(),
        )
        .ok_or(Error::<T>::InvalidGuardMembersLen)?;
        ensure!(
            members_len == CONSTITUTION_GUARD_MEMBERS,
            Error::<T>::InvalidGuardMembersLen
        );
        let person_cid = <engingcore::Pallet<T>>::resolve_snapshot_voter(
            proposal_id, &authorization_subject, &who,
        ).ok_or(Error::<T>::NotConstitutionGuard)?;
        let mut signs = pallet::LegGuardSigns::<T>::get(proposal_id);
        ensure!(
            !signs.iter().any(|(s, _)| s == &person_cid),
            Error::<T>::AlreadySigned
        );
        Self::deposit_event(pallet::Event::<T>::LegislationGuardVoted {
            proposal_id,
            who: who.clone(),
            approve,
        });
        signs
            .try_push((person_cid, approve))
            .map_err(|_| Error::<T>::AlreadySigned)?;
        let yes = signs.iter().filter(|(_, a)| *a).count();
        let no = signs.iter().filter(|(_, a)| !*a).count();
        pallet::LegGuardSigns::<T>::insert(proposal_id, signs);
        if crate::legislation::guard::decided(yes) {
            // 7 人多数通过:4 名及以上赞成 → 生效。 / 7 people passed by the majority: 4 or more in favor → effective.
            <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED)
        } else if crate::legislation::guard::decided(no) {
            // 4 名及以上反对 → 已不可能达到 4 名赞成,否决。 / 4 or more people against → It is impossible to reach 4 people in favor, veto.
            <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
        } else {
            Ok(())
        }
    }

    /// 护宪大法官终审超时:未获4名及以上赞成 → 否决。 / Timeout for the final trial of the Constitutional Protection Judge: No approval from 4 or more → veto.
    pub fn do_finalize_guard_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            proposal.stage == STAGE_LEG_CONSTITUTION_GUARD,
            engingcore::Error::<T>::InvalidProposalStage
        );
        ensure!(
            proposal.status == STATUS_VOTING,
            engingcore::Error::<T>::ProposalAlreadyFinalized
        );
        ensure!(
            crate::legislation::signing::is_expired(
                <frame_system::Pallet<T>>::block_number(),
                proposal.end,
            ),
            engingcore::Error::<T>::VoteNotExpired
        );
        <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
    }
}
