//! 私权机构岗位、任职名册和权限记录。 / Private roles, rosters and permissions.

extern crate alloc;

use alloc::{collections::BTreeMap, vec::Vec};
use voteengine::{types::CidNumber, CitizenIdentityReader as _};
use entitybase::roles::{
    ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT, ROLE_CODE_SYSTEM_ADMINISTRATOR,
};
use entitybase::InstitutionRoleMutation;
use entitybase::{
    BusinessActionId, InstitutionAssignment, InstitutionAssignmentSource,
    InstitutionAssignmentStatus, InstitutionCapabilityPolicy as _, InstitutionRole,
    InstitutionRoleAuthorizationQuery, InstitutionRoleQuery, InstitutionRoleStatus,
    RoleBusinessPermission, RolePermissionOperation, RoleSubject, ASSIGNMENT_SOURCE_REF_MAX_BYTES,
    BUSINESS_MODULE_TAG_MAX_BYTES, INSTITUTION_ROLE_CODE_MAX_BYTES, MAX_ROLE_PERMISSIONS_PER_ROLE,
};
use frame_support::storage::{with_transaction, TransactionOutcome};
use frame_support::traits::Get;
use frame_support::{
    dispatch::DispatchResult,
    ensure,
    traits::{ConstU32, UnixTime},
    BoundedVec,
};
use sp_std::collections::btree_set::BTreeSet;

use crate::pallet::{
    AccountNameOf, CidNumberOf, Config, Error, InstitutionRoleAssignments, InstitutionRoleNonce,
    InstitutionRolePermissions, InstitutionRoles, Institutions, Pallet, UsedRoleCodes,
};

pub type RoleCodeOf = BoundedVec<u8, ConstU32<INSTITUTION_ROLE_CODE_MAX_BYTES>>;
pub type AssignmentSourceRefOf = BoundedVec<u8, ConstU32<ASSIGNMENT_SOURCE_REF_MAX_BYTES>>;
pub type ModuleTagOf = BoundedVec<u8, ConstU32<BUSINESS_MODULE_TAG_MAX_BYTES>>;
pub type InstitutionRoleOf<T> = InstitutionRole<CidNumberOf<T>, RoleCodeOf, AccountNameOf<T>>;
pub type InstitutionRolesOf<T> = BoundedVec<InstitutionRoleOf<T>, <T as Config>::MaxRoleEntries>;
pub type InstitutionAssignmentOf<T> =
    InstitutionAssignment<CidNumberOf<T>, RoleCodeOf, AssignmentSourceRefOf>;
pub type RoleAssignmentsOf<T> =
    BoundedVec<InstitutionAssignmentOf<T>, <T as Config>::MaxRoleEntries>;
pub type RolePermissionOf<T> = RoleBusinessPermission<CidNumberOf<T>, RoleCodeOf, ModuleTagOf>;
pub type RolePermissionsOf<T> =
    BoundedVec<RolePermissionOf<T>, ConstU32<MAX_ROLE_PERMISSIONS_PER_ROLE>>;

impl<T: Config> Pallet<T> {
    /// 治理岗位保留真实提案ID及原哈希格式。 / The governance position retains the real proposal ID and the original hash format.
    pub(crate) fn allocate_dynamic_role_code(
        cid_number: &CidNumberOf<T>,
        current_nonce: u64,
        proposal_id: u128,
    ) -> Result<(RoleCodeOf, u64), Error<T>> {
        Self::allocate_role_code(cid_number, current_nonce, |nonce| {
            entitybase::generate_dynamic_role_code(
                crate::MODULE_TAG,
                cid_number.as_slice(),
                nonce,
                proposal_id,
            )
        })
    }

    pub(crate) fn allocate_configured_role_code(
        cid: &CidNumberOf<T>,
        nonce: u64,
        reference: &[u8],
    ) -> Result<(RoleCodeOf, u64), Error<T>> {
        Self::allocate_role_code(cid, nonce, |nonce| {
            entitybase::roles::configured_role_code(crate::MODULE_TAG, cid, nonce, reference)
        })
    }

    fn allocate_role_code(
        cid: &CidNumberOf<T>,
        nonce: u64,
        generate: impl Fn(u64) -> Vec<u8>,
    ) -> Result<(RoleCodeOf, u64), Error<T>> {
        entitybase::roles::allocate_code(
            nonce,
            generate,
            |code: &RoleCodeOf| {
                UsedRoleCodes::<T>::get(cid, code) || InstitutionRoles::<T>::contains_key(cid, code)
            },
            Error::<T>::RoleNonceOverflow,
            Error::<T>::InvalidRoleCode,
            Error::<T>::RoleCodeGenerationExhausted,
        )
    }

    pub(crate) fn is_assignment_effective(
        role: &InstitutionRoleOf<T>,
        assignment: &InstitutionAssignmentOf<T>,
    ) -> bool {
        entitybase::roles::is_effective_assignment(
            assignment.assignment_status == InstitutionAssignmentStatus::Active,
            role.term_required,
            assignment.term_start,
            assignment.term_end,
            || <T::TimeProvider as UnixTime>::now().as_secs(),
        )
    }

    /// 校验岗位码、席位和人员 CID，原子写入岗位及任职。 / Validate role codes, seats, and person CIDs, then atomically write roles and appointments.
    #[frame_support::transactional]
    pub fn store_roles_and_assignments(
        cid_number: &CidNumberOf<T>,
        roles: &InstitutionRolesOf<T>,
        assignments: &RoleAssignmentsOf<T>,
        expected_source: InstitutionAssignmentSource,
    ) -> DispatchResult {
        ensure!(!roles.is_empty(), Error::<T>::InstitutionRolesEmpty);

        let mut role_codes = BTreeSet::new();
        let mut role_names = BTreeSet::new();
        for role in roles.iter() {
            ensure!(role.cid_number == *cid_number, Error::<T>::RoleCidMismatch);
            ensure!(!role.role_code.is_empty(), Error::<T>::InvalidRoleCode);
            ensure!(!role.role_name.is_empty(), Error::<T>::InvalidRoleName);
            ensure!(
                entitybase::roles::valid_role_capacity(
                    &role.role_code,
                    role.seats,
                    T::MaxRoleEntries::get(),
                ),
                Error::<T>::FixedRoleSeatsMismatch
            );
            ensure!(
                !InstitutionRoles::<T>::contains_key(cid_number, &role.role_code),
                Error::<T>::DuplicateRoleCode
            );
            ensure!(
                !InstitutionRoles::<T>::iter_prefix(cid_number)
                    .any(|(_, existing)| existing.role_name == role.role_name),
                Error::<T>::DuplicateRoleName
            );
            ensure!(
                role.role_status == InstitutionRoleStatus::Active,
                Error::<T>::InitialRoleMustBeActive
            );
            ensure!(
                role_codes.insert(role.role_code.clone()),
                Error::<T>::DuplicateRoleCode
            );
            ensure!(
                role_names.insert(role.role_name.clone()),
                Error::<T>::DuplicateRoleName
            );
        }

        let mut assignment_keys = BTreeSet::new();
        for assignment in assignments.iter() {
            ensure!(
                Self::has_person_binding(&assignment.person_cid),
                Error::<T>::InvalidAssignmentPerson
            );
            ensure!(
                assignment.cid_number == *cid_number,
                Error::<T>::AssignmentCidMismatch
            );
            ensure!(
                assignment.assignment_source == expected_source,
                Error::<T>::InvalidAssignmentSource
            );
            ensure!(
                assignment.assignment_status == InstitutionAssignmentStatus::Active,
                Error::<T>::InitialAssignmentMustBeActive
            );
            let role = roles
                .iter()
                .find(|role| role.role_code == assignment.role_code)
                .ok_or(Error::<T>::AssignmentRoleNotFound)?;
            if role.term_required {
                ensure!(
                    entitybase::roles::valid_assignment_term(
                        true,
                        assignment.term_start,
                        assignment.term_end
                    ),
                    Error::<T>::InvalidAssignmentTerm
                );
            } else {
                ensure!(
                    entitybase::roles::valid_assignment_term(
                        false,
                        assignment.term_start,
                        assignment.term_end
                    ),
                    Error::<T>::UnexpectedAssignmentTerm
                );
            }
            ensure!(
                assignment_keys
                    .insert((assignment.person_cid.clone(), assignment.role_code.clone(),)),
                Error::<T>::DuplicateAssignment
            );
        }

        for role in roles.iter() {
            let role_assignments: Vec<InstitutionAssignmentOf<T>> = assignments
                .iter()
                .filter(|assignment| assignment.role_code == role.role_code)
                .cloned()
                .collect();
            ensure!(
                role_assignments.len() <= role.seats as usize,
                Error::<T>::FixedRoleSeatsMismatch
            );
            let bounded_assignments: RoleAssignmentsOf<T> = role_assignments
                .try_into()
                .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
            InstitutionRoles::<T>::insert(cid_number, &role.role_code, role.clone());
            Self::put_role_assignments(
                cid_number,
                &role.role_code,
                bounded_assignments,
            );
        }

        Ok(())
    }

    fn role_definition(cid: &CidNumberOf<T>, code: &RoleCodeOf) -> Option<InstitutionRoleOf<T>> {
        if code.as_slice() == entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR {
            return Self::system_administrator(cid);
        }
        let mut role = InstitutionRoles::<T>::get(cid, code)?;
        if code.as_slice() == entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR {
            role.seats = entitybase::seats::ACCOUNT_LIMIT;
        }
        Some(role)
    }

    /// 岗位随机构登记状态即时存在，人员任职另行读取。 / The role exists with the registered institution; appointments are read independently.
    pub fn system_administrator(raw_cid: &[u8]) -> Option<InstitutionRoleOf<T>> {
        let cid = CidNumberOf::<T>::try_from(raw_cid.to_vec()).ok()?;
        Institutions::<T>::contains_key(&cid).then_some(())?;
        InstitutionRole::system_administrator(cid, T::MaxRoleEntries::get())
    }

    /// 为新机构写入唯一默认法定代表人岗位；首次登记允许岗位空缺。 / Write the position of the only default legal representative for the new institution; the first registration allows vacancies.
    pub fn store_default_legal_representative_role(cid_number: &CidNumberOf<T>) -> DispatchResult {
        let spec = entitybase::roles::LEGAL_REPRESENTATIVE;
        let seats = entitybase::roles::capacity(&spec, T::MaxRoleEntries::get());
        let role_code: RoleCodeOf = spec
            .role_code
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| Error::<T>::InvalidRoleCode)?;
        let role_name: AccountNameOf<T> = spec
            .role_name
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| Error::<T>::InvalidRoleName)?;
        ensure!(
            !InstitutionRoles::<T>::iter_prefix(cid_number).any(|(existing_code, existing)| {
                existing_code != role_code && existing.role_name == role_name
            }),
            Error::<T>::DuplicateRoleName
        );
        if let Some(existing) = InstitutionRoles::<T>::get(cid_number, &role_code) {
            ensure!(
                existing.cid_number == *cid_number
                    && existing.role_code == role_code
                    && existing.role_name == role_name
                    && !existing.term_required
                    && existing.seats == seats
                    && existing.role_status == InstitutionRoleStatus::Active
                    && InstitutionRoleAssignments::<T>::get(cid_number, &role_code).len()
                        <= seats as usize,
                Error::<T>::DuplicateRoleCode
            );
            return Ok(());
        }
        InstitutionRoles::<T>::insert(
            cid_number,
            &role_code,
            InstitutionRole {
                cid_number: cid_number.clone(),
                role_code: role_code.clone(),
                role_name,
                term_required: false,
                role_status: InstitutionRoleStatus::Active,
                seats,
            },
        );
        Self::put_role_assignments(
            cid_number,
            role_code,
            RoleAssignmentsOf::<T>::default(),
        );
        Ok(())
    }

    pub(crate) fn seed_foundation_roles(
        cid: &CidNumberOf<T>,
        person: Option<&CidNumberOf<T>>,
    ) -> DispatchResult {
        use entitybase::roles::CITIZENCHAIN_FIXED_ROLES;
        use genesis::genesis::CITIZENCHAIN_GOVERNANCE_THRESHOLD;
        assert_eq!(CITIZENCHAIN_FIXED_ROLES.len(), 3);
        assert_eq!(CITIZENCHAIN_GOVERNANCE_THRESHOLD, 2);
        let mut roles: InstitutionRolesOf<T> = Default::default();
        let mut assignments: RoleAssignmentsOf<T> = Default::default();
        for fixed in CITIZENCHAIN_FIXED_ROLES {
            let role_code = RoleCodeOf::try_from(fixed.role_code.to_vec()).expect("foundation role code fits");
            roles.try_push(InstitutionRole {
                cid_number: cid.clone(),
                role_code: role_code.clone(),
                role_name: AccountNameOf::<T>::try_from(fixed.role_name.to_vec()).expect("foundation role name fits"),
                term_required: false,
                role_status: InstitutionRoleStatus::Active,
                seats: fixed.seats,
            }).map_err(|_| Error::<T>::TooManyGovernanceChanges)?;
            if let Some(person) = person {
                assignments.try_push(InstitutionAssignment {
                    cid_number: cid.clone(),
                    person_cid: person.clone(),
                    role_code,
                    term_start: 0,
                    term_end: 0,
                    assignment_source: InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: InstitutionAssignmentStatus::Active,
                }).map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
            }
        }
        Self::store_genesis_roles_and_assignments(cid, &roles, &assignments)?;
        for role in &roles {
            Self::store_genesis_fixed_role_permissions(cid, &role.role_code)?;
        }
        crate::InstitutionGovernanceThresholds::<T>::insert(cid, CITIZENCHAIN_GOVERNANCE_THRESHOLD);
        Ok(())
    }

    /// 创世专用入口：来源必须为 `Genesis`，失败由创世构建直接中止。 / Genesis dedicated entrance: The source must be `Genesis`, and failure is directly stopped by Genesis construction.
    pub fn store_genesis_roles_and_assignments(
        cid_number: &CidNumberOf<T>,
        roles: &InstitutionRolesOf<T>,
        assignments: &RoleAssignmentsOf<T>,
    ) -> DispatchResult {
        Self::store_roles_and_assignments(
            cid_number,
            roles,
            assignments,
            InstitutionAssignmentSource::Genesis,
        )
    }

    /// 创世专用入口：按共享固定目录写入公民链基金会三个受保护岗位的权限。 / Genesis dedicated entrance: write the permissions of three protected positions of the CitizenChain Foundation according to the shared fixed directory.
    ///
    /// 仅准确基金会 CID 能命中，禁止把相同机构码下的普通机构提升为创世基金会。 / Only the exact foundation CID may match; an ordinary institution sharing its institution code must not be elevated to the genesis foundation.
    pub fn store_genesis_fixed_role_permissions(
        cid_number: &CidNumberOf<T>,
        role_code: &RoleCodeOf,
    ) -> DispatchResult {
        let institution =
            Institutions::<T>::get(cid_number).ok_or(Error::<T>::InstitutionNotFound)?;
        ensure!(
            genesis::genesis::is_citizenchain_foundation_identity(
                institution.institution_code,
                cid_number.as_slice(),
            ) && entitybase::roles::fixed_role(role_code.as_slice()).is_some(),
            Error::<T>::FixedRoleSeatsMismatch
        );
        ensure!(
            InstitutionRoles::<T>::contains_key(cid_number, role_code),
            Error::<T>::AssignmentRoleNotFound
        );

        let mut permissions = Vec::new();
        for spec in entitybase::fixed_role_permission_specs(
            institution.institution_code,
            cid_number.as_slice(),
            role_code.as_slice(),
        ) {
            let module_tag: ModuleTagOf = spec
                .module_tag
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::InvalidRolePermission)?;
            let business_action_id = BusinessActionId {
                module_tag,
                action_code: spec.action_code,
            };
            ensure!(
                T::InstitutionCapabilityPolicy::allows(
                    cid_number.as_slice(),
                    &BusinessActionId {
                        module_tag: business_action_id.module_tag.clone().into_inner(),
                        action_code: business_action_id.action_code,
                    },
                    spec.operation,
                ),
                Error::<T>::InstitutionCapabilityDenied
            );
            permissions.push(RoleBusinessPermission {
                role_subject: RoleSubject {
                    cid_number: cid_number.clone(),
                    role_code: role_code.clone(),
                },
                business_action_id,
                operation: spec.operation,
            });
        }
        let permissions: RolePermissionsOf<T> = permissions
            .try_into()
            .map_err(|_| Error::<T>::TooManyRolePermissions)?;
        InstitutionRolePermissions::<T>::insert(cid_number, role_code, permissions);
        UsedRoleCodes::<T>::insert(cid_number, role_code, true);
        Ok(())
    }
}

impl<T: Config> Pallet<T> {
    /// 任职仅接受本机构类型允许的有效人员 CID。 / Only valid personnel allowed by the type of this institution are accepted for CID.
    pub(crate) fn has_person_binding(raw: &[u8]) -> bool {
        let Ok(person_cid) = CidNumber::try_from(raw.to_vec()) else {
            return false;
        };
        Self::person_type_allowed(raw)
            && T::CitizenIdentityReader::person_account(&person_cid).is_some()
    }

    fn person_type_allowed(raw: &[u8]) -> bool {
        genesis::cid::number::parse_cid_number_parts_bytes(raw)
            .is_ok_and(|parts| matches!(&parts.institution, b"CTZN" | b"NATP"))
    }
}

impl<T: Config> InstitutionRoleQuery<T::AccountId> for Pallet<T> {
    fn is_active_assignment(raw_cid: &[u8], who: &T::AccountId, raw_role: &[u8]) -> bool {
        let Some(person_cid) = T::CitizenIdentityReader::person_cid(who) else {
            return false;
        };
        if !Self::person_type_allowed(&person_cid) {
            return false;
        }
        let Ok(cid) = CidNumberOf::<T>::try_from(raw_cid.to_vec()) else {
            return false;
        };
        let Ok(role_code) = RoleCodeOf::try_from(raw_role.to_vec()) else {
            return false;
        };
        if !Institutions::<T>::contains_key(&cid) {
            return false;
        }
        let Some(role) = Self::role_definition(&cid, &role_code) else {
            return false;
        };
        role.role_status == InstitutionRoleStatus::Active
            && role.cid_number == cid
            && role.role_code == role_code
            && InstitutionRoleAssignments::<T>::get(&cid, &role_code)
                .iter()
                .any(|assignment| {
                    assignment.cid_number == cid
                        && assignment.role_code == role_code
                        && assignment.person_cid.as_slice() == person_cid.as_slice()
                        && Self::is_assignment_effective(&role, assignment)
                })
    }

    fn active_persons_for_role(cid: &[u8], role_code: &[u8]) -> Vec<Vec<u8>> {
        Self::snapshot_role_persons(cid, role_code)
    }

    fn active_role_codes(raw_cid: &[u8], who: &T::AccountId) -> Vec<Vec<u8>> {
        let Ok(cid) = CidNumberOf::<T>::try_from(raw_cid.to_vec()) else {
            return Vec::new();
        };
        let Some(person_cid) = T::CitizenIdentityReader::person_cid(who) else {
            return Vec::new();
        };
        if !Self::person_type_allowed(&person_cid) || !Institutions::<T>::contains_key(&cid) {
            return Vec::new();
        }
        InstitutionRoles::<T>::iter_prefix(&cid)
            .chain(Self::system_administrator(&cid).map(|role| (role.role_code.clone(), role)))
            .filter(|(code, role)| {
                role.role_status == InstitutionRoleStatus::Active
                    && role.cid_number == cid
                    && role.role_code == *code
            })
            .filter_map(|(code, role)| {
                InstitutionRoleAssignments::<T>::get(&cid, &code)
                    .iter()
                    .any(|assignment| {
                        assignment.cid_number == cid
                            && assignment.role_code == code
                            && assignment.person_cid.as_slice() == person_cid.as_slice()
                            && Self::is_assignment_effective(&role, assignment)
                    })
                    .then(|| code.into_inner())
            })
            .collect()
    }
}

impl<T: Config> InstitutionRoleAuthorizationQuery<T::AccountId> for Pallet<T> {
    fn role_has_permission(
        role_subject: &RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> bool {
        let Ok(cid_number) = CidNumberOf::<T>::try_from(role_subject.cid_number.clone()) else {
            return false;
        };
        let Ok(role_code) = RoleCodeOf::try_from(role_subject.role_code.clone()) else {
            return false;
        };
        if !InstitutionRoles::<T>::contains_key(&cid_number, &role_code)
            || !T::InstitutionCapabilityPolicy::allows(
                cid_number.as_slice(),
                business_action_id,
                operation,
            )
        {
            return false;
        }
        InstitutionRolePermissions::<T>::get(&cid_number, &role_code)
            .into_iter()
            .any(|permission| {
                permission.role_subject.cid_number.as_slice() == cid_number.as_slice()
                    && permission.role_subject.role_code.as_slice() == role_code.as_slice()
                    && permission.business_action_id.module_tag.as_slice()
                        == business_action_id.module_tag.as_slice()
                    && permission.business_action_id.action_code == business_action_id.action_code
                    && permission.operation == operation
            })
    }

    fn is_authorized(
        admin: &T::AccountId,
        role_subject: &RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> bool {
        let Ok(cid_number) = CidNumberOf::<T>::try_from(role_subject.cid_number.clone()) else {
            return false;
        };
        // 先验证签名钱包当前绑定的人员及任职，再匹配岗位业务权限。 / First verify the person currently bound to the signing wallet and their appointment, then match the role's business permissions.
        <Self as InstitutionRoleQuery<T::AccountId>>::is_active_assignment(
            cid_number.as_slice(),
            admin,
            role_subject.role_code.as_slice(),
        ) && Self::role_has_permission(role_subject, business_action_id, operation)
    }

    fn role_subjects_with_permission(
        cid_number: &[u8],
        business_action_id: &BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> Vec<RoleSubject<Vec<u8>, Vec<u8>>> {
        let Ok(cid_number) = CidNumberOf::<T>::try_from(cid_number.to_vec()) else {
            return Vec::new();
        };
        if !Institutions::<T>::contains_key(&cid_number)
            || !T::InstitutionCapabilityPolicy::allows(
                cid_number.as_slice(),
                business_action_id,
                operation,
            )
        {
            return Vec::new();
        }

        let mut subjects = InstitutionRolePermissions::<T>::iter_prefix(&cid_number)
            .filter_map(|(role_code, permissions)| {
                if !InstitutionRoles::<T>::contains_key(&cid_number, &role_code)
                    || !permissions.iter().any(|permission| {
                        permission.role_subject.cid_number.as_slice() == cid_number.as_slice()
                            && permission.role_subject.role_code.as_slice() == role_code.as_slice()
                            && permission.business_action_id.module_tag.as_slice()
                                == business_action_id.module_tag.as_slice()
                            && permission.business_action_id.action_code
                                == business_action_id.action_code
                            && permission.operation == operation
                    })
                {
                    return None;
                }
                Some(RoleSubject {
                    cid_number: cid_number.to_vec(),
                    role_code: role_code.to_vec(),
                })
            })
            .collect::<Vec<_>>();
        subjects.sort_by(|left, right| left.role_code.cmp(&right.role_code));
        subjects.dedup_by(|left, right| left.role_code == right.role_code);
        subjects
    }
}

impl<T: Config> Pallet<T> {
    /// 建案专用：读取完整有效任职人员，缺绑定由投票引擎整笔拒绝。 / For proposal creation only: read all people with active appointments; the voting engine rejects the entire proposal if any binding is missing.
    pub fn snapshot_role_persons(raw_cid: &[u8], raw_role: &[u8]) -> Vec<Vec<u8>> {
        let Ok(cid) = CidNumberOf::<T>::try_from(raw_cid.to_vec()) else {
            return Vec::new();
        };
        let Ok(code) = RoleCodeOf::try_from(raw_role.to_vec()) else {
            return Vec::new();
        };
        if !Institutions::<T>::contains_key(&cid) {
            return Vec::new();
        }
        let Some(role) = Self::role_definition(&cid, &code) else {
            return Vec::new();
        };
        if role.role_status != InstitutionRoleStatus::Active
            || role.cid_number != cid
            || role.role_code != code
        {
            return Vec::new();
        }
        let records = InstitutionRoleAssignments::<T>::get(&cid, &code);
        if records.iter().any(|a| {
            a.cid_number != cid || a.role_code != code || !Self::person_type_allowed(&a.person_cid)
        }) {
            return Vec::new();
        }
        records
            .into_iter()
            .filter(|a| Self::is_assignment_effective(&role, a))
            .map(|a| a.person_cid.into_inner())
            .collect()
    }
}

impl<T: Config> Pallet<T> {
    /// 登记和治理共用实体校验与原子写入；来源由已授权入口确定，不能由客户端降级。 / Registration and governance share entity validation and atomic writes; the authorized entry point determines provenance, which the client cannot downgrade.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_role_changes(
        institution_code: genesis::cid::code::InstitutionCode,
        cid_number: Vec<u8>,
        mut role_mutations: Vec<entitybase::InstitutionRoleMutation>,
        assignment_changes_input: Vec<entitybase::InstitutionRoleAssignmentChange>,
        legal_representative_change_input: Option<entitybase::InstitutionLegalRepresentativeChange>,
        source_ref: Vec<u8>,
        proposal_id: Option<u128>,
        configuration_source: Option<InstitutionAssignmentSource>,
    ) -> DispatchResult {
        let configuration = configuration_source.is_some();
        ensure!(
            genesis::cid::code::is_private_legal_code(&institution_code)
                || (configuration
                    && genesis::cid::code::is_unincorporated_code(&institution_code)),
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
            genesis::genesis::is_citizenchain_foundation_identity(
                institution_code,
                cid_number.as_slice(),
            );
        let mut assignment_changes_input = assignment_changes_input;
        let assignment_source = configuration_source.unwrap_or(InstitutionAssignmentSource::Registry);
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
                let protected_role = entitybase::roles::is_legal_representative_role(
                    &change.role_code,
                ) || entitybase::roles::fixed_role_range_by_identity(
                    institution_code,
                    cid_number.as_slice(),
                    &change.role_code,
                )
                .is_some()
                    || (genesis::genesis::is_citizenchain_foundation_identity(
                        institution_code,
                        cid_number.as_slice(),
                    )
                        && entitybase::roles::fixed_role(&change.role_code).is_some());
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
                    ROLE_CODE_SYSTEM_ADMINISTRATOR
                        | ROLE_CODE_LEGAL_REPRESENTATIVE
                        | ROLE_CODE_PRESIDENT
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
                    ensure!(
                        (1..=T::MaxRoleEntries::get()).contains(&seats),
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                    ensure!(!role_name.is_empty(), Error::<T>::InvalidRoleName);
                    ensure!(
                        role_name != entitybase::roles::ROLE_NAME_SYSTEM_ADMINISTRATOR,
                        Error::<T>::InvalidRoleName
                    );
                    ensure!(!permissions.is_empty(), Error::<T>::RolePermissionsEmpty);
                    let role_name: AccountNameOf<T> = role_name
                        .try_into()
                        .map_err(|_| Error::<T>::InvalidRoleName)?;
                    let (role_code, following_nonce) = if configuration {
                        Self::allocate_configured_role_code(
                            &cid_number,
                            next_role_nonce,
                            &result_source_ref,
                        )?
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
                        role_name != entitybase::roles::ROLE_NAME_SYSTEM_ADMINISTRATOR,
                        Error::<T>::InvalidRoleName
                    );
                    let role_code: RoleCodeOf = role_code
                        .try_into()
                        .map_err(|_| Error::<T>::InvalidRoleCode)?;
                    ensure!(
                        !entitybase::roles::is_legal_representative_role(role_code.as_slice())
                            && (!protected_foundation
                                || entitybase::roles::fixed_role(role_code.as_slice()).is_none()),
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
                        !entitybase::roles::is_legal_representative_role(role_code.as_slice())
                            && (!protected_foundation
                                || entitybase::roles::fixed_role(role_code.as_slice()).is_none()),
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
            ensure!(
                assignments.len() <= role.seats as usize,
                Error::<T>::FixedRoleSeatsMismatch
            );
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
            if entitybase::roles::is_legal_representative_role(role_code.as_slice()) {
                ensure!(
                    entitybase::roles::valid_assignment_count(
                        entitybase::roles::LEGAL_REPRESENTATIVE.seats,
                        assignments.len()
                    ),
                    Error::<T>::FixedRoleSeatsMismatch
                );
            }
            if protected_foundation {
                if let Some(fixed_role) = entitybase::roles::fixed_role(role_code.as_slice()) {
                    ensure!(
                        role.role_status == InstitutionRoleStatus::Active
                            && role.role_name.as_slice() == fixed_role.role_name
                            && fixed_role.contains_count(assignments.len()),
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                }
            }
        }

        let legal_representative_cid = institution
            .legal_representative
            .map(|representative| representative.person_cid);
        let legal_role_code: RoleCodeOf = entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE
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
                Self::remove_role_assignments(&cid_number, role_code);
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
                Self::put_role_assignments(
                    &cid_number,
                    role_code,
                    assignments.clone(),
                );
            }
            for (role_code, assignments) in &assignment_changes {
                Self::put_role_assignments(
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
                crate::pallet::InstitutionAreas::<T>::get(cid),
                crate::pallet::InstitutionRegistrarByCid::<T>::get(cid),
                roles,
                permissions,
                assignments,
                InstitutionRoleNonce::<T>::get(cid),
                crate::pallet::InstitutionGovernanceThresholds::<T>::get(cid),
            ),
        ))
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
                person_cid: target
                    .person_cid
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidAssignmentPerson)?,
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
        stored: &crate::roles::InstitutionAssignmentOf<T>,
        target: &entitybase::InstitutionAssignmentTarget,
    ) -> bool {
        stored.person_cid.as_slice() == target.person_cid.as_slice()
            && stored.term_start == target.term_start
            && stored.term_end == target.term_end
            && stored.assignment_source == target.assignment_source
            && stored.assignment_status == target.assignment_status
            && stored.assignment_source_ref.as_slice() == target.assignment_source_ref.as_slice()
    }

    pub(super) fn ensure_governance_assignment_term(
        role: &InstitutionRoleOf<T>,
        term_start: u32,
        term_end: u32,
    ) -> DispatchResult {
        ensure!(
            entitybase::roles::valid_assignment_term(role.term_required, term_start, term_end),
            if role.term_required {
                Error::<T>::InvalidAssignmentTerm
            } else {
                Error::<T>::UnexpectedAssignmentTerm
            }
        );
        Ok(())
    }
}

impl<T: Config> Pallet<T> {
    pub(crate) fn set_account_administrators(
        cid: &CidNumberOf<T>,
        targets: Vec<entitybase::InstitutionAssignmentTarget>,
        reference: &[u8],
        source: InstitutionAssignmentSource,
    ) -> DispatchResult {
        let spec = entitybase::roles::ACCOUNT_ADMINISTRATOR;
        ensure!(
            entitybase::roles::valid_assignment_count(spec.seats, targets.len()),
            Error::<T>::FixedRoleSeatsMismatch
        );
        let code = RoleCodeOf::truncate_from(spec.role_code.as_bytes().to_vec());
        let role = InstitutionRoleOf::<T> {
            cid_number: cid.clone(),
            role_code: code.clone(),
            role_name: spec
                .role_name
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::InvalidRoleName)?,
            term_required: false,
            role_status: InstitutionRoleStatus::Active,
            seats: entitybase::roles::capacity(&spec, T::MaxRoleEntries::get()),
        };
        let normalized = targets
            .into_iter()
            .map(|target| entitybase::InstitutionAssignmentTarget {
                assignment_source: source,
                assignment_source_ref: reference.to_vec(),
                ..target
            })
            .collect();
        let assignments = Self::build_governance_assignments(
            cid,
            &code,
            &role,
            normalized,
            Some((source, reference)),
        )?;
        InstitutionRoles::<T>::insert(cid, &code, role);
        UsedRoleCodes::<T>::insert(cid, &code, true);
        Self::put_role_assignments(cid, &code, assignments);
        Ok(())
    }

    /// 有效任职决定分母；钱包解绑不会降低所需签名人数。
    pub fn account_administrator_roster(cid: &CidNumberOf<T>) -> Vec<(CidNumberOf<T>, [u8; 32])> {
        let code =
            RoleCodeOf::truncate_from(entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR.to_vec());
        let Some(role) = InstitutionRoles::<T>::get(cid, &code) else {
            return Vec::new();
        };
        if role.cid_number != *cid
            || role.role_code != code
            || role.role_status != InstitutionRoleStatus::Active
        {
            return Vec::new();
        }
        let rows = InstitutionRoleAssignments::<T>::get(cid, &code);
        if rows
            .iter()
            .any(|row| row.cid_number != *cid || row.role_code != code)
        {
            return Vec::new();
        }
        rows.iter()
            .filter(|row| Self::is_assignment_effective(&role, row))
            .map(|row| {
                (
                    row.person_cid.clone(),
                    sp_io::hashing::blake2_256(&codec::Encode::encode(row)),
                )
            })
            .collect()
    }
}

// 所有任职写入和索引回填使用共享实现。
entitybase::assignment_index!();
