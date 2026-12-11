//! 账户地址派生唯一真源。 / The account address is derived from the only true source.
//! preimage = `GMB || op_tag || cc58_le || payload`,结果为 32 字节 AccountId。 / Preimage = `GMB || op_tag || cc58_le || payload`, the result is 32 bytes AccountId.

use crate::cid::number::parse_cid_number_parts;
use crate::core_const::GMB; // 域共享(签名也用) / Domain sharing (signature is also used)
use sp_crypto_hashing::blake2_256;
use sp_std::vec::Vec;

// op_tag 字节空间分区(全仓唯一权威)。派生与签名共用 `GMB || op_tag || …` 做域分离, / Authoritative repository-wide partition of the op_tag byte space. Derivation and signing share `GMB || op_tag || …` for domain separation,
// 两侧取值绝不得相撞: / The values on both sides must not collide:
//   0x00-0x0F  地址派生块 A(本文件) / 0x00-0x0F Address Derivation Block A (this file)
//   0x10-0x1D  签名域(`crate::sign`,本文件禁止使用) / 0x10-0x1D signature domain (`crate::sign`, this document prohibits use)
//   0x1E-0xFF  未分配保留;块 A 用尽后从 0x20 起开派生块 B / 0x1E-0xFF not allocated to reserve; after block A is exhausted, open the derivative block B from 0x20
//
// 新增协议账户只取"当前最大 + 1"的空号。新增 tag 只占用从未用过的号,不改变任何既有 / Only the empty number of "current maximum + 1" is taken for the new agreement account. The new tag only occupies the account that has never been used, and does not change any existing
// 地址,因此**今后不需要也不允许再次重编号**;`OP_NAME` 永久钉死 0x00 绝不移动。 / Address, so ** does not need and is not allowed to be renumbered again in the future**; `OP_NAME` permanently pin 0x00 and never move.
pub const OP_NAME: u8 = 0x00; // CID 机构自定义命名账户(永久冻结) · input: cid_number || account_name / CID institution custom name account (permanent freeze) · input: cid_number || account_name
pub const OP_MAIN: u8 = 0x01; // 所有机构主账户 · input: cid_number / Main account for every institution · input: cid_number
pub const OP_PAY: u8 = 0x02; // 所有机构公民付账户 · input: cid_number / All institutions Citizen Pay account · input: cid_number
pub const OP_STAKE: u8 = 0x03; // 永久质押 · input: cid_number / Permanent staking · input: cid_number
pub const OP_SAFETY: u8 = 0x04; // 安全基金 · input: cid_number / Safety fund · input: cid_number
pub const OP_HE: u8 = 0x05; // 两和基金 · input: cid_number / Reconciliation Fund · input: cid_number
pub const OP_PERSONAL: u8 = 0x06; // 个人多签账户 · input: creator_32 || account_name / Individual multi-sign account · input: creator_32 || account_name
pub const OP_CLEARING: u8 = 0x07; // 清算账户(私法人股份公司专属) · input: cid_number / Liquidation account (exclusive to private legal person joint stock company) · input: cid_number
pub const OP_FCSF: u8 = 0x08; // 联邦公民安全基金(联邦安全局 FSC 专属) · input: cid_number / Federal Citizens Safety Fund (Federal Security Agency FSC Exclusive) · input: cid_number
pub const OP_CITIZENPAY: u8 = 0x09; // 个人公民付账户，payload 为规范的公民或居民 CID。 · For individual citizen accounts, the payload must be a valid citizen or resident CID.

/// 机构账户受限保留名唯一字面源。 / The institutional account is restricted to keep the unique literal source of the name.
pub const RESERVED_NAME_MAIN_STR: &str = "主账户";
pub const RESERVED_NAME_PAY_STR: &str = "公民付账户";
pub const RESERVED_NAME_STAKE_STR: &str = "永久质押";
pub const RESERVED_NAME_SAFETYFUND_STR: &str = "安全基金";
pub const RESERVED_NAME_HE_STR: &str = "两和基金";
pub const RESERVED_NAME_CLEARING_STR: &str = "清算账户";
pub const RESERVED_NAME_FCSF_STR: &str = "联邦公民安全基金";

pub const RESERVED_NAME_MAIN: &[u8] = RESERVED_NAME_MAIN_STR.as_bytes();
pub const RESERVED_NAME_PAY: &[u8] = RESERVED_NAME_PAY_STR.as_bytes();
pub const RESERVED_NAME_STAKE: &[u8] = RESERVED_NAME_STAKE_STR.as_bytes();
pub const RESERVED_NAME_SAFETYFUND: &[u8] = RESERVED_NAME_SAFETYFUND_STR.as_bytes();
pub const RESERVED_NAME_HE: &[u8] = RESERVED_NAME_HE_STR.as_bytes();
pub const RESERVED_NAME_CLEARING: &[u8] = RESERVED_NAME_CLEARING_STR.as_bytes();
pub const RESERVED_NAME_FCSF: &[u8] = RESERVED_NAME_FCSF_STR.as_bytes();

/// 全部受限保留名。 / All reserved names are restricted.
pub const RESERVED_ACCOUNT_NAMES: [&[u8]; 7] = [
    RESERVED_NAME_MAIN,
    RESERVED_NAME_PAY,
    RESERVED_NAME_STAKE,
    RESERVED_NAME_SAFETYFUND,
    RESERVED_NAME_HE,
    RESERVED_NAME_CLEARING,
    RESERVED_NAME_FCSF,
];

/// 机构协议账户类别。 / Institutional agreement account category.
///
/// 这里只表达协议账户的业务角色，不携带 CID，也不作为独立机构身份。 / It only expresses the business role of the agreement account, does not carry CID, and does not act as an independent institution.
/// 每个机构需要哪些协议账户由 `institution_constraints` 唯一决定。 / Which agreement accounts each institution needs is solely determined by `institution_constraints`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InstitutionProtocolAccountKind {
    Main,
    Pay,
    Stake,
    SafetyFund,
    He,
    /// 清算账户:仅清算行资格机构自动拥有,承载扫码支付 L2 清算资金。 / Liquidation account: Only the qualified institution of the clearing bank is automatically owned, and carries the scanning payment of L2 liquidation funds.
    /// 资格唯二 = `SFGF` 私法人股份公司,以及父级机构码为 `SFGF` 的 `UNIN` / Only two qualifications = `SFGF` private legal person joint stock company, and `UNIN` with parent institution code `SFGF`
    /// 非法人分支机构;单源 `institution_constraints::required_protocol_account_kinds`。 / Incorporated branch; single source `institution_constraints::required_protocol_account_kinds`.
    Clearing,
    /// 联邦公民安全基金:仅联邦安全局(`FSC`)专属,由该局经投票引擎支出。 / Federal Citizens' Safety Fund: Exclusive to the Federal Security Agency (`FSC`), which is funded by the Bureau through the voting engine.
    /// 单源 `institution_constraints::required_protocol_account_kinds`。 / Single source `institution_constraints::required_protocol_account_kinds`.
    FederalCitizenSecurityFund,
}

/// 是否为禁止注册的制度专属保留名。 / Whether to reserve the name exclusively for the system that prohibits registration.
pub fn is_forbidden_account_name(name: &[u8]) -> bool {
    name == RESERVED_NAME_STAKE
        || name == RESERVED_NAME_SAFETYFUND
        || name == RESERVED_NAME_HE
        || name == RESERVED_NAME_CLEARING
        || name == RESERVED_NAME_FCSF
}

/// op_tag 与 payload schema 的唯一映射。 / The unique mapping of op_tag and payload schema.
#[derive(Clone, Copy, Debug)]
pub enum AccountKind<'a> {
    InstitutionMain {
        cid_number: &'a [u8],
    },
    InstitutionPay {
        cid_number: &'a [u8],
    },
    InstitutionStake {
        cid_number: &'a [u8],
    },
    InstitutionSafetyFund {
        cid_number: &'a [u8],
    },
    InstitutionHe {
        cid_number: &'a [u8],
    },
    InstitutionClearing {
        cid_number: &'a [u8],
    },
    InstitutionFederalCitizenSecurityFund {
        cid_number: &'a [u8],
    },
    InstitutionNamed {
        cid_number: &'a [u8],
        account_name: &'a [u8],
    },
    Personal {
        creator_account_id: &'a [u8; 32],
        account_name: &'a [u8],
    },
}

impl<'a> AccountKind<'a> {
    /// 账户种类对应的 op_tag。 / The op_tag corresponding to the account type.
    pub const fn op_tag(&self) -> u8 {
        match self {
            AccountKind::InstitutionMain { .. } => OP_MAIN,
            AccountKind::InstitutionPay { .. } => OP_PAY,
            AccountKind::InstitutionStake { .. } => OP_STAKE,
            AccountKind::InstitutionSafetyFund { .. } => OP_SAFETY,
            AccountKind::InstitutionHe { .. } => OP_HE,
            AccountKind::InstitutionClearing { .. } => OP_CLEARING,
            AccountKind::InstitutionFederalCitizenSecurityFund { .. } => OP_FCSF,
            AccountKind::InstitutionNamed { .. } => OP_NAME,
            AccountKind::Personal { .. } => OP_PERSONAL,
        }
    }

    /// 返回机构协议账户类别；自定义机构账户和个人多签账户返回 `None`。 / Return to the institutional agreement account category; custom institutional account and personal multi-sign account return `None`.
    pub const fn institution_protocol_kind(&self) -> Option<InstitutionProtocolAccountKind> {
        match self {
            AccountKind::InstitutionMain { .. } => Some(InstitutionProtocolAccountKind::Main),
            AccountKind::InstitutionPay { .. } => Some(InstitutionProtocolAccountKind::Pay),
            AccountKind::InstitutionStake { .. } => Some(InstitutionProtocolAccountKind::Stake),
            AccountKind::InstitutionSafetyFund { .. } => {
                Some(InstitutionProtocolAccountKind::SafetyFund)
            }
            AccountKind::InstitutionHe { .. } => Some(InstitutionProtocolAccountKind::He),
            AccountKind::InstitutionClearing { .. } => {
                Some(InstitutionProtocolAccountKind::Clearing)
            }
            AccountKind::InstitutionFederalCitizenSecurityFund { .. } => {
                Some(InstitutionProtocolAccountKind::FederalCitizenSecurityFund)
            }
            AccountKind::InstitutionNamed { .. } | AccountKind::Personal { .. } => None,
        }
    }

    /// 只有机构自定义命名账户允许进入机构账户关闭流程。 / Only the institution's custom named account is allowed to enter the institutional account closure process.
    pub const fn is_closable_institution_account(&self) -> bool {
        matches!(self, AccountKind::InstitutionNamed { .. })
    }

    /// payload 字段拼装。 / Payload field assembly.
    fn payload(&self) -> Vec<u8> {
        match self {
            AccountKind::InstitutionMain { cid_number }
            | AccountKind::InstitutionPay { cid_number }
            | AccountKind::InstitutionStake { cid_number }
            | AccountKind::InstitutionSafetyFund { cid_number }
            | AccountKind::InstitutionHe { cid_number }
            | AccountKind::InstitutionClearing { cid_number }
            | AccountKind::InstitutionFederalCitizenSecurityFund { cid_number } => {
                cid_number.to_vec()
            }
            AccountKind::InstitutionNamed {
                cid_number,
                account_name,
            } => {
                let mut payload = Vec::with_capacity(cid_number.len() + account_name.len());
                payload.extend_from_slice(cid_number);
                payload.extend_from_slice(account_name);
                payload
            }
            AccountKind::Personal {
                creator_account_id,
                account_name,
            } => {
                let mut payload = Vec::with_capacity(creator_account_id.len() + account_name.len());
                payload.extend_from_slice(*creator_account_id);
                payload.extend_from_slice(account_name);
                payload
            }
        }
    }

    /// 账户地址唯一派生入口。 / The account address is the only derivative entrance.
    pub fn derive(&self, cc58: u16) -> [u8; 32] {
        derive_account_id(self.op_tag(), cc58, &self.payload())
    }
}

/// 由规范的 CTZN 或 NATP CID 派生固定的个人公民付地址。
///
/// 地址输入只包含 CID 和链的 CC58 前缀。CID 的链上有效状态由调用方校验。
pub fn derive_personal_pay_account(cid_number: &[u8], cc58: u16) -> Option<[u8; 32]> {
    let cid = core::str::from_utf8(cid_number).ok()?;
    // CID 解析器允许去除空白，派生地址只接受规范原文。
    if cid.trim() != cid {
        return None;
    }
    let parts = parse_cid_number_parts(cid).ok()?;
    if parts.institution != *b"CTZN" && parts.institution != *b"NATP" {
        return None;
    }
    Some(derive_account_id(OP_CITIZENPAY, cc58, cid_number))
}

fn derive_account_id(op_tag: u8, cc58: u16, payload: &[u8]) -> [u8; 32] {
    let cc58_le = cc58.to_le_bytes();
    let mut preimage = Vec::with_capacity(GMB.len() + 1 + cc58_le.len() + payload.len());
    preimage.extend_from_slice(GMB);
    preimage.push(op_tag);
    preimage.extend_from_slice(&cc58_le);
    preimage.extend_from_slice(payload);
    blake2_256(&preimage)
}

/// 协议账户类别对应的唯一保留名。 / The unique reserved name corresponding to the agreement account category.
pub const fn institution_protocol_account_name(
    kind: InstitutionProtocolAccountKind,
) -> &'static [u8] {
    match kind {
        InstitutionProtocolAccountKind::Main => RESERVED_NAME_MAIN,
        InstitutionProtocolAccountKind::Pay => RESERVED_NAME_PAY,
        InstitutionProtocolAccountKind::Stake => RESERVED_NAME_STAKE,
        InstitutionProtocolAccountKind::SafetyFund => RESERVED_NAME_SAFETYFUND,
        InstitutionProtocolAccountKind::He => RESERVED_NAME_HE,
        InstitutionProtocolAccountKind::Clearing => RESERVED_NAME_CLEARING,
        InstitutionProtocolAccountKind::FederalCitizenSecurityFund => RESERVED_NAME_FCSF,
    }
}

/// 按账户名识别协议账户类别；普通自定义账户返回 `None`。 / Identify the protocol account category by account name; ordinary custom accounts return `None`.
pub fn institution_protocol_kind_by_name(name: &[u8]) -> Option<InstitutionProtocolAccountKind> {
    if name == RESERVED_NAME_MAIN {
        return Some(InstitutionProtocolAccountKind::Main);
    }
    if name == RESERVED_NAME_PAY {
        return Some(InstitutionProtocolAccountKind::Pay);
    }
    if name == RESERVED_NAME_STAKE {
        return Some(InstitutionProtocolAccountKind::Stake);
    }
    if name == RESERVED_NAME_SAFETYFUND {
        return Some(InstitutionProtocolAccountKind::SafetyFund);
    }
    if name == RESERVED_NAME_HE {
        return Some(InstitutionProtocolAccountKind::He);
    }
    if name == RESERVED_NAME_CLEARING {
        return Some(InstitutionProtocolAccountKind::Clearing);
    }
    if name == RESERVED_NAME_FCSF {
        return Some(InstitutionProtocolAccountKind::FederalCitizenSecurityFund);
    }
    None
}

/// 机构账户名到派生种类的路由。 / The route from the institutional account name to the derived type.
pub fn institution_kind_by_name<'a>(
    cid_number: &'a [u8],
    name: &'a [u8],
) -> Option<AccountKind<'a>> {
    if name.is_empty() {
        return None;
    }
    if name == RESERVED_NAME_MAIN {
        return Some(AccountKind::InstitutionMain { cid_number });
    }
    if name == RESERVED_NAME_PAY {
        return Some(AccountKind::InstitutionPay { cid_number });
    }
    if name == RESERVED_NAME_STAKE {
        return Some(AccountKind::InstitutionStake { cid_number });
    }
    if name == RESERVED_NAME_SAFETYFUND {
        return Some(AccountKind::InstitutionSafetyFund { cid_number });
    }
    if name == RESERVED_NAME_HE {
        return Some(AccountKind::InstitutionHe { cid_number });
    }
    if name == RESERVED_NAME_CLEARING {
        return Some(AccountKind::InstitutionClearing { cid_number });
    }
    if name == RESERVED_NAME_FCSF {
        return Some(AccountKind::InstitutionFederalCitizenSecurityFund { cid_number });
    }
    Some(AccountKind::InstitutionNamed {
        cid_number,
        account_name: name,
    })
}

/// 公民付账户由固定地址识别。登记使用原有索引，无需写入存量键。
pub fn is_institution_pay_account(cid_number: &[u8], account_id: &[u8], cc58: u16) -> bool {
    AccountKind::InstitutionPay { cid_number }.derive(cc58) == account_id
}

/// account_name 是否可作为机构自定义命名账户注册。 / Can account_name be registered as an institution's custom named account?
pub fn is_registrable_custom_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name != RESERVED_NAME_MAIN
        && name != RESERVED_NAME_PAY
        && !is_forbidden_account_name(name)
}
