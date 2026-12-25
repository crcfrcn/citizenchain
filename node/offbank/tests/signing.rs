//! 验证清算登记、注销和更新调用布局及输入边界。

use crate::commands::build_register_call_data;
use crate::commands::build_unregister_call_data;
use crate::commands::build_update_endpoint_call_data;
use crate::commands::parse_signer_public_key;
use codec::{DecodeAll, Encode};

fn registration() -> super::VerifiedRegistration {
    super::VerifiedRegistration {
        amount: offbank::solvency::MIN_CAPITAL,
        expected: [7; 32],
        expires_at: 600,
        approvals: vec![],
    }
}

#[test]
fn register_call_data_starts_with_pallet_and_call() {
    let cd = build_register_call_data(
        "AH001-SCB0V-123456789-2026",
        "ROLE_A",
        "12D3KooWAbcDef0123456789012345678901234567890123456",
        "rpc.example.com",
        9944,
        &registration(),
    )
    .unwrap();
    assert_eq!(cd[0], 19);
    assert_eq!(cd[1], 7);
    assert!(matches!(
        runtime::RuntimeCall::decode_all(&mut cd.as_slice()).unwrap(),
        runtime::RuntimeCall::Offbank(offbank::Call::register_offbank {
            rpc_port: 9944,
            amount: 100_000_000,
            ..
        })
    ));
}

#[test]
fn register_call_rejects_empty_cid() {
    let err = build_register_call_data(
        "",
        "ROLE_A",
        "12D3KooWaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "x.com",
        9944,
        &registration(),
    )
    .unwrap_err();
    assert!(err.contains("actor_cid_number"));
}

#[test]
fn offbank_port_boundaries_apply_to_registration_and_updates() {
    let cid = "AH001-SCB0V-123456789-2026";
    for port in [0, 80, 442, 443, 444, 1023, 1024, 8443, u16::MAX] {
        let allowed = matches!(port, 443 | 1024..=65535);
        let registered = build_register_call_data(
            cid, "ROLE_A", "12D3KooWaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "offbank.example", port, &registration(),
        );
        let updated = build_update_endpoint_call_data(cid, "ROLE_A", "offbank.example", port);
        assert_eq!(registered.is_ok(), allowed, "register {port}");
        assert_eq!(updated.is_ok(), allowed, "update {port}");
    }
}

#[test]
fn register_call_rejects_low_port() {
    let err = build_register_call_data(
        "S",
        "ROLE_A",
        "12D3KooWaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "x.com",
        80,
        &registration(),
    )
    .unwrap_err();
    assert!(err.contains("rpc_port"));
}

#[test]
fn all_offbank_calls_decode_as_actual_runtime_calls_with_the_selected_role() {
    let cid = "AH001-SCB0V-123456789-2026";
    for role in ["ROLE_A", "ROLE_B"] {
        let register = build_register_call_data(
            cid,
            role,
            "12D3KooWAbcDef0123456789012345678901234567890123456",
            "rpc.example.com",
            9944,
            &registration(),
        )
        .unwrap();
        let expected = runtime::RuntimeCall::Offbank(offbank::pallet::Call::register_offbank {
            actor_cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
            actor_role_code: role.as_bytes().to_vec().try_into().unwrap(),
            peer_id: b"12D3KooWAbcDef0123456789012345678901234567890123456"
                .to_vec()
                .try_into()
                .unwrap(),
            rpc_domain: b"rpc.example.com".to_vec().try_into().unwrap(),
            rpc_port: 9944,
            amount: offbank::solvency::MIN_CAPITAL,
            expected: [7; 32],
            expires_at: 600,
            approvals: vec![],
        });
        assert_eq!(register, expected.encode());
        assert!(
            matches!(runtime::RuntimeCall::decode_all(&mut register.as_slice()).unwrap(),runtime::RuntimeCall::Offbank(offbank::pallet::Call::register_offbank{actor_role_code,..}) if actor_role_code.as_slice()==role.as_bytes())
        );
        let update = build_update_endpoint_call_data(cid, role, "new.example.com", 9443).unwrap();
        assert_eq!(&update[..2], &[19, 8]);
        assert!(
            matches!(runtime::RuntimeCall::decode_all(&mut update.as_slice()).unwrap(),runtime::RuntimeCall::Offbank(offbank::pallet::Call::update_offbank{actor_cid_number,actor_role_code,new_domain,new_port}) if actor_cid_number.as_slice()==cid.as_bytes()&&actor_role_code.as_slice()==role.as_bytes()&&new_domain.as_slice()==b"new.example.com"&&new_port==9443)
        );
        let unregister = build_unregister_call_data(cid, role, &registration()).unwrap();
        assert_eq!(&unregister[..2], &[19, 9]);
        // 两参数旧注销缺少资金与联署，不能被当前 Runtime 受理。
        let old = ([19u8, 9], cid.as_bytes(), role.as_bytes()).encode();
        assert!(runtime::RuntimeCall::decode_all(&mut old.as_slice()).is_err());
        assert!(
            matches!(runtime::RuntimeCall::decode_all(&mut unregister.as_slice()).unwrap(),runtime::RuntimeCall::Offbank(offbank::pallet::Call::unregister_offbank{actor_cid_number,actor_role_code,amount:100_000_000,expected:_,expires_at:600,approvals:_}) if actor_cid_number.as_slice()==cid.as_bytes()&&actor_role_code.as_slice()==role.as_bytes())
        );
    }
}

#[test]
fn offbank_calls_reject_missing_noncanonical_and_overlong_role_instead_of_defaulting() {
    let cid = "AH001-SCB0V-123456789-2026";
    for role in [
        "".to_string(),
        " ROLE_A".into(),
        "ROLE_A ".into(),
        "A".repeat(1024),
    ] {
        assert!(
            build_register_call_data(cid, &role, "peer", "rpc.example.com", 9944, &registration())
                .unwrap_err()
                .contains("actor_role_code")
        );
        assert!(
            build_update_endpoint_call_data(cid, &role, "rpc.example.com", 9944)
                .unwrap_err()
                .contains("actor_role_code")
        );
        assert!(
            build_unregister_call_data(cid, &role, &registration())
                .unwrap_err()
                .contains("actor_role_code")
        );
    }
}

#[test]
fn signer_public_key_uses_prefixed_lowercase_hex() {
    let public_key = "0xaabbccddeeff00112233445566778899aabbccddeeff00112233445566778899";
    let (clean, bytes) = parse_signer_public_key(public_key).unwrap();
    assert_eq!(clean.len(), 66);
    assert_eq!(clean, public_key);
    assert_eq!(bytes.len(), 32);
    assert!(
        parse_signer_public_key(
            "0xAABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899"
        )
        .is_err()
    );
}

#[test]
fn signer_public_key_rejects_bad_length() {
    assert!(parse_signer_public_key("0x").is_err());
    assert!(parse_signer_public_key("xyz").is_err());
}

#[test]
#[ignore = "本轮独立 PostgreSQL 19 账本"]
fn workbench_report_reads_existing_database_only(){
    crate::ledger::tests::isolated(|store,ledger|{
        crate::ledger::tests::deposit(ledger,125);
        let cid=std::str::from_utf8(&ledger.offbank).unwrap();
        let head=crate::ledger::tests::head(1);
        let page=|view,expected| onpsql::institution::offbank_report(store,cid,[11;32],head.hash.as_bytes(),0,1,expected,100000125,view,None);
        assert_eq!(page("accounts",125).unwrap()["rows"][0][1],"125");
        assert_eq!(page("entries",125).unwrap()["rows"][0][3],"充值");
        assert_eq!(page("audit",125).unwrap()["matched"],true);
        assert_eq!(page("audit",126).unwrap()["matched"],false);
        assert_eq!(page("settlements",125).unwrap()["rows"],serde_json::json!([]));
        assert!(page("keys",125).is_err());
        assert!(onpsql::institution::offbank_report(store,cid,[12;32],head.hash.as_bytes(),0,1,125,100000125,"accounts",None).is_err());
        assert_eq!(ledger.total(head).unwrap(),125);
    });
}

#[test]
fn offbank_registration_quote_reuses_chain_fee_in_fen() {
    assert_eq!(super::quote_offbank_registration("100000000".into()).unwrap(), "100000");
    assert_eq!(super::quote_offbank_registration("100000500".into()).unwrap(), "100001");
    assert_eq!(super::quote_offbank_registration("1".into()).unwrap(), "10");
    assert!(super::quote_offbank_registration("1.50".into()).is_err());
    assert!(super::quote_offbank_registration("-1".into()).is_err());
}
