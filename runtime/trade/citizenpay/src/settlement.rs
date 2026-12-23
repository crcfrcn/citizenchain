//! 金额、费用及成功凭据在同一个 FRAME 存储事务中写入。

use crate::{
    AccountPolicy, Config, Error, Event, Failure, Pallet, Payment, PaymentId, Payments,
    PaymentsByRecipientSubject, PayoutReceipt, PersonalRecipientsByAccount, RecipientSubject,
};
use frame_support::{
    ensure,
    traits::{Currency, ExistenceRequirement},
};
use frame_system::pallet_prelude::BlockNumberFor;
use genesis::core_const::{calculate_onchain_fee, OnchainFeeCharger};
use sp_runtime::traits::SaturatedConversion;

impl<T: Config> Pallet<T> {
    /// 由 pay_once 的事务统一提交转账、手续费、地址归属及回执。
    pub(crate) fn settle(
        payment_id: PaymentId,
        payer: &T::AccountId,
        recipient: &T::AccountId,
        subject: &RecipientSubject,
        amount: u128,
    ) -> Result<(), Failure> {
        let fee = Self::transfer(payer, recipient, subject, amount)?;
        if let RecipientSubject::Person(cid) = subject {
            if !PersonalRecipientsByAccount::<T>::contains_key(recipient) {
                PersonalRecipientsByAccount::<T>::insert(recipient, cid);
            }
        }
        PaymentsByRecipientSubject::<T>::insert(subject, payment_id, ());
        Payments::<T>::insert(
            payment_id,
            Payment {
                payer_account_id: payer.clone(),
                recipient_account_id: recipient.clone(),
                amount,
                fee,
                block_number: frame_system::Pallet::<T>::block_number().saturated_into(),
                recipient_subject: subject.clone(),
            },
        );
        Self::deposit_event(Event::PaymentUpdated { payment_id, fee });
        Ok(())
    }

    pub(crate) fn settle_payout(
        source: &T::AccountId,
        recipient: T::AccountId,
        amount: u128,
        max_fee: u128,
    ) -> Result<PayoutReceipt<T::AccountId, BlockNumberFor<T>>, sp_runtime::DispatchError> {
        let fee = calculate_onchain_fee(amount);
        ensure!(fee <= max_fee, Error::<T>::PayoutFeeLimit);
        let fee =
            Self::transfer_amount(source, &recipient, amount, fee).map_err(Self::payment_error)?;
        ensure!(fee <= max_fee, Error::<T>::PayoutFeeLimit);
        Ok(PayoutReceipt {
            recipient_account_id: recipient,
            amount,
            fee,
            block_number: frame_system::Pallet::<T>::block_number(),
        })
    }

    fn transfer(
        payer: &T::AccountId,
        recipient: &T::AccountId,
        subject: &RecipientSubject,
        amount: u128,
    ) -> Result<u128, Failure> {
        if !T::AccountPolicy::ready() {
            return Err(Failure::Unavailable);
        }
        if payer == recipient || !T::AccountPolicy::eligible_recipient(subject, recipient) {
            return Err(Failure::RecipientIneligible);
        }
        if let RecipientSubject::Person(cid) = subject {
            if PersonalRecipientsByAccount::<T>::get(recipient).is_some_and(|owner| owner != *cid) {
                return Err(Failure::RecipientIneligible);
            }
        }
        if !T::AccountPolicy::can_spend(payer) {
            return Err(Failure::PayerRestricted);
        }
        Self::transfer_amount(payer, recipient, amount, calculate_onchain_fee(amount))
    }

    fn transfer_amount(
        payer: &T::AccountId,
        recipient: &T::AccountId,
        amount: u128,
        fee: u128,
    ) -> Result<u128, Failure> {
        let required = amount
            .checked_add(fee)
            .and_then(|value| value.checked_add(T::Currency::minimum_balance()))
            .ok_or(Failure::InsufficientFunds)?;
        if T::Currency::free_balance(payer) < required {
            return Err(Failure::InsufficientFunds);
        }
        // 本金先创建收款账户，便于同一账户也是手续费的既定分账地址时入账。
        T::Currency::transfer(payer, recipient, amount, ExistenceRequirement::KeepAlive)
            .map_err(|_| Failure::TransferFailed)?;
        T::FeeCharger::charge(payer, amount, false).map_err(|_| Failure::FeeFailed)
    }
}
