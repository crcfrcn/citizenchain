//! 调度终态提案保留到期及公平FIFO清理，按预算执行有界步骤。 / Schedule the expiration of the final proposal reservation and the clearance of fair FIFO, and implement the bounded steps according to the budget.

use crate::pallet::{self, Config};
use crate::weights::WeightInfo;
use crate::{PendingCleanupStage, ScheduledCleanup};
use frame_support::pallet_prelude::*;
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::traits::Saturating;

/// 提案完成后保留天数。 / Keep the number of days after the proposal is completed.
const RETENTION_DAYS: u32 = 90;

pub(crate) fn retention_blocks<T: Config>() -> BlockNumberFor<T> {
    let blocks_per_day: BlockNumberFor<T> = (genesis::pow_const::BLOCKS_PER_DAY as u32).into();
    let days: BlockNumberFor<T> = RETENTION_DAYS.into();
    blocks_per_day.saturating_mul(days)
}

/// 注册 90 天后的延迟清理任务。 / Delayed cleaning task 90 days after registration.
pub fn schedule_cleanup<T: Config>(
    proposal_id: u128,
    current_block: BlockNumberFor<T>,
) -> DispatchResult {
    let sequence = pallet::ScheduledCleanupTail::<T>::get();
    let next = sequence
        .checked_add(1)
        .ok_or(pallet::Error::<T>::CleanupQueueSequenceExhausted)?;
    pallet::ScheduledCleanups::<T>::insert(
        sequence,
        ScheduledCleanup {
            cleanup_at: current_block.saturating_add(retention_blocks::<T>()),
            proposal_id,
        },
    );
    pallet::ScheduledCleanupTail::<T>::put(next);
    Ok(())
}

/// 把提案追加到公平就绪 FIFO。 / Add the proposal to Fair Ready FIFO.
pub(crate) fn enqueue_pending_cleanup<T: Config>(proposal_id: u128) -> DispatchResult {
    let sequence = pallet::PendingCleanupQueueTail::<T>::get();
    let next = sequence
        .checked_add(1)
        .ok_or(pallet::Error::<T>::CleanupQueueSequenceExhausted)?;
    pallet::PendingCleanupQueue::<T>::insert(sequence, proposal_id);
    pallet::PendingCleanupQueueTail::<T>::put(next);
    Ok(())
}

/// 激活已经到期的延迟任务。遇到第一个未来任务即可停止，因为 FIFO 按到期时间有序。 / Activate the delayed tasks that have expired. You can stop when you encounter the first future task, because FIFO is ordered according to the expiration time.
pub fn process_scheduled_cleanups<T: Config>(now: BlockNumberFor<T>, max_weight: Weight) -> Weight {
    let db = T::DbWeight::get();
    let max = T::MaxCleanupActivationsPerBlock::get();
    let base = T::WeightInfo::scheduled_base().saturating_add(Weight::from_parts(0, 3_500))
        .saturating_add(db.reads_writes(1, 1));
    if base.any_gt(max_weight) {
        return Weight::zero();
    }
    let mut weight = base;
    let mut head = pallet::ScheduledCleanupHead::<T>::get();
    let mut tail = pallet::ScheduledCleanupTail::<T>::get();
    if let Some((next, stop)) = pallet::InstitutionCleanupMigration::<T>::get() {
        // 迁移先决定归口，普通激活可继续消费已检查过的区间。
        if next < stop {
            tail = tail.min(next);
        }
    }
    let item_weight = T::WeightInfo::scheduled_item();

    for _ in 0..max {
        if weight.saturating_add(item_weight).any_gt(max_weight) {
            break;
        }
        if head >= tail {
            break;
        }
        // 未来任务和空洞也消耗读取成本，按完整有界项先预留。 / Future tasks and voids also consume reading costs, which should be reserved first according to the complete and bounded items.
        weight = weight.saturating_add(item_weight);
        let Some(task) = pallet::ScheduledCleanups::<T>::get(head) else {
            head = head.saturating_add(1);
            continue;
        };
        if task.cleanup_at > now {
            break;
        }

        let trigger_weight = match trigger_cleanup::<T>(task.proposal_id) {
            Ok(trigger_weight) => trigger_weight,
            Err(_) => break,
        };
        pallet::ScheduledCleanups::<T>::remove(head);
        head = head.saturating_add(1);
        weight = weight.saturating_add(
            trigger_weight
                .saturating_add(db.writes(1))
                .saturating_sub(item_weight),
        );
    }

    pallet::ScheduledCleanupHead::<T>::put(head);
    weight.saturating_add(db.writes(1))
}

pub(crate) fn trigger_cleanup<T: Config>(proposal_id: u128) -> Result<Weight, DispatchError> {
    let db = T::DbWeight::get();
    let mut weight = db.reads(1);
    // 终态路径通常已经释放活跃名额；这里保留兜底，保证异常中断后仍能收敛。 / Terminal paths normally release the active slot already; retain this fallback so cleanup still completes after an abnormal interruption.
    if let Some(proposal) = pallet::Proposals::<T>::get(proposal_id) {
        for subject in proposal.subject_keys() {
            crate::limit::remove_active_proposal::<T>(subject, proposal_id);
            weight = weight.saturating_add(db.reads_writes(1, 1));
        }
    }

    weight = weight.saturating_add(db.reads(1));
    if !pallet::PendingProposalCleanups::<T>::contains_key(proposal_id) {
        enqueue_pending_cleanup::<T>(proposal_id)?;
        pallet::PendingProposalCleanups::<T>::insert(
            proposal_id,
            PendingCleanupStage::AdminSnapshots,
        );
        weight = weight.saturating_add(db.reads_writes(1, 3));
    }
    Ok(weight)
}

mod maintenance {
    //! 公平就绪 FIFO 的有界清理状态机。 / Fairly ready FIFO's bounded cleaning state machine.

    use crate::pallet::*;
    use crate::weights::WeightInfo;
    use crate::*;
    use frame_support::{traits::Get, weights::Weight};
    use frame_system::pallet_prelude::BlockNumberFor;

    impl<T: Config> Pallet<T> {
        pub(crate) fn process_pending_cleanup_steps(max_weight: Weight) -> Weight {
            let max_steps = T::MaxCleanupStepsPerBlock::get();
            if max_steps == 0 {
                return Weight::zero();
            }

            let configured = T::CleanupKeysPerStep::get().max(1);
            let mut weight = T::WeightInfo::cleanup_base();
            for _ in 0..max_steps {
                // 先预留读取队列、阶段和互斥数量的成本，预算不足不弹出就绪任务。 / Reserve the cost of reading queues, stages and mutually exclusive quantities first. If the budget is insufficient, the ready task will not be popped up.
                let inspect = T::WeightInfo::cleanup_item();
                if weight.saturating_add(inspect).any_gt(max_weight) {
                    break;
                }
                let head = PendingCleanupQueueHead::<T>::get();
                let tail = PendingCleanupQueueTail::<T>::get();
                if head >= tail {
                    break;
                }
                weight = weight.saturating_add(inspect);
                let proposal_id = PendingCleanupQueue::<T>::get(head);
                let stage = proposal_id.and_then(PendingProposalCleanups::<T>::get);
                let bindings = if matches!(stage, Some(PendingCleanupStage::FinalCleanup)) {
                    proposal_id
                        .and_then(ProposalMutexBindings::<T>::decode_len)
                        .unwrap_or(0) as u32
                } else {
                    0
                };
                let available = max_weight.saturating_sub(weight);
                let mut low = 0u32;
                let mut high = configured;
                while low < high {
                    let mid = low + (high - low + 1) / 2;
                    if Self::cleanup_bound(stage, mid, bindings).any_gt(available) {
                        high = mid - 1;
                    } else {
                        low = mid;
                    }
                }
                if low == 0 {
                    break;
                }
                let cleanup_limit = low;
                weight = weight.saturating_add(Self::cleanup_bound(stage, low, bindings));
                PendingCleanupQueue::<T>::remove(head);
                PendingCleanupQueueHead::<T>::put(head.saturating_add(1));
                let Some(proposal_id) = proposal_id else {
                    continue;
                };
                let Some(stage) = stage else {
                    continue;
                };

                let (next_stage, _step_weight) =
                    Self::process_pending_cleanup_step(proposal_id, stage, cleanup_limit);
                match next_stage {
                    Some(next) => {
                        PendingProposalCleanups::<T>::insert(proposal_id, next);
                        if crate::cleanup::enqueue_pending_cleanup::<T>(proposal_id).is_err() {
                            // u64 序号耗尽时保留状态；创世重置前不可能达到该边界。 / The u64 serial number is kept when it is exhausted; it is impossible to reach the boundary before the creation reset.
                            break;
                        }
                    }
                    None => {
                        PendingProposalCleanups::<T>::remove(proposal_id);
                    }
                }
            }
            weight
        }

        /// 按当前阶段和实际互斥数量预留，不让空快照承担最大终结成本。 / Reserve according to the current stage and the actual number of mutual exclusions, and do not allow empty snapshots to bear the maximum final cost.
        pub(crate) fn cleanup_bound(
            stage: Option<PendingCleanupStage>,
            limit: u32,
            bindings: u32,
        ) -> Weight {
            match stage {
                Some(
                    PendingCleanupStage::AdminSnapshots
                    | PendingCleanupStage::VoterSnapshots
                    | PendingCleanupStage::InstitutionTicketCounts,
                ) => T::WeightInfo::cleanup_step(limit),
                Some(PendingCleanupStage::TrackData) => {
                    <T::TrackHandlers as crate::tracks::ProposalTracks<
                        BlockNumberFor<T>,
                        T::AccountId,
                    >>::max_cleanup_chunk_weight(limit)
                }
                Some(PendingCleanupStage::CitizenReferendum) =>
                    <T::TrackHandlers as ProposalTracks<BlockNumberFor<T>, T::AccountId>>::citizen_referendum_cleanup_weight(limit),
                Some(PendingCleanupStage::ProposalObject) => T::WeightInfo::cleanup_object(),
                Some(PendingCleanupStage::FinalCleanup) => T::WeightInfo::cleanup_final(bindings)
                    .saturating_add(<T::TrackHandlers as crate::tracks::ProposalTracks<
                        BlockNumberFor<T>,
                        T::AccountId,
                    >>::max_cleanup_terminal_weight())
                    .saturating_add(Self::proposal_publication_weight())
                    .saturating_add(Self::legacy_archive_cleanup_weight())
                    .saturating_add(Self::institution_cleanup_schedule_weight())
                    .saturating_add(T::DbWeight::get().writes(u64::from(MAX_PROPOSAL_SUBJECT_CIDS) + 1)),
                None => Weight::zero(),
            }
        }

        pub(crate) fn process_pending_cleanup_step(
            proposal_id: u128,
            stage: PendingCleanupStage,
            cleanup_limit: u32,
        ) -> (Option<PendingCleanupStage>, Weight) {
            let db = T::DbWeight::get();
            match stage {
                PendingCleanupStage::AdminSnapshots => {
                    let result = AdminSnapshot::<T>::clear_prefix(proposal_id, cleanup_limit, None);
                    let next = if result.maybe_cursor.is_some() {
                        PendingCleanupStage::AdminSnapshots
                    } else {
                        PendingCleanupStage::VoterSnapshots
                    };
                    (
                        Some(next),
                        db.reads_writes(u64::from(result.loops), u64::from(result.unique)),
                    )
                }
                PendingCleanupStage::VoterSnapshots => {
                    let result = RoleVoters::<T>::clear_prefix(proposal_id, cleanup_limit, None);
                    let next = if result.maybe_cursor.is_some() {
                        PendingCleanupStage::VoterSnapshots
                    } else {
                        PendingCleanupStage::InstitutionTicketCounts
                    };
                    (
                        Some(next),
                        db.reads_writes(u64::from(result.loops), u64::from(result.unique)),
                    )
                }
                PendingCleanupStage::InstitutionTicketCounts => {
                    let result = InstitutionTicketCountSnapshot::<T>::clear_prefix(
                        proposal_id,
                        cleanup_limit,
                        None,
                    );
                    let next = if result.maybe_cursor.is_some() {
                        PendingCleanupStage::InstitutionTicketCounts
                    } else {
                        PendingCleanupStage::TrackData
                    };
                    (
                        Some(next),
                        db.reads_writes(u64::from(result.loops), u64::from(result.unique)),
                    )
                }
                PendingCleanupStage::TrackData => {
                    let Some(proposal) = Proposals::<T>::get(proposal_id) else {
                        return (Some(PendingCleanupStage::ProposalObject), db.reads(1));
                    };
                    let Some((removed, has_remaining)) =
                        <T::TrackHandlers as crate::tracks::ProposalTracks<
                            BlockNumberFor<T>,
                            T::AccountId,
                        >>::cleanup_chunk(proposal.kind, proposal_id, cleanup_limit)
                    else {
                        // 配置缺失时保留任务，但公平 FIFO 仍允许其它提案继续清理。 / The task is retained when the configuration is missing, but the fair FIFO still allows other proposals to continue to clean up.
                        return (Some(PendingCleanupStage::TrackData), db.reads(1));
                    };
                    let next = if has_remaining {
                        PendingCleanupStage::TrackData
                    } else if proposal.kind == PROPOSAL_KIND_JOINT && proposal.stage == STAGE_REFERENDUM {
                        PendingCleanupStage::CitizenReferendum
                    } else {
                        PendingCleanupStage::ProposalObject
                    };
                    let track_weight =
                        <T::TrackHandlers as crate::tracks::ProposalTracks<
                            BlockNumberFor<T>,
                            T::AccountId,
                        >>::cleanup_chunk_weight(proposal.kind, cleanup_limit)
                        .unwrap_or_default();
                    (
                        Some(next),
                        track_weight.saturating_add(
                            db.reads_writes(u64::from(removed) + 1, u64::from(removed)),
                        ),
                    )
                }
                PendingCleanupStage::CitizenReferendum => {
                    let more = <T::TrackHandlers as ProposalTracks<BlockNumberFor<T>, T::AccountId>>::cleanup_citizen_referendum(proposal_id, cleanup_limit);
                    let next = if more == Some(false) {
                        PendingCleanupStage::ProposalObject
                    } else {
                        PendingCleanupStage::CitizenReferendum
                    };
                    let weight = <T::TrackHandlers as ProposalTracks<BlockNumberFor<T>, T::AccountId>>::citizen_referendum_cleanup_weight(cleanup_limit);
                    (Some(next), weight)
                }
                PendingCleanupStage::ProposalObject => {
                    ProposalObject::<T>::remove(proposal_id);
                    ProposalObjectMeta::<T>::remove(proposal_id);
                    (Some(PendingCleanupStage::FinalCleanup), db.writes(2))
                }
                PendingCleanupStage::FinalCleanup => {
                    let publication_weight = Self::proposal_publication_weight();
                    let Some(proposal) = Proposals::<T>::get(proposal_id) else {
                        PendingProposalExecutions::<T>::remove(proposal_id);
                        PendingTerminalFinalizations::<T>::remove(proposal_id);
                        TerminalFinalizationDeadLetters::<T>::remove(proposal_id);
                        AutoFinalizeRetryStates::<T>::remove(proposal_id);
                        AutoFinalizeDeadLetters::<T>::remove(proposal_id);
                        ProposalPublications::<T>::remove(proposal_id);
                        InstitutionCleanupDeadline::<T>::remove(proposal_id);
                        InstitutionCleanupNeedsFullBudget::<T>::remove(proposal_id);
                        return (None, db.reads_writes(1, 7).saturating_add(publication_weight));
                    };
                    let archive_weight = if Self::is_institution_only(proposal_id, &proposal) {
                        if PendingTerminalCleanups::<T>::contains_key(proposal_id) {
                            return (Some(PendingCleanupStage::FinalCleanup), db.reads(3));
                        }
                        let complete = Self::clear_archived_institution_voters(proposal_id, 1);
                        let weight = Self::legacy_archive_cleanup_weight();
                        if !complete {
                            return (Some(PendingCleanupStage::FinalCleanup), weight.saturating_add(db.reads(1)));
                        }
                        weight
                    } else {
                        Weight::zero()
                    };
                    if !<T::TrackHandlers as crate::tracks::ProposalTracks<
                        BlockNumberFor<T>,
                        T::AccountId,
                    >>::cleanup_terminal(proposal.kind, proposal_id)
                    {
                        return (Some(PendingCleanupStage::FinalCleanup), db.reads(1));
                    }
                    let track_weight = <T::TrackHandlers as crate::tracks::ProposalTracks<
                        BlockNumberFor<T>,
                        T::AccountId,
                    >>::cleanup_terminal_weight(proposal.kind)
                    .unwrap_or_default();

                    Self::remove_proposal_records(proposal_id);
                    (None, track_weight.saturating_add(db.reads_writes(2, 20)).saturating_add(publication_weight).saturating_add(archive_weight))
                }
            }
        }
        pub(crate) fn remove_terminal_proposal(proposal_id: u128, kind: u8) -> bool {
            if !<T::TrackHandlers as ProposalTracks<BlockNumberFor<T>, T::AccountId>>::cleanup_terminal(kind, proposal_id) {
                return false;
            }
            Self::remove_proposal_records(proposal_id);
            true
        }

        fn remove_proposal_records(proposal_id: u128) {
            Self::release_internal_proposal_mutexes(proposal_id);
            Self::cleanup_proposal_indexes(proposal_id);
            Proposals::<T>::remove(proposal_id);
            ProposalData::<T>::remove(proposal_id);
            ProposalOwner::<T>::remove(proposal_id);
            ProposalVotePlans::<T>::remove(proposal_id);
            ProposalMeta::<T>::remove(proposal_id);
            ProposalPopulationSnapshots::<T>::remove(proposal_id);
            ProposalPublications::<T>::remove(proposal_id);
            InstitutionCleanupDeadline::<T>::remove(proposal_id);
            InstitutionCleanupNeedsFullBudget::<T>::remove(proposal_id);
            Self::forget_institution_retry_bucket(proposal_id);
            ProposalExecutionRetryStates::<T>::remove(proposal_id);
            PendingProposalExecutions::<T>::remove(proposal_id);
            PendingTerminalFinalizations::<T>::remove(proposal_id);
            TerminalFinalizationDeadLetters::<T>::remove(proposal_id);
            AutoFinalizeRetryStates::<T>::remove(proposal_id);
            AutoFinalizeDeadLetters::<T>::remove(proposal_id);
        }
    }
}
