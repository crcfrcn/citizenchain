//! 机构协议账户、资金操作权限、法定成员和代表人岗位约束。
//! Institutional accounts, permitted funding actions, and statutory membership and roles.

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

/// 机构账户资金动作枚举。 / Enumeration of institutional account funds.
///
/// 这里只描述“内部动钱”的执行动作,不描述提案、投票、管理员变更等纯治理动作。 / It only describes the execution action of "internal money movement", not the pure governance action such as proposal, voting, administrator change, etc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum InstitutionAssetAction {
    /// 注册局创建机构时，从本机构明确资金账户划转非零初始余额。 / When the registry creates an institution, the non-zero initial balance shall be transferred from the institution's clear fund account.
    InstitutionCreateFunding,
    /// 机构多签转账执行:从 `main_account` 向外部收款地址转账,并扣手续费。 / The agency's multi-sign transfer execution: transfer money from `main_account` to the external collection address, and deduct the handling fee.
    MultisigTransferExecute,
    /// 多签账户关闭执行:把 `main_account` 的余额整体转出。 / Multi-sign account closure execution: transfer the balance of `main_account` as a whole.
    MultisigCloseExecute,
    /// 国家储委会安全基金转账:从 `SAFETY_FUND_ACCOUNT` 向指定收款地址转账。 / National Reserve Commission safety fund transfer: transfer from `SAFETY_FUND_ACCOUNT` to the designated collection address.
    #[codec(index = 4)]
    NrcSafetyFundTransfer,
    // ========== 清算行(L2)体系动作 ========== / ========= Liquidation line (L2) system action =========
    /// L3 用户向清算行清算账户充值。source 为 L3 自持账户。 / L3 users recharge the clearing account of the clearing bank. The source is L3 self-owned account.
    #[codec(index = 5)]
    L3DepositIn,
    /// 清算账户向 L3 自持账户提现。source 为清算账户。 / Withdraw cash from the clearing account to the L3 self-held account. Source is the liquidation account.
    #[codec(index = 6)]
    L3WithdrawOut,
    /// 清算账户在扫码清算时扣款(本金 + 手续费)。source 为清算账户。 / The liquidation account will be deducted (principal + handling fee) when the code is scanned for liquidation. Source is the liquidation account.
    #[codec(index = 7)]
    L2ClearingDebit,
    /// 已按公民付业务授权的本金和费用。
    #[codec(index = 8)]
    CitizenPayDebit,
}

/// 机构账户资金白名单检查器。 / Whitelist checker for institutional account funds.
///
/// 该接口只解决“哪些内部执行动作可以从哪些制度账户扣钱”。 / This interface only solves the problem of "which internal execution actions can be deducted from which system accounts".
/// 外部签名权限、提案投票权限、地址注册权限仍由各自模块负责。 / External signature permissions, proposal voting permissions and address registration permissions are still the responsibility of their respective modules.
pub trait InstitutionAsset<AccountId> {
    fn can_spend(source: &AccountId, action: InstitutionAssetAction) -> bool;
}

impl<AccountId> InstitutionAsset<AccountId> for () {
    fn can_spend(_source: &AccountId, _action: InstitutionAssetAction) -> bool {
        true
    }
}

/// 所有机构共同强制的协议账户。 / Agreement accounts jointly enforced by all institutions.
pub const COMMON_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
];

/// 国储会强制协议账户。 / National Reserve Committee compulsory agreement account.
pub const NRC_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::SafetyFund,
    InstitutionProtocolAccountKind::He,
];

/// 省储行强制协议账户。 / Provincial Reserve Bank compulsory agreement account.
pub const PRB_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::Stake,
];

/// 清算行资格机构强制协议账户。 / Compulsory agreement account of the qualification institution of the clearing bank.
///
/// 在主账户、公民付账户之外多一个「清算账户」,承载扫码支付 L2 清算资金。 / In addition to the main account and Citizen Pay account, there is an "clearing account" to carry the payment of L2 liquidation funds by scanning the code.
/// 适用于 `SFGF` 私法人股份公司,以及父级为 `SFGF` 的 `UNIN` 非法人分支机构; / Applicable to `SFGF` private legal joint stock company and `UNIN` incorporated branches whose parent is `SFGF`;
/// 注册局登记该机构时自动派生并登记清算账户。 / When the registry registers the institution, it automatically derives and registers the clearing account.
pub const CORPORATION_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::Clearing,
];

/// 联邦安全局(FSC)强制协议账户。 / Federal Security Agency (FSC) mandatory agreement account.
///
/// 联邦安全局在主账户、公民付账户之外多一个「联邦公民安全基金」,由该局经投票引擎支出; / The Federal Security Service has an "Federal Citizen Safety Fund" in addition to the main account and Citizen Pay account, which is spent by the Bureau through the voting engine;
/// 该基金为 FSC 专属,其他机构一律没有。 / The fund is exclusive to FSC, and other institutions do not have it.
pub const FSC_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::FederalCitizenSecurityFund,
];

/// 清算账户资格的唯一父级判据:父级机构码是否私法人股份公司(`SFGF`)。 / The only parent judgment of the qualification of the liquidation account: whether the parent institution code is a private legal joint stock company (`SFGF`).
///
/// 机构码编码在 CID 内,纯字节判定、不读 storage。父级是否**已登记**由注册入口 / The institutional code is encoded in CID, pure byte judgment, no reading storage. Whether the parent level has ** been registered ** by the registration entrance
/// 在 entity 层用 `Institutions` 另行校验,本模块只定规则。 / Use `Institutions` to check separately at the entity level, and this module only sets rules.
fn parent_is_joint_stock(parent_cid_number: Option<&[u8]>) -> bool {
    parent_cid_number
        .and_then(|raw| core::str::from_utf8(raw).ok())
        .and_then(institution_code_from_cid_number)
        == Some(SFGF)
}

/// 按制度顺序返回机构必须完整拥有的协议账户类别：第一个是主账户，第二个是公民付账户。 / Return the agreement account categories that the institution must have completely in the order of the system: the first is the main account, and the second is the Citizen Pay account.
/// 公开账户列表应按这两个类别确定首两项。链上按账户名存储，哈希键遍历顺序不表示账户顺序。 / The first two items should be determined according to these two categories in the list of public accounts. It is stored according to the account name on the chain, and the hash key traversal order does not indicate the account order.
///
/// CID 与机构码必须互相匹配；不匹配时返回 `None`，调用方不得自行回落到普通机构规则。 / CID and the institution code must match each other; if it does not match, it will return `None`, and the caller shall not fall back to the ordinary institution rule by itself.
///
/// **清算账户资格(唯二)**:`SFGF` 私法人股份公司本身,以及**父级机构码为 `SFGF` 的 / **Clearing account qualification (only two)**: `SFGF` private legal entity joint stock company itself, and **the parent institution code is `SFGF`
/// `UNIN` 非法人组织**(股份公司的非法人分支机构,如银行分支行)。其余机构一律没有 / `UNIN` unincorporated organization** (unincorporated branches of joint-stock companies, such as bank branches). None of the other institutions have it.
/// 清算账户 —— 含 `SFGT` 个体经营、`SFGP` 无限合伙(两者是独立经营主体、无父级概念)、 / Liquidation account - including `SFGT` self-employment, `SFGP` unlimited partnership (both are independent business entities, no parental concept),
/// 父级不是 `SFGF` 的 `UNIN`,以及全部公权与其他私权机构。 / The parent level is not the `UNIN` of `SFGF`, and all public rights and other private rights institutions.
///
/// `parent_cid_number` 只对 `UNIN` 有意义,其余机构码一律传 `None`。 / `parent_cid_number` is only meaningful to `UNIN`, and all other institutional codes are passed on to `None`.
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
        // 联邦安全局:唯一持有「联邦公民安全基金」的机构。 / Federal Security Agency: The only institution holding the "Federal Citizens' Safety Fund".
        FSC => FSC_PROTOCOL_ACCOUNT_KINDS,
        // 股份公司本身。 / The joint stock company itself.
        SFGF => CORPORATION_PROTOCOL_ACCOUNT_KINDS,
        // 股份公司的非法人分支机构:父级码必须是 SFGF 才配清算账户。 / The unincorporated branch of the joint stock company: the parent code must be SFGF to match the liquidation account.
        UNIN if parent_is_joint_stock(parent_cid_number) => CORPORATION_PROTOCOL_ACCOUNT_KINDS,
        // 其余(含父级非 SFGF 的 UNIN)一律 {主, 费}，没有清算账户。 / The rest (including the parent-level non-SFGF UNIN) are all {main, fee} and have no clearing account.
        _ => COMMON_PROTOCOL_ACCOUNT_KINDS,
    })
}

/// 机构**允许**出现的协议账户集合（链上校验/节点守卫用）。 / The protocol account collection that the institution ** allows** to appear (for on-chain verification/node guard).
///
/// 与 `required_protocol_account_kinds` 的区别:后者是登记时**必须完整拥有**的集合 / Difference from `required_protocol_account_kinds`: The latter is a collection that **must be fully owned** at the time of registration
/// (需要父级才能判定 `UNIN` 是否股份公司分支);本函数是校验既有链上状态时**允许出现** / (The parent level is required to determine whether `UNIN` is a joint stock company branch); this function is **allowed to appear when checking the existing on-chain status**
/// 的集合。因为**链上不保存 `UNIN` 的父级**,守卫无从判定它是不是股份公司分支, / The collection of. Because **the parent level of `UNIN` is not saved on the chain**, the guard has no way to determine whether it is a branch of a joint stock company.
/// 故 `UNIN` 的清算账户必须「可有可无」—— 两种账户集都得接受,否则会把合法的 / Therefore, the liquidation account of `UNIN` must be "dispensable" - both account sets must be accepted, otherwise the legal
/// 银行分支行判成非法。其余机构码与 `required_protocol_account_kinds` 完全一致。 / The branch of the bank was found illegal. The rest of the institution codes are exactly the same as `required_protocol_account_kinds`.
pub fn allowed_protocol_account_kinds(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<&'static [InstitutionProtocolAccountKind]> {
    if institution_code_from_cid_number(core::str::from_utf8(cid_number).ok()?) != Some(code) {
        return None;
    }
    if code == UNIN {
        // CORPORATION 集是 COMMON 集的超集,故可同时容纳「带清算账户的分支行」 / The CORPORATION set is a superset of the COMMON set, so it can accommodate "branch lines with clearing accounts" at the same time.
        // 与「不带清算账户的普通非法人组织」。 / And "ordinary unincorporated organizations without a liquidation account".
        return Some(CORPORATION_PROTOCOL_ACCOUNT_KINDS);
    }
    required_protocol_account_kinds(code, cid_number, None)
}

/// 国家参议会法定成员岗位代码。 / The post code of the legal member of the National Council.
pub const ROLE_CODE_SENATOR: &[u8] = b"SENATOR";
/// 国家众议会法定成员岗位代码。 / The post code of the legal member of the National Assembly.
pub const ROLE_CODE_REPRESENTATIVE: &[u8] = b"REPRESENTATIVE";
/// 国家教委会法定委员岗位代码。 / The post code of the statutory member of the National Education Commission.
pub const ROLE_CODE_COMMITTEE_MEMBER: &[u8] = b"COMMITTEE_MEMBER";
/// 每个机构永久且唯一的法定代表人岗位代码。该岗位设一席，可以依法空缺。 / The position code of the permanent and unique legal representative of each institution. There is a seat for this position, which can be vacant according to law.
pub const ROLE_CODE_LEGAL_REPRESENTATIVE: &[u8] = b"LR";
/// 联邦安全局局长岗位代码（该局创世岗位之一，与自带的 LR 并存）。 / The post code of the Director of the Federal Security Agency (one of the first positions of the Bureau, coexisting with its own LR).
pub const ROLE_CODE_DIRECTOR: &[u8] = b"DIRECTOR";

/// 法定成员岗位公开名称。 / The public name of the legal member position.
pub const ROLE_NAME_SENATOR: &[u8] = "参议员".as_bytes();
pub const ROLE_NAME_REPRESENTATIVE: &[u8] = "众议员".as_bytes();
pub const ROLE_NAME_COMMITTEE_MEMBER: &[u8] = "委员".as_bytes();
/// 默认法定代表人岗位公开名称。 / The open name of the position of the legal representative by default.
pub const ROLE_NAME_LEGAL_REPRESENTATIVE: &[u8] = "法定代表人".as_bytes();
/// 联邦安全局局长岗位公开名称。 / The public name of the position of Director of the Federal Security Agency.
pub const ROLE_NAME_DIRECTOR: &[u8] = "局长".as_bytes();

/// 岗位码是否为不可删除、停用、改码或改名的默认法定代表人岗位。 / Whether the post code is the default legal representative position that cannot be deleted, disabled, changed or renamed.
pub fn is_legal_representative_role(role_code: &[u8]) -> bool {
    role_code == ROLE_CODE_LEGAL_REPRESENTATIVE
}

/// 国家级永久单例机构的精确创世身份。 / The precise creation identity of the national permanent single institution.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SingletonInstitution {
    pub code: InstitutionCode,
    pub cid_number: &'static str,
    pub main_account: [u8; 32],
}

/// 指定机构的法定成员组成区间。 / The legal members of the designated institution constitute the interval.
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

/// 六个国家级永久单例，身份直接引用创世 CID 常量表。 / Six national permanent single cases, the identity directly refers to the Genesis CID constant table.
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

/// 机构码是否属于只能由创世身份占用的六个国家级单例码。 / Does the institution code belong to the six national single codes that can only be occupied by the creation identity?
pub fn is_permanent_singleton_code(code: &InstitutionCode) -> bool {
    matches!(*code, PRS | NLG | NSN | NRP | NSP | NED)
}

/// 按完整身份查询国家级永久单例；仅机构码相同不会命中。 / Query the national permanent single case according to the full identity; only the same institutional code will not be hit.
pub fn singleton_by_identity(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<SingletonInstitution> {
    singleton_institutions().into_iter().find(|institution| {
        institution.code == code && institution.cid_number.as_bytes() == cid_number
    })
}

/// 按 CID 查询国家级永久单例。 / Query the national permanent single case according to CID.
pub fn singleton_by_cid(cid_number: &[u8]) -> Option<SingletonInstitution> {
    singleton_institutions()
        .into_iter()
        .find(|institution| institution.cid_number.as_bytes() == cid_number)
}

/// 三个法定成员机构的人数区间和唯一成员岗位。 / The range of the number of people and the only member positions of the three legal member institutions.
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

/// 按完整身份查询法定成员组成约束。 / Inquire about the statutory members' composition constraints according to their full identity.
pub fn member_composition_by_identity(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<MemberCompositionSpec> {
    member_composition_specs().into_iter().find(|spec| {
        spec.institution.code == code && spec.institution.cid_number.as_bytes() == cid_number
    })
}

/// 国家立法院由国家参议会和国家众议会组成，不额外冻结 NLG 自身岗位。 / The Legislative Yuan is composed of the National Council and the National House of Representatives, and does not freeze NLG's own posts.
pub fn national_legislature_components() -> [SingletonInstitution; 2] {
    [singleton_from_lf(NSN), singleton_from_lf(NRP)]
}

/// 注册局办理机构事务的辖区规则。调用者另校验发起岗位的有效任职和业务权限。 / The rules of the jurisdiction of the Registration Bureau for handling institutional affairs. The caller separately checks the valid position and business authority of the initiating position.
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
        && crate::governance_skeleton::fixed_institution_by_identity(code, target).is_none()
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
            != crate::governance_skeleton::federal_registry_institution()
                .cid_number
                .as_bytes()
        {
            return false;
        }
        if code == code::FRG {
            return code::PROVINCE_CODE_INFOS.iter().any(|p| {
                crate::governance_skeleton::province_commissioner_role_code(p.province_code) == role
            });
        }
        return crate::governance_skeleton::province_commissioner_role_code(province) == role;
    }
    parts.institution == *b"CREG"
        && code != *b"CREG"
        && !matches!(
            code::admin_level(&code),
            Some(AdminLevel::National | AdminLevel::Province)
        )
        && number::cid_scope_codes(actor).is_ok_and(|scope| scope == (province, city))
}


/// An unincorporated branch inherits the registered legal parent's geographic limits.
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
