//! 使用真实 Runtime 区块预算验证两档机构整笔清理。

use super::*;
use codec::Encode;
use frame_support::{
    storage::storage_prefix,
    traits::{Get, Hooks},
    Blake2_128Concat, StorageHasher,
};
use std::time::Instant;
use voteengine as ve;

const DUE: u32 = 21_703;
const SUBJECTS: u32 = ve::MAX_PROPOSAL_SUBJECT_CIDS;
const ATOMIC_TICKETS: u32 = 4_096;
const COMPACT_SUBJECTS: u32 = 96;
const COMPACT_TICKETS: u32 = 1_024;

fn cid(group: u32, number: u32) -> ve::CidNumber {
    let mut bytes = vec![b'C'; genesis::core_const::CID_NUMBER_MAX_BYTES as usize];
    bytes[..4].copy_from_slice(&group.to_le_bytes());
    bytes[4..8].copy_from_slice(&number.to_le_bytes());
    bytes.try_into().unwrap()
}

fn cleanup_fixture(kind: u8, id: u128, subject_count: u32, ticket_count: u32) -> Vec<Vec<u8>> {
    let owner = b"cleanup-benchmark";
    let subjects: ve::ProposalSubjectCidNumbers = (0..subject_count)
        .map(|n| cid(id as u32, n))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let stage = match kind {
        ve::PROPOSAL_KIND_INTERNAL => ve::STAGE_INTERNAL,
        ve::PROPOSAL_KIND_JOINT => ve::STAGE_JOINT,
        ve::PROPOSAL_KIND_LEGISLATION => ve::STAGE_LEG_REPRESENTATIVE,
        _ => unreachable!(),
    };
    ve::Proposals::<Runtime>::insert(
        id,
        ve::Proposal {
            kind,
            stage,
            status: ve::STATUS_EXECUTED,
            internal_code: Some(ve::NRC),
            actor_cid_number: Some(subjects[0].clone()),
            execution_account_id: None,
            subject_cid_numbers: subjects.clone(),
            start: 1,
            end: 7_201,
        },
    );
    ve::ProposalDisplayId::<Runtime>::insert(
        id,
        ve::ProposalDisplayMeta {
            year: 2026,
            seq_in_year: id as u64,
        },
    );
    VoteEngine::register_proposal_data(id, owner, vec![b'd'; 100 * 1024], 1).unwrap();
    let object_bytes: u32 = <Runtime as ve::Config>::MaxProposalObjectLen::get();
    ve::ProposalObject::<Runtime>::insert(
        id,
        frame_support::BoundedVec::<_, <Runtime as ve::Config>::MaxProposalObjectLen>::try_from(
            vec![b'w'; object_bytes as usize],
        )
        .unwrap(),
    );
    ve::ProposalsByExpiry::<Runtime>::insert(
        7_202,
        frame_support::BoundedVec::<_, <Runtime as ve::Config>::MaxProposalsPerExpiry>::try_from(
            (0..<Runtime as ve::Config>::MaxProposalsPerExpiry::get())
                .map(u128::from)
                .collect::<Vec<_>>(),
        )
        .unwrap(),
    );
    if kind == ve::PROPOSAL_KIND_LEGISLATION {
        // 顺序立法由第一院建案，末轮换成另一院的机构码。
        let first_house = genesis::cid::country::country_lf::COUNTRY_LF
            .iter()
            .find(|row| {
                ve::institution_code_from_cid_number(row.cid_number)
                    == Some(genesis::cid::code::NRP)
            })
            .expect("national representative body");
        let first_cid =
            ve::CidNumber::try_from(first_house.cid_number.as_bytes().to_vec()).unwrap();
        ve::ProposalsByCode::<Runtime>::insert(genesis::cid::code::NRP, id, ());
        ve::Proposals::<Runtime>::mutate(id, |value| {
            let proposal = value.as_mut().unwrap();
            proposal.subject_cid_numbers[0] = first_cid;
        });
    }
    let mut roles = Vec::new();
    for (n, institution) in subjects.into_iter().enumerate() {
        let n = n as u32;
        let subject = ve::ProposalSubject::InstitutionCid(institution.clone());
        ve::ActiveProposalsBySubject::<Runtime>::insert(
            &subject,
            frame_support::BoundedVec::<_, <Runtime as ve::Config>::MaxActiveProposals>::try_from(
                vec![id, id + 1],
            )
            .unwrap(),
        );
        VoteEngine::acquire_internal_proposal_mutex(
            id,
            subject.clone(),
            ve::InternalProposalMutexKind::Regular,
        )
        .unwrap();
        let role = ve::RoleSubject {
            cid_number: institution.clone(),
            role_code: vec![b'R'; entitybase::INSTITUTION_ROLE_CODE_MAX_BYTES as usize]
                .try_into()
                .unwrap(),
        };
        let max_voters: u32 = <Runtime as ve::Config>::MaxSnapshotVoters::get();
        let voters =
            frame_support::BoundedVec::<_, <Runtime as ve::Config>::MaxSnapshotVoters>::try_from(
                (0..max_voters).map(|i| cid(1 + n, i)).collect::<Vec<_>>(),
            )
            .unwrap();
        ve::RoleVoters::<Runtime>::insert(id, &role, voters);
        ve::InstitutionTicketCountSnapshot::<Runtime>::insert(id, &institution, max_voters);
        let wallets =
            frame_support::BoundedVec::<_, frame_support::traits::ConstU32<64>>::try_from(
                (0..64u32)
                    .map(|i| {
                        let mut raw = [b'A'; 32];
                        raw[..4].copy_from_slice(&n.to_le_bytes());
                        raw[4..8].copy_from_slice(&i.to_le_bytes());
                        AccountId::new(raw)
                    })
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        ve::AdminSnapshot::<Runtime>::insert(id, subject, wallets);
        if kind == ve::PROPOSAL_KIND_JOINT {
            jointvote::JointVotesByInstitution::<Runtime>::insert(id, &institution, true);
            jointvote::JointInstitutionTallies::<Runtime>::insert(
                id,
                &institution,
                ve::VoteCountU32 { yes: 1, no: 0 },
            );
        }
        roles.push(role);
    }
    let votes = if kind == ve::PROPOSAL_KIND_JOINT {
        ticket_count - 2 * subject_count
    } else {
        ticket_count
    };
    for i in 0..votes {
        let ticket = ve::InstitutionVoteTicket {
            role_subject: roles[i as usize % roles.len()].clone(),
            person_cid: cid(300, i),
        };
        match kind {
            ve::PROPOSAL_KIND_INTERNAL => internalvote::InternalVotesByTicket::<Runtime>::insert(
                id,
                internalvote::InternalVoteTicket::Institution(ticket),
                true,
            ),
            ve::PROPOSAL_KIND_JOINT => {
                jointvote::JointVotesByTicket::<Runtime>::insert(id, ticket, true)
            }
            ve::PROPOSAL_KIND_LEGISLATION => {
                legislatevote::RepresentativeVotesByTicket::<Runtime>::insert(
                    id,
                    (i % 2, ticket),
                    true,
                )
            }
            _ => unreachable!(),
        }
    }
    let prefix = storage_prefix(b"RuntimeMigrations", b"VoterSnapshot");
    let mut archive = Vec::new();
    for id_bytes in [
        id.to_le_bytes().to_vec(),
        (id as u64).to_le_bytes().to_vec(),
    ] {
        for index in 0..4u8 {
            let key = [
                prefix.as_slice(),
                &Blake2_128Concat::hash(&id_bytes),
                &[index],
            ]
            .concat();
            // Archived values cannot exceed the legacy per-role wallet snapshot bound.
            let mut value =
                vec![b'v'; 32 * <Runtime as ve::Config>::MaxSnapshotVoters::get() as usize];
            value[0] = index;
            value[1] = id_bytes.len() as u8;
            sp_io::storage::set(&key, &value);
            archive.push(key);
        }
    }

    ve::ProposalPublications::<Runtime>::insert(
        id,
        ve::ProposalPublication::Institution {
            last_vote_end: 7_201,
            announcement_end: Some(DUE),
        },
    );
    ve::InstitutionCleanupDeadline::<Runtime>::insert(id, DUE);
    let mut key = [0; 24];
    key[..8].copy_from_slice(&u64::from(DUE).to_be_bytes());
    key[8..].copy_from_slice(&id.to_be_bytes());
    ve::InstitutionCleanupByExpiry::<Runtime>::insert(key, ());
    archive
}

#[test]
fn maximum_institution_cleanup_benchmark_fits_maintenance_budget() {
    for kind in [
        ve::PROPOSAL_KIND_INTERNAL,
        ve::PROPOSAL_KIND_JOINT,
        ve::PROPOSAL_KIND_LEGISLATION,
    ] {
        let mut ext = new_test_ext();
        let archive = ext.execute_with(|| {
            System::set_block_number(DUE);
            cleanup_fixture(kind, 0, SUBJECTS, ATOMIC_TICKETS)
        });
        ext.commit_all().unwrap();
        let budget = <Runtime as ve::Config>::MaxCleanupWeightPerBlock::get();
        let declared = VoteEngine::atomic_institution_cleanup_weight();
        let start = Instant::now();
        let (used, proof) =
            ext.execute_and_prove(|| <VoteEngine as Hooks<u32>>::on_initialize(DUE));
        let elapsed = start.elapsed();
        let proof_bytes = proof.encoded_size() as u64;

        println!(
            "institution cleanup kind={kind} native_us={} trie_proof_bytes={} reserved={used:?} budget={budget:?}",
            elapsed.as_micros(), proof_bytes,
        );
        assert!(used.all_lte(budget), "{used:?} exceeds {budget:?}");
        assert!(declared.all_lte(used));
        assert!(
            proof_bytes <= used.proof_size(),
            "proof {proof_bytes} exceeds {used:?}"
        );
        assert!(elapsed.as_nanos() * 1_000 <= u128::from(used.ref_time()));
        ext.execute_with(|| {
            let id = 0u128;
            assert!(
                !ve::Proposals::<Runtime>::contains_key(id),
                "kind {kind} must finish atomically"
            );
            assert!(!ve::ProposalObject::<Runtime>::contains_key(id));
            assert_eq!(ve::RoleVoters::<Runtime>::iter_prefix(id).count(), 0);
            assert_eq!(ve::AdminSnapshot::<Runtime>::iter_prefix(id).count(), 0);
            assert_eq!(
                ve::InstitutionTicketCountSnapshot::<Runtime>::iter_prefix(id).count(),
                0
            );
            assert_eq!(
                internalvote::InternalVotesByTicket::<Runtime>::iter_prefix(id).count(),
                0
            );
            assert_eq!(
                jointvote::JointVotesByTicket::<Runtime>::iter_prefix(id).count(),
                0
            );
            assert_eq!(
                jointvote::JointVotesByInstitution::<Runtime>::iter_prefix(id).count(),
                0
            );
            assert_eq!(
                jointvote::JointInstitutionTallies::<Runtime>::iter_prefix(id).count(),
                0
            );
            assert_eq!(
                legislatevote::RepresentativeVotesByTicket::<Runtime>::iter_prefix(id).count(),
                0
            );
            assert!(archive.iter().all(|key| !sp_io::storage::exists(key)));
            assert_eq!(
                ve::ProposalsByExpiry::<Runtime>::get(7_202).first(),
                Some(&1)
            );
            assert_eq!(ve::PendingCleanupQueueTail::<Runtime>::get(), 0);
            assert!(!ve::InstitutionCleanupDeadline::<Runtime>::contains_key(id));
            assert!(!ve::ProposalsByCode::<Runtime>::contains_key(
                genesis::cid::code::NRP,
                id
            ));
        });
    }
}

#[test]
fn compact_institution_cleanup_benchmark_clears_two_proposals_in_production_budget() {
    let mut ext = new_test_ext();
    let archive = ext.execute_with(|| {
        System::set_block_number(DUE);
        let mut archive = cleanup_fixture(ve::PROPOSAL_KIND_INTERNAL, 0, COMPACT_SUBJECTS, COMPACT_TICKETS);
        archive.extend(cleanup_fixture(ve::PROPOSAL_KIND_JOINT, 1, COMPACT_SUBJECTS, COMPACT_TICKETS));
        archive
    });
    ext.commit_all().unwrap();
    let budget = <Runtime as ve::Config>::MaxCleanupWeightPerBlock::get();
    let compact = VoteEngine::compact_institution_cleanup_weight();
    let full = VoteEngine::atomic_institution_cleanup_weight();
    let start = Instant::now();
    let (used, proof) = ext.execute_and_prove(|| <VoteEngine as Hooks<u32>>::on_initialize(DUE));
    let elapsed = start.elapsed();
    let proof_bytes = proof.encoded_size() as u64;
    println!(
        "institution compact cleanup count=2 native_us={} trie_proof_bytes={proof_bytes} reserved={used:?} budget={budget:?}",
        elapsed.as_micros(),
    );
    assert!(full.saturating_mul(2).any_gt(budget));
    assert!(compact.saturating_mul(2).all_lte(used));
    assert!(used.all_lte(budget));
    assert!(proof_bytes <= used.proof_size());
    assert!(elapsed.as_nanos() * 1_000 <= u128::from(used.ref_time()));
    ext.execute_with(|| {
        for id in [0u128, 1] {
            assert!(!ve::Proposals::<Runtime>::contains_key(id));
            assert!(!ve::ProposalObject::<Runtime>::contains_key(id));
            assert!(!ve::InstitutionCleanupDeadline::<Runtime>::contains_key(id));
            assert!(!ve::InstitutionCleanupNeedsFullBudget::<Runtime>::contains_key(id));
            assert_eq!(ve::RoleVoters::<Runtime>::iter_prefix(id).count(), 0);
            assert_eq!(internalvote::InternalVotesByTicket::<Runtime>::iter_prefix(id).count(), 0);
            assert_eq!(jointvote::JointVotesByTicket::<Runtime>::iter_prefix(id).count(), 0);
            assert_eq!(jointvote::JointVotesByInstitution::<Runtime>::iter_prefix(id).count(), 0);
        }
        assert!(archive.iter().all(|key| !sp_io::storage::exists(key)));
        assert_eq!(ve::PendingCleanupQueueTail::<Runtime>::get(), 0);
        assert_eq!(ve::InstitutionCleanupByExpiry::<Runtime>::iter().count(), 0);
    });
}

#[test]
fn compact_overflow_rolls_back_then_clears_with_full_budget() {
    let mut ext = new_test_ext();
    let archive = ext.execute_with(|| {
        cleanup_fixture(ve::PROPOSAL_KIND_LEGISLATION, 0, COMPACT_SUBJECTS, COMPACT_TICKETS + 1)
    });
    ext.commit_all().unwrap();
    ext.execute_with(|| {
        let id = 0u128;
        let budget = <Runtime as ve::Config>::MaxCleanupWeightPerBlock::get();
        assert!(VoteEngine::process_institution_cleanups(DUE, budget).all_lte(budget));
        assert!(ve::InstitutionCleanupNeedsFullBudget::<Runtime>::contains_key(id));
        assert_eq!(ve::InstitutionCleanupDeadline::<Runtime>::get(id), Some(DUE));
        assert!(ve::Proposals::<Runtime>::contains_key(id));
        assert!(ve::ProposalObject::<Runtime>::contains_key(id));
        assert_eq!(ve::RoleVoters::<Runtime>::iter_prefix(id).count(), COMPACT_SUBJECTS as usize);
        assert_eq!(legislatevote::RepresentativeVotesByTicket::<Runtime>::iter_prefix(id).count(), (COMPACT_TICKETS + 1) as usize);
        assert!(archive.iter().all(|key| sp_io::storage::exists(key)));
        assert_eq!(ve::PendingCleanupQueueTail::<Runtime>::get(), 0);

        assert!(VoteEngine::process_institution_cleanups(DUE + 1, budget).all_lte(budget));
        assert!(!ve::Proposals::<Runtime>::contains_key(id));
        assert!(!ve::InstitutionCleanupNeedsFullBudget::<Runtime>::contains_key(id));
        assert!(archive.iter().all(|key| !sp_io::storage::exists(key)));
        assert_eq!(ve::PendingCleanupQueueTail::<Runtime>::get(), 0);
    });
}

#[test]
fn above_atomic_ticket_limit_preserves_the_whole_proposal_for_legacy_cleanup() {
    let mut ext = new_test_ext();
    let archive = ext.execute_with(|| cleanup_fixture(ve::PROPOSAL_KIND_INTERNAL, 0, SUBJECTS, ATOMIC_TICKETS));
    ext.execute_with(|| {
        internalvote::InternalVotesByTicket::<Runtime>::insert(
            0u128,
            internalvote::InternalVoteTicket::Institution(ve::InstitutionVoteTicket {
                role_subject: ve::RoleSubject {
                    cid_number: cid(0, 0),
                    role_code: b"extra".to_vec().try_into().unwrap(),
                },
                person_cid: cid(301, 0),
            }),
            true,
        );
    });
    ext.commit_all().unwrap();
    ext.execute_with(|| {
        let budget = <Runtime as ve::Config>::MaxCleanupWeightPerBlock::get();
        assert!(VoteEngine::process_institution_cleanups(DUE, budget).all_lte(budget));
        assert!(ve::Proposals::<Runtime>::contains_key(0u128));
        assert!(ve::ProposalObject::<Runtime>::contains_key(0u128));
        assert_eq!(
            internalvote::InternalVotesByTicket::<Runtime>::iter_prefix(0u128).count(),
            (ATOMIC_TICKETS + 1) as usize
        );
        assert_eq!(
            ve::RoleVoters::<Runtime>::iter_prefix(0u128).count(),
            SUBJECTS as usize
        );
        assert!(archive.iter().all(|key| sp_io::storage::exists(key)));
        assert_eq!(
            ve::InstitutionCleanupDeadline::<Runtime>::get(0u128),
            Some(DUE)
        );
        assert_eq!(
            ve::PendingProposalCleanups::<Runtime>::get(0u128),
            Some(ve::PendingCleanupStage::AdminSnapshots)
        );
        assert_eq!(ve::InstitutionCleanupByExpiry::<Runtime>::iter().count(), 0);
    });
}

#[test]
fn legacy_legislation_cleanup_removes_the_original_house_index() {
    new_test_ext().execute_with(|| {
        let id = 0u128;
        let other = 1u128;
        let first_house = genesis::cid::country::country_lf::COUNTRY_LF
            .iter()
            .find(|row| ve::institution_code_from_cid_number(row.cid_number) == Some(genesis::cid::code::NRP))
            .unwrap();
        let first_cid = ve::CidNumber::try_from(first_house.cid_number.as_bytes().to_vec()).unwrap();
        ve::Proposals::<Runtime>::insert(id, ve::Proposal {
            kind: ve::PROPOSAL_KIND_LEGISLATION,
            stage: ve::STAGE_LEG_REPRESENTATIVE,
            status: ve::STATUS_EXECUTED,
            internal_code: Some(ve::NRC),
            actor_cid_number: Some(first_cid.clone()),
            execution_account_id: None,
            subject_cid_numbers: vec![first_cid].try_into().unwrap(),
            start: 1,
            end: 7_201,
        });
        for proposal in [id, other] {
            ve::ProposalsByCode::<Runtime>::insert(genesis::cid::code::NRP, proposal, ());
        }
        ve::InstitutionCleanupDeadline::<Runtime>::insert(id, DUE);
        ve::PendingProposalCleanups::<Runtime>::insert(id, ve::PendingCleanupStage::FinalCleanup);
        ve::PendingCleanupQueue::<Runtime>::insert(0, id);
        ve::PendingCleanupQueueTail::<Runtime>::put(1);
        let budget = <Runtime as ve::Config>::MaxCleanupWeightPerBlock::get();
        let used = <VoteEngine as Hooks<u32>>::on_initialize(DUE);
        assert!(used.all_lte(budget));
        assert!(!ve::Proposals::<Runtime>::contains_key(id));
        assert!(!ve::ProposalsByCode::<Runtime>::contains_key(genesis::cid::code::NRP, id));
        assert!(ve::ProposalsByCode::<Runtime>::contains_key(genesis::cid::code::NRP, other));
        assert!(!ve::InstitutionCleanupDeadline::<Runtime>::contains_key(id));
        assert!(!ve::PendingProposalCleanups::<Runtime>::contains_key(id));
    });
}

#[test]
fn institution_cleanup_index_matches_gold() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../gold/institution_cleanup.json")).unwrap();
    let id = fixture["proposal_id"].as_str().unwrap().parse::<u128>().unwrap();
    let mut key = [0; 24];
    key[..8].copy_from_slice(&u64::from(DUE).to_be_bytes());
    key[8..].copy_from_slice(&id.to_be_bytes());
    let raw = ve::InstitutionCleanupByExpiry::<Runtime>::hashed_key_for(key);
    assert_eq!(fixture["index_key_hex"], format!("0x{}", hex::encode(raw)));
    assert_eq!(fixture["announcement_end"], DUE);
    assert_eq!(fixture["atomic_tickets"], ATOMIC_TICKETS);
    assert_eq!(fixture["compact_subjects"], COMPACT_SUBJECTS);
    assert_eq!(fixture["compact_tickets"], COMPACT_TICKETS);
    let retry_key = ve::InstitutionCleanupNeedsFullBudget::<Runtime>::hashed_key_for(id);
    assert_eq!(fixture["full_budget_key_hex"], format!("0x{}", hex::encode(retry_key)));
    let reverse = ve::InstitutionCleanupDeadline::<Runtime>::hashed_key_for(id);
    assert_eq!(fixture["deadline_key_hex"], format!("0x{}", hex::encode(reverse)));

    let metadata = Runtime::metadata_ir();
    let storage = metadata
        .pallets
        .iter()
        .find(|p| p.index == 9)
        .unwrap()
        .storage
        .as_ref()
        .unwrap();
    for name in [
        "InstitutionCleanupByExpiry",
        "InstitutionCleanupDeadline",
        "InstitutionCleanupMigration",
        "InstitutionCleanupNeedsFullBudget",
    ] {
        assert!(
            storage.entries.iter().any(|entry| entry.name == name),
            "{name}"
        );
    }
}
