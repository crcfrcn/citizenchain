#[test]
fn rejects_truncated_account_and_payment_ids() {
    assert!(super::parse_id("0x01").is_err());
    assert!(super::parse_id(&"01".repeat(32)).is_err());
    let account = [9; 32];
    assert_eq!(super::parse_id(&super::hex_id(&account)).unwrap(), account);
}

#[test]
fn only_registered_protocol_accounts_match_their_own_type() {
    use super::{matches_account, AccountType};
    use genesis::accounts::{AccountKind, RESERVED_NAME_CLEARING, RESERVED_NAME_PAY};
    let cid = b"GD018-SFGF0-201206100-2026";
    let clearing = AccountKind::InstitutionClearing { cid_number: cid }
        .derive(genesis::core_const::CC58_FORMAT);
    let pay = AccountKind::InstitutionPay { cid_number: cid }
        .derive(genesis::core_const::CC58_FORMAT);
    assert!(matches_account(AccountType::Clearing, cid, RESERVED_NAME_CLEARING, &clearing).unwrap());
    assert!(matches_account(AccountType::Pay, cid, RESERVED_NAME_PAY, &pay).unwrap());
    // 普通钱包、主账户和出款账户都不能充当结算来源。
    for (name, address) in [(b"wallet".as_slice(), [1; 32]), (RESERVED_NAME_PAY, pay),
        (genesis::accounts::RESERVED_NAME_MAIN, [2; 32])] {
        assert!(!matches_account(AccountType::Clearing, cid, name, &address).unwrap());
    }
    assert!(!matches_account(AccountType::Pay, cid, RESERVED_NAME_CLEARING, &clearing).unwrap());
    assert!(matches_account(AccountType::Clearing, cid, RESERVED_NAME_CLEARING, &pay).is_err());
    assert!(matches_account(AccountType::Pay, cid, RESERVED_NAME_PAY, &clearing).is_err());
}

#[test]
fn personal_approval_scope_requires_two_distinct_current_wallets() {
    use nodeon::chain_identity::PersonalWallets;
    let mut wallets = PersonalWallets { main: [1; 32], backups: None };
    assert!(super::bound_wallets(&wallets).is_err());
    wallets.backups = Some([[1; 32], [2; 32]]);
    assert!(super::bound_wallets(&wallets).is_err());
    wallets.backups = Some([[2; 32], [3; 32]]);
    let current = super::bound_wallets(&wallets).unwrap();
    let check = |ids: &[u8], len| {
        let mut approvals = citizenpay::PayoutApprovalsOf::<runtime::Runtime>::default();
        for id in ids {
            approvals.try_push(citizenpay::PayoutApproval {
                account_id: [*id; 32].into(),
                signature: vec![0; len].try_into().unwrap(),
            }).unwrap();
        }
        super::check_approvals(&current, &approvals).is_ok()
    };
    for pair in [[1, 2], [1, 3], [2, 3]] {
        assert!(check(&pair, 64));
    }
    assert!(!check(&[2], 64));
    assert!(!check(&[1, 1], 64));
    assert!(!check(&[1, 4], 64));
    assert!(!check(&[1, 2], 63));
}

#[test]
fn org_event_requires_exact_institution_person_and_encoding() {
    use codec::Encode;
    let mut bytes = (b"org".to_vec(), u128::MAX, b"member".to_vec(), 3u32).encode();
    assert_eq!(super::orgout_event_id(&bytes, "org", "member").unwrap(), u128::MAX);
    assert!(super::orgout_event_id(&bytes, "other", "member").is_err());
    assert!(super::orgout_event_id(&bytes, "org", "other").is_err());
    bytes.push(0);
    assert!(super::orgout_event_id(&bytes, "org", "member").is_err());
}

#[test]
fn execution_requires_a_matching_receipt_and_threshold() {
    let mut proposal = citizenpay::OrgPayoutRequest {
        payout: citizenpay::OrgPayout {
            source_account_id: [1; 32].into(), recipient_account_id: [2; 32].into(),
            amount: 500, max_fee: 10, valid_until_ms: 1000,
        },
        roster_hash: [3; 32], required: 2, signers: Default::default(), executed_at: None,
    };
    let row = citizenpay::OrgPayoutReceipt {
        source_account_id: [1; 32].into(),
        payout: citizenpay::PayoutReceipt {
            recipient_account_id: [2; 32].into(), amount: 500, fee: 10, block_number: 8,
        },
    };
    assert!(super::checked_receipt(&proposal, None).unwrap().is_none());
    assert!(super::checked_receipt(&proposal, Some(row.clone())).is_err());
    proposal.executed_at = Some(8);
    assert!(super::checked_receipt(&proposal, None).is_err());
    assert!(super::checked_receipt(&proposal, Some(row.clone())).is_err());
    for id in [1, 2] { proposal.signers.try_push(vec![id].try_into().unwrap()).unwrap(); }
    let actual = super::checked_receipt(&proposal, Some(row.clone())).unwrap().unwrap();
    assert_eq!(actual, serde_json::json!({"amount":"500","fee":"10","blockNumber":8}));
    for i in 0..5 {
        let mut bad = row.clone();
        match i {
            0 => bad.source_account_id = [4; 32].into(),
            1 => bad.payout.recipient_account_id = [4; 32].into(),
            2 => bad.payout.amount += 1,
            3 => bad.payout.fee += 1,
            _ => bad.payout.block_number += 1,
        }
        assert!(super::checked_receipt(&proposal, Some(bad)).is_err());
    }
}

#[test]
fn payout_inputs_reject_aliases_overflow_and_missing_approvals() {
    use serde_json::{from_value, json};
    let account = super::hex_id(&[1; 32]);
    assert!(from_value::<super::PayoutQuote>(json!({"recipient":account,"amount":500})).is_err());
    assert!(from_value::<super::PayoutPrepare>(json!({"payload":"0x","submitter":account})).is_err());
    assert!(from_value::<super::OrgoutPrepare>(json!({"op":"sign","proposal_id":"1"})).is_err());
    assert!(from_value::<super::OrgoutPrepare>(json!({"op":"sign","proposalId":"1","amount":"1"})).is_err());
    assert!(from_value::<super::OrgoutPrepare>(json!({"op":"sign","proposalId":1})).is_err());
    let too_large = format!("{}0", u128::MAX);
    for value in ["", "0", "-1", "+1", "0.1", " 1", too_large.as_str()] {
        assert!(super::payout_amount(value).is_err());
    }
    assert_eq!(super::payout_amount("1").unwrap(), 1);
    assert!(super::payout_amount(&u128::MAX.to_string()).is_err());
    assert!(super::decode_payout_hex::<u32>("0x0100000000").is_err());
}

#[test]
fn personal_session_cannot_query_institution_payouts() {
    let session = nodeon::authentication::personal::RecipientSession::Personal(nodeon::authentication::personal::PersonalIdentity {
        cid: "CN220-CTZN2-198805200-2026".into(),
        wallet: crate::chain::hex_id(&[2; 32]),
        main_wallet: crate::chain::hex_id(&[1; 32]),
        genesis_hash: crate::chain::hex_id(&[3; 32]),
    });
    assert!(matches!(super::organization(&session), Err(response) if response.status() == axum::http::StatusCode::FORBIDDEN));
}

#[test]
fn personal_and_institution_payouts_require_exact_funds_and_current_fee() {
    let amount = 500;
    let fee = genesis::core_const::calculate_onchain_fee(amount);
    let exact = amount + fee + runtime::EXISTENTIAL_DEPOSIT;
    assert!(super::check_funds(exact, amount, fee).is_ok());
    assert!(super::check_funds(exact - 1, amount, fee).is_err());
    assert!(super::check_funds(exact, amount, fee - 1).is_err());
    assert!(super::check_funds(exact, amount, fee + 1).is_ok());
    assert!(super::payout_required(u128::MAX, 1).is_err());
    assert!(super::payout_required(u128::MAX - fee, fee).is_err());
    assert!(super::check_funds(0, amount, fee).is_err());
}

#[test]
fn original_payout_is_bound_to_chain_person_accounts_amount_and_fee_limit() {
    use codec::Encode;
    let person = citizenpay::PayoutSource::Person(b"person".to_vec().try_into().unwrap());
    let payout = super::Payout {
        genesis_hash: [9; 32].into(), source: person.clone(), source_account_id: [1; 32].into(),
        recipient_account_id: [3; 32].into(), amount: 500, max_fee: 10, valid_until_ms: 1,
        payout_id: [2; 32],
    };
    let mut call = runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout {
        payout, approvals: Default::default(),
    }).encode();
    let expected = ([1; 32], [2; 32], citizenpay::PayoutReceipt {
        recipient_account_id: [3; 32], amount: 500, fee: 10, block_number: 8,
    });
    assert_eq!(&call[..2], &[23, 1]);
    assert!(super::matches_payout(&call, [9; 32], &person, &expected));
    assert!(!super::matches_payout(&call, [8; 32], &person, &expected));
    let other = citizenpay::PayoutSource::Person(b"other".to_vec().try_into().unwrap());
    assert!(!super::matches_payout(&call, [9; 32], &other, &expected));
    for i in 0..5 {
        let mut changed = expected.clone();
        match i {
            0 => changed.0 = [4; 32],
            1 => changed.1 = [4; 32],
            2 => changed.2.recipient_account_id = [4; 32],
            3 => changed.2.amount += 1,
            _ => changed.2.fee += 1,
        }
        assert!(!super::matches_payout(&call, [9; 32], &person, &changed));
    }
    call.push(0);
    assert!(!super::matches_payout(&call, [9; 32], &person, &expected));
}

#[test]
fn org_preflight_uses_the_current_vote_count() {
    assert!(!super::reaches_threshold(1, 3).unwrap());
    assert!(super::reaches_threshold(2, 3).unwrap());
    assert!(super::reaches_threshold(1, 2).unwrap());
    assert!(super::reaches_threshold(3, 3).is_err());
    assert!(super::reaches_threshold(0, 0).is_err());
}

#[test]
fn payout_runtime_event_matches_full_scale_golden() {
    use codec::{DecodeAll, Encode};
    let event = runtime::RuntimeEvent::CitizenPay(citizenpay::Event::PayoutExecuted {
        source_account_id: [1; 32].into(), payout_id: [2; 32],
        receipt: citizenpay::PayoutReceipt {
            recipient_account_id: [3; 32].into(), amount: 500, fee: 10, block_number: 8,
        },
    }).encode();
    assert_eq!(event.len(), 134);
    assert_eq!(&event[..2], &[23, 4]);
    let (source, id, receipt) = <([u8; 32], [u8; 32], citizenpay::PayoutReceipt<[u8; 32], u32>)>
        ::decode_all(&mut &event[2..]).unwrap();
    assert_eq!(source, [1; 32]);
    assert_eq!(id, [2; 32]);
    assert_eq!(receipt.recipient_account_id, [3; 32]);
    assert_eq!((receipt.amount, receipt.fee, receipt.block_number), (500, 10, 8));
}

macro_rules! submission_tests {
    () => {
        use codec::Encode;

        #[test]
        fn citizenpay_payout_event_golden_rejects_prefix_trailing_and_changed_fields() {
            use subxt::events::Phase::ApplyExtrinsic;
            let expected = ([1u8; 32], [2u8; 32], ([3u8; 32], 500u128, 10u128, 8u32));
            // 来源、编号、收款地址各 32 字节，本金和费用各 16 字节，执行高度 4 字节。
            let mut golden = [0u8; 132];
            golden[..32].fill(1);
            golden[32..64].fill(2);
            golden[64..96].fill(3);
            golden[96..98].copy_from_slice(&[0xf4, 0x01]);
            golden[112] = 10;
            golden[128] = 8;
            assert_eq!(expected.encode(), golden);
            let verify = |bytes: &[u8]| {
                let mut check = super::PayoutCheck::default();
                check.observe(3, &expected, ApplyExtrinsic(3), "CitizenPay", "PayoutExecuted", bytes)
                    && check.observe(3, &expected, ApplyExtrinsic(3), "System", "ExtrinsicSuccess", &[])
                    && check.confirmed()
            };
            assert!(verify(&golden));
            for offset in [0, 32, 64, 96, 112, 128] {
                let mut changed = golden;
                changed[offset] ^= 1;
                assert!(!verify(&changed));
            }
            for end in [0, 64, 96, 131] { assert!(!verify(&golden[..end])); }
            assert!(!verify(&[golden.as_slice(), &[0]].concat()));
        }

        #[test]
        fn citizenpay_payout_requires_one_success_in_the_original_phase() {
            use subxt::events::Phase::ApplyExtrinsic;
            let expected = ([1u8; 32], [2u8; 32], ([3u8; 32], 500u128, 10u128, 8u32));
            let paid = |check: &mut super::PayoutCheck, tx| check.observe(3, &expected,
                ApplyExtrinsic(tx), "CitizenPay", "PayoutExecuted", &expected.encode());
            let outcome = |check: &mut super::PayoutCheck, tx, name| check.observe(3, &expected,
                ApplyExtrinsic(tx), "System", name, &[]);
            let mut state = super::PayoutCheck::default();
            assert!(paid(&mut state, 4));
            assert!(outcome(&mut state, 3, "ExtrinsicSuccess"));
            assert!(!state.confirmed());
            let mut state = super::PayoutCheck::default();
            assert!(paid(&mut state, 3));
            assert!(outcome(&mut state, 4, "ExtrinsicSuccess"));
            assert!(!state.confirmed());
            let mut state = super::PayoutCheck::default();
            assert!(paid(&mut state, 3));
            assert!(!paid(&mut state, 3));
            assert!(!outcome(&mut state, 3, "ExtrinsicFailed"));
            let mut state = super::PayoutCheck::default();
            assert!(paid(&mut state, 3));
            assert!(outcome(&mut state, 3, "ExtrinsicSuccess"));
            assert!(!outcome(&mut state, 3, "ExtrinsicSuccess"));
        }
    };
}
