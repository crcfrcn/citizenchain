//! 配置请求、联署门槛与签名校验。 / Configuration requests, quorum and signature checks.

use alloc::vec::Vec;
use codec::{Decode, DecodeWithMemTracking, Encode};
use scale_info::TypeInfo;
use sp_runtime::traits::{BlakeTwo256, Hash};

use crate::{InstitutionPolicyAction, InstitutionRoleAssignmentChange, InstitutionRoleMutation};

/// 普通机构政策扫描上限；任职总量另受实体的 MaxRoleEntries 限制。 / The upper limit of policy scanning of ordinary institutions; the total number of positions is also limited by the MaxRoleEntries of the entity.
pub const MAX_POLICY_ROLES: u32 = 64;
/// 单个机构的原生权限总量上限。 / Maximum number of native permissions across one institution.
pub const MAX_POLICY_PERMISSIONS: u32 = 256;

/// 姓名以外的签署资格来自当前人员 CID 与钱包绑定。 / An approval binds the acting role to its current wallet.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct RoleApproval<AccountId> {
    pub role: Vec<u8>,
    pub signer: AccountId,
    pub signature: Vec<u8>,
}

/// 机构配置的一次签署和原子写入目标。 / One signed target for an atomic institutional configuration.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionConfiguration {
    pub role_mutations: Vec<InstitutionRoleMutation>,
    pub assignment_changes: Vec<InstitutionRoleAssignmentChange>,
    pub policy: Option<InstitutionPolicyAction>,
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct ConfigurationRequest {
    pub change: InstitutionConfiguration,
    pub expected: [u8; 32],
    pub expires_at: u64,
}

/// 同一机构内的签署主体，按岗位与人员 CID 去重。 / A signer identified by role and person within the target institution.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq, PartialOrd, Ord,
)]
pub struct ConfigurationSigner {
    pub role: Vec<u8>,
    pub person: Vec<u8>,
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct ConfigurationState {
    pub hash: [u8; 32],
    pub signers: Vec<ConfigurationSigner>,
}

/// 本机构系统联署方式。 / Approval mode for an institution's system management.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Copy, Debug, TypeInfo, PartialEq, Eq)]
pub enum GovernanceMode {
    LrAdministrators,
    AllAdministrators,
}

pub fn configuration_message<Hash: Encode>(
    genesis: &Hash,
    cid: &[u8],
    request: &ConfigurationRequest,
    signer: &ConfigurationSigner,
) -> [u8; 32] {
    BlakeTwo256::hash_of(&(
        genesis::sign::INSTITUTION_CONFIGURATION_DOMAIN,
        genesis,
        cid,
        request,
        signer,
    ))
    .into()
}

/// 两类机构按相同成本核算配置联署。 / Both institution types charge the same configuration costs.
pub fn configuration_weight(
    request: &ConfigurationRequest,
    approvals: usize,
    state: frame_support::weights::Weight,
    weights: frame_support::weights::RuntimeDbWeight,
) -> frame_support::weights::Weight {
    use frame_support::weights::Weight;
    let appointments = request
        .change
        .assignment_changes
        .iter()
        .map(|c| c.assignments.len() as u64)
        .chain(request.change.role_mutations.iter().filter_map(|m| {
            if let InstitutionRoleMutation::Create { assignments, .. } = m {
                Some(assignments.len() as u64)
            } else {
                None
            }
        }))
        .fold(0u64, u64::saturating_add);

    Weight::from_parts(state.ref_time().saturating_mul(4), state.proof_size())
        .saturating_add(Weight::from_parts(400_000_000, 180_000))
        .saturating_add(Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals as u64))
        .saturating_add(weights.reads_writes(16, 6))
        .saturating_add(weights.reads(8).saturating_mul(appointments))
}

/// 读取配置、验证可编辑岗位并计算联署权重。 / Read configuration, check editable roles and compute approval weight.
#[macro_export]
macro_rules! impl_configuration_state {
    () => {
        impl<T: Config> Pallet<T> {
            /// 分块纠正旧账户管理员岗位容量，保留任职记录和超额待处理名单。
            pub(crate) fn backfill_account_seats(remaining: frame_support::weights::Weight)
                -> frame_support::weights::Weight {
                use frame_support::{traits::Get as _,weights::{Weight,WeightMeter}};
                let db = T::DbWeight::get();
                let mut meter=WeightMeter::with_limit(remaining);
                if meter.try_consume(db.reads(1)).is_err() { return meter.consumed(); }
                let (done,mut cursor)=crate::AccountSeatBackfill::<T>::get();
                if done { return meter.consumed(); }
                let role=RoleCodeOf::truncate_from(entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR.to_vec());
                let limit=entitybase::seats::ACCOUNT_LIMIT;
                for _ in 0..64 {
                    if meter.try_consume(db.reads_writes(4,2)
                        .saturating_add(Weight::from_parts(30_000_000,12_288))).is_err() { break; }
                    let next=match cursor.as_ref() {
                        Some(cid)=>Institutions::<T>::iter_keys_from_key(cid).next(),
                        None=>Institutions::<T>::iter_keys().next(),
                    };
                    let Some(cid)=next else {
                        crate::AccountSeatBackfill::<T>::put((true,None::<CidNumberOf<T>>));
                        break;
                    };
                    if InstitutionRoleAssignments::<T>::decode_len(&cid,&role).unwrap_or(0)<=limit as usize {
                        if let Some(mut stored)=InstitutionRoles::<T>::get(&cid,&role) {
                            if stored.seats!=limit {
                                stored.seats=limit;
                                InstitutionRoles::<T>::insert(&cid,&role,stored);
                            }
                        }
                    }
                    cursor=Some(cid);
                    crate::AccountSeatBackfill::<T>::put((false,cursor.clone()));
                }
                meter.consumed()
            }

            pub fn policy_state_weight(
                cid: &CidNumberOf<T>,
                bytes: u32,
            ) -> frame_support::weights::Weight {
                let (mut roles, mut permissions, mut assignments) = (0u32, 0u32, 0u32);
                for (code, _) in
                    InstitutionRoles::<T>::iter_prefix(cid).take(MAX_POLICY_ROLES as usize + 1)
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

            pub(crate) fn ensure_policy_role(
                cid: &CidNumberOf<T>,
                role: &RoleCodeOf,
            ) -> DispatchResult {
                ensure!(
                    role.starts_with(b"R_")
                        && UsedRoleCodes::<T>::get(cid, role)
                        && !entitybase::roles::is_fixed_role(cid, role),
                    Error::<T>::InstitutionPolicyDenied
                );
                let stored = InstitutionRoles::<T>::get(cid, role)
                    .ok_or(Error::<T>::AssignmentRoleNotFound)?;
                ensure!(
                    stored.cid_number == *cid && stored.role_code == *role,
                    Error::<T>::RoleCidMismatch
                );
                Ok(())
            }

            /// Read the common governance roster without hashing unrelated roles or permissions.
            pub(crate) fn current_configuration_signers(
                cid: &CidNumberOf<T>,
                legal_representative: Option<&[u8]>,
            ) -> Vec<entitybase::configuration::ConfigurationSigner> {
                manage::approval::configuration_signers(
                    legal_representative,
                    |code| Self::snapshot_role_persons(cid, code),
                    Self::has_person_binding,
                )
            }

            pub fn configuration_state(cid: &CidNumberOf<T>) -> Option<ConfigurationState> {
                let info = Institutions::<T>::get(cid)?;
                let signers = Self::current_configuration_signers(
                    cid,
                    info.legal_representative.as_ref().map(|lr| lr.person_cid.as_slice()),
                );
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

            /// 本机构系统联署使用当前岗位名册和实体任职修订号。 / System management binds the current roster and entity revisions.
            pub fn system_management_state(cid: &CidNumberOf<T>) -> Option<ConfigurationState> {
                let info = Institutions::<T>::get(cid)?;
                let signers = Self::current_configuration_signers(
                    cid,
                    info.legal_representative.as_ref().map(|lr| lr.person_cid.as_slice()),
                );
                let hash = entitybase::institution_governance::registration_state_hash(
                    crate::MODULE_TAG,
                    &(cid, ConfigurationRevision::<T>::get(cid), AppointmentRevision::<T>::get(cid), &signers),
                );
                Some(ConfigurationState { hash, signers })
            }

            pub fn configuration_weight(
                cid: &CidNumberOf<T>,
                request: &ConfigurationRequest,
                approvals: usize,
            ) -> frame_support::weights::Weight {
                let state = Self::policy_state_weight(cid, request.encoded_size() as u32);
                entitybase::configuration::configuration_weight(
                    request,
                    approvals,
                    state,
                    T::DbWeight::get(),
                )
            }
        }
    };
}
