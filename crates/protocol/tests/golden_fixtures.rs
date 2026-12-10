//! 验证各码型唯一黄金样例、字段集合及节点部署意图往返。 / Verify the unique golden sample, field collection and node deployment intention of each code type round trip.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// 节点部署为独立链下批准，固定身份与签名域不会误入发布或链交易。 / Node deployment uses independent off-chain approval; its fixed identity and signing domain cannot be mistaken for publication approval or a chain transaction.
#[test]
fn node_deploy_intent_round_trip_and_rejects_cross_target_or_suffix() {
    use qr_protocol::{
        decode_node_deploy_intent, encode_node_deploy_intent, node_deploy_signing_preimage,
        NodeDeployIntent, NodeDeployKind, NODE_DEPLOY_SIGNING_DOMAIN,
    };
    let intent = NodeDeployIntent {
        kind: NodeDeployKind::Authority,
        node_id: "node-01".into(),
        server_ip: "192.0.2.10".into(),
        platform: "arm64".into(),
        version: "1.0.0".into(),
        artifact_sha256: [0x22; 32],
        task_id: "123456789".into(),
        expires_at: 1_800_000_000,
        nonce: [0x33; 32],
    };
    let encoded = encode_node_deploy_intent(&intent).expect("准确节点批准可编码");
    assert_eq!(encoded.len(), 126);
    // 五种码型中的签名请求同时作为Swift、Dart与Rust的节点格式2公开金标。 / Signing requests across the five code types also serve as public node-format-2 golden vectors for Swift, Dart, and Rust.
    use base64::Engine as _;
    let sample = load("sign_request.json");
    let expected = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(sample["b"]["d"].as_str().expect("公开签名载荷存在"))
        .expect("规范base64url");
    assert_eq!(sample["b"]["a"], 16);
    assert_eq!(encoded, expected);
    assert_eq!(decode_node_deploy_intent(&encoded).expect("可回读"), intent);
    let preimage = node_deploy_signing_preimage(&encoded).expect("可构造独立签名域");
    assert!(preimage.starts_with(NODE_DEPLOY_SIGNING_DOMAIN));
    assert_eq!(
        &preimage[NODE_DEPLOY_SIGNING_DOMAIN.len()..],
        encoded.as_slice()
    );
    let mut suffix = encoded.clone();
    suffix.push(0);
    assert!(decode_node_deploy_intent(&suffix).is_err());
    let mut wrong_kind = encoded.clone();
    wrong_kind[1 + b"citizenchain".len()] = 3;
    assert!(decode_node_deploy_intent(&wrong_kind).is_err());
    let mut wrong_product = encoded.clone();
    wrong_product[1] = b'x';
    assert!(decode_node_deploy_intent(&wrong_product).is_err());
    let mut legacy = encoded.clone();
    legacy[0] = 1;
    assert!(decode_node_deploy_intent(&legacy).is_err());
    for length in 0..encoded.len() {
        assert!(decode_node_deploy_intent(&encoded[..length]).is_err());
    }
    for version in [
        "1:2.0-1".to_string(),
        "1.0.0-beta".to_string(),
        "安装包版本".to_string(),
        "v".repeat(255),
    ] {
        let mut valid = intent.clone();
        valid.version = version;
        assert_eq!(
            decode_node_deploy_intent(
                &encode_node_deploy_intent(&valid).expect("实际包版本可编码")
            )
            .expect("可解码"),
            valid
        );
    }
    for version in [String::new(), "1.0\n".to_string(), "v".repeat(256)] {
        let mut invalid = intent.clone();
        invalid.version = version;
        assert!(encode_node_deploy_intent(&invalid).is_err());
    }
    let mut wrong_platform = intent.clone();
    wrong_platform.platform = "arm 64".into();
    assert!(encode_node_deploy_intent(&wrong_platform).is_err());
    let mut missing_challenge = intent.clone();
    missing_challenge.nonce = [0; 32];
    assert!(encode_node_deploy_intent(&missing_challenge).is_err());
    let mut wrong_ip = intent.clone();
    wrong_ip.server_ip = "192.0.2.11".into();
    assert_ne!(
        encode_node_deploy_intent(&wrong_ip).expect("另一目标也可编码"),
        encoded
    );
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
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

const ACCOUNT_ID_LEN: usize = 66; // "0x" + 64 hex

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

/// 五个 fixture 文件齐备,且 `p`/`k` 与文件名对应。 / Five fixture files are complete, and `p`/`k` corresponds to the file name.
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

/// 固定码(k=3/k=5)禁带 `i`/`e`;临时码(k=1/2/4)必带。 / Fixed code (k=3/k=5) is forbidden to bring `i`/`e`; temporary code (k=1/2/4) must be brought.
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

/// body 键集必须精确等于 spec 规定的单字母集合。 / The body key set must be exactly equal to the single letter set specified by spec.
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

/// 旧长字段一律不得复活(spec 铁律:遇旧字段必须报错)。 / Old long fields must not be revived (spec iron rule: errors must be reported when old fields are encountered).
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

/// 所有携带 `n` 的码型,其 `account_id` 必须是规范小写 `0x` + 64 hex。 / All code types carrying `n`, their `account_id` must be standardized lowercase `0x` + 64 hex.
#[test]
fn fixture_account_ids_are_canonical() {
    for name in ["user_transfer.json", "account_id_code.json"] {
        expect_account_id(&load(name)["b"], "n", name);
    }
    let contact = load("user_contact.json");
    assert_eq!(contact["b"]["chain_id"], "citizenchain-cn");
    expect_account_id(&contact["b"], "genesis_hash", "user_contact.json");
}

/// 签名请求 fixture 的动作码必须在 registry 在册。 / Every signing-request fixture's action code must be registered in the registry.
///
/// 否则签名端查不到中文动作名,按铁律必须红色拒签 —— 一个不可签的样例当金标是自欺。 / Otherwise the signer cannot find the Chinese action name and must reject signing with a red status; an unsignable sample is not a valid golden vector.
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
