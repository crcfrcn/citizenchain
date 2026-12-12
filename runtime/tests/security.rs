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
    use codec::Encode;
    use frame_support::{storage::storage_prefix as prefix, traits::OnInitialize};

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

        let storage_key = |table: &[u8], suffix: &[u8]| {
            let mut key = prefix(b"Square", table).to_vec();
            key.extend_from_slice(suffix);
            key
        };
        let mut legacy = Vec::new();
        for (cid, status, due) in [(active, 0u8, now), (paused, 4u8, now - 86_400_000)] {
            // 原 Subscriptions 键是 (CID, 平台枚举 0)。 / The former key was (CID, platform variant 0).
            let subscription = (cid, 0u8).encode();
            let mut suffix = sp_io::hashing::blake2_128(&subscription).to_vec();
            suffix.extend_from_slice(&subscription);
            let mut schedule = storage_key(b"RenewalSchedule", &due.to_be_bytes());
            schedule.extend_from_slice(&suffix);
            legacy.push((schedule, Vec::new()));
            legacy.push((
                storage_key(b"RenewalIndex", &suffix),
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
                storage_key(b"Subscriptions", &suffix),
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
                payer.clone(), payee.clone(), subject.clone(), 100_000, once_auth, due + 10, None, None));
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
fn citizenpay_cid_v5_pays_only_from_the_current_bound_signer() {
    use citizenpay::{Call, Error, PaymentStatus, RecipientSubject};
    use codec::Encode;
    use frame_support::{storage::transactional::with_transaction_unchecked, traits::fungible::Mutate};
    use identity::{AccountIdByCid, BackupAccountsByCid, CidByAccountId, CidRegistry};
    use pallet_revive::evm::runtime::EthExtra;
    use primitives::{cid::country::country_cb::COUNTRY_CB, fee_policy::calculate_onchain_fee};
    use sp_runtime::{
        traits::{Header as _, TransactionExtension},
        transaction_validity::{InvalidTransaction, TransactionValidityError},
        TransactionOutcome,
    };

    new_test_ext().execute_with(|| {
        let proof_dir = std::env::var_os("CITIZENPAY_CID_PROOF_DIR").map(std::path::PathBuf::from);
        let cid = test_cid_number(b"CN220-CTZN2-198805200-2026");
        let other_cid = test_cid_number(b"CN220-NATP5-198805200-2026");
        let seeds = [[0xe1; 32], [0xe2; 32], [0xe3; 32], [0xe4; 32]];
        let wallets = seeds.map(|seed| AccountId::new(mldsa::account_id(&mldsa::public_key(&seed))));
        CidRegistry::<Runtime>::insert(&cid, identity::CidRecord {
            registrar_cid_number: Default::default(),
            commitment: [0; 32],
            residence_province_code: Default::default(),
            residence_city_code: Default::default(),
            status: identity::CidRecordStatus::Active,
            registered_at: 1,
            revoked_at: None,
        });
        AccountIdByCid::<Runtime>::insert(&cid, &wallets[0]);
        BackupAccountsByCid::<Runtime>::insert(&cid, [wallets[1].clone(), wallets[2].clone()]);
        for wallet in &wallets[..3] {
            CidByAccountId::<Runtime>::insert(wallet, &cid);
        }
        let now = 1_706_659_200_000u64;
        Timestamp::set_timestamp(now);
        Executive::initialize_block(&Header::new(2, Default::default(), Default::default(), Default::default(), Default::default()));
        let merchant = &COUNTRY_CB[0];
        let recipient = AccountId::new(merchant.pay_account);
        let amount = 100_000;
        let fee = calculate_onchain_fee(amount);
        let build = |signer: usize, payer: usize, authorization: u8, end, payer_cid: &identity::CidNumberBound| {
            let call = RuntimeCall::CitizenPay(Call::pay_once {
                payer_account_id: wallets[payer].clone(),
                recipient_account_id: recipient.clone(),
                recipient_subject: RecipientSubject::Institution(test_cid_number(merchant.cid_number.as_bytes())),
                amount,
                authorization_id: [authorization; 32],
                valid_until_ms: end,
                actor: None,
                payer_cid: Some(payer_cid.clone()),
            });
            let nonce = System::account_nonce(&wallets[signer]);
            let mut checks: TxExtension = EthExtraImpl::get_eth_extension(nonce, 0);
            (checks.11).0 = Default::default();
            let implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
            let review = (call.clone(), checks.clone(), implicit).encode();
            let explicit = checks.encode();
            let call = call.encode();
            let raw = mldsa::sign_transaction(&seeds[signer], &review, nonce != 0, &explicit, &call).unwrap();
            if let Some(dir) = proof_dir.as_ref().filter(|_| (signer, authorization, nonce) == (0, 1, 0)) {
                let implication = mldsa::transaction_implication(&call, &explicit, &implicit.encode());
                let account: &[u8; 32] = wallets[signer].as_ref();
                let digest = mldsa::transaction_message(account, &implication);
                let mut body = raw.as_slice();
                let _: codec::Compact<u32> = codec::Decode::decode(&mut body).unwrap();
                assert_eq!(body[..2], [0x45, mldsa::EXTENSION_VERSION]);
                let proof = &body[2..body.len() - explicit.len() - call.len()];
                let vector = serde_json::json!({
                    "call_hex": format!("0x{}", hex::encode(&call)),
                    "explicit_hex": format!("0x{}", hex::encode(&explicit)),
                    "implicit_hex": format!("0x{}", hex::encode(implicit.encode())),
                    "proof_hex": format!("0x{}", hex::encode(proof)),
                    "review_hex": format!("0x{}", hex::encode(&review)),
                    "implication_hex": format!("0x{}", hex::encode(&implication)),
                    "signing_message_hex": format!("0x{}", hex::encode(digest)),
                    "extrinsic_hex": format!("0x{}", hex::encode(&raw)),
                    "tx_hash": format!("0x{}", hex::encode(sp_io::hashing::blake2_256(&raw))),
                    "signer": format!("0x{}", hex::encode(account)),
                    "payer_cid": core::str::from_utf8(&cid).unwrap(),
                    "payment_id": format!("0x{}", hex::encode(citizenpay::cid_payment_id(&cid, [1; 32]))),
                    "genesis_hash": format!("{:#x}", System::block_hash(0)),
                    "spec_version": crate::VERSION.spec_version,
                    "transaction_version": crate::VERSION.transaction_version,
                    "nonce": nonce,
                    "era": "immortal",
                    "tip": 0,
                    "metadata_hash_mode": 0
                });
                std::fs::write(dir.join("v5.json"), serde_json::to_vec_pretty(&vector).unwrap()).unwrap();
            }
            raw
        };
        let apply = |raw: &[u8]| with_transaction_unchecked(|| {
            let xt = UncheckedExtrinsic::decode_all(&mut &raw[..]).unwrap();
            let result = Executive::apply_extrinsic(xt);
            if result.is_ok() { TransactionOutcome::Commit(result) } else { TransactionOutcome::Rollback(result) }
        });

        let first = build(0, 0, 1, now + 60_000, &cid);
        assert_eq!(apply(&first), Err(TransactionValidityError::Invalid(InvalidTransaction::Payment)));
        for wallet in &wallets {
            Balances::set_balance(wallet, 1_000_000);
        }
        for (index, wallet) in wallets[..3].iter().enumerate() {
            let id = index as u8 + 1;
            let raw = build(index, index, id, now + 60_000, &cid);
            assert_eq!(apply(&raw).unwrap(), Ok(()));
            let paid = citizenpay::Payments::<Runtime>::get(citizenpay::cid_payment_id(&cid, [id; 32]), 0).unwrap();
            assert_eq!(paid.payer_account_id, *wallet);
            assert_eq!(paid.credited_account_id, Some(recipient.clone()));
            assert_eq!(paid.status, PaymentStatus::Paid { fee });
            if let Some(dir) = proof_dir.as_ref().filter(|_| id == 1) {
                let payment_id = citizenpay::cid_payment_id(&cid, [1; 32]);
                let event = System::events().into_iter().find(|record| matches!(
                    &record.event,
                    RuntimeEvent::CitizenPay(citizenpay::Event::PaymentUpdated {
                        agreement_id, period: 0, status: PaymentStatus::Paid { .. }
                    }) if *agreement_id == payment_id
                )).unwrap();
                std::fs::write(dir.join("paid.scale"), paid.encode()).unwrap();
                std::fs::write(dir.join("payment.key"), format!("0x{}\n",
                    hex::encode(citizenpay::Payments::<Runtime>::hashed_key_for(payment_id, 0)))).unwrap();
                std::fs::write(dir.join("event.scale"), event.encode()).unwrap();
                let metadata = Runtime::metadata_at_version(15).unwrap();
                std::fs::write(dir.join("metadata.hex"), format!("0x{}\n", hex::encode(metadata.as_slice()))).unwrap();
            }

            assert_eq!(Balances::free_balance(wallet), 1_000_000 - amount - fee);
        }
        let before_swap = build(1, 1, 4, now + 60_000, &cid);
        BackupAccountsByCid::<Runtime>::insert(&cid, [wallets[3].clone(), wallets[2].clone()]);
        CidByAccountId::<Runtime>::remove(&wallets[1]);
        CidByAccountId::<Runtime>::insert(&wallets[3], &cid);
        assert_eq!(apply(&before_swap).unwrap(), Err(Error::<Runtime>::Unauthorized.into()));
        assert_eq!(apply(&build(3, 0, 4, now + 60_000, &cid)).unwrap(), Err(Error::<Runtime>::Unauthorized.into()));
        assert_eq!(apply(&build(3, 3, 4, now + 60_000, &other_cid)).unwrap(), Err(Error::<Runtime>::Unauthorized.into()));
        assert_eq!(apply(&build(3, 3, 2, now + 60_000, &cid)).unwrap(), Err(Error::<Runtime>::DuplicateAuthorization.into()));
        assert_eq!(apply(&build(3, 3, 4, now, &cid)).unwrap(), Err(Error::<Runtime>::AuthorizationExpired.into()));
        assert_eq!(Balances::free_balance(&wallets[3]), 1_000_000);
        assert_eq!(apply(&build(3, 3, 4, now + 60_000, &cid)).unwrap(), Ok(()));
        assert_eq!(Balances::free_balance(&wallets[3]), 1_000_000 - amount - fee);
        assert_eq!(Balances::free_balance(&wallets[0]), 1_000_000 - amount - fee);
        assert_eq!(citizenpay::Payments::<Runtime>::get(citizenpay::cid_payment_id(&cid, [4; 32]), 0)
            .unwrap().payer_account_id, wallets[3]);
    });
}
