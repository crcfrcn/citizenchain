//! 代表机构表决机制。 / The voting mechanism of the representative body.

pub mod sequential {
    //! 多个代表机构顺序表决的阶段推进。 / The stage of sequential voting by multiple representative bodies is advanced.

    use crate::{pallet::Config, Pallet};
    use frame_support::dispatch::DispatchResult;

    impl<T: Config> Pallet<T> {
        /// 当前机构通过后进入下一个机构；全部机构通过后进入终局或法律专属程序。 / After the current institution passes, it will enter the next institution; all institutions will enter the final or legal exclusive procedures after passing.
        pub(crate) fn advance_sequential_representative_vote(proposal_id: u128) -> DispatchResult {
            Self::advance_representative_body_or_finish(proposal_id)
        }
    }
}
pub mod single {
    //! 单个代表机构表决完成后的状态推进。 / The status of the progress after the completion of the voting of a single representative body.

    use crate::{pallet::Config, Pallet};
    use frame_support::dispatch::DispatchResult;

    impl<T: Config> Pallet<T> {
        /// 单机构路线完成后进入提案配置的终局或法律专属程序。 / After the completion of the single institution route, enter the final or legal exclusive procedure of the proposal configuration.
        pub(crate) fn finish_single_representative_vote(proposal_id: u128) -> DispatchResult {
            Self::finish_representative_route(proposal_id)
        }
    }
}
pub mod tally {
    //! 代表表决计票入口。 / The entrance to vote on behalf of the vote.

    pub use crate::rules::{representative_decided, representative_final_passed};
}
use crate::*;
use voteengine::InstitutionRoleProvider as _;

impl<T: Config> Pallet<T> {
    pub(crate) fn stage_duration() -> frame_system::pallet_prelude::BlockNumberFor<T> {
        use sp_runtime::traits::SaturatedConversion;
        (VOTING_DURATION_BLOCKS as u64).saturated_into()
    }

    /// 机构码只允许由 CID 解析，调用载荷不得另带一份可冲突的身份字段。 / The institutional code is only allowed to be parsed by CID, and the call load must not have a conflicting identity field.
    pub(crate) fn institution_code_for_cid(
        cid_number: &voteengine::types::CidNumber,
    ) -> Result<InstitutionCode, DispatchError> {
        let text = core::str::from_utf8(cid_number.as_slice())
            .map_err(|_| Error::<T>::InvalidInstitutionCid)?;
        voteengine::types::institution_code_from_cid_number(text)
            .ok_or_else(|| Error::<T>::InvalidInstitutionCid.into())
    }

    /// 特别案人口作用域只由发起机构 CID 推导，调用载荷不得再携带第二份 scope。 / The population scope of the special case is only derived by the initiating agency CID, and the call load may not carry a second scope.
    pub(crate) fn population_scope_for_actor(
        actor_code: InstitutionCode,
        actor_cid_number: &voteengine::types::CidNumber,
    ) -> Result<PopulationScope, DispatchError> {
        match actor_code {
            code if code == *b"NRP\0" || code == *b"NED\0" => Ok(PopulationScope::Country),
            code if code == *b"PRP\0" => {
                let (province_code, _) =
                    genesis::cid::number::cid_scope_codes(actor_cid_number.as_slice())
                        .map_err(|_| Error::<T>::InvalidInstitutionCid)?;
                let province_code = province_code
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidInstitutionCid)?;
                Ok(PopulationScope::Province(province_code))
            }
            code if code == *b"CSLF" || code == *b"CEDU" || code == *b"CLEG" => {
                let (province_code, city_code) =
                    genesis::cid::number::cid_scope_codes(actor_cid_number.as_slice())
                        .map_err(|_| Error::<T>::InvalidInstitutionCid)?;
                let province_code = province_code
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidInstitutionCid)?;
                let city_code = city_code
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidInstitutionCid)?;
                Ok(PopulationScope::City(province_code, city_code))
            }
            _ => Err(Error::<T>::InvalidInstitutionCid.into()),
        }
    }

    pub(crate) fn resolve_subject_cid_numbers(
        actor_cid_number: &voteengine::types::CidNumber,
        route: &RepresentativeRoute,
        additional_subjects: ProposalSubjectCidNumbers,
        additional_institutions: &[crate::types::RepresentativeBody],
    ) -> Result<ProposalSubjectCidNumbers, DispatchError> {
        let mut raw: sp_runtime::sp_std::vec::Vec<sp_runtime::sp_std::vec::Vec<u8>> =
            additional_subjects
                .into_iter()
                .map(|cid| cid.into_inner())
                .collect();
        raw.push(actor_cid_number.to_vec());
        for body in route.bodies() {
            raw.push(body.cid_number.to_vec());
        }
        for subject in additional_institutions {
            raw.push(subject.cid_number.to_vec());
        }
        <voteengine::Pallet<T>>::bound_subject_cid_numbers(raw)
    }

    /// 校验路线并返回首个表决机构。路线中的机构不得重复。 / Check the route and return to the first voting body. The institutions in the route must not be repeated.
    pub(crate) fn validate_representative_route(
        route: &RepresentativeRoute,
    ) -> Result<(InstitutionCode, crate::types::RepresentativeBody), DispatchError> {
        let bodies = route.bodies();
        ensure!(!bodies.is_empty(), Error::<T>::InvalidRepresentativeRoute);
        match route {
            RepresentativeRoute::Single(_) => {}
            RepresentativeRoute::Sequential(sequence) => ensure!(
                sequence.len() >= 2 && sequence.len() <= MAX_REPRESENTATIVE_BODIES as usize,
                Error::<T>::InvalidRepresentativeRoute
            ),
        }
        for (index, body) in bodies.iter().enumerate() {
            ensure!(
                !bodies[..index].iter().any(|existing| existing == body),
                Error::<T>::InvalidRepresentativeRoute
            );
        }
        for body in &bodies {
            Self::institution_code_for_cid(&body.cid_number)?;
        }
        let first_body = bodies[0].clone();
        Ok((
            Self::institution_code_for_cid(&first_body.cid_number)?,
            first_body,
        ))
    }
}

impl<T: Config> Pallet<T> {
    /// 创建通用代表机构表决提案。业务模块只提供路线、门槛、受影响主体和 owner 数据。 / Create a general representative body to vote on the proposal. The business module only provides route, threshold, affected subject and owner data.
    #[allow(clippy::too_many_arguments)]
    pub fn do_create_representative_proposal(
        who: T::AccountId,
        actor_cid_number: voteengine::types::CidNumber,
        vote_plan: VotePlanOf<T::AccountId>,
        route: RepresentativeRoute,
        rule: RepresentativeVoteRule,
        procedure: VoteProcedure,
        additional_subjects: ProposalSubjectCidNumbers,
        legislation_meta: Option<pallet::LegislationMeta>,
    ) -> Result<u128, DispatchError> {
        let (first_code, _first_body) = Self::validate_representative_route(&route)?;
        let actor_code = Self::institution_code_for_cid(&actor_cid_number)?;
        ensure!(
            vote_plan.voting_engine == voteengine::VotingEngineKind::Legislate,
            voteengine::Error::<T>::InvalidVotePlan
        );
        let proposer_role = match &vote_plan.proposer_subject {
            AuthorizationSubject::Institution(subject) => subject,
            AuthorizationSubject::PersonalMultisig(_) => {
                return Err(voteengine::Error::<T>::InvalidVotePlan.into())
            }
        };
        ensure!(
            proposer_role.cid_number == actor_cid_number
                && T::InstitutionRoleProvider::is_active_assignment(
                    actor_cid_number.as_slice(),
                    &who,
                    proposer_role.role_code.as_slice(),
                ),
            voteengine::Error::<T>::NoPermission
        );
        ensure!(
            !(procedure == VoteProcedure::RepresentativeOnly
                && rule == RepresentativeVoteRule::Special),
            Error::<T>::InvalidRepresentativeRule
        );
        ensure!(
            (procedure == VoteProcedure::Legislation) == legislation_meta.is_some(),
            Error::<T>::ProposalMetaMissing
        );

        let mut additional_institutions = sp_runtime::sp_std::vec::Vec::new();
        if let Some(meta) = legislation_meta.as_ref() {
            if let Some(executive) = meta.executive.as_ref() {
                ensure!(
                    executive.cid_number.as_slice()
                        != entitybase::institution::presidential_office_cid()
                        || entitybase::roles::is_presidential_role(
                            &executive.cid_number, &executive.role_code,
                        ),
                    voteengine::Error::<T>::InvalidVotePlan
                );
                additional_institutions.push(executive.clone());
            }
            additional_institutions.extend(meta.override_signers.iter().cloned());
            additional_institutions.extend(meta.guard.iter().cloned());
        }
        let mut expected_voters = route
            .bodies()
            .into_iter()
            .map(AuthorizationSubject::Institution)
            .collect::<sp_runtime::sp_std::vec::Vec<_>>();
        expected_voters.extend(
            additional_institutions
                .iter()
                .filter(|role| role.cid_number.as_slice()
                    != entitybase::institution::presidential_office_cid())
                .cloned()
                .map(AuthorizationSubject::Institution),
        );
        for (index, subject) in expected_voters.iter().enumerate() {
            ensure!(
                !expected_voters[..index].contains(subject),
                voteengine::Error::<T>::InvalidVotePlan
            );
        }
        ensure!(
            expected_voters.len() == vote_plan.voter_subjects.len()
                && expected_voters
                    .iter()
                    .all(|subject| vote_plan.voter_subjects.contains(subject)),
            voteengine::Error::<T>::InvalidVotePlan
        );
        let subject_cid_numbers = Self::resolve_subject_cid_numbers(
            &actor_cid_number,
            &route,
            additional_subjects,
            &additional_institutions,
        )?;

        let population_scope = if rule == RepresentativeVoteRule::Special {
            Some(Self::population_scope_for_actor(
                actor_code,
                &actor_cid_number,
            )?)
        } else {
            None
        };
        let now = <frame_system::Pallet<T>>::block_number();
        let end = now.saturating_add(Self::stage_duration());

        with_transaction(|| {
            let proposal = Proposal {
                kind: PROPOSAL_KIND_LEGISLATION,
                stage: STAGE_LEG_REPRESENTATIVE,
                status: STATUS_VOTING,
                internal_code: Some(first_code),
                actor_cid_number: Some(actor_cid_number),
                execution_account_id: None,
                subject_cid_numbers,
                start: now,
                end,
            };
            let id = match <voteengine::Pallet<T>>::allocate_proposal_id() {
                Ok(id) => id,
                Err(err) => return TransactionOutcome::Rollback(Err(err)),
            };
            if let Err(err) =
                voteengine::limit::try_add_active_proposals::<T>(proposal.subject_keys(), id)
            {
                return TransactionOutcome::Rollback(Err(err));
            }
            // 立法提案可能关联多机构,互斥锁以所有关联 CID 为主体占用。 / Legislative proposals may be associated with multiple institutions, and the mutually exclusive lock is occupied by all associated CIDs.
            for subject in proposal.subject_keys() {
                if let Err(err) = <voteengine::Pallet<T>>::acquire_internal_proposal_mutex(
                    id,
                    subject,
                    InternalProposalMutexKind::Regular,
                ) {
                    return TransactionOutcome::Rollback(Err(err));
                }
            }
            // 所有代表、签署和护宪岗位都在建案时冻结；后续换届不得改写既有资格。 / All representative, signatory and constitutional protection positions are frozen at the time of drafting the case; subsequent replacements shall not be rewritten and qualified.
            for subject in vote_plan.voter_subjects.iter() {
                let role_subject = match subject {
                    AuthorizationSubject::Institution(role_subject) => role_subject,
                    AuthorizationSubject::PersonalMultisig(_) => {
                        return TransactionOutcome::Rollback(Err(
                            voteengine::Error::<T>::InvalidVotePlan.into(),
                        ))
                    }
                };
                let voters = T::InstitutionRoleProvider::active_persons_for_role(
                    role_subject.cid_number.as_slice(),
                    role_subject.role_code.as_slice(),
                );
                if legislation_meta
                    .as_ref()
                    .and_then(|meta| meta.guard.as_ref())
                    == Some(role_subject)
                {
                    // 护宪终审是固定七人制；人数错误或账户重复必须在建案冻结资格时失败。 / The final trial of the constitutional protection is a fixed seven-person system; if the number of people is wrong or the account is duplicated, the qualification must fail when the case is frozen.
                    let unique = voters
                        .iter()
                        .enumerate()
                        .all(|(index, voter)| !voters[..index].contains(voter));
                    if voters.len() != CONSTITUTION_GUARD_MEMBERS as usize || !unique {
                        return TransactionOutcome::Rollback(Err(
                            Error::<T>::InvalidGuardMembersLen.into(),
                        ));
                    }
                }
                if let Err(err) =
                    <voteengine::Pallet<T>>::snapshot_role_voters(id, subject.clone(), voters)
                {
                    return TransactionOutcome::Rollback(Err(err));
                }
            }
            pallet::RepresentativeMetas::<T>::insert(
                id,
                pallet::RepresentativeMeta {
                    route,
                    current_body: 0,
                    rule,
                    procedure,
                },
            );
            if let Some(meta) = legislation_meta {
                pallet::LegislationMetas::<T>::insert(id, meta);
            }
            Proposals::<T>::insert(id, proposal);
            if let Err(err) = <voteengine::Pallet<T>>::bind_vote_plan(id, vote_plan) {
                return TransactionOutcome::Rollback(Err(err));
            }
            // 只有特别案创建人口快照。投票引擎读取 identity 人口数据后 / Only special cases create population snapshots. After the voting engine reads the identity population data
            // 在本 proposal_id 下生成快照，后续失败由外层事务整体回滚。 / Generate a snapshot under this proposal_id, and the subsequent failure will be rolled back by the external transaction as a whole.
            if let Some(scope) = population_scope.as_ref() {
                match <voteengine::Pallet<T>>::create_population_snapshot(id, scope) {
                    Ok(0) => {
                        return TransactionOutcome::Rollback(Err(
                            Error::<T>::CitizenEligibleTotalNotSet.into(),
                        ))
                    }
                    Ok(_) => {}
                    Err(err) => return TransactionOutcome::Rollback(Err(err)),
                }
            }
            if let Err(err) = <voteengine::Pallet<T>>::schedule_proposal_expiry(id, end) {
                return TransactionOutcome::Rollback(Err(err));
            }
            voteengine::Pallet::<T>::begin_institution_publication(id, end);
            <voteengine::Pallet<T>>::emit_proposal_created(
                id,
                PROPOSAL_KIND_LEGISLATION,
                STAGE_LEG_REPRESENTATIVE,
                end,
            );
            Self::deposit_event(pallet::Event::<T>::RepresentativeProposalCreated {
                proposal_id: id,
                rule,
                bodies: pallet::RepresentativeMetas::<T>::get(id)
                    .map(|meta| meta.route.len() as u32)
                    .unwrap_or_default(),
                procedure,
            });
            TransactionOutcome::Commit(Ok(id))
        })
    }

    /// 对当前代表机构投票；同一账户可在不同机构阶段分别依法投票。 / Vote on the current representative agency; the same account can vote according to the law at different stages of the institution.
    pub fn do_cast_representative_vote(
        who: T::AccountId,
        proposal_id: u128,
        voter_role_code: voteengine::types::RoleCode,
        approve: bool,
    ) -> DispatchResult {
        let proposal = <voteengine::Pallet<T>>::ensure_open_proposal(proposal_id)?;
        ensure!(
            proposal.kind == PROPOSAL_KIND_LEGISLATION,
            voteengine::Error::<T>::InvalidProposalKind
        );
        ensure!(
            proposal.stage == STAGE_LEG_REPRESENTATIVE,
            voteengine::Error::<T>::InvalidProposalStage
        );
        let meta = pallet::RepresentativeMetas::<T>::get(proposal_id)
            .ok_or(Error::<T>::ProposalMetaMissing)?;
        let representative_body = meta
            .route
            .body(meta.current_body)
            .ok_or(Error::<T>::InvalidRepresentativeRoute)?;
        ensure!(
            representative_body.role_code == voter_role_code,
            voteengine::Error::<T>::NoPermission
        );
        let representative_subject = AuthorizationSubject::Institution(representative_body.clone());
        // 按该提案冻结的实际钱包去重，版本取自同一不可变快照，不能继承或重置旧票。 / The actual wallet frozen by the proposal is removed. The version is taken from the same immumable snapshot, and the old ticket cannot be inherited or reset.
        let person_cid =
            <voteengine::Pallet<T>>::resolve_snapshot_voter(
            proposal_id,
            &representative_subject,
            &who,
        )
        .ok_or(voteengine::Error::<T>::NoPermission)?;
        let ticket = voteengine::types::InstitutionVoteTicket {
            role_subject: representative_body,
            person_cid,
        };
        let vote_key = (meta.current_body, ticket);
        ensure!(
            !pallet::RepresentativeVotesByTicket::<T>::contains_key(proposal_id, &vote_key),
            voteengine::Error::<T>::AlreadyVoted
        );
        ensure!(
            <voteengine::Pallet<T>>::is_subject_voter_in_snapshot(
                proposal_id,
                representative_subject.clone(),
                &who,
            ),
            voteengine::Error::<T>::NoPermission
        );

        pallet::RepresentativeVotesByTicket::<T>::insert(proposal_id, vote_key, approve);
        let tally =
            pallet::RepresentativeTallies::<T>::mutate(proposal_id, meta.current_body, |t| {
                if approve {
                    t.yes = t.yes.saturating_add(1);
                } else {
                    t.no = t.no.saturating_add(1);
                }
                *t
            });
        Self::deposit_event(pallet::Event::<T>::RepresentativeVoteCast {
            proposal_id,
            body_index: meta.current_body,
            who,
            voter_role_code,
            approve,
        });

        let voters_len =
            <voteengine::Pallet<T>>::subject_voters_len(proposal_id, representative_subject)
                .ok_or(voteengine::Error::<T>::MissingVoterSnapshot)?;
        match representative_decided(meta.rule, voters_len, tally.yes, tally.no) {
            Some(true) => match meta.route {
                RepresentativeRoute::Single(_) => {
                    Self::finish_single_representative_vote(proposal_id)
                }
                RepresentativeRoute::Sequential(_) => {
                    Self::advance_sequential_representative_vote(proposal_id)
                }
            },
            Some(false) => {
                <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
            }
            None => Ok(()),
        }
    }

    /// 顺序路线推进至下一个代表机构；全部完成后进入配置的后续程序。 / The sequential route is advanced to the next representative body; after all of them are completed, enter the follow-up procedures of the configuration.
    pub(crate) fn advance_representative_body_or_finish(proposal_id: u128) -> DispatchResult {
        let meta = pallet::RepresentativeMetas::<T>::get(proposal_id)
            .ok_or(Error::<T>::ProposalMetaMissing)?;
        let next = meta.current_body.saturating_add(1);
        if (next as usize) < meta.route.len() {
            let next_body = meta
                .route
                .body(next)
                .ok_or(Error::<T>::InvalidRepresentativeRoute)?;
            let next_code = Self::institution_code_for_cid(&next_body.cid_number)?;
            let now = <frame_system::Pallet<T>>::block_number();
            let end = now.saturating_add(Self::stage_duration());
            with_transaction(|| {
                // 各机构计票按 body_index 永久隔离到提案清理，不删除前一阶段审计记录。 / Each institution shall be permanently quarantined according to the body_index until the proposal is cleared, and the audit records of the previous stage will not be deleted.
                pallet::RepresentativeMetas::<T>::mutate(proposal_id, |maybe| {
                    if let Some(m) = maybe {
                        m.current_body = next;
                    }
                });
                let old_end =
                    match Proposals::<T>::try_mutate(
                        proposal_id,
                        |maybe| -> Result<
                            frame_system::pallet_prelude::BlockNumberFor<T>,
                            DispatchError,
                        > {
                            let p = maybe
                                .as_mut()
                                .ok_or(voteengine::Error::<T>::ProposalNotFound)?;
                            let old = p.end;
                            p.internal_code = Some(next_code);
                            p.start = now;
                            p.end = end;
                            Ok(old)
                        },
                    ) {
                        Ok(v) => v,
                        Err(err) => return TransactionOutcome::Rollback(Err(err)),
                    };
                let old_expiry = old_end.saturating_add(One::one());
                ProposalsByExpiry::<T>::mutate(old_expiry, |ids| ids.retain(|&i| i != proposal_id));
                if let Err(err) =
                    <voteengine::Pallet<T>>::schedule_proposal_expiry(proposal_id, end)
                {
                    return TransactionOutcome::Rollback(Err(err));
                }
                voteengine::Pallet::<T>::update_institution_vote_end(proposal_id, end);
                Self::deposit_event(pallet::Event::<T>::RepresentativeBodyAdvanced {
                    proposal_id,
                    next_body: next,
                });
                TransactionOutcome::Commit(Ok(()))
            })
        } else {
            Self::finish_representative_route(proposal_id)
        }
    }

    /// 所有代表机构通过后按强类型程序进入终局或法律专属阶段。 / After passing, all representative institutions enter the final or legal exclusive stage according to the strong type procedure.
    pub(crate) fn finish_representative_route(proposal_id: u128) -> DispatchResult {
        let meta = pallet::RepresentativeMetas::<T>::get(proposal_id)
            .ok_or(Error::<T>::ProposalMetaMissing)?;
        match meta.procedure {
            VoteProcedure::RepresentativeOnly => {
                <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED)
            }
            VoteProcedure::Legislation if meta.rule == RepresentativeVoteRule::Special => {
                Self::advance_to_referendum(proposal_id)
            }
            VoteProcedure::Legislation => Self::advance_to_sign(proposal_id),
        }
    }
}

impl<T: Config> Pallet<T> {
    /// 当前代表机构阶段超时结算：按强类型门槛计票，通过则推进，否则否决。 / The current timeout settlement of the representative institution stage: counting votes according to the strong type threshold, and if it is passed, it will be promoted, otherwise it will be rejected.
    pub fn do_finalize_representative_timeout(
        proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            proposal.stage == STAGE_LEG_REPRESENTATIVE,
            voteengine::Error::<T>::InvalidProposalStage
        );
        ensure!(
            proposal.status == STATUS_VOTING,
            voteengine::Error::<T>::ProposalAlreadyFinalized
        );
        ensure!(
            <frame_system::Pallet<T>>::block_number() > proposal.end,
            voteengine::Error::<T>::VoteNotExpired
        );
        let meta = pallet::RepresentativeMetas::<T>::get(proposal_id)
            .ok_or(Error::<T>::ProposalMetaMissing)?;
        let representative_body = meta
            .route
            .body(meta.current_body)
            .ok_or(Error::<T>::InvalidRepresentativeRoute)?;
        let representative_subject = AuthorizationSubject::Institution(representative_body);
        let voters_len =
            <voteengine::Pallet<T>>::subject_voters_len(proposal_id, representative_subject)
                .ok_or(voteengine::Error::<T>::MissingVoterSnapshot)?;
        let tally = pallet::RepresentativeTallies::<T>::get(proposal_id, meta.current_body);
        if representative_final_passed(meta.rule, voters_len, tally.yes, tally.no) {
            match meta.route {
                RepresentativeRoute::Single(_) => {
                    Self::finish_single_representative_vote(proposal_id)
                }
                RepresentativeRoute::Sequential(_) => {
                    Self::advance_sequential_representative_vote(proposal_id)
                }
            }
        } else {
            <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
        }
    }
}
