//! 验证清算行开户、存取款、切换、费率及支付批次结算。 / Verify the account opening, deposit and withdrawal, switching, rate and payment batch settlement of the clearing bank.

#![cfg(test)]

use super::*;

// ─── 测试:绑定 / 存取 / 切换 ───────────────────────────────────────────── / ─── Test: Binding / Access / Switching ────────────────────────────────────────

#[test]
fn bind_deposit_withdraw_full_cycle() {
    new_test_ext().execute_with(|| {
        let (alice, _) = new_l3_user(&[1u8; 32], 1_000_000);

        // 1. 绑定清算行 / 1. Bind the clearing line
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_eq!(UserBank::<Test>::get(&alice), Some(bank_cid()));
        assert_eq!(DepositBalance::<Test>::get(bank_cid(), &alice), 0);

        // 2. 充值 10_000 分 / 2. Recharge 10_000 points
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            10_000
        ));
        assert_eq!(DepositBalance::<Test>::get(bank_cid(), &alice), 10_000);
        assert_eq!(BankTotalDeposits::<Test>::get(bank_cid()), 10_000);

        // 3. 提现 3_000 / 3. Withdraw money 3_000
        assert_ok!(OffchainTx::withdraw(
            RuntimeOrigin::signed(alice.clone()),
            3_000
        ));
        assert_eq!(DepositBalance::<Test>::get(bank_cid(), &alice), 6_990);
        assert_eq!(BankTotalDeposits::<Test>::get(&bank_cid()), 6_990);
        assert_eq!(Balances::free_balance(&alice), 993_000);
        assert_eq!(Balances::free_balance(bank_clearing()), 10_000_006_990);
        assert_eq!(Balances::free_balance(bank_fee()), 1_000_000);
        assert!(System::events().iter().any(|record| matches!(
            &record.event,
            RuntimeEvent::OffchainTx(Event::Withdrawn { user, amount: 3_000, fee: 10, .. })
                if user == &alice
        )));

        // 4. 提现过量应拒绝 / 4. Overpayment should be refused.
        assert_noop!(
            OffchainTx::withdraw(RuntimeOrigin::signed(alice.clone()), 1_000_000),
            Error::<Test>::InsufficientDepositBalance
        );
    });
}

#[test]
fn withdrawal_rolls_back_fee_when_principal_cannot_preserve_reserve_account() {
    new_test_ext().execute_with(|| {
        let (alice, _) = new_l3_user(&[1u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(RuntimeOrigin::signed(alice.clone()), 1_010));
        drop(Balances::make_free_balance_be(&bank_clearing(), 1_010));
        let issuance = Balances::total_issuance();

        assert_noop!(
            OffchainTx::withdraw(RuntimeOrigin::signed(alice.clone()), 1_000),
            Error::<Test>::InsufficientBankLiquidity
        );
        assert_eq!(Balances::free_balance(bank_clearing()), 1_010);
        assert_eq!(Balances::free_balance(&alice), 998_990);
        assert_eq!(DepositBalance::<Test>::get(bank_cid(), &alice), 1_010);
        assert_eq!(BankTotalDeposits::<Test>::get(bank_cid()), 1_010);
        assert_eq!(Balances::total_issuance(), issuance);
    });
}

#[test]
fn double_bind_rejected() {
    new_test_ext().execute_with(|| {
        let (alice, _) = new_l3_user(&[1u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_noop!(
            OffchainTx::bind_clearing_bank(RuntimeOrigin::signed(alice.clone()), bank_cid()),
            Error::<Test>::AlreadyHasBank
        );
    });
}

#[test]
fn bind_rejects_unregistered_bank() {
    new_test_ext().execute_with(|| {
        let (alice, _) = new_l3_user(&[1u8; 32], 1_000_000);
        let ghost_cid: crate::InstitutionCidNumber =
            b"ZZ999-SCB00-999999999-2026".to_vec().try_into().unwrap();
        assert_noop!(
            OffchainTx::bind_clearing_bank(RuntimeOrigin::signed(alice.clone()), ghost_cid),
            Error::<Test>::NotRegisteredClearingBank
        );
    });
}

#[test]
fn switch_requires_zero_balance() {
    new_test_ext().execute_with(|| {
        let (alice, _) = new_l3_user(&[1u8; 32], 1_000_000);
        let (old_bank, new_bank) = (bank_cid(), bank2_cid());
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            old_bank.clone()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            10_000
        ));
        assert_noop!(
            OffchainTx::switch_bank(RuntimeOrigin::signed(alice.clone()), old_bank.clone()),
            Error::<Test>::NewBankSameAsCurrent
        );
        assert_noop!(
            OffchainTx::switch_bank(RuntimeOrigin::signed(alice.clone()), new_bank.clone()),
            Error::<Test>::MustClearBalanceFirst
        );
        assert_eq!(UserBank::<Test>::get(&alice), Some(old_bank.clone()));
        assert_eq!(DepositBalance::<Test>::get(&old_bank, &alice), 10_000);
        assert_eq!(BankTotalDeposits::<Test>::get(&old_bank), 10_000);
        assert!(!DepositBalance::<Test>::contains_key(&new_bank, &alice));
        assert!(!System::events().iter().any(|record| matches!(
            &record.event,
            RuntimeEvent::OffchainTx(Event::BankSwitched { .. })
        )));
    });
}

#[test]
fn switch_after_withdraw_all_works() {
    new_test_ext().execute_with(|| {
        let (alice, _) = new_l3_user(&[1u8; 32], 1_000_000);
        let (old_bank, new_bank) = (bank_cid(), bank2_cid());
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            old_bank.clone()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            10_000
        ));
        assert_noop!(
            OffchainTx::withdraw(RuntimeOrigin::signed(alice.clone()), 9_991),
            Error::<Test>::InsufficientDepositBalance
        );
        assert_ok!(OffchainTx::withdraw(
            RuntimeOrigin::signed(alice.clone()),
            9_990
        ));
        assert_eq!(DepositBalance::<Test>::get(&old_bank, &alice), 0);
        assert_noop!(
            OffchainTx::switch_bank(RuntimeOrigin::signed(alice.clone()), old_bank.clone()),
            Error::<Test>::NewBankSameAsCurrent
        );
        assert_ok!(OffchainTx::switch_bank(
            RuntimeOrigin::signed(alice.clone()),
            new_bank.clone()
        ));
        assert_eq!(UserBank::<Test>::get(&alice), Some(new_bank.clone()));
        assert!(!DepositBalance::<Test>::contains_key(&old_bank, &alice));
        assert!(DepositBalance::<Test>::contains_key(&new_bank, &alice));
        assert_eq!(DepositBalance::<Test>::get(&new_bank, &alice), 0);
        assert_eq!(BankTotalDeposits::<Test>::get(&old_bank), 0);
        assert_eq!(BankTotalDeposits::<Test>::get(&new_bank), 0);

        let switches: Vec<_> = System::events()
            .into_iter()
            .filter_map(|record| match record.event {
                RuntimeEvent::OffchainTx(Event::BankSwitched {
                    user,
                    old_bank_cid,
                    new_bank_cid,
                }) => Some((user, old_bank_cid, new_bank_cid)),
                _ => None,
            })
            .collect();
        assert_eq!(switches.len(), 1);
        let (user, old_bank_cid, new_bank_cid) = &switches[0];
        assert_eq!(user, &alice);
        assert_eq!(old_bank_cid, &old_bank);
        assert_eq!(new_bank_cid, &new_bank);
    });
}

// ─── 测试:submit_offchain_batch ──────────────────────────────────────── / ─── Test: submit_offchain_batch ────────────────────────────────────

fn seed_fee_rate(bank_cid: &crate::InstitutionCidNumber, bp: u32) {
    L2FeeRateBp::<Test>::insert(bank_cid, bp);
}

/// 用 `pair` 对 `PaymentIntent::signing_hash` 签名,返回 64 字节数组。 / Sign `PaymentIntent::signing_hash` with `pair` to return a 64-byte array.
fn sign_intent(
    pair: &sr25519::Pair,
    intent: &crate::batch_item::PaymentIntent<AccountId32, u64>,
) -> [u8; 64] {
    sign_intent_with_op_tag(pair, intent, primitives::sign::OP_SIGN_L3_PAY)
}

/// 测试专用：允许用指定操作码签署同一 `PaymentIntent` 编码，验证跨场景重放被拒。 / For testing only: It is allowed to sign the same `PaymentIntent` code with the specified operation code to verify that the cross-scene playback is rejected.
fn sign_intent_with_op_tag(
    pair: &sr25519::Pair,
    intent: &crate::batch_item::PaymentIntent<AccountId32, u64>,
    op_tag: u8,
) -> [u8; 64] {
    use sp_core::crypto::Pair as _;
    let message = primitives::sign::signing_message(op_tag, &intent.encode());
    let sig = pair.sign(&message);
    let bytes: [u8; 64] = sig.0;
    bytes
}

/// 用清算行管理员密钥对 `(actor_cid_number, institution_account_id, batch_seq, batch)` 签名。 / Sign the `(actor_cid_number, institution_account_id, batch_seq, batch)` with the clearing bank administrator key.
fn sign_batch(
    institution_account_id: &AccountId32,
    batch_seq: u64,
    batch: &BoundedVec<OffchainBatchItem<AccountId32, u64>, <Test as Config>::MaxBatchSize>,
) -> BatchSignatureOf<Test> {
    use sp_core::crypto::Pair as _;
    let message = crate::batch_item::batch_signing_hash(
        BANK_CID,
        bank_role_code().as_slice(),
        institution_account_id,
        batch_seq,
        &batch.encode(),
    );
    bank_admin_pair()
        .sign(&message)
        .0
        .to_vec()
        .try_into()
        .unwrap()
}

#[test]
fn submit_batch_rejects_non_admin() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            100_000
        ));

        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));

        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(7),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let sig = sign_intent(&alice_pair, &intent);
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount: intent.amount,
            fee_amount: intent.fee,
            payer_sig: sig,
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        // 用非管理员账户提交 → UnauthorizedAdmin / Submit with a non-administrator account → UnauthorizedAdmin
        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(alice.clone()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                batch.clone(),
                sign_batch(&bank_main(), 1, &batch)
            ),
            Error::<Test>::UnauthorizedAdmin
        );
    });
}

#[test]
fn submit_batch_rejects_invalid_batch_signature() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 1_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            100_000
        ));

        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x31),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount: intent.amount,
            fee_amount: intent.fee,
            payer_sig: sign_intent(&alice_pair, &intent),
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();
        let bad_batch_sig: BatchSignatureOf<Test> = sp_std::vec![0u8; 64].try_into().unwrap();

        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                batch,
                bad_batch_sig
            ),
            Error::<Test>::InvalidBatchSignature
        );
    });
}

#[test]
fn submit_batch_rejects_wrong_l3_signer_and_tampered_intent() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[0x11; 32], 1_000_000);
        let (_, other_pair) = new_l3_user(&[0x12; 32], 1_000_000);
        let (bob, _) = new_l3_user(&[0x13; 32], 1_000_000);
        let (charlie, _) = new_l3_user(&[0x14; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(charlie.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            100_000
        ));
        let payer_balance_before = DepositBalance::<Test>::get(bank_cid(), &alice);

        let wrong_signer_intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x34),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let wrong_signer_item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: wrong_signer_intent.tx_id,
            payer_account_id: wrong_signer_intent.payer_account_id.clone(),
            payer_bank_cid: wrong_signer_intent.payer_bank_cid.clone(),
            recipient_account_id: wrong_signer_intent.recipient_account_id.clone(),
            recipient_bank_cid: wrong_signer_intent.recipient_bank_cid.clone(),
            transfer_amount: wrong_signer_intent.amount,
            fee_amount: wrong_signer_intent.fee,
            // 64字节格式正确，但签名密钥不属于 payer_account_id，必须失败关闭。 / The 64-byte format is correct, but the signature key does not belong to payer_account_id and must fail to close.
            payer_sig: sign_intent(&other_pair, &wrong_signer_intent),
            payer_nonce: wrong_signer_intent.nonce,
            expires_at: wrong_signer_intent.expires_at,
        };
        let wrong_signer_batch: BoundedVec<_, _> =
            sp_std::vec![wrong_signer_item].try_into().unwrap();
        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                wrong_signer_batch.clone(),
                sign_batch(&bank_main(), 1, &wrong_signer_batch),
            ),
            Error::<Test>::InvalidL3Signature
        );

        let signed_intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x35),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob,
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let tampered_item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: signed_intent.tx_id,
            payer_account_id: signed_intent.payer_account_id.clone(),
            payer_bank_cid: signed_intent.payer_bank_cid.clone(),
            // 签名完成后把收款账户改成另一有效账户，重算出的签名消息必须不匹配。 / After the signature is completed, change the collection account to another valid account, and the recalculated signature message must not match.
            recipient_account_id: charlie,
            recipient_bank_cid: signed_intent.recipient_bank_cid.clone(),
            transfer_amount: signed_intent.amount,
            fee_amount: signed_intent.fee,
            payer_sig: sign_intent(&alice_pair, &signed_intent),
            payer_nonce: signed_intent.nonce,
            expires_at: signed_intent.expires_at,
        };
        let tampered_batch: BoundedVec<_, _> = sp_std::vec![tampered_item].try_into().unwrap();
        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                tampered_batch.clone(),
                sign_batch(&bank_main(), 1, &tampered_batch),
            ),
            Error::<Test>::InvalidL3Signature
        );

        let cross_operation_intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x36),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: signed_intent.recipient_account_id.clone(),
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let cross_operation_item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: cross_operation_intent.tx_id,
            payer_account_id: cross_operation_intent.payer_account_id.clone(),
            payer_bank_cid: cross_operation_intent.payer_bank_cid.clone(),
            recipient_account_id: cross_operation_intent.recipient_account_id.clone(),
            recipient_bank_cid: cross_operation_intent.recipient_bank_cid.clone(),
            transfer_amount: cross_operation_intent.amount,
            fee_amount: cross_operation_intent.fee,
            // 相同账户和载荷改用批次操作码签名，不能重放为 L3 支付授权。 / The same account and payload are signed with a batch operation code, and cannot be replayed for L3 payment authorization.
            payer_sig: sign_intent_with_op_tag(
                &alice_pair,
                &cross_operation_intent,
                primitives::sign::OP_SIGN_OFFCHAIN_BATCH,
            ),
            payer_nonce: cross_operation_intent.nonce,
            expires_at: cross_operation_intent.expires_at,
        };
        let cross_operation_batch: BoundedVec<_, _> =
            sp_std::vec![cross_operation_item].try_into().unwrap();
        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                cross_operation_batch.clone(),
                sign_batch(&bank_main(), 1, &cross_operation_batch),
            ),
            Error::<Test>::InvalidL3Signature
        );

        // 三次失败都必须整批回滚，不消费 nonce、序号或存款余额。 / Three failures must be rolled back in a whole batch, and nonce, serial number or deposit balance must not be consumed.
        assert_eq!(L3PaymentNonce::<Test>::get(&alice), 0);
        assert_eq!(LastClearingBatchSeq::<Test>::get(bank_cid()), 0);
        assert_eq!(
            DepositBalance::<Test>::get(bank_cid(), &alice),
            payer_balance_before
        );
    });
}

#[test]
fn submit_batch_rejects_wrong_batch_seq() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 1_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            100_000
        ));

        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x32),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount: intent.amount,
            fee_amount: intent.fee,
            payer_sig: sign_intent(&alice_pair, &intent),
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                2,
                batch.clone(),
                sign_batch(&bank_main(), 2, &batch)
            ),
            Error::<Test>::InvalidBatchSeq
        );
    });
}

#[test]
fn submit_batch_same_bank_end_to_end() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5); // 5 bp = 0.05%

        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 2_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);

        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            1_000_000
        ));

        // 10_000 分 × 5 bp / 10000 = 5 分,但按 runtime fee_config 最低 1 分,5 ≥ 1 → 5 分 / 10_000 points × 5 bp / 10000 = 5 points, but according to runtime fee_config minimum 1 point, 5 ≥ 1 → 5 points
        let transfer_amount = 10_000u128;
        let expected_fee = 5u128;

        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x42),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: transfer_amount,
            fee: expected_fee,
            nonce: 1,
            expires_at: 100,
        };
        let sig = sign_intent(&alice_pair, &intent);
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount,
            fee_amount: expected_fee,
            payer_sig: sig,
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        // 由管理员提交 / Submitted by the administrator
        let bank_total_before = BankTotalDeposits::<Test>::get(bank_cid());
        let pay_account_before = Balances::free_balance(bank_fee());
        let bank_clearing_balance_before = Balances::free_balance(bank_clearing());
        let bank_main_balance_before = Balances::free_balance(bank_main());

        assert_ok!(OffchainTx::submit_offchain_batch(
            RuntimeOrigin::signed(bank_admin()),
            bank_cid(),
            bank_role_code(),
            bank_main(),
            1,
            batch.clone(),
            sign_batch(&bank_main(), 1, &batch)
        ));

        // 付款方 DepositBalance 扣 (transfer + fee) / Payer DepositBalance deduction (transfer + fee)
        assert_eq!(
            DepositBalance::<Test>::get(bank_cid(), &alice),
            1_000_000 - (transfer_amount + expected_fee)
        );
        // 收款方 DepositBalance 加 transfer / Receiver DepositBalance plus transfer
        assert_eq!(
            DepositBalance::<Test>::get(bank_cid(), &bob),
            transfer_amount
        );
        // 同行场景:BankTotalDeposits 下降 fee(fee 流出到 pay_account) / Peer scenario: BankTotalDeposits decline fee (fee outflow to pay_account)
        assert_eq!(
            BankTotalDeposits::<Test>::get(bank_cid()),
            bank_total_before - expected_fee
        );
        // 清算账户 Balances 减 fee(转到 pay_account);主账户身份锚不受影响。 / Liquidation account Balances minus fee (transfer to pay_account); main account identity anchor is not affected.
        assert_eq!(
            Balances::free_balance(bank_clearing()),
            bank_clearing_balance_before - expected_fee
        );
        assert_eq!(
            Balances::free_balance(bank_main()),
            bank_main_balance_before
        );
        // 公民付账户先收本批手续费,再为这批手续费收益支付一次链上费(Step 3)。 / Citizen Pay account charges this batch of handling fee first, and then pays an on-chain fee for this batch of handling fee income (Step 3).
        // 本批累计手续费 = 单笔 fee = 5 → 链上费 max(round(5×0.1%),10) = 10 FEN。 / The cumulative handling fee of this batch = single fee = 5 → on-chain fee max(round(5×0.1%),10) = 10 FEN.
        let onchain_fee = primitives::fee_policy::calculate_onchain_fee(expected_fee);
        assert_eq!(
            Balances::free_balance(bank_fee()),
            pay_account_before + expected_fee - onchain_fee
        );
        // nonce 已消费 / Nonce has been consumed
        assert_eq!(L3PaymentNonce::<Test>::get(&alice), 1);
        // 批次序号只在 settlement 成功后推进。 / The batch serial number is only promoted after the settlement is successful.
        assert_eq!(LastClearingBatchSeq::<Test>::get(bank_cid()), 1);

        // 事件断言:最后几条里应有 PaymentSettled + ClearingBankBatchSettled / Event assertions: PaymentSettled + ClearingBankBatchSettled should be in the last few
        let events = frame_system::Pallet::<Test>::events();
        let event_names: sp_std::vec::Vec<_> =
            events.iter().map(|r| format!("{:?}", r.event)).collect();
        assert!(
            event_names.iter().any(|s| s.contains("PaymentSettled")),
            "missing PaymentSettled event; got {:?}",
            event_names
        );
        assert!(
            event_names
                .iter()
                .any(|s| s.contains("ClearingBankBatchSettled")),
            "missing ClearingBankBatchSettled event; got {:?}",
            event_names
        );

        // 防重放:同一 tx_id 再次提交应被拒 TxAlreadyProcessed。 / Anti-replay: The same tx_id resubmission should be rejected TxAlreadyProcessed.
        // 注意 nonce 必须递增(否则会先撞 `InvalidL3Nonce`),且 sig 重新 / Note that nonce must be incremented (otherwise it will hit `InvalidL3Nonce`) first, and sig again
        // 基于 nonce=2 的 signing_hash 签名,否则先撞 `InvalidL3Signature`。 / Based on the signing_hash signature of nonce=2, otherwise hit `InvalidL3Signature` first.
        let replay_intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            nonce: 2,
            ..intent.clone()
        };
        let replay_sig = sign_intent(&alice_pair, &replay_intent);
        let replay_item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: replay_intent.tx_id,
            payer_account_id: replay_intent.payer_account_id.clone(),
            payer_bank_cid: replay_intent.payer_bank_cid.clone(),
            recipient_account_id: replay_intent.recipient_account_id.clone(),
            recipient_bank_cid: replay_intent.recipient_bank_cid.clone(),
            transfer_amount,
            fee_amount: expected_fee,
            payer_sig: replay_sig,
            payer_nonce: replay_intent.nonce,
            expires_at: replay_intent.expires_at,
        };
        let replay_batch: BoundedVec<_, _> = sp_std::vec![replay_item].try_into().unwrap();
        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                2,
                replay_batch.clone(),
                sign_batch(&bank_main(), 2, &replay_batch)
            ),
            Error::<Test>::TxAlreadyProcessed
        );
    });
}

#[test]
fn batch_rejected_when_pay_account_cannot_pay_onchain_fee() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        // 公民付账户清零:本批手续费入账后仍不足以支付链上费(10 FEN)→ 整批 fail-closed。 / Citizen Pay account zeroing: After this batch of handling fees is entered into the account, it is still not enough to pay the on-chain fee (10 FEN) → the whole batch fail-closed.
        Balances::make_free_balance_be(&bank_fee(), 0);

        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 2_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            1_000_000
        ));

        let transfer_amount = 10_000u128;
        let expected_fee = 5u128;
        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x51),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: transfer_amount,
            fee: expected_fee,
            nonce: 1,
            expires_at: 100,
        };
        let sig = sign_intent(&alice_pair, &intent);
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount,
            fee_amount: expected_fee,
            payer_sig: sig,
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        // 链上费从公民付账户扣款失败 → 整批拒绝并回滚(账本/总存款/nonce/批次序号均无变化)。 / The on-chain fee failed to be deducted from the Citizen Pay account → the whole batch was rejected and rolled back (the account book/total deposit/nonce/batch serial number has not changed).
        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                batch.clone(),
                sign_batch(&bank_main(), 1, &batch)
            ),
            Error::<Test>::ClearingBatchOnchainFeeUnpaid
        );
        assert_eq!(DepositBalance::<Test>::get(bank_cid(), &alice), 1_000_000);
        assert_eq!(BankTotalDeposits::<Test>::get(bank_cid()), 1_000_000);
        assert_eq!(LastClearingBatchSeq::<Test>::get(bank_cid()), 0);
        assert_eq!(L3PaymentNonce::<Test>::get(&alice), 0);
    });
}

#[test]
fn submit_batch_rejects_user_bank_mismatch() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 1_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            100_000
        ));
        // 直接制造链上绑定与 item 声明不一致的状态,验证 settlement 会早拒。 / If the binding on the chain is inconsistent with the item declaration, the verification settlement will be rejected early.
        let other_bank_cid: crate::InstitutionCidNumber =
            b"OT999-SCB00-000000000-2026".to_vec().try_into().unwrap();
        UserBank::<Test>::insert(&bob, other_bank_cid);

        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x33),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount: intent.amount,
            fee_amount: intent.fee,
            payer_sig: sign_intent(&alice_pair, &intent),
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                batch.clone(),
                sign_batch(&bank_main(), 1, &batch)
            ),
            Error::<Test>::UserBankMismatch
        );
    });
}

#[test]
fn submit_batch_expired_intent_rejected() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 1_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            100_000
        ));

        // 故意把块高推到 expires_at 之后 / Deliberately push the block high to after expires_at
        System::set_block_number(200);

        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(9),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100, // 已过 / It has passed
        };
        let sig = sign_intent(&alice_pair, &intent);
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount: intent.amount,
            fee_amount: intent.fee,
            payer_sig: sig,
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                batch.clone(),
                sign_batch(&bank_main(), 1, &batch)
            ),
            Error::<Test>::ExpiredIntent
        );
    });
}

// ─── 测试:跨行结算 + 偿付护栏 ───────────────────────────────────────────── / ─── Test: Interbank settlement + repayment guardrail ───────────────────────────────────────

#[test]
fn submit_batch_cross_bank_end_to_end() {
    new_test_ext().execute_with(|| {
        // 费率按收款方清算行(BANK)取。 / THE RATE IS TAKEN ACCORDING TO THE RECIPIENT'S CLEARING BANK (BANK).
        seed_fee_rate(&bank_cid(), 5); // 5 个基点。 / 5 bp

        // 付款方 alice 绑第二家清算行 BANK2 并向其清算账户充值;收款方 bob 绑本行 BANK。 / The payer Alice binds the second clearing bank BANK2 and recharges to its clearing account; the recipient bob binds the bank's BANK.
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 2_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank2_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            1_000_000
        ));

        let transfer_amount = 10_000u128;
        let expected_fee = 5u128;
        let onchain_fee = primitives::fee_policy::calculate_onchain_fee(expected_fee);

        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x71),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank2_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: transfer_amount,
            fee: expected_fee,
            nonce: 1,
            expires_at: 100,
        };
        let sig = sign_intent(&alice_pair, &intent);
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount,
            fee_amount: expected_fee,
            payer_sig: sig,
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        // settlement 前基线(充值后):付款方行 BANK2 / 收款方行 BANK。 / Baseline before settlement (after recharge): BANK2 of the paying party / BANK of the receiving party.
        let payer_deposit_before = DepositBalance::<Test>::get(bank2_cid(), &alice);
        let bank2_total_before = BankTotalDeposits::<Test>::get(bank2_cid());
        let bank_total_before = BankTotalDeposits::<Test>::get(bank_cid());
        let payer_clearing_before = Balances::free_balance(bank2_clearing());
        let recipient_clearing_before = Balances::free_balance(bank_clearing());
        let recipient_fee_before = Balances::free_balance(bank_fee());

        // 批次提交给收款方清算行 BANK(收款方主导清算),由 BANK 管理员签名。 / Submit the batch to the payee's clearing bank BANK (payee-led clearing) and signed by the BANK administrator.
        assert_ok!(OffchainTx::submit_offchain_batch(
            RuntimeOrigin::signed(bank_admin()),
            bank_cid(),
            bank_role_code(),
            bank_main(),
            1,
            batch.clone(),
            sign_batch(&bank_main(), 1, &batch)
        ));

        // 账本:付款方行(BANK2)扣 本金+fee;收款方行(BANK)加 本金。 / Ledger: The paying bank (BANK2) deducts the principal + fee; the receiving bank (BANK) deducts the principal.
        assert_eq!(
            DepositBalance::<Test>::get(bank2_cid(), &alice),
            payer_deposit_before - (transfer_amount + expected_fee)
        );
        assert_eq!(
            DepositBalance::<Test>::get(bank_cid(), &bob),
            transfer_amount
        );
        assert_eq!(
            BankTotalDeposits::<Test>::get(bank2_cid()),
            bank2_total_before - (transfer_amount + expected_fee)
        );
        assert_eq!(
            BankTotalDeposits::<Test>::get(bank_cid()),
            bank_total_before + transfer_amount
        );

        // 资金:付款方清算账户流出 本金+fee;收款方清算账户收本金;收款方公民付账户收 fee 再付链上费。 / Funds: the principal + fee is withdrawn from the clearing account of the payer; the principal is collected from the clearing account of the receiving party; the Citizen Pay account of the receiving party collects the fee and then pays the on-chain fee.
        assert_eq!(
            Balances::free_balance(bank2_clearing()),
            payer_clearing_before - (transfer_amount + expected_fee)
        );
        assert_eq!(
            Balances::free_balance(bank_clearing()),
            recipient_clearing_before + transfer_amount
        );
        assert_eq!(
            Balances::free_balance(bank_fee()),
            recipient_fee_before + expected_fee - onchain_fee
        );
        // 跨行 fee 落收款方公民付账户,付款方公民付账户(BANK2)不参与。 / Cross-bank fee falls into the recipient's Citizen Pay account, and the payer's Citizen Pay account (BANK2) does not participate.
        assert_eq!(Balances::free_balance(bank2_fee()), 1_000_000);

        assert_eq!(L3PaymentNonce::<Test>::get(&alice), 1);
        // 批次序号按 actor(收款方 BANK)推进。 / The batch serial number is promoted according to actor (payee BANK).
        assert_eq!(LastClearingBatchSeq::<Test>::get(bank_cid()), 1);

        let events = frame_system::Pallet::<Test>::events();
        let names: sp_std::vec::Vec<_> = events.iter().map(|r| format!("{:?}", r.event)).collect();
        assert!(
            names.iter().any(|s| s.contains("PaymentSettled")),
            "missing PaymentSettled; got {:?}",
            names
        );
    });
}

#[test]
fn submit_batch_rejected_when_solvency_breached() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 2_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            1_000_000
        ));

        // 同行 debit = fee = 5;总存款 = 1_000_000。把清算账户压到 (总存款 + fee - 1), / Peer debit = fee = 5; total deposit = 1_000_000. Press the clearing account to (total deposit + fee - 1),
        // 扣款后 = 总存款 - 1 < 总存款 → 触发 SolvencyProtected(全额准备金护栏)。 / After deduction = total deposit - 1 < total deposit → trigger SolvencyProtected (full reserve guardrail).
        let total_deposits = BankTotalDeposits::<Test>::get(bank_cid());
        assert_eq!(total_deposits, 1_000_000);
        Balances::make_free_balance_be(&bank_clearing(), total_deposits + 5 - 1);

        let transfer_amount = 10_000u128;
        let expected_fee = 5u128;
        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x72),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: transfer_amount,
            fee: expected_fee,
            nonce: 1,
            expires_at: 100,
        };
        let sig = sign_intent(&alice_pair, &intent);
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount,
            fee_amount: expected_fee,
            payer_sig: sig,
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        assert_noop!(
            OffchainTx::submit_offchain_batch(
                RuntimeOrigin::signed(bank_admin()),
                bank_cid(),
                bank_role_code(),
                bank_main(),
                1,
                batch.clone(),
                sign_batch(&bank_main(), 1, &batch)
            ),
            Error::<Test>::SolvencyProtected
        );
        // 整批回滚:账本 / 总存款 / nonce / 批次序号均无变化。 / The whole batch rollback: the account book / total deposit / nonce / batch serial number has not changed.
        assert_eq!(DepositBalance::<Test>::get(bank_cid(), &alice), 1_000_000);
        assert_eq!(BankTotalDeposits::<Test>::get(bank_cid()), 1_000_000);
        assert_eq!(LastClearingBatchSeq::<Test>::get(bank_cid()), 0);
        assert_eq!(L3PaymentNonce::<Test>::get(&alice), 0);
    });
}

#[test]
fn submit_batch_solvency_boundary_exact_pass() {
    new_test_ext().execute_with(|| {
        seed_fee_rate(&bank_cid(), 5);
        let (alice, alice_pair) = new_l3_user(&[1u8; 32], 2_000_000);
        let (bob, _) = new_l3_user(&[2u8; 32], 1_000_000);
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(alice.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::bind_clearing_bank(
            RuntimeOrigin::signed(bob.clone()),
            bank_cid()
        ));
        assert_ok!(OffchainTx::deposit(
            RuntimeOrigin::signed(alice.clone()),
            1_000_000
        ));

        // 边界:清算账户 = 总存款 + fee → 扣 fee 后恰好 == 总存款,`>=` 通过。 / Boundary: Clearing account = total deposit + fee → After deducting fee, exactly == total deposit, `>=` pass.
        let total_deposits = BankTotalDeposits::<Test>::get(bank_cid());
        Balances::make_free_balance_be(&bank_clearing(), total_deposits + 5);

        let transfer_amount = 10_000u128;
        let expected_fee = 5u128;
        let intent = crate::batch_item::PaymentIntent::<AccountId32, u64> {
            tx_id: H256::repeat_byte(0x73),
            payer_account_id: alice.clone(),
            payer_bank_cid: bank_cid(),
            recipient_account_id: bob.clone(),
            recipient_bank_cid: bank_cid(),
            amount: transfer_amount,
            fee: expected_fee,
            nonce: 1,
            expires_at: 100,
        };
        let sig = sign_intent(&alice_pair, &intent);
        let item = OffchainBatchItem::<AccountId32, u64> {
            tx_id: intent.tx_id,
            payer_account_id: intent.payer_account_id.clone(),
            payer_bank_cid: intent.payer_bank_cid.clone(),
            recipient_account_id: intent.recipient_account_id.clone(),
            recipient_bank_cid: intent.recipient_bank_cid.clone(),
            transfer_amount,
            fee_amount: expected_fee,
            payer_sig: sig,
            payer_nonce: intent.nonce,
            expires_at: intent.expires_at,
        };
        let batch: BoundedVec<_, _> = sp_std::vec![item].try_into().unwrap();

        assert_ok!(OffchainTx::submit_offchain_batch(
            RuntimeOrigin::signed(bank_admin()),
            bank_cid(),
            bank_role_code(),
            bank_main(),
            1,
            batch.clone(),
            sign_batch(&bank_main(), 1, &batch)
        ));
        assert_eq!(LastClearingBatchSeq::<Test>::get(bank_cid()), 1);
    });
}

mod batch {
    use codec::Encode;
    use primitives::sign::{signing_message, OP_SIGN_OFFCHAIN_BATCH};
    use sp_core::H256;

    use crate::batch_item::*;
    use sp_runtime::AccountId32;

    fn acc(b: u8) -> AccountId32 {
        AccountId32::new([b; 32])
    }

    fn cid(s: &str) -> crate::InstitutionCidNumber {
        s.as_bytes().to_vec().try_into().expect("cid 长度须 <= 32")
    }

    #[test]
    fn signing_hash_is_deterministic() {
        let intent = PaymentIntent::<AccountId32, u32> {
            tx_id: H256::repeat_byte(9),
            payer_account_id: acc(1),
            payer_bank_cid: cid("BANK-A"),
            recipient_account_id: acc(3),
            recipient_bank_cid: cid("BANK-A"),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let h1 = intent.signing_hash();
        let h2 = intent.signing_hash();
        assert_eq!(h1, h2);
    }

    #[test]
    fn signing_hash_changes_with_any_field() {
        let base = PaymentIntent::<AccountId32, u32> {
            tx_id: H256::repeat_byte(9),
            payer_account_id: acc(1),
            payer_bank_cid: cid("BANK-A"),
            recipient_account_id: acc(3),
            recipient_bank_cid: cid("BANK-A"),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let base_hash = base.signing_hash();
        let assert_changed =
            |field_name: &str, mutate: fn(&mut PaymentIntent<AccountId32, u32>)| {
                let mut changed = base.clone();
                mutate(&mut changed);
                assert_ne!(
                    base_hash,
                    changed.signing_hash(),
                    "{field_name} 必须受签名保护"
                );
            };
        assert_changed("tx_id", |intent| intent.tx_id = H256::repeat_byte(10));
        assert_changed("payer_account_id", |intent| {
            intent.payer_account_id = acc(2)
        });
        assert_changed("payer_bank_cid", |intent| {
            intent.payer_bank_cid = cid("BANK-B")
        });
        assert_changed("recipient_account_id", |intent| {
            intent.recipient_account_id = acc(4)
        });
        assert_changed("recipient_bank_cid", |intent| {
            intent.recipient_bank_cid = cid("BANK-B")
        });
        assert_changed("amount", |intent| intent.amount = 10_001);
        assert_changed("fee", |intent| intent.fee = 6);
        assert_changed("nonce", |intent| intent.nonce = 2);
        assert_changed("expires_at", |intent| intent.expires_at = 101);
    }

    #[test]
    fn signing_hash_is_separated_from_other_operation_tags() {
        let intent = PaymentIntent::<AccountId32, u32> {
            tx_id: H256::repeat_byte(9),
            payer_account_id: acc(1),
            payer_bank_cid: cid("BANK-A"),
            recipient_account_id: acc(3),
            recipient_bank_cid: cid("BANK-A"),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        let encoded = intent.encode();
        assert_ne!(
            intent.signing_hash(),
            signing_message(OP_SIGN_OFFCHAIN_BATCH, &encoded),
            "相同 PaymentIntent 载荷在批次操作码下必须生成不同签名消息"
        );
    }

    // 金标向量。 / ─── golden vectors ────────────────────────────
    //
    // 目的:锁定 `PaymentIntent` 的 SCALE 编码布局 + signing_hash 算法,使 / Purpose: Pinned SCALE coding layout of `PaymentIntent` + signing_hash algorithm, so that
    // citizenapp `wallet/lib/payment.dart::NodePaymentIntent` 端的编码/哈希必须逐 / The encoding and hash of citizenapp wallet/lib/payment.dart::NodePaymentIntent must match
    // 字节一致。citizenapp 端 `wallet/test/payment_test.dart` 写入 / byte for byte. The citizenapp tests in wallet/test/payment_test.dart contain
    // **相同的 fixture + 相同的期望 hex**,任一端实现漂移 → 两端 CI 同时红。 / **The same fixture + the same expectation hex**, drift at any end → CI at both ends is red at the same time.
    //
    // 布局(变长,payer_bank_cid/recipient_bank_cid = Compact(len)||bytes CID): / Layout (length, payer_bank_cid/recipient_bank_cid = Compact(len)||bytes CID):
    //   tx_id(32) || payer_account_id(32) || payer_bank_cid(变长) || recipient_account_id(32) || / tx_id(32) || payer_account_id(32) || payer_bank_cid (length) || recipient_account_id(32) ||
    //   recipient_bank_cid(变长) || amount(u128 LE,16) || fee(u128 LE,16) || / recipient_bank_cid (lengthen) || amount(u128 LE,16) || fee(u128 LE,16) ||
    //   nonce(u64 LE,8) || expires_at(u32 LE,4)
    //
    // 签名域 = 4B 域头 `GMB(3B) || OP_SIGN_L3_PAY(0x15)` || encoded / Signature domain = 4B domain header `GMB(3B) || OP_SIGN_L3_PAY(0x15)` || encoded
    // → blake2_256 = 32 字节。CID 变长故无固定总长;金标锁 hash 而非长度。 / → blake2_256 = 32 bytes. CID becomes longer, so there is no fixed total length; golden fixtures lock hash instead of length.

    /// 把 `&[u8]` 转 hex(无 `0x` 前缀,小写),测试断言格式。 / Convert `&[u8]` to hex (no `0x` prefix, lowercase) to test the assertions format.
    fn hex_lower(bytes: &[u8]) -> sp_std::vec::Vec<u8> {
        let mut out = sp_std::vec::Vec::with_capacity(bytes.len() * 2);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for b in bytes {
            out.push(HEX[(*b >> 4) as usize]);
            out.push(HEX[(*b & 0x0F) as usize]);
        }
        out
    }

    fn assert_hex_eq(label: &str, bytes: &[u8], expected: &str) {
        let got = hex_lower(bytes);
        let got_str = core::str::from_utf8(&got).expect("hex ascii");
        assert_eq!(got_str, expected, "{label} hex mismatch");
    }

    /// Fixture 1:简单同行支付。所有定长字段用重复字节、金额 10_000 分 / 费 5 分 / Fixture 1: Simple peer payment. All fixed-length fields use duplicate bytes, the amount is 10_000 points / fee 5 points
    /// / nonce 1 / expires_at 100。
    #[test]
    fn golden_fixture1_simple_same_bank() {
        // 同行:payer_account_id/recipient_account_id 绑同一清算行 CID。signing_hash 是跨语言字节锁, / Peer: payer_account_id/recipient_account_id is tied to the same clearing line CID. signing_hash is a cross-language byte lock,
        // Dart `wallet/test/payment_test.dart` 用同一 CID fixture + 同一期望 hex。 / Dart wallet/test/payment_test.dart uses the same CID fixture and expected hex.
        let intent = PaymentIntent::<AccountId32, u32> {
            tx_id: H256::zero(),
            payer_account_id: acc(1),
            payer_bank_cid: cid("LN001-NRC0G-944805165-2026"),
            recipient_account_id: acc(3),
            recipient_bank_cid: cid("LN001-NRC0G-944805165-2026"),
            amount: 10_000,
            fee: 5,
            nonce: 1,
            expires_at: 100,
        };
        assert_hex_eq(
            "fixture1 signing_hash",
            &intent.signing_hash(),
            "4c0c52528976ee38e101769c27ee57a0e30e18939503271fb12a59b58df886fe",
        );
    }

    /// Fixture 2:跨行 + 大金额 + 大 nonce + 大 expires_at。锁字节序与字段位置。 / Fixture 2: Cross-bank + large amount + large nonce + large expires_at. Lock the byte order and the field position.
    #[test]
    fn golden_fixture2_cross_bank_big_values() {
        // 跨行 + 极值:payer_account_id/recipient_account_id 绑不同清算行 CID。 / Cross-bank + extreme value: payer_account_id/recipient_account_id binds different clearing line CID.
        let intent = PaymentIntent::<AccountId32, u32> {
            tx_id: H256::repeat_byte(0xFF),
            payer_account_id: acc(0x11),
            payer_bank_cid: cid("GD001-SFGF0-201206100-2026"),
            recipient_account_id: acc(0x22),
            recipient_bank_cid: cid("AH001-SFGF0-111111111-2026"),
            amount: u128::MAX,
            fee: u128::MAX,
            nonce: u64::MAX,
            expires_at: u32::MAX,
        };
        assert_hex_eq(
            "fixture2 signing_hash",
            &intent.signing_hash(),
            "38ba8205abb84ec9121b65c3ee618626972710063e8e6c48cec29b1121460e72",
        );
    }

    /// Fixture 3:零金额边界。tx_id 递增字节,其他保守。 / Fixture 3: Zero amount boundary. tx_id incremental bytes, others are conservative.
    #[test]
    fn golden_fixture3_zero_amount_incrementing_tx() {
        let mut tx_bytes = [0u8; 32];
        for (i, b) in tx_bytes.iter_mut().enumerate() {
            *b = i as u8; // 0x00..0x1F
        }
        let intent = PaymentIntent::<AccountId32, u32> {
            tx_id: H256::from(tx_bytes),
            payer_account_id: acc(0x55),
            payer_bank_cid: cid("BJ001-SFGF0-222222222-2026"),
            recipient_account_id: acc(0x66),
            recipient_bank_cid: cid("BJ001-SFGF0-222222222-2026"),
            amount: 0,
            fee: 0,
            nonce: 0,
            expires_at: 0,
        };
        assert_hex_eq(
            "fixture3 signing_hash",
            &intent.signing_hash(),
            "62405346ffba9e0a4b9d785cf399bfdfcdc1033270dbc8a7b4cbc9ba4e052c9f",
        );
    }
}

mod bank {
    use super::super::{Test, PROPERTY_ACCOUNT, PROPERTY_CID};
    // 使用实际公开入口检查同一组CID输入，不扩大生产私有函数可见性。 / Use the actual public entrance to check the same set of CID inputs without expanding the visibility of the production private function.
    fn accepts(cid: &[u8]) -> bool {
        PROPERTY_CID.with(|value| *value.borrow_mut() = Some(cid.to_vec()));
        let result = crate::bank_check::is_clearing_bank_account::<Test>(
            &sp_runtime::AccountId32::new(PROPERTY_ACCOUNT),
        );
        PROPERTY_CID.with(|value| *value.borrow_mut() = None);
        result
    }

    use crate::bank_check::*;

    #[test]
    fn subject_property_s_accepted() {
        assert!(accepts(b"AH001-SCB0V-123456789-2026"));
    }

    #[test]
    fn subject_property_f_accepted() {
        assert!(accepts(b"AH001-FCB0P-123456789-2026"));
    }

    #[test]
    fn subject_property_g_rejected() {
        assert!(!accepts(b"AH001-GCB0V-123456789-2026"));
    }

    #[test]
    fn subject_property_too_short_rejected() {
        assert!(!accepts(b"AH001"));
    }

    #[test]
    fn noop_impl_returns_none_and_inactive() {
        let addr: [u8; 32] = [0u8; 32];
        assert!(<() as CidAccountQuery<[u8; 32]>>::account_info(&addr).is_none());
        assert!(<() as CidAccountQuery<[u8; 32]>>::find_account(
            b"AH001-SCB0V-123456789-2026",
            b"main"
        )
        .is_none());
        assert!(!<() as CidAccountQuery<[u8; 32]>>::account_exists(&addr));
    }
}

mod fee {

    use crate::fee_config::*;

    #[test]
    fn seven_day_delay_uses_fixed_six_minute_block_calendar() {
        assert_eq!(primitives::pow_const::BLOCKS_PER_DAY, 240);
        assert_eq!(RATE_CHANGE_DELAY_BLOCKS, 1_680);
    }
}
