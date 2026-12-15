//! 验证协议金标。 / Verify protocol fixtures.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("test")
}

fn load(name: &str) -> Value {
    let path = fixtures_dir().join(name);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("读取 {} 失败: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} 不是合法 JSON: {e}", path.display()))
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
        ("sign_request.json", 1),
        ("sign_response.json", 2),
        ("user_contact.json", 3),
        ("user_transfer.json", 4),
        ("account_id_code.json", 5),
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
    for name in ["user_contact.json", "account_id_code.json"] {
        expect_keys(&load(name), &["p", "k", "b"], name);
    }
    for name in [
        "sign_request.json",
        "sign_response.json",
        "user_transfer.json",
    ] {
        expect_keys(&load(name), &["p", "k", "i", "e", "b"], name);
    }
}

/// 载荷字段必须与规范完全一致。 / Payload fields must match the schema exactly.
#[test]
fn fixture_bodies_use_exact_wire_keys() {
    expect_keys(
        &load("sign_request.json")["b"],
        &["a", "g", "u", "d"],
        "sign_request.b",
    );
    expect_keys(
        &load("sign_response.json")["b"],
        &["u", "s"],
        "sign_response.b",
    );
    expect_keys(
        &load("user_contact.json")["b"],
        &["c", "chain_id", "genesis_hash"],
        "user_contact.b",
    );
    expect_keys(
        &load("user_transfer.json")["b"],
        &["n", "v", "t", "m", "l"],
        "user_transfer.b",
    );
    expect_keys(
        &load("account_id_code.json")["b"],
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
        "sign_request.json",
        "sign_response.json",
        "user_contact.json",
        "user_transfer.json",
        "account_id_code.json",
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
    for name in ["user_transfer.json", "account_id_code.json"] {
        expect_account_id(&load(name)["b"], "n", name);
    }
    let contact = load("user_contact.json");
    assert_eq!(contact["b"]["chain_id"], "citizenchain-cn");
    expect_account_id(&contact["b"], "genesis_hash", "user_contact.json");
}

/// 签名样例必须引用已登记动作。 / The signing fixture must reference a registered action.
#[test]
fn sign_request_fixture_action_is_registered() {
    let env = load("sign_request.json");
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
