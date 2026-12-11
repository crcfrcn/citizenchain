//! 验证用户资产模块退役、协议资产隔离与同账户兑换安全。 / Verify user-token retirement, protocol-asset isolation and same-account exchange security.
use super::*;
use codec::DecodeAll;

#[test]
fn retired_pallet_23_is_absent_and_cannot_decode_calls() {
    use codec::DecodeAll;
    assert!(!Runtime::metadata_ir().pallets.iter().any(|p| p.index == 23));
    for call in [0, 1, 2, 3, 4, 5, 9, 10, 11, 12, 13, 14, 15] {
        let mut bytes = vec![23, call];
        bytes.extend_from_slice(&[0u8; 256]);
        assert!(RuntimeCall::decode_all(&mut bytes.as_slice()).is_err());
    }
}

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
fn token_retirement_cleans_only_its_state_and_permissions_and_is_idempotent() {
    use crate::migrations::{add_key, prefix, storage_key, RetireUserTokenIssuance};
    use codec::Encode;
    use frame_support::traits::{
        fungibles::{Create, Inspect, Mutate},
        StorageVersion,
    };
    new_test_ext().execute_with(|| {
        let owner = AccountId::new([51; 32]);
        let _ = Balances::deposit_creating(&owner, 10_000);
        assert_ok!(<Assets as Create<AccountId>>::create(
            7,
            owner.clone(),
            true,
            1
        ));
        assert_ok!(<Assets as Mutate<AccountId>>::mint_into(7, &owner, 100));
        assert_ok!(<PoolAssets as Create<AccountId>>::create(
            9,
            owner.clone(),
            true,
            1
        ));
        assert_ok!(<PoolAssets as Mutate<AccountId>>::mint_into(9, &owner, 50));
        let origin = sp_core::H256::repeat_byte(71);
        crosschain::ForeignAssets::<Runtime>::insert(origin, 7);
        let balance = Balances::free_balance(&owner);
        let issuance = Balances::total_issuance();
        let cid = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let role: publicentity::RoleCodeOf =
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .unwrap();
        let permission = |tag: &[u8], action| entitybase::RoleBusinessPermission {
            role_subject: entitybase::RoleSubject {
                cid_number: cid.clone(),
                role_code: role.clone(),
            },
            business_action_id: entitybase::BusinessActionId {
                module_tag: tag.to_vec().try_into().unwrap(),
                action_code: action,
            },
            operation: entitybase::RolePermissionOperation::Propose,
        };
        let retained = permission(b"multisig", 0);
        let permissions: publicentity::RolePermissionsOf<Runtime> =
            vec![retained.clone(), permission(b"onc-iss", 0)]
                .try_into()
                .unwrap();
        for pallet in [
            b"PublicManage".as_slice(),
            b"PrivateManage".as_slice(),
            b"PublicEntity".as_slice(),
            b"PrivateEntity".as_slice(),
        ] {
            let mut key = storage_key(pallet, b"InstitutionRolePermissions", &cid);
            add_key(&mut key, &role);
            sp_io::storage::set(&key, &permissions.encode());
        }
        for pallet in [b"OnchainIssuance".as_slice(), b"OnchainIssue".as_slice()] {
            sp_io::storage::set(
                &prefix(pallet, b"Blacklist"),
                &vec![b"sample".to_vec()].encode(),
            );
            sp_io::storage::set(&prefix(pallet, b"NextAssetId"), &1u32.encode());
            sp_io::storage::set(
                &prefix(pallet, b":__STORAGE_VERSION__:"),
                &StorageVersion::new(0).encode(),
            );
        }
        assert_ok!(RetireUserTokenIssuance::migrate());
        for pallet in [b"OnchainIssuance".as_slice(), b"OnchainIssue".as_slice()] {
            let base = sp_io::hashing::twox_128(pallet);
            assert!(!sp_io::storage::next_key(&base).is_some_and(|key| key.starts_with(&base)));
        }
        for pallet in [
            b"PublicManage".as_slice(),
            b"PrivateManage".as_slice(),
            b"PublicEntity".as_slice(),
            b"PrivateEntity".as_slice(),
        ] {
            let mut key = storage_key(pallet, b"InstitutionRolePermissions", &cid);
            add_key(&mut key, &role);
            let bytes = sp_io::storage::get(&key).unwrap();
            let value =
                publicentity::RolePermissionsOf::<Runtime>::decode_all(&mut &bytes[..]).unwrap();
            assert_eq!(value.as_slice(), &[retained.clone()]);
        }
        assert_eq!(Balances::free_balance(&owner), balance);
        assert_eq!(Balances::total_issuance(), issuance);
        assert_eq!(<Assets as Inspect<AccountId>>::balance(7, &owner), 100);
        assert_eq!(<PoolAssets as Inspect<AccountId>>::balance(9, &owner), 50);
        assert_eq!(crosschain::ForeignAssets::<Runtime>::get(origin), Some(7));
        let after = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_ok!(RetireUserTokenIssuance::migrate());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), after);
    });
}

#[test]
fn token_retirement_rejects_unexpected_business_state_without_partial_cleanup() {
    use crate::migrations::{prefix, RetireUserTokenIssuance};
    use codec::Encode;
    new_test_ext().execute_with(|| {
        sp_io::storage::set(&prefix(b"OnchainIssuance", b"NextAssetId"), &1u32.encode());
        sp_io::storage::set(&prefix(b"OnchainIssue", b"AssetMetas"), &[1, 2, 3]);
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(RetireUserTokenIssuance::migrate().is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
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
