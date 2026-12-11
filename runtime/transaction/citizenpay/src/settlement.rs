//! 金额、费用及成功凭据在同一个 FRAME 存储事务中写入。

use crate::{
    AccountPolicy, AgreementId, AuthorizationId, CidAgreement, CidAuthorizationResults, CidOutcome,
    CidPayments, CidReceipt, Config, Event, Failure, Pallet, Payment, PaymentStatus, Payments,
    PaymentsByRecipientSubject, PersonalRecipientsByAccount, RecipientSubject,
};
use frame_support::traits::{Currency, ExistenceRequirement};
use primitives::fee_policy::{calculate_onchain_fee, OnchainFeeCharger};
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
        let required = amount
            .checked_add(calculate_onchain_fee(amount))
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

impl<T: Config> Pallet<T> {
    pub(crate) fn settle_cid(
        payer: &T::AccountId,
        agreement: &CidAgreement<T::AccountId>,
        amount: u128,
    ) -> Result<u128, Failure> {
        frame_support::storage::transactional::with_transaction_opaque_err(|| {
            let result = Self::transfer(
                payer,
                &agreement.recipient_account_id,
                &RecipientSubject::Institution(agreement.recipient_cid.clone()),
                amount,
            );
            match result {
                Ok(fee) => sp_runtime::TransactionOutcome::Commit(Ok(fee)),
                Err(reason) => sp_runtime::TransactionOutcome::Rollback(Err(reason)),
            }
        })
        .map_err(|_| Failure::Unavailable)?
    }

    pub(crate) fn cid_receipt(
        id: AgreementId,
        agreement: &CidAgreement<T::AccountId>,
        period: Option<u64>,
        status: CidOutcome,
        amount: u128,
        fee: u128,
        charged_account_id: Option<T::AccountId>,
        attempts: u8,
        executed_at: u64,
    ) -> CidReceipt<T::AccountId> {
        CidReceipt {
            agreement_id: id,
            payer_cid: agreement.payer_cid.clone(),
            recipient_cid: agreement.recipient_cid.clone(),
            recipient_account_id: agreement.recipient_account_id.clone(),
            authorization_id: None,
            quote_digest: None,
            period,
            status,
            amount,
            fee,
            charged_account_id,
            credited_account_id: matches!(status, CidOutcome::Paid)
                .then(|| agreement.recipient_account_id.clone()),
            terms_revision: agreement.terms_revision,
            renewal_amount: agreement.renewal_amount,
            next_period: agreement.next_period,
            next_due: agreement.next_due,
            attempts,
            block_number: frame_system::Pallet::<T>::block_number().saturated_into(),
            executed_at,
        }
    }

    pub(crate) fn record_cid_payment(
        id: AgreementId,
        period: u64,
        receipt: &CidReceipt<T::AccountId>,
    ) {
        CidPayments::<T>::insert(id, period, receipt);
        Self::deposit_event(Event::CidPaymentRecorded {
            agreement_id: id,
            period,
            status: receipt.status,
        });
    }

    pub(crate) fn record_cid_authorization(
        authorization_id: AuthorizationId,
        quote_digest: [u8; 32],
        mut receipt: CidReceipt<T::AccountId>,
    ) {
        receipt.authorization_id = Some(authorization_id);
        receipt.quote_digest = Some(quote_digest);
        CidAuthorizationResults::<T>::insert(&receipt.payer_cid, authorization_id, &receipt);
        Self::deposit_event(Event::CidAuthorizationRecorded {
            payer_cid: receipt.payer_cid,
            authorization_id,
            agreement_id: receipt.agreement_id,
            status: receipt.status,
        });
    }
}
