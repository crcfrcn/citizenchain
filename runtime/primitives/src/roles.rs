//! 固定岗位规格。目录由 `roles.json` 在编译期生成。

use alloc::vec::Vec;
use sp_runtime::traits::{BlakeTwo256, Hash};

use crate::{
    cid::{
        code::{
            InstitutionCode, FRG, NED, NJD, NRC, NRP, NSN, PRB, PRC,
        },
        country::{citizenchain::CITIZENCHAIN_FOUNDATION, country_zf::FEDERAL_REGISTRY_CID},
    },
    institution::{
        governance_skeleton::fixed_institution_by_identity, is_permanent_singleton_code,
        presidential_office_cid, singleton_institutions, SingletonInstitution,
    },
};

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

impl SeatRange {
    /// 校验已达到适用阶段的任职人数。
    pub const fn contains(self, count: usize) -> bool {
        if count == 0 && self.allow_vacancy {
            return true;
        }
        count >= self.min as usize
            && match self.max {
                Some(max) => count <= max as usize,
                None => true,
            }
    }

    pub const fn capacity(self, runtime_capacity: u32) -> u32 {
        match self.max {
            Some(max) => max,
            None => runtime_capacity,
        }
    }

    pub(crate) const fn fixed_maximum(self) -> u32 {
        match self.max {
            Some(max) => max,
            None => panic!("role requires a fixed maximum"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleSpec {
    pub role_code: &'static str,
    pub seats: SeatRange,
    pub seat_allocation: Option<SeatAllocation>,
    pub selection_method: Option<SelectionMethod>,
    pub role_name: &'static str,
    pub role_name_zh: &'static str,
    pub role_name_en: &'static str,
}

impl RoleSpec {
    pub const fn capacity(self, runtime_capacity: u32) -> u32 {
        self.seats.capacity(runtime_capacity)
    }
}

include!(concat!(env!("OUT_DIR"), "/fixed_roles.rs"));

pub const LEGAL_REPRESENTATIVE: RoleSpec = required(COMMON, b"LR");
pub const SYSTEM_ADMINISTRATOR: RoleSpec = required(COMMON, b"SYSTEM_ADINISTRATOR");
pub const ACCOUNT_ADMINISTRATOR: RoleSpec = required(COMMON, ROLE_CODE_ACCOUNT_ADMINISTRATOR);
pub const ROLE_CODE_ACCOUNT_ADMINISTRATOR: &[u8] = b"ACCOUNT_ADMINISTRATOR";
pub const CITY_REGISTRY_COMMISSIONER: RoleSpec =
    required(by_institution_code(*b"CREG"), b"CITY_REGISTRY_COMMISSIONER");
pub const PRESIDENT: RoleSpec = required(by_institution_code(crate::cid::code::PRS), b"PRESIDENT");
pub const FSC_DIRECTOR: RoleSpec =
    required(by_institution_code(crate::cid::code::FSC), ROLE_CODE_BUREAU_DIRECTOR);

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
        .and_then(crate::cid::code::institution_code_from_cid_number);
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

/// 国家参议员岗位码。 / National senator role code.
pub const ROLE_CODE_SENATOR: &[u8] = b"SENATOR";
/// 国家众议员岗位码。 / National representative role code.
pub const ROLE_CODE_REPRESENTATIVE: &[u8] = b"REPRESENTATIVE";
/// 委员岗位码。 / Committee member role code.
pub const ROLE_CODE_COMMITTEE_MEMBER: &[u8] = b"COMMITTEE_MEMBER";
/// 法定代表人岗位码，设一席且可空缺。 / Legal representative role code, with one seat that may be vacant.
pub const ROLE_CODE_LEGAL_REPRESENTATIVE: &[u8] = b"LR";
/// 总统府总统岗位。 / President of the Presidential Office.
pub const ROLE_CODE_PRESIDENT: &[u8] = b"PRESIDENT";
pub const ROLE_NAME_PRESIDENT: &[u8] = PRESIDENT.role_name.as_bytes();

pub fn is_presidential_role(cid: &[u8], role: &[u8]) -> bool {
    role == ROLE_CODE_PRESIDENT && cid == presidential_office_cid()
}
/// 每个已登记机构的系统管理员固定岗位。 / Fixed system administrator role for every registered institution.
pub const ROLE_CODE_SYSTEM_ADMINISTRATOR: &[u8] = b"SYSTEM_ADINISTRATOR";
pub const ROLE_NAME_SYSTEM_ADMINISTRATOR: &[u8] = SYSTEM_ADMINISTRATOR.role_name.as_bytes();
pub const MIN_CONFIGURATION_ADMINISTRATORS: usize = 4;
/// 同一区块读取固定系统管理员岗位的 Runtime 接口。 / Runtime API for the fixed system administrator role at the selected block.
pub const SYSTEM_ADMINISTRATOR_API: &str = "InstitutionApi_system_administrator";
/// 局长或董事岗位码，展示名称按机构区分。 / Director role code. Its display name depends on the institution.
pub const ROLE_CODE_DIRECTOR: &[u8] = b"DIRECTOR";
pub const ROLE_CODE_BUREAU_DIRECTOR: &[u8] = b"BUREAU_DIRECTOR";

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
            || seats == LEGAL_REPRESENTATIVE.seats.fixed_maximum())
}

/// 联邦注册局专员岗位由固定岗位表定义。
pub const ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER: &[u8] = b"FEDERAL_REGISTRY_COMMISSIONER";
pub const FEDERAL_REGISTRY_COMMISSIONER: RoleSpec = required(
    by_institution_cid(FEDERAL_REGISTRY_CID.as_bytes()), ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
);

/// 市注册局的正式专员岗位。任职与业务辖区另行校验。
pub const ROLE_CODE_CITY_REGISTRY_COMMISSIONER: &[u8] = b"CITY_REGISTRY_COMMISSIONER";
pub const ROLE_NAME_CITY_REGISTRY_COMMISSIONER: &[u8] =
    CITY_REGISTRY_COMMISSIONER.role_name.as_bytes();

/// 已登记对象仅由归属局办理。SELF 仅向联邦注册局开放首次登记。
pub fn registry_can_handle_person(registrar: &[u8], owner: &[u8], first_registration: bool) -> bool {
    owner == registrar
        || (first_registration && owner == b"SELF" && registrar == FEDERAL_REGISTRY_CID.as_bytes())
}

/// 识别可直接办理登记业务的正式专员岗位。
pub fn is_registry_commissioner_role(registry: &[u8], role: &[u8]) -> bool {
    use crate::cid::{code, number};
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

pub fn appointment_in_scope(
    actor: &[u8],
    role: &[u8],
    target: &[u8],
    code: InstitutionCode,
) -> bool {
    use crate::cid::{code::{self, AdminLevel}, number};
    if !is_registry_commissioner_role(actor, role)
        || number::parse_cid_number_parts_bytes(target).ok().map(|parts| parts.institution) != Some(code)
        || code == *b"CREG"
        || target == actor
    {
        return false;
    }
    if actor == FEDERAL_REGISTRY_CID.as_bytes() {
        return true;
    }
    !matches!(code::admin_level(&code), Some(AdminLevel::National | AdminLevel::Province))
        && number::cid_scope_codes(target).is_ok_and(|scope|
            number::cid_scope_codes(actor) == Ok(scope))

}

/// 检查登记业务辖区。 / Check jurisdiction for registration.
pub fn registry_role_in_scope(
    actor: &[u8],
    role: &[u8],
    target: &[u8],
    code: InstitutionCode,
) -> bool {
    use crate::cid::{
        code::{self, AdminLevel},
        number,
    };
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
        return is_registry_commissioner_role(actor, role);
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

/// 固定岗位授权码。 / Authorization codes for fixed roles.
pub const ROLE_CODE_CONSTITUTION_GUARD: &[u8] = b"CONSTITUTION_GUARD";
pub const ROLE_CODE_CHIEF_JUSTICE: &[u8] = b"CHIEF_JUSTICE";
pub const ROLE_CODE_DEPUTY_CHIEF_JUSTICE: &[u8] = b"DEPUTY_CHIEF_JUSTICE";
pub const ROLE_CODE_JUSTICE: &[u8] = b"JUSTICE";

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
    required(by_institution_code(NJD), ROLE_CODE_CONSTITUTION_GUARD)
        .seats
        .fixed_maximum();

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
            seats: role.seats.fixed_maximum(),
        })
        .collect()
}

/// 创世治理和历史授权使用的岗位集合。 / Roles used by genesis governance and existing authorization.
pub fn is_genesis_governance_role(code: InstitutionCode, role: &[u8]) -> bool {
    match code {
        NRC | PRC => role == ROLE_CODE_COMMITTEE_MEMBER,
        PRB => role == ROLE_CODE_DIRECTOR,
        NJD => matches!(role, ROLE_CODE_CONSTITUTION_GUARD | ROLE_CODE_CHIEF_JUSTICE
            | ROLE_CODE_DEPUTY_CHIEF_JUSTICE | ROLE_CODE_JUSTICE),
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
        .find(|role| role.role_code.as_bytes() == role_code
            && is_genesis_governance_role(code, role_code))?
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
        .find(|spec| spec.role_code.as_bytes() == role
            && is_genesis_governance_role(code, role))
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
        self.seats.contains(count)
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
            max_members: role.seats.fixed_maximum(),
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

pub const NRC_COMMITTEE_SEATS: u32 = required(by_institution_code(NRC), b"COMMITTEE_MEMBER")
    .seats
    .fixed_maximum();
pub const PRC_COMMITTEE_SEATS: u32 = required(by_institution_code(PRC), b"COMMITTEE_MEMBER")
    .seats
    .fixed_maximum();
pub const PRB_DIRECTOR_SEATS: u32 = required(by_institution_code(PRB), b"DIRECTOR")
    .seats
    .fixed_maximum();
pub const NJD_JUDICIAL_SEATS: u32 = NJD_CONSTITUTION_GUARD_SEATS
    + required(by_institution_code(NJD), ROLE_CODE_CHIEF_JUSTICE).seats.fixed_maximum()
    + required(by_institution_code(NJD), ROLE_CODE_DEPUTY_CHIEF_JUSTICE).seats.fixed_maximum()
    + required(by_institution_code(NJD), ROLE_CODE_JUSTICE).seats.fixed_maximum();

/// 产品经理岗位码。 / Product manager role code.
pub const ROLE_CODE_GENESIS_PRODUCT_MANAGER: &[u8] = b"GENESIS_PRODUCT_MANAGER";
/// 程序员岗位码。 / Programmer role code.
pub const ROLE_CODE_GENESIS_PROGRAMMER: &[u8] = b"GENESIS_PROGRAMMER";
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
        self.assignment_range.contains(count)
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
        seats: role.seats.fixed_maximum(),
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
