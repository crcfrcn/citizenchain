//! 迁入所属业务包的真实协议与签名回归。 / Real protocol and signature regressions migrated with their business owner.
use super::*;
use crate::transaction::sign;
fn request(account: H256) -> Prepared {
    let call = runtime::RuntimeCall::CrossChain(crosschain::Call::send {
        destination: H256::repeat_byte(2),
        asset_origin: H256::repeat_byte(1),
        recipient: AccountId32::new([3; 32]),
        amount: 1000,
        expires_at: 9000,
    });
    let m = runtime::transaction::build_signing_material_from_call(
        call.clone(),
        H256::repeat_byte(1),
        0,
        1,
        1,
    );
    Prepared {
        genesis: H256::repeat_byte(1),
        account,
        nonce: 0,
        spec_version: 1,
        transaction_version: 1,
        call_hex: format!("0x{}", hex::encode(call.encode())),
        review: review(&call).unwrap(),
        payload_hex: format!("0x{}", hex::encode(&m.payload)),
        signing_message: format!(
            "0x{}",
            hex::encode(m.signing_message(account.as_fixed_bytes()))
        ),
        fee: "10".into(),
        pq_registered: false,
    }
}
#[test]
fn signed_material_binds_chain_account_call_and_versions() {
    let pair = sp_core::sr25519::Pair::from_seed(&[7; 32]);
    let mut req = request(pair.public().0.into());
    let signature = runtime::transaction::sign_material_with_pair(&material(&req).unwrap(), &pair);
    let wire = format!("0x{}", hex::encode(signature.0));
    assert!(assemble(&req, &wire).is_ok());
    req.genesis = H256::repeat_byte(9);
    assert!(assemble(&req, &wire).is_err());
    req.genesis = H256::repeat_byte(1);
    req.review["amount"] = json!("1001");
    assert!(assemble(&req, &wire).is_err());
}
#[test]
fn pq_and_sr_use_existing_verified_assembler() {
    let child = [4; 32];
    let public = runtime::transaction::mldsa::public_key(&child);
    let req = request(runtime::transaction::mldsa::account_id(&public).into());
    let m = material(&req).unwrap();
    let (public, sig) = runtime::transaction::mldsa::sign_with_public(
        &child,
        &m.signing_message(req.account.as_fixed_bytes()),
    )
    .unwrap();
    let wire = format!(
        "0x{}",
        hex::encode(runtime::transaction::mldsa::encode_pq_signature(&public, &sig))
    );
    assert!(assemble(&req, &wire).is_ok());
}
#[test]
fn local_expiry_never_authorizes_a_refund() {
    assert_eq!(
        pending_state(None, None, 100, 100, 200, 1000),
        "AwaitingPeerFinality"
    );
    assert_eq!(
        pending_state(None, None, 300, 100, 200, 1000),
        "AwaitingExpiryProof"
    );
    assert_eq!(
        pending_state(None, None, 300, 300, 200, 1000),
        "RefundReady"
    );
    assert_eq!(
        pending_state(Some(&Receipt::Success), None, 300, 300, 200, 1000),
        "AwaitingSettlement"
    );
}
#[test]
fn offline_sign_command_reads_only_matching_existing_key_files() {
    let directory = std::env::temp_dir().join(format!(
        "citizenchain-offline-sign-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let key = directory.join("account.key");
    let seed = [7u8; 32];
    let pair = sp_core::sr25519::Pair::from_seed(&seed);
    let sr = request(pair.public().0.into());
    std::fs::write(&key, format!("0x{}", hex::encode(seed))).unwrap();
    let signature = sign(&sr, "sr25519", &key).unwrap();
    assert!(assemble(&sr, &signature).is_ok());
    let public = runtime::transaction::mldsa::public_key(&seed);
    let pq = request(runtime::transaction::mldsa::account_id(&public).into());
    let signature = sign(&pq, "mldsa65", &key).unwrap();
    assert!(assemble(&pq, &signature).is_ok());
    std::fs::write(&key, "invalid-key").unwrap();
    assert!(sign(&sr, "sr25519", &key).is_err());
    assert!(sign(&pq, "mldsa65", &key).is_err());
    std::fs::remove_dir_all(directory).unwrap();
}
