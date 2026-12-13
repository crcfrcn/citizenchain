use super::*;
use crate::{
    agreement_id, schedule::period_time, Agreements, Error, Failure, Interval, Party,
    PaymentStatus, Payments, Termination,
};
use frame_support::{assert_noop, assert_ok, traits::Hooks};

fn actor() -> Option<InstitutionActor> {
    Some(InstitutionActor {
        cid: b"org".to_vec().try_into().unwrap(),
        role: b"pay".to_vec().try_into().unwrap(),
    })
}

fn start(id: u8, interval: Interval) -> [u8; 32] {
    assert_ok!(CitizenPay::start_recurring(
        RuntimeOrigin::signed(1),
        1,
        2,
        institution(),
        1000,
        interval,
        [id; 32],
        Clock::now() + 1,
        None
    ));
    agreement_id(&1u64, [id; 32])
}

fn advance(block: u64, now: u64) {
    NOW.with(|clock| clock.set(now));
    System::set_block_number(block);
    CitizenPay::on_initialize(block);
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
            Error::<Test>::Unauthorized
        );
        assert_ok!(CitizenPay::pay_once(
            RuntimeOrigin::signed(9),
            3,
            2,
            institution(),
            1000,
            [1; 32],
            expiry,
            actor(),
            None,
        ));
        assert_eq!(Balances::free_balance(3), 8990);
        assert_eq!(Balances::free_balance(2), 1000);
        assert_eq!([10, 11, 12].map(Balances::free_balance), [8, 1, 1]);
        assert_noop!(
            CitizenPay::pay_once(
                RuntimeOrigin::signed(9),
                3,
                2,
                institution(),
                1000,
                [1; 32],
                expiry,
                actor(),
                None,
            ),
            Error::<Test>::DuplicateAuthorization
        );
        let result = Payments::<Test>::get(agreement_id(&3u64, [1; 32]), 0).unwrap();
        assert_eq!(result.status, PaymentStatus::Paid { fee: 10 });
    });
}

#[test]
fn recurring_starts_only_after_payment_and_handles_two_calendar_periods() {
    test_ext().execute_with(|| {
        let anchor = Clock::now();
        assert_noop!(
            CitizenPay::start_recurring(
                RuntimeOrigin::signed(1),
                1,
                2,
                institution(),
                10_000,
                Interval::Monthly,
                [2; 32],
                anchor + 1,
                None
            ),
            Error::<Test>::InsufficientFunds
        );
        assert!(!Agreements::<Test>::contains_key(agreement_id(
            &1u64, [2; 32]
        )));
        let id = start(2, Interval::Monthly);
        assert_eq!(
            period_time(anchor, Interval::Monthly, 1),
            Some(1_709_164_800_000)
        );
        for period in 1..=2 {
            let time = period_time(anchor, Interval::Monthly, period).unwrap();
            advance(period + 1, time);
            assert_eq!(
                Payments::<Test>::get(id, period).unwrap().status,
                PaymentStatus::Paid { fee: 10 }
            );
            advance(period + 5, time);
        }
        assert_eq!(Balances::free_balance(2), 3000);
    });
}

#[test]
fn retry_is_bounded_and_recovery_uses_the_original_period() {
    test_ext().execute_with(|| {
        let id = start(3, Interval::Yearly);
        let due = Agreements::<Test>::get(id).unwrap().next_attempt_ms;
        drop(Balances::make_free_balance_be(&1, 1));
        advance(2, due);
        assert_eq!(
            Payments::<Test>::get(id, 1).unwrap().status,
            PaymentStatus::Retrying {
                reason: Failure::InsufficientFunds,
                next_attempt_block: 3
            }
        );
        advance(2, due);
        assert_eq!(Payments::<Test>::get(id, 1).unwrap().attempts, 1);
        drop(Balances::make_free_balance_be(&1, 10_000));
        advance(3, due);
        assert_eq!(Payments::<Test>::get(id, 1).unwrap().attempts, 2);
        assert_eq!(
            Payments::<Test>::get(id, 1).unwrap().status,
            PaymentStatus::Paid { fee: 10 }
        );
        let next = Agreements::<Test>::get(id).unwrap().next_attempt_ms;
        PAYEE.with(|eligible| eligible.set(false));
        for block in [4, 5, 7, 11, 19, 35] {
            advance(block, next);
        }
        assert_eq!(Payments::<Test>::get(id, 2).unwrap().attempts, 6);
        assert_eq!(
            Agreements::<Test>::get(id).unwrap().termination,
            Some(Termination::RetryExhausted(Failure::RecipientIneligible))
        );
        assert_eq!(Balances::free_balance(2), 2000);
        PAYEE.with(|eligible| eligible.set(true));
        assert_ne!(start(4, Interval::Monthly), id);
    });
}

#[test]
fn account_scope_and_per_block_limit_are_enforced() {
    test_ext().execute_with(|| {
        let first = start(5, Interval::Monthly);
        let second = start(6, Interval::Monthly);
        let due = Agreements::<Test>::get(first).unwrap().next_attempt_ms;
        advance(2, due);
        assert_eq!(Balances::free_balance(2), 3000);
        advance(3, due);
        assert_eq!(Balances::free_balance(2), 4000);
        assert_noop!(
            CitizenPay::terminate(
                RuntimeOrigin::signed(9),
                first,
                1,
                9,
                Party::Recipient,
                actor()
            ),
            Error::<Test>::AccountMismatch
        );
        assert_ok!(CitizenPay::terminate(
            RuntimeOrigin::signed(9),
            first,
            1,
            2,
            Party::Recipient,
            actor()
        ));
        assert_ok!(CitizenPay::terminate(
            RuntimeOrigin::signed(1),
            second,
            1,
            2,
            Party::Payer,
            None
        ));
        advance(4, due + 100 * 86_400_000);
        assert_eq!(Balances::free_balance(2), 4000);
    });
}

#[test]
fn personal_payments_pin_the_subject_and_index_only_actual_credit() {
    use crate::{
        AgreementsByRecipientSubject, PaymentsByRecipientSubject, PersonalRecipientsByAccount,
    };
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
        assert_ok!(CitizenPay::start_recurring(
            RuntimeOrigin::signed(1),
            1,
            5,
            person(),
            1_000,
            Interval::Monthly,
            [7; 32],
            now + 10,
            None
        ));
        let id = agreement_id(&1u64, [7; 32]);
        assert_eq!(
            PersonalRecipientsByAccount::<Test>::get(5)
                .unwrap()
                .as_slice(),
            b"person"
        );
        assert!(AgreementsByRecipientSubject::<Test>::contains_key(
            person(),
            id
        ));
        assert!(PaymentsByRecipientSubject::<Test>::contains_key(
            person(),
            (id, 0)
        ));
        assert_eq!(
            Payments::<Test>::get(id, 0).unwrap().credited_account_id,
            Some(5)
        );
        let due = Agreements::<Test>::get(id).unwrap().next_attempt_ms;
        PAYEE.with(|eligible| eligible.set(false));
        advance(2, due);
        let failed = Payments::<Test>::get(id, 1).unwrap();
        assert_eq!(failed.recipient_subject, person());
        assert_eq!(failed.credited_account_id, None);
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
                Payments::<Test>::get(crate::cid_payment_id(&cid, [wallet as u8; 32]), 0).unwrap();
            assert_eq!(receipt.payer_account_id, wallet);
            assert_eq!(receipt.credited_account_id, Some(2));
            assert_eq!(receipt.status, PaymentStatus::Paid { fee: 10 });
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
    wallets.iter().map(|wallet| crate::PayoutApproval {
        account_id: *wallet,
        signature: test_payout_signature(*wallet, &message).to_vec().try_into().unwrap(),
    }).collect::<Vec<_>>().try_into().unwrap()
}

fn org_cid() -> crate::RecipientCid {
    b"org".to_vec().try_into().unwrap()
}

fn configure_payout(role_codes: &[&[u8]], threshold: u32) -> frame_support::dispatch::DispatchResult {
    let roles = role_codes.iter().map(|code| code.to_vec().try_into().unwrap())
        .collect::<Vec<_>>().try_into().unwrap();
    CitizenPay::set_payout_policy(org_cid(), roles, threshold)
}

#[test]
fn every_personal_wallet_pair_can_payout_once_with_full_principal_and_fee() {
    for (signer, reviewer) in [(1, 6), (6, 1), (1, 7), (7, 1), (6, 7), (7, 6)] {
        payout_ext().execute_with(|| {
            let request = personal_payout(1);
            let approvals = payout_approvals(&request, &[signer, reviewer]);
            assert_ok!(CitizenPay::payout(RuntimeOrigin::signed(signer), request.clone(), approvals.clone()));
            assert_eq!(Balances::free_balance(5), 8_990);
            assert_eq!(Balances::free_balance(13), 1_000);
            assert_eq!(Balances::free_balance(10), 8);
            assert_eq!(Balances::free_balance(11), 1);
            assert_eq!(Balances::free_balance(12), 1);
            let receipt = crate::Payouts::<Test>::get(5, [1; 32]).unwrap();
            assert_eq!((receipt.recipient_account_id, receipt.amount, receipt.fee, receipt.block_number), (13, 1_000, 10, 1));
            assert_noop!(
                CitizenPay::payout(RuntimeOrigin::signed(reviewer), request, approvals),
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
                CitizenPay::payout(RuntimeOrigin::signed(1), request.clone(), payout_approvals(&request, &wallets)),
                expected
            );
        }
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(1), request.clone(), payout_approvals(&request, &[1])),
            Error::<Test>::Unauthorized
        );
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(8), request.clone(), payout_approvals(&request, &[8, 6])),
            Error::<Test>::Unauthorized
        );
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::none(), request.clone(), payout_approvals(&request, &[1, 6])),
            DispatchError::BadOrigin
        );
        drop(Balances::make_free_balance_be(&8, 10));
        assert_ok!(CitizenPay::payout(
            RuntimeOrigin::signed(8), request.clone(), payout_approvals(&request, &[1, 6])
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
        assert_ok!(CitizenPay::payout(RuntimeOrigin::signed(6), first, old_approvals));
        let previous_receipt = crate::Payouts::<Test>::get(5, [1; 32]).unwrap();
        let second = personal_payout(2);
        let old_approvals = payout_approvals(&second, &[6, 7]);

        WALLETS.with(|wallets| wallets.set([1, 8, 7]));
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(7), second.clone(), old_approvals),
            Error::<Test>::Unauthorized
        );
        assert_eq!(crate::Payouts::<Test>::get(5, [1; 32]), Some(previous_receipt));
        assert_eq!(crate::Payouts::<Test>::get(5, [2; 32]), None);
        assert_ok!(CitizenPay::payout(
            RuntimeOrigin::signed(8), second.clone(), payout_approvals(&second, &[8, 7])
        ));
    });
}

#[test]
fn institutions_deduplicate_people_and_enforce_current_threshold() {
    payout_ext().execute_with(|| {
        let request = payout_request(crate::PayoutSource::Institution(org_cid()), 2, 1);
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(20), request.clone(), payout_approvals(&request, &[20, 22])),
            Error::<Test>::InvalidPayoutPolicy
        );
        assert_noop!(configure_payout(&[b"fin"], 1), Error::<Test>::InvalidPayoutPolicy);
        assert_ok!(configure_payout(&[b"fin", b"vacant"], 2));
        assert_ok!(configure_payout(&[b"council"], 2));
        assert_ok!(configure_payout(&[b"fin"], 2));
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(20), request.clone(), payout_approvals(&request, &[20, 21])),
            Error::<Test>::DuplicateApproval
        );
        assert_noop!(configure_payout(&[b"fin", b"fin"], 2), Error::<Test>::InvalidPayoutPolicy);
        assert_noop!(configure_payout(&[b"fin", b"director"], 2), Error::<Test>::InvalidPayoutPolicy);
        assert_ok!(configure_payout(&[b"fin", b"director"], 3));
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(20), request.clone(), payout_approvals(&request, &[20, 22])),
            Error::<Test>::Unauthorized
        );
        ROLE_ACTIVE.with(|active| active.set(false));
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(20), request.clone(), payout_approvals(&request, &[20, 22, 23])),
            Error::<Test>::InvalidPayoutPolicy
        );
        ROLE_ACTIVE.with(|active| active.set(true));
        assert_ok!(CitizenPay::payout(
            RuntimeOrigin::signed(21), request.clone(), payout_approvals(&request, &[21, 22, 23])
        ));
        assert_eq!(Balances::free_balance(2), 8_990);
        assert_eq!(Balances::free_balance(13), 1_000);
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
                CitizenPay::payout(RuntimeOrigin::signed(1), changed, approvals.clone()),
                Error::<Test>::InvalidPayoutSignature
            );
        }
        let mut chain = original.clone();
        chain.genesis_hash = [1; 32].into();
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(1), chain, approvals.clone()),
            Error::<Test>::PayoutChainMismatch
        );
        let mut account = original.clone();
        account.source_account_id = 3;
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(1), account, approvals.clone()),
            Error::<Test>::AccountMismatch
        );
        NOW.with(|now| now.set(original.valid_until_ms));
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(1), original, approvals),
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
            CitizenPay::payout(RuntimeOrigin::signed(1), limited.clone(), payout_approvals(&limited, &[1, 6])),
            Error::<Test>::PayoutFeeLimit
        );

        let request = personal_payout(1);
        let approvals = payout_approvals(&request, &[1, 6]);
        FEE_FAILS.with(|fails| fails.set(true));
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(1), request.clone(), approvals.clone()),
            Error::<Test>::FeeFailed
        );
        assert_eq!(Balances::free_balance(5), 10_000);
        assert_eq!(Balances::free_balance(13), 0);
        assert_eq!(Balances::free_balance(10), 0);
        assert_eq!(crate::Payouts::<Test>::get(5, [1; 32]), None);
        FEE_FAILS.with(|fails| fails.set(false));

        drop(Balances::make_free_balance_be(&5, 1_010));
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(1), request.clone(), approvals.clone()),
            Error::<Test>::InsufficientFunds
        );
        drop(Balances::make_free_balance_be(&5, 1_011));
        assert_ok!(CitizenPay::payout(RuntimeOrigin::signed(1), request, approvals));
        assert_eq!(Balances::free_balance(5), 1);
    });
}

#[test]
fn a_failed_principal_transfer_creates_no_fee_or_receipt() {
    use frame_support::traits::{LockableCurrency, WithdrawReasons};

    payout_ext().execute_with(|| {
        let request = personal_payout(1);
        let approvals = payout_approvals(&request, &[1, 6]);
        <Balances as LockableCurrency<u64>>::set_lock(*b"payout-l", &5, 10_000, WithdrawReasons::TRANSFER);
        assert_noop!(
            CitizenPay::payout(RuntimeOrigin::signed(1), request, approvals),
            Error::<Test>::TransferFailed
        );
        assert_eq!(Balances::free_balance(5), 10_000);
        assert_eq!(Balances::free_balance(13), 0);
        assert_eq!(Balances::free_balance(10), 0);
        assert_eq!(crate::Payouts::<Test>::get(5, [1; 32]), None);
    });
}

#[test]
fn payout_call_uses_next_index_and_rejects_the_historical_membership_shape() {
    use codec::{DecodeAll, Encode};

    payout_ext().execute_with(|| {
        let request = personal_payout(1);
        let encoded = crate::Call::<Test>::payout {
            approvals: payout_approvals(&request, &[1, 6]),
            payout: request,
        }.encode();
        assert_eq!(encoded[0], 3);
        assert!(crate::Call::<Test>::decode_all(&mut encoded.as_slice()).is_ok());

        // 旧 23:3 的字段按其原 SCALE 顺序构造。
        let old = (
            3u8, payer_cid(), org_cid(), 2u64, 1_000u128, 1_000u128,
            [1u8; 32], [2u8; 32], Clock::now(), Clock::now() + 1,
        ).encode();
        assert!(crate::Call::<Test>::decode_all(&mut old.as_slice()).is_err());
    });
}
