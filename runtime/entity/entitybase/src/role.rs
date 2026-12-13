//! 定义跨pallet的机构岗位、任职和业务权限类型及只读查询。 / Define cross-pallet institutional positions, job and business authority types and read-only queries.

extern crate alloc;

use alloc::vec::Vec;
use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::pallet_prelude::DecodeWithMemTracking;
use scale_info::TypeInfo;
use sp_runtime::{
    traits::{BlakeTwo256, Hash},
    Debug,
};

/// 岗位代码最大字节数。岗位代码是授权稳定键，不使用可变岗位名称进行鉴权。 / The maximum number of bytes of the job code. The job code is the authorization stability key, and the variable job name is not used for authentication.
pub const INSTITUTION_ROLE_CODE_MAX_BYTES: u32 = 64;

/// 任职来源引用最大字节数。 / The maximum number of bytes quoted by the source of service.
pub const ASSIGNMENT_SOURCE_REF_MAX_BYTES: u32 = 128;

/// 业务模块标签最大字节数，与 `VotePlan` 的跨端契约一致。 / The maximum number of bytes of business module tags is consistent with the cross-terminal contract of `VotePlan`.
pub const BUSINESS_MODULE_TAG_MAX_BYTES: u32 = 32;

/// 单个岗位最多绑定的业务权限数量。 / The maximum number of business permissions bound by a single position.
pub const MAX_ROLE_PERMISSIONS_PER_ROLE: u32 = 256;

/// 根据已通过提案生成动态岗位码。 / Generate a dynamic job code according to the approved proposal.
///
/// 输出固定为 `R_` 加 32 位大写十六进制。nonce 由所属 entity pallet 单调递增， / The output is fixed as `R_` plus 32-bit capital hexadecimal. Nonce is monotonously increased by the entity pallet to which it belongs,
/// 调用方没有任何提交或覆盖岗位码的入口。 / The caller does not have any entrance to submit or cover the job code.
///
/// `module_tag` 是所属 entity pallet 的 `MODULE_TAG`（`b"pub-mgmt"` / `b"pri-mgmt"`）， / `module_tag` is the `MODULE_TAG` of the entity pallet (`b"pub-mgmt"` / `b"pri-mgmt"`),
/// 用于区分公权和私权实体生成岗位码时的哈希域。 / Separates the hash domains used by public and private entities to derive role codes.
pub fn generate_dynamic_role_code(
    module_tag: &[u8],
    cid_number: &[u8],
    nonce: u64,
    proposal_id: u128,
) -> Vec<u8> {
    let hash = BlakeTwo256::hash_of(&(module_tag, cid_number, nonce, proposal_id));
    dynamic_role_code_from_hash(hash.as_ref())
}

/// 共同签署创建岗位时由真实配置摘要参与生成岗位码。 / Derive role codes from the approved configuration hash.
pub fn configured_role_code(module_tag: &[u8], cid: &[u8], nonce: u64, reference: &[u8]) -> Vec<u8> {
    let hash = BlakeTwo256::hash_of(&(module_tag, cid, nonce, b"configuration", reference));
    dynamic_role_code_from_hash(hash.as_ref())
}

fn dynamic_role_code_from_hash(hash: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut role_code = Vec::with_capacity(34);
    role_code.extend_from_slice(b"R_");
    for byte in &hash[..16] {
        role_code.push(HEX[(byte >> 4) as usize]);
        role_code.push(HEX[(byte & 0x0f) as usize]);
    }
    role_code
}

/// 机构岗位授权主体。 / The authorized subject of the institutional position.
///
/// 授权主体由机构 CID 和机构内唯一的岗位码组成。 / The authorized subject is composed of the CID of the institution and the unique job code in the institution.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct RoleSubject<CidNumber, RoleCode> {
    /// 机构唯一 CID。 / The only CID of the institution.
    pub cid_number: CidNumber,
    /// 机构内唯一且永不复用的岗位码。 / The only and never-used job code in the institution.
    pub role_code: RoleCode,
}

/// 业务动作稳定标识。 / Stable logo of business action.
///
/// `module_tag` 绑定业务模块，`action_code` 绑定模块内具体动作；二者必须同时参与权限 / `module_tag` binds the business module, and `action_code` binds the specific action in the module; both must participate in the permissions at the same time.
/// 和投票计划校验。 / And the verification of the voting plan.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct BusinessActionId<ModuleTag> {
    /// 业务模块现有 `MODULE_TAG`。 / The business module has `MODULE_TAG`.
    pub module_tag: ModuleTag,
    /// 模块内稳定动作码，SCALE 固定按 `u32` 小端编码。 / The stable action code in the module, SCALE is fixed to `u32` small end coding.
    pub action_code: u32,
}

/// 岗位对业务动作的权限操作。 / The position has the authority to operate the business action.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum RolePermissionOperation {
    /// 发起该业务动作的提案。 / Launch the proposal for the business action.
    Propose,
    /// 参与该业务动作绑定的岗位投票。 / Participate in the position voting of the business action binding.
    Vote,
}

/// 一条完整岗位业务权限。 / A complete position business authority.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct RoleBusinessPermission<CidNumber, RoleCode, ModuleTag> {
    /// 被授权的完整机构岗位主体。 / The authorized full body of the institutional position.
    pub role_subject: RoleSubject<CidNumber, RoleCode>,
    /// 被授权的具体业务动作。 / The specific business actions authorized.
    pub business_action_id: BusinessActionId<ModuleTag>,
    /// 发起或投票权限。 / Initiate or vote authority.
    pub operation: RolePermissionOperation,
}

/// 投票与业务授权主体。 / Voting and business authorization subjects.
///
/// 机构岗位和个人多签使用不同枚举分支，禁止用个人多签账户伪装机构岗位主体。 / Institution roles and personal multisig use separate enum variants; a personal multisig account must not impersonate an institution-role subject.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub enum AuthorizationSubject<CidNumber, RoleCode, AccountId> {
    /// 机构 CID 与岗位码组成的岗位主体。 / The main body of the position composed of the institutional CID and the job code.
    Institution(RoleSubject<CidNumber, RoleCode>),
    /// 独立个人多签账户主体。 / Independent individual multi-sign account subject.
    PersonalMultisig(AccountId),
}

/// 机构岗位当前状态。 / The current status of the institutional position.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum InstitutionRoleStatus {
    /// 岗位可接受任职并参与业务授权。 / The position can accept the position and participate in business authorization.
    Active,
    /// 岗位已停用；历史任职仍由链上事件保留。 / The position has been disabled; the historical position is still retained by on-chain events.
    Inactive,
}

/// 机构岗位任职来源。 / Sources of institutional positions.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum InstitutionAssignmentSource {
    /// 创世常量写入。 / The creation constant is written.
    Genesis,
    /// 注册局依法登记写入。 / The registration bureau shall register and write in accordance with the law.
    Registry,
    /// 普选最终结果写入。 / The final result of universal surution is written.
    PopularElection,
    /// 机构内部互选最终结果写入。 / The final results of the internal mutual election of the institution are written.
    MutualElection,
    /// 提名任免最终结果写入。 / The final result of the nomination and appointment and dismissal is written.
    NominationAppointment,
    /// 机构内部治理提案最终结果写入。 / The final result of the internal governance proposal of the institution is written.
    InstitutionGovernance,
}

/// 机构岗位任职当前状态。 / The current status of institutional positions.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum InstitutionAssignmentStatus {
    /// 当前有效任职。 / Currently in a valid position.
    Active,
    /// 任职已经结束。 / The term of office is over.
    Ended,
}

/// 单个机构的岗位定义。 / Job definition of a single institution.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct InstitutionRole<CidNumber, RoleCode, RoleName> {
    /// 所属机构 CID。 / Affiliated institution CID.
    pub cid_number: CidNumber,
    /// 机构内唯一且创建后不可变的岗位代码。 / The unique post code in the organization and immmatable after creation.
    pub role_code: RoleCode,
    /// 公开岗位名称；只用于展示，不参与授权。 / Disclose the job title; it is only for display and does not participate in authorization.
    pub role_name: RoleName,
    /// 是否强制要求非零且有效的开始、结束日期。 / Whether to require a non-zero and valid start and end date.
    pub term_required: bool,
    /// 岗位当前状态。 / The current status of the position.
    pub role_status: InstitutionRoleStatus,
    /// 岗位席位容量。任职人数由岗位任职记录决定。 / The capacity of the position. The number of positions is determined by the position record.
    pub seats: u32,
}

impl<Cid, Code, Name> InstitutionRole<Cid, Code, Name>
where
    Code: TryFrom<Vec<u8>>,
    Name: TryFrom<Vec<u8>>,
{
    /// 从固定规格构造系统管理员岗位定义。 / Build the fixed system administrator role from its protocol definition.
    pub fn system_administrator(cid_number: Cid) -> Option<Self> {
        use primitives::institution_constraints::{
            ROLE_CODE_SYSTEM_ADMINISTRATOR, ROLE_NAME_SYSTEM_ADMINISTRATOR, SYSTEM_ADMINISTRATOR_SEATS,
        };
        Some(Self {
            cid_number,
            role_code: ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec().try_into().ok()?,
            role_name: ROLE_NAME_SYSTEM_ADMINISTRATOR.to_vec().try_into().ok()?,
            term_required: false,
            role_status: InstitutionRoleStatus::Active,
            seats: SYSTEM_ADMINISTRATOR_SEATS,
        })
    }
}

/// 人员在某机构岗位上的任职事实，当前签名钱包由 identity 查询。 / The fact that a person holds a particular institution role; query identity for the current signing wallet.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct InstitutionAssignment<CidNumber, RoleCode, SourceRef> {
    /// 任职机构 CID。 / Service institution CID.
    pub cid_number: CidNumber,
    /// 任职人员的完整 CID。 / The complete CID of the staff.
    pub person_cid: CidNumber,
    /// 所任岗位稳定代码。 / The stable code of the position assigned.
    pub role_code: RoleCode,
    /// 任期开始日（自纪元起的天数）；无任期岗位固定为 0。 / The start date of the term of office (the number of days from the era); the non-term position is fixed at 0.
    pub term_start: u32,
    /// 任期结束日（自纪元起的天数）；无任期岗位固定为 0。 / The end date of the term of office (the number of days since the era); positions without term are fixed at 0.
    pub term_end: u32,
    /// 任职来源。 / Source of position.
    pub assignment_source: InstitutionAssignmentSource,
    /// 投票、选举、任命或注册结果的追溯引用；创世可为空。 / Retroactive reference of voting, election, appointment or registration results; creation can be empty.
    pub assignment_source_ref: SourceRef,
    /// 任职当前状态。 / The current status of the position.
    pub assignment_status: InstitutionAssignmentStatus,
}

/// 机构岗位与任职只读接口。 / Read-only interface between institutional positions and positions.
///
/// 业务模块必须按“机构 CID + 稳定岗位代码 + 有效任职”鉴权，不能比较岗位名称。 / Business modules must authorize by institution CID, stable role code, and active appointment, never by comparing role names.
pub trait InstitutionRoleQuery<AccountId> {
    /// 当前签名钱包绑定的人员是否在指定岗位有效任职。 / Whether the person bound to the current signing wallet holds an active appointment in the specified role.
    fn is_active_assignment(cid_number: &[u8], admin: &AccountId, role_code: &[u8]) -> bool;

    /// 读取指定岗位的全部有效任职人员 CID，供建案冻结。 / Read the CID of all valid staff in the designated position for the establishment of the case.
    fn active_persons_for_role(cid_number: &[u8], role_code: &[u8]) -> Vec<Vec<u8>>;

    /// 读取当前签名钱包绑定的人员在指定机构的有效岗位代码。 / Read the active role codes held in the specified institution by the person bound to the current signing wallet.
    fn active_role_codes(cid_number: &[u8], admin: &AccountId) -> Vec<Vec<u8>>;
}

/// CID 顶层业务能力策略。 / CID top-level business capability strategy.
///
/// entity 只调用本接口判断某个完整 CID 能否拥有目标权限；具体业务能力清单由 runtime / Entity only calls this interface to determine whether a complete CID can have target permissions; the specific business capability list is runtime
/// 组装和各业务模块登记，禁止下沉到投票引擎。 / Runtime assembly and individual business modules register the capabilities; this must not be delegated to the voting engine.
pub trait InstitutionCapabilityPolicy {
    fn allows(
        cid_number: &[u8],
        business_action_id: &BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> bool;
}

impl InstitutionCapabilityPolicy for () {
    fn allows(
        _cid_number: &[u8],
        _business_action_id: &BusinessActionId<Vec<u8>>,
        _operation: RolePermissionOperation,
    ) -> bool {
        false
    }
}

/// 机构岗位业务授权统一查询入口。 / Unified inquiry entrance for institutional post business authorization.
pub trait InstitutionRoleAuthorizationQuery<AccountId> {
    /// 岗位主体是否持有目标业务权限，不判断具体账户任职。 / Whether the main body of the position holds the target business authority does not judge the specific account position.
    fn role_has_permission(
        role_subject: &RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> bool;

    /// 当前签名钱包绑定的人员是否拥有有效任职及指定业务权限。 / Whether the person bound to the current signing wallet has an active appointment and the specified business permission.
    fn is_authorized(
        admin: &AccountId,
        role_subject: &RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> bool;

    /// 返回指定 CID 内持有目标业务权限的全部岗位主体。 / Return to all the position subjects holding the target business permissions in the specified CID.
    ///
    /// 实现必须按 `role_code` 确定性排序并去重；调用方仍需将结果限制在 / The implementation must be sorted and de-weighted according to `role_code` certainty; the caller still needs to limit the results to
    /// `VotePlan` 上限内。本查询只解析岗位权限，具体账户任职由投票引擎快照。 / Within the upper limit of `VotePlan`. This query only analyzes the position permissions, and the specific account position is a snapshot of the voting engine.
    fn role_subjects_with_permission(
        cid_number: &[u8],
        business_action_id: &BusinessActionId<Vec<u8>>,
        operation: RolePermissionOperation,
    ) -> Vec<RoleSubject<Vec<u8>, Vec<u8>>>;
}

impl<AccountId> InstitutionRoleAuthorizationQuery<AccountId> for () {
    fn role_has_permission(
        _role_subject: &RoleSubject<Vec<u8>, Vec<u8>>,
        _business_action_id: &BusinessActionId<Vec<u8>>,
        _operation: RolePermissionOperation,
    ) -> bool {
        false
    }

    fn is_authorized(
        _admin: &AccountId,
        _role_subject: &RoleSubject<Vec<u8>, Vec<u8>>,
        _business_action_id: &BusinessActionId<Vec<u8>>,
        _operation: RolePermissionOperation,
    ) -> bool {
        false
    }

    fn role_subjects_with_permission(
        _cid_number: &[u8],
        _business_action_id: &BusinessActionId<Vec<u8>>,
        _operation: RolePermissionOperation,
    ) -> Vec<RoleSubject<Vec<u8>, Vec<u8>>> {
        Vec::new()
    }
}

impl<AccountId> InstitutionRoleQuery<AccountId> for () {
    fn is_active_assignment(_cid_number: &[u8], _admin: &AccountId, _role_code: &[u8]) -> bool {
        false
    }

    fn active_persons_for_role(_cid_number: &[u8], _role_code: &[u8]) -> Vec<Vec<u8>> {
        Vec::new()
    }

    fn active_role_codes(_cid_number: &[u8], _admin: &AccountId) -> Vec<Vec<u8>> {
        Vec::new()
    }
}
