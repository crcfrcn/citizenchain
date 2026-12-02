//! 定义货币精度、存续余额、CC58前缀和基础链参数。 / Define currency accuracy, deposit balance, CC58 prefix and basic chain parameters.

// 国家资料仅引用CC58登记；缺失币种信息必须编译失败，不能回退为中国币种。 / National metadata comes only from CC58; incomplete currency registration fails compilation.
pub const TOKEN_SYMBOL: &str = match crate::cid::code::COUNTRY_ENTRY.properties.token_symbol {
    Some(symbol) if !symbol.is_empty() => symbol,
    _ => panic!("CC58 registration must provide a token symbol"),
};
pub const TOKEN_DECIMALS: u32 = match crate::cid::code::COUNTRY_ENTRY.properties.token_decimals {
    Some(decimals) => decimals as u32,
    None => panic!("CC58 registration must provide token decimals"),
};
pub const TOKEN_MIN_UNIT: u128 = 1; // 最小计价单位（1 分） / Minimum pricing unit (1 point)

/// EVM 原生公民币的兼容表达精度；真实账本仍永久按分计价。 / The compatibility expression accuracy of EVM native citizen coins; the real ledger is still permanently calculated by the point.
pub const EVM_DECIMALS: u32 = 18;
/// 一个原生分单位对应的 EVM 金额单位数，供 Revive NativeToEthRatio 使用。 / The number of EVM amount units corresponding to a native sub-unit is used by Revive NativeToEthRatio.
pub const NATIVE_TO_ETH_RATIO: u64 = 10u64.pow(EVM_DECIMALS - TOKEN_DECIMALS);

// 本Fork金额政策仍按两位精度；其他Fork必须同步调整其金额政策，不能仅改登记精度。 / This fork's monetary policy requires two decimals; other forks must align their policies with their registration.
const _: () = {
    assert!(TOKEN_DECIMALS == 2);
    assert!(TOKEN_MIN_UNIT == 1);
    assert!(EVM_DECIMALS == 18);
    assert!(NATIVE_TO_ETH_RATIO == 10_000_000_000_000_000);
};

pub const CC58_FORMAT: u16 = crate::cid::code::COUNTRY_ENTRY.properties.cc58_format; // 地址格式前缀（CC58） / Address format prefix (CC58)
/// Ethereum交易签名使用的ChainId，与CC58地址格式及chain spec标识分别管理。 / The ChainId used by the Ethereum transaction signature is managed separately from the CC58 address format and chain spec identification.
pub const ETHEREUM_CHAIN_ID: u64 = 2027;
pub const CHAIN_NAME: &str = crate::cid::code::COUNTRY_ENTRY.name; // 链显示名称 / Chain display name
pub const CHAIN_ID: &str = crate::cid::code::COUNTRY_ENTRY.id; // 链唯一 ID（chain spec id） / Chain unique ID (chain spec id)
pub const WEBSITE: &str = crate::cid::code::COUNTRY_ENTRY.properties.website; // 链官网 / Chain website
pub const BLOCK_HASH_COUNT: u32 = 2400; // 最近区块哈希保留数量 / The number of recent block hash retention
pub const NORMAL_DISPATCH_PERCENT: u32 = 75; // 普通交易可用区块权重比例 / The weight ratio of available blocks for ordinary transactions
pub const MAX_BLOCK_BYTES: u32 = 100 * 1024 * 1024; // 单区块最大字节数：100MB / The maximum number of bytes in a single block: 100MB

// 省储行质押年利率模型。 / Provincial Reserve Bank pledge annual interest rate model.
pub const PROVINCIALBANK_INITIAL_INTEREST_BP: u32 = 100; // 省储行初始年利率（第一年）：1.00% / Provincial Reserve Bank Initial Annual Interest Rate (First Year): 1.00%
pub const PROVINCIALBANK_INTEREST_DECREASE_BP: u32 = 1; // 年利率递减值：0.01% / Annual interest rate decreasing value: 0.01%
pub const PROVINCIALBANK_INTEREST_DURATION_YEARS: u32 = 100; // 利率递减年限（100 年后归零） / Interest rate decreasing period (return to zero after 100 years)
pub const ENABLE_PROVINCIALBANK_INTEREST_DECAY: bool = true; // 是否启用逐年递减利率模型 / Whether to enable the year-by-year decreasing interest rate model

// 安全与反滥用参数。 / Security and anti-abuse parameters.
pub const ACCOUNT_EXISTENTIAL_DEPOSIT: u128 = 111; // 账户存在最低余额（Existential Deposit），余额 < 111 分 → 链上账户状态被删除，剩余余额销毁 / There is a minimum balance (Existential Deposit) in the account, and the balance is < 111 points → The on-chain account status is deleted and the remaining balance is destroyed
pub const ALLOW_ZERO_BALANCE_ACCOUNT: bool = false; // 是否允许零余额账户存在（必须关闭） / Whether to allow the existence of zero-balance accounts (must be closed)
pub const ENABLE_DUST_CLEANUP: bool = true; // 是否允许 Dust 回收（必须开启） / Whether Dust recycling is allowed (must be turned on)
pub const ALLOW_LOCAL_ADDRESS_GENERATION: bool = true; // 是否允许无限地址本地生成（链下） / Whether to allow local generation of unlimited addresses (under the chain)

/// 地址派生与签名 payload 共用的域分隔符。 / The domain separator shared by the address derived from the signature payload.
pub const GMB: &[u8; 3] = b"GMB";

/// CID 机构号 `cid_number` 的统一最大字节数。 / The unified maximum number of bytes of the CID institution number `cid_number`.
pub const CID_NUMBER_MAX_BYTES: u32 = 32;

// 签名 payload op_tag 从 `crate::sign` 透出。 / Signature payload op_tag is transparent from `crate::sign`.
pub use crate::sign::{OP_SIGN_CITIZEN_IDENTITY, OP_SIGN_DEREGISTER, OP_SIGN_INST};
