//! 有序公告截止索引、机构提案原子清理，以及旧延迟任务的有界迁移。

use crate::{pallet::*, weights::WeightInfo, *};
use frame_support::{
    storage::{storage_prefix, unhashed, TransactionOutcome},
    traits::Get,
    weights::Weight,
    Blake2_128Concat, StorageHasher,
};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::{
    traits::{One, SaturatedConversion, Saturating},
    DispatchError,
};

/// 单笔原子清理扫描上限。异常超限时整笔回滚，再由旧分块路径完成。
pub(crate) const MAX_ATOMIC_TICKETS: u32 = 4_096;
pub(crate) const MAX_ATOMIC_ARCHIVE_KEYS: u32 = 4;
const COMPACT_ATOMIC_SUBJECTS: u32 = 96;
const COMPACT_ATOMIC_TICKETS: u32 = 1_024;

pub(crate) fn institution_cleanup_key(end: u64, id: u128) -> [u8; 24] {
    let mut result = [0; 24];
    result[..8].copy_from_slice(&end.to_be_bytes());
    result[8..].copy_from_slice(&id.to_be_bytes());
    result
}

fn decode_key(key: [u8; 24]) -> (u64, u128) {
    let (end, id) = key.split_at(8);
    (
        u64::from_be_bytes(end.try_into().expect("eight-byte height")),
        u128::from_be_bytes(id.try_into().expect("sixteen-byte proposal id")),
    )
}

impl<T: Config> Pallet<T> {
    /// 老立法提案的护宪阶段无法从机械字段证明未经历公投，继续用兼容路径。
    pub(crate) fn is_institution_only(
        id: u128,
        proposal: &Proposal<BlockNumberFor<T>, T::AccountId>,
    ) -> bool {
        has_institutional_announcement(
            proposal.kind,
            proposal.stage,
            proposal.status,
            proposal.actor_cid_number.is_some(),
            ProposalPublications::<T>::get(id),
        )
    }

    /// 终态归口探测、公告状态及两个到期索引的附加预算。
    pub fn institution_cleanup_schedule_weight() -> Weight {
        Weight::from_parts(0, 64_000).saturating_add(T::DbWeight::get().reads_writes(8, 5))
    }

    pub(crate) fn schedule_institution_terminal(id: u128, now: BlockNumberFor<T>) -> bool {
        let Some(proposal) = Proposals::<T>::get(id) else {
            return false;
        };
        if !Self::is_institution_only(id, &proposal) {
            return false;
        }
        Self::record_institution_announcement(id, now);
        let end = match ProposalPublications::<T>::get(id) {
            Some(ProposalPublication::Institution { announcement_end: Some(end), .. }) => end,
            // 升级时仍未终结的旧提案保留原规则，从终态块开始计保留期。
            _ => now.saturating_add(crate::cleanup::retention_blocks::<T>()),
        };
        Self::insert_institution_cleanup(id, end);
        true
    }

    pub(crate) fn insert_institution_cleanup(id: u128, end: BlockNumberFor<T>) {
        if !InstitutionCleanupDeadline::<T>::contains_key(id) {
            InstitutionCleanupByExpiry::<T>::insert(
                institution_cleanup_key(end.saturated_into(), id),
                (),
            );
            InstitutionCleanupDeadline::<T>::insert(id, end);
        }
    }

    /// Runtime 升级钩子只冻结旧队列范围；真正搬迁在后续区块中按预算完成。
    pub fn start_institution_cleanup_migration() -> Weight {
        let db = T::DbWeight::get();
        if InstitutionCleanupMigrationStarted::<T>::get() {
            return db.reads(1);
        }
        let head = ScheduledCleanupHead::<T>::get();
        let tail = ScheduledCleanupTail::<T>::get();
        if head < tail {
            InstitutionCleanupMigration::<T>::put((head, tail));
        }
        InstitutionCleanupMigrationStarted::<T>::put(true);
        db.reads_writes(3, 2)
    }

    pub(crate) fn migrate_institution_cleanup(budget: Weight) -> Weight {
        let db = T::DbWeight::get();
        let base = Weight::from_parts(0, 3_500).saturating_add(db.reads_writes(1, 1));
        if base.any_gt(budget) {
            return Weight::zero();
        }
        let Some((mut next, stop)) = InstitutionCleanupMigration::<T>::get() else {
            return db.reads(1);
        };
        let item = Weight::from_parts(0, 28_000).saturating_add(db.reads_writes(6, 3));
        let mut used = base;
        for _ in 0..T::MaxCleanupActivationsPerBlock::get() {
            if next >= stop || used.saturating_add(item).any_gt(budget) {
                break;
            }
            used = used.saturating_add(item);
            if let Some(task) = ScheduledCleanups::<T>::get(next) {
                let id = task.proposal_id;
                if !PendingProposalCleanups::<T>::contains_key(id)
                    && Proposals::<T>::get(id).is_some_and(|proposal| {
                        Self::is_institution_only(id, &proposal)
                    })
                {
                    Self::insert_institution_cleanup(id, task.cleanup_at);
                    ScheduledCleanups::<T>::remove(next);
                }
            }
            next += 1;
        }
        if next >= stop {
            InstitutionCleanupMigration::<T>::kill();
        } else {
            InstitutionCleanupMigration::<T>::put((next, stop));
        }
        used
    }

    pub(crate) fn process_legacy_cleanups(now: BlockNumberFor<T>, budget: Weight) -> Weight {
        let base = T::WeightInfo::terminal_base().max(T::WeightInfo::cleanup_base());
        if base.any_gt(budget) {
            return Weight::zero();
        }
        let terminal = Self::process_pending_terminal_cleanups(budget);
        let scheduled =
            crate::cleanup::process_scheduled_cleanups::<T>(now, budget.saturating_sub(terminal));
        let available = budget.saturating_sub(terminal).saturating_sub(scheduled);
        let pending = if T::WeightInfo::cleanup_base().any_gt(available) {
            Weight::zero()
        } else {
            Self::process_pending_cleanup_steps(available)
        };
        terminal.saturating_add(scheduled).saturating_add(pending)
    }

    fn archive_proof_per_key() -> u64 {
        // 旧名单按 32 字节 AccountId 编码，沿用历史快照人数上限。
        3_500u64.saturating_add(u64::from(T::MaxSnapshotVoters::get()).saturating_mul(32))
    }

    pub(crate) fn legacy_archive_cleanup_weight() -> Weight {
        Weight::from_parts(4_000_000, Self::archive_proof_per_key().saturating_mul(4))
            .saturating_add(T::DbWeight::get().reads_writes(4, 2))
    }

    pub(crate) fn clear_archived_institution_voters(id: u128, limit: u32) -> bool {
        let prefix = storage_prefix(b"RuntimeMigrations", b"VoterSnapshot");
        let clear = |encoded: &[u8]| {
            let key = [prefix.as_slice(), &Blake2_128Concat::hash(encoded)].concat();
            unhashed::clear_prefix(&key, Some(limit), None)
                .maybe_cursor
                .is_none()
        };
        let wide_done = clear(&id.to_le_bytes());
        let narrow_done = u64::try_from(id).map_or(true, |id| clear(&id.to_le_bytes()));
        wide_done && narrow_done
    }

    pub fn atomic_institution_cleanup_weight() -> Weight {
        Self::bounded_atomic_cleanup_weight(MAX_PROPOSAL_SUBJECT_CIDS, MAX_ATOMIC_TICKETS)
    }

    pub fn compact_institution_cleanup_weight() -> Weight {
        Self::bounded_atomic_cleanup_weight(COMPACT_ATOMIC_SUBJECTS, COMPACT_ATOMIC_TICKETS)
    }

    fn bounded_atomic_cleanup_weight(subject_limit: u32, ticket_limit: u32) -> Weight {
        let db = T::DbWeight::get();
        let subjects = u64::from(subject_limit + 1);
        let tickets = u64::from(ticket_limit + 1);
        // 两档只按实际执行的前缀和票据上限计费。提案对象、业务数据、
        // 互斥、到期桶、归档以及终态索引仍按全尺寸预留。
        T::WeightInfo::cleanup_step(subject_limit)
            .saturating_add(T::WeightInfo::cleanup_final(
                T::MaxInternalProposalMutexBindings::get(),
            ))
            .saturating_add(T::WeightInfo::cleanup_object())
            .saturating_add(Weight::from_parts(2_000_000 * tickets, 3_500 * tickets))
            .saturating_add(Weight::from_parts(2_000_000 * subjects, 9_000 * subjects))
            .saturating_add(Weight::from_parts(
                8_000_000,
                Self::archive_proof_per_key() * u64::from(2 * (MAX_ATOMIC_ARCHIVE_KEYS + 1)),
            ))
            .saturating_add(Weight::from_parts(
                100_000_000,
                u64::from(T::MaxProposalObjectLen::get())
                    + u64::from(T::MaxProposalDataLen::get())
                    + u64::from(T::MaxProposalsPerExpiry::get()) * 32
                    + 1_000_000,
            ))
            .saturating_add(
                db.reads_writes(tickets + 2 * subjects + 100, tickets + 2 * subjects + 100),
            )
    }

    pub(crate) fn forget_institution_retry_bucket(id: u128) {
        if let Some(deadline) = InstitutionCleanupRetryBucket::<T>::take(id) {
            Self::remove_retry_bucket_reference(id, deadline);
        }
    }

    pub(crate) fn remove_retry_bucket_reference(id: u128, deadline: BlockNumberFor<T>) {
        ExecutionRetryDeadlines::<T>::mutate_exists(deadline, |slot| {
            if let Some(ids) = slot {
                ids.retain(|&other| other != id);
                if ids.is_empty() {
                    *slot = None;
                }
            }
        });
    }

    pub(crate) fn try_clear_institution_proposal(
        id: u128,
        proposal: &Proposal<BlockNumberFor<T>, T::AccountId>,
        key: [u8; 24],
        subject_limit: u32,
        ticket_limit: u32,
    ) -> Result<bool, DispatchError> {
        frame_support::storage::with_transaction(|| {
            // Prefixes are disjoint. Any exceeded limit rolls back every deletion.
            if AdminSnapshot::<T>::clear_prefix(id, subject_limit, None)
                .maybe_cursor
                .is_some()
                || RoleVoters::<T>::clear_prefix(id, subject_limit, None)
                    .maybe_cursor
                    .is_some()
                || InstitutionTicketCountSnapshot::<T>::clear_prefix(id, subject_limit, None)
                    .maybe_cursor
                    .is_some()
                || !Self::clear_archived_institution_voters(id, MAX_ATOMIC_ARCHIVE_KEYS)
                || <T::TrackHandlers as ProposalTracks<_, _>>::cleanup_chunk(
                    proposal.kind,
                    id,
                    ticket_limit + 1,
                )
                .is_none_or(|(removed, more)| more || removed > ticket_limit)
            {
                return TransactionOutcome::Rollback(Ok(false));
            }

            ProposalsByExpiry::<T>::mutate_exists(
                proposal.end.saturating_add(One::one()),
                |slot| {
                    if let Some(ids) = slot {
                        ids.retain(|&other| other != id);
                        if ids.is_empty() {
                            *slot = None;
                        }
                    }
                },
            );
            Self::forget_institution_retry_bucket(id);
            if let Some(state) = ProposalExecutionRetryStates::<T>::get(id) {
                Self::remove_retry_bucket_reference(id, state.retry_deadline);
            }
            for subject in proposal.subject_keys() {
                crate::limit::remove_active_proposal::<T>(subject, id);
            }
            ProposalObject::<T>::remove(id);
            ProposalObjectMeta::<T>::remove(id);
            CallbackExecutionScopes::<T>::remove(id);
            PendingExecutionRetryExpirations::<T>::remove(id);

            if !Self::remove_terminal_proposal(id, proposal.kind) {
                return TransactionOutcome::Rollback(Ok(false));
            }
            InstitutionCleanupByExpiry::<T>::remove(key);
            TransactionOutcome::Commit(Ok(true))
        })
    }

    pub fn process_institution_cleanups(now: BlockNumberFor<T>, budget: Weight) -> Weight {
        let inspect = Weight::from_parts(2_000_000, 20_000)
            .saturating_add(T::DbWeight::get().reads_writes(7, 9));
        let compact = Self::compact_institution_cleanup_weight();
        let atomic = Self::atomic_institution_cleanup_weight();
        let mut used = Weight::zero();
        for _ in 0..T::MaxCleanupStepsPerBlock::get() {
            if used.saturating_add(inspect).any_gt(budget) {
                break;
            }
            used = used.saturating_add(inspect);
            let Some(key) = InstitutionCleanupByExpiry::<T>::iter_keys().next() else {
                break;
            };
            let (height, id) = decode_key(key);
            if height > now.saturated_into::<u64>() {
                break;
            }

            let proposal = Proposals::<T>::get(id);
            let deadline = InstitutionCleanupDeadline::<T>::get(id);
            if deadline.is_none_or(|end| end.saturated_into::<u64>() != height) {
                InstitutionCleanupByExpiry::<T>::remove(key);
                if deadline.is_none() {
                    InstitutionCleanupNeedsFullBudget::<T>::remove(id);
                }
                continue;
            }
            let Some(proposal) = proposal.filter(|proposal| Self::is_institution_only(id, proposal)) else {
                // 损坏的索引不得把公投或尚可投票的提案交给机构清理。
                InstitutionCleanupByExpiry::<T>::remove(key);
                InstitutionCleanupDeadline::<T>::remove(id);
                InstitutionCleanupNeedsFullBudget::<T>::remove(id);
                continue;
            };

            if !PendingProposalCleanups::<T>::contains_key(id) {
                if PendingTerminalCleanups::<T>::contains_key(id) {
                    if crate::cleanup::trigger_cleanup::<T>(id).is_err() {
                        break;
                    }
                } else {
                    let full = proposal.subject_cid_numbers.len() > COMPACT_ATOMIC_SUBJECTS as usize
                        || InstitutionCleanupNeedsFullBudget::<T>::contains_key(id);
                    let (cost, subjects, tickets) = if full {
                        (atomic, MAX_PROPOSAL_SUBJECT_CIDS, MAX_ATOMIC_TICKETS)
                    } else {
                        (compact, COMPACT_ATOMIC_SUBJECTS, COMPACT_ATOMIC_TICKETS)
                    };
                    if used.saturating_add(cost).any_gt(budget) {
                        break;
                    }
                    used = used.saturating_add(cost);
                    if matches!(
                        Self::try_clear_institution_proposal(id, &proposal, key, subjects, tickets),
                        Ok(true)
                    ) {
                        continue;
                    }
                    if !full {
                        // 事务已回滚，保留原截止与顺序。下一块直接预留完整预算。
                        InstitutionCleanupNeedsFullBudget::<T>::insert(id, ());
                        break;
                    }
                    if crate::cleanup::trigger_cleanup::<T>(id).is_err() {
                        break;
                    }
                }
            }
            // 超限或旧任务已启动时，保留截止高度供查询，原分块终态负责删除它。
            InstitutionCleanupByExpiry::<T>::remove(key);
            InstitutionCleanupNeedsFullBudget::<T>::remove(id);
        }
        used
    }
}
