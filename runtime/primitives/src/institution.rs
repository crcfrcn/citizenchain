//! 机构账户、岗位和治理规则。 / Institution accounts, roles, and governance rules.

use alloc::{vec, vec::Vec};
use codec::{Decode, Encode, MaxEncodedLen};
use scale_info::TypeInfo;

use crate::account_derive::InstitutionProtocolAccountKind;
use crate::cid::country::{
    country_jc::COUNTRY_JC, country_jy::COUNTRY_JY, country_lf::COUNTRY_LF, country_zf::COUNTRY_ZF,
};
use crate::cid::code::{
    institution_code_from_cid_number, InstitutionCode, FSC, NED, NLG, NRC, NRP, NSN, NSP, PRB, PRS,
    SFGF, UNIN,
};

/// 机构资金执行动作。 / Institution fund operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum InstitutionAssetAction {
    /// 拨付机构的初始余额。 / Fund a new institution.
    InstitutionCreateFunding,
    /// 执行多签转账并扣除手续费。 / Execute a multisig transfer and charge its fee.
    MultisigTransferExecute,
    /// 关闭多签账户并转出余额。 / Close a multisig account and transfer its balance.
    MultisigCloseExecute,
    /// 从国家储委会安全基金转账。 / Transfer from the National Reserve Committee safety fund.
    #[codec(index = 4)]
    NrcSafetyFundTransfer,
    /// L3 自持账户向清算账户充值。 / Deposit from an L3 wallet into a clearing account.
    #[codec(index = 5)]
    L3DepositIn,
    /// 从清算账户提现到 L3 自持账户。 / Withdraw from a clearing account to an L3 wallet.
    #[codec(index = 6)]
    L3WithdrawOut,
    /// 从清算账户扣除 L2 本金和手续费。 / Debit L2 principal and fees from a clearing account.
    #[codec(index = 7)]
    L2ClearingDebit,
    /// 扣除已授权的公民付本金和费用。 / Debit authorized Citizen Pay principal and fees.
    #[codec(index = 8)]
    CitizenPayDebit,
}

/// 按资金源和执行动作检查支出权限。 / Check spending permission by source account and operation.
pub trait InstitutionAsset<AccountId> {
    fn can_spend(source: &AccountId, action: InstitutionAssetAction) -> bool;
}

impl<AccountId> InstitutionAsset<AccountId> for () {
    fn can_spend(_source: &AccountId, _action: InstitutionAssetAction) -> bool {
        true
    }
}

/// 机构通用协议账户。 / Common institution accounts.
pub const COMMON_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
];

/// 国家储委会必需账户。 / Required National Reserve Committee accounts.
pub const NRC_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::SafetyFund,
    InstitutionProtocolAccountKind::He,
];

/// 省储行必需账户。 / Required provincial reserve bank accounts.
pub const PRB_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::Stake,
];

/// 股份公司及其非法人分支的协议账户。 / Protocol accounts for joint-stock companies and their unincorporated branches.
pub const CORPORATION_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::Clearing,
];

/// 联邦安全局的协议账户，含专属安全基金。 / Protocol accounts for the Federal Security Agency, including its dedicated safety fund.
pub const FSC_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::FederalCitizenSecurityFund,
];

/// 从父级 CID 判断股份公司类型。登记状态由调用方检查。 / Check the parent CID for the joint-stock code. Callers check registration.
fn parent_is_joint_stock(parent_cid_number: Option<&[u8]>) -> bool {
    parent_cid_number
        .and_then(|raw| core::str::from_utf8(raw).ok())
        .and_then(institution_code_from_cid_number)
        == Some(SFGF)
}

/// 按主账户、公民付账户在前的顺序返回必需账户。 / Return required accounts with Main and Pay first.
/// CID 必须匹配机构码。 / The CID must match the institution code.
/// 仅股份公司及其非法人分支配清算账户。 / Clearing accounts are reserved for joint-stock companies and their unincorporated branches.
pub fn required_protocol_account_kinds(
    code: InstitutionCode,
    cid_number: &[u8],
    parent_cid_number: Option<&[u8]>,
) -> Option<&'static [InstitutionProtocolAccountKind]> {
    if institution_code_from_cid_number(core::str::from_utf8(cid_number).ok()?) != Some(code) {
        return None;
    }
    Some(match code {
        NRC => NRC_PROTOCOL_ACCOUNT_KINDS,
        PRB => PRB_PROTOCOL_ACCOUNT_KINDS,
        FSC => FSC_PROTOCOL_ACCOUNT_KINDS,
        SFGF => CORPORATION_PROTOCOL_ACCOUNT_KINDS,
        UNIN if parent_is_joint_stock(parent_cid_number) => CORPORATION_PROTOCOL_ACCOUNT_KINDS,
        _ => COMMON_PROTOCOL_ACCOUNT_KINDS,
    })
}

/// 校验链上账户时使用的允许集合。 / Allowed account kinds for on-chain validation.
/// 链上未保存非法人组织的父级，故清算账户可选。 / Clearing is optional for unincorporated entities because their parent is unstored.
pub fn allowed_protocol_account_kinds(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<&'static [InstitutionProtocolAccountKind]> {
    if institution_code_from_cid_number(core::str::from_utf8(cid_number).ok()?) != Some(code) {
        return None;
    }
    if code == UNIN {
        return Some(CORPORATION_PROTOCOL_ACCOUNT_KINDS);
    }
    required_protocol_account_kinds(code, cid_number, None)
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
pub const ROLE_NAME_PRESIDENT: &[u8] = "总统".as_bytes();

/// 总统府使用创世登记的唯一机构 CID。 / The Presidential Office uses its unique genesis CID.
pub fn presidential_office_cid() -> &'static [u8] {
    crate::cid::country::country_zf::COUNTRY_ZF
        .iter()
        .find(|entry| institution_code_from_cid_number(entry.cid_number) == Some(crate::cid::code::PRS))
        .expect("COUNTRY_ZF must contain PRS").cid_number.as_bytes()
}

pub fn is_presidential_role(cid: &[u8], role: &[u8]) -> bool {
    role == ROLE_CODE_PRESIDENT && cid == presidential_office_cid()
}
/// 每个已登记机构的系统管理员固定岗位。 / Fixed system administrator role for every registered institution.
pub const ROLE_CODE_SYSTEM_ADMINISTRATOR: &[u8] = b"SYSTEM_ADINISTRATOR";
pub const ROLE_NAME_SYSTEM_ADMINISTRATOR: &[u8] = "系统管理员".as_bytes();
pub const MIN_CONFIGURATION_ADMINISTRATORS: usize = 4;
/// 同一区块读取固定系统管理员岗位的 Runtime 接口。 / Runtime API for the fixed system administrator role at the selected block.
pub const SYSTEM_ADMINISTRATOR_API: &str = "InstitutionApi_system_administrator";
/// 局长或董事岗位码，展示名称按机构区分。 / Director role code. Its display name depends on the institution.
pub const ROLE_CODE_DIRECTOR: &[u8] = b"DIRECTOR";

/// 法定成员岗位名称。 / Statutory member role names.
pub const ROLE_NAME_SENATOR: &[u8] = "参议员".as_bytes();
pub const ROLE_NAME_REPRESENTATIVE: &[u8] = "众议员".as_bytes();
pub const ROLE_NAME_COMMITTEE_MEMBER: &[u8] = "委员".as_bytes();
/// 法定代表人岗位名称。 / Legal representative role name.
pub const ROLE_NAME_LEGAL_REPRESENTATIVE: &[u8] = "法定代表人".as_bytes();
/// 联邦安全局局长名称。 / Federal Security Agency director title.
pub const ROLE_NAME_DIRECTOR: &[u8] = "局长".as_bytes();

/// 识别受保护的法定代表人岗位。 / Identify the protected legal representative role.
pub fn is_legal_representative_role(role_code: &[u8]) -> bool {
    role_code == ROLE_CODE_LEGAL_REPRESENTATIVE
}

/// 国家级单例机构的创世身份。 / Genesis identity of a national singleton.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SingletonInstitution {
    pub code: InstitutionCode,
    pub cid_number: &'static str,
    pub main_account: [u8; 32],
}

/// 机构法定成员岗位及人数范围。 / Statutory member role and headcount range.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemberCompositionSpec {
    pub institution: SingletonInstitution,
    pub role_code: &'static [u8],
    pub role_name: &'static [u8],
    pub min_members: u32,
    pub max_members: u32,
}

fn singleton_from_lf(code: InstitutionCode) -> SingletonInstitution {
    let item = COUNTRY_LF
        .iter()
        .find(|item| institution_code_from_cid_number(item.cid_number) == Some(code))
        .expect("COUNTRY_LF must contain national legislature singleton");
    SingletonInstitution {
        code,
        cid_number: item.cid_number,
        main_account: item.main_account,
    }
}

/// 六个国家级永久单例。 / The six permanent national singletons.
pub fn singleton_institutions() -> Vec<SingletonInstitution> {
    let prs = &COUNTRY_ZF[0];
    let nsp = &COUNTRY_JC[0];
    let ned = &COUNTRY_JY[0];
    vec![
        SingletonInstitution {
            code: PRS,
            cid_number: prs.cid_number,
            main_account: prs.main_account,
        },
        singleton_from_lf(NLG),
        singleton_from_lf(NSN),
        singleton_from_lf(NRP),
        SingletonInstitution {
            code: NSP,
            cid_number: nsp.cid_number,
            main_account: nsp.main_account,
        },
        SingletonInstitution {
            code: NED,
            cid_number: ned.cid_number,
            main_account: ned.main_account,
        },
    ]
}

/// 识别国家级单例机构码。 / Identify national singleton codes.
pub fn is_permanent_singleton_code(code: &InstitutionCode) -> bool {
    matches!(*code, PRS | NLG | NSN | NRP | NSP | NED)
}

/// 按机构码和 CID 查询国家级单例。 / Find a national singleton by code and CID.
pub fn singleton_by_identity(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<SingletonInstitution> {
    singleton_institutions().into_iter().find(|institution| {
        institution.code == code && institution.cid_number.as_bytes() == cid_number
    })
}

/// 按 CID 查询国家级单例。 / Find a national singleton by CID.
pub fn singleton_by_cid(cid_number: &[u8]) -> Option<SingletonInstitution> {
    singleton_institutions()
        .into_iter()
        .find(|institution| institution.cid_number.as_bytes() == cid_number)
}

/// 三个机构的法定成员配置。 / Statutory membership rules for three institutions.
pub fn member_composition_specs() -> Vec<MemberCompositionSpec> {
    vec![
        MemberCompositionSpec {
            institution: singleton_from_lf(NSN),
            role_code: ROLE_CODE_SENATOR,
            role_name: ROLE_NAME_SENATOR,
            min_members: 105,
            max_members: 155,
        },
        MemberCompositionSpec {
            institution: singleton_from_lf(NRP),
            role_code: ROLE_CODE_REPRESENTATIVE,
            role_name: ROLE_NAME_REPRESENTATIVE,
            min_members: 305,
            max_members: 355,
        },
        MemberCompositionSpec {
            institution: singleton_institutions()
                .into_iter()
                .find(|item| item.code == NED)
                .expect("singleton list must contain NED"),
            role_code: ROLE_CODE_COMMITTEE_MEMBER,
            role_name: ROLE_NAME_COMMITTEE_MEMBER,
            min_members: 105,
            max_members: 155,
        },
    ]
}

/// 按机构码和 CID 查询成员规则。 / Find membership rules by code and CID.
pub fn member_composition_by_identity(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<MemberCompositionSpec> {
    member_composition_specs().into_iter().find(|spec| {
        spec.institution.code == code && spec.institution.cid_number.as_bytes() == cid_number
    })
}

/// 国家立法院的两个组成机构。 / The two houses of the national legislature.
pub fn national_legislature_components() -> [SingletonInstitution; 2] {
    [singleton_from_lf(NSN), singleton_from_lf(NRP)]
}

/// 市注册局的正式专员岗位。任职与业务辖区另行校验。
pub const ROLE_CODE_CITY_REGISTRY_COMMISSIONER: &[u8] = b"CITY_REGISTRY_COMMISSIONER";
pub const ROLE_NAME_CITY_REGISTRY_COMMISSIONER: &[u8] = "市注册局专员".as_bytes();

/// 识别可直接办理登记业务的正式专员岗位。
pub fn is_registry_commissioner_role(registry: &[u8], role: &[u8]) -> bool {
    use crate::cid::{code, number};
    let Ok(parts) = number::parse_cid_number_parts_bytes(registry) else {
        return false;
    };
    if parts.institution == code::FRG {
        return registry == governance_skeleton::federal_registry_institution().cid_number.as_bytes()
            && code::PROVINCE_CODE_INFOS.iter().any(|province| {
                governance_skeleton::province_commissioner_role_code(province.province_code) == role
            });
    }
    parts.institution == *b"CREG"
        && role == ROLE_CODE_CITY_REGISTRY_COMMISSIONER
        && number::cid_scope_codes(registry).is_ok_and(|(_, city)| city != *b"000")
}

/// 检查注册局岗位的辖区。调用方另验任职和权限。 / Check the registry role’s jurisdiction. Callers check appointment and authority.
/// 按完整机构 CID 识别联邦政府登记目录。 / Identify federal government institutions by their full registered CID.
pub fn is_federal_government_institution(cid: &[u8]) -> bool {
    crate::cid::country::country_zf::COUNTRY_ZF.iter().any(|entry| entry.cid_number.as_bytes() == cid)
}

pub fn appointment_in_scope(actor: &[u8], role: &[u8], target: &[u8], code: InstitutionCode) -> bool {
    use crate::cid::{code::{self, AdminLevel}, number};
    if !is_registry_commissioner_role(actor, role)
        || number::parse_cid_number_parts_bytes(target).ok().map(|parts| parts.institution) != Some(code)
        || matches!(code::admin_level(&code), Some(AdminLevel::National))
    {
        return false;
    }
    let Ok((province, city)) = number::cid_scope_codes(target) else { return false };
    if actor == governance_skeleton::federal_registry_institution().cid_number.as_bytes() {
        return governance_skeleton::province_commissioner_role_code(province) == role;
    }
    !matches!(code::admin_level(&code), Some(AdminLevel::Province))
        && number::cid_scope_codes(actor).is_ok_and(|scope| scope == (province, city))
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
        && governance_skeleton::fixed_institution_by_identity(code, target).is_none()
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
        if actor
            != governance_skeleton::federal_registry_institution()
                .cid_number
                .as_bytes()
        {
            return false;
        }
        if code == code::FRG {
            return code::PROVINCE_CODE_INFOS.iter().any(|p| {
                governance_skeleton::province_commissioner_role_code(p.province_code) == role
            });
        }
        return governance_skeleton::province_commissioner_role_code(province) == role;
    }
    parts.institution == *b"CREG"
        && code != *b"CREG"
        && !matches!(
            code::admin_level(&code),
            Some(AdminLevel::National | AdminLevel::Province)
        )
        && number::cid_scope_codes(actor).is_ok_and(|scope| scope == (province, city))
}


/// 按已登记父机构的类型和辖区检查分支。 / Check a branch against its registered parent’s type and jurisdiction.
pub fn institution_parent_covers(parent: &[u8], branch: &[u8]) -> bool {
    use crate::cid::{code, number};
    let Ok(parts) = number::parse_cid_number_parts_bytes(parent) else { return false; };
    let Ok(parent_scope) = number::cid_scope_codes(parent) else { return false; };
    let Ok(branch_scope) = number::cid_scope_codes(branch) else { return false; };
    if code::is_education_institution_code(&parts.institution) {
        return parent_scope == branch_scope;
    }
    if code::is_private_legal_code(&parts.institution) {
        return true;
    }
    if !code::is_public_legal_code(&parts.institution) {
        return false;
    }
    match code::admin_level(&parts.institution) {
        Some(code::AdminLevel::National) => true,
        Some(code::AdminLevel::Province) => parent_scope.0 == branch_scope.0,
        _ => parent_scope == branch_scope,
    }
}

/// 创世治理机构的固定岗位和席位。 / Fixed roles and seats of genesis institutions.
pub mod governance_skeleton {
    use alloc::{vec, vec::Vec};

    use crate::cid::country::country_cb::COUNTRY_CB;
    use crate::cid::country::country_ch::COUNTRY_CH;
    use crate::cid::country::{country_sf::COUNTRY_SF, country_zf::COUNTRY_ZF};
    use crate::cid::code::{
        institution_code_from_cid_number, InstitutionCode, ProvinceCode, FRG, NJD, NRC, PRB, PRC,
        PROVINCE_CODE_INFOS,
    };
    use crate::count_const::{
        FRG_COMMISSIONER_SEATS, NJD_JUDICIAL_SEATS, NRC_COMMITTEE_SEATS, PRB_DIRECTOR_SEATS,
        PRC_COMMITTEE_SEATS,
    };
    use super::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_NAME_LEGAL_REPRESENTATIVE};

    pub use super::{ROLE_CODE_COMMITTEE_MEMBER, ROLE_CODE_DIRECTOR, ROLE_NAME_COMMITTEE_MEMBER};

    /// 护宪大法官岗位名。 / Constitutional justice role name.
    pub const ROLE_CONSTITUTION_GUARD: &[u8] = "护宪大法官".as_bytes();

    /// 固定岗位授权码。 / Authorization codes for fixed roles.
    pub const ROLE_CODE_CONSTITUTION_GUARD: &[u8] = b"CONSTITUTION_GUARD";
    pub const ROLE_CODE_CHIEF_JUSTICE: &[u8] = b"CHIEF_JUSTICE";
    pub const ROLE_CODE_DEPUTY_CHIEF_JUSTICE: &[u8] = b"DEPUTY_CHIEF_JUSTICE";
    pub const ROLE_CODE_JUSTICE: &[u8] = b"JUSTICE";
    pub const ROLE_CODE_PROVINCE_COMMISSIONER_PREFIX: &[u8] = b"PROVINCE_COMMISSIONER_";

    /// 固定岗位公开名称。 / Public names of fixed roles.
    pub const ROLE_NAME_DIRECTOR: &[u8] = "董事".as_bytes();
    pub const ROLE_NAME_CHIEF_JUSTICE: &[u8] = "首席大法官".as_bytes();
    pub const ROLE_NAME_DEPUTY_CHIEF_JUSTICE: &[u8] = "次席大法官".as_bytes();
    pub const ROLE_NAME_JUSTICE: &[u8] = "大法官".as_bytes();

    /// 用省码派生省专员岗位码。 / Derive a commissioner role code from a province code.
    pub fn province_commissioner_role_code(province_code: ProvinceCode) -> Vec<u8> {
        let mut out = Vec::with_capacity(ROLE_CODE_PROVINCE_COMMISSIONER_PREFIX.len() + 2);
        out.extend_from_slice(ROLE_CODE_PROVINCE_COMMISSIONER_PREFIX);
        out.extend_from_slice(&province_code);
        out
    }

    /// 用省名派生省专员岗位名。 / Derive a commissioner title from a province name.
    pub fn province_commissioner_role_name(province_name: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(province_name.len() + "专员".len());
        out.extend_from_slice(province_name.as_bytes());
        out.extend_from_slice("专员".as_bytes());
        out
    }

    /// NJD 护宪大法官固定席位数。 / Fixed constitutional justice seats in NJD.
    pub const NJD_CONSTITUTION_GUARD_SEATS: u32 = 7;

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

    /// 受保护机构的创世配置。 / Genesis specification of a protected institution.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FixedInstitution {
        /// 机构码。 / Institution code.
        pub code: InstitutionCode,
        /// 创世主账户。 / Genesis main account.
        pub main_account: [u8; 32],
        /// 创世 CID。 / Genesis CID.
        pub cid_number: &'static str,
        /// 固定席位总数。 / Total fixed seats.
        pub expected_len: u32,
    }

    /// 列出受保护的创世治理机构。 / List protected genesis institutions.
    pub fn fixed_institutions() -> Vec<FixedInstitution> {
        let mut out = Vec::new();
        for node in COUNTRY_CB.iter() {
            let Some(code) = institution_code_from_cid_number(node.cid_number) else {
                continue;
            };
            if code == NRC {
                out.push(FixedInstitution {
                    code: NRC,
                    main_account: node.main_account,
                    cid_number: node.cid_number,
                    expected_len: NRC_COMMITTEE_SEATS,
                });
            } else if code == PRC {
                out.push(FixedInstitution {
                    code: PRC,
                    main_account: node.main_account,
                    cid_number: node.cid_number,
                    expected_len: PRC_COMMITTEE_SEATS,
                });
            }
        }
        for node in COUNTRY_CH.iter() {
            if institution_code_from_cid_number(node.cid_number) == Some(PRB) {
                out.push(FixedInstitution {
                    code: PRB,
                    main_account: node.main_account,
                    cid_number: node.cid_number,
                    expected_len: PRB_DIRECTOR_SEATS,
                });
            }
        }
        for node in COUNTRY_SF.iter() {
            if institution_code_from_cid_number(node.cid_number) == Some(NJD) {
                out.push(FixedInstitution {
                    code: NJD,
                    main_account: node.main_account,
                    cid_number: node.cid_number,
                    expected_len: NJD_JUDICIAL_SEATS,
                });
            }
        }
        // 每省设一个专员岗位，五席。 / Each province has one commissioner role with five seats.
        out.push(federal_registry_institution());
        out
    }

    /// 按机构码和 CID 查询受保护机构。 / Find a protected institution by code and CID.
    pub fn fixed_institution_by_identity(
        code: InstitutionCode,
        cid_number: &[u8],
    ) -> Option<FixedInstitution> {
        fixed_institutions().into_iter().find(|institution| {
            institution.code == code && institution.cid_number.as_bytes() == cid_number
        })
    }

    /// 按 CID 查询受保护机构。 / Find a protected institution by CID.
    pub fn fixed_institution_by_cid(cid_number: &[u8]) -> Option<FixedInstitution> {
        fixed_institutions()
            .into_iter()
            .find(|institution| institution.cid_number.as_bytes() == cid_number)
    }

    /// 列出固定岗位。FRG 专员按省码派生。 / List fixed roles. FRG commissioner roles are derived from province codes.
    pub fn fixed_role_specs(code: InstitutionCode) -> Vec<FixedRoleSpec> {
        let mut roles = match code {
            NRC | PRC => vec![FixedRoleSpec {
                role_code: ROLE_CODE_COMMITTEE_MEMBER,
                role_name: ROLE_NAME_COMMITTEE_MEMBER,
                seats: if code == NRC {
                    NRC_COMMITTEE_SEATS
                } else {
                    PRC_COMMITTEE_SEATS
                },
            }],
            PRB => vec![FixedRoleSpec {
                role_code: ROLE_CODE_DIRECTOR,
                role_name: ROLE_NAME_DIRECTOR,
                seats: PRB_DIRECTOR_SEATS,
            }],
            NJD => vec![
                FixedRoleSpec {
                    role_code: ROLE_CODE_CONSTITUTION_GUARD,
                    role_name: ROLE_CONSTITUTION_GUARD,
                    seats: NJD_CONSTITUTION_GUARD_SEATS,
                },
                FixedRoleSpec {
                    role_code: ROLE_CODE_CHIEF_JUSTICE,
                    role_name: ROLE_NAME_CHIEF_JUSTICE,
                    seats: 1,
                },
                FixedRoleSpec {
                    role_code: ROLE_CODE_DEPUTY_CHIEF_JUSTICE,
                    role_name: ROLE_NAME_DEPUTY_CHIEF_JUSTICE,
                    seats: 2,
                },
                FixedRoleSpec {
                    role_code: ROLE_CODE_JUSTICE,
                    role_name: ROLE_NAME_JUSTICE,
                    seats: 5,
                },
            ],
            _ => Vec::new(),
        };
        if matches!(code, NRC | PRC | PRB | NJD) {
            roles.push(FixedRoleSpec {
                role_code: ROLE_CODE_LEGAL_REPRESENTATIVE,
                role_name: ROLE_NAME_LEGAL_REPRESENTATIVE,
                seats: 1,
            });
        }
        roles
    }

    /// 按机构码和岗位码查询席位数。 / Look up seats by institution and role code.
    pub fn fixed_role_seats(code: InstitutionCode, role_code: &[u8]) -> Option<u32> {
        if role_code == ROLE_CODE_LEGAL_REPRESENTATIVE {
            return Some(1);
        }
        if code == FRG {
            return PROVINCE_CODE_INFOS.iter().find_map(|province| {
                (province_commissioner_role_code(province.province_code) == role_code)
                    .then_some(FRG_COMMISSIONER_SEATS)
            });
        }
        fixed_role_specs(code)
            .into_iter()
            .find(|role| role.role_code == role_code)
            .map(|role| role.seats)
    }

    /// 按创世身份查询固定岗位席位数。 / Look up fixed role seats by genesis identity.
    pub fn fixed_role_seats_by_identity(
        code: InstitutionCode,
        cid_number: &[u8],
        role_code: &[u8],
    ) -> Option<u32> {
        fixed_institution_by_identity(code, cid_number)?;
        fixed_role_seats(code, role_code)
    }

    /// 固定岗位须满席，法定代表人可空缺。 / Fixed roles require full staffing. The legal representative seat may be vacant.
    pub fn fixed_role_assignment_bounds_by_identity(
        code: InstitutionCode,
        cid_number: &[u8],
        role_code: &[u8],
    ) -> Option<(u32, u32)> {
        let seats = fixed_role_seats_by_identity(code, cid_number, role_code)?;
        if role_code == ROLE_CODE_LEGAL_REPRESENTATIVE {
            Some((0, 1))
        } else {
            Some((seats, seats))
        }
    }

    /// 联邦注册局的固定机构配置。 / Fixed specification of the federal registry.
    pub fn federal_registry_institution() -> FixedInstitution {
        let node = COUNTRY_ZF
            .iter()
            .find(|node| institution_code_from_cid_number(node.cid_number) == Some(FRG))
            .expect("COUNTRY_ZF must contain FRG");
        FixedInstitution {
            code: FRG,
            main_account: node.main_account,
            cid_number: node.cid_number,
            expected_len: PROVINCE_CODE_INFOS.len() as u32 * FRG_COMMISSIONER_SEATS,
        }
    }

    /// 列出各省专员席位数。 / List commissioner seats by province.
    pub fn frg_province_groups() -> Vec<(ProvinceCode, u32)> {
        PROVINCE_CODE_INFOS
            .iter()
            .map(|p| (p.province_code, FRG_COMMISSIONER_SEATS))
            .collect()
    }
}
