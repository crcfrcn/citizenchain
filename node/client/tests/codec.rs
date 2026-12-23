//! 验证UTF-8截断、SCALE紧凑数及账户数据解码边界。 / Verify UTF-8 truncation, SCALE compact number and account data decoding boundary.

use super::*;

#[test]
fn storage_locator_uses_the_metadata_owner_for_pow_without_changing_values() {
    let original = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut metadata = decode_runtime_metadata(original.as_slice()).unwrap();
    let frame_metadata::RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("V16")
    };
    let pallet = value
        .pallets
        .iter_mut()
        .find(|p| p.name == "Difficulty")
        .unwrap();
    pallet.name = "ExecutedDifficulty".into();
    pallet.storage.as_mut().unwrap().prefix = "ExecutedDifficulty".into();
    let bytes =
        frame_metadata::RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode();
    let layout = RuntimeStorage::from_metadata(&bytes).unwrap();
    let key = nodedesktop::storage::prefix(b"Difficulty", b"CurrentDifficulty");
    let actual = nodedesktop::storage::prefix(b"ExecutedDifficulty", b"CurrentDifficulty");
    assert_eq!(layout.key(&key, true), actual);
    assert_eq!(layout.key(&actual, false), key);
    let raw = std::collections::BTreeMap::from([(actual, Some(123u64.encode()))]);
    assert_eq!(layout.changes(&raw).unwrap()[&key], Some(123u64.encode()));
}
use codec::Encode;

#[test]
fn storage_locator_uses_storage_prefix_independently_of_display_name() {
    let original = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut metadata = decode_runtime_metadata(original.as_slice()).unwrap();
    let RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("V16");
    };
    let pallet = value
        .pallets
        .iter_mut()
        .find(|p| p.name == "Genesis")
        .unwrap();
    pallet.name = "DisplayGenesis".into();
    pallet.storage.as_mut().unwrap().prefix = "PhysicalGenesis".into();
    let bytes = RuntimeMetadataPrefixed(META_RESERVED, metadata).encode();
    let layout = RuntimeStorage::from_metadata(&bytes).unwrap();
    let key = nodedesktop::storage::prefix(b"Genesis", b"CitizensDeclaration");
    let physical = nodedesktop::storage::prefix(b"PhysicalGenesis", b"CitizensDeclaration");
    assert_eq!(layout.key(&key, true), physical);
    assert_eq!(layout.key(&physical, false), key);
}

#[test]
fn entity_layout_follows_value_type_even_when_pallet_names_change() {
    let bytes = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut metadata = decode_runtime_metadata(bytes.as_slice()).unwrap();
    let RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("V16");
    };
    let pallet = value.pallets.iter_mut().find(|p| p.index == 30).unwrap();
    pallet.name = "ExecutedPublic".into();
    pallet.storage.as_mut().unwrap().prefix = "ExecutedPublic".into();
    let bytes = frame_metadata::RuntimeMetadataPrefixed(
        frame_metadata::META_RESERVED,
        RuntimeMetadata::V16(value.clone()),
    )
    .encode();
    let layout = RuntimeStorage::from_metadata(&bytes).unwrap();
    assert!(!layout.entity_legacy(true).unwrap());
    assert!(!layout.entity_legacy(false).unwrap());
    let RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("V16");
    };
    let entry = value
        .pallets
        .iter_mut()
        .find(|p| p.index == 30)
        .unwrap()
        .storage
        .as_mut()
        .unwrap()
        .entries
        .iter_mut()
        .find(|e| e.name == "Institutions")
        .unwrap();
    let frame_metadata::v14::StorageEntryType::Map { value, .. } = &mut entry.ty else {
        panic!("map");
    };
    value.id = u32::MAX;
    let bytes =
        frame_metadata::RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode();
    assert!(RuntimeStorage::from_metadata(&bytes).is_err());
}

#[test]
fn reusing_pallet_index_does_not_merge_issuance_and_citizen_pay_storage() {
    let metadata = runtime::Runtime::metadata_at_version(16).unwrap();
    let historical_layout = |name: &str| {
        let RuntimeMetadata::V16(mut view) = decode_runtime_metadata(metadata.as_slice()).unwrap()
        else {
            unreachable!("requested V16 metadata");
        };
        let issuance = view.pallets.iter_mut().find(|pallet| pallet.index == 23).unwrap();
        issuance.name = name.into();
        issuance.storage.as_mut().unwrap().prefix = name.into();
        let bytes = RuntimeMetadataPrefixed(META_RESERVED, RuntimeMetadata::V16(view)).encode();
        RuntimeStorage::from_metadata(&bytes).unwrap()
    };
    let former = historical_layout("OnchainIssuance");
    let renamed = historical_layout("OnchainIssue");
    let version = |name: &[u8]| nodedesktop::storage::prefix(name, b":__STORAGE_VERSION__:");
    let old = version(b"OnchainIssuance");
    let new = version(b"OnchainIssue");
    let citizen_pay = version(b"CitizenPay");
    let value = 0u16.encode();
    let raw = BTreeMap::from([(old.clone(), None), (new.clone(), Some(value.clone()))]);
    let read = |key: &[u8]| Ok((key == old).then(|| value.clone()));

    let changes = former.transition_changes(&renamed, &raw, read).unwrap();
    assert_eq!(changes, raw);
    assert!(!changes.contains_key(&citizen_pay));
}

#[test]
fn verified_prefix_move_is_not_an_immutable_write_but_ordinary_same_value_write_remains() {
    let original = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut metadata = decode_runtime_metadata(original.as_slice()).unwrap();
    let RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("V16");
    };
    let genesis = value
        .pallets
        .iter_mut()
        .find(|p| p.name == "Genesis")
        .unwrap();
    genesis.name = "GenesisPallet".into();
    genesis.storage.as_mut().unwrap().prefix = "GenesisPallet".into();
    let bytes =
        frame_metadata::RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode();
    let before = RuntimeStorage::from_metadata(&bytes).unwrap();
    let after = RuntimeStorage::from_metadata(original.as_slice()).unwrap();
    let old = nodedesktop::storage::prefix(b"GenesisPallet", b"CitizensDeclaration");
    let key = nodedesktop::storage::prefix(b"Genesis", b"CitizensDeclaration");
    let value = genesis::genesis::CITIZENS.as_bytes().to_vec().encode();
    let state = BTreeMap::from([(old.clone(), value.clone())]);
    let read = |k: &[u8]| Ok(state.get(k).cloned());
    let moved = BTreeMap::from([(old.clone(), None), (key.clone(), Some(value.clone()))]);
    assert!(before
        .transition_changes(&after, &moved, read)
        .unwrap()
        .is_empty());
    let ordinary = BTreeMap::from([(old.clone(), Some(value.clone()))]);
    assert_eq!(
        before.transition_changes(&before, &ordinary, read).unwrap()[&key],
        Some(value)
    );
    let tampered = BTreeMap::from([(old.clone(), None), (key.clone(), Some(vec![1]))]);
    assert_eq!(
        before.transition_changes(&after, &tampered, read).unwrap()[&key],
        Some(vec![1])
    );
    let shadow = BTreeMap::from([(old, Some(vec![1])), (key, Some(vec![1]))]);
    assert!(before.transition_changes(&after, &shadow, read).is_err());
}

#[test]
fn verified_prefix_move_then_delete_preserves_deletion_and_rejects_false_sources() {
    let original = runtime::Runtime::metadata_at_version(16).unwrap();
    let current = RuntimeStorage::from_metadata(original.as_slice()).unwrap();
    for (name, source, table) in [
        ("Difficulty", "PowDifficulty", "PendingParams"),
        ("Genesis", "GenesisPallet", "CitizensDeclaration"),
        ("VoteEngine", "VotingEngine", "NextProposalId"),
    ] {
        let layout = |owner: &str| {
            let mut metadata = decode_runtime_metadata(original.as_slice()).unwrap();
            let RuntimeMetadata::V16(value) = &mut metadata else {
                panic!("V16");
            };
            let pallet = value.pallets.iter_mut().find(|p| p.name == name).unwrap();
            pallet.name = owner.into();
            pallet.storage.as_mut().unwrap().prefix = owner.into();
            RuntimeStorage::from_metadata(
                &RuntimeMetadataPrefixed(META_RESERVED, metadata).encode(),
            )
            .unwrap()
        };
        let before = layout(source);
        let old = nodedesktop::storage::prefix(source.as_bytes(), table.as_bytes());
        let target = nodedesktop::storage::prefix(name.as_bytes(), table.as_bytes());
        let state = BTreeMap::from([(old.clone(), vec![1])]);
        let read = |key: &[u8]| Ok(state.get(key).cloned());
        let raw = BTreeMap::from([(old.clone(), None), (target.clone(), None)]);
        assert_eq!(
            before.transition_changes(&current, &raw, read).unwrap(),
            BTreeMap::from([(target.clone(), None)]),
            "搬迁后消费必须留下真实逻辑删除，永久记录的删除仍交给所属守卫拒绝"
        );
        assert!(
            before
                .transition_changes(&current, &raw, |_| Ok(None))
                .is_err(),
            "不存在的来源不能证明搬迁"
        );
        let conflict = BTreeMap::from([(old.clone(), vec![1]), (target.clone(), vec![1])]);
        assert!(
            before
                .transition_changes(&current, &raw, |key| Ok(conflict.get(key).cloned()))
                .is_err(),
            "不能用双删除吞掉父状态中的来源冲突"
        );
        let retained = BTreeMap::from([(old.clone(), Some(vec![1])), (target.clone(), None)]);
        assert!(before
            .transition_changes(&current, &retained, read)
            .is_err());
        assert!(before.transition_changes(&before, &raw, read).is_err());
        for failed in [&old, &target] {
            let result = before.transition_changes(&current, &raw, |key| {
                if key == failed {
                    Err("读取失败".into())
                } else {
                    read(key)
                }
            });
            assert_eq!(result.unwrap_err(), "读取失败");
        }
        let unknown = layout("UndeclaredSource");
        let fake = nodedesktop::storage::prefix(b"UndeclaredSource", table.as_bytes());
        assert!(unknown
            .transition_changes(
                &current,
                &BTreeMap::from([(fake.clone(), None), (target.clone(), None)]),
                |key| Ok((key == fake).then(|| vec![1])),
            )
            .is_err());
        let third = nodedesktop::storage::prefix(b"OtherTarget", table.as_bytes());
        let mut extra = raw.clone();
        extra.insert(third, None);
        assert!(before
            .transition_changes(&layout("OtherTarget"), &extra, read)
            .is_err());
    }
}

#[test]
fn migration_views_enumerate_both_sources_and_reject_conflicts_retired_keys_and_read_errors() {
    let metadata = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut layout = RuntimeStorage::from_metadata(metadata.as_slice()).unwrap();
    let table = nodedesktop::storage::prefix(b"PublicEntity", b"Institutions");
    let source = nodedesktop::storage::prefix(b"PublicManage", b"Institutions");
    assert_eq!(layout.physical_prefixes(&table), vec![table.clone()]);
    // 测试阶段选择与Runtime实际进度编码的核验分开；后者在Runtime真实迁移测试覆盖。 / The test stage selection is separated from the verification of Runtime's actual progress coding; the latter is covered by the real migration test in Runtime.
    layout.migration = runtime::MigrationState::Running;
    layout.entity_migration = runtime::MigrationState::Running;
    assert_eq!(
        layout.physical_prefixes(&table),
        vec![table.clone(), source.clone()]
    );
    let state = BTreeMap::from([(source.clone(), vec![1])]);
    let row = layout
        .read_raw(&table, |k| Ok(state.get(k).cloned()))
        .unwrap()
        .unwrap();
    assert!(row.legacy);
    assert_eq!(row.bytes, vec![1]);
    assert!(layout.read_raw(&table, |_| Err("读取失败".into())).is_err());
    let shadow = BTreeMap::from([(source.clone(), vec![1]), (table.clone(), vec![1])]);
    assert!(layout
        .read_raw(&table, |k| Ok(shadow.get(k).cloned()))
        .is_err());
    layout.migration = runtime::MigrationState::Complete;
    layout.entity_migration = runtime::MigrationState::Complete;
    assert_eq!(layout.physical_prefixes(&table), vec![table]);
    assert!(layout.logical_key(&source).is_err());
    assert!(layout
        .logical_key(&nodedesktop::storage::prefix(
            b"PublicAdmins",
            b"AdminAccounts"
        ))
        .is_err());
    assert!(RuntimeStorage::from_metadata(metadata.as_slice())
        .unwrap()
        .with_state(|_| Err("读取失败".into()))
        .is_err());
    assert!(RuntimeStorage::from_metadata(metadata.as_slice())
        .unwrap()
        .with_state(|_| Ok(Some(vec![255])))
        .is_err());
}

#[test]
fn migration_completion_accepts_only_real_source_deletes_and_frame_version_initialization() {
    let metadata = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut before = RuntimeStorage::from_metadata(metadata.as_slice()).unwrap();
    before.migration = runtime::MigrationState::Running;
    before.entity_migration = runtime::MigrationState::Running;
    let mut after = RuntimeStorage::from_metadata(metadata.as_slice()).unwrap();
    after.migration = runtime::MigrationState::Complete;
    after.entity_migration = runtime::MigrationState::Complete;
    let source = nodedesktop::storage::prefix(b"PublicManage", b":__STORAGE_VERSION__:");
    let target = nodedesktop::storage::prefix(b"PublicEntity", b":__STORAGE_VERSION__:");
    let admin = nodedesktop::storage::prefix(b"PublicAdmins", b":__STORAGE_VERSION__:");
    let state = BTreeMap::from([
        (source.clone(), 0u16.encode()),
        (target.clone(), 2u16.encode()),
        (admin.clone(), 0u16.encode()),
    ]);
    let read = |key: &[u8]| Ok(state.get(key).cloned());
    let record = before.read_raw(&target, read).unwrap().unwrap();
    assert!(!record.legacy);
    assert_eq!(record.bytes, 2u16.encode());
    let raw = BTreeMap::from([
        (source.clone(), None),
        (target.clone(), Some(2u16.encode())),
        (admin.clone(), None),
    ]);
    let changes = before.transition_changes(&after, &raw, read).unwrap();
    assert!(
        !changes.contains_key(&target),
        "FRAME版本初始化不冒充机构业务写入"
    );
    assert_eq!(changes.get(&admin), Some(&None));
    let rewrite = BTreeMap::from([(source.clone(), Some(0u16.encode()))]);
    assert!(before.transition_changes(&after, &rewrite, read).is_err());
    assert!(
        after.transition_changes(&after, &raw, read).is_err(),
        "完成后不得再触及旧来源"
    );
    for (old, new) in [(vec![0], 2u16.encode()), (0u16.encode(), 3u16.encode())] {
        let bad = BTreeMap::from([(source.clone(), old), (target.clone(), new)]);
        assert!(before
            .read_raw(&target, |key| Ok(bad.get(key).cloned()))
            .is_err());
    }
}

#[test]
fn truncate_chars_keeps_short_input_unchanged() {
    assert_eq!(truncate_chars("hello", 10), "hello");
}

#[test]
fn truncate_chars_appends_ellipsis_when_over_limit() {
    assert_eq!(truncate_chars("0123456789ABCDEF", 8), "01234567…");
}

#[test]
fn frame_entity_versions_follow_executed_metadata_layouts() {
    for version in [14, 15, 16] {
        let original = runtime::Runtime::metadata_at_version(version).unwrap();
        let mut metadata = decode_runtime_metadata(original.as_slice()).unwrap();
        // 保留真实字段类型，仅还原历史六字段声明，由正式定位器识别布局。 / Retain actual field types and restore the historical six-field declaration for the real locator.
        macro_rules! six_fields {
            ($value:expr) => {{
                let ids: std::collections::BTreeSet<_> = $value.pallets.iter()
                    .filter(|p| matches!(p.index, 30 | 31))
                    .map(|p| {
                        let entry = p.storage.as_ref().unwrap().entries.iter()
                            .find(|s| s.name == "Institutions").unwrap();
                        let frame_metadata::v14::StorageEntryType::Map { value, .. } = &entry.ty
                        else { panic!("institution map"); };
                        value.id
                    }).collect();
                for ty in &mut $value.types.types {
                    if !ids.contains(&ty.id) { continue; }
                    let sp_runtime::scale_info::TypeDef::Composite(composite) = &mut ty.ty.type_def
                    else { panic!("institution structure"); };
                    composite.fields.retain(|field| !matches!(field.name.as_deref(),
                        Some("full_name_zh" | "short_name_zh" | "full_name_en" | "short_name_en")));
                }
            }};
        }
        match &mut metadata {
            RuntimeMetadata::V14(value) => six_fields!(value),
            RuntimeMetadata::V15(value) => six_fields!(value),
            RuntimeMetadata::V16(value) => six_fields!(value),
            _ => panic!("supported metadata"),
        }
        let historical = RuntimeMetadataPrefixed(META_RESERVED, metadata).encode();
        for (bytes, expected, wrong) in [
            (historical.as_slice(), 1u16, 2u16),
            (original.as_slice(), 2u16, 1u16),
        ] {
            let mut layout = RuntimeStorage::from_metadata(bytes).unwrap();
            layout.migration = runtime::MigrationState::Running;
            layout.entity_migration = runtime::MigrationState::Running;
            for (source, target) in [(b"PublicManage".as_slice(), b"PublicEntity".as_slice()),
                (b"PrivateManage".as_slice(), b"PrivateEntity".as_slice())] {
                let source = nodedesktop::storage::prefix(source, b":__STORAGE_VERSION__:");
                let target = nodedesktop::storage::prefix(target, b":__STORAGE_VERSION__:");
                let mut state = BTreeMap::from([(source.clone(), 0u16.encode()), (target.clone(), expected.encode())]);
                let record = layout.read_raw(&target, |key| Ok(state.get(key).cloned())).unwrap().unwrap();
                assert_eq!(record.bytes, expected.encode());
                assert!(!record.legacy);
                state.insert(target.clone(), wrong.encode());
                assert!(layout.read_raw(&target, |key| Ok(state.get(key).cloned())).is_err());
                state.insert(target.clone(), vec![0]);
                assert!(layout.read_raw(&target, |key| Ok(state.get(key).cloned())).is_err());
                state.insert(target.clone(), expected.encode());
                state.insert(source, vec![0]);
                assert!(layout.read_raw(&target, |key| Ok(state.get(key).cloned())).is_err());
            }
        }
    }
}

#[test]
fn truncate_chars_safe_for_multibyte_utf8() {
    // 8 个汉字 ≤ 10 字符上限 → 不截断 / 8 Chinese characters ≤ 10 characters upper limit → not truncated
    assert_eq!(truncate_chars("中华人民共和国家", 10), "中华人民共和国家");
    // 8 个汉字 > 4 字符上限 → 保留前 4 字符 + … / 8 Chinese characters > 4 characters upper limit → keep the first 4 characters + ...
    assert_eq!(truncate_chars("中华人民共和国家", 4), "中华人民…");
}

#[test]
fn compact_boundaries_match_scale_codec_and_reject_each_short_prefix() {
    for value in [0, 1, 63, 64, 16_383, 16_384, 1_048_576, (1u32 << 30) - 1] {
        let encoded = codec::Compact(value).encode();
        assert_eq!(
            read_compact_u32(&encoded, 0).unwrap(),
            (value, encoded.len())
        );
        for n in 0..encoded.len() {
            assert!(read_compact_u32(&encoded[..n], 0).is_err());
        }
        let mut prefixed = vec![0, 0];
        prefixed.extend(&encoded);
        assert_eq!(
            read_compact_u32(&prefixed, 2).unwrap(),
            (value, encoded.len())
        );
    }
    assert!(read_compact_u32(&codec::Compact(u32::MAX).encode(), 0).is_err());
    assert!(read_compact_u32(&[], usize::MAX).is_err());
}

#[test]
fn cid_and_role_decoders_reject_invalid_utf8_or_truncated_vectors() {
    for bytes in [vec![], vec![8, b'a'], vec![4, 255]] {
        assert!(decode_cid_number(&bytes, &mut 0).is_none());
        assert!(decode_role_code(&bytes, &mut 0).is_none());
    }
    let encoded = b"44-NRC".to_vec().encode();
    let mut offset = 0;
    assert_eq!(
        decode_cid_number(&encoded, &mut offset).as_deref(),
        Some("44-NRC")
    );
    assert_eq!(offset, encoded.len());
}

#[test]
fn runtime_metadata_uses_the_real_producer_and_rejects_bad_prefix_or_suffix() {
    let metadata = runtime::Runtime::metadata().encode();
    assert!(decode_runtime_metadata(&metadata).is_ok());
    let mut wrong = metadata.clone();
    wrong[0] ^= 1;
    assert!(decode_runtime_metadata(&wrong).is_err());
    let mut extra = metadata;
    extra.push(0);
    assert!(decode_runtime_metadata(&extra).is_err());
    assert!(decode_runtime_metadata(&[]).is_err());
}

#[test]
fn unicode_truncation_keeps_zero_exact_and_multi_byte_boundaries() {
    for (input, maximum, expected) in [
        ("", 0, ""),
        ("公民", 0, "…"),
        ("公民", 1, "公…"),
        ("a👍b", 2, "a👍…"),
        ("a👍b", 3, "a👍b"),
    ] {
        assert_eq!(truncate_chars(input, maximum), expected);
    }
}

// 总额由真实 AccountInfo 编码回读，不能把冻结额重复算入资产。 / The total amount is read back by the real AccountInfo code, and the frozen amount cannot be duplicated into the assets.
#[test]
fn account_balance_decodes_total_and_rejects_invalid_storage() {
    let mut account = AccountInfo::default();
    account.data.free = 300_111;
    account.data.reserved = 200;
    account.data.frozen = 500;
    let bytes = account.encode();
    let decoded = decode_account(&bytes).unwrap();
    assert_eq!(decoded.data.free, 300_111);
    assert_eq!(decoded.data.reserved, 200);
    assert_eq!(decoded.data.frozen, 500);
    assert_eq!(account_total(&decoded).unwrap(), 300_311);
    for end in 0..bytes.len() {
        assert!(decode_account(&bytes[..end]).is_err());
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert!(decode_account(&trailing).is_err());
    assert_eq!(account_total(&AccountInfo::default()).unwrap(), 0);
    account.data.free = u128::MAX;
    assert!(account_total(&account).is_err());
}

#[test]
fn deployed_six_field_metadata_reads_person_representatives_without_ten_field_decode() {
    use frame_metadata::RuntimeMetadata;
    let raw = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut metadata = decode_runtime_metadata(raw.as_slice()).unwrap();
    let RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("V16")
    };
    let mut ids = std::collections::BTreeSet::new();
    for pallet in &value.pallets {
        if ![30, 31].contains(&pallet.index) {
            continue;
        }
        let entry = pallet
            .storage
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .find(|s| s.name == "Institutions")
            .unwrap();
        let frame_metadata::v14::StorageEntryType::Map { value, .. } = &entry.ty else {
            panic!("机构映射")
        };
        ids.insert(value.id);
    }
    for ty in &mut value.types.types {
        if !ids.contains(&ty.id) {
            continue;
        }
        let sp_runtime::scale_info::TypeDef::Composite(row) = &mut ty.ty.type_def else {
            panic!("机构记录")
        };
        row.fields.drain(2..6);
        row.fields[0].name = Some("cid_full_name".into());
        row.fields[1].name = Some("cid_short_name".into());
    }
    let layout =
        RuntimeStorage::from_metadata(&RuntimeMetadataPrefixed(META_RESERVED, metadata).encode())
            .unwrap();
    assert!(
        !layout.entity_legacy(true).unwrap(),
        "人员CID法代不能被标成钱包旧格式"
    );
    let cid = b"fixture-cid".to_vec();
    let prefix = nodedesktop::storage::prefix(b"PublicEntity", b"Institutions");
    let key = [
        prefix,
        sp_crypto_hashing::blake2_128(&cid.encode()).to_vec(),
        cid.encode(),
    ]
    .concat();
    let representative = Some(entitybase::LegalRepresentative {
        family_name: b"family".to_vec(),
        given_name: b"given".to_vec(),
        person_cid: b"person".to_vec(),
    });
    let raw = (
        b"full".to_vec(),
        b"short".to_vec(),
        Vec::<u8>::new(),
        representative.clone(),
        *b"SFGQ",
        7u32,
    )
        .encode();
    let state = BTreeMap::from([(key.clone(), raw.clone())]);
    let untouched = state.clone();
    let decoded = layout
        .read(&key, |k| Ok(state.get(k).cloned()))
        .unwrap()
        .unwrap();
    let value: entitybase::InstitutionInfo<u32, Vec<u8>, Vec<u8>> =
        codec::DecodeAll::decode_all(&mut decoded.as_slice()).unwrap();
    assert_eq!(value.full_name, b"full");
    assert_eq!(value.short_name, b"short");
    assert_eq!(value.legal_representative, representative);
    assert_eq!(value.created_at, 7);
    assert_eq!(state, untouched, "读取布局不得改写真实状态");
    assert!(runtime::guard_institution(&raw, runtime::InstitutionLayout::Names).is_err());
    assert!(layout.read(&key, |_| Err("实际读取失败".into())).is_err());
}

#[test]
fn manage_prefix_requires_matching_parent_and_identical_destination() {
    let bytes = runtime::Runtime::metadata_at_version(16).unwrap();
    let after = RuntimeStorage::from_metadata(&bytes).unwrap();
    let mut metadata = decode_runtime_metadata(&bytes).unwrap();
    let RuntimeMetadata::V16(view) = &mut metadata else { panic!("V16") };
    let pallet = view.pallets.iter_mut().find(|p| p.index == 15).unwrap();
    assert_eq!(pallet.name, "Manage");
    pallet.name = "manage".into();
    pallet.storage.as_mut().unwrap().prefix = "manage".into();
    let old = RuntimeMetadataPrefixed(META_RESERVED, metadata).encode();
    let before = RuntimeStorage::from_metadata(&old).unwrap();
    for (table, value) in [(b"PendingGrandpaKeyChange".as_slice(), vec![1, 2]), (b":__STORAGE_VERSION__:", vec![0, 0])] {
        let source = nodedesktop::storage::prefix(b"manage", table).to_vec();
        let target = nodedesktop::storage::prefix(b"Manage", table).to_vec();
        let parent = |key: &[u8]| Ok((key == source).then(|| value.clone()));
        let orphan = BTreeMap::from([(target.clone(), Some(value.clone()))]);
        assert!(before.transition_changes(&after, &orphan, parent).is_err());
        let mut raw = BTreeMap::from([(source.clone(), None)]);
        assert!(before.transition_changes(&after, &raw, parent).is_err());
        raw.insert(target.clone(), Some(value.clone()));
        assert!(before.transition_changes(&after, &raw, parent).unwrap().is_empty());
        assert!(before.transition_changes(&after, &raw, |_| Ok(Some(value.clone()))).is_err());
        raw.insert(target, Some(vec![9]));
        assert!(before.transition_changes(&after, &raw, parent).is_err());
    }
}

#[test]
fn retirement_checks_bank_version_and_rejects_partial_square_cleanup() {
    let bytes = runtime::Runtime::metadata_at_version(16).unwrap();
    let after = RuntimeStorage::from_metadata(&bytes).unwrap();
    let mut metadata = decode_runtime_metadata(&bytes).unwrap();
    let RuntimeMetadata::V16(view) = &mut metadata else { panic!("V16") };
    let pallet = view.pallets.iter_mut().find(|p| p.index == 19).unwrap();
    pallet.name = runtime::OFFBANK_PREVIOUS_NAME.into();
    pallet.storage.as_mut().unwrap().prefix = pallet.name.clone();
    let before = RuntimeStorage::from_metadata(&RuntimeMetadataPrefixed(META_RESERVED, metadata).encode()).unwrap();
    let version = |name: &[u8]| nodedesktop::storage::prefix(name, b":__STORAGE_VERSION__:").to_vec();
    let source = version(runtime::OFFBANK_PREVIOUS_NAME.as_bytes());
    let target = version(b"Offbank");
    let parent = |key: &[u8]| Ok((key == source).then_some(vec![0,0]));
    let mut changes = BTreeMap::from([(source.clone(),None),(target.clone(),Some(vec![0,0]))]);
    assert!(before.transition_changes(&after, &changes, parent).unwrap().is_empty());
    changes.insert(target, Some(vec![1,0]));
    assert!(before.transition_changes(&after, &changes, parent).is_err());
    let retired = version(runtime::RETIRED_SQUARE);
    assert!(before.transition_changes(&after,&BTreeMap::from([(retired,None)]), |_| Ok(Some(vec![0,0]))).is_err());
    for name in runtime::PERSONAL_VERSIONS {
        let deletion = BTreeMap::from([(version(name),None)]);
        assert!(before.transition_changes(&after,&deletion, |_| Ok(Some(vec![0,0]))).unwrap().is_empty());
        assert!(before.transition_changes(&after,&deletion, |_| Ok(Some(vec![2,0]))).is_err());
    }
}
