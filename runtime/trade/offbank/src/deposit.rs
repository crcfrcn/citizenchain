//! 同一钱包可在多家清算行独立开户。资金和计数随外层调用同一事务提交。
use super::*;
use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
use frame_support::traits::ExistenceRequirement::KeepAlive;
use genesis::core_const::{calculate_transfer_fee, OnchainFeeCharger};
use sp_std::collections::btree_map::BTreeMap;

struct ReserveValue;
impl frame_support::traits::StorageInstance for ReserveValue {
    fn pallet_prefix() -> &'static str {
        "Offbank"
    }
    const STORAGE_PREFIX: &'static str = "ReserveValue";
}
type ReserveValues =
    StorageMap<ReserveValue, Blake2_128Concat, InstitutionCidNumber, u128, ValueQuery>;

/// 同一笔本金在已确认账本内随钱包流转，退款来源始终保留实际入金地址。
pub(crate) fn credit_wallet<T: Config>(
    cid: &InstitutionCidNumber, wallet: &AccountId32, source: &AccountId32, amount: u128,
) -> DispatchResult {
    ensure!(Accounts::<T>::contains_key(cid, wallet), Error::<T>::NotOpen);
    if amount == 0 { return Ok(()); }
    WalletFunds::<T>::try_mutate((cid, wallet, source), |balance| -> DispatchResult {
        *balance = balance.checked_add(amount).ok_or(Error::<T>::Overflow)?;
        Ok(())
    })
}

pub(crate) fn debit_wallet<T: Config>(
    cid: &InstitutionCidNumber, wallet: &AccountId32, debits: &[Debit], amount: u128, fee: u128,
) -> DispatchResult {
    ensure!(Accounts::<T>::contains_key(cid, wallet), Error::<T>::NotOpen);
    ensure!(batch_item::debit_totals(debits) == Some((amount,fee)), Error::<T>::InvalidReserveDebits);
    for debit in debits {
        let gross = debit.amount.checked_add(debit.fee).ok_or(Error::<T>::Overflow)?;
        WalletFunds::<T>::try_mutate_exists((cid, wallet, &debit.source), |stored| -> DispatchResult {
            let left = stored.unwrap_or_default().checked_sub(gross).ok_or(Error::<T>::InvalidReserveDebits)?;
            *stored = (left != 0).then_some(left);
            Ok(())
        })?;
    }
    Ok(())
}

pub fn credit<T: Config>(
    cid: &InstitutionCidNumber,
    source: &AccountId32,
    amount: u128,
    capital: u128,
) -> DispatchResult {
    let (balance, previous) = ReserveFunds::<T>::get(cid, source);
    store::<T>(
        cid,
        source,
        balance.checked_add(amount).ok_or(Error::<T>::Overflow)?,
        previous.checked_add(capital).ok_or(Error::<T>::Overflow)?,
    )
}

fn store<T: Config>(
    cid: &InstitutionCidNumber,
    source: &AccountId32,
    amount: u128,
    capital: u128,
) -> DispatchResult {
    let (old_amount, old_capital) = ReserveFunds::<T>::get(cid, source);
    let prior = old_amount
        .checked_add(old_capital)
        .ok_or(Error::<T>::Overflow)?;
    let next = amount.checked_add(capital).ok_or(Error::<T>::Overflow)?;
    ReserveValues::try_mutate_exists(cid, |value| -> DispatchResult {
        let total = value
            .unwrap_or_default()
            .checked_sub(prior)
            .and_then(|remaining| remaining.checked_add(next))
            .ok_or(Error::<T>::InvalidReserveDebits)?;
        *value = (total != 0).then_some(total);
        Ok(())
    })?;
    frame_system::Pallet::<T>::register_extra_weight_unchecked(
        T::DbWeight::get()
            .reads_writes(2, 1)
            .saturating_add(Weight::from_parts(0, 4_096)),
        frame_support::dispatch::DispatchClass::Mandatory,
    );
    if amount == 0 && capital == 0 {
        ReserveFunds::<T>::remove(cid, source);
    } else {
        ReserveFunds::<T>::insert(cid, source, (amount, capital));
    }
    if capital == 0 {
        ReserveCapital::<T>::remove(cid, source);
    } else {
        ReserveCapital::<T>::insert(cid, source, ());
    }
    Ok(())
}

/// 按签名原文扣减本金和费用。未划出链上账户的手续费仍保有原入金地址。
pub(crate) fn debit<T: Config>(
    cid: &InstitutionCidNumber,
    debits: &[Debit],
    amount: u128,
    fee: u128,
    fee_paid: u128,
) -> DispatchResult {
    ensure!(
        batch_item::debit_totals(debits) == Some((amount, fee)),
        Error::<T>::InvalidReserveDebits
    );
    let mut fee_left = fee_paid;
    for debit in debits {
        let (balance, capital) = ReserveFunds::<T>::get(cid, &debit.source);
        let gross = debit
            .amount
            .checked_add(debit.fee)
            .ok_or(Error::<T>::Overflow)?;
        let remaining = balance
            .checked_sub(gross)
            .ok_or(Error::<T>::InvalidReserveDebits)?;
        let paid = fee_left.min(debit.fee);
        fee_left -= paid;
        let retained = capital
            .checked_add(debit.fee - paid)
            .ok_or(Error::<T>::Overflow)?;
        store::<T>(cid, &debit.source, remaining, retained)?;
    }
    spend_capital::<T>(cid, fee_left)
}

/// 经营资金按链上索引的固定顺序扣减，与出款在同一存储事务中提交。
pub fn spend_capital<T: Config>(cid: &InstitutionCidNumber, mut amount: u128) -> DispatchResult {
    if amount == 0 {
        return Ok(());
    }
    let mut updates = Vec::new();
    for source in ReserveCapital::<T>::iter_key_prefix(cid).take(batch_item::MAX_DEBITS as usize) {
        let (balance, capital) = ReserveFunds::<T>::get(cid, &source);
        let spent = amount.min(capital);
        amount -= spent;
        updates.push((source, balance, capital - spent));
        if amount == 0 {
            break;
        }
    }
    ensure!(amount == 0, Error::<T>::InvalidReserveDebits);
    for (source, balance, capital) in updates {
        store::<T>(cid, &source, balance, capital)?;
    }
    Ok(())
}

/// 成功划款才删除对应来源；余款低于账户存续额时，同一步结清全部尾款。
#[frame_support::transactional]
pub fn refund_step<T: Config>(
    cid: &InstitutionCidNumber,
    reserve: &AccountId32,
    safety_fund: &AccountId32,
    limit: u32,
) -> Result<(Vec<(AccountId32, u128)>, bool), sp_runtime::DispatchError> {
    use frame_support::traits::{
        ExistenceRequirement::{AllowDeath, KeepAlive},
        Imbalance, WithdrawReasons,
    };

    let balance = ReserveValues::get(cid);
    ensure!(
        T::Currency::free_balance(reserve) == balance
            && T::Currency::total_balance(reserve) == balance,
        Error::<T>::RefundIncomplete
    );
    if balance == 0 {
        ensure!(
            ReserveFunds::<T>::iter_key_prefix(cid).next().is_none(),
            Error::<T>::RefundIncomplete
        );
        // 每一步清理一个键空间，超出本块预算时继续保留停办状态。
        if !clear_exit_history::<T>(cid, limit) {
            return Ok((Vec::new(), false));
        }
        let wallets: Vec<_> = Accounts::<T>::iter_key_prefix(cid)
            .take(limit as usize)
            .collect();
        if !wallets.is_empty() {
            for wallet in wallets {
                Accounts::<T>::remove(cid, wallet);
            }
            return Ok((Vec::new(), false));
        }
        discard::<T>(cid, limit)?;
        return Ok((Vec::new(), true));
    }

    let minimum = T::Currency::minimum_balance();
    let mut remaining = balance;
    let mut recipients = BTreeMap::<AccountId32, u128>::new();
    let mut sources = Vec::new();
    for (source, (amount, capital)) in ReserveFunds::<T>::iter_prefix(cid) {
        ensure!(source != *reserve, Error::<T>::RefundIncomplete);
        let amount = amount.checked_add(capital).ok_or(Error::<T>::Overflow)?;
        ensure!(amount != 0, Error::<T>::RefundIncomplete);
        remaining = remaining
            .checked_sub(amount)
            .ok_or(Error::<T>::RefundIncomplete)?;
        let recipient = if frame_system::Account::<T>::contains_key(&source) {
            source.clone()
        } else {
            safety_fund.clone()
        };
        let entry = recipients.entry(recipient).or_default();
        *entry = entry.checked_add(amount).ok_or(Error::<T>::Overflow)?;
        sources.push(source);
        if remaining == 0 || (sources.len() >= limit as usize && remaining >= minimum) {
            break;
        }
    }
    ensure!(
        !sources.is_empty() && (remaining == 0 || remaining >= minimum),
        Error::<T>::RefundIncomplete
    );
    let existence = if remaining == 0 {
        AllowDeath
    } else {
        KeepAlive
    };
    let mut payout = T::Currency::withdraw(
        reserve,
        balance - remaining,
        WithdrawReasons::TRANSFER,
        existence,
    )?;
    let recipients: Vec<_> = recipients.into_iter().collect();
    for (recipient, amount) in &recipients {
        let before = T::Currency::free_balance(recipient);
        let (payment, rest) = payout.split(*amount);
        payout = rest;
        if recipient == safety_fund {
            T::Currency::resolve_creating(recipient, payment);
        } else {
            T::Currency::resolve_into_existing(recipient, payment)
                .map_err(|_| Error::<T>::RefundIncomplete)?;
        }
        ensure!(
            before.checked_add(*amount) == Some(T::Currency::free_balance(recipient)),
            Error::<T>::RefundIncomplete
        );
    }
    ensure!(
        payout.peek() == 0 && T::Currency::total_balance(reserve) == remaining,
        Error::<T>::RefundIncomplete
    );
    for source in sources {
        ReserveFunds::<T>::remove(cid, &source);
        ReserveCapital::<T>::remove(cid, &source);
    }
    if remaining == 0 {
        ReserveValues::remove(cid);
    } else {
        ReserveValues::insert(cid, remaining);
    }
    Ok((recipients, false))
}

// 单元测试沿用现有的完整退款夹具，逐批实现由 Runtime 调度。
#[cfg(test)]
#[frame_support::transactional]
pub fn refund<T: Config>(
    cid: &InstitutionCidNumber,
    reserve: &AccountId32,
    safety_fund: &AccountId32,
    limit: u32,
) -> Result<Vec<(AccountId32, u128)>, sp_runtime::DispatchError> {
    ensure!(
        ReserveFunds::<T>::iter_key_prefix(cid)
            .take(limit as usize + 1)
            .count()
            <= limit as usize,
        Error::<T>::RefundIncomplete
    );
    let (payments, _) = refund_step::<T>(cid, reserve, safety_fund, limit)?;
    let (_, finished) = refund_step::<T>(cid, reserve, safety_fund, limit)?;
    ensure!(finished, Error::<T>::RefundIncomplete);
    Ok(payments)
}

pub(crate) fn discard<T: Config>(cid: &InstitutionCidNumber, limit: u32) -> DispatchResult {
    ensure!(
        ReserveFunds::<T>::clear_prefix(cid, limit, None)
            .maybe_cursor
            .is_none()
            && ReserveCapital::<T>::clear_prefix(cid, limit, None)
                .maybe_cursor
                .is_none()
            && Accounts::<T>::clear_prefix(cid, limit, None)
                .maybe_cursor
                .is_none()
            && ClearingPeers::<T>::iter_key_prefix(cid).next().is_none()
            && ClosingBatches::<T>::iter_key_prefix(cid).next().is_none(),
        Error::<T>::RefundIncomplete
    );
    if let Some(node) = OffbankNodes::<T>::take(cid) {
        NodePeerToInstitution::<T>::remove(node.peer_id);
    }
    OffbankAccountCount::<T>::remove(cid);
    OffbankTotalDeposits::<T>::remove(cid);
    L2FeeRateBp::<T>::remove(cid);
    L2FeeRateProposed::<T>::remove(cid);
    RegistrationId::<T>::remove(cid);
    ManualClosing::<T>::remove(cid);
    ReserveValues::remove(cid);
    Ok(())
}

pub(crate) fn clear_exit_history<T: Config>(cid: &InstitutionCidNumber, limit: u32) -> bool {
    WalletFunds::<T>::clear_prefix((cid,), limit, None).maybe_cursor.is_none()
        && UsedPayments::<T>::clear_prefix(cid, limit, None).maybe_cursor.is_none()
        && Mandates::<T>::clear_prefix(cid, limit, None).maybe_cursor.is_none()
}

#[cfg(test)]
mod refund_tests {
    use super::*;
    use crate::tests::{Test, new_test_ext};

    #[test]
    fn cleanup_restarts_from_the_remaining_sources() {
        type Balances = pallet_balances::Pallet<Test>;
        new_test_ext().execute_with(|| {
            let cid =
                InstitutionCidNumber::try_from(b"GD001-SFGF0-123456789-2026".to_vec()).unwrap();
            let reserve = AccountId32::new([91; 32]);
            let first = AccountId32::new([92; 32]);
            let vanished = AccountId32::new([93; 32]);
            let fund = AccountId32::new([94; 32]);
            let _ = Balances::make_free_balance_be(&reserve, 300);
            let _ = Balances::make_free_balance_be(&first, 500);
            let _ = Balances::make_free_balance_be(&fund, 500);
            credit::<Test>(&cid, &first, 100, 0).unwrap();
            credit::<Test>(&cid, &vanished, 200, 0).unwrap();
            assert!(!refund_step::<Test>(&cid, &reserve, &fund, 1).unwrap().1);
            assert_eq!(ReserveFunds::<Test>::iter_key_prefix(&cid).count(), 1);
            assert!(!refund_step::<Test>(&cid, &reserve, &fund, 1).unwrap().1);
            assert!(refund_step::<Test>(&cid, &reserve, &fund, 1).unwrap().1);
            assert_eq!(Balances::free_balance(&reserve), 0);
            assert_eq!(Balances::free_balance(&first), 600);
            assert_eq!(Balances::free_balance(&fund), 700);
        });
    }
}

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
    credit::<T>(&offbank_cid, &user, amount, 0)?;
    credit_wallet::<T>(&offbank_cid, &user, &user, amount)?;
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
    entitybase::institution::closing::ensure_open(&offbank_cid, frame_system::Pallet::<T>::block_number())?;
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
    debit_wallet::<T>(&offbank_cid, &user, &a.debits, amount, fee)?;
    self::debit::<T>(&offbank_cid, &a.debits, amount, fee, fee)?;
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
    entitybase::institution::closing::ensure_open(&offbank_cid, frame_system::Pallet::<T>::block_number())?;
    ensure!(a.max_fee == 0 && a.debits.is_empty(), Error::<T>::InvalidApproval);
    nonce::check::<T>(&offbank_cid, &user, None, &a)?;
    ensure!(WalletFunds::<T>::iter_key_prefix((&offbank_cid, &user)).next().is_none(),
        Error::<T>::OutstandingAccounts);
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
