//! 共用岗位、任职和权限类型，岗位目录查询和校验。 / Shared role types, catalog lookup and validation.

extern crate alloc;

use crate::institution::{
    fixed_institution_by_identity, is_permanent_singleton_code, presidential_office_cid,
    singleton_institutions, SingletonInstitution,
};
use alloc::vec::Vec;
use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::pallet_prelude::DecodeWithMemTracking;
use genesis::cid::{
    code::{InstitutionCode, FRG, NED, NJD, NRC, NRP, NSN, PRB, PRC},
    country::country_zf::FEDERAL_REGISTRY_CID,
};
use genesis::genesis::CITIZENCHAIN_FOUNDATION;
use scale_info::TypeInfo;
use sp_runtime::traits::{BlakeTwo256, Hash};
use sp_runtime::Debug;

/// 岗位管理类别。 / Classification of the position's management authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleClass {
    System,
    MutualElection,
    PopularElection,
    Appointment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionMethod {
    Registry,
    NominationAppointment,
    InstitutionAndRegistry,
    PopularElection,
    MutualElection,
    IndirectElection,
    ConstituencyElection,
    ExOfficio,
    InstitutionGovernance,
}

/// 由辖区、人口或选民来源确定的席位分配。 / Seat allocation by constituency, population, or source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatAllocation {
    /// 市自治委员会每镇一名。
    OnePerTown,
    /// 省参议会每市一名。
    OnePerCity,
    /// 省众议会各市按人口分配三至七名。
    PopulationPerCity,
    /// 市立法委员会各镇按人口分配三至七名。
    PopulationPerTown,
    /// 国家教委会按省区、大学联盟和法定学科分配。
    NationalEducationRepresentation,
    /// 大学教委会的教授、学生和独立委员分别为十一、三、一名。
    UniversityConstituencies,
    /// 初学、小学和中学教委会的教师、监护人和独立委员分别为七、三、一名。
    SchoolConstituencies,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatRange {
    pub min: u32,
    /// 空值使用 Runtime 通用岗位容量。
    pub max: Option<u32>,
    /// 允许岗位空缺。非空名单仍须满足人数区间。
    pub allow_vacancy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleSpec {
    pub role_code: &'static str,
    pub class: Option<RoleClass>,
    pub seats: SeatRange,
    pub seat_allocation: Option<SeatAllocation>,
    pub selection_method: Option<SelectionMethod>,
    pub role_name: &'static str,
    pub role_name_zh: &'static str,
    pub role_name_en: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

/// 岗位代码最大字节数。岗位代码是授权稳定键，不使用可变岗位名称进行鉴权。 / The maximum number of bytes of the job code. The job code is the authorization stability key, and the variable job name is not used for authentication.
pub const INSTITUTION_ROLE_CODE_MAX_BYTES: u32 = 64;

/// 任职来源引用最大字节数。 / The maximum number of bytes quoted by the source of service.
pub const ASSIGNMENT_SOURCE_REF_MAX_BYTES: u32 = 128;

/// 业务模块标签最大字节数，与 `VotePlan` 的跨端契约一致。 / The maximum number of bytes of business module tags is consistent with the cross-terminal contract of `VotePlan`.
pub const BUSINESS_MODULE_TAG_MAX_BYTES: u32 = 32;

/// 单个岗位最多绑定的业务权限数量。 / The maximum number of business permissions bound by a single position.
pub const MAX_ROLE_PERMISSIONS_PER_ROLE: u32 = 256;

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
    pub fn system_administrator(cid_number: Cid, runtime_capacity: u32) -> Option<Self> {
        let role = SYSTEM_ADMINISTRATOR;
        Some(Self {
            cid_number,
            role_code: role.role_code.as_bytes().to_vec().try_into().ok()?,
            role_name: role.role_name.as_bytes().to_vec().try_into().ok()?,
            term_required: false,
            role_status: InstitutionRoleStatus::Active,
            seats: capacity(&role, runtime_capacity),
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

/// 空名册按空缺规则处理，非空名册校验实际人数。 / Enforce the actual roster range, including allowed vacancies.
pub const fn valid_assignment_count(seats: SeatRange, count: usize) -> bool {
    if count == 0 && seats.allow_vacancy {
        return true;
    }
    count >= seats.min as usize
        && match seats.max {
            Some(max) => count <= max as usize,
            None => true,
        }
}

pub const fn capacity(role: &RoleSpec, runtime_capacity: u32) -> u32 {
    match role.seats.max {
        Some(max) => max,
        None => runtime_capacity,
    }
}

const fn fixed_maximum(seats: SeatRange) -> u32 {
    match seats.max {
        Some(max) => max,
        None => panic!("role requires a fixed maximum"),
    }
}

pub use ROLE_CODE_LR as ROLE_CODE_LEGAL_REPRESENTATIVE;
pub use ROLE_CODE_SYSTEM_ADINISTRATOR as ROLE_CODE_SYSTEM_ADMINISTRATOR;

pub const LEGAL_REPRESENTATIVE: RoleSpec = required(COMMON, ROLE_CODE_LEGAL_REPRESENTATIVE);
pub const SYSTEM_ADMINISTRATOR: RoleSpec = required(COMMON, ROLE_CODE_SYSTEM_ADMINISTRATOR);
pub const ACCOUNT_ADMINISTRATOR: RoleSpec = required(COMMON, ROLE_CODE_ACCOUNT_ADMINISTRATOR);
pub const CITY_REGISTRY_COMMISSIONER: RoleSpec = required(
    by_institution_code(*b"CREG"),
    ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
);
pub const PRESIDENT: RoleSpec = required(
    by_institution_code(genesis::cid::code::PRS),
    ROLE_CODE_PRESIDENT,
);
pub const FSC_DIRECTOR: RoleSpec = required(
    by_institution_code(genesis::cid::code::FSC),
    ROLE_CODE_BUREAU_DIRECTOR,
);

const fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// 机构类型定义的岗位，按表内顺序返回。
pub const fn by_institution_code(code: InstitutionCode) -> &'static [RoleSpec] {
    let mut index = 0;
    while index < BY_CODE.len() {
        if same_bytes(&BY_CODE[index].0, &code) {
            return BY_CODE[index].1;
        }
        index += 1;
    }
    &[]
}

/// 指定机构 CID 独有的岗位，按表内顺序返回。
pub const fn by_institution_cid(cid: &[u8]) -> &'static [RoleSpec] {
    let mut index = 0;
    while index < BY_CID.len() {
        if same_bytes(BY_CID[index].0, cid) {
            return BY_CID[index].1;
        }
        index += 1;
    }
    &[]
}

/// 从机构 CID 解析类型，并合并该机构的通用、类型及专有岗位。
pub fn for_institution(cid: &[u8]) -> impl Iterator<Item = &'static RoleSpec> {
    let code = core::str::from_utf8(cid)
        .ok()
        .and_then(genesis::cid::code::institution_code_from_cid_number);
    let specific = by_institution_cid(cid);
    code.into_iter().flat_map(move |code| {
        COMMON
            .iter()
            .chain(by_institution_code(code))
            .chain(specific)
    })
}

/// 识别机构适用的全部固定岗位，包括可空置及无业务上限的岗位。
pub fn is_fixed_role(cid: &[u8], role: &[u8]) -> bool {
    for_institution(cid).any(|spec| spec.role_code.as_bytes() == role)
}

/// 机构类型和专属岗位。通用岗位由机构登记流程处理。
pub fn institution_roles(
    code: InstitutionCode,
    cid: &[u8],
) -> impl Iterator<Item = &'static RoleSpec> {
    by_institution_code(code)
        .iter()
        .chain(by_institution_cid(cid))
}

pub(crate) const fn required(roles: &[RoleSpec], code: &[u8]) -> RoleSpec {
    let mut index = 0;
    while index < roles.len() {
        if same_bytes(roles[index].role_code.as_bytes(), code) {
            return roles[index];
        }
        index += 1;
    }
    panic!("required role is missing from roles.json")
}

pub const fn valid_assignment_term(required: bool, start: u32, end: u32) -> bool {
    if required {
        start > 0 && end >= start
    } else {
        start == 0 && end == 0
    }
}

pub fn is_effective_assignment(
    active: bool,
    term_required: bool,
    start: u32,
    end: u32,
    now: impl FnOnce() -> u64,
) -> bool {
    if !active || !valid_assignment_term(term_required, start, end) {
        return false;
    }
    if !term_required {
        return true;
    }
    let day = now() / 86_400;
    u64::from(start) <= day && day <= u64::from(end)
}

pub const ROLE_NAME_PRESIDENT: &[u8] = PRESIDENT.role_name.as_bytes();

pub fn is_presidential_role(cid: &[u8], role: &[u8]) -> bool {
    role == ROLE_CODE_PRESIDENT && cid == presidential_office_cid()
}
pub const ROLE_NAME_SYSTEM_ADMINISTRATOR: &[u8] = SYSTEM_ADMINISTRATOR.role_name.as_bytes();
pub const MIN_CONFIGURATION_ADMINISTRATORS: usize = genesis::sign::MIN_INSTITUTION_ADMINISTRATORS;
/// 同一区块读取固定系统管理员岗位的 Runtime 接口。 / Runtime API for the fixed system administrator role at the selected block.
pub const SYSTEM_ADMINISTRATOR_API: &str = "InstitutionApi_system_administrator";

/// 法定成员岗位名称。 / Statutory member role names.
pub const ROLE_NAME_SENATOR: &[u8] = required(by_institution_code(NSN), ROLE_CODE_SENATOR)
    .role_name
    .as_bytes();
pub const ROLE_NAME_REPRESENTATIVE: &[u8] =
    required(by_institution_code(NRP), ROLE_CODE_REPRESENTATIVE)
        .role_name
        .as_bytes();
pub const ROLE_NAME_COMMITTEE_MEMBER: &[u8] =
    required(by_institution_code(NRC), ROLE_CODE_COMMITTEE_MEMBER)
        .role_name
        .as_bytes();
/// 法定代表人岗位名称。 / Legal representative role name.
pub const ROLE_NAME_LEGAL_REPRESENTATIVE: &[u8] = LEGAL_REPRESENTATIVE.role_name.as_bytes();
/// 联邦安全局局长名称。 / Federal Security Agency director title.
pub const ROLE_NAME_BUREAU_DIRECTOR: &[u8] = FSC_DIRECTOR.role_name.as_bytes();
pub const ROLE_NAME_DIRECTOR: &[u8] = ROLE_NAME_DIRECTOR_BOARD;

/// 识别受保护的法定代表人岗位。 / Identify the protected legal representative role.
pub fn is_legal_representative_role(role_code: &[u8]) -> bool {
    role_code == ROLE_CODE_LEGAL_REPRESENTATIVE
}

pub fn valid_role_capacity(role_code: &[u8], seats: u32, runtime_capacity: u32) -> bool {
    (1..=runtime_capacity).contains(&seats)
        && (!is_legal_representative_role(role_code)
            || seats == fixed_maximum(LEGAL_REPRESENTATIVE.seats))
}

pub const FEDERAL_REGISTRY_COMMISSIONER: RoleSpec = required(
    by_institution_cid(FEDERAL_REGISTRY_CID.as_bytes()),
    ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
);

/// 市注册局的正式专员岗位名称。
pub const ROLE_NAME_CITY_REGISTRY_COMMISSIONER: &[u8] =
    CITY_REGISTRY_COMMISSIONER.role_name.as_bytes();

/// 已登记对象仅由归属局办理。SELF 仅向联邦注册局开放首次登记。
pub fn registry_can_handle_person(
    registrar: &[u8],
    owner: &[u8],
    first_registration: bool,
) -> bool {
    owner == registrar
        || (first_registration && owner == b"SELF" && registrar == FEDERAL_REGISTRY_CID.as_bytes())
}

/// 识别可直接办理登记业务的正式专员岗位。
pub fn is_registry_commissioner_role(registry: &[u8], role: &[u8]) -> bool {
    use genesis::cid::{code, number};
    let Ok(parts) = number::parse_cid_number_parts_bytes(registry) else {
        return false;
    };
    if parts.institution == code::FRG {
        return registry == FEDERAL_REGISTRY_CID.as_bytes()
            && role == FEDERAL_REGISTRY_COMMISSIONER.role_code.as_bytes();
    }
    parts.institution == *b"CREG"
        && role == ROLE_CODE_CITY_REGISTRY_COMMISSIONER
        && number::cid_scope_codes(registry).is_ok_and(|(_, city)| city != *b"000")
}

/// Ordinary registration uses the existing statutory roles of the same registry.
pub fn is_registry_business_role(registry: &[u8], role: &[u8]) -> bool {
    if is_registry_commissioner_role(registry, role) {
        return true;
    }
    matches!(role, ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_SYSTEM_ADMINISTRATOR)
        && (registry == FEDERAL_REGISTRY_CID.as_bytes()
            || is_registry_commissioner_role(registry, ROLE_CODE_CITY_REGISTRY_COMMISSIONER))
}

pub fn appointment_in_scope(
    actor: &[u8],
    role: &[u8],
    target: &[u8],
    code: InstitutionCode,
) -> bool {
    genesis::cid::number::cid_scope_codes(target)
        .is_ok_and(|scope| appointment_in_scope_at(actor, role, target, code, scope))
}

pub fn appointment_in_scope_at(
    actor: &[u8],
    role: &[u8],
    target: &[u8],
    code: InstitutionCode,
    scope: ([u8; 2], [u8; 3]),
) -> bool {
    use genesis::cid::{
        code::{self, AdminLevel},
        number,
    };
    if !is_registry_commissioner_role(actor, role)
        || number::parse_cid_number_parts_bytes(target)
            .ok()
            .map(|parts| parts.institution)
            != Some(code)
        || code == *b"CREG"
        || target == actor
    {
        return false;
    }
    if actor == FEDERAL_REGISTRY_CID.as_bytes() {
        return true;
    }
    !matches!(
        code::admin_level(&code),
        Some(AdminLevel::National | AdminLevel::Province)
    ) && number::cid_scope_codes(actor) == Ok(scope)
}

/// 市镇公权行政机构随属地市注册局登记，市注册局自身属联邦。 / City and town public bodies register locally; municipal registries register federally.
pub fn requires_municipal_registrar(code: InstitutionCode) -> bool {
    use genesis::cid::code::{admin_level, AdminLevel};
    code != *b"CREG" && matches!(admin_level(&code), Some(AdminLevel::City | AdminLevel::Town))
}

/// 检查登记业务辖区。 / Check jurisdiction for registration.
pub fn registry_role_in_scope(
    actor: &[u8],
    role: &[u8],
    target: &[u8],
    code: InstitutionCode,
) -> bool {
    use genesis::cid::{
        code::{self, AdminLevel},
        number,
    };
    if !is_registry_business_role(actor, role) {
        return false;
    }
    let Ok(parts) = number::parse_cid_number_parts_bytes(actor) else {
        return false;
    };
    let Ok(target_parts) = number::parse_cid_number_parts_bytes(target) else {
        return false;
    };
    if target_parts.institution != code {
        return false;
    }
    if code::is_fixed_governance_code(&code)
        && fixed_institution_by_identity(code, target).is_none()
    {
        return false;
    }
    if is_permanent_singleton_code(&code)
        && !singleton_institutions()
            .iter()
            .any(|i| i.code == code && i.cid_number.as_bytes() == target)
    {
        return false;
    }
    let Ok((province, city)) = number::cid_scope_codes(target) else {
        return false;
    };
    if parts.institution == code::FRG {
        return true;
    }
    parts.institution == *b"CREG"
        && code != *b"CREG"
        && !matches!(
            code::admin_level(&code),
            Some(AdminLevel::National | AdminLevel::Province)
        )
        && number::cid_scope_codes(actor).is_ok_and(|scope| scope == (province, city))
}

/// 护宪大法官岗位名。 / Constitutional justice role name.
pub const ROLE_CONSTITUTION_GUARD: &[u8] =
    required(by_institution_code(NJD), ROLE_CODE_CONSTITUTION_GUARD)
        .role_name
        .as_bytes();

/// 固定岗位公开名称。 / Public names of fixed roles.
pub const ROLE_NAME_DIRECTOR_BOARD: &[u8] = required(by_institution_code(PRB), ROLE_CODE_DIRECTOR)
    .role_name
    .as_bytes();
pub const ROLE_NAME_CHIEF_JUSTICE: &[u8] =
    required(by_institution_code(NJD), ROLE_CODE_CHIEF_JUSTICE)
        .role_name
        .as_bytes();
pub const ROLE_NAME_DEPUTY_CHIEF_JUSTICE: &[u8] =
    required(by_institution_code(NJD), ROLE_CODE_DEPUTY_CHIEF_JUSTICE)
        .role_name
        .as_bytes();
pub const ROLE_NAME_JUSTICE: &[u8] = required(by_institution_code(NJD), ROLE_CODE_JUSTICE)
    .role_name
    .as_bytes();

/// NJD 护宪大法官固定席位数。 / Fixed constitutional justice seats in NJD.
pub const NJD_CONSTITUTION_GUARD_SEATS: u32 =
    fixed_maximum(required(by_institution_code(NJD), ROLE_CODE_CONSTITUTION_GUARD).seats);

/// 岗位和任职的有效状态编码。 / Active status codes for roles and appointments.
pub const ROLE_STATUS_ACTIVE: u8 = 0;
pub const ASSIGNMENT_STATUS_ACTIVE: u8 = 0;

/// 固定岗位及席位配置。 / Fixed role and seat specification.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FixedRoleSpec {
    /// 岗位码。 / Role code.
    pub role_code: &'static [u8],
    /// 公开岗位名。 / Public role name.
    pub role_name: &'static [u8],
    /// 席位数。 / Seat count.
    pub seats: u32,
}

/// 列出固定治理机构按机构类型定义的岗位。
pub fn fixed_role_specs(code: InstitutionCode) -> Vec<FixedRoleSpec> {
    if !matches!(code, NRC | PRC | PRB | NJD) {
        return Vec::new();
    }
    by_institution_code(code)
        .iter()
        .filter(|role| is_genesis_governance_role(code, role.role_code.as_bytes()))
        .chain(core::iter::once(&LEGAL_REPRESENTATIVE))
        .map(|role| FixedRoleSpec {
            role_code: role.role_code.as_bytes(),
            role_name: role.role_name.as_bytes(),
            seats: fixed_maximum(role.seats),
        })
        .collect()
}

/// 创世治理和历史授权使用的岗位集合。 / Roles used by genesis governance and existing authorization.
pub fn is_genesis_governance_role(code: InstitutionCode, role: &[u8]) -> bool {
    match code {
        NRC | PRC => role == ROLE_CODE_COMMITTEE_MEMBER,
        PRB => role == ROLE_CODE_DIRECTOR,
        NJD => matches!(
            role,
            ROLE_CODE_CONSTITUTION_GUARD
                | ROLE_CODE_CHIEF_JUSTICE
                | ROLE_CODE_DEPUTY_CHIEF_JUSTICE
                | ROLE_CODE_JUSTICE
        ),
        FRG => role == ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
        _ => false,
    }
}

/// 按机构码和岗位码查询固定治理席位数。
pub fn fixed_role_seats(code: InstitutionCode, role_code: &[u8]) -> Option<u32> {
    if role_code == ROLE_CODE_LEGAL_REPRESENTATIVE {
        return LEGAL_REPRESENTATIVE.seats.max;
    }
    let roles = match code {
        FRG => by_institution_cid(FEDERAL_REGISTRY_CID.as_bytes()),
        NRC | PRC | PRB | NJD => by_institution_code(code),
        _ => &[],
    };
    roles
        .iter()
        .find(|role| {
            role.role_code.as_bytes() == role_code && is_genesis_governance_role(code, role_code)
        })?
        .seats
        .max
}

fn fixed_governance_role(code: InstitutionCode, cid: &[u8], role: &[u8]) -> Option<RoleSpec> {
    fixed_institution_by_identity(code, cid)?;
    if role == ROLE_CODE_LEGAL_REPRESENTATIVE {
        return Some(LEGAL_REPRESENTATIVE);
    }
    institution_roles(code, cid)
        .copied()
        .find(|spec| spec.role_code.as_bytes() == role && is_genesis_governance_role(code, role))
}

/// Identify the fixed reserve seat whose occupants are appointed by the institution.
pub fn reserve_appointment_role(code: InstitutionCode, cid: &[u8]) -> Option<RoleSpec> {
    let role = match code {
        NRC | PRC => ROLE_CODE_COMMITTEE_MEMBER,
        PRB => ROLE_CODE_DIRECTOR,
        _ => return None,
    };
    fixed_governance_role(code, cid, role)
}

/// 按创世机构身份查找有效任职人数区间。
pub fn fixed_role_range_by_identity(
    code: InstitutionCode,
    cid: &[u8],
    role: &[u8],
) -> Option<SeatRange> {
    Some(fixed_governance_role(code, cid, role)?.seats)
}

pub fn fixed_role_seats_by_identity(code: InstitutionCode, cid: &[u8], role: &[u8]) -> Option<u32> {
    fixed_role_range_by_identity(code, cid, role)?.max
}

pub fn fixed_role_assignment_bounds_by_identity(
    code: InstitutionCode,
    cid: &[u8],
    role: &[u8],
) -> Option<(u32, u32)> {
    let seats = fixed_role_range_by_identity(code, cid, role)?;
    let minimum = if seats.allow_vacancy { 0 } else { seats.min };
    Some((minimum, seats.max?))
}

/// 机构法定成员岗位及人数范围。 / Statutory member role and headcount range.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemberCompositionSpec {
    pub institution: SingletonInstitution,
    pub role_code: &'static [u8],
    pub role_name: &'static [u8],
    pub min_members: u32,
    pub max_members: u32,
    seats: SeatRange,
}

impl MemberCompositionSpec {
    pub const fn contains_count(&self, count: usize) -> bool {
        valid_assignment_count(self.seats, count)
    }
}

/// 三个法定成员机构的名单区间由岗位表提供。
pub fn member_composition_specs() -> Vec<MemberCompositionSpec> {
    let institutions = singleton_institutions();
    [
        (NSN, ROLE_CODE_SENATOR),
        (NRP, ROLE_CODE_REPRESENTATIVE),
        (NED, ROLE_CODE_COMMITTEE_MEMBER),
    ]
    .into_iter()
    .map(|(code, role_code)| {
        let institution = institutions
            .iter()
            .copied()
            .find(|institution| institution.code == code)
            .expect("member composition institution is missing");
        let role = required(by_institution_code(code), role_code);
        MemberCompositionSpec {
            institution,
            role_code: role.role_code.as_bytes(),
            role_name: role.role_name.as_bytes(),
            min_members: role.seats.min,
            max_members: fixed_maximum(role.seats),
            seats: role.seats,
        }
    })
    .collect()
}

/// 按机构码和 CID 查询成员规则。
pub fn member_composition_by_identity(
    code: InstitutionCode,
    cid: &[u8],
) -> Option<MemberCompositionSpec> {
    member_composition_specs()
        .into_iter()
        .find(|spec| spec.institution.code == code && spec.institution.cid_number.as_bytes() == cid)
}

pub const NRC_COMMITTEE_SEATS: u32 =
    fixed_maximum(required(by_institution_code(NRC), ROLE_CODE_COMMITTEE_MEMBER).seats);
pub const PRC_COMMITTEE_SEATS: u32 =
    fixed_maximum(required(by_institution_code(PRC), ROLE_CODE_COMMITTEE_MEMBER).seats);
pub const PRB_DIRECTOR_SEATS: u32 =
    fixed_maximum(required(by_institution_code(PRB), ROLE_CODE_DIRECTOR).seats);
pub const NJD_JUDICIAL_SEATS: u32 = NJD_CONSTITUTION_GUARD_SEATS
    + fixed_maximum(required(by_institution_code(NJD), ROLE_CODE_CHIEF_JUSTICE).seats)
    + fixed_maximum(required(by_institution_code(NJD), ROLE_CODE_DEPUTY_CHIEF_JUSTICE).seats)
    + fixed_maximum(required(by_institution_code(NJD), ROLE_CODE_JUSTICE).seats);

/// 产品经理公开名称。 / Public product manager title.
pub const ROLE_NAME_GENESIS_PRODUCT_MANAGER: &[u8] = PRODUCT_MANAGER.role_name.as_bytes();
/// 程序员公开名称。 / Public programmer title.
pub const ROLE_NAME_GENESIS_PROGRAMMER: &[u8] = PROGRAMMER.role_name.as_bytes();

/// 受守卫保护的固定岗位规格。 / Fixed role specifications protected by the node guard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CitizenChainFixedRole {
    pub role_code: &'static [u8],
    pub role_name: &'static [u8],
    pub seats: u32,
    assignment_range: SeatRange,
}

impl CitizenChainFixedRole {
    pub const fn contains_count(&self, count: usize) -> bool {
        valid_assignment_count(self.assignment_range, count)
    }
}

const FOUNDATION_ROLES: &[RoleSpec] =
    by_institution_cid(CITIZENCHAIN_FOUNDATION.cid_number.as_bytes());
const PRODUCT_MANAGER: RoleSpec = required(FOUNDATION_ROLES, ROLE_CODE_GENESIS_PRODUCT_MANAGER);
const PROGRAMMER: RoleSpec = required(FOUNDATION_ROLES, ROLE_CODE_GENESIS_PROGRAMMER);

const fn fixed(role: RoleSpec) -> CitizenChainFixedRole {
    CitizenChainFixedRole {
        role_code: role.role_code.as_bytes(),
        role_name: role.role_name.as_bytes(),
        seats: fixed_maximum(role.seats),
        assignment_range: role.seats,
    }
}

/// 三个岗位各一席，任职人员可以更换。 / Each fixed role has one seat. Appointees may change.
pub const CITIZENCHAIN_FIXED_ROLES: &[CitizenChainFixedRole] = &[
    fixed(LEGAL_REPRESENTATIVE),
    fixed(PRODUCT_MANAGER),
    fixed(PROGRAMMER),
];

/// 按基金会身份和岗位码查找固定岗位。 / Find a fixed role by foundation identity and role code.
pub fn fixed_role(role_code: &[u8]) -> Option<CitizenChainFixedRole> {
    CITIZENCHAIN_FIXED_ROLES
        .iter()
        .copied()
        .find(|role| role.role_code == role_code)
}

/// 联邦安全局参与固定治理的两个岗位。
pub const FSC_FIXED_ROLES: &[&[u8]] = &[ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_BUREAU_DIRECTOR];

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
pub fn configured_role_code(
    module_tag: &[u8],
    cid: &[u8],
    nonce: u64,
    reference: &[u8],
) -> Vec<u8> {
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

/// 使用机构自身的岗位索引防止编号复用。 / Reserve identifiers against the institution's own indexes.
pub fn allocate_code<Code: TryFrom<Vec<u8>>, Error>(
    mut nonce: u64,
    generate: impl Fn(u64) -> Vec<u8>,
    used: impl Fn(&Code) -> bool,
    overflow: Error,
    invalid: Error,
    exhausted: Error,
) -> Result<(Code, u64), Error> {
    for _ in 0..16 {
        let raw = generate(nonce);
        let Some(next) = nonce.checked_add(1) else {
            return Err(overflow);
        };
        nonce = next;
        let Ok(code) = Code::try_from(raw) else {
            return Err(invalid);
        };
        if !used(&code) {
            return Ok((code, nonce));
        }
    }
    Err(exhausted)
}

/// 公私机构共用的任职索引写入和有界回填，索引不承载授权事实。
#[macro_export]
macro_rules! assignment_index {
    () => {
        impl<T: crate::pallet::Config> crate::pallet::Pallet<T> {
            /// 同一次任职写入同步人员定位键，结束成员立即删除反向键。
            pub fn put_role_assignments<C, R, A>(cid: C, role: R, rows: A)
            where C: core::borrow::Borrow<crate::pallet::CidNumberOf<T>>,
                  R: core::borrow::Borrow<crate::roles::RoleCodeOf>,
                  A: core::borrow::Borrow<crate::roles::RoleAssignmentsOf<T>> {
                let cid = cid.borrow(); let role = role.borrow(); let rows = rows.borrow();
                let old = crate::pallet::InstitutionRoleAssignments::<T>::get(cid, role);
                for row in &old {
                    if !rows.iter().any(|next| next.person_cid == row.person_cid
                        && next.assignment_status == $crate::InstitutionAssignmentStatus::Active) {
                        crate::pallet::PersonAssignments::<T>::remove(&row.person_cid, (cid, role));
                    }
                }
                for row in rows.iter().filter(|row| row.assignment_status == $crate::InstitutionAssignmentStatus::Active) {
                    crate::pallet::PersonAssignments::<T>::insert(&row.person_cid, (cid, role), ());
                }
                crate::pallet::InstitutionRoleAssignments::<T>::insert(cid, role, rows);
            }

            /// 取出并删除任职时同步清除对应人员定位键。
            pub fn take_role_assignments<C, R>(cid: C, role: R) -> crate::roles::RoleAssignmentsOf<T>
            where C: core::borrow::Borrow<crate::pallet::CidNumberOf<T>>,
                  R: core::borrow::Borrow<crate::roles::RoleCodeOf> {
                let cid = cid.borrow(); let role = role.borrow();
                let rows = crate::pallet::InstitutionRoleAssignments::<T>::take(cid, role);
                for row in &rows { crate::pallet::PersonAssignments::<T>::remove(&row.person_cid, (cid, role)); }
                rows
            }

            /// 删除岗位任职不保留可被登录发现的人员定位键。
            pub fn remove_role_assignments<C, R>(cid: C, role: R)
            where C: core::borrow::Borrow<crate::pallet::CidNumberOf<T>>,
                  R: core::borrow::Borrow<crate::roles::RoleCodeOf> {
                Self::take_role_assignments(cid, role);
            }

            /// 先在内存应用校验，闭包失败不会写任职或反向索引。
            pub fn change_role_assignments<C, R, F, O, E>(cid: C, role: R, change: F) -> Result<O, E>
            where C: core::borrow::Borrow<crate::pallet::CidNumberOf<T>>,
                  R: core::borrow::Borrow<crate::roles::RoleCodeOf>,
                  F: FnOnce(&mut crate::roles::RoleAssignmentsOf<T>) -> Result<O, E> {
                let cid = cid.borrow(); let role = role.borrow();
                let mut rows = crate::pallet::InstitutionRoleAssignments::<T>::get(cid, role);
                let result = change(&mut rows)?;
                Self::put_role_assignments(cid, role, rows);
                Ok(result)
            }

            /// 重复升级保留既有进度，不重建已经完成的人员索引。
            pub fn start_assignment_index() -> frame_support::weights::Weight {
                use frame_support::traits::Get;
                let db = T::DbWeight::get();
                if !crate::pallet::AssignmentIndexReady::<T>::exists() {
                    crate::pallet::AssignmentIndexReady::<T>::put(false);
                    crate::pallet::AssignmentIndexCursor::<T>::kill();
                    db.reads_writes(1, 2)
                } else { db.reads(1) }
            }

            /// 使用剩余权重逐条回填，游标与每条派生索引一起保存。
            pub fn backfill_assignment_index(budget: frame_support::weights::Weight) -> frame_support::weights::Weight {
                use frame_support::traits::{Get, PalletInfoAccess};
                let db = T::DbWeight::get();
                let mut meter = frame_support::weights::WeightMeter::with_limit(budget);
                let probe = db.reads(1).saturating_add(frame_support::weights::Weight::from_parts(20_000_000, 4096));
                if meter.try_consume(probe).is_err() { return meter.consumed(); }
                if crate::pallet::AssignmentIndexReady::<T>::get() { return meter.consumed(); }
                if meter.try_consume(probe).is_err() { return meter.consumed(); }
                let prefix = frame_support::storage::storage_prefix(Self::name().as_bytes(), b"InstitutionRoleAssignments");
                let saved = crate::pallet::AssignmentIndexCursor::<T>::get();
                let mut cursor = if saved.is_empty() { prefix.to_vec() } else { saved.into_inner() };
                loop {
                    if meter.try_consume(probe.saturating_mul(2)).is_err() { break; }
                    let Some(key) = sp_io::storage::next_key(&cursor).filter(|k| k.starts_with(&prefix)) else {
                        if meter.try_consume(db.writes(2)).is_ok() {
                            crate::pallet::AssignmentIndexReady::<T>::put(true);
                            crate::pallet::AssignmentIndexCursor::<T>::kill();
                        }
                        break;
                    };
                    let Some(len) = sp_io::storage::read(&key, &mut [], 0) else { break; };
                    if meter.try_consume(db.reads(1).saturating_add(frame_support::weights::Weight::from_parts(u64::from(len).saturating_mul(100_000), u64::from(len).saturating_add(4096)))).is_err() { break; }
                    let Some(raw) = frame_support::storage::unhashed::get_raw(&key) else { break; };
                    let parsed = (|| -> Result<_, codec::Error> {
                        let mut suffix = key.get(48..).ok_or("任职索引源键不完整")?;
                        let cid = <crate::pallet::CidNumberOf<T> as codec::Decode>::decode(&mut suffix)?;
                        let mut suffix = suffix.get(16..).ok_or("任职索引岗位键不完整")?;
                        let role = <crate::roles::RoleCodeOf as codec::DecodeAll>::decode_all(&mut suffix)?;
                        let rows = <crate::roles::RoleAssignmentsOf<T> as codec::DecodeAll>::decode_all(&mut raw.as_slice())?;
                        Ok((cid, role, rows))
                    })();
                    let Ok((cid, role, rows)) = parsed else { break; };
                    if key != crate::pallet::InstitutionRoleAssignments::<T>::hashed_key_for(&cid, &role) { break; }
                    let writes = rows.iter().filter(|row| row.assignment_status == $crate::InstitutionAssignmentStatus::Active).count() as u64;
                    if meter.try_consume(db.writes(writes.saturating_add(1)).saturating_add(frame_support::weights::Weight::from_parts(100_000_000, 4096).saturating_mul(writes))).is_err() { break; }
                    let Ok(next) = frame_support::BoundedVec::<u8, frame_support::traits::ConstU32<256>>::try_from(key.clone()) else { break; };
                    for row in rows.iter().filter(|row| row.assignment_status == $crate::InstitutionAssignmentStatus::Active) {
                        crate::pallet::PersonAssignments::<T>::insert(&row.person_cid, (&cid, &role), ());
                    }
                    crate::pallet::AssignmentIndexCursor::<T>::put(next);
                    cursor = key;
                }
                meter.consumed()
            }
        }
    };
}
