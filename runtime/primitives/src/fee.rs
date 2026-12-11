//! 全链费用协议唯一真源：五类费用路由、费率常量、计算公式与手续费分账。 / The only true source of the whole-chain fee protocol: five types of fee routing, rate constants, calculation formulas and handling fee division.

use sp_runtime::{Debug, Perbill, Permill};

/// 链上费收取时点；五类费用分类保持不变。 / The time of collection of on-chain fees; the classification of the five types of fees remains unchanged.
#[derive(Clone, Copy, Eq, PartialEq, Debug, codec::Encode, codec::Decode, codec::DecodeWithMemTracking, scale_info::TypeInfo)]
pub enum FeeTiming {
    Outer,
    Execution,
}

/// 普通转账仅在其业务事务成功时实际收取手续费。 / Ordinary transfers only charge a handling fee when their business transactions are successful.
pub const TRANSFER_FEE_TIMING: FeeTiming = FeeTiming::Execution;

/// 链上交易费执行接口。 / On-chain transaction fee execution interface.
///
/// 本接口不是第二套费用分类：调用方只能提交已经由业务规则确定的付款账户和 / This interface is not the second set of cost classification: the caller can only submit payment accounts that have been determined by business rules and
/// 交易金额和备注是否非空；具体实现统一收费、完整扣款并进入链上分账。 / Whether the transaction amount and notes are not empty; specifically, unified charging, complete deduction and entering the on-chain split account.
pub trait OnchainFeeCharger<AccountId, Balance> {
    /// 从 `payer_account_id` 收取 `transaction_amount` 对应的链上交易费并返回实收金额。 / Collect the on-chain transaction fee corresponding to `transaction_amount` from `payer_account_id` and return the actual amount.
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

/// 链下清算费付款来源。 / The source of payment of off-chain liquidation fee.
///
/// 一个批次可包含多个付款公民和多个付款方清算行，不能伪装成单一机构账户付款。 / A batch can contain multiple payment citizens and multiple payment party clearing banks, and cannot be disguised as a single institutional account payment.
/// 具体每笔 `payer_account_id + fee_amount` 直接以批次 item 为真源，由 offchain 执行器校验并扣账。 / Specifically, each `payer_account_id + fee_amount` directly takes the batch item as the real source, and is verified and deducted by the offchain actuator.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum OffchainFeePayer {
    BatchItemPayers,
}

/// 全链唯一费用路由类型。 / The unique cost routing type of the whole chain.
///
/// 付款关系直接绑定在三种收费分支中：链上费和投票费携带确切账户，链下批次 / The payment relationship is directly bound to three charging branches: on-chain fee and voting fee carry the exact account, off-chain batch
/// 携带多付款人来源。类型上不存在可选付款人、默认付款人或“解析失败后改扣 / Carry the source of multiple payers. There is no optional payer, default payer or "deduction after parsing failure" in the type.
/// 签名者”的回落空间；`Free` 与 `Reject` 也无法携带付款关系。 / The drop-back space of the "signatory"; `Free` and `Reject` cannot carry a payment relationship.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum FeeRoute<AccountId, Balance> {
    /// 不额外收通用交易费；兑换的LP费用由上游资金池自身处理。 / No additional general transaction fee; the upstream pool handles exchange LP fees.
    Free,
    /// 链上交易费的精确报价、付款账户与收取时点；执行期报价仅供审阅。 / The exact quotation, payment account and collection time of the on-chain transaction fee; the quotation of the execution period is only for review.
    Onchain {
        fee_amount: Balance,
        payer_account_id: AccountId,
        timing: FeeTiming,
    },
    /// 链下交易费：费用由链下清算模块按批次业务规则计算并收取。 / Off-chain transaction fee: The fee is calculated and collected by the off-chain clearing module according to the batch business rules.
    Offchain {
        fee_amount: Balance,
        payer_account_id: OffchainFeePayer,
    },
    /// 实际投票费：管理员或公民投出一票时由签名者固定支付 1 元。 / Actual voting fee: When the administrator or citizen casts a vote, the signer shall pay a fixed payment of 1 yuan.
    Vote { payer_account_id: AccountId },
    /// 明确拒绝：未开放、未归类、付款关系或授权关系不成立的调用。 / Clear rejection: calls that are not open, unclassified, payment relationship or authorization relationship is not established.
    Reject,
}

/// 交易 tip 协议值：tip 不属于交易费，全链只允许零。 / Transaction tip agreement value: tip does not belong to the transaction fee, and only zero is allowed in the whole chain.
pub const TRANSACTION_TIP: u128 = 0;

/// 同账户兑换的LP费率，计入上游报价并留在池中；不重复收转账费。 / Same-account exchange LP fee, included in upstream quotes and retained in the pool; no additional transfer fee.
pub const EXCHANGE_LP_FEE: Permill = Permill::from_parts(1_000);

// 链上交易费:`max(amount × 0.1%, ONCHAIN_MIN_FEE)`。 / On-chain transaction fee: `max(amount × 0.1%, ONCHAIN_MIN_FEE)`.
pub const ONCHAIN_FEE_RATE: Perbill = Perbill::from_parts(1_000_000);

/// 链上交易单笔最小手续费:10 FEN = 0.1 元。 / The minimum handling fee for a single on-chain transaction: 10 FEN = 0.1 yuan.
pub const ONCHAIN_MIN_FEE: u128 = 10;

/// 投票定额费及普通、多签转账非空备注附加费，单位为分：100 分 = 1 元。 / Voting quota fee and ordinary and multi-signed transfer non-empty note surcharge, the unit is: 100 points = 1 yuan.
pub const FLAT_FEE: u128 = 100;

// 链上交易手续费分账。 / On-chain transaction fees are divided into accounts.
/// 铸块全节点分成:80%。 / The whole node of the casting block is divided into: 80%.
pub const ONCHAIN_FEE_FULLNODE_PERCENT: u32 = 80;

/// 国家储委会账户分成:10%。 / Account share of the National Reserve Committee: 10%.
pub const ONCHAIN_FEE_NRC_PERCENT: u32 = 10;

/// 安全基金账户分成:10%。 / Safety fund account share: 10%.
pub const ONCHAIN_FEE_SAFETY_FUND_PERCENT: u32 = 10;

// 链下清算行 L2 手续费。 / Under-chain clearing bank L2 handling fee.
/// 链下交易单笔最小手续费:1 FEN = 0.01 元。 / The minimum handling fee for a single transaction under the chain: 1 FEN = 0.01 yuan.
pub const OFFCHAIN_MIN_FEE: u128 = 1;

// 两类可收费路径的最低费用必须在编译期保持非零，避免被误改为免费。 / The minimum cost of the two types of chargeable paths must be kept non-zero during the compilation period to avoid being mistakenly changed to free.
const _: () = {
    assert!(ONCHAIN_MIN_FEE > 0);
    assert!(OFFCHAIN_MIN_FEE > 0);
};

/// 链下清算行个体费率下限:0.01%。 / The lower limit of the individual rate of the off-chain clearing bank: 0.01%.
pub const OFFCHAIN_FEE_RATE_MIN: Perbill = Perbill::from_parts(100_000);

/// 链下清算行个体费率上限:0.1%。 / The upper limit of the individual rate of the off-chain clearing bank: 0.1%.
pub const OFFCHAIN_FEE_RATE_MAX: Perbill = Perbill::from_parts(1_000_000);

/// 运营类交易费乘数:1,不额外加价。 / Operation transaction fee multiplier: 1, no additional price increase.
pub const OPERATIONAL_FEE_MULTIPLIER: u8 = 1;

/// 按本链最小单位计算链上手续费；各国复用同一公式和本国常量。 / Calculate transfer fees in local smallest units using the same formula and national constants.
///
/// 公式：`max(round(amount × ONCHAIN_FEE_RATE), ONCHAIN_MIN_FEE)`。 / Formula: `max(round(amount × ONCHAIN_FEE_RATE), ONCHAIN_MIN_FEE)`.
pub fn calculate_onchain_fee(amount: u128) -> u128 {
    mul_perbill_round(amount, ONCHAIN_FEE_RATE).max(ONCHAIN_MIN_FEE)
}

/// 普通单笔和批次子项共用的精确整分报价。 / Accurate whole quotation shared by ordinary single and batch sub-items.
pub fn calculate_transfer_fee(amount: u128, has_remark: bool) -> u128 {
    calculate_onchain_fee(amount).saturating_add(if has_remark { FLAT_FEE } else { 0 })
}

/// 同面额计费只对齐最小单位，不采用汇率；溢出和非法精度拒绝。 / Nominal fee bases align smallest units without exchange rates; reject overflow and invalid precision.
pub fn transfer_fee_base(amount: u128, asset_decimals: u8, native_decimals: u8) -> Option<u128> {
    if asset_decimals > 18 || native_decimals > 18 { return None; }
    if native_decimals >= asset_decimals {
        amount.checked_mul(10u128.checked_pow(u32::from(native_decimals - asset_decimals))?)
    } else {
        amount.checked_div(10u128.checked_pow(u32::from(asset_decimals - native_decimals))?)
    }
}

sp_api::decl_runtime_apis! {
    /// 报价始终以发起链本币最小单位返回，不执行扣款。 / Quotes always return initiating-chain native smallest units without charging.
    pub trait CrossChainFeeApi {
        fn quote_fee(asset_origin: sp_core::H256, amount: u128) -> Result<u128, sp_runtime::DispatchError>;
    }
}

fn mul_perbill_round(amount: u128, rate: Perbill) -> u128 {
    const PERBILL_DENOMINATOR: u128 = 1_000_000_000;
    let parts = rate.deconstruct() as u128;
    let whole = amount / PERBILL_DENOMINATOR;
    let remainder = amount % PERBILL_DENOMINATOR;

    // 先拆整分量和尾量，避免极大金额直接执行 `amount * parts` 发生溢出失真。 / First, disassemble the component and tail quantity to avoid the overflow distortion of the large amount directly executing `amount * parts`.
    let whole_component = whole.saturating_mul(parts);
    let remainder_component =
        (remainder * parts).saturating_add(PERBILL_DENOMINATOR / 2) / PERBILL_DENOMINATOR;
    whole_component.saturating_add(remainder_component)
}



#[cfg(test)]
#[path = "../tests/fees.rs"]
mod tests;
