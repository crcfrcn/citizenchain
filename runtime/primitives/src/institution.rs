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
    fn on_account_closed(_account: &AccountId) {}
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

pub use crate::roles::{
    appointment_in_scope, is_legal_representative_role, is_presidential_role,
    is_registry_commissioner_role, member_composition_by_identity, member_composition_specs,
    registry_role_in_scope, MemberCompositionSpec, MIN_CONFIGURATION_ADMINISTRATORS,
    ROLE_CODE_BUREAU_DIRECTOR, ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_COMMITTEE_MEMBER, ROLE_CODE_DIRECTOR,
    ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT, ROLE_CODE_REPRESENTATIVE,
    ROLE_CODE_SENATOR, ROLE_CODE_SYSTEM_ADMINISTRATOR, ROLE_NAME_CITY_REGISTRY_COMMISSIONER,
    ROLE_NAME_BUREAU_DIRECTOR, ROLE_NAME_COMMITTEE_MEMBER, ROLE_NAME_DIRECTOR, ROLE_NAME_LEGAL_REPRESENTATIVE,
    ROLE_NAME_PRESIDENT, ROLE_NAME_REPRESENTATIVE, ROLE_NAME_SENATOR,
    ROLE_NAME_SYSTEM_ADMINISTRATOR, SYSTEM_ADMINISTRATOR_API,
};

/// 总统府使用创世登记的唯一机构 CID。 / The Presidential Office uses its unique genesis CID.
pub fn presidential_office_cid() -> &'static [u8] {
    crate::cid::country::country_zf::COUNTRY_ZF
        .iter()
        .find(|entry| institution_code_from_cid_number(entry.cid_number) == Some(crate::cid::code::PRS))
        .expect("COUNTRY_ZF must contain PRS").cid_number.as_bytes()
}

/// 国家级单例机构的创世身份。 / Genesis identity of a national singleton.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SingletonInstitution {
    pub code: InstitutionCode,
    pub cid_number: &'static str,
    pub main_account: [u8; 32],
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

/// 国家立法院的两个组成机构。 / The two houses of the national legislature.
pub fn national_legislature_components() -> [SingletonInstitution; 2] {
    [singleton_from_lf(NSN), singleton_from_lf(NRP)]
}

/// 按完整机构 CID 识别联邦政府登记目录。 / Identify federal government institutions by their full registered CID.
pub fn is_federal_government_institution(cid: &[u8]) -> bool {
    crate::cid::country::country_zf::COUNTRY_ZF.iter().any(|entry| entry.cid_number.as_bytes() == cid)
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
    use alloc::vec::Vec;

    use crate::cid::country::country_cb::COUNTRY_CB;
    use crate::cid::country::country_ch::COUNTRY_CH;
    use crate::cid::country::{
        country_sf::COUNTRY_SF,
        country_zf::COUNTRY_ZF,
    };
    use crate::cid::code::{
        institution_code_from_cid_number, InstitutionCode, FRG, NJD, NRC, PRB, PRC,
    };
    use crate::count_const::{
        NJD_JUDICIAL_SEATS, NRC_COMMITTEE_SEATS, PRB_DIRECTOR_SEATS,
        PRC_COMMITTEE_SEATS,
    };


    pub use crate::roles::{
        fixed_role_assignment_bounds_by_identity, fixed_role_seats, fixed_role_seats_by_identity,
        fixed_role_specs, FixedRoleSpec, ASSIGNMENT_STATUS_ACTIVE,
        NJD_CONSTITUTION_GUARD_SEATS, ROLE_CODE_CHIEF_JUSTICE, ROLE_CODE_COMMITTEE_MEMBER,
        ROLE_CODE_CONSTITUTION_GUARD, ROLE_CODE_DEPUTY_CHIEF_JUSTICE, ROLE_CODE_DIRECTOR,
        ROLE_CODE_JUSTICE, ROLE_CONSTITUTION_GUARD,
        ROLE_NAME_CHIEF_JUSTICE, ROLE_NAME_COMMITTEE_MEMBER, ROLE_NAME_DEPUTY_CHIEF_JUSTICE,
        ROLE_NAME_DIRECTOR_BOARD as ROLE_NAME_DIRECTOR, ROLE_NAME_JUSTICE, ROLE_STATUS_ACTIVE,
    };

    /// 受保护机构的创世配置。 / Genesis specification of a protected institution.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FixedInstitution {
        /// 机构码。 / Institution code.
        pub code: InstitutionCode,
        /// 创世主账户。 / Genesis main account.
        pub main_account: [u8; 32],
        /// 创世 CID。 / Genesis CID.
        pub cid_number: &'static str,
        /// 创世预期任职人数。 / Expected number of appointees at genesis.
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
            expected_len: crate::roles::FEDERAL_REGISTRY_COMMISSIONER.seats.min,
        }
    }
}
