//! 未开放资产业务必须失败且保持完整Runtime状态不变，防止回调产生假成功。 / Unopened asset business must fail and keep the complete Runtime status unchanged to prevent the callback from producing fake success.
use super::*;
use onchainissue::{execution, monitor, proposal::*, types::AssetClass};

#[test]
fn every_unimplemented_asset_execution_and_callback_fails_without_side_effects() {
    new_test_ext().execute_with(|| {
        let account = AccountId::new([42; 32]);
        let cid = b"fixture-asset-owner".to_vec();
        let denied = onchainissue::Error::<Runtime>::NotImplemented;
        assert_noop!(
            execution::execute_issue::<Runtime>(IssueProposal {
                actor_cid_number: cid.clone(),
                execution_account_id: account.clone(),
                class: AssetClass::Plain,
                name: b"Example".to_vec(),
                symbol: b"EX".to_vec(),
                description: Vec::new(),
                decimals: 8,
                initial_supply: 100u128,
            }),
            denied
        );
        assert_noop!(
            execution::execute_mint::<Runtime>(MintProposal {
                actor_cid_number: cid.clone(),
                asset_id: 7,
                to_account_id: account.clone(),
                amount: 1u128,
            }),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        assert_noop!(
            execution::execute_burn::<Runtime>(BurnProposal {
                actor_cid_number: cid.clone(),
                asset_id: 7,
                from_account_id: account.clone(),
                amount: 1u128,
            }),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        assert_noop!(
            execution::execute_transfer::<Runtime>(TransferProposal {
                actor_cid_number: cid.clone(),
                asset_id: 7,
                from_account_id: account.clone(),
                to_account_id: AccountId::new([43; 32]),
                amount: 1u128,
            }),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        assert_noop!(
            execution::execute_close::<Runtime>(CloseProposal {
                actor_cid_number: cid.clone(),
                asset_id: 7,
            }),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        let freeze = MonitorFreezeProposal {
            actor_cid_number: cid.clone(),
            asset_id: 7,
            account_id: account.clone(),
            reason_hash: [5; 32],
        };
        assert_noop!(
            monitor::execute_monitor_freeze::<Runtime>(freeze.clone()),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        assert_noop!(
            monitor::execute_monitor_unfreeze::<Runtime>(freeze),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        assert_noop!(
            monitor::execute_monitor_confiscate::<Runtime>(MonitorConfiscateProposal {
                actor_cid_number: cid.clone(),
                asset_id: 7,
                account_id: account.clone(),
                amount: 1u128,
                reason_hash: [5; 32],
            }),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        assert_noop!(
            monitor::execute_monitor_force_transfer::<Runtime>(MonitorForceTransferProposal {
                actor_cid_number: cid.clone(),
                asset_id: 7,
                from_account_id: account,
                to_account_id: AccountId::new([43; 32]),
                amount: 1u128,
                reason_hash: [5; 32],
            }),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        assert_noop!(
            monitor::execute_monitor_force_close::<Runtime>(MonitorForceCloseProposal {
                actor_cid_number: cid,
                asset_id: 7,
                reason_hash: [5; 32],
            }),
            onchainissue::Error::<Runtime>::NotImplemented
        );
        for action in [
            ACTION_ONCHAIN_ASSET_ISSUE,
            ACTION_ONCHAIN_ASSET_MINT,
            ACTION_ONCHAIN_ASSET_BURN,
            ACTION_ONCHAIN_ASSET_CLOSE,
            ACTION_ONCHAIN_ASSET_TRANSFER,
            *b"BAD!",
        ] {
            assert_noop!(
                execution::dispatch_internal_callback::<Runtime>(action, &[]),
                onchainissue::Error::<Runtime>::NotImplemented
            );
        }
        for action in [
            ACTION_ONCHAIN_ASSET_MONITOR_FREEZE,
            ACTION_ONCHAIN_ASSET_MONITOR_UNFREEZE,
            ACTION_ONCHAIN_ASSET_MONITOR_CONFISCATE,
            ACTION_ONCHAIN_ASSET_MONITOR_FORCE_TRANSFER,
            ACTION_ONCHAIN_ASSET_MONITOR_FORCE_CLOSE,
            *b"BAD!",
        ] {
            assert_noop!(
                monitor::dispatch_joint_callback::<Runtime>(action, &[255]),
                onchainissue::Error::<Runtime>::NotImplemented
            );
        }
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        monitor::process_force_close_schedule_on_finalize::<Runtime>(System::block_number());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
    });
}

#[test]
fn asset_identifier_exhaustion_is_atomic_and_successful_allocations_are_monotonic() {
    new_test_ext().execute_with(|| {
        onchainissue::NextAssetId::<Runtime>::put(u32::MAX);
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(matches!(
            execution::allocate_asset_id::<Runtime>(),
            Err(onchainissue::Error::<Runtime>::AssetIdOverflow)
        ));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
        onchainissue::NextAssetId::<Runtime>::put(41);
        assert!(matches!(execution::allocate_asset_id::<Runtime>(), Ok(41)));
        assert!(matches!(execution::allocate_asset_id::<Runtime>(), Ok(42)));
        assert_eq!(onchainissue::NextAssetId::<Runtime>::get(), 43);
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
