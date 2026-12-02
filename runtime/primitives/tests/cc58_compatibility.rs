//! CC58 注册表接入后，真实 SDK 必须原样编码冻结创世中的中国地址。 / After accessing the CC58 registry, the real SDK must code and freeze the Chinese address in Genesis as it is.

use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};

#[test]
fn actual_sdk_uses_cc58_registry_and_china_default() {
    assert!(Cc58AddressFormat::all_names().contains(&"citizenchain-cn"));
    assert!(Cc58AddressFormat::all()
        .iter()
        .any(|format| Cc58AddressFormat::from(*format).prefix() == 2027));
    assert_eq!(sp_core::crypto::default_cc58_version().prefix(), 2027);
    assert_eq!(
        primitives::core_const::CC58_FORMAT,
        primitives::cid::code::country_entry(primitives::cid::code::COUNTRY_CODE)
            .unwrap()
            .properties
            .cc58_format
    );
}

#[test]
fn frozen_genesis_addresses_round_trip_without_changing_a_character() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../chains/citizenchain-cn.json");
    let document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).expect("冻结创世链规必须可读"))
            .expect("冻结链规 JSON 必须有效");
    fn verify(value: &serde_json::Value, checked: &mut usize) {
        match value {
            serde_json::Value::String(address)
                if address.starts_with("w5") && (48..=50).contains(&address.len()) =>
            {
                let (account, format) =
                    sp_core::crypto::AccountId32::from_cc58check_with_version(address)
                        .expect("冻结地址必须由真实 SDK 解码成功");
                assert_eq!(format.prefix(), 2027);
                assert_eq!(
                    account.to_cc58check_with_version(Cc58AddressFormat::custom(2027)),
                    *address,
                    "CC58 不能改变冻结创世中的任意地址字符"
                );
                *checked += 1;
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    verify(value, checked);
                }
            }
            serde_json::Value::Object(values) => {
                for value in values.values() {
                    verify(value, checked);
                }
            }
            _ => {}
        }
    }
    let mut checked = 0;
    verify(&document["genesis"], &mut checked);
    assert!(checked >= 70, "必须覆盖至少全部 70 条冻结余额地址");
    eprintln!("CC58 冻结创世地址逐字符往返通过：{checked} 条");
}
