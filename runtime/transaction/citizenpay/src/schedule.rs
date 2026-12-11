//! 公历期次及每块有界执行。每份合约在时间队列或重试队列中只占一个条目。

use crate::{
    weights::WeightInfo, AccountPolicy, ActiveCidAgreements, Agreement, AgreementId, Agreements,
    CidAgreement, CidAgreements, CidOutcome, CidPayments, Config, Due, Event, Failure, Interval,
    Pallet, PaymentStatus, Retries, Termination,
};
use frame_support::{
    traits::{Get, Time},
    weights::Weight,
};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::traits::SaturatedConversion;

const DAY_MS: u64 = 86_400_000;
const MAX_RETRIES: u8 = 5;

fn date(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

fn months(interval: Interval) -> i64 {
    match interval {
        Interval::Monthly => 1,
        Interval::Yearly => 12,
    }
}

/// 以首期公历日为锚。短月只裁剪当期日期，后一期仍从首期日计算。
pub(crate) fn period_time(anchor: u64, interval: Interval, period: u64) -> Option<u64> {
    let (year, month, day) = date((anchor / DAY_MS) as i64);
    let elapsed = i64::try_from(period).ok()?.checked_mul(months(interval))?;
    let target = (year * 12 + month - 1).checked_add(elapsed)?;
    let year = target.div_euclid(12);
    let month = target.rem_euclid(12) + 1;
    // 年份必须能表示为 u64 Unix 毫秒，先界定整数公历运算范围。
    if year > 600_000_000 {
        return None;
    }
    let last = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    u64::try_from(days(year, month, day.min(last)))
        .ok()?
        .checked_mul(DAY_MS)?
        .checked_add(anchor % DAY_MS)
}

fn due_period(anchor: u64, interval: Interval, now: u64) -> u64 {
    let (from_year, from_month, _) = date((anchor / DAY_MS) as i64);
    let (to_year, to_month, _) = date((now / DAY_MS) as i64);
    let elapsed = ((to_year - from_year) * 12 + to_month - from_month).max(0);
    let candidate = (elapsed / months(interval)) as u64;
    if period_time(anchor, interval, candidate).is_some_and(|due| due <= now) {
        candidate
    } else {
        candidate.saturating_sub(1)
    }
}

impl<T: Config> Pallet<T> {
    pub(crate) fn process_due(block: BlockNumberFor<T>) -> Weight {
        let base = T::WeightInfo::idle();
        let per = T::WeightInfo::process();
        let available = T::MaintenanceBudget::get().saturating_sub(base);
        let cap = T::MaxWorkPerBlock::get()
            .min((available.ref_time() / per.ref_time().max(1)).min(u64::from(u32::MAX)) as u32)
            .min(
                (available.proof_size() / per.proof_size().max(1)).min(u64::from(u32::MAX)) as u32,
            );
        let now = T::Clock::now();
        let block: u64 = block.saturated_into();
        let mut count = 0;
        while count < cap {
            let retry = || {
                Retries::<T>::iter_keys()
                    .next()
                    .filter(|(key, _)| u64::from_be_bytes(*key) <= block)
                    .map(|(key, id)| (true, key, id))
            };
            let due = || {
                Due::<T>::iter_keys()
                    .next()
                    .filter(|(key, _)| u64::from_be_bytes(*key) <= now)
                    .map(|(key, id)| (false, key, id))
            };
            let entry = if block.wrapping_add(u64::from(count)) % 2 == 0 {
                retry().or_else(due)
            } else {
                due().or_else(retry)
            };
            let Some((is_retry, key, id)) = entry else {
                break;
            };
            if is_retry {
                Retries::<T>::remove(key, id);
            } else {
                Due::<T>::remove(key, id);
            }
            Self::process_period(id, block, now, is_retry, u64::from_be_bytes(key));
            count += 1;
        }
        base.saturating_add(per.saturating_mul(count.into()))
    }

    fn process_period(id: AgreementId, block: u64, now: u64, is_retry: bool, queue_key: u64) {
        let Some(mut agreement) = Agreements::<T>::get(id) else {
            Self::process_cid_period(id, block, now, is_retry, queue_key);
            return;
        };
        let queued = if is_retry {
            agreement.next_attempt_block == Some(queue_key)
        } else {
            agreement.next_attempt_block.is_none() && agreement.next_attempt_ms == queue_key
        };
        if !queued || agreement.termination.is_some() {
            return;
        }
        let current = due_period(agreement.anchor_ms, agreement.interval, now);
        if !is_retry {
            agreement.next_period = agreement.next_period.max(current);
        }
        let period = agreement.next_period;
        let attempts = agreement.failures.saturating_add(1);
        let outcome = Self::settle(
            id,
            period,
            &agreement.payer_account_id,
            &agreement.recipient_account_id,
            &agreement.recipient_subject,
            agreement.amount,
            attempts,
        );
        match outcome {
            Ok(()) => {
                let Some(next_period) = period.max(current).checked_add(1) else {
                    Self::finish(id, agreement, Termination::ScheduleExhausted);
                    return;
                };
                let Some(next) = period_time(agreement.anchor_ms, agreement.interval, next_period)
                else {
                    Self::finish(id, agreement, Termination::ScheduleExhausted);
                    return;
                };
                agreement.next_period = next_period;
                agreement.next_attempt_ms = next;
                agreement.next_attempt_block = None;
                agreement.failures = 0;
                Due::<T>::insert(next.to_be_bytes(), id, ());
                Agreements::<T>::insert(id, agreement);
            }
            Err(reason) => Self::reschedule(id, block, agreement, attempts, reason),
        }
    }

    fn reschedule(
        id: AgreementId,
        block: u64,
        mut agreement: Agreement<T::AccountId>,
        attempts: u8,
        reason: Failure,
    ) {
        let next = retry_height(block, attempts);
        let status = match next {
            Some(height) => PaymentStatus::Retrying {
                reason,
                next_attempt_block: height,
            },
            None => PaymentStatus::Failed { reason },
        };
        Self::write_payment(
            id,
            agreement.next_period,
            &agreement.payer_account_id,
            &agreement.recipient_account_id,
            &agreement.recipient_subject,
            agreement.amount,
            status,
            attempts,
        );
        if let Some(height) = next {
            agreement.failures = attempts;
            agreement.next_attempt_block = Some(height);
            Retries::<T>::insert(height.to_be_bytes(), id, ());
            Agreements::<T>::insert(id, agreement);
        } else {
            Self::finish(id, agreement, Termination::RetryExhausted(reason));
        }
    }

    pub(crate) fn finish(
        id: AgreementId,
        mut agreement: Agreement<T::AccountId>,
        reason: Termination,
    ) {
        agreement.termination = Some(reason);
        agreement.next_attempt_block = None;
        Agreements::<T>::insert(id, agreement);
        Self::deposit_event(Event::AgreementTerminated {
            agreement_id: id,
            reason,
        });
    }
}

fn retry_height(block: u64, attempts: u8) -> Option<u64> {
    (1..=MAX_RETRIES)
        .contains(&attempts)
        .then(|| block.checked_add(1 << (attempts - 1)))
        .flatten()
}

impl<T: Config> Pallet<T> {
    fn process_cid_period(id: AgreementId, block: u64, now: u64, is_retry: bool, queue_key: u64) {
        let Some(mut agreement) = CidAgreements::<T>::get(id) else {
            return;
        };
        let queued = if is_retry {
            agreement.next_retry_block == Some(queue_key)
        } else {
            agreement.next_retry_block.is_none() && agreement.next_due == queue_key
        };
        let period = agreement.next_period;
        if !queued
            || agreement.termination.is_some()
            || CidPayments::<T>::get(id, period)
                .is_some_and(|receipt| receipt.status == CidOutcome::Paid)
        {
            return;
        }
        let amount = agreement.renewal_amount;
        let attempts = agreement.failures.saturating_add(1);
        let next = period.checked_add(1).and_then(|next_period| {
            let next_offset = next_period.checked_sub(agreement.anchor_period)?;
            let mut next_due = period_time(agreement.anchor_ms, agreement.interval, next_offset)?;
            if next_due <= now {
                // 长期停链后只扣当前一期，把已过的日历边界移到下一次可执行日期。
                let offset =
                    due_period(agreement.anchor_ms, agreement.interval, now).checked_add(1)?;
                next_due = period_time(agreement.anchor_ms, agreement.interval, offset)?;
            }
            Some((next_period, next_due))
        });
        let result = match next {
            Some((next_period, next_due)) => T::AccountPolicy::person_account(&agreement.payer_cid)
                .ok_or(Failure::PayerRestricted)
                .and_then(|payer| {
                    Self::settle_cid(&payer, &agreement, amount)
                        .map(|fee| (payer, fee, next_period, next_due))
                }),
            None => Err(Failure::ScheduleExhausted),
        };
        let (status, payer, fee) = match result {
            Ok((payer, fee, next_period, next_due)) => {
                // 将跳过的日历边界记入锚点，业务期号仍逐期递增。
                let offset = due_period(agreement.anchor_ms, agreement.interval, next_due);
                if next_period.saturating_sub(agreement.anchor_period) != offset {
                    agreement.anchor_ms = next_due;
                    agreement.anchor_period = next_period;
                }
                agreement.next_due = next_due;
                agreement.next_period = next_period;
                agreement.next_retry_block = None;
                agreement.failures = 0;
                Due::<T>::insert(next_due.to_be_bytes(), id, ());
                CidAgreements::<T>::insert(id, &agreement);
                (CidOutcome::Paid, Some(payer), fee)
            }
            Err(reason) => {
                let retry = if reason == Failure::ScheduleExhausted {
                    None
                } else {
                    retry_height(block, attempts)
                };
                agreement.failures = attempts;
                if let Some(height) = retry {
                    agreement.next_retry_block = Some(height);
                    Retries::<T>::insert(height.to_be_bytes(), id, ());
                    CidAgreements::<T>::insert(id, &agreement);
                    (
                        CidOutcome::Retrying {
                            reason,
                            next_attempt_block: height,
                        },
                        None,
                        0,
                    )
                } else {
                    let termination = if reason == Failure::ScheduleExhausted {
                        Termination::ScheduleExhausted
                    } else {
                        Termination::RetryExhausted(reason)
                    };
                    Self::finish_cid(id, &mut agreement, termination);
                    (CidOutcome::Ended { reason }, None, 0)
                }
            }
        };
        let receipt = Self::cid_receipt(
            id,
            &agreement,
            Some(period),
            status,
            amount,
            fee,
            payer,
            attempts,
            now,
        );
        Self::record_cid_payment(id, period, &receipt);
    }

    pub(crate) fn finish_cid(
        id: AgreementId,
        agreement: &mut CidAgreement<T::AccountId>,
        reason: Termination,
    ) {
        if let Some(block) = agreement.next_retry_block.take() {
            Retries::<T>::remove(block.to_be_bytes(), id);
        } else {
            Due::<T>::remove(agreement.next_due.to_be_bytes(), id);
        }
        agreement.termination = Some(reason);
        ActiveCidAgreements::<T>::remove(agreement.active_key);
        CidAgreements::<T>::insert(id, &*agreement);
        Self::deposit_event(Event::AgreementTerminated {
            agreement_id: id,
            reason,
        });
    }
}
