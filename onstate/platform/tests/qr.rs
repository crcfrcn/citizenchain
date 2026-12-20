//! 验证固定账户码的规范字段、账户文本及临时字段拒绝。 / Verify the rejection of the standard fields, account text and temporary fields of the fixed account code.

use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

const ACCOUNT_ID: &str = "0x1111111111111111111111111111111111111111111111111111111111111111";

fn account_id_code_json() -> String {
    serde_json::json!({
        "p": QR_V1,
        "k": QrKind::AccountIdCode.code(),
        "b": { "n": ACCOUNT_ID }
    })
    .to_string()
}

#[test]
fn account_id_code_parser_returns_canonical_account_id() {
    let account_id = parse_account_id_code(&account_id_code_json()).expect("完整账户码应通过");
    assert_eq!(account_id, ACCOUNT_ID);
}

#[test]
fn account_id_code_parser_rejects_aliases_extra_and_temporary_fields() {
    // 字段别名。 / Field alias.
    let mut alias: serde_json::Value =
        serde_json::from_str(&account_id_code_json()).expect("测试 JSON");
    let body = alias["b"].as_object_mut().expect("测试 body");
    let account_id = body.remove("n").expect("测试账户");
    body.insert("account".into(), account_id);
    assert!(parse_account_id_code(&alias.to_string()).is_err());

    // 固定码不得带时效字段。 / The fixed code must not have a time limit field.
    let mut temporary: serde_json::Value =
        serde_json::from_str(&account_id_code_json()).expect("测试 JSON");
    temporary["i"] = serde_json::json!("forbidden");
    assert!(parse_account_id_code(&temporary.to_string()).is_err());

    // 钱包码只声明账户,不得夹带身份字段。 / The wallet code only declares the account and must not be in the identity field.
    let mut extra: serde_json::Value =
        serde_json::from_str(&account_id_code_json()).expect("测试 JSON");
    extra["b"]["display_name"] = serde_json::json!("测试管理员");
    assert!(parse_account_id_code(&extra.to_string()).is_err());

    let mut with_cid: serde_json::Value =
        serde_json::from_str(&account_id_code_json()).expect("测试 JSON");
    with_cid["b"]["cid_number"] = serde_json::json!("CN001-CTZN-000000001-2026");
    assert!(parse_account_id_code(&with_cid.to_string()).is_err());
}

#[test]
fn account_id_code_parser_rejects_noncanonical_account_id() {
    // CC58 不是授权主键,钱包码只收 account_id。 / CC58 is not an authorized primary key, and the wallet code only accepts account_id.
    let cc58_address =
        crate::crypto::pubkey::account_id_to_cc58(ACCOUNT_ID).expect("测试账户可转 CC58");
    let mut as_cc58: serde_json::Value =
        serde_json::from_str(&account_id_code_json()).expect("测试 JSON");
    as_cc58["b"]["n"] = serde_json::json!(cc58_address);
    assert!(parse_account_id_code(&as_cc58.to_string()).is_err());

    // 大写 hex、缺 0x、首尾空格全部拒绝。 / All capital hex, missing 0x, and the first and last spaces are all rejected.
    for bad in [
        ACCOUNT_ID.to_uppercase(),
        ACCOUNT_ID.trim_start_matches("0x").to_string(),
        format!(" {ACCOUNT_ID}"),
    ] {
        let mut value: serde_json::Value =
            serde_json::from_str(&account_id_code_json()).expect("测试 JSON");
        value["b"]["n"] = serde_json::json!(bad);
        assert!(parse_account_id_code(&value.to_string()).is_err());
    }
}

#[test]
fn account_id_code_parser_rejects_legacy_chat_node_pairing_payload() {
    // k=5 已从已废止的 chat_node_pairing 回收给钱包码;旧载荷靠 body 字段集拒绝。 / K=5 has been recycled from the abandoned chat_node_pairing to the wallet code; the old load is rejected by the body field set.
    let legacy = serde_json::json!({
        "p": QR_V1,
        "k": 5,
        "b": {
            "node_peer_id": "12D3Koo",
            "node_multiaddr": "/ip4/1.2.3.4/tcp/30333",
            "endpoint_kind": "ip4"
        }
    })
    .to_string();
    assert!(parse_account_id_code(&legacy).is_err());
}

#[test]
fn account_id_code_parser_rejects_other_kinds() {
    for kind in [
        QrKind::SignRequest.code(),
        QrKind::SignResponse.code(),
        QrKind::UserContact.code(),
        QrKind::UserTransfer.code(),
    ] {
        let mut value: serde_json::Value =
            serde_json::from_str(&account_id_code_json()).expect("测试 JSON");
        value["k"] = serde_json::json!(kind);
        assert!(parse_account_id_code(&value.to_string()).is_err());
    }
}

#[test]
fn login_request_always_targets_account_id_code_account() {
    let body = login_request_body("onstate", ACCOUNT_ID).expect("规范账户应生成登录请求");
    assert_eq!(
        b64_to_prefixed_hex(&body.account_id, 32, "b.u").expect("b.u 应可解码"),
        ACCOUNT_ID
    );
}

#[test]
fn login_signatures_verify_only_for_their_requested_application() {
    use sp_core::{Pair, sr25519};
    let pair = sr25519::Pair::from_seed(&[23; 32]);
    let account = format!("0x{}", hex::encode(pair.public().0));
    let systems = ["onstate", crate::PERSONAL_APPLICATION_ORIGIN, crate::PRIVATE_APPLICATION_ORIGIN];
    let message = |system| build_signature_message(
        QrKind::SignResponse, "login-origin-regression", Some(system), Some(1_900_000_300), &account,
    );
    for system in systems {
        let request = login_request_body(system, &account).unwrap();
        let payload = URL_SAFE_NO_PAD.decode(request.payload).unwrap();
        assert_eq!(payload, system.as_bytes());
        let signature = format!("0x{}", hex::encode(pair.sign(message(system).as_bytes()).0));
        for audience in systems {
            assert_eq!(
                crate::authentication::login::verify_admin_signature_bytes(
                    &account, message(audience).as_bytes(), &signature,
                ),
                audience == system,
            );
        }
    }
}

#[test]
fn sign_response_parses_paired_current_account_handover_signature() {
    let current_account = [0x22u8; 32];
    let current_account_signature = [0x33u8; 64];
    let raw = serde_json::json!({
        "p": QR_V1,
        "k": QrKind::SignResponse.code(),
        "i": "citizen-rebind-response-1",
        "e": 1_800_000_000i64,
        "b": {
            "u": URL_SAFE_NO_PAD.encode([0x11u8; 32]),
            "s": URL_SAFE_NO_PAD.encode([0x44u8; 64]),
            "o": URL_SAFE_NO_PAD.encode(current_account),
            "r": URL_SAFE_NO_PAD.encode(current_account_signature),
        }
    })
    .to_string();
    let parsed = parse_sign_response(raw.as_str()).expect("双签响应应通过");
    let current_account_hex = format!("0x{}", hex::encode(current_account));
    let current_account_signature_hex = format!("0x{}", hex::encode(current_account_signature));
    assert_eq!(
        parsed.body.current_account_id.as_deref(),
        Some(current_account_hex.as_str())
    );
    assert_eq!(
        parsed.body.current_account_signature.as_deref(),
        Some(current_account_signature_hex.as_str())
    );

    let mut missing_current_account_signature: serde_json::Value =
        serde_json::from_str(raw.as_str()).expect("测试 JSON");
    missing_current_account_signature["b"]
        .as_object_mut()
        .expect("测试 body")
        .remove("r");
    assert!(parse_sign_response(missing_current_account_signature.to_string().as_str()).is_err());
}

#[test]
fn domain_sign_request_carries_the_named_wallet_and_full_authorization() {
    let mut authorization = vec![0xaau8; 32];
    authorization.extend_from_slice(b"\x68CN220-CTZN2-198805200-2026");
    authorization.extend_from_slice(&[0x11u8; 32]);
    authorization.extend_from_slice(&[0x22u8; 32]);
    authorization.extend_from_slice(&[0x33u8; 32]);
    authorization.extend_from_slice(&0u64.to_le_bytes());
    authorization.extend_from_slice(&1_800_000_000u64.to_le_bytes());
    let signer = format!("0x{}", "22".repeat(32));
    let json = build_sign_request_bytes(
        "citizen-occupy-req-1",
        1_799_999_900,
        1_800_000_000,
        &signer,
        &authorization,
        action_occupy(),
    )
    .expect("域签名请求应生成");
    let value: serde_json::Value = serde_json::from_str(&json).expect("生成的应是合法 JSON");
    assert_eq!(value["p"], QR_V1);
    assert_eq!(value["k"], 1);
    assert_eq!(value["b"]["u"], URL_SAFE_NO_PAD.encode([0x22u8; 32]));
    assert_eq!(
        value["b"]["a"].as_u64().expect("动作码"),
        u64::from(action_occupy())
    );
    let encoded_payload = value["b"]["d"].as_str().expect("b.d 应是字符串");
    assert_eq!(
        URL_SAFE_NO_PAD
            .decode(encoded_payload)
            .expect("b.d 应可解码"),
        authorization,
    );
}

#[test]
fn occupy_and_rebind_actions_are_distinct_registered_codes() {
    assert_ne!(action_occupy(), action_rebind());
    assert_eq!(action_occupy(), 10);
    assert_eq!(action_rebind(), 11);
}

#[tokio::test]
async fn login_rejects_bad_account_qr_before_chain_or_database_access() {
    use axum::{
        body::{to_bytes, Body},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;
    let app = crate::build_routes(crate::AppState {
        db: crate::Db::empty_for_route_test(),
        rate_limiter: std::sync::Arc::new(crate::LocalRateLimiter::new()),
        modules: std::sync::Arc::new(crate::modules::ModuleCatalog::new(None)),
    });
    for raw in ["{}", "not-json"] {
        let response = app.clone().oneshot(Request::builder().method("POST")
            .uri("/api/admin/auth/qr/sign-request").header("content-type","application/json")
            .body(Body::from(serde_json::json!({"identityQr":raw,"origin":crate::platform_url(),"sessionId":"qr-test-session"}).to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert!(body.get("data").is_none());
    }
}

#[test]
fn qr_transport_uses_the_shared_host_core() {
    use qr_protocol::transport::{Decoder,Encoder,MAX_MESSAGE_BYTES};
    let original="完整机构签名请求".repeat(800);
    let mut encoder=Encoder::new(&original).unwrap();
    let mut decoder=Decoder::default();let mut complete=None;
    for _ in 0..1000 {
        let frame=encoder.next_frame().unwrap();assert!(frame.len()<=2048);
        let result=decoder.receive(&frame).unwrap();
        if result.text.is_some(){complete=result.text;break}
    }
    assert_eq!(complete,Some(original));
    assert!(Encoder::new(&"x".repeat(MAX_MESSAGE_BYTES+1)).is_err());
}
