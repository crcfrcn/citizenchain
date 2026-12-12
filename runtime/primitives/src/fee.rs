//! 费用路由、报价和分账规则。 / Fee routing, quotes, and distribution.

use sp_runtime::{Debug, Perbill, Permill};

/// 链上费收取时点。 / On-chain fee timing.
#[derive(Clone, Copy, Eq, PartialEq, Debug, codec::Encode, codec::Decode, codec::DecodeWithMemTracking, scale_info::TypeInfo)]
pub enum FeeTiming {
    Outer,
    Execution,
}

/// 普通转账成功时收取。 / Charge only after a successful transfer.
pub const TRANSFER_FEE_TIMING: FeeTiming = FeeTiming::Execution;

/// 按调用方确定的付款账户统一收取并分账。 / Charge and distribute fees using the payer selected by the caller.
pub trait OnchainFeeCharger<AccountId, Balance> {
    /// 向指定账户收费并返回实收金额。 / Charge the specified payer and return the amount collected.
    fn charge(
        payer_account_id: &AccountId,
        transaction_amount: Balance,
        has_remark: bool,
    ) -> Result<Balance, sp_runtime::DispatchError>;
}

impl<AccountId, Balance> OnchainFeeCharger<AccountId, Balance> for () {
    fn charge(
        _payer: &AccountId,
        _transaction_amount: Balance,
        _has_remark: bool,
    ) -> Result<Balance, sp_runtime::DispatchError> {
        Err(sp_runtime::DispatchError::Other(
            "OnchainFeeChargerNotConfigured",
        ))
    }
}

/// 清算批次的付款来源。每笔金额和付款方由批次记录确定。 / Payer sources for a clearing batch. Each item specifies its payer and fee.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum OffchainFeePayer {
    BatchItemPayers,
}

/// 收费分支显式记录付款来源。 / Fee-bearing routes carry explicit payer sources.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum FeeRoute<AccountId, Balance> {
    /// 免通用交易费。兑换流动性费由资金池处理。 / Exempt from general fees. The pool handles swap liquidity fees.
    Free,
    /// 链上费报价、付款账户和收取时点。 / On-chain quote, payer, and collection timing.
    Onchain {
        fee_amount: Balance,
        payer_account_id: AccountId,
        timing: FeeTiming,
    },
    /// 按批次规则收取链下清算费。 / Charge off-chain clearing fees under batch rules.
    Offchain {
        fee_amount: Balance,
        payer_account_id: OffchainFeePayer,
    },
    /// 投出一票向签名者收取 1 元。 / Charge the signer one yuan per vote.
    Vote { payer_account_id: AccountId },
    /// 拒绝未开放、未归类或未获授权的调用。 / Reject disabled, unclassified, or unauthorized calls.
    Reject,
}

/// 协议只允许零 tip。 / The protocol allows only a zero tip.
pub const TRANSACTION_TIP: u128 = 0;

/// 同账户兑换的 LP 费留在池中。 / The pool retains the LP fee on same-account swaps.
pub const EXCHANGE_LP_FEE: Permill = Permill::from_parts(1_000);

// 链上费率为 0.1%，适用最低费。 / The on-chain fee is 0.1%, subject to a minimum.
pub const ONCHAIN_FEE_RATE: Perbill = Perbill::from_parts(1_000_000);

/// 链上最低费为 10 分。 / The on-chain minimum is ten fen.
pub const ONCHAIN_MIN_FEE: u128 = 10;

/// 投票和非空转账备注的定额费为 100 分。 / Votes and nonempty transfer remarks cost 100 fen.
pub const FLAT_FEE: u128 = 100;

// 链上手续费分账。 / On-chain fee distribution.
/// 铸块节点分成 80%。 / Block producer share of 80%.
pub const ONCHAIN_FEE_FULLNODE_PERCENT: u32 = 80;

/// 国家储委会分成 10%。 / National Reserve Committee share of 10%.
pub const ONCHAIN_FEE_NRC_PERCENT: u32 = 10;

/// 安全基金分成 10%。 / Safety fund share of 10%.
pub const ONCHAIN_FEE_SAFETY_FUND_PERCENT: u32 = 10;

// L2 清算费。 / L2 clearing fees.
/// 清算最低费为 1 分。 / The clearing minimum is one fen.
pub const OFFCHAIN_MIN_FEE: u128 = 1;

// 最低费用须为非零。 / Minimum fees must be nonzero.
const _: () = {
    assert!(ONCHAIN_MIN_FEE > 0);
    assert!(OFFCHAIN_MIN_FEE > 0);
};

/// 清算费率下限为 0.01%。 / Minimum clearing rate of 0.01%.
pub const OFFCHAIN_FEE_RATE_MIN: Perbill = Perbill::from_parts(100_000);

/// 清算费率上限为 0.1%。 / Maximum clearing rate of 0.1%.
pub const OFFCHAIN_FEE_RATE_MAX: Perbill = Perbill::from_parts(1_000_000);

/// 运营类费用乘数为 1。 / Operational fee multiplier of one.
pub const OPERATIONAL_FEE_MULTIPLIER: u8 = 1;

/// 本币最小单位计费，按费率取整后应用最低费。 / Round the fee in native subunits and apply the minimum.
pub fn calculate_onchain_fee(amount: u128) -> u128 {
    mul_perbill_round(amount, ONCHAIN_FEE_RATE).max(ONCHAIN_MIN_FEE)
}

/// 单笔和批次子项共用整分报价。 / Shared whole-fen quotes for single payments and batch items.
pub fn calculate_transfer_fee(amount: u128, has_remark: bool) -> u128 {
    calculate_onchain_fee(amount).saturating_add(if has_remark { FLAT_FEE } else { 0 })
}

/// 按币种精度换算同面额，拒绝溢出或非法精度。 / Align face values by denomination precision. Reject overflow or invalid precision.
pub fn transfer_fee_base(amount: u128, asset_decimals: u8, native_decimals: u8) -> Option<u128> {
    if asset_decimals > 18 || native_decimals > 18 { return None; }
    if native_decimals >= asset_decimals {
        amount.checked_mul(10u128.checked_pow(u32::from(native_decimals - asset_decimals))?)
    } else {
        amount.checked_div(10u128.checked_pow(u32::from(asset_decimals - native_decimals))?)
    }
}

sp_api::decl_runtime_apis! {
    /// 以发起链的本币最小单位报价。 / Quote in native subunits of the source chain.
    pub trait CrossChainFeeApi {
        fn quote_fee(asset_origin: sp_core::H256, amount: u128) -> Result<u128, sp_runtime::DispatchError>;
    }
}

fn mul_perbill_round(amount: u128, rate: Perbill) -> u128 {
    const PERBILL_DENOMINATOR: u128 = 1_000_000_000;
    let parts = rate.deconstruct() as u128;
    let whole = amount / PERBILL_DENOMINATOR;
    let remainder = amount % PERBILL_DENOMINATOR;

    // 先拆整量和余量，避免乘法溢出。 / Split the quotient and remainder before multiplying to avoid overflow.
    let whole_component = whole.saturating_mul(parts);
    let remainder_component =
        (remainder * parts).saturating_add(PERBILL_DENOMINATOR / 2) / PERBILL_DENOMINATOR;
    whole_component.saturating_add(remainder_component)
}



#[cfg(test)]
#[path = "../tests/fees.rs"]
mod tests;
