//! 公民链技术发展基金会的创世身份、账户和岗位。 / Genesis identity, accounts, and roles of the CitizenChain Technology Development Foundation.

use hex_literal::hex;



pub use crate::roles::{
    fixed_role, CitizenChainFixedRole, CITIZENCHAIN_FIXED_ROLES, ROLE_CODE_GENESIS_PRODUCT_MANAGER,
    ROLE_CODE_GENESIS_PROGRAMMER, ROLE_NAME_GENESIS_PRODUCT_MANAGER, ROLE_NAME_GENESIS_PROGRAMMER,
};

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

/// 内部治理须三岗中的两岗赞成。 / Internal governance requires two approvals from three roles.
pub const CITIZENCHAIN_GOVERNANCE_THRESHOLD: u32 = 2;

/// 按机构码和创世 CID 识别基金会。 / Identify the foundation by institution code and genesis CID.
pub fn is_citizenchain_foundation_identity(code: [u8; 4], cid_number: &[u8]) -> bool {
    code == *b"SFGY" && cid_number == CITIZENCHAIN_FOUNDATION.cid_number.as_bytes()
}
