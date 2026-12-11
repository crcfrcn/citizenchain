//! 公民付交易和区块维护的权重预算。区块路径覆盖两队列读取、实扣分账及结果写入。

use frame_support::{traits::Get, weights::Weight};

pub trait WeightInfo {
    fn pay_once() -> Weight;
    fn start_recurring() -> Weight;
    fn terminate() -> Weight;
    fn idle() -> Weight;
    fn process() -> Weight;
}

pub struct SubstrateWeight<T>(core::marker::PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
    fn pay_once() -> Weight {
        Weight::from_parts(280_000_000, 85_000)
            .saturating_add(T::DbWeight::get().reads_writes(32, 14))
    }
    fn start_recurring() -> Weight {
        Self::pay_once()
            .saturating_add(Weight::from_parts(65_000_000, 20_000))
            .saturating_add(T::DbWeight::get().writes(4))
    }
    fn terminate() -> Weight {
        Weight::from_parts(125_000_000, 65_000)
            .saturating_add(T::DbWeight::get().reads_writes(18, 6))
    }
    fn idle() -> Weight {
        Weight::from_parts(12_000_000, 12_000).saturating_add(T::DbWeight::get().reads(3))
    }
    fn process() -> Weight {
        Self::start_recurring()
            .saturating_add(Weight::from_parts(100_000_000, 24_000))
            .saturating_add(T::DbWeight::get().reads_writes(8, 8))
    }
}
