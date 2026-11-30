//! 执行按机构岗位票据的联合内部投票，并衔接联合公投阶段。 / Implement the joint internal voting according to the institutional position bill, and connect the joint referendum stage.

use frame_support::{
    ensure,
    pallet_prelude::DispatchResult,
    storage::{with_transaction, TransactionOutcome},
};
use sp_runtime::traits::{SaturatedConversion, Saturating};
use sp_runtime::DispatchError;

use primitives::cid::country::country_cb::COUNTRY_CB;
use primitives::cid::country::country_ch::COUNTRY_CH;
use primitives::count_const::{
    JOINT_VOTE_TOTAL, NRC_JOINT_VOTE_WEIGHT, PRB_JOINT_VOTE_WEIGHT, PRC_JOINT_VOTE_WEIGHT,
    VOTING_DURATION_BLOCKS,
};

use engingcore::{
    pallet::{Proposals, ProposalsByExpiry},
    types::{
        fixed_governance_pass_threshold, AuthorizationSubject, CidNumber, InstitutionCode,
        InstitutionVoteTicket, ProposalSubjectCidNumbers, RoleCode, RoleSubject, VotePlanOf,
        VotingEngineKind, NRC, PRB, PRC,
    },
    InstitutionRoleProvider, InternalProposalMutexKind, PopulationScope, Proposal,
    PROPOSAL_KIND_JOINT, STAGE_JOINT, STATUS_PASSED,
};

use super::pallet::{
    Config, Error, Event, JointInstitutionTallies, JointTallies, JointVotesByInstitution,
    JointVotesByTicket, Pallet,
};
use super::{institution_info, is_joint_unanimous};

// 私有 helper:发起人机构解析 + (institution_code, weight) profile / Private helper: initiator agency analysis + (institution_code, weight) profile
pub(super) fn institution_profile(cid_number: &[u8]) -> Option<(InstitutionCode, u32)> {
    if COUNTRY_CB
        .first()
        .map(|n| n.cid_number.as_bytes() == cid_number)
        .unwrap_or(false)
    {
        return Some((NRC, NRC_JOINT_VOTE_WEIGHT));
    }
    if COUNTRY_CB
        .iter()
        .skip(1)
        .any(|n| n.cid_number.as_bytes() == cid_number)
    {
        return Some((PRC, PRC_JOINT_VOTE_WEIGHT));
    }
    if COUNTRY_CH
        .iter()
        .any(|n| n.cid_number.as_bytes() == cid_number)
    {
        return Some((PRB, PRB_JOINT_VOTE_WEIGHT));
    }
    None
}

fn ensure_vote_plan<T: Config>(
    actor_cid_number: &CidNumber,
    who: &T::AccountId,
    vote_plan: &VotePlanOf<T::AccountId>,
) -> Result<(), DispatchError> {
    ensure!(
        vote_plan.voting_engine == VotingEngineKind::Joint,
        engingcore::Error::<T>::InvalidVotePlan
    );
    ensure!(
        institution_profile(actor_cid_number.as_slice()).is_some(),
        engingcore::Error::<T>::InvalidInstitution
    );
    let proposer_role = match &vote_plan.proposer_subject {
        AuthorizationSubject::Institution(role_subject) => role_subject,
        AuthorizationSubject::PersonalMultisig(_) => {
            return Err(engingcore::Error::<T>::InvalidVotePlan.into())
        }
    };
    ensure!(
        proposer_role.cid_number == *actor_cid_number,
        engingcore::Error::<T>::InvalidVotePlan
    );
    ensure!(
        T::InstitutionRoleProvider::is_active_assignment(
            proposer_role.cid_number.as_slice(),
            who,
            proposer_role.role_code.as_slice(),
        ),
        engingcore::Error::<T>::NoPermission
    );

    let expected_cids = joint_subject_cid_numbers::<T>()?;
    for expected_cid in expected_cids.iter() {
        ensure!(
            vote_plan.voter_subjects.iter().any(|subject| matches!(
                subject,
                AuthorizationSubject::Institution(role_subject)
                    if role_subject.cid_number == *expected_cid
            )),
            engingcore::Error::<T>::InvalidVotePlan
        );
    }
    for subject in vote_plan.voter_subjects.iter() {
        let role_subject = match subject {
            AuthorizationSubject::Institution(role_subject) => role_subject,
            AuthorizationSubject::PersonalMultisig(_) => {
                return Err(engingcore::Error::<T>::InvalidVotePlan.into())
            }
        };
        ensure!(
            expected_cids
                .iter()
                .any(|expected_cid| expected_cid == &role_subject.cid_number),
            engingcore::Error::<T>::InvalidVotePlan
        );
    }
    Ok(())
}

fn joint_subject_cid_numbers<T: Config>() -> Result<ProposalSubjectCidNumbers, DispatchError> {
    let mut raw = sp_runtime::sp_std::vec::Vec::new();
    for entry in COUNTRY_CB.iter() {
        raw.push(entry.cid_number.as_bytes().to_vec());
    }
    for entry in COUNTRY_CH.iter() {
        raw.push(entry.cid_number.as_bytes().to_vec());
    }
    <engingcore::Pallet<T>>::bound_subject_cid_numbers(raw)
}
// 业务方法 — 挂在 super::Pallet<T> 上 / Business method - hanging on super::Pallet<T>
impl<T: Config> Pallet<T> {
    pub(super) fn joint_stage_duration() -> frame_system::pallet_prelude::BlockNumberFor<T> {
        (VOTING_DURATION_BLOCKS as u64).saturated_into()
    }

    pub(super) fn referendum_stage_duration() -> frame_system::pallet_prelude::BlockNumberFor<T> {
        (VOTING_DURATION_BLOCKS as u64).saturated_into()
    }

    /// 创建联合投票提案。锁定全部参与机构（NRC + 43 PRC 委员、43 PRB 董事） / Create a joint voting proposal. Pinned All participating institutions (NRC + 43 PRC members, 43 PRB directors)
    /// 岗位有效选民快照， / Snapshot of valid voters in the position,
    /// 同一事务内创建并绑定全国人口快照，后续阶段切换不再改写。 / Create and bind national population snapshots in the same transaction, and the subsequent stage switch will not be rewritten.
    pub fn do_create_joint_proposal(
        who: T::AccountId,
        actor_cid_number: CidNumber,
        vote_plan: VotePlanOf<T::AccountId>,
    ) -> Result<u128, DispatchError> {
        ensure_vote_plan::<T>(&actor_cid_number, &who, &vote_plan)?;
        let now = <frame_system::Pallet<T>>::block_number();
        let end = now.saturating_add(Self::joint_stage_duration());
        let subject_cid_numbers = joint_subject_cid_numbers::<T>()?;

        with_transaction(|| {
            let proposal = Proposal {
                kind: PROPOSAL_KIND_JOINT,
                stage: STAGE_JOINT,
                status: engingcore::STATUS_VOTING,
                internal_code: None,
                actor_cid_number: Some(actor_cid_number.clone()),
                execution_account_id: None,
                subject_cid_numbers,
                start: now,
                end,
            };
            let id = match <engingcore::Pallet<T>>::allocate_proposal_id() {
                Ok(id) => id,
                Err(err) => return TransactionOutcome::Rollback(Err(err)),
            };

            if let Err(err) =
                engingcore::limit::try_add_active_proposals::<T>(proposal.subject_keys(), id)
            {
                return TransactionOutcome::Rollback(Err(err));
            }

            // 联合提案关联全部固定治理机构,互斥锁按机构 CID 而非账户占用。 / The joint proposal is linked to all fixed governance institutions, and the mutual exclusion lock is based on institutional CID rather than account occupation.
            for subject in proposal.subject_keys() {
                if let Err(err) = <engingcore::Pallet<T>>::acquire_internal_proposal_mutex(
                    id,
                    subject,
                    InternalProposalMutexKind::Regular,
                ) {
                    return TransactionOutcome::Rollback(Err(err));
                }
            }

            // 按完整岗位主体冻结当前有效任职；同一账户担任多个岗位时各形成一张票据。 / The current valid position is frozen according to the main body of the complete position; when the same account holds multiple positions, one bill is formed for each.
            for subject in vote_plan.voter_subjects.iter() {
                let role_subject = match subject {
                    AuthorizationSubject::Institution(role_subject) => role_subject,
                    AuthorizationSubject::PersonalMultisig(_) => {
                        return TransactionOutcome::Rollback(Err(
                            engingcore::Error::<T>::InvalidVotePlan.into(),
                        ))
                    }
                };
                let voters = T::InstitutionRoleProvider::active_persons_for_role(
                    role_subject.cid_number.as_slice(),
                    role_subject.role_code.as_slice(),
                );
                if let Err(err) =
                    <engingcore::Pallet<T>>::snapshot_role_voters(id, subject.clone(), voters)
                {
                    return TransactionOutcome::Rollback(Err(err));
                }
            }
            Proposals::<T>::insert(id, proposal);
            if let Err(err) = <engingcore::Pallet<T>>::bind_vote_plan(id, vote_plan) {
                return TransactionOutcome::Rollback(Err(err));
            }
            // 联合治理协议固定使用全国人口。投票引擎只读取 identity 已维护的 / The joint governance agreement fixes the use of the national population. The voting engine only reads the maintained identity.
            // 人口数据并在本提案下生成快照；后续失败由外层事务整体回滚。 / Demographic data and generate snapshots under this proposal; subsequent failures are rolled back by the external transaction as a whole.
            match <engingcore::Pallet<T>>::create_population_snapshot(
                id,
                &PopulationScope::Country) {
                Ok(0) => {
                    return TransactionOutcome::Rollback(Err(
                        Error::<T>::CitizenEligibleTotalNotSet.into(),
                    ))
                }
                Ok(_) => {}
                Err(err) => return TransactionOutcome::Rollback(Err(err)),
            }
            if let Err(err) = <engingcore::Pallet<T>>::schedule_proposal_expiry(id, end) {
                return TransactionOutcome::Rollback(Err(err));
            }
            <engingcore::Pallet<T>>::emit_proposal_created(
                id,
                PROPOSAL_KIND_JOINT,
                STAGE_JOINT,
                end,
            );
            TransactionOutcome::Commit(Ok(id))
        })
    }

    /// 按机构岗位计票。机构内达到阈值后写入 `JointVotesByInstitution`， / Votes are counted according to the position of the institution. After reaching the threshold in the institution, write to `JointVotesByInstitution`,
    /// 全部机构票权累加判断是否全票通过(105 票)或推进至联合公投阶段。 / All institutions' votes are cumulative to judge whether to pass (105 votes) or advance to the joint referendum stage.
    pub fn do_joint_vote(
        who: T::AccountId,
        proposal_id: u128,
        cid_number: CidNumber,
        voter_role_code: RoleCode,
        approve: bool,
    ) -> DispatchResult {
        let proposal = <engingcore::Pallet<T>>::ensure_open_proposal(proposal_id)?;

        ensure!(
            proposal.kind == PROPOSAL_KIND_JOINT,
            engingcore::Error::<T>::InvalidProposalKind
        );
        ensure!(
            proposal.stage == STAGE_JOINT,
            engingcore::Error::<T>::InvalidProposalStage
        );
        ensure!(
            !JointVotesByInstitution::<T>::contains_key(proposal_id, cid_number.clone()),
            engingcore::Error::<T>::AlreadyVoted
        );
        let (institution_code, _) = institution_profile(cid_number.as_slice())
            .ok_or(engingcore::Error::<T>::InvalidInstitution)?;
        let role_subject = RoleSubject {
            cid_number: cid_number.clone(),
            role_code: voter_role_code.clone(),
        };
        let subject = AuthorizationSubject::Institution(role_subject.clone());
        ensure!(
            <engingcore::Pallet<T>>::is_subject_voter_in_snapshot(
                proposal_id,
                subject.clone(),
                &who,
            ),
            engingcore::Error::<T>::NoPermission
        );
        // 按该提案冻结的实际钱包去重，版本取自同一不可变快照，不能继承或重置旧票。 / The actual wallet frozen by the proposal is removed. The version is taken from the same immumable snapshot, and the old ticket cannot be inherited or reset.
        let person_cid = <engingcore::Pallet<T>>::resolve_snapshot_voter(proposal_id, &subject, &who)
                .ok_or(engingcore::Error::<T>::NoPermission)?;
        let ticket = InstitutionVoteTicket {
            role_subject,
            person_cid,
        };
        ensure!(
            !JointVotesByTicket::<T>::contains_key(proposal_id, &ticket),
            engingcore::Error::<T>::AlreadyVoted
        );

        JointVotesByTicket::<T>::insert(proposal_id, ticket, approve);
        let tally =
            JointInstitutionTallies::<T>::mutate(proposal_id, cid_number.clone(), |tally| {
                if approve {
                    tally.yes = tally.yes.saturating_add(1);
                } else {
                    tally.no = tally.no.saturating_add(1);
                }
                *tally
            });

        Self::deposit_event(Event::<T>::JointInstitutionTicketVoteCast {
            proposal_id,
            cid_number: cid_number.clone(),
            who,
            voter_role_code,
            approve,
        });

        let threshold = fixed_governance_pass_threshold(&institution_code)
            .ok_or(engingcore::Error::<T>::InvalidInstitution)?;
        let voters_len =
            <engingcore::Pallet<T>>::institution_ticket_count(proposal_id, cid_number.clone())
                .ok_or(engingcore::Error::<T>::InvalidInstitution)?;

        if tally.yes >= threshold {
            return Self::finalize_joint_institution_vote(proposal_id, cid_number, true);
        }
        let casted_votes = tally.yes.saturating_add(tally.no);
        let remaining_voters = voters_len.saturating_sub(casted_votes);
        if tally.yes.saturating_add(remaining_voters) < threshold {
            return Self::finalize_joint_institution_vote(proposal_id, cid_number, false);
        }

        Ok(())
    }

    fn finalize_joint_institution_vote(
        proposal_id: u128,
        cid_number: CidNumber,
        approved: bool,
    ) -> DispatchResult {
        ensure!(
            !JointVotesByInstitution::<T>::contains_key(proposal_id, cid_number.clone()),
            engingcore::Error::<T>::AlreadyVoted
        );
        let weight = institution_info(cid_number.as_slice())
            .ok_or(engingcore::Error::<T>::InvalidInstitution)?;

        JointVotesByInstitution::<T>::insert(proposal_id, cid_number.clone(), approved);

        let tally = JointTallies::<T>::mutate(proposal_id, |tally| {
            if approved {
                tally.yes = tally.yes.saturating_add(weight);
            } else {
                tally.no = tally.no.saturating_add(weight);
            }
            *tally
        });

        Self::deposit_event(Event::<T>::JointInstitutionVoteFinalized {
            proposal_id,
            cid_number,
            approved,
        });

        if approved {
            if is_joint_unanimous(tally.yes) {
                <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED)?;
                return Ok(());
            }
            if tally.yes.saturating_add(tally.no) >= JOINT_VOTE_TOTAL {
                return Self::advance_joint_to_referendum(proposal_id);
            }
            return Ok(());
        }
        Self::advance_joint_to_referendum(proposal_id)
    }

    /// 联合内部投票阶段超时结算:全票通过 → PASSED,否则进入联合公投阶段。 / Overtime settlement in the joint internal voting stage: uniminall vote → PASSED, otherwise enter the joint referendum stage.
    pub fn do_finalize_joint_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            proposal.stage == STAGE_JOINT,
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

        let tally = JointTallies::<T>::get(proposal_id);
        if is_joint_unanimous(tally.yes) {
            return <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED);
        }
        Self::advance_joint_to_referendum(proposal_id)
    }

    fn advance_joint_to_referendum(proposal_id: u128) -> DispatchResult {
        let now = <frame_system::Pallet<T>>::block_number();
        let referendum_end = now.saturating_add(Self::referendum_stage_duration());
        with_transaction(|| {
            let eligible_total =
                match <engingcore::Pallet<T>>::population_eligible_total_of(proposal_id) {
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
                        .ok_or(engingcore::Error::<T>::ProposalNotFound)?;
                    let old_end = proposal.end;
                    proposal.stage = engingcore::STAGE_REFERENDUM;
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
                <engingcore::Pallet<T>>::schedule_proposal_expiry(proposal_id, referendum_end)
            {
                return TransactionOutcome::Rollback(Err(err));
            }
            <engingcore::Pallet<T>>::release_internal_proposal_mutexes(proposal_id);

            <engingcore::Pallet<T>>::emit_proposal_advanced_to_referendum(
                proposal_id,
                referendum_end,
                eligible_total,
            );
            TransactionOutcome::Commit(Ok(()))
        })
    }
}
