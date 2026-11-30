//! 验证桌面与链原语的CC58前缀一致。 / Verify that the desktop is consistent with the CC58 prefix of the chain original language.

use crate::constants::CC58_PREFIX;
use crate::constants::EXPECTED_CC58_PREFIX;

#[test]
fn cc58_prefix_values_consistent() {
    assert_eq!(CC58_PREFIX as u64, EXPECTED_CC58_PREFIX);
}

#[test]
fn cc58_prefix_is_2027() {
    assert_eq!(CC58_PREFIX, 2027);
}

#[test]
fn desktop_prefix_uses_national_protocol_constant() {
    assert_eq!(CC58_PREFIX, primitives::core_const::CC58_FORMAT);
}

#[test]
fn national_directory_is_a_single_child_and_never_crosses_countries() {
    let root = std::path::Path::new("chains");
    assert_eq!(
        crate::security::chain_data_dir(root, "citizenchain-cn").unwrap(),
        root.join("citizenchain-cn")
    );
    assert_ne!(
        crate::security::chain_data_dir(std::path::Path::new("chains.dev"), "citizenchain-cn")
            .unwrap(),
        root.join("citizenchain-cn")
    );
    assert_ne!(
        crate::security::chain_data_dir(root, "citizenchain-cn").unwrap(),
        crate::security::chain_data_dir(root, "citizenchain-us").unwrap()
    );
    for invalid in ["", ".", "..", "../citizenchain-cn", "/citizenchain-cn"] {
        assert!(
            crate::security::chain_data_dir(root, invalid).is_err(),
            "{invalid}"
        );
    }
}
