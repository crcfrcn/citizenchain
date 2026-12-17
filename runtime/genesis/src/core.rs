//! 链身份、货币、区块和账户常量。 / Chain identity, currency, block, and account constants.

use sp_runtime::{Debug, Perbill, Permill};

// 国家与币种资料来自 CC58 登记，缺项时编译失败。 / National and currency metadata require a complete CC58 record.
pub const TOKEN_SYMBOL: &str = match crate::cid::code::COUNTRY_ENTRY.properties.token_symbol {
    Some(symbol) if !symbol.is_empty() => symbol,
    _ => panic!("CC58 registration must provide a token symbol"),
};
pub const TOKEN_DECIMALS: u32 = match crate::cid::code::COUNTRY_ENTRY.properties.token_decimals {
    Some(decimals) => decimals as u32,
    None => panic!("CC58 registration must provide token decimals"),
};
pub const TOKEN_MIN_UNIT: u128 = 1; // 最小单位为一分 / One fen is the minimum unit

/// EVM 金额精度为 18 位，链上账本按分记账。 / EVM uses 18 decimals and the native ledger uses fen.
pub const EVM_DECIMALS: u32 = 18;
/// 每分对应的 EVM 最小单位数。 / EVM subunits per native fen.
pub const NATIVE_TO_ETH_RATIO: u64 = 10u64.pow(EVM_DECIMALS - TOKEN_DECIMALS);

// 更改本国币种精度须同步修改计价规则。 / Align amount rules before changing national currency precision.
const _: () = {
    assert!(TOKEN_DECIMALS == 2);
    assert!(TOKEN_MIN_UNIT == 1);
    assert!(EVM_DECIMALS == 18);
    assert!(NATIVE_TO_ETH_RATIO == 10_000_000_000_000_000);
};

pub const CC58_FORMAT: u16 = crate::cid::code::COUNTRY_ENTRY.properties.cc58_format; // CC58 地址前缀 / CC58 address prefix
/// Ethereum 签名 ChainId。 / Ethereum signing chain ID.
pub const ETHEREUM_CHAIN_ID: u64 = 2027;
pub const CHAIN_NAME: &str = crate::cid::code::COUNTRY_ENTRY.name; // 链显示名 / Chain display name
pub const CHAIN_ID: &str = crate::cid::code::COUNTRY_ENTRY.id; // 链规 ID / Chain spec ID
pub const WEBSITE: &str = crate::cid::code::COUNTRY_ENTRY.properties.website; // 链官网 / Chain website
pub const BLOCK_HASH_COUNT: u32 = 2400; // 近期区块哈希保留数 / Number of retained recent block hashes
pub const NORMAL_DISPATCH_PERCENT: u32 = 75; // 普通交易权重比例 / Normal dispatch weight share
pub const MAX_BLOCK_BYTES: u32 = 100 * 1024 * 1024; // 区块上限 100 MB / 100 MB block limit

// 省储行质押利率。 / Provincial reserve bank staking rates.
pub const PROVINCIALBANK_INITIAL_INTEREST_BP: u32 = 100; // 初始年利率 1% / Initial annual rate of 1%
pub const PROVINCIALBANK_INTEREST_DECREASE_BP: u32 = 1; // 每年下降 0.01 个百分点 / Annual reduction of 0.01 percentage points
pub const PROVINCIALBANK_INTEREST_DURATION_YEARS: u32 = 100; // 年利率递减期限 / Rate reduction period
pub const ENABLE_PROVINCIALBANK_INTEREST_DECAY: bool = true; // 启用利率递减 / Enable rate reduction

// 账户策略。 / Account policy.
pub const ACCOUNT_EXISTENTIAL_DEPOSIT: u128 = 111; // 低于 111 分时回收账户并销毁余额 / Reap the account and burn its balance below 111 fen
pub const ALLOW_ZERO_BALANCE_ACCOUNT: bool = false; // 零余额账户开关 / Zero-balance account flag
pub const ENABLE_DUST_CLEANUP: bool = true; // 零头回收开关 / Dust reaping flag
pub const ALLOW_LOCAL_ADDRESS_GENERATION: bool = true; // 本地地址生成开关 / Local address generation flag

pub use crate::sign::{
    CID_NUMBER_MAX_BYTES, GMB, OP_SIGN_CITIZEN_IDENTITY, OP_SIGN_DEREGISTER, OP_SIGN_INST,
};

// 投票治理常量。 / Voting governance constants.
pub const PRC_COUNT: u32 = (crate::cid::country::country_cb::COUNTRY_CB.len() - 1) as u32; // 初始省储委会数量 / Initial provincial reserve committee count
pub const PRB_COUNT: u32 = crate::cid::country::country_ch::COUNTRY_CH.len() as u32; // 初始省储行数量 / Initial provincial reserve bank count

// 内部投票阈值。 / Internal vote thresholds.
pub const NRC_INTERNAL_THRESHOLD: u32 = 13; // 国家储委会 / National Reserve Committee
pub const PRC_INTERNAL_THRESHOLD: u32 = 6; // 省储委会 / Provincial reserve committee
pub const PRB_INTERNAL_THRESHOLD: u32 = 6; // 省储行 / Provincial reserve bank
pub const NJD_INTERNAL_THRESHOLD: u32 = 8; // 国家司法院 / National court

// 联合投票权重与阈值。 / Joint vote weights and thresholds.
pub const NRC_JOINT_VOTE_WEIGHT: u32 = 19; // 国储会通过内部投票时计 19 票，否则计 0 票 / National committee contributes 19 votes on internal approval, otherwise zero
pub const PRC_JOINT_VOTE_WEIGHT: u32 = 1; // 每个获内部批准的省储委会票重 / Weight per internally approved provincial committee
pub const PRB_JOINT_VOTE_WEIGHT: u32 = 1; // 每家获内部批准的省储行票重 / Weight per internally approved provincial bank
pub const JOINT_VOTE_TOTAL: u32 = NRC_JOINT_VOTE_WEIGHT
    + (PRC_COUNT * PRC_JOINT_VOTE_WEIGHT)
    + (PRB_COUNT * PRB_JOINT_VOTE_WEIGHT); // 联合投票总票重 / Total joint vote weight
pub const JOINT_VOTE_PASS_THRESHOLD: u32 = 105; // 全票执行，否则进入公民投票 / Execute unanimously or proceed to a citizen vote

// 以区块计的投票期限。 / Voting periods in blocks.
pub const VOTING_DURATION_DAYS: u32 = 30; // 默认期限为 30 天 / Default period of 30 days
pub const BLOCKS_PER_DAY: u32 = crate::pow_const::BLOCKS_PER_DAY as u32; // 每日区块数 / Blocks per day
pub const VOTING_DURATION_BLOCKS: u32 = BLOCKS_PER_DAY * VOTING_DURATION_DAYS; // 以区块计的默认期限 / Default period in blocks

// 决议发行限额。 / Resolution issuance limits.
pub const RESOLUTION_ISSUANCE_MAX_REASON_LEN: u32 = 1024; // 发行理由最大长度 / Maximum issuance reason length
pub const RESOLUTION_ISSUANCE_MAX_ALLOCATIONS: u32 = PRC_COUNT; // 单次分配条目上限 / Maximum allocations per resolution

/// 宪法不可修改条款。 / Immutable constitutional articles.
pub const IMMUTABLE_CONSTITUTION_ARTICLES: [u32; 8] = [1, 2, 3, 17, 19, 24, 34, 42];

// 费用路由、报价和分账规则。 / Fee routing, quotes, and distribution.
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
mod fee_tests;

/// 公民链 GRANDPA 最终性规则标记，与同块的 ScheduledChange 一起生效。 / CitizenChain finality rule, enacted with the scheduled change in the same block.
pub const FINALITY_RULE_ENGINE: sp_runtime::ConsensusEngineId = *b"CCFN";
pub const FINALITY_RULE_STORAGE: &[u8] = b":citizenchain:finality-rule";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, codec::Encode, codec::Decode, codec::DecodeWithMemTracking, scale_info::TypeInfo)]
pub enum FinalityRule {
    #[default]
    Standard,
    Single,
    Operation,
}

impl FinalityRule {
    pub fn successors(self, next: Self) -> bool {
        matches!((self, next), (Self::Standard, Self::Single) | (Self::Single, Self::Operation))
    }

    /// 拒绝重复或损坏的标记；调用方还需校验同块的权威集变更。 / Reject duplicate or malformed markers; the caller validates the authority change in the same block.
    pub fn announced(digest: &sp_runtime::Digest) -> Result<Option<Self>, &'static str> {
        use codec::DecodeAll;
        let mut rule = None;
        for (engine, data) in digest.logs().iter().filter_map(|item| item.as_consensus()) {
            if engine != FINALITY_RULE_ENGINE { continue; }
            if rule.is_some() { return Err("duplicate finality rule"); }
            rule = Some(Self::decode_all(&mut &data[..]).map_err(|_| "invalid finality rule")?);
        }
        Ok(rule)
    }
}
