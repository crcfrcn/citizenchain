//! 私权机构法定代表人和系统管理员任免。 / Appointments of private representatives and system administrators.

use crate::{
    pallet::{self, *},
    roles::{InstitutionRoleOf, RoleAssignmentsOf, RoleCodeOf},
};
use voteengine::{types::CidNumber, CitizenIdentityReader as _};
use entitybase::institution_governance::{AppointmentRequest, InstitutionAppointment};
use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
use entitybase::{
    InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionLegalRepresentativeChange, InstitutionLegalRepresentativeQuery,
    InstitutionRoleStatus, RegistryAuthority as _,
};
use frame_support::ensure;
use sp_runtime::DispatchResult;
use sp_std::vec::Vec;

impl<T: Config> Pallet<T> {
    /// 写入系统管理已批准的本机构任职。 / Apply approved system-role appointments.
    pub fn apply_system_appointment(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        change: entitybase::appointments::SystemAppointment,
    ) -> DispatchResult {
        use entitybase::appointments::SystemAppointment;
        ensure!(Institutions::<T>::contains_key(&cid), Error::<T>::InstitutionNotFound);
        let revision = crate::pallet::AppointmentRevision::<T>::get(&cid)
            .checked_add(1).ok_or(Error::<T>::RoleNonceOverflow)?;
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG, &(&cid, revision, &change),
        );
        let source = InstitutionAssignmentSource::InstitutionGovernance;
        match change {
            SystemAppointment::Representative(change) => Self::appoint_representative(&cid, change, reference)?,
            SystemAppointment::Administrator { previous, person } => {
                Self::appoint_administrator(&cid, previous, person, reference, source)?;
            }
            SystemAppointment::AccountAdministrators(people) => {
                Self::set_account_administrators(&cid, entitybase::appointments::account_appointment_targets(people), &reference, source)?;
            }
            SystemAppointment::RegistryCommissioners(_) => return Err(Error::<T>::RegistryAuthorityDenied.into()),
        }
        crate::pallet::AppointmentRevision::<T>::insert(&cid, revision);
        Self::deposit_event(crate::pallet::Event::<T>::InstitutionRolesRegistered { cid_number: cid, submitter: who });
        Ok(())
    }

    /// 受保护任职的已审阅状态包含岗位与专用修订号。 / State reviewed for protected appointments.
    pub fn appointment_state_hash(
        cid: &CidNumberOf<T>,
        _change: &InstitutionAppointment,
    ) -> Option<[u8; 32]> {
        let institution = Institutions::<T>::get(cid)?;
        let lr = RoleCodeOf::try_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()).ok()?;
        let admin = RoleCodeOf::try_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec()).ok()?;
        Some(entitybase::institution_governance::registration_state_hash(
            crate::MODULE_TAG,
            &(
                cid,
                institution.legal_representative,
                crate::pallet::InstitutionRegistrarByCid::<T>::get(cid),
                crate::pallet::InstitutionAreas::<T>::get(cid),
                InstitutionRoleAssignments::<T>::get(cid, lr),
                InstitutionRoleAssignments::<T>::get(cid, admin),
                crate::pallet::ConfigurationRevision::<T>::get(cid),
                crate::pallet::AppointmentRevision::<T>::get(cid),
            ),
        ))
    }

    pub(crate) fn apply_appointment(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        actor: CidNumberOf<T>,
        actor_role: RoleCodeOf,
        request: AppointmentRequest,
        approvals: Vec<entitybase::institution_governance::RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        use entitybase::appointments::{appointment_review_hash, RegistryAppointmentAuthority};
        use manage::approval::appointment_approved;
        let registry = RegistryAppointmentAuthority::for_actor(&actor, &cid);
        let signers = Self::appointment_signers(&who, &cid, &actor, &actor_role, &request.change)
            .ok_or(Error::<T>::RegistryAuthorityDenied)?;
        let target_hash = Self::appointment_state_hash(&cid, &request.change)
            .ok_or(Error::<T>::StaleRegistrationState)?;
        ensure!(
            appointment_review_hash(target_hash, &actor, &signers) == request.expected,
            Error::<T>::StaleRegistrationState
        );
        let genesis = frame_system::Pallet::<T>::block_hash(
            frame_system::pallet_prelude::BlockNumberFor::<T>::default(),
        );
        ensure!(
            appointment_approved(
                &genesis,
                &cid,
                &request,
                &signers,
                &approvals,
                &who,
                &actor_role,
                |wallet| T::CitizenIdentityReader::person_cid(wallet).map(|cid| cid.to_vec()),
                T::RegistryAuthority::verify_role_signature,
                registry.map(|authority| (authority, actor.as_slice())),
                |signers, signed| {
                    if let Some(authority) = registry {
                        authority.quorum(signed)
                    } else {
                        manage::approval::configuration_quorum(signers, signed)
                    }
                },
            ),
            Error::<T>::PermissionDenied
        );

        let next = crate::pallet::AppointmentRevision::<T>::get(&cid)
            .checked_add(1)
            .ok_or(Error::<T>::RoleNonceOverflow)?;
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG,
            &(&cid, &actor, &actor_role, next, &request),
        );
        match request.change {
            InstitutionAppointment::Representative(change) => {
                Self::appoint_representative(&cid, change, reference)?;
            }
            InstitutionAppointment::Administrator { previous, person } => {
                let source = if registry.is_some() {
                    InstitutionAssignmentSource::Registry
                } else {
                    InstitutionAssignmentSource::NominationAppointment
                };
                Self::appoint_administrator(&cid, previous, person, reference, source)?;
            }
            InstitutionAppointment::AccountAdministrators(targets) => {
                ensure!(registry.is_some(), Error::<T>::RegistryAuthorityDenied);
                Self::set_account_administrators(&cid, targets, &reference, InstitutionAssignmentSource::Registry)?;
            }
            InstitutionAppointment::GovernmentOffice { .. }
            | InstitutionAppointment::GovernmentResidence { .. }
            | InstitutionAppointment::ReserveMembers(_) => {
                return Err(Error::<T>::RegistryAuthorityDenied.into());
            }
        }
        crate::pallet::AppointmentRevision::<T>::insert(&cid, next);
        Self::deposit_event(crate::pallet::Event::<T>::InstitutionRolesRegistered {
            cid_number: cid,
            submitter: who,
        });
        Ok(())
    }

    pub fn appointment_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
        change: &InstitutionAppointment,
    ) -> Option<Vec<entitybase::institution_governance::ConfigurationSigner>> {
        use entitybase::institution_governance::RegistryAppointmentAuthority;
        let institution = Institutions::<T>::get(cid)?;
        if RegistryAppointmentAuthority::for_actor(actor, cid).is_some() {
            if !matches!(change, InstitutionAppointment::Representative(_)
                | InstitutionAppointment::Administrator { .. } | InstitutionAppointment::AccountAdministrators(_)) {
                return None;
            }
            let registrar = crate::pallet::InstitutionRegistrarByCid::<T>::get(cid);
            return T::RegistryAuthority::registry_appointment_signers(
                who, actor, role, cid, institution.institution_code, registrar.as_ref().map(|cid| cid.as_slice()),
            );
        }
        if !matches!(
            change,
            InstitutionAppointment::Representative(_)
                | InstitutionAppointment::Administrator { .. }
        ) {
            return None;
        }

        None
    }

    pub(crate) fn appoint_representative(
        cid: &CidNumberOf<T>,
        change: InstitutionLegalRepresentativeChange,
        reference: [u8; 32],
    ) -> DispatchResult {
        let role_code = RoleCodeOf::truncate_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec());
        let role = InstitutionRoles::<T>::get(cid, &role_code)
            .ok_or(Error::<T>::AssignmentRoleNotFound)?;
        let previous = Institutions::<T>::get(cid)
            .ok_or(Error::<T>::InstitutionNotFound)?
            .legal_representative;
        let mut assignments = RoleAssignmentsOf::<T>::default();
        let representative = match change {
            InstitutionLegalRepresentativeChange::Set {
                family_name,
                given_name,
                person_cid,
            } => {
                ensure!(
                    entitybase::valid_legal_representative_name(&family_name)
                        && entitybase::valid_legal_representative_name(&given_name),
                    Error::<T>::EmptyLegalRepresentativeName
                );
                ensure!(
                    previous
                        .as_ref()
                        .is_none_or(|old| old.person_cid.as_slice() != person_cid
                            || old.family_name.as_slice() != family_name
                            || old.given_name.as_slice() != given_name),
                    Error::<T>::GovernanceResultEmpty
                );
                let assigned = Self::appointment_record(&role, person_cid, 0, 0, reference)?;
                let representative = entitybase::LegalRepresentative {
                    family_name: family_name
                        .try_into()
                        .map_err(|_| Error::<T>::EmptyLegalRepresentativeName)?,
                    given_name: given_name
                        .try_into()
                        .map_err(|_| Error::<T>::EmptyLegalRepresentativeName)?,
                    person_cid: assigned.person_cid.clone(),
                };
                assignments
                    .try_push(assigned)
                    .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
                Some(representative)
            }
            InstitutionLegalRepresentativeChange::Clear => {
                ensure!(previous.is_some(), Error::<T>::GovernanceResultEmpty);
                None
            }
        };
        ensure!(
            entitybase::roles::valid_assignment_count(
                entitybase::roles::LEGAL_REPRESENTATIVE.seats,
                assignments.len()
            ),
            Error::<T>::FixedRoleSeatsMismatch
        );
        Institutions::<T>::mutate(cid, |info| {
            if let Some(info) = info {
                info.legal_representative = representative;
            }
        });
        Self::put_role_assignments(cid, &role_code, assignments);
        Ok(())
    }

    pub(crate) fn appoint_administrator(
        cid: &CidNumberOf<T>,
        previous: Option<Vec<u8>>,
        person: Option<Vec<u8>>,
        reference: [u8; 32],
        source: InstitutionAssignmentSource,
    ) -> DispatchResult {
        ensure!(previous != person, Error::<T>::GovernanceResultEmpty);
        let role = Self::system_administrator(cid).ok_or(Error::<T>::AssignmentRoleNotFound)?;
        Self::change_role_assignments(cid, &role.role_code, |rows| {
            if let Some(person) = person.as_ref() {
                ensure!(
                    rows.iter().all(|row| row.person_cid.as_slice() != person),
                    Error::<T>::DuplicateAssignment
                );
            }
            match (previous, person) {
                (Some(old), replacement) => {
                    let index = rows
                        .iter()
                        .position(|row| row.person_cid.as_slice() == old)
                        .ok_or(Error::<T>::InvalidAssignmentPerson)?;
                    if let Some(person) = replacement {
                        let mut row = Self::appointment_record(&role, person, 0, 0, reference)?;
                        row.assignment_source = source;
                        rows[index] = row;
                    } else {
                        rows.remove(index);
                    }
                }
                (None, Some(person)) => {
                    ensure!(
                        rows.len() < role.seats as usize,
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                    let mut row = Self::appointment_record(&role, person, 0, 0, reference)?;
                    row.assignment_source = source;
                    rows.try_push(row)
                        .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
                }
                (None, None) => return Err(Error::<T>::GovernanceResultEmpty.into()),
            }
            Ok(())
        })
    }

    /// 按既有岗位、人员和任期规则构造任职记录。
    pub fn appointment_record(
        role: &InstitutionRoleOf<T>,
        person: Vec<u8>,
        start: u32,
        end: u32,
        reference: [u8; 32],
    ) -> Result<crate::roles::InstitutionAssignmentOf<T>, sp_runtime::DispatchError> {
        ensure!(
            role.role_status == InstitutionRoleStatus::Active,
            Error::<T>::AssignmentRoleNotFound
        );
        ensure!(
            Self::has_person_binding(&person),
            Error::<T>::InvalidAssignmentPerson
        );
        Self::ensure_governance_assignment_term(role, start, end)?;
        Ok(InstitutionAssignment {
            cid_number: role.cid_number.clone(),
            person_cid: person
                .try_into()
                .map_err(|_| Error::<T>::InvalidAssignmentPerson)?,
            role_code: role.role_code.clone(),
            term_start: start,
            term_end: end,
            assignment_source: InstitutionAssignmentSource::NominationAppointment,
            assignment_source_ref: reference
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::AssignmentSourceRefEmpty)?,
            assignment_status: InstitutionAssignmentStatus::Active,
        })
    }
}

impl<T: pallet::Config> InstitutionLegalRepresentativeQuery<T::AccountId> for pallet::Pallet<T> {
    fn legal_representative(cid_number: &[u8]) -> Option<T::AccountId> {
        let cid_number = pallet::CidNumberOf::<T>::try_from(cid_number.to_vec()).ok()?;
        let representative = pallet::Institutions::<T>::get(cid_number)?.legal_representative?;
        let person_cid = CidNumber::try_from(representative.person_cid.into_inner()).ok()?;
        T::CitizenIdentityReader::person_account(&person_cid)
    }

    fn legal_representative_cid(cid_number: &[u8]) -> Option<Vec<u8>> {
        let cid_number = pallet::CidNumberOf::<T>::try_from(cid_number.to_vec()).ok()?;
        pallet::Institutions::<T>::get(cid_number)?
            .legal_representative
            .map(|representative| representative.person_cid.to_vec())
    }
}
