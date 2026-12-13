//! 历史存储校验覆盖旧元数据布局与已退役的键空间。 / Historical validation covers legacy metadata layouts and retired key namespaces.

use super::*;
use crate::migrations::history::prefix;
use codec::Encode;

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
    use crate::migrations::RenameInstitutionPayAccounts;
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

    fn step_budget() -> Weight {
        Weight::from_parts(1_000_000_000, 2_048 + 16_384)
    }

    fn run_steps(budget: Weight) {
        for _ in 0..1024 {
            let used = RenameInstitutionPayAccounts::step_with_budget(budget);
            assert!(used.all_lte(budget));
            if used.proof_size() < 16_384 {
                return;
            }
        }
        panic!("公民付账户更名应在有界步数内完成");
    }

    fn setup_public(cid: &Cid) -> Account {
        let name = b"fixture".to_vec().try_into().unwrap();
        publicentity::Institutions::<Runtime>::insert(cid, entitybase::InstitutionInfo {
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
        });
        let account = Account {
            account_id: pay_address(cid),
            initial_balance: 271,
            created_at: 8,
        };
        publicentity::InstitutionAccounts::<Runtime>::insert(cid, old_name(), account.clone());
        publicentity::AccountRegisteredCid::<Runtime>::insert(&account.account_id, entitybase::RegisteredInstitution {
            cid_number: cid.clone(), account_name: old_name(),
        });
        account
    }

    #[test]
    fn upgrade_renames_in_place_and_survives_multiple_blocks() {
        sp_io::TestExternalities::default().execute_with(|| {
            let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
            let account = setup_public(&cid);
            drop(Balances::make_free_balance_be(&account.account_id, 100_000));
            let balance = System::account(&account.account_id).encode();
            let issuance = Balances::total_issuance();

            RenameInstitutionPayAccounts::on_runtime_upgrade();
            RenameInstitutionPayAccounts::step_with_budget(step_budget());
            assert!(publicentity::InstitutionAccounts::<Runtime>::contains_key(&cid, old_name()));
            run_steps(step_budget());

            assert!(!publicentity::InstitutionAccounts::<Runtime>::contains_key(&cid, old_name()));
            assert_eq!(publicentity::InstitutionAccounts::<Runtime>::get(&cid, new_name()).unwrap().encode(), account.encode());
            let reverse = publicentity::AccountRegisteredCid::<Runtime>::get(&account.account_id).unwrap();
            assert_eq!(reverse.cid_number, cid);
            assert_eq!(reverse.account_name, new_name());
            assert_eq!(System::account(&account.account_id).encode(), balance);
            assert_eq!(Balances::total_issuance(), issuance);
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            RenameInstitutionPayAccounts::on_runtime_upgrade();
            run_steps(step_budget());
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        });
    }

    #[test]
    fn upgrade_rejects_a_target_conflict_before_renaming_other_accounts() {
        sp_io::TestExternalities::default().execute_with(|| {
            let first = test_cid_number(b"NX013-CREGN-937676656-2026");
            let second = test_cid_number(b"SD046-CREGB-791870511-2026");
            setup_public(&first);
            let account = setup_public(&second);
            publicentity::InstitutionAccounts::<Runtime>::insert(&second, new_name(), account);

            RenameInstitutionPayAccounts::on_runtime_upgrade();
            run_steps(step_budget());

            for cid in [first, second] {
                assert!(publicentity::InstitutionAccounts::<Runtime>::contains_key(&cid, old_name()));
                assert_eq!(publicentity::AccountRegisteredCid::<Runtime>::get(pay_address(&cid)).unwrap().account_name, old_name());
            }
        });
    }

    #[test]
    #[ignore = "requires a local raw chain snapshot containing the old account registrations"]
    fn local_snapshot_renames_all_public_and_private_pay_accounts() {
        use sp_runtime::Storage;

        let file = std::env::var_os("CITIZENCHAIN_TEST_PAY_RENAME_SNAPSHOT").expect("local raw snapshot required");
        let spec: serde_json::Value = serde_json::from_reader(std::fs::File::open(file).unwrap()).unwrap();
        let top = spec["genesis"]["raw"]["top"].as_object().unwrap().iter().map(|(key, value)| {
            let decode = |value: &str| hex::decode(value.strip_prefix("0x").unwrap()).unwrap();
            (decode(key), decode(value.as_str().unwrap()))
        }).collect();
        let storage = Storage { top, ..Default::default() };
        let mut ext = sp_io::TestExternalities::new(storage);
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
        ext.execute_with(|| { RenameInstitutionPayAccounts::on_runtime_upgrade(); });
        let max = RuntimeBlockWeights::get().max_block;
        let budget = Weight::from_parts(max.ref_time() / 4, max.proof_size() / 4);
        let mut completed = false;
        for _ in 0..1024 {
            let used = ext.execute_with(|| RenameInstitutionPayAccounts::step_with_budget(budget));
            ext.commit_all().unwrap();
            assert!(used.all_lte(budget));
            if used.proof_size() < 16_384 { completed = true; break; }
        }
        assert!(completed, "local snapshot did not complete within the block budget");
        ext.execute_with(|| {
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
        });
        println!("local snapshot verified: {} public, {} private", old_public.len(), old_private.len());
    }
}
