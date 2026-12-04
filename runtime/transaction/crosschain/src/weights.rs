//! FRAME基准覆盖证明、授权与资金路径；保留保守计算上界并计入实际数据库权重。 / FRAME benchmark covers proof, authorization and fund path; retain the upper bound of conservative calculation and count it in the actual database weight.
use core::marker::PhantomData;
use frame_support::{
    traits::Get,
    weights::{constants::RocksDbWeight, Weight},
};
pub trait WeightInfo {
    fn proof(bytes: u32, headers: u32) -> Weight;
    fn transfer() -> Weight;
}
fn proof_bound(bytes: u32, headers: u32) -> Weight {
    Weight::from_parts(5_000_000_000, 32_768)
        .saturating_add(Weight::from_parts(10_000_000, 1).saturating_mul(bytes.into()))
        .saturating_add(Weight::from_parts(20_000_000, 1024).saturating_mul(headers.into()))
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
    fn proof(bytes: u32, headers: u32) -> Weight {
        proof_bound(bytes, headers).saturating_add(T::DbWeight::get().reads_writes(64, 64))
    }
    fn transfer() -> Weight {
        Weight::from_parts(5_000_000_000, 32_768)
            .saturating_add(T::DbWeight::get().reads_writes(64, 64))
    }
}
impl WeightInfo for () {
    fn proof(bytes: u32, headers: u32) -> Weight {
        proof_bound(bytes, headers).saturating_add(RocksDbWeight::get().reads_writes(64, 64))
    }
    fn transfer() -> Weight {
        Weight::from_parts(5_000_000_000, 32_768)
            .saturating_add(RocksDbWeight::get().reads_writes(64, 64))
    }
}

// 上游权重加两次登记读取及保守8KiB证明预算，不重写AMM或LP计算。 / Add two registry reads and a conservative 8 KiB proof budget to upstream weights without duplicating AMM/LP math.
pub struct ExchangeWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> pallet_asset_conversion::WeightInfo for ExchangeWeight<T> {
    fn create_pool() -> Weight {
        pallet_asset_conversion::weights::SubstrateWeight::<T>::create_pool()
            .saturating_add(T::DbWeight::get().reads(2))
            .saturating_add(Weight::from_parts(0, 8 * 1024))
    }
    fn add_liquidity() -> Weight {
        pallet_asset_conversion::weights::SubstrateWeight::<T>::add_liquidity()
            .saturating_add(T::DbWeight::get().reads(2))
            .saturating_add(Weight::from_parts(0, 8 * 1024))
    }
    fn remove_liquidity() -> Weight {
        pallet_asset_conversion::weights::SubstrateWeight::<T>::remove_liquidity()
            .saturating_add(T::DbWeight::get().reads(2))
            .saturating_add(Weight::from_parts(0, 8 * 1024))
    }
    fn swap_exact_tokens_for_tokens(n: u32) -> Weight {
        pallet_asset_conversion::weights::SubstrateWeight::<T>::swap_exact_tokens_for_tokens(n)
            .saturating_add(T::DbWeight::get().reads(2))
            .saturating_add(Weight::from_parts(0, 8 * 1024))
    }
    fn swap_tokens_for_exact_tokens(n: u32) -> Weight {
        pallet_asset_conversion::weights::SubstrateWeight::<T>::swap_tokens_for_exact_tokens(n)
            .saturating_add(T::DbWeight::get().reads(2))
            .saturating_add(Weight::from_parts(0, 8 * 1024))
    }
    fn touch(n: u32) -> Weight {
        pallet_asset_conversion::weights::SubstrateWeight::<T>::touch(n)
            .saturating_add(T::DbWeight::get().reads(2))
            .saturating_add(Weight::from_parts(0, 8 * 1024))
    }
    fn get_reserves() -> Weight {
        pallet_asset_conversion::weights::SubstrateWeight::<T>::get_reserves()
            .saturating_add(T::DbWeight::get().reads(2))
            .saturating_add(Weight::from_parts(0, 8 * 1024))
    }
}
