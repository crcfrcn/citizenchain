//! 维护公权机构岗位、人员 CID 任职及业务权限。 / Maintain the positions, personnel CID positions and business authority of public authorities.

extern crate alloc;

use engingcore::{types::CidNumber, CitizenIdentityReader as _};
use frame_support::traits::Get;
use alloc::vec::Vec;
use entitybase::{
    BusinessActionId, InstitutionAssignment, InstitutionAssignmentSource,
    InstitutionAssignmentStatus, InstitutionCapabilityPolicy as _, InstitutionRole,
    InstitutionRoleAuthorizationQuery, InstitutionRoleQuery, InstitutionRoleStatus,
    RoleBusinessPermission, RolePermissionOperation, RoleSubject, ASSIGNMENT_SOURCE_REF_MAX_BYTES,
    BUSINESS_MODULE_TAG_MAX_BYTES, INSTITUTION_ROLE_CODE_MAX_BYTES, MAX_ROLE_PERMISSIONS_PER_ROLE,
};
use frame_support::{
    dispatch::DispatchResult,
    ensure,
    traits::{ConstU32, UnixTime},
    BoundedVec,
};
use sp_std::collections::btree_set::BTreeSet;

use crate::pallet::{
    AccountNameOf, CidNumberOf, Config, Error, InstitutionRoleAssignments,
    InstitutionRolePermissions, InstitutionRoles, Institutions, Pallet, UsedRoleCodes,
};

pub type RoleCodeOf = BoundedVec<u8, ConstU32<INSTITUTION_ROLE_CODE_MAX_BYTES>>;
pub type AssignmentSourceRefOf = BoundedVec<u8, ConstU32<ASSIGNMENT_SOURCE_REF_MAX_BYTES>>;
pub type ModuleTagOf = BoundedVec<u8, ConstU32<BUSINESS_MODULE_TAG_MAX_BYTES>>;
pub type InstitutionRoleOf<T> = InstitutionRole<CidNumberOf<T>, RoleCodeOf, AccountNameOf<T>>;
pub type InstitutionRolesOf<T> = BoundedVec<InstitutionRoleOf<T>, <T as Config>::MaxRoleEntries>;
pub type InstitutionAssignmentOf<T> = InstitutionAssignment<
    CidNumberOf<T>,
    RoleCodeOf,
    AssignmentSourceRefOf,
>;
pub type InstitutionAssignmentsOf<T> =
    BoundedVec<InstitutionAssignmentOf<T>, <T as Config>::MaxRoleEntries>;
pub type RoleAssignmentsOf<T> =
    BoundedVec<InstitutionAssignmentOf<T>, <T as Config>::MaxRoleEntries>;
pub type RolePermissionOf<T> = RoleBusinessPermission<CidNumberOf<T>, RoleCodeOf, ModuleTagOf>;
pub type RolePermissionsOf<T> =
    BoundedVec<RolePermissionOf<T>, ConstU32<MAX_ROLE_PERMISSIONS_PER_ROLE>>;

const MAX_ROLE_CODE_GENERATION_ATTEMPTS: u32 = 16;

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
            entitybase::institution_role::configured_role_code(crate::MODULE_TAG, cid, nonce, reference)
        })
    }

    fn allocate_role_code(
        cid_number: &CidNumberOf<T>,
        current_nonce: u64,
        generate: impl Fn(u64) -> Vec<u8>,
    ) -> Result<(RoleCodeOf, u64), Error<T>> {
        let mut nonce = current_nonce;
        for _ in 0..MAX_ROLE_CODE_GENERATION_ATTEMPTS {
            let raw = generate(nonce);
            nonce = nonce.checked_add(1).ok_or(Error::<T>::RoleNonceOverflow)?;
            let role_code: RoleCodeOf = raw.try_into().map_err(|_| Error::<T>::InvalidRoleCode)?;
            if !UsedRoleCodes::<T>::get(cid_number, &role_code)
                && !InstitutionRoles::<T>::contains_key(cid_number, &role_code)
            {
                return Ok((role_code, nonce));
            }
        }
        Err(Error::<T>::RoleCodeGenerationExhausted)
    }

    pub(crate) fn is_assignment_effective(
        role: &InstitutionRoleOf<T>,
        assignment: &InstitutionAssignmentOf<T>,
    ) -> bool {
        if assignment.assignment_status != InstitutionAssignmentStatus::Active {
            return false;
        }
        if !role.term_required {
            return assignment.term_start == 0 && assignment.term_end == 0;
        }
        let current_day = <T::TimeProvider as UnixTime>::now().as_secs() / 86_400;
        let Ok(current_day) = u32::try_from(current_day) else {
            return false;
        };
        assignment.term_start > 0
            && assignment.term_start <= current_day
            && current_day <= assignment.term_end
    }

    /// 校验并写入一组岗位、任职。 / Check and write into a group of positions and positions.
    ///
    /// 注册创建只接受 `Registry`，创世构建只接受 `Genesis`；投票中的中间状态 / Registration creation only accepts `Registry`, Genesis construction only accepts `Genesis`; intermediate state in voting
    /// 不得写入 entity，投票引擎只能在最终结果确定后调用任职结果入口。 / Intermediate voting state must not be written into entity; the voting engine may call the appointment-outcome entry point only after the final outcome is determined.
    #[frame_support::transactional]
    pub fn store_roles_and_assignments(
        cid_number: &CidNumberOf<T>,
        roles: &InstitutionRolesOf<T>,
        assignments: &InstitutionAssignmentsOf<T>,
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
                (1..=T::MaxRoleEntries::get()).contains(&role.seats)
                    && (!primitives::institution_constraints::is_legal_representative_role(&role.role_code)
                        || role.seats == 1),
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
            let bootstrapped = expected_source == InstitutionAssignmentSource::Genesis
                && Self::person_type_allowed(&assignment.person_cid)
                && CidNumber::try_from(assignment.person_cid.to_vec())
                    .ok()
                    .and_then(|cid| T::CitizenIdentityReader::person_account(&cid))
                    .is_some();
            ensure!(
                bootstrapped || Self::has_person_binding(&assignment.person_cid),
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
                    assignment.term_start > 0 && assignment.term_end >= assignment.term_start,
                    Error::<T>::InvalidAssignmentTerm
                );
            } else {
                ensure!(
                    assignment.term_start == 0 && assignment.term_end == 0,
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
            ensure!(role_assignments.len() <= role.seats as usize, Error::<T>::FixedRoleSeatsMismatch);
            let bounded_assignments: RoleAssignmentsOf<T> = role_assignments
                .try_into()
                .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
            InstitutionRoles::<T>::insert(cid_number, &role.role_code, role.clone());
            InstitutionRoleAssignments::<T>::insert(
                cid_number,
                &role.role_code,
                bounded_assignments,
            );
        }

        Ok(())
    }

    pub(crate) fn role_definition(cid: &CidNumberOf<T>, code: &RoleCodeOf) -> Option<InstitutionRoleOf<T>> {
        if code.as_slice() == primitives::institution_constraints::ROLE_CODE_SYSTEM_ADMINISTRATOR {
            return Self::system_administrator(cid);
        }
        InstitutionRoles::<T>::get(cid, code)
    }

    /// 岗位随机构登记状态即时存在，人员任职另行读取。 / The role exists with the registered institution; appointments are read independently.
    pub fn system_administrator(raw_cid: &[u8]) -> Option<InstitutionRoleOf<T>> {
        let cid = CidNumberOf::<T>::try_from(raw_cid.to_vec()).ok()?;
        Institutions::<T>::contains_key(&cid).then_some(())?;
        InstitutionRole::system_administrator(cid, T::MaxRoleEntries::get())
    }

    /// 只在获准的 Runtime 升级配置中初始化总统府岗位和首任法代。 / Initialize the Presidential Office roles during the authorized runtime upgrade.
    #[frame_support::transactional]
    pub fn initialize_presidential_office() -> DispatchResult {
        use primitives::institution_constraints::{
            presidential_office_cid, ROLE_CODE_PRESIDENT, ROLE_NAME_PRESIDENT,
            ROLE_CODE_LEGAL_REPRESENTATIVE,
        };
        use primitives::cid::country::citizenchain::{
            LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER, LEGAL_REPRESENTATIVE_FAMILY_NAME,
            LEGAL_REPRESENTATIVE_GIVEN_NAME,
        };
        let cid = CidNumberOf::<T>::try_from(presidential_office_cid().to_vec())
            .map_err(|_| Error::<T>::InvalidCidNumber)?;
        if crate::pallet::PresidentialOfficeInitialized::<T>::get() {
            return Ok(());
        }
        Self::store_vacant_genesis_role(&cid, ROLE_CODE_PRESIDENT, ROLE_NAME_PRESIDENT)?;
        let lr = RoleCodeOf::truncate_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec());
        Self::store_role_permissions_from_fixed_directory(&cid, &lr)?;
        let person_cid = LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes();
        if !Self::has_person_binding(person_cid) { return Ok(()) }
        let president = RoleCodeOf::truncate_from(ROLE_CODE_PRESIDENT.to_vec());
        let reference = entitybase::institution_governance::registration_reference(
            b"prs-first-appointments", &(&cid, person_cid),
        );
        let info = Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
        if info.legal_representative.is_none() && InstitutionRoleAssignments::<T>::get(&cid, &lr).is_empty() {
            Self::appoint_representative(&cid, entitybase::InstitutionLegalRepresentativeChange::Set {
                family_name: LEGAL_REPRESENTATIVE_FAMILY_NAME.as_bytes().to_vec(),
                given_name: LEGAL_REPRESENTATIVE_GIVEN_NAME.as_bytes().to_vec(),
                person_cid: person_cid.to_vec(),
            }, reference)?;
        }
        if InstitutionRoleAssignments::<T>::get(&cid, &president).is_empty() {
            let role = Self::role_definition(&cid, &president).ok_or(Error::<T>::AssignmentRoleNotFound)?;
            let appointment = Self::appointment_record(&role, person_cid.to_vec(), 0, 0, reference)?;
            let mut rows = RoleAssignmentsOf::<T>::default();
            rows.try_push(appointment).map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
            InstitutionRoleAssignments::<T>::insert(&cid, &president, rows);
        }
        crate::pallet::PresidentialOfficeInitialized::<T>::put(true);
        Ok(())
    }

    /// 为新机构写入唯一默认法定代表人岗位；首次登记允许岗位空缺。 / Write the position of the only default legal representative for the new institution; the first registration allows vacancies.
    pub fn store_default_legal_representative_role(cid_number: &CidNumberOf<T>) -> DispatchResult {
        Self::store_vacant_genesis_role(
            cid_number,
            primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE,
            primitives::institution_constraints::ROLE_NAME_LEGAL_REPRESENTATIVE,
        )
    }

    /// 为联邦安全局写入创世「局长」岗位；与该机构自带的 LR 并存。 / Write to the post of "Director" of Genesis for the Federal Security Service; coexist with the agency's own LR.
    pub fn store_genesis_director_role(cid_number: &CidNumberOf<T>) -> DispatchResult {
        Self::store_vacant_genesis_role(
            cid_number,
            primitives::institution_constraints::ROLE_CODE_DIRECTOR,
            primitives::institution_constraints::ROLE_NAME_DIRECTOR,
        )
    }

    /// 写入一个**空缺**的创世固定岗位。 / Write into a **vacancy** permanent position in Genesis.
    ///
    /// `term_required = false`：创世期一律不设任期，任期规则由运行期业务模块逐个规范。 / `term_required = false`: There is no term of office during the creation period, and the term of office rules are standardized one by one by the operating period business module.
    /// 幂等：岗位已存在且形状一致时只补权限，不改写。 / Idempotent: if the role already exists with the same shape, supplement its permissions without overwriting it.
    fn store_vacant_genesis_role(
        cid_number: &CidNumberOf<T>,
        role_code_bytes: &[u8],
        role_name_bytes: &[u8],
    ) -> DispatchResult {
        let role_code: RoleCodeOf = role_code_bytes
            .to_vec()
            .try_into()
            .map_err(|_| Error::<T>::InvalidRoleCode)?;
        let role_name: AccountNameOf<T> = role_name_bytes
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
                    && existing.seats == 1
                    && existing.role_status == InstitutionRoleStatus::Active
                    && InstitutionRoleAssignments::<T>::get(cid_number, &role_code).len() <= 1,
                Error::<T>::DuplicateRoleCode
            );
            Self::store_role_permissions_from_fixed_directory(cid_number, &role_code)?;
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
                seats: 1,
            },
        );
        InstitutionRoleAssignments::<T>::insert(
            cid_number,
            &role_code,
            RoleAssignmentsOf::<T>::default(),
        );
        // 权限以准确 CID + 岗位码入库：承担法律签署职责的机构（LR）写入 leg-yuan Vote， / Permission to enter the library with accurate CID + job code: the institution (LR) that undertakes the responsibility of legal signing is written into leg-yuan Vote,
        // 固定目录中无该岗位规格的一律保持空权限。 / If there is no job specification in the fixed catalog, all empty permissions will be kept.
        Self::store_role_permissions_from_fixed_directory(cid_number, &role_code)?;
        Ok(())
    }

    /// 把共享固定权限目录转换成当前 entity 的有界存储结构。 / Convert the shared fixed-permission catalog into the current entity's bounded storage representation.
    fn store_role_permissions_from_fixed_directory(
        cid_number: &CidNumberOf<T>,
        role_code: &RoleCodeOf,
    ) -> DispatchResult {
        let institution =
            Institutions::<T>::get(cid_number).ok_or(Error::<T>::InstitutionNotFound)?;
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

    /// 创世专用入口：来源必须为 `Genesis`，失败由创世构建直接中止。 / Genesis dedicated entrance: The source must be `Genesis`, and failure is directly stopped by Genesis construction.
    pub fn store_genesis_roles_and_assignments(
        cid_number: &CidNumberOf<T>,
        roles: &InstitutionRolesOf<T>,
        assignments: &InstitutionAssignmentsOf<T>,
    ) -> DispatchResult {
        Self::store_roles_and_assignments(
            cid_number,
            roles,
            assignments,
            InstitutionAssignmentSource::Genesis,
        )
    }

    /// 创世专用入口：按共享固定目录写入受保护岗位权限，包含永久空权限的 LR。 / Genesis dedicated entrance: write the permissions of protected posts according to the shared fixed directory, including LR with permanent empty permissions.
    ///
    /// 权限主体必须是准确的创世 CID + 固定岗位码；任一动作超出该 CID 顶层能力时， / The authority subject must be the accurate Genesis CID + fixed post code; when any action exceeds the top-level ability of the CID,
    /// 创世构建立即失败，禁止写入半套权限或按机构码扩大授权。 / Fail genesis construction immediately; do not write an incomplete permission set or broaden authorization by institution code.
    pub fn store_genesis_fixed_role_permissions(
        cid_number: &CidNumberOf<T>,
        role_code: &RoleCodeOf,
    ) -> DispatchResult {
        let institution =
            Institutions::<T>::get(cid_number).ok_or(Error::<T>::InstitutionNotFound)?;
        ensure!(
            primitives::governance_skeleton::fixed_role_seats_by_identity(
                institution.institution_code,
                cid_number.as_slice(),
                role_code.as_slice(),
            )
            .is_some(),
            Error::<T>::FixedRoleDefinitionImmutable
        );
        ensure!(
            InstitutionRoles::<T>::contains_key(cid_number, role_code),
            Error::<T>::AssignmentRoleNotFound
        );

        Self::store_role_permissions_from_fixed_directory(cid_number, role_code)
    }
}

impl<T: Config> Pallet<T> {
    /// 任职仅接受本机构类型允许的有效人员 CID。 / Only valid personnel allowed by the type of this institution are accepted for CID.
    pub(crate) fn has_person_binding(raw: &[u8]) -> bool {
        let Ok(person_cid) = CidNumber::try_from(raw.to_vec()) else {
            return false;
        };
        Self::has_candidate_identity(&person_cid)
            && T::CitizenIdentityReader::person_account(&person_cid).is_some()
    }

    pub(crate) fn has_candidate_identity(cid: &CidNumber) -> bool {
        Self::person_type_allowed(cid) && T::CitizenIdentityReader::has_registered_candidate(cid)
    }

    fn person_type_allowed(raw: &[u8]) -> bool {
        primitives::cid::number::parse_cid_number_parts_bytes(raw)
            .is_ok_and(|parts| parts.institution == *b"CTZN")
    }
}

impl<T: Config> InstitutionRoleQuery<T::AccountId> for Pallet<T> {
    fn is_active_assignment(raw_cid: &[u8], who: &T::AccountId, raw_role: &[u8]) -> bool {
        let Some(person_cid) = T::CitizenIdentityReader::person_cid(who) else {
            return false;
        };
        if !Self::has_candidate_identity(&person_cid) {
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
        if !Self::has_candidate_identity(&person_cid) || !Institutions::<T>::contains_key(&cid) {
            return Vec::new();
        }
        InstitutionRoles::<T>::iter_prefix(&cid)
            .chain(Self::system_administrator(&cid).map(|role| (role.role_code.clone(), role)))
            .filter(|(code, role)| role.role_status == InstitutionRoleStatus::Active
                && role.cid_number == cid && role.role_code == *code)
            .filter_map(|(code, role)| {
                InstitutionRoleAssignments::<T>::get(&cid, &code)
                    .iter()
                    .any(|assignment| assignment.cid_number == cid
                        && assignment.role_code == code
                        && assignment.person_cid.as_slice() == person_cid.as_slice()
                        && Self::is_assignment_effective(&role, assignment))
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
        if Self::role_definition(&cid_number, &role_code).is_none_or(|role| role.role_status != InstitutionRoleStatus::Active)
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
                if Self::role_definition(&cid_number, &role_code).is_none_or(|role| role.role_status != InstitutionRoleStatus::Active)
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
        if records
            .iter()
            .any(|a| a.cid_number != cid || a.role_code != code || !Self::person_type_allowed(&a.person_cid))
        {
            return Vec::new();
        }
        records
            .into_iter()
            .filter(|a| Self::is_assignment_effective(&role, a))
            .map(|a| a.person_cid.into_inner())
            .filter(|cid| {
                CidNumber::try_from(cid.clone()).ok().is_some_and(|cid| Self::has_candidate_identity(&cid))
            })
            .collect()
    }
}
