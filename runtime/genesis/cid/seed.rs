//! CID 确定性种子的字节规则。 / Byte rules for deterministic CID seeds.

use alloc::{format, string::String};

/// 公权机构的账户派生种子。 / Account derivation seed for public institutions.
pub fn official_institution_account_seed(
    scope: &str,
    province_code: &str,
    city_code: &str,
    town_code: &str,
    institution_code: &str,
) -> String {
    format!("GOV-{scope}-{province_code}-{city_code}-{town_code}-{institution_code}")
}
