//! 定义机构资产操作枚举及受限资金操作接口。 / Define the enumeration of institutional asset operations and the interface of restricted funds.

use codec::{Decode, Encode, MaxEncodedLen};
use scale_info::TypeInfo;

/// 机构账户资金动作枚举。 / Enumeration of institutional account funds.
///
/// 这里只描述“内部动钱”的执行动作,不描述提案、投票、管理员变更等纯治理动作。 / It only describes the execution action of "internal money movement", not the pure governance action such as proposal, voting, administrator change, etc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum InstitutionAssetAction {
    /// 注册局创建机构时，从本机构明确资金账户划转非零初始余额。 / When the registry creates an institution, the non-zero initial balance shall be transferred from the institution's clear fund account.
    InstitutionCreateFunding,
    /// 机构多签转账执行:从 `main_account` 向外部收款地址转账,并扣手续费。 / The agency's multi-sign transfer execution: transfer money from `main_account` to the external collection address, and deduct the handling fee.
    MultisigTransferExecute,
    /// 多签账户关闭执行:把 `main_account` 的余额整体转出。 / Multi-sign account closure execution: transfer the balance of `main_account` as a whole.
    MultisigCloseExecute,
    /// 省储行手续费账户归集:从 `fee_account` 划回机构主账户。 / Provincial Reserve Bank fee account collection: transfer back to the main account of the institution from `fee_account`.
    OffchainFeeSweepExecute,
    /// 国家储委会安全基金转账:从 `SAFETY_FUND_ACCOUNT` 向指定收款地址转账。 / National Reserve Commission safety fund transfer: transfer from `SAFETY_FUND_ACCOUNT` to the designated collection address.
    NrcSafetyFundTransfer,
    // ========== 清算行(L2)体系动作 ========== / ========= Liquidation line (L2) system action =========
    /// L3 用户向清算行清算账户充值。source 为 L3 自持账户。 / L3 users recharge the clearing account of the clearing bank. The source is L3 self-owned account.
    L3DepositIn,
    /// 清算账户向 L3 自持账户提现。source 为清算账户。 / Withdraw cash from the clearing account to the L3 self-held account. Source is the liquidation account.
    L3WithdrawOut,
    /// 清算账户在扫码清算时扣款(本金 + 手续费)。source 为清算账户。 / The liquidation account will be deducted (principal + handling fee) when the code is scanned for liquidation. Source is the liquidation account.
    L2ClearingDebit,
}

/// 机构账户资金白名单检查器。 / Whitelist checker for institutional account funds.
///
/// 该接口只解决“哪些内部执行动作可以从哪些制度账户扣钱”。 / This interface only solves the problem of "which internal execution actions can be deducted from which system accounts".
/// 外部签名权限、提案投票权限、地址注册权限仍由各自模块负责。 / External signature permissions, proposal voting permissions and address registration permissions are still the responsibility of their respective modules.
pub trait InstitutionAsset<AccountId> {
    fn can_spend(source: &AccountId, action: InstitutionAssetAction) -> bool;
}

impl<AccountId> InstitutionAsset<AccountId> for () {
    fn can_spend(_source: &AccountId, _action: InstitutionAssetAction) -> bool {
        true
    }
}
