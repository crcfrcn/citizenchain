//! 核心数据登记、状态迁移、活跃上限与互斥约束。 / Core data registration, state migration, active upper limit and mutual exclusion constraints.
use super::*;

#[test]
fn proposal_data_is_bound_once_and_rejects_missing_or_oversized_input() {
    ext().execute_with(|| {
        assert_noop!(
            VoteEngine::register_proposal_data(9, b"owner", vec![1], 1),
            Error::<Test>::ProposalNotFound
        );
        seed(1, 10);
        assert_noop!(
            VoteEngine::register_proposal_data(1, b"owner", vec![1; 33], 1),
            DispatchError::Other("ProposalDataTooLarge")
        );
        assert_noop!(
            VoteEngine::register_proposal_data(1, &[b'x'; 33], vec![1], 1),
            DispatchError::Other("ModuleTagTooLarge")
        );
        assert_ok!(VoteEngine::register_proposal_data(
            1,
            b"owner",
            vec![1; 32],
            1
        ));
        assert_eq!(ProposalData::<Test>::get(1).unwrap().len(), 32);
        assert_eq!(ProposalOwner::<Test>::get(1).unwrap().as_slice(), b"owner");
        assert_noop!(
            VoteEngine::register_proposal_data(1, b"other", vec![2], 1),
            Error::<Test>::ProposalDataAlreadyRegistered
        );
    });
}

#[test]
fn voting_end_is_inclusive_and_unknown_proposals_are_rejected() {
    ext().execute_with(|| {
        assert_eq!(
            VoteEngine::ensure_open_proposal(1),
            Err(Error::<Test>::ProposalNotFound.into())
        );
        seed(1, 10);
        System::set_block_number(10);
        assert!(VoteEngine::ensure_open_proposal(1).is_ok());
        System::set_block_number(11);
        assert_eq!(
            VoteEngine::ensure_open_proposal(1),
            Err(Error::<Test>::VoteClosed.into())
        );
    });
}

#[test]
fn terminal_state_cannot_be_reopened_or_executed_again() {
    ext().execute_with(|| {
        seed(1, 10);
        assert_noop!(
            VoteEngine::set_status_and_emit(1, STATUS_EXECUTED),
            Error::<Test>::InvalidProposalStatus
        );
        assert_ok!(VoteEngine::set_status_and_emit(1, STATUS_PASSED));
        assert!(PendingProposalExecutions::<Test>::contains_key(1));
        assert_noop!(
            VoteEngine::set_status_and_emit(1, STATUS_VOTING),
            Error::<Test>::InvalidProposalStatus
        );
        VoteEngine::process_pending_proposal_executions(1, ExecutionBudget::get());
        assert_eq!(Proposals::<Test>::get(1).unwrap().status, STATUS_EXECUTED);
        assert_noop!(
            VoteEngine::set_status_and_emit(1, STATUS_PASSED),
            Error::<Test>::InvalidProposalStatus
        );
        VoteEngine::process_pending_proposal_executions(2, ExecutionBudget::get());
        assert_eq!(CALLBACK_COUNT.with(Cell::get), 1);
    });
}

#[test]
fn announcement_uses_the_later_of_the_vote_window_and_execution() {
    ext().execute_with(|| {
        let retention = crate::cleanup::retention_blocks::<Test>();
        assert_eq!(retention, 21_600);

        for (id, pass_at, execute_at, announcement_start) in [(1, 2, 3, 10), (2, 6, 12, 12)] {
            seed(id, 10);
            Proposals::<Test>::mutate(id, |proposal| {
                proposal.as_mut().unwrap().actor_cid_number = Some(b"institution".to_vec().try_into().unwrap());
            });
            VoteEngine::begin_institution_publication(id, 10);
            System::set_block_number(pass_at);
            assert_ok!(VoteEngine::set_status_and_emit(id, STATUS_PASSED));
            assert_eq!(VoteEngine::proposal_publication(id), Some(ProposalPublication::Institution {
                last_vote_end: 10, announcement_end: None,
            }));
            System::set_block_number(execute_at);
            VoteEngine::process_pending_proposal_executions(execute_at, ExecutionBudget::get());
            assert_eq!(Proposals::<Test>::get(id).unwrap().status, STATUS_EXECUTED);
            assert_eq!(VoteEngine::proposal_publication(id), Some(ProposalPublication::Institution {
                last_vote_end: 10, announcement_end: Some(announcement_start + retention),
            }));
            assert_eq!(VoteEngine::institution_cleanup_deadline(id), Some(announcement_start + retention));
            assert_eq!(ScheduledCleanupTail::<Test>::get(), 0);
            VoteEngine::update_institution_vote_end(id, 20);
            assert_eq!(VoteEngine::proposal_publication(id), Some(ProposalPublication::Institution {
                last_vote_end: 10, announcement_end: Some(announcement_start + retention),
            }));
        }
        assert!(!PendingProposalCleanups::<Test>::contains_key(1));
        assert!(!PendingProposalCleanups::<Test>::contains_key(2));
    });
}

#[test]
fn handoff_stays_with_citizen_referendum_after_a_later_institutional_stage() {
    ext().execute_with(|| {
        let id = 1;
        seed(id, 10);
        VoteEngine::begin_institution_publication(id, 10);
        VoteEngine::hand_off_publication_to_referendum(id);
        Proposals::<Test>::mutate(id, |proposal| {
            let proposal = proposal.as_mut().unwrap();
            proposal.kind = PROPOSAL_KIND_LEGISLATION;
            proposal.stage = STAGE_LEG_CONSTITUTION_GUARD;
        });
        VoteEngine::begin_institution_publication(id, 21);
        VoteEngine::update_institution_vote_end(id, 22);
        VoteEngine::record_institution_announcement(id, 30);
        assert_eq!(VoteEngine::proposal_publication(id), Some(ProposalPublication::CitizenReferendum));
    });
}

#[test]
fn legacy_institution_proposals_get_the_original_deadline_when_they_end() {
    ext().execute_with(|| {
        seed(1, 10);
        Proposals::<Test>::mutate(1, |proposal| {
            proposal.as_mut().unwrap().actor_cid_number =
                Some(b"institution".to_vec().try_into().unwrap());
        });
        VoteEngine::start_institution_cleanup_migration();
        VoteEngine::update_institution_vote_end(1, 30);
        System::set_block_number(12);
        assert_ok!(VoteEngine::set_status_and_emit(1, STATUS_REJECTED));
        let due = 12 + crate::cleanup::retention_blocks::<Test>();
        assert!(VoteEngine::proposal_publication(1).is_none());
        assert_eq!(VoteEngine::institution_cleanup_deadline(1), Some(due));
        assert_eq!(ScheduledCleanupTail::<Test>::get(), 0);
        VoteEngine::process_institution_cleanups(due - 1, Weight::MAX);
        assert!(Proposals::<Test>::contains_key(1));
        VoteEngine::process_institution_cleanups(due, Weight::MAX);
        assert!(!Proposals::<Test>::contains_key(1));

        VoteEngine::hand_off_publication_to_referendum(2);
        assert_eq!(VoteEngine::proposal_publication(2), Some(ProposalPublication::CitizenReferendum));
    });
}

#[test]
fn active_limit_releases_only_the_removed_proposal() {
    ext().execute_with(|| {
        let subject = ProposalSubject::PersonalAccount(1);
        assert_ok!(limit::try_add_active_proposal::<Test>(subject.clone(), 1));
        assert_ok!(limit::try_add_active_proposal::<Test>(subject.clone(), 2));
        assert_noop!(
            limit::try_add_active_proposal::<Test>(subject.clone(), 3),
            Error::<Test>::ActiveProposalLimitReached
        );
        limit::remove_active_proposal::<Test>(subject.clone(), 1);
        assert_eq!(limit::active_proposal_count::<Test>(subject.clone()), 1);
        assert_ok!(limit::try_add_active_proposal::<Test>(subject, 3));
    });
}

#[test]
fn exclusive_admin_mutex_conflicts_and_releases_exact_owner() {
    ext().execute_with(|| {
        let subject = ProposalSubject::PersonalAccount(1);
        assert_ok!(VoteEngine::acquire_internal_proposal_mutex(
            1,
            subject.clone(),
            InternalProposalMutexKind::Regular
        ));
        assert_noop!(
            VoteEngine::acquire_internal_proposal_mutex(
                2,
                subject.clone(),
                InternalProposalMutexKind::AdminSetMutationExclusive
            ),
            Error::<Test>::RegularInternalProposalActive
        );
        VoteEngine::release_internal_proposal_mutexes(1);
        assert_ok!(VoteEngine::acquire_internal_proposal_mutex(
            2,
            subject.clone(),
            InternalProposalMutexKind::AdminSetMutationExclusive
        ));
        assert_noop!(
            VoteEngine::ensure_admin_set_mutation_lock_owner(subject.clone(), 3),
            Error::<Test>::InternalProposalMutexOwnerMismatch
        );
        assert_noop!(
            VoteEngine::acquire_internal_proposal_mutex(
                3,
                subject.clone(),
                InternalProposalMutexKind::Regular
            ),
            Error::<Test>::AdminSetMutationProposalActive
        );
        assert_ok!(VoteEngine::ensure_admin_set_mutation_lock_owner(
            subject.clone(),
            2
        ));
        VoteEngine::release_internal_proposal_mutexes(2);
        assert!(InternalProposalMutexes::<Test>::get(subject).is_none());
    });
}

// 原cfg(test)专属辅助随测试移出src，保持唯一实现和原行为。 / The original cfg (test) exclusive auxiliary is moved out of src with the test to maintain the unique implementation and original behavior.
use frame_support::{ensure, BoundedVec};
use frame_system::pallet_prelude::BlockNumberFor;
impl<T: Config> crate::Pallet<T> {
    /// 存储提案业务数据（供 voteengine crate 内部测试与统一登记流程使用）。 / Store proposal business data (for voteengine crate internal testing and unified registration process).
    #[cfg(test)]
    pub fn store_proposal_data(proposal_id: u128, data: sp_std::vec::Vec<u8>) -> DispatchResult {
        let bounded: BoundedVec<u8, T::MaxProposalDataLen> = data
            .try_into()
            .map_err(|_| DispatchError::Other("ProposalDataTooLarge"))?;
        ProposalData::<T>::insert(proposal_id, bounded);
        Ok(())
    }

    /// 删除提案对象层数据与元数据。 / Delete the data and metadata of the object layer of the proposal.
    #[cfg(test)]
    pub fn remove_proposal_object(proposal_id: u128) {
        ProposalObject::<T>::remove(proposal_id);
        ProposalObjectMeta::<T>::remove(proposal_id);
    }

    /// 存储提案辅助元数据(创建时间)。 / Store proposal auxiliary metadata (creation time).
    #[cfg(test)]
    pub fn store_proposal_meta(proposal_id: u128, created_at: BlockNumberFor<T>) {
        ProposalMeta::<T>::insert(
            proposal_id,
            ProposalMetadata {
                created_at,
                passed_at: None,
            },
        );
    }

    /// 标记提案通过时间。 / Mark the approval time of the proposal.
    #[cfg(test)]
    pub fn set_proposal_passed(proposal_id: u128, block: BlockNumberFor<T>) {
        Self::mark_proposal_passed_at(proposal_id, block);
    }

    /// 回调专用执行结果写入。 / Write the dedicated execution result of the callback.
    ///
    /// 仅供单测验证回调作用域保护；生产业务回调应直接返回 / Only for single test verification callback scope protection; production business callback should be returned directly
    /// `ProposalExecutionOutcome`，由异步执行队列统一收口状态、事件和清理。 / `ProposalExecutionOutcome`, the asynchronous execution queue unifies the closing status, events and cleaning.
    #[cfg(test)]
    pub fn set_callback_execution_result(proposal_id: u128, final_status: u8) -> DispatchResult {
        ensure!(
            CallbackExecutionScopes::<T>::contains_key(proposal_id),
            Error::<T>::InvalidProposalStatus
        );
        ensure!(
            matches!(final_status, STATUS_EXECUTED | STATUS_EXECUTION_FAILED),
            Error::<T>::InvalidProposalStatus
        );
        Proposals::<T>::try_mutate(proposal_id, |maybe| {
            let proposal = maybe.as_mut().ok_or(Error::<T>::ProposalNotFound)?;
            Self::ensure_valid_status_transition(proposal.status, final_status)?;
            proposal.status = final_status;
            Ok(())
        })
    }
}

#[test]
fn institution_terminal_removes_the_actual_shifted_execution_retry_bucket() {
    ext().execute_with(|| {
        let id = 1u128;
        seed(id, 10);
        Proposals::<Test>::mutate(id, |maybe| {
            let proposal = maybe.as_mut().unwrap();
            proposal.actor_cid_number = Some(b"institution".to_vec().try_into().unwrap());
            proposal.status = STATUS_PASSED;
        });
        VoteEngine::begin_institution_publication(id, 10);
        assert_ok!(VoteEngine::queue_execution_retry_deadline(id, 13));
        assert_ok!(VoteEngine::queue_execution_retry_deadline(2, 13));
        assert_eq!(InstitutionCleanupRetryBucket::<Test>::get(id), Some(13));
        assert_ok!(VoteEngine::set_status_and_emit(id, STATUS_EXECUTION_FAILED));
        assert_eq!(ExecutionRetryDeadlines::<Test>::get(13), vec![2]);
        assert!(InstitutionCleanupRetryBucket::<Test>::get(id).is_none());
        assert_eq!(VoteEngine::institution_cleanup_deadline(id), Some(21_610));
    });
}
