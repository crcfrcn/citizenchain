//! 执行清算行绑定、充值、提现和切换，维护存款余额。 / Perform clearing bank binding, top-up, withdrawal and switching, and maintain the deposit balance.

use frame_support::{
    ensure,
    storage::with_storage_layer,
    traits::{Currency, ExistenceRequirement::KeepAlive},
};
use genesis::{
    core_const::{calculate_transfer_fee, OnchainFeeCharger},
};
use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
use sp_runtime::{traits::SaturatedConversion, DispatchError, DispatchResult};

use crate::{
    bank_check, BankTotalDeposits, Config, DepositBalance, Error, Event, Pallet, UserBank,
};

type BalanceOf<T> =
    <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

/// `bind_clearing_bank`:L3 绑定清算行主账户,绑定即开户。 / `bind_clearing_bank`:L3 binds the main account of the clearing bank, and the binding means opening an account.
///
/// 约束: / Constraint:
/// - L3 未绑定其他清算行 / - L3 is not bound to other clearing banks
/// - `bank_main_account` 必须满足 `bank_check::ensure_can_be_bound`(K1=S/F + Active + 主账户) / - `bank_main_account` must meet `bank_check::ensure_can_be_bound`(K1=S/F + Active + main account)
/// - 无预存,`DepositBalance` 初始化为 0 / - No pre-deposit, `DepositBalance` is initialized to 0
pub fn do_bind_clearing_bank<T: Config>(
    user: T::AccountId,
    bank_cid: crate::InstitutionCidNumber,
) -> DispatchResult {
    // 1. 不允许重复绑定 / 1. Repeated binding is not allowed.
    ensure!(
        !UserBank::<T>::contains_key(&user),
        Error::<T>::AlreadyHasBank
    );

    // 2. 清算行合法性(按 CID:K1 主体属性 + 资格 + 已声明节点) / 2. Legality of the clearing line (by CID: K1 subject attribute + qualification + declared node)
    bank_check::ensure_can_be_bound::<T>(bank_cid.as_slice()).map_err(DispatchError::from)?;

    // 3. 落存储(身份主键=CID) / 3. Drop storage (identity primary key = CID)
    UserBank::<T>::insert(&user, &bank_cid);
    DepositBalance::<T>::insert(&bank_cid, &user, 0u128);

    Pallet::<T>::deposit_event(Event::<T>::BankBound { user, bank_cid });
    Ok(())
}

/// `deposit`:L3 自持账户 → 清算行主账户充值。 / `deposit`: L3 self-held account → clearing bank main account recharge.
pub fn do_deposit<T: Config>(user: T::AccountId, amount: u128) -> DispatchResult {
    ensure!(amount > 0, Error::<T>::DepositAmountTooSmall);

    let bank_cid = UserBank::<T>::get(&user).ok_or(Error::<T>::NoOpenedBank)?;
    // 资金落点=CID 派生清算账户(L2 存款准备金池)。 / Fund landing point = CID derived liquidation account (L2 deposit reserve pool).
    let bank_clearing = bank_check::clearing_account_of::<T>(bank_cid.as_slice())?;

    // 资金白名单:允许 L3 向清算行清算账户转入(DepositIn 动作,源=充值用户) / Fund whitelist: Allow L3 to be transferred to the clearing bank's liquidation account (DepositIn action, source = recharge user)
    ensure!(
        T::InstitutionAsset::can_spend(&user, InstitutionAssetAction::L3DepositIn),
        Error::<T>::DepositForbidden
    );

    let balance: BalanceOf<T> = amount.saturated_into();
    T::Currency::transfer(&user, &bank_clearing, balance, KeepAlive)?;

    DepositBalance::<T>::mutate(&bank_cid, &user, |b| *b = b.saturating_add(amount));
    BankTotalDeposits::<T>::mutate(&bank_cid, |t| *t = t.saturating_add(amount));

    Pallet::<T>::deposit_event(Event::<T>::Deposited {
        user,
        bank_cid,
        amount,
    });
    Ok(())
}

/// 从清算存款扣除本金与执行费，钱包收到完整本金。 / Debit principal and execution fee from the deposit, and send full principal to the wallet.
pub fn do_withdraw<T: Config>(user: T::AccountId, amount: u128) -> DispatchResult {
    ensure!(amount > 0, Error::<T>::WithdrawAmountTooSmall);

    let bank_cid = UserBank::<T>::get(&user).ok_or(Error::<T>::NoOpenedBank)?;
    let fee = calculate_transfer_fee(amount, false);
    let debit = amount
        .checked_add(fee)
        .ok_or(Error::<T>::InsufficientDepositBalance)?;
    let remaining = DepositBalance::<T>::get(&bank_cid, &user)
        .checked_sub(debit)
        .ok_or(Error::<T>::InsufficientDepositBalance)?;
    let total = BankTotalDeposits::<T>::get(&bank_cid);
    let remaining_total = total
        .checked_sub(debit)
        .ok_or(Error::<T>::SolvencyProtected)?;

    let bank_clearing = bank_check::clearing_account_of::<T>(bank_cid.as_slice())?;
    ensure!(bank_clearing != user, Error::<T>::SelfTransferNotAllowed);
    ensure!(
        T::InstitutionAsset::can_spend(&bank_clearing, InstitutionAssetAction::L3WithdrawOut),
        Error::<T>::WithdrawForbidden
    );
    ensure!(
        T::Currency::free_balance(&bank_clearing).saturated_into::<u128>() >= total,
        Error::<T>::SolvencyProtected
    );

    with_storage_layer(|| {
        let balance: BalanceOf<T> = amount.saturated_into();
        let charged = T::OnchainFeeCharger::charge(&bank_clearing, balance, false)
            .map_err(|_| Error::<T>::InsufficientBankLiquidity)?;
        ensure!(
            charged.saturated_into::<u128>() == fee,
            Error::<T>::InsufficientBankLiquidity
        );
        T::Currency::transfer(&bank_clearing, &user, balance, KeepAlive)
            .map_err(|_| Error::<T>::InsufficientBankLiquidity)?;
        DepositBalance::<T>::insert(&bank_cid, &user, remaining);
        BankTotalDeposits::<T>::insert(&bank_cid, remaining_total);

        Pallet::<T>::deposit_event(Event::<T>::Withdrawn {
            user,
            bank_cid,
            amount,
            fee,
        });
        Ok(())
    })
}

/// `switch_bank`:切换清算行。 / `switch_bank`: Switch the clearing line.
///
/// 前置条件: / Preconditions:
/// - L3 当前已绑定清算行 / - L3 is currently bound to the clearing line
/// - 旧清算行的 `DepositBalance` 必须为 0(否则要求先 withdraw 清零) / - The `DepositBalance` of the old clearing bank must be 0 (otherwise, withdraw is required to reset first)
/// - 新清算行 != 旧清算行 / - New clearing house! = Old liquidation bank
/// - 新清算行满足 `bank_check::ensure_can_be_bound` / - The new clearing bank meets `bank_check::ensure_can_be_bound`
pub fn do_switch_bank<T: Config>(
    user: T::AccountId,
    new_bank_cid: crate::InstitutionCidNumber,
) -> DispatchResult {
    let old_bank_cid = UserBank::<T>::get(&user).ok_or(Error::<T>::NoOpenedBank)?;
    ensure!(
        old_bank_cid != new_bank_cid,
        Error::<T>::NewBankSameAsCurrent
    );
    ensure!(
        DepositBalance::<T>::get(&old_bank_cid, &user) == 0,
        Error::<T>::MustClearBalanceFirst
    );

    bank_check::ensure_can_be_bound::<T>(new_bank_cid.as_slice()).map_err(DispatchError::from)?;

    // 移除旧绑定下的零余额条目(保持 Storage 干净),换到新清算行 / Remove the zero balance entry under the old binding (keep Storage clean) and change to the new clearing line.
    DepositBalance::<T>::remove(&old_bank_cid, &user);
    UserBank::<T>::insert(&user, &new_bank_cid);
    DepositBalance::<T>::insert(&new_bank_cid, &user, 0u128);

    Pallet::<T>::deposit_event(Event::<T>::BankSwitched {
        user,
        old_bank_cid,
        new_bank_cid,
    });
    Ok(())
}
