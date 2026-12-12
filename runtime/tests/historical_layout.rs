//! 历史存储校验覆盖旧元数据布局与已退役的键空间。 / Historical validation covers legacy metadata layouts and retired key namespaces.

use super::*;
use crate::historical_layout::prefix;
use codec::Encode;

#[test]
fn migration_guard_layout_uses_real_value_types_and_rejects_unknown_schema() {
    let mut registry = scale_info::Registry::new();
    let old = registry.register_type(&scale_info::meta_type::<crate::historical_layout::OldInstitution>());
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
    use crate::historical_layout::{NAME_PROGRESS, NAME_RESULT, RESULT};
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
