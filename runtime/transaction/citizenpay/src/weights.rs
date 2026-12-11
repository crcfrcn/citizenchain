//! 公民付交易和区块维护的权重预算。区块路径覆盖两队列读取、实扣分账及结果写入。

use frame_support::{traits::Get, weights::Weight};

pub trait WeightInfo {
    fn pay_once() -> Weight;
    fn start_recurring() -> Weight;
    fn terminate() -> Weight;
    fn cid_start() -> Weight;
    fn cid_change() -> Weight;
    fn cid_cancel() -> Weight;
    fn idle() -> Weight;
    fn process() -> Weight;
}

// 候选 Wasm 本地实测（µs）：按次 4074、签约 3594、终止 551、续扣 2889。
// 执行权重保留机构岗位、失败及队列分支余量，数据库开销单独计入。
pub struct SubstrateWeight<T>(core::marker::PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
    fn pay_once() -> Weight {
        Weight::from_parts(6_000_000_000, 85_000)
            .saturating_add(T::DbWeight::get().reads_writes(42, 17))
    }
    fn start_recurring() -> Weight {
        Self::pay_once()
            .saturating_add(Weight::from_parts(1_000_000_000, 20_000))
            .saturating_add(T::DbWeight::get().writes(4))
    }
    fn terminate() -> Weight {
        Weight::from_parts(2_000_000_000, 65_000)
            .saturating_add(T::DbWeight::get().reads_writes(18, 6))
    }
    fn cid_start() -> Weight {
        Self::start_recurring()
            .saturating_add(Weight::from_parts(3_000_000_000, 35_000))
            .saturating_add(T::DbWeight::get().reads_writes(12, 6))
    }
    fn cid_change() -> Weight {
        Self::cid_start()
    }
    fn cid_cancel() -> Weight {
        Self::terminate()
            .saturating_add(Weight::from_parts(2_000_000_000, 25_000))
            .saturating_add(T::DbWeight::get().reads_writes(12, 7))
    }
    fn idle() -> Weight {
        Weight::from_parts(12_000_000, 12_000).saturating_add(T::DbWeight::get().reads(3))
    }
    fn process() -> Weight {
        Weight::from_parts(10_000_000_000, 75_000)
            .saturating_add(T::DbWeight::get().reads_writes(47, 22))
    }
}
