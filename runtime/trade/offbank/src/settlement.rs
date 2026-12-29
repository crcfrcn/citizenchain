//! 本行商户按固定账户汇总，跨行净额同时增减两行负债。
use super::*;
use crate::batch_item::Allocation;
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

/// 先验证用户权限与钱包来源，再由通过验证的明细产生唯一划款汇总。
pub(crate) fn authorized<T: Config>(
    offbank: &InstitutionCidNumber, source: &AccountId32, proofs: &[PaymentProof], seq: u64,
) -> Result<(Vec<Item>, Debits, sp_core::H256), sp_runtime::DispatchError> {
    use frame_support::traits::Time;
    use qr_protocol::sign::mandate::{Authorization, OffbankPay, PERSON};
    use sp_std::collections::btree_map::BTreeMap;

    ensure!(!proofs.is_empty(), Error::<T>::InvalidUserProof);
    let genesis: [u8;32] = frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default())
        .as_ref().try_into().map_err(|_| Error::<T>::InvalidUserProof)?;
    let registration = RegistrationId::<T>::get(offbank).ok_or(Error::<T>::NotRegisteredOffbank)?;
    let now = T::Clock::now();
    let mut items = BTreeMap::<AccountId32, Item>::new();
    let mut sources = BTreeMap::<AccountId32, Debit>::new();
    let mut groups = BTreeMap::<InstitutionCidNumber, Vec<Allocation>>::new();

    for proof in proofs {
        let (amount, fee) = batch_item::debit_totals(&proof.debits).ok_or(Error::<T>::InvalidReserveDebits)?;
        ensure!(amount > 0 && proof.request_id != [0;32], Error::<T>::InvalidUserProof);
        let gross = amount.checked_add(fee).ok_or(Error::<T>::Overflow)?;
        let (payer, wallet, bank, merchant, digest, mandate, cap) = if proof.mandate {
            let a = Authorization::parse(&proof.payload).map_err(|_| Error::<T>::InvalidUserProof)?;
            let payer = AccountId32::new(a.payer_account_id);
            ensure!(now < a.expires_at_ms, Error::<T>::PaymentExpired);
            ensure!(a.genesis_hash == genesis && a.offbank_cid.as_slice() == offbank.as_slice()
                && a.registration_id == registration
                && a.amount == amount && fee <= a.max_fee
                && T::CidAccountQuery::person_cid(&payer).is_some_and(|cid| cid.as_slice() == a.payer_cid.as_slice()),
                Error::<T>::InvalidUserProof);
            let target = if a.recipient_offbank_cid.is_empty() { None } else {
                ensure!(a.recipient_subject.0 == PERSON &&
                    T::CidAccountQuery::person_cid(&AccountId32::new(a.recipient_account_id))
                        .is_some_and(|cid| cid.as_slice()==a.recipient_subject.1.as_slice()),
                    Error::<T>::InvalidRecipient);
                Some(InstitutionCidNumber::try_from(a.recipient_offbank_cid.clone()).map_err(|_| Error::<T>::InvalidRecipient)?)
            };
            let merchant = if target.is_none() {
                let cid = InstitutionCidNumber::try_from(a.recipient_subject.1.clone()).map_err(|_| Error::<T>::InvalidRecipient)?;
                Some(if a.recipient_subject.0 == PERSON { Recipient::Person(cid) } else { Recipient::Institution(cid) })
            } else { None };
            (payer, AccountId32::new(a.recipient_account_id), target, merchant, a.digest(), Some(a.authorization_id), a.total_limit)
        } else {
            let a = OffbankPay::parse(&proof.payload).map_err(|_| Error::<T>::InvalidUserProof)?;
            ensure!(now < a.expires_at_ms, Error::<T>::PaymentExpired);
            ensure!(a.genesis_hash == genesis && a.offbank_cid.as_slice() == offbank.as_slice()
                && a.registration_id == registration
                && a.request_id == proof.request_id && a.amount == amount && fee <= a.max_fee,
                Error::<T>::InvalidUserProof);
            let target = InstitutionCidNumber::try_from(a.recipient_offbank_cid.clone()).map_err(|_| Error::<T>::InvalidRecipient)?;
            (AccountId32::new(a.payer_account_id), AccountId32::new(a.recipient_account_id),
                Some(target), None, a.digest(), None, 0)
        };
        ensure!(T::OperatorVerifier::verify(&payer, &digest, &proof.signature), Error::<T>::InvalidUserProof);
        ensure!(!UsedPayments::<T>::contains_key(offbank, (&payer, proof.request_id)), Error::<T>::PaymentAlreadyUsed);
        if let Some(id) = mandate {
            Mandates::<T>::try_mutate(offbank, (&payer,id), |(used, revoked, terms)| -> DispatchResult {
                ensure!(!*revoked && terms.is_none_or(|hash|hash==digest), Error::<T>::MandateUnavailable);
                *terms = Some(digest);
                *used = used.checked_add(gross).filter(|used| *used <= cap).ok_or(Error::<T>::MandateUnavailable)?;
                Ok(())
            })?;
        }

        deposit::debit_wallet::<T>(offbank,&payer,&proof.debits,amount,fee)?;
        let (recipient, account, principal) = if let Some(bank) = bank {
            ensure!(bank != *offbank || wallet != payer, Error::<T>::SelfTransferNotAllowed);
            if bank == *offbank {
                for debit in &proof.debits {
                    deposit::credit_wallet::<T>(offbank,&wallet,&debit.source,debit.amount)?;
                }
                (Recipient::Institution(offbank.clone()), source.clone(), 0)
            } else {
                offbank_check::ensure_registered::<T>(&bank)?;
                deposit::credit_wallet::<T>(&bank,&wallet,source,amount)?;
                let reserve = offbank_check::offbank_account_of::<T>(&bank)?;
                groups.entry(bank.clone()).or_default().push((proof.request_id,wallet,amount));
                (Recipient::Offbank(bank), reserve, amount)
            }
        } else {
            (merchant.ok_or(Error::<T>::InvalidRecipient)?,wallet,amount)
        };
        UsedPayments::<T>::insert(offbank, (&payer,proof.request_id), ());
        if principal != 0 || fee != 0 {
            let item = items.entry(account.clone()).or_insert(Item {
                recipient_subject: recipient.clone(), recipient_account_id: account, amount: 0, fee: 0,
            });
            ensure!(item.recipient_subject == recipient, Error::<T>::InvalidRecipient);
            item.amount = item.amount.checked_add(principal).ok_or(Error::<T>::Overflow)?;
            item.fee = item.fee.checked_add(fee).ok_or(Error::<T>::Overflow)?;
        }
        for debit in &proof.debits {
            let moved = if principal == 0 { 0 } else { debit.amount };
            if moved == 0 && debit.fee == 0 { continue }
            let entry = sources.entry(debit.source.clone()).or_insert(Debit { source: debit.source.clone(), amount: 0, fee: 0 });
            entry.amount = entry.amount.checked_add(moved).ok_or(Error::<T>::Overflow)?;
            entry.fee = entry.fee.checked_add(debit.fee).ok_or(Error::<T>::Overflow)?;
        }
    }
    let items: Vec<_> = items.into_values().collect();
    let index: Vec<_> = groups.into_iter().map(|(target,mut rows)| {
        rows.sort_unstable_by(|a,b| (&a.1,a.0).cmp(&(&b.1,b.0)));
        let hash = batch_item::allocation_hash(genesis.into(),offbank,seq,&target,&rows);
        (target,hash)
    }).collect();
    let hash = batch_item::authorized_hash(batch_item::settlement_hash(&items,&index),batch_item::proofs_hash(proofs));
    let debits = Debits::try_from(sources.into_values().collect::<Vec<_>>()).map_err(|_| Error::<T>::InvalidReserveDebits)?;
    Ok((items,debits,hash))
}

pub fn execute<T: Config>(
    offbank: &InstitutionCidNumber,
    batch: &[Item],
    debits: &[Debit],
    proofs: &[PaymentProof],
    seq: u64,
    hash: T::Hash,
) -> Result<u128, sp_runtime::DispatchError> {
    let source = offbank_check::offbank_account_of::<T>(offbank)?;
    let closing = Pallet::<T>::closing_cutoff(offbank).is_some();
    ensure!(!ClosingSeals::<T>::contains_key(offbank), Error::<T>::InvalidClosingAgreement);
    let mut total = 0u128;
    let mut fees = 0u128;
    let mut seen = BTreeSet::new();
    for item in batch {
        ensure!(
            valid_item(offbank, &source, item),
            Error::<T>::InvalidTransferAmount
        );
        match &item.recipient_subject {
            Recipient::Offbank(peer) => {
                ensure!(ClearingPeers::<T>::contains_key(offbank, peer), Error::<T>::InvalidRecipient);
                if closing || Pallet::<T>::closing_cutoff(peer).is_some() {
                    ensure!(!ClosingSeals::<T>::contains_key(peer)
                        && ClosingBatches::<T>::get(offbank, peer)
                            .is_some_and(|(expected, digest)| expected == seq && digest.as_bytes() == hash.as_ref()),
                        Error::<T>::InvalidClosingAgreement);
                }
            }
            _ => ensure!(!closing, Error::<T>::InvalidClosingAgreement),
        }
        ensure!(
            seen.insert(&item.recipient_account_id),
            Error::<T>::DuplicateRecipient
        );
        total = total.checked_add(item.amount).ok_or(Error::<T>::Overflow)?;
        fees = fees.checked_add(item.fee).ok_or(Error::<T>::Overflow)?;
    }
    let (verified_items, verified_debits, verified_hash) = authorized::<T>(offbank,&source,proofs,seq)?;
    ensure!(verified_items == batch && verified_debits.as_slice() == debits
        && verified_hash.as_bytes() == hash.as_ref(),Error::<T>::InvalidUserProof);
    if closing {
        ClosingDebit::<T>::put(&source);
    }
    ensure!(
        T::InstitutionAsset::can_spend(&source, InstitutionAssetAction::L2ClearingDebit),
        Error::<T>::OffbankDebitForbidden
    );
    let debit = total.checked_add(fees).ok_or(Error::<T>::Overflow)?;
    solvency::debit::<T>(offbank, debit)?;
    deposit::debit::<T>(offbank, debits, total, fees, solvency::settlement_fee(fees))?;
    for item in batch {
        // 零本金项只参与下方一次性费用汇总，不触发本金转账。
        if item.amount == 0 {
            continue;
        }
        let to = &item.recipient_account_id;
        match &item.recipient_subject {
            Recipient::Offbank(other) => {
                ensure!(offbank != other, Error::<T>::SelfTransferNotAllowed);
                offbank_check::ensure_registered::<T>(other)?;
                ensure!(
                    offbank_check::offbank_account_of::<T>(other)? == *to,
                    Error::<T>::InvalidRecipient
                );
                let new = OffbankTotalDeposits::<T>::get(other)
                    .checked_add(item.amount)
                    .ok_or(Error::<T>::Overflow)?;
                OffbankTotalDeposits::<T>::insert(other, new);
                deposit::credit::<T>(other, &source, item.amount, 0)?;
                ClosingBatches::<T>::remove(offbank, other);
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
    if closing {
        ClosingDebit::<T>::kill();
    }
    Ok(debit)
}
