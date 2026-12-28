//! 历史存储校验覆盖旧元数据布局与已退役的键空间。 / Historical validation covers legacy metadata layouts and retired key namespaces.

use super::*;
use crate::migrations::history::prefix;
use codec::Encode;

#[test]
fn manage_upgrade_moves_keys_and_clears_old_committee_permissions_once() {
    use frame_support::traits::OnRuntimeUpgrade;
    let cid = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
    let role = publicentity::RoleCodeOf::truncate_from(entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER.to_vec());
    new_test_ext().execute_with(|| {
        let new_key = ::manage::CurrentGrandpaKeys::<Runtime>::hashed_key_for(&cid);
        let old_key = [
            sp_io::hashing::twox_128(b"GrandpaKey").as_slice(),
            &new_key[16..],
        ].concat();
        let pubkey = [63u8; 32];
        sp_io::storage::set(&old_key, &pubkey.encode());
        let original = publicentity::InstitutionRolePermissions::<Runtime>::get(&cid, &role);
        let mut with_legacy = original.clone();
        let mut permission = with_legacy[0].clone();
        permission.business_action_id.module_tag = b"gra-key".to_vec().try_into().unwrap();
        with_legacy.try_push(permission).unwrap();
        publicentity::InstitutionRolePermissions::<Runtime>::insert(&cid, &role, with_legacy);
        <crate::migrations::MoveGrandpaKeys as OnRuntimeUpgrade>::on_runtime_upgrade();
        assert!(!sp_io::storage::exists(&old_key));
        assert_eq!(::manage::CurrentGrandpaKeys::<Runtime>::get(&cid), Some(pubkey));
        assert_eq!(publicentity::InstitutionRolePermissions::<Runtime>::get(&cid, &role), original);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        <crate::migrations::MoveGrandpaKeys as OnRuntimeUpgrade>::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn retire_address_registry_rejects_active_rows_and_clears_retired_prefixes() {
    use crate::migrations::RetireAddressRegistry;
    use frame_support::weights::Weight;
    sp_io::TestExternalities::default().execute_with(|| {
        let mut live = prefix(b"Address", b"AddressNameHashes").to_vec();
        live.push(1);
        let metadata = prefix(b"Address", b"CatalogVersion");
        let legacy = prefix(b"AddressRegistry", b"CatalogHash");
        for key in [live.as_slice(), metadata.as_slice(), legacy.as_slice()] {
            sp_io::storage::set(key, b"fixture");
        }
        assert!(RetireAddressRegistry::migrate(Weight::MAX).is_err());
        assert!(sp_io::storage::exists(&metadata));
        assert!(sp_io::storage::exists(&legacy));
        sp_io::storage::clear(&live);
        let (_, removed, _) = RetireAddressRegistry::migrate(Weight::MAX).unwrap();
        assert_eq!(removed, 2);
        assert!(!sp_io::storage::exists(&metadata));
        assert!(!sp_io::storage::exists(&legacy));
        assert_eq!(RetireAddressRegistry::migrate(Weight::MAX).unwrap().1, 0);
    });
}

#[test]
fn local_registrar_migration_rejects_missing_city_registry_without_writes() {
    use publicentity::{InstitutionRegistrarByCid as Registrars, Institutions};
    new_test_ext().execute_with(|| {
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        Registrars::<Runtime>::remove(&city);
        Institutions::<Runtime>::remove(&city);
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_eq!(crate::migrations::ReassignLocalPublicRegistrars::migrate(frame_support::weights::Weight::MAX),
            Err(sp_runtime::DispatchError::Other("市镇公权机构缺少属地市注册局")));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
    });
}

#[test]
fn local_registrar_migration_recovers_proven_ownership_and_preserves_ordinary_registration() {
    use crate::migrations::ReassignLocalPublicRegistrars;
    use publicentity::{InstitutionRegistrarByCid as Registrars, Institutions};
    use frame_support::weights::Weight;
    new_test_ext().execute_with(|| {
        let federal = test_cid_number(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes());
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        let target = Institutions::<Runtime>::iter().find(|(cid, info)| {
            entitybase::roles::requires_municipal_registrar(info.institution_code)
                && genesis::cid::number::cid_scope_codes(cid) == Ok((*b"NX", *b"013"))
        }).unwrap().0;
        let ordinary = test_cid_number(&real_cid_number("registrar-proven-ordinary", "GUN", "0"));
        let mut info = Institutions::<Runtime>::get(&federal).unwrap();
        info.institution_code = *b"GUN\0";
        Institutions::<Runtime>::insert(&ordinary, info);
        let foundation = test_cid_number(genesis::genesis::CITIZENCHAIN_FOUNDATION.cid_number.as_bytes());
        Registrars::<Runtime>::remove(&city);
        Registrars::<Runtime>::insert(&target, &federal);
        privateentity::InstitutionRegistrarByCid::<Runtime>::remove(&foundation);
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_eq!(ReassignLocalPublicRegistrars::migrate(Weight::MAX),
            Err(sp_runtime::DispatchError::Other("普通公权机构缺少可验证的登记归属")));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
        Registrars::<Runtime>::insert(&ordinary, &federal);
        assert_eq!(ReassignLocalPublicRegistrars::migrate(Weight::MAX).unwrap().1, 3);
        assert_eq!(Registrars::<Runtime>::get(city.clone()), Some(federal.clone()));
        assert_eq!(Registrars::<Runtime>::get(target), Some(city));
        assert_eq!(Registrars::<Runtime>::get(ordinary), Some(federal.clone()));
        assert_eq!(privateentity::InstitutionRegistrarByCid::<Runtime>::get(foundation), Some(federal));
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_eq!(ReassignLocalPublicRegistrars::migrate(Weight::MAX).unwrap().1, 0);
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn genesis_catalog_registrar_recovery_fits_one_upgrade() {
    use crate::migrations::ReassignLocalPublicRegistrars;
    use privateentity::InstitutionRegistrarByCid as PrivateRegistrars;
    use publicentity::InstitutionRegistrarByCid as PublicRegistrars;

    new_test_ext().execute_with(|| {
        let public: Vec<_> = PublicRegistrars::<Runtime>::iter().collect();
        let private: Vec<_> = PrivateRegistrars::<Runtime>::iter().collect();
        assert_eq!(public.len(), publicentity::Institutions::<Runtime>::iter_keys().count());
        assert_eq!(private.len(), privateentity::Institutions::<Runtime>::iter_keys().count());
        for (cid, _) in &public {
            PublicRegistrars::<Runtime>::remove(cid);
        }
        for (cid, _) in &private {
            PrivateRegistrars::<Runtime>::remove(cid);
        }
        let limits = RuntimeBlockWeights::get();
        let budget = limits.max_block.saturating_sub(limits.base_block);
        let (used, written) = ReassignLocalPublicRegistrars::migrate(budget).unwrap();
        assert!(used.all_lte(budget));
        assert_eq!(written, public.len() + private.len());
        assert_eq!(PublicRegistrars::<Runtime>::iter().collect::<Vec<_>>(), public);
        assert_eq!(PrivateRegistrars::<Runtime>::iter().collect::<Vec<_>>(), private);
    });
}

#[test]
#[ignore = "requires the local finalized raw state export"]
fn local_finalized_registrar_migration_fits_one_upgrade() {
    use genesis::cid::{
        code::{admin_level, AdminLevel},
        country::country_zf::FEDERAL_REGISTRY_CID,
        number::{cid_scope_codes, parse_cid_number_parts_bytes},
    };
    use publicentity::InstitutionRegistrarByCid as Registrars;

    let file = std::path::PathBuf::from(
        std::env::var_os("CITIZENCHAIN_TEST_REGISTRAR_SNAPSHOT").expect("raw finalized snapshot")
    );
    let spec: serde_json::Value = serde_json::from_reader(std::fs::File::open(&file).unwrap()).unwrap();
    let block: serde_json::Value = serde_json::from_reader(
        std::fs::File::open(file.with_file_name("header.json")).expect("exported finalized block")
    ).unwrap();
    let decode = |text: &str| hex::decode(text.strip_prefix("0x").unwrap()).unwrap();
    let storage = sp_runtime::Storage {
        top: spec["genesis"]["raw"]["top"].as_object().expect("raw state export").iter()
            .map(|(key, value)| (decode(key), decode(value.as_str().unwrap()))).collect(),
        ..Default::default()
    };
    let code = storage.top[b":code".as_slice()].clone();
    let expected_root = block["block"]["header"]["stateRoot"].as_str()
        .or_else(|| block["header"]["stateRoot"].as_str()).unwrap();
    let mut state_version = sp_runtime::StateVersion::V0;
    let mut ext = sp_io::TestExternalities::new_with_code_and_state(&code, storage.clone(), state_version);
    if format!("{:#x}", ext.backend.root()) != expected_root {
        state_version = sp_runtime::StateVersion::V1;
        ext = sp_io::TestExternalities::new_with_code_and_state(&code, storage, state_version);
    }
    let root = *ext.backend.root();
    assert_eq!(format!("{root:#x}"), expected_root);
    ext.execute_with(|| {
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
        let mut majority_ready = 0;
        let mut unanimous_ready = 0;
        let mut below_minimum = Vec::new();
        for institution in COUNTRY_CB.iter() {
            let cid = institution.cid_number.as_bytes();
            let state = crate::Manage::governance_state(cid).expect("reserve institution exists in finalized state");
            if ::manage::approval::configuration_threshold(&state.signers).is_some() {
                unanimous_ready += 1;
                majority_ready += usize::from(state.signers.iter().any(|signer| signer.role == LR));
            } else {
                let administrators = state.signers.iter().filter(|signer| signer.role == ADMIN).count();
                below_minimum.push((institution.cid_number, administrators));
            }
        }
        println!("GRANDPA governance at {root:?}: {majority_ready} LR majority, {unanimous_ready} all administrators, below threshold {below_minimum:?}");
    });
    let (before, private_before) = ext.execute_with(|| (
        Registrars::<Runtime>::iter().collect::<Vec<_>>(),
        privateentity::InstitutionRegistrarByCid::<Runtime>::iter().collect::<Vec<_>>(),
    ));
    let mut cities = alloc::collections::BTreeMap::new();
    for (cid, _) in &before {
        let code = parse_cid_number_parts_bytes(cid.as_slice()).unwrap().institution;
        if code == *b"CREG" {
            assert!(cities.insert(cid_scope_codes(cid.as_slice()).unwrap(), cid).is_none());
        }
    }
    let expected = |cid: &publicentity::CidNumberOf<Runtime>, owner: &publicentity::CidNumberOf<Runtime>| {
        let code = parse_cid_number_parts_bytes(cid.as_slice()).unwrap().institution;
        if code != *b"CREG" && owner.as_slice() == FEDERAL_REGISTRY_CID.as_bytes()
            && matches!(admin_level(&code), Some(AdminLevel::City | AdminLevel::Town))
        {
            cities[&cid_scope_codes(cid.as_slice()).unwrap()].clone()
        } else {
            owner.clone()
        }
    };
    let count = before.iter().filter(|(cid, owner)| expected(cid, owner) != *owner).count();
    assert!(count > 0);
    let limits = RuntimeBlockWeights::get();
    let budget = limits.max_block.saturating_sub(limits.base_block);
    let (used, proof) = ext.execute_and_prove(|| {
        let used = Executive::execute_on_runtime_upgrade();
        let _ = sp_io::storage::root(state_version);
        used
    });
    let compact = proof.encoded_compact_size::<sp_core::Blake2Hasher>(root).unwrap();
    println!("state root {root:?}; reassigned {count}; declared {used:?}; compact proof {compact}; budget {budget:?}");
    ext.execute_with(|| {
        assert_eq!(Registrars::<Runtime>::iter_keys().count(), before.len());
        for (cid, owner) in &before {
            assert_eq!(Registrars::<Runtime>::get(cid).as_ref(), Some(&expected(cid, owner)), "{cid:?}");
        }
        assert_eq!(privateentity::InstitutionRegistrarByCid::<Runtime>::iter().collect::<Vec<_>>(), private_before);
        assert_eq!(crate::migrations::ReassignLocalPublicRegistrars::migrate(budget).unwrap().1, 0);
        for pallet in [b"Address".as_slice(), b"AddressRegistry".as_slice()] {
            let prefix = sp_io::hashing::twox_128(pallet);
            assert!(!sp_io::storage::next_key(&prefix).is_some_and(|key| key.starts_with(&prefix)));
        }
        assert!(publicentity::InstitutionRolePermissions::<Runtime>::iter_values()
            .flatten().all(|grant| grant.business_action_id.module_tag.as_slice() != b"addr-reg"));
        assert!(privateentity::InstitutionRolePermissions::<Runtime>::iter_values()
            .flatten().all(|grant| grant.business_action_id.module_tag.as_slice() != b"addr-reg"));
    });
    assert!(used.all_lte(budget));
    assert!(compact as u64 <= budget.proof_size());
}

#[test]
fn bureau_director_role_rename_preserves_assignments_and_permissions() {
    use crate::migrations::RenameFederalSecurityBureauDirector;
    use genesis::cid::{code::FSC, country::country_zf::COUNTRY_ZF};
    use entitybase::roles::ROLE_CODE_BUREAU_DIRECTOR;
    use publicentity::{InstitutionRoleAssignments, InstitutionRolePermissions, InstitutionRoles, RoleCodeOf};

    sp_io::TestExternalities::default().execute_with(|| {
        let cid = test_cid_number(COUNTRY_ZF.iter().find(|entry| {
            genesis::cid::code::institution_code_from_cid_number(entry.cid_number) == Some(FSC)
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
        let permissions: publicentity::roles::RolePermissionsOf<Runtime> = vec![entitybase::RoleBusinessPermission {
            role_subject: entitybase::RoleSubject { cid_number: cid.clone(), role_code: old.clone() },
            business_action_id: entitybase::BusinessActionId {
                module_tag: b"multisig".to_vec().try_into().unwrap(), action_code: 0,
            },
            operation: entitybase::RolePermissionOperation::Propose,
        }].try_into().unwrap();
        let members: publicentity::roles::RoleAssignmentsOf<Runtime> = vec![member.clone()].try_into().unwrap();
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

        let subject = voteengine::ProposalSubject::PersonalAccount(account.clone());
        voteengine::ActiveProposalsBySubject::<Runtime>::insert(
            &subject, frame_support::BoundedVec::truncate_from(vec![42]),
        );
        use crate::migrations::MovePersonalThresholds;
        let migrate = MovePersonalThresholds::migrate;
        assert!(!MovePersonalThresholds::ready());
        assert!(migrate(Weight::MAX).1.is_err());
        assert!(migrate(Weight::zero()).1.is_err());
        assert!(sp_io::storage::exists(&old));
        assert_eq!(personal::ActiveThresholds::<Runtime>::get(&account), None);

        voteengine::ActiveProposalsBySubject::<Runtime>::remove(subject);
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
    use genesis::accounts::{AccountKind, RESERVED_NAME_PAY};
    use genesis::core_const::CC58_FORMAT;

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
        assert_eq!(weights.max_block.proof_size(), 64 * 1024 * 1024);
        assert_eq!(normal.proof_size(), 12 * 1024 * 1024);
        assert_eq!(normal.ref_time(), 45 * WEIGHT_REF_TIME_PER_SECOND);
        assert_eq!(operational.max_total, Some(weights.max_block));
        assert_eq!(operational.reserved.unwrap().proof_size(), 16 * 1024 * 1024);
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
            let tx = crate::Transaction::build_signed_extrinsic_local(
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
fn federal_registry_threshold_migration_is_idempotent_and_removes_only_frg() {
    use crate::migrations::RemoveFederalRegistryGovernanceThreshold;
    use frame_support::traits::OnRuntimeUpgrade;
    use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
    use publicentity::InstitutionGovernanceThresholds;

    new_test_ext().execute_with(|| {
        let federal = test_cid_number(FEDERAL_REGISTRY_CID.as_bytes());
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        InstitutionGovernanceThresholds::<Runtime>::insert(&city, 2);
        let expected: Vec<_> = InstitutionGovernanceThresholds::<Runtime>::iter().collect();
        assert!(expected.iter().all(|(cid, _)| cid != &federal));
        InstitutionGovernanceThresholds::<Runtime>::insert(&federal, 3);

        for _ in 0..2 {
            RemoveFederalRegistryGovernanceThreshold::on_runtime_upgrade();
            assert_eq!(InstitutionGovernanceThresholds::<Runtime>::get(&federal), None);
            assert_eq!(InstitutionGovernanceThresholds::<Runtime>::iter().collect::<Vec<_>>(), expected);
        }
    });
}

#[test]
fn federal_commissioner_consolidation_only_changes_retired_federal_roles() {
    use frame_support::traits::OnRuntimeUpgrade;
    use genesis::cid::code::PROVINCE_CODE_INFOS;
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

#[test]
fn account_auth_moves_registered_pq_key_and_rejects_conflicting_destination() {
    use crate::{extrinsic::{pq_public_key_storage_key, PqPublicKey}, migrations::MoveAccountKeys};
    sp_io::TestExternalities::default().execute_with(|| {
        let public = crate::mldsa::public_key(&[0x72; 32]);
        let account = AccountId::new(crate::mldsa::account_id(&public));
        let key = PqPublicKey::hashed_key_for(&account);
        assert_eq!(key, pq_public_key_storage_key(account.as_ref()));
        let mut old = frame_support::storage::storage_prefix(b"Mldsa", b"PqPublicKey").to_vec();
        old.extend_from_slice(<AccountId as AsRef<[u8; 32]>>::as_ref(&account));
        sp_io::storage::set(&old, &public.encode());
        PqPublicKey::insert(&account, crate::mldsa::public_key(&[0x73; 32]));
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(MoveAccountKeys::migrate(Weight::MAX).is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        PqPublicKey::remove(&account);
        assert_ok!(MoveAccountKeys::migrate(Weight::MAX));
        assert_eq!(PqPublicKey::get(&account), Some(public));
        assert!(!sp_io::storage::exists(&old));
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_ok!(MoveAccountKeys::migrate(Weight::MAX));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn vote_engine_migration_moves_raw_state_once_and_archives_historical_snapshots() {
    use crate::migrations::MoveVoteEngineStorage;
    use frame_support::storage::storage_prefix;

    sp_io::TestExternalities::default().execute_with(|| {
        let old = |table| storage_prefix(b"VotingEngine", table).to_vec();
        let next_id = old(b"NextProposalId");
        let version = old(b":__STORAGE_VERSION__:");
        let proposal = [old(b"Proposals"), vec![42; 32]].concat();
        let snapshot = [old(b"VoterSnapshot"), vec![42; 32]].concat();
        let cleanup = [old(b"PendingProposalCleanups"), vec![42; 32]].concat();
        let target = |key: &[u8]| crate::guard_vote_engine_migration_target(key).unwrap();
        let entries = [
            (&next_id, 45u128.encode()),
            (&version, 1u16.encode()),
            (&proposal, vec![3, 4]),
            (&snapshot, vec![5, 6]),
            (&cleanup, vec![6]),
        ];
        for (key, value) in &entries {
            sp_io::storage::set(key, value);
        }
        // 模拟 FRAME 的升级前版本初始化。 / Reproduce the version marker FRAME writes before migrations.
        sp_io::storage::set(&target(&version), &2u16.encode());
        assert!(MoveVoteEngineStorage::migrate(Weight::MAX).is_err());
        sp_io::storage::set(&target(&version), &1u16.encode());
        sp_io::storage::set(&target(&proposal), &[0xff]);
        let root = || sp_io::storage::root(sp_runtime::StateVersion::V1);
        let before = root();
        assert!(MoveVoteEngineStorage::migrate(Weight::MAX).is_err());
        assert_eq!(root(), before);

        sp_io::storage::clear(&target(&proposal));
        let before = root();
        let needed = frame_support::storage::with_transaction(|| {
            frame_support::storage::TransactionOutcome::Rollback(
                MoveVoteEngineStorage::migrate(Weight::MAX),
            )
        }).expect("measure isolated migration");
        assert_eq!(root(), before);
        assert!(MoveVoteEngineStorage::migrate(needed.saturating_sub(Weight::from_parts(0, 1))).is_err());
        assert_eq!(root(), before);
        assert_ok!(MoveVoteEngineStorage::migrate(Weight::MAX));

        for (key, value) in &entries {
            assert!(!sp_io::storage::exists(key));
            if *key != &snapshot && *key != &cleanup {
                assert_eq!(sp_io::storage::get(&target(key)).as_deref(), Some(value.as_slice()));
            }
        }
        let new_snapshot = [storage_prefix(b"VoteEngine", b"VoterSnapshot").to_vec(), vec![42; 32]].concat();
        assert!(!sp_io::storage::exists(&new_snapshot));
        let archive = [storage_prefix(b"RuntimeMigrations", b"VoterSnapshot").to_vec(), vec![42; 32]].concat();
        assert_eq!(sp_io::storage::get(&archive).as_deref(), Some(&[5u8, 6][..]));
        assert_eq!(
            sp_io::storage::get(&target(&cleanup)).as_deref(),
            Some(voteengine::PendingCleanupStage::InstitutionTicketCounts.encode().as_slice()),
        );
        let migrated = root();
        assert_ok!(MoveVoteEngineStorage::migrate(Weight::MAX));
        assert_eq!(root(), migrated);
    });
}

#[test]
#[ignore = "需交付从同一最终块只读导出的投票引擎隔离快照"]
fn replay_finalized_vote_engine_storage() {
    use crate::migrations::MoveVoteEngineStorage;
    use frame_support::storage::storage_prefix;

    let path = std::env::var_os("CITIZENCHAIN_VOTE_ENGINE_SNAPSHOT")
        .expect("必须交付隔离快照");
    let entries: std::collections::BTreeMap<String, String> =
        serde_json::from_slice(&std::fs::read(path).expect("读取隔离快照"))
            .expect("解码隔离快照");
    assert!(!entries.is_empty());
    sp_io::TestExternalities::default().execute_with(|| {
        let old = sp_io::hashing::twox_128(b"VotingEngine");
        let new = sp_io::hashing::twox_128(b"VoteEngine");
        let snapshots = storage_prefix(b"VotingEngine", b"VoterSnapshot");
        let cleanups = storage_prefix(b"VotingEngine", b"PendingProposalCleanups");
        let entries: Vec<_> = entries.iter().map(|(key, value)| {
            let key = hex::decode(key).expect("存量键编码");
            let value = hex::decode(value).expect("存量值编码");
            assert!(key.starts_with(&old));
            sp_io::storage::set(&key, &value);
            (key, value)
        }).collect();
        let limits = crate::configs::RuntimeBlockWeights::get();
        let budget = limits.max_block.saturating_sub(limits.base_block);
        let weight = MoveVoteEngineStorage::migrate(budget).expect("重放最终块投票存储迁移");
        assert!(weight.all_lte(budget));
        let (mut moved, mut archived) = (0, 0);
        for (key, mut value) in entries {
            assert!(!sp_io::storage::exists(&key));
            let target = [new.as_slice(), &key[old.len()..]].concat();
            if key.starts_with(&snapshots) {
                assert!(!sp_io::storage::exists(&target));
                assert!(crate::guard_vote_engine_migration_target(&key).is_none());
                let archive = [storage_prefix(b"RuntimeMigrations", b"VoterSnapshot").as_slice(), &key[32..]].concat();
                assert_eq!(sp_io::storage::get(&archive).as_deref(), Some(value.as_slice()));
                archived += 1;
            } else {
                if key.starts_with(&cleanups) && value == [6] {
                    value = voteengine::PendingCleanupStage::InstitutionTicketCounts.encode();
                }
                assert_eq!(crate::guard_vote_engine_migration_target(&key), Some(target.clone()));
                assert_eq!(sp_io::storage::get(&target).as_deref(), Some(value.as_slice()));
                moved += 1;
            }
        }
        assert!(!sp_io::storage::next_key(&old).is_some_and(|key| key.starts_with(&old)));
        let final_root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_ok!(MoveVoteEngineStorage::migrate(budget));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), final_root);
        println!("迁入 {moved} 键，归档 {archived} 键，升级预算使用 {weight:?} / {budget:?}");
    });
}

#[test]
fn manage_prefix_move_preserves_all_tables_and_rejects_conflicts() {
    use crate::migrations::MoveManageStorage;
    use frame_support::weights::Weight;
    sp_io::TestExternalities::default().execute_with(|| {
        let cid = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let pending = ::manage::PendingGrandpaKeyChangeState {
            actor_cid_number: cid.clone(),
            initiator_account_id: crate::AccountId::new([1; 32]),
            old_public_key: [7; 32],
            new_public_key: [8; 32],
            proof_nonce: 9,
            change_kind: ::manage::GrandpaKeyChangeKind::EmergencyRecovery,
            expected_set_id: 4,
            scheduled_at: 16u32,
            activate_at: 46u32,
        };
        let mut rows = Vec::new();
        for (new, value) in [
            (::manage::CurrentGrandpaKeys::<Runtime>::hashed_key_for(&cid), [7u8; 32].encode()),
            (::manage::GrandpaKeyOwnerByKey::<Runtime>::hashed_key_for([7; 32]), cid.encode()),
            (::manage::ReservedGrandpaKeys::<Runtime>::hashed_key_for([8; 32]), cid.encode()),
            (::manage::NextGrandpaKeyProofNonce::<Runtime>::hashed_key_for(&cid), 10u64.encode()),
            (::manage::PendingGrandpaKeyChange::<Runtime>::hashed_key().to_vec(), pending.encode()),
            (prefix(b"Manage", b":__STORAGE_VERSION__:").to_vec(), 0u16.encode()),
        ] {
            let old = [sp_io::hashing::twox_128(b"manage").as_slice(), &new[16..]].concat();
            sp_io::storage::set(&old, &value);
            rows.push((old, new, value));
        }
        sp_io::storage::set(&prefix(b"RuntimeMigrations", b"GrandpaKeyToManage"), &[1]);
        sp_io::storage::set(&rows[0].1, &[99]);
        assert!(MoveManageStorage::migrate(Weight::MAX).is_err());
        assert_eq!(sp_io::storage::get(&rows[0].1).unwrap().as_ref(), &[99]);
        sp_io::storage::clear(&rows[0].1);
        let unknown = [sp_io::hashing::twox_128(b"manage"), [255; 16]].concat();
        sp_io::storage::set(&unknown, &[1]);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(MoveManageStorage::migrate(Weight::MAX).is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        sp_io::storage::clear(&unknown);
        assert!(MoveManageStorage::migrate(Weight::zero()).is_err());
        // 复现 FRAME 在 SingleBlockMigrations 前预置新模块版本键的真实顺序。
        let marker = prefix(b"Manage", b":__STORAGE_VERSION__:");
        sp_io::storage::set(&marker, &[1, 0]);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(MoveManageStorage::migrate(Weight::MAX).is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        sp_io::storage::set(&marker, &[0, 0]);
        MoveManageStorage::migrate(Weight::MAX).unwrap();
        for (old, new, value) in rows {
            assert!(!sp_io::storage::exists(&old));
            assert_eq!(sp_io::storage::get(&new).unwrap().to_vec(), value);
        }
        assert_eq!(::manage::PendingGrandpaKeyChange::<Runtime>::get(), Some(pending));
        assert_eq!(::manage::NextGrandpaKeyProofNonce::<Runtime>::get(&cid), 10);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        MoveManageStorage::migrate(Weight::MAX).unwrap();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

/// 从真实最终状态验证替代 WASM 初始化，逐键核对管理数据和旧前缀清理。
#[test]
#[ignore = "requires RESCUE_STATE and RESCUE_WASM from the finalized recovery snapshot"]
fn manage_recovery_wasm_preserves_finalized_state() {
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::Header as _;
    let snapshot: serde_json::Value = serde_json::from_slice(&std::fs::read(std::env::var("RESCUE_STATE").unwrap()).unwrap()).unwrap();
    let bytes = |s: &str| hex::decode(s.strip_prefix("0x").unwrap()).unwrap();
    let state: std::collections::BTreeMap<Vec<u8>, Vec<u8>> = snapshot["rows"].as_array().unwrap().iter()
        .map(|r| (bytes(r[0].as_str().unwrap()), bytes(r[1].as_str().unwrap()))).collect();
    let mut backend = sp_state_machine::new_in_mem::<sp_runtime::traits::BlakeTwo256>();
    backend.insert([(None, state.iter().map(|(k,v)| (k.clone(),Some(v.clone()))).collect::<Vec<_>>())], sp_runtime::StateVersion::V0);
    assert_eq!(backend.root().as_bytes(), bytes(snapshot["header"]["stateRoot"].as_str().unwrap()));
    let wasm = std::fs::read(std::env::var("RESCUE_WASM").unwrap()).unwrap();
    let fetcher = WrappedRuntimeCode(wasm.as_slice().into());
    let code = RuntimeCode { code_fetcher: &fetcher, heap_pages: None, hash: sp_io::hashing::blake2_256(&wasm).to_vec() };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let mut ext = sp_state_machine::BasicExternalities::new_empty();
    ext.register_extension(sp_core::traits::ReadRuntimeVersionExt::new(executor.clone()));
    let height = u32::from_str_radix(snapshot["header"]["number"].as_str().unwrap().trim_start_matches("0x"),16).unwrap();
    let header = crate::opaque::Header::new(height+1, Default::default(), Default::default(), sp_core::H256::from_slice(&bytes(snapshot["at"].as_str().unwrap())), Default::default());
    let mut overlay = sp_state_machine::OverlayedChanges::default();
    sp_state_machine::StateMachine::new(&backend, &mut overlay, &executor, "Core_initialize_block", &header.encode(), ext.extensions(), &code, CallContext::Onchain { import: false }).execute().unwrap();
    let changes = overlay.drain_storage_changes(&backend,sp_runtime::StateVersion::V0).unwrap();
    let delta: std::collections::BTreeMap<_,_> = changes.main_storage_changes.into_iter().collect();
    let post = |k: &[u8]| delta.get(k).cloned().unwrap_or_else(|| state.get(k).cloned());
    let mut moved = 0;
    for (key,value) in &state {
        if key.starts_with(&sp_io::hashing::twox_128(b"manage")) {
            let target = crate::migrations::guard_manage_target(key).unwrap();
            assert_eq!(post(key),None); assert_eq!(post(&target).as_ref(),Some(value)); moved+=1;
        }
    }
    assert_eq!(moved,89);
    for (name,expected) in [(b"manage".as_slice(),89),(b"Offchain",1),(b"Square",10),(b"PersonalManage",1),(b"PersonalAdmins",1)] {
        let prefix=sp_io::hashing::twox_128(name);
        assert_eq!(state.keys().filter(|k| k.starts_with(&prefix)).count(),expected);
        assert!(state.keys().chain(delta.keys()).filter(|k| k.starts_with(&prefix)).all(|k| post(k).is_none()));
    }
    assert_eq!(post(&prefix(b"Offbank",b":__STORAGE_VERSION__:")),Some(vec![0,0]));
    println!("verified snapshot {} rows, 89 management values preserved, 102 retired source keys removed",state.len());
}

#[test]
fn retired_storage_rejects_unknown_data_before_deleting_versions() {
    use crate::migrations::{RetireLegacyStorage, PERSONAL_VERSIONS};
    use frame_support::weights::Weight;
    sp_io::TestExternalities::default().execute_with(|| {
        let versions = PERSONAL_VERSIONS.map(|p| prefix(p, b":__STORAGE_VERSION__:"));
        for key in &versions {sp_io::storage::set(key, &[0,0]);}
        let live = prefix(b"Personal", b":__STORAGE_VERSION__:");
        sp_io::storage::set(&live, &[1,0]);
        let bad = prefix(b"Square", b"Unknown");
        sp_io::storage::set(&bad, &[9]);
        assert!(RetireLegacyStorage::migrate(Weight::MAX).is_err());
        assert!(versions.iter().all(|k| sp_io::storage::exists(k)));
        sp_io::storage::clear(&bad);
        assert!(RetireLegacyStorage::migrate(Weight::zero()).is_err());
        RetireLegacyStorage::migrate(Weight::MAX).unwrap();
        assert!(versions.iter().all(|k| !sp_io::storage::exists(k)));
        assert!(sp_io::storage::exists(&live));
        RetireLegacyStorage::migrate(Weight::MAX).unwrap();
    });
}

/// 只读取隔离现场中已核准的历史最终块记录，不打开节点库。
#[test]
#[ignore = "需交付第1680块的公开退役键值"]
fn approved_retirement_snapshot_is_atomic() {
    use crate::migrations::RetireLegacyStorage;
    use frame_support::weights::Weight;
    let path = std::env::var_os("RETIRED_ROWS").unwrap();
    let input: Vec<(String,String)> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rows: Vec<_> = input.iter().map(|(k,v)| (hex::decode(k).unwrap(),hex::decode(v).unwrap())).collect();
    assert!(crate::approved_square_rows(&rows));
    sp_io::TestExternalities::default().execute_with(|| {
        for (key,value) in &rows {sp_io::storage::set(key,value);}
        sp_io::storage::set(&rows[0].0, &[7]);
        assert!(RetireLegacyStorage::migrate(Weight::MAX).is_err());
        assert!(rows.iter().all(|(key,_)| sp_io::storage::exists(key)));
        sp_io::storage::set(&rows[0].0,&rows[0].1);
        RetireLegacyStorage::migrate(Weight::MAX).unwrap();
        assert!(rows.iter().all(|(key,_)| !sp_io::storage::exists(key)));
    });
}

// 公私权使用真实Runtime装配，索引初始化及回填不能改写任职原记录。
#[test]
fn assignment_indexes_initialize_once_and_preserve_source_records() {
    use frame_support::traits::OnRuntimeUpgrade;
    new_test_ext().execute_with(|| {
        let public = publicentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>();
        let private = privateentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>();
        publicentity::AssignmentIndexReady::<Runtime>::kill();
        privateentity::AssignmentIndexReady::<Runtime>::kill();
        crate::migrations::StartAssignmentIndexes::on_runtime_upgrade();
        assert!(!publicentity::AssignmentIndexReady::<Runtime>::get());
        assert!(!privateentity::AssignmentIndexReady::<Runtime>::get());
        PublicEntity::backfill_assignment_index(frame_support::weights::Weight::MAX);
        PrivateEntity::backfill_assignment_index(frame_support::weights::Weight::MAX);
        assert!(publicentity::AssignmentIndexReady::<Runtime>::get());
        assert!(privateentity::AssignmentIndexReady::<Runtime>::get());
        let before = sp_io::storage::root(VERSION.state_version());
        crate::migrations::StartAssignmentIndexes::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(VERSION.state_version()), before);
        assert_eq!(publicentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(), public);
        assert_eq!(privateentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(), private);
    });
}


#[test]
fn miner_transfer_is_exact_once_and_preserves_supply_and_other_accounts() {
    use crate::migrations::TransferMinerFunds;
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(0, sp_core::H256::from(genesis::genesis::GENESIS_HASH));
        let (from, to) = TransferMinerFunds::accounts();
        assert_eq!(from.to_string(), "w5HFTMvWt6zzM7Q9PQpHx2stVmPGPgmEHAxyLkZ9kmF23oVY1");
        assert_eq!(to.to_string(), "w5CYRC62aFf9ErMupisbVAjf1zN3k6LuDhUVV8pnx95ra43hE");
        let other = AccountId::new([83; 32]);
        let _ = Balances::make_free_balance_be(&from, 2_520_467_756);
        let _ = Balances::make_free_balance_be(&to, 9_999_832);
        let _ = Balances::make_free_balance_be(&other, 1000);
        let issuance = Balances::total_issuance();
        let other_before = System::account(&other);
        assert_eq!(TransferMinerFunds::migrate(), Ok(2_520_467_756));
        assert_eq!(Balances::free_balance(&from), 0);
        assert_eq!(Balances::free_balance(&to), 2_530_467_588);
        assert_eq!(Balances::total_issuance(), issuance);
        assert_eq!(System::account(&other), other_before);
        // 成功后新入账保留，不会在下一次升级被再次扫走。
        let _ = Balances::make_free_balance_be(&from, 1000);
        let root = sp_io::storage::root(VERSION.state_version());
        assert_eq!(TransferMinerFunds::migrate(), Ok(0));
        assert_eq!(sp_io::storage::root(VERSION.state_version()), root);
    });
}

#[test]
fn miner_transfer_rejects_wrong_chain_reserved_and_frozen_without_writes() {
    use crate::migrations::TransferMinerFunds;
    for mode in [0, 1, 2] {
        new_test_ext().execute_with(|| {
            let (from, _) = TransferMinerFunds::accounts();
            let _ = Balances::make_free_balance_be(&from, 1000);
            if mode != 0 { frame_system::BlockHash::<Runtime>::insert(0, sp_core::H256::from(genesis::genesis::GENESIS_HASH)); }
            frame_system::Account::<Runtime>::mutate(&from, |account| {
                if mode == 1 {account.data.reserved = 100;}
                if mode == 2 {account.data.frozen = 100;}
            });
            let root = sp_io::storage::root(VERSION.state_version());
            assert!(TransferMinerFunds::migrate().is_err());
            assert_eq!(sp_io::storage::root(VERSION.state_version()), root);
        });
    }
}


/// 只在显式交付的只读最终块副本上排演；逐钩子差异与真实Executive结果必须一致。
#[test]
#[ignore = "requires CITIZENCHAIN_TEST_UPGRADE_SNAPSHOT from a verified finalized block"]
fn replay_finalized_upgrade_hooks() {
    use crate::migrations::{
        appointments::{PLANS, REMAINING},
        AppointmentsInstalled, CandidatesInstalled, WalletsReplaced, WALLET_BINDINGS,
    };
    use entitybase::roles::{
        ROLE_CODE_ACCOUNT_ADMINISTRATOR, ROLE_CODE_LEGAL_REPRESENTATIVE,
        ROLE_CODE_SYSTEM_ADMINISTRATOR,
    };
    use frame_support::traits::{BeforeAllRuntimeMigrations, OnRuntimeUpgrade};
    use identity::{CandidateIdentityByCid, CidRegistry, VotingIdentityByCid};
    use std::collections::BTreeMap;
    let path = std::path::PathBuf::from(std::env::var_os("CITIZENCHAIN_TEST_UPGRADE_SNAPSHOT").unwrap());
    let document: serde_json::Value = serde_json::from_reader(std::fs::File::open(&path).unwrap()).unwrap();
    let decode = |v: &str| hex::decode(v.strip_prefix("0x").unwrap()).unwrap();
    let mut state: BTreeMap<Vec<u8>,Vec<u8>> = document["genesis"]["raw"]["top"].as_object().unwrap().iter()
        .map(|(k,v)| (decode(k),decode(v.as_str().unwrap()))).collect();
    let version = sp_runtime::StateVersion::try_from(document["version"]["stateVersion"].as_u64().unwrap() as u8).unwrap();
    let code = state[b":code".as_slice()].clone();
    let build = |top| sp_io::TestExternalities::new_with_code_and_state(&code, sp_runtime::Storage {top, ..Default::default()}, version);
    let mut canonical = build(state.clone());
    assert_eq!(format!("{:#x}",canonical.backend.root()),document["header"]["stateRoot"].as_str().unwrap());
    let (from,to) = crate::migrations::TransferMinerFunds::accounts();
    let original_balances = canonical.execute_with(|| (Balances::free_balance(&from),Balances::free_balance(&to),Balances::total_issuance()));
    let expected_weight = canonical.execute_with(Executive::execute_on_runtime_upgrade);
    canonical.commit_all().unwrap();
    let expected_root = *canonical.backend.root();
    drop(canonical);
    let mut ext = build(state.clone());
    let mut report = Vec::new();
    // 只读取overlay本次真正变更的键，不为每个钩子复制或遍历完整状态。
    fn apply(ext: &mut sp_io::TestExternalities, state: &mut BTreeMap<Vec<u8>,Vec<u8>>, name: &str, run: impl FnOnce() -> Weight) -> (Weight,serde_json::Value) {
        let started = std::time::Instant::now();
        let weight = ext.execute_with(run);
        let keys = ext.overlayed_changes().changes().map(|(k,_)|k.clone()).collect::<Vec<_>>();
        let edits = ext.execute_with(||keys.into_iter().map(|key|{let value=sp_io::storage::get(&key).map(|v|v.to_vec());(key,value)}).collect::<Vec<_>>());
        let (mut inserted,mut updated,mut removed) = (0,0,0);
        let mut tables = BTreeMap::<String,usize>::new();
        for (key,value) in edits {
            if state.get(&key) == value.as_ref() {continue;}
            *tables.entry(hex::encode(&key[..key.len().min(32)])).or_default() += 1;
            match value {
                Some(value) => {if state.insert(key,value).is_some(){updated+=1}else{inserted+=1}},
                None => {assert!(state.remove(&key).is_some());removed+=1},
            }
        }
        ext.commit_all().unwrap();
        let row = serde_json::json!({"name":name,"inserted":inserted,"updated":updated,"removed":removed,"tables":tables,
            "ref_time":weight.ref_time(),"proof_size":weight.proof_size(),"elapsed_ms":started.elapsed().as_millis(),"state_root":format!("{:#x}",ext.backend.root())});
        println!("UPGRADE_HOOK {row}");
        (weight,row)
    }
    let (mut weight,row)=apply(&mut ext,&mut state,"FRAME.before_all",AllPalletsWithSystem::before_all_runtime_migrations);report.push(row);
    macro_rules! hook {($name:ident)=>{{let (used,row)=apply(&mut ext,&mut state,stringify!($name),crate::migrations::$name::on_runtime_upgrade);weight=weight.saturating_add(used);report.push(row);}}}
    hook!(StartAssignmentIndexes);hook!(RetireIdentityPopulation);hook!(MoveVoteEngineStorage);hook!(StartInstitutionCleanupMigration);hook!(MoveOffbankStorage);hook!(InitializePresidentialOffice);
    hook!(RenameInstitutionPayAccounts);hook!(MovePersonalThresholds);hook!(ConsolidateFederalRegistryCommissioners);
    hook!(RemoveFederalRegistryGovernanceThreshold);hook!(RenameFederalSecurityBureauDirector);hook!(ReassignLocalPublicRegistrars);
    hook!(RetireAddressRegistry);hook!(RetireLegacyStorage);hook!(MoveManageStorage);hook!(MoveGrandpaKeys);hook!(MoveAccountKeys);hook!(CrossChainFinality);

    let people: Vec<_> = WALLET_BINDINGS.iter().map(|binding| binding.cid)
        .chain(REMAINING).map(test_cid_number).collect();
    let scope_of = |cid: &identity::CidNumberBound| (
        VotingIdentityByCid::<Runtime>::get(cid),
        CandidateIdentityByCid::<Runtime>::get(cid),
        CidRegistry::<Runtime>::get(cid),
    );
    let (existing, remaining_wallets) = ext.execute_with(|| {
        assert!(people[..18].iter().all(|person| !Identity::has_registered_candidate(person)));
        assert!(Identity::has_registered_candidate(&people[18]));
        (scope_of(&people[18]), [17, 18].map(|index| Identity::binding_accounts(&people[index])))
    });
    hook!(ReplaceCitizenWallets);
    ext.execute_with(|| {
        assert_eq!(WalletsReplaced::get(), Some(true));
        for (binding, cid) in WALLET_BINDINGS.iter().zip(&people) {
            assert_eq!(Identity::binding_accounts(cid), Some(binding.accounts.map(AccountId::new)));
        }
        assert_eq!([17, 18].map(|index| Identity::binding_accounts(&people[index])), remaining_wallets);
        assert!(people[..18].iter().all(|person| !Identity::has_registered_candidate(person)));
    });
    hook!(InstallCandidateIdentities);
    ext.execute_with(|| {
        assert_eq!(CandidatesInstalled::get(), Some(true));
        assert!(!AppointmentsInstalled::exists());
        assert!(people.iter().all(Identity::has_registered_candidate));
        assert_eq!(scope_of(&people[18]), existing);
    });
    hook!(InstallAppointments);
    ext.execute_with(|| {
        assert_eq!(AppointmentsInstalled::get(), Some(true));
        assert_eq!(scope_of(&people[18]), existing);
        let common: &[( &[u8], &[u8] )] = &[
            (ROLE_CODE_LEGAL_REPRESENTATIVE, &[19]),
            (ROLE_CODE_SYSTEM_ADMINISTRATOR, &[19, 18, 17]),
            (ROLE_CODE_ACCOUNT_ADMINISTRATOR, &[19, 18, 17]),
        ];
        for plan in PLANS {
            let org = test_cid_number(plan.cid.as_bytes());
            for (code, numbers) in common.iter().chain(plan.roles) {
                let role = publicentity::RoleCodeOf::truncate_from(code.to_vec());
                let assignments = if plan.private {
                    privateentity::InstitutionRoleAssignments::<Runtime>::get(&org, &role)
                } else {
                    publicentity::InstitutionRoleAssignments::<Runtime>::get(&org, &role)
                };
                assert_eq!(assignments.len(), numbers.len());
                assert!(numbers.iter().all(|number| assignments.iter().any(|row| {
                    row.person_cid == people[usize::from(*number) - 1]
                        && row.assignment_status == entitybase::InstitutionAssignmentStatus::Active
                })));
            }
        }
    });
    hook!(TransferMinerFunds);
    let (used,row)=apply(&mut ext,&mut state,"FRAME.pallet_hooks",AllPalletsWithSystem::on_runtime_upgrade);weight=weight.saturating_add(used);report.push(row);
    assert_eq!(*ext.backend.root(),expected_root,"逐钩子排演必须等于真实Executive");
    assert_eq!(weight,expected_weight);
    let limits=RuntimeBlockWeights::get();let budget=limits.max_block.saturating_sub(limits.base_block);
    assert!(weight.all_lte(budget),"升级钩子总权重不得超出升级块预算: {weight:?}, {budget:?}");
    ext.execute_with(||{
        assert_eq!(Balances::free_balance(&from),0);
        assert_eq!(Balances::free_balance(&to),original_balances.0+original_balances.1);
        assert_eq!(Balances::total_issuance(),original_balances.2);
    });
    let mut blocks=0;
    while !ext.execute_with(||publicentity::AssignmentIndexReady::<Runtime>::get() && privateentity::AssignmentIndexReady::<Runtime>::get()) {
        ext.execute_with(|| {let used=PublicEntity::backfill_assignment_index(budget);PrivateEntity::backfill_assignment_index(budget.saturating_sub(used));});
        blocks+=1;assert!(blocks<10000,"任职索引必须有界推进");
    }
    ext.commit_all().unwrap();
    let summary=serde_json::json!({"block":document["blockHash"],"hooks":report,"source_fen":original_balances.0.to_string(),"destination_before_fen":original_balances.1.to_string(),"destination_after_fen":(original_balances.0+original_balances.1).to_string(),"issuance_fen":original_balances.2.to_string(),"index_idle_blocks":blocks,"upgrade_root":format!("{expected_root:#x}"),"ready_root":format!("{:#x}",ext.backend.root())});
    std::fs::write(path.with_file_name("hooks.json"),serde_json::to_vec_pretty(&summary).unwrap()).unwrap();
    println!("UPGRADE_REPLAY_VERIFIED {summary}");
}

/// 候选WASM只在最终状态副本替换代码并执行下一块初始化，绝不提交真实区块。
#[test]
#[ignore = "requires verified finalized snapshot and CITIZENCHAIN_TEST_UPGRADE_WASM"]
fn replay_finalized_candidate_wasm() {
    use codec::DecodeAll;
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::Header as _;
    let path = std::path::PathBuf::from(std::env::var_os("CITIZENCHAIN_TEST_UPGRADE_SNAPSHOT").unwrap());
    let doc: serde_json::Value = serde_json::from_reader(std::fs::File::open(&path).unwrap()).unwrap();
    let bytes = |v:&str|hex::decode(v.strip_prefix("0x").unwrap()).unwrap();
    let mut state: std::collections::BTreeMap<Vec<u8>,Vec<u8>> = doc["genesis"]["raw"]["top"].as_object().unwrap().iter()
        .map(|(k,v)|(bytes(k),bytes(v.as_str().unwrap()))).collect();
    let state_version = sp_runtime::StateVersion::try_from(doc["version"]["stateVersion"].as_u64().unwrap() as u8).unwrap();
    let mut backend = sp_state_machine::new_in_mem::<sp_runtime::traits::BlakeTwo256>();
    backend.insert([(None,state.iter().map(|(k,v)|(k.clone(),Some(v.clone()))).collect::<Vec<_>>())],state_version);
    assert_eq!(format!("{:#x}",backend.root()),doc["header"]["stateRoot"].as_str().unwrap());
    let wasm = std::fs::read(std::env::var_os("CITIZENCHAIN_TEST_UPGRADE_WASM").unwrap()).unwrap();
    // :code只替换在内存副本；父块、生产数据库及运行节点不变。
    backend.insert([(None,vec![(b":code".to_vec(),Some(wasm.clone()))])],state_version);
    state.insert(b":code".to_vec(),wasm.clone());
    let fetcher = WrappedRuntimeCode(wasm.as_slice().into());
    let code = RuntimeCode {code_fetcher:&fetcher,heap_pages:None,hash:sp_io::hashing::blake2_256(&wasm).to_vec()};
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let mut ext = sp_state_machine::BasicExternalities::new_empty();
    ext.register_extension(sp_core::traits::ReadRuntimeVersionExt::new(executor.clone()));
    let height = u32::from_str_radix(doc["header"]["number"].as_str().unwrap().trim_start_matches("0x"),16).unwrap();
    let header = crate::opaque::Header::new(height+1,Default::default(),Default::default(),sp_core::H256::from_slice(&bytes(doc["blockHash"].as_str().unwrap())),Default::default());
    let mut overlay = sp_state_machine::OverlayedChanges::default();
    sp_state_machine::StateMachine::new(&backend,&mut overlay,&executor,"Core_initialize_block",&header.encode(),ext.extensions(),&code,CallContext::Onchain{import:false}).execute().unwrap();
    let changes = overlay.drain_storage_changes(&backend,state_version).unwrap();
    let delta:std::collections::BTreeMap<_,_> = changes.main_storage_changes.into_iter().collect();
    let post=|key:&[u8]|delta.get(key).cloned().unwrap_or_else(||state.get(key).cloned());
    type Info = frame_system::AccountInfo<u32,pallet_balances::AccountData<u128>>;
    let (from,to)=crate::migrations::TransferMinerFunds::accounts();
    let from_key=frame_system::Account::<Runtime>::hashed_key_for(&from);
    let to_key=frame_system::Account::<Runtime>::hashed_key_for(&to);
    let before_from=Info::decode_all(&mut state[&from_key].as_slice()).unwrap();
    let before_to=Info::decode_all(&mut state[&to_key].as_slice()).unwrap();
    let after_to=Info::decode_all(&mut post(&to_key).unwrap().as_slice()).unwrap();
    assert!(post(&from_key).is_none());
    assert_eq!(after_to.data.free,before_from.data.free+before_to.data.free);
    assert_eq!(after_to.data.reserved,before_to.data.reserved);
    assert_eq!(after_to.data.frozen,before_to.data.frozen);
    let supply=pallet_balances::TotalIssuance::<Runtime>::hashed_key();
    assert_eq!(post(&supply).as_ref(),state.get(supply.as_slice()));
    let account_prefix=frame_support::storage::storage_prefix(b"System",b"Account");
    for (key,value) in &state {
        if key.starts_with(&account_prefix) && key!=&from_key && key!=&to_key {assert_eq!(post(key).as_ref(),Some(value));}
    }
    for key in [publicentity::AssignmentIndexReady::<Runtime>::hashed_key(),privateentity::AssignmentIndexReady::<Runtime>::hashed_key()] {
        assert_eq!(post(&key),Some(vec![0]));
    }
    let metadata_result=sp_state_machine::StateMachine::new(&backend,&mut sp_state_machine::OverlayedChanges::default(),&executor,"Metadata_metadata",&[],ext.extensions(),&code,CallContext::Onchain{import:false}).execute().unwrap();
    let metadata=Vec::<u8>::decode_all(&mut metadata_result.as_slice()).unwrap();
    for name in [b"AssignmentIndexReady".as_slice(),b"PersonAssignments".as_slice()] {assert!(metadata.windows(name.len()).any(|part|part==name));}
    let summary=serde_json::json!({"block":doc["blockHash"],"initialized_height":height+1,"source_fen":before_from.data.free.to_string(),"destination_fen":after_to.data.free.to_string(),"supply_unchanged":true,"other_accounts_unchanged":true,"index_markers_pending":true,"changed_keys":delta.len()});
    std::fs::write(path.with_file_name("candidate-replay.json"),serde_json::to_vec_pretty(&summary).unwrap()).unwrap();
    println!("WASM_UPGRADE_REPLAY_VERIFIED {summary}");
}
