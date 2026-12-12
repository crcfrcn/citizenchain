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
