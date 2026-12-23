use super::*;
use crate::{payment_id, Error, Payments};
use frame_support::{assert_noop, assert_ok, traits::Hooks};

fn actor() -> Option<InstitutionActor> {
    Some(InstitutionActor {
        cid: b"org".to_vec().try_into().unwrap(),
        role: b"pay".to_vec().try_into().unwrap(),
    })
}

#[test]
fn signed_payment_pins_accounts_and_splits_only_the_fee() {
    test_ext().execute_with(|| {
        let expiry = Clock::now() + 1;
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                1,
                1,
                institution(),
                1000,
                [1; 32],
                expiry,
                None,
                None,
            ),
            Error::<Test>::SelfPayment
        );
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                1,
                8,
                institution(),
                1000,
                [1; 32],
                expiry,
                None,
                None,
            ),
            Error::<Test>::RecipientIneligible
        );
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                3,
                2,
                institution(),
                1000,
                [1; 32],
                expiry,
                actor(),
                None,
            ),
            Error::<Test>::PayerRestricted
        );
        assert_ok!(CitizenPay::pay_once(
            RuntimeOrigin::signed(1),
            1,
            2,
            institution(),
            1000,
            [1; 32],
            expiry,
            None,
            None,
        ));
        assert_eq!(Balances::free_balance(1), 8990);
        assert_eq!(Balances::free_balance(2), 1000);
        assert_eq!([10, 11, 12].map(Balances::free_balance), [8, 1, 1]);
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                1,
                2,
                institution(),
                1000,
                [1; 32],
                expiry,
                None,
                None,
            ),
            Error::<Test>::DuplicateAuthorization
        );
        let id = payment_id(&1u64, [1; 32]);
        let result = Payments::<Test>::get(id).unwrap();
        assert_eq!(result.fee, 10);
        System::assert_last_event(
            crate::Event::<Test>::PaymentUpdated {
                payment_id: id,
                fee: 10,
            }
            .into(),
        );
    });
}

#[test]
fn single_payment_preserves_balances_across_blocks() {
    test_ext().execute_with(|| {
        assert_ok!(CitizenPay::pay_once(
            RuntimeOrigin::signed(1),
            1,
            2,
            institution(),
            1_000,
            [2; 32],
            Clock::now() + 1,
            None,
            None,
        ));
        let balances = [1, 2, 10, 11, 12].map(Balances::free_balance);
        for block in 2..=4 {
            System::set_block_number(block);
            assert_eq!(CitizenPay::on_initialize(block), Weight::zero());
            assert_eq!(CitizenPay::on_idle(block, Weight::MAX), Weight::zero());
            assert_eq!([1, 2, 10, 11, 12].map(Balances::free_balance), balances);
            assert_eq!(Payments::<Test>::iter().count(), 1);
        }
    });
}

#[test]
fn fee_failure_rolls_back_principal_index_and_authorization() {
    test_ext().execute_with(|| {
        let pay = || {
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                1,
                5,
                person(),
                1_000,
                [9; 32],
                Clock::now() + 1,
                None,
                None,
            )
        };
        FEE_FAILS.with(|fails| fails.set(true));
        assert_noop!(pay(), Error::<Test>::FeeFailed);
        assert_eq!(
            [1, 5, 10, 11, 12].map(Balances::free_balance),
            [10_000, 0, 0, 0, 0]
        );
        assert!(!crate::PersonalRecipientsByAccount::<Test>::contains_key(5));
        assert_eq!(Payments::<Test>::iter().count(), 0);
        assert_eq!(crate::PaymentsByRecipientSubject::<Test>::iter().count(), 0);
        FEE_FAILS.with(|fails| fails.set(false));
        assert_ok!(pay());
        assert_noop!(pay(), Error::<Test>::DuplicateAuthorization);
    });
}

#[test]
fn personal_payments_pin_the_subject_and_index_only_actual_credit() {
    use crate::{PaymentsByRecipientSubject, PersonalRecipientsByAccount};
    test_ext().execute_with(|| {
        let now = Clock::now();
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                1,
                2,
                person(),
                1_000,
                [7; 32],
                now + 10,
                None,
                None,
            ),
            Error::<Test>::RecipientIneligible
        );
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                1,
                5,
                person(),
                10_000,
                [7; 32],
                now + 10,
                None,
                None,
            ),
            Error::<Test>::InsufficientFunds
        );
        assert!(!PersonalRecipientsByAccount::<Test>::contains_key(5));
        assert_ok!(CitizenPay::pay_once(
            RuntimeOrigin::signed(1),
            1,
            5,
            person(),
            1_000,
            [7; 32],
            now + 10,
            None,
            None,
        ));
        let id = payment_id(&1u64, [7; 32]);
        assert_eq!(
            PersonalRecipientsByAccount::<Test>::get(5)
                .unwrap()
                .as_slice(),
            b"person"
        );
        assert!(PaymentsByRecipientSubject::<Test>::contains_key(
            person(),
            id
        ));
        assert_eq!(Payments::<Test>::get(id).unwrap().recipient_account_id, 5);
        PAYEE.with(|eligible| eligible.set(false));
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(1),
                1,
                5,
                person(),
                1_000,
                [8; 32],
                now + 10,
                None,
                None,
            ),
            Error::<Test>::RecipientIneligible
        );
        assert_eq!(Payments::<Test>::iter().count(), 1);
    });
}

#[test]
fn cid_pay_once_debits_the_signer_and_shares_replay_protection_across_wallets() {
    test_ext().execute_with(|| {
        let cid = payer_cid();
        let expiry = Clock::now() + 1;
        let pay = |signer, payer, id| {
            CitizenPay::pay_once(
                RuntimeOrigin::signed(signer),
                payer,
                2,
                institution(),
                1_000,
                [id; 32],
                expiry,
                None,
                Some(cid.clone()),
            )
        };
        for wallet in [6, 7, 8] {
            drop(Balances::make_free_balance_be(&wallet, 10_000));
        }
        assert_noop!(pay(6, 1, 1), Error::<Test>::Unauthorized);
        for wallet in [1, 6, 7] {
            assert_ok!(pay(wallet, wallet, wallet as u8));
            let receipt =
                Payments::<Test>::get(crate::cid_payment_id(&cid, [wallet as u8; 32])).unwrap();
            assert_eq!(receipt.payer_account_id, wallet);
            assert_eq!(receipt.recipient_account_id, 2);
            assert_eq!(receipt.fee, 10);
            assert_eq!(Balances::free_balance(wallet), 8_990);
        }
        assert_noop!(pay(7, 7, 6), Error::<Test>::DuplicateAuthorization);
        WALLETS.with(|wallets| wallets.set([1, 8, 7]));
        assert_noop!(pay(6, 6, 8), Error::<Test>::Unauthorized);
        assert_noop!(pay(8, 8, 6), Error::<Test>::DuplicateAuthorization);
        assert_ok!(pay(8, 8, 8));
        assert_eq!(Balances::free_balance(1), 8_990);
        assert_eq!(Balances::free_balance(8), 8_990);
        assert_eq!(Balances::free_balance(2), 4_000);
    });
}

fn payout_request(source: crate::PayoutSource, account: u64, id: u8) -> crate::PayoutOf<Test> {
    crate::Payout {
        genesis_hash: System::block_hash(0),
        source,
        source_account_id: account,
        recipient_account_id: 13,
        amount: 1_000,
        max_fee: 10,
        valid_until_ms: Clock::now() + 1,
        payout_id: [id; 32],
    }
}

fn personal_payout(id: u8) -> crate::PayoutOf<Test> {
    payout_request(crate::PayoutSource::Person(payer_cid()), 5, id)
}

fn payout_approvals(
    request: &crate::PayoutOf<Test>,
    wallets: &[u64],
) -> crate::PayoutApprovalsOf<Test> {
    let message = CitizenPay::payout_message(request);
    wallets
        .iter()
        .map(|wallet| crate::PayoutApproval {
            account_id: *wallet,
            signature: test_payout_signature(*wallet, &message)
                .to_vec()
                .try_into()
                .unwrap(),
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

#[test]
fn every_personal_wallet_pair_can_payout_once_with_full_principal_and_fee() {
    for (signer, reviewer) in [(1, 6), (6, 1), (1, 7), (7, 1), (6, 7), (7, 6)] {
        payout_ext().execute_with(|| {
            let request = personal_payout(1);
            let approvals = payout_approvals(&request, &[signer, reviewer]);
            assert_ok!(CitizenPay::citizenpay_perout(
                RuntimeOrigin::signed(signer),
                request.clone(),
                approvals.clone()
            ));
            assert_eq!(Balances::free_balance(5), 8_990);
            assert_eq!(Balances::free_balance(13), 1_000);
            assert_eq!(Balances::free_balance(10), 8);
            assert_eq!(Balances::free_balance(11), 1);
            assert_eq!(Balances::free_balance(12), 1);
            let receipt = crate::Payouts::<Test>::get(5, [1; 32]).unwrap();
            assert_eq!(
                (
                    receipt.recipient_account_id,
                    receipt.amount,
                    receipt.fee,
                    receipt.block_number
                ),
                (13, 1_000, 10, 1)
            );
            assert_noop!(
                CitizenPay::citizenpay_perout(RuntimeOrigin::signed(reviewer), request, approvals),
                Error::<Test>::DuplicateAuthorization
            );
        });
    }
}

#[test]
fn personal_payout_rejects_missing_reused_or_unbound_wallet_approval() {
    payout_ext().execute_with(|| {
        let request = personal_payout(1);
        for (wallets, expected) in [
            ([1, 1], Error::<Test>::DuplicateApproval),
            ([1, 8], Error::<Test>::Unauthorized),
        ] {
            assert_noop!(
                CitizenPay::citizenpay_perout(
                    RuntimeOrigin::signed(1),
                    request.clone(),
                    payout_approvals(&request, &wallets)
                ),
                expected
            );
        }
        assert_noop!(
            CitizenPay::citizenpay_perout(
                RuntimeOrigin::signed(1),
                request.clone(),
                payout_approvals(&request, &[1])
            ),
            Error::<Test>::Unauthorized
        );
        assert_noop!(
            CitizenPay::citizenpay_perout(
                RuntimeOrigin::signed(8),
                request.clone(),
                payout_approvals(&request, &[8, 6])
            ),
            Error::<Test>::Unauthorized
        );
        assert_noop!(
            CitizenPay::citizenpay_perout(
                RuntimeOrigin::none(),
                request.clone(),
                payout_approvals(&request, &[1, 6])
            ),
            DispatchError::BadOrigin
        );
        drop(Balances::make_free_balance_be(&8, 10));
        assert_ok!(CitizenPay::citizenpay_perout(
            RuntimeOrigin::signed(8),
            request.clone(),
            payout_approvals(&request, &[1, 6])
        ));
        assert_eq!(Balances::free_balance(8), 10);
        assert_eq!(Balances::free_balance(13), 1_000);
    });
}

#[test]
fn wallet_rebinding_changes_execution_eligibility_without_changing_receipts() {
    payout_ext().execute_with(|| {
        let first = personal_payout(1);
        let old_approvals = payout_approvals(&first, &[6, 7]);
        assert_ok!(CitizenPay::citizenpay_perout(
            RuntimeOrigin::signed(6),
            first,
            old_approvals
        ));
        let previous_receipt = crate::Payouts::<Test>::get(5, [1; 32]).unwrap();
        let second = personal_payout(2);
        let old_approvals = payout_approvals(&second, &[6, 7]);

        WALLETS.with(|wallets| wallets.set([1, 8, 7]));
        assert_noop!(
            CitizenPay::citizenpay_perout(RuntimeOrigin::signed(7), second.clone(), old_approvals),
            Error::<Test>::Unauthorized
        );
        assert_eq!(
            crate::Payouts::<Test>::get(5, [1; 32]),
            Some(previous_receipt)
        );
        assert_eq!(crate::Payouts::<Test>::get(5, [2; 32]), None);
        assert_ok!(CitizenPay::citizenpay_perout(
            RuntimeOrigin::signed(8),
            second.clone(),
            payout_approvals(&second, &[8, 7])
        ));
    });
}

#[test]
fn signatures_bind_amount_recipient_fee_expiry_identifier_and_funding_account() {
    payout_ext().execute_with(|| {
        let original = personal_payout(1);
        let approvals = payout_approvals(&original, &[1, 6]);
        let mut amount = original.clone();
        amount.amount += 1;
        let mut recipient = original.clone();
        recipient.recipient_account_id += 1;
        let mut fee = original.clone();
        fee.max_fee += 1;
        let mut expiry = original.clone();
        expiry.valid_until_ms += 1;
        let mut id = original.clone();
        id.payout_id = [2; 32];
        for changed in [amount, recipient, fee, expiry, id] {
            assert_noop!(
                CitizenPay::citizenpay_perout(RuntimeOrigin::signed(1), changed, approvals.clone()),
                Error::<Test>::InvalidPayoutSignature
            );
        }
        let mut chain = original.clone();
        chain.genesis_hash = [1; 32].into();
        assert_noop!(
            CitizenPay::citizenpay_perout(RuntimeOrigin::signed(1), chain, approvals.clone()),
            Error::<Test>::PayoutChainMismatch
        );
        let mut account = original.clone();
        account.source_account_id = 3;
        assert_noop!(
            CitizenPay::citizenpay_perout(RuntimeOrigin::signed(1), account, approvals.clone()),
            Error::<Test>::AccountMismatch
        );
        NOW.with(|now| now.set(original.valid_until_ms));
        assert_noop!(
            CitizenPay::citizenpay_perout(RuntimeOrigin::signed(1), original, approvals),
            Error::<Test>::AuthorizationExpired
        );
    });
}

#[test]
fn payout_fee_limit_and_atomic_failure_leave_the_identifier_available() {
    payout_ext().execute_with(|| {
        let mut limited = personal_payout(1);
        limited.max_fee = 9;
        assert_noop!(
            CitizenPay::citizenpay_perout(
                RuntimeOrigin::signed(1),
                limited.clone(),
                payout_approvals(&limited, &[1, 6])
            ),
            Error::<Test>::PayoutFeeLimit
        );

        let request = personal_payout(1);
        let approvals = payout_approvals(&request, &[1, 6]);
        FEE_FAILS.with(|fails| fails.set(true));
        assert_noop!(
            CitizenPay::citizenpay_perout(
                RuntimeOrigin::signed(1),
                request.clone(),
                approvals.clone()
            ),
            Error::<Test>::FeeFailed
        );
        assert_eq!(Balances::free_balance(5), 10_000);
        assert_eq!(Balances::free_balance(13), 0);
        assert_eq!(Balances::free_balance(10), 0);
        assert_eq!(crate::Payouts::<Test>::get(5, [1; 32]), None);
        FEE_FAILS.with(|fails| fails.set(false));

        drop(Balances::make_free_balance_be(&5, 1_010));
        assert_noop!(
            CitizenPay::citizenpay_perout(
                RuntimeOrigin::signed(1),
                request.clone(),
                approvals.clone()
            ),
            Error::<Test>::InsufficientFunds
        );
        drop(Balances::make_free_balance_be(&5, 1_011));
        assert_ok!(CitizenPay::citizenpay_perout(
            RuntimeOrigin::signed(1),
            request,
            approvals
        ));
        assert_eq!(Balances::free_balance(5), 1);
    });
}

#[test]
fn a_failed_principal_transfer_creates_no_fee_or_receipt() {
    use frame_support::traits::{LockableCurrency, WithdrawReasons};

    payout_ext().execute_with(|| {
        let request = personal_payout(1);
        let approvals = payout_approvals(&request, &[1, 6]);
        <Balances as LockableCurrency<u64>>::set_lock(
            *b"payout-l",
            &5,
            10_000,
            WithdrawReasons::TRANSFER,
        );
        assert_noop!(
            CitizenPay::citizenpay_perout(RuntimeOrigin::signed(1), request, approvals),
            Error::<Test>::TransferFailed
        );
        assert_eq!(Balances::free_balance(5), 10_000);
        assert_eq!(Balances::free_balance(13), 0);
        assert_eq!(Balances::free_balance(10), 0);
        assert_eq!(crate::Payouts::<Test>::get(5, [1; 32]), None);
    });
}

#[test]
fn personal_payout_uses_index_one_and_rejects_retired_encodings() {
    use codec::{DecodeAll, Encode};

    payout_ext().execute_with(|| {
        let request = personal_payout(1);
        let encoded = crate::Call::<Test>::citizenpay_perout {
            approvals: payout_approvals(&request, &[1, 6]),
            payout: request,
        }
        .encode();
        assert_eq!(encoded[0], 1);
        assert!(crate::Call::<Test>::decode_all(&mut encoded.as_slice()).is_ok());

        // 两个已退役入口的请求不能作为同编号的新出款交易被完整解码。
        let old_start = (
            1u8,
            1u64,
            2u64,
            institution(),
            1_000u128,
            0u8,
            [7u8; 32],
            Clock::now() + 1,
            None::<InstitutionActor>,
        )
            .encode();
        let old_stop = (2u8, [7u8; 32], 1u64, 2u64, 0u8, None::<InstitutionActor>).encode();
        for raw in [old_start, old_stop] {
            assert!(crate::Call::<Test>::decode_all(&mut raw.as_slice()).is_err());
        }
        for old_index in [3, 4, 5] {
            let mut old_call = encoded.clone();
            old_call[0] = old_index;
            assert!(crate::Call::<Test>::decode_all(&mut old_call.as_slice()).is_err());
        }

        // 旧 23:3 的字段按其原 SCALE 顺序构造。
        let old = (
            3u8,
            payer_cid(),
            b"org".to_vec(),
            2u64,
            1_000u128,
            1_000u128,
            [1u8; 32],
            [2u8; 32],
            Clock::now(),
            Clock::now() + 1,
        )
            .encode();
        assert!(crate::Call::<Test>::decode_all(&mut old.as_slice()).is_err());
    });
}

// 提案编号从 0 开始，发起人计入首票。批准仍须提交完整原文。
fn vote(who: u64, payout: &crate::OrgPayout<u64>) -> sp_runtime::DispatchResult {
    CitizenPay::sign_org_payout(RuntimeOrigin::signed(who), org_payout().0.cid, 0, payout.clone())
}

#[test]
fn org_strict_majority_counts_people_and_executes_once() {
    for (members, required) in [(b"ABC".as_slice(), 2), (b"ABCD", 3), (b"ABCDE", 3), (b"ABCDEF", 4), (b"ABCDEFG", 4)] {
        payout_ext().execute_with(|| {
            ADMINS.with(|v| v.set(members));
            let (actor, payout) = org_payout();
            let cid = actor.cid.clone();
            assert_ok!(CitizenPay::citizenpay_orgout(RuntimeOrigin::signed(20), actor, payout.clone()));
            let request = || crate::OrgPayoutRequests::<Test>::get(&cid, 0).unwrap();
            assert_eq!(request().required, required);
            assert_eq!(request().signers.as_slice(), &[member(b'A')]);
            assert!(!CitizenPay::can_sign_org_payout(&21, &cid, 0));
            assert_noop!(vote(21, &payout), Error::<Test>::DuplicateApproval);
            for i in 1..required {
                let who = 21 + u64::from(i);
                assert_eq!(Balances::free_balance(8), 0);
                assert_eq!(request().executed_at, None);
                assert!(CitizenPay::can_sign_org_payout(&who, &cid, 0));
                assert_ok!(vote(who, &payout));
            }
            assert_eq!(request().executed_at, Some(1));
            assert_eq!(Balances::free_balance(2), 9490);
            assert_eq!(Balances::free_balance(8), 500);
            let receipt = crate::OrgPayoutReceipts::<Test>::get(&cid, 0).unwrap();
            assert_eq!((receipt.source_account_id, receipt.payout.recipient_account_id,
                receipt.payout.amount, receipt.payout.fee), (2, 8, 500, 10));
            assert!(!CitizenPay::can_sign_org_payout(&23, &cid, 0));
            assert_noop!(vote(23, &payout), Error::<Test>::OrgPayoutAlreadyExecuted);
        });
    }
}

#[test]
fn org_rejects_invalid_roster_foreign_role_tampering_and_expiry() {
    payout_ext().execute_with(|| {
        let (actor, payout) = org_payout();
        let propose = |who, actor| CitizenPay::citizenpay_orgout(RuntimeOrigin::signed(who), actor, payout.clone());
        assert_noop!(propose(9, actor.clone()), Error::<Test>::Unauthorized);
        let mut wrong = actor.clone();
        wrong.role = b"other".to_vec().try_into().unwrap();
        assert_noop!(propose(20, wrong), Error::<Test>::Unauthorized);
        for roster in [b"AB".as_slice(), b"ABB"] {
            ADMINS.with(|v| v.set(roster));
            assert_noop!(propose(20, actor.clone()), Error::<Test>::InvalidAdministratorRoster);
        }
        ADMINS.with(|v| v.set(b"ABCD"));
        assert_ok!(propose(20, actor.clone()));
        assert_noop!(vote(25, &payout), Error::<Test>::Unauthorized);
        for changed in [
            crate::OrgPayout { amount: 501, ..payout.clone() },
            crate::OrgPayout { recipient_account_id: 9, ..payout.clone() },
            crate::OrgPayout { max_fee: 11, ..payout.clone() },
            crate::OrgPayout { valid_until_ms: payout.valid_until_ms + 1, ..payout.clone() },
        ] {
            assert_noop!(vote(22, &changed), Error::<Test>::OrgPayoutMismatch);
        }
        ADMINS.with(|v| v.set(b"ABCE"));
        assert!(!CitizenPay::can_sign_org_payout(&22, &actor.cid, 0));
        assert_noop!(vote(22, &payout), Error::<Test>::AdministratorRosterChanged);
        ADMINS.with(|v| v.set(b"DCBA"));
        assert_ok!(vote(22, &payout));
        NOW.with(|v| v.set(payout.valid_until_ms));
        assert!(!CitizenPay::can_sign_org_payout(&23, &actor.cid, 0));
        assert_noop!(vote(23, &payout), Error::<Test>::AuthorizationExpired);
    });
}

#[test]
fn org_final_vote_rolls_back_balance_events_and_receipt_on_failure() {
    payout_ext().execute_with(|| {
        let (actor, payout) = org_payout();
        let cid = actor.cid.clone();
        assert_ok!(CitizenPay::citizenpay_orgout(RuntimeOrigin::signed(20), actor, payout.clone()));
        assert_ok!(vote(22, &payout));
        let events = System::events();
        drop(Balances::make_free_balance_be(&2, 510));
        assert_noop!(vote(23, &payout), Error::<Test>::InsufficientFunds);
        drop(Balances::make_free_balance_be(&2, 511));
        let before = System::events();
        FEE_FAILS.with(|v| v.set(true));
        assert_noop!(vote(23, &payout), Error::<Test>::FeeFailed);
        assert_eq!(System::events(), before);
        assert!(before.starts_with(&events));
        assert_eq!(Balances::free_balance(2), 511);
        assert_eq!(Balances::free_balance(8), 0);
        assert_eq!(Balances::free_balance(10), 0);
        assert_eq!(crate::OrgPayoutRequests::<Test>::get(&cid, 0).unwrap().signers.len(), 2);
        assert!(!crate::OrgPayoutReceipts::<Test>::contains_key(&cid, 0));
        FEE_FAILS.with(|v| v.set(false));
        assert_ok!(vote(23, &payout));
        assert_eq!(Balances::free_balance(2), 1);
    });
}

#[test]
fn org_call_encoding_golden() {
    use codec::Encode;
    // 独立固定测试账户的编码、岗位原文及金额宽度，禁止用待测编码器生成期望值。
    payout_ext().execute_with(|| {
        let (actor, payout) = org_payout();
        let mut body = Vec::new();
        body.extend(2u64.to_le_bytes());
        body.extend(8u64.to_le_bytes());
        body.extend(500u128.to_le_bytes());
        body.extend(10u128.to_le_bytes());
        body.extend(1_706_659_200_001u64.to_le_bytes());
        let mut propose = b"\x02\x0corg\x54ACCOUNT_ADMINISTRATOR".to_vec();
        propose.extend(&body);
        let mut approve = b"\x03\x0corg".to_vec();
        approve.extend(7u128.to_le_bytes());
        approve.extend(body);
        assert_eq!(crate::Call::<Test>::citizenpay_orgout { actor: actor.clone(), payout: payout.clone() }.encode(), propose);
        assert_eq!(crate::Call::<Test>::sign_org_payout { institution: actor.cid, payout_id: 7, payout }.encode(), approve);
    });
}

#[test]
fn simultaneous_receipt_and_org_payout_keep_separate_records() {
    test_ext().execute_with(|| {
        let (actor, payout) = org_payout();
        let cid = actor.cid.clone();
        let total = Balances::total_issuance();
        assert_ok!(CitizenPay::pay_once(RuntimeOrigin::signed(1), 1, 2, institution(),
            1_000, [9; 32], Clock::now() + 1, None, None));
        let payment = payment_id(&1u64, [9; 32]);
        let original = Payments::<Test>::get(payment).unwrap();
        assert_ok!(CitizenPay::citizenpay_orgout(RuntimeOrigin::signed(20), actor, payout.clone()));
        assert_ok!(vote(22, &payout));
        assert_eq!(Balances::free_balance(2), 1_000);
        assert_ok!(vote(23, &payout));
        assert_eq!(Balances::free_balance(2), 490);
        assert_eq!(Balances::free_balance(8), 500);
        assert_eq!([10, 11, 12].map(Balances::free_balance), [16, 2, 2]);
        assert_eq!(Balances::total_issuance(), total);
        assert_eq!(Payments::<Test>::get(payment), Some(original));
        assert_eq!(Payments::<Test>::iter().count(), 1);
        assert_eq!(crate::OrgPayoutReceipts::<Test>::iter_prefix(&cid).count(), 1);
        assert_noop!(vote(24, &payout), Error::<Test>::OrgPayoutAlreadyExecuted);
    });
}
