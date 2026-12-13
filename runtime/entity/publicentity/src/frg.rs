//! 联邦注册局省专员任免，建案和执行均限定为发起岗位。 / The appointment and dismissal of provincial commissioners of the Federal Registry, case construction and execution are limited to initiating positions.

use crate::*;
use primitives::{
    cid::code::FRG, count_const::FRG_COMMISSIONER_SEATS,
    governance_skeleton::fixed_role_seats_by_identity,
};

fn is_province_role(cid: &[u8], role: &[u8]) -> bool {
    fixed_role_seats_by_identity(FRG, cid, role) == Some(FRG_COMMISSIONER_SEATS)
}

/// 省专员任免进入本省岗位治理。 / The appointment and dismissal of provincial commissioners will enter the provincial post management.
pub(crate) fn handles<T: Config>(code: InstitutionCode, cid: &CidNumberOf<T>, action: &InstitutionGovernanceAction) -> bool {
    code == FRG && action.assignment_changes.iter().any(|change| is_province_role(cid, &change.role_code))
}

/// 人员治理只接受本省一个岗位的任职变更。 / Personnel management only accepts the change of one position in the province.
fn validate_personnel<T: Config>(
    cid: &CidNumberOf<T>,
    role: &RoleCodeOf,
    action: &InstitutionGovernanceAction,
) -> DispatchResult {
    ensure!(is_province_role(cid, role), Error::<T>::PermissionDenied);
    let InstitutionGovernanceAction {
        role_mutations,
        assignment_changes,
        legal_representative_change,
    } = action;
    let [change] = assignment_changes.as_slice() else {
        return Err(Error::<T>::InvalidInstitutionGovernanceAction.into());
    };
    ensure!(
        role_mutations.is_empty()
            && legal_representative_change.is_none()
            && change.role_code.as_slice() == role.as_slice(),
        Error::<T>::PermissionDenied
    );
    let seats = FRG_COMMISSIONER_SEATS as usize;
    let current = InstitutionRoleAssignments::<T>::get(cid, role);
    let target: BTreeSet<_> = change
        .assignments
        .iter()
        .map(|a| a.person_cid.clone())
        .collect();
    ensure!(
        current.len() == seats && target.len() == seats && change.assignments.len() == seats,
        Error::<T>::FixedRoleSeatsMismatch
    );
    ensure!(
        current
            .iter()
            .map(|a| a.person_cid.to_vec())
            .collect::<BTreeSet<_>>()
            != target,
        Error::<T>::GovernanceResultEmpty
    );
    for a in &change.assignments {
        ensure!(
            a.assignment_source == InstitutionAssignmentSource::InstitutionGovernance
                && a.assignment_status == InstitutionAssignmentStatus::Active,
            Error::<T>::InvalidAssignmentSource
        );
        ensure!(
            a.term_start == 0 && a.term_end == 0,
            Error::<T>::InvalidAssignmentTerm
        );
    }
    Ok(())
}

pub(crate) fn vote_plan<T: Config>(
    who: &T::AccountId,
    cid: &CidNumberOf<T>,
    role: &RoleCodeOf,
    action: &InstitutionGovernanceAction,
    data: &[u8],
) -> Result<VotePlanOf<T::AccountId>, sp_runtime::DispatchError> {
    validate_personnel::<T>(cid, role, action)?;
    let action_code = entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE;
    let permission = BusinessActionId {
        module_tag: MODULE_TAG.to_vec(),
        action_code,
    };
    let subject = entitybase::RoleSubject {
        cid_number: cid.to_vec(),
        role_code: role.to_vec(),
    };
    ensure!(
        Pallet::<T>::is_authorized(who, &subject, &permission, RolePermissionOperation::Propose)
            && Pallet::<T>::role_has_permission(
                &subject,
                &permission,
                RolePermissionOperation::Vote
            ),
        Error::<T>::PermissionDenied
    );
    let owner: ModuleTagOf = MODULE_TAG
        .to_vec()
        .try_into()
        .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?;
    let subject = AuthorizationSubject::Institution(RoleSubject {
        cid_number: CidNumber::try_from(subject.cid_number)
            .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?,
        role_code: role.clone(),
    });
    VotePlanOf::<T::AccountId>::try_new(
        BusinessActionId {
            module_tag: owner.clone(),
            action_code,
        },
        owner,
        subject.clone(),
        Vec::from([subject]),
        VotingEngineKind::Internal,
        sp_io::hashing::blake2_256(data),
    )
    .map_err(|_| engingcore::Error::<T>::InvalidVotePlan.into())
}

pub(crate) fn execute<T: Config>(
    proposal_id: u128,
    cid: &CidNumberOf<T>,
    action: &InstitutionGovernanceAction,
) -> DispatchResult {
    ensure!(
        engingcore::Pallet::<T>::is_callback_execution_scope(proposal_id),
        Error::<T>::PermissionDenied
    );
    let plan = engingcore::Pallet::<T>::proposal_vote_plan(proposal_id)
        .ok_or(engingcore::Error::<T>::InvalidVotePlan)?;
    let AuthorizationSubject::Institution(ref subject) = plan.proposer_subject else {
        return Err(engingcore::Error::<T>::InvalidVotePlan.into());
    };
    ensure!(
        subject.cid_number.as_slice() == cid.as_slice()
            && plan.voter_subjects.as_slice() == core::slice::from_ref(&plan.proposer_subject),
        engingcore::Error::<T>::InvalidVotePlan
    );
    validate_personnel::<T>(cid, &subject.role_code, action)?;
    let InstitutionGovernanceAction {
        role_mutations,
        assignment_changes,
        legal_representative_change,
    } = action;
    Pallet::<T>::apply_institution_governance_result(entitybase::InstitutionGovernanceResult {
        institution_code: FRG,
        cid_number: cid.to_vec(),
        proposal_id,
        role_mutations: role_mutations.clone(),
        assignment_changes: assignment_changes.clone(),
        legal_representative_change: legal_representative_change.clone(),
        result_source_ref: proposal_id.to_le_bytes().to_vec(),
    })
}


/// 自管按变更前角色和人员计数，同一人兼任两岗时分别签署。 / Self-government counts each pre-change role and person.
pub(crate) fn ensure_appointment_approvals<T: Config>(
    cid: &CidNumberOf<T>,
    request: &entitybase::institution_governance::AppointmentRequest,
    approvals: &[entitybase::institution_governance::RoleApproval<T::AccountId>],
) -> frame_support::dispatch::DispatchResult {
    use engingcore::CitizenIdentityReader as _;
    use entitybase::RegistryAuthority as _;
    use primitives::institution_constraints::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
    let representatives = Pallet::<T>::snapshot_role_persons(cid, ROLE_CODE_LEGAL_REPRESENTATIVE);
    let administrators = Pallet::<T>::snapshot_role_persons(cid, ROLE_CODE_SYSTEM_ADMINISTRATOR);
    let ([representative], [_, ..]) = (representatives.as_slice(), administrators.as_slice()) else {
        return Err(Error::<T>::PermissionDenied.into());
    };
    let total = administrators.len() + 1;
    ensure!(approvals.len() > total / 2 && approvals.len() <= total, Error::<T>::PermissionDenied);
    let genesis = frame_system::Pallet::<T>::block_hash(
        frame_system::pallet_prelude::BlockNumberFor::<T>::default(),
    );
    let mut signed = BTreeSet::new();
    for approval in approvals {
        ensure!(approval.signature.len() <= 8192, Error::<T>::PermissionDenied);
        let person = T::CitizenIdentityReader::person_cid(&approval.signer)
            .ok_or(Error::<T>::PermissionDenied)?;
        ensure!(
            match approval.role.as_slice() {
                ROLE_CODE_LEGAL_REPRESENTATIVE => representative.as_slice() == person.as_slice(),
                ROLE_CODE_SYSTEM_ADMINISTRATOR => administrators.iter().any(|admin| admin.as_slice() == person.as_slice()),
                _ => false,
            } && signed.insert((approval.role.clone(), person.to_vec())),
            Error::<T>::PermissionDenied
        );
        let message = entitybase::institution_governance::federal_appointment_message(
            &genesis, cid, request, &approval.role, &person,
        );
        ensure!(T::RegistryAuthority::verify_role_signature(&approval.signer, &message, &approval.signature),
            Error::<T>::PermissionDenied);
    }
    ensure!(signed.contains(&(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(), representative.clone())),
        Error::<T>::PermissionDenied);
    Ok(())
}
