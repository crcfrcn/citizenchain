//! 验证多行开户、清算行确认和最终结算。
use super::*;
use crate::solvency::MIN_CAPITAL;
use crate::batch_item::{allocation_hash, approval_hash, authorized_hash, batch_signing_hash, debit_hash, proofs_hash, settlement_hash};
use crate::{ClosingAgreement, ClosingBatches, ClosingSeals, ClosingSignature, Debit, Debits};
use codec::Encode;

fn user() -> AccountId32 {
    AccountId32::from(user_pair().public())
}
fn user_pair() -> sr25519::Pair {
    sr25519::Pair::from_seed(&[1; 32])
}
fn signed() -> RuntimeOrigin {
    RuntimeOrigin::signed(user())
}
fn admin() -> RuntimeOrigin {
    RuntimeOrigin::signed(offbank_admin())
}
fn setup(amount: u128) {
    Balances::make_free_balance_be(&user(), 1_000_000);
    let capital = Balances::free_balance(offbank_reserve());
    assert_ok!(crate::deposit::credit::<Test>(&offbank_cid(),&offbank_admin(),0,capital));
    assert_ok!(OffbankTx::open(signed(), offbank_cid(), amount));
    RegistrationId::<Test>::insert(offbank_cid(), [5; 32]);
    let recipient = AccountId32::new([36; 32]);
    Accounts::<Test>::insert(offbank_cid(), &recipient, crate::Account::default());
    Accounts::<Test>::insert(offbank2_cid(), &recipient, crate::Account::default());
    ClearingPeers::<Test>::insert(offbank_cid(), offbank2_cid(), ());
    ClearingPeers::<Test>::insert(offbank2_cid(), offbank_cid(), ());
}
fn approval(amount: Option<u128>) -> Approval<u64> {
    let account = Accounts::<Test>::get(offbank_cid(), user()).unwrap();
    let mut a = Approval {
        deposit_id: account.deposit_id,
        withdraw_id: account.withdraw_id + u64::from(amount.is_some()),
        max_fee: if amount.is_some() { 10 } else { 0 },
        expires_at: 10,
        actor_role_code: offbank_role_code(),
        signer: offbank_admin(),
        debits: amount.map_or_else(Debits::default, |amount| {
            vec![Debit { source: user(), amount, fee: 10 }].try_into().unwrap()
        }),
        signature: vec![0; 64].try_into().unwrap(),
    };
    a.signature = offbank_admin_pair()
        .sign(&approval_hash::<Test>(
            System::block_hash(0),
            System::account_nonce(user()),
            &offbank_cid(),
            &user(),
            amount,
            &a,
        ))
        .0.to_vec().try_into().unwrap();
    a
}

#[test]
fn open_many_offbanks_and_close_independently() {
    new_test_ext().execute_with(|| {
        setup(0);
        assert_noop!(
            OffbankTx::open(signed(), offbank_cid(), 0),
            Error::<Test>::AlreadyOpen
        );
        assert_ok!(OffbankTx::open(signed(), offbank2_cid(), 2000));
        assert_eq!(OffbankAccountCount::<Test>::get(offbank_cid()), 1);
        let old = approval(None);
        assert_ok!(OffbankTx::close(signed(), offbank_cid(), old.clone()));
        assert!(!Accounts::<Test>::contains_key(offbank_cid(), user()));
        assert_eq!(OffbankAccountCount::<Test>::get(offbank_cid()), 0);
        assert_eq!(
            Accounts::<Test>::get(offbank2_cid(), user())
                .unwrap()
                .deposit_id,
            1
        );
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank2_cid()), 2000);
        // 模拟下一笔已签交易在系统扩展中递增 nonce。
        System::inc_account_nonce(user());
        assert_ok!(OffbankTx::open(signed(), offbank_cid(), 0));
        assert_noop!(
            OffbankTx::close(signed(), offbank_cid(), old),
            Error::<Test>::InvalidApproval
        );
    });
}
#[test]
fn failed_open_is_atomic() {
    new_test_ext().execute_with(|| {
        assert!(OffbankTx::open(signed(), offbank_cid(), 1000).is_err());
        assert!(!Accounts::<Test>::contains_key(offbank_cid(), user()));
        assert_eq!(OffbankAccountCount::<Test>::get(offbank_cid()), 0);
        assert!(OffbankTx::open(signed(), Default::default(), 0).is_err());
        assert_noop!(
            OffbankTx::deposit(signed(), offbank_cid(), 1),
            Error::<Test>::NotOpen
        );
    });
}
#[test]
fn approval_rejects_oversize_and_non_envelope_proofs() {
    new_test_ext().execute_with(|| {
        setup(3000);
        let mut proof = approval(Some(500));
        for n in [0usize,63,65,3309,5260] {
            proof.signature = vec![1u8;n].try_into().unwrap();
            assert_noop!(OffbankTx::withdraw(signed(),offbank_cid(),500,proof.clone()),Error::<Test>::InvalidApproval);
        }
        assert!(crate::OperatorProof::try_from(vec![1u8;5262]).is_err());
    });
}

#[test]
fn approval_scope_expiry_and_sequence() {
    new_test_ext().execute_with(|| {
        setup(5000);
        let close = approval(None);
        assert_ok!(OffbankTx::deposit(signed(), offbank_cid(), 1000));
        assert_noop!(
            OffbankTx::close(signed(), offbank_cid(), close),
            Error::<Test>::InvalidSequence
        );
        let a = approval(Some(1000));
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank_cid(), 999, a.clone()),
            Error::<Test>::InvalidApproval
        );
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank2_cid(), 1000, a.clone()),
            Error::<Test>::NotOpen
        );
        let mut forged = a.clone();
        forged.signature[0] ^= 1;
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank_cid(), 1000, forged),
            Error::<Test>::InvalidApproval
        );
        let before = Balances::free_balance(user());
        assert_ok!(OffbankTx::withdraw(signed(), offbank_cid(), 1000, a.clone()));
        assert_eq!(Balances::free_balance(user()), before + 1000);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 4990);
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank_cid(), 1000, a),
            Error::<Test>::InvalidSequence
        );
        let expired = approval(Some(500));
        System::set_block_number(10);
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank_cid(), 500, expired),
            Error::<Test>::ExpiredApproval
        );
    });
}
#[test]
fn uncovered_liabilities_reject_open_deposit_and_both_batch_sides() {
    new_test_ext().execute_with(|| {
        OffbankTotalDeposits::<Test>::insert(offbank_cid(), 2);
        Balances::make_free_balance_be(&offbank_reserve(), 1);
        assert_noop!(
            OffbankTx::open(signed(), offbank_cid(), 0),
            Error::<Test>::SolvencyProtected
        );
        OffbankTotalDeposits::<Test>::remove(offbank_cid());
        Balances::make_free_balance_be(&offbank_reserve(), MIN_CAPITAL);
        setup(3000);
        Balances::make_free_balance_be(&offbank_reserve(), 2999);
        assert_noop!(
            OffbankTx::deposit(signed(), offbank_cid(), 1),
            Error::<Test>::SolvencyProtected
        );
        assert_noop!(
            submit(batch(vec![cross()], 1), admin()),
            Error::<Test>::SolvencyProtected
        );
        Balances::make_free_balance_be(&offbank_reserve(), MIN_CAPITAL + 3000);
        OffbankTotalDeposits::<Test>::insert(offbank2_cid(), 2);
        Balances::make_free_balance_be(&offbank2_offbank(), 1);
        assert_noop!(
            submit(batch(vec![cross()], 1), admin()),
            Error::<Test>::SolvencyProtected
        );
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 3000);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank2_cid()), 2);
    });
}

#[test]
fn reserve_boundary_and_fee_rollback() {
    new_test_ext().execute_with(|| {
        setup(1010);
        let a = approval(Some(1000));
        Balances::make_free_balance_be(&offbank_reserve(), 1009);
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank_cid(), 1000, a.clone()),
            Error::<Test>::SolvencyProtected
        );
        Balances::make_free_balance_be(&offbank_reserve(), MIN_CAPITAL + 1010);
        assert_ok!(OffbankTx::withdraw(signed(), offbank_cid(), 1000, a));
        assert_eq!(Balances::free_balance(offbank_reserve()), MIN_CAPITAL);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 0);
        assert_ok!(OffbankTx::close(signed(), offbank_cid(), approval(None)));
    });
}

fn merchant() -> Item {
    Item {
        recipient_subject: Recipient::Institution(offbank2_cid()),
        recipient_account_id: offbank2_pay(),
        amount: 1000,
        fee: 10,
    }
}
fn cross() -> Item {
    Item {
        recipient_subject: Recipient::Offbank(offbank2_cid()),
        recipient_account_id: offbank2_offbank(),
        amount: 500,
        fee: 0,
    }
}
fn batch(mut items: Vec<Item>, seq: u64) -> Call<Test> {
    use qr_protocol::sign::mandate::{Authorization, OffbankPay, ORGANIZATION, PERSON};
    let genesis = System::block_hash(0);
    let deadline = 1_800_002_000_000;
    let recipient = AccountId32::new([36; 32]);
    let mut index = None;
    let mut proofs = Vec::new();
    items.sort_by(|a,b| a.recipient_account_id.cmp(&b.recipient_account_id));
    for (i,item) in items.iter().enumerate() {
        let request_id = [seq.wrapping_add(i as u64 + 1) as u8; 32];
        let (mandate, payload, digest) = match &item.recipient_subject {
            Recipient::Offbank(bank) => {
                index = Some((bank.clone(), allocation_hash(genesis, &offbank_cid(), seq, bank,
                    &[(request_id, recipient.clone(), item.amount)])));
                let pay = OffbankPay { genesis_hash:genesis.into(), offbank_cid:OFFBANK_CID.to_vec(),
                    payer_account_id:user().into(), recipient_offbank_cid:bank.to_vec(),
                    recipient_account_id:recipient.clone().into(), amount:item.amount, max_fee:item.fee,
                    request_id, valid_until_ms:deadline-2_100_000, registration_id:[5;32],
                    expires_at_ms:deadline+1_000_000 };
                (false,pay.encode(),pay.digest())
            }
            Recipient::Institution(cid) if cid==&offbank_cid() && item.amount==0 => {
                let pay = OffbankPay { genesis_hash:genesis.into(), offbank_cid:OFFBANK_CID.to_vec(),
                    payer_account_id:user().into(), recipient_offbank_cid:OFFBANK_CID.to_vec(),
                    recipient_account_id:recipient.clone().into(), amount:1, max_fee:item.fee,
                    request_id, valid_until_ms:deadline, registration_id:[5;32], expires_at_ms:deadline+86400000 };
                (false,pay.encode(),pay.digest())
            }
            Recipient::Institution(cid) | Recipient::Person(cid) => {
                let kind = if matches!(item.recipient_subject, Recipient::Person(_)) { PERSON } else { ORGANIZATION };
                let a = Authorization { genesis_hash:genesis.into(), offbank_cid:OFFBANK_CID.to_vec(),
                    payer_cid:b"CN220-CTZN2-198805200-2026".to_vec(), payer_account_id:user().into(),
                    recipient_subject:(kind,cid.to_vec()), recipient_account_id:item.recipient_account_id.clone().into(),
                    amount:item.amount, max_fee:item.fee, authorization_id:request_id, immediate:true,
                    valid_until_ms:deadline, registration_id:[5;32], recipient_offbank_cid:Vec::new(),
                    total_limit:item.amount.saturating_add(item.fee), expires_at_ms:deadline };
                (true,a.encode(),a.digest())
            }
        };
        proofs.push(crate::PaymentProof { request_id, mandate, payload:payload.try_into().unwrap(),
            signature:user_pair().sign(&digest).0.to_vec().try_into().unwrap(),
            debits:vec![Debit{source:user(),amount:item.amount.max(1),fee:item.fee}].try_into().unwrap() });
    }
    let index: Vec<_> = index.into_iter().collect();
    let hash = authorized_hash(settlement_hash(&items,&index),proofs_hash(&proofs));
    let amount = items.iter().fold(0u128, |amount,item| amount.saturating_add(item.amount));
    let fee = items.iter().fold(0u128, |fee,item| fee.saturating_add(item.fee));
    let debits: Debits = if amount == 0 && fee == 0 {
        Default::default()
    } else {
        vec![Debit { source: user(), amount, fee }].try_into().unwrap()
    };
    let digest = batch_signing_hash::<Test>(
        System::block_hash(0),
        &offbank_cid(),
        &offbank_role_code(),
        &offbank_main(),
        seq,
        &hash,
        &items,
        debit_hash(&debits),
    );
    Call::settle {
        actor_cid_number: offbank_cid(),
        actor_role_code: offbank_role_code(),
        institution_account_id: offbank_main(),
        batch_seq: seq,
        batch_hash: hash,
        batch: items.try_into().unwrap(),
        debits,
        proofs: proofs.try_into().unwrap(),
        batch_signature: offbank_admin_pair()
            .sign(&digest)
            .0
            .to_vec()
            .try_into()
            .unwrap(),
    }
}
fn submit(call: Call<Test>, origin: RuntimeOrigin) -> sp_runtime::DispatchResult {
    use frame_support::traits::UnfilteredDispatchable;
    call.dispatch_bypass_filter(origin)
        .map(|_| ())
        .map_err(|e| e.error)
}

#[test]
fn closing_cannot_seal_while_a_registered_peer_remains() {
    new_test_ext().execute_with(|| {
        setup(3000);
        entitybase::institution::closing::Jobs::insert(&offbank_cid(),
            entitybase::institution::closing::Job { started: 1 });
        assert_noop!(OffbankTx::seal_closing(admin(), offbank_cid(), offbank_role_code(), [5;32], 0),
            Error::<Test>::InvalidClosingAgreement);
        let original = batch(vec![cross()], 1);
        assert_noop!(submit(original, admin()), Error::<Test>::InvalidClosingAgreement);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 3000);
        assert!(!ClosingSeals::<Test>::contains_key(offbank_cid()));
    });
}

#[test]
fn closing_pair_requires_two_signatures_and_drains_only_the_approved_original_batch() {
    use entitybase::institution::closing::{Job, Jobs};
    new_test_ext().execute_with(|| {
        setup(3000);
        let bank = offbank_cid();
        let other = offbank2_cid();
        let peer_key = offbank2_admin_pair();
        let bank_key = offbank_admin_pair();
        RegistrationId::<Test>::insert(&other, [6;32]);
        ClearingPeers::<Test>::remove(&bank, &other);
        ClearingPeers::<Test>::remove(&other, &bank);
        let approve = |agreement: ClosingAgreement| {
            let signed = |key: &sr25519::Pair| ClosingSignature {
                role: offbank_role_code(), signer: key.public().into(),
                signature: key.sign(&agreement.digest(System::block_hash(0))).0.to_vec().try_into().unwrap(),
            };
            let (own, peer) = (signed(&bank_key), signed(&peer_key));
            OffbankTx::confirm_closing(admin(), agreement, own, peer)
        };
        let mut agreement = ClosingAgreement {
            bank: bank.clone(), peer: other.clone(), bank_registration:[5;32], peer_registration:[6;32],
            bank_seq:0, peer_seq:0, cutoff:0, batch_hash:None,
        };
        let mut wrong = agreement.clone();
        wrong.peer_registration = [9;32];
        assert_noop!(approve(wrong), Error::<Test>::InvalidClosingAgreement);
        assert_noop!(submit(batch(vec![cross()],1),admin()),Error::<Test>::InvalidRecipient);
        assert_ok!(approve(agreement.clone()));
        Jobs::insert(&bank, Job { started: 1 });
        agreement.cutoff = 1;
        let accepted = batch(vec![cross()], 1);
        let Call::settle { batch_hash,.. } = &accepted else { unreachable!() };
        assert_noop!(submit(accepted.clone(),admin()), Error::<Test>::InvalidClosingAgreement);
        agreement.batch_hash = Some(*batch_hash);
        assert_ok!(approve(agreement.clone()));
        assert_ok!(submit(accepted,admin()));
        assert_eq!(OffbankTotalDeposits::<Test>::get(&other), 500);
        assert!(!ClosingBatches::<Test>::contains_key(&bank,&other));
        agreement.bank_seq = 1;
        agreement.batch_hash = None;
        assert_ok!(approve(agreement));
        assert_ok!(OffbankTx::seal_closing(admin(), bank.clone(), offbank_role_code(), [5;32], 1));
        assert_eq!(ClosingSeals::<Test>::get(bank), Some(1));
    });
}

#[test]
fn deregistration_refunds_original_source_and_routes_missing_wallet_to_fund() {
    new_test_ext().execute_with(|| {
        let cid = offbank_cid();
        let reserve = offbank_reserve();
        let existing = user();
        let missing = AccountId32::new([87;32]);
        let fund = offbank2_pay();
        Balances::make_free_balance_be(&reserve, 900);
        Balances::make_free_balance_be(&existing, 1_000);
        assert!(!frame_system::Account::<Test>::contains_key(&missing));
        let fund_before = Balances::free_balance(&fund);
        assert_ok!(crate::deposit::credit::<Test>(&cid,&existing,300,0));
        assert_ok!(crate::deposit::credit::<Test>(&cid,&missing,500,0));
        assert_noop!(crate::deposit::refund::<Test>(&cid,&reserve,&fund,2),Error::<Test>::RefundIncomplete);
        assert_ok!(crate::deposit::credit::<Test>(&cid,&existing,0,100));
        assert_noop!(crate::deposit::refund::<Test>(&cid,&reserve,&fund,1),Error::<Test>::RefundIncomplete);
        assert_ok!(crate::deposit::refund::<Test>(&cid,&reserve,&fund,2));
        assert_eq!(Balances::free_balance(&existing),1_400);
        assert_eq!(Balances::free_balance(&fund),fund_before+500);
        assert_eq!(Balances::free_balance(&reserve),0);
        assert!(ReserveFunds::<Test>::iter_prefix(&cid).next().is_none());
        assert!(ReserveCapital::<Test>::iter_prefix(&cid).next().is_none());
    });
}
#[test]
fn settle_merchants_and_interbank_net_once() {
    new_test_ext().execute_with(|| {
        setup(3000);
        let call = batch(vec![merchant(), cross()], 1);
        let before = Balances::free_balance(offbank2_pay());
        assert_noop!(
            submit(call.clone(), signed()),
            Error::<Test>::UnauthorizedAdmin
        );
        assert_ok!(submit(call.clone(), admin()));
        assert_eq!(Balances::free_balance(offbank2_pay()), before + 1000);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 1490);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank2_cid()), 500);
        assert_noop!(submit(call, admin()), Error::<Test>::InvalidBatchSeq);
        assert_noop!(
            submit(batch(vec![merchant()], 3), admin()),
            Error::<Test>::InvalidBatchSeq
        );
    });
}
#[test]
fn batch_rejects_tampering_duplicate_and_partial_settlement() {
    new_test_ext().execute_with(|| {
        setup(5000);
        let mut call = batch(vec![merchant()], 1);
        if let Call::settle { batch_hash, .. } = &mut call {
            *batch_hash = H256::zero();
        }
        assert_noop!(submit(call, admin()), Error::<Test>::InvalidBatchSignature);
        assert_noop!(
            submit(batch(vec![merchant(), merchant()], 1), admin()),
            Error::<Test>::DuplicateRecipient
        );
        let mut bad = merchant();
        bad.recipient_account_id = user();
        assert_noop!(
            submit(batch(vec![cross(), bad], 1), admin()),
            Error::<Test>::InvalidUserProof
        );
        FAIL_CHARGE.set(true);
        assert_noop!(
            submit(batch(vec![merchant()], 1), admin()),
            Error::<Test>::OffbankBatchOnchainFeeUnpaid
        );
    });
}

#[test]
fn administrator_signature_cannot_replace_wallet_proof_and_revocation_stops_settlement() {
    new_test_ext().execute_with(|| {
        setup(5000);
        let call = batch(vec![merchant()], 1);
        let mut unsigned = call.clone();
        if let Call::settle { proofs, .. } = &mut unsigned {
            proofs[0].signature = offbank_admin_pair().sign(&[1;32]).0.to_vec().try_into().unwrap();
        }
        assert_noop!(submit(unsigned, admin()), Error::<Test>::InvalidUserProof);
        let authorization_id = match &call {
            Call::settle { proofs, .. } => proofs[0].request_id,
            _ => unreachable!(),
        };
        assert_ok!(OffbankTx::revoke(signed(), offbank_cid(), [5;32], authorization_id));
        assert_noop!(submit(call, admin()), Error::<Test>::MandateUnavailable);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 5000);
        assert_eq!(LastOffbankBatchSeq::<Test>::get(offbank_cid()), 0);
    });
}
fn proofs(amount: u128) -> Vec<crate::RoleApproval<AccountId32>> {
    proofs_for_port(amount, 9944)
}

#[test]
fn a_new_admin_batch_cannot_charge_the_same_wallet_receipt_again() {
    new_test_ext().execute_with(|| {
        setup(5000);
        let original = batch(vec![merchant()], 1);
        assert_ok!(submit(original.clone(), admin()));
        let mut replay = original;
        if let Call::settle {
            batch_seq, batch_hash, batch, debits, batch_signature, ..
        } = &mut replay {
            *batch_seq = 2;
            let digest = batch_signing_hash::<Test>(
                System::block_hash(0), &offbank_cid(), &offbank_role_code(),
                &offbank_main(), *batch_seq, batch_hash, batch, debit_hash(debits),
            );
            *batch_signature = offbank_admin_pair().sign(&digest).0.to_vec().try_into().unwrap();
        }
        assert_noop!(submit(replay, admin()), Error::<Test>::PaymentAlreadyUsed);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 3990);
        assert_eq!(LastOffbankBatchSeq::<Test>::get(offbank_cid()), 1);
    });
}

fn proofs_for_port(amount: u128, port: u16) -> Vec<crate::RoleApproval<AccountId32>> {
    registration_proofs(&crate::batch_item::registration_payload(
        System::block_hash(0),
        &offbank_cid(),
        &offbank_role_code(),
        &offbank_admin(),
        b"12D3KooW12345678901234567890123456789012345678",
        b"offbank.example",
        port,
        amount,
        [1; 32],
        600,
        System::account_nonce(offbank_admin()),
    ))
}

#[test]
fn registration_approval_golden() {
    let data = crate::batch_item::registration_payload(
        [17u8; 32],
        b"AH001-SCB0N-202605010-2026",
        b"LR",
        &AccountId32::new([1; 32]),
        b"12D3KooW12345678901234567890123456789012345678",
        b"offbank.example",
        9944,
        MIN_CAPITAL,
        [7; 32],
        1_900_000_000,
        1u32,
    );
    let signer = crate::ConfigurationSigner {
        role: b"LR".to_vec(),
        person: b"CN220-CTZN2-198805200-2026".to_vec(),
    };
    let message = crate::batch_item::approval_message(&data, &signer);
    assert_eq!(
        crate::batch_item::management_digest(&message),
        [
            30, 168, 206, 123, 2, 180, 143, 158, 31, 219, 142, 248, 243, 83, 97, 185,
            30, 44, 12, 212, 238, 126, 222, 68, 82, 83, 93, 46, 158, 198, 66, 167
        ]
    );
}

#[test]
fn endpoint_approval_matches_wallet_golden() {
    let who = AccountId32::new([1; 32]);
    let node = crate::OffbankNodeInfo {
        peer_id: b"12D3KooW12345678901234567890123456789012345678".to_vec().try_into().unwrap(),
        rpc_domain: b"offbank.example".to_vec().try_into().unwrap(),
        rpc_port: 9944,
        registered_at: 1u64,
        registrar_account_id: who.clone(),
    };
    let payload = crate::batch_item::endpoint_payload(
        [17u8; 32], b"AH001-SCB0N-202605010-2026", b"LR", &who, &node, [3; 32],
        b"new.example", 9443, [7; 32], 1_900_000_000, 1u32,
    );
    let seat = crate::ConfigurationSigner {role: b"LR".to_vec(), person: b"CN220-CTZN2-198805200-2026".to_vec()};
    assert_eq!(crate::batch_item::management_digest(&crate::batch_item::approval_message(&payload, &seat)),
        [34, 169, 207, 180, 107, 99, 65, 158, 237, 72, 174, 41, 236, 236, 175, 23, 13, 165, 106, 51, 255, 27, 192, 88, 233, 113, 138, 61, 208, 10, 188, 101]);
}

#[test]
fn offbank_https_ports() {
    new_test_ext().execute_with(|| {
        let domain = || b"offbank.example".to_vec().try_into().unwrap();
        let register = |port| OffbankTx::register_offbank(
            admin(), offbank_cid(), offbank_role_code(),
            b"12D3KooW12345678901234567890123456789012345678".to_vec().try_into().unwrap(),
            domain(), port, MIN_CAPITAL, [1; 32], 600, proofs_for_port(MIN_CAPITAL, port),
        );
        let update = |port| OffbankTx::update_offbank(
            admin(), offbank_cid(), offbank_role_code(), domain(), port, [1; 32], 600, endpoint_proofs(port),
        );
        for port in [0, 80, 442, 444, 1023] {
            assert_noop!(register(port), Error::<Test>::InvalidRpcPort);
        }
        assert_ok!(register(443));
        assert_eq!(OffbankNodes::<Test>::get(offbank_cid()).unwrap().rpc_port, 443);
        for port in [0, 80, 442, 444, 1023] {
            assert_noop!(update(port), Error::<Test>::InvalidRpcPort);
        }
        for port in [1024, 8443, u16::MAX, 443] {
            assert_ok!(update(port));
            assert_eq!(OffbankNodes::<Test>::get(offbank_cid()).unwrap().rpc_port, port);
        }
    });
}

#[test]
fn registration_capital_and_binding() {
    new_test_ext().execute_with(|| {
        let register = |amount, approvals| {
            OffbankTx::register_offbank(
                admin(),
                offbank_cid(),
                offbank_role_code(),
                b"12D3KooW12345678901234567890123456789012345678"
                    .to_vec()
                    .try_into()
                    .unwrap(),
                b"offbank.example".to_vec().try_into().unwrap(),
                9944,
                amount,
                [1; 32],
                600,
                approvals,
            )
        };
        let before = Balances::free_balance(offbank_reserve());
        let payer = Balances::free_balance(offbank_admin());
        let main = Balances::free_balance(offbank_main());
        assert_noop!(
            register(MIN_CAPITAL - 1, proofs(MIN_CAPITAL - 1)),
            Error::<Test>::CapitalTooLow
        );
        assert_noop!(
            register(MIN_CAPITAL, vec![]),
            Error::<Test>::InvalidApproval
        );
        assert_noop!(
            register(MIN_CAPITAL + 1, proofs(MIN_CAPITAL)),
            Error::<Test>::InvalidApproval
        );
        assert!(register(payer + 1, proofs(payer + 1)).is_err());
        assert!(!OffbankNodes::<Test>::contains_key(offbank_cid()));
        assert_ok!(register(MIN_CAPITAL + 1, proofs(MIN_CAPITAL + 1)));
        assert_eq!(
            Balances::free_balance(offbank_admin()),
            payer - MIN_CAPITAL - 1
        );
        assert_eq!(
            Balances::free_balance(offbank_reserve()),
            before + MIN_CAPITAL + 1
        );
        assert_eq!(Balances::free_balance(offbank_main()), main);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 0);
        assert_noop!(
            register(MIN_CAPITAL, proofs(MIN_CAPITAL)),
            Error::<Test>::OffbankAlreadyRegistered
        );
        assert!(!crate::solvency::can_withdraw(u128::MAX, u128::MAX, 0));
    });
}

fn endpoint_proofs(port: u16) -> Vec<crate::RoleApproval<AccountId32>> {
    let cid = offbank_cid();
    let info = OffbankNodes::<Test>::get(&cid).unwrap();
    registration_proofs(&crate::batch_item::endpoint_payload(
        System::block_hash(0), &cid, &offbank_role_code(), &offbank_admin(), &info,
        RegistrationId::<Test>::get(&cid).unwrap(), b"offbank.example", port, [1; 32],
        600, System::account_nonce(offbank_admin()),
    ))
}

fn exit_proofs(amount: u128) -> Vec<crate::RoleApproval<AccountId32>> {
    let info = OffbankNodes::<Test>::get(offbank_cid()).unwrap();
    registration_proofs(&crate::batch_item::exit_payload(
        System::block_hash(0),
        &offbank_cid(),
        &offbank_role_code(),
        &offbank_admin(),
        &info,
        RegistrationId::<Test>::get(offbank_cid()).unwrap(),
        &offbank_reserve(),
        &offbank_main(),
        amount,
        [1; 32],
        600,
        System::account_nonce(offbank_admin()),
    ))
}
#[test]
fn management_and_exit_require_clear_accounts() {
    new_test_ext().execute_with(|| {
        let peer: crate::OffbankPeerId = b"12D3KooW12345678901234567890123456789012345678"
            .to_vec()
            .try_into()
            .unwrap();
        let domain = || b"offbank.example".to_vec().try_into().unwrap();
        assert_ok!(OffbankTx::register_offbank(
            admin(),
            offbank_cid(),
            offbank_role_code(),
            peer.clone(),
            domain(),
            9944,
            MIN_CAPITAL,
            [1; 32],
            600,
            proofs(MIN_CAPITAL)
        ));
        let update = |proofs| OffbankTx::update_offbank(admin(), offbank_cid(),
            offbank_role_code(), domain(), 9945, [1; 32], 600, proofs);
        let info = OffbankNodes::<Test>::get(offbank_cid()).unwrap();
        let registration = RegistrationId::<Test>::get(offbank_cid());
        let capital = Balances::free_balance(offbank_reserve());
        let endpoint_approvals = endpoint_proofs(9945);
        assert_noop!(update(vec![endpoint_approvals[0].clone()]), Error::<Test>::InvalidApproval);
        assert_noop!(update(vec![endpoint_approvals[0].clone(); 2]), Error::<Test>::InvalidApproval);
        assert_noop!(update(endpoint_proofs(9946)), Error::<Test>::InvalidApproval);
        assert_noop!(update(proofs(MIN_CAPITAL)), Error::<Test>::InvalidApproval);
        assert_eq!(OffbankNodes::<Test>::get(offbank_cid()).unwrap().rpc_port, info.rpc_port);
        assert_ok!(update(endpoint_approvals.clone()));
        assert_noop!(update(endpoint_approvals), Error::<Test>::InvalidApproval);
        assert_eq!(RegistrationId::<Test>::get(offbank_cid()), registration);
        assert_eq!(Balances::free_balance(offbank_reserve()), capital);
        assert!(OffbankTx::max_fee(signed(), 10).is_err());
        assert_ok!(OffbankTx::max_fee(RuntimeOrigin::root(), 10));
        assert_ok!(OffbankTx::fee_rate(
            admin(),
            offbank_cid(),
            offbank_role_code(),
            offbank_main(),
            10
        ));
        assert_ok!(OffbankTx::max_fee(RuntimeOrigin::root(), 5));
        assert_noop!(
            OffbankTx::fee_rate(admin(), offbank_cid(), offbank_role_code(), offbank_main(), 6),
            Error::<Test>::InvalidL2FeeRate
        );
        crate::fee_config::activate_pending_rates::<Test>(1681);
        assert_eq!(crate::fee_config::current_rate_bp::<Test>(&offbank_cid()), 5);
        setup(0);
        ClearingPeers::<Test>::remove(offbank_cid(), offbank2_cid());
        ClearingPeers::<Test>::remove(offbank2_cid(), offbank_cid());
        let amount = Balances::free_balance(offbank_reserve());
        let before = Balances::free_balance(offbank_main());
        let sign = exit_proofs(amount);
        let remove = || {
            OffbankTx::unregister_offbank(
                admin(),
                offbank_cid(),
                offbank_role_code(),
                amount,
                [1; 32],
                600,
                sign.clone(),
            )
        };
        assert_noop!(remove(), Error::<Test>::OutstandingAccounts);
        assert_ok!(OffbankTx::close(signed(), offbank_cid(), approval(None)));
        OffbankTotalDeposits::<Test>::insert(offbank_cid(), 1);
        assert_noop!(remove(), Error::<Test>::SolvencyProtected);
        OffbankTotalDeposits::<Test>::remove(offbank_cid());
        assert_noop!(
            OffbankTx::unregister_offbank(
                admin(),
                offbank_cid(),
                offbank_role_code(),
                amount,
                [1; 32],
                600,
                proofs(amount)
            ),
            Error::<Test>::InvalidApproval
        );
        Balances::make_free_balance_be(&offbank_reserve(), amount + 1);
        assert_noop!(remove(), Error::<Test>::SolvencyProtected);
        Balances::make_free_balance_be(&offbank_reserve(), amount);
        use frame_support::traits::{LockableCurrency, WithdrawReasons};
        Balances::set_lock(
            *b"exitlock",
            &offbank_reserve(),
            amount,
            WithdrawReasons::all(),
        );
        assert!(remove().is_err());
        assert_eq!(Balances::free_balance(offbank_main()), before);
        assert!(OffbankNodes::<Test>::contains_key(offbank_cid()));
        Balances::remove_lock(*b"exitlock", &offbank_reserve());
        assert_ok!(remove());
        assert_eq!(Balances::free_balance(offbank_main()), before + amount);
        assert_eq!(Balances::free_balance(offbank_reserve()), 0);
        assert!(!RegistrationId::<Test>::contains_key(offbank_cid()));
        assert!(!NodePeerToInstitution::<Test>::contains_key(peer));
        assert_noop!(remove(), Error::<Test>::OffbankNodeNotFound);
    });
}

#[test]
fn stale_and_foreign_offbank_confirmations_cannot_spend() {
    new_test_ext().execute_with(|| {
        setup(3000);
        assert_ok!(OffbankTx::open(signed(), offbank2_cid(), 3000));
        let a = approval(Some(500));
        assert!(OffbankTx::withdraw(signed(), offbank2_cid(), 500, a.clone()).is_err());
        let mut low = a.clone();
        low.max_fee = 0;
        low.signature = offbank_admin_pair()
            .sign(&approval_hash::<Test>(
                System::block_hash(0),
                System::account_nonce(user()),
                &offbank_cid(),
                &user(),
                Some(500),
                &low,
            ))
            .0.to_vec().try_into().unwrap();
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank_cid(), 500, low),
            Error::<Test>::FeeLimit
        );
        System::inc_account_nonce(user());
        assert_noop!(
            OffbankTx::withdraw(signed(), offbank_cid(), 500, a),
            Error::<Test>::InvalidApproval
        );
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank2_cid()), 3000);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 3000);
    });
}
#[test]
fn exhausted_counters_never_wrap() {
    new_test_ext().execute_with(|| {
        setup(3000);
        Accounts::<Test>::insert(
            offbank_cid(),
            user(),
            crate::Account {
                deposit_id: u64::MAX,
                withdraw_id: 0,
            },
        );
        assert_noop!(
            OffbankTx::deposit(signed(), offbank_cid(), 1),
            Error::<Test>::Overflow
        );
        LastOffbankBatchSeq::<Test>::insert(offbank_cid(), u64::MAX);
        assert_noop!(
            submit(batch(vec![merchant()], u64::MAX), admin()),
            Error::<Test>::InvalidBatchSeq
        );
    });
}
mod offbank {
    use super::super::{Test, PROPERTY_ACCOUNT, PROPERTY_CID};
    // 使用实际公开入口检查同一组CID输入，不扩大生产私有函数可见性。 / Use the actual public entrance to check the same set of CID inputs without expanding the visibility of the production private function.
    fn accepts(cid: &[u8]) -> bool {
        PROPERTY_CID.with(|value| *value.borrow_mut() = Some(cid.to_vec()));
        let result = crate::offbank_check::is_offbank_account::<Test>(
            &sp_runtime::AccountId32::new(PROPERTY_ACCOUNT),
        );
        PROPERTY_CID.with(|value| *value.borrow_mut() = None);
        result
    }

    use crate::offbank_check::*;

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
        assert_eq!(genesis::pow_const::BLOCKS_PER_DAY, 240);
        assert_eq!(RATE_CHANGE_DELAY_BLOCKS, 1_680);
    }
}

/// 本机端到端调用耗时仅用于回归观察，不能代替正式 Wasm 权重测量。
#[cfg(feature = "runtime-benchmarks")]
#[test]
fn measure_ten_offbank_calls() {
    use frame_support::dispatch::GetDispatchInfo;
    use std::time::Instant;
    new_test_ext().execute_with(|| {
        let mut measured = [false; 10];
        let mut run = |call: Call<Test>, origin: RuntimeOrigin| {
            use codec::Encode;
            let index = call.encode()[0] as usize;
            assert!(call.get_dispatch_info().call_weight.ref_time() > 0);
            let start = Instant::now();
            assert_ok!(submit(call, origin));
            eprintln!("19:{index} {:?}", start.elapsed());
            measured[index] = true;
        };
        let offbank = offbank_cid;
        let role = offbank_role_code;
        let domain = || b"offbank.example".to_vec().try_into().unwrap();
        run(
            Call::register_offbank {
                actor_cid_number: offbank(),
                actor_role_code: role(),
                peer_id: b"12D3KooW12345678901234567890123456789012345678"
                    .to_vec()
                    .try_into()
                    .unwrap(),
                rpc_domain: domain(),
                rpc_port: 9944, amount: MIN_CAPITAL, expected: [1;32], expires_at: 600, approvals: proofs(MIN_CAPITAL),
            },
            admin(),
        );
        run(
            Call::update_offbank {
                actor_cid_number: offbank(),
                actor_role_code: role(),
                new_domain: domain(),
                new_port: 9945,
                expected: [1; 32],
                expires_at: 600,
                approvals: endpoint_proofs(9945),
            },
            admin(),
        );
        run(Call::max_fee { new_max: 10 }, RuntimeOrigin::root());
        run(
            Call::fee_rate {
                actor_cid_number: offbank(),
                actor_role_code: role(),
                institution_account_id: offbank_main(),
                new_rate_bp: 5,
            },
            admin(),
        );
        Balances::make_free_balance_be(&user(), 100_000);
        run(
            Call::open {
                offbank_cid: offbank(),
                amount: 1010,
            },
            signed(),
        );
        run(
            Call::deposit {
                offbank_cid: offbank(),
                amount: 1010,
            },
            signed(),
        );
        run(
            Call::withdraw {
                offbank_cid: offbank(),
                amount: 1000,
                approval: approval(Some(1000)),
            },
            signed(),
        );
        run(batch(vec![merchant()], 1), admin());
        run(
            Call::close {
                offbank_cid: offbank(),
                approval: approval(None),
            },
            signed(),
        );
        run(
            Call::unregister_offbank {
                amount:Balances::free_balance(offbank_reserve()),expected:[1;32],expires_at:600,
                approvals:exit_proofs(Balances::free_balance(offbank_reserve())),
                actor_cid_number: offbank(),
                actor_role_code: role(),
            },
            admin(),
        );
        assert!(measured.into_iter().all(|ok| ok));
    });
}

#[test]
fn only_own_offbank_account_marks_income_without_principal() {
    new_test_ext().execute_with(|| {
        setup(3000);
        let fees = Item {
            recipient_subject: Recipient::Institution(offbank_cid()),
            recipient_account_id: offbank_reserve(),
            amount: 0,
            fee: 10,
        };
        for wrong in [
            Item {
                fee: 0,
                ..fees.clone()
            },
            Item {
                recipient_account_id: offbank_pay(),
                ..fees.clone()
            },
            Item {
                recipient_account_id: offbank2_pay(),
                ..fees.clone()
            },
            Item {
                recipient_subject: Recipient::Institution(offbank2_cid()),
                ..fees.clone()
            },
            Item {
                recipient_subject: Recipient::Offbank(offbank_cid()),
                ..fees.clone()
            },
        ] {
            assert_noop!(
                submit(batch(vec![wrong], 1), admin()),
                Error::<Test>::InvalidTransferAmount
            );
        }
        let old = Balances::free_balance(offbank_reserve());
        let call = batch(vec![fees], 1);
        assert_ok!(submit(call.clone(), admin()));
        assert_eq!(Balances::free_balance(offbank_reserve()), old - 10);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 2990);
        assert_noop!(submit(call, admin()), Error::<Test>::InvalidBatchSeq);
    });
}

#[test]
fn settlement_earns_income_and_pays_chain_fee_once() {
    new_test_ext().execute_with(|| {
        setup(900_000);
        let old = Balances::free_balance(offbank_reserve());
        let company = Balances::free_balance(offbank_main());
        let signer = Balances::free_balance(offbank_admin());
        let merchant_before = Balances::free_balance(offbank2_pay());
        let receiving = Balances::free_balance(offbank2_offbank());
        // 本行公民付地址未登记且被冻结，不能影响清算。
        use frame_support::traits::{LockableCurrency, WithdrawReasons};
        assert!(
            <MockCid as crate::offbank_check::CidAccountQuery<AccountId32>>::find_account(
                &offbank_cid(),
                genesis::accounts::RESERVED_NAME_PAY
            )
            .is_none()
        );
        let pay = Balances::free_balance(offbank_pay());
        Balances::set_lock(*b"testlock", &offbank_pay(), pay, WithdrawReasons::all());
        let items = vec![
            Item {
                amount: 700_000,
                fee: 12_000,
                ..merchant()
            },
            Item {
                fee: 3_000,
                ..cross()
            },
            Item {
                recipient_subject: Recipient::Institution(offbank_cid()),
                recipient_account_id: offbank_reserve(),
                amount: 0,
                fee: 5_000,
            },
        ];
        let call = batch(items, 1);
        assert_ok!(submit(call.clone(), admin()));
        // 本金 700500，收入 20000，链上费仅按收入收 20 分。
        assert_eq!(Balances::free_balance(offbank_reserve()), old - 700_500 - 20);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 179_500);
        assert_eq!(
            Balances::free_balance(offbank2_pay()),
            merchant_before + 700_000
        );
        assert_eq!(Balances::free_balance(offbank2_offbank()), receiving + 500);
        assert_eq!(Balances::free_balance(offbank_pay()), pay);
        assert_eq!(Balances::free_balance(offbank_main()), company);
        assert_eq!(Balances::free_balance(offbank_admin()), signer);
        assert_noop!(submit(call, admin()), Error::<Test>::InvalidBatchSeq);
        CHARGES.with_borrow(|v| assert_eq!(v.as_slice(), &[(offbank_reserve(), 20_000, 20)]));
        assert!(System::events().iter().any(|record| matches!(
            record.event,
            RuntimeEvent::OffbankTx(Event::OffbankBatchSettled {
                total_debit: 720_500,
                ..
            })
        )));
    });
}

#[test]
fn operating_fee_can_use_capital_but_never_user_funds() {
    new_test_ext().execute_with(|| {
        setup(5000);
        Balances::make_free_balance_be(&offbank_pay(), 0);
        Balances::make_free_balance_be(&offbank_reserve(), MIN_CAPITAL + 5000);
        let small = Item {
            fee: 1,
            ..merchant()
        };
        assert_ok!(submit(batch(vec![small.clone()], 1), admin()));
        let balance = Balances::free_balance(offbank_reserve());
        assert_eq!(balance, MIN_CAPITAL + 3999 - 9);
        assert_eq!(Balances::free_balance(offbank_pay()), 0);
        assert!(!crate::solvency::can_withdraw(balance, 3999, 1));
        assert_ok!(OffbankTx::deposit(signed(), offbank_cid(), 1));
        assert_ok!(OffbankTx::withdraw(
            signed(),
            offbank_cid(),
            1000,
            approval(Some(1000))
        ));
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 2990);
        let call = batch(vec![small], 2);
        Balances::make_free_balance_be(&offbank_reserve(), 2990 + 8);
        assert_noop!(
            submit(call.clone(), admin()),
            Error::<Test>::SolvencyProtected
        );
        Balances::make_free_balance_be(&offbank_reserve(), 2990 + 9);
        assert_ok!(submit(call, admin()));
        assert_eq!(Balances::free_balance(offbank_reserve()), 1989);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 1989);
    });
}

#[test]
fn principal_alone_is_free_and_admin_must_preserve_capital() {
    use crate::solvency::can_withdraw;
    use codec::Encode;
    assert!(can_withdraw(MIN_CAPITAL + 115, 100, 15));
    assert!(!can_withdraw(MIN_CAPITAL + 115, 100, 16));
    assert!(!can_withdraw(1, 100, u128::MAX));
    new_test_ext().execute_with(|| {
        setup(3000);
        let old = Balances::free_balance(offbank_reserve());
        assert_ok!(submit(batch(vec![cross()], 1), admin()));
        assert_eq!(Balances::free_balance(offbank_reserve()), old - 500);
        CHARGES.with_borrow(|v| assert!(v.is_empty()));
        assert_noop!(
            submit(
                batch(
                    vec![Item {
                        fee: u128::MAX,
                        ..merchant()
                    }],
                    2
                ),
                admin()
            ),
            Error::<Test>::Overflow
        );
        assert_eq!(Error::<Test>::OffbankAccountNotFound.encode(), [25]);
        assert_eq!(Error::<Test>::CapitalTooLow.encode(), [44]);
    });
}

#[test]
fn offbank_income_address_and_batch_golden() {
    use genesis::accounts::AccountKind;
    let offbank = b"GD001-SFGF0-123456789-2026";
    let shop = b"GD002-SFGF1-123456789-2026";
    let source = AccountKind::InstitutionClearing { cid_number: offbank }.derive(42);
    assert_eq!(
        source,
        [
            183, 117, 111, 93, 148, 238, 103, 158, 243, 199, 76, 229, 120, 245, 68, 230, 150, 54,
            37, 113, 224, 137, 10, 156, 213, 26, 180, 80, 212, 233, 138, 153
        ]
    );
    let fee = Item {
        recipient_subject: Recipient::Institution(offbank.to_vec().try_into().unwrap()),
        recipient_account_id: source.into(),
        amount: 0,
        fee: 10,
    };
    let payment = Item {
        recipient_subject: Recipient::Institution(shop.to_vec().try_into().unwrap()),
        recipient_account_id: AccountKind::InstitutionPay { cid_number: shop }
            .derive(42)
            .into(),
        amount: 1000,
        fee: 5,
    };
    assert_eq!(
        crate::batch_item::settlement_hash(&[fee.clone()], &[]).0,
        [
            248, 218, 2, 77, 132, 220, 87, 253, 190, 97, 75, 188, 15, 63, 112, 72, 71, 252, 116,
            106, 117, 61, 143, 244, 151, 163, 199, 196, 78, 159, 92, 19
        ]
    );
    assert_eq!(
        crate::batch_item::settlement_hash(&[fee, payment], &[]).0,
        [
            231, 112, 99, 178, 161, 68, 101, 24, 62, 64, 71, 11, 55, 160, 210, 171, 125, 252, 184,
            135, 65, 207, 112, 42, 58, 48, 55, 32, 210, 247, 133, 121
        ]
    );
}

#[test]
fn offbank_index_golden() {
    use crate::batch_item::{allocation_hash, settlement_hash};
    let payer = b"GD001-SFGF0-123456789-2026".to_vec().try_into().unwrap();
    let target: crate::InstitutionCidNumber =
        b"GD002-SFGF1-123456789-2026".to_vec().try_into().unwrap();
    let row = allocation_hash(
        H256::repeat_byte(11),
        &payer,
        1,
        &target,
        &[([9; 32], AccountId32::new([8; 32]), 500)],
    );
    assert_eq!(
        row.0,
        [
            140, 146, 46, 117, 161, 86, 93, 41, 23, 43, 150, 216, 99, 243, 171, 160, 237, 185, 144,
            157, 117, 218, 183, 83, 2, 156, 200, 93, 212, 126, 185, 29
        ]
    );
    let items = [Item {
        recipient_subject: Recipient::Offbank(target.clone()),
        recipient_account_id: AccountId32::new([7; 32]),
        amount: 500,
        fee: 10,
    }];
    assert_eq!(
        settlement_hash(&items, &[(target, row)]).0,
        [
            228, 35, 33, 33, 20, 129, 106, 166, 52, 213, 253, 178, 33, 9, 220, 109, 96, 27, 53,
            217, 159, 162, 221, 80, 242, 129, 160, 22, 53, 116, 71, 73
        ]
    );
    assert_eq!(
        settlement_hash(&items, &[]).0,
        [
            229, 216, 167, 23, 254, 155, 237, 18, 98, 63, 192, 110, 69, 108, 68, 24, 64, 250, 112,
            136, 235, 125, 216, 159, 35, 79, 175, 239, 251, 12, 242, 118
        ]
    );
}

#[test]
fn exit_approval_golden_binds_source_recipient_and_registration() {
    let cid = b"GD001-SFGF0-123456789-2026";
    let source = genesis::accounts::AccountKind::InstitutionClearing { cid_number: cid }
        .derive(42)
        .into();
    let main = genesis::accounts::AccountKind::InstitutionMain { cid_number: cid }
        .derive(42)
        .into();
    let info = crate::OffbankNodeInfo {
        peer_id: b"12D3KooW12345678901234567890123456789012345678"
            .to_vec()
            .try_into()
            .unwrap(),
        rpc_domain: b"offbank.example".to_vec().try_into().unwrap(),
        rpc_port: 9944,
        registered_at: 1u32,
        registrar_account_id: user(),
    };
    let bytes = crate::batch_item::exit_payload(
        [17u8; 32],
        cid,
        b"LR",
        &AccountId32::new([1; 32]),
        &info,
        [3; 32],
        &source,
        &main,
        99_999_991,
        [7; 32],
        1_900_000_000,
        1u32,
    );
    let signer = crate::ConfigurationSigner {
        role: b"LR".to_vec(),
        person: b"CN220-CTZN2-198805200-2026".to_vec(),
    };
    assert_eq!(
        crate::batch_item::management_digest(&crate::batch_item::approval_message(&bytes, &signer)),
        [
            251, 11, 161, 46, 82, 59, 35, 227, 70, 36, 118, 201, 243, 147, 77, 78,
            186, 213, 29, 12, 73, 52, 84, 106, 11, 158, 245, 50, 255, 237, 145, 235
        ]
    );
}


#[test]
fn two_merchants_receive_exact_principal_and_one_reserve_charge() {
    new_test_ext().execute_with(|| {
        setup(10_000);
        let person = AccountId32::new([33; 32]);
        let source = offbank_reserve();
        let before = Balances::free_balance(&source);
        let shop = Balances::free_balance(offbank2_pay());
        let second = Item {
            recipient_subject: Recipient::Person(
                b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap(),
            ),
            recipient_account_id: person.clone(),
            amount: 1200,
            fee: 3,
        };
        System::reset_events();
        let call = batch(vec![merchant(), second], 1);
        assert_ok!(submit(call.clone(), admin()));
        let events = System::events();
        let payments = events
            .iter()
            .filter_map(|r| match &r.event {
                RuntimeEvent::Balances(pallet_balances::Event::Transfer { from, to, amount })
                    if from == &source =>
                {
                    Some((to.clone(), *amount))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(payments, [(person.clone(), 1200), (offbank2_pay(), 1000)]);
        let fees = events
            .iter()
            .filter_map(|r| match &r.event {
                RuntimeEvent::Balances(pallet_balances::Event::Withdraw { who, amount })
                    if who == &source =>
                {
                    Some(*amount)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(fees, [10]);
        assert_eq!(Balances::free_balance(&source), before - 2210);
        assert_eq!(Balances::free_balance(offbank2_pay()), shop + 1000);
        assert_eq!(Balances::free_balance(person), 1200);
        assert_eq!(OffbankTotalDeposits::<Test>::get(offbank_cid()), 7787);
        assert_noop!(submit(call, admin()), Error::<Test>::InvalidBatchSeq);
    });
}
