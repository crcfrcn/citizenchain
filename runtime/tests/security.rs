//! 验证协议资产隔离与同账户兑换安全。 / Verify protocol-asset isolation and same-account exchange security.
use super::*;
use codec::DecodeAll;

#[test]
fn retired_square_index_cannot_decode_calls() {
    assert!(!Runtime::metadata_ir()
        .pallets
        .iter()
        .any(|pallet| pallet.index == 34 || pallet.name == "Square"));
    for call in 0..=6 {
        let bytes = [34, call];
        assert!(RuntimeCall::decode_all(&mut bytes.as_slice()).is_err());
    }
}

#[test]
fn retired_square_leaves_due_renewals_and_balances_untouched() {
    use crate::migrations::{add_key, prefix, storage_key};
    use codec::Encode;
    use frame_support::traits::OnInitialize;

    new_test_ext().execute_with(|| {
        let now = Timestamp::get();
        let payer = AccountId::new([0x51; 32]);
        let paused_payer = AccountId::new([0x52; 32]);
        let platform = AccountId::new([0x53; 32]);
        let _ = Balances::deposit_creating(&payer, 1_000_000);
        let _ = Balances::deposit_creating(&paused_payer, 1_000_000);
        let _ = Balances::deposit_creating(&platform, 1_000_000);
        let active = test_cid_number(&real_cid_number("RETIRED-ACTIVE", "CTZN", "1"));
        let paused = test_cid_number(&real_cid_number("RETIRED-PAUSED", "CTZN", "1"));
        assert_ok!(self_occupy(payer.clone(), active.clone()));
        assert_ok!(self_occupy(paused_payer.clone(), paused.clone()));

        let mut legacy = Vec::new();
        for (cid, status, due) in [(active, 0u8, now), (paused, 4u8, now - 86_400_000)] {
            // 原 Subscriptions 键是 (CID, 平台枚举 0)。 / The former key was (CID, platform variant 0).
            let subscription = (cid, 0u8);
            let mut schedule = prefix(b"Square", b"RenewalSchedule").to_vec();
            schedule.extend_from_slice(&due.to_be_bytes());
            add_key(&mut schedule, &subscription);
            legacy.push((schedule, Vec::new()));
            legacy.push((
                storage_key(b"Square", b"RenewalIndex", &subscription),
                due.encode(),
            ));
            let state = (
                [0u8, 0], // Platform / Freedom
                due - 86_400_000,
                due - 43_200_000,
                100u128,
                due,
                status,
                100u128,
                Option::<u8>::None,
            );
            legacy.push((
                storage_key(b"Square", b"Subscriptions", &subscription),
                state.encode(),
            ));
        }
        for (key, value) in &legacy {
            sp_io::storage::set(key, value);
        }
        let balances = [&payer, &paused_payer, &platform].map(Balances::free_balance);

        // 执行候选 Runtime 的全部区块初始化钩子，含首块到期与逾期补跑。
        for block in 2..=4 {
            System::set_block_number(block);
            <AllPalletsWithSystem as OnInitialize<BlockNumber>>::on_initialize(block);
            assert_eq!(
                [&payer, &paused_payer, &platform].map(Balances::free_balance),
                balances
            );
            for (key, value) in &legacy {
                assert_eq!(sp_io::storage::get(key).as_deref(), Some(value.as_slice()));
            }
        }
    });
}

#[test]
fn exchange_rejects_third_party_recipients_in_real_signature_and_fee_validation() {
    use frame_support::dispatch::GetDispatchInfo;
    use onchain::CallFeeRoute;
    use sp_runtime::{
        traits::{TransactionExtension, TxBaseImplication},
        transaction_validity::TransactionSource,
    };
    new_test_ext().execute_with(|| {
        let (who, foreign) = super::cases::exchange_fixture();
        let other = AccountId::new([82; 32]);
        let native = ExchangeAsset::Native;
        let make = |to: AccountId| {
            vec![
                RuntimeCall::AssetConversion(
                    pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                        path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                        amount_in: 1_000,
                        amount_out_min: 1,
                        send_to: to.clone(),
                        keep_alive: true,
                    },
                ),
                RuntimeCall::AssetConversion(
                    pallet_asset_conversion::Call::swap_tokens_for_exact_tokens {
                        path: vec![Box::new(foreign.clone()), Box::new(native.clone())],
                        amount_out: 1_000,
                        amount_in_max: 10_000,
                        send_to: to.clone(),
                        keep_alive: true,
                    },
                ),
                RuntimeCall::AssetConversion(pallet_asset_conversion::Call::add_liquidity {
                    asset1: Box::new(native.clone()),
                    asset2: Box::new(foreign.clone()),
                    amount1_desired: 1_000,
                    amount2_desired: 2_000,
                    amount1_min: 0,
                    amount2_min: 0,
                    mint_to: to.clone(),
                }),
                RuntimeCall::AssetConversion(pallet_asset_conversion::Call::remove_liquidity {
                    asset1: Box::new(native.clone()),
                    asset2: Box::new(foreign.clone()),
                    lp_token_burn: 1_000,
                    amount1_min_receive: 0,
                    amount2_min_receive: 0,
                    withdraw_to: to,
                }),
            ]
        };
        for (valid, invalid) in make(who.clone()).into_iter().zip(make(other)) {
            assert!(matches!(
                RuntimeFeeRouter::fee_route(&who, &valid),
                primitives::fee_policy::FeeRoute::Free
            ));
            assert!(matches!(
                RuntimeFeeRouter::fee_route(&who, &invalid),
                primitives::fee_policy::FeeRoute::Reject
            ));
            let validate = |call: &RuntimeCall| {
                CheckNonStakeSender.validate(
                    RuntimeOrigin::signed(who.clone()),
                    call,
                    &call.get_dispatch_info(),
                    0,
                    (),
                    &TxBaseImplication(()),
                    TransactionSource::External,
                )
            };
            assert!(validate(&valid).is_ok());
            assert!(validate(&invalid).is_err());
        }
    });
}

#[test]
fn exchange_rejects_unknown_assets_raw_asset_management_and_nested_entries() {
    use pallet_revive::evm::fees::NativeFee;
    new_test_ext().execute_with(|| {
        let (who, foreign) = super::cases::exchange_fixture();
        let swap = RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![Box::new(ExchangeAsset::Native), Box::new(foreign.clone())],
                amount_in: 100,
                amount_out_min: 1,
                send_to: who.clone(),
                keep_alive: true,
            },
        );
        assert!(RuntimeCallFilter::contains(&swap));
        for path in [
            vec![
                Box::new(ExchangeAsset::Native),
                Box::new(ExchangeAsset::WithId(7)),
            ],
            vec![Box::new(foreign.clone()), Box::new(foreign.clone())],
            vec![
                Box::new(ExchangeAsset::Native),
                Box::new(foreign.clone()),
                Box::new(ExchangeAsset::Native),
            ],
        ] {
            assert!(!RuntimeCallFilter::contains(&RuntimeCall::AssetConversion(
                pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                    path,
                    amount_in: 100,
                    amount_out_min: 1,
                    send_to: who.clone(),
                    keep_alive: true
                }
            )));
        }
        assert!(!RuntimeCallFilter::contains(&RuntimeCall::Utility(
            pallet_utility::Call::batch_all {
                calls: vec![swap.clone()]
            }
        )));
        assert!(!RuntimeCallFilter::contains(&RuntimeCall::Assets(
            pallet_assets::Call::force_create {
                id: 43.into(),
                owner: who.clone().into(),
                is_sufficient: true,
                min_balance: 1
            }
        )));
        assert!(!RuntimeCallFilter::contains(&RuntimeCall::PoolAssets(
            pallet_assets::Call::force_create {
                id: 43.into(),
                owner: who.clone().into(),
                is_sufficient: true,
                min_balance: 1
            }
        )));
        assert!(RuntimeNativeFee::quote(&who, &swap).is_err());
        assert!(RuntimeNativeFee::validate(&who, &swap).is_err());
    });
}

#[test]
fn citizenpay_real_runtime_charges_first_period_and_retries_next() {
    use citizenpay::{AccountPolicy, Interval, PaymentStatus, RecipientSubject};
    use frame_support::traits::{fungible::Mutate, OnInitialize};
    use primitives::cid::country::country_cb::COUNTRY_CB;
    let payer = AccountId::new([0xb4; 32]);
    let payee = AccountId::new(COUNTRY_CB[0].pay_account);
    let subject = RecipientSubject::Institution(COUNTRY_CB[0].cid_number.as_bytes().to_vec().try_into().unwrap());
    new_test_ext().execute_with(|| {
        assert!(crate::configs::RuntimeCitizenPayAccounts::eligible_recipient(&subject, &payee));
        let amount = 100_000;
        let fee = primitives::fee_policy::calculate_onchain_fee(amount);
        let now = 1_706_659_200_000;
        Timestamp::set_timestamp(now);
        let before = amount * 4;
        Balances::set_balance(&payer, before);
        let auth = [0x5a; 32];
        let id = citizenpay::agreement_id(&payer, auth);
        let old_payee = Balances::free_balance(&payee);
        assert_ok!(CitizenPay::start_recurring(RuntimeOrigin::signed(payer.clone()),
            payer.clone(), payee.clone(), subject, amount, Interval::Monthly, auth, now + 1, None));
        assert_eq!(Balances::free_balance(&payer), before - amount - fee);
        assert_eq!(Balances::free_balance(&payee), old_payee + amount + fee / 10);
        assert_eq!(citizenpay::Payments::<Runtime>::get(id, 0).unwrap().status, PaymentStatus::Paid { fee });
        let due = citizenpay::Agreements::<Runtime>::get(id).unwrap().next_attempt_ms;
        Timestamp::set_timestamp(due);
        Balances::set_balance(&payer, crate::EXISTENTIAL_DEPOSIT);
        System::set_block_number(100);
        CitizenPay::on_initialize(100);
        assert!(matches!(citizenpay::Payments::<Runtime>::get(id, 1).unwrap().status,
            PaymentStatus::Retrying { next_attempt_block: 101, .. }));
        Balances::set_balance(&payer, before);
        System::set_block_number(101);
        CitizenPay::on_initialize(101);
        CitizenPay::on_initialize(102);
        assert_eq!(Balances::free_balance(&payer), before - amount - fee);
        assert_eq!(Balances::free_balance(&payee), old_payee + (amount + fee / 10) * 2);
        assert_eq!(citizenpay::Payments::<Runtime>::get(id, 1).unwrap().status, PaymentStatus::Paid { fee });
    });
}

#[test]
fn citizenpay_personal_receipts_keep_the_same_address_after_wallet_rebind() {
    use citizenpay::{AccountPolicy, Interval, Party, RecipientSubject};
    use frame_support::traits::{fungible::Mutate, OnInitialize};
    use identity::{AccountIdByCid, CidByAccountId, CidRegistry};
    let payer = AccountId::new([0xb4; 32]);
    let resident_cid = b"CN220-NATP5-198805200-2026";
    let citizen_cid = b"CN220-CTZN2-198805200-2026";
    new_test_ext().execute_with(|| {
        let citizen: identity::CidNumberBound = citizen_cid.to_vec().try_into().unwrap();
        let resident: identity::CidNumberBound = resident_cid.to_vec().try_into().unwrap();
        let citizen_wallet = AccountId::new([0xb6; 32]);
        let resident_wallet = AccountId::new([0xb5; 32]);
        for (cid, wallet) in [(&citizen, &citizen_wallet), (&resident, &resident_wallet)] {
            CidRegistry::<Runtime>::insert(cid, identity::CidRecord {
                registrar_cid_number: Default::default(),
                commitment: [0; 32],
                residence_province_code: Default::default(),
                residence_city_code: Default::default(),
                status: identity::CidRecordStatus::Active,
                registered_at: 1,
                revoked_at: None,
            });
            AccountIdByCid::<Runtime>::insert(cid, wallet);
            CidByAccountId::<Runtime>::insert(wallet, cid);
        }
        let now = 1_706_659_200_000;
        Timestamp::set_timestamp(now);
        Balances::set_balance(&payer, 1_000_000);
        for (index, (cid, linked_wallet)) in [(citizen, citizen_wallet), (resident, resident_wallet)].into_iter().enumerate() {
            let subject = RecipientSubject::Person(cid.clone());
            let payee = AccountId::new(primitives::account_derive::derive_personal_pay_account(&cid, primitives::core_const::CC58_FORMAT).unwrap());
            let id = citizenpay::agreement_id(&payer, [index as u8; 32]);
            assert!(!crate::configs::RuntimeCitizenPayAccounts::eligible_recipient(&subject, &linked_wallet));
            assert_ok!(CitizenPay::start_recurring(RuntimeOrigin::signed(payer.clone()),
                payer.clone(), payee.clone(), subject.clone(), 100_000, Interval::Yearly, [index as u8; 32], now + 10, None));
            assert_eq!(citizenpay::PersonalRecipientsByAccount::<Runtime>::get(&payee), Some(cid.clone()));
            assert!(citizenpay::AgreementsByRecipientSubject::<Runtime>::contains_key(&subject, id));
            assert!(citizenpay::PaymentsByRecipientSubject::<Runtime>::contains_key(&subject, (id, 0)));
            assert_eq!(Balances::free_balance(&payee), 100_000);
            let new_wallet = AccountId::new([0xc1 + index as u8; 32]);
            CidByAccountId::<Runtime>::remove(linked_wallet);
            AccountIdByCid::<Runtime>::insert(&cid, &new_wallet);
            CidByAccountId::<Runtime>::insert(&new_wallet, &cid);
            let due = citizenpay::Agreements::<Runtime>::get(id).unwrap().next_attempt_ms;
            Timestamp::set_timestamp(due);
            System::set_block_number(100 + index as u32);
            CitizenPay::on_initialize(100 + index as u32);
            let receipt = citizenpay::Payments::<Runtime>::get(id, 1).unwrap();
            assert_eq!(receipt.recipient_subject, subject);
            assert_eq!(receipt.credited_account_id, Some(payee.clone()));
            assert_eq!(Balances::free_balance(&payee), 200_000);
            assert!(citizenpay::PaymentsByRecipientSubject::<Runtime>::contains_key(&subject, (id, 1)));
            let once_auth = [0x10 + index as u8; 32];
            let once_id = citizenpay::agreement_id(&payer, once_auth);
            assert_ok!(CitizenPay::pay_once(RuntimeOrigin::signed(payer.clone()),
                payer.clone(), payee.clone(), subject.clone(), 100_000, once_auth, due + 10, None));
            assert_eq!(Balances::free_balance(&payee), 300_000);
            assert!(citizenpay::PaymentsByRecipientSubject::<Runtime>::contains_key(&subject, (once_id, 0)));
            assert!(!citizenpay::Agreements::<Runtime>::contains_key(once_id));
            assert_noop!(CitizenPay::terminate(RuntimeOrigin::signed(new_wallet), id,
                payer.clone(), payee, Party::Recipient, None), citizenpay::Error::<Runtime>::Unauthorized);
            Timestamp::set_timestamp(now);
        }
    });
}

#[test]
fn citizenpay_app_ordinary_transaction_requires_a_funded_current_signer() {
    use codec::Encode;
    use pallet_revive::evm::runtime::EthExtra;
    use frame_support::{
        storage::transactional::with_transaction_unchecked,
        traits::{fungible::Mutate, OnInitialize},
    };
    use identity::{AccountIdByCid, BackupAccountsByCid, CidByAccountId, CidRegistry};
    use primitives::cid::country::country_cb::COUNTRY_CB;
    use sp_runtime::{
        traits::{Header as _, TransactionExtension},
        transaction_validity::{InvalidTransaction, TransactionValidityError},
        TransactionOutcome,
    };

    new_test_ext().execute_with(|| {
        let cid = test_cid_number(b"CN220-CTZN2-198805200-2026");
        let main = AccountId::new([0xc2; 32]);
        let replacement = AccountId::new([0xd2; 32]);
        let child = [0xe2; 32];
        let backup = AccountId::new(mldsa::account_id(&mldsa::public_key(&child)));
        let other_backup = AccountId::new([0xc3; 32]);
        CidRegistry::<Runtime>::insert(&cid, identity::CidRecord {
            registrar_cid_number: Default::default(), commitment: [0; 32],
            residence_province_code: Default::default(), residence_city_code: Default::default(),
            status: identity::CidRecordStatus::Active, registered_at: 1, revoked_at: None,
        });
        AccountIdByCid::<Runtime>::insert(&cid, &main);
        BackupAccountsByCid::<Runtime>::insert(&cid, [backup.clone(), other_backup.clone()]);
        for wallet in [&main, &backup, &other_backup] {
            CidByAccountId::<Runtime>::insert(wallet, &cid);
        }
        let now = 1_706_659_200_000;
        Timestamp::set_timestamp(now);
        Executive::initialize_block(&Header::new(2, Default::default(), Default::default(), Default::default(), Default::default()));

        let merchant = &COUNTRY_CB[0];
        let payee = AccountId::new(merchant.pay_account);
        let call = RuntimeCall::CitizenPay(citizenpay::Call::citizen_app_subscribe {
            order: citizenpay::MembershipOrder {
                payer_cid: cid.clone(), recipient_cid: test_cid_number(merchant.cid_number.as_bytes()),
                recipient_account_id: payee.clone(), amount: 100_000, renewal_amount: 110_000,
                authorization_id: [7; 32], quote_digest: [8; 32], quoted_at: now, expires_at: now + 60_000,
            },
        });
        let sign = |call: RuntimeCall, nonce, registered| {
            let mut checks: TxExtension = EthExtraImpl::get_eth_extension(nonce, 0);
            (checks.11).0 = Default::default();
            let implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
            let review = (call.clone(), checks.clone(), implicit).encode();
            mldsa::sign_transaction(&child, &review, registered, &checks.encode(), &call.encode()).unwrap()
        };
        let RuntimeCall::CitizenPay(citizenpay::Call::citizen_app_subscribe { order }) = &call else {
            unreachable!()
        };
        let initial_order = order.clone();
        let raw = sign(call, 0, false);
        let apply = |encoded: &[u8]| with_transaction_unchecked(|| {
            let extrinsic = UncheckedExtrinsic::decode_all(&mut &encoded[..]).unwrap();
            let result = Executive::apply_extrinsic(extrinsic);
            if result.is_ok() { TransactionOutcome::Commit(result) } else { TransactionOutcome::Rollback(result) }
        });
        Balances::set_balance(&main, 1_000_000);
        assert_eq!(apply(&raw), Err(TransactionValidityError::Invalid(InvalidTransaction::Payment)));
        assert!(citizenpay::CidAuthorizationResults::<Runtime>::get(&cid, [7; 32]).is_none());
        Balances::set_balance(&backup, 20_000);
        assert_eq!(apply(&raw).unwrap(), Ok(()));
        let first = citizenpay::CidAuthorizationResults::<Runtime>::get(&cid, [7; 32]).unwrap();
        assert_eq!(first.status, citizenpay::CidOutcome::Paid);
        assert_eq!(first.charged_account_id, Some(main.clone()));
        assert_eq!(first.credited_account_id, Some(payee.clone()));
        assert_eq!(Balances::free_balance(&backup), 20_000);
        assert_eq!(Balances::free_balance(&main), 899_900);
        CidByAccountId::<Runtime>::remove(&main);
        AccountIdByCid::<Runtime>::insert(&cid, &replacement);
        CidByAccountId::<Runtime>::insert(&replacement, &cid);
        Balances::set_balance(&replacement, 1_000_000);
        Timestamp::set_timestamp(first.next_due);
        System::set_block_number(3);
        CitizenPay::on_initialize(3);
        let renewed = citizenpay::CidPayments::<Runtime>::get(first.agreement_id, 1).unwrap();
        assert_eq!(renewed.status, citizenpay::CidOutcome::Paid);
        assert_eq!(renewed.charged_account_id, Some(replacement.clone()));
        assert_eq!(renewed.credited_account_id, Some(payee));
        assert_eq!(Balances::free_balance(&replacement), 889_890);
        assert_eq!(citizenpay::CidPayments::<Runtime>::get(first.agreement_id, 0).unwrap().charged_account_id, Some(main));
        let current = citizenpay::CidAgreements::<Runtime>::get(first.agreement_id).unwrap();
        let previous = citizenpay::MembershipTerms { agreement_id: first.agreement_id,
            terms_revision: current.terms_revision, next_period: current.next_period, next_due: current.next_due };
        CidByAccountId::<Runtime>::remove(&backup);
        let another_backup = AccountId::new([0xc4; 32]);
        CidByAccountId::<Runtime>::insert(&another_backup, &cid);
        BackupAccountsByCid::<Runtime>::insert(&cid, [other_backup, another_backup]);
        let raw = sign(RuntimeCall::CitizenPay(citizenpay::Call::citizen_app_cancel_subscription {
            order: citizenpay::MembershipOrder { amount: 0, authorization_id: [9; 32],
                quoted_at: first.next_due, expires_at: first.next_due + 60_000, ..initial_order },
            previous,
        }), 1, true);
        assert_eq!(apply(&raw).unwrap(), Err(citizenpay::Error::<Runtime>::Unauthorized.into()));
        assert!(citizenpay::CidAuthorizationResults::<Runtime>::get(&cid, [9; 32]).is_none());
    });
}
