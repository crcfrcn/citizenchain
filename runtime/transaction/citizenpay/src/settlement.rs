//! 金额、费用及成功凭据在同一个 FRAME 存储事务中写入。

use crate::{
    AccountPolicy, Config, Event, Failure, Pallet, Payment, PaymentStatus, Payments,
    PaymentsByRecipientSubject, PersonalRecipientsByAccount, PayoutReceipt,
    RecipientSubject, Error,
};
use frame_support::{
    ensure, traits::{Currency, ExistenceRequirement},
};
use primitives::fee_policy::{calculate_onchain_fee, OnchainFeeCharger};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::traits::SaturatedConversion;

impl<T: Config> Pallet<T> {
    pub(crate) fn write_payment(
        id: [u8; 32],
        period: u64,
        payer: &T::AccountId,
        recipient: &T::AccountId,
        subject: &RecipientSubject,
        amount: u128,
        status: PaymentStatus,
        attempts: u8,
    ) {
        PaymentsByRecipientSubject::<T>::insert(subject, (id, period), ());
        Payments::<T>::insert(
            id,
            period,
            Payment {
                payer_account_id: payer.clone(),
                recipient_account_id: recipient.clone(),
                amount,
                status,
                attempts,
                block_number: frame_system::Pallet::<T>::block_number().saturated_into(),
                recipient_subject: subject.clone(),
                credited_account_id: matches!(status, PaymentStatus::Paid { .. })
                    .then(|| recipient.clone()),
            },
        );
        Self::deposit_event(Event::PaymentUpdated {
            agreement_id: id,
            period,
            status,
        });
    }

    pub(crate) fn settle(
        id: [u8; 32],
        period: u64,
        payer: &T::AccountId,
        recipient: &T::AccountId,
        subject: &RecipientSubject,
        amount: u128,
        attempts: u8,
    ) -> Result<(), Failure> {
        frame_support::storage::transactional::with_transaction_opaque_err(|| {
            if Payments::<T>::get(id, period)
                .is_some_and(|result| matches!(result.status, PaymentStatus::Paid { .. }))
            {
                return sp_runtime::TransactionOutcome::Commit(Ok(()));
            }
            let result = Self::transfer(payer, recipient, subject, amount).map(|fee| {
                if let RecipientSubject::Person(cid) = subject {
                    if !PersonalRecipientsByAccount::<T>::contains_key(recipient) {
                        PersonalRecipientsByAccount::<T>::insert(recipient, cid);
                    }
                }
                Self::write_payment(
                    id,
                    period,
                    payer,
                    recipient,
                    subject,
                    amount,
                    PaymentStatus::Paid { fee },
                    attempts,
                );
            });
            match result {
                Ok(()) => sp_runtime::TransactionOutcome::Commit(Ok(())),
                Err(reason) => sp_runtime::TransactionOutcome::Rollback(Err(reason)),
            }
        })
        .map_err(|_| Failure::Unavailable)?
    }

    pub(crate) fn settle_payout(
        source: &T::AccountId,
        recipient: T::AccountId,
        amount: u128,
        max_fee: u128,
    ) -> Result<PayoutReceipt<T::AccountId, BlockNumberFor<T>>, sp_runtime::DispatchError> {
        let fee = calculate_onchain_fee(amount);
        ensure!(fee <= max_fee, Error::<T>::PayoutFeeLimit);
        let fee = Self::transfer_amount(source, &recipient, amount, fee).map_err(Self::payment_error)?;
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
