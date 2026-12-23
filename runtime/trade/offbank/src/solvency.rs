//! 清算行总负债在提现或最终结算时扣减，不能动用其他清算行准备金。
use super::*;

/// 注册注资及管理员提款后的最低自有资金（分）。结算经营费可以动用这笔资金。
pub const MIN_CAPITAL: u128 = 100_000_000;

pub fn solvent(balance: u128, liability: u128) -> bool {
    balance >= liability
}

/// 管理员出款须计入本次全部支出。此判断不授予转账权限。
pub fn can_withdraw(balance: u128, liability: u128, debit: u128) -> bool {
    balance
        .checked_sub(debit)
        .and_then(|left| left.checked_sub(liability))
        .is_some_and(|capital| capital >= MIN_CAPITAL)
}

/// 只有本机构仍在经营的登记可以授权提款。最终执行与收签前共用这一检查。
pub fn withdrawal<T: Config>(
    offbank: &InstitutionCidNumber,
    source: &AccountId32,
    registration: [u8; 32],
    debit: u128,
) -> bool {
    let Some(node) = OffbankNodes::<T>::get(offbank) else {
        return false;
    };
    RegistrationId::<T>::get(offbank) == Some(registration)
        && NodePeerToInstitution::<T>::get(&node.peer_id).as_ref() == Some(offbank)
        && offbank_check::offbank_account_of::<T>(offbank).ok().as_ref() == Some(source)
        && offbank_check::ensure_institution_account::<T>(
            offbank,
            source,
            offbank_check::ACCOUNT_NAME_CLEARING,
        )
        .is_ok()
        && can_withdraw(
            T::Currency::free_balance(source),
            OffbankTotalDeposits::<T>::get(offbank),
            debit,
        )
}

/// 本金不计链上费。没有清算收入时也不产生最低费。
pub fn settlement_fee(income: u128) -> u128 {
    if income == 0 {
        0
    } else {
        genesis::core_const::calculate_transfer_fee(income, false)
    }
}

/// 本批收入先从负债中核销，链上费不足部分最多使用已有自有资金。
pub fn can_settle(capital: u128, income: u128) -> bool {
    settlement_fee(income).saturating_sub(income) <= capital
}

pub(crate) fn check<T: Config>(offbank: &InstitutionCidNumber) -> DispatchResult {
    let source = offbank_check::offbank_account_of::<T>(offbank)?;
    ensure!(
        solvent(
            T::Currency::free_balance(&source),
            OffbankTotalDeposits::<T>::get(offbank)
        ),
        Error::<T>::SolvencyProtected
    );
    Ok(())
}
pub(crate) fn debit<T: Config>(offbank: &InstitutionCidNumber, amount: u128) -> DispatchResult {
    check::<T>(offbank)?;
    let remaining = OffbankTotalDeposits::<T>::get(offbank)
        .checked_sub(amount)
        .ok_or(Error::<T>::SolvencyProtected)?;
    OffbankTotalDeposits::<T>::insert(offbank, remaining);
    Ok(())
}
