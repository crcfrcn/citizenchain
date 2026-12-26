//! 法律专属表决生效程序。 / The effective procedure of the exclusive voting of the law.

pub mod guard {
    //! 执行修宪护宪大法官终审投票及阶段推进。 / Implement the final vote and stage promotion of the constitutional justice of constitutional amendment.

    /// 护宪终审达到法定多数。 / The constitutional protection reached the legal majority in the final judgment.

    pub(crate) fn decided(approve_or_reject: usize) -> bool {
        approve_or_reject >= genesis::constitution::CONSTITUTION_GUARD_APPROVAL_THRESHOLD as usize
    }
    use crate::*;

    impl<T: Config> Pallet<T> {
        /// 成功终态统一出口:修宪(needs_guard)→ 进护宪大法官终审;否则直接 PASSED。 / Successful final unified export: constitutional amendment (needs_guard) → enter the constitutional protection judge for the final judgment; otherwise directly PASSED.
        pub(crate) fn finalize_or_guard(proposal_id: u128, needs_guard: bool) -> DispatchResult {
            if needs_guard {
                Self::advance_to_guard(proposal_id)
            } else {
                <voteengine::Pallet<T>>::set_status_and_emit(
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
                Proposals::<T>::get(proposal_id).ok_or(voteengine::Error::<T>::ProposalNotFound)?;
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
            let members_len = <voteengine::Pallet<T>>::subject_voters_len(
                proposal_id,
                authorization_subject.clone(),
            )
            .ok_or(Error::<T>::InvalidGuardMembersLen)?;
            ensure!(
                members_len == CONSTITUTION_GUARD_MEMBERS,
                Error::<T>::InvalidGuardMembersLen
            );
            let person_cid = <voteengine::Pallet<T>>::resolve_snapshot_voter(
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
                <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_PASSED)
            } else if crate::legislation::guard::decided(no) {
                // 4 名及以上反对 → 已不可能达到 4 名赞成,否决。 / 4 or more people against → It is impossible to reach 4 people in favor, veto.
                <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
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
                voteengine::Error::<T>::InvalidProposalStage
            );
            ensure!(
                proposal.status == STATUS_VOTING,
                voteengine::Error::<T>::ProposalAlreadyFinalized
            );
            ensure!(
                crate::legislation::signing::is_expired(
                    <frame_system::Pallet<T>>::block_number(),
                    proposal.end,
                ),
                voteengine::Error::<T>::VoteNotExpired
            );
            <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
        }
    }
}
pub mod referendum {
    //! 公投数学判定统一委托 constitution 单源。 / The unified entrustment of the constitution in the mathematical judgment of the referendum.

    pub(crate) fn passed(eligible: u64, yes: u64, no: u64) -> bool {
        genesis::constitution::referendum_passed(eligible, yes, no)
    }
    use crate::*;

    impl<T: Config> Pallet<T> {
        /// 内部全过 → 推进至强制公投阶段(对标 joint advance_to_referendum)。 / Internal all passed → advance to the mandatory referendum stage (consecion joint advance_to_referendum).
        pub(crate) fn advance_to_referendum(proposal_id: u128) -> DispatchResult {
            let now = <frame_system::Pallet<T>>::block_number();
            let end = now.saturating_add(Self::stage_duration());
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
                        let p = maybe
                            .as_mut()
                            .ok_or(voteengine::Error::<T>::ProposalNotFound)?;
                        let old = p.end;
                        p.stage = STAGE_LEG_REFERENDUM;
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
                if let Err(err) = <voteengine::Pallet<T>>::schedule_proposal_expiry(proposal_id, end)
                {
                    return TransactionOutcome::Rollback(Err(err));
                }
                <voteengine::Pallet<T>>::release_internal_proposal_mutexes(proposal_id);
                <voteengine::Pallet<T>>::hand_off_publication_to_referendum(proposal_id);
                <voteengine::Pallet<T>>::emit_proposal_advanced_to_referendum(
                    proposal_id,
                    end,
                    eligible_total,
                );
                Self::deposit_event(pallet::Event::<T>::LegislationAdvancedToReferendum {
                    proposal_id,
                    eligible_total,
                });
                TransactionOutcome::Commit(Ok(()))
            })
        }
    }

    impl<T: Config> Pallet<T> {
        /// 公投投票：读取快照时完整公民主体并按永久 CID 去重（期满计票）。 / Referendum voting: When reading the snapshot, complete the citizen subject and de-weight it according to the permanent CID (counting votes at the expiration of the term).
        pub fn do_cast_referendum_vote(
            who: T::AccountId,
            proposal_id: u128,
            approve: bool,
        ) -> DispatchResult {
            let proposal = <voteengine::Pallet<T>>::ensure_open_proposal(proposal_id)?;
            ensure!(
                proposal.kind == PROPOSAL_KIND_LEGISLATION,
                voteengine::Error::<T>::InvalidProposalKind
            );
            ensure!(
                proposal.stage == STAGE_LEG_REFERENDUM,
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
                !pallet::LegReferendumVotesByCid::<T>::contains_key(proposal_id, &voter_cid_number,),
                voteengine::Error::<T>::AlreadyVoted
            );
            let current_tally = pallet::LegReferendumTally::<T>::get(proposal_id);
            ensure!(
                current_tally.yes.saturating_add(current_tally.no) < eligible_total,
                Error::<T>::ReferendumSnapshotExhausted
            );

            pallet::LegReferendumVotesByCid::<T>::insert(
                proposal_id,
                voter_cid_number,
                voteengine::CitizenReferendumTicket {
                    voter_subject: voter_subject.clone(),
                    approve,
                },
            );
            pallet::LegReferendumTally::<T>::mutate(proposal_id, |t| {
                if approve {
                    t.yes = t.yes.saturating_add(1);
                } else {
                    t.no = t.no.saturating_add(1);
                }
            });
            Self::deposit_event(pallet::Event::<T>::LegislationReferendumVoteCast {
                proposal_id,
                voter_subject,
                approve,
            });
            Ok(())
        }

        /// 公投阶段超时结算:按宪法 ≥70% 参与 + ≥70% 赞成判定。 / Overtime settlement in the referendum stage: according to the constitution ≥70% participation + ≥70% in favor.
        pub fn do_finalize_referendum_timeout(
            proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
            proposal_id: u128,
        ) -> DispatchResult {
            ensure!(
                proposal.stage == STAGE_LEG_REFERENDUM,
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
            let tally = pallet::LegReferendumTally::<T>::get(proposal_id);
            let eligible_total = <voteengine::Pallet<T>>::population_eligible_total_of(proposal_id)
                .ok_or(Error::<T>::CitizenEligibleTotalNotSet)?;
            if crate::legislation::referendum::passed(eligible_total, tally.yes, tally.no) {
                // 公投通过:修宪(特别案)转护宪大法官终审,否则直接生效。 / The referendum is passed: the constitutional amendment (special case) shall be transferred to the constitutional justice for final judgment, otherwise it will take effect directly.
                let meta = pallet::LegislationMetas::<T>::get(proposal_id)
                    .ok_or(Error::<T>::ProposalMetaMissing)?;
                Self::finalize_or_guard(proposal_id, meta.needs_guard)
            } else {
                <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
            }
        }
    }
}
pub mod signing {
    //! 处理法律行政签署、三人共同签署和超时规则。 / Deal with legal administrative signing, three-person joint signing and timeout rules.

    /// 超时入口只允许在截止区块之后执行。 / The timeout entrance is only allowed to be executed after the cut-off block.

    pub(crate) fn is_expired<BlockNumber: PartialOrd>(now: BlockNumber, end: BlockNumber) -> bool {
        now > end
    }

    /// 三人会签必须三人全部批准。 / All three people must approve the signature.
    pub(crate) fn override_approved(approvals: usize) -> bool {
        approvals >= 3
    }
    use crate::*;
    use voteengine::InstitutionRoleProvider as _;

    impl<T: Config> Pallet<T> {
        /// 行政签署：只认建案时冻结的行政机构 LR 岗位任职。 / Administrative signature: Only the LR position of the administrative agency frozen at the time of the establishment of the case is recognized.
        pub fn do_executive_sign(who: T::AccountId, proposal_id: u128, approve: bool) -> DispatchResult {
            let proposal =
                Proposals::<T>::get(proposal_id).ok_or(voteengine::Error::<T>::ProposalNotFound)?;
            ensure!(
                proposal.status == STATUS_VOTING,
                Error::<T>::NotInExpectedStage
            );
            ensure!(
                matches!(proposal.stage, STAGE_LEG_SIGN | voteengine::types::STAGE_LEG_WAIT_PRESIDENT),
                Error::<T>::NotInExpectedStage
            );
            let meta = pallet::LegislationMetas::<T>::get(proposal_id)
                .ok_or(Error::<T>::ProposalMetaMissing)?;
            let executive = meta.executive.ok_or(Error::<T>::NotLegalRepresentative)?;
            let authorized = if Self::presidential_office(&executive) {
                Self::current_president(&executive).is_some()
                    && T::InstitutionRoleProvider::is_active_assignment(
                        &executive.cid_number,
                        &who,
                        entitybase::roles::ROLE_CODE_PRESIDENT,
                    )
            } else {
                proposal.stage == STAGE_LEG_SIGN
                    && <voteengine::Pallet<T>>::is_subject_voter_in_snapshot(
                        proposal_id,
                        AuthorizationSubject::Institution(executive),
                        &who,
                    )
            };
            ensure!(authorized, Error::<T>::NotLegalRepresentative);
            Self::deposit_event(pallet::Event::<T>::LegislationExecutiveSigned {
                proposal_id,
                who,
                approve,
            });
            if approve {
                Self::finalize_or_guard(proposal_id, meta.needs_guard)
            } else if !meta.override_signers.is_empty() {
                // 省行政区/国家:否决 → 退回三人会签救济。 / Provincial administrative district/country: veto → return three people to sign relief.
                Self::advance_to_override(proposal_id)
            } else {
                // 市行政区:无救济,否决即否决。 / Municipal administrative district: no relief, veto is veto.
                <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
            }
        }

        /// 三人会签:院长/参议长/众议长各一票,任一否决=否决,集齐 3 个不同身份赞成=生效。 / Three people will sign: one vote each for the President/President/President of the House of Representatives, any veto = veto, gather 3 different identities in favor = take effect.
        pub fn do_override_sign(who: T::AccountId, proposal_id: u128, approve: bool) -> DispatchResult {
            let proposal =
                Proposals::<T>::get(proposal_id).ok_or(voteengine::Error::<T>::ProposalNotFound)?;
            ensure!(
                proposal.status == STATUS_VOTING,
                Error::<T>::NotInExpectedStage
            );
            ensure!(
                proposal.stage == STAGE_LEG_OVERRIDE,
                Error::<T>::NotInExpectedStage
            );
            let meta = pallet::LegislationMetas::<T>::get(proposal_id)
                .ok_or(Error::<T>::ProposalMetaMissing)?;
            let person_cid = meta.override_signers.iter().find_map(|role| {
                <voteengine::Pallet<T>>::resolve_snapshot_voter(
                    proposal_id,
                    &AuthorizationSubject::Institution(role.clone()),
                    &who,
                )
            }).ok_or(Error::<T>::NotOverrideSigner)?;
            let mut signs = pallet::LegOverrideSigns::<T>::get(proposal_id);
            ensure!(
                !signs.iter().any(|(s, _)| s == &person_cid),
                Error::<T>::AlreadySigned
            );
            Self::deposit_event(pallet::Event::<T>::LegislationOverrideSigned {
                proposal_id,
                who: who.clone(),
                approve,
            });
            if !approve {
                // 任一否决即否决。 / Any veto is a veto.
                return <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED);
            }
            signs
                .try_push((person_cid, true))
                .map_err(|_| Error::<T>::AlreadySigned)?;
            let approvals = signs.iter().filter(|(_, a)| *a).count();
            pallet::LegOverrideSigns::<T>::insert(proposal_id, signs);
            // 三人(院长+参议长+众议长)全批准 → 生效(修宪则转护宪终审)。 / All three people (President + Speaker of the House of Representatives + Speaker of the House of Representatives) approved → take effect (if the constitutional amendment is transferred to the final judgment of the constitutional protection).
            if crate::legislation::signing::override_approved(approvals) {
                Self::finalize_or_guard(proposal_id, meta.needs_guard)
            } else {
                Ok(())
            }
        }

        /// 行政签署阶段超时:市行政区(无 legislature)= 视为通过;省行政区/国家 = 退回三人会签。 / Timeout of the administrative signing stage: municipal administrative district (no legislature) = deemed to be passed; provincial administrative district/state = returned to the three-person meeting.
        pub fn do_finalize_sign_timeout(
            proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
            proposal_id: u128,
        ) -> DispatchResult {
            ensure!(
                matches!(proposal.stage, STAGE_LEG_SIGN | voteengine::types::STAGE_LEG_WAIT_PRESIDENT),
                voteengine::Error::<T>::InvalidProposalStage
            );
            ensure!(
                proposal.status == STATUS_VOTING,
                voteengine::Error::<T>::ProposalAlreadyFinalized
            );
            ensure!(
                crate::legislation::signing::is_expired(
                    <frame_system::Pallet<T>>::block_number(),
                    proposal.end,
                ),
                voteengine::Error::<T>::VoteNotExpired
            );
            let meta = pallet::LegislationMetas::<T>::get(proposal_id)
                .ok_or(Error::<T>::ProposalMetaMissing)?;
            if let Some(office) = meta.executive.as_ref().filter(|role| Self::presidential_office(role)) {
                let president = Self::current_president(office);
                if president.is_none()
                    || proposal.stage == voteengine::types::STAGE_LEG_WAIT_PRESIDENT
                    || president != pallet::PresidentialSigners::<T>::get(proposal_id)
                {
                    return Self::open_presidential_signing(proposal_id, office);
                }
            }
            if !meta.override_signers.is_empty() {
                Self::advance_to_override(proposal_id)
            } else {
                Self::finalize_or_guard(proposal_id, meta.needs_guard)
            }
        }

        /// 三人会签阶段超时:法案否决。 / The three-person signing stage timed out: the bill was vetoed.
        pub fn do_finalize_override_timeout(
            proposal: &Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
            proposal_id: u128,
        ) -> DispatchResult {
            ensure!(
                proposal.stage == STAGE_LEG_OVERRIDE,
                voteengine::Error::<T>::InvalidProposalStage
            );
            ensure!(
                proposal.status == STATUS_VOTING,
                voteengine::Error::<T>::ProposalAlreadyFinalized
            );
            ensure!(
                crate::legislation::signing::is_expired(
                    <frame_system::Pallet<T>>::block_number(),
                    proposal.end,
                ),
                voteengine::Error::<T>::VoteNotExpired
            );
            <voteengine::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
        }
    }
}
