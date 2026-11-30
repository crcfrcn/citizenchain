//! 推进立法终局阶段，将结果按所属模块交给唯一业务执行者。 / Promote the final stage of legislation, and hand over the results to the sole business executor according to the module to which they belong.

pub(crate) const fn approved_status() -> u8 {
    engingcore::STATUS_PASSED
}
use crate::*;

impl<T: Config> Pallet<T> {
    /// 通用阶段切换:写新 stage + 重置计时窗口 + 重排到期桶(签署/会签阶段共用)。 / General stage switching: write a new stage + reset the timing window + re-arrange the due bucket (signing/signing stage shared).
    pub(crate) fn transition_stage(proposal_id: u128, new_stage: u8) -> DispatchResult {
        let now = <frame_system::Pallet<T>>::block_number();
        let end = now.saturating_add(Self::stage_duration());
        with_transaction(|| {
            let old_end = match Proposals::<T>::try_mutate(
                proposal_id,
                |maybe| -> Result<frame_system::pallet_prelude::BlockNumberFor<T>, DispatchError> {
                    let p = maybe
                        .as_mut()
                        .ok_or(engingcore::Error::<T>::ProposalNotFound)?;
                    let old = p.end;
                    p.stage = new_stage;
                    p.start = now;
                    p.end = end;
                    Ok(old)
                },
            ) {
                Ok(v) => v,
                Err(err) => return TransactionOutcome::Rollback(Err(err)),
            };
            let old_expiry = old_end.saturating_add(One::one());
            ProposalsByExpiry::<T>::mutate(old_expiry, |ids| ids.retain(|&i| i != proposal_id));
            if let Err(err) = <engingcore::Pallet<T>>::schedule_proposal_expiry(proposal_id, end)
            {
                return TransactionOutcome::Rollback(Err(err));
            }
            TransactionOutcome::Commit(Ok(()))
        })
    }

    /// 非特别案内部全过 → 进入行政签署阶段(市长/省长/总统)。 / Non-special cases are all passed → enter the administrative signing stage (mayor/governor/president).
    pub(crate) fn advance_to_sign(proposal_id: u128) -> DispatchResult {
        Self::transition_stage(proposal_id, STAGE_LEG_SIGN)?;
        <engingcore::Pallet<T>>::release_internal_proposal_mutexes(proposal_id);
        Self::deposit_event(pallet::Event::<T>::LegislationAdvancedToSign { proposal_id });
        Ok(())
    }

    /// 行政首长否决/超时(省行政区/国家) → 退回立法院三人会签阶段。 / Chief Executive veto/timeout (provincial administrative district/country) → Return to the stage of signing three people in the Legislative Yuan.
    pub(crate) fn advance_to_override(proposal_id: u128) -> DispatchResult {
        pallet::LegOverrideSigns::<T>::remove(proposal_id);
        Self::transition_stage(proposal_id, STAGE_LEG_OVERRIDE)?;
        Self::deposit_event(pallet::Event::<T>::LegislationAdvancedToOverride { proposal_id });
        Ok(())
    }
}
