//! 注册局直接登记与初始机构状态。 / Direct institution registration and initialization.

extern crate alloc;
use alloc::vec::Vec;

use super::*;
use crate::institution::role::RoleCodeOf;
use entitybase::institution_governance::{self, NewInstitutionRegistration};
use entitybase::{InstitutionLegalRepresentativeChange, RegistryAuthority as _};
use frame_support::pallet_prelude::*;
use frame_support::traits::OnNewAccount;
use primitives::{
    cid::{code, number},
    institution_constraints,
};
use sp_runtime::traits::Zero;

impl<T: Config> Pallet<T> {
    pub(crate) fn register_new_institution(
        registrar: T::AccountId,
        cid: CidNumberOf<T>,
        registration: NewInstitutionRegistration,
        actor: CidNumberOf<T>,
        role: RoleCodeOf,
    ) -> DispatchResult {
        // Bound decoded input before checking text or hashing the registration.
        let max_name = T::MaxAccountNameLength::get() as usize;
        let max_cid = primitives::core_const::CID_NUMBER_MAX_BYTES as usize;
        let representative = &registration.representative;
        ensure!(
            registration.names.iter().all(|name| name.len() <= max_name),
            Error::<T>::EmptyAccountName
        );
        ensure!(
            representative.family_name.len() <= max_name
                && representative.given_name.len() <= max_name,
            Error::<T>::EmptyLegalRepresentativeName
        );
        ensure!(
            representative.person_cid.len() <= max_cid
                && registration.governance_members.len() <= 2
                && registration
                    .governance_members
                    .iter()
                    .all(|person| person.len() <= max_cid),
            Error::<T>::InvalidAssignmentPerson
        );
        ensure!(
            registration.town_code.len() <= max_name
                && registration
                    .parent_cid
                    .as_ref()
                    .is_none_or(|parent| parent.len() <= max_cid),
            Error::<T>::InvalidInstitutionCode
        );
        let parts = number::parse_cid_number_parts_bytes(&cid)
            .map_err(|_| Error::<T>::InvalidInstitutionCode)?;
        let code = parts.institution;
        let needs_town = code::admin_level(&code) == Some(code::AdminLevel::Town);
        ensure!(
            needs_town != registration.town_code.is_empty(),
            Error::<T>::InvalidInstitutionCode
        );
        let ordinary = entitybase::business_action::is_ordinary_institution(code, &cid);
        let independent = matches!(&code, b"SFGT" | b"SFGP");
        let parent = registration.parent_cid.as_deref();
        ensure!(
            ordinary || independent || code == code::UNIN,
            Error::<T>::InvalidInstitutionCode
        );
        ensure!(
            !code::is_public_legal_code(&code),
            Error::<T>::InvalidInstitutionCode
        );
        ensure!(
            !Institutions::<T>::contains_key(&cid) && !T::SiblingInstitutionQuery::cid_exists(&cid),
            Error::<T>::CidAlreadyRegistered
        );
        ensure!(
            T::RegistryAuthority::can_register_institution_origin(
                &registrar, &actor, &role, &cid, code
            ),
            Error::<T>::RegistryAuthorityDenied
        );
        if code == code::UNIN {
            let parent = parent.ok_or(Error::<T>::InvalidInstitutionCode)?;
            ensure!(
                institution_constraints::institution_parent_covers(parent, &cid),
                Error::<T>::InvalidInstitutionCode
            );
            let parent_parts = number::parse_cid_number_parts_bytes(parent)
                .map_err(|_| Error::<T>::InvalidInstitutionCode)?;
            ensure!(
                code::is_private_legal_code(&parent_parts.institution),
                Error::<T>::InvalidInstitutionCode
            );
            ensure!(
                T::InstitutionQuery::lookup_institution_account(
                    parent,
                    primitives::account_derive::RESERVED_NAME_MAIN,
                )
                .is_some(),
                Error::<T>::InstitutionNotFound
            );
            ensure!(
                parts.profit == parent_parts.profit,
                Error::<T>::InvalidInstitutionCode
            );
        } else {
            ensure!(parent.is_none(), Error::<T>::InvalidInstitutionCode);
        }
        ensure!(
            entitybase::valid_legal_representative_name(&representative.family_name)
                && entitybase::valid_legal_representative_name(&representative.given_name),
            Error::<T>::EmptyLegalRepresentativeName
        );
        ensure!(
            Self::has_person_binding(&representative.person_cid),
            Error::<T>::InvalidAssignmentPerson
        );
        ensure!(
            registration.governance_members.len() == if ordinary { 2 } else { 0 },
            Error::<T>::MissingInitialConfiguration
        );
        let name = |bytes: &[u8]| -> Result<AccountNameOf<T>, DispatchError> {
            ensure!(
                entitybase::valid_legal_representative_name(bytes),
                Error::<T>::EmptyAccountName
            );
            bytes
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::EmptyAccountName.into())
        };
        let [
            full_name,
            short_name,
            full_name_zh,
            short_name_zh,
            full_name_en,
            short_name_en,
        ] = &registration.names;
        let now = frame_system::Pallet::<T>::block_number();
        let person_cid: CidNumberOf<T> = representative
            .person_cid
            .clone()
            .try_into()
            .map_err(|_| Error::<T>::InvalidAssignmentPerson)?;
        let info = InstitutionInfo {
            full_name: name(full_name)?,
            short_name: name(short_name)?,
            full_name_zh: name(full_name_zh)?,
            short_name_zh: name(short_name_zh)?,
            full_name_en: name(full_name_en)?,
            short_name_en: name(short_name_en)?,
            town_code: registration
                .town_code
                .clone()
                .try_into()
                .map_err(|_| Error::<T>::InvalidInstitutionCode)?,
            legal_representative: Some(entitybase::LegalRepresentative {
                family_name: name(&representative.family_name)?,
                given_name: name(&representative.given_name)?,
                person_cid: person_cid.clone(),
            }),
            institution_code: code,
            created_at: now,
        };
        Self::update_name_index(
            &cid,
            [b""; 3],
            [&info.full_name, &info.full_name_zh, &info.full_name_en],
        )?;
        let reference = institution_governance::registration_reference(
            crate::MODULE_TAG,
            &(&cid, &actor, &role, &registration),
        );
        Institutions::<T>::insert(&cid, info);
        InstitutionRegistrarByCid::<T>::insert(&cid, &actor);
        Self::store_default_legal_representative_role(&cid)?;
        let legal_role: RoleCodeOf = institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE
            .to_vec()
            .try_into()
            .map_err(|_| Error::<T>::InvalidRoleCode)?;
        let assignment = InstitutionAssignment {
            cid_number: cid.clone(),
            person_cid,
            role_code: legal_role.clone(),
            term_start: 0,
            term_end: 0,
            assignment_source: InstitutionAssignmentSource::Registry,
            assignment_source_ref: reference
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::AssignmentSourceRefEmpty)?,
            assignment_status: InstitutionAssignmentStatus::Active,
        };
        InstitutionRoleAssignments::<T>::try_mutate(&cid, &legal_role, |rows| {
            rows.try_push(assignment)
                .map_err(|_| Error::<T>::TooManyInstitutionAssignments)
        })?;

        let kinds = institution_constraints::required_protocol_account_kinds(code, &cid, parent)
            .ok_or(Error::<T>::InvalidInstitutionCode)?;
        for kind in kinds {
            let name = primitives::account_derive::institution_protocol_account_name(*kind);
            let (account_id, _) = Self::derive_institution_account(&cid, name)?;
            ensure!(
                !AccountRegisteredCid::<T>::contains_key(&account_id),
                Error::<T>::AccountAlreadyExists
            );
            ensure!(
                !T::InstitutionQuery::account_exists(&account_id),
                Error::<T>::AccountAlreadyExists
            );
            let account_name: AccountNameOf<T> = name
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::EmptyAccountName)?;
            InstitutionAccounts::<T>::insert(
                &cid,
                &account_name,
                InstitutionAccountInfo {
                    account_id: account_id.clone(),
                    initial_balance: BalanceOf::<T>::zero(),
                    created_at: now,
                },
            );
            AccountRegisteredCid::<T>::insert(
                &account_id,
                RegisteredInstitution {
                    cid_number: cid.clone(),
                    account_name,
                },
            );
            <T::OnAccountRegistered as OnNewAccount<T::AccountId>>::on_new_account(&account_id);
        }

        if ordinary {
            let module = entitybase::business_action::MODULE_PRIVATE_MANAGE;
            let permissions = [
                RolePermissionOperation::Propose,
                RolePermissionOperation::Vote,
            ]
            .into_iter()
            .map(|operation| entitybase::RolePermissionSpec {
                business_action_id: BusinessActionId {
                    module_tag: module.to_vec(),
                    action_code: entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
                },
                operation,
            })
            .collect();
            let assignments = registration
                .governance_members
                .into_iter()
                .map(|person_cid| entitybase::InstitutionAssignmentTarget {
                    person_cid,
                    term_start: 0,
                    term_end: 0,
                    assignment_source: InstitutionAssignmentSource::Registry,
                    assignment_source_ref: Vec::new(),
                    assignment_status: InstitutionAssignmentStatus::Active,
                })
                .collect();
            Self::apply_role_changes(
                code,
                cid.to_vec(),
                alloc::vec![entitybase::InstitutionRoleMutation::Create {
                    role_name: "治理委员".as_bytes().to_vec(),
                    term_required: false,
                    seats: 2,
                    permissions,
                    assignments,
                }],
                Vec::new(),
                None::<InstitutionLegalRepresentativeChange>,
                reference.to_vec(),
                None,
            )?;
            InstitutionGovernanceThresholds::<T>::insert(&cid, 2);
            Self::ensure_configuration(&cid)?;
        }

        Self::deposit_event(Event::<T>::InstitutionRegistered {
            cid_number: cid,
            registrar_cid_number: actor,
            submitter: registrar,
        });
        Ok(())
    }
}
