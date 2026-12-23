//! 公民付单笔付款和个人、机构出款的执行权重。

use frame_support::{traits::Get, weights::Weight};

pub trait WeightInfo {
    fn pay_once() -> Weight;
    fn perout(approvals: u32) -> Weight;
    fn orgout() -> Weight;
    fn sign_org_payout() -> Weight;
}

pub struct SubstrateWeight<T>(core::marker::PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
    fn pay_once() -> Weight {
        Weight::from_parts(7_000_000_000, 105_000)
            .saturating_add(T::DbWeight::get().reads_writes(46, 17))
    }
    fn perout(approvals: u32) -> Weight {
        let approvals = u64::from(approvals);
        Weight::from_parts(7_000_000_000, 105_000)
            .saturating_add(Weight::from_parts(10_000_000_000, 2_500).saturating_mul(approvals))
            .saturating_add(T::DbWeight::get().reads_writes(12 + 5 * approvals, 9))
    }

    fn orgout() -> Weight {
        // 沿用账户管理员名单核验和建案的实际调用预算。
        Weight::from_parts(1_200_000_000, 850_000)
            .saturating_add(T::DbWeight::get().reads_writes(70, 36))
    }

    fn sign_org_payout() -> Weight {
        // 按达到过半的最后一签预留转账、分账和回执写入预算。
        Self::orgout()
            .saturating_add(Weight::from_parts(8_000_000_000, 110_000))
            .saturating_add(T::DbWeight::get().reads_writes(27, 10))
    }
}
