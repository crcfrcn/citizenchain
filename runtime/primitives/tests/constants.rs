//! 验证货币、投票及PoW发行常量的关系和边界。 / Verify the relationship and boundaries of currency, voting and PoW issuance constants.

mod monetary {

    use crate::{core_const::*, fee_policy};

    /// 表达常量必须保留分账本、ED 和既有制度费用；转换只由 SDK 实现。 / The expression constant must retain the sub-ledger, ED and existing institutional costs; the conversion is only realized by SDK.
    #[test]
    fn evm_representation_preserves_native_monetary_policy() {
        assert_eq!(TOKEN_DECIMALS, 2);
        assert_eq!(TOKEN_MIN_UNIT, 1);
        assert_eq!(ACCOUNT_EXISTENTIAL_DEPOSIT, 111);
        assert_eq!(EVM_DECIMALS, 18);
        assert_eq!(NATIVE_TO_ETH_RATIO, 10u64.pow(16));
        assert_eq!(100u128 * u128::from(NATIVE_TO_ETH_RATIO), 10u128.pow(18));
        assert_eq!(fee_policy::ONCHAIN_MIN_FEE, 10);
        assert_eq!(fee_policy::OFFCHAIN_MIN_FEE, 1);
        assert_eq!(fee_policy::FLAT_FEE, 100);
        assert_eq!(fee_policy::calculate_onchain_fee(50_000), 50);
    }
}
mod count_const {

    use crate::count_const::*;

    #[test]
    fn joint_vote_total_matches_threshold() {
        // 联合投票总票数必须等于通过阈值（全票通过制）。 / The total number of votes in the joint vote must be equal to the pass threshold (unanimate pass system).
        assert_eq!(JOINT_VOTE_TOTAL, JOINT_VOTE_PASS_THRESHOLD);
    }
}
mod pow_const {

    use crate::pow_const::*;

    #[test]
    fn fullnode_total_issuance_is_consistent() {
        // 全节点发行总量 = 区块奖励 × 发行区块数。 / Total number of full-node issuance = block reward × number of issued blocks.
        assert_eq!(
            FULLNODE_TOTAL_ISSUANCE,
            FULLNODE_BLOCK_REWARD * FULLNODE_REWARD_BLOCK_COUNT as u128
        );
    }

    #[test]
    fn pow_target_window_uses_fixed_six_minute_average() {
        assert_eq!(POW_TARGET_BLOCK_TIME_MS, 6 * 60 * 1_000);
        assert_eq!(DIFFICULTY_TARGET_WINDOW_MS, 600 * 6 * 60 * 1_000);
    }
}
