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
                None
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
                None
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
                actor()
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
            actor()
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
                actor()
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
                None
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
                None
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

fn member_order(id: u8, amount: u128, renewal_amount: u128) -> crate::MembershipOrder<u64> {
    let quoted_at = NOW.with(Cell::get);
    crate::MembershipOrder {
        payer_cid: cid(),
        recipient_cid: b"org".to_vec().try_into().unwrap(),
        recipient_account_id: 2,
        amount, renewal_amount,
        authorization_id: [id; 32],
        quote_digest: [id + 40; 32],
        quoted_at,
        expires_at: quoted_at + 60_000,
    }
}

fn member_terms(id: crate::AgreementId) -> crate::MembershipTerms {
    let contract = crate::CidAgreements::<Test>::get(id).unwrap();
    crate::MembershipTerms {
        agreement_id: id, terms_revision: contract.terms_revision,
        next_period: contract.next_period, next_due: contract.next_due,
    }
}

#[test]
fn cid_membership_funding_changes_and_renewal_use_the_current_primary_wallet() {
    use crate::{CidAgreements, CidAuthorizationResults, CidOutcome, CidPayments, Error};
    test_ext().execute_with(|| {
        let start = member_order(1, 800, 900);
        // An invalid signer is rejected at dispatch. Transaction balance validation is tested on Runtime.
        assert_noop!(CitizenPay::citizen_app_subscribe(RuntimeOrigin::signed(7), start.clone()), Error::<Test>::Unauthorized);
        assert_ok!(CitizenPay::citizen_app_subscribe(RuntimeOrigin::signed(6), start.clone()));
        let first = CidAuthorizationResults::<Test>::get(cid(), [1; 32]).unwrap();
        let id = first.agreement_id;
        assert_eq!(first.status, CidOutcome::Paid);
        assert_eq!(first.period, Some(0));
        assert_eq!(first.charged_account_id, Some(1));
        assert_eq!(first.credited_account_id, Some(2));
        assert_eq!(Balances::free_balance(2), 800);
        assert_noop!(CitizenPay::citizen_app_subscribe(RuntimeOrigin::signed(6), start), Error::<Test>::DuplicateAuthorization);

        let previous = member_terms(id);
        let next_due = previous.next_due + 10_000;
        assert_ok!(CitizenPay::citizen_app_change_subscription(RuntimeOrigin::signed(6),
            member_order(2, 50_000, 1_100), previous.clone(), next_due));
        assert!(matches!(CidAuthorizationResults::<Test>::get(cid(), [2; 32]).unwrap().status, CidOutcome::Failed { .. }));
        assert_eq!(member_terms(id), previous);
        assert_eq!(Balances::free_balance(2), 800);

        assert_ok!(CitizenPay::citizen_app_change_subscription(RuntimeOrigin::signed(6),
            member_order(3, 100, 1_100), previous.clone(), next_due));
        let supplement = CidAuthorizationResults::<Test>::get(cid(), [3; 32]).unwrap();
        assert_eq!(supplement.status, CidOutcome::Paid);
        assert_eq!(supplement.period, None);
        assert_eq!(supplement.terms_revision, 2);
        assert_eq!(Balances::free_balance(2), 900);
        assert!(CidPayments::<Test>::get(id, 1).is_none());
        assert_noop!(CitizenPay::citizen_app_change_subscription(RuntimeOrigin::signed(6),
            member_order(4, 0, 1_200), previous, next_due), Error::<Test>::StaleTerms);

        assert_ok!(CitizenPay::citizen_app_change_subscription(RuntimeOrigin::signed(6),
            member_order(4, 0, 1_200), member_terms(id), next_due));
        let no_payment = CidAuthorizationResults::<Test>::get(cid(), [4; 32]).unwrap();
        assert_eq!(no_payment.status, CidOutcome::Applied);
        assert_eq!(no_payment.charged_account_id, None);
        assert_eq!(Balances::free_balance(2), 900);

        MAIN.with(|main| main.set(8));
        let _ = Balances::make_free_balance_be(&8, 5_000);
        assert_noop!(CitizenPay::citizen_app_cancel_subscription(RuntimeOrigin::signed(1),
            member_order(5, 0, 1_200), member_terms(id)), Error::<Test>::Unauthorized);
        NOW.with(|clock| clock.set(next_due));
        System::set_block_number(2);
        CitizenPay::on_initialize(2);
        let renewal = CidPayments::<Test>::get(id, 1).unwrap();
        assert_eq!(renewal.status, CidOutcome::Paid);
        assert_eq!(renewal.charged_account_id, Some(8));
        assert_eq!(renewal.credited_account_id, Some(2));
        assert_eq!(renewal.amount, 1_200);
        assert_eq!(renewal.next_period, 2);
        assert_eq!(Balances::free_balance(2), 2_100);
        assert_eq!(CidPayments::<Test>::get(id, 0).unwrap().charged_account_id, Some(1));
        CitizenPay::on_initialize(2);
        assert_eq!(Balances::free_balance(2), 2_100);

        assert_ok!(CitizenPay::citizen_app_cancel_subscription(RuntimeOrigin::signed(6),
            member_order(5, 0, 1_200), member_terms(id)));
        assert_eq!(CidAuthorizationResults::<Test>::get(cid(), [5; 32]).unwrap().status, CidOutcome::Cancelled);
        assert!(CidAgreements::<Test>::get(id).unwrap().termination.is_some());
        assert!(!crate::Due::<Test>::contains_key(renewal.next_due.to_be_bytes(), id));
    });
}

#[test]
fn cid_membership_requires_first_payment_and_ends_after_bounded_retries() {
    use crate::{CidAgreements, CidAuthorizationResults, CidOutcome, CidPayments, Failure};
    test_ext().execute_with(|| {
        assert_ok!(CitizenPay::citizen_app_subscribe(RuntimeOrigin::signed(6), member_order(1, 50_000, 50_000)));
        let failed = CidAuthorizationResults::<Test>::get(cid(), [1; 32]).unwrap();
        assert!(matches!(failed.status, CidOutcome::Failed { reason: Failure::InsufficientFunds }));
        assert!(CidAgreements::<Test>::get(failed.agreement_id).is_none());

        assert_ok!(CitizenPay::citizen_app_subscribe(RuntimeOrigin::signed(6), member_order(2, 100, 50_000)));
        let id = CidAuthorizationResults::<Test>::get(cid(), [2; 32]).unwrap().agreement_id;
        NOW.with(|clock| clock.set(member_terms(id).next_due));
        for block in [2, 3, 5, 9, 17, 33] {
            System::set_block_number(block);
            CitizenPay::on_initialize(block);
        }
        let last = CidPayments::<Test>::get(id, 1).unwrap();
        assert_eq!(last.attempts, 6);
        assert_eq!(last.status, CidOutcome::Ended { reason: Failure::InsufficientFunds });
        assert!(CidAgreements::<Test>::get(id).unwrap().termination.is_some());
        assert_eq!(Balances::free_balance(2), 100);
    });
}
