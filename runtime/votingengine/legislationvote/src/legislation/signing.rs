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
use engingcore::InstitutionRoleProvider as _;

impl<T: Config> Pallet<T> {
    /// 行政签署：只认建案时冻结的行政机构 LR 岗位任职。 / Administrative signature: Only the LR position of the administrative agency frozen at the time of the establishment of the case is recognized.
    pub fn do_executive_sign(who: T::AccountId, proposal_id: u128, approve: bool) -> DispatchResult {
        let proposal =
            Proposals::<T>::get(proposal_id).ok_or(engingcore::Error::<T>::ProposalNotFound)?;
        ensure!(
            proposal.status == STATUS_VOTING,
            Error::<T>::NotInExpectedStage
        );
        ensure!(
            matches!(proposal.stage, STAGE_LEG_SIGN | engingcore::types::STAGE_LEG_WAIT_PRESIDENT),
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
                    primitives::institution_constraints::ROLE_CODE_PRESIDENT,
                )
        } else {
            proposal.stage == STAGE_LEG_SIGN
                && <engingcore::Pallet<T>>::is_subject_voter_in_snapshot(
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
            <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED)
        }
    }

    /// 三人会签:院长/参议长/众议长各一票,任一否决=否决,集齐 3 个不同身份赞成=生效。 / Three people will sign: one vote each for the President/President/President of the House of Representatives, any veto = veto, gather 3 different identities in favor = take effect.
    pub fn do_override_sign(who: T::AccountId, proposal_id: u128, approve: bool) -> DispatchResult {
        let proposal =
            Proposals::<T>::get(proposal_id).ok_or(engingcore::Error::<T>::ProposalNotFound)?;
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
            <engingcore::Pallet<T>>::resolve_snapshot_voter(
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
            return <engingcore::Pallet<T>>::set_status_and_emit(proposal_id, STATUS_REJECTED);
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
            matches!(proposal.stage, STAGE_LEG_SIGN | engingcore::types::STAGE_LEG_WAIT_PRESIDENT),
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
        let meta = pallet::LegislationMetas::<T>::get(proposal_id)
            .ok_or(Error::<T>::ProposalMetaMissing)?;
        if let Some(office) = meta.executive.as_ref().filter(|role| Self::presidential_office(role)) {
            let president = Self::current_president(office);
            if president.is_none()
                || proposal.stage == engingcore::types::STAGE_LEG_WAIT_PRESIDENT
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
