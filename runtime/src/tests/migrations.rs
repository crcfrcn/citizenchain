//! 历史存储校验覆盖旧元数据布局与已退役的键空间。 / Historical validation covers legacy metadata layouts and retired key namespaces.

use super::*;
use crate::migrations::history::prefix;
use codec::Encode;

#[test]
fn bureau_director_role_rename_preserves_assignments_and_permissions() {
    use crate::migrations::RenameFederalSecurityBureauDirector;
    use primitives::{cid::{code::FSC, country::country_zf::COUNTRY_ZF}, roles::ROLE_CODE_BUREAU_DIRECTOR};
    use publicentity::{InstitutionRoleAssignments, InstitutionRolePermissions, InstitutionRoles, RoleCodeOf};

    sp_io::TestExternalities::default().execute_with(|| {
        let cid = test_cid_number(COUNTRY_ZF.iter().find(|entry| {
            primitives::cid::code::institution_code_from_cid_number(entry.cid_number) == Some(FSC)
        }).unwrap().cid_number.as_bytes());
        let old = RoleCodeOf::truncate_from(b"DIRECTOR".to_vec());
        let new = RoleCodeOf::truncate_from(ROLE_CODE_BUREAU_DIRECTOR.to_vec());
        let role = entitybase::InstitutionRole {
            cid_number: cid.clone(), role_code: old.clone(), role_name: "局长".as_bytes().to_vec().try_into().unwrap(),
            term_required: false, role_status: entitybase::InstitutionRoleStatus::Active, seats: 1,
        };
        let member = entitybase::InstitutionAssignment {
            cid_number: cid.clone(), person_cid: cid.clone(), role_code: old.clone(), term_start: 0, term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
            assignment_source_ref: vec![1u8; 32].try_into().unwrap(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        };
        let permissions: publicentity::institution::role::RolePermissionsOf<Runtime> = vec![entitybase::RoleBusinessPermission {
            role_subject: entitybase::RoleSubject { cid_number: cid.clone(), role_code: old.clone() },
            business_action_id: entitybase::BusinessActionId {
                module_tag: b"multisig".to_vec().try_into().unwrap(), action_code: 0,
            },
            operation: entitybase::RolePermissionOperation::Propose,
        }].try_into().unwrap();
        let members: publicentity::institution::role::RoleAssignmentsOf<Runtime> = vec![member.clone()].try_into().unwrap();
        InstitutionRoles::<Runtime>::insert(&cid, &old, role.clone());
        InstitutionRoleAssignments::<Runtime>::insert(&cid, &old, members);
        InstitutionRolePermissions::<Runtime>::insert(&cid, &old, &permissions);
        InstitutionRoles::<Runtime>::insert(&cid, &new, role.clone());

        assert!(RenameFederalSecurityBureauDirector::migrate().is_err());
        assert_eq!(InstitutionRoles::<Runtime>::get(&cid, &old), Some(role));
        assert_eq!(InstitutionRolePermissions::<Runtime>::get(&cid, &old), permissions);
        InstitutionRoles::<Runtime>::remove(&cid, &new);
        assert_eq!(RenameFederalSecurityBureauDirector::migrate(), Ok(true));
        assert_eq!(RenameFederalSecurityBureauDirector::migrate(), Ok(false));
        assert!(!InstitutionRoles::<Runtime>::contains_key(&cid, &old));
        assert!(!InstitutionRoleAssignments::<Runtime>::contains_key(&cid, &old));
        assert!(!InstitutionRolePermissions::<Runtime>::contains_key(&cid, &old));
        assert_eq!(InstitutionRoles::<Runtime>::get(&cid, &new).unwrap().role_code, new);
        assert_eq!(InstitutionRoleAssignments::<Runtime>::get(&cid, &new).as_slice(), &[
            entitybase::InstitutionAssignment { role_code: new.clone(), ..member },
        ]);
        let mut permission = permissions[0].clone();
        permission.role_subject.role_code = new.clone();
        assert_eq!(InstitutionRolePermissions::<Runtime>::get(&cid, &new).as_slice(), &[permission]);
    });
}

#[test]
fn personal_threshold_migration_waits_for_legacy_operations_and_keeps_the_original_value() {
    use frame_support::{traits::{GetStorageVersion, StorageVersion}, weights::Weight};

    sp_io::TestExternalities::default().execute_with(|| {
        let account = AccountId::new([0x17; 32]);
        let mut old = prefix(b"InternalVote", b"ActivePersonalThresholds").to_vec();
        old.extend(sp_io::hashing::blake2_128(account.as_ref()));
        old.extend(account.encode());
        sp_io::storage::set(&old, &2u32.encode());

        let subject = engingcore::ProposalSubject::PersonalAccount(account.clone());
        engingcore::ActiveProposalsBySubject::<Runtime>::insert(
            &subject, frame_support::BoundedVec::truncate_from(vec![42]),
        );
        use crate::migrations::MovePersonalThresholds;
        let migrate = MovePersonalThresholds::migrate;
        assert!(!MovePersonalThresholds::ready());
        assert!(migrate(Weight::MAX).1.is_err());
        assert!(migrate(Weight::zero()).1.is_err());
        assert!(sp_io::storage::exists(&old));
        assert_eq!(personal::ActiveThresholds::<Runtime>::get(&account), None);

        engingcore::ActiveProposalsBySubject::<Runtime>::remove(subject);
        personal::ActiveThresholds::<Runtime>::insert(&account, 1);
        assert!(!MovePersonalThresholds::ready());
        assert!(migrate(Weight::MAX).1.is_err());
        assert!(sp_io::storage::exists(&old));
        assert_eq!(personal::ActiveThresholds::<Runtime>::get(&account), Some(1));

        personal::ActiveThresholds::<Runtime>::remove(&account);
        assert!(MovePersonalThresholds::ready());
        assert!(sp_io::storage::exists(&old));
        assert!(migrate(Weight::MAX).1.is_ok());
        assert!(!sp_io::storage::exists(&old));
        assert_eq!(personal::Pallet::<Runtime>::on_chain_storage_version(), StorageVersion::new(1));
        assert_eq!(personal::ActiveThresholds::<Runtime>::get(&account), Some(2));
        assert!(migrate(Weight::MAX).1.is_ok());
        assert_eq!(personal::ActiveThresholds::<Runtime>::get(&account), Some(2));
    });
}

#[test]
fn migration_guard_layout_uses_real_value_types_and_rejects_unknown_schema() {
    let mut registry = scale_info::Registry::new();
    let old = registry.register_type(&scale_info::meta_type::<crate::migrations::history::OldInstitution>());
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
fn historical_entity_completion_requires_both_versions_and_immutable_results() {
    use crate::migrations::history::{NAME_PROGRESS, NAME_RESULT, RESULT};
    use std::collections::BTreeMap;

    let version = |name| prefix(name, b":__STORAGE_VERSION__:").to_vec();
    let public = version(b"PublicEntity");
    let private = version(b"PrivateEntity");
    let completed = BTreeMap::from([
        (RESULT.to_vec(), [0u64; 5].encode()),
        (NAME_RESULT.to_vec(), [0u64; 2].encode()),
        (public.clone(), 2u16.encode()),
        (private, 2u16.encode()),
    ]);
    let before = |key: &[u8]| completed.get(key).cloned();
    assert_eq!(crate::guard_migration_state(before), Ok(crate::MigrationState::Complete));
    assert_eq!(crate::guard_migration_transition(before, before), Ok(()));

    for (key, value) in [
        (public, 1u16.encode()),
        (NAME_PROGRESS.to_vec(), vec![255]),
        (NAME_RESULT.to_vec(), [1u64; 2].encode()),
    ] {
        let mut invalid = completed.clone();
        invalid.insert(key, value);
        assert!(crate::guard_migration_transition(before, |key| invalid.get(key).cloned()).is_err());
    }
}

mod institution_pay_rename {
    use super::*;
    use crate::migrations::{RENAME_ENTRY_PROOF_BYTES, RenameInstitutionPayAccounts};
    use frame_support::traits::OnRuntimeUpgrade;
    use primitives::account_derive::{AccountKind, RESERVED_NAME_PAY};
    use primitives::core_const::CC58_FORMAT;

    type Name = publicentity::AccountNameOf<Runtime>;
    type Cid = publicentity::CidNumberOf<Runtime>;
    type Account = publicentity::InstitutionAccountInfoOf<Runtime>;

    fn old_name() -> Name {
        "费用账户".as_bytes().to_vec().try_into().unwrap()
    }

    fn new_name() -> Name {
        RESERVED_NAME_PAY.to_vec().try_into().unwrap()
    }

    fn pay_address(cid: &Cid) -> AccountId {
        AccountId::new(AccountKind::InstitutionPay { cid_number: cid }.derive(CC58_FORMAT))
    }

    fn previous_state(raw: &[u8]) {
        sp_io::storage::set(&prefix(b"InstitutionPayAccountRename", b"State"), raw);
    }

    fn upgrade_budget() -> Weight {
        let weights = RuntimeBlockWeights::get();
        weights.max_block.saturating_sub(weights.base_block)
    }

    #[test]
    fn proof_budget_limits_normal_transactions_and_preserves_total_capacity() {
        use frame_support::{dispatch::DispatchClass, weights::constants::WEIGHT_REF_TIME_PER_SECOND};

        let weights = RuntimeBlockWeights::get();
        let normal = weights.get(DispatchClass::Normal).max_total.unwrap();
        let operational = weights.get(DispatchClass::Operational);
        assert_eq!(weights.max_block.proof_size(), 28 * 1024 * 1024);
        assert_eq!(normal.proof_size(), 12 * 1024 * 1024);
        assert_eq!(normal.ref_time(), 45 * WEIGHT_REF_TIME_PER_SECOND);
        assert_eq!(operational.max_total, Some(weights.max_block));
        assert_eq!(operational.reserved.unwrap().proof_size(), 7 * 1024 * 1024);
    }

    fn institution_fixture() -> publicentity::InstitutionInfoOf<Runtime> {
        let name = b"fixture".to_vec().try_into().unwrap();
        entitybase::InstitutionInfo {
            full_name: b"fixture".to_vec().try_into().unwrap(),
            short_name: name,
            full_name_zh: b"fixture".to_vec().try_into().unwrap(),
            short_name_zh: b"fixture".to_vec().try_into().unwrap(),
            full_name_en: b"fixture".to_vec().try_into().unwrap(),
            short_name_en: b"fixture".to_vec().try_into().unwrap(),
            town_code: Default::default(),
            legal_representative: None,
            institution_code: *b"CREG",
            created_at: 2,
        }
    }

    fn account_fixture(cid: &Cid) -> Account {
        Account {
            account_id: pay_address(cid),
            initial_balance: 271,
            created_at: 8,
        }
    }

    fn setup_public(cid: &Cid) -> Account {
        publicentity::Institutions::<Runtime>::insert(cid, institution_fixture());
        let account = account_fixture(cid);
        publicentity::InstitutionAccounts::<Runtime>::insert(cid, old_name(), account.clone());
        publicentity::AccountRegisteredCid::<Runtime>::insert(&account.account_id, entitybase::RegisteredInstitution {
            cid_number: cid.clone(), account_name: old_name(),
        });
        account
    }

    fn setup_private(cid: &Cid) -> Account {
        privateentity::Institutions::<Runtime>::insert(cid, institution_fixture());
        let account = account_fixture(cid);
        privateentity::InstitutionAccounts::<Runtime>::insert(cid, old_name(), account.clone());
        privateentity::AccountRegisteredCid::<Runtime>::insert(&account.account_id, entitybase::RegisteredInstitution {
            cid_number: cid.clone(), account_name: old_name(),
        });
        account
    }

    #[test]
    fn upgrade_renames_in_place_in_one_block() {
        sp_io::TestExternalities::default().execute_with(|| {
            let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
            let account = setup_public(&cid);
            let private_cid = test_cid_number(b"SD046-CREGB-791870511-2026");
            let private_account = setup_private(&private_cid);
            drop(Balances::make_free_balance_be(&account.account_id, 100_000));
            let balance = System::account(&account.account_id).encode();
            let issuance = Balances::total_issuance();

            previous_state(&[0, 0, 0, 0]);
            assert!(RenameInstitutionPayAccounts::on_runtime_upgrade().all_lte(upgrade_budget()));

            assert!(!publicentity::InstitutionAccounts::<Runtime>::contains_key(&cid, old_name()));
            assert_eq!(publicentity::InstitutionAccounts::<Runtime>::get(&cid, new_name()).unwrap().encode(), account.encode());
            let reverse = publicentity::AccountRegisteredCid::<Runtime>::get(&account.account_id).unwrap();
            assert_eq!(reverse.cid_number, cid);
            assert_eq!(reverse.account_name, new_name());
            assert!(!privateentity::InstitutionAccounts::<Runtime>::contains_key(&private_cid, old_name()));
            assert_eq!(privateentity::InstitutionAccounts::<Runtime>::get(&private_cid, new_name()).unwrap().encode(), private_account.encode());
            let private_reverse = privateentity::AccountRegisteredCid::<Runtime>::get(&private_account.account_id).unwrap();
            assert_eq!((private_reverse.cid_number, private_reverse.account_name), (private_cid, new_name()));
            assert_eq!(System::account(&account.account_id).encode(), balance);
            assert_eq!(Balances::total_issuance(), issuance);
            assert!(!sp_io::storage::exists(&prefix(b"InstitutionPayAccountRename", b"State")));
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            RenameInstitutionPayAccounts::on_runtime_upgrade();
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        });
    }

    #[test]
    fn upgrade_rolls_back_earlier_writes_on_target_conflict() {
        sp_io::TestExternalities::default().execute_with(|| {
            let mut cids = [test_cid_number(b"NX013-CREGN-937676656-2026"), test_cid_number(b"SD046-CREGB-791870511-2026")];
            cids.sort_by_key(|cid| publicentity::Institutions::<Runtime>::hashed_key_for(cid));
            let [first, second] = cids;
            setup_public(&first);
            let account = setup_public(&second);
            publicentity::InstitutionAccounts::<Runtime>::insert(&second, new_name(), account);
            previous_state(&[0, 0, 0, 0]);
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            let (_, result) = RenameInstitutionPayAccounts::migrate(upgrade_budget());
            assert_eq!(result, Err(sp_runtime::DispatchError::Other("公民付目标登记冲突")));
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        });
    }

    #[test]
    fn upgrade_resumes_a_partial_v13_rename_and_clears_its_cursor() {
        sp_io::TestExternalities::default().execute_with(|| {
            let first = test_cid_number(b"NX013-CREGN-937676656-2026");
            let second = test_cid_number(b"SD046-CREGB-791870511-2026");
            let account = setup_public(&first);
            setup_public(&second);
            publicentity::InstitutionAccounts::<Runtime>::remove(&first, old_name());
            publicentity::InstitutionAccounts::<Runtime>::insert(&first, new_name(), account.clone());
            publicentity::AccountRegisteredCid::<Runtime>::insert(&account.account_id, entitybase::RegisteredInstitution {
                cid_number: first.clone(), account_name: new_name(),
            });
            previous_state(&[1, 0, 0]);

            let (_, result) = RenameInstitutionPayAccounts::migrate(upgrade_budget());
            assert_eq!(result, Ok(()));
            assert_eq!(publicentity::InstitutionAccounts::<Runtime>::get(&first, new_name()).unwrap().encode(), account.encode());
            assert!(!publicentity::InstitutionAccounts::<Runtime>::contains_key(&second, old_name()));
            assert_eq!(publicentity::AccountRegisteredCid::<Runtime>::get(pay_address(&second)).unwrap().account_name, new_name());
            assert!(!sp_io::storage::exists(&prefix(b"InstitutionPayAccountRename", b"State")));

            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            previous_state(&[2]);
            RenameInstitutionPayAccounts::on_runtime_upgrade();
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        });
    }

    #[test]
    fn upgrade_rolls_back_when_the_remaining_budget_is_exhausted() {
        sp_io::TestExternalities::default().execute_with(|| {
            setup_public(&test_cid_number(b"NX013-CREGN-937676656-2026"));
            setup_public(&test_cid_number(b"SD046-CREGB-791870511-2026"));
            previous_state(&[0, 0, 0, 0]);
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            let budget = Weight::from_parts(upgrade_budget().ref_time(), 2_048 + 16_384 + RENAME_ENTRY_PROOF_BYTES);
            let (used, result) = RenameInstitutionPayAccounts::migrate(budget);
            assert_eq!(used.proof_size(), budget.proof_size());
            assert_eq!(result, Err(sp_runtime::DispatchError::Other("公民付账户更名超过单块预算")));
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        });
    }

    #[test]
    #[ignore = "requires a local raw chain snapshot containing the old account registrations"]
    fn local_snapshot_renames_all_public_and_private_pay_accounts() {
        use frame_support::dispatch::{DispatchClass, GetDispatchInfo};
        use sp_core::Pair as _;
        use sp_runtime::Storage;

        let file = std::env::var_os("CITIZENCHAIN_TEST_PAY_RENAME_SNAPSHOT").expect("local raw snapshot required");
        let spec: serde_json::Value = serde_json::from_reader(std::fs::File::open(file).unwrap()).unwrap();
        let storage = Storage { top: spec["genesis"]["raw"]["top"].as_object().unwrap().iter().map(|(key, value)| {
            let decode = |value: &str| hex::decode(value.strip_prefix("0x").unwrap()).unwrap();
            (decode(key), decode(value.as_str().unwrap()))
        }).collect(), ..Default::default() };
        let state_version = spec["version"]["stateVersion"].as_u64()
            .map(|version| sp_runtime::StateVersion::try_from(u8::try_from(version).unwrap()).unwrap())
            .unwrap_or_default();
        let code = storage.top.get(b":code".as_slice()).cloned().unwrap_or_default();
        let mut ext = sp_io::TestExternalities::new_with_code_and_state(&code, storage, state_version);
        let root = *ext.backend.root();
        if let Some(expected) = spec["header"]["stateRoot"].as_str() {
            assert_eq!(format!("0x{}", hex::encode(root)), expected, "snapshot state root mismatch");
        }
        let (old_public, old_private, issuance) = ext.execute_with(|| {
            let (public, private) = (
                publicentity::InstitutionAccounts::<Runtime>::iter()
                    .filter_map(|(cid, name, account)| (name == old_name()).then(|| {
                        let balance = System::account(&account.account_id).encode();
                        (cid, account, balance)
                    })).collect::<Vec<_>>(),
                privateentity::InstitutionAccounts::<Runtime>::iter()
                    .filter_map(|(cid, name, account)| (name == old_name()).then(|| {
                        let balance = System::account(&account.account_id).encode();
                        (cid, account, balance)
                    })).collect::<Vec<_>>(),
            );
            assert!(public.len() > 1_000 && !private.is_empty());
            (public, private, Balances::total_issuance())
        });
        let budget = upgrade_budget();
        let started = std::time::Instant::now();
        let (used, proof) = ext.execute_and_prove(|| {
            let used = Executive::execute_on_runtime_upgrade();
            let _ = sp_io::storage::root(state_version);
            used
        });
        let raw = proof.encoded_size();
        let compact = proof.encoded_compact_size::<sp_core::Blake2Hasher>(root).unwrap();
        println!("upgrade hooks elapsed {:?}, declared {used:?}, raw proof {raw} B, compact proof {compact} B", started.elapsed());
        assert!(used.all_lte(budget));
        // 框架基准对实际状态根使用紧凑证明计量。 / FRAME benchmarks measure compact proofs at the recorded state root.
        assert!(u64::try_from(compact).unwrap() <= used.proof_size());
        ext.execute_with(|| {
            assert!(!sp_io::storage::exists(&prefix(b"InstitutionPayAccountRename", b"State")));
            for (cid, account, balance) in &old_public {
                assert!(!publicentity::InstitutionAccounts::<Runtime>::contains_key(cid, old_name()));
                assert_eq!(publicentity::InstitutionAccounts::<Runtime>::get(cid, new_name()).unwrap().encode(), account.encode());
                let reverse = publicentity::AccountRegisteredCid::<Runtime>::get(&account.account_id).unwrap();
                assert_eq!((&reverse.cid_number, reverse.account_name), (cid, new_name()));
                assert_eq!(System::account(&account.account_id).encode(), *balance);
            }
            for (cid, account, balance) in &old_private {
                assert!(!privateentity::InstitutionAccounts::<Runtime>::contains_key(cid, old_name()));
                assert_eq!(privateentity::InstitutionAccounts::<Runtime>::get(cid, new_name()).unwrap().encode(), account.encode());
                let reverse = privateentity::AccountRegisteredCid::<Runtime>::get(&account.account_id).unwrap();
                assert_eq!((&reverse.cid_number, reverse.account_name), (cid, new_name()));
                assert_eq!(System::account(&account.account_id).encode(), *balance);
            }
            assert_eq!(Balances::total_issuance(), issuance);

            // 用 FRAME 的实际入块权重校验检查升级钩子之后仍能容纳一笔原生签名交易。
            // Use FRAME's actual pre-dispatch weight check to verify that a signed native transaction fits after all upgrade hooks.
            let weights = RuntimeBlockWeights::get();
            frame_system::BlockWeight::<Runtime>::kill();
            frame_system::BlockSize::<Runtime>::kill();
            System::register_extra_weight_unchecked(weights.base_block.saturating_add(used), DispatchClass::Mandatory);
            let sender = sp_core::sr25519::Pair::from_seed(&[42; 32]);
            let tx = crate::transaction::build_signed_extrinsic_local(
                RuntimeCall::System(frame_system::Call::remark { remark: b"upgrade replay".to_vec() }),
                System::block_hash(0), 0, &sender,
            );
            let len = tx.encoded_size();
            let info = tx.get_dispatch_info();
            let (_, next_len) = frame_system::CheckWeight::<Runtime>::do_validate(&info, len).unwrap();
            assert_ok!(frame_system::CheckWeight::<Runtime>::do_prepare(&info, len, next_len));
            assert!(System::block_weight().total().all_lte(weights.max_block));
        });
        println!("local snapshot verified: {} public, {} private", old_public.len(), old_private.len());
    }
}

#[test]
fn federal_commissioner_consolidation_only_changes_retired_federal_roles() {
    use frame_support::traits::OnRuntimeUpgrade;
    use primitives::cid::code::PROVINCE_CODE_INFOS;
    use publicentity::{
        InstitutionGovernanceThresholds, InstitutionRoleAssignments, InstitutionRolePermissions,
        InstitutionRoles, Institutions, RoleCodeOf, UsedRoleCodes,
    };

    new_test_ext().execute_with(|| {
        let (_, _, federal, role) = setup_frg_citizen_identity_admin();
        let definition = InstitutionRoles::<Runtime>::take(&federal, &role).unwrap();
        let assignments = InstitutionRoleAssignments::<Runtime>::take(&federal, &role);
        let permissions = InstitutionRolePermissions::<Runtime>::take(&federal, &role);
        let federal_record = Institutions::<Runtime>::get(&federal).unwrap();
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        let city_record = Institutions::<Runtime>::get(&city).unwrap();
        let retired_roles: Vec<RoleCodeOf> = PROVINCE_CODE_INFOS.iter().map(|province| {
            [b"PROVINCE_COMMISSIONER_".as_slice(), &province.province_code]
                .concat().try_into().unwrap()
        }).collect();
        assert_eq!(retired_roles.len(), 43);
        for retired in &retired_roles {
            let mut role_def = definition.clone();
            role_def.role_code = retired.clone();
            role_def.seats = 5;
            InstitutionRoles::<Runtime>::insert(&federal, retired, role_def);
            let mut old_assignments = assignments.clone();
            old_assignments.iter_mut().for_each(|assignment| assignment.role_code = retired.clone());
            InstitutionRoleAssignments::<Runtime>::insert(&federal, retired, old_assignments);
            let mut old_permissions = permissions.clone();
            old_permissions.iter_mut().for_each(|permission| permission.role_subject.role_code = retired.clone());
            InstitutionRolePermissions::<Runtime>::insert(&federal, retired, old_permissions);
            UsedRoleCodes::<Runtime>::insert(&federal, retired, true);
        }
        InstitutionGovernanceThresholds::<Runtime>::insert(&federal, 3);
        InstitutionGovernanceThresholds::<Runtime>::insert(&city, 2);

        <crate::migrations::ConsolidateFederalRegistryCommissioners as OnRuntimeUpgrade>::on_runtime_upgrade();
        for retired in &retired_roles {
            assert!(!InstitutionRoles::<Runtime>::contains_key(&federal, retired));
            assert!(!InstitutionRoleAssignments::<Runtime>::contains_key(&federal, retired));
            assert!(!InstitutionRolePermissions::<Runtime>::contains_key(&federal, retired));
            assert!(!UsedRoleCodes::<Runtime>::contains_key(&federal, retired));
        }
        assert_eq!(Institutions::<Runtime>::get(&federal).unwrap(), federal_record);
        assert_eq!(Institutions::<Runtime>::get(&city).unwrap(), city_record);
        assert_eq!(InstitutionGovernanceThresholds::<Runtime>::get(&city), Some(2));
        assert_eq!(InstitutionGovernanceThresholds::<Runtime>::get(&federal), Some(3));
        assert_eq!(InstitutionRoles::<Runtime>::get(&federal, &role).unwrap(), definition);
        assert!(InstitutionRoleAssignments::<Runtime>::get(&federal, &role).is_empty());
        assert_eq!(InstitutionRolePermissions::<Runtime>::get(&federal, &role), permissions);

        InstitutionRoleAssignments::<Runtime>::insert(&federal, &role, &assignments);
        <crate::migrations::ConsolidateFederalRegistryCommissioners as OnRuntimeUpgrade>::on_runtime_upgrade();
        assert_eq!(InstitutionRoleAssignments::<Runtime>::get(&federal, &role), assignments);
    });
}
