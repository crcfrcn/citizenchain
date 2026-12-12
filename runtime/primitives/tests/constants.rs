//! 验证货币、投票和 PoW 发行常量。 / Check currency, voting, and PoW issuance constants.

mod monetary {

    use crate::{core_const::*, fee_policy};

    #[test]
    fn national_metadata_has_one_registered_source() {
        let entry = crate::cid::code::COUNTRY_ENTRY;
        assert_eq!(CHAIN_NAME, entry.name);
        assert_eq!(CHAIN_ID, entry.id);
        assert_eq!(CC58_FORMAT, entry.properties.cc58_format);
        assert_eq!(TOKEN_SYMBOL, entry.properties.token_symbol.unwrap());
        assert_eq!(TOKEN_DECIMALS, u32::from(entry.properties.token_decimals.unwrap()));
        assert_eq!(WEBSITE, entry.properties.website);
        // 币种符号不影响地址和签名域。 / The token symbol cannot change address or signing domains.
        assert_eq!(GMB, b"GMB");
    }

    /// EVM 表达保留分账本、存续余额和既有费用。 / EVM representation preserves native fen, existential deposit, and fees.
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
        // 联合投票阈值等于总票重。 / The joint vote threshold equals the total weight.
        assert_eq!(JOINT_VOTE_TOTAL, JOINT_VOTE_PASS_THRESHOLD);
    }
}
mod pow_const {

    use crate::pow_const::*;

    #[test]
    fn fullnode_total_issuance_is_consistent() {
        // 区块奖励乘区块数得到总发行。 / Total issuance equals block reward times block count.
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
