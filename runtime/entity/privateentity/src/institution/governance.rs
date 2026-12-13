//! 原子应用私权机构治理及注册局登记，核对状态指纹和派生不变量。 / Atomically apply private-institution governance and registrar registration, validating state fingerprints and derivation invariants.

extern crate alloc;

use alloc::{collections::BTreeMap, vec::Vec};
use entitybase::RegistryAuthority as _;
use entitybase::institution_governance::{AppointmentRequest, InstitutionAppointment};
use primitives::institution_constraints::{
    presidential_office_cid, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT,
    ROLE_CODE_SYSTEM_ADMINISTRATOR,
};
use frame_support::traits::UnixTime;
use entitybase::{
    InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionCapabilityPolicy as _, InstitutionGovernanceResult,
    InstitutionLegalRepresentativeChange, InstitutionRole, InstitutionRoleMutation,
    InstitutionRoleStatus, RoleBusinessPermission, RoleSubject,
};
use frame_support::{
    dispatch::DispatchResult,
    ensure,
    storage::{with_transaction, TransactionOutcome},
    traits::Get,
};
use sp_std::collections::btree_set::BTreeSet;

use crate::institution::role::{
    AssignmentSourceRefOf, InstitutionRoleOf, ModuleTagOf, RoleAssignmentsOf, RoleCodeOf,
    RolePermissionsOf,
};
use crate::pallet::{
    AccountNameOf, CidNumberOf, Config, Error, InstitutionRoleAssignments, InstitutionRoleNonce,
    InstitutionRolePermissions, InstitutionRoles, Institutions, Pallet, UsedRoleCodes,
};

impl<T: Config> Pallet<T> {
    /// 原子应用私权机构岗位、任职和法定代表人最终状态。 / Atomically apply the final state of a private institution's roles, appointments, and legal representative.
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
            false,
        )
    }

    /// 登记和治理共用实体校验与原子写入；来源由已授权入口确定，不能由客户端降级。 / Registration and governance share entity validation and atomic writes; the authorized entry point determines provenance, which the client cannot downgrade.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_role_changes(
        institution_code: primitives::cid::code::InstitutionCode,
        cid_number: Vec<u8>,
        mut role_mutations: Vec<entitybase::InstitutionRoleMutation>,
        assignment_changes_input: Vec<entitybase::InstitutionRoleAssignmentChange>,
        legal_representative_change_input: Option<
            entitybase::InstitutionLegalRepresentativeChange,
        >,
        source_ref: Vec<u8>,
        proposal_id: Option<u128>,
        configuration: bool,
    ) -> DispatchResult {
        ensure!(
            primitives::cid::code::is_private_legal_code(&institution_code)
                || (configuration && primitives::cid::code::is_unincorporated_code(&institution_code)),
            Error::<T>::InvalidInstitutionCode
        );
        ensure!(
            !role_mutations.is_empty()
                || !assignment_changes_input.is_empty()
                || legal_representative_change_input.is_some(),
            Error::<T>::GovernanceResultEmpty
        );
        ensure!(!source_ref.is_empty(), Error::<T>::AssignmentSourceRefEmpty);
        ensure!(
            role_mutations.len() as u32 <= T::MaxRoleEntries::get()
                && assignment_changes_input.len() as u32 <= T::MaxRoleEntries::get(),
            Error::<T>::TooManyGovernanceChanges
        );
        let result_source_ref: AssignmentSourceRefOf = source_ref
            .try_into()
            .map_err(|_| Error::<T>::AssignmentSourceRefEmpty)?;

        let cid_number: CidNumberOf<T> = cid_number
            .clone()
            .try_into()
            .map_err(|_| Error::<T>::InvalidAssignmentResultInstitution)?;
        let institution = Institutions::<T>::get(&cid_number)
            .ok_or(Error::<T>::InvalidAssignmentResultInstitution)?;
        ensure!(
            institution.institution_code == institution_code,
            Error::<T>::InvalidAssignmentResultInstitution
        );
        let protected_foundation =
            primitives::cid::country::citizenchain::is_citizenchain_foundation_identity(
                institution_code,
                cid_number.as_slice(),
            );
        let mut assignment_changes_input = assignment_changes_input;
        let assignment_source = if configuration {
            InstitutionAssignmentSource::InstitutionGovernance
        } else {
            InstitutionAssignmentSource::Registry
        };
        if configuration {
            for mutation in &mut role_mutations {
                if let InstitutionRoleMutation::Create { assignments, .. } = mutation {
                    for target in assignments {
                        target.assignment_source = assignment_source;
                        target.assignment_source_ref = result_source_ref.to_vec();
                    }
                }
            }
        }
        if proposal_id.is_none() {
            for change in &mut assignment_changes_input {
                let code: RoleCodeOf = change
                    .role_code
                    .clone()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidRoleCode)?;
                let previous = InstitutionRoleAssignments::<T>::get(&cid_number, &code)
                    .into_iter()
                    .map(|assignment| (assignment.person_cid.to_vec(), assignment))
                    .collect::<BTreeMap<_, _>>();
                // 受保护岗位的任职仍由既有治理/任免处理，登记只能透传未变更记录。 / The position of the protected position is still handled by the existing governance/appointment and dismissal, and the registration can only transmit the unchanged record.
                let protected_role = primitives::institution_constraints::is_legal_representative_role(&change.role_code)
                    || primitives::governance_skeleton::fixed_role_seats_by_identity(institution_code, cid_number.as_slice(), &change.role_code).is_some()
                    || (primitives::cid::country::citizenchain::is_citizenchain_foundation_identity(institution_code, cid_number.as_slice())
                        && primitives::cid::country::citizenchain::fixed_role(&change.role_code).is_some());
                if protected_role {
                    ensure!(
                        change.assignments.len() == previous.len()
                            && change.assignments.iter().all(|target| previous
                                .get(&target.person_cid)
                                .is_some_and(|stored| Self::same_assignment(stored, target))),
                        Error::<T>::RegistrationRoleChangeDenied
                    );
                }
                for target in &mut change.assignments {
                    if previous
                        .get(&target.person_cid)
                        .is_some_and(|stored| Self::same_assignment(stored, target))
                    {
                        continue;
                    }
                    ensure!(
                        target.assignment_source == assignment_source
                            && target.assignment_source_ref.is_empty(),
                        Error::<T>::InvalidAssignmentSource
                    );
                    target.assignment_source_ref = result_source_ref.to_vec();
                }
            }
        }

        let role_limit = if entitybase::business_action::is_ordinary_institution(
            institution_code,
            &cid_number,
        ) {
            entitybase::institution_governance::MAX_POLICY_ROLES.min(T::MaxRoleEntries::get())
        } else {
            T::MaxRoleEntries::get()
        };
        ensure!(
            legal_representative_change_input.is_none()
                && assignment_changes_input.iter().all(|change| !matches!(
                    change.role_code.as_slice(),
                    ROLE_CODE_SYSTEM_ADMINISTRATOR | ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_PRESIDENT
                )),
            Error::<T>::RegistrationRoleChangeDenied
        );
        let mut final_roles = InstitutionRoles::<T>::iter_prefix(&cid_number)
            .take(role_limit as usize + 1)
            .collect::<BTreeMap<RoleCodeOf, InstitutionRoleOf<T>>>();
        ensure!(
            final_roles.len() <= role_limit as usize,
            Error::<T>::TooManyGovernanceChanges
        );
        let mut role_writes = BTreeMap::<RoleCodeOf, InstitutionRoleOf<T>>::new();
        let mut permission_writes = BTreeMap::<RoleCodeOf, RolePermissionsOf<T>>::new();
        let mut created_assignment_writes = BTreeMap::<RoleCodeOf, RoleAssignmentsOf<T>>::new();
        let mut role_deletes = BTreeSet::<RoleCodeOf>::new();
        let mut next_role_nonce = InstitutionRoleNonce::<T>::get(&cid_number);
        for mutation in role_mutations {
            match mutation {
                InstitutionRoleMutation::Create {
                    role_name,
                    term_required,
                    seats,
                    permissions,
                    assignments,
                } => {
                    ensure!((1..=T::MaxRoleEntries::get()).contains(&seats), Error::<T>::FixedRoleSeatsMismatch);
                    ensure!(!role_name.is_empty(), Error::<T>::InvalidRoleName);
                    ensure!(
                        role_name != primitives::institution_constraints::ROLE_NAME_SYSTEM_ADMINISTRATOR,
                        Error::<T>::InvalidRoleName
                    );
                    ensure!(!permissions.is_empty(), Error::<T>::RolePermissionsEmpty);
                    let role_name: AccountNameOf<T> = role_name
                        .try_into()
                        .map_err(|_| Error::<T>::InvalidRoleName)?;
                    let (role_code, following_nonce) = if configuration {
                        Self::allocate_configured_role_code(&cid_number, next_role_nonce, &result_source_ref)?
                    } else {
                        let id = proposal_id.ok_or(Error::<T>::RegistrationRoleChangeDenied)?;
                        Self::allocate_dynamic_role_code(&cid_number, next_role_nonce, id)?
                    };
                    next_role_nonce = following_nonce;
                    let role = InstitutionRole {
                        cid_number: cid_number.clone(),
                        role_code: role_code.clone(),
                        role_name,
                        term_required,
                        seats,
                        role_status: InstitutionRoleStatus::Active,
                    };
                    let mut seen_permissions = BTreeSet::new();
                    let mut stored_permissions = Vec::with_capacity(permissions.len());
                    for spec in permissions {
                        ensure!(
                            !spec.business_action_id.module_tag.is_empty(),
                            Error::<T>::InvalidRolePermission
                        );
                        ensure!(
                            T::InstitutionCapabilityPolicy::allows(
                                cid_number.as_slice(),
                                &spec.business_action_id,
                                spec.operation,
                            ),
                            Error::<T>::InstitutionCapabilityDenied
                        );
                        ensure!(
                            seen_permissions.insert((
                                spec.business_action_id.module_tag.clone(),
                                spec.business_action_id.action_code,
                                spec.operation as u8,
                            )),
                            Error::<T>::DuplicateRolePermission
                        );
                        let module_tag: ModuleTagOf = spec
                            .business_action_id
                            .module_tag
                            .try_into()
                            .map_err(|_| Error::<T>::InvalidRolePermission)?;
                        stored_permissions.push(RoleBusinessPermission {
                            role_subject: RoleSubject {
                                cid_number: cid_number.clone(),
                                role_code: role_code.clone(),
                            },
                            business_action_id: entitybase::BusinessActionId {
                                module_tag,
                                action_code: spec.business_action_id.action_code,
                            },
                            operation: spec.operation,
                        });
                    }
                    let stored_permissions: RolePermissionsOf<T> = stored_permissions
                        .try_into()
                        .map_err(|_| Error::<T>::TooManyRolePermissions)?;
                    let stored_assignments = Self::build_governance_assignments(
                        &cid_number,
                        &role_code,
                        &role,
                        assignments,

                        proposal_id
                            .is_none()
                            .then_some((assignment_source, result_source_ref.as_slice())),
                    )?;
                    role_writes.insert(role_code.clone(), role.clone());
                    permission_writes.insert(role_code.clone(), stored_permissions);
                    created_assignment_writes.insert(role_code.clone(), stored_assignments);
                    final_roles.insert(role_code, role);
                }
                InstitutionRoleMutation::Rename {
                    role_code,
                    role_name,
                } => {
                    ensure!(!role_code.is_empty(), Error::<T>::InvalidRoleCode);
                    ensure!(!role_name.is_empty(), Error::<T>::InvalidRoleName);
                    ensure!(
                        role_name != primitives::institution_constraints::ROLE_NAME_SYSTEM_ADMINISTRATOR,
                        Error::<T>::InvalidRoleName
                    );
                    let role_code: RoleCodeOf = role_code
                        .try_into()
                        .map_err(|_| Error::<T>::InvalidRoleCode)?;
                    ensure!(
                        !primitives::institution_constraints::is_legal_representative_role(
                            role_code.as_slice()
                        ) && (!protected_foundation
                            || primitives::cid::country::citizenchain::fixed_role(
                                role_code.as_slice()
                            )
                            .is_none()),
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                    ensure!(
                        !role_writes.contains_key(&role_code) && !role_deletes.contains(&role_code),
                        Error::<T>::DuplicateGovernanceRoleChange
                    );
                    let mut role = final_roles
                        .get(&role_code)
                        .cloned()
                        .ok_or(Error::<T>::AssignmentRoleNotFound)?;
                    role.role_name = role_name
                        .try_into()
                        .map_err(|_| Error::<T>::InvalidRoleName)?;
                    role_writes.insert(role_code.clone(), role.clone());
                    final_roles.insert(role_code, role);
                }
                InstitutionRoleMutation::Configure {
                    role_code,
                    term_required,
                    seats,
                    role_status,
                } => {
                    let code: RoleCodeOf = role_code
                        .try_into()
                        .map_err(|_| Error::<T>::InvalidRoleCode)?;
                    Self::ensure_policy_role(&cid_number, &code)?;
                    ensure!(
                        (1..=T::MaxRoleEntries::get()).contains(&seats),
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                    ensure!(
                        !role_writes.contains_key(&code) && !role_deletes.contains(&code),
                        Error::<T>::DuplicateGovernanceRoleChange
                    );
                    let mut role = final_roles
                        .get(&code)
                        .cloned()
                        .ok_or(Error::<T>::AssignmentRoleNotFound)?;
                    role.term_required = term_required;
                    role.seats = seats;
                    role.role_status = role_status;
                    role_writes.insert(code.clone(), role.clone());
                    final_roles.insert(code, role);
                }
                InstitutionRoleMutation::Delete { role_code } => {
                    ensure!(!role_code.is_empty(), Error::<T>::InvalidRoleCode);
                    let role_code: RoleCodeOf = role_code
                        .try_into()
                        .map_err(|_| Error::<T>::InvalidRoleCode)?;
                    ensure!(
                        !primitives::institution_constraints::is_legal_representative_role(
                            role_code.as_slice()
                        ) && (!protected_foundation
                            || primitives::cid::country::citizenchain::fixed_role(
                                role_code.as_slice()
                            )
                            .is_none()),
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                    ensure!(
                        final_roles.remove(&role_code).is_some()
                            && !role_writes.contains_key(&role_code)
                            && role_deletes.insert(role_code.clone()),
                        Error::<T>::DuplicateGovernanceRoleChange
                    );
                }
            }
        }

        // 岗位名称在机构内同样唯一；同名多人通过一个岗位的多个任职表达。 / The job title is also unique in the institution; many people with the same name are expressed through multiple positions in one position.
        let mut final_role_names = BTreeSet::new();
        for role in final_roles.values() {
            ensure!(
                final_role_names.insert(role.role_name.clone()),
                Error::<T>::DuplicateRoleName
            );
        }

        let mut assignment_changes = BTreeMap::<RoleCodeOf, RoleAssignmentsOf<T>>::new();
        for change in assignment_changes_input {
            ensure!(!change.role_code.is_empty(), Error::<T>::InvalidRoleCode);
            let role_code: RoleCodeOf = change
                .role_code
                .try_into()
                .map_err(|_| Error::<T>::InvalidRoleCode)?;
            let role = final_roles
                .get(&role_code)
                .ok_or(Error::<T>::AssignmentRoleNotFound)?;
            ensure!(
                !assignment_changes.contains_key(&role_code)
                    && !created_assignment_writes.contains_key(&role_code)
                    && !role_deletes.contains(&role_code),
                Error::<T>::DuplicateGovernanceAssignmentChange
            );
            ensure!(
                change.assignments.len() as u32 <= T::MaxRoleEntries::get(),
                Error::<T>::TooManyInstitutionAssignments
            );
            let bounded = Self::build_governance_assignments(
                &cid_number,
                &role_code,
                role,
                change.assignments,

                proposal_id
                    .is_none()
                    .then_some((assignment_source, result_source_ref.as_slice())),
            )?;
            assignment_changes.insert(role_code, bounded);
        }

        for (role_code, role) in &final_roles {
            let assignments = assignment_changes
                .get(role_code)
                .or_else(|| created_assignment_writes.get(role_code))
                .cloned()
                .unwrap_or_else(|| InstitutionRoleAssignments::<T>::get(&cid_number, role_code));
            if role.role_status == InstitutionRoleStatus::Inactive {
                ensure!(
                    assignments.is_empty(),
                    Error::<T>::InactiveRoleHasAssignments
                );
                continue;
            }
            ensure!(assignments.len() <= role.seats as usize, Error::<T>::FixedRoleSeatsMismatch);
            for assignment in &assignments {
                ensure!(
                    assignment.assignment_status == InstitutionAssignmentStatus::Active,
                    Error::<T>::InitialAssignmentMustBeActive
                );
                Self::ensure_governance_assignment_term(
                    role,
                    assignment.term_start,
                    assignment.term_end,
                )?;
            }
            if primitives::institution_constraints::is_legal_representative_role(
                role_code.as_slice(),
            ) {
                ensure!(assignments.len() <= 1, Error::<T>::FixedRoleSeatsMismatch);
            }
            if protected_foundation {
                if let Some(fixed_role) =
                    primitives::cid::country::citizenchain::fixed_role(role_code.as_slice())
                {
                    let assignments_valid =
                        if primitives::institution_constraints::is_legal_representative_role(
                            role_code.as_slice(),
                        ) {
                            assignments.len() <= 1
                        } else {
                            assignments.len() == fixed_role.seats as usize
                        };
                    ensure!(
                        role.role_status == InstitutionRoleStatus::Active
                            && role.role_name.as_slice() == fixed_role.role_name
                            && assignments_valid,
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                }
            }
        }

        let legal_representative_cid = institution.legal_representative.map(|representative| representative.person_cid);
        let legal_role_code: RoleCodeOf =
            primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::InvalidRoleCode)?;
        let legal_assignments = assignment_changes
            .get(&legal_role_code)
            .cloned()
            .unwrap_or_else(|| InstitutionRoleAssignments::<T>::get(&cid_number, &legal_role_code));
        ensure!(
            match legal_representative_cid {
                Some(person_cid) => {
                    legal_assignments.len() == 1 && legal_assignments[0].person_cid == person_cid
                }
                None => legal_assignments.is_empty(),
            },
            Error::<T>::FixedRoleSeatsMismatch
        );
        let role_mutations_len = (role_writes.len() + role_deletes.len()) as u32;
        let assignment_changes_len = assignment_changes.len() as u32;

        with_transaction(|| {
            for role_code in &role_deletes {
                InstitutionRoles::<T>::remove(&cid_number, role_code);
                InstitutionRolePermissions::<T>::remove(&cid_number, role_code);
                InstitutionRoleAssignments::<T>::remove(&cid_number, role_code);
            }
            for (role_code, role) in &role_writes {
                InstitutionRoles::<T>::insert(&cid_number, role_code, role.clone());
            }
            for (role_code, permissions) in &permission_writes {
                InstitutionRolePermissions::<T>::insert(
                    &cid_number,
                    role_code,
                    permissions.clone(),
                );
                UsedRoleCodes::<T>::insert(&cid_number, role_code, true);
            }
            for (role_code, assignments) in &created_assignment_writes {
                InstitutionRoleAssignments::<T>::insert(
                    &cid_number,
                    role_code,
                    assignments.clone(),
                );
            }
            for (role_code, assignments) in &assignment_changes {
                InstitutionRoleAssignments::<T>::insert(
                    &cid_number,
                    role_code,
                    assignments.clone(),
                );
            }
            InstitutionRoleNonce::<T>::insert(&cid_number, next_role_nonce);
            if proposal_id.is_some()
                && entitybase::business_action::is_ordinary_institution(
                    institution_code,
                    &cid_number,
                )
                && crate::pallet::InstitutionGovernanceThresholds::<T>::contains_key(&cid_number)
            {
                if let Err(error) = Self::ensure_configuration(&cid_number) {
                    return TransactionOutcome::Rollback(Err(error));
                }
            }
            Self::deposit_event(crate::pallet::Event::<T>::InstitutionGovernanceApplied {
                cid_number,
                role_mutations: role_mutations_len,
                assignment_changes: assignment_changes_len,
                legal_representative_updated: false,
                result_source_ref,
            });
            TransactionOutcome::Commit(Ok(()))
        })
    }

    /// 登记并发校验覆盖岗位、权限、任职、岗位 nonce、阈值和机构信息。 / Registration concurrency checks cover roles, permissions, appointments, role nonces, thresholds, and institution information.
    pub fn registration_state_hash(
        cid: &CidNumberOf<T>,
    ) -> Result<[u8; 32], sp_runtime::DispatchError> {
        let institution = Institutions::<T>::get(cid).ok_or(Error::<T>::InstitutionNotFound)?;
        let roles = InstitutionRoles::<T>::iter_prefix(cid)
            .take(T::MaxRoleEntries::get() as usize + 1)
            .collect::<BTreeMap<_, _>>();
        ensure!(
            roles.len() <= T::MaxRoleEntries::get() as usize,
            Error::<T>::TooManyGovernanceChanges
        );
        let permissions = roles
            .keys()
            .map(|role| {
                (
                    role.clone(),
                    InstitutionRolePermissions::<T>::get(cid, role),
                )
            })
            .collect::<Vec<_>>();
        let assignments = roles
            .keys()
            .map(|role| {
                (
                    role.clone(),
                    InstitutionRoleAssignments::<T>::get(cid, role),
                )
            })
            .collect::<Vec<_>>();
        Ok(entitybase::institution_governance::registration_state_hash(
            crate::MODULE_TAG,
            &(
                cid,
                institution,
                roles,
                permissions,
                assignments,
                InstitutionRoleNonce::<T>::get(cid),
                crate::pallet::InstitutionGovernanceThresholds::<T>::get(cid),
            ),
        ))
    }

    /// 权重涵盖当前快照以及本次载荷，遍历上限与实际登记校验相同。 / The weight covers the current snapshot and the current payload, and the traversal upper limit is the same as the actual registration verification.
    pub fn registration_weight(
        cid: &CidNumberOf<T>,
        action: &entitybase::InstitutionRoleRegistration,
    ) -> frame_support::weights::Weight {
        let (n, mut r, mut p, mut a) = action.registration_work();
        // 只读compact长度估价，避免在入池/报价阶段解码整批任职或权限值。 / Read only the compact length to estimate cost; avoid decoding entire appointment or permission values during pool admission or quoting.
        for (role, _) in
            InstitutionRoles::<T>::iter_prefix(cid).take(T::MaxRoleEntries::get() as usize + 1)
        {
            r = r.saturating_add(1);
            p = p.saturating_add(
                InstitutionRolePermissions::<T>::decode_len(cid, &role).unwrap_or(0) as u32,
            );
            a = a.saturating_add(
                InstitutionRoleAssignments::<T>::decode_len(cid, &role).unwrap_or(0) as u32,
            );
        }
        <<T as Config>::WeightInfo as crate::weights::WeightInfo>::register_institution_roles(
            n,
            r,
            p,
            a,
        ).saturating_add(T::DbWeight::get().reads(1))
    }

    /// 受保护任职的已审阅状态包含岗位与专用修订号。 / State reviewed for protected appointments.
    pub fn appointment_state_hash(cid: &CidNumberOf<T>, change: &InstitutionAppointment) -> Option<[u8; 32]> {
        let institution = Institutions::<T>::get(cid)?;
        let lr = RoleCodeOf::try_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()).ok()?;
        let admin = RoleCodeOf::try_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec()).ok()?;
        let commissioners = match change {
            InstitutionAppointment::Commissioners { role, .. } => {
                let code = RoleCodeOf::try_from(role.clone()).ok()?;
                Some(InstitutionRoleAssignments::<T>::get(cid, code))
            }
            _ => None,
        };
        Some(entitybase::institution_governance::registration_state_hash(
            crate::MODULE_TAG,
            &(
                cid,
                institution.legal_representative,
                crate::pallet::InstitutionRegistrarByCid::<T>::get(cid),
                InstitutionRoleAssignments::<T>::get(cid, lr),
                InstitutionRoleAssignments::<T>::get(cid, admin),
                commissioners,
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
    ) -> DispatchResult {
        let now = <T::TimeProvider as UnixTime>::now().as_secs();
        ensure!(request.expires_at > now, Error::<T>::StaleRegistrationState);
        ensure!(Self::appointment_state_hash(&cid, &request.change) == Some(request.expected), Error::<T>::StaleRegistrationState);
        let presidential = actor.as_slice() == presidential_office_cid()
            && actor_role.as_slice() == ROLE_CODE_LEGAL_REPRESENTATIVE
            && T::RegistryAuthority::is_presidential_office_representative(&who);
        Self::ensure_appointment_authority(&who, &cid, &actor, &actor_role, &request.change, presidential)?;
        let next = crate::pallet::AppointmentRevision::<T>::get(&cid)
            .checked_add(1).ok_or(Error::<T>::RoleNonceOverflow)?;
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG, &(&cid, &actor, &actor_role, next, &request),
        );
        match request.change {
            InstitutionAppointment::Representative(change) => {
                ensure!(cid.as_slice() != presidential_office_cid(), Error::<T>::RegistryAuthorityDenied);
                Self::appoint_representative(&cid, change, reference)?;
            }
            InstitutionAppointment::Administrator { previous, person } => {
                Self::appoint_administrator(&cid, previous, person, reference)?;
            }
            InstitutionAppointment::Commissioners { .. } | InstitutionAppointment::Federal { .. } => {
                return Err(Error::<T>::RegistryAuthorityDenied.into());
            }
        }
        crate::pallet::AppointmentRevision::<T>::insert(&cid, next);
        Self::deposit_event(crate::pallet::Event::<T>::InstitutionRolesRegistered { cid_number: cid, submitter: who });
        Ok(())
    }

    fn ensure_appointment_authority(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        actor_role: &RoleCodeOf,
        change: &InstitutionAppointment,
        presidential: bool,
    ) -> DispatchResult {
        if presidential { return Ok(()) }
        let institution = Institutions::<T>::get(cid).ok_or(Error::<T>::InstitutionNotFound)?;
        let registrar = crate::pallet::InstitutionRegistrarByCid::<T>::get(cid).as_ref() == Some(actor)
            && T::RegistryAuthority::can_register_institution_origin(
                who, actor, actor_role, cid, institution.institution_code,
            );
        let local_representative = actor == cid
            && actor_role.as_slice() == ROLE_CODE_LEGAL_REPRESENTATIVE
            && <Self as entitybase::InstitutionRoleQuery<T::AccountId>>::is_active_assignment(cid, who, actor_role);
        let allowed = match change {
            InstitutionAppointment::Representative(_) => registrar,
            InstitutionAppointment::Administrator { person, .. } => {
                registrar || (person.is_some() && local_representative)
            }
            InstitutionAppointment::Commissioners { .. } | InstitutionAppointment::Federal { .. } => false,
        };
        ensure!(allowed, Error::<T>::RegistryAuthorityDenied);
        Ok(())
    }

    pub(crate) fn appoint_representative(
        cid: &CidNumberOf<T>,
        change: InstitutionLegalRepresentativeChange,
        reference: [u8; 32],
    ) -> DispatchResult {
        let role_code = RoleCodeOf::truncate_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec());
        let role = InstitutionRoles::<T>::get(cid, &role_code).ok_or(Error::<T>::AssignmentRoleNotFound)?;
        let previous = Institutions::<T>::get(cid).ok_or(Error::<T>::InstitutionNotFound)?.legal_representative;
        let mut assignments = RoleAssignmentsOf::<T>::default();
        let representative = match change {
            InstitutionLegalRepresentativeChange::Set { family_name, given_name, person_cid } => {
                ensure!(entitybase::valid_legal_representative_name(&family_name)
                    && entitybase::valid_legal_representative_name(&given_name), Error::<T>::EmptyLegalRepresentativeName);
                ensure!(previous.as_ref().is_none_or(|old| old.person_cid.as_slice() != person_cid
                    || old.family_name.as_slice() != family_name || old.given_name.as_slice() != given_name),
                    Error::<T>::GovernanceResultEmpty);
                let assigned = Self::appointment_record(&role, person_cid, 0, 0, reference)?;
                let representative = entitybase::LegalRepresentative {
                    family_name: family_name.try_into().map_err(|_| Error::<T>::EmptyLegalRepresentativeName)?,
                    given_name: given_name.try_into().map_err(|_| Error::<T>::EmptyLegalRepresentativeName)?,
                    person_cid: assigned.person_cid.clone(),
                };
                assignments.try_push(assigned).map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
                Some(representative)
            }
            InstitutionLegalRepresentativeChange::Clear => {
                ensure!(previous.is_some(), Error::<T>::GovernanceResultEmpty);
                None
            }
        };
        Institutions::<T>::mutate(cid, |info| {
            if let Some(info) = info { info.legal_representative = representative; }
        });
        InstitutionRoleAssignments::<T>::insert(cid, &role_code, assignments);
        Ok(())
    }

    fn appoint_administrator(
        cid: &CidNumberOf<T>,
        previous: Option<Vec<u8>>,
        person: Option<Vec<u8>>,
        reference: [u8; 32],
    ) -> DispatchResult {
        ensure!(previous != person, Error::<T>::GovernanceResultEmpty);
        let role = Self::system_administrator(cid).ok_or(Error::<T>::AssignmentRoleNotFound)?;
        InstitutionRoleAssignments::<T>::try_mutate(cid, &role.role_code, |rows| {
            if let Some(person) = person.as_ref() {
                ensure!(rows.iter().all(|row| row.person_cid.as_slice() != person), Error::<T>::DuplicateAssignment);
            }
            match (previous, person) {
                (Some(old), replacement) => {
                    let index = rows.iter().position(|row| row.person_cid.as_slice() == old)
                        .ok_or(Error::<T>::InvalidAssignmentPerson)?;
                    if let Some(person) = replacement {
                        rows[index] = Self::appointment_record(&role, person, 0, 0, reference)?;
                    } else {
                        rows.remove(index);
                    }
                }
                (None, Some(person)) => {
                    ensure!(rows.len() < role.seats as usize, Error::<T>::FixedRoleSeatsMismatch);
                    rows.try_push(Self::appointment_record(&role, person, 0, 0, reference)?)
                        .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
                }
                (None, None) => return Err(Error::<T>::GovernanceResultEmpty.into()),
            }
            Ok(())
        })
    }

    fn appointment_record(
        role: &InstitutionRoleOf<T>,
        person: Vec<u8>,
        start: u32,
        end: u32,
        reference: [u8; 32],
    ) -> Result<crate::institution::role::InstitutionAssignmentOf<T>, sp_runtime::DispatchError> {
        ensure!(role.role_status == InstitutionRoleStatus::Active, Error::<T>::AssignmentRoleNotFound);
        ensure!(Self::has_person_binding(&person), Error::<T>::InvalidAssignmentPerson);
        Self::ensure_governance_assignment_term(role, start, end)?;
        Ok(InstitutionAssignment {
            cid_number: role.cid_number.clone(),
            person_cid: person.try_into().map_err(|_| Error::<T>::InvalidAssignmentPerson)?,
            role_code: role.role_code.clone(),
            term_start: start,
            term_end: end,
            assignment_source: InstitutionAssignmentSource::NominationAppointment,
            assignment_source_ref: reference.to_vec().try_into().map_err(|_| Error::<T>::AssignmentSourceRefEmpty)?,
            assignment_status: InstitutionAssignmentStatus::Active,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_registration(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        action: entitybase::InstitutionRoleRegistration,
        actor_cid: Vec<u8>,
        actor_role: Vec<u8>,
        expected_state_hash: [u8; 32],
    ) -> DispatchResult {
        let institution = Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
        ensure!(
            crate::pallet::InstitutionRegistrarByCid::<T>::get(&cid)
                .is_some_and(|registered| registered.as_slice() == actor_cid.as_slice()),
            Error::<T>::RegistryAuthorityDenied
        );
        Self::ensure_lifecycle_institution_code(&institution.institution_code)?;
        ensure!(
            T::RegistryAuthority::can_register_institution_origin(
                &who,
                &actor_cid,
                &actor_role,
                &cid,
                institution.institution_code
            ),
            Error::<T>::RegistryAuthorityDenied
        );
        ensure!(
            Self::registration_state_hash(&cid)? == expected_state_hash,
            Error::<T>::StaleRegistrationState
        );
        // 钱包维护与岗位配置是不同动作；登记方的原签名覆盖完整状态指纹。 / Wallet maintenance and role configuration are different actions; the registrant's original signature covers the complete state fingerprint.
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG,
            &(
                &who,
                &cid,
                &action,
                &actor_cid,
                &actor_role,
                expected_state_hash,
            ),
        );
        let assignments = action.assignment_changes;
        ensure!(
            assignments.len() <= T::MaxRoleEntries::get() as usize,
            Error::<T>::TooManyGovernanceChanges
        );
        ensure!(!assignments.is_empty(), Error::<T>::GovernanceResultEmpty);
        with_transaction(|| {
            let apply = || -> DispatchResult {
                Self::apply_role_changes(
                    institution.institution_code,
                    cid.to_vec(),
                    Vec::new(),
                    assignments,
                    None,
                    reference.to_vec(),
                    None,
                    false,
                )?;
                if crate::pallet::InstitutionGovernanceThresholds::<T>::contains_key(&cid) {
                    Self::ensure_registration_configuration(&cid)?;
                }
                Self::deposit_event(crate::pallet::Event::<T>::InstitutionRolesRegistered {
                    cid_number: cid,
                        submitter: who,
                });
                Ok(())
            };
            match apply() {
                Ok(()) => TransactionOutcome::Commit(Ok(())),
                Err(error) => TransactionOutcome::Rollback(Err(error)),
            }
        })
    }

    /// 阈值来自显式机构配置，按有效岗位票据校验；不由管理员钱包人数推导。 / The threshold comes from the explicit institutional configuration and is verified according to the valid position bill; it is not derived from the number of people in the administrator's wallet.
    fn ensure_registration_configuration(cid: &CidNumberOf<T>) -> DispatchResult {
        let info = Institutions::<T>::get(cid).ok_or(Error::<T>::InstitutionNotFound)?;
        if entitybase::business_action::is_ordinary_institution(info.institution_code, cid) {
            return Self::ensure_configuration(cid);
        }
        let threshold = crate::pallet::InstitutionGovernanceThresholds::<T>::get(cid)
            .ok_or(Error::<T>::MissingInitialConfiguration)?;
        let action = entitybase::BusinessActionId {
            module_tag: crate::MODULE_TAG.to_vec(),
            action_code: entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
        };
        let mut proposer = false;
        let mut voters = 0u32;
        let mut role_count = 0u32;
        for (code, role) in
            InstitutionRoles::<T>::iter_prefix(cid).take(T::MaxRoleEntries::get() as usize + 1)
        {
            role_count = role_count.saturating_add(1);
            ensure!(
                role_count <= T::MaxRoleEntries::get(),
                Error::<T>::TooManyGovernanceChanges
            );
            let assignments = InstitutionRoleAssignments::<T>::get(cid, &code);
            if role.role_status == InstitutionRoleStatus::Inactive {
                ensure!(
                    assignments.is_empty(),
                    Error::<T>::InactiveRoleHasAssignments
                );
                continue;
            }
            let active = assignments
                .iter()
                .filter(|assignment| Self::is_assignment_effective(&role, assignment) && Self::has_person_binding(&assignment.person_cid))
                .count() as u32;
            let subject = RoleSubject {
                cid_number: cid.to_vec(),
                role_code: code.to_vec(),
            };
            if <Self as entitybase::InstitutionRoleAuthorizationQuery<T::AccountId>>::role_has_permission(&subject, &action, entitybase::RolePermissionOperation::Propose) {
                proposer |= active > 0;
            }
            if <Self as entitybase::InstitutionRoleAuthorizationQuery<T::AccountId>>::role_has_permission(&subject, &action, entitybase::RolePermissionOperation::Vote) {
                voters = voters.saturating_add(active);
            }
        }
        ensure!(
            proposer
                && voters >= 2
                && threshold > 0
                && threshold <= voters
                && u64::from(threshold).saturating_mul(2) > u64::from(voters),
            Error::<T>::InvalidThreshold
        );
        Ok(())
    }

    fn build_governance_assignments(
        cid_number: &CidNumberOf<T>,
        role_code: &RoleCodeOf,
        role: &InstitutionRoleOf<T>,
        targets: Vec<entitybase::InstitutionAssignmentTarget>,
        requested_source: Option<(InstitutionAssignmentSource, &[u8])>,
    ) -> Result<RoleAssignmentsOf<T>, sp_runtime::DispatchError> {
        ensure!(
            targets.len() <= role.seats as usize,
            Error::<T>::FixedRoleSeatsMismatch
        );
        let previous = if requested_source.is_some() {
            InstitutionRoleAssignments::<T>::get(cid_number, role_code)
                .into_iter()
                .map(|assignment| (assignment.person_cid.to_vec(), assignment))
                .collect::<BTreeMap<_, _>>()
        } else {
            BTreeMap::new()
        };
        let mut seen_persons = BTreeSet::new();
        let mut stored_assignments = Vec::with_capacity(targets.len());
        for target in targets {
            ensure!(
                Self::has_person_binding(&target.person_cid),
                Error::<T>::InvalidAssignmentPerson
            );
            ensure!(
                target.assignment_status == InstitutionAssignmentStatus::Active,
                Error::<T>::InitialAssignmentMustBeActive
            );
            ensure!(
                match requested_source {
                    Some((source, reference)) => {
                        (target.assignment_source == source
                            && target.assignment_source_ref.as_slice() == reference)
                            || previous
                                .get(&target.person_cid)
                                .is_some_and(|stored| Self::same_assignment(stored, &target))
                    }
                    None => matches!(
                        target.assignment_source,
                        InstitutionAssignmentSource::PopularElection
                            | InstitutionAssignmentSource::MutualElection
                            | InstitutionAssignmentSource::NominationAppointment
                            | InstitutionAssignmentSource::InstitutionGovernance
                    ),
                },
                Error::<T>::InvalidAssignmentSource
            );
            ensure!(
                !target.assignment_source_ref.is_empty(),
                Error::<T>::AssignmentSourceRefEmpty
            );
            ensure!(
                seen_persons.insert(target.person_cid.clone()),
                Error::<T>::DuplicateAssignment
            );
            Self::ensure_governance_assignment_term(role, target.term_start, target.term_end)?;
            let assignment_source_ref: AssignmentSourceRefOf = target
                .assignment_source_ref
                .try_into()
                .map_err(|_| Error::<T>::AssignmentSourceRefEmpty)?;
            stored_assignments.push(InstitutionAssignment {
                cid_number: cid_number.clone(),
                person_cid: target.person_cid.try_into().map_err(|_| Error::<T>::InvalidAssignmentPerson)?,
                role_code: role_code.clone(),
                term_start: target.term_start,
                term_end: target.term_end,
                assignment_source: target.assignment_source,
                assignment_source_ref,
                assignment_status: target.assignment_status,
            });
        }
        stored_assignments
            .try_into()
            .map_err(|_| Error::<T>::TooManyInstitutionAssignments.into())
    }

    /// 存量任职逐字段相同时才保留来源，不能借旧引用改人或改任期。 / The source can only be retained when the fields of the stock position are the same, and the old reference cannot be used to change the person or change the term of office.
    fn same_assignment(
        stored: &crate::institution::role::InstitutionAssignmentOf<T>,
        target: &entitybase::InstitutionAssignmentTarget,
    ) -> bool {
        stored.person_cid.as_slice() == target.person_cid.as_slice()
            && stored.term_start == target.term_start
            && stored.term_end == target.term_end
            && stored.assignment_source == target.assignment_source
            && stored.assignment_status == target.assignment_status
            && stored.assignment_source_ref.as_slice() == target.assignment_source_ref.as_slice()
    }

    fn ensure_governance_assignment_term(
        role: &InstitutionRoleOf<T>,
        term_start: u32,
        term_end: u32,
    ) -> DispatchResult {
        if role.term_required {
            ensure!(
                term_start > 0 && term_end >= term_start,
                Error::<T>::InvalidAssignmentTerm
            );
        } else {
            ensure!(
                term_start == 0 && term_end == 0,
                Error::<T>::UnexpectedAssignmentTerm
            );
        }
        Ok(())
    }
}
