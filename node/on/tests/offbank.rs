//! 清算行工作台和桌面管理共用的账务边界。
use super::*;

fn payment_fixture() -> Payment {
    Payment {
        quote: Value::Null,
        call: vec![1, 2, 3],
        account: "wallet".into(),
        registration: [7; 32],
    }
}

#[test]
fn approval_is_bound_to_every_original_field() {
    let pending = Pending {
        expires: 120,
        owner: "session".into(),
        id: "original".into(),
        payment: payment_fixture(),
        nonce: 4,
        payload_hash: "payload".into(),
        signing_hash: "signing".into(),
    };
    let mut signed = SignedCall {
        request_id: "original".into(),
        expected_payload_hash: "payload".into(),
        sign_nonce: 4,
        sign_block_number: 0,
        response_json: String::new(),
    };
    let matches =
        |payment: &Payment, signed: &SignedCall| pending.matches(payment, signed, "session", 119);
    let mut p = payment_fixture();
    assert!(matches(&p, &signed));
    assert!(!pending.matches(&p, &signed, "another", 119));
    assert!(!pending.matches(&p, &signed, "session", 120));
    p.registration = [8; 32];
    assert!(!matches(&p, &signed));
    p = payment_fixture();
    p.call.push(4);
    assert!(!matches(&p, &signed));
    p = payment_fixture();
    p.account = "another".into();
    assert!(!matches(&p, &signed));
    p = payment_fixture();
    signed.sign_nonce += 1;
    assert!(!matches(&p, &signed));
    signed.sign_nonce = 4;
    signed.sign_block_number = 1;
    assert!(!matches(&p, &signed));
    signed.sign_block_number = 0;
    signed.expected_payload_hash.clear();
    assert!(!matches(&p, &signed));
    signed.expected_payload_hash = "payload".into();
    signed.request_id.clear();
    assert!(!matches(&p, &signed));
}

#[test]
fn recipient_accepts_only_current_network_and_canonical_address() {
    use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
    let account = AccountId32::new([0x11; 32]);
    let address = account
        .to_cc58check_with_version(Cc58AddressFormat::custom(genesis::core_const::CC58_FORMAT));
    assert_eq!(recipient(&address), Ok([0x11; 32]));
    assert!(recipient(&format!(" {address}")).is_err());
    assert!(recipient(&account.to_cc58check_with_version(Cc58AddressFormat::custom(42))).is_err());
    assert!(recipient("0x11").is_err());
}

#[test]
fn lookup_reads_only_finalized_blocks_and_never_submits() {
    fn rpc(method: &str, _: Value) -> Result<Value, String> {
        match method {
            "chain_getFinalizedHead" | "chain_getBlockHash" => Ok(json!(wire([2; 32]))),
            "chain_getHeader" => Ok(json!({"number":"0x10"})),
            "chain_getBlock" => Ok(json!({"block":{"extrinsics":[]}})),
            _ => panic!("查单不允许调用 {method}"),
        }
    }
    assert_eq!(result(rpc, None, 0).unwrap(), json!({"cursor":16}));
    assert_eq!(
        result(rpc, Some(wire([9; 32])), 2).unwrap(),
        json!({"cursor":10,"state":"pending"})
    );
    assert!(result(rpc, Some(wire([9; 32])), 17).is_err());
    assert!(result(rpc, Some("not-a-hash".into()), 0).is_err());
}

#[test]
fn invalid_settlement_cannot_be_used_as_evidence() {
    assert!(Execution::verify(H256::zero(), &[], &[]).is_err());
    assert!(Execution::verify(H256::zero(), &[0, 1, 2], &[]).is_err());
    assert!(!verify(&AccountId32::new([0; 32]), b"batch", &[]));
}
