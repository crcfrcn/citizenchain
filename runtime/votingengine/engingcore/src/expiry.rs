//! 提案到期索引、自动终结、有限退避和 dead-letter。 / Proposal expiration index, automatic termination, limited withdrawal and dead-letter.

use crate::pallet::*;
use crate::weights::WeightInfo;
use crate::*;
use frame_support::{ensure, pallet_prelude::*, traits::Get, weights::Weight};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::{
    traits::{One, SaturatedConversion, Saturating},
    DispatchError,
};
use sp_std::vec::Vec;

impl<T: Config> Pallet<T> {
    /// 按提案 kind/stage 查询 Track 的超时成本；配置缺失时返回零，dispatch / Query the timeout cost of Track by proposal kind/stage; return zero when the configuration is missing, dispatch
    /// 随后仍会以 `InvalidProposalStage` 失败，不会伪造成功。 / Then it will still fail with `InvalidProposalStage` and will not be forged successfully.
    pub fn track_timeout_weight(proposal_id: u128) -> Weight {
        let Some(proposal) = Proposals::<T>::get(proposal_id) else {
            return Weight::zero();
        };
        <T::TrackHandlers as crate::tracks::ProposalTracks<
            BlockNumberFor<T>,
            T::AccountId,
        >>::timeout_weight(proposal.kind, proposal.stage)
        .unwrap_or_default()
    }

    /// 把业务模块传入的机构 CID 列表转为链上有界主体集合。 / Convert the institutional CID list input from the business module into a set of bounded subjects on the chain.
    ///
    /// CID 是机构类提案归属唯一真源;机构码和账户都不能替代 CID。 / CID is the sole authoritative ownership identifier for institution proposals; neither an institution code nor an account can replace it.
    /// 个人多签没有 CID,调用方应传空列表。 / If there is no CID for personal multiple signatures, the caller should pass an empty list.
    pub fn bound_subject_cid_numbers(
        subject_cid_numbers: Vec<Vec<u8>>,
    ) -> Result<ProposalSubjectCidNumbers, DispatchError> {
        let mut out = ProposalSubjectCidNumbers::default();
        for raw in subject_cid_numbers {
            ensure!(!raw.is_empty(), Error::<T>::InvalidInstitution);
            let cid: CidNumber = raw.try_into().map_err(|_| Error::<T>::InvalidInstitution)?;
            if !out.iter().any(|existing| existing == &cid) {
                out.try_push(cid)
                    .map_err(|_| Error::<T>::InvalidInstitution)?;
            }
        }
        Ok(out)
    }
    // sub-pallet 调用的事件 emit helper(do_X 搬到 sub-pallet 后, / The event called sub-pallet emit helper(do_X after moving to sub-pallet,
    // 仍需要发 engingcore 自己的 lifecycle event) / Still need to send engingcore's own lifecycle event)
    pub fn emit_proposal_created(proposal_id: u128, kind: u8, stage: u8, end: BlockNumberFor<T>) {
        Self::deposit_event(Event::<T>::ProposalCreated {
            proposal_id,
            kind,
            stage,
            end,
        });
    }

    pub fn emit_proposal_advanced_to_referendum(
        proposal_id: u128,
        referendum_end: BlockNumberFor<T>,
        eligible_total: u64,
    ) {
        Self::deposit_event(Event::<T>::ProposalAdvancedToReferendum {
            proposal_id,
            referendum_end,
            eligible_total,
        });
    }

    pub fn schedule_proposal_expiry(proposal_id: u128, end: BlockNumberFor<T>) -> DispatchResult {
        // end 表示“最后一个仍可投票区块”，因此超时结算应在 end+1 触发。 / End means "the last block can still be voted on", so the timeout settlement should be triggered at end+1.
        let expiry = end.saturating_add(One::one());
        ProposalsByExpiry::<T>::try_mutate(expiry, |ids| {
            ids.try_push(proposal_id)
                .map_err(|_| Error::<T>::TooManyProposalsAtExpiry.into())
        })
    }

    /// 继续扫描最早未完成区块，直到追上当前区块；不跳过等待期间的新到期桶。 / Continue to scan the earliest unfinished block until it catches up with the current block; do not skip the new expiration bucket during the waiting period.
    pub(crate) fn process_expiries(now: BlockNumberFor<T>, budget: Weight) -> Weight {
        let mut used = T::WeightInfo::terminal_base();
        let mut cursor = PendingExpiryBucket::<T>::get().unwrap_or(now);
        let mut remaining = T::MaxAutoFinalizePerBlock::get() as usize;
        let mut finished = false;
        for _ in 0..T::MaxAutoFinalizePerBlock::get() {
            if remaining == 0
                || cursor > now
                || used
                    .saturating_add(T::WeightInfo::expiry_bucket())
                    .any_gt(budget)
            {
                break;
            }
            let (processed, has_remaining, weight) = Self::auto_finalize_expiry_bucket(
                cursor,
                now,
                remaining,
                budget.saturating_sub(used),
            );
            used = used.saturating_add(weight);
            remaining = remaining.saturating_sub(processed);
            if has_remaining {
                break;
            }
            if cursor == now {
                finished = true;
                break;
            }
            cursor = cursor.saturating_add(One::one());
        }
        if finished {
            PendingExpiryBucket::<T>::kill();
        } else {
            PendingExpiryBucket::<T>::put(cursor);
        }
        used
    }

    pub(crate) fn auto_finalize_expiry_bucket(
        expiry: BlockNumberFor<T>,
        now: BlockNumberFor<T>,
        max_count: usize,
        max_weight: Weight,
    ) -> (usize, bool, Weight) {
        let db_weight = T::DbWeight::get();
        let mut weight = T::WeightInfo::expiry_bucket();
        let mut proposal_ids = ProposalsByExpiry::<T>::take(expiry);
        if proposal_ids.is_empty() {
            return (0, false, weight);
        }

        let max_items = core::cmp::min(max_count, proposal_ids.len());
        let item_weight = Self::terminal_bound().saturating_add(db_weight.reads_writes(4, 5));
        let mut process_count = 0usize;
        let mut reserved = weight;
        while process_count < max_items {
            let next = reserved.saturating_add(item_weight);
            if next.any_gt(max_weight) {
                break;
            }
            reserved = next;
            process_count = process_count.saturating_add(1);
        }
        for proposal_id in proposal_ids.drain(..process_count) {
            weight = weight.saturating_add(db_weight.reads(1));
            let Some(proposal) = Proposals::<T>::get(proposal_id) else {
                AutoFinalizeRetryStates::<T>::remove(proposal_id);
                AutoFinalizeDeadLetters::<T>::remove(proposal_id);
                continue;
            };
            if proposal.status != STATUS_VOTING || proposal.end >= now {
                AutoFinalizeRetryStates::<T>::remove(proposal_id);
                AutoFinalizeDeadLetters::<T>::remove(proposal_id);
                continue;
            }

            weight = weight.saturating_add(
                <T::TrackHandlers as crate::tracks::ProposalTracks<
                    BlockNumberFor<T>,
                    T::AccountId,
                >>::timeout_weight(proposal.kind, proposal.stage)
                .unwrap_or_default(),
            );

            let finalize_result = <T::TrackHandlers as crate::tracks::ProposalTracks<
                BlockNumberFor<T>,
                T::AccountId,
            >>::finalize_timeout(&proposal, proposal_id)
            .unwrap_or(Err(DispatchError::Other("ProposalTrackNotConfigured")));
            if finalize_result.is_ok() {
                AutoFinalizeRetryStates::<T>::remove(proposal_id);
                AutoFinalizeDeadLetters::<T>::remove(proposal_id);
                weight = weight.saturating_add(db_weight.writes(2));
            } else {
                let mut state = AutoFinalizeRetryStates::<T>::get(proposal_id).unwrap_or(
                    crate::types::PendingExecutionState {
                        attempts: 0,
                        next_attempt_at: now,
                    },
                );
                state.attempts = state.attempts.saturating_add(1);
                let shift = core::cmp::min(u32::from(state.attempts), 6);
                let delay: BlockNumberFor<T> = (1u64 << shift).saturated_into();
                state.next_attempt_at = now.saturating_add(delay);
                let retry_scheduled = u32::from(state.attempts)
                    < T::MaxManualExecutionAttempts::get()
                    && ProposalsByExpiry::<T>::try_mutate(state.next_attempt_at, |ids| {
                        ids.try_push(proposal_id)
                            .map_err(|_| Error::<T>::TooManyProposalsAtExpiry)
                    })
                    .is_ok();
                if retry_scheduled {
                    AutoFinalizeRetryStates::<T>::insert(proposal_id, state);
                    Self::deposit_event(Event::<T>::ProposalAutoFinalizeDeferred {
                        proposal_id,
                        attempts: state.attempts,
                        next_attempt_at: state.next_attempt_at,
                    });
                } else {
                    AutoFinalizeRetryStates::<T>::remove(proposal_id);
                    AutoFinalizeDeadLetters::<T>::insert(proposal_id, state.attempts);
                    Self::deposit_event(Event::<T>::ProposalAutoFinalizeDeadLettered {
                        proposal_id,
                        attempts: state.attempts,
                    });
                }
                weight = weight.saturating_add(db_weight.reads_writes(2, 3));
            }
        }
        let has_remaining = !proposal_ids.is_empty();
        if has_remaining {
            ProposalsByExpiry::<T>::insert(expiry, proposal_ids);
            weight = weight.saturating_add(db_weight.writes(1));
        }

        // 引擎公共调度成本按实际处理条数计入；mode-specific 成本已在每条 / The public scheduling cost of the engine is calculated according to the actual number of processing bars; the mode-specific cost has been in each
        // proposal 分派前按 kind/stage 单独计入。 / The proposal is counted separately according to kind/stage before distribution.
        let finalize_weight =
            T::WeightInfo::finalize_proposal().saturating_mul(process_count as u64);
        weight = weight.saturating_add(finalize_weight);

        (process_count, has_remaining, weight.max(reserved))
    }
}
