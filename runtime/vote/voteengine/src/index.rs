//! 提案编号及反向索引。 / Proposal identifiers and reverse indexes.

pub mod index {
    //! 维护按机构码、机构、阶段和主体查询提案的反向索引。 / Maintain the reverse index of the query proposal by institution code, institution, stage and subject.

    use frame_support::pallet_prelude::BoundedVec;

    use crate::pallet::{
        self, ProposalDisplayId, ProposalOwner, Proposals, ProposalsByCid, ProposalsByCode,
        ProposalsByOwner, ProposalsByYear,
    };
    use crate::types::{InstitutionCode, ProposalSubjectCidNumbers};
    impl<T: pallet::Config> pallet::Pallet<T> {
        /// 写入四张反向索引。 / Write in four reverse indexes.
        ///
        /// 由 `register_proposal_data` 在创建阶段同事务调用,保证: / Called by `register_proposal_data` at the creation stage with the transaction, to ensure:
        /// - 任一提案写入 `ProposalData` 后,4 张反向索引立即可查 / - After any proposal is written to `ProposalData`, 4 reverse indexes can be checked immediately.
        /// - 不写 `ProposalData` 的占位提案(仅创建阶段失败回滚的)不会污染索引 / - Do not write the placeholding proposal of `ProposalData` (only the failed rollback in the creation stage) will not pollute the index.
        pub fn register_proposal_indexes(
            proposal_id: u128,
            institution_code: Option<InstitutionCode>,
            actor_cid_number: Option<crate::types::CidNumber>,
            subject_cid_numbers: ProposalSubjectCidNumbers,
            module_tag: BoundedVec<u8, T::MaxModuleTagLen>,
            year: u32,
        ) {
            if let Some(institution_code) = institution_code {
                ProposalsByCode::<T>::insert(institution_code, proposal_id, ());
            }
            if let Some(cid_number) = actor_cid_number {
                ProposalsByCid::<T>::insert(cid_number, proposal_id, ());
            }
            for cid_number in subject_cid_numbers {
                ProposalsByCid::<T>::insert(cid_number, proposal_id, ());
            }
            ProposalsByOwner::<T>::insert(module_tag, proposal_id, ());
            ProposalsByYear::<T>::insert(year, proposal_id, ());
        }

        /// 释放该提案在 4 张反向索引中的所有条目 + ProposalDisplayId。 / Release all entries of the proposal in the 4 reverse index + ProposalDisplayId.
        ///
        /// 由清理路径(`cleanup` / 90 天保留期)调用。需要从 `Proposals` / / Called by the cleaning path (`cleanup` / 90-day retention period). Need from `Proposals` /
        /// `ProposalOwner` / `ProposalDisplayId` 反查 (institution_code, subject CID, owner, year), / `ProposalOwner` / `ProposalDisplayId` reverse check (institution_code, subject CID, owner, year),
        /// 顺序无关紧要,所有 4 张索引 + 展示号表一次清干净。 / The order is irrelevant. All 4 indexes + display numbers are cleaned at once.
        ///
        /// **必须在 `Proposals[id]` / `ProposalOwner[id]` / `ProposalDisplayId[id]` / **It must be `Proposals[id]` / `ProposalOwner[id]` / `ProposalDisplayId[id]`
        /// 自身被删除之前调用**(否则反查不到分类键无法清索引)。 / Call ** before it is deleted (otherwise, the classification key cannot be found and the index cannot be cleared).
        pub fn cleanup_proposal_indexes(proposal_id: u128) {
            if let Some(proposal) = Proposals::<T>::get(proposal_id) {
                if let Some(institution_code) = proposal.internal_code {
                    ProposalsByCode::<T>::remove(institution_code, proposal_id);
                }
                // 顺序立法会换院，建案时的机构码仍可从参加表决的机构反查。
                if proposal.kind == crate::PROPOSAL_KIND_LEGISLATION {
                    let codes: sp_std::collections::btree_set::BTreeSet<_> = proposal
                        .subject_cid_numbers
                        .iter()
                        .filter_map(|cid| {
                            crate::institution_code_from_cid_number(core::str::from_utf8(cid).ok()?)
                        })
                        .collect();
                    for code in codes {
                        if Some(code) != proposal.internal_code {
                            ProposalsByCode::<T>::remove(code, proposal_id);
                        }
                    }
                }
                if let Some(cid_number) = proposal.actor_cid_number {
                    ProposalsByCid::<T>::remove(cid_number, proposal_id);
                }
                for cid_number in proposal.subject_cid_numbers {
                    ProposalsByCid::<T>::remove(cid_number, proposal_id);
                }
            }
            if let Some(owner) = ProposalOwner::<T>::get(proposal_id) {
                ProposalsByOwner::<T>::remove(owner, proposal_id);
            }
            if let Some(meta) = ProposalDisplayId::<T>::get(proposal_id) {
                ProposalsByYear::<T>::remove(meta.year, proposal_id);
            }
            ProposalDisplayId::<T>::remove(proposal_id);
        }
    }
}

pub mod id {
    //! 分配全局单调提案主键及按UTC年份分组的展示编号。 / Assign the primary key of the global monotonous proposal and the display number grouped by UTC year.

    use frame_support::traits::UnixTime;
    use sp_runtime::DispatchError;

    use crate::pallet::{
        self, CurrentProposalYear, Error, NextProposalId, ProposalDisplayId, YearProposalCounter,
    };
    use crate::ProposalDisplayMeta;

    impl<T: pallet::Config> pallet::Pallet<T> {
        /// 分配提案 ID(双层设计): / Assign proposal ID (double-layer design):
        /// 1. 从 `NextProposalId` 取下一个 u128(全局单调,跨业务跨年都唯一) / 1. Take a u128 from `NextProposalId` (global monotonous, unique across business years)
        /// 2. 从 `YearProposalCounter` 取年内序号(跨年自动重置) / 2. Take the serial number within the year from `YearProposalCounter` (automatically reset across the year)
        /// 3. 同事务写 `ProposalDisplayId[id] = (year, seq_in_year)` 供渲染查 / 3. Write `ProposalDisplayId[id] = (year, seq_in_year)` with the transaction for rendering check
        #[frame_support::transactional]
        pub fn allocate_proposal_id() -> Result<u128, DispatchError> {
            let now_ms = T::TimeProvider::now().as_millis();
            // 毫秒 → 秒 → 年份(UTC) / Millisecond → Second → Year (UTC)
            let secs = u64::try_from(now_ms / 1000).map_err(|_| Error::<T>::ProposalIdOverflow)?;
            let year = Self::unix_seconds_to_year(secs)?;

            // 主键：全局单调累加，永不重置 / Primary key: global monotonous accumulation, never reset
            let id = NextProposalId::<T>::mutate(|n| -> Result<u128, DispatchError> {
                let cur = *n;
                *n = n.checked_add(1).ok_or(Error::<T>::ProposalIdOverflow)?;
                Ok(cur)
            })?;

            // 年内序号：跨年从 0 重置，u64 溢出时拒绝分配 / In-year serial number: reset from 0 across the year, and refuse to allocate when u64 overflows
            let stored_year = CurrentProposalYear::<T>::get();
            let seq_in_year = if stored_year != year {
                CurrentProposalYear::<T>::put(year);
                YearProposalCounter::<T>::put(1u64);
                0u64
            } else {
                let c = YearProposalCounter::<T>::get();
                YearProposalCounter::<T>::put(c.checked_add(1).ok_or(Error::<T>::YearCounterOverflow)?);
                c
            };

            // 同事务写展示号反查表 / Write the display number counter-check form with the same transaction
            ProposalDisplayId::<T>::insert(id, ProposalDisplayMeta { year, seq_in_year });

            Ok(id)
        }

        /// Unix 秒数转 UTC 公历年份。 / Unix seconds to UTC Gregorian year.
        pub fn unix_seconds_to_year(secs: u64) -> Result<u32, DispatchError> {
            const SECS_PER_DAY: u64 = 86_400;
            const DAYS_PER_400_YEARS: u64 = 146_097;

            let mut days = secs / SECS_PER_DAY;
            let cycles = days / DAYS_PER_400_YEARS;
            let mut year = 1970u32
                .checked_add(
                    u32::try_from(cycles)
                        .map_err(|_| Error::<T>::ProposalIdOverflow)?
                        .checked_mul(400)
                        .ok_or(Error::<T>::ProposalIdOverflow)?,
                )
                .ok_or(Error::<T>::ProposalIdOverflow)?;
            days %= DAYS_PER_400_YEARS;

            // 展示号年份必须按真实 UTC 公历年边界切换, / The display number year must be switched according to the real UTC Gregorian year boundary,
            // 不能使用平均年秒数,否则元旦附近会漂移到错误年份段。 / You can't use the average annual seconds, otherwise it will drift to the wrong year around New Year's Day.
            while days >= Self::days_in_year(year) as u64 {
                days -= Self::days_in_year(year) as u64;
                year = year.checked_add(1).ok_or(Error::<T>::ProposalIdOverflow)?;
            }

            Ok(year)
        }

        pub fn days_in_year(year: u32) -> u16 {
            if Self::is_leap_year(year) {
                366
            } else {
                365
            }
        }

        pub fn is_leap_year(year: u32) -> bool {
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
        }
    }
}
