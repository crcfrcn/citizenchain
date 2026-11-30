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
