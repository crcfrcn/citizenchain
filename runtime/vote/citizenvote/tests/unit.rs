//! 验证普选和互选快照、投票、超时及结果回调和清理。 / Verify general election and mutual election snapshots, voting, timeout and result callback and cleaning.

use super::*;

#[test]
fn population_updates_at_utc_midnight_and_after_identity_changes() {
    use crate::population::PopulationFact;
    use frame_support::weights::Weight;

    new_test_ext().execute_with(|| {
        let cid = candidate(1).cid_number;
        let fact = PopulationFact {
            province: b"43".to_vec().try_into().unwrap(),
            city: b"4301".to_vec().try_into().unwrap(),
            town: b"4301001".to_vec().try_into().unwrap(),
            valid_from: 20260703,
            valid_until: 20260703,
            candidate: true,
        };
        let scope = PopulationScope::Town(fact.province.clone(), fact.city.clone(), fact.town.clone());
        POPULATION_TIME.with(|time| time.set(1_783_036_799));
        POPULATION_FACTS.with(|facts| facts.borrow_mut().push((cid.clone(), fact.clone())));
        assert!(CitizenVote::population_counts(&scope).is_none());
        CitizenVote::maintain_population(Weight::MAX);
        assert_eq!(CitizenVote::population_counts(&scope).unwrap().voters, 0);

        POPULATION_TIME.with(|time| time.set(1_783_036_800));
        assert!(CitizenVote::population_counts(&scope).is_none());
        CitizenVote::maintain_population(Weight::zero());
        assert!(CitizenVote::population_counts(&scope).is_none());
        CitizenVote::maintain_population(Weight::MAX);
        let counts = CitizenVote::population_counts(&scope).unwrap();
        assert_eq!((counts.voters, counts.candidates), (1, 1));

        POPULATION_TIME.with(|time| time.set(1_783_123_200));
        CitizenVote::maintain_population(Weight::MAX);
        let counts = CitizenVote::population_counts(&scope).unwrap();
        assert_eq!((counts.voters, counts.candidates), (0, 0));

        POPULATION_FACTS.with(|facts| {
            facts.borrow_mut()[0].1.valid_until = 20260705;
        });
        CitizenVote::note_identity_changed(&cid);
        CitizenVote::maintain_population(Weight::MAX);
        let counts = CitizenVote::population_counts(&scope).unwrap();
        assert_eq!((counts.voters, counts.candidates), (1, 1));

        POPULATION_FACTS.with(|facts| facts.borrow_mut().clear());
        CitizenVote::note_identity_changed(&cid);
        assert!(CitizenVote::population_counts(&scope).is_none());
        CitizenVote::maintain_population(Weight::MAX);
        let counts = CitizenVote::population_counts(&scope).unwrap();
        assert_eq!((counts.voters, counts.candidates), (0, 0));
        assert!(crate::PopulationTransitions::<Test>::iter_keys().next().is_none());
    });
}

#[test]
fn popular_election_uses_population_snapshot_and_generates_result() {
    new_test_ext().execute_with(|| {
        let candidates = vec![candidate(11), candidate(12)];
        let voters = [account(21), account(22), account(23)];
        let proposal_id = create_popular(candidates.clone());

        // 创建后人口增长不能把新账户塞进既有普选；Popular 不保存全量选民表。 / After creation, population growth cannot stuff new accounts into the existing general election; Popular does not save the full voter list.
        POPULATION_COUNT.with(|count| *count.borrow_mut() = 4);
        assert_noop!(
            CitizenVote::cast_popular_vote(
                RuntimeOrigin::signed(account(24)),
                proposal_id,
                candidates[0].clone()
            ),
            Error::<Test>::VoterNotEligible
        );

        assert_ok!(CitizenVote::cast_popular_vote(
            RuntimeOrigin::signed(voters[0].clone()),
            proposal_id,
            candidates[0].clone()
        ));
        assert_ok!(CitizenVote::cast_popular_vote(
            RuntimeOrigin::signed(voters[1].clone()),
            proposal_id,
            candidates[0].clone()
        ));
        assert_ok!(CitizenVote::cast_popular_vote(
            RuntimeOrigin::signed(voters[2].clone()),
            proposal_id,
            candidates[1].clone()
        ));

        let proposal = voteengine::pallet::Proposals::<Test>::get(proposal_id).unwrap();
        assert_eq!(proposal.status, STATUS_PASSED);
        assert_eq!(
            VoteEngine::population_eligible_total_of(proposal_id),
            Some(3)
        );
        let winners = ElectionResults::<Test>::get(proposal_id).unwrap();
        assert_eq!(winners[0].candidate_subject, candidates[0]);
        assert_eq!(winners[0].votes, 2);
        assert_eq!(
            CitizenVote::on_election_vote_finalized(proposal_id, true),
            Ok(ProposalExecutionOutcome::Executed)
        );
    });
}

#[test]
fn mutual_election_uses_role_assignment_snapshot() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_mutual();
        let admins = target_admins();
        for voter in admins.iter() {
            assert_ok!(CitizenVote::cast_mutual_vote(
                RuntimeOrigin::signed(voter.clone()),
                proposal_id,
                TARGET_ROLE.to_vec().try_into().expect("role fits"),
                candidate(11)
            ));
        }

        let meta = ElectionMetaStore::<Test>::get(proposal_id).unwrap();
        assert_eq!(meta.mode, ElectionMode::Mutual);
        assert_eq!(meta.actor_cid_number, institution_cid_number());
        assert_eq!(meta.role_code, elected_role_code());
        assert_eq!(
            voteengine::pallet::Proposals::<Test>::get(proposal_id)
                .unwrap()
                .status,
            STATUS_PASSED
        );
    });
}

#[test]
fn creation_rejects_vote_plan_without_mutual_voter_role() {
    new_test_ext().execute_with(|| {
        assert_noop!(
            CitizenVote::do_create_mutual_election(
                organizer_admin(),
                vote_plan(false),
                institution_cid_number(),
                elected_role_code(),
                1,
                10,
                20,
                vec![candidate(11)],
            ),
            Error::<Test>::InvalidVotePlan
        );
    });
}

#[test]
fn popular_creation_rejects_invalid_candidate_subject_and_bad_shape() {
    new_test_ext().execute_with(|| {
        let invalid_subject = voteengine::CitizenSubject {
            cid_number: candidate(12).cid_number,
            // 249 有普通公民/投票身份，但没有竞选身份，不能进入候选人快照。 / 249 Have an ordinary citizen/voting status, but no campaign status, and cannot enter the candidate snapshot.
            account_id: account(249),
        };
        assert_noop!(
            CitizenVote::do_create_popular_election(
                organizer_admin(),
                vote_plan(false),
                institution_cid_number(),
                elected_role_code(),
                1,
                10,
                20,
                PopulationScope::Country,
                vec![candidate(11), invalid_subject]
            ),
            Error::<Test>::CandidateSubjectInvalid
        );
        assert_noop!(
            CitizenVote::do_create_popular_election(
                account(9),
                vote_plan(false),
                institution_cid_number(),
                elected_role_code(),
                1,
                10,
                20,
                PopulationScope::Country,
                vec![candidate(11), candidate(12)]
            ),
            Error::<Test>::NotOrganizerAdmin
        );
    });
}

#[test]
fn popular_creation_rejects_population_data_that_is_not_ready() {
    new_test_ext().execute_with(|| {
        POPULATION_READY.with(|ready| *ready.borrow_mut() = false);
        assert_noop!(
            CitizenVote::do_create_popular_election(
                organizer_admin(),
                vote_plan(false),
                institution_cid_number(),
                elected_role_code(),
                1,
                10,
                20,
                PopulationScope::Country,
                vec![candidate(11), candidate(12)]
            ),
            voteengine::Error::<Test>::PopulationDataNotReady
        );
        assert_eq!(voteengine::Proposals::<Test>::iter().count(), 0);
        assert_eq!(
            voteengine::ProposalPopulationSnapshots::<Test>::iter().count(),
            0
        );
    });
}

#[test]
fn cast_rejects_wrong_voter_candidate_stage_and_duplicate_vote() {
    new_test_ext().execute_with(|| {
        let candidates = vec![candidate(11), candidate(12)];
        let voters = [account(21), account(22), account(23)];
        let proposal_id = create_popular(candidates.clone());
        assert_noop!(
            CitizenVote::cast_popular_vote(
                RuntimeOrigin::signed(account(99)),
                proposal_id,
                candidates[0].clone()
            ),
            Error::<Test>::VoterNotEligible
        );
        assert_noop!(
            CitizenVote::cast_popular_vote(
                RuntimeOrigin::signed(voters[0].clone()),
                proposal_id,
                candidate(99)
            ),
            Error::<Test>::CandidateNotInSnapshot
        );
        assert_noop!(
            CitizenVote::cast_mutual_vote(
                RuntimeOrigin::signed(voters[0].clone()),
                proposal_id,
                TARGET_ROLE.to_vec().try_into().expect("role fits"),
                candidates[0].clone()
            ),
            voteengine::Error::<Test>::InvalidProposalStage
        );
        assert_ok!(CitizenVote::cast_popular_vote(
            RuntimeOrigin::signed(voters[0].clone()),
            proposal_id,
            candidates[0].clone()
        ));
        assert_noop!(
            CitizenVote::cast_popular_vote(
                RuntimeOrigin::signed(voters[0].clone()),
                proposal_id,
                candidates[0].clone()
            ),
            voteengine::Error::<Test>::AlreadyVoted
        );
    });
}

#[test]
fn same_citizen_cid_cannot_vote_twice_after_account_id_replacement() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_popular(vec![candidate(11), candidate(12)]);
        let original_account_id = account(21);
        let replacement_account_id = account(29);
        let voter_subject = test_citizen_subject(&original_account_id);

        assert_ok!(CitizenVote::cast_popular_vote(
            RuntimeOrigin::signed(original_account_id),
            proposal_id,
            candidate(11),
        ));
        let ticket = PopularElectionVotesByCid::<Test>::get(proposal_id, &voter_subject.cid_number)
            .expect("complete popular election ticket is stored");
        assert_eq!(ticket.voter_subject, voter_subject);
        assert_eq!(ticket.candidate_subject, candidate(11));

        assert_noop!(
            CitizenVote::cast_popular_vote(
                RuntimeOrigin::signed(replacement_account_id),
                proposal_id,
                candidate(11),
            ),
            voteengine::Error::<Test>::AlreadyVoted
        );
    });
}

#[test]
fn candidate_snapshot_rejects_duplicate_permanent_cid() {
    new_test_ext().execute_with(|| {
        let duplicate_cid_subject = voteengine::CitizenSubject {
            cid_number: candidate(11).cid_number,
            account_id: account(12),
        };
        assert_noop!(
            CitizenVote::do_create_popular_election(
                organizer_admin(),
                vote_plan(false),
                institution_cid_number(),
                elected_role_code(),
                1,
                10,
                20,
                PopulationScope::Country,
                vec![candidate(11), duplicate_cid_subject],
            ),
            Error::<Test>::DuplicateCandidateCid
        );
    });
}

#[test]
fn same_admin_can_vote_once_for_each_frozen_institution_role() {
    new_test_ext().execute_with(|| {
        let proposal_id = CitizenVote::do_create_mutual_election(
            organizer_admin(),
            multi_role_vote_plan(),
            institution_cid_number(),
            elected_role_code(),
            1,
            10,
            20,
            vec![candidate(11), candidate(12)],
        )
        .expect("multi-role mutual election should be created");
        let voter = target_admins()[0].clone();

        assert_ok!(CitizenVote::cast_mutual_vote(
            RuntimeOrigin::signed(voter.clone()),
            proposal_id,
            TARGET_ROLE.to_vec().try_into().expect("role fits"),
            candidate(11),
        ));
        assert_ok!(CitizenVote::cast_mutual_vote(
            RuntimeOrigin::signed(voter),
            proposal_id,
            SECOND_VOTER_ROLE.to_vec().try_into().expect("role fits"),
            candidate(11),
        ));

        assert_eq!(
            MutualElectionVotesByTicket::<Test>::iter_prefix(proposal_id).count(),
            2
        );
        assert_eq!(
            ElectionCandidateTallies::<Test>::get(proposal_id, candidate(11).cid_number),
            2
        );
    });
}

#[test]
fn timeout_is_rejected_before_expiry_then_finalizes_no_vote_election() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_popular(vec![candidate(11), candidate(12)]);
        let proposal = voteengine::pallet::Proposals::<Test>::get(proposal_id).unwrap();
        assert_noop!(
            CitizenVote::finalize_election_popular_timeout(&proposal, proposal_id),
            voteengine::Error::<Test>::VoteNotExpired
        );
        System::set_block_number(proposal.end + 1);
        assert_ok!(VoteEngine::finalize_proposal(
            RuntimeOrigin::signed(account(99)),
            proposal_id
        ));
        assert_eq!(
            voteengine::pallet::Proposals::<Test>::get(proposal_id)
                .unwrap()
                .status,
            STATUS_REJECTED
        );
    });
}

#[test]
fn election_cleanup_removes_all_track_storage() {
    new_test_ext().execute_with(|| {
        let candidates = vec![candidate(11), candidate(12)];
        let voters = [account(21), account(22), account(23)];
        let proposal_id = create_popular(candidates.clone());
        assert_ok!(CitizenVote::cast_popular_vote(
            RuntimeOrigin::signed(voters[0].clone()),
            proposal_id,
            candidates[0].clone()
        ));

        assert!(
            <CitizenVote as ProposalTrackHandler<u64, AccountId32>>::cleanup_chunk(
                voteengine::PROPOSAL_KIND_ELECTION,
                proposal_id,
                1,
            )
            .is_some()
        );
        let _ = <CitizenVote as ProposalTrackHandler<u64, AccountId32>>::cleanup_chunk(
            voteengine::PROPOSAL_KIND_ELECTION,
            proposal_id,
            8,
        );
        assert_eq!(
            <CitizenVote as ProposalTrackHandler<u64, AccountId32>>::cleanup_terminal(
                voteengine::PROPOSAL_KIND_ELECTION,
                proposal_id,
            ),
            Some(())
        );

        assert!(!ElectionMetaStore::<Test>::contains_key(proposal_id));
        assert!(!ElectionCandidates::<Test>::contains_key(proposal_id));
        assert!(!ElectionResults::<Test>::contains_key(proposal_id));
        assert!(PopularElectionVotesByCid::<Test>::iter_prefix(proposal_id)
            .next()
            .is_none());
        assert!(
            MutualElectionVotesByTicket::<Test>::iter_prefix(proposal_id)
                .next()
                .is_none()
        );
        assert!(ElectionCandidateTallies::<Test>::iter_prefix(proposal_id)
            .next()
            .is_none());
        assert!(!ElectionTallyStore::<Test>::contains_key(proposal_id));
    });
}

#[test]
fn result_callback_fails_closed_for_incomplete_or_foreign_result() {
    new_test_ext().execute_with(|| {
        assert_eq!(
            CitizenVote::on_election_vote_finalized(999, true),
            Ok(ProposalExecutionOutcome::Ignored)
        );
        let proposal_id = create_popular(vec![candidate(11), candidate(12)]);
        assert_eq!(
            CitizenVote::on_election_vote_finalized(proposal_id, true),
            Ok(ProposalExecutionOutcome::FatalFailed)
        );
        assert_eq!(
            CitizenVote::on_election_vote_finalized(proposal_id, false),
            Ok(ProposalExecutionOutcome::Executed)
        );
    });
}

#[test]
fn mutual_election_uses_frozen_person_ticket_once() {
    new_test_ext().execute_with(|| {
        let pid = create_mutual();
        let wallet = target_admins()[0].clone();
        let role: voteengine::RoleCode = TARGET_ROLE.to_vec().try_into().unwrap();
        let subject = voteengine::AuthorizationSubject::Institution(voteengine::RoleSubject {
            cid_number: institution_cid_number(), role_code: role.clone(),
        });
        let expected: voteengine::CidNumber = codec::Encode::encode(&wallet).try_into().unwrap();
        assert_eq!(voteengine::Pallet::<Test>::resolve_snapshot_voter(pid, &subject, &wallet), Some(expected));
        assert_ok!(CitizenVote::cast_mutual_vote(RuntimeOrigin::signed(wallet.clone()), pid, role.clone(), candidate(11)));
        assert_noop!(CitizenVote::cast_mutual_vote(RuntimeOrigin::signed(wallet), pid, role, candidate(12)), voteengine::Error::<Test>::AlreadyVoted);
    });
}

#[test]
fn joint_referendum_uses_strict_majority() {
    use crate::referendum::{referendum_passed, referendum_rejected};
    assert!(!referendum_passed(50, 100));
    assert!(referendum_passed(51, 100));
    assert!(referendum_rejected(50, 100));
    assert!(!referendum_rejected(49, 100));
}

#[test]
fn joint_referendum_fails_closed_without_population() {
    use crate::referendum::{referendum_passed, referendum_rejected};
    assert!(!referendum_passed(1, 0));
    assert!(!referendum_rejected(1, 0));
}

