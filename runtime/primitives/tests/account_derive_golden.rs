//! 以冻结向量验证账户派生，支持显式更新所属黄金样例。 / Verify the account derived from the frozen vector, and support the explicit update of the gold sample to which it belongs.

use primitives::account_derive::{derive_personal_pay_account, AccountKind};
use primitives::core_const::{GMB, CC58_FORMAT};

const FIXTURE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/account.json"
);

const UPDATE_ENV: &str = "ACCOUNT_DERIVE_UPDATE";

// 极简 hex 编解码。 / Minimalist hex coding and decoding.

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

/// 解析 规范形式的 account_id 文本:小写 `0x` + 64 位十六进制。 / Parse the account_id text in the standardized form: lowercase `0x` + 64-bit hexadecimal.
///
/// 这里**强制**要求 `0x` 前缀而非宽容接受:金标 fixture 里的账户字段一律走规范 / Here **compulsory** requires `0x` prefix instead of tolerance: account fields in golden fixtures fixture are all standardized.
/// 形式,写成裸 hex 应当当场失败,而不是被静默接受后与 Dart 侧产生格式分叉。 / Form, written as naked hex should fail on the spot, instead of being silently accepted and generating a format fork with the Dart side.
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

// 用 account_derive 唯一入口派生向量。 / Use account_derive to derive the vector from the only entrance.

/// 解析向量并计算地址。 / Analyze the vector and calculate the address.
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

/// 查询 china_*.rs 字面地址常量。 / Query the china_*.rs literal address constant.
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
    // fixture 头部必须与链端常量一致。 / The fixture head must be consistent with the chain end constant.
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

        // country 来源必须等于源码字面常量。 / The source of country must be equal to the literal constant of the source code.
        if let Some(lit) = country_literal(cid, kind) {
            assert_eq!(
                computed, lit,
                "kind={kind} cid={cid}: account_derive 结果与 china_*.rs 字面常量不一致(行为非中性!)"
            );
        }

        // 账户标识规范:account_id 的规范文本形式 = 小写 `0x` + 64 位十六进制。 / Account identification specification: the standard text form of account_id = small `0x` + 64-bit hexadecimal.
        // 金标 fixture 直接以规范形式落盘，Dart 侧 `accountIdText()` 可逐字节对比， / Golden fixtures fixture is directly in the form of specifications, and the Dart side `accountIdText()` can be compared by byte,
        // 两端不再各自处理前缀（少一处能悄悄分叉的地方）。 / The two ends no longer handle prefixes separately (one less place where it can be quietly forked).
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

    // 两个合法的非收款类别，单独证明拒绝是类别约束。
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
