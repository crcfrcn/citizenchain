//! 校验机构联署并原子应用配置。 / Verify institution approvals and apply configuration atomically.

use manage::approval::configuration_approved;
extern crate alloc;

use crate::weights::WeightInfo as _;
use crate::{
    pallet::*,
    roles::{ModuleTagOf, RoleCodeOf, RolePermissionsOf},
};
use alloc::{collections::BTreeSet, vec::Vec};
use codec::Encode;
use voteengine::CitizenIdentityReader as _;
use entitybase::{
    business_action::ACTION_INSTITUTION_CLOSE,
    institution_governance::{
        ConfigurationRequest, ConfigurationState, RoleApproval,
        MAX_POLICY_PERMISSIONS, MAX_POLICY_ROLES,
    },
    InstitutionCapabilityPolicy as _, InstitutionPolicyAction, InstitutionRoleStatus,
    RegistryAuthority as _, RoleBusinessPermission, RolePermissionOperation, RoleSubject,
};
use frame_support::traits::UnixTime;
use frame_support::{dispatch::DispatchResult, ensure, traits::Get};

entitybase::impl_configuration_state!();

impl<T: Config> Pallet<T> {
    pub(crate) fn ensure_configuration(cid: &CidNumberOf<T>) -> DispatchResult {
        let threshold = InstitutionGovernanceThresholds::<T>::get(cid);
        let actions = [(crate::MODULE_TAG, ACTION_INSTITUTION_CLOSE)];
        let mut proposers = [false; 1];
        let mut voters = [0u32; 1];
        let mut configured = [false; 1];
        let federal = entitybase::institution::is_federal_government_institution(cid);
        let mut role_count = 0u32;
        let mut permission_count = 0u32;
        let mut assignment_count = 0u32;
        let administrator = Self::system_administrator(cid)
            .filter(|role| InstitutionRolePermissions::<T>::contains_key(cid, &role.role_code))
            .map(|role| (role.role_code.clone(), role));
        for (code, role) in InstitutionRoles::<T>::iter_prefix(cid)
            .chain(administrator)
            .take(MAX_POLICY_ROLES as usize + 1)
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
        Self::write_policy(cid, action)
    }

    fn write_policy(cid: &CidNumberOf<T>, action: &InstitutionPolicyAction) -> DispatchResult {
        ensure!(
            action.encoded_size() <= <T as voteengine::Config>::MaxProposalDataLen::get() as usize,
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
            Self::ensure_policy_role(cid, &role)?;

            ensure!(
                seen.insert(role.clone()),
                Error::<T>::DuplicateGovernanceRoleChange
            );
            ensure!(
                !change.permissions.is_empty(),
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
        Self::ensure_configuration(cid)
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
            request.encoded_size() <= <T as voteengine::Config>::MaxProposalDataLen::get() as usize,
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

        Self::commit_configuration(cid, request)
    }

    /// 调用方先按自己的授权规则批准，所有写入在同一存储事务提交。
    /// The caller checks its approval rule before committing the configuration transaction.
    pub(crate) fn commit_configuration(
        cid: CidNumberOf<T>,
        request: ConfigurationRequest,
    ) -> DispatchResult {
        let revision = ConfigurationRevision::<T>::get(&cid)
            .checked_add(1)
            .ok_or(Error::<T>::RoleNonceOverflow)?;
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG,
            &(&cid, revision, &request),
        );
        let change = request.change;
        let roles = !change.role_mutations.is_empty() || !change.assignment_changes.is_empty();
        ensure!(
            roles || change.policy.is_some(),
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
                Some(entitybase::InstitutionAssignmentSource::InstitutionGovernance),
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
