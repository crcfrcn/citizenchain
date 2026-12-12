//! 用冻结向量核对账户派生，允许显式更新样例。 / Check account derivation against frozen vectors with opt-in updates.

use primitives::account_derive::{derive_personal_pay_account, AccountKind};
use primitives::core_const::{GMB, CC58_FORMAT};

const FIXTURE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/account.json"
);

const UPDATE_ENV: &str = "ACCOUNT_DERIVE_UPDATE";

// 十六进制辅助函数。 / Hex helpers.

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn hex_decode(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "hex 串长度必须为偶数: {s}");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("非法 hex 字符"))
        .collect()
}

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

fn load_fixture() -> serde_json::Value {
    let raw = std::fs::read_to_string(FIXTURE_PATH)
        .unwrap_or_else(|e| panic!("读取金标 fixture 失败 {FIXTURE_PATH}: {e}"));
    serde_json::from_str(&raw).expect("金标 fixture 不是合法 JSON")
}

/// 查找国家目录中的字面地址。 / Look up literal addresses in the national catalog.
fn country_literal(cid: &str, kind: &str) -> Option<[u8; 32]> {
    use primitives::cid::country::country_cb::{COUNTRY_CB, NRC_HE_ACCOUNT, SAFETY_FUND_ACCOUNT};
    use primitives::cid::country::country_ch::COUNTRY_CH;
    use primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;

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
    let mut fixture = load_fixture();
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
    assert!(vectors.iter().any(|row| row["kind"].as_str() == Some("Personal")), "必须覆盖个人多签派生");

    for code in ["CTZN", "NATP"] {
        assert!(vectors.iter().any(|row| {
            row["kind"] == "PersonalPay"
                && row["cid_number"].as_str()
                    .and_then(|cid| cid.split('-').nth(1))
                    .is_some_and(|segment| segment.starts_with(code))
        }), "缺少 {code} 个人公民付金标");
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
    use primitives::cid::number::parse_cid_number_parts_bytes;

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
