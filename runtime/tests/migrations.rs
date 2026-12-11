//! 使用旧链 SCALE 布局和本机最终状态副本排演机构升级。 / Use the old chain SCALE layout and the local final state copy rehearsal agency to upgrade.

use super::*;
use crate::migrations::{
    add_key, prefix, storage_key, Counts, Institutions, OldAssignment, OldInstitution, OldRole,
    RESULT,
};
use codec::{DecodeAll, Encode};
use frame_support::{
    migrations::MultiStepMigrator,
    storage::unhashed,
    traits::{OnRuntimeUpgrade, StorageVersion},
    weights::Weight,
    BoundedVec,
};
use primitives::{
    account_derive::{RESERVED_NAME_FEE, RESERVED_NAME_MAIN},
    institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE,
};
use serde_json::Value;

const OLD: &[u8] = b"PublicManage";
const GENESIS: &str = "0x18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd";
const COMMITTEE: &[u8] = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER;

fn fixture() -> (
    publicentity::CidNumberOf<Runtime>,
    AccountId,
    identity::CidNumberBound,
) {
    let entry = &COUNTRY_CB[0];
    let cid = test_cid_number(entry.cid_number.as_bytes());
    let wallet = AccountId::new([19; 32]);
    let person = fixture_person(&wallet, "CTZN");
    let role: publicentity::RoleCodeOf = COMMITTEE.to_vec().try_into().unwrap();
    let source = entitybase::InstitutionAssignmentSource::Genesis;
    let status = entitybase::InstitutionRoleStatus::Active;
    let assignment = |account_id| OldAssignment {
        cid_number: cid.clone(),
        account_id,
        role_code: role.clone(),
        term_start: 0,
        term_end: 0,
        assignment_source: source,
        assignment_source_ref: Default::default(),
        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
    };
    sp_io::storage::set(
        &storage_key(OLD, b"Institutions", &cid),
        &OldInstitution {
            full_name: entry.full_name.as_bytes().to_vec().try_into().unwrap(),
            short_name: entry.short_name.as_bytes().to_vec().try_into().unwrap(),
            town_code: Default::default(),
            legal_representative: None,
            institution_code: primitives::cid::code::NRC,
            created_at: 0,
        }
        .encode(),
    );
    let mut role_key = storage_key(OLD, b"InstitutionRoles", &cid);
    add_key(&mut role_key, &role);
    sp_io::storage::set(
        &role_key,
        &OldRole {
            cid_number: cid.clone(),
            role_code: role.clone(),
            role_name: b"committee".to_vec().try_into().unwrap(),
            term_required: false,
            role_status: status,
        }
        .encode(),
    );
    let mut assigned_key = storage_key(OLD, b"InstitutionRoleAssignments", &cid);
    add_key(&mut assigned_key, &role);
    sp_io::storage::set(
        &assigned_key,
        &vec![
            assignment(wallet.clone()),
            assignment(AccountId::new([20; 32])),
        ]
        .encode(),
    );
    for (name, account) in [
        (RESERVED_NAME_MAIN, entry.main_account),
        (RESERVED_NAME_FEE, entry.fee_account),
    ] {
        let name: publicentity::AccountNameOf<Runtime> = name.to_vec().try_into().unwrap();
        let account = AccountId::new(account);
        let mut key = storage_key(OLD, b"InstitutionAccounts", &cid);
        add_key(&mut key, &name);
        sp_io::storage::set(
            &key,
            &publicentity::InstitutionAccountInfo {
                account_id: account.clone(),
                initial_balance: 0u128,
                created_at: 0u32,
            }
            .encode(),
        );
        sp_io::storage::set(
            &storage_key(OLD, b"AccountRegisteredCid", &account),
            &entitybase::RegisteredInstitution {
                cid_number: cid.clone(),
                account_name: name,
            }
            .encode(),
        );
    }
    sp_io::storage::set(&prefix(b"PublicAdmins", b":__STORAGE_VERSION__:"), &[0, 0]);
    StorageVersion::new(1).put::<VotingEngine>();
    unhashed::put(b":citizenchain:prc-fee-sweep-permissions:v1", &true);
    (cid, wallet, person)
}

fn finish(limit: usize) -> usize {
    for block in 1..=limit {
        if !Institutions::ongoing() {
            return block - 1;
        }
        let progress = sp_io::storage::get(crate::migrations::PROGRESS);
        let weight = Institutions::step();
        assert_ne!(weight, Weight::zero());
        assert_ne!(
            sp_io::storage::get(crate::migrations::PROGRESS),
            progress,
            "迁移游标停在某条旧记录"
        );
    }
    panic!("迁移未在测试步数内完成");
}

#[test]
fn entity_migration_preserves_indexes_and_only_resolves_verified_people() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (cid, wallet, person) = fixture();
        let historical = prefix(b"VotingEngine", b"VoterSnapshot");
        sp_io::storage::set(&historical, "原冻结钱包快照".as_bytes());
        Institutions::on_runtime_upgrade();
        assert!(Institutions::ongoing());
        assert_eq!(
            Institutions::step_with_budget(Weight::zero()),
            Weight::zero()
        );
        finish(80);
        assert!(!sp_io::storage::exists(&storage_key(
            OLD,
            b"Institutions",
            &cid
        )));
        let committee: publicentity::RoleCodeOf = COMMITTEE.to_vec().try_into().unwrap();
        let lr: publicentity::RoleCodeOf =
            ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec().try_into().unwrap();
        let assignments =
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &committee);
        assert_eq!(assignments.len(), 1);
        assert_eq!(assignments[0].person_cid, person);
        assert_eq!(
            publicentity::InstitutionRoles::<Runtime>::get(&cid, &lr)
                .unwrap()
                .seats,
            1
        );
        assert!(publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &lr).is_empty());
        assert_eq!(Identity::person_account(&person), Some(wallet.clone()));
        assert_eq!(System::sufficients(&wallet), 0);
        assert_eq!(Balances::free_balance(&wallet), 0);
        assert_eq!(
            StorageVersion::get::<PublicEntity>(),
            StorageVersion::new(2)
        );
        assert_eq!(
            unhashed::get::<Counts>(RESULT).unwrap(),
            Counts {
                public: 1,
                accounts: 2,
                assignments: 1,
                missing_people: 1,
                ..Default::default()
            }
        );
        assert_eq!(
            sp_io::storage::get(&historical).unwrap().as_ref(),
            "原冻结钱包快照".as_bytes()
        );
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Institutions::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn entity_migration_uses_budget_instead_of_a_128_row_limit() {
    let mut ext = sp_io::TestExternalities::new_with_state_version(
        sp_core::storage::Storage::default(),
        sp_runtime::StateVersion::V0,
    );
    ext.execute_with(|| {
        let (cid, _, _) = fixture();
        for index in 0..500u32 {
            let role: publicentity::RoleCodeOf =
                format!("R_{index:04}").into_bytes().try_into().unwrap();
            let mut key = storage_key(OLD, b"InstitutionRoles", &cid);
            add_key(&mut key, &role);
            sp_io::storage::set(
                &key,
                &OldRole {
                    cid_number: cid.clone(),
                    role_code: role,
                    role_name: vec![b'R'; 128].try_into().unwrap(),
                    term_required: false,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                }
                .encode(),
            );
        }
        Institutions::on_runtime_upgrade();
    });
    ext.commit_all().unwrap();
    let budget = Weight::from_parts(15_000_000_000_000, 2 * 1024 * 1024);
    let (used, proof) = ext.execute_and_prove(|| Institutions::step_with_budget(budget));
    assert!(used.all_lte(budget));
    assert!(proof.encoded_size() as u64 <= used.proof_size());
    ext.execute_with(|| {
        let moved = publicentity::InstitutionRoles::<Runtime>::iter_keys().count();
        assert!(moved > 128, "预算有余量时不再卡在128行：{moved}");
        let mut prefix_cursor = prefix(OLD, b"InstitutionRoles").to_vec();
        let mut remaining = 0;
        while let Some(key) = sp_io::storage::next_key(&prefix_cursor)
            .filter(|k| k.starts_with(&prefix(OLD, b"InstitutionRoles")))
        {
            prefix_cursor = key;
            remaining += 1;
        }
        assert_eq!(moved + remaining, 501);
        assert!(Institutions::ongoing());
    });
}

#[test]
fn entity_migration_charges_a_deferred_probe_without_writing_or_advancing() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (cid, _, _) = fixture();
        let committee: publicentity::RoleCodeOf = COMMITTEE.to_vec().try_into().unwrap();
        let mut original = storage_key(OLD, b"InstitutionRoleAssignments", &cid);
        add_key(&mut original, &committee);
        sp_io::storage::clear(&original);
        let role: publicentity::RoleCodeOf = b"R_LARGE".to_vec().try_into().unwrap();
        let mut key = storage_key(OLD, b"InstitutionRoles", &cid);
        add_key(&mut key, &role);
        sp_io::storage::set(
            &key,
            &OldRole {
                cid_number: cid.clone(),
                role_code: role.clone(),
                role_name: b"fixture".to_vec().try_into().unwrap(),
                term_required: false,
                role_status: entitybase::InstitutionRoleStatus::Active,
            }
            .encode(),
        );
        let rows: Vec<_> = (0..1989u32)
            .map(|index| {
                let mut wallet = [0u8; 32];
                wallet[..4].copy_from_slice(&index.to_le_bytes());
                OldAssignment {
                    cid_number: cid.clone(),
                    account_id: AccountId::new(wallet),
                    role_code: role.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: vec![3; 128].try_into().unwrap(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                }
            })
            .collect();
        let mut source = storage_key(OLD, b"InstitutionRoleAssignments", &cid);
        add_key(&mut source, &role);
        let mut target = storage_key(b"PublicEntity", b"InstitutionRoleAssignments", &cid);
        add_key(&mut target, &role);
        sp_io::storage::set(&source, &rows.encode());
        Institutions::on_runtime_upgrade();
        Institutions::step();
        let before = sp_io::storage::get(crate::migrations::PROGRESS);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let budget = Weight::from_parts(15_000_000_000_000, 1_000_000);
        let used = Institutions::step_with_budget(budget);
        assert!(used.all_lte(budget));
        assert!(
            used.proof_size() >= rows.encode().len() as u64,
            "预读不能免费"
        );
        assert_eq!(sp_io::storage::get(crate::migrations::PROGRESS), before);
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        assert!(!sp_io::storage::exists(&target));
        assert_eq!(
            sp_io::storage::get(&source).unwrap().to_vec(),
            rows.encode()
        );
        assert!(
            Institutions::step().all_lte(Weight::from_parts(15_000_000_000_000, 2 * 1024 * 1024))
        );
        assert_ne!(
            sp_io::storage::get(crate::migrations::PROGRESS),
            before,
            "大预算下可以继续"
        );
    });
}

#[test]
fn entity_migration_stops_at_invalid_row_without_writing_its_target() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (cid, _, _) = fixture();
        let role: publicentity::RoleCodeOf = COMMITTEE.to_vec().try_into().unwrap();
        let mut key = storage_key(OLD, b"InstitutionRoles", &cid);
        add_key(&mut key, &role);
        sp_io::storage::set(&key, &[255]);
        Institutions::on_runtime_upgrade();
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Institutions::step();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        assert!(!publicentity::InstitutionRoles::<Runtime>::contains_key(
            &cid, &role
        ));
        assert!(Institutions::ongoing());
        assert_eq!(sp_io::storage::get(&key).unwrap().as_ref(), &[255]);
    });
}

#[test]
fn entity_migration_resumes_after_state_commit() {
    let mut ext = sp_io::TestExternalities::default();
    ext.execute_with(|| {
        fixture();
        Institutions::on_runtime_upgrade();
        let budget = Weight::from_parts(20_000_000_000, 1_000_000);
        let before = sp_io::storage::get(crate::migrations::PROGRESS);
        assert_ne!(Institutions::step_with_budget(budget), Weight::zero());
        assert_ne!(sp_io::storage::get(crate::migrations::PROGRESS), before);
        assert!(Institutions::ongoing());
    });
    ext.commit_all().unwrap();
    ext.execute_with(|| {
        let progress = sp_io::storage::get(crate::migrations::PROGRESS);
        Institutions::on_runtime_upgrade();
        assert_eq!(sp_io::storage::get(crate::migrations::PROGRESS), progress);
        finish(80);
        assert_eq!(unhashed::get::<Counts>(RESULT).unwrap().public, 1);
    });
}

#[test]
fn entity_migration_rejects_active_legacy_proposals_before_writing() {
    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        let key = storage_key(b"VotingEngine", b"ActiveProposalsBySubject", &0u8);
        sp_io::storage::set(&key, &vec![7u64].encode());
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let result = std::panic::catch_unwind(Institutions::on_runtime_upgrade);
        assert!(result.is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        assert!(!Institutions::ongoing());
    });
}

fn idle_proposal(status: u8, personal: bool) -> engingcore::Proposal<BlockNumber, AccountId> {
    engingcore::Proposal {
        kind: engingcore::PROPOSAL_KIND_INTERNAL,
        stage: engingcore::STAGE_INTERNAL,
        status,
        internal_code: Some(if personal {
            engingcore::types::PMUL
        } else {
            primitives::cid::code::NRC
        }),
        actor_cid_number: (!personal).then(|| test_cid_number(COUNTRY_CB[0].cid_number.as_bytes())),
        execution_account_id: personal.then(|| AccountId::new([81; 32])),
        subject_cid_numbers: Default::default(),
        start: 1,
        end: 100,
    }
}

fn reject_preflight_without_changes() {
    let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
    assert!(std::panic::catch_unwind(Institutions::on_runtime_upgrade).is_err());
    assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    assert!(!Institutions::ongoing());
}

#[test]
fn entity_preflight_rejects_passed_proposal_after_engine_releases_active_index() {
    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        System::set_block_number(1);
        let proposal = idle_proposal(engingcore::STATUS_VOTING, false);
        let subject = proposal.subject_keys()[0].clone();
        engingcore::Proposals::<Runtime>::insert(7, proposal);
        engingcore::ActiveProposalsBySubject::<Runtime>::insert(
            &subject,
            BoundedVec::<u128, <Runtime as engingcore::Config>::MaxActiveProposals>::try_from(
                vec![7],
            )
            .unwrap(),
        );
        assert_ok!(VotingEngine::set_status_and_emit(
            7,
            engingcore::STATUS_PASSED
        ));
        assert!(engingcore::ActiveProposalsBySubject::<Runtime>::get(&subject).is_empty());
        assert!(engingcore::PendingProposalExecutions::<Runtime>::contains_key(7));
        reject_preflight_without_changes();
    });
}

#[test]
fn entity_preflight_rejects_unindexed_open_passed_or_invalid_proposals() {
    for status in [engingcore::STATUS_VOTING, engingcore::STATUS_PASSED, 255] {
        sp_io::TestExternalities::default().execute_with(|| {
            fixture();
            engingcore::Proposals::<Runtime>::insert(7, idle_proposal(status, false));
            reject_preflight_without_changes();
        });
    }
    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        sp_io::storage::set(
            &storage_key(b"VotingEngine", b"Proposals", &7u128),
            &[0, 0, engingcore::STATUS_EXECUTED],
        );
        reject_preflight_without_changes();
    });
}

#[test]
fn entity_preflight_rejects_orphan_and_terminal_mismatched_work_queues() {
    let pending = engingcore::PendingExecutionState {
        attempts: 0,
        next_attempt_at: 20u32,
    }
    .encode();
    for (table, value) in [
        (b"PendingProposalExecutions".as_slice(), pending.clone()),
        (
            b"ProposalExecutionRetryStates",
            engingcore::ExecutionRetryState {
                manual_attempts: 1,
                first_auto_failed_at: 1u32,
                retry_deadline: 20u32,
                last_attempt_at: None,
            }
            .encode(),
        ),
        (b"PendingExecutionRetryExpirations", 20u32.encode()),
        (b"PendingTerminalFinalizations", pending.clone()),
        (b"TerminalFinalizationDeadLetters", 3u8.encode()),
        (b"PendingTerminalCleanups", ().encode()),
        (b"AutoFinalizeRetryStates", pending),
        (b"AutoFinalizeDeadLetters", 3u8.encode()),
        (b"CallbackExecutionScopes", ().encode()),
        (
            b"PendingProposalCleanups",
            engingcore::PendingCleanupStage::TrackData.encode(),
        ),
        (b"PendingCleanupQueue", 7u128.encode()),
    ] {
        for status in [
            None,
            Some(engingcore::STATUS_EXECUTED),
            Some(engingcore::STATUS_EXECUTION_FAILED),
        ] {
            sp_io::TestExternalities::default().execute_with(|| {
                fixture();
                if let Some(status) = status {
                    engingcore::Proposals::<Runtime>::insert(7, idle_proposal(status, false));
                }
                let key = if table == b"PendingCleanupQueue" {
                    let encoded = 0u64.encode();
                    let mut key = prefix(b"VotingEngine", table).to_vec();
                    key.extend_from_slice(&sp_io::hashing::twox_64(&encoded));
                    key.extend(encoded);
                    key
                } else {
                    storage_key(b"VotingEngine", table, &7u128)
                };
                sp_io::storage::set(&key, &value);
                reject_preflight_without_changes();
            });
        }
    }
}

#[test]
fn entity_preflight_preserves_terminal_history_and_valid_retry_deadline_references() {
    for legacy_ids in [false, true] {
        sp_io::TestExternalities::default().execute_with(|| {
            fixture();
            StorageVersion::new(if legacy_ids { 0 } else { 1 }).put::<VotingEngine>();
            let mut saved = Vec::new();
            for (id, status) in [
                engingcore::STATUS_EXECUTED,
                engingcore::STATUS_REJECTED,
                engingcore::STATUS_EXECUTION_FAILED,
            ]
            .into_iter()
            .enumerate()
            {
                let key = if legacy_ids {
                    storage_key(b"VotingEngine", b"Proposals", &(id as u64))
                } else {
                    storage_key(b"VotingEngine", b"Proposals", &(id as u128))
                };
                let value = idle_proposal(status, true).encode();
                sp_io::storage::set(&key, &value);
                saved.push((key, value));
            }
            // 只有历史个人提案、票据和原保留期，不构成旧个人有效账户或待执行动作。 / Only historical personal proposals, bills and original retention periods do not constitute old personal valid accounts or pending actions.
            let key = engingcore::ScheduledCleanups::<Runtime>::hashed_key_for(0u64);
            let value = if legacy_ids {
                (21703u32, 0u64).encode()
            } else {
                (21703u32, 0u128).encode()
            };
            sp_io::storage::set(&key, &value);
            saved.push((key, value));
            engingcore::ScheduledCleanupTail::<Runtime>::put(1u64);
            engingcore::PendingCleanupQueueHead::<Runtime>::put(5u64);
            engingcore::PendingCleanupQueueTail::<Runtime>::put(5u64);
            let key = storage_key(b"VotingEngine", b"ExecutionRetryDeadlines", &200u32);
            let value = if legacy_ids {
                vec![0u64, 1, 2].encode()
            } else {
                vec![0u128, 1, 2].encode()
            };
            sp_io::storage::set(&key, &value);
            saved.push((key, value));
            let key = prefix(b"VotingEngine", b"VoterSnapshot").to_vec();
            let value = vec![[1u8; 32]; 19].encode();
            sp_io::storage::set(&key, &value);
            saved.push((key, value));
            for pallet in [b"PersonalManage".as_slice(), b"PersonalAdmins"] {
                let key = prefix(pallet, b":__STORAGE_VERSION__:").to_vec();
                let value = 0u16.encode();
                sp_io::storage::set(&key, &value);
                saved.push((key, value));
            }
            Institutions::on_runtime_upgrade();
            assert!(Institutions::ongoing());
            for (key, value) in saved {
                assert_eq!(sp_io::storage::get(&key).unwrap().as_ref(), &value);
            }
        });
    }
}

#[test]
fn entity_preflight_rejects_orphan_retry_deadline_and_unreleased_mutex() {
    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        engingcore::ExecutionRetryDeadlines::<Runtime>::insert(100,
            BoundedVec::<u128, <Runtime as engingcore::Config>::MaxExecutionRetryDeadlinesPerBlock>::try_from(vec![9]).unwrap());
        reject_preflight_without_changes();
    });
    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        let subject = engingcore::ProposalSubject::PersonalAccount(AccountId::new([81; 32]));
        assert_ok!(VotingEngine::acquire_internal_proposal_mutex(
            7,
            subject,
            engingcore::InternalProposalMutexKind::Regular
        ));
        reject_preflight_without_changes();
    });
    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        engingcore::PendingCleanupQueueTail::<Runtime>::put(1u64);
        reject_preflight_without_changes();
    });
}

#[test]
fn entity_preflight_has_a_shared_bounded_history_scan() {
    for count in [512u128, 513] {
        sp_io::TestExternalities::default().execute_with(|| {
            fixture();
            for id in 0..count {
                engingcore::Proposals::<Runtime>::insert(
                    id,
                    idle_proposal(engingcore::STATUS_EXECUTED, false),
                );
            }
            if count == 512 {
                Institutions::on_runtime_upgrade();
                assert!(Institutions::ongoing());
            } else {
                reject_preflight_without_changes();
            }
        });
    }
}

#[test]
fn entity_preflight_rejects_each_unmigrated_personal_business_table() {
    for with_entities in [false, true] {
        let account = AccountId::new([81; 32]);
        for key in [
            storage_key(b"PersonalManage", b"PersonalAccounts", &account),
            storage_key(b"PersonalManage", b"PendingPersonalCreate", &7u128),
            storage_key(b"PersonalManage", b"PendingCloseProposal", &account),
            storage_key(b"PersonalAdmins", b"AdminAccounts", &account),
            storage_key(b"InternalVote", b"ActivePersonalThresholds", &account),
            storage_key(b"InternalVote", b"PendingPersonalThresholds", &7u128),
            storage_key(
                b"InternalVote",
                b"PendingPersonalAdminChangeThresholds",
                &7u128,
            ),
        ] {
            sp_io::TestExternalities::default().execute_with(|| {
                if with_entities {
                    fixture();
                }
                sp_io::storage::set(&key, &[1]);
                reject_preflight_without_changes();
            });
        }
    }
}

#[test]
fn entity_preflight_allows_empty_legacy_personal_and_current_personal_after_migration() {
    sp_io::TestExternalities::default().execute_with(|| {
        for pallet in [b"PersonalManage".as_slice(), b"PersonalAdmins"] {
            sp_io::storage::set(&prefix(pallet, b":__STORAGE_VERSION__:"), &0u16.encode());
        }
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Institutions::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
    sp_io::TestExternalities::default().execute_with(|| {
        StorageVersion::new(1).put::<PublicEntity>();
        let account = AccountId::new([81; 32]);
        let key = storage_key(b"Personal", b"PersonalAccounts", &account);
        sp_io::storage::set(&key, &[1]);
        internalvote::ActivePersonalThresholds::<Runtime>::insert(&account, 2);
        engingcore::Proposals::<Runtime>::insert(7, idle_proposal(engingcore::STATUS_VOTING, true));
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Institutions::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

/// 迁移以有界钩子推进，普通签名交易仍可组成合法非空块，治理写入暂停。 / Migration is promoted by bounded hooks, and ordinary signature transactions can still form legal non-empty blocks, and the management of writing is suspended.
#[test]
fn entity_migration_keeps_nonempty_blocks_and_rejects_governance_writes() {
    use sp_runtime::traits::Header as _;

    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        let header = Header::new(
            1,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        assert_eq!(
            Executive::initialize_block(&header),
            sp_runtime::ExtrinsicInclusionMode::AllExtrinsics,
        );
        assert!(Institutions::pending());
        assert!(RuntimeCallFilter::contains(&RuntimeCall::System(
            frame_system::Call::remark { remark: vec![] }
        )));
        assert!(RuntimeCallFilter::contains(&RuntimeCall::Onchain(
            onchain::pallet::Call::transfer_with_remark {
                beneficiary_account_id: AccountId::new([99; 32]),
                amount: 1_000,
                remark: Default::default()
            }
        )));
        assert!(!RuntimeCallFilter::contains(&RuntimeCall::Identity(
            identity::Call::self_occupy_cid {
                cid_number: test_cid_number(b"CN220-CTZN2-198805200-2026"),
                backups: [AccountId::new([90; 32]), AccountId::new([91; 32])],
                expires_at: 1,
                signatures: Default::default(),
            }
        )));
        let progress = sp_io::storage::get(crate::migrations::PROGRESS);
        <crate::migrations::EvmBackfill as frame_support::traits::PostInherents>::post_inherents();
        assert_ne!(sp_io::storage::get(crate::migrations::PROGRESS), progress);
        finish(80);
        assert!(!Institutions::ongoing());
    });
}

#[test]
fn cid_binding_migration_prechecks_every_row_and_preserves_existing_main_accounts() {
    use crate::migrations::{migrate_cid_bindings, CidBindingMigration};

    new_test_ext().execute_with(|| {
        let (person, _, main) = founder_fixture();
        let another = test_cid_number(&real_cid_number("migration-second", "CTZN", "1"));
        let another_main = AccountId::new([83; 32]);
        identity::CidRegistry::<Runtime>::insert(
            &another,
            identity::CidRegistry::<Runtime>::get(&person).unwrap(),
        );
        identity::AccountIdByCid::<Runtime>::insert(&another, &another_main);
        identity::CidByAccountId::<Runtime>::insert(&another_main, &another);
        identity::BindingRevisionByCid::<Runtime>::insert(&another, 1);
        identity::CidCount::<Runtime>::put(2);
        let first = CidBindingMigration {
            cid: person.clone(),
            main: main.clone(),
            revision: 2,
            backups: [AccountId::new([81; 32]), AccountId::new([82; 32])],
        };
        let second = CidBindingMigration {
            cid: another.clone(),
            main: another_main.clone(),
            revision: 1,
            backups: [AccountId::new([84; 32]), AccountId::new([85; 32])],
        };

        let initial = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(migrate_cid_bindings(core::slice::from_ref(&first)).is_err());
        for invalid in [
            CidBindingMigration { main: main.clone(), ..second.clone() },
            CidBindingMigration { revision: 2, ..second.clone() },
            CidBindingMigration { backups: [second.backups[0].clone(), main.clone()], ..second.clone() },
            CidBindingMigration { backups: first.backups.clone(), ..second.clone() },
        ] {
            assert!(migrate_cid_bindings(&[first.clone(), invalid]).is_err());
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), initial);
        }
        let entries = [first.clone(), second.clone()];
        assert!(migrate_cid_bindings(&entries).is_ok());
        let [first_backup, second_backup] = first.backups;
        assert_eq!(Identity::binding_accounts(&person), Some([main, first_backup, second_backup]));
        assert_eq!(identity::BindingRevisionByCid::<Runtime>::get(&person), Some(3));
        let [first_backup, second_backup] = second.backups;
        assert_eq!(Identity::binding_accounts(&another), Some([another_main, first_backup, second_backup]));
        assert_eq!(identity::BindingRevisionByCid::<Runtime>::get(&another), Some(2));
        assert!(migrate_cid_bindings(&entries).is_err());
    });
}

/// 使用现有公民 CID，合成旧钱包任职及已换绑状态；不创建第二个创世公民。 / Use the existing citizen CID, synthesize the old wallet to serve and change the binding status; do not create a second Genesis citizen.
fn founder_fixture() -> (identity::CidNumberBound, AccountId, AccountId) {
    use crate::migrations::OldRepresentative;
    use primitives::cid::country::{citizenchain, country_zf};
    let person = test_cid_number(citizenchain::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes());
    let old = AccountId::new([71; 32]);
    let current = AccountId::new([72; 32]);
    identity::AccountIdByCid::<Runtime>::insert(&person, &current);
    identity::CidByAccountId::<Runtime>::insert(&current, &person);
    identity::BindingRevisionByCid::<Runtime>::insert(&person, 2);
    identity::CidRegistry::<Runtime>::insert(
        &person,
        identity::CidRecord {
            registrar_cid_number: Default::default(),
            commitment: [0; 32],
            residence_province_code: Default::default(),
            residence_city_code: Default::default(),
            status: identity::CidRecordStatus::Active,
            registered_at: 0,
            revoked_at: None,
        },
    );
    let security = country_zf::COUNTRY_ZF
        .iter()
        .find(|entry| {
            primitives::cid::code::institution_code_from_cid_number(entry.cid_number)
                == Some(primitives::cid::code::FSC)
        })
        .unwrap();
    let registry = country_zf::COUNTRY_ZF
        .iter()
        .find(|entry| {
            primitives::cid::code::institution_code_from_cid_number(entry.cid_number)
                == Some(primitives::cid::code::FRG)
        })
        .unwrap();
    let judicial = primitives::cid::country::country_sf::COUNTRY_SF
        .iter()
        .find(|entry| {
            primitives::cid::code::institution_code_from_cid_number(entry.cid_number)
                == Some(primitives::cid::code::NJD)
        })
        .unwrap();
    let foundation = &citizenchain::CITIZENCHAIN_FOUNDATION;
    for (public, raw, main, fee, roles, has_representative, threshold) in [
        (
            false,
            foundation.cid_number,
            foundation.main_account,
            foundation.fee_account,
            citizenchain::CITIZENCHAIN_FIXED_ROLES
                .iter()
                .map(|r| r.role_code.to_vec())
                .collect::<Vec<_>>(),
            true,
            2u32,
        ),
        (
            true,
            security.cid_number,
            security.main_account,
            security.fee_account,
            country_zf::FSC_FIXED_ROLES
                .iter()
                .map(|r| r.to_vec())
                .collect(),
            true,
            2,
        ),
        (
            true,
            COUNTRY_CB[0].cid_number,
            COUNTRY_CB[0].main_account,
            COUNTRY_CB[0].fee_account,
            vec![COMMITTEE.to_vec()],
            false,
            13,
        ),
        (
            true,
            registry.cid_number,
            registry.main_account,
            registry.fee_account,
            vec![
                primitives::governance_skeleton::province_commissioner_role_code(*b"GZ"),
                primitives::governance_skeleton::province_commissioner_role_code(*b"ZS"),
            ],
            false,
            3,
        ),
        (
            true,
            judicial.cid_number,
            judicial.main_account,
            judicial.fee_account,
            vec![
                primitives::governance_skeleton::ROLE_CODE_CONSTITUTION_GUARD.to_vec(),
                primitives::governance_skeleton::ROLE_CODE_CHIEF_JUSTICE.to_vec(),
                primitives::governance_skeleton::ROLE_CODE_DEPUTY_CHIEF_JUSTICE.to_vec(),
                primitives::governance_skeleton::ROLE_CODE_JUSTICE.to_vec(),
            ],
            false,
            10,
        ),
    ] {
        let pallet = if public {
            b"PublicManage".as_slice()
        } else {
            b"PrivateManage".as_slice()
        };
        let cid = test_cid_number(raw.as_bytes());
        let names = primitives::cid::official_derive::builtin_institution_name(raw.as_bytes()).unwrap();
        sp_io::storage::set(
            &storage_key(pallet, b"Institutions", &cid),
            &OldInstitution {
                full_name: names.full_name.as_bytes().to_vec().try_into().unwrap(),
                short_name: names.short_name.as_bytes().to_vec().try_into().unwrap(),
                town_code: Default::default(),
                legal_representative: has_representative.then(|| OldRepresentative {
                    family_name: "程".as_bytes().to_vec().try_into().unwrap(),
                    given_name: "伟".as_bytes().to_vec().try_into().unwrap(),
                    cid_number: person.clone(),
                    account_id: old.clone(),
                }),
                institution_code: primitives::cid::code::institution_code_from_cid_number(raw)
                    .unwrap(),
                created_at: 0,
            }
            .encode(),
        );
        sp_io::storage::set(
            &storage_key(pallet, b"InstitutionGovernanceThresholds", &cid),
            &threshold.encode(),
        );
        for raw_role in roles {
            let role: publicentity::RoleCodeOf = raw_role.try_into().unwrap();
            let mut key = storage_key(pallet, b"InstitutionRoles", &cid);
            add_key(&mut key, &role);
            sp_io::storage::set(
                &key,
                &OldRole {
                    cid_number: cid.clone(),
                    role_code: role.clone(),
                    role_name: role.to_vec().try_into().unwrap(),
                    term_required: false,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                }
                .encode(),
            );
            let rows: Vec<OldAssignment> = if has_representative {
                vec![OldAssignment {
                    cid_number: cid.clone(),
                    account_id: old.clone(),
                    role_code: role.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                }]
            } else {
                vec![]
            };
            let mut key = storage_key(pallet, b"InstitutionRoleAssignments", &cid);
            add_key(&mut key, &role);
            sp_io::storage::set(&key, &rows.encode());
        }
        for (raw_name, raw_account) in [(RESERVED_NAME_MAIN, main), (RESERVED_NAME_FEE, fee)] {
            let name: publicentity::AccountNameOf<Runtime> = raw_name.to_vec().try_into().unwrap();
            let account = AccountId::new(raw_account);
            let mut key = storage_key(pallet, b"InstitutionAccounts", &cid);
            add_key(&mut key, &name);
            sp_io::storage::set(
                &key,
                &publicentity::InstitutionAccountInfo {
                    account_id: account.clone(),
                    initial_balance: 0u128,
                    created_at: 0u32,
                }
                .encode(),
            );
            sp_io::storage::set(
                &storage_key(pallet, b"AccountRegisteredCid", &account),
                &entitybase::RegisteredInstitution {
                    cid_number: cid.clone(),
                    account_name: name,
                }
                .encode(),
            );
        }
    }
    StorageVersion::new(1).put::<VotingEngine>();
    unhashed::put(b":citizenchain:prc-fee-sweep-permissions:v1", &true);
    (person, old, current)
}

fn assert_founder_assignments(person: &identity::CidNumberBound, current: &AccountId) {
    use entitybase::InstitutionRoleQuery as _;
    let public: Vec<_> = publicentity::InstitutionRoleAssignments::<Runtime>::iter()
        .flat_map(|(_, _, rows)| rows.into_iter())
        .filter(|row| &row.person_cid == person)
        .collect();
    let private: Vec<_> = privateentity::InstitutionRoleAssignments::<Runtime>::iter()
        .flat_map(|(_, _, rows)| rows.into_iter())
        .filter(|row| &row.person_cid == person)
        .collect();
    assert_eq!((public.len(), private.len()), (9, 3));
    let judicial = primitives::governance_skeleton::fixed_institutions()
        .into_iter()
        .find(|entry| entry.code == primitives::cid::code::NJD)
        .unwrap();
    let registry = primitives::governance_skeleton::federal_registry_institution();
    let expected = [
        (COUNTRY_CB[0].cid_number, COMMITTEE.to_vec()),
        (
            registry.cid_number,
            primitives::governance_skeleton::province_commissioner_role_code(*b"GZ"),
        ),
        (
            registry.cid_number,
            primitives::governance_skeleton::province_commissioner_role_code(*b"ZS"),
        ),
        (
            judicial.cid_number,
            primitives::governance_skeleton::ROLE_CODE_CONSTITUTION_GUARD.to_vec(),
        ),
        (
            judicial.cid_number,
            primitives::governance_skeleton::ROLE_CODE_CHIEF_JUSTICE.to_vec(),
        ),
        (
            judicial.cid_number,
            primitives::governance_skeleton::ROLE_CODE_DEPUTY_CHIEF_JUSTICE.to_vec(),
        ),
        (
            judicial.cid_number,
            primitives::governance_skeleton::ROLE_CODE_JUSTICE.to_vec(),
        ),
    ];
    for (cid, code) in expected {
        let rows: Vec<_> = public
            .iter()
            .filter(|row| {
                row.cid_number.as_slice() == cid.as_bytes() && row.role_code.as_slice() == code
            })
            .collect();
        assert_eq!(rows.len(), 1, "每个接替岗位只能任职一席");
        assert_eq!(
            rows[0].assignment_source_ref.as_slice(),
            (System::block_hash(0), System::block_number()).encode()
        );
        let role =
            publicentity::InstitutionRoles::<Runtime>::get(&rows[0].cid_number, &rows[0].role_code)
                .unwrap();
        let info = publicentity::Institutions::<Runtime>::get(&rows[0].cid_number).unwrap();
        assert_eq!(
            Some(role.seats),
            primitives::governance_skeleton::fixed_role_seats_by_identity(
                info.institution_code,
                &rows[0].cid_number,
                &rows[0].role_code
            )
        );
    }
    assert!(public.iter().chain(private.iter()).all(|row| {
        row.term_start == 0
            && row.term_end == 0
            && row.assignment_source == entitybase::InstitutionAssignmentSource::Genesis
            && row.assignment_status == entitybase::InstitutionAssignmentStatus::Active
    }));
    assert_eq!(
        public
            .iter()
            .filter(|row| !row.assignment_source_ref.is_empty())
            .count(),
        7
    );
    assert!(private
        .iter()
        .all(|row| row.assignment_source_ref.is_empty()));
    assert!(public.iter().all(|row| !PublicEntity::is_active_assignment(
        &row.cid_number, current, &row.role_code,
    )));
    fixture_candidate(current);
    for row in &public {
        assert!(PublicEntity::is_active_assignment(
            &row.cid_number,
            current,
            &row.role_code
        ));
        if primitives::cid::code::institution_code_from_cid_number(
            core::str::from_utf8(&row.cid_number).unwrap(),
        ) == Some(primitives::cid::code::FSC)
        {
            assert_eq!(
                publicentity::InstitutionRoles::<Runtime>::get(&row.cid_number, &row.role_code)
                    .unwrap()
                    .seats,
                1
            );
        }
    }
    for row in &private {
        assert!(PrivateEntity::is_active_assignment(
            &row.cid_number,
            current,
            &row.role_code
        ));
    }
    let representatives: Vec<_> = publicentity::Institutions::<Runtime>::iter()
        .filter_map(|(_, info)| info.legal_representative)
        .chain(
            privateentity::Institutions::<Runtime>::iter()
                .filter_map(|(_, info)| info.legal_representative),
        )
        .filter(|representative| &representative.person_cid == person)
        .collect();
    assert_eq!(representatives.len(), 2);
    assert!(representatives.iter().all(|row| &row.person_cid == person));
    let nrc = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
    let role: publicentity::RoleCodeOf = COMMITTEE.to_vec().try_into().unwrap();
    assert_eq!(
        publicentity::InstitutionRoles::<Runtime>::get(&nrc, &role)
            .unwrap()
            .seats,
        19
    );
    assert_eq!(
        publicentity::InstitutionGovernanceThresholds::<Runtime>::get(&nrc),
        Some(13)
    );
    let registry = primitives::governance_skeleton::federal_registry_institution();
    let cid = test_cid_number(registry.cid_number.as_bytes());
    let role: publicentity::RoleCodeOf =
        primitives::governance_skeleton::province_commissioner_role_code(*b"GZ")
            .try_into()
            .unwrap();
    assert_eq!(
        publicentity::InstitutionRoles::<Runtime>::get(&cid, &role)
            .unwrap()
            .seats,
        5
    );
}

#[test]
fn entity_migration_keeps_five_rebound_assignments_and_adds_seven_seats_once() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (person, old, current) = founder_fixture();
        System::set_block_number(726);
        // 旧钱包即使后来属于另一人员，也不得把五条原任职转给该人员。 / Even if the old wallet belongs to another person later, the original position of the five articles shall not be transferred to that person.
        let other = fixture_person(&old, "CTZN");
        assert_ne!(other, person);
        genesis::Phase::<Runtime>::put(genesis::ChainPhase::Operation);
        genesis::DeveloperUpgradeEnabled::<Runtime>::put(false);
        let historical = prefix(b"VotingEngine", b"VoterSnapshot");
        sp_io::storage::set(&historical, &[19, 15, 13, 2]);
        let issuance = Balances::total_issuance();
        let account = System::account(&current);
        Institutions::on_runtime_upgrade();
        finish(80);
        assert_founder_assignments(&person, &current);
        assert_eq!(unhashed::get::<Counts>(RESULT).unwrap().assignments, 12);
        assert!(is_nrc_member(&current));
        assert!(!is_nrc_member(&old));
        assert_eq!(Identity::person_account(&person), Some(current.clone()));
        assert_eq!(
            identity::BindingRevisionByCid::<Runtime>::get(&person),
            Some(2)
        );
        assert_eq!(System::account(&current), account);
        assert_eq!(Balances::total_issuance(), issuance);
        assert_eq!(
            sp_io::storage::get(&historical).unwrap().as_ref(),
            &[19, 15, 13, 2]
        );
        assert_eq!(
            genesis::Phase::<Runtime>::get(),
            genesis::ChainPhase::Operation
        );
        assert!(!genesis::DeveloperUpgradeEnabled::<Runtime>::get());
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Institutions::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn migration_guard_contract_is_read_only_and_rejects_corrupt_or_false_completion() {
    sp_io::TestExternalities::default().execute_with(|| {
        founder_fixture();
        let read = |key: &[u8]| sp_io::storage::get(key).map(|v| v.to_vec());
        assert_eq!(
            crate::guard_migration_state(read).unwrap(),
            crate::MigrationState::NotStarted
        );
        Institutions::on_runtime_upgrade();
        let progress = sp_io::storage::get(crate::migrations::PROGRESS).unwrap();
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_eq!(
            crate::guard_migration_state(read).unwrap(),
            crate::MigrationState::Running
        );
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        for corrupt in [
            progress[..progress.len() - 1].to_vec(),
            [progress.as_ref(), &[0]].concat(),
            {
                let mut bytes = progress.to_vec();
                bytes[0] = 255;
                bytes
            },
        ] {
            sp_io::storage::set(crate::migrations::PROGRESS, &corrupt);
            assert!(crate::guard_migration_state(read).is_err());
        }
        sp_io::storage::set(crate::migrations::PROGRESS, &progress);
        finish(80);
        assert_eq!(
            crate::guard_migration_state(read).unwrap(),
            crate::MigrationState::Complete
        );
        sp_io::storage::set(crate::migrations::PROGRESS, &progress);
        assert!(crate::guard_migration_state(read).is_err());
        sp_io::storage::clear(crate::migrations::PROGRESS);
        StorageVersion::new(0).put::<PrivateEntity>();
        assert!(crate::guard_migration_state(read).is_err());
    });
}

#[test]
fn migration_guard_institution_uses_explicit_layout_and_never_restores_wallet_authority() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (person, old, current) = founder_fixture();
        let cid = test_cid_number(
            primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION
                .cid_number
                .as_bytes(),
        );
        let raw =
            sp_io::storage::get(&storage_key(b"PrivateManage", b"Institutions", &cid)).unwrap();
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let facts = crate::guard_institution(&raw, crate::InstitutionLayout::Legacy).unwrap();
        assert_eq!(
            facts.legal_representative.as_ref().unwrap().person_cid,
            person.to_vec()
        );
        assert!(crate::guard_institution(&raw, crate::InstitutionLayout::Names).is_err());
        assert_eq!(
            crate::guard_institution(&facts.encode(), crate::InstitutionLayout::Names)
                .unwrap()
                .encode(),
            facts.encode()
        );
        assert!(crate::guard_institution(&facts.encode(), crate::InstitutionLayout::Legacy).is_err());
        assert!(crate::guard_institution(&[raw.as_ref(), &[0]].concat(),
            crate::InstitutionLayout::Legacy
        ).is_err());
        assert_eq!(Identity::person_account(&person), Some(current));
        assert!(identity::CidByAccountId::<Runtime>::get(&old).is_none());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn migration_guard_layout_uses_real_value_types_and_rejects_unknown_schema() {
    let mut registry = scale_info::Registry::new();
    let old = registry.register_type(&scale_info::meta_type::<crate::migrations::OldInstitution>());
    let current = registry.register_type(&scale_info::meta_type::<
        entitybase::InstitutionInfo<
            u32,
            publicentity::AccountNameOf<Runtime>,
            publicentity::CidNumberOf<Runtime>,
        >,
    >());
    let unrelated = registry.register_type(&scale_info::meta_type::<u64>());
    let portable = registry.into();
    assert_eq!(crate::guard_institution_layout(&portable, old.id), Ok(crate::InstitutionLayout::Legacy));
    assert_eq!(
        crate::guard_institution_layout(&portable, current.id),
        Ok(crate::InstitutionLayout::Names)
    );
    assert!(crate::guard_institution_layout(&portable, unrelated.id).is_err());
    assert!(crate::guard_institution_layout(&portable, u32::MAX).is_err());
}

#[test]
fn migration_guard_entity_versions_accept_only_frame_initialized_targets() {
    use frame_support::traits::BeforeAllRuntimeMigrations;
    sp_io::TestExternalities::default().execute_with(|| {
        AllPalletsWithSystem::before_all_runtime_migrations();
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        for name in [b"PublicEntity".as_slice(), b"PrivateEntity".as_slice()] {
            let initialized = sp_io::storage::get(&prefix(name, b":__STORAGE_VERSION__:")).unwrap();
            assert_eq!(
                crate::guard_entity_versions(crate::InstitutionLayout::Names, &0u16.encode(), &initialized),
                Ok(())
            );
            assert!(crate::guard_entity_versions(crate::InstitutionLayout::Names, &[0], &initialized).is_err());
            assert!(crate::guard_entity_versions(crate::InstitutionLayout::Names, &0u16.encode(), &3u16.encode()).is_err());
            assert!(crate::guard_entity_versions(crate::InstitutionLayout::Names, &0u16.encode(), &[0]).is_err());
        }
        for (layout, expected, wrong) in [
            (crate::InstitutionLayout::Person, 1u16, 2u16),
            (crate::InstitutionLayout::Names, 2u16, 1u16),
        ] {
            assert_eq!(crate::guard_entity_versions(layout, &0u16.encode(), &expected.encode()), Ok(()));
            for value in [0u16, wrong, 3u16, u16::MAX] {
                assert!(crate::guard_entity_versions(layout, &0u16.encode(), &value.encode()).is_err());
            }
            let mut trailing = expected.encode();
            trailing.push(0);
            assert!(crate::guard_entity_versions(layout, &0u16.encode(), &trailing).is_err());
            assert!(crate::guard_entity_versions(layout, &[0, 0, 0], &expected.encode()).is_err());
        }
        for version in [1u16, 2u16] {
            assert!(crate::guard_entity_versions(crate::InstitutionLayout::Legacy, &0u16.encode(), &version.encode()).is_err());
        }
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn migration_guard_grandpa_namespace_keeps_schema_changes_visible_and_rejects_unknown_tables() {
    let key = prefix(b"GrandpaKeyChange", b"GrandpaKeyOwnerByKey");
    let expected = prefix(b"GrandpaKey", b"GrandpaKeyOwnerByKey");
    assert_eq!(
        crate::guard_migration_target(&key),
        Ok(Some(expected.to_vec()))
    );
    assert!(crate::guard_retired_key(&key));
    assert!(!crate::guard_retired_key(&expected));
    assert!(crate::guard_migration_target(&prefix(b"GrandpaKeyChange", b"Unknown")).is_err());
    assert!(crate::guard_migration_target(&sp_io::hashing::twox_128(b"GrandpaKeyChange")).is_err());
}

#[test]
fn migration_guard_phase_transition_only_advances_and_freezes_completion() {
    sp_io::TestExternalities::default().execute_with(|| {
        founder_fixture();
        let snapshot = || {
            [
                crate::migrations::PROGRESS.to_vec(),
                RESULT.to_vec(),
                crate::migrations::NAME_PROGRESS.to_vec(),
                crate::migrations::NAME_RESULT.to_vec(),
                prefix(b"PublicEntity", b":__STORAGE_VERSION__:").to_vec(),
                prefix(b"PrivateEntity", b":__STORAGE_VERSION__:").to_vec(),
            ]
            .into_iter()
            .filter_map(|key| sp_io::storage::get(&key).map(|value| (key, value.to_vec())))
            .collect::<std::collections::BTreeMap<_, _>>()
        };
        let before = snapshot();
        Institutions::on_runtime_upgrade();
        let start = snapshot();
        Institutions::step();
        let middle = snapshot();
        assert_ne!(start, middle);
        finish(80);
        let complete = snapshot();
        let check = |a: &std::collections::BTreeMap<Vec<u8>, Vec<u8>>,
                     b: &std::collections::BTreeMap<Vec<u8>, Vec<u8>>| {
            crate::guard_migration_transition(|k| a.get(k).cloned(), |k| b.get(k).cloned())
        };
        assert_eq!(check(&before, &start), Ok(()));
        assert_eq!(check(&start, &middle), Ok(()));
        assert_eq!(check(&middle, &complete), Ok(()));
        assert_eq!(check(&complete, &complete), Ok(()));
        assert!(check(&middle, &start).is_err());
        assert!(check(&middle, &before).is_err());
        assert!(check(&complete, &middle).is_err());
        let mut forged = complete.clone();
        let mut counts = Counts::decode_all(&mut complete[RESULT].as_slice()).unwrap();
        counts.missing_people += 1;
        forged.insert(RESULT.to_vec(), counts.encode());
        assert!(check(&complete, &forged).is_err());
    });
}

#[test]
fn migration_guard_checks_real_partial_assignment_batches_and_rejects_shadow_rows() {
    sp_io::TestExternalities::default().execute_with(|| {
        fixture();
        let spec = primitives::institution_constraints::member_composition_specs()[0];
        let cid = test_cid_number(spec.institution.cid_number.as_bytes());
        let role: publicentity::RoleCodeOf = spec.role_code.to_vec().try_into().unwrap();
        let mut role_key = storage_key(OLD, b"InstitutionRoles", &cid);
        add_key(&mut role_key, &role);
        sp_io::storage::set(
            &role_key,
            &OldRole {
                cid_number: cid.clone(),
                role_code: role.clone(),
                role_name: spec.role_name.to_vec().try_into().unwrap(),
                term_required: false,
                role_status: entitybase::InstitutionRoleStatus::Active,
            }
            .encode(),
        );
        let rows: Vec<_> = (0..spec.min_members)
            .map(|index| {
                let mut account = [0u8; 32];
                account[..4].copy_from_slice(&(index + 1000).to_le_bytes());
                OldAssignment {
                    cid_number: cid.clone(),
                    account_id: AccountId::new(account),
                    role_code: role.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                }
            })
            .collect();
        let bound = fixture_person(&rows[0].account_id, "CTZN");
        let mut source = storage_key(OLD, b"InstitutionRoleAssignments", &cid);
        add_key(&mut source, &role);
        let mut target = storage_key(b"PublicEntity", b"InstitutionRoleAssignments", &cid);
        add_key(&mut target, &role);
        sp_io::storage::set(&source, &rows.encode());
        Institutions::on_runtime_upgrade();
        let mut observed = false;
        for _ in 0..12 {
            Institutions::step();
            if let (Some(old), Some(new)) =
                (sp_io::storage::get(&source), sp_io::storage::get(&target))
            {
                observed = true;
                let read = |key: &[u8]| Ok(sp_io::storage::get(key).map(|v| v.to_vec()));
                let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
                assert_eq!(
                    crate::guard_migration_state(|k| sp_io::storage::get(k).map(|v| v.to_vec())),
                    Ok(crate::MigrationState::Running)
                );
                assert_eq!(
                    crate::guard_partial_assignments(&target, &old, &new, read),
                    Ok(())
                );
                let current: Vec<publicentity::InstitutionAssignmentOf<Runtime>> =
                    DecodeAll::decode_all(&mut new.as_ref()).unwrap();
                assert_eq!(current.len(), 1);
                assert_eq!(current[0].person_cid, bound);
                assert!(crate::guard_partial_assignments(&target, &old, &vec![0], read).is_err());
                assert!(crate::guard_partial_assignments(&source, &old, &new, read).is_err());
                assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
                break;
            }
        }
        assert!(observed, "真实105席任职产生有界中间状态");
    });
}

#[test]
fn entity_migration_rejects_invalid_founder_evidence_before_writing() {
    for failure in 0..4 {
        sp_io::TestExternalities::default().execute_with(|| {
            let (person, _, current) = founder_fixture();
            match failure {
                0 => identity::CidByAccountId::<Runtime>::remove(&current),
                1 => identity::CidRegistry::<Runtime>::mutate(&person, |record| {
                    record.as_mut().unwrap().status = identity::CidRecordStatus::Revoked
                }),
                2 => identity::CidRegistry::<Runtime>::mutate(&person, |record| {
                    record.as_mut().unwrap().registered_at = 1
                }),
                _ => {
                    let cid = test_cid_number(
                        primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION
                            .cid_number
                            .as_bytes(),
                    );
                    let key = storage_key(b"PrivateManage", b"Institutions", &cid);
                    let mut info = OldInstitution::decode_all(
                        &mut sp_io::storage::get(&key).unwrap().as_ref(),
                    )
                    .unwrap();
                    info.legal_representative.as_mut().unwrap().account_id =
                        AccountId::new([73; 32]);
                    sp_io::storage::set(&key, &info.encode());
                }
            }
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            assert!(std::panic::catch_unwind(Institutions::on_runtime_upgrade).is_err());
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
            assert!(!Institutions::ongoing());
        });
    }
}

#[test]
fn entity_migration_founder_target_conflict_does_not_write_any_new_seat() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (person, _, current) = founder_fixture();
        let cid = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let role: publicentity::RoleCodeOf = COMMITTEE.to_vec().try_into().unwrap();
        let mut key = storage_key(OLD, b"InstitutionRoleAssignments", &cid);
        add_key(&mut key, &role);
        sp_io::storage::set(
            &key,
            &vec![OldAssignment {
                cid_number: cid,
                account_id: current.clone(),
                role_code: role,
                term_start: 0,
                term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                assignment_source_ref: Default::default(),
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            }]
            .encode(),
        );
        Institutions::on_runtime_upgrade();
        for _ in 0..20 {
            let before = sp_io::storage::get(crate::migrations::PROGRESS);
            Institutions::step();
            if before == sp_io::storage::get(crate::migrations::PROGRESS) {
                break;
            }
        }
        assert!(Institutions::ongoing());
        assert!(!sp_io::storage::exists(RESULT));
        let registry = test_cid_number(
            primitives::governance_skeleton::federal_registry_institution()
                .cid_number
                .as_bytes(),
        );
        let role: publicentity::RoleCodeOf =
            primitives::governance_skeleton::province_commissioner_role_code(*b"GZ")
                .try_into()
                .unwrap();
        assert!(
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&registry, &role).is_empty()
        );
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Institutions::step();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        assert_eq!(Identity::person_account(&person), Some(current));
    });
}

#[test]
fn entity_migration_founder_assignments_resume_after_state_commit() {
    let mut ext = sp_io::TestExternalities::default();
    let (person, current) = ext.execute_with(|| {
        let (person, _, current) = founder_fixture();
        Institutions::on_runtime_upgrade();
        Institutions::step_with_budget(Weight::from_parts(20_000_000_000, 1_000_000));
        assert!(Institutions::ongoing());
        (person, current)
    });
    ext.commit_all().unwrap();
    ext.execute_with(|| {
        Institutions::on_runtime_upgrade();
        finish(80);
        assert_founder_assignments(&person, &current);
    });
}

#[test]
fn entity_migration_late_duplicate_or_full_seat_rolls_back_all_seven_replacements() {
    for duplicate in [true, false] {
        sp_io::TestExternalities::default().execute_with(|| {
            let (person, _, current) = founder_fixture();
            let judicial = primitives::governance_skeleton::fixed_institutions()
                .into_iter()
                .find(|entry| entry.code == primitives::cid::code::NJD)
                .unwrap();
            let cid = test_cid_number(judicial.cid_number.as_bytes());
            let role: publicentity::RoleCodeOf = if duplicate {
                primitives::governance_skeleton::ROLE_CODE_JUSTICE
            } else {
                primitives::governance_skeleton::ROLE_CODE_CHIEF_JUSTICE
            }
            .to_vec()
            .try_into()
            .unwrap();
            let account = if duplicate {
                current.clone()
            } else {
                AccountId::new([88; 32])
            };
            let retained_person = if duplicate {
                person.clone()
            } else {
                fixture_person(&account, "CTZN")
            };
            let mut key = storage_key(OLD, b"InstitutionRoleAssignments", &cid);
            add_key(&mut key, &role);
            sp_io::storage::set(
                &key,
                &vec![OldAssignment {
                    cid_number: cid.clone(),
                    account_id: account,
                    role_code: role.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                }]
                .encode(),
            );
            Institutions::on_runtime_upgrade();
            for _ in 0..80 {
                let before = sp_io::storage::get(crate::migrations::PROGRESS);
                Institutions::step();
                if before == sp_io::storage::get(crate::migrations::PROGRESS) {
                    break;
                }
            }
            assert!(Institutions::ongoing());
            assert!(!sp_io::storage::exists(RESULT));
            let nrc = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
            let committee: publicentity::RoleCodeOf = COMMITTEE.to_vec().try_into().unwrap();
            assert!(
                publicentity::InstitutionRoleAssignments::<Runtime>::get(&nrc, &committee)
                    .is_empty()
            );
            let registry = test_cid_number(
                primitives::governance_skeleton::federal_registry_institution()
                    .cid_number
                    .as_bytes(),
            );
            for province in [*b"GZ", *b"ZS"] {
                let r: publicentity::RoleCodeOf =
                    primitives::governance_skeleton::province_commissioner_role_code(province)
                        .try_into()
                        .unwrap();
                assert!(
                    publicentity::InstitutionRoleAssignments::<Runtime>::get(&registry, &r)
                        .is_empty()
                );
            }
            let retained = publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role);
            assert_eq!(retained.len(), 1);
            assert_eq!(retained[0].person_cid, retained_person);
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            Institutions::step();
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        });
    }
}

#[test]
#[ignore = "通过塔塔控制台显式传入最终区块的只读状态副本"]
fn entity_migration_replays_finalized_chain_state() {
    let path = std::env::var_os("CITIZENCHAIN_ENTITY_SNAPSHOT").expect("需要最终状态副本");
    let snapshot: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(snapshot["genesis"].as_str(), Some(GENESIS));
    let rows = snapshot["rows"].as_array().unwrap();
    let bytes =
        |value: &Value| hex::decode(value.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap();
    let version = sp_runtime::StateVersion::try_from(
        snapshot["version"]["stateVersion"].as_u64().unwrap() as u8,
    )
    .unwrap();
    let storage = sp_core::storage::Storage {
        top: rows
            .iter()
            .map(|row| (bytes(&row[0]), bytes(&row[1])))
            .collect(),
        ..Default::default()
    };
    let mut ext = sp_io::TestExternalities::new_with_state_version(storage, version);
    // 使用锁定SDK真实证明记录器只读枚举全部来源和目标；不绕过生产迁移预算。 / Enumerate all sources and targets read-only using the pinned SDK's actual proof recorder; do not bypass the production migration budget.
    let ((scanned, payload), proof) = ext.execute_and_prove(|| {
        let mut scanned = 0usize;
        let mut payload = 0usize;
        for (source, target, _) in crate::renamed_pallets() {
            let from = sp_io::hashing::twox_128(source.as_bytes());
            let to = sp_io::hashing::twox_128(target.as_bytes());
            let mut cursor = from.to_vec();
            while let Some(key) = sp_io::storage::next_key(&cursor).filter(|k| k.starts_with(&from))
            {
                let value = sp_io::storage::get(&key).unwrap();
                payload += value.len();
                scanned += 1;
                let target = [to.as_slice(), &key[16..]].concat();
                let _ = sp_io::storage::get(&target);
                cursor = key;
            }
        }
        (scanned, payload)
    });
    eprintln!(
        "前缀改名只读证明：{scanned}条、{payload}值字节、{}证明字节",
        proof.encoded_size()
    );
    ext.execute_with(|| {
        let bytes = |value: &Value| {
            hex::decode(value.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap()
        };
        for row in rows {
            sp_io::storage::set(&bytes(&row[0]), &bytes(&row[1]));
        }
        let version = sp_runtime::StateVersion::try_from(
            snapshot["version"]["stateVersion"].as_u64().unwrap() as u8,
        )
        .unwrap();
        assert_eq!(
            sp_io::storage::root(version),
            bytes(&snapshot["header"]["stateRoot"]),
            "完整只读副本必须先匹配最终区块状态根"
        );
        let genesis = Hash::from_slice(&bytes(&snapshot["genesis"]));
        frame_system::BlockHash::<Runtime>::insert(0, genesis);
        let issuance = Balances::total_issuance();
        let accounts: Vec<_> = frame_system::Account::<Runtime>::iter().collect();
        let history = |prefix: &[u8]| {
            let mut cursor = prefix.to_vec();
            let mut entries = Vec::new();
            while let Some(key) =
                sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(prefix))
            {
                let value = sp_io::storage::get(&key).unwrap();
                entries.push((key.clone(), value));
                cursor = key;
            }
            entries
        };
        let source_public = history(&prefix(b"PublicManage", b"Institutions")).len();
        let source_private = history(&prefix(b"PrivateManage", b"Institutions")).len();
        let source_accounts = history(&prefix(b"PublicManage", b"InstitutionAccounts")).len()
            + history(&prefix(b"PrivateManage", b"InstitutionAccounts")).len();
        let foundation = test_cid_number(
            primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION
                .cid_number
                .as_bytes(),
        );
        let original =
            sp_io::storage::get(&storage_key(b"PrivateManage", b"Institutions", &foundation))
                .unwrap();
        let person = OldInstitution::decode_all(&mut original.as_ref())
            .unwrap()
            .legal_representative
            .unwrap()
            .cid_number;
        <Runtime as frame_system::Config>::SingleBlockMigrations::on_runtime_upgrade();
        // 原岗位中当前已绑定的人员逐条保留；创世原五职和七个接替岗位另行精确断言。 / The currently bound personnel in the original position are retained one by one; the original five positions of Genesis and seven succession positions will be accurately asserted separately.
        let mut bound_rows = Vec::new();
        for public in [true, false] {
            let pallet = if public {
                b"PublicManage".as_slice()
            } else {
                b"PrivateManage".as_slice()
            };
            for (_, raw) in history(&prefix(pallet, b"InstitutionRoleAssignments")) {
                let rows: Vec<OldAssignment> = DecodeAll::decode_all(&mut raw.as_ref()).unwrap();
                for row in rows {
                    if let Some(person) = Identity::person_cid(&row.account_id) {
                        bound_rows.push((public, row, person));
                    }
                }
            }
        }
        let vote_prefix = sp_io::hashing::twox_128(b"VotingEngine");
        let internal_prefix = sp_io::hashing::twox_128(b"InternalVote");
        let vote_state = history(&vote_prefix);
        let internal_state = history(&internal_prefix);
        assert!(!history(&prefix(b"VotingEngine", b"VoterSnapshot")).is_empty());
        let blocks = finish(12_000);
        let raw = sp_io::storage::get(RESULT).unwrap();
        let counts = Counts::decode_all(&mut raw.as_ref()).unwrap();
        assert_eq!(counts.public, source_public as u64);
        assert_eq!(counts.private, source_private as u64);
        assert_eq!(counts.accounts, source_accounts as u64);
        let mut preserved = 0u64;
        for (public, old, person) in bound_rows {
            let rows = if public {
                publicentity::InstitutionRoleAssignments::<Runtime>::get(
                    &old.cid_number,
                    &old.role_code,
                )
            } else {
                privateentity::InstitutionRoleAssignments::<Runtime>::get(
                    &old.cid_number,
                    &old.role_code,
                )
            };
            assert_eq!(
                rows.iter()
                    .filter(|row| row.person_cid == person
                        && row.cid_number == old.cid_number
                        && row.role_code == old.role_code
                        && row.term_start == old.term_start
                        && row.term_end == old.term_end
                        && row.assignment_source == old.assignment_source
                        && row.assignment_source_ref == old.assignment_source_ref
                        && row.assignment_status == old.assignment_status)
                    .count(),
                1
            );
            preserved += 1;
        }
        assert_eq!(preserved, 37, "本批37个已登记账户各保留原岗位任职");
        assert_eq!(counts.assignments, 49, "37条原岗位任职及程伟12条任职");
        assert_eq!(counts.missing_people, 986);
        assert_eq!(System::block_hash(0), genesis);
        assert_eq!(
            counts.public,
            publicentity::Institutions::<Runtime>::iter().count() as u64
        );
        assert_eq!(
            counts.private,
            privateentity::Institutions::<Runtime>::iter().count() as u64
        );
        assert_eq!(
            counts.accounts,
            (publicentity::InstitutionAccounts::<Runtime>::iter().count()
                + privateentity::InstitutionAccounts::<Runtime>::iter().count()) as u64
        );
        assert_eq!(Balances::total_issuance(), issuance);
        for (wallet, old) in accounts {
            let new = frame_system::Account::<Runtime>::get(wallet);
            assert_eq!(new.nonce, old.nonce);
            assert_eq!(new.data, old.data);
            assert_eq!(new.providers, old.providers);
            assert_eq!(new.consumers, old.consumers);
            assert_eq!(new.sufficients, old.sufficients);
        }
        assert_eq!(history(&vote_prefix), vote_state);
        assert_eq!(history(&internal_prefix), internal_state);
        let current = Identity::person_account(&person).unwrap();
        assert_founder_assignments(&person, &current);
        eprintln!(
            "最终区块 {}，{} 步，汇总 {:?}",
            snapshot["at"], blocks, counts
        );
    });
}

const OLD_GRANDPA: &[u8] = b"GrandpaKeyChange";

fn grandpa_storage(pallet: &[u8]) -> std::collections::BTreeMap<Vec<u8>, Vec<u8>> {
    let prefix = sp_io::hashing::twox_128(pallet);
    let mut cursor = prefix.to_vec();
    let mut entries = std::collections::BTreeMap::new();
    while let Some(key) = sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(&prefix)) {
        entries.insert(key.clone(), sp_io::storage::get(&key).unwrap().to_vec());
        cursor = key;
    }
    entries
}

fn seed_old_grandpa_keys() -> (engingcore::CidNumber, [u8; 32]) {
    let mut result = None;
    for (index, institution) in COUNTRY_CB.iter().enumerate() {
        let cid = test_cid_number(institution.cid_number.as_bytes());
        let key = sp_core::ed25519::Pair::from_seed(&[(index + 1) as u8; 32])
            .public()
            .0;
        sp_io::storage::set(
            &storage_key(OLD_GRANDPA, b"CurrentGrandpaKeys", &cid),
            &key.encode(),
        );
        sp_io::storage::set(
            &storage_key(OLD_GRANDPA, b"GrandpaKeyOwnerByKey", &key),
            &cid.encode(),
        );
        if index == 0 {
            result = Some((cid, key));
        }
    }
    sp_io::storage::set(
        &prefix(OLD_GRANDPA, b":__STORAGE_VERSION__:"),
        &0u16.encode(),
    );
    result.unwrap()
}

fn assert_grandpa_prefix_moved() {
    let old = grandpa_storage(OLD_GRANDPA);
    assert!(old.len() >= 89);
    let consensus = grandpa_storage(b"Grandpa");
    crate::migrations::GrandpaKeys::on_runtime_upgrade();
    assert!(grandpa_storage(OLD_GRANDPA).is_empty());
    let mut expected: std::collections::BTreeMap<_, _> = old
        .into_iter()
        .map(|(old, value)| {
            let mut key = sp_io::hashing::twox_128(b"GrandpaKey").to_vec();
            key.extend_from_slice(&old[16..]);
            (key, value)
        })
        .collect();
    expected.insert(
        prefix(b"GrandpaKey", b":__STORAGE_VERSION__:").to_vec(),
        1u16.encode(),
    );
    assert_eq!(grandpa_storage(b"GrandpaKey"), expected);
    assert_eq!(grandpa_storage(b"Grandpa"), consensus);
    assert_eq!(
        grandpakey::CurrentGrandpaKeys::<Runtime>::iter().count(),
        COUNTRY_CB.len(),
    );
    for (cid, key) in grandpakey::CurrentGrandpaKeys::<Runtime>::iter() {
        assert_eq!(
            grandpakey::GrandpaKeyOwnerByKey::<Runtime>::get(key),
            Some(cid)
        );
    }
    let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
    crate::migrations::GrandpaKeys::on_runtime_upgrade();
    assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
}

#[test]
fn grandpa_key_migration_preserves_pending_recovery_nonce_and_consensus() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (cid, key) = seed_old_grandpa_keys();
        let new_key = sp_core::ed25519::Pair::from_seed(&[91; 32]).public().0;
        sp_io::storage::set(
            &storage_key(OLD_GRANDPA, b"ReservedGrandpaKeys", &new_key),
            &cid.encode(),
        );
        sp_io::storage::set(
            &storage_key(OLD_GRANDPA, b"NextGrandpaKeyProofNonce", &cid),
            &9u64.encode(),
        );
        sp_io::storage::set(
            &storage_key(OLD_GRANDPA, b"ActiveEmergencyRecoveryByInstitution", &cid),
            &47u128.encode(),
        );
        let pending = grandpakey::PendingGrandpaKeyChangeState {
            actor_cid_number: cid.clone(),
            initiator_account_id: AccountId::new([99; 32]),
            old_public_key: key,
            new_public_key: new_key,
            proof_nonce: 8,
            change_kind: grandpakey::GrandpaKeyChangeKind::EmergencyRecovery,
            proposal_id: Some(47),
            expected_set_id: 5,
            scheduled_at: 76u32,
            activate_at: 96u32,
        };
        sp_io::storage::set(
            &prefix(OLD_GRANDPA, b"PendingGrandpaKeyChange"),
            &pending.encode(),
        );
        sp_io::storage::set(&prefix(b"Grandpa", b"CurrentSetId"), &4u64.encode());
        let authorized: sp_consensus_grandpa::AuthorityList =
            vec![(sp_core::ed25519::Public::from_raw(key).into(), 1)];
        sp_io::storage::set(&prefix(b"Grandpa", b"Authorities"), &authorized.encode());

        assert_grandpa_prefix_moved();
        assert_eq!(Grandpa::grandpa_authorities(), authorized);
        assert_eq!(Grandpa::current_set_id(), 4);
        assert_eq!(
            grandpakey::NextGrandpaKeyProofNonce::<Runtime>::get(&cid),
            9
        );
        assert_eq!(
            grandpakey::PendingGrandpaKeyChange::<Runtime>::get(),
            Some(pending)
        );
    });
}

#[test]
fn grandpa_key_migration_rejects_target_collision_atomically() {
    sp_io::TestExternalities::default().execute_with(|| {
        let (cid, _) = seed_old_grandpa_keys();
        sp_io::storage::set(
            &storage_key(b"GrandpaKey", b"CurrentGrandpaKeys", &cid),
            &[13; 32],
        );
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let result = std::panic::catch_unwind(crate::migrations::GrandpaKeys::on_runtime_upgrade);
        assert!(result.is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
#[ignore = "通过塔塔控制台显式交付原链最终状态的 GRANDPA 存储副本"]
fn grandpa_key_migration_replays_finalized_authority_state() {
    let path = std::env::var_os("CITIZENCHAIN_GRANDPA_SNAPSHOT").expect("需原链状态副本");
    let state: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(state["genesis"].as_str(), Some(GENESIS));
    let bytes =
        |value: &Value| hex::decode(value.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap();
    sp_io::TestExternalities::default().execute_with(|| {
        for row in state["rows"].as_array().unwrap() {
            sp_io::storage::set(&bytes(&row[0]), &bytes(&row[1]));
        }
        assert_eq!(Grandpa::grandpa_authorities().len(), 1);
        assert_grandpa_prefix_moved();
        assert_eq!(Grandpa::grandpa_authorities().len(), 1);
        eprintln!(
            "GRANDPA 已核验最终区块 {}，44 对公钥索引与共识集合一致",
            state["at"]
        );
    });
}

/// 查看整个外部执行环境的原始状态，包含此次迁移不会触达的上游存储。 / View the original state of the entire external execution environment, including the upstream storage that will not be reached by this migration.
fn top_storage() -> std::collections::BTreeMap<Vec<u8>, Vec<u8>> {
    let mut cursor = Vec::new();
    let mut result = std::collections::BTreeMap::new();
    while let Some(key) = sp_io::storage::next_key(&cursor) {
        result.insert(key.clone(), sp_io::storage::get(&key).unwrap().to_vec());
        cursor = key;
    }
    result
}

fn expected_renamed_storage() -> (std::collections::BTreeMap<Vec<u8>, Vec<u8>>, usize) {
    let prefixes = crate::migrations::renamed_pallets().map(|(old, new, _)| {
        (
            sp_io::hashing::twox_128(old.as_bytes()),
            sp_io::hashing::twox_128(new.as_bytes()),
        )
    });
    let mut moved = 0;
    let expected = top_storage()
        .into_iter()
        .map(|(key, value)| {
            let key =
                if let Some((old, new)) = prefixes.iter().find(|(old, _)| key.starts_with(old)) {
                    moved += 1;
                    [new.as_slice(), &key[old.len()..]].concat()
                } else {
                    key
                };
            (key, value)
        })
        .collect();
    (expected, moved)
}

#[test]
fn first_party_prefix_move_keeps_storage_version_and_voting_engine() {
    sp_io::TestExternalities::default().execute_with(|| {
        let renamed = crate::migrations::renamed_pallets();
        assert!(!renamed
            .iter()
            .any(|(old, new, _)| *old == "VotingEngine" || *new == "EngingCore"));
        for (slot, (old, _, _)) in renamed.iter().enumerate() {
            let slot = slot as u32;
            sp_io::storage::set(
                &prefix(old.as_bytes(), b":__STORAGE_VERSION__:"),
                &1u16.encode(),
            );
            sp_io::storage::set(
                &storage_key(old.as_bytes(), b"Fixture", &slot.encode()),
                &slot.encode(),
            );
        }
        sp_io::storage::set(&prefix(b"VotingEngine", b"NextProposalId"), &7u128.encode());
        sp_io::storage::set(&prefix(b"Grandpa", b"CurrentSetId"), &12u64.encode());

        let legacy_square = prefix(b"SquarePost", b"Subscriptions");
        let current_square = prefix(b"Square", b"RenewalSchedule");
        sp_io::storage::set(&legacy_square, b"historical subscription");
        sp_io::storage::set(&current_square, b"historical renewal");
        assert_eq!(crate::guard_migration_target(&legacy_square).unwrap(), None);
        assert_eq!(crate::guard_migration_target(&current_square).unwrap(), None);

        let (expected, moved) = expected_renamed_storage();
        assert_eq!(moved, 30);
        crate::migrations::RenamePallets::on_runtime_upgrade();
        assert_eq!(top_storage(), expected);
        assert_eq!(VotingEngine::next_proposal_id(), 7);
        assert_eq!(Grandpa::current_set_id(), 12);
        crate::migrations::RenamePallets::on_runtime_upgrade();
        assert_eq!(top_storage(), expected);
    });
}

#[test]
fn first_party_prefix_move_rolls_back_all_pallets_on_nonmatching_target_key() {
    sp_io::TestExternalities::default().execute_with(|| {
        sp_io::storage::set(&prefix(b"OnchainTransaction", b"Nonce"), &[11]);
        sp_io::storage::set(&prefix(b"AddressRegistry", b"Old"), &[22]);
        sp_io::storage::set(&prefix(b"Address", b"DifferentTargetKey"), &[33]);
        let before = top_storage();
        let result = std::panic::catch_unwind(crate::migrations::RenamePallets::on_runtime_upgrade);
        assert!(result.is_err());
        assert_eq!(top_storage(), before);
    });
}

#[test]
fn first_party_prefix_move_rejects_oversized_proof_without_any_write() {
    sp_io::TestExternalities::default().execute_with(|| {
        let budget = crate::configs::RuntimeBlockWeights::get()
            .max_block
            .proof_size()
            / 4;
        sp_io::storage::set(&prefix(b"OnchainTransaction", b"Small"), &[1]);
        let key = prefix(b"AddressRegistry", b"Large");
        let value = vec![7; (budget / 2) as usize];
        sp_io::storage::set(&key, &value);
        let before = top_storage();
        assert!(
            std::panic::catch_unwind(crate::migrations::RenamePallets::on_runtime_upgrade).is_err()
        );
        assert_eq!(top_storage(), before, "所有来源和目标在预算拒绝后保持原样");
    });
}

#[test]
fn prefix_migrations_accept_only_frame_initialized_version_keys() {
    use frame_support::traits::BeforeAllRuntimeMigrations;

    sp_io::TestExternalities::default().execute_with(|| {
        for (old, _, _) in crate::migrations::renamed_pallets() {
            sp_io::storage::set(
                &prefix(old.as_bytes(), b":__STORAGE_VERSION__:"),
                &0u16.encode(),
            );
            sp_io::storage::set(&prefix(old.as_bytes(), b"Fixture"), &[1, 2, 3]);
        }
        let (cid, _) = seed_old_grandpa_keys();
        // 与 Executive 相同：FRAME 先初始化所有新注册名，再运行本链迁移。 / Same as Executive: FRAME initializes all new registered names first, and then runs this chain migration.
        AllPalletsWithSystem::before_all_runtime_migrations();
        crate::migrations::RenamePallets::on_runtime_upgrade();
        for (old, new, _) in crate::migrations::renamed_pallets() {
            assert!(sp_io::storage::get(&prefix(old.as_bytes(), b"Fixture")).is_none());
            assert_eq!(
                sp_io::storage::get(&prefix(new.as_bytes(), b"Fixture"))
                    .unwrap()
                    .as_ref(),
                &[1, 2, 3]
            );
            // 框架刚写的代码版本不能冒充旧模块的实际存储版本。 / The newly written code version of the framework cannot pretend to be the actual storage version of the old module.
            assert_eq!(
                unhashed::get::<u16>(&prefix(new.as_bytes(), b":__STORAGE_VERSION__:")),
                Some(0)
            );
        }
        crate::migrations::GrandpaKeys::on_runtime_upgrade();
        assert!(grandpakey::CurrentGrandpaKeys::<Runtime>::contains_key(cid));
        assert_eq!(StorageVersion::get::<GrandpaKey>(), StorageVersion::new(1));
    });
    for invalid_value in [vec![0xff, 0xff], vec![0]] {
        sp_io::TestExternalities::default().execute_with(|| {
            sp_io::storage::set(&prefix(b"OnchainTransaction", b"Fixture"), &[1]);
            sp_io::storage::set(
                &prefix(b"Onchain", b":__STORAGE_VERSION__:"),
                &invalid_value,
            );
            let before = top_storage();
            assert!(
                std::panic::catch_unwind(crate::migrations::RenamePallets::on_runtime_upgrade)
                    .is_err()
            );
            assert_eq!(top_storage(), before);
        });
    }
}

#[test]
#[ignore = "通过塔塔控制台显式交付现网最终区块的只读前缀快照"]
fn first_party_prefix_move_replays_finalized_state_and_keeps_upstream() {
    let path = std::env::var_os("CITIZENCHAIN_PALLET_SNAPSHOT").expect("需要最终状态副本");
    let snapshot: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(snapshot["genesis"].as_str(), Some(GENESIS));
    let bytes =
        |value: &Value| hex::decode(value.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap();

    sp_io::TestExternalities::default().execute_with(|| {
        for row in snapshot["rows"].as_array().unwrap() {
            sp_io::storage::set(&bytes(&row[0]), &bytes(&row[1]));
        }
        let (expected, moved) = expected_renamed_storage();
        assert!(moved > 0);
        let observed = crate::migrations::RenamePallets::on_runtime_upgrade();
        assert_eq!(top_storage(), expected);
        crate::migrations::RenamePallets::on_runtime_upgrade();
        assert_eq!(top_storage(), expected);
        eprintln!(
            "最终区块 {} 的 {} 个键原地迁移，参考权重 {:?}",
            snapshot["at"], moved, observed
        );
    });
}

/// 必须交付完整最终状态和本轮候选；普通单元测试不连接节点，也不隐式下载候选。 / The complete final state and this round of candidates must be delivered; ordinary unit tests do not connect nodes and do not implicitly download candidates.
/// 所有业务迁移均由真实 Wasm API 执行，原生环境仅负责迁移前后对账。 / All business migrations are performed by the real Wasm API, and the native environment is only responsible for reconciliation before and after migration.
#[test]
#[ignore = "通过塔塔控制台显式交付全量最终状态与本轮 Wasm 候选"]
fn full_state_wasm_migration_replay() {
    sp_tracing::try_init_simple();
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::{traits::Header as _, StateVersion, Storage};
    use sp_state_machine::{Backend, IterArgs, OverlayedChanges, StateMachine};
    use std::{
        borrow::Cow,
        cell::Cell,
        collections::BTreeMap,
        io::Write,
        time::{Duration, Instant},
    };

    type BackendState = sc_client_db::BenchmarkingState<BlakeTwo256>;
    let path = std::env::var_os("CITIZENCHAIN_FULL_SNAPSHOT").expect("需要完整最终状态");
    let snapshot: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(snapshot["genesis"].as_str(), Some(GENESIS));
    assert!(snapshot["children"].as_array().unwrap().is_empty());
    let bytes =
        |value: &Value| hex::decode(value.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap();
    let rows = snapshot["rows"].as_array().unwrap();
    assert!(rows.len() > 500_000, "禁止以机构样本代替完整状态");
    let original: BTreeMap<_, _> = rows
        .iter()
        .map(|row| (bytes(&row[0]), bytes(&row[1])))
        .collect();
    assert_eq!(original.len(), rows.len(), "快照不得包含重复键");
    // 为真实节点的隔离RPC验收交付近期归档；只保存一个完整基点和后续真实状态差量。 / For the isolated RPC acceptance and delivery of the real node, the recent archiving; only one complete base point and the subsequent real status difference are kept.
    // 末尾完成记录必须在全部业务对账通过后写入，不能将中断现场当作通过的检查点。 / The final completion record must be written after all business reconciliations are passed, and the interrupted workspace cannot be treated as a passing checkpoint.
    let mut archive = std::env::var_os("CITIZENCHAIN_REPLAY_ARCHIVE").map(|path| {
        let first = std::env::var("CITIZENCHAIN_REPLAY_ARCHIVE_FROM")
            .expect("归档起点必须显式交付")
            .parse::<u32>()
            .unwrap();
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        (first, std::io::BufWriter::new(file))
    });
    let state_version =
        StateVersion::try_from(snapshot["version"]["stateVersion"].as_u64().unwrap() as u8)
            .unwrap();
    // SDK 计量后端的构造器固定采用 V1；从空后端按原链真实 V0 布局导入， / The constructor of the SDK measurement back-end is fixedly V1; from the empty back-end, it is imported according to the real V0 layout of the original chain,
    // 避免重编码长值节点而改变状态根，也不改动锁定 SDK。 / Avoid recoding long-value nodes to change the state root, and do not change the pinned SDK.
    let backend = BackendState::new(Storage::default(), None, true, true).unwrap();
    let (root, transaction) = backend.storage_root(
        original
            .iter()
            .map(|(key, value)| (key.as_slice(), Some(value.as_slice()))),
        state_version,
    );
    backend
        .commit(root, transaction, Vec::new(), Vec::new())
        .unwrap();
    assert_eq!(root.as_bytes(), bytes(&snapshot["header"]["stateRoot"]));

    // 先验证未替换代码时的真实状态根；仅离线后端接收候选，不写真实链。 / Verify the real state root when the code is not replaced first; only the offline back-end receives the candidate, not the real chain.
    let candidate =
        std::fs::read(std::env::var_os("CITIZENCHAIN_REPLAY_WASM").expect("需要本轮 Wasm 候选"))
            .unwrap();
    let fetcher = WrappedRuntimeCode(Cow::Borrowed(&candidate));
    let code = RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_io::hashing::blake2_256(&candidate).to_vec(),
    };
    let mut overlay = OverlayedChanges::<BlakeTwo256>::default();
    overlay.set_storage(b":code".to_vec(), Some(candidate.clone()));
    // 单独加入公开合成测试账户，用真实 V5 ML-DSA 备注交易组成非空区块。 / Join the public synthetic test account separately and use the real V5 ML-DSA note transaction to form a non-empty block.
    // 原链账户、机构、任职和历史不改；原状态根已在加入夹具前逐字节核对。 / The original chain account, institution, position and history have not been changed; the original status root has been checked by byte before adding fixtures.
    let child = [0x5c; 32];
    let public = mldsa::public_key(&child);
    let signer = AccountId::new(mldsa::account_id(&public));
    let signer_key = frame_system::Account::<Runtime>::hashed_key_for(&signer);
    assert!(!original.contains_key(&signer_key));
    let funding = 1_000_000u128;
    let mut account =
        frame_system::AccountInfo::<Nonce, pallet_balances::AccountData<Balance>>::default();
    account.providers = 1;
    account.data.free = funding;
    overlay.set_storage(signer_key, Some(account.encode()));
    let issuance_key = prefix(b"Balances", b"TotalIssuance").to_vec();
    let expected_issuance =
        u128::decode_all(&mut original[&issuance_key].as_slice()).unwrap() + funding;
    overlay.set_storage(issuance_key.clone(), Some(expected_issuance.encode()));
    let commit = |overlay: &mut OverlayedChanges<BlakeTwo256>| {
        let changes = overlay
            .drain_storage_changes(&backend, state_version)
            .unwrap();
        let proof = backend.proof_size().expect("必须启用真实证明记录");
        let delta = changes.main_storage_changes.clone();
        backend
            .commit(
                changes.transaction_storage_root,
                changes.transaction,
                changes.main_storage_changes,
                changes.child_storage_changes,
            )
            .unwrap();
        (proof, delta)
    };
    commit(&mut overlay);
    let mut executor =
        sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::builder().build();
    // API耗时含执行器编译和宿主调用，单独排除测试签名、提交及归档。 / API is time-consuming, including actuator compilation and host call, and excludes test signatures, submissions and archiving separately.
    let api_elapsed = Cell::new(Duration::ZERO);
    let invoke = |executor: &sc_executor::WasmExecutor<sp_io::SubstrateHostFunctions>,
                  overlay: &mut OverlayedChanges<BlakeTwo256>,
                  method: &str,
                  data: &[u8]| {
        let started = Instant::now();
        let output = StateMachine::new(
            &backend,
            overlay,
            executor,
            method,
            data,
            &mut Default::default(),
            &code,
            CallContext::Offchain,
        )
        .execute()
        .unwrap_or_else(|error| panic!("真实 Wasm API {method} 失败：{error:?}"));
        api_elapsed.set(api_elapsed.get() + started.elapsed());
        output
    };
    let version = sp_version::RuntimeVersion::decode_all(
        &mut invoke(&executor, &mut overlay, "Core_version", &[]).as_slice(),
    )
    .unwrap();
    assert_eq!(version.spec_version, 8);
    assert_eq!(version.transaction_version, 7);
    assert_eq!(version.state_version(), state_version);
    assert_eq!(
        invoke(
            &executor,
            &mut overlay,
            "ChainIdentityApi_genesis_hash",
            &[]
        ),
        bytes(&snapshot["genesis"])
    );
    let saved = |prefix: &[u8]| -> BTreeMap<Vec<u8>, Vec<u8>> {
        original
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    };
    let source_public = saved(&prefix(b"PublicManage", b"Institutions")).len();
    let source_private = saved(&prefix(b"PrivateManage", b"Institutions")).len();
    let source_accounts = saved(&prefix(b"PublicManage", b"InstitutionAccounts")).len()
        + saved(&prefix(b"PrivateManage", b"InstitutionAccounts")).len();
    assert_eq!(
        (source_public, source_private, source_accounts),
        (49_593, 1, 99_234)
    );
    let system_accounts = saved(&prefix(b"System", b"Account"));
    let mut voting = None;
    let old_snapshots = saved(&prefix(b"VotingEngine", b"VoterSnapshot"))
        .into_values()
        .collect::<Vec<_>>();
    assert!(!old_snapshots.is_empty());
    let grandpa = saved(&sp_io::hashing::twox_128(b"Grandpa"));
    let grandpa_keys = saved(&sp_io::hashing::twox_128(OLD_GRANDPA));
    let timestamp =
        u64::decode_all(&mut original[&prefix(b"Timestamp", b"Now").to_vec()].as_slice()).unwrap();
    let mut parent = Hash::from_slice(&bytes(&snapshot["at"]));
    let first = u32::from_str_radix(
        snapshot["header"]["number"]
            .as_str()
            .unwrap()
            .trim_start_matches("0x"),
        16,
    )
    .unwrap()
        + 1;
    let mut measurements = Vec::new();
    let mut resumed = false;
    let mut completed = false;
    let call = RuntimeCall::System(frame_system::Call::remark {
        remark: b"migration-replay".to_vec(),
    });
    let mut implicit_ext = sp_io::TestExternalities::default();
    let implicit = implicit_ext.execute_with(|| {
        use pallet_revive::evm::runtime::EthExtra;
        use sp_runtime::traits::TransactionExtension;
        frame_system::BlockHash::<Runtime>::insert(
            0,
            Hash::from_slice(&bytes(&snapshot["genesis"])),
        );
        let mut checks: TxExtension = EthExtraImpl::get_eth_extension(0, 0);
        (checks.11).0 = Default::default();
        let mut implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
        implicit.3 = version.spec_version;
        implicit.4 = version.transaction_version;
        implicit
    });
    for step in 0..12_000u32 {
        // 丢弃执行器缓存后仅凭已提交后端继续，检验升级和续跑不会依赖进程内状态。 / After discarding the actuator cache, only the submitted back-end will continue, and the check upgrade and continuation will not depend on the in-process state.
        if step == 32 {
            executor =
                sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::builder().build();
            resumed = true;
        }
        backend.reset_read_write_count();
        backend.recorder().unwrap().reset();
        api_elapsed.set(Duration::ZERO);
        let started = Instant::now();
        let header = Header::new(
            first + step,
            Default::default(),
            Default::default(),
            parent,
            Default::default(),
        );
        let mode = sp_runtime::ExtrinsicInclusionMode::decode_all(
            &mut invoke(
                &executor,
                &mut overlay,
                "Core_initialize_block",
                &header.encode(),
            )
            .as_slice(),
        )
        .unwrap();
        let inherent: UncheckedExtrinsic = generic::UncheckedExtrinsic::new_bare(
            RuntimeCall::Timestamp(pallet_timestamp::Call::set {
                now: timestamp + u64::from(step + 1) * 2,
            }),
        )
        .into();
        let applied = sp_runtime::ApplyExtrinsicResult::decode_all(
            &mut invoke(
                &executor,
                &mut overlay,
                "BlockBuilder_apply_extrinsic",
                &inherent.encode(),
            )
            .as_slice(),
        )
        .unwrap();
        assert_eq!(applied, Ok(Ok(())));
        use pallet_revive::evm::runtime::EthExtra;
        let mut checks: TxExtension = EthExtraImpl::get_eth_extension(step, 0);
        (checks.11).0 = Default::default();
        let encoded = mldsa::sign_transaction(
            &child,
            &(call.clone(), checks.clone(), implicit.clone()).encode(),
            step > 0,
            &checks.encode(),
            &call.encode(),
        )
        .unwrap();
        let signed = sp_runtime::ApplyExtrinsicResult::decode_all(
            &mut invoke(
                &executor,
                &mut overlay,
                "BlockBuilder_apply_extrinsic",
                &encoded,
            )
            .as_slice(),
        )
        .unwrap();
        assert_eq!(signed, Ok(Ok(())), "维护块必须接纳真实签名交易");
        let finalized = Header::decode_all(
            &mut invoke(&executor, &mut overlay, "BlockBuilder_finalize_block", &[]).as_slice(),
        )
        .unwrap();
        parent = finalized.hash();
        let (proof, delta) = commit(&mut overlay);
        // 只统计区块执行与提交；归档全量枚举不是 Runtime 读取。 / Only count block execution and submission; archive full enumeration is not Runtime reading.
        let counts = backend.read_write_count();
        let charged = frame_system::ConsumedWeight::decode_all(
            &mut backend
                .storage(&frame_system::BlockWeight::<Runtime>::hashed_key())
                .unwrap()
                .expect("区块必须保存实际登记权重")
                .as_slice(),
        )
        .unwrap()
        .total();
        let maximum = crate::configs::RuntimeBlockWeights::get().max_block;
        assert!(
            u64::from(proof) <= charged.proof_size(),
            "实际证明不得超过已登记的区块权重：{proof} > {}",
            charged.proof_size()
        );
        assert!(
            u64::from(proof) <= maximum.proof_size() / 4,
            "专用维护块的真实证明必须落在原四分之一预算内：{proof}"
        );
        if let Some((from, writer)) = archive.as_mut() {
            if first + step >= *from {
                let state = if first + step == *from {
                    Some(
                        backend
                            .pairs(IterArgs::default())
                            .unwrap()
                            .map(Result::unwrap)
                            .map(|(key, value)| (hex::encode(key), hex::encode(value)))
                            .collect::<Vec<_>>(),
                    )
                } else {
                    None
                };
                let changes = delta
                    .into_iter()
                    .map(|(key, value)| (hex::encode(key), value.map(hex::encode)))
                    .collect::<Vec<_>>();
                serde_json::to_writer(&mut *writer, &serde_json::json!({
                    "header": hex::encode(finalized.encode()), "state": state, "changes": changes,
                    "body": [hex::encode(inherent.encode()), hex::encode(&encoded)],
                })).unwrap();
                writer.write_all(b"\n").unwrap();
            }
        }
        if step == 0 {
            let vote_prefix = sp_io::hashing::twox_128(b"VotingEngine");
            let mut args = IterArgs::default();
            args.prefix = Some(&vote_prefix);
            voting = Some(
                backend
                    .pairs(args)
                    .unwrap()
                    .map(Result::unwrap)
                    .collect::<BTreeMap<_, _>>(),
            );
        }
        measurements.push(serde_json::json!({
            "block": first + step, "micros": started.elapsed().as_micros(),
            "wasm_api_micros": api_elapsed.get().as_micros(),
            "header": hex::encode(finalized.encode()),
            "proof_bytes": proof, "reads": counts.0, "repeat_reads": counts.1,
            "charged_proof_bytes": charged.proof_size(),
            "writes": counts.2, "repeat_writes": counts.3,
        }));
        let mut controls = IterArgs::default();
        controls.prefix = Some(b":citizenchain:");
        let control = backend
            .pairs(controls)
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut status = sp_io::TestExternalities::new(Storage {
            top: control,
            ..Default::default()
        });
        completed = status.execute_with(|| {
            !Institutions::pending()
                && !crate::evm_accounts::BackfillEvmAccounts::pending()
                && !sp_io::storage::exists(b":citizenchain:entity-migration:evm-deferred:v1")
        });
        if step % 100 == 0 || completed {
            eprintln!(
                "Wasm 排演区块 {}：模式 {:?}，读写 {:?}，证明 {} 字节",
                first + step,
                mode,
                counts,
                proof
            );
        }
        if completed {
            assert!(matches!(
                mode,
                sp_runtime::ExtrinsicInclusionMode::AllExtrinsics
            ));
            break;
        }
    }
    assert!(
        completed && resumed,
        "完整迁移及 EVM 回填必须有界完成并跨执行器恢复"
    );
    let final_rows: BTreeMap<_, _> = backend
        .pairs(IterArgs::default())
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let final_saved = |prefix: &[u8]| -> BTreeMap<Vec<u8>, Vec<u8>> {
        final_rows
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    };
    // 即使后续对账失败也保留真实计量，只有全部断言完成后才标记通过。 / Even if the subsequent reconciliation fails, the real measurement will be retained, and only after all assertions are completed will it be marked as approved.
    let output = std::env::var_os("CITIZENCHAIN_REPLAY_REPORT").expect("需要计量结果路径");
    std::fs::write(&output, serde_json::to_vec_pretty(&serde_json::json!({
        "passed": false, "at": snapshot["at"], "wasm_hash": hex::encode(&code.hash),
        "spec_version": version.spec_version, "transaction_version": version.transaction_version,
        "source_keys": rows.len(), "resumed": resumed, "synthetic_signed_account": true,
        "blocks": measurements,
    })).unwrap()).unwrap();
    let mut final_accounts = final_saved(&prefix(b"System", b"Account"));
    assert_eq!(final_accounts.len(), system_accounts.len() + 1);
    let synthetic = final_accounts
        .remove(&frame_system::Account::<Runtime>::hashed_key_for(&signer))
        .unwrap();
    let synthetic =
        frame_system::AccountInfo::<Nonce, pallet_balances::AccountData<Balance>>::decode_all(
            &mut synthetic.as_slice(),
        )
        .unwrap();
    assert_eq!(synthetic.nonce, measurements.len() as u32);
    assert_eq!(synthetic.data.free, funding);
    assert!(
        final_accounts == system_accounts,
        "原链账户数据、nonce及引用必须逐字节不变"
    );
    assert_eq!(final_rows[&issuance_key], expected_issuance.encode());
    let mut expected_voting = voting.unwrap();
    let mut history = sp_io::TestExternalities::new(Storage {
        top: expected_voting.clone(),
        ..Default::default()
    });
    let expired = history.execute_with(|| {
        let mut keys = engingcore::ExecutionRetryDeadlines::<Runtime>::iter()
            .filter(|(deadline, _)| *deadline <= first + measurements.len() as u32 - 1)
            .map(|(deadline, ids)| {
                // 正常区块会消费已到期的历史重试桶；只允许预检确认的终态引用， / Normal blocks will consume the expired historical retry bucket; only the final state reference of pre-checking confirmation is allowed,
                // 原提案、票据、计票及21703清理安排仍逐字节对账。 / The original proposal, bills, counting and 21703 clearance arrangements are still reconciled by byte.
                assert!(ids
                    .iter()
                    .all(|id| engingcore::Proposals::<Runtime>::get(id).is_some_and(
                        |proposal| matches!(
                            proposal.status,
                            engingcore::STATUS_EXECUTED
                                | engingcore::STATUS_REJECTED
                                | engingcore::STATUS_EXECUTION_FAILED
                        )
                    )));
                engingcore::ExecutionRetryDeadlines::<Runtime>::hashed_key_for(deadline)
            })
            .collect::<Vec<_>>();
        for (deadline, ids) in engingcore::ProposalsByExpiry::<Runtime>::iter() {
            if deadline <= first + measurements.len() as u32 - 1 {
                assert!(ids
                    .iter()
                    .all(|id| engingcore::Proposals::<Runtime>::get(id).is_some_and(
                        |proposal| matches!(
                            proposal.status,
                            engingcore::STATUS_EXECUTED
                                | engingcore::STATUS_REJECTED
                                | engingcore::STATUS_EXECUTION_FAILED
                        )
                    )));
                keys.push(engingcore::ProposalsByExpiry::<Runtime>::hashed_key_for(
                    deadline,
                ));
            }
        }
        keys
    });
    for key in &expired {
        assert!(expected_voting.remove(key).is_some());
    }
    assert!(
        final_saved(&sp_io::hashing::twox_128(b"VotingEngine")) == expected_voting,
        "历史提案、票据、计票和清理安排必须不变；仅消费已到期终态期限索引"
    );
    assert_eq!(
        final_saved(&prefix(b"VotingEngine", b"VoterSnapshot"))
            .into_values()
            .collect::<Vec<_>>(),
        old_snapshots
    );
    assert_eq!(final_saved(&sp_io::hashing::twox_128(b"Grandpa")), grandpa);
    let mut moved_grandpa: BTreeMap<_, _> = grandpa_keys
        .into_iter()
        .map(|(key, value)| {
            (
                [
                    sp_io::hashing::twox_128(b"GrandpaKey").as_slice(),
                    &key[16..],
                ]
                .concat(),
                value,
            )
        })
        .collect();
    moved_grandpa.insert(
        prefix(b"GrandpaKey", b":__STORAGE_VERSION__:").to_vec(),
        StorageVersion::new(1).encode(),
    );
    assert_eq!(
        final_saved(&sp_io::hashing::twox_128(b"GrandpaKey")),
        moved_grandpa
    );
    let mut final_ext = sp_io::TestExternalities::new(Storage {
        top: final_rows.clone(),
        ..Default::default()
    });
    final_ext.execute_with(|| {
        let counts = unhashed::get::<Counts>(RESULT).unwrap();
        assert_eq!(counts.public, source_public as u64);
        assert_eq!(counts.private, source_private as u64);
        assert_eq!(counts.accounts, source_accounts as u64);
        assert_eq!(counts.assignments, 49);
        assert_eq!(counts.missing_people, 986);
        assert_eq!(
            publicentity::Institutions::<Runtime>::iter().count(),
            source_public
        );
        assert_eq!(
            privateentity::Institutions::<Runtime>::iter().count(),
            source_private
        );
        assert_eq!(
            publicentity::InstitutionAccounts::<Runtime>::iter().count()
                + privateentity::InstitutionAccounts::<Runtime>::iter().count(),
            source_accounts
        );
        let person = test_cid_number(
            primitives::cid::country::citizenchain::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER
                .as_bytes(),
        );
        let current = Identity::person_account(&person).unwrap();
        assert_founder_assignments(&person, &current);
        assert_eq!(
            identity::BindingRevisionByCid::<Runtime>::get(&person),
            Some(2)
        );
        assert_eq!(Grandpa::grandpa_authorities().len(), 1);
        assert_eq!(System::account_nonce(&signer), measurements.len() as u32);
        assert_eq!(Balances::free_balance(&signer), funding);
        assert!(unhashed::get::<bool>(b":citizenchain:evm-account-mapping:v1").unwrap());
        use pallet_revive::{AccountId32Mapper, AddressMapper};
        let mut mapped = std::collections::BTreeSet::new();
        mapped.extend(
            frame_system::Account::<Runtime>::iter_keys().filter(|account| account != &signer),
        );
        mapped.extend(publicentity::AccountRegisteredCid::<Runtime>::iter_keys());
        mapped.extend(privateentity::AccountRegisteredCid::<Runtime>::iter_keys());
        mapped.extend(identity::CidByAccountId::<Runtime>::iter_keys());
        assert!(mapped.len() >= source_accounts);
        for account in &mapped {
            if !AccountId32Mapper::<Runtime>::is_eth_derived(account) {
                assert!(
                    AccountId32Mapper::<Runtime>::is_mapped(account),
                    "原链登记账户缺少EVM映射"
                );
                assert_eq!(
                    AccountId32Mapper::<Runtime>::to_account_id(
                        &AccountId32Mapper::<Runtime>::to_address(account)
                    ),
                    *account
                );
            }
        }
        eprintln!("已逐项核验 {} 个原链账户的 EVM 映射", mapped.len());
        eprintln!("完整 Wasm 对账通过：{:?}", counts);
    });
    if let Some(path) = std::env::var_os("CITIZENCHAIN_REPLAY_STATE") {
        // 只给后续隔离RPC测试交付已完成全部对账的公开状态；不是主链升级或共识证明。 / Only the public status of completing all reconciliations is delivered to the subsequent isolated RPC test; it is not the main chain upgrade or consensus certificate.
        let rows = final_rows
            .iter()
            .map(|(key, value)| {
                [
                    format!("0x{}", hex::encode(key)),
                    format!("0x{}", hex::encode(value)),
                ]
            })
            .collect::<Vec<_>>();
        std::fs::write(
            path,
            serde_json::to_vec(&serde_json::json!({
                "genesis": snapshot["genesis"], "source_at": snapshot["at"],
                "last_hash": format!("0x{}", hex::encode(parent.as_bytes())),
                "rows": rows, "synthetic_signed_account": true,
            }))
            .unwrap(),
        )
        .unwrap();
    }
    if let Some((from, mut writer)) = archive {
        assert!(
            measurements.last().unwrap()["block"].as_u64().unwrap() >= u64::from(from) + 256,
            "真实RPC近期窗口必须具有全部执行父状态"
        );
        serde_json::to_writer(
            &mut writer,
            &serde_json::json!({
                "complete": true, "genesis": snapshot["genesis"],
                "last_hash": format!("0x{}", hex::encode(parent.as_bytes())),
                "wasm_hash": hex::encode(&code.hash),
            }),
        )
        .unwrap();
        writer.write_all(b"\n").unwrap();
        writer.flush().unwrap();
    }
    std::fs::write(
        output,
        serde_json::to_vec_pretty(&serde_json::json!({
        "passed": true, "at": snapshot["at"], "wasm_hash": hex::encode(&code.hash), "spec_version": version.spec_version,
            "transaction_version": version.transaction_version, "source_keys": rows.len(),
            "resumed": resumed, "synthetic_signed_account": true, "blocks": measurements,
        }))
        .unwrap(),
    )
    .unwrap();
}

// v9六字段记录与冻结旧格式分别验证，禁止因法代已用人员CID就按十字段解码。
// Verify deployed six-field records separately from frozen records, including person-CID representatives.
fn names_fixture() -> Vec<(Vec<u8>, crate::migrations::PersonInstitution)> {
    use crate::migrations::PersonInstitution;
    let rows: Vec<_> = COUNTRY_CB
        .iter()
        .take(2)
        .map(|entry| {
            let cid = test_cid_number(entry.cid_number.as_bytes());
            let name = primitives::cid::official_derive::builtin_institution_name(&cid).unwrap();
            let row = PersonInstitution {
                cid_full_name: name.full_name.into_bytes().try_into().unwrap(),
                cid_short_name: name.short_name.into_bytes().try_into().unwrap(),
                town_code: Default::default(),
                legal_representative: None,
                institution_code: primitives::cid::code::institution_code_from_cid_number(
                    entry.cid_number,
                )
                .unwrap(),
                created_at: 0,
            };
            let key = storage_key(b"PublicEntity", b"Institutions", &cid);
            sp_io::storage::set(&key, &row.encode());
            (key, row)
        })
        .collect();
    StorageVersion::new(1).put::<PublicEntity>();
    StorageVersion::new(1).put::<PrivateEntity>();
    unhashed::put(RESULT, &Counts::default());
    rows
}

#[test]
fn names_layout_distinguishes_deployed_person_records_and_rejects_wrong_shape() {
    use crate::{migrations::PersonInstitution, InstitutionLayout};
    let mut registry = scale_info::Registry::new();
    let person = registry.register_type(&scale_info::meta_type::<PersonInstitution>());
    assert_eq!(
        crate::guard_institution_layout(&registry.into(), person.id),
        Ok(InstitutionLayout::Person)
    );
    sp_io::TestExternalities::default().execute_with(|| {
        let (_, mut row) = names_fixture().remove(0);
        row.legal_representative = Some(entitybase::LegalRepresentative {
            family_name: b"fixture".to_vec().try_into().unwrap(),
            given_name: b"person".to_vec().try_into().unwrap(),
            person_cid: test_cid_number(&real_cid_number("layout-person", "CTZN", "1")),
        });
        let decoded = crate::guard_institution(&row.encode(), InstitutionLayout::Person).unwrap();
        assert_eq!(decoded.full_name, row.cid_full_name.as_slice());
        assert_eq!(
            decoded.legal_representative.unwrap().person_cid,
            row.legal_representative
                .as_ref()
                .unwrap()
                .person_cid
                .as_slice()
        );
        assert!(crate::guard_institution(&row.encode(), InstitutionLayout::Names).is_err());
        assert!(crate::guard_institution(&row.encode(), InstitutionLayout::Legacy).is_err());
    });
}

#[test]
fn names_migration_is_bounded_in_place_and_preserves_v1_completion_and_other_storage() {
    use crate::migrations::{NAME_PROGRESS, NAME_RESULT};
    sp_io::TestExternalities::default().execute_with(|| {
        let rows = names_fixture();
        let original = top_storage();
        let v1 = original[RESULT].clone();
        assert_eq!(
            crate::guard_migration_state(|k| sp_io::storage::get(k).map(|v| v.to_vec())),
            Ok(crate::MigrationState::Complete)
        );
        Institutions::on_runtime_upgrade();
        let start = top_storage();
        assert_eq!(
            crate::guard_migration_transition(
                |k| original.get(k).cloned(),
                |k| start.get(k).cloned()
            ),
            Ok(())
        );
        assert_eq!(
            crate::guard_entity_migration_state(|k| start.get(k).cloned()),
            Ok(crate::MigrationState::Complete)
        );
        assert_eq!(
            crate::guard_migration_state(|k| start.get(k).cloned()),
            Ok(crate::MigrationState::Running)
        );
        let no_budget = top_storage();
        assert_eq!(
            Institutions::step_with_budget(Weight::zero()),
            Weight::zero()
        );
        assert_eq!(top_storage(), no_budget);
        assert_eq!(Institutions::step_with_budget(Weight::from_parts(1,1)), Weight::zero());
        assert_eq!(top_storage(), no_budget);
        let budget = Weight::from_parts(900_000_000, 90_000);
        let mut prior = start;
        let mut batches = 0;
        while Institutions::pending() {
            assert!(batches < 20);
            let used = Institutions::step_with_budget(budget);
            assert!(used.all_lte(budget));
            let post = top_storage();
            for (key, old) in &rows {
                let layout = crate::guard_institution_state_layout(crate::InstitutionLayout::Names, key,
                    |k| post.get(k).cloned()).unwrap();
                let record = crate::guard_institution(&post[key], layout).unwrap();
                assert_eq!(record.full_name, old.cid_full_name.as_slice());
                assert_eq!(record.created_at, old.created_at);
                assert_eq!(record.full_name_en.is_empty(), layout == crate::InstitutionLayout::Person);
            }
            assert_eq!(
                crate::guard_migration_transition(
                    |k| prior.get(k).cloned(),
                    |k| post.get(k).cloned()
                ),
                Ok(())
            );
            assert!(
                crate::guard_migration_transition(
                    |k| post.get(k).cloned(),
                    |k| prior.get(k).cloned()
                )
                .is_err()
                    || prior == post
            );
            prior = post;
            batches += 1;
        }
        assert!(batches > 1);
        assert!(!prior.contains_key(NAME_PROGRESS));
        assert_eq!(prior[RESULT], v1);
        assert_eq!(prior[NAME_RESULT], [2u64, 0].encode());
        assert_eq!(
            StorageVersion::get::<PublicEntity>(),
            StorageVersion::new(2)
        );
        assert_eq!(
            StorageVersion::get::<PrivateEntity>(),
            StorageVersion::new(2)
        );
        for (key, old) in &rows {
            let current: publicentity::InstitutionInfoOf<Runtime> =
                DecodeAll::decode_all(&mut prior[key].as_slice()).unwrap();
            assert_eq!(current.full_name, old.cid_full_name);
            assert_eq!(current.short_name, old.cid_short_name);
            assert_eq!(current.town_code, old.town_code);
            assert_eq!(current.legal_representative, old.legal_representative);
            assert_eq!(current.institution_code, old.institution_code);
            assert_eq!(current.created_at, old.created_at);
            assert!(
                !current.full_name_zh.is_empty()
                    && !current.short_name_zh.is_empty()
                    && !current.full_name_en.is_empty()
                    && !current.short_name_en.is_empty()
            );
        }
        for (key, value) in &original {
            if rows.iter().any(|(row, _)| row == key)
                || [true, false].into_iter().any(|p| {
                    *key == prefix(crate::guard_entity_names(p).1, b":__STORAGE_VERSION__:")
                })
            {
                continue;
            }
            assert_eq!(prior.get(key), Some(value), "名称补齐不得改写其它原链记录");
        }
        Institutions::on_runtime_upgrade();
        assert_eq!(top_storage(), prior, "完成后不得重新编码或重跑v1");
    });
}

#[test]
fn names_migration_mismatch_and_corrupt_cursor_preserve_failure_evidence() {
    use crate::migrations::{NAME_PROGRESS, NAME_RESULT};
    sp_io::TestExternalities::default().execute_with(|| {
        let mut rows = names_fixture();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows[0].1.cid_full_name = b"different registered name".to_vec().try_into().unwrap();
        sp_io::storage::set(&rows[0].0, &rows[0].1.encode());
        Institutions::on_runtime_upgrade();
        let before = top_storage();
        Institutions::step_with_budget(Weight::MAX);
        assert_eq!(top_storage(), before);
        assert!(!sp_io::storage::exists(NAME_RESULT));
        sp_io::storage::set(NAME_PROGRESS, &[255]);
        assert!(
            crate::guard_migration_state(|k| sp_io::storage::get(k).map(|v| v.to_vec())).is_err()
        );
    });
}

/// 材料测试只消费控制台只读取得的完整状态，不连接或写入真实节点。
/// Material replay consumes a complete read-only snapshot, never the live ledger.
#[test]
#[ignore = "由塔塔控制台显式交付第1229块完整公开状态"]
fn names_replay_finalized_state() {
    use crate::migrations::{PersonInstitution, NAME_RESULT};
    let snapshot: Value = serde_json::from_slice(
        &std::fs::read(std::env::var_os("CITIZENCHAIN_FULL_SNAPSHOT").expect("完整状态材料"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(snapshot["genesis"], GENESIS);
    assert_eq!(
        snapshot["at"],
        "0x1ccf6c5a7712b1fb94dc6e82e5900a118cf0f2b4098574073f4e02258b6fdc07"
    );
    let bytes = |v: &Value| hex::decode(v.as_str().unwrap().trim_start_matches("0x")).unwrap();
    let original: std::collections::BTreeMap<_, _> = snapshot["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (bytes(&r[0]), bytes(&r[1])))
        .collect();
    assert!(original.len() > 500_000);
    let state_version = sp_runtime::StateVersion::try_from(
        snapshot["version"]["stateVersion"].as_u64().unwrap() as u8,
    )
    .unwrap();
    let mut ext = sp_io::TestExternalities::new_with_code_and_state(
        &original[b":code".as_slice()],
        sp_core::storage::Storage {
            top: original.clone(),
            ..Default::default()
        },
        state_version,
    );
    ext.execute_with(|| {
        assert_eq!(
            sp_io::storage::root(state_version),
            bytes(&snapshot["header"]["stateRoot"])
        );
        let before_v1 = sp_io::storage::get(RESULT).unwrap();
        let mut institutions = std::collections::BTreeMap::new();
        let mut counts = [0usize; 2];
        for (index, public) in [true, false].into_iter().enumerate() {
            let table = prefix(crate::guard_entity_names(public).1, b"Institutions");
            for (key, value) in original.iter().filter(|(k, _)| k.starts_with(&table)) {
                let row = PersonInstitution::decode_all(&mut value.as_slice()).unwrap();
                let cid: publicentity::CidNumberOf<Runtime> =
                    DecodeAll::decode_all(&mut key[48..].as_ref()).unwrap();
                let names = primitives::cid::official_derive::builtin_institution_name(&cid)
                    .expect("所有在链机构必须逐条匹配名称真源");
                assert_eq!(names.full_name.as_bytes(), row.cid_full_name.as_slice());
                assert_eq!(names.short_name.as_bytes(), row.cid_short_name.as_slice());
                institutions.insert(key.clone(), row);
                counts[index] += 1;
            }
        }
        assert_eq!(counts, [49_593, 1]);
        Institutions::on_runtime_upgrade();
        let mut batches = 0;
        while Institutions::pending() {
            assert!(batches < 10_000);
            let used = Institutions::step();
            assert!(used.all_lte({
                let max = crate::configs::RuntimeBlockWeights::get().max_block;
                Weight::from_parts(max.ref_time() / 4, max.proof_size() / 4)
            }));
            batches += 1;
            if batches % 100 == 0 {
                eprintln!("名称真实状态回放批次 {batches}");
            }
        }
        let final_state = top_storage();
        assert_eq!(sp_io::storage::get(RESULT).unwrap(), before_v1);
        assert_eq!(
            sp_io::storage::get(NAME_RESULT).unwrap().as_ref(),
            [49_593u64, 1].encode().as_slice()
        );
        for (key, old) in &institutions {
            let new: publicentity::InstitutionInfoOf<Runtime> =
                DecodeAll::decode_all(&mut final_state[key].as_slice()).unwrap();
            assert_eq!(new.full_name, old.cid_full_name);
            assert_eq!(new.short_name, old.cid_short_name);
            assert_eq!(new.town_code, old.town_code);
            assert_eq!(new.legal_representative, old.legal_representative);
            assert_eq!(new.institution_code, old.institution_code);
            assert_eq!(new.created_at, old.created_at);
            assert!(
                !new.full_name_zh.is_empty()
                    && !new.short_name_zh.is_empty()
                    && !new.full_name_en.is_empty()
                    && !new.short_name_en.is_empty()
            );
        }
        for (key, value) in &original {
            if institutions.contains_key(key)
                || [true, false].into_iter().any(|p| {
                    *key == prefix(crate::guard_entity_names(p).1, b":__STORAGE_VERSION__:")
                })
            {
                continue;
            }
            assert_eq!(
                final_state.get(key),
                Some(value),
                "原位补齐不得改写任何其它原链键"
            );
        }
        assert_eq!(
            final_state.len(),
            original.len() + 1,
            "只新增名称完成证明，进度已删除"
        );
        eprintln!(
            "完整状态 {}键，机构 {:?}，{}批原位完成，其它键逐字节保持",
            original.len(),
            counts,
            batches
        );
    });
}

/// 用真实Wasm区块API续跑名称补齐；所有签名均来自公开合成测试账户。
/// Replay real Wasm block APIs with synthetic test-only signatures, never production keys.
#[test]
#[ignore = "由塔塔控制台显式交付完整公开状态及本轮Wasm夹具"]
fn names_wasm_replays_finalized_state() {
    use pallet_revive::evm::runtime::EthExtra;
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::TransactionExtension;
    use sp_runtime::{traits::Header as _, Storage};
    use sp_state_machine::{Backend, IterArgs, OverlayedChanges, StateMachine};
    use std::{borrow::Cow, collections::BTreeMap};
    let snapshot: Value = serde_json::from_slice(
        &std::fs::read(std::env::var_os("CITIZENCHAIN_FULL_SNAPSHOT").unwrap()).unwrap(),
    )
    .unwrap();
    let bytes = |v: &Value| hex::decode(v.as_str().unwrap().trim_start_matches("0x")).unwrap();
    let original: BTreeMap<_, _> = snapshot["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (bytes(&r[0]), bytes(&r[1])))
        .collect();
    assert!(original.len() > 500_000);
    assert_eq!(snapshot["genesis"], GENESIS);
    let state_version = sp_runtime::StateVersion::try_from(
        snapshot["version"]["stateVersion"].as_u64().unwrap() as u8,
    )
    .unwrap();
    let backend =
        sc_client_db::BenchmarkingState::<BlakeTwo256>::new(Storage::default(), None, true, true)
            .unwrap();
    let (root, transaction) = backend.storage_root(
        original
            .iter()
            .map(|(k, v)| (k.as_slice(), Some(v.as_slice()))),
        state_version,
    );
    backend
        .commit(root, transaction, Vec::new(), Vec::new())
        .unwrap();
    assert_eq!(root.as_bytes(), bytes(&snapshot["header"]["stateRoot"]));
    let wasm = std::fs::read(std::env::var_os("CITIZENCHAIN_REPLAY_WASM").unwrap()).unwrap();
    let fetcher = WrappedRuntimeCode(Cow::Borrowed(&wasm));
    let code = RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_io::hashing::blake2_256(&wasm).to_vec(),
    };
    let mut overlay = OverlayedChanges::<BlakeTwo256>::default();
    overlay.set_storage(b":code".to_vec(), Some(wasm.clone()));
    let child = [0x5c; 32];
    let signer = AccountId::new(mldsa::account_id(&mldsa::public_key(&child)));
    let key = frame_system::Account::<Runtime>::hashed_key_for(&signer);
    assert!(!original.contains_key(&key));
    let mut account =
        frame_system::AccountInfo::<Nonce, pallet_balances::AccountData<Balance>>::default();
    account.providers = 1;
    account.data.free = 1_000_000;
    overlay.set_storage(key, Some(account.encode()));
    let issuance_key = prefix(b"Balances", b"TotalIssuance").to_vec();
    let issuance = u128::decode_all(&mut original[&issuance_key].as_slice()).unwrap() + 1_000_000;
    overlay.set_storage(issuance_key, Some(issuance.encode()));
    let commit = |overlay: &mut OverlayedChanges<BlakeTwo256>| {
        let changes = overlay
            .drain_storage_changes(&backend, state_version)
            .unwrap();
        let proof = backend.proof_size().unwrap();
        let state_root = changes.transaction_storage_root;
        backend
            .commit(
                changes.transaction_storage_root,
                changes.transaction,
                changes.main_storage_changes,
                changes.child_storage_changes,
            )
            .unwrap();
        (proof, state_root)
    };
    commit(&mut overlay);
    let mut executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let invoke = |executor: &sc_executor::WasmExecutor<sp_io::SubstrateHostFunctions>,
                  overlay: &mut OverlayedChanges<BlakeTwo256>,
                  method: &str,
                  data: &[u8]| {
        StateMachine::new(
            &backend,
            overlay,
            executor,
            method,
            data,
            &mut Default::default(),
            &code,
            CallContext::Offchain,
        )
        .execute()
        .unwrap_or_else(|e| panic!("Wasm {method}: {e:?}"))
    };
    let version = sp_version::RuntimeVersion::decode_all(
        &mut invoke(&executor, &mut overlay, "Core_version", &[]).as_slice(),
    )
    .unwrap();
    assert_eq!(u64::from(version.spec_version), snapshot["version"]["specVersion"].as_u64().unwrap()+1);
    assert_eq!(u64::from(version.transaction_version), snapshot["version"]["transactionVersion"].as_u64().unwrap()+1);
    let mut implicit_ext = sp_io::TestExternalities::default();
    let implicit = implicit_ext.execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0,
            Hash::from_slice(&bytes(&snapshot["genesis"])),
        );
        let mut checks: TxExtension = EthExtraImpl::get_eth_extension(0, 0);
        (checks.11).0 = Default::default();
        let mut implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
        implicit.3 = version.spec_version;
        implicit.4 = version.transaction_version;
        implicit
    });
    let call = RuntimeCall::System(frame_system::Call::remark {
        remark: b"institution-names-replay".to_vec(),
    });
    let timestamp =
        u64::decode_all(&mut original[&prefix(b"Timestamp", b"Now").to_vec()].as_slice()).unwrap();
    let mut parent = Hash::from_slice(&bytes(&snapshot["at"]));
    let first = snapshot["header"]["number"].as_u64().unwrap() as u32 + 1;
    let mut blocks = 0u32;
    let max = crate::configs::RuntimeBlockWeights::get().max_block;
    let mut max_proof = 0u32;
    loop {
        assert!(blocks < 10_000, "名称Wasm迁移必须在有界块数完成");
        if blocks == 2 {
            executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
        }
        backend.recorder().unwrap().reset();
        let header = Header::new(
            first + blocks,
            Default::default(),
            Default::default(),
            parent,
            Default::default(),
        );
        invoke(
            &executor,
            &mut overlay,
            "Core_initialize_block",
            &header.encode(),
        );
        let timestamp: UncheckedExtrinsic = generic::UncheckedExtrinsic::new_bare(
            RuntimeCall::Timestamp(pallet_timestamp::Call::set {
                now: timestamp + u64::from(blocks + 1) * 6_000,
            }),
        )
        .into();
        let result = sp_runtime::ApplyExtrinsicResult::decode_all(
            &mut invoke(
                &executor,
                &mut overlay,
                "BlockBuilder_apply_extrinsic",
                &timestamp.encode(),
            )
            .as_slice(),
        )
        .unwrap();
        assert_eq!(result, Ok(Ok(())));
        let mut checks: TxExtension = EthExtraImpl::get_eth_extension(blocks, 0);
        (checks.11).0 = Default::default();
        let signed = mldsa::sign_transaction(
            &child,
            &(call.clone(), checks.clone(), implicit.clone()).encode(),
            blocks > 0,
            &checks.encode(),
            &call.encode(),
        )
        .unwrap();
        let result = sp_runtime::ApplyExtrinsicResult::decode_all(
            &mut invoke(
                &executor,
                &mut overlay,
                "BlockBuilder_apply_extrinsic",
                &signed,
            )
            .as_slice(),
        )
        .unwrap();
        assert_eq!(result, Ok(Ok(())));
        let finalized = Header::decode_all(
            &mut invoke(&executor, &mut overlay, "BlockBuilder_finalize_block", &[]).as_slice(),
        )
        .unwrap();
        parent = finalized.hash();
        let (proof, state_root) = commit(&mut overlay);
        assert_eq!(&state_root, finalized.state_root(), "每个模拟块提交根必须匹配Wasm返回的区块头");
        blocks += 1;
        max_proof = max_proof.max(proof);
        let charged = frame_system::ConsumedWeight::decode_all(
            &mut backend
                .storage(&frame_system::BlockWeight::<Runtime>::hashed_key())
                .unwrap()
                .unwrap()
                .as_slice(),
        )
        .unwrap()
        .total();
        assert!(charged.all_lte(max));
        assert!(
            u64::from(proof) <= charged.proof_size(),
            "真实证明必须被区块计费覆盖"
        );
        assert!(
            u64::from(proof) <= max.proof_size() / 4,
            "维护块保持原四分之一证明预算"
        );
        if blocks % 100 == 0 {
            eprintln!("Wasm名称迁移 {blocks}块");
        }
        if backend
            .storage(crate::migrations::NAME_RESULT)
            .unwrap()
            .is_some()
        {
            break;
        }
    }
    assert!(blocks > 2, "必须实际覆盖执行器重建及多批续跑");
    assert!(max_proof > 0, "真实证明必须在后端提交清空记录器前读取");
    assert!(backend
        .storage(crate::migrations::NAME_PROGRESS)
        .unwrap()
        .is_none());
    assert_eq!(backend.storage(RESULT).unwrap().unwrap(), original[RESULT]);
    assert_eq!(
        backend
            .storage(crate::migrations::NAME_RESULT)
            .unwrap()
            .unwrap(),
        [49_593u64, 1].encode()
    );
    let mut count = [0usize; 2];
    for (index, public) in [true, false].into_iter().enumerate() {
        let table = prefix(crate::guard_entity_names(public).1, b"Institutions");
        for (key, value) in original.iter().filter(|(k, _)| k.starts_with(&table)) {
            let old =
                crate::migrations::PersonInstitution::decode_all(&mut value.as_slice()).unwrap();
            let new: publicentity::InstitutionInfoOf<Runtime> =
                DecodeAll::decode_all(&mut backend.storage(key).unwrap().unwrap().as_slice())
                    .unwrap();
            assert_eq!(new.full_name, old.cid_full_name);
            assert_eq!(new.short_name, old.cid_short_name);
            assert_eq!(new.town_code, old.town_code);
            assert_eq!(new.legal_representative, old.legal_representative);
            assert_eq!(new.institution_code, old.institution_code);
            assert_eq!(new.created_at, old.created_at);
            assert!(
                !new.full_name_zh.is_empty()
                    && !new.short_name_zh.is_empty()
                    && !new.full_name_en.is_empty()
                    && !new.short_name_en.is_empty()
            );
            count[index] += 1;
        }
        for name in [
            b"InstitutionAccounts".as_slice(),
            b"AccountRegisteredCid",
            b"InstitutionRoles",
            b"InstitutionRoleAssignments",
        ] {
            let table = prefix(crate::guard_entity_names(public).1, name);
            for (key, value) in original.iter().filter(|(k, _)| k.starts_with(&table)) {
                assert_eq!(backend.storage(key).unwrap().as_ref(), Some(value));
            }
        }
    }
    assert_eq!(count, [49_593, 1]);
    eprintln!("Wasm真实状态名称补齐通过：{blocks}块，最大证明{max_proof}字节，机构{count:?}");
    if let Some(path) = std::env::var_os("CITIZENCHAIN_NAME_STATE") {
        let rows: Vec<_> = backend
            .pairs(IterArgs::default())
            .unwrap()
            .map(|r| r.unwrap())
            .map(|(k, v)| {
                serde_json::json!([
                    format!("0x{}", hex::encode(k)),
                    format!("0x{}", hex::encode(v))
                ])
            })
            .collect();
        let metadata = sp_core::OpaqueMetadata::decode_all(&mut invoke(&executor, &mut overlay, "Metadata_metadata", &[]).as_slice()).unwrap();
        std::fs::write(path,serde_json::to_vec(&serde_json::json!({"genesis":snapshot["genesis"],"source_at":snapshot["at"],"simulated_block":format!("{parent:?}"),"metadata":format!("0x{}",hex::encode(metadata.as_slice())),"rows":rows})).unwrap()).unwrap();
    }
}

/// Replay exactly one isolated upgrade block and force a late conflict in another fork.
#[test]
#[ignore = "requires an independently captured complete finalized state and candidate Wasm"]
fn genesis_registry_replays_one_upgrade_block_atomically() {
    use crate::migrations::genesis_registry::{RESULT as REGISTRY_RESULT, catalogue};
    use pallet_revive::evm::runtime::EthExtra;
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::{
        StateVersion, Storage,
        traits::Header as _,
    };
    use sp_state_machine::{Backend, OverlayedChanges, StateMachine};
    use std::{borrow::Cow, collections::BTreeMap, time::Instant};

    let snapshot: Value = serde_json::from_slice(
        &std::fs::read(std::env::var_os("CITIZENCHAIN_FULL_SNAPSHOT").unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(snapshot["genesis"], GENESIS);
    assert!(snapshot["children"].as_array().unwrap().is_empty());
    let bytes =
        |value: &Value| hex::decode(value.as_str().unwrap().trim_start_matches("0x")).unwrap();
    let rows = snapshot["rows"].as_array().unwrap();
    assert!(rows.len() > 500_000);
    let original: BTreeMap<_, _> = rows
        .iter()
        .map(|row| (bytes(&row[0]), bytes(&row[1])))
        .collect();
    assert_eq!(rows.len(), original.len());
    let layout =
        StateVersion::try_from(snapshot["version"]["stateVersion"].as_u64().unwrap() as u8)
            .unwrap();
    let backend =
        sc_client_db::BenchmarkingState::<BlakeTwo256>::new(Storage::default(), None, true, true)
            .unwrap();
    let (root, transaction) = backend.storage_root(
        original
            .iter()
            .map(|(key, value)| (key.as_slice(), Some(value.as_slice()))),
        layout,
    );
    backend
        .commit(root, transaction, Vec::new(), Vec::new())
        .unwrap();
    assert_eq!(root.as_bytes(), bytes(&snapshot["header"]["stateRoot"]));

    let public_map = prefix(b"PublicEntity", b"InstitutionRegistrarByCid");
    let private_map = prefix(b"PrivateEntity", b"InstitutionRegistrarByCid");
    let mut expected = BTreeMap::new();
    let frg = test_cid_number(
        primitives::governance_skeleton::federal_registry_institution()
            .cid_number
            .as_bytes(),
    );
    for (public, bytes) in catalogue() {
        let cid = test_cid_number(bytes);
        let pallet: &[u8] = if public {
            b"PublicEntity"
        } else {
            b"PrivateEntity"
        };
        let key = storage_key(pallet, b"Institutions", &cid);
        let mut raw = original
            .get(&key)
            .expect("frozen genesis record must still exist")
            .as_slice();
        let row = entitybase::InstitutionInfo::<
            BlockNumber,
            publicentity::AccountNameOf<Runtime>,
            publicentity::CidNumberOf<Runtime>,
        >::decode_all(&mut raw)
        .unwrap();
        assert_eq!(row.created_at, 0);
        let key = storage_key(pallet, b"InstitutionRegistrarByCid", &cid);
        assert!(!original.contains_key(&key));
        assert!(expected.insert(key, frg.encode()).is_none());
    }
    assert_eq!(expected.len(), 49_594);

    let wasm = std::fs::read(std::env::var_os("CITIZENCHAIN_REPLAY_WASM").unwrap()).unwrap();
    let fetcher = WrappedRuntimeCode(Cow::Borrowed(&wasm));
    let code = RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_io::hashing::blake2_256(&wasm).to_vec(),
    };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::builder().build();
    let invoke = |overlay: &mut OverlayedChanges<BlakeTwo256>, method: &str, data: &[u8]| {
        StateMachine::new(
            &backend,
            overlay,
            &executor,
            method,
            data,
            &mut Default::default(),
            &code,
            CallContext::Offchain,
        )
        .execute()
    };
    let mut scratch = OverlayedChanges::<BlakeTwo256>::default();
    let version = sp_version::RuntimeVersion::decode_all(
        &mut invoke(&mut scratch, "Core_version", &[])
            .unwrap()
            .as_slice(),
    )
    .unwrap();
    assert_eq!(version.state_version(), layout);
    let mut setup = OverlayedChanges::<BlakeTwo256>::default();
    setup.set_storage(b":code".to_vec(), Some(wasm.clone()));
    // Rehearsal-only: force the real Executive upgrade path without advancing the
    // repository's release version, and fund one synthetic signed remark.
    setup.set_storage(prefix(b"System", b"LastRuntimeUpgrade").to_vec(), None);
    let child = [0x5c; 32];
    let signer = AccountId::new(mldsa::account_id(&mldsa::public_key(&child)));
    let signer_key = frame_system::Account::<Runtime>::hashed_key_for(&signer);
    assert!(!original.contains_key(&signer_key));
    let mut account =
        frame_system::AccountInfo::<Nonce, pallet_balances::AccountData<Balance>>::default();
    account.providers = 1;
    account.data.free = 1_000_000;
    setup.set_storage(signer_key, Some(account.encode()));
    let issuance_key = prefix(b"Balances", b"TotalIssuance").to_vec();
    let issuance = u128::decode_all(&mut original[&issuance_key].as_slice()).unwrap() + 1_000_000;
    setup.set_storage(issuance_key, Some(issuance.encode()));
    let changes = setup.drain_storage_changes(&backend, layout).unwrap();
    backend
        .commit(
            changes.transaction_storage_root,
            changes.transaction,
            changes.main_storage_changes,
            changes.child_storage_changes,
        )
        .unwrap();

    let block = u32::from_str_radix(
        snapshot["header"]["number"]
            .as_str()
            .unwrap()
            .trim_start_matches("0x"),
        16,
    )
    .unwrap()
        + 1;
    let header = Header::new(
        block,
        Default::default(),
        Default::default(),
        Hash::from_slice(&bytes(&snapshot["at"])),
        Default::default(),
    );
    backend.reset_read_write_count();
    backend.recorder().unwrap().reset();
    let mut overlay = OverlayedChanges::<BlakeTwo256>::default();
    let started = Instant::now();
    invoke(&mut overlay, "Core_initialize_block", &header.encode()).unwrap();
    let init_elapsed = started.elapsed();
    let init_counts = backend.read_write_count();
    let init_proof = backend.proof_size().unwrap();

    let timestamp =
        u64::decode_all(&mut original[&prefix(b"Timestamp", b"Now").to_vec()].as_slice()).unwrap();
    let inherent: UncheckedExtrinsic = generic::UncheckedExtrinsic::new_bare(
        RuntimeCall::Timestamp(pallet_timestamp::Call::set {
            now: timestamp + 6_000,
        }),
    )
    .into();
    let apply = |overlay: &mut OverlayedChanges<BlakeTwo256>, encoded: &[u8]| {
        sp_runtime::ApplyExtrinsicResult::decode_all(
            &mut invoke(overlay, "BlockBuilder_apply_extrinsic", encoded)
                .unwrap()
                .as_slice(),
        )
        .unwrap()
    };
    assert_eq!(apply(&mut overlay, &inherent.encode()), Ok(Ok(())));
    let mut checks: TxExtension = EthExtraImpl::get_eth_extension(0, 0);
    (checks.11).0 = Default::default();
    let implicit = sp_io::TestExternalities::default().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0,
            Hash::from_slice(&bytes(&snapshot["genesis"])),
        );
        let mut implicit =
            sp_runtime::traits::TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
        implicit.3 = version.spec_version;
        implicit.4 = version.transaction_version;
        implicit
    });
    let call = RuntimeCall::System(frame_system::Call::remark {
        remark: b"genesis-registry-atomic-replay".to_vec(),
    });
    let signed = mldsa::sign_transaction(
        &child,
        &(call.clone(), checks.clone(), implicit).encode(),
        false,
        &checks.encode(),
        &call.encode(),
    )
    .unwrap();
    assert_eq!(apply(&mut overlay, &signed), Ok(Ok(())));
    let finalized = Header::decode_all(
        &mut invoke(&mut overlay, "BlockBuilder_finalize_block", &[])
            .unwrap()
            .as_slice(),
    )
    .unwrap();
    let changes = overlay.drain_storage_changes(&backend, layout).unwrap();
    let proof = backend.proof_size().unwrap();
    let elapsed = started.elapsed();
    let consumed_key = frame_system::BlockWeight::<Runtime>::hashed_key();
    let used = changes
        .main_storage_changes
        .iter()
        .find(|(key, _)| key.as_slice() == consumed_key.as_slice())
        .and_then(|(_, value)| value.as_deref());
    let charged = frame_system::ConsumedWeight::decode_all(&mut used.unwrap())
        .unwrap()
        .total();
    let maximum = crate::configs::RuntimeBlockWeights::get().max_block;
    eprintln!(
        "registration upgrade block {block}: initialize {:?}, block {:?}, DB {:?}, initialize proof {}, block proof {}, charged {:?}, limit {:?}",
        init_elapsed, elapsed, init_counts, init_proof, proof, charged, maximum
    );
    assert_eq!(changes.transaction_storage_root, *finalized.state_root());
    let written: BTreeMap<_, _> = changes
        .main_storage_changes
        .iter()
        .filter(|(key, _)| key.starts_with(&public_map) || key.starts_with(&private_map))
        .map(|(key, value)| (key.clone(), value.clone().expect("registrar entry deleted")))
        .collect();
    assert_eq!(written, expected);
    assert!(
        changes
            .main_storage_changes
            .iter()
            .any(|(key, val)| key == REGISTRY_RESULT && val.is_some())
    );
    // Replay the same upgrade without this migration to separate earlier pending Runtime
    // migrations from its write set. The existing NRC asset retirement is one such change.
    let mut control = OverlayedChanges::<BlakeTwo256>::default();
    control.set_storage(REGISTRY_RESULT.to_vec(), Some((49_593u32, 1u32, &frg).encode()));
    invoke(&mut control, "Core_initialize_block", &header.encode()).unwrap();
    let mut preexisting_permission_updates = Vec::new();
    for (key, value) in &changes.main_storage_changes {
        if value.as_ref() == original.get(key) {
            continue;
        }
        for pallet in [b"PublicEntity".as_slice(), b"PrivateEntity".as_slice()] {
            for storage in [
                b"Institutions".as_slice(),
                b"InstitutionRoles".as_slice(),
                b"InstitutionRoleAssignments".as_slice(),
            ] {
                assert!(!key.starts_with(&prefix(pallet, storage)), "original institution or appointment bytes were modified");
            }
            if key.starts_with(&prefix(pallet, b"InstitutionRolePermissions")) {
                let without_registry = control.storage(key).unwrap_or_else(|| original.get(key).map(Vec::as_slice));
                assert_eq!(value.as_deref(), without_registry, "genesis registry assignment modified role permissions");
                preexisting_permission_updates.push(hex::encode(key));
            }
        }
    }
    eprintln!(
        "exact registry writes {}, total overlay keys {}, role permission updates from other existing upgrade hooks {:?}",
        written.len(), changes.main_storage_changes.len(), preexisting_permission_updates,
    );

    let private_cid = catalogue().find(|(public, _)| !public).unwrap().1;
    let conflict_key = storage_key(
        b"PrivateEntity",
        b"InstitutionRegistrarByCid",
        &test_cid_number(private_cid),
    );
    let conflicting_value = test_cid_number(b"NX013-CREGN-937676656-2026").encode();
    let mut failed = OverlayedChanges::<BlakeTwo256>::default();
    failed.set_storage(conflict_key.clone(), Some(conflicting_value.clone()));
    assert!(invoke(&mut failed, "Core_initialize_block", &header.encode()).is_err());
    assert_eq!(
        failed.storage(&conflict_key),
        Some(Some(conflicting_value.as_slice()))
    );
    assert!(
        failed
            .changes()
            .all(|(key, _)| !key.starts_with(&public_map))
    );
    assert_eq!(failed.storage(REGISTRY_RESULT), None);
    assert!(backend.storage(REGISTRY_RESULT).unwrap().is_none());
    eprintln!("late conflict: all registry writes rolled back");
    assert!(charged.all_lte(maximum));
    assert!(u64::from(proof) <= charged.proof_size());
    assert!(u64::from(proof) <= maximum.proof_size());
}
