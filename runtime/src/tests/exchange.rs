//! 资产兑换和同账户约束。 / Asset exchange and same-account restrictions.

use super::*;

// 兑换资金夹具只写隔离状态，使用现有24号外来资产及37号LP实例。 / Exchange fixtures use isolated state and the existing foreign/LP kernels.
pub(super) fn exchange_fixture() -> (AccountId, crate::configs::ExchangeAsset) {
    use frame_support::traits::fungibles::{Create, Mutate};
    let who = AccountId::new([81; 32]);
    let owner = AccountId::new([99; 32]);
    let issuer = Hash::repeat_byte(0x63);
    let _ = Balances::deposit_creating(&who, 20_000_000);
    assert_ok!(<Assets as Create<AccountId>>::create(42, owner, true, 1));
    assert_ok!(<Assets as Mutate<AccountId>>::mint_into(
        42, &who, 40_000_000
    ));
    crosschain::ForeignAssets::<Runtime>::insert(issuer, 42);
    crosschain::ForeignOrigins::<Runtime>::insert(42, issuer);
    crosschain::VerifiedRegistrations::<Runtime>::insert(issuer, Hash::repeat_byte(7));
    // 故意与外来资产使用相同数字，验证实例隔离。 / Deliberately reuse the numeric ID to verify instance isolation.
    pallet_asset_conversion::NextPoolAssetId::<Runtime>::put(42);
    let native = ExchangeAsset::Native;
    let foreign = ExchangeAsset::WithId(42);
    assert_ok!(AssetConversion::create_pool(
        RuntimeOrigin::signed(who.clone()),
        Box::new(native.clone()),
        Box::new(foreign.clone())
    ));
    assert_ok!(AssetConversion::add_liquidity(
        RuntimeOrigin::signed(who.clone()),
        Box::new(native),
        Box::new(foreign.clone()),
        1_000_000,
        2_000_000,
        0,
        0,
        who.clone()
    ));
    System::reset_events();
    (who, foreign)
}

#[test]
fn exchange_upstream_swaps_preserve_issuance_reserves_and_charge_no_transfer_fee() {
    use frame_support::traits::fungibles::Inspect;
    use onchain::CallFeeRoute;
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (who, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        let reserve = CrossChain::reserve(Hash::repeat_byte(9));
        let _ = Balances::deposit_creating(&reserve, 10_000);
        let native_supply = Balances::total_issuance();
        let foreign_supply = <Assets as Inspect<AccountId>>::total_issuance(42);
        let before = (
            Balances::free_balance(&who),
            <Assets as Inspect<AccountId>>::balance(42, &who),
        );
        let quoted = AssetConversion::quote_price_exact_tokens_for_tokens(
            native.clone(),
            foreign.clone(),
            10_000,
            true,
        )
        .unwrap();
        let without_lp = AssetConversion::quote_price_exact_tokens_for_tokens(
            native.clone(),
            foreign.clone(),
            10_000,
            false,
        )
        .unwrap();
        assert!(quoted < without_lp);
        let call = RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                amount_in: 10_000,
                amount_out_min: quoted,
                send_to: who.clone(),
                keep_alive: true,
            },
        );
        assert!(matches!(
            RuntimeFeeRouter::fee_route(&who, &call),
            genesis::core_const::FeeRoute::Free
        ));
        assert_ok!(call.dispatch(RuntimeOrigin::signed(who.clone())));
        assert_eq!(Balances::free_balance(&who), before.0 - 10_000);
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &who),
            before.1 + quoted
        );
        let amount_in = AssetConversion::quote_price_tokens_for_exact_tokens(
            foreign.clone(),
            native.clone(),
            5_000,
            true,
        )
        .unwrap();
        assert_ok!(RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_tokens_for_exact_tokens {
                path: vec![Box::new(foreign.clone()), Box::new(native.clone())],
                amount_out: 5_000,
                amount_in_max: amount_in,
                send_to: who.clone(),
                keep_alive: true,
            }
        )
        .dispatch(RuntimeOrigin::signed(who.clone())));
        assert_eq!(Balances::free_balance(&who), before.0 - 5_000);
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &who),
            before.1 + quoted - amount_in
        );
        assert_eq!(Balances::total_issuance(), native_supply);
        assert_eq!(
            <Assets as Inspect<AccountId>>::total_issuance(42),
            foreign_supply
        );
        assert_eq!(Balances::free_balance(&reserve), 10_000);
        assert!(!System::events().iter().any(|e| matches!(
            e.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { .. })
        )));
        assert_eq!(ExchangeLpFee::get(), sp_runtime::Permill::from_parts(1_000));
    });
}

#[test]
fn exchange_lp_instances_multiple_providers_and_partial_withdrawal_are_separate() {
    use frame_support::traits::fungibles::{Inspect, Mutate};
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (alice, foreign) = exchange_fixture();
        let bob = AccountId::new([82; 32]);
        let native = ExchangeAsset::Native;
        let _ = Balances::deposit_creating(&bob, 5_000_000);
        assert_ok!(<Assets as Mutate<AccountId>>::mint_into(
            42, &bob, 10_000_000
        ));
        let alice_lp = <PoolAssets as Inspect<AccountId>>::balance(42, &alice);
        let supply = <Assets as Inspect<AccountId>>::total_issuance(42);
        assert_ok!(
            RuntimeCall::AssetConversion(pallet_asset_conversion::Call::add_liquidity {
                asset1: Box::new(native.clone()),
                asset2: Box::new(foreign.clone()),
                amount1_desired: 1_000_000,
                amount2_desired: 2_000_000,
                amount1_min: 1_000_000,
                amount2_min: 2_000_000,
                mint_to: bob.clone(),
            })
            .dispatch(RuntimeOrigin::signed(bob.clone()))
        );
        let bob_lp = <PoolAssets as Inspect<AccountId>>::balance(42, &bob);
        assert!(bob_lp > 0);
        assert_eq!(
            <PoolAssets as Inspect<AccountId>>::balance(42, &alice),
            alice_lp
        );
        let before = (
            Balances::free_balance(&bob),
            <Assets as Inspect<AccountId>>::balance(42, &bob),
        );
        assert_ok!(
            RuntimeCall::AssetConversion(pallet_asset_conversion::Call::remove_liquidity {
                asset1: Box::new(native),
                asset2: Box::new(foreign),
                lp_token_burn: bob_lp / 4,
                amount1_min_receive: 1,
                amount2_min_receive: 1,
                withdraw_to: bob.clone(),
            })
            .dispatch(RuntimeOrigin::signed(bob.clone()))
        );
        assert_eq!(
            <PoolAssets as Inspect<AccountId>>::balance(42, &bob),
            bob_lp - bob_lp / 4
        );
        assert_eq!(
            <PoolAssets as Inspect<AccountId>>::balance(42, &alice),
            alice_lp
        );
        assert!(Balances::free_balance(&bob) > before.0);
        assert!(<Assets as Inspect<AccountId>>::balance(42, &bob) > before.1);
        assert_eq!(<Assets as Inspect<AccountId>>::total_issuance(42), supply);
        assert_ne!(
            <PoolAssets as Inspect<AccountId>>::total_issuance(42),
            supply
        );
    });
}

#[test]
fn exchange_failed_slippage_balance_and_frozen_asset_roll_back_money() {
    use frame_support::traits::fungibles::Inspect;
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (who, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        let snapshot = || {
            (
                Balances::free_balance(&who),
                <Assets as Inspect<AccountId>>::balance(42, &who),
                AssetConversion::get_reserves(native.clone(), foreign.clone()).ok(),
                <PoolAssets as Inspect<AccountId>>::total_issuance(42),
                Balances::total_issuance(),
            )
        };
        let before = snapshot();
        for (amount_in, min_out) in [(10_000, u128::MAX), (u128::MAX / 2, 1), (0, 1)] {
            assert!(RuntimeCall::AssetConversion(
                pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                    path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                    amount_in,
                    amount_out_min: min_out,
                    send_to: who.clone(),
                    keep_alive: true,
                }
            )
            .dispatch(RuntimeOrigin::signed(who.clone()))
            .is_err());
            assert_eq!(snapshot(), before);
        }
        assert_ok!(Assets::freeze_asset(
            RuntimeOrigin::signed(AccountId::new([99; 32])),
            42.into()
        ));
        let before = snapshot();
        assert!(RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                amount_in: 10_000,
                amount_out_min: 1,
                send_to: who.clone(),
                keep_alive: true,
            }
        )
        .dispatch(RuntimeOrigin::signed(who.clone()))
        .is_err());
        assert_eq!(snapshot(), before);
    });
}

#[test]
fn exchange_quote_api_matches_upstream_and_rejects_unknown_pairs() {
    new_test_ext().execute_with(|| {
        let (_, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        let reserves = |a: ExchangeAsset, b: ExchangeAsset| {
            let bytes =
                crate::apis::api::dispatch("AssetConversionApi_get_reserves", &(a, b).encode())
                    .unwrap();
            Option::<(Balance, Balance)>::decode(&mut bytes.as_slice()).unwrap()
        };
        assert_eq!(
            reserves(native.clone(), foreign.clone()),
            Some(AssetConversion::get_reserves(native.clone(), foreign.clone()).unwrap())
        );
        let bytes = crate::apis::api::dispatch(
            "AssetConversionApi_quote_price_exact_tokens_for_tokens",
            &(native.clone(), foreign.clone(), 10_000u128, true).encode(),
        )
        .unwrap();
        assert_eq!(
            Option::<Balance>::decode(&mut bytes.as_slice()).unwrap(),
            AssetConversion::quote_price_exact_tokens_for_tokens(
                native.clone(),
                foreign.clone(),
                10_000,
                true
            )
        );
        let bytes = crate::apis::api::dispatch(
            "AssetConversionApi_quote_price_tokens_for_exact_tokens",
            &(foreign.clone(), native.clone(), 5_000u128, true).encode(),
        )
        .unwrap();
        assert_eq!(
            Option::<Balance>::decode(&mut bytes.as_slice()).unwrap(),
            AssetConversion::quote_price_tokens_for_exact_tokens(
                foreign,
                native.clone(),
                5_000,
                true
            )
        );
        assert_eq!(reserves(native, ExchangeAsset::WithId(1234)), None);
    });
}

/// 走真实Executive及ML-DSA签名，验收同账户、无额外费用和失败原子性。 / Real signed Executive calls verify same-account exchange, no extra fee, and atomic failures.
#[test]
fn exchange_signed_executive_enforces_same_wallet_without_extra_fee() {
    use codec::DecodeAll;
    use frame_support::{
        storage::with_transaction_unchecked,
        traits::fungibles::{Inspect, Mutate},
    };
    use pallet_revive::evm::runtime::EthExtra;
    use sp_runtime::{
        traits::{Header as _, TransactionExtension},
        TransactionOutcome,
    };
    new_test_ext().execute_with(|| {
        let (_, foreign) = exchange_fixture();
        let child = [0x6b; 32];
        let wallet = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&child)));
        let _ = Balances::deposit_creating(&wallet, 100_000);
        assert_ok!(<Assets as Mutate<AccountId>>::mint_into(
            42, &wallet, 100_000
        ));
        Executive::initialize_block(&Header::new(
            2,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        ));
        let sign = |call: RuntimeCall, nonce| {
            let mut checks: TxExtension = EthExtraImpl::get_eth_extension(nonce, 0);
            (checks.11).0 = Default::default();
            let implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
            let review = (call.clone(), checks.clone(), implicit).encode();
            let raw =
                crate::extrinsic::sign_transaction(&child, &review, false, &checks.encode(), &call.encode())
                    .unwrap();
            UncheckedExtrinsic::decode_all(&mut raw.as_slice()).unwrap()
        };
        let apply = |tx| {
            with_transaction_unchecked(|| {
                let result = Executive::apply_extrinsic(tx);
                if result.is_ok() {
                    TransactionOutcome::Commit(result)
                } else {
                    TransactionOutcome::Rollback(result)
                }
            })
        };
        let swap = |to, amount, min| {
            RuntimeCall::AssetConversion(
                pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                    path: vec![Box::new(ExchangeAsset::Native), Box::new(foreign.clone())],
                    amount_in: amount,
                    amount_out_min: min,
                    send_to: to,
                    keep_alive: true,
                },
            )
        };
        let native_before = Balances::free_balance(&wallet);
        let foreign_before = <Assets as Inspect<AccountId>>::balance(42, &wallet);
        let out = AssetConversion::quote_price_exact_tokens_for_tokens(
            ExchangeAsset::Native,
            foreign.clone(),
            10_000,
            true,
        )
        .unwrap();
        assert_ok!(apply(sign(swap(wallet.clone(), 10_000, out), 0)).unwrap());
        assert_eq!(Balances::free_balance(&wallet), native_before - 10_000);
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &wallet),
            foreign_before + out
        );
        assert_eq!(System::account_nonce(&wallet), 1);
        let snapshot = || {
            (
                Balances::free_balance(&wallet),
                <Assets as Inspect<AccountId>>::balance(42, &wallet),
                AssetConversion::get_reserves(ExchangeAsset::Native, foreign.clone()).unwrap(),
            )
        };
        let before = snapshot();
        assert!(apply(sign(swap(AccountId::new([82; 32]), 1_000, 1), 1)).is_err());
        assert_eq!(System::account_nonce(&wallet), 1);
        assert_eq!(snapshot(), before);
        assert!(apply(sign(swap(wallet.clone(), 10_000, u128::MAX), 1))
            .unwrap()
            .is_err());
        assert_eq!(System::account_nonce(&wallet), 2);
        assert_eq!(snapshot(), before);
        assert!(!System::events().iter().any(|e| matches!(
            e.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { .. })
        )));
        // 免费兑换不改变现有签名账户的非零本币余额规则。 / Fee-free conversion preserves existing native-balance eligibility.
        Balances::force_set_balance(RuntimeOrigin::root(), wallet.clone().into(), 0).unwrap();
        assert!(apply(sign(swap(wallet.clone(), 1_000, 1), 2)).is_err());
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &wallet),
            before.1
        );
    });
}

/// 复用上游最小余额和整数舍入，不能因极小交易或撤资损失余额。 / Preserve upstream minimum balances and integer rounding at small trades and withdrawal boundaries.
#[test]
fn exchange_minimum_balances_rounding_and_empty_pools_are_safe() {
    use frame_support::traits::fungibles::Inspect;
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (who, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        assert_eq!(
            AssetConversion::quote_price_exact_tokens_for_tokens(
                native.clone(),
                foreign.clone(),
                0,
                true
            ),
            None
        );
        // 原始最小单位与货币显示精度无关。 / Raw smallest units do not depend on display precision.
        let quoted = AssetConversion::quote_price_exact_tokens_for_tokens(
            native.clone(),
            foreign.clone(),
            1,
            true,
        )
        .unwrap();
        let before = <Assets as Inspect<AccountId>>::balance(42, &who);
        assert_ok!(RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                amount_in: 1,
                amount_out_min: quoted,
                send_to: who.clone(),
                keep_alive: true
            }
        )
        .dispatch(RuntimeOrigin::signed(who.clone())));
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &who),
            before + quoted
        );
        let lp = <PoolAssets as Inspect<AccountId>>::balance(42, &who);
        let snapshot = || {
            (
                Balances::free_balance(&who),
                <Assets as Inspect<AccountId>>::balance(42, &who),
                <PoolAssets as Inspect<AccountId>>::balance(42, &who),
                AssetConversion::get_reserves(native.clone(), foreign.clone()).unwrap(),
                Balances::total_issuance(),
            )
        };
        let before = snapshot();
        // 全额撤回会违反池账户本币最小余额，上游拒绝并保留LP。 / Full withdrawal would breach the pool's native minimum; upstream rejects it and preserves LP.
        assert!(
            RuntimeCall::AssetConversion(pallet_asset_conversion::Call::remove_liquidity {
                asset1: Box::new(native.clone()),
                asset2: Box::new(foreign.clone()),
                lp_token_burn: lp,
                amount1_min_receive: 0,
                amount2_min_receive: 0,
                withdraw_to: who.clone()
            })
            .dispatch(RuntimeOrigin::signed(who.clone()))
            .is_err()
        );
        assert_eq!(snapshot(), before);
        crosschain::ForeignOrigins::<Runtime>::remove(42);
        let bytes = crate::apis::api::dispatch(
            "AssetConversionApi_get_reserves",
            &(native, foreign).encode(),
        )
        .unwrap();
        assert_eq!(
            Option::<(Balance, Balance)>::decode(&mut bytes.as_slice()).unwrap(),
            None
        );
    });
}

/// 基准入口沿用上游登记及组件范围。 / Benchmark registration and component bounds reuse the upstream implementation.
#[cfg(feature = "runtime-benchmarks")]
#[test]
fn exchange_benchmark_registration_uses_upstream_methods() {
    use frame_benchmarking::Benchmarking;
    let entries = <AssetConversion as Benchmarking>::benchmarks(true);
    let mut names: Vec<_> = entries
        .iter()
        .map(|entry| String::from_utf8(entry.name.clone()).unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "add_liquidity",
            "create_pool",
            "get_reserves",
            "remove_liquidity",
            "swap_exact_tokens_for_tokens",
            "swap_tokens_for_exact_tokens",
            "touch"
        ]
    );
    for entry in entries
        .iter()
        .filter(|entry| entry.name.starts_with(b"swap"))
    {
        assert_eq!(entry.components.len(), 1);
        assert_eq!((entry.components[0].1, entry.components[0].2), (2, 2));
    }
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
        let (who, foreign) = exchange_fixture();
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
                genesis::core_const::FeeRoute::Free
            ));
            assert!(matches!(
                RuntimeFeeRouter::fee_route(&who, &invalid),
                genesis::core_const::FeeRoute::Reject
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
        let (who, foreign) = exchange_fixture();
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
