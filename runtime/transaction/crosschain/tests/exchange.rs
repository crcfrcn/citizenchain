//! 真实上游资金池验证同钱包换币、失败回滚和转账账本隔离。 / Real upstream pools verify same-wallet swaps, rollback and transfer-ledger isolation.

use crate::{exchange, ForeignAssets, ForeignOrigins, VerifiedRegistrations};
use alloc::{boxed::Box, vec, vec::Vec};
use codec::Encode;
use frame_support::{
    assert_noop, assert_ok, derive_impl, parameter_types,
    traits::{
        fungible::{NativeFromLeft, UnionOf},
        fungibles::{Create, Inspect, Mutate},
        ConstU128, ConstU32,
    },
    PalletId,
};
use sp_core::H256;
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

type Block = frame_system::mocking::MockBlockU32<SwapTest>;
frame_support::construct_runtime!(pub enum SwapTest {
    System: frame_system = 0,
    Balances: pallet_balances = 1,
    Assets: pallet_assets = 24,
    CrossChain: crate = 28,
    AssetConversion: pallet_asset_conversion = 29,
    PoolAssets: pallet_assets::<Instance1> = 37,
});

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for SwapTest {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = IdentityLookup<AccountId32>;
    type AccountData = pallet_balances::AccountData<u128>;
}

#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for SwapTest {
    type Balance = u128;
    type ExistentialDeposit = ConstU128<111>;
    type AccountStore = System;
}

#[derive_impl(pallet_assets::config_preludes::TestDefaultConfig)]
impl pallet_assets::Config for SwapTest {
    type Balance = u128;
    type Currency = Balances;
    type CreateOrigin =
        frame_support::traits::AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId32>>;
    type ForceOrigin = frame_system::EnsureRoot<AccountId32>;
    type AssetDeposit = ConstU128<0>;
    type AssetAccountDeposit = ConstU128<0>;
}

#[derive_impl(pallet_assets::config_preludes::TestDefaultConfig)]
impl pallet_assets::Config<pallet_assets::Instance1> for SwapTest {
    type Balance = u128;
    type Currency = Balances;
    type CreateOrigin =
        frame_support::traits::AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId32>>;
    type ForceOrigin = frame_system::EnsureRoot<AccountId32>;
    type AssetDeposit = ConstU128<0>;
    type AssetAccountDeposit = ConstU128<0>;
}

parameter_types! {
    pub const Country: [u8; 2] = *b"AA";
    pub const Decimals: u8 = 2;
    pub const Registration: H256 = H256::repeat_byte(11);
    pub const ConversionId: PalletId = PalletId(*b"py/ascon");
    pub const Native: exchange::Asset = exchange::Asset::Native;
    pub const LpFee: sp_runtime::Permill = primitives::fee_policy::EXCHANGE_LP_FEE;
    pub const WithdrawalFee: sp_runtime::Permill = sp_runtime::Permill::zero();
}

pub struct Clock;
impl frame_support::traits::Time for Clock {
    type Moment = u64;
    fn now() -> u64 {
        1000
    }
}

pub struct NoTransferCharge;
impl primitives::fee_policy::OnchainFeeCharger<AccountId32, u128> for NoTransferCharge {
    fn charge(_: &AccountId32, _: u128, _: bool) -> Result<u128, sp_runtime::DispatchError> {
        Err(sp_runtime::DispatchError::Other(
            "swap invoked transfer charging",
        ))
    }
}

impl crate::Config for SwapTest {
    type Currency = Balances;
    type Assets = Assets;
    type Time = Clock;
    type Country = Country;
    type NativeDecimals = Decimals;
    type RegistrationMetadata = Registration;
    type FeeCharger = NoTransferCharge;
    type WeightInfo = ();
}

impl pallet_asset_conversion::Config for SwapTest {
    type RuntimeEvent = RuntimeEvent;
    type Balance = u128;
    type HigherPrecisionBalance = sp_core::U256;
    type AssetKind = exchange::Asset;
    type Assets = UnionOf<Balances, Assets, NativeFromLeft, exchange::Asset, AccountId32>;
    type PoolId = (exchange::Asset, exchange::Asset);
    type PoolLocator = pallet_asset_conversion::WithFirstAsset<
        Native,
        AccountId32,
        exchange::Asset,
        pallet_asset_conversion::AccountIdConverter<ConversionId, Self::PoolId>,
    >;
    type PoolAssetId = u32;
    type PoolAssets = PoolAssets;
    type LPFee = LpFee;
    type PoolSetupFee = ConstU128<0>;
    type PoolSetupFeeAsset = Native;
    type PoolSetupFeeTarget = ();
    type LiquidityWithdrawalFee = WithdrawalFee;
    type MintMinLiquidity = ConstU128<1>;
    type MaxSwapPathLength = ConstU32<2>;
    type PalletId = ConversionId;
    type WeightInfo = crate::weights::ExchangeWeight<Self>;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = pallet_asset_conversion::NativeOrWithIdFactory<u32>;
}

const FOREIGN_ID: u32 = 7;
fn account(n: u8) -> AccountId32 {
    [n; 32].into()
}
fn foreign() -> exchange::Asset {
    exchange::Asset::WithId(FOREIGN_ID)
}
fn path() -> Vec<Box<exchange::Asset>> {
    vec![Box::new(exchange::Asset::Native), Box::new(foreign())]
}
fn setup() -> sp_io::TestExternalities {
    let mut storage = frame_system::GenesisConfig::<SwapTest>::default()
        .build_storage()
        .unwrap();
    pallet_balances::GenesisConfig::<SwapTest> {
        balances: vec![
            (account(1), 1_000_000),
            (account(2), 2_000_000),
            (account(3), 1000),
        ],
        dev_accounts: None,
    }
    .assimilate_storage(&mut storage)
    .unwrap();
    crate::GenesisConfig::<SwapTest>::default()
        .assimilate_storage(&mut storage)
        .unwrap();
    let mut ext: sp_io::TestExternalities = storage.into();
    ext.execute_with(|| {
        System::set_block_number(1);
        frame_system::BlockHash::<SwapTest>::insert(0, H256::repeat_byte(1));
        let issuer = H256::repeat_byte(2);
        ForeignOrigins::<SwapTest>::insert(FOREIGN_ID, issuer);
        ForeignAssets::<SwapTest>::insert(issuer, FOREIGN_ID);
        VerifiedRegistrations::<SwapTest>::insert(issuer, H256::repeat_byte(3));
        assert_ok!(<Assets as Create<AccountId32>>::create(
            FOREIGN_ID,
            account(2),
            true,
            1
        ));
        assert_ok!(Assets::mint_into(FOREIGN_ID, &account(2), 2_000_000));
        assert_ok!(AssetConversion::create_pool(
            RuntimeOrigin::signed(account(2)),
            Box::new(exchange::Asset::Native),
            Box::new(foreign()),
        ));
        assert_ok!(AssetConversion::add_liquidity(
            RuntimeOrigin::signed(account(2)),
            Box::new(exchange::Asset::Native),
            Box::new(foreign()),
            1_000_000,
            1_000_000,
            1,
            1,
            account(2),
        ));
    });
    ext
}

fn transfer_state() -> Vec<u8> {
    let prefix = sp_io::hashing::twox_128(b"CrossChain");
    let mut key = prefix.to_vec();
    let mut entries = Vec::new();
    while let Some(next) = sp_io::storage::next_key(&key) {
        if !next.starts_with(&prefix) {
            break;
        }
        entries.push((next.clone(), sp_io::storage::get(&next).unwrap().to_vec()));
        key = next;
    }
    entries.encode()
}

#[test]
fn pairs_require_verified_foreign_assets_and_never_admit_foreign_to_foreign() {
    setup().execute_with(|| {
        assert!(exchange::pair_allowed::<SwapTest>(
            &exchange::Asset::Native,
            &foreign()
        ));
        assert!(exchange::pair_allowed::<SwapTest>(
            &foreign(),
            &exchange::Asset::Native
        ));
        assert!(!exchange::pair_allowed::<SwapTest>(&foreign(), &foreign()));
        assert!(!exchange::pair_allowed::<SwapTest>(
            &exchange::Asset::Native,
            &exchange::Asset::Native
        ));
        VerifiedRegistrations::<SwapTest>::remove(H256::repeat_byte(2));
        assert!(!exchange::pair_allowed::<SwapTest>(
            &exchange::Asset::Native,
            &foreign()
        ));
    });
}

#[test]
fn swap_and_liquidity_receivers_must_be_the_signer() {
    setup().execute_with(|| {
        let mut call = pallet_asset_conversion::Call::<SwapTest>::swap_exact_tokens_for_tokens {
            path: path(),
            amount_in: 1000,
            amount_out_min: 1,
            send_to: account(1),
            keep_alive: true,
        };
        assert!(exchange::call_assets_allowed::<SwapTest>(&call));
        assert!(exchange::same_account::<SwapTest>(&account(1), &call));
        assert!(!exchange::same_account::<SwapTest>(&account(3), &call));
        if let pallet_asset_conversion::Call::swap_exact_tokens_for_tokens { path, .. } = &mut call
        {
            path.push(Box::new(exchange::Asset::Native));
        }
        assert!(!exchange::call_assets_allowed::<SwapTest>(&call));
        let add = pallet_asset_conversion::Call::<SwapTest>::add_liquidity {
            asset1: Box::new(exchange::Asset::Native),
            asset2: Box::new(foreign()),
            amount1_desired: 1000,
            amount2_desired: 1000,
            amount1_min: 1,
            amount2_min: 1,
            mint_to: account(2),
        };
        assert!(exchange::same_account::<SwapTest>(&account(2), &add));
        assert!(!exchange::same_account::<SwapTest>(&account(1), &add));
        let remove = pallet_asset_conversion::Call::<SwapTest>::remove_liquidity {
            asset1: Box::new(exchange::Asset::Native),
            asset2: Box::new(foreign()),
            lp_token_burn: 1,
            amount1_min_receive: 0,
            amount2_min_receive: 0,
            withdraw_to: account(2),
        };
        assert!(exchange::same_account::<SwapTest>(&account(2), &remove));
        assert!(!exchange::same_account::<SwapTest>(&account(1), &remove));
    });
}

#[test]
fn exact_input_swap_matches_upstream_quote_without_crosschain_messages_or_issuance() {
    setup().execute_with(|| {
        let before = transfer_state();
        let native_supply = Balances::total_issuance();
        let foreign_supply = Assets::total_issuance(FOREIGN_ID);
        let receiver = (
            Balances::free_balance(account(3)),
            Assets::balance(FOREIGN_ID, account(3)),
        );
        let expected = AssetConversion::quote_price_exact_tokens_for_tokens(
            exchange::Asset::Native,
            foreign(),
            1000,
            true,
        )
        .unwrap();
        let balance = Balances::free_balance(account(1));
        assert_ok!(AssetConversion::swap_exact_tokens_for_tokens(
            RuntimeOrigin::signed(account(1)),
            path(),
            1000,
            expected,
            account(1),
            true,
        ));
        assert_eq!(Balances::free_balance(account(1)), balance - 1000);
        assert_eq!(Assets::balance(FOREIGN_ID, account(1)), expected);
        assert_eq!(
            receiver,
            (
                Balances::free_balance(account(3)),
                Assets::balance(FOREIGN_ID, account(3))
            )
        );
        assert_eq!(Balances::total_issuance(), native_supply);
        assert_eq!(Assets::total_issuance(FOREIGN_ID), foreign_supply);
        assert_eq!(transfer_state(), before);
    });
}

#[test]
fn exact_output_swap_only_spends_quoted_input_and_preserves_transfer_state() {
    setup().execute_with(|| {
        let before = transfer_state();
        let expected = AssetConversion::quote_price_tokens_for_exact_tokens(
            exchange::Asset::Native,
            foreign(),
            500,
            true,
        )
        .unwrap();
        let balance = Balances::free_balance(account(1));
        assert_ok!(AssetConversion::swap_tokens_for_exact_tokens(
            RuntimeOrigin::signed(account(1)),
            path(),
            500,
            expected,
            account(1),
            true,
        ));
        assert_eq!(Balances::free_balance(account(1)), balance - expected);
        assert_eq!(Assets::balance(FOREIGN_ID, account(1)), 500);
        assert_eq!(transfer_state(), before);
    });
}

#[test]
fn slippage_failure_rolls_back_all_swap_and_transfer_storage() {
    setup().execute_with(|| {
        assert_noop!(
            AssetConversion::swap_exact_tokens_for_tokens(
                RuntimeOrigin::signed(account(1)),
                path(),
                1000,
                u128::MAX,
                account(1),
                true,
            ),
            pallet_asset_conversion::Error::<SwapTest>::ProvidedMinimumNotSufficientForSwap
        );
        assert_noop!(
            AssetConversion::swap_tokens_for_exact_tokens(
                RuntimeOrigin::signed(account(1)),
                path(),
                500,
                1,
                account(1),
                true,
            ),
            pallet_asset_conversion::Error::<SwapTest>::ProvidedMaximumNotSufficientForSwap
        );
    });
}

#[test]
fn absent_pool_and_insufficient_balance_do_not_leave_partial_state() {
    setup().execute_with(|| {
        assert_noop!(
            AssetConversion::swap_exact_tokens_for_tokens(
                RuntimeOrigin::signed(account(1)),
                vec![
                    Box::new(exchange::Asset::Native),
                    Box::new(exchange::Asset::WithId(8))
                ],
                1000,
                1,
                account(1),
                true,
            ),
            pallet_asset_conversion::Error::<SwapTest>::PoolEmpty
        );
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(AssetConversion::swap_exact_tokens_for_tokens(
            RuntimeOrigin::signed(account(1)),
            path(),
            2_000_000,
            1,
            account(1),
            true,
        )
        .is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
    });
}

#[test]
fn existing_transfer_and_swap_call_indices_remain_distinct() {
    let transfer = RuntimeCall::CrossChain(crate::Call::send {
        destination: H256::repeat_byte(2),
        asset_origin: H256::repeat_byte(1),
        recipient: account(3),
        amount: 1000,
        expires_at: 100_000,
    });
    let swap = RuntimeCall::AssetConversion(
        pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
            path: path(),
            amount_in: 1000,
            amount_out_min: 1,
            send_to: account(1),
            keep_alive: true,
        },
    );
    let mut transfer_bytes = vec![28, 2];
    transfer_bytes.extend_from_slice(&[2; 32]);
    transfer_bytes.extend_from_slice(&[1; 32]);
    transfer_bytes.extend_from_slice(&[3; 32]);
    transfer_bytes.extend_from_slice(&1000u128.to_le_bytes());
    transfer_bytes.extend_from_slice(&100_000u64.to_le_bytes());
    assert_eq!(transfer.encode(), transfer_bytes);

    let mut swap_bytes = vec![29, 3, 8, 0, 1];
    swap_bytes.extend_from_slice(&FOREIGN_ID.to_le_bytes());
    swap_bytes.extend_from_slice(&1000u128.to_le_bytes());
    swap_bytes.extend_from_slice(&1u128.to_le_bytes());
    swap_bytes.extend_from_slice(&[1; 32]);
    swap_bytes.push(1);
    assert_eq!(swap.encode(), swap_bytes);
}
