//! 独立个人多签的冻结名单、签署去重、互斥和转账回归。 / Independent personal multisig snapshots, approvals, locks and transfer tests.

use super::*;
use frame_support::{assert_noop, assert_ok, traits::Currency};

#[test]
fn approvals_bind_the_full_operation_and_only_count_a_member_once() {
    new_test_ext().execute_with(|| {
        let account = personal_account_id();
        seed_active_multisig(&account, &admin(0), &[admin(0), admin(1), admin(2)], 5_000);
        assert_ok!(Personal::transfer(
            RuntimeOrigin::signed(admin(0)),
            account.clone(),
            beneficiary_account_id(),
            1_000,
            Default::default(),
        ));
        let id = last_proposal_id();
        assert_noop!(
            Personal::confirm(
                RuntimeOrigin::signed(admin(1)),
                id,
                Default::default(),
                true
            ),
            Error::<Test>::ReviewMismatch
        );
        assert_noop!(sign(admin(0), id, true), Error::<Test>::AlreadyConfirmed);
        assert_noop!(sign(admin(3), id, true), Error::<Test>::PermissionDenied);
        assert_ok!(sign(admin(1), id, true));
        assert_eq!(
            Personal::operations(id).unwrap().status,
            OperationStatus::Ready
        );
        assert_eq!(Balances::free_balance(beneficiary_account_id()), 0);
        settle_next_block();
        assert_eq!(
            Personal::operations(id).unwrap().status,
            OperationStatus::Executed
        );
        assert_eq!(Balances::free_balance(beneficiary_account_id()), 1_000);
        assert_eq!(Balances::free_balance(&account), 3_990);
        assert_noop!(
            sign(admin(2), id, true),
            Error::<Test>::InvalidLifecycleScope
        );
    });
}

#[test]
fn parallel_transfers_block_member_changes_until_terminal() {
    new_test_ext().execute_with(|| {
        let account = personal_account_id();
        seed_active_multisig(&account, &admin(0), &[admin(0), admin(1), admin(2)], 5_000);
        for amount in [1_000, 2_000] {
            assert_ok!(Personal::transfer(
                RuntimeOrigin::signed(admin(0)),
                account.clone(),
                beneficiary_account_id(),
                amount,
                Default::default(),
            ));
        }
        let active = Personal::active_operations(&account);
        assert_eq!(active.len(), 2);
        assert_noop!(
            Personal::change_members(
                RuntimeOrigin::signed(admin(0)),
                account.clone(),
                admins_vec(3),
                1
            ),
            Error::<Test>::ConfigurationConflict,
        );
        for id in active {
            assert_ok!(sign(admin(1), id, true));
        }
        settle_next_block();
        assert!(Personal::active_operations(&account).is_empty());
        assert_ok!(Personal::change_members(
            RuntimeOrigin::signed(admin(0)),
            account,
            admins_vec(3),
            1
        ));
    });
}

#[test]
fn transfer_retry_requires_explicit_matching_review_and_frozen_signer() {
    new_test_ext().execute_with(|| {
        let account = personal_account_id();
        seed_active_multisig(&account, &admin(0), &[admin(0), admin(1)], 5_000);
        assert_ok!(Personal::transfer(
            RuntimeOrigin::signed(admin(0)),
            account.clone(),
            beneficiary_account_id(),
            1_000,
            Default::default()
        ));
        let id = last_proposal_id();
        assert_ok!(sign(admin(1), id, true));
        let _ = Balances::make_free_balance_be(&account, 10);
        settle_next_block();
        let op = Personal::operations(id).unwrap();
        assert_eq!(op.status, OperationStatus::Retry);
        assert_eq!(Balances::free_balance(beneficiary_account_id()), 0);
        assert_noop!(
            Personal::retry_execution(RuntimeOrigin::signed(admin(2)), id, op.review.clone()),
            Error::<Test>::PermissionDenied
        );
        assert_noop!(
            Personal::retry_execution(RuntimeOrigin::signed(admin(1)), id, Default::default()),
            Error::<Test>::ReviewMismatch
        );
        let _ = Balances::make_free_balance_be(&account, 5_000);
        assert_ok!(Personal::retry_execution(
            RuntimeOrigin::signed(admin(1)),
            id,
            op.review
        ));
        assert_eq!(Balances::free_balance(beneficiary_account_id()), 1_000);
    });
}

#[test]
fn expiry_refunds_opening_escrow_and_late_signatures_cannot_reactivate_it() {
    new_test_ext().execute_with(|| {
        let creator = admin(0);
        let _ = Balances::deposit_creating(&creator, 5_000);
        assert_ok!(Personal::create(
            RuntimeOrigin::signed(creator.clone()),
            account_name(b"expiry"),
            admins_vec(2),
            1,
            1_000
        ));
        let id = last_proposal_id();
        let op = Personal::operations(id).unwrap();
        assert!(Balances::reserved_balance(&creator) > 0);
        System::set_block_number(op.expires_at + 1);
        assert_noop!(sign(admin(1), id, true), Error::<Test>::OperationExpired);
        assert_ok!(Personal::finalize_expired(
            RuntimeOrigin::signed(admin(4)),
            id
        ));
        assert_eq!(Balances::reserved_balance(&creator), 0);
        assert_eq!(Balances::free_balance(&creator), 5_000);
        assert!(Personal::personal_accounts(op.account_id).is_none());
    });
}

#[test]
fn cancel_retry_requires_a_frozen_member_and_prevents_later_payment() {
    new_test_ext().execute_with(|| {
        let account = personal_account_id();
        let beneficiary = beneficiary_account_id();
        seed_active_multisig(&account, &admin(0), &[admin(0), admin(1)], 5_000);
        assert_ok!(Personal::transfer(
            RuntimeOrigin::signed(admin(0)),
            account.clone(),
            beneficiary.clone(),
            1_000,
            Default::default(),
        ));
        let id = last_proposal_id();
        assert_ok!(sign(admin(1), id, true));
        let _ = Balances::make_free_balance_be(&account, 10);
        settle_next_block();
        assert_eq!(
            Personal::operations(id).unwrap().status,
            OperationStatus::Retry
        );
        assert_noop!(
            Personal::cancel_execution(RuntimeOrigin::signed(admin(2)), id, Default::default()),
            Error::<Test>::PermissionDenied
        );
        assert_ok!(Personal::cancel_execution(
            RuntimeOrigin::signed(admin(1)),
            id,
            Default::default()
        ));
        assert!(Personal::active_operations(&account).is_empty());
        let _ = Balances::make_free_balance_be(&account, 5_000);
        assert_noop!(
            Personal::retry_execution(RuntimeOrigin::signed(admin(1)), id, Default::default()),
            Error::<Test>::NotRetryable
        );
        assert_eq!(Balances::free_balance(&beneficiary), 0);
        assert_eq!(Balances::free_balance(&account), 5_000);
    });
}
