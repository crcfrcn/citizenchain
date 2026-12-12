//! 公民链技术发展基金会的创世身份、账户和岗位。 / Genesis identity, accounts, and roles of the CitizenChain Technology Development Foundation.

use hex_literal::hex;

use crate::institution_constraints::{
    ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_NAME_LEGAL_REPRESENTATIVE,
};

/// 产品经理岗位码。 / Product manager role code.
pub const ROLE_CODE_GENESIS_PRODUCT_MANAGER: &[u8] = b"GENESIS_PRODUCT_MANAGER";
/// 程序员岗位码。 / Programmer role code.
pub const ROLE_CODE_GENESIS_PROGRAMMER: &[u8] = b"GENESIS_PROGRAMMER";
/// 产品经理公开名称。 / Public product manager title.
pub const ROLE_NAME_GENESIS_PRODUCT_MANAGER: &[u8] = "创世产品经理".as_bytes();
/// 程序员公开名称。 / Public programmer title.
pub const ROLE_NAME_GENESIS_PROGRAMMER: &[u8] = "创世程序员".as_bytes();

/// 创世法定代表人的公民 CID。 / Citizen CID of the genesis legal representative.
pub const LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER: &str = "CN220-CTZN2-198805200-2026";
/// 法定代表人的姓。 / Legal representative’s family name.
pub const LEGAL_REPRESENTATIVE_FAMILY_NAME: &str = "程";
/// 法定代表人的名。 / Legal representative’s given name.
pub const LEGAL_REPRESENTATIVE_GIVEN_NAME: &str = "伟";

/// 基金会内置身份。 / Built-in foundation identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CountryCitizenChain {
    pub full_name: &'static str,
    pub short_name: &'static str,
    pub full_name_zh: &'static str,
    pub short_name_zh: &'static str,
    pub full_name_en: &'static str,
    pub short_name_en: &'static str,
    pub cid_number: &'static str,
    pub main_account: [u8; 32],
    pub pay_account: [u8; 32],
}

/// 受守卫保护的固定岗位规格。 / Fixed role specifications protected by the node guard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CitizenChainFixedRole {
    pub role_code: &'static [u8],
    pub role_name: &'static [u8],
    pub seats: u32,
}

/// 基金会创世登记。 / Foundation genesis registration.
pub const CITIZENCHAIN_FOUNDATION: CountryCitizenChain = CountryCitizenChain {
    full_name: "公民链技术发展基金会",
    short_name: "公民链基金会",
    full_name_zh: "公民链技术发展基金会",
    short_name_zh: "公民链基金会",
    full_name_en: "CitizenChain Technology Development Foundation",
    short_name_en: "CitizenChain Technology Foundation",
    cid_number: "GZ018-SFGYR-201206100-2026",
    main_account: hex!("aa23304c7b663ba25a9d3a2fb1efafdd650ecf2504a2caedc228fe81b46b4333"),
    pay_account: hex!("e4837d50cd5ef677c9b10ea49baf8c7d60cf11b422d748377e9e5f750640e927"),
};

/// 三个岗位各一席，任职人员可以更换。 / Each fixed role has one seat. Appointees may change.
pub const CITIZENCHAIN_FIXED_ROLES: &[CitizenChainFixedRole] = &[
    CitizenChainFixedRole {
        role_code: ROLE_CODE_LEGAL_REPRESENTATIVE,
        role_name: ROLE_NAME_LEGAL_REPRESENTATIVE,
        seats: 1,
    },
    CitizenChainFixedRole {
        role_code: ROLE_CODE_GENESIS_PRODUCT_MANAGER,
        role_name: ROLE_NAME_GENESIS_PRODUCT_MANAGER,
        seats: 1,
    },
    CitizenChainFixedRole {
        role_code: ROLE_CODE_GENESIS_PROGRAMMER,
        role_name: ROLE_NAME_GENESIS_PROGRAMMER,
        seats: 1,
    },
];

/// 内部治理须三岗中的两岗赞成。 / Internal governance requires two approvals from three roles.
pub const CITIZENCHAIN_GOVERNANCE_THRESHOLD: u32 = 2;

/// 按机构码和创世 CID 识别基金会。 / Identify the foundation by institution code and genesis CID.
pub fn is_citizenchain_foundation_identity(code: [u8; 4], cid_number: &[u8]) -> bool {
    code == *b"SFGY" && cid_number == CITIZENCHAIN_FOUNDATION.cid_number.as_bytes()
}

/// 按基金会身份和岗位码查找固定岗位。 / Find a fixed role by foundation identity and role code.
pub fn fixed_role(role_code: &[u8]) -> Option<CitizenChainFixedRole> {
    CITIZENCHAIN_FIXED_ROLES
        .iter()
        .copied()
        .find(|role| role.role_code == role_code)
}
