//! 用真实SDK编码、签名和独立金标验证同钱包兑换请求。 / Verify same-wallet swap requests with real SDK encoding, signatures, and independent golden vectors.
use super::*;
use crate::transaction::{assemble, decode_request, material, validate_snapshot, Prepared};
use codec::Encode;
use sp_core::Pair;

fn request(who: H256) -> Prepared {
    let call = runtime::RuntimeCall::AssetConversion(Call::swap_exact_tokens_for_tokens {
        path: vec![
            Box::new(ExchangeAsset::Native),
            Box::new(ExchangeAsset::WithId(42)),
        ],
        amount_in: 10_000,
        amount_out_min: 1,
        send_to: AccountId32::new(*who.as_fixed_bytes()),
        keep_alive: true,
    });
    let genesis = H256::repeat_byte(1);
    let m = runtime::transaction::build_signing_material_from_call(call.clone(), genesis, 0, 1, 1);
    Prepared {
        genesis,
        account: who,
        nonce: 0,
        spec_version: 1,
        transaction_version: 1,
        call_hex: format!("0x{}", hex::encode(call.encode())),
        review: review(&call).unwrap(),
        payload_hex: format!("0x{}", hex::encode(&m.payload)),
        signing_message: format!("0x{}", hex::encode(m.signing_message(who.as_fixed_bytes()))),
        fee: "0".into(),
        pq_registered: false,
    }
}
#[test]
fn same_wallet_signatures_bind_assets_limits_chain_and_fee_snapshot() {
    let pair = sp_core::sr25519::Pair::from_seed(&[71; 32]);
    let mut req = request(pair.public().0.into());
    let signed = runtime::transaction::sign_material_with_pair(&material(&req).unwrap(), &pair);
    let wire = format!("0x{}", hex::encode(signed.0));
    assert!(assemble(&req, &wire).is_ok());
    assert!(validate_snapshot(&req, req.genesis, 0, (1, 1), 0).is_ok());
    assert!(validate_snapshot(&req, H256::repeat_byte(2), 0, (1, 1), 0).is_err());
    assert!(validate_snapshot(&req, req.genesis, 1, (1, 1), 0).is_err());
    assert!(validate_snapshot(&req, req.genesis, 0, (1, 2), 0).is_err());
    assert!(validate_snapshot(&req, req.genesis, 0, (1, 1), 10).is_err());
    req.review["limit"] = json!("0");
    assert!(decode_request(&req).is_err());
}
#[test]
fn wallet_and_route_bypass_cannot_be_signed_as_a_swap() {
    let pair = sp_core::sr25519::Pair::from_seed(&[72; 32]);
    let mut req = request(pair.public().0.into());
    req.account = H256::repeat_byte(9);
    assert!(decode_request(&req).is_err());
    let call = runtime::RuntimeCall::AssetConversion(Call::swap_exact_tokens_for_tokens {
        path: vec![
            Box::new(ExchangeAsset::WithId(1)),
            Box::new(ExchangeAsset::WithId(2)),
        ],
        amount_in: 1,
        amount_out_min: 1,
        send_to: AccountId32::new([9; 32]),
        keep_alive: true,
    });
    assert!(review(&call).is_err());
}
#[test]
fn upstream_exchange_encoding_matches_the_existing_independent_golden() {
    let req = request(H256::repeat_byte(0xab));
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../runtime/primitives/tests/fixtures/call.json"
    ))
    .unwrap();
    let row = fixture["exchange"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "swap_exact_tokens_for_tokens")
        .unwrap();
    assert_eq!(
        req.call_hex,
        row["expected_call_data_hex"].as_str().unwrap()
    );
}
#[test]
fn crosschain_recipient_enforces_destination_cc58_prefix() {
    use sp_core::crypto::Cc58Codec;
    let who = AccountId32::new([12; 32]);
    for entry in cc58::REGISTRY.iter().take(8) {
        let prefix = entry.properties.cc58_format;
        let address = who.to_cc58check_with_version(prefix.into());
        assert_eq!(
            nodeclient::signing::resolve_recipient_for_chain(&address, || Ok(prefix), |_, _| panic!("CC58无需RPC"))
                .unwrap(),
            [12; 32]
        );
        assert!(
            nodeclient::signing::resolve_recipient_for_chain(&address, || Ok(prefix ^ 1), |_, _| panic!("错误前缀无需RPC"))
                .is_err()
        );
    }
}

/// SDK真实编码对齐离线审阅的独立字节向量；不依赖钱包仓库或增加协议字段。 / SDK encoding matches independent offline-review vectors without depending on the wallet repository or adding protocol fields.
#[test]
fn offline_review_call_vectors_match_real_sdk_encoding() {
    let receiver = AccountId32::new([0xab; 32]);
    let calls = [
        runtime::RuntimeCall::CrossChain(crosschain::Call::send {
            destination: H256::repeat_byte(0xbb),
            asset_origin: "18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd"
                .parse()
                .unwrap(),
            recipient: receiver.clone(),
            amount: 100_000,
            expires_at: 1_900_000_000_000,
        }),
        runtime::RuntimeCall::CrossChain(crosschain::Call::transfer_foreign {
            asset_origin: H256::repeat_byte(0xcc),
            to: receiver.clone(),
            amount: 1_000_000_000_000_000_000_000,
        }),
        runtime::RuntimeCall::AssetConversion(Call::swap_exact_tokens_for_tokens {
            path: vec![
                Box::new(ExchangeAsset::Native),
                Box::new(ExchangeAsset::WithId(42)),
            ],
            amount_in: 10_000,
            amount_out_min: 1,
            send_to: receiver.clone(),
            keep_alive: true,
        }),
        runtime::RuntimeCall::AssetConversion(Call::swap_tokens_for_exact_tokens {
            path: vec![
                Box::new(ExchangeAsset::WithId(42)),
                Box::new(ExchangeAsset::Native),
            ],
            amount_out: 1_000,
            amount_in_max: 10_000,
            send_to: receiver,
            keep_alive: true,
        }),
    ];
    let expected = [
        "0x1c02bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24ddababababababababababababababababababababababababababababababababa08601000000000000000000000000000038d360ba010000",
        "0x1c06ccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccabababababababababababababababababababababababababababababababab0000a0dec5adc9353600000000000000",
        "0x1d030800012a0000001027000000000000000000000000000001000000000000000000000000000000abababababababababababababababababababababababababababababababab01",
        "0x1d0408012a00000000e803000000000000000000000000000010270000000000000000000000000000abababababababababababababababababababababababababababababababab01",
    ];
    for (call, golden) in calls.into_iter().zip(expected) {
        assert_eq!(format!("0x{}", hex::encode(call.encode())), golden);
    }
}
