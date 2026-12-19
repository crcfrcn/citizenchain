//! 活跃提案配额及同主体互斥。 / Active proposal limits and subject-level mutual exclusion.

pub mod limit {
    //! 按提案主体统一限制活跃提案数量，释放终态占用。 / Limit the number of active proposals according to the subject of the proposal, and release the final occupation.

    use crate::pallet::{self, Config, Error};
    use crate::ProposalSubject;
    use frame_support::pallet_prelude::*;

    /// 尝试为主体新增一个活跃提案。 / Try to add an active proposal to the subject.
    /// 成功返回 Ok(())，达到上限返回 Err。 / Successfully return Ok(()), and return Err when the upper limit is reached.
    pub fn try_add_active_proposal<T: Config>(
        subject: ProposalSubject<T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        pallet::ActiveProposalsBySubject::<T>::try_mutate(subject, |ids| {
            ensure!(
                (ids.len() as u32) < T::MaxActiveProposals::get(),
                Error::<T>::ActiveProposalLimitReached
            );
            ids.try_push(proposal_id)
                .map_err(|_| Error::<T>::ActiveProposalLimitReached)?;
            Ok(())
        })
    }

    /// 尝试为多个主体新增同一个活跃提案。 / Try to add the same active proposal to multiple subjects.
    ///
    /// 多机构提案会关联多个 CID,在创建事务中逐个写入; / Multi-institutional proposals will be associated with multiple CIDs and written one by one in the creation transaction;
    /// 任一主体达到上限时事务回滚,不会留下部分写入。 / When any subject reaches the upper limit, the transaction rolls back, leaving no partial writing.
    pub fn try_add_active_proposals<T: Config>(
        subjects: sp_std::vec::Vec<ProposalSubject<T::AccountId>>,
        proposal_id: u128,
    ) -> DispatchResult {
        for subject in subjects {
            try_add_active_proposal::<T>(subject, proposal_id)?;
        }
        Ok(())
    }

    /// 从主体的活跃提案列表中移除指定提案。 / Remove the specified proposal from the list of active proposals of the subject.
    pub fn remove_active_proposal<T: Config>(subject: ProposalSubject<T::AccountId>, proposal_id: u128) {
        pallet::ActiveProposalsBySubject::<T>::mutate(subject, |ids| {
            ids.retain(|&id| id != proposal_id);
        });
    }

    /// 查询主体当前活跃提案数量。 / Check the number of current active proposals of the subject.
    pub fn active_proposal_count<T: Config>(subject: ProposalSubject<T::AccountId>) -> u32 {
        pallet::ActiveProposalsBySubject::<T>::get(subject).len() as u32
    }
}

pub mod mutex {
    //! 管理同主体内部提案与管理员集合变更之间的互斥。 / Management is the mutual exclusion between the internal proposal of the main body and the change of the administrator's collection.

    use frame_support::ensure;
    use frame_support::pallet_prelude::DispatchResult;

    use crate::pallet::{self, Error, InternalProposalMutexes, ProposalMutexBindings};
    use crate::{
        InternalProposalMutexBinding, InternalProposalMutexKind, InternalProposalMutexState,
        ProposalSubject,
    };

    impl<T: pallet::Config> pallet::Pallet<T> {
        pub fn acquire_internal_proposal_mutex(
            proposal_id: u128,
            subject: ProposalSubject<T::AccountId>,
            kind: InternalProposalMutexKind,
        ) -> DispatchResult {
            InternalProposalMutexes::<T>::try_mutate_exists(
                subject.clone(),
                |maybe| -> DispatchResult {
                    let state = maybe.get_or_insert_with(InternalProposalMutexState::default);
                    match kind {
                        InternalProposalMutexKind::Regular => {
                            ensure!(
                                state.admin_set_mutation_proposal.is_none(),
                                Error::<T>::AdminSetMutationProposalActive
                            );
                            state.regular_active_count = state
                                .regular_active_count
                                .checked_add(1)
                                .ok_or(Error::<T>::InternalProposalMutexOverflow)?;
                        }
                        InternalProposalMutexKind::AdminSetMutationExclusive => {
                            ensure!(
                                state.admin_set_mutation_proposal.is_none(),
                                Error::<T>::AdminSetMutationProposalActive
                            );
                            ensure!(
                                state.regular_active_count == 0,
                                Error::<T>::RegularInternalProposalActive
                            );
                            state.admin_set_mutation_proposal = Some(proposal_id);
                        }
                    }
                    Ok(())
                },
            )?;

            ProposalMutexBindings::<T>::try_mutate(proposal_id, |bindings| {
                bindings
                    .try_push(InternalProposalMutexBinding { subject, kind })
                    .map_err(|_| Error::<T>::TooManyInternalProposalMutexBindings)?;
                Ok(())
            })
        }

        pub fn release_internal_proposal_mutexes(proposal_id: u128) {
            let bindings = ProposalMutexBindings::<T>::take(proposal_id);
            for binding in bindings {
                InternalProposalMutexes::<T>::mutate_exists(binding.subject, |maybe| {
                    let Some(state) = maybe.as_mut() else {
                        return;
                    };
                    match binding.kind {
                        InternalProposalMutexKind::Regular => {
                            state.regular_active_count = state.regular_active_count.saturating_sub(1);
                        }
                        InternalProposalMutexKind::AdminSetMutationExclusive => {
                            if state.admin_set_mutation_proposal == Some(proposal_id) {
                                state.admin_set_mutation_proposal = None;
                            }
                        }
                    }
                    if state.is_empty() {
                        *maybe = None;
                    }
                });
            }
        }

        pub fn ensure_admin_set_mutation_lock_owner(
            subject: ProposalSubject<T::AccountId>,
            proposal_id: u128,
        ) -> DispatchResult {
            let state = InternalProposalMutexes::<T>::get(subject)
                .ok_or(Error::<T>::InternalProposalMutexOwnerMismatch)?;
            ensure!(
                state.admin_set_mutation_proposal == Some(proposal_id),
                Error::<T>::InternalProposalMutexOwnerMismatch
            );
            Ok(())
        }
    }
}
