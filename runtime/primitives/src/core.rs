//! 链身份、货币、区块和账户常量。 / Chain identity, currency, block, and account constants.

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
