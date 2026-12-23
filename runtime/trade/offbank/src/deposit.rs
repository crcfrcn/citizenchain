//! 同一钱包可在多家清算行独立开户。资金和计数随外层调用同一事务提交。
use super::*;
use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
use frame_support::traits::ExistenceRequirement::KeepAlive;
use genesis::core_const::{calculate_transfer_fee, OnchainFeeCharger};

pub(crate) fn do_open<T: Config>(
    user: AccountId32,
    offbank_cid: InstitutionCidNumber,
    amount: u128,
) -> DispatchResult {
    ensure!(
        !Accounts::<T>::contains_key(&offbank_cid, &user),
        Error::<T>::AlreadyOpen
    );
    offbank_check::ensure_can_be_bound::<T>(&offbank_cid)?;
    if amount == 0 { solvency::check::<T>(&offbank_cid)?; }
    let count = OffbankAccountCount::<T>::get(&offbank_cid)
        .checked_add(1)
        .ok_or(Error::<T>::Overflow)?;
    OffbankAccountCount::<T>::insert(&offbank_cid, count);
    Accounts::<T>::insert(&offbank_cid, &user, Account::default());
    Pallet::<T>::deposit_event(Event::Opened {
        user: user.clone(),
        offbank_cid: offbank_cid.clone(),
    });
    if amount > 0 {
        do_deposit::<T>(user, offbank_cid, amount)?;
    }
    Ok(())
}
pub(crate) fn do_deposit<T: Config>(
    user: AccountId32,
    offbank_cid: InstitutionCidNumber,
    amount: u128,
) -> DispatchResult {
    ensure!(amount > 0, Error::<T>::DepositAmountTooSmall);
    let mut account = Accounts::<T>::get(&offbank_cid, &user).ok_or(Error::<T>::NotOpen)?;
    offbank_check::ensure_can_be_bound::<T>(&offbank_cid)?;
    let reserve = offbank_check::offbank_account_of::<T>(&offbank_cid)?;
    ensure!(reserve != user, Error::<T>::SelfTransferNotAllowed);
    ensure!(
        T::InstitutionAsset::can_spend(&user, InstitutionAssetAction::L3DepositIn),
        Error::<T>::DepositForbidden
    );
    // 充值同时增加负债，不得以新增存款掩盖已有负债缺口。
    let liability = OffbankTotalDeposits::<T>::get(&offbank_cid);
    ensure!(solvency::solvent(T::Currency::free_balance(&reserve), liability), Error::<T>::SolvencyProtected);
    let total = liability
        .checked_add(amount)
        .ok_or(Error::<T>::Overflow)?;
    account.deposit_id = account
        .deposit_id
        .checked_add(1)
        .ok_or(Error::<T>::Overflow)?;
    T::Currency::transfer(&user, &reserve, amount, KeepAlive)?;
    ensure!(
        solvency::solvent(T::Currency::free_balance(&reserve), total),
        Error::<T>::SolvencyProtected
    );
    OffbankTotalDeposits::<T>::insert(&offbank_cid, total);
    Accounts::<T>::insert(&offbank_cid, &user, &account);
    Pallet::<T>::deposit_event(Event::Deposited {
        user,
        offbank_cid,
        amount,
        deposit_id: account.deposit_id,
    });
    Ok(())
}
pub(crate) fn do_withdraw<T: Config>(
    user: AccountId32,
    offbank_cid: InstitutionCidNumber,
    amount: u128,
    a: Approval<BlockNumberFor<T>>,
) -> DispatchResult {
    ensure!(amount > 0, Error::<T>::WithdrawAmountTooSmall);
    nonce::check::<T>(&offbank_cid, &user, Some(amount), &a)?;
    let fee = calculate_transfer_fee(amount, false);
    ensure!(fee <= a.max_fee, Error::<T>::FeeLimit);
    let debit = amount.checked_add(fee).ok_or(Error::<T>::Overflow)?;
    let reserve = offbank_check::offbank_account_of::<T>(&offbank_cid)?;
    ensure!(reserve != user, Error::<T>::SelfTransferNotAllowed);
    ensure!(
        T::InstitutionAsset::can_spend(&reserve, InstitutionAssetAction::L3WithdrawOut),
        Error::<T>::WithdrawForbidden
    );
    solvency::debit::<T>(&offbank_cid, debit)?;
    let charged = T::OnchainFeeCharger::charge(&reserve, amount, false)
        .map_err(|_| Error::<T>::InsufficientOffbankLiquidity)?;
    ensure!(charged == fee, Error::<T>::InvalidApproval);
    T::Currency::transfer(&reserve, &user, amount, KeepAlive)
        .map_err(|_| Error::<T>::InsufficientOffbankLiquidity)?;
    solvency::check::<T>(&offbank_cid)?;
    Accounts::<T>::insert(
        &offbank_cid,
        &user,
        Account {
            deposit_id: a.deposit_id,
            withdraw_id: a.withdraw_id,
        },
    );
    Pallet::<T>::deposit_event(Event::Withdrawn {
        user,
        offbank_cid,
        amount,
        fee,
        withdraw_id: a.withdraw_id,
    });
    Ok(())
}
/// 清算行结清全部事务后方可签署。期间任何充值、提现都使旧确认失效。
pub(crate) fn do_close<T: Config>(
    user: AccountId32,
    offbank_cid: InstitutionCidNumber,
    a: Approval<BlockNumberFor<T>>,
) -> DispatchResult {
    ensure!(a.max_fee == 0, Error::<T>::InvalidApproval);
    nonce::check::<T>(&offbank_cid, &user, None, &a)?;
    let count = OffbankAccountCount::<T>::get(&offbank_cid)
        .checked_sub(1)
        .ok_or(Error::<T>::Overflow)?;
    if count == 0 {
        OffbankAccountCount::<T>::remove(&offbank_cid);
    } else {
        OffbankAccountCount::<T>::insert(&offbank_cid, count);
    }
    Accounts::<T>::remove(&offbank_cid, &user);
    Pallet::<T>::deposit_event(Event::Closed { user, offbank_cid });
    Ok(())
}
