//! 本行商户按固定账户汇总，跨行净额同时增减两行负债。
use super::*;
use offbank_check::CidAccountQuery;
use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
use frame_support::traits::ExistenceRequirement::KeepAlive;
use genesis::core_const::OnchainFeeCharger;
use sp_std::collections::btree_set::BTreeSet;

/// 零本金仅作本行手续费核销标识，不能发生自转或转入本行公民付。
pub fn valid_item(offbank: &InstitutionCidNumber, source: &AccountId32, item: &Item) -> bool {
    if item.amount > 0 {
        return item.recipient_account_id != *source;
    }
    item.fee > 0
        && item.recipient_account_id == *source
        && matches!(&item.recipient_subject, Recipient::Institution(cid) if cid == offbank)
}

pub(crate) fn execute<T: Config>(
    offbank: &InstitutionCidNumber,
    batch: &[Item],
) -> Result<u128, sp_runtime::DispatchError> {
    let source = offbank_check::offbank_account_of::<T>(offbank)?;
    ensure!(
        T::InstitutionAsset::can_spend(&source, InstitutionAssetAction::L2ClearingDebit),
        Error::<T>::OffbankDebitForbidden
    );
    let mut total = 0u128;
    let mut fees = 0u128;
    let mut seen = BTreeSet::new();
    for item in batch {
        ensure!(
            valid_item(offbank, &source, item),
            Error::<T>::InvalidTransferAmount
        );
        ensure!(
            seen.insert(&item.recipient_account_id),
            Error::<T>::DuplicateRecipient
        );
        total = total.checked_add(item.amount).ok_or(Error::<T>::Overflow)?;
        fees = fees.checked_add(item.fee).ok_or(Error::<T>::Overflow)?;
    }
    let debit = total.checked_add(fees).ok_or(Error::<T>::Overflow)?;
    solvency::debit::<T>(offbank, debit)?;
    for item in batch {
        // 零本金项只参与下方一次性费用汇总，不触发本金转账。
        if item.amount == 0 {
            continue;
        }
        let to = &item.recipient_account_id;
        match &item.recipient_subject {
            Recipient::Offbank(other) => {
                ensure!(offbank != other, Error::<T>::SelfTransferNotAllowed);
                offbank_check::ensure_can_be_bound::<T>(other)?;
                ensure!(
                    offbank_check::offbank_account_of::<T>(other)? == *to,
                    Error::<T>::InvalidRecipient
                );
                let new = OffbankTotalDeposits::<T>::get(other)
                    .checked_add(item.amount)
                    .ok_or(Error::<T>::Overflow)?;
                OffbankTotalDeposits::<T>::insert(other, new);
            }
            subject => ensure!(
                T::CidAccountQuery::accept_pay_account(subject, to),
                Error::<T>::InvalidRecipient
            ),
        }
        T::Currency::transfer(&source, to, item.amount, KeepAlive)?;
        if let Recipient::Offbank(other) = &item.recipient_subject {
            solvency::check::<T>(other)?;
        }
    }
    // 收入已在清算账户中，核销对应负债即归本行。只对收入合计计费一次。
    if fees > 0 {
        let charged = T::OnchainFeeCharger::charge(&source, fees, false)
            .map_err(|_| Error::<T>::OffbankBatchOnchainFeeUnpaid)?;
        ensure!(
            charged == solvency::settlement_fee(fees),
            Error::<T>::OffbankBatchOnchainFeeUnpaid
        );
    }
    solvency::check::<T>(offbank)?;
    Ok(debit)
}
