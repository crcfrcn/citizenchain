//! 核对清算行链上余额与用户存款总额，限制违反偿付能力的支出。 / Check the balance on the chain of the clearing bank with the total amount of user deposits, and limit the expenditure that violates the solvency.

use frame_support::{ensure, traits::Currency};
use sp_runtime::traits::SaturatedConversion;

use crate::{BankTotalDeposits, Config, Error};

/// 校验清算行清算账户在执行**一笔扣减**后仍保持偿付充足。 / Check that the clearing account of the clearing bank still maintains sufficient repayment after the execution of **a deduction**.
///
/// [`bank_cid`] 清算行 CID;由其派生清算账户(L2 存款准备金池) / [`bank_cid`] Clearing bank CID; derived from the clearing account (L2 deposit reserve pool)
/// [`debit_fen`] 即将从清算账户扣除的分(跨行时是本金+fee;同行时是 fee 部分) / [`debit_fen`] Points to be deducted from the clearing account (principal + fee when cross-bank; fee part when peer)
///
/// 语义: / Semantic:
/// - 读清算账户当前链上余额 `onchain` / - Read the current on-chain balance of the clearing account `onchain`
/// - 读本地总存款快照 `total_deposits` / - Read the snapshot of the local total deposit `total_deposits`
/// - 要求:`onchain - debit >= total_deposits`(扣款不能跌破总存款) / - Requirements: `onchain - debit >= total_deposits` (deductions cannot fall below the total deposit)
///
/// 不满足 → `Error::SolvencyProtected`,pallet 拒绝交易。 / Not satisfied → `Error::SolvencyProtected`, pallet rejects the transaction.
pub fn ensure_can_debit<T: Config>(
    bank_cid: &crate::InstitutionCidNumber,
    debit_fen: u128,
) -> Result<(), Error<T>> {
    // 身份=CID;资金落点=CID 派生清算账户;账本按 CID 键。 / Identity = CID; Fund landing point = CID derived clearing account; press the CID key in the ledger.
    let bank_clearing = crate::bank_check::clearing_account_of::<T>(bank_cid.as_slice())?;
    let onchain_balance: u128 =
        <T::Currency as Currency<T::AccountId>>::free_balance(&bank_clearing).saturated_into();
    let total_deposits = BankTotalDeposits::<T>::get(bank_cid);

    // 扣减后的主账户余额 / The balance of the main account after deduction
    let after_debit = onchain_balance
        .checked_sub(debit_fen)
        .ok_or(Error::<T>::InsufficientBankLiquidity)?;

    // 必须仍然 >= 总存款 / Must still >= total deposit
    ensure!(after_debit >= total_deposits, Error::<T>::SolvencyProtected);
    Ok(())
}

/// 返回当前清算行偿付率(万分之),用于事件和监控。 / Return the current clearing bank repayment rate (10,000), which is used for events and monitoring.
/// 例如:102% 返回 10200。总存款为 0 时返回 `u32::MAX`(无限富余)。 / For example: 102% returns 10200. Return `u32::MAX` (infinite surplus) when the total deposit is 0.
pub fn solvency_ratio_bp<T: Config>(bank_cid: &crate::InstitutionCidNumber) -> u32 {
    let Ok(bank_clearing) = crate::bank_check::clearing_account_of::<T>(bank_cid.as_slice()) else {
        return 0;
    };
    let onchain: u128 =
        <T::Currency as Currency<T::AccountId>>::free_balance(&bank_clearing).saturated_into();
    let total = BankTotalDeposits::<T>::get(bank_cid);
    if total == 0 {
        return u32::MAX;
    }
    let ratio = onchain.saturating_mul(10_000) / total;
    ratio.min(u32::MAX as u128) as u32
}
