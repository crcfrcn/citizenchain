//! 执行已确认的个人多签操作，并清理待建状态。 / Settle approved personal multisig operations and clean up pending openings.

extern crate alloc;

use frame_support::{
    ensure,
    traits::{Currency, ExistenceRequirement, ReservableCurrency},
};
use primitives::fee_policy::OnchainFeeCharger;
use primitives::institution_asset::{InstitutionAsset, InstitutionAssetAction};
use sp_runtime::{
    traits::{CheckedSub, Saturating, Zero},
    DispatchResult, SaturatedConversion,
};

use crate::pallet::{
    Config, Error, Event, Pallet, PendingCloseProposal, PendingPersonalCreate, PersonalAccounts,
};
use crate::types::{PersonalCloseAction, PersonalCreateAction, PersonalStatus};
use crate::BalanceOf;

/// 执行创建：unreserve + 划转 + 扣手续费 + 激活 PersonalAccounts。 / Execute creation: unreserve + transfer + deduct handling fee + activate PersonalAccounts.
///
/// 资金模型:提案创建时已 reserve(amount + fee),此处先 unreserve 再划转入金 + 扣手续费。 / Fund model: reserved (amount + fee) has been created when the proposal is created. Here, unreserve first and then transfer to the deposit + deduct the handling fee.
pub(crate) fn execute_create_with_finalizer<T: Config>(
    proposal_id: u128,
    action: &PersonalCreateAction<T::AccountId, BalanceOf<T>>,
    threshold: u32,
) -> DispatchResult {
    ensure!(
        PendingPersonalCreate::<T>::get(proposal_id).as_ref() == Some(action),
        Error::<T>::ProposalActionNotFound
    );
    let fee = action.fee;
    let reserve_total = action.amount.saturating_add(fee);

    let leftover = T::Currency::unreserve(&action.proposer_account_id, reserve_total);
    ensure!(leftover.is_zero(), Error::<T>::ReserveReleaseFailed);

    let charged_fee = T::OnchainFeeCharger::charge(&action.proposer_account_id, action.amount, false)
        .map_err(|_| Error::<T>::FeeWithdrawFailed)?;
    ensure!(charged_fee == fee, Error::<T>::FeeWithdrawFailed);

    T::Currency::transfer(
        &action.proposer_account_id,
        &action.account_id,
        action.amount,
        ExistenceRequirement::KeepAlive,
    )
    .map_err(|_| Error::<T>::TransferFailed)?;

    let account_id = action.account_id.clone();
    Pallet::<T>::do_activate_admin_account(account_id.clone())?;
    PersonalAccounts::<T>::mutate(&action.account_id, |maybe_account| {
        if let Some(account_id) = maybe_account {
            account_id.status = PersonalStatus::Active;
        }
    });
    let institution_code = primitives::cid::code::PMUL;
    let admins_len = Pallet::<T>::active_account_admins_len(institution_code, account_id.clone())
        .ok_or(Error::<T>::PersonalNotFound)?;
    crate::ActiveThresholds::<T>::insert(&account_id, threshold);
    PendingPersonalCreate::<T>::remove(proposal_id);

    Pallet::<T>::deposit_event(Event::<T>::PersonalCreated {
        proposal_id,
        account_id: action.account_id.clone(),
        creator_account_id: action.proposer_account_id.clone(),
        admins_len,
        threshold,
        amount: action.amount,
        fee,
    });

    Ok(())
}

/// 执行关闭：转出余额 + 删除 PersonalAccounts + 关闭 admin account_id。 / Execute close: transfer the balance + delete PersonalAccounts + close admin account_id.
pub(crate) fn execute_close_with_finalizer<T: Config>(
    proposal_id: u128,
    action: &PersonalCloseAction<T::AccountId>,
) -> DispatchResult {
    ensure!(
        PendingCloseProposal::<T>::get(&action.account_id) == Some(proposal_id),
        Error::<T>::ProposalActionNotFound
    );
    ensure!(
        T::InstitutionAsset::can_spend(
            &action.account_id,
            InstitutionAssetAction::MultisigCloseExecute,
        ),
        Error::<T>::ProtectedSource
    );
    let account_id = action.account_id.clone();
    let institution_code = primitives::cid::code::PMUL;
    let admins_len = Pallet::<T>::active_account_admins_len(institution_code, account_id.clone())
        .ok_or(Error::<T>::PersonalNotFound)?;
    let threshold = crate::ActiveThresholds::<T>::get(&account_id).ok_or(Error::<T>::PersonalNotFound)?;
    let all_balance = T::Currency::free_balance(&action.account_id);
    // 注销执行前再次确认没有 reserved 余额，避免提案后新增锁定资金导致销户不彻底。 / Confirm again that there is no reserved balance before the cancellation is executed, so as to avoid the incomplete cancellation of the account due to the addition of pinned funds after the proposal.
    ensure!(
        T::Currency::reserved_balance(&action.account_id).is_zero(),
        Error::<T>::ReservedBalanceRemaining
    );

    let balance_u128: u128 = all_balance.saturated_into();
    let fee_u128 = primitives::fee_policy::calculate_onchain_fee(balance_u128);
    let fee: BalanceOf<T> = fee_u128.saturated_into();
    let transfer_amount = all_balance
        .checked_sub(&fee)
        .ok_or(Error::<T>::FeeWithdrawFailed)?;

    let ed = T::Currency::minimum_balance();
    ensure!(transfer_amount >= ed, Error::<T>::CloseTransferBelowED);

    let charged_fee = T::OnchainFeeCharger::charge(&action.account_id, all_balance, false)
        .map_err(|_| Error::<T>::FeeWithdrawFailed)?;
    ensure!(charged_fee == fee, Error::<T>::FeeWithdrawFailed);

    T::Currency::transfer(
        &action.account_id,
        &action.beneficiary_account_id,
        transfer_amount,
        ExistenceRequirement::AllowDeath,
    )
    .map_err(|_| Error::<T>::TransferFailed)?;

    PersonalAccounts::<T>::remove(&action.account_id);
    crate::ActiveThresholds::<T>::remove(&account_id);
    Pallet::<T>::do_close_admin_account(account_id)?;
    PendingCloseProposal::<T>::remove(&action.account_id);

    Pallet::<T>::deposit_event(Event::<T>::PersonalClosed {
        proposal_id,
        account_id: action.account_id.clone(),
        beneficiary_account_id: action.beneficiary_account_id.clone(),
        admins_len,
        threshold,
        amount: transfer_amount,
        fee,
    });

    Ok(())
}

/// 创建提案被否决/超时/终态失败时清理: / Clean up when the creation proposal is rejected/timeout/final failure:
/// unreserve(amount + fee) + 删 PersonalAccounts/PendingPersonalCreate + / Unreserve(amount + fee) + delete PersonalAccounts/PendingPersonalCreate +
/// 移除 admin account_id Pending。 / Remove admin account_id Pending.
///
/// `emit_event = true` 时(否决路径)发 `PersonalCreateRejected`,终态失败路径不发。 / When `emit_event = true` (veto path) sends `PersonalCreateRejected`, and the final failure path is not sent.
pub(crate) fn cleanup_pending_create<T: Config>(
    proposal_id: u128,
    action: &PersonalCreateAction<T::AccountId, BalanceOf<T>>,
    emit_event: bool,
) -> Result<bool, sp_runtime::DispatchError> {
    if !PendingPersonalCreate::<T>::contains_key(proposal_id) {
        return Ok(false);
    }

    Pallet::<T>::do_remove_pending_admin_account(action.account_id.clone())?;

    let reserve_total = action.amount.saturating_add(action.fee);
    let _ = T::Currency::unreserve(&action.proposer_account_id, reserve_total);

    PersonalAccounts::<T>::remove(&action.account_id);
    PendingPersonalCreate::<T>::remove(proposal_id);

    if emit_event {
        Pallet::<T>::deposit_event(Event::<T>::PersonalCreateRejected {
            proposal_id,
            account_id: action.account_id.clone(),
        });
    }
    Ok(true)
}

impl<T: Config> Pallet<T> {
    fn check_transfer(
        account_id: &T::AccountId,
        beneficiary: &T::AccountId,
        amount: BalanceOf<T>,
        has_remark: bool,
    ) -> DispatchResult {
        use primitives::multisig::ProtectedSourceChecker as _;
        use sp_runtime::traits::CheckedAdd as _;

        let account = PersonalAccounts::<T>::get(account_id).ok_or(Error::<T>::PersonalNotFound)?;
        ensure!(account.status == PersonalStatus::Active, Error::<T>::PersonalNotActive);
        ensure!(T::InstitutionAsset::can_spend(account_id, InstitutionAssetAction::MultisigTransferExecute), Error::<T>::ProtectedSource);
        ensure!(account_id != beneficiary && !T::ProtectedSourceChecker::is_protected(beneficiary), Error::<T>::InvalidBeneficiary);
        let minimum = T::Currency::minimum_balance();
        ensure!(!amount.is_zero() && amount >= minimum, Error::<T>::InsufficientAmount);
        let fee: BalanceOf<T> = primitives::fee_policy::calculate_transfer_fee(amount.saturated_into(), has_remark).saturated_into();
        let required = amount.checked_add(&fee).and_then(|total| total.checked_add(&minimum)).ok_or(Error::<T>::InsufficientAmount)?;
        ensure!(T::Currency::free_balance(account_id) >= required, Error::<T>::InsufficientAmount);
        Ok(())
    }

    pub(crate) fn propose_transfer(
        who: T::AccountId,
        account_id: T::AccountId,
        beneficiary_account_id: T::AccountId,
        amount: BalanceOf<T>,
        remark: crate::Remark,
    ) -> DispatchResult {
        use crate::{Action, ActiveThresholds, Call, Operations};
        let review = Self::review(Call::transfer {
            account_id: account_id.clone(), beneficiary_account_id: beneficiary_account_id.clone(),
            amount, remark: remark.clone(),
        })?;
        Self::check_transfer(&account_id, &beneficiary_account_id, amount, !remark.is_empty())?;
        let members = Self::active_account_admins(primitives::cid::code::PMUL, account_id.clone())
            .ok_or(Error::<T>::PersonalNotFound)?;
        let threshold = ActiveThresholds::<T>::get(&account_id).ok_or(Error::<T>::InvalidThreshold)?;
        frame_support::storage::with_storage_layer(|| {
            let action = Action::Transfer {
                account_id: account_id.clone(), beneficiary_account_id: beneficiary_account_id.clone(),
                proposer_account_id: who.clone(), amount, remark: remark.clone(),
            };
            let proposal_id = Self::start_operation(&who, &account_id, members, threshold, action, review)?;
            let expires_at = Operations::<T>::get(proposal_id).ok_or(Error::<T>::ProposalActionNotFound)?.expires_at;
            Self::deposit_event(Event::TransferProposed {
                proposal_id, funding_account_id: account_id, beneficiary_account_id, amount, remark, expires_at,
            });
            Ok(())
        })
    }

    pub(crate) fn execute_transfer(
        proposal_id: u128,
        account_id: &T::AccountId,
        beneficiary: &T::AccountId,
        amount: BalanceOf<T>,
        remark: &crate::Remark,
    ) -> DispatchResult {
        Self::check_transfer(account_id, beneficiary, amount, !remark.is_empty())?;
        let fee = T::OnchainFeeCharger::charge(account_id, amount, !remark.is_empty())?;
        T::Currency::transfer(account_id, beneficiary, amount, ExistenceRequirement::KeepAlive)?;
        Self::deposit_event(Event::TransferExecuted {
            proposal_id, funding_account_id: account_id.clone(), beneficiary_account_id: beneficiary.clone(),
            amount, fee,
        });
        Ok(())
    }
}
