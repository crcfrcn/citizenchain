//! 机构配置的共同签署校验和原子执行。 / Validate and apply jointly signed institution configuration.

extern crate alloc;

use crate::weights::WeightInfo as _;
use crate::{
    institution::role::{ModuleTagOf, RoleCodeOf, RolePermissionsOf},
    pallet::*,
};
use alloc::{collections::BTreeSet, vec::Vec};
use codec::Encode;
use engingcore::CitizenIdentityReader as _;
use entitybase::{
    business_action::{ACTION_INSTITUTION_CLOSE, ACTION_MULTISIG_TRANSFER, MODULE_MULTISIG},
    institution_governance::{
        configuration_approved, ConfigurationRequest, ConfigurationSigner, ConfigurationState,
        RoleApproval, MAX_POLICY_PERMISSIONS, MAX_POLICY_ROLES,
    },
    InstitutionCapabilityPolicy as _, InstitutionPolicyAction, InstitutionRoleStatus,
    RegistryAuthority as _, RoleBusinessPermission, RolePermissionOperation, RoleSubject,
};
use frame_support::traits::UnixTime;
use frame_support::{dispatch::DispatchResult, ensure, traits::Get};
use primitives::institution_constraints::{
    ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR,
};

impl<T: Config> Pallet<T> {
    /// 入池阶段只读compact长度，预算包括原状态、暂存目标及完整载荷。 / During pool admission, read only compact lengths; the budget includes the original state, temporarily stored target, and complete payload.
    pub fn policy_state_weight(cid: &CidNumberOf<T>, bytes: u32) -> frame_support::weights::Weight {
        let (mut roles, mut permissions, mut assignments) = (0u32, 0u32, 0u32);
        for (code, _) in InstitutionRoles::<T>::iter_prefix(cid).take(MAX_POLICY_ROLES as usize + 1)
        {
            roles = roles.saturating_add(1);
            permissions = permissions.saturating_add(
                InstitutionRolePermissions::<T>::decode_len(cid, &code).unwrap_or(0) as u32,
            );
            assignments = assignments.saturating_add(
                InstitutionRoleAssignments::<T>::decode_len(cid, &code).unwrap_or(0) as u32,
            );
        }
        <T as Config>::WeightInfo::policy_state(
            roles,
            permissions,
            assignments,
            bytes.saturating_add(255) / 256,
        )
    }

    /// 只能修改由本机构分配且永久占用岗位码的普通岗位。 / Change only ordinary roles whose codes this institution allocated and permanently reserved.
    pub(crate) fn ensure_policy_role(cid: &CidNumberOf<T>, role: &RoleCodeOf) -> DispatchResult {
        ensure!(
            role.starts_with(b"R_") && UsedRoleCodes::<T>::get(cid, role),
            Error::<T>::InstitutionPolicyDenied
        );
        let stored =
            InstitutionRoles::<T>::get(cid, role).ok_or(Error::<T>::AssignmentRoleNotFound)?;
        ensure!(
            stored.cid_number == *cid && stored.role_code == *role,
            Error::<T>::RoleCidMismatch
        );
        Ok(())
    }

    /// 当前原生内部业务共同使用一个阈值；链下岗位不进入本表或选民分母。 / At present, the native internal business uses a threshold together; off-chain positions do not enter this table or the voter denominator.
    pub(crate) fn ensure_configuration(cid: &CidNumberOf<T>) -> DispatchResult {
        let threshold = InstitutionGovernanceThresholds::<T>::get(cid);
        let actions = [
            (crate::MODULE_TAG, ACTION_INSTITUTION_CLOSE),
            (MODULE_MULTISIG, ACTION_MULTISIG_TRANSFER),
        ];
        let mut proposers = [false; 2];
        let mut voters = [0u32; 2];
        let mut configured = [false; 2];
        let federal = primitives::institution_constraints::is_federal_government_institution(cid);
        let mut role_count = 0u32;
        let mut permission_count = 0u32;
        let mut assignment_count = 0u32;
        let administrator = Self::system_administrator(cid)
            .filter(|role| InstitutionRolePermissions::<T>::contains_key(cid, &role.role_code))
            .map(|role| (role.role_code.clone(), role));
        for (code, role) in InstitutionRoles::<T>::iter_prefix(cid)
            .chain(administrator).take(MAX_POLICY_ROLES as usize + 1)
        {
            role_count = role_count.saturating_add(1);
            ensure!(
                role_count <= MAX_POLICY_ROLES.min(T::MaxRoleEntries::get()),
                Error::<T>::TooManyGovernanceChanges
            );
            ensure!(
                role.cid_number == *cid && role.role_code == code,
                Error::<T>::RoleCidMismatch
            );
            let permissions = InstitutionRolePermissions::<T>::get(cid, &code);
            if !federal || code.starts_with(b"R_") {
                permission_count = permission_count.saturating_add(permissions.len() as u32);
            }
            ensure!(
                permission_count <= MAX_POLICY_PERMISSIONS,
                Error::<T>::TooManyRolePermissions
            );
            let assignments = InstitutionRoleAssignments::<T>::get(cid, &code);
            assignment_count = assignment_count.saturating_add(assignments.len() as u32);
            ensure!(
                assignment_count <= T::MaxRoleEntries::get(),
                Error::<T>::TooManyInstitutionAssignments
            );
            ensure!(
                assignments.len() <= role.seats as usize,
                Error::<T>::FixedRoleSeatsMismatch
            );
            if role.role_status == InstitutionRoleStatus::Inactive {
                ensure!(
                    assignments.is_empty(),
                    Error::<T>::InactiveRoleHasAssignments
                );
                continue;
            }
            let mut persons = BTreeSet::new();
            let mut active = 0u32;
            for assignment in &assignments {
                ensure!(
                    assignment.cid_number == *cid && assignment.role_code == code,
                    Error::<T>::AssignmentCidMismatch
                );
                ensure!(
                    persons.insert(assignment.person_cid.clone()),
                    Error::<T>::DuplicateAssignment
                );
                if role.role_status == InstitutionRoleStatus::Active
                    && Self::is_assignment_effective(&role, assignment)
                {
                    // 与真正建案相同：缺绑定不得被过滤后降低分母。 / As with actual proposal creation, missing bindings must not be filtered out to reduce the denominator.
                    ensure!(
                        Self::has_person_binding(&assignment.person_cid),
                        Error::<T>::InvalidAssignmentPerson
                    );
                    active = active.saturating_add(1);
                }
            }
            for permission in &permissions {
                ensure!(
                    permission.role_subject.cid_number == *cid
                        && permission.role_subject.role_code == code,
                    Error::<T>::InvalidRolePermission
                );
                for (index, (module, action)) in actions.iter().enumerate() {
                    if permission.business_action_id.module_tag.as_slice() == *module
                        && permission.business_action_id.action_code == *action
                    {
                        configured[index] = true;
                        match permission.operation {
                            RolePermissionOperation::Propose => proposers[index] |= active > 0,
                            RolePermissionOperation::Vote => {
                                voters[index] = voters[index].saturating_add(active)
                            }
                        }
                    }
                }
            }
        }
        for index in 0..actions.len() {
            if configured[index] {
                let threshold = threshold.ok_or(Error::<T>::MissingInitialConfiguration)?;
                let count = voters[index];
                ensure!(
                    proposers[index]
                        && count >= 2
                        && threshold > 0
                        && threshold <= count
                        && u64::from(threshold) * 2 > u64::from(count),
                    Error::<T>::InvalidThreshold
                );
            }
        }
        Ok(())
    }

    /// 暂存目标后复用同一最终校验；调用者必须持有存储事务，失败全部回滚。 / Temporarily store the target and reuse the same final validation; the caller must hold a storage transaction, and any failure rolls back all changes.
    pub(crate) fn apply_policy(
        cid: &CidNumberOf<T>,
        action: &InstitutionPolicyAction,
    ) -> DispatchResult {
        Self::write_policy(cid, action, false)
    }

    pub(crate) fn apply_government_permissions(
        cid: &CidNumberOf<T>,
        role_code: Vec<u8>,
        permissions: Vec<entitybase::institution_governance::RolePermissionSpec>,
    ) -> DispatchResult {
        Self::write_policy(cid, &InstitutionPolicyAction {
            permission_changes: alloc::vec![entitybase::institution_governance::RolePermissionChange { role_code, permissions }],
            threshold: None,
        }, true)
    }

    fn write_policy(
        cid: &CidNumberOf<T>,
        action: &InstitutionPolicyAction,
        government: bool,
    ) -> DispatchResult {
        ensure!(
            action.encoded_size() <= <T as engingcore::Config>::MaxProposalDataLen::get() as usize,
            Error::<T>::TooManyGovernanceChanges
        );
        ensure!(
            !action.permission_changes.is_empty() || action.threshold.is_some(),
            Error::<T>::GovernanceResultEmpty
        );
        ensure!(
            action.permission_changes.len() <= MAX_POLICY_ROLES as usize,
            Error::<T>::TooManyGovernanceChanges
        );
        let mut seen = BTreeSet::new();
        for change in &action.permission_changes {
            let role: RoleCodeOf = change
                .role_code
                .clone()
                .try_into()
                .map_err(|_| Error::<T>::InvalidRoleCode)?;
            if government {
                ensure!(Self::role_definition(cid, &role).is_some(), Error::<T>::AssignmentRoleNotFound);
            } else {
                Self::ensure_policy_role(cid, &role)?;
            }
            ensure!(
                seen.insert(role.clone()),
                Error::<T>::DuplicateGovernanceRoleChange
            );
            ensure!(
                government || !change.permissions.is_empty(),
                Error::<T>::RolePermissionsEmpty
            );
            ensure!(
                change.permissions.len() <= MAX_POLICY_PERMISSIONS as usize,
                Error::<T>::TooManyRolePermissions
            );
            let mut unique = BTreeSet::new();
            let mut permissions = Vec::with_capacity(change.permissions.len());
            for spec in &change.permissions {
                ensure!(
                    !spec.business_action_id.module_tag.is_empty(),
                    Error::<T>::InvalidRolePermission
                );
                ensure!(
                    T::InstitutionCapabilityPolicy::allows(
                        cid,
                        &spec.business_action_id,
                        spec.operation
                    ),
                    Error::<T>::InstitutionCapabilityDenied
                );
                ensure!(
                    unique.insert((
                        spec.business_action_id.module_tag.clone(),
                        spec.business_action_id.action_code,
                        spec.operation as u8
                    )),
                    Error::<T>::DuplicateRolePermission
                );
                let module_tag: ModuleTagOf = spec
                    .business_action_id
                    .module_tag
                    .clone()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidRolePermission)?;
                permissions.push(RoleBusinessPermission {
                    role_subject: RoleSubject {
                        cid_number: cid.clone(),
                        role_code: role.clone(),
                    },
                    business_action_id: entitybase::BusinessActionId {
                        module_tag,
                        action_code: spec.business_action_id.action_code,
                    },
                    operation: spec.operation,
                });
            }
            let permissions: RolePermissionsOf<T> = permissions
                .try_into()
                .map_err(|_| Error::<T>::TooManyRolePermissions)?;
            InstitutionRolePermissions::<T>::insert(cid, role, permissions);
        }
        if let Some(threshold) = action.threshold {
            InstitutionGovernanceThresholds::<T>::insert(cid, threshold);
        }
        // 固定政府岗位的业务授权按单个岗位校验。 / Validate a fixed government role's business grants at that role.
        if government { Ok(()) } else { Self::ensure_configuration(cid) }
    }

    pub fn configuration_state(cid: &CidNumberOf<T>) -> Option<ConfigurationState> {
        let info = Institutions::<T>::get(cid)?;
        let mut signers = Vec::new();
        if let Some(lr) = info.legal_representative {
            let people = Self::snapshot_role_persons(cid, ROLE_CODE_LEGAL_REPRESENTATIVE);
            if let [person] = people.as_slice() {
                if person.as_slice() == lr.person_cid.as_slice() && Self::has_person_binding(person) {
                    signers.push(ConfigurationSigner {
                        role: ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(),
                        person: person.clone(),
                    });
                }
            }
        }
        signers.extend(
            Self::snapshot_role_persons(cid, ROLE_CODE_SYSTEM_ADMINISTRATOR)
                .into_iter()
                .filter(|person| Self::has_person_binding(person))
                .map(|person| ConfigurationSigner {
                    role: ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec(),
                    person,
                }),
        );
        signers.sort();
        signers.dedup();
        let hash = entitybase::institution_governance::registration_state_hash(
            crate::MODULE_TAG,
            &(
                Self::registration_state_hash(cid).ok()?,
                ConfigurationRevision::<T>::get(cid),
                AppointmentRevision::<T>::get(cid),
                &signers,
            ),
        );
        Some(ConfigurationState { hash, signers })
    }

    pub fn configuration_weight(
        cid: &CidNumberOf<T>,
        request: &ConfigurationRequest,
        approvals: usize,
    ) -> frame_support::weights::Weight {
        use frame_support::weights::Weight;
        let state = Self::policy_state_weight(cid, request.encoded_size() as u32);
        let appointments = request
            .change
            .assignment_changes
            .iter()
            .map(|c| c.assignments.len() as u64)
            .chain(request.change.role_mutations.iter().filter_map(|m| {
                if let entitybase::InstitutionRoleMutation::Create { assignments, .. } = m {
                    Some(assignments.len() as u64)
                } else {
                    None
                }
            }))
            .fold(0u64, u64::saturating_add);
        let weights = T::DbWeight::get();
        Weight::from_parts(state.ref_time().saturating_mul(4), state.proof_size())
            .saturating_add(Weight::from_parts(400_000_000, 180_000))
            .saturating_add(
                Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals as u64),
            )
            .saturating_add(weights.reads_writes(16, 6))
            .saturating_add(weights.reads(8).saturating_mul(appointments))
    }

    pub(crate) fn apply_configuration(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        role: RoleCodeOf,
        request: ConfigurationRequest,
        approvals: Vec<RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        ensure!(
            request.expires_at > <T::TimeProvider as UnixTime>::now().as_secs(),
            Error::<T>::StalePolicyState
        );
        ensure!(
            request.encoded_size() <= <T as engingcore::Config>::MaxProposalDataLen::get() as usize,
            Error::<T>::TooManyGovernanceChanges
        );
        let state = Self::configuration_state(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
        ensure!(state.hash == request.expected, Error::<T>::StalePolicyState);
        let genesis = frame_system::Pallet::<T>::block_hash(
            frame_system::pallet_prelude::BlockNumberFor::<T>::default(),
        );
        ensure!(
            configuration_approved(
                &genesis,
                &cid,
                &request,
                &state.signers,
                &approvals,
                &who,
                &role,
                |wallet| T::CitizenIdentityReader::person_cid(wallet).map(|cid| cid.to_vec()),
                T::RegistryAuthority::verify_role_signature,
            ),
            Error::<T>::PermissionDenied
        );

        let revision = ConfigurationRevision::<T>::get(&cid)
            .checked_add(1)
            .ok_or(Error::<T>::RoleNonceOverflow)?;
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG,
            &(&cid, revision, &request),
        );
        let mut change = request.change;
        let mut commissioners_changed = false;
        if Institutions::<T>::get(&cid).is_some_and(|info| info.institution_code == *b"CREG") {
            use primitives::institution_constraints::ROLE_CODE_CITY_REGISTRY_COMMISSIONER;
            let mut commissioner = None;
            let mut ordinary = Vec::new();
            for assignment in core::mem::take(&mut change.assignment_changes) {
                if assignment.role_code == ROLE_CODE_CITY_REGISTRY_COMMISSIONER {
                    ensure!(commissioner.replace(assignment.assignments).is_none(), Error::<T>::DuplicateGovernanceAssignmentChange);
                } else {
                    ordinary.push(assignment);
                }
            }
            if let Some(members) = commissioner {
                Self::appoint_commissioners(&cid, ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
                    members.into_iter().map(|a| entitybase::institution_governance::CommissionerAppointment {
                        person: a.person_cid, term_start: a.term_start, term_end: a.term_end,
                    }).collect(), reference)?;
                commissioners_changed = true;
            }
            change.assignment_changes = ordinary;
        }
        let roles = !change.role_mutations.is_empty() || !change.assignment_changes.is_empty();
        ensure!(
            commissioners_changed || roles || change.policy.is_some(),
            Error::<T>::GovernanceResultEmpty
        );
        if roles {
            for mutation in &change.role_mutations {
                use entitybase::InstitutionRoleMutation::{Configure, Create, Delete, Rename};
                match mutation {
                    Create { .. } => (),
                    Configure { role_code, .. }
                    | Delete { role_code }
                    | Rename { role_code, .. } => {
                        let code = RoleCodeOf::try_from(role_code.clone())
                            .map_err(|_| Error::<T>::InvalidRoleCode)?;
                        Self::ensure_policy_role(&cid, &code)?;
                    }
                }
            }
            for change in &change.assignment_changes {
                let code = RoleCodeOf::try_from(change.role_code.clone())
                    .map_err(|_| Error::<T>::InvalidRoleCode)?;
                Self::ensure_policy_role(&cid, &code)?;
            }
            let info = Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
            Self::apply_role_changes(
                info.institution_code,
                cid.to_vec(),
                change.role_mutations,
                change.assignment_changes,
                None,
                reference.to_vec(),
                None,
                true,
            )?;
        }
        if let Some(policy) = change.policy {
            Self::apply_policy(&cid, &policy)?;
        } else if roles {
            Self::ensure_configuration(&cid)?;
        }
        ConfigurationRevision::<T>::insert(&cid, revision);
        Self::deposit_event(Event::<T>::InstitutionConfigured {
            cid_number: cid,
            revision,
            reference,
        });
        Ok(())
    }
}
