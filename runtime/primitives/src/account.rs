//! 账户地址为域分隔原文的 32 字节哈希。 / Account IDs are 32-byte hashes of domain-separated inputs.
//! 原文为 GMB、操作标签、CC58 小端值和载荷。 / The input is GMB, the operation tag, little-endian CC58, and the payload.

use crate::cid::number::parse_cid_number_parts;
use crate::core_const::GMB; // 签名与地址共用域前缀 / Shared signing and address domain prefix
use sp_crypto_hashing::blake2_256;
use sp_std::vec::Vec;

// 地址派生使用 0x00–0x0F，新增标签须避开签名域。 / Address derivation uses 0x00–0x0F. New tags must avoid signing domains.
// 现有编号固定，OP_NAME 始终为 0x00。 / Existing tags are fixed, with OP_NAME at 0x00.
pub const OP_NAME: u8 = 0x00; // 机构自定义账户，载荷为 CID 和账户名 / Custom institution account with CID and name
pub const OP_MAIN: u8 = 0x01; // 机构主账户，载荷为 CID / Main account with CID payload
pub const OP_PAY: u8 = 0x02; // 机构公民付账户，载荷为 CID / Citizen Pay account with CID payload
pub const OP_STAKE: u8 = 0x03; // 永久质押账户，载荷为 CID / Permanent stake account with CID payload
pub const OP_SAFETY: u8 = 0x04; // 安全基金，载荷为 CID / Safety fund with CID payload
pub const OP_HE: u8 = 0x05; // 两和基金，载荷为 CID / Reconciliation fund with CID payload
pub const OP_PERSONAL: u8 = 0x06; // 个人多签，载荷为创建者和账户名 / Personal multisig with creator and name
pub const OP_CLEARING: u8 = 0x07; // 合资格清算账户，载荷为 CID / Eligible clearing account with CID payload
pub const OP_FCSF: u8 = 0x08; // 联邦安全局专属安全基金，载荷为 CID / FSC safety fund with CID payload
pub const OP_CITIZENPAY: u8 = 0x09; // 个人公民付，载荷为规范公民或居民 CID / Personal Citizen Pay with a canonical citizen or resident CID

/// 机构账户保留名称。 / Reserved institution account names.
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

/// 全部保留名称。 / All reserved names.
pub const RESERVED_ACCOUNT_NAMES: [&[u8]; 7] = [
    RESERVED_NAME_MAIN,
    RESERVED_NAME_PAY,
    RESERVED_NAME_STAKE,
    RESERVED_NAME_SAFETYFUND,
    RESERVED_NAME_HE,
    RESERVED_NAME_CLEARING,
    RESERVED_NAME_FCSF,
];

/// 机构协议账户类别。机构所需类别由 institution_constraints 定义。 / Protocol account kinds. Institution requirements are defined in institution_constraints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InstitutionProtocolAccountKind {
    Main,
    Pay,
    Stake,
    SafetyFund,
    He,
    /// 股份公司及合资格分支的 L2 清算账户。 / L2 clearing account for joint-stock companies and eligible branches.
    Clearing,
    /// 联邦安全局专属安全基金，支出须经投票。 / FSC-only safety fund with vote-authorized spending.
    FederalCitizenSecurityFund,
}

/// 检查名称是否禁止自定义注册。 / Check whether a name is reserved from custom registration.
pub fn is_forbidden_account_name(name: &[u8]) -> bool {
    name == RESERVED_NAME_STAKE
        || name == RESERVED_NAME_SAFETYFUND
        || name == RESERVED_NAME_HE
        || name == RESERVED_NAME_CLEARING
        || name == RESERVED_NAME_FCSF
}

/// 账户派生类型及其载荷。 / Account derivation kinds and their payloads.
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
    /// 返回派生操作标签。 / Return the derivation tag.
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

    /// 返回协议账户类别，自定义账户和个人多签返回 None。 / Return the protocol kind or None for custom and personal multisig accounts.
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

    /// 机构关闭流程只接受自定义账户。 / Institution closure accepts custom accounts only.
    pub const fn is_closable_institution_account(&self) -> bool {
        matches!(self, AccountKind::InstitutionNamed { .. })
    }

    /// 拼接派生载荷。 / Assemble the derivation payload.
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

    /// 派生账户地址。 / Derive an account address.
    pub fn derive(&self, cc58: u16) -> [u8; 32] {
        derive_account_id(self.op_tag(), cc58, &self.payload())
    }
}

/// 以规范公民或居民 CID 和链前缀派生个人公民付地址。 / Derive a personal Citizen Pay address from a canonical citizen or resident CID and chain prefix.
/// 调用方负责核验 CID 的链上状态。 / Callers verify on-chain CID status.
pub fn derive_personal_pay_account(cid_number: &[u8], cc58: u16) -> Option<[u8; 32]> {
    let cid = core::str::from_utf8(cid_number).ok()?;
    // 地址派生要求 CID 原文规范。 / Derivation requires canonical CID bytes.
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

/// 返回协议账户的保留名称。 / Return the reserved name for a protocol account.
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

/// 只识别协议账户的保留名称。 / Recognize reserved names of protocol accounts.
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

/// 从机构账户名选择派生类型。 / Select a derivation kind from the account name.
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

/// 按派生地址识别公民付账户，沿用登记索引。 / Identify Citizen Pay by its derived address and reuse the registration index.
pub fn is_institution_pay_account(cid_number: &[u8], account_id: &[u8], cc58: u16) -> bool {
    AccountKind::InstitutionPay { cid_number }.derive(cc58) == account_id
}

/// 判断能否登记自定义机构账户名。 / Check if a custom institution account name can be registered.
pub fn is_registrable_custom_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name != RESERVED_NAME_MAIN
        && name != RESERVED_NAME_PAY
        && !is_forbidden_account_name(name)
}
