//! 账户派生、CC58 编解码和创世地址。 / Account derivation, CC58 and genesis addresses.

use super::{hex_decode, hex_encode, load_fixture};
use genesis::accounts::{derive_personal_pay_account, AccountKind};
use genesis::core_const::{CC58_FORMAT, GMB};
use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};

const FIXTURE_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/gold/account.json");

const UPDATE_ENV: &str = "ACCOUNT_DERIVE_UPDATE";

/// 账户 ID 必须是 0x 加 64 位小写十六进制。 / Account IDs require 0x followed by 64 lowercase hex digits.
fn hex_decode_32(s: &str) -> [u8; 32] {
    let body = s
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("account_id 必须为小写 0x + 64 位十六进制,得到: {s}"));
    let v = hex_decode(body);
    assert_eq!(v.len(), 32, "期望 32 字节 hex,得到 {} 字节: {s}", v.len());
    let mut out = [0u8; 32];
    out.copy_from_slice(&v);
    out
}

// 调用统一账户派生入口。 / Use the shared account derivation entry point.

/// 读取向量并派生地址。 / Read a vector and derive its address.
fn derive_vector(v: &serde_json::Value) -> [u8; 32] {
    let kind = v["kind"].as_str().expect("向量缺少 kind");
    let cid = v.get("cid_number").and_then(|x| x.as_str());
    let name = v.get("account_name").and_then(|x| x.as_str());
    let creator_account_id_text = v.get("creator_account_id").and_then(|x| x.as_str());

    match kind {
        "InstitutionMain" => AccountKind::InstitutionMain {
            cid_number: cid.expect("缺 cid_number").as_bytes(),
        }
        .derive(CC58_FORMAT),
        "InstitutionPay" => AccountKind::InstitutionPay {
            cid_number: cid.expect("缺 cid_number").as_bytes(),
        }
        .derive(CC58_FORMAT),
        "InstitutionStake" => AccountKind::InstitutionStake {
            cid_number: cid.expect("缺 cid_number").as_bytes(),
        }
        .derive(CC58_FORMAT),
        "InstitutionSafetyFund" => AccountKind::InstitutionSafetyFund {
            cid_number: cid.expect("缺 cid_number").as_bytes(),
        }
        .derive(CC58_FORMAT),
        "InstitutionHe" => AccountKind::InstitutionHe {
            cid_number: cid.expect("缺 cid_number").as_bytes(),
        }
        .derive(CC58_FORMAT),
        "InstitutionClearing" => AccountKind::InstitutionClearing {
            cid_number: cid.expect("缺 cid_number").as_bytes(),
        }
        .derive(CC58_FORMAT),
        "InstitutionNamed" => AccountKind::InstitutionNamed {
            cid_number: cid.expect("缺 cid_number").as_bytes(),
            account_name: name.expect("缺 account_name").as_bytes(),
        }
        .derive(CC58_FORMAT),
        "PersonalPay" => derive_personal_pay_account(
            cid.expect("PersonalPay 缺 cid_number").as_bytes(),
            CC58_FORMAT,
        )
        .expect("个人公民付金标必须使用规范 CTZN 或 NATP CID"),
        "Personal" => {
            let creator_account_id =
                hex_decode_32(creator_account_id_text.expect("Personal 缺 creator_account_id"));
            AccountKind::Personal {
                creator_account_id: &creator_account_id,
                account_name: name.expect("缺 account_name").as_bytes(),
            }
            .derive(CC58_FORMAT)
        }
        other => panic!("未知向量 kind: {other}"),
    }
}

/// 查找国家目录中的字面地址。 / Look up literal addresses in the national catalog.
fn country_literal(cid: &str, kind: &str) -> Option<[u8; 32]> {
    use genesis::genesis::CITIZENCHAIN_FOUNDATION;
    use genesis::cid::country::country_cb::{COUNTRY_CB, NRC_HE_ACCOUNT, SAFETY_FUND_ACCOUNT};
    use genesis::cid::country::country_ch::COUNTRY_CH;

    match kind {
        "InstitutionMain" => COUNTRY_CB
            .iter()
            .find(|c| c.cid_number == cid)
            .map(|c| c.main_account)
            .or_else(|| {
                COUNTRY_CH
                    .iter()
                    .find(|c| c.cid_number == cid)
                    .map(|c| c.main_account)
            })
            .or_else(|| {
                (CITIZENCHAIN_FOUNDATION.cid_number == cid)
                    .then_some(CITIZENCHAIN_FOUNDATION.main_account)
            }),
        "InstitutionPay" => COUNTRY_CB
            .iter()
            .find(|c| c.cid_number == cid)
            .map(|c| c.pay_account)
            .or_else(|| {
                COUNTRY_CH
                    .iter()
                    .find(|c| c.cid_number == cid)
                    .map(|c| c.pay_account)
            })
            .or_else(|| {
                (CITIZENCHAIN_FOUNDATION.cid_number == cid)
                    .then_some(CITIZENCHAIN_FOUNDATION.pay_account)
            }),
        "InstitutionStake" => COUNTRY_CH
            .iter()
            .find(|c| c.cid_number == cid)
            .map(|c| c.stake_account),
        "InstitutionSafetyFund" => Some(SAFETY_FUND_ACCOUNT),
        "InstitutionHe" => Some(NRC_HE_ACCOUNT),
        _ => None,
    }
}

#[test]
fn account_derive_golden_vectors() {
    // 金标头部必须匹配链端常量。 / Fixture headers must match chain constants.
    let mut fixture = load_fixture(FIXTURE_PATH);
    assert_eq!(
        fixture["cc58_format"].as_u64(),
        Some(CC58_FORMAT as u64),
        "fixture cc58_format 与链端 CC58_FORMAT 不一致"
    );
    assert_eq!(
        fixture["domain"].as_str(),
        Some(core::str::from_utf8(GMB).unwrap()),
        "fixture domain 与链端 GMB 不一致(域字节变更须同步刷新 fixture)"
    );

    let update = std::env::var(UPDATE_ENV).map(|v| v == "1").unwrap_or(false);

    let vectors = fixture["vectors"]
        .as_array()
        .expect("vectors 必须是数组")
        .clone();
    assert!(vectors.len() >= 10, "不得减少现有账户派生金标覆盖");
    assert!(
        vectors
            .iter()
            .any(|row| row["kind"].as_str() == Some("Personal")),
        "必须覆盖个人多签派生"
    );

    for code in ["CTZN", "NATP"] {
        assert!(
            vectors.iter().any(|row| {
                row["kind"] == "PersonalPay"
                    && row["cid_number"]
                        .as_str()
                        .and_then(|cid| cid.split('-').nth(1))
                        .is_some_and(|segment| segment.starts_with(code))
            }),
            "缺少 {code} 个人公民付金标"
        );
    }

    let mut updated = Vec::with_capacity(vectors.len());
    for v in &vectors {
        let computed = derive_vector(v);
        let computed_hex = hex_encode(&computed);
        let kind = v["kind"].as_str().unwrap();
        let cid = v.get("cid_number").and_then(|x| x.as_str()).unwrap_or("");

        // 国家目录地址必须匹配源码常量。 / National catalog vectors must match source constants.
        if let Some(lit) = country_literal(cid, kind) {
            assert_eq!(
                computed, lit,
                "kind={kind} cid={cid}: account_derive 结果与 china_*.rs 字面常量不一致(行为非中性!)"
            );
        }

        // 保存规范账户文本，供 Dart 逐字节比较。 / Store canonical account text for bytewise comparison in Dart.
        let computed_text = format!("0x{computed_hex}");

        if update {
            let mut nv = v.clone();
            nv["account_id"] = serde_json::Value::String(computed_text);
            updated.push(nv);
        } else {
            let expected = v["account_id"].as_str().unwrap_or("");
            assert!(
                !expected.is_empty(),
                "kind={kind} cid={cid}: fixture account_id 为空,请先跑 {UPDATE_ENV}=1 回填"
            );
            assert_eq!(
                computed_text, expected,
                "kind={kind} cid={cid}: account_derive 派生账户与金标 fixture 不一致(账户漂移!)"
            );
        }
    }

    if update {
        fixture["vectors"] = serde_json::Value::Array(updated);
        let pretty = serde_json::to_string_pretty(&fixture).expect("序列化 fixture 失败");
        std::fs::write(FIXTURE_PATH, format!("{pretty}\n"))
            .unwrap_or_else(|e| panic!("写回金标 fixture 失败 {FIXTURE_PATH}: {e}"));
        eprintln!("[account_derive golden] 已用 account_derive 重算并写回 {FIXTURE_PATH}");
    }
}

#[test]
fn personal_pay_requires_a_canonical_citizen_or_resident_cid() {
    use genesis::cid::number::parse_cid_number_parts_bytes;

    // 用两个合法的非收款类别验证类别限制。 / Use two valid nonrecipient codes to verify the category restriction.
    for cid in [
        b"CN220-SMTPX-198805200-2026".as_slice(),
        b"LN001-NRC0G-944805165-2026".as_slice(),
    ] {
        assert!(parse_cid_number_parts_bytes(cid).is_ok());
        assert_eq!(derive_personal_pay_account(cid, CC58_FORMAT), None);
    }

    for cid in [
        b"CN220-CTZN3-198805200-2026".as_slice(),
        b" CN220-CTZN2-198805200-2026".as_slice(),
        b"CN220-NATP5-198805200-2026 ".as_slice(),
        b"cn220-ctzn2-198805200-2026".as_slice(),
        b"".as_slice(),
        [0xff].as_slice(),
    ] {
        assert_eq!(derive_personal_pay_account(cid, CC58_FORMAT), None);
    }
}

#[test]
fn actual_sdk_uses_cc58_registry_and_china_default() {
    assert!(Cc58AddressFormat::all_names().contains(&"citizenchain-cn"));
    assert!(Cc58AddressFormat::all()
        .iter()
        .any(|format| Cc58AddressFormat::from(*format).prefix() == 2027));
    assert_eq!(sp_core::crypto::default_cc58_version().prefix(), 2027);
    assert_eq!(
        genesis::core_const::CC58_FORMAT,
        genesis::cid::code::country_entry(genesis::cid::code::COUNTRY_CODE)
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
