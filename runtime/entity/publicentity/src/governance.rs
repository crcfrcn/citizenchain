//! 发起机构内部治理并处理投票结果。 / Start internal governance and handle vote outcomes.

extern crate alloc;

use alloc::vec::Vec;
use codec::{DecodeAll, Encode};
use voteengine::{
    types::{
        AuthorizationSubject, BusinessActionId, CidNumber, RoleCode, RoleSubject, VotePlanOf,
        VotingEngineKind,
    },
    InternalVoteEngine, InternalVoteResultCallback, ProposalExecutionOutcome,
};
use frame_support::{dispatch::DispatchResult, ensure, traits::Get, weights::Weight, BoundedVec};

use crate::{
    pallet::{
        self, CidNumberOf, Config, Error, Event, Institutions, Pallet, ACTION_GOVERNANCE,
    },
    weights::WeightInfo as _,
    InstitutionAssignmentSource,
    InstitutionGovernanceAction, InstitutionGovernanceProposal, InstitutionGovernanceResult,
    InstitutionRoleAuthorizationQuery, InstitutionRoleMutation, RoleCodeOf,
    RolePermissionOperation,
};

impl<T: Config> Pallet<T> {
    pub(crate) fn do_propose_institution_governance(
        who: T::AccountId,
        cid_number: CidNumberOf<T>,
        action: InstitutionGovernanceAction,
        actor_cid_number: Vec<u8>,
        proposer_role_code: RoleCodeOf,
    ) -> DispatchResult {
        ensure!(!cid_number.is_empty(), Error::<T>::EmptyCidNumber);
        ensure!(
            actor_cid_number.as_slice() == cid_number.as_slice(),
            Error::<T>::RegistryAuthorityDenied
        );
        let info = Institutions::<T>::get(&cid_number).ok_or(Error::<T>::InstitutionNotFound)?;
        Self::ensure_lifecycle_institution_code(&info.institution_code)?;
        ensure!(
            action.is_independent_appointment(info.institution_code, &cid_number, false),
            Error::<T>::InstitutionPolicyDenied
        );
        Self::ensure_governance_action_valid(&action)?;
        ensure!(
            info.institution_code != genesis::cid::code::FRG,
            Error::<T>::InstitutionPolicyDenied
        );
        let proposal = InstitutionGovernanceProposal {
            institution_code: info.institution_code,
            cid_number: cid_number.to_vec(),
            action,
        };
        let mut data = Vec::from(crate::MODULE_TAG);
        data.push(ACTION_GOVERNANCE);
        data.extend_from_slice(&proposal.encode());
        let vote_plan = Self::build_institution_vote_plan(
            &who,
            cid_number.as_slice(),
            proposer_role_code.as_slice(),
            entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
            &data,
        )?;
        let proposal_id = T::InternalVoteEngine::create_institution_proposal_with_data(
            who.clone(),
            info.institution_code,
            cid_number.to_vec(),
            None,
            Vec::new(),
            vote_plan,
            data,
        )?;
        Self::deposit_event(Event::<T>::InstitutionGovernanceProposed {
            proposal_id,
            cid_number,
            proposer_account_id: who,
        });
        Ok(())
    }

    /// 业务模块唯一构造机构内部投票计划的入口。 / The business module is the only entrance to the internal voting plan of the construction agency.
    pub(crate) fn execute_governance_proposal(
        proposal_id: u128,
        proposal: InstitutionGovernanceProposal,
    ) -> DispatchResult {
        // 历史动作也不兼容执行：拒绝发生在FRG分流和任何业务写入之前。 / Historical actions are not executed through compatibility paths either; reject them before FRG routing or any business write.
        ensure!(
            voteengine::Pallet::<T>::is_callback_execution_scope(proposal_id),
            Error::<T>::PermissionDenied
        );
        ensure!(
            proposal.action.is_independent_appointment(
                proposal.institution_code,
                &proposal.cid_number,
                false
            ),
            Error::<T>::InstitutionPolicyDenied
        );
        ensure!(
            proposal.institution_code != genesis::cid::code::FRG,
            Error::<T>::InstitutionPolicyDenied
        );
        let result_source_ref = proposal_id.to_le_bytes().to_vec();
        let InstitutionGovernanceAction {
            role_mutations,
            assignment_changes,
            legal_representative_change,
        } = proposal.action;
        Self::apply_institution_governance_result(InstitutionGovernanceResult {
            institution_code: proposal.institution_code,
            cid_number: proposal.cid_number,
            proposal_id,
            role_mutations,
            assignment_changes,
            legal_representative_change,
            result_source_ref,
        })
    }

    /// 原子应用公权机构岗位、任职和法定代表人最终状态。 / Atomically apply the final state of a public institution's roles, appointments, and legal representative.
    pub fn apply_institution_governance_result(
        result: InstitutionGovernanceResult,
    ) -> DispatchResult {
        Self::apply_role_changes(
            result.institution_code,
            result.cid_number,
            result.role_mutations,
            result.assignment_changes,
            result.legal_representative_change,
            result.result_source_ref,
            Some(result.proposal_id),
            None,
        )
    }
}

entitybase::impl_vote_plan!();
entitybase::impl_vote_callback!();
