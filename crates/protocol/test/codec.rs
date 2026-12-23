//! 验证协议编解码、信封约束和共享金标。 / Exercise codecs, envelope constraints and shared golden fixtures.
#![allow(clippy::expect_used, clippy::unwrap_used)]
use qr_protocol::codec::*;
use serde_json::Value;
use std::collections::BTreeSet;

fn load(name: &str) -> Value {
    let fixtures: Value = serde_json::from_str(include_str!("qr.json"))
        .expect("QR 金标必须是合法 JSON");
    let value = fixtures.get(name).unwrap_or_else(|| panic!("缺少 QR 金标 {name}"));
    match value {
        Value::String(wire) => serde_json::from_str(wire)
            .unwrap_or_else(|e| panic!("{name} 不是合法的 QR 信封: {e}")),
        _ => value.clone(),
    }
}

#[test]
fn decodes_public_key_to_lowercase_prefixed_hex() {
    let raw = [0xABu8; PUBLIC_KEY_BYTES];
    let encoded = bytes_to_b64(&raw);
    let hex_text =
        b64_to_prefixed_hex(&encoded, PUBLIC_KEY_BYTES, "b.u").expect("32 字节公钥必须解码成功");
    assert_eq!(hex_text, format!("0x{}", "ab".repeat(PUBLIC_KEY_BYTES)));
}

#[test]
fn round_trips_signature_length() {
    let raw = [0x01u8; SIGNATURE_BYTES];
    let encoded = bytes_to_b64(&raw);
    assert!(b64_to_prefixed_hex(&encoded, SIGNATURE_BYTES, "b.s").is_ok());
}

#[test]
fn rejects_wrong_length_without_truncating() {
    let encoded = bytes_to_b64(&[0u8; 31]);
    assert_eq!(
        b64_to_prefixed_hex(&encoded, PUBLIC_KEY_BYTES, "b.u"),
        Err(CodecError::BadLength {
            field: "b.u".to_string(),
            expected: 32,
            actual: 31,
        })
    );
}

#[test]
fn rejects_non_base64url_input() {
    // 拒绝标准 base64 字符和填充。 / Reject standard base64 characters and padding.
    assert_eq!(
        b64_to_prefixed_hex("++//", 32, "b.u"),
        Err(CodecError::NotBase64Url {
            field: "b.u".to_string()
        })
    );
}

#[test]
fn public_key_b64_rejects_wrong_length() {
    assert!(public_key_b64(&[0u8; 33], "b.u").is_err());
    assert!(public_key_b64(&[0u8; PUBLIC_KEY_BYTES], "b.u").is_ok());
}

#[test]
fn schema_rejects_unknown_keys_and_noncanonical_account_id() {
    let valid = serde_json::json!({
        "p": QR_V1,
        "k": 5,
        "b": { "n": format!("0x{}", "11".repeat(32)) }
    });
    assert_eq!(
        validate_qr_value(&valid)
            .expect("规范账户码必须通过")
            .kind_key,
        "account_id_code"
    );

    let mut extra = valid.clone();
    extra["b"]["account"] = Value::String("forbidden".into());
    assert!(validate_qr_value(&extra).is_err());

    let mut uppercase = valid;
    uppercase["b"]["n"] = Value::String(format!("0x{}", "AA".repeat(32)));
    assert!(validate_qr_value(&uppercase).is_err());
}

#[test]
fn schema_requires_named_signer_for_cid_occupy_and_rebind() {
    let payload = bytes_to_b64(&[0x22]);
    for action in [10, 11] {
        let mut request = serde_json::json!({
            "p": QR_V1,
            "k": 1,
            "i": "request-1",
            "e": 1_800_000_000,
            "b": { "a": action, "g": 1, "u": "", "d": payload }
        });
        assert!(validate_qr_value(&request).is_err());
        request["b"]["u"] = Value::String(bytes_to_b64(&[0x11; PUBLIC_KEY_BYTES]));
        assert!(validate_qr_value(&request).is_ok());
    }
}

#[test]
fn every_owned_golden_is_accepted_and_envelope_unknown_fields_are_rejected() {
    for name in ["sign_request", "sign_response", "user_contact", "user_transfer", "account_id_code"] {
        let value = load(name);
        assert!(validate_qr_value(&value).is_ok());
        let mut extra = value.clone();
        extra["unknown"] = true.into();
        assert!(validate_qr_value(&extra).is_err());
        let mut body = value.clone();
        body["b"]["unknown"] = true.into();
        assert!(validate_qr_value(&body).is_err());
        let mut protocol = value.clone();
        protocol["p"] = "invalid-protocol".into();
        assert!(validate_qr_value(&protocol).is_err());
    }
}

#[test]
fn temporary_expiry_request_id_and_fixed_shapes_have_strict_boundaries() {
    let request: Value = load("sign_request");
    for expiry in [
        serde_json::json!(0),
        serde_json::json!(-1),
        serde_json::json!(1.5),
        serde_json::json!("1800000000"),
    ] {
        let mut bad = request.clone();
        bad["e"] = expiry;
        assert!(validate_qr_value(&bad).is_err());
    }
    for id in [Value::Null, serde_json::json!(""), serde_json::json!(1)] {
        let mut bad = request.clone();
        bad["i"] = id;
        assert!(validate_qr_value(&bad).is_err());
    }
    for kind in [
        serde_json::json!(0),
        serde_json::json!(256),
        serde_json::json!(1.5),
        serde_json::json!("1"),
    ] {
        let mut bad = request.clone();
        bad["k"] = kind;
        assert!(validate_qr_value(&bad).is_err());
    }
    let mut fixed: Value = load("account_id_code");
    fixed["i"] = "extra".into();
    assert!(validate_qr_value(&fixed).is_err());
}

#[test]
fn optional_current_account_signature_is_an_atomic_pair_with_exact_lengths() {
    let mut value: Value = load("sign_response");
    value["b"].as_object_mut().unwrap().remove("o");
    value["b"].as_object_mut().unwrap().remove("r");
    assert!(validate_qr_value(&value).is_ok());
    value["b"]["o"] = bytes_to_b64(&[1; 32]).into();
    assert!(validate_qr_value(&value).is_err());
    value["b"]["r"] = bytes_to_b64(&[2; 64]).into();
    assert!(validate_qr_value(&value).is_ok());
    value["b"]["r"] = bytes_to_b64(&[2; 63]).into();
    assert!(validate_qr_value(&value).is_err());
    for input in ["=", "+/", "ab==", "é"] {
        assert!(b64_to_prefixed_hex(input, 32, "b.u").is_err());
    }
}

fn keys(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .expect("必须是 JSON 对象")
        .keys()
        .cloned()
        .collect()
}

fn expect_keys(value: &Value, expected: &[&str], what: &str) {
    let actual = keys(value);
    let want: BTreeSet<String> = expected.iter().map(|s| (*s).to_string()).collect();
    assert_eq!(
        actual, want,
        "{what} 键集不符;实际 {actual:?},期望 {want:?}"
    );
}

const ACCOUNT_ID_LEN: usize = 66; // 0x 加 64 位十六进制 / 0x plus 64 hex digits

fn expect_account_id(body: &Value, key: &str, what: &str) {
    let v = body[key]
        .as_str()
        .unwrap_or_else(|| panic!("{what}.{key} 必须是字符串"));
    assert_eq!(
        v.len(),
        ACCOUNT_ID_LEN,
        "{what}.{key} 必须是 0x + 64 hex,实际 {v}"
    );
    assert!(v.starts_with("0x"), "{what}.{key} 必须以小写 0x 开头:{v}");
    assert!(
        v[2..]
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "{what}.{key} 只允许小写十六进制:{v}"
    );
}

/// 五个样例须匹配协议版本和码型。 / The five fixtures must match their protocol versions and kinds.
#[test]
fn fixtures_cover_all_five_kinds_with_matching_k() {
    for (name, k) in [
        ("sign_request", 1),
        ("sign_response", 2),
        ("user_contact", 3),
        ("user_transfer", 4),
        ("account_id_code", 5),
    ] {
        let env = load(name);
        assert_eq!(env["p"], "QR_V1", "{name} 的 p 必须是 QR_V1");
        assert_eq!(env["k"], k, "{name} 的 k 必须是 {k}");
        assert!(env["k"].is_u64(), "{name} 的 k 必须是整数,不能是字符串");
    }
}

/// 仅临时码要求请求 ID 和到期时间。 / Only temporary messages require request IDs and expiry.
#[test]
fn fixture_envelopes_respect_fixed_and_temporary_shape() {
    for name in ["user_contact", "account_id_code"] {
        expect_keys(&load(name), &["p", "k", "b"], name);
    }
    for name in [
        "sign_request",
        "sign_response",
        "user_transfer",
    ] {
        expect_keys(&load(name), &["p", "k", "i", "e", "b"], name);
    }
}

/// 载荷字段必须与规范完全一致。 / Payload fields must match the schema exactly.
#[test]
fn fixture_bodies_use_exact_wire_keys() {
    expect_keys(
        &load("sign_request")["b"],
        &["a", "g", "u", "d"],
        "sign_request.b",
    );
    expect_keys(
        &load("sign_response")["b"],
        &["u", "s"],
        "sign_response.b",
    );
    expect_keys(
        &load("user_contact")["b"],
        &["c", "chain_id", "genesis_hash"],
        "user_contact.b",
    );
    expect_keys(
        &load("user_transfer")["b"],
        &["n", "v", "t", "m", "l"],
        "user_transfer.b",
    );
    expect_keys(
        &load("account_id_code")["b"],
        &["n"],
        "account_id_code.b",
    );
}

/// 拒绝旧长字段名。 / Reject legacy long field names.
#[test]
fn fixtures_contain_no_legacy_long_field_names() {
    const LEGACY: [&str; 5] = [
        "cid_number",
        "cc58_address",
        "display_name",
        "recipient_name",
        "account_id",
    ];
    for name in [
        "sign_request",
        "sign_response",
        "user_contact",
        "user_transfer",
        "account_id_code",
    ] {
        let body = load(name)["b"].clone();
        let actual = keys(&body);
        for legacy in LEGACY {
            assert!(
                !actual.contains(legacy),
                "{name} 的 body 出现已废弃字段 {legacy};单字母键统一后旧长键必须彻底消失"
            );
        }
    }
}

/// 账号须为 0x 加小写十六进制。 / Account IDs require 0x and lowercase hex.
#[test]
fn fixture_account_ids_are_canonical() {
    for name in ["user_transfer", "account_id_code"] {
        expect_account_id(&load(name)["b"], "n", name);
    }
    let contact = load("user_contact");
    assert_eq!(contact["b"]["chain_id"], "citizenchain-cn");
    expect_account_id(&contact["b"], "genesis_hash", "user_contact");
}

/// 签名样例必须引用已登记动作。 / The signing fixture must reference a registered action.
#[test]
fn sign_request_fixture_action_is_registered() {
    let env = load("sign_request");
    let code = env["b"]["a"].as_u64().expect("b.a 必须是整数");
    let code = u16::try_from(code).expect("动作码必须落在 u16");
    let entry = qr_protocol::registry::action_by_code(code)
        .unwrap_or_else(|e| panic!("sign_request fixture 的动作码 {code} 未在 registry 登记: {e}"));
    assert_eq!(
        entry.qr_kind, "sign_request",
        "该动作码的 qr_kind 必须是 sign_request,实际 {}",
        entry.qr_kind
    );
    assert!(
        !entry.action_label_zh.trim().is_empty(),
        "在册动作必须有中文标签,否则签名端无法展示"
    );
    assert_eq!(env["b"]["g"], 1, "g 必须为 1(sr25519)");
}

#[test]
fn offbank_login_requires_exact_chain_offbank_and_challenge() {
    let system = format!("offbank/0x{}/GD001-SFGF0-123456789-2026", "11".repeat(32));
    let mut qr = serde_json::json!({"p":"QR_V1","k":1,"i":"ab".repeat(32),"e":1896048300,
        "b":{"a":1,"g":0,"u":bytes_to_b64(&[1;32]),"d":bytes_to_b64(system.as_bytes())}});
    validate_qr_value(&qr).unwrap();
    for wrong in [format!("{system}/"), format!("{system}|"), system.replace("SFGF","CTZN"),
                  system.replace("0x","0X"),system.replace("11","AA")] {
        qr["b"]["d"] = bytes_to_b64(wrong.as_bytes()).into();
        assert!(validate_qr_value(&qr).is_err());
    }
    qr["b"]["d"] = bytes_to_b64(system.as_bytes()).into();
    qr["i"] = "AB".repeat(32).into();
    assert!(validate_qr_value(&qr).is_err());
}
