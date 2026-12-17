//! 验证费用公式、取整和分账。 / Check fee formulas, rounding, and distribution.

use super::mul_perbill_round;
use crate::core_const::*;
use proptest::prelude::*;
use sp_core::U256;

/// 三方分账合计为 100%。 / The three shares sum to 100%.
#[test]
fn onchain_fee_percents_sum_to_100() {
    assert_eq!(
        ONCHAIN_FEE_FULLNODE_PERCENT + ONCHAIN_FEE_NRC_PERCENT + ONCHAIN_FEE_SAFETY_FUND_PERCENT,
        100
    );
}

/// 每次投票收取 1 元。 / Each vote costs one yuan.
#[test]
fn shared_fee_equals_one_yuan() {
    assert_eq!(FLAT_FEE, 100);
}

/// 校验链下费率范围。 / Validate the off-chain rate range.
#[test]
fn offchain_rate_bounds_consistent() {
    assert!(
        OFFCHAIN_FEE_RATE_MIN.deconstruct() <= OFFCHAIN_FEE_RATE_MAX.deconstruct(),
        "OFFCHAIN_FEE_RATE_MIN must not exceed OFFCHAIN_FEE_RATE_MAX"
    );
}

/// 链上费率必须为正。 / The on-chain rate must be positive.
#[test]
fn onchain_rate_positive() {
    assert!(ONCHAIN_FEE_RATE.deconstruct() > 0);
}

/// 只允许零 tip。 / Only a zero tip is allowed.
#[test]
fn transaction_tip_is_disabled() {
    assert_eq!(TRANSACTION_TIP, 0);
}

#[test]
fn onchain_fee_uses_rate_rounding_and_minimum() {
    assert_eq!(calculate_onchain_fee(0), ONCHAIN_MIN_FEE);
    assert_eq!(calculate_onchain_fee(499), ONCHAIN_MIN_FEE);
    assert_eq!(calculate_onchain_fee(50_000), 50);
    assert_eq!(mul_perbill_round(500, ONCHAIN_FEE_RATE), 1);
    assert_eq!(mul_perbill_round(499, ONCHAIN_FEE_RATE), 0);
}

#[test]
fn onchain_fee_handles_u128_max_without_distortion() {
    assert_eq!(
        mul_perbill_round(u128::MAX, Perbill::from_percent(100)),
        u128::MAX
    );
}

/// 校验 Perbill 到基点的换算。 / Verify conversion from Perbill to basis points.
#[test]
fn offchain_perbill_to_bp_conversion_stable() {
    assert_eq!(OFFCHAIN_FEE_RATE_MIN.deconstruct() / 100_000, 1);
    assert_eq!(OFFCHAIN_FEE_RATE_MAX.deconstruct() / 100_000, 10);
}

#[test]
fn transfer_fee_goldens_and_per_item_rounding() {
    for (amount, fee) in [
        (1, 10),
        (100, 10),
        (10_499, 10),
        (10_500, 11),
        (100_000, 100),
    ] {
        assert_eq!(calculate_transfer_fee(amount, false), fee);
        assert_eq!(calculate_transfer_fee(amount, true), fee + 100);
    }
    assert_eq!(
        (0..3)
            .map(|_| calculate_transfer_fee(10_500, false))
            .sum::<u128>(),
        33
    );
    assert!(calculate_transfer_fee(u128::MAX, true) > 0);
}

/// LP 费独立按千分之一计。 / The separate LP fee is one per thousand.
#[test]
fn exchange_lp_fee_is_one_per_thousand() {
    assert_eq!(EXCHANGE_LP_FEE.deconstruct(), 1_000);
    assert_eq!(EXCHANGE_LP_FEE.mul_floor(10_000u128), 10);
    assert_eq!(ONCHAIN_MIN_FEE, 10);
}

/// 换算同面额精度后按本链最低费计。 / Align face-value precision and apply the local minimum fee.
#[test]
fn crosschain_nominal_fee_bases_and_overflow_are_exact() {
    for (amount, issued, local, base, fee) in [
        (1u128, 18, 2, 0u128, 10u128),
        (1_000_000_000_000_000_000_000, 18, 2, 100_000, 100),
        (1_000, 0, 2, 100_000, 100),
        (10_500_000_000, 8, 2, 10_500, 11),
        (10_500, 2, 2, 10_500, 11),
    ] {
        assert_eq!(transfer_fee_base(amount, issued, local), Some(base));
        assert_eq!(calculate_transfer_fee(base, false), fee);
    }
    assert_eq!(transfer_fee_base(u128::MAX, 2, 2), Some(u128::MAX));
    assert_eq!(transfer_fee_base(u128::MAX, 0, 18), None);
    assert_eq!(transfer_fee_base(1, 19, 2), None);
    assert_eq!(transfer_fee_base(1, 2, 19), None);
}

/// 按共享金标核对费用。 / Compare fees with shared golden vectors.
#[test]
fn crosschain_fee_fixture_contracts() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../gold/call.json")).unwrap();
    let rows = fixture["crosschain_fees"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    for row in rows {
        let amount = row["amount"].as_str().unwrap().parse::<u128>().unwrap();
        let base = transfer_fee_base(
            amount,
            row["asset_decimals"].as_u64().unwrap() as u8,
            row["native_decimals"].as_u64().unwrap() as u8,
        )
        .unwrap();
        assert_eq!(base.to_string(), row["expected_base"]);
        assert_eq!(
            calculate_transfer_fee(base, false).to_string(),
            row["expected_fee"]
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig {cases: 256, failure_persistence: None, rng_seed: proptest::test_runner::RngSeed::Fixed(20261029), ..ProptestConfig::default()})]
    #[test]
    fn fees_match_independent_wide_integer_reference(amount in any::<u128>(), other in any::<u128>()) {
        let expected = ((U256::from(amount) * U256::from(1_000_000u64)
            + U256::from(500_000_000u64)) / U256::from(1_000_000_000u64)).low_u128().max(10);
        prop_assert_eq!(calculate_onchain_fee(amount), expected);
        prop_assert!(calculate_onchain_fee(amount.min(other)) <= calculate_onchain_fee(amount.max(other)));
    }
}
