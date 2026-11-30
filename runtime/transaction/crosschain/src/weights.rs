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
