//! 按 UTC 日期维护公民投票和参选人数。

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{
    storage::with_storage_layer,
    traits::{Get, UnixTime},
    weights::{Weight, WeightMeter},
};
use scale_info::TypeInfo;
use sp_runtime::{DispatchError, DispatchResult};
use voteengine::{types::CidNumber, PopulationData, PopulationScope};

use crate::pallet::{
    Config, Pallet, PopulationChanges, PopulationCounts, PopulationDate, PopulationFacts,
    PopulationFaulted, PopulationScan, PopulationTransitions,
};

/// 只保存已经计入统计所需的身份事实，办理身份仍以身份模块为准。
#[derive(Clone, Decode, DecodeWithMemTracking, Encode, Eq, MaxEncodedLen, PartialEq, TypeInfo)]
pub struct PopulationFact {
    pub province: identity::AreaCodeBound,
    pub city: identity::AreaCodeBound,
    pub town: identity::AreaCodeBound,
    pub valid_from: u32,
    pub valid_until: u32,
    pub candidate: bool,
}

/// 人数维护只读身份模块提供的事实。
pub trait PopulationIdentity {
    fn next(after: Option<&CidNumber>) -> Option<CidNumber>;
    fn fact(cid: &CidNumber) -> Option<PopulationFact>;
    fn snapshot_anchor() -> u64;
}

impl PopulationIdentity for () {
    fn next(_: Option<&CidNumber>) -> Option<CidNumber> {
        None
    }
    fn fact(_: &CidNumber) -> Option<PopulationFact> {
        None
    }
    fn snapshot_anchor() -> u64 {
        0
    }
}

#[derive(
    Clone,
    Copy,
    Default,
    Decode,
    DecodeWithMemTracking,
    Encode,
    Eq,
    MaxEncodedLen,
    PartialEq,
    TypeInfo,
)]
pub struct PopulationCount {
    pub voters: u64,
    pub candidates: u64,
}

fn eligible(fact: &PopulationFact, date: u32) -> bool {
    fact.valid_from <= date && date <= fact.valid_until
}

impl<T: Config> Pallet<T> {
    /// 删除身份时同步去除计数与日期任务，包括当天换日已处理过的 CID。
    pub fn remove_identity(cid: &CidNumber) -> DispatchResult {
        PopulationChanges::<T>::remove(cid);
        let Some(fact) = PopulationFacts::<T>::take(cid) else {
            return Ok(());
        };
        let (ready, _) = PopulationDate::<T>::get();
        let date = if ready == 0 {
            PopulationScan::<T>::get().map(|(date, _)| date)
                .ok_or(DispatchError::Other("人口统计扫描日期缺失"))?
        } else {
            ready
        };
        let mut counted = eligible(&fact, date);
        if ready != 0 {
            if let Some(next) = identity::next_calendar_date(date) {
                if eligible(&fact, next) != counted && !PopulationTransitions::<T>::contains_key(next, cid) {
                    counted = eligible(&fact, next);
                }
            }
        }
        Self::adjust(&fact, counted, false)?;
        PopulationTransitions::<T>::remove(fact.valid_from, cid);
        if let Some(end) = identity::next_calendar_date(fact.valid_until) {
            PopulationTransitions::<T>::remove(end, cid);
        }
        Ok(())
    }

    /// 身份写入只通知 CID，人数计算和异常处理都在投票模块完成。
    pub fn note_identity_changed(cid: &CidNumber) {
        PopulationChanges::<T>::insert(cid, ());
        PopulationDate::<T>::mutate(|(_, pending)| *pending = true);
    }

    fn ready_date() -> Option<u32> {
        let today = identity::utc_date(T::TimeProvider::now().as_secs())?;
        let (date, pending) = PopulationDate::<T>::get();
        (today == date && !pending && !PopulationFaulted::<T>::get()).then_some(date)
    }

    pub fn population_counts(scope: &PopulationScope) -> Option<PopulationCount> {
        Self::ready_date()?;
        Some(PopulationCounts::<T>::get(scope))
    }

    pub fn population_budget() -> Weight {
        let maximum = T::BlockWeights::get().max_block;
        Weight::from_parts(maximum.ref_time() / 8, maximum.proof_size() / 8)
    }

    pub fn maintain_population(remaining: Weight) -> Weight {
        let mut meter = WeightMeter::with_limit(remaining.min(Self::population_budget()));
        let base = T::DbWeight::get()
            .reads(4)
            .saturating_add(Weight::from_parts(10_000_000, 8_192));
        // 每步最多替换一个 CID 的四级计数、两个日期任务与扫描位置。
        let step = T::DbWeight::get()
            .reads_writes(24, 20)
            .saturating_add(Weight::from_parts(100_000_000, 32_768));
        if meter.try_consume(base).is_err() || PopulationFaulted::<T>::get() {
            return meter.consumed();
        }
        let Some(today) = identity::utc_date(T::TimeProvider::now().as_secs()) else {
            return meter.consumed();
        };
        if PopulationDate::<T>::get() == (today, false) {
            return meter.consumed();
        }
        for _ in 0..2_048 {
            if meter.try_consume(step).is_err() {
                break;
            }
            match with_storage_layer(|| Self::population_step(today)) {
                Ok(true) => {}
                Ok(false) => break,
                Err(_) => {
                    PopulationFaulted::<T>::put(true);
                    break;
                }
            }
        }
        meter.consumed()
    }

    fn population_step(today: u32) -> Result<bool, DispatchError> {
        let (ready, pending) = PopulationDate::<T>::get();
        if ready == 0 {
            let (date, after) = PopulationScan::<T>::get().unwrap_or((today, None));
            if let Some(cid) = T::PopulationIdentity::next(after.as_ref()) {
                Self::refresh(&cid, date)?;
                PopulationScan::<T>::put((date, Some(cid)));
            } else {
                PopulationDate::<T>::put((date, pending));
                PopulationScan::<T>::kill();
            }
            return Ok(true);
        }
        if today < ready {
            return Err(DispatchError::Other("UTC 日期倒退"));
        }
        if today > ready {
            let day = identity::next_calendar_date(ready)
                .ok_or(DispatchError::Other("人口统计日期无效"))?;
            if let Some(cid) = PopulationTransitions::<T>::iter_key_prefix(day).next() {
                let fact = PopulationFacts::<T>::get(&cid)
                    .ok_or(DispatchError::Other("人口统计缺少身份事实"))?;
                Self::adjust(&fact, eligible(&fact, ready), eligible(&fact, day))?;
                PopulationTransitions::<T>::remove(day, cid);
            } else {
                PopulationDate::<T>::put((day, pending));
            }
            return Ok(true);
        }
        if pending {
            if let Some(cid) = PopulationChanges::<T>::iter_keys().next() {
                Self::refresh(&cid, ready)?;
                PopulationChanges::<T>::remove(cid);
                return Ok(true);
            }
            PopulationDate::<T>::put((ready, false));
        }
        Ok(false)
    }

    fn refresh(cid: &CidNumber, date: u32) -> DispatchResult {
        let old = PopulationFacts::<T>::get(cid);
        let next = T::PopulationIdentity::fact(cid);
        if old == next {
            return Ok(());
        }
        if let Some(old) = old {
            Self::adjust(&old, eligible(&old, date), false)?;
            for day in [
                Some(old.valid_from),
                identity::next_calendar_date(old.valid_until),
            ]
            .into_iter()
            .flatten()
            {
                if day > date {
                    PopulationTransitions::<T>::remove(day, cid);
                }
            }
        }
        if let Some(next) = next {
            Self::adjust(&next, false, eligible(&next, date))?;
            for day in [
                Some(next.valid_from),
                identity::next_calendar_date(next.valid_until),
            ]
            .into_iter()
            .flatten()
            {
                if day > date {
                    PopulationTransitions::<T>::insert(day, cid, ());
                }
            }
            PopulationFacts::<T>::insert(cid, next);
        } else {
            PopulationFacts::<T>::remove(cid);
        }
        Ok(())
    }

    fn adjust(fact: &PopulationFact, before: bool, after: bool) -> DispatchResult {
        if before == after {
            return Ok(());
        }
        let scopes = [
            PopulationScope::Country,
            PopulationScope::Province(fact.province.clone()),
            PopulationScope::City(fact.province.clone(), fact.city.clone()),
            PopulationScope::Town(fact.province.clone(), fact.city.clone(), fact.town.clone()),
        ];
        let change = |count: u64| {
            if after {
                count.checked_add(1)
            } else {
                count.checked_sub(1)
            }
            .ok_or(DispatchError::Other("人口统计计数不一致"))
        };
        for scope in scopes {
            PopulationCounts::<T>::try_mutate(&scope, |count| -> DispatchResult {
                count.voters = change(count.voters)?;
                if fact.candidate {
                    count.candidates = change(count.candidates)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

impl<T: Config> voteengine::PopulationProvider for Pallet<T> {
    fn population_data(scope: &PopulationScope) -> Option<PopulationData> {
        let eligibility_date = Self::ready_date()?;
        Some(PopulationData {
            scope: scope.clone(),
            eligible_total: PopulationCounts::<T>::get(scope).voters,
            eligibility_revision: T::PopulationIdentity::snapshot_anchor(),
            eligibility_date,
        })
    }
}
