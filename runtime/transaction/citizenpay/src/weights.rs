//! 公民付交易和区块维护的权重预算。区块路径覆盖两队列读取、实扣分账及结果写入。

use frame_support::{traits::Get, weights::Weight};

pub trait WeightInfo {
    fn pay_once() -> Weight;
    fn start_recurring() -> Weight;
    fn terminate() -> Weight;
    fn perout(approvals: u32) -> Weight;
    fn orgout(roles: u32, voters: u32) -> Weight;
    fn execute_orgout() -> Weight;
    fn idle() -> Weight;
    fn process() -> Weight;
}

// 候选 Wasm 本地实测（µs）：按次 4074、签约 3594、终止 551、续扣 2889。
// 执行权重保留机构岗位、失败及队列分支余量，数据库开销单独计入。
pub struct SubstrateWeight<T>(core::marker::PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
    fn pay_once() -> Weight {
        Weight::from_parts(7_000_000_000, 105_000)
            .saturating_add(T::DbWeight::get().reads_writes(46, 17))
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
    fn perout(approvals: u32) -> Weight {
        let approvals = u64::from(approvals);
        Weight::from_parts(7_000_000_000, 105_000)
            .saturating_add(Weight::from_parts(10_000_000_000, 2_500).saturating_mul(approvals))
            .saturating_add(T::DbWeight::get().reads_writes(12 + 5 * approvals, 9))
    }

    fn orgout(roles: u32, voters: u32) -> Weight {
        let roles = u64::from(roles);
        let voters = u64::from(voters);
        // Wasm 五次样本最大值 844.097ms，65 岗／1,989 票记录证明 1,067,212 字节。
        // 独立预留名单、岗位目录、自动首票及重复读取开销。
        Weight::from_parts(80_000_000_000, 320_000)
            .saturating_add(Weight::from_parts(4_000_000_000, 6_000).saturating_mul(roles))
            .saturating_add(Weight::from_parts(700_000_000, 900).saturating_mul(voters))
            .saturating_add(T::DbWeight::get().reads_writes(96 + 10 * roles + 8 * voters, 32 + 2 * roles))
    }

    fn execute_orgout() -> Weight {
        Weight::from_parts(8_000_000_000, 110_000)
            .saturating_add(T::DbWeight::get().reads_writes(27, 10))
    }

    fn idle() -> Weight {
        Weight::from_parts(12_000_000, 12_000).saturating_add(T::DbWeight::get().reads(3))
    }
    fn process() -> Weight {
        Weight::from_parts(8_000_000_000, 42_000)
            .saturating_add(T::DbWeight::get().reads_writes(36, 18))
    }
}
