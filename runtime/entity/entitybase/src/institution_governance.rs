//! 定义机构治理结果、注册状态指纹和原子登记的共用协议。 / Define the shared protocol for institution-governance outcomes, registration-state fingerprints, and atomic registration.

extern crate alloc;

use alloc::vec::Vec;
use codec::{Decode, Encode};
use frame_support::dispatch::DispatchResult;
use frame_support::pallet_prelude::DecodeWithMemTracking;
use primitives::cid::code::InstitutionCode;
use scale_info::TypeInfo;
use sp_runtime::{
    traits::{BlakeTwo256, Hash},
    Debug,
};

use crate::{
    BusinessActionId, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionRoleStatus, RolePermissionOperation,
};

/// 普通机构政策扫描上限；任职总量另受实体的 MaxRoleEntries 限制。 / The upper limit of policy scanning of ordinary institutions; the total number of positions is also limited by the MaxRoleEntries of the entity.
pub const MAX_POLICY_ROLES: u32 = 64;
/// 单机构原生权限总量上限，覆盖原有单岗256项协议边界。 / The upper limit of the total amount of native permissions of a single institution covers the original 256 protocol boundaries of a single post.
pub const MAX_POLICY_PERMISSIONS: u32 = 256;

/// Runtime与登记客户端共用的授权状态指纹；snapshot只含机构授权事实，余额不参与。 / The authorization status fingerprint shared by Runtime and the registration client; snapshot only contains the fact of institutional authorization, and the balance does not participate.
/// 各方必须使用相同字段顺序和有序岗位集合，不读取或创建任何storage。 / All parties must use the same field sequence and orderly post collection, and do not read or create any storage.
pub fn registration_state_hash<Snapshot: Encode>(
    module_tag: &[u8],
    snapshot: &Snapshot,
) -> [u8; 32] {
    BlakeTwo256::hash_of(&(module_tag, snapshot)).into()
}

/// 来源绑定真实已签名登记内容和origin；Registry与治理提案引用分开解释。 / Bind provenance to the actual signed registration content and origin; interpret Registry references separately from governance-proposal references.
pub fn registration_reference<Payload: Encode>(module_tag: &[u8], payload: &Payload) -> [u8; 32] {
    BlakeTwo256::hash_of(&(module_tag, InstitutionAssignmentSource::Registry, payload)).into()
}

/// 创建动态岗位时提交的权限规格。 / Permission specifications submitted when creating dynamic positions.
///
/// 创建者不知道 runtime 即将生成的岗位码，因此这里只提交业务动作和操作；entity / The creator does not know the job code that runtime is about to generate, so only business actions and operations are submitted here; entity
/// 在执行通过提案时补齐完整 `RoleSubject`，形成 `RoleBusinessPermission`。 / Complete the `RoleSubject` when executing the proposal to form `RoleBusinessPermission`.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct RolePermissionSpec {
    pub business_action_id: BusinessActionId<Vec<u8>>,
    pub operation: RolePermissionOperation,
}

/// 单条目标任职。 / Single target position.
///
/// 每位任职人员独立携带任期和来源，避免整体换届接口把存量成员错误改成同一任期。 / Each staff member carries the term of office and source independently to avoid the overall change interface to mistakenly change the stock members to the same term of office.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionAssignmentTarget {
    pub person_cid: Vec<u8>,
    pub term_start: u32,
    pub term_end: u32,
    pub assignment_source: InstitutionAssignmentSource,
    pub assignment_source_ref: Vec<u8>,
    pub assignment_status: InstitutionAssignmentStatus,
}

/// 一个岗位的完整目标任职集合。 / The complete target position collection of a position.
///
/// 未出现在结果中的岗位保持不变；出现在结果中的岗位按本集合整体替换。动态岗位 / The positions that do not appear in the results remain unchanged; the positions that appear in the results are replaced as a whole according to this collection. Dynamic positions
/// 可以提交空集合表示暂时空缺，固定创世岗位仍必须满足协议席位数。 / An empty collection can be submitted to indicate temporary vacancy, and the fixed creation position must still meet the agreed number of seats.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionRoleAssignmentChange {
    pub role_code: Vec<u8>,
    pub assignments: Vec<InstitutionAssignmentTarget>,
}

/// 动态岗位唯一允许的生命周期操作。 / The only lifecycle operation allowed in dynamic positions.
///
/// 创建时禁止提交岗位码；改名不能夹带权限或任期变化；删除后岗位码由 / It is forbidden to submit the job code when creating; the name change cannot be changed with permission or term of office; after deletion, the job code is
/// `UsedRoleCodes` 永久占用，不存在恢复或复用分支。 / `UsedRoleCodes` is permanently occupied, and there is no recovery or reuse branch.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub enum InstitutionRoleMutation {
    /// 创建新动态岗位，并原子写入非空原生权限与初始任职。 / Create a new dynamic role and atomically write its nonempty native permissions and initial appointments.
    Create {
        role_name: Vec<u8>,
        term_required: bool,
        seats: u32,
        permissions: Vec<RolePermissionSpec>,
        assignments: Vec<InstitutionAssignmentTarget>,
    },
    /// 只修改现有动态岗位的公开名称。 / Only modify the public name of the existing dynamic positions.
    Rename {
        role_code: Vec<u8>,
        role_name: Vec<u8>,
    },
    /// 删除现有动态岗位、权限和当前任职；岗位码永久不释放。 / Delete the existing dynamic positions, permissions and current positions; the job code will not be released forever.
    Delete { role_code: Vec<u8> },
    /// 调整普通动态岗位属性；任职变更必须在同一治理结果中满足目标属性。 / Adjust the attributes of ordinary dynamic positions; job changes must meet the target attributes in the same governance results.
    #[codec(index = 3)]
    Configure {
        role_code: Vec<u8>,
        term_required: bool,
        seats: u32,
        role_status: InstitutionRoleStatus,
    },
}

/// 普通动态岗位的完整目标原生权限，不能以空集合隐式删除链上岗位。 / The complete target native permissions of an ordinary dynamic role; an empty set must not implicitly delete an on-chain role.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct RolePermissionChange {
    pub role_code: Vec<u8>,
    pub permissions: Vec<RolePermissionSpec>,
}

/// 机构自身治理的原生权限和共同阈值，不保存模块业务权限。 / The native permissions and common thresholds of the institution's own governance do not save the module business permissions.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionPolicyAction {
    pub permission_changes: Vec<RolePermissionChange>,
    pub threshold: Option<u32>,
}

/// 内部投票冻结的政策目标及原机构状态指纹；不建立新的政策存储。 / The policy goals frozen by internal voting and the fingerprint of the original institutional status; do not establish a new policy storage.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionPolicyProposal {
    pub institution_code: InstitutionCode,
    pub cid_number: Vec<u8>,
    pub action: InstitutionPolicyAction,
    pub expected_state_hash: [u8; 32],
}

/// 法定代表人公开信息目标变更。 / The objective of the legal representative's disclosure of information has been changed.
///
/// 姓、名和人员 CID 一起登记或更换，并与法定代表人岗位任职一致。 / Names and person CID are recorded or replaced together and match the representative appointment.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub enum InstitutionLegalRepresentativeChange {
    /// 任命或更换法定代表人，完整公开人员字段必须同时写入。 / When appointing or replacing a legal representative, the full public personnel field must be written at the same time.
    Set {
        family_name: Vec<u8>,
        given_name: Vec<u8>,
        person_cid: Vec<u8>,
    },
    /// 保留原编码以解码历史调用；当前有法定代表人时必须整体更换。 / Retained for historical decoding; an appointed representative must be replaced atomically.
    Clear,
}

/// 业务模块交给 entity 的机构治理最终结果。 / The final result of the institutional governance of the business module handed over to the entity.
///
/// 一个结果可以同时调整多个岗位、多个岗位任职及法定代表人；entity 必须在同一 / One result can adjust multiple positions, multiple positions and legal representatives at the same time; entity must be in the same
/// 存储事务内完成任职和法定代表人一致性校验及写入，任一步失败则全部回滚。 / Validate and write appointments and legal-representative consistency within a storage transaction; any failure rolls back every change.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionGovernanceResult {
    pub institution_code: InstitutionCode,
    /// 被治理机构的唯一身份 CID；不得使用主账户或任意账户代替。 / The governed institution's unique CID; neither its main account nor any arbitrary account may substitute for it.
    pub cid_number: Vec<u8>,
    /// 投票引擎实际分配的提案 ID；动态岗位码必须使用该值生成。 / The proposal ID actually assigned by the voting engine; the dynamic job code must be generated using this value.
    pub proposal_id: u128,
    pub role_mutations: Vec<InstitutionRoleMutation>,
    pub assignment_changes: Vec<InstitutionRoleAssignmentChange>,
    pub legal_representative_change: Option<InstitutionLegalRepresentativeChange>,
    /// 指向产生本结果的登记、选举、投票或其他业务记录；不存在 `creator_account_id` 字段。 / Point to the registration, election, voting or other business records that produce this result; there is no `creator_account_id` field.
    pub result_source_ref: Vec<u8>,
}

/// 机构岗位、任职和法定代表人治理载荷。 / Institutional positions, positions and legal representatives govern the load.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionGovernanceAction {
    pub role_mutations: Vec<InstitutionRoleMutation>,
    pub assignment_changes: Vec<InstitutionRoleAssignmentChange>,
    pub legal_representative_change: Option<InstitutionLegalRepresentativeChange>,
}

/// 注册局登记的岗位和任职变更。法定代表人任免走机构治理结果。 / Changes in positions and positions registered by the Registry Bureau. The appointment and dismissal of the legal representative goes to the results of institutional governance.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionRoleRegistration {
    pub role_mutations: Vec<InstitutionRoleMutation>,
    pub assignment_changes: Vec<InstitutionRoleAssignmentChange>,
}

impl InstitutionRoleRegistration {
    /// 按编码长度和各类记录数计算登记工作量。 / Calculate the registration workload according to the length of the code and the number of records of each type.
    pub fn registration_work(&self) -> (u32, u32, u32, u32) {
        let encoded_units =
            u32::try_from(self.encoded_size().saturating_add(255) / 256).unwrap_or(u32::MAX);
        let mut permissions = 0u32;
        let mut assignments = self.assignment_changes.iter().fold(0u32, |count, change| {
            count.saturating_add(change.assignments.len() as u32)
        });
        for mutation in &self.role_mutations {
            if let InstitutionRoleMutation::Create {
                permissions: specs,
                assignments: targets,
                ..
            } = mutation
            {
                permissions = permissions.saturating_add(specs.len() as u32);
                assignments = assignments.saturating_add(targets.len() as u32);
            }
        }
        (
            encoded_units,
            (self.role_mutations.len() as u32).saturating_add(self.assignment_changes.len() as u32),
            permissions,
            assignments,
        )
    }
}

/// 写入 ProposalData 的机构治理提案载荷。 / The institutional governance proposal load written into ProposalData.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionGovernanceProposal {
    pub institution_code: InstitutionCode,
    pub cid_number: Vec<u8>,
    pub action: InstitutionGovernanceAction,
}

/// 已完成业务结果写入 entity 的唯一跨模块入口。 / The only cross-module entrance for the completed business results to be written to entity.
pub trait InstitutionGovernanceResultHandler {
    fn apply_institution_governance_result(
        result: InstitutionGovernanceResult,
    ) -> DispatchResult;
}

impl InstitutionGovernanceResultHandler for () {
    fn apply_institution_governance_result(
        _result: InstitutionGovernanceResult,
    ) -> DispatchResult {
        Err(sp_runtime::DispatchError::Other(
            "InstitutionGovernanceResultHandlerNotConfigured",
        ))
    }
}


/// A registration officer directly registers an institution with its initial configuration.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct NewInstitutionRegistration {
    pub names: [Vec<u8>; 6],
    pub town_code: Vec<u8>,
    pub parent_cid: Option<Vec<u8>>,
    pub representative: crate::LegalRepresentative<Vec<u8>, Vec<u8>>,
    pub governance_members: Vec<Vec<u8>>,
}
