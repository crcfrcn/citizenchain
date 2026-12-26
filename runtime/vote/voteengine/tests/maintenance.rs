//! 到期队列、执行回滚重试和分块清理预算的行为回归。 / Expiration queue, execution rollback retry and block clearing budget behavior regression testing.
use super::*;
use frame_support::traits::Hooks;

#[test]
fn expiry_bucket_uses_end_plus_one_and_enforces_capacity() {
    ext().execute_with(|| {
        assert_ok!(VoteEngine::schedule_proposal_expiry(1, 10));
        assert_ok!(VoteEngine::schedule_proposal_expiry(2, 10));
        assert_noop!(
            VoteEngine::schedule_proposal_expiry(3, 10),
            Error::<Test>::TooManyProposalsAtExpiry
        );
        assert!(ProposalsByExpiry::<Test>::get(10).is_empty());
        assert_eq!(ProposalsByExpiry::<Test>::get(11).as_slice(), &[1, 2]);
        seed(1, 10);
        seed(2, 10);
        System::set_block_number(10);
        <VoteEngine as Hooks<u64>>::on_initialize(10);
        assert_eq!(Proposals::<Test>::get(1).unwrap().status, STATUS_VOTING);
        System::set_block_number(11);
        <VoteEngine as Hooks<u64>>::on_initialize(11);
        assert_eq!(Proposals::<Test>::get(1).unwrap().status, STATUS_REJECTED);
        assert_eq!(Proposals::<Test>::get(2).unwrap().status, STATUS_REJECTED);
    });
}

#[test]
fn zero_auto_budget_keeps_due_work_pending_until_budget_returns() {
    ext().execute_with(|| {
        seed(1, 1);
        assert_ok!(VoteEngine::schedule_proposal_expiry(1, 1));
        AutoBudget::set(Weight::zero());
        System::set_block_number(2);
        <VoteEngine as Hooks<u64>>::on_initialize(2);
        assert_eq!(Proposals::<Test>::get(1).unwrap().status, STATUS_VOTING);
        AutoBudget::set(Weight::MAX);
        System::set_block_number(3);
        <VoteEngine as Hooks<u64>>::on_initialize(3);
        assert_eq!(Proposals::<Test>::get(1).unwrap().status, STATUS_REJECTED);
    });
}

#[test]
fn failed_execution_rolls_back_effect_and_retries_only_when_due() {
    ext().execute_with(|| {
        seed(1, 10);
        assert_ok!(VoteEngine::set_status_and_emit(1, STATUS_PASSED));
        ExecutionBudget::set(Weight::zero());
        VoteEngine::process_pending_proposal_executions(1, ExecutionBudget::get());
        assert_eq!(CALLBACK_COUNT.with(Cell::get), 0);
        ExecutionBudget::set(Weight::MAX);
        FAIL_CALLBACK.with(|v| v.set(true));
        VoteEngine::process_pending_proposal_executions(1, ExecutionBudget::get());
        let state = PendingProposalExecutions::<Test>::get(1).unwrap();
        assert_eq!(state.attempts, 1);
        assert!(state.next_attempt_at > 1);
        assert_eq!(Proposals::<Test>::get(1).unwrap().status, STATUS_PASSED);
        assert!(sp_io::storage::get(b"test:execution-effect").is_none());
        FAIL_CALLBACK.with(|v| v.set(false));
        VoteEngine::process_pending_proposal_executions(
            state.next_attempt_at - 1,
            ExecutionBudget::get(),
        );
        assert_eq!(CALLBACK_COUNT.with(Cell::get), 1);
        System::set_block_number(state.next_attempt_at);
        VoteEngine::process_pending_proposal_executions(
            state.next_attempt_at,
            ExecutionBudget::get(),
        );
        assert_eq!(CALLBACK_COUNT.with(Cell::get), 2);
        assert_eq!(Proposals::<Test>::get(1).unwrap().status, STATUS_EXECUTED);
        assert!(!PendingProposalExecutions::<Test>::contains_key(1));
        assert_eq!(
            sp_io::storage::get(b"test:execution-effect")
                .unwrap()
                .as_ref(),
            b"written"
        );
    });
}

#[test]
fn delayed_cleanup_waits_for_retention_and_respects_zero_budget() {
    ext().execute_with(|| {
        seed(1, 1);
        let subject = crate::types::AuthorizationSubject::Institution(crate::types::RoleSubject {
            cid_number: b"fixture".to_vec().try_into().unwrap(),
            role_code: b"R".to_vec().try_into().unwrap(),
        });
        assert_ok!(VoteEngine::snapshot_role_voters(1, subject, vec![vec![1], vec![2]]));
        assert_ok!(VoteEngine::register_proposal_data(
            1,
            b"owner",
            vec![1],
            1
        ));
        assert_ok!(VoteEngine::set_status_and_emit(1, STATUS_REJECTED));
        let task = ScheduledCleanups::<Test>::get(0).unwrap();
        assert_eq!(
            task.cleanup_at,
            1 + 90 * u64::from(genesis::pow_const::BLOCKS_PER_DAY)
        );
        cleanup::process_scheduled_cleanups::<Test>(task.cleanup_at - 1, Weight::MAX);
        assert_eq!(ScheduledCleanupHead::<Test>::get(), 0);
        cleanup::process_scheduled_cleanups::<Test>(task.cleanup_at, Weight::zero());
        assert_eq!(ScheduledCleanupHead::<Test>::get(), 0);
        cleanup::process_scheduled_cleanups::<Test>(task.cleanup_at, Weight::MAX);
        assert!(PendingProposalCleanups::<Test>::contains_key(1));
        VoteEngine::process_pending_cleanup_steps(Weight::zero());
        assert!(Proposals::<Test>::contains_key(1));
        for _ in 0..8 {
            VoteEngine::process_pending_cleanup_steps(Weight::MAX);
        }
        assert!(!PendingProposalCleanups::<Test>::contains_key(1));
        assert!(!Proposals::<Test>::contains_key(1));
        assert!(!ProposalOwner::<Test>::contains_key(1));
        assert!(!ProposalData::<Test>::contains_key(1));
        assert_eq!(RoleVoters::<Test>::iter_prefix(1).count(), 0);
    });
}

#[test]
fn queue_sequence_exhaustion_rejects_without_overwriting_existing_work() {
    ext().execute_with(|| {
        ScheduledCleanupTail::<Test>::put(u64::MAX);
        assert_noop!(
            cleanup::schedule_cleanup::<Test>(1, 1),
            Error::<Test>::CleanupQueueSequenceExhausted
        );
        PendingCleanupQueueTail::<Test>::put(u64::MAX);
        assert_noop!(
            cleanup::enqueue_pending_cleanup::<Test>(1),
            Error::<Test>::CleanupQueueSequenceExhausted
        );
    });
}

// 小任务必须在小于满256互斥模型的预算中完成，不能被全局最大模型永久挡住。 / Small tasks must be completed within a budget of less than 256 mutually exclusive models, and cannot be permanently blocked by the global maximum model.
#[test]
fn small_terminal_cleanup_finishes_with_a_small_proof_budget() {
    ext().execute_with(|| {
        seed(1, 1);
        Proposals::<Test>::mutate(1, |proposal| {
            proposal.as_mut().unwrap().status = STATUS_REJECTED
        });
        for index in 1..=2 {
            assert_ok!(VoteEngine::acquire_internal_proposal_mutex(
                1,
                ProposalSubject::PersonalAccount(index),
                InternalProposalMutexKind::Regular
            ));
        }
        PendingProposalCleanups::<Test>::insert(1, PendingCleanupStage::FinalCleanup);
        assert_ok!(cleanup::enqueue_pending_cleanup::<Test>(1));
        VoteEngine::process_pending_cleanup_steps(Weight::zero());
        assert!(Proposals::<Test>::contains_key(1));
        let budget = Weight::from_parts(100_000_000_000, 300_000);
        let used = VoteEngine::process_pending_cleanup_steps(budget);
        assert!(!used.any_gt(budget));
        assert!(!Proposals::<Test>::contains_key(1));
        assert!(ProposalMutexBindings::<Test>::get(1).is_empty());
        assert!(!PendingProposalCleanups::<Test>::contains_key(1));
    });
}

#[test]
fn expiry_backlog_does_not_skip_intermediate_blocks() {
    ext().execute_with(|| {
        for block in 1..=3 {
            for offset in 0..2 {
                let id = u128::from(block * 2 + offset);
                seed(id, block);
                assert_ok!(VoteEngine::schedule_proposal_expiry(id, block));
            }
        }
        AutoBudget::set(Weight::zero());
        System::set_block_number(2);
        <VoteEngine as Hooks<u64>>::on_initialize(2);
        AutoBudget::set(Weight::MAX);
        for now in 3..=6 {
            System::set_block_number(now);
            <VoteEngine as Hooks<u64>>::on_initialize(now);
        }
        for id in 2..8 {
            assert_eq!(Proposals::<Test>::get(id).unwrap().status, STATUS_REJECTED);
        }
    });
}
#[test]
fn maintenance_categories_share_one_budget() {
    ext().execute_with(|| {
        let budget = Weight::from_parts(5_000_000_000_000, 2_000_000);
        AutoBudget::set(budget);
        ExecutionBudget::set(budget);
        CleanupBudget::set(budget);
        for id in 1..=2 {
            seed(id, 1);
            assert_ok!(VoteEngine::schedule_proposal_expiry(id, 1));
        }
        for now in 2..=5 {
            System::set_block_number(now);
            assert!(!<VoteEngine as Hooks<u64>>::on_initialize(now).any_gt(budget));
        }
    });
}

#[test]
fn pending_expiry_rotates_past_future_deadlines() {
    ext().execute_with(|| {
        for id in 10..13 {
            seed(id, 1);
            Proposals::<Test>::mutate(id, |p| p.as_mut().unwrap().status = STATUS_PASSED);
            PendingExecutionRetryExpirations::<Test>::insert(id, 1000);
            ProposalExecutionRetryStates::<Test>::insert(
                id,
                ExecutionRetryState {
                    manual_attempts: 0,
                    first_auto_failed_at: 0,
                    retry_deadline: 1000,
                    last_attempt_at: None,
                },
            );
        }
        let ordered = PendingExecutionRetryExpirations::<Test>::iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        let due = *ordered.last().unwrap();
        PendingExecutionRetryExpirations::<Test>::insert(due, 1);
        ProposalExecutionRetryStates::<Test>::mutate(due, |state| {
            state.as_mut().unwrap().retry_deadline = 1
        });
        for _ in 0..3 {
            VoteEngine::process_pending_execution_retry_expirations(2, Weight::MAX);
        }
        assert_eq!(
            Proposals::<Test>::get(due).unwrap().status,
            STATUS_EXECUTION_FAILED
        );
    });
}

#[test]
fn current_wallet_resolves_frozen_person_after_rebind() {
    ext().execute_with(|| {
        let subject = crate::AuthorizationSubject::Institution(crate::RoleSubject {
            cid_number: b"fixture-cid".to_vec().try_into().unwrap(),
            role_code: b"fixture-role".to_vec().try_into().unwrap(),
        });
        assert_ok!(VoteEngine::snapshot_role_voters(71, subject.clone(), vec![vec![1], vec![2]]));
        let ticket = VoteEngine::resolve_snapshot_voter(71, &subject, &1).unwrap();
        FIRST_PERSON_WALLET.with(|wallet| wallet.set(3));
        assert!(VoteEngine::resolve_snapshot_voter(71, &subject, &1).is_none());
        assert_eq!(VoteEngine::resolve_snapshot_voter(71, &subject, &3), Some(ticket));
    });
}

#[test]
fn role_snapshot_cleanup_advances_directly_to_institution_counts() {
    use codec::{DecodeAll, Encode};
    assert_eq!(PendingCleanupStage::FinalCleanup.encode(), vec![5]);
    assert!(PendingCleanupStage::decode_all(&mut &[6u8][..]).is_err());
    assert_eq!(PendingCleanupStage::CitizenReferendum.encode(), vec![7]);
    ext().execute_with(|| {
        let role_subject = crate::RoleSubject {
            cid_number: b"fixture-cid".to_vec().try_into().unwrap(),
            role_code: b"fixture-role".to_vec().try_into().unwrap(),
        };
        let subject = crate::AuthorizationSubject::Institution(role_subject.clone());
        assert_ok!(VoteEngine::snapshot_role_voters(71, subject, vec![vec![1]]));
        let (next, _) =
            VoteEngine::process_pending_cleanup_step(71, PendingCleanupStage::VoterSnapshots, 2);
        assert_eq!(next, Some(PendingCleanupStage::InstitutionTicketCounts));
        assert!(!RoleVoters::<Test>::contains_key(71, role_subject));
    });
}

#[test]
fn existing_final_cleanup_removes_publication_state_by_proposal_id() {
    ext().execute_with(|| {
        seed(71, 30);
        VoteEngine::begin_institution_publication(71, 30);
        VoteEngine::hand_off_publication_to_referendum(72);
        VoteEngine::begin_institution_publication(73, 32);

        for id in [71, 72] {
            let (next, _) =
                VoteEngine::process_pending_cleanup_step(id, PendingCleanupStage::FinalCleanup, 2);
            assert_eq!(next, None);
            assert!(VoteEngine::proposal_publication(id).is_none());
        }
        assert!(VoteEngine::proposal_publication(73).is_some());
    });
}

fn seed_institution_cleanup(id: u128, status: u8, end: u64) {
    seed(id, end);
    Proposals::<Test>::mutate(id, |proposal| {
        let proposal = proposal.as_mut().unwrap();
        proposal.actor_cid_number = Some(b"institution".to_vec().try_into().unwrap());
        proposal.status = status;
    });
}

#[test]
fn due_institution_proposal_is_erased_atomically_and_uses_no_pending_fifo() {
    use frame_support::{storage::storage_prefix, Blake2_128Concat, StorageHasher};

    ext().execute_with(|| {
        let id = 1;
        seed_institution_cleanup(id, STATUS_VOTING, 10);
        VoteEngine::begin_institution_publication(id, 10);
        assert_ok!(VoteEngine::register_proposal_data(id, b"owner", vec![1], 1));
        assert_ok!(VoteEngine::set_status_and_emit(id, STATUS_REJECTED));
        let due = 10 + 21_600;
        let prefix = storage_prefix(b"RuntimeMigrations", b"VoterSnapshot");
        let archived = [prefix.as_slice(), &Blake2_128Concat::hash(&id.to_le_bytes()), b"role"].concat();
        let old = [prefix.as_slice(), &Blake2_128Concat::hash(&(id as u64).to_le_bytes()), b"role"].concat();
        let other_archive = [prefix.as_slice(), &Blake2_128Concat::hash(&90u128.to_le_bytes()), b"keep"].concat();
        for key in [&archived, &old, &other_archive] { sp_io::storage::set(key, &[1, 2]); }

        VoteEngine::process_institution_cleanups(due - 1, Weight::MAX);
        assert!(Proposals::<Test>::contains_key(id));
        VoteEngine::process_institution_cleanups(due, VoteEngine::compact_institution_cleanup_weight());
        assert!(Proposals::<Test>::contains_key(id), "budget must include index inspection");
        VoteEngine::process_institution_cleanups(due, Weight::MAX);
        assert!(!Proposals::<Test>::contains_key(id));
        assert!(!ProposalData::<Test>::contains_key(id));
        assert!(!ProposalDisplayId::<Test>::contains_key(id));
        assert!(!ProposalsByYear::<Test>::contains_key(2026, id));
        assert!(!ProposalPublications::<Test>::contains_key(id));
        assert!(!InstitutionCleanupDeadline::<Test>::contains_key(id));
        assert_eq!(InstitutionCleanupByExpiry::<Test>::iter().count(), 0);
        assert_eq!(PendingCleanupQueueTail::<Test>::get(), 0);
        assert!(!sp_io::storage::exists(&archived));
        assert!(!sp_io::storage::exists(&old));
        assert!(sp_io::storage::exists(&other_archive));
    });
}

#[test]
fn ordered_cleanup_keeps_other_due_proposals_in_the_index_when_budget_runs_out() {
    ext().execute_with(|| {
        for id in [2, 1] {
            seed_institution_cleanup(id, STATUS_REJECTED, 10);
            VoteEngine::insert_institution_cleanup(id, 12);
        }
        let budget = VoteEngine::compact_institution_cleanup_weight()
            .saturating_add(Weight::from_parts(2_000_000, 20_000))
            .saturating_add(<Test as frame_system::Config>::DbWeight::get().reads_writes(7, 9));
        VoteEngine::process_institution_cleanups(12, budget);
        assert!(!Proposals::<Test>::contains_key(1));
        assert!(Proposals::<Test>::contains_key(2));
        assert_eq!(VoteEngine::institution_cleanup_deadline(2), Some(12));
        VoteEngine::process_institution_cleanups(13, budget);
        assert!(!Proposals::<Test>::contains_key(2));
    });
}

#[test]
fn same_block_deadlines_clear_every_proposal_covered_by_the_budget() {
    ext().execute_with(|| {
        for id in [2, 1] {
            seed_institution_cleanup(id, STATUS_REJECTED, 10);
            VoteEngine::insert_institution_cleanup(id, 12);
        }
        VoteEngine::process_institution_cleanups(11, Weight::MAX);
        assert!(Proposals::<Test>::contains_key(1) && Proposals::<Test>::contains_key(2));
        let budget = VoteEngine::compact_institution_cleanup_weight().saturating_mul(2)
            .saturating_add(Weight::from_parts(6_000_000, 60_000))
            .saturating_add(<Test as frame_system::Config>::DbWeight::get().reads_writes(21, 27));
        assert!(VoteEngine::process_institution_cleanups(12, budget).all_lte(budget));
        assert!(!Proposals::<Test>::contains_key(1) && !Proposals::<Test>::contains_key(2));
        assert_eq!(PendingCleanupQueueTail::<Test>::get(), 0);
        assert_eq!(InstitutionCleanupDeadline::<Test>::iter().count(), 0);
    });
}

#[test]
fn migration_preserves_old_due_heights_and_keeps_civic_or_started_jobs_in_place() {
    ext().execute_with(|| {
        for id in 1..=5 {
            seed_institution_cleanup(id, STATUS_REJECTED, 10);
            ScheduledCleanups::<Test>::insert(id as u64 - 1, ScheduledCleanup {
                cleanup_at: 22 + id as u64, proposal_id: id,
            });
        }
        VoteEngine::hand_off_publication_to_referendum(2);
        PendingProposalCleanups::<Test>::insert(3, PendingCleanupStage::TrackData);
        Proposals::<Test>::mutate(4, |proposal| {
            let proposal = proposal.as_mut().unwrap();
            proposal.kind = PROPOSAL_KIND_LEGISLATION;
            proposal.stage = STAGE_LEG_CONSTITUTION_GUARD;
        });
        Proposals::<Test>::mutate(5, |proposal| proposal.as_mut().unwrap().actor_cid_number = None);
        ScheduledCleanupTail::<Test>::put(5);
        VoteEngine::start_institution_cleanup_migration();
        assert_eq!(InstitutionCleanupMigration::<Test>::get(), Some((0, 5)));
        crate::cleanup::process_scheduled_cleanups::<Test>(50, Weight::MAX);
        assert_eq!(ScheduledCleanupHead::<Test>::get(), 0, "unclassified due jobs wait for migration");
        let db = <Test as frame_system::Config>::DbWeight::get();
        let budget = Weight::from_parts(0, 31_500).saturating_add(db.reads_writes(7, 4));
        VoteEngine::migrate_institution_cleanup(budget);
        assert_eq!(InstitutionCleanupMigration::<Test>::get(), Some((1, 5)));
        assert_eq!(VoteEngine::institution_cleanup_deadline(1), Some(23));
        for _ in 0..4 { VoteEngine::migrate_institution_cleanup(Weight::MAX); }
        assert!(InstitutionCleanupMigration::<Test>::get().is_none());
        VoteEngine::start_institution_cleanup_migration();
        assert!(InstitutionCleanupMigration::<Test>::get().is_none());
        for id in 2..=5 {
            assert!(ScheduledCleanups::<Test>::contains_key(id - 1));
            assert!(VoteEngine::institution_cleanup_deadline(id as u128).is_none());
        }
    });
}

#[test]
fn malformed_institution_index_cannot_consume_existing_civic_cleanup() {
    ext().execute_with(|| {
        let id = 1u128;
        seed_institution_cleanup(id, STATUS_EXECUTED, 10);
        VoteEngine::hand_off_publication_to_referendum(id);
        let date = 25u64;
        ScheduledCleanups::<Test>::insert(0, ScheduledCleanup { cleanup_at: date, proposal_id: id });
        ScheduledCleanupTail::<Test>::put(1);
        VoteEngine::insert_institution_cleanup(id, date);

        VoteEngine::process_institution_cleanups(date, Weight::MAX);
        assert!(Proposals::<Test>::contains_key(id));
        assert!(PendingProposalCleanups::<Test>::get(id).is_none());
        assert_eq!(ScheduledCleanups::<Test>::get(0).unwrap().proposal_id, id);
        assert_eq!(VoteEngine::proposal_publication(id), Some(ProposalPublication::CitizenReferendum));
        assert!(VoteEngine::institution_cleanup_deadline(id).is_none());
    });
}
