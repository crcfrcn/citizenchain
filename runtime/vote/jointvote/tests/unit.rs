//! 验证联合岗位计划、机构权重一致通过及公投严格多数。 / Verify the unanimous adoption of the joint post plan and institutional weight and the strict majority of the referendum.

use super::*;

#[test]
fn joint_proposal_binds_role_plan_and_never_writes_admin_snapshot() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_joint_proposal();
        assert_eq!(VoteEngine::proposal_publication(proposal_id), Some(voteengine::ProposalPublication::Institution {
            last_vote_end: VoteEngine::proposals(proposal_id).unwrap().end,
            announcement_end: None,
        }));
        let plan = voteengine::ProposalVotePlans::<Test>::get(proposal_id)
            .expect("joint proposal must bind vote plan");
        assert_eq!(plan.voter_subjects.len(), COUNTRY_CB.len() + COUNTRY_CH.len());
        assert_eq!(
            voteengine::RoleVoters::<Test>::iter_prefix(proposal_id).count(),
            COUNTRY_CB.len() + COUNTRY_CH.len()
        );
        assert_eq!(
            voteengine::InstitutionTicketCountSnapshot::<Test>::iter_prefix(proposal_id).count(),
            COUNTRY_CB.len() + COUNTRY_CH.len()
        );
        assert_eq!(
            voteengine::AdminSnapshot::<Test>::iter_prefix(proposal_id).count(),
            0,
            "migrated joint proposals must not write administrator snapshots"
        );
    });
}

#[test]
fn institution_ticket_count_preserves_same_account_id_in_multiple_roles() {
    new_test_ext().execute_with(|| {
        let proposal_id = 77;
        let account = AccountId32::new([77; 32]);
        let second = AccountId32::new([78; 32]);
        let cid_a: voteengine::types::CidNumber =
            nrc_cid_number().try_into().expect("bounded NRC CID");
        let cid_b: voteengine::types::CidNumber = COUNTRY_CB[1]
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("bounded PRC CID");
        let role = |cid: voteengine::types::CidNumber, code: &[u8]| {
            voteengine::types::AuthorizationSubject::Institution(voteengine::types::RoleSubject {
                cid_number: cid,
                role_code: code.to_vec().try_into().expect("bounded test role"),
            })
        };

        let role_a = role(cid_a.clone(), b"ROLE_A");
        let role_b = role(cid_a.clone(), b"ROLE_B");
        let role_c = role(cid_b.clone(), b"ROLE_C");
        assert_ok!(VoteEngine::snapshot_role_voters(
            proposal_id,
            role_a.clone(),
            vec![codec::Encode::encode(&account), codec::Encode::encode(&second)]
        ));
        assert_ok!(VoteEngine::snapshot_role_voters(
            proposal_id,
            role_b.clone(),
            vec![codec::Encode::encode(&account)]
        ));
        assert_ok!(VoteEngine::snapshot_role_voters(
            proposal_id,
            role_c.clone(),
            vec![codec::Encode::encode(&account)]
        ));

        assert_eq!(
            VoteEngine::institution_ticket_count(proposal_id, cid_a),
            Some(3),
            "同一账户在同一机构的两个岗位各保留一张票据"
        );
        assert_eq!(
            VoteEngine::institution_ticket_count(proposal_id, cid_b),
            Some(1)
        );
        assert!(VoteEngine::is_subject_voter_in_snapshot(
            proposal_id,
            role_a,
            &account
        ));
        assert!(VoteEngine::is_subject_voter_in_snapshot(
            proposal_id,
            role_b,
            &account
        ));
        assert!(VoteEngine::is_subject_voter_in_snapshot(
            proposal_id,
            role_c,
            &account
        ));
    });
}

#[test]
fn joint_internal_requires_all_105_weight() {
    assert!(!is_joint_unanimous(JOINT_VOTE_PASS_THRESHOLD - 1));
    assert!(is_joint_unanimous(JOINT_VOTE_PASS_THRESHOLD));
}

#[test]
fn all_105_weight_via_cast_role_vote_passes_and_executes() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_joint_proposal();
        for (code, institution) in all_joint_institutions() {
            finalize_institution(proposal_id, code, institution, true);
        }

        assert_eq!(
            JointTallies::<Test>::get(proposal_id).yes,
            JOINT_VOTE_PASS_THRESHOLD
        );
        assert_eq!(
            VoteEngine::proposals(proposal_id).unwrap().status,
            STATUS_PASSED
        );

        <VoteEngine as Hooks<u64>>::on_initialize(System::block_number());
        assert_eq!(
            VoteEngine::proposals(proposal_id).unwrap().status,
            STATUS_EXECUTED
        );
        let vote_end = VoteEngine::proposals(proposal_id).unwrap().end;
        assert_eq!(VoteEngine::proposal_publication(proposal_id), Some(voteengine::ProposalPublication::Institution {
            last_vote_end: vote_end,
            announcement_end: Some(vote_end + 21_600),
        }));
    });
}

#[test]
fn one_institution_rejection_via_cast_role_vote_enters_referendum() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_joint_proposal();
        let cid_number = COUNTRY_CB[1].cid_number.as_bytes().to_vec();
        finalize_institution(proposal_id, voteengine::PRC, cid_number, false);

        let proposal = VoteEngine::proposals(proposal_id).expect("proposal should exist");
        assert_eq!(VoteEngine::proposal_publication(proposal_id),
            Some(voteengine::ProposalPublication::CitizenReferendum));
        assert_eq!(proposal.stage, STAGE_REFERENDUM);
        assert_eq!(proposal.status, STATUS_VOTING);
    });
}

#[test]
fn joint_referendum_handoff_rolls_back_when_the_public_expiry_bucket_is_full() {
    use voteengine::ProposalTracks;

    new_test_ext().execute_with(|| {
        let id = create_joint_proposal();
        let original = VoteEngine::proposal_publication(id);
        System::set_block_number(System::block_number() + 1);
        let public_expiry = System::block_number() + u64::from(genesis::core_const::VOTING_DURATION_BLOCKS) + 1;
        voteengine::ProposalsByExpiry::<Test>::mutate(public_expiry, |ids| {
            while ids.try_push(999).is_ok() {}
        });
        assert_noop!(
            <<Test as voteengine::Config>::TrackHandlers as ProposalTracks<u64, AccountId32>>::start_referendum(id).unwrap(),
            voteengine::Error::<Test>::TooManyProposalsAtExpiry
        );
        assert_eq!(VoteEngine::proposal_publication(id), original);
        assert_eq!(VoteEngine::proposals(id).unwrap().stage, voteengine::STAGE_JOINT);
    });
}

#[test]
fn joint_internal_timeout_via_public_finalizer_enters_referendum() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_joint_proposal();
        let end = VoteEngine::proposals(proposal_id).unwrap().end;
        System::set_block_number(end + 1);

        assert_ok!(VoteEngine::finalize_proposal(
            RuntimeOrigin::signed(AccountId32::new([250; 32])),
            proposal_id,
        ));

        let proposal = VoteEngine::proposals(proposal_id).expect("proposal should exist");
        assert_eq!(proposal.stage, STAGE_REFERENDUM);
        assert_eq!(proposal.status, STATUS_VOTING);
    });
}

#[test]
fn cast_referendum_extrinsic_uses_frozen_snapshot_and_strict_majority() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_joint_proposal();
        let cid_number = COUNTRY_CB[1].cid_number.as_bytes().to_vec();
        finalize_institution(proposal_id, voteengine::PRC, cid_number, false);

        let voters = referendum_voters();
        assert_ok!(CitizenVote::cast_referendum(
            RuntimeOrigin::signed(voters[0].clone()),
            proposal_id,
            true,
        ));
        assert_eq!(
            VoteEngine::proposals(proposal_id).unwrap().status,
            STATUS_VOTING
        );
        assert_ok!(CitizenVote::cast_referendum(
            RuntimeOrigin::signed(voters[1].clone()),
            proposal_id,
            true,
        ));

        assert_eq!(citizenvote::ReferendumTallies::<Test>::get(proposal_id).yes, 2);
        assert_eq!(
            VoteEngine::proposals(proposal_id).unwrap().status,
            STATUS_PASSED
        );
    });
}

#[test]
fn newly_added_voter_cannot_enter_existing_snapshot() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_joint_proposal();
        let cid_number = COUNTRY_CB[1].cid_number.as_bytes().to_vec();
        finalize_institution(proposal_id, voteengine::PRC, cid_number, false);

        let post_snapshot_account = AccountId32::new([204; 32]);
        assert!(CitizenVote::cast_referendum(
            RuntimeOrigin::signed(post_snapshot_account),
            proposal_id,
            true,
        )
        .is_err());
        let post_snapshot_cid: voteengine::types::CidNumber =
            vec![204; 32].try_into().expect("account fits CID");
        assert!(!citizenvote::ReferendumVotesByCid::<Test>::contains_key(
            proposal_id,
            post_snapshot_cid,
        ));
    });
}

#[test]
fn same_citizen_cid_cannot_vote_twice_after_account_id_replacement() {
    new_test_ext().execute_with(|| {
        let proposal_id = create_joint_proposal();
        let cid_number = COUNTRY_CB[1].cid_number.as_bytes().to_vec();
        finalize_institution(proposal_id, voteengine::PRC, cid_number, false);

        let first_account_id = referendum_voters()[0].clone();
        assert_ok!(CitizenVote::cast_referendum(
            RuntimeOrigin::signed(first_account_id.clone()),
            proposal_id,
            true,
        ));
        assert_noop!(
            CitizenVote::cast_referendum(
                RuntimeOrigin::signed(replacement_account_id()),
                proposal_id,
                false,
            ),
            voteengine::Error::<Test>::AlreadyVoted
        );

        let subject = referendum_subject(&first_account_id).expect("first voter is eligible");
        let ticket = citizenvote::ReferendumVotesByCid::<Test>::get(proposal_id, &subject.cid_number)
            .expect("complete citizen referendum ticket should exist");
        assert_eq!(ticket.voter_subject, subject);
        assert!(ticket.approve);
        assert_eq!(citizenvote::ReferendumTallies::<Test>::get(proposal_id).yes, 1);
        assert_eq!(citizenvote::ReferendumTallies::<Test>::get(proposal_id).no, 0);
    });
}

#[test]
fn joint_vote_checks_person_membership_and_rejects_second_vote() {
    new_test_ext().execute_with(|| {
        let pid = create_joint_proposal();
        let cid: voteengine::CidNumber = nrc_cid_number().try_into().unwrap();
        let role: voteengine::RoleCode = entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER.to_vec().try_into().unwrap();
        let subject = voteengine::RoleSubject { cid_number: cid.clone(), role_code: role.clone() };
        let persons = voteengine::RoleVoters::<Test>::get(pid, &subject).unwrap();
        let wallet = AccountId32::new(persons[1].as_slice().try_into().unwrap());
        assert_ok!(JointVote::cast_role_vote(RuntimeOrigin::signed(wallet.clone()), pid, cid.clone(), role.clone(), true));
        assert_noop!(JointVote::cast_role_vote(RuntimeOrigin::signed(wallet), pid, cid, role, false), voteengine::Error::<Test>::AlreadyVoted);
        assert_eq!(voteengine::RoleVoters::<Test>::get(pid, subject), Some(persons));
    });
}
