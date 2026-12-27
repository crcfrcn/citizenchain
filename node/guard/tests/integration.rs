//! 通过实际区块导入验证时间戳、用户交易及制度守卫。 / Verify time stamps, user transactions and system guards through the actual block import.

use super::*;

use crate::guard::has_user_transaction;
use crate::guard::import_if_verified;
use crate::guard::verify_finalize_issuance;
use codec::Encode;
use nodeclient::types::FullClient;
use runtime::opaque::Block;
use sc_chain_spec::ChainType;
use sc_chain_spec::Properties;
use sc_consensus::BlockCheckParams;
use sc_consensus::BlockImport;
use sc_consensus::BlockImportParams;
use sc_consensus::ImportResult;
use sc_network::config::NetworkConfiguration;
use sc_service::config::ExecutorConfiguration;
use sc_service::config::KeystoreConfig;
use sc_service::config::RpcBatchRequestConfig;
use sc_service::config::RpcConfiguration;
use sc_service::BasePath;
use sc_service::BlocksPruning;
use sc_service::Configuration;
use sc_service::DatabaseSource;
use sc_service::PruningMode;
use sc_service::Role;
use sc_service::TransactionPoolOptions;
use sp_api::ProvideRuntimeApi;
use sp_consensus::BlockOrigin;
use sp_consensus::Error as ConsensusError;
use sp_consensus_pow::POW_ENGINE_ID;
use sp_core::crypto::Cc58AddressFormat;
use sp_core::crypto::Cc58Codec;
use sp_core::sr25519;
use sp_core::Pair as _;
use sp_keyring::Sr25519Keyring;
use sp_runtime::traits::BlakeTwo256;
use sp_runtime::traits::Block as BlockT;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[test]
fn block_requires_timestamp_and_at_least_one_user_transaction() {
    assert!(!has_user_transaction(0));
    assert!(!has_user_transaction(1));
    assert!(has_user_transaction(2));
}

fn metadata_with_genesis_name(name: &str) -> Vec<u8> {
    metadata_with_pallet_name("Genesis", name)
}

fn metadata_with_pallet_name(current: &str, name: &str) -> Vec<u8> {
    let bytes = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut metadata = nodeclient::codec::decode_runtime_metadata(bytes.as_slice()).unwrap();
    let frame_metadata::RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("测试需要真实 V16 元数据");
    };
    let pallet = value
        .pallets
        .iter_mut()
        .find(|p| p.name == current)
        .unwrap();
    pallet.name = name.into();
    pallet.storage.as_mut().unwrap().prefix = name.into();
    frame_metadata::RuntimeMetadataPrefixed(0x6174_656d, metadata).encode()
}

#[test]
fn runtime_storage_uses_executing_metadata_and_preserves_immutable_guards() {
    // 名称由元数据决定，不能靠预设的新旧名称或版本回退通过这个用例。 / The name is determined by the metadata, and this use case cannot be passed by the preset old and new name or version return.
    let metadata = metadata_with_genesis_name("ExecutedGenesis");
    let storage = RuntimeStorage::from_metadata(&metadata).unwrap();
    let key = |name: &[u8]| nodedesktop::storage::prefix(b"ExecutedGenesis", name);
    let mut state = BTreeMap::from([
        (
            key(b"CitizensDeclaration"),
            genesis::genesis::CITIZENS.as_bytes().to_vec().encode(),
        ),
        (
            key(b"CountryDeclaration"),
            genesis::genesis::COUNTRY.as_bytes().to_vec().encode(),
        ),
        (
            key(b"CitizenMax"),
            genesis::genesis::GENESIS_CITIZEN_MAX.encode(),
        ),
    ]);
    let untouched = state.clone();
    assert_eq!(
        genesis_pallet::check_full_state(|k| state.get(k).cloned()),
        Err(genesis_pallet::GuardError::CitizensDeclarationMissing),
    );
    let read = |k: &[u8]| state.get(&storage.key(k, true)).cloned();
    assert_eq!(
        genesis_pallet::check_transition(&BTreeMap::new(), &read, &read),
        Ok(())
    );
    let immutable = genesis_pallet::storage_key::citizens_declaration();
    let raw = BTreeMap::from([(
        key(b"CitizensDeclaration"),
        Some(state[&key(b"CitizensDeclaration")].clone()),
    )]);
    let changes = storage.changes(&raw).unwrap();
    assert_eq!(
        genesis_pallet::check_transition(&changes, &read, &read),
        Err(genesis_pallet::GuardError::ImmutableStorageTouched(
            immutable.clone()
        )),
    );
    assert_eq!(state, untouched);
    state.remove(&key(b"CitizensDeclaration"));
    // 候选名称下的同值记录不能冒充执行 Runtime 的真实存储。 / The same value record under the candidate name cannot pretend to be the real storage of running Runtime.
    state.insert(
        immutable.clone(),
        genesis::genesis::CITIZENS.as_bytes().to_vec().encode(),
    );
    assert_eq!(
        genesis_pallet::check_full_state(|k| state.get(&storage.key(k, true)).cloned()),
        Err(genesis_pallet::GuardError::CitizensDeclarationMissing),
    );
    let mut collision = raw;
    collision.insert(immutable, None);
    assert!(storage.changes(&collision).is_err());
    let actual_key = key(b"CitizenMax");
    let rule_key = storage.key(&actual_key, false);
    assert_eq!(&actual_key[16..], &rule_key[16..]);
    assert_eq!(storage.key(&rule_key, true), actual_key);
    assert_eq!(storage.key(b":code", true), b":code");
}

#[test]
fn runtime_storage_rejects_invalid_or_ambiguous_metadata() {
    assert!(RuntimeStorage::from_metadata(b"invalid").is_err());
    let mut bytes = metadata_with_genesis_name("ExecutedGenesis");
    bytes.push(0);
    assert!(RuntimeStorage::from_metadata(&bytes).is_err());
    let bytes = runtime::Runtime::metadata_at_version(16).unwrap();
    let mut metadata = nodeclient::codec::decode_runtime_metadata(bytes.as_slice()).unwrap();
    let frame_metadata::RuntimeMetadata::V16(value) = &mut metadata else {
        panic!("V16")
    };
    value.pallets[1].index = value.pallets[0].index;
    assert!(RuntimeStorage::from_metadata(
        &frame_metadata::RuntimeMetadataPrefixed(0x6174_656d, metadata).encode()
    )
    .is_err());
    assert!(RuntimeStorage::from_metadata(&metadata_with_genesis_name("System")).is_err());
    let identity = RuntimeStorage::from_metadata(bytes.as_slice()).unwrap();
    let key = genesis_pallet::storage_key::citizen_max();
    assert_eq!(identity.key(&key, true), key);
}

/// 用最终状态及明确类型的用户已签交易重放升级或升级后的首块；不另签、不提交。 / Use the final status and clear type of users who have signed the transaction to replay the upgrade or the first block after the upgrade; do not sign or submit separately.
fn replay_signed_block(
    snapshot: &serde_json::Value,
    state: &BTreeMap<Vec<u8>, Vec<u8>>,
    backend: &sp_state_machine::InMemoryBackend<sp_runtime::traits::BlakeTwo256>,
    version: sp_storage::StateVersion,
    candidate: &[u8],
    layout: &RuntimeStorage,
    metadata: &[u8],
    reference: &crate::constitution::ImmutableReference,
) {
    use codec::DecodeAll;
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::{Hash as _, Header as _};
    let path = std::env::var_os("CITIZENCHAIN_REPLAY_EXTRINSIC")
        .expect("必须交付用户已签名的真实交易及其用途");
    let request: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let upgrade = match request["kind"].as_str().unwrap() {
        "upgrade" => true,
        "maintenance" => false,
        other => panic!("未声明的真实交易用途:{other}"),
    };
    let bytes = |value: &str| hex::decode(value.trim_start_matches("0x")).unwrap();
    let signed = bytes(request["extrinsic"].as_str().unwrap());
    assert_eq!(
        format!(
            "{:#x}",
            sp_core::H256::from(sp_crypto_hashing::blake2_256(&signed))
        ),
        request["tx_hash"].as_str().unwrap()
    );
    if upgrade {
        assert!(
            signed
                .windows(candidate.len())
                .any(|part| part == candidate),
            "已签升级交易必须包含准确正式Wasm"
        );
    } else {
        assert_eq!(
            state[sp_storage::well_known_keys::CODE],
            candidate,
            "维护交易必须从已经实际升级的最终状态执行"
        );
        assert_eq!(snapshot["version"]["specVersion"], 8);
        assert_eq!(snapshot["version"]["transactionVersion"], 7);
    }
    let parent = sp_core::H256::from_slice(&bytes(snapshot["at"].as_str().unwrap()));
    let number = u32::from_str_radix(
        snapshot["header"]["number"]
            .as_str()
            .unwrap()
            .trim_start_matches("0x"),
        16,
    )
    .unwrap()
        + 1;
    let digest = sp_runtime::Digest {logs: snapshot["header"]["digest"]["logs"]
        .as_array().unwrap().iter()
        .map(|value| sp_runtime::DigestItem::decode_all(&mut bytes(value.as_str().unwrap()).as_slice()).unwrap())
        .filter(|item| matches!(item, sp_runtime::DigestItem::PreRuntime(id, _) if *id == POW_ENGINE_ID))
        .collect()};
    assert_eq!(
        digest.logs.len(),
        1,
        "沿用真实父块的公开PoW作者，不伪造新身份"
    );
    let header = runtime::opaque::Header::new(
        number,
        Default::default(),
        Default::default(),
        parent,
        digest,
    );
    let fetcher = WrappedRuntimeCode(state[sp_storage::well_known_keys::CODE].as_slice().into());
    let code = RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_crypto_hashing::blake2_256(&state[sp_storage::well_known_keys::CODE]).to_vec(),
    };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let mut overlay = sp_state_machine::OverlayedChanges::default();
    let invoke =
        |overlay: &mut sp_state_machine::OverlayedChanges<sp_runtime::traits::BlakeTwo256>,
         method: &str,
         data: &[u8]| {
            // 与真实客户端一样，让实际执行器读取候选版本；不以测试常量替代set_code校验。 / Like the real client, let the actual actuator read the candidate version; do not replace the set_code check with the test constant.
            let mut context = sp_state_machine::BasicExternalities::new_empty();
            context.register_extension(sp_core::traits::ReadRuntimeVersionExt::new(
                executor.clone(),
            ));
            let output = sp_state_machine::StateMachine::new(
                backend,
                overlay,
                &executor,
                method,
                data,
                context.extensions(),
                &code,
                CallContext::Onchain { import: false },
            )
            .execute()
            .unwrap_or_else(|e| panic!("真实已签交易API {method} 失败:{e:?}"));
            output
        };
    invoke(&mut overlay, "Core_initialize_block", &header.encode());
    let timestamp = timestamp_extrinsic(request["timestamp"].as_u64().unwrap()).encode();
    for encoded in [&timestamp, &signed] {
        let result = sp_runtime::ApplyExtrinsicResult::decode_all(
            &mut invoke(&mut overlay, "BlockBuilder_apply_extrinsic", encoded).as_slice(),
        )
        .unwrap();
        assert_eq!(result, Ok(Ok(())), "真实已签交易及时间戳均须执行成功");
    }
    let finalized = runtime::opaque::Header::decode_all(
        &mut invoke(&mut overlay, "BlockBuilder_finalize_block", &[]).as_slice(),
    )
    .unwrap();
    let changes = overlay.drain_storage_changes(backend, version).unwrap();
    assert_eq!(changes.transaction_storage_root, *finalized.state_root());
    assert_eq!(
        sp_runtime::traits::BlakeTwo256::ordered_trie_root(
            vec![timestamp.clone(), signed.clone()],
            version
        ),
        *finalized.extrinsics_root()
    );
    let delta: BTreeMap<_, _> = changes.main_storage_changes.into_iter().collect();
    if upgrade {
        assert_eq!(
            delta.get(sp_storage::well_known_keys::CODE),
            Some(&Some(candidate.to_vec()))
        );
        crate::guard::runtime_policy::check_candidate_runtime(
            backend,
            parent,
            &delta,
            candidate,
            Some(metadata),
            false,
        )
        .expect("真实升级块的候选Runtime接口及永久规则必须通过");
    } else {
        assert!(
            !delta.contains_key(sp_storage::well_known_keys::CODE),
            "维护交易不得再次升级Runtime"
        );
    }
    let parent = |key: &[u8]| Ok(state.get(key).cloned());
    let post = |key: &[u8]| {
        Ok(delta
            .get(key)
            .cloned()
            .unwrap_or_else(|| state.get(key).cloned()))
    };
    let before = layout.clone().with_state(parent).unwrap();
    // 父状态归写入它的元数据，本次差量归实际执行代码；set_code所在块仍由旧代码执行。 / The parent state is written to its metadata, and this difference is attributed to the actual execution code; the block where set_code is located is still executed by the old code.
    let after = RuntimeStorage::from_metadata(metadata)
        .unwrap()
        .with_state(post)
        .unwrap();
    crate::constitution::guard::check_transition(reference, &before, &after, &delta, parent)
        .unwrap();
    let logical = before.transition_changes(&after, &delta, parent).unwrap();
    let read_post = |key: &[u8]| after.read(key, post).unwrap();
    crate::guard::runtime_policy::check_transition(&logical, read_post).unwrap();
    let body = [timestamp, signed]
        .iter()
        .map(|encoded| sp_runtime::OpaqueExtrinsic::try_from_encoded_extrinsic(encoded).unwrap())
        .collect::<Vec<_>>();
    crate::guard::runtime_policy::check_block(&body, read_post, metadata).unwrap();
    if !upgrade {
        let old = nodedesktop::storage::prefix(b"PowDifficulty", b"PendingParams");
        let target = nodedesktop::storage::prefix(b"Difficulty", b"PendingParams");
        assert!(state.contains_key(&old));
        assert!(!state.contains_key(&target));
        assert_eq!(delta.get(&old), Some(&None));
        assert_eq!(delta.get(&target), Some(&None));
        assert_eq!(
            logical.get(&target),
            Some(&None),
            "真实删除必须到达永久守卫"
        );
        assert_eq!(before.migration(), runtime::MigrationState::NotStarted);
        assert_eq!(after.migration(), runtime::MigrationState::Running);
        runtime::guard_migration_transition(
            |key| state.get(key).cloned(),
            |key| post(key).unwrap(),
        )
        .unwrap();
    }
    assert!(
        !state.contains_key(&crate::constitution::storage_key::law(0)),
        "这个真实旧状态必须复现原来按新前缀直读失败的条件"
    );
    let mut imported = state.clone();
    for (key, value) in delta {
        if let Some(value) = value {
            imported.insert(key, value);
        } else {
            imported.remove(&key);
        }
    }
    crate::constitution::guard::check_imported_constitution(
        reference,
        &after,
        finalized.hash(),
        &imported,
    )
    .unwrap();
    if !upgrade {
        let mut ext = sp_io::TestExternalities::new(sp_storage::Storage {
            top: imported,
            ..Default::default()
        });
        let params = ext.execute_with(runtime::Difficulty::active_params);
        assert_eq!(params.params_version, 2);
        assert_eq!(params.target_block_time_ms, 6000);
    }
    eprintln!(
        "真实已签{}块{number}执行、参数和宪法/费用守卫通过，交易{}；仅离线执行，未提交",
        request["kind"].as_str().unwrap(),
        request["tx_hash"]
    );
}

/// 使用完整真实Wasm差量核对三阶段存储视图及永久事实；不把离线合成账户当作主链交易。 / Use the complete real Wasm difference to check the three-stage storage view and permanent facts; do not treat offline synthetic accounts as main chain transactions.
/// 归档初始准备合并到首个差量；PoW、费用及签名执行仍由独立真实导入用例验证。 / The initial preparation for archiving is merged into the first difference; PoW, cost and signature execution are still verified by independent real import use cases.
#[test]
#[ignore = "通过塔塔显式交付完成的Wasm归档、原状态和本轮候选"]
fn replayed_migration_preserves_storage_views_and_permanent_facts() {
    use codec::DecodeAll;
    use sc_service::ChainSpec as _;
    use sp_core::traits::{CodeExecutor as _, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::{Hash as _, Header as _};
    use std::io::BufRead as _;
    let input = |name| std::env::var_os(name).expect("需要明确交付真实排演材料");
    let read_json = |name| {
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(input(name)).unwrap()).unwrap()
    };
    let snapshot = read_json("CITIZENCHAIN_FULL_SNAPSHOT");
    let report = read_json("CITIZENCHAIN_REPLAY_REPORT");
    assert_eq!(report["passed"], true);
    assert_eq!(report["at"], snapshot["at"]);
    assert_eq!(report["spec_version"], 8);
    assert_eq!(report["transaction_version"], 7);
    let bytes = |value: &serde_json::Value| {
        let value = value.as_str().unwrap();
        hex::decode(value.strip_prefix("0x").unwrap_or(value)).unwrap()
    };
    let mut state: BTreeMap<Vec<u8>, Vec<u8>> = snapshot["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (bytes(&row[0]), bytes(&row[1])))
        .collect();
    assert_eq!(state.len(), snapshot["rows"].as_array().unwrap().len());
    let version = sp_storage::StateVersion::try_from(
        snapshot["version"]["stateVersion"].as_u64().unwrap() as u8,
    )
    .unwrap();
    assert!(snapshot["children"].as_array().unwrap().is_empty());
    let mut memory = sp_state_machine::new_in_mem::<sp_runtime::traits::BlakeTwo256>();
    memory.insert(
        [(
            None,
            state
                .iter()
                .map(|(key, value)| (key.clone(), Some(value.clone())))
                .collect::<Vec<_>>(),
        )],
        version,
    );
    let root = *memory.root();
    assert_eq!(root.as_bytes(), bytes(&snapshot["header"]["stateRoot"]));
    let code = std::fs::read(input("CITIZENCHAIN_REPLAY_WASM")).unwrap();
    assert_eq!(
        hex::encode(sp_crypto_hashing::blake2_256(&code)),
        report["wasm_hash"].as_str().unwrap()
    );
    let metadata = |code: &[u8]| {
        let fetcher = WrappedRuntimeCode(code.into());
        let code = RuntimeCode {
            code_fetcher: &fetcher,
            heap_pages: None,
            hash: sp_crypto_hashing::blake2_256(code).to_vec(),
        };
        let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
        let (result, _) = executor.call(
            &mut sp_state_machine::BasicExternalities::new_empty(),
            &code,
            "Metadata_metadata",
            &[],
            sp_core::traits::CallContext::Onchain { import: false },
        );
        sp_core::OpaqueMetadata::decode_all(&mut result.unwrap().as_slice()).unwrap()
    };
    let writer = &snapshot["writer_metadata"];
    assert_eq!(
        writer["at"], snapshot["header"]["parentHash"],
        "非创世状态的写入元数据必须来自其真实父块"
    );
    let old_metadata = bytes(&writer["value"]);
    let execution_metadata = metadata(&state[sp_storage::well_known_keys::CODE]);
    let new_metadata = metadata(&code);
    let old_layout = RuntimeStorage::from_metadata(&old_metadata).unwrap();
    let new_layout = RuntimeStorage::from_metadata(&new_metadata).unwrap();
    let spec =
        node::chain::ChainSpec::from_json_bytes(include_bytes!("../../../chains/citizenchain-cn.json").to_vec())
            .unwrap();
    let constitution =
        crate::constitution::guard::ConstitutionGuard::<CountingImport>::build_reference(Ok(
            Arc::new(
                GenesisState::new(spec.as_storage_builder().build_storage().unwrap(), version)
                    .unwrap(),
            ),
        ))
        .unwrap();
    replay_signed_block(
        &snapshot,
        &state,
        &memory,
        version,
        &code,
        &old_layout,
        execution_metadata.as_slice(),
        &constitution,
    );
    let reference = crate::guard::cid_lifecycle::GenesisReference::from_frozen(
        &GenesisState::new(spec.as_storage_builder().build_storage().unwrap(), version).unwrap(),
    )
    .unwrap();
    let lines =
        std::io::BufReader::new(std::fs::File::open(input("CITIZENCHAIN_REPLAY_ARCHIVE")).unwrap())
            .lines();
    let mut count = 0usize;
    let mut completed = false;
    let mut last = None;
    let first = u32::from_str_radix(
        snapshot["header"]["number"]
            .as_str()
            .unwrap()
            .trim_start_matches("0x"),
        16,
    )
    .unwrap()
        + 1;
    for line in lines {
        let row: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        if row["complete"] == true {
            assert_eq!(row["wasm_hash"], report["wasm_hash"]);
            assert_eq!(
                row["last_hash"].as_str().unwrap(),
                format!("{:#x}", last.unwrap())
            );
            completed = true;
            continue;
        }
        assert!(!completed, "完成标记后不能追加状态");
        let header = <Block as sp_runtime::traits::Block>::Header::decode_all(
            &mut bytes(&row["header"]).as_slice(),
        )
        .unwrap();
        assert_eq!(*header.number(), first + count as u32);
        let body = row["body"]
            .as_array()
            .unwrap()
            .iter()
            .map(&bytes)
            .collect::<Vec<_>>();
        assert!(has_user_transaction(body.len()));
        assert_eq!(
            sp_runtime::traits::BlakeTwo256::ordered_trie_root(body, version),
            *header.extrinsics_root()
        );
        if let Some(parent) = last {
            assert_eq!(*header.parent_hash(), parent);
        } else {
            assert_eq!(
                format!("{:#x}", header.parent_hash()),
                snapshot["at"].as_str().unwrap()
            );
        }
        let mut raw: BTreeMap<Vec<u8>, Option<Vec<u8>>> = row["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| {
                (
                    bytes(&pair[0]),
                    (!pair[1].is_null()).then(|| bytes(&pair[1])),
                )
            })
            .collect();
        if count == 0 {
            let initial: BTreeMap<_, _> = row["state"]
                .as_array()
                .unwrap()
                .iter()
                .map(|pair| (bytes(&pair[0]), bytes(&pair[1])))
                .collect();
            // 保留实际差量中的同值写入；只补入离线基点的候选及合成账户准备差异。 / Keep the same value in the actual difference; only make up the candidates for the offline base point and the difference in the preparation of the composite account.
            for key in state.keys().chain(initial.keys()) {
                if !raw.contains_key(key) && state.get(key) != initial.get(key) {
                    raw.insert(key.clone(), initial.get(key).cloned());
                }
            }
        }
        let physical = |key: &[u8]| Ok(state.get(key).cloned());
        let physical_post = |key: &[u8]| {
            Ok(raw
                .get(key)
                .cloned()
                .unwrap_or_else(|| state.get(key).cloned()))
        };
        let before = (if count == 0 { &old_layout } else { &new_layout })
            .clone()
            .with_state(physical)
            .unwrap();
        let after = new_layout.clone().with_state(physical_post).unwrap();
        crate::constitution::guard::check_transition(
            &constitution,
            &before,
            &after,
            &raw,
            physical,
        )
        .unwrap_or_else(|e| panic!("迁移区块{}宪法守卫失败:{e}", header.number()));
        runtime::guard_migration_transition(
            |key| state.get(key).cloned(),
            |key| {
                raw.get(key)
                    .cloned()
                    .unwrap_or_else(|| state.get(key).cloned())
            },
        )
        .unwrap();
        let delta = before
            .transition_changes(&after, &raw, physical)
            .unwrap_or_else(|e| {
                panic!(
                    "区块{} {:?}->{:?}存储视图失败：{e}",
                    header.number(),
                    before.migration(),
                    after.migration()
                )
            });
        let parent = |key: &[u8]| before.read(key, physical).unwrap();
        let post = |key: &[u8]| after.read(key, physical_post).unwrap();
        let parent_legacy = |key: &[u8]| {
            before
                .read_raw(key, physical)
                .unwrap()
                .is_some_and(|r| r.legacy)
        };
        let post_legacy = |key: &[u8]| {
            after
                .read_raw(key, physical_post)
                .unwrap()
                .is_some_and(|r| r.legacy)
        };
        crate::guard::genesis_pallet::check_transition(&delta, &parent, &post).unwrap();
        crate::guard::cid_lifecycle::check_transition(
            *header.number(),
            &delta,
            &parent,
            &post,
            &reference,
        )
        .unwrap();
        let phase_changed = before.migration() != after.migration();
        if phase_changed || crate::guard::cid_lifecycle::needs_full_check(&delta) {
            let keys = state
                .keys()
                .map(|key| before.logical_key(key).unwrap())
                .chain(delta.keys().cloned())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            crate::guard::cid_lifecycle::check_full_state(&keys, &post, &reference).unwrap();
        }
        let vote_keys = delta
            .contains_key(sp_storage::well_known_keys::CODE)
            .then(|| {
                state
                    .keys()
                    .map(|key| before.logical_key(key).unwrap())
                    .chain(delta.keys().cloned())
                    .filter(|key| {
                        key.starts_with(&national_body_composition::storage_key::proposal_prefix())
                            || key.starts_with(
                                &national_body_composition::storage_key::threshold_prefix(),
                            )
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()
            });
        national_body_composition::check_transition_with_layout(
            &delta,
            &parent,
            &post,
            parent_legacy,
            post_legacy,
            before.migration() == runtime::MigrationState::Running
                || after.migration() == runtime::MigrationState::Running,
            vote_keys.as_deref(),
        )
        .unwrap();
        memory.insert(
            [(
                None,
                raw.iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect::<Vec<_>>(),
            )],
            version,
        );
        assert_eq!(
            memory.root(),
            header.state_root(),
            "实际差量必须重算出逐块状态根"
        );
        for (key, value) in raw {
            if let Some(value) = value {
                state.insert(key, value);
            } else {
                state.remove(&key);
            }
        }
        assert_eq!(state.get(sp_storage::well_known_keys::CODE), Some(&code));
        if phase_changed && after.migration() == runtime::MigrationState::Complete {
            assert!(
                !state.keys().any(|key| runtime::guard_retired_key(key)),
                "完成态不能残留旧来源"
            );
        }
        last = Some(header.hash());
        count += 1;
        if phase_changed || count % 1000 == 0 {
            eprintln!(
                "节点存储与永久事实排演：区块{}，{:?}",
                header.number(),
                after.migration()
            );
        }
    }
    assert!(completed);
    assert_eq!(count, report["blocks"].as_array().unwrap().len());
    assert_eq!(
        runtime::guard_migration_state(|key| state.get(key).cloned()).unwrap(),
        runtime::MigrationState::Complete
    );
    let read = |key: &[u8]| Ok(state.get(key).cloned());
    let layout = new_layout.with_state(read).unwrap();
    let mut people = std::collections::BTreeSet::new();
    let mut assignments = 0usize;
    for public in [true, false] {
        let prefix = nodedesktop::storage::prefix(
            runtime::guard_entity_names(public).1,
            b"InstitutionRoleAssignments",
        );
        for (_, raw) in state.iter().filter(|(key, _)| key.starts_with(&prefix)) {
            for row in runtime::guard_assignments(raw, false).unwrap() {
                let runtime::MigrationPerson::Cid(cid) = row.person else {
                    panic!("完成态不得保留钱包任职");
                };
                people.insert(cid);
                assignments += 1;
            }
        }
    }
    assert_eq!(assignments, 49);
    assert_eq!(people.len(), 38);
    let immutable = genesis_pallet::storage_key::citizens_declaration();
    let physical = layout.key(&immutable, true);
    let raw = BTreeMap::from([(physical.clone(), Some(state[&physical].clone()))]);
    let delta = layout.transition_changes(&layout, &raw, read).unwrap();
    assert!(
        genesis_pallet::check_transition(&delta, &|key| layout.read(key, read).unwrap(), &|key| {
            layout.read(key, read).unwrap()
        })
        .is_err(),
        "完成后同值写入仍拒绝"
    );
    let retired = nodedesktop::storage::prefix(
        runtime::guard_entity_names(true).0,
        b":__STORAGE_VERSION__:",
    );
    assert!(layout
        .transition_changes(
            &layout,
            &BTreeMap::from([(retired, Some(0u16.encode()))]),
            read
        )
        .is_err());
    let version = nodedesktop::storage::prefix(
        runtime::guard_entity_names(true).1,
        b":__STORAGE_VERSION__:",
    );
    assert!(layout
        .clone()
        .with_state(|key| if key == version {
            Ok(Some(2u16.encode()))
        } else {
            read(key)
        })
        .is_err());
}

#[derive(Default)]
pub(super) struct CountingImport {
    pub(super) imports: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl BlockImport<Block> for CountingImport {
    type Error = ConsensusError;

    async fn check_block(
        &self,
        _block: BlockCheckParams<Block>,
    ) -> Result<ImportResult, Self::Error> {
        Ok(ImportResult::AlreadyInChain)
    }

    async fn import_block(
        &self,
        _block: BlockImportParams<Block>,
    ) -> Result<ImportResult, Self::Error> {
        self.imports.fetch_add(1, Ordering::SeqCst);
        Ok(ImportResult::AlreadyInChain)
    }
}

fn test_chain_spec() -> node::chain::ChainSpec {
    let wasm = runtime::WASM_BINARY.expect("test requires embedded runtime WASM");
    let mut genesis_patch = genesis::chain::genesis_config::<runtime::RuntimeGenesisConfig>();
    let alice = Sr25519Keyring::Alice
        .to_account_id()
        .to_cc58check_with_version(Cc58AddressFormat::custom(
            genesis::core_const::CC58_FORMAT,
        ));
    genesis_patch["balances"]["balances"]
        .as_array_mut()
        .expect("genesis balances array")
        .push(serde_json::json!([alice, 1_000_000_000_000u128]));

    let mut properties = Properties::new();
    properties.insert(
        "cc58Format".into(),
        serde_json::json!(genesis::core_const::CC58_FORMAT),
    );
    properties.insert("tokenDecimals".into(), serde_json::json!(2));
    properties.insert("tokenSymbol".into(), serde_json::json!("GMB"));

    node::chain::ChainSpec::builder(wasm, Default::default())
        .with_name("CitizenChain NodeGuard Test")
        .with_id("citizenchain-node-guard-test")
        .with_chain_type(ChainType::Development)
        .with_protocol_id("citizenchain-node-guard-test")
        .with_properties(properties)
        .with_genesis_config_patch(genesis_patch)
        .build()
}

fn test_config(tokio_handle: tokio::runtime::Handle) -> Configuration {
    // SDK 的 new_temp_dir 在同一进程复用目录；服务测试必须各自持有独立数据库。 / The new_temp_dir of the SDK is reused in the directory in the same process; service tests must have separate databases.
    // 子目录归调用方的本轮临时现场，工具退出且结果消费后由产品生命周期统一清场。 / The subdirectory belongs to the temporary workspace of the caller for this round. After the tool is exited and the result is consumed, it will be cleared by the product lifecycle.
    static NEXT_BASE: AtomicUsize = AtomicUsize::new(0);
    // 标准库默认临时目录保持本机路径表示，避免Windows扩展前缀传入RocksDB。 / The default temporary directory of the standard library maintains the native path representation to avoid the Windows extension prefix from entering RocksDB.
    let root = std::env::temp_dir().join(format!(
        "node-guard-bad-block-{}-{}",
        std::process::id(),
        NEXT_BASE.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::create_dir(&root).expect("create fresh independent node guard test base");
    // Unix系统临时目录可含/var等系统别名，创建后固定真实测试根；生产链接检查不变。 / Resolve OS temp aliases after creating the Unix test root; production link checks remain unchanged.
    #[cfg(unix)]
    let root = root.canonicalize().expect("resolve fresh test root");
    let base_path = BasePath::new(root.clone());
    let network = NetworkConfiguration::new(
        "node-guard-bad-block-test",
        "citizenchain-node-guard-test/0.1",
        Default::default(),
        None,
    );

    Configuration {
        impl_name: "citizenchain-node-guard-test".into(),
        impl_version: "0.1".into(),
        role: Role::Full,
        tokio_handle,
        transaction_pool: TransactionPoolOptions::default(),
        network,
        keystore: KeystoreConfig::InMemory,
        database: DatabaseSource::RocksDb {
            path: root.join("db"),
            cache_size: 128,
        },
        trie_cache_maximum_size: Some(16 * 1024 * 1024),
        warm_up_trie_cache: None,
        state_pruning: Some(PruningMode::ArchiveAll),
        blocks_pruning: BlocksPruning::KeepAll,
        chain_spec: Box::new(test_chain_spec()),
        executor: ExecutorConfiguration::default(),
        wasm_runtime_overrides: None,
        rpc: RpcConfiguration {
            addr: None,
            max_connections: Default::default(),
            cors: None,
            methods: Default::default(),
            max_request_size: Default::default(),
            max_response_size: Default::default(),
            id_provider: Default::default(),
            max_subs_per_conn: Default::default(),
            port: 9944,
            message_buffer_capacity: Default::default(),
            batch_config: RpcBatchRequestConfig::Unlimited,
            rate_limit: None,
            rate_limit_whitelisted_ips: Default::default(),
            rate_limit_trust_proxy_headers: Default::default(),
            request_logger_limit: 1024,
        },
        prometheus_config: None,
        telemetry_endpoints: None,
        offchain_worker: Default::default(),
        force_authoring: false,
        disable_grandpa: false,
        dev_key_seed: None,
        tracing_targets: None,
        tracing_receiver: Default::default(),
        announce_block: true,
        data_path: root,
        base_path,
    }
}

fn remark_extrinsic(
    genesis_hash: <Block as BlockT>::Hash,
    spec: u32,
    tx: u32,
) -> <Block as BlockT>::Extrinsic {
    let hex = blockchain_harness::alice_system_remark_extrinsic_hex(
        &format!("{genesis_hash:?}"),
        0,
        spec,
        tx,
        b"node-guard-bad-block",
    )
    .expect("build signed remark extrinsic");
    let raw = hex::decode(hex.trim_start_matches("0x")).expect("decode remark extrinsic hex");
    let mut body = raw.as_slice();
    let length = <codec::Compact<u32> as codec::Decode>::decode(&mut body).unwrap();
    assert_eq!(length.0 as usize, body.len());
    assert_eq!(&body[..2], &[0x45, runtime::extrinsic::EXTENSION_VERSION]);
    sp_runtime::OpaqueExtrinsic::try_from_encoded_extrinsic(&raw)
        .expect("decode opaque remark extrinsic")
}

fn timestamp_extrinsic(now: u64) -> <Block as BlockT>::Extrinsic {
    let xt: runtime::UncheckedExtrinsic = sp_runtime::generic::UncheckedExtrinsic::new_bare(
        runtime::RuntimeCall::Timestamp(runtime::TimestampCall::set { now }),
    )
    .into();
    xt.into()
}

fn legal_remark_block_params(client: &Arc<FullClient>) -> BlockImportParams<Block> {
    let parent_hash = client.info().genesis_hash;
    let version = client.runtime_api().version(parent_hash).unwrap();
    block_with_user_extrinsic(
        client,
        1_782_950_406_000,
        remark_extrinsic(parent_hash, version.spec_version, version.transaction_version),
    )
}

fn block_with_user_extrinsic(
    client: &Arc<FullClient>,
    timestamp: u64,
    extrinsic: <Block as BlockT>::Extrinsic,
) -> BlockImportParams<Block> {
    let parent_hash = client.info().genesis_hash;
    let pow_author =
        sr25519::Pair::from_string("//Alice//pow", None).expect("derive test pow author");
    let mut digest = sp_runtime::Digest::default();
    digest.push(sp_runtime::DigestItem::PreRuntime(
        POW_ENGINE_ID,
        pow_author.public().encode(),
    ));
    let mut builder = sc_block_builder::BlockBuilderBuilder::new(&**client)
        .on_parent_block(parent_hash)
        .fetch_parent_block_number(&**client)
        .expect("fetch genesis number")
        .with_inherent_digests(digest)
        .build()
        .expect("create block builder");

    builder
        .push(timestamp_extrinsic(timestamp))
        .expect("push timestamp inherent");
    builder.push(extrinsic).expect("push signed extrinsic");

    let built = builder.build().expect("build test block");
    let (block, storage_changes) = built.into_inner();
    let (header, body) = block.deconstruct();
    let mut params = BlockImportParams::new(BlockOrigin::Own, header);
    params.body = Some(body);
    params.state_action = StateAction::ApplyChanges(StorageChanges::Changes(storage_changes));
    params
}

pub(super) fn import_params(number: u32) -> BlockImportParams<Block> {
    use sp_consensus::BlockOrigin;
    use sp_core::H256;
    use sp_runtime::Digest;

    let header = runtime::opaque::Header::new(
        number,
        H256::repeat_byte(1),
        H256::repeat_byte(2),
        H256::repeat_byte(3),
        Digest::default(),
    );
    BlockImportParams::new(BlockOrigin::NetworkInitialSync, header)
}

#[test]
fn guarded_import_delegates_only_after_explicit_success() {
    let inner = crate::guard::finalize_issuance_tests::CountingImport::default();
    let accepted =
        futures::executor::block_on(import_if_verified(&inner, import_params(1), Ok(())))
            .expect("verified import result");
    assert_eq!(accepted, ImportResult::AlreadyInChain);
    assert_eq!(inner.imports.load(Ordering::SeqCst), 1);

    let rejected = futures::executor::block_on(import_if_verified(
        &inner,
        import_params(2),
        Err("malicious state".into()),
    ))
    .expect("known bad result");
    assert_eq!(rejected, ImportResult::KnownBad);
    assert_eq!(inner.imports.load(Ordering::SeqCst), 1);

    let rejected_again = futures::executor::block_on(import_if_verified(
        &inner,
        import_params(3),
        Err("another malicious state".into()),
    ))
    .expect("second known bad result");
    assert_eq!(rejected_again, ImportResult::KnownBad);
    assert_eq!(inner.imports.load(Ordering::SeqCst), 1);

    // 连续拒绝不保存污染状态；随后合法区块仍只委派一次。 / Continuously refuse to preserve the contaminated state; then the legal block is still only assigned once.
    let accepted_after_rejection =
        futures::executor::block_on(import_if_verified(&inner, import_params(4), Ok(())))
            .expect("verified import after rejection");
    assert_eq!(accepted_after_rejection, ImportResult::AlreadyInChain);
    assert_eq!(inner.imports.load(Ordering::SeqCst), 2);
}

#[test]
fn finalize_total_issuance_is_exact_and_overflow_is_rejected() {
    let key = crate::guard::fullnode_issuance::storage_key::total_issuance();
    let pre = BTreeMap::from([(key.clone(), 100u128.encode())]);
    let post = BTreeMap::from([(key.clone(), 130u128.encode())]);
    let mut plan = FinalizeIssuancePlan::default();
    plan.add(30).unwrap();
    verify_finalize_issuance(&|k| pre.get(k).cloned(), &|k| post.get(k).cloned(), &plan).unwrap();
    plan.add(1).unwrap();
    assert!(
        verify_finalize_issuance(&|k| pre.get(k).cloned(), &|k| post.get(k).cloned(), &plan)
            .is_err()
    );
    let mut plan = FinalizeIssuancePlan::default();
    plan.add(u128::MAX).unwrap();
    assert!(plan.add(1).is_err());
}

fn decoded_upgrade_call(cid: Vec<u8>, role: Vec<u8>, code: Vec<u8>, params: &[u8]) -> runtime::RuntimeCall {
    // 固定ABI的测试输入仍交给产品真实RuntimeCall解码，未另建生产编码器。 / Decode fixture ABI bytes through the real product RuntimeCall.
    let mut bytes = vec![12, 2];
    bytes.extend((cid, role, code).encode()); bytes.extend(params);
    codec::Decode::decode(&mut &bytes[..]).unwrap()
}

fn wasm_upgrade_call(code: Vec<u8>) -> runtime::RuntimeCall {
    let params = sp_state_machine::BasicExternalities::new_empty()
        .execute_with(|| runtime::Difficulty::active_params().encode());
    decoded_upgrade_call(b"synthetic-upgrade-actor".to_vec(), b"committee".to_vec(), code, &params)
}

fn signed_test_call(call: runtime::RuntimeCall, nonce: u32) -> sp_runtime::OpaqueExtrinsic {
    let alice = sr25519::Pair::from_string("//Alice", None).unwrap();
    let extrinsic = runtime::Transaction::build_signed_extrinsic_with_pair(
        call, sp_core::H256::repeat_byte(1), nonce,
        runtime::VERSION.spec_version, runtime::VERSION.transaction_version, &alice,
    );
    extrinsic.into()
}

#[test]
fn wasm_rejection_identifies_outer_transactions_using_execution_metadata() {
    let direct = wasm_upgrade_call(b"synthetic-wasm".to_vec());
    let mut encoded_batch = vec![27, 0];
    encoded_batch.extend(vec![runtime::RuntimeCall::System(runtime::SystemCall::remark { remark: vec![1] }), direct.clone()].encode());
    let batch = codec::Decode::decode(&mut &encoded_batch[..]).unwrap();
    let body = vec![
        timestamp_extrinsic(1_782_950_406_000), signed_test_call(direct, 0),
        signed_test_call(runtime::RuntimeCall::System(runtime::SystemCall::remark { remark: vec![2] }), 1),
        signed_test_call(batch, 2),
    ];
    let metadata = runtime::Runtime::metadata_at_version(16).unwrap();
    assert_eq!(runtime_policy::upgrade_indices(&body, &metadata, None).unwrap(), vec![1, 3]);
    let mut malformed = body.clone();
    malformed[1] = sp_runtime::OpaqueExtrinsic::from_blob(vec![0x45]);
    assert!(runtime_policy::upgrade_indices(&malformed, &metadata, None).is_err(), "解码故障不得产生待删除哈希");
    assert_eq!(runtime_policy::upgrade_indices(&[body[0].clone(), body[2].clone()], &metadata, None).unwrap(), Vec::<usize>::new());
}

/// 隔离创世为公开 Alice 测试账户设置 NRC 任职以及所需的投票和竞选资格。
fn upgrade_test_config(handle: tokio::runtime::Handle) -> (Configuration, Vec<u8>, Vec<u8>) {
    let mut config = test_config(handle);
    let storage = config.chain_spec.as_storage_builder().build_storage().unwrap();
    let mut ext = sp_state_machine::BasicExternalities::new(storage);
    let (cid, role) = ext.execute_with(|| {
        let (cid, _) = publicentity::Institutions::<runtime::Runtime>::iter()
            .find(|(_, info)| info.institution_code == voteengine::types::NRC).expect("隔离创世NRC");
        let (role, definition) = publicentity::InstitutionRoles::<runtime::Runtime>::iter_prefix(&cid)
            .find(|(role, _)| role.as_slice() == entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER)
            .expect("隔离创世NRC委员岗位");
        let (person, previous) = identity::AccountIdByCid::<runtime::Runtime>::iter().next().expect("隔离创世已有公民");
        let alice = Sr25519Keyring::Alice.to_account_id();
        identity::CidByAccountId::<runtime::Runtime>::remove(previous);
        identity::AccountIdByCid::<runtime::Runtime>::insert(&person, &alice);
        identity::CidByAccountId::<runtime::Runtime>::insert(&alice, &person);
        identity::VotingIdentityByCid::<runtime::Runtime>::insert(&person, identity::VotingIdentity {
            passport_valid_from: 19700101,
            passport_valid_until: 29991231,
            citizen_status: identity::CitizenStatus::Normal,
            residence_province_code: Default::default(),
            residence_city_code: Default::default(),
            residence_town_code: Default::default(),
            updated_at: 0,
        });
        identity::CandidateIdentityByCid::<runtime::Runtime>::insert(&person, identity::CandidateIdentity {
            birth_province_code: Default::default(),
            birth_city_code: Default::default(),
            birth_town_code: Default::default(),
            family_name: b"Fixture".to_vec().try_into().unwrap(),
            given_name: b"Candidate".to_vec().try_into().unwrap(),
            citizen_sex: identity::CitizenSex::Male,
            birth_date: 20000101,
            updated_at: 0,
        });
        let mut assignments = publicentity::InstitutionRoleAssignments::<runtime::Runtime>::get(&cid, &role);
        assignments.try_push(entitybase::InstitutionAssignment {
            cid_number: cid.clone(), person_cid: person.to_vec().try_into().unwrap(), role_code: role.clone(),
            term_start: if definition.term_required { 1 } else { 0 },
            term_end: if definition.term_required { u32::MAX } else { 0 },
            assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
            assignment_source_ref: Vec::new().try_into().unwrap(), assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        }).unwrap();
        publicentity::InstitutionRoleAssignments::<runtime::Runtime>::insert(&cid, &role, assignments);
        publicentity::Pallet::<runtime::Runtime>::store_genesis_fixed_role_permissions(&cid, &role).unwrap();
        let (_, fee) = publicentity::InstitutionAccounts::<runtime::Runtime>::iter_prefix(&cid)
            .find(|(name, _)| name.as_slice() == genesis::accounts::RESERVED_NAME_PAY).expect("NRC公民付账户");
        runtime::Balances::force_set_balance(runtime::RuntimeOrigin::root(), sp_runtime::MultiAddress::Id(fee.account_id), 1_000_000).unwrap();
        (cid.to_vec(), role.to_vec())
    });
    let storage = ext.into_storages();
    let mut json: serde_json::Value = serde_json::from_str(&config.chain_spec.as_json(true).unwrap()).unwrap();
    json["genesis"]["raw"]["top"] = serde_json::Value::Object(storage.top.into_iter()
        .map(|(key, value)| (format!("0x{}", hex::encode(key)), serde_json::json!(format!("0x{}", hex::encode(value)))))
        .collect());
    config.chain_spec = Box::new(node::chain::ChainSpec::from_json_bytes(serde_json::to_vec(&json).unwrap()).unwrap());
    (config, cid, role)
}

/// 给测试WASM的版本段加一；坏候选只移除受保护API的导出名，不改任何正式产物。 / Bump the isolated fixture version and remove one required export only in the bad candidate.
fn upgrade_test_wasm(bad: bool) -> Vec<u8> {
    fn leb(bytes: &[u8], offset: &mut usize) -> usize {
        let (mut value, mut shift) = (0, 0);
        loop { let b = bytes[*offset]; *offset += 1; value |= usize::from(b & 127) << shift; if b & 128 == 0 { return value; } shift += 7; }
    }
    let mut wasm = runtime::WASM_BINARY.expect("显式测试WASM").to_vec();
    assert_eq!(&wasm[..4], b"\0asm");
    let mut offset = 8;
    let mut bumped = false;
    while offset < wasm.len() {
        let section = wasm[offset]; offset += 1;
        let length = leb(&wasm, &mut offset); let end = offset + length;
        if section == 0 {
            let name_length = leb(&wasm, &mut offset);
            if &wasm[offset..offset + name_length] == b"runtime_version" {
                offset += name_length;
                let original = &wasm[offset..end];
                let mut version = sc_executor::RuntimeVersion::decode(&mut &original[..]).unwrap();
                version.spec_version += 1; version.transaction_version += 1;
                let encoded = version.encode();
                assert_eq!(encoded.len(), original.len());
                wasm[offset..end].copy_from_slice(&encoded); bumped = true; break;
            }
        }
        offset = end;
    }
    assert!(bumped, "测试候选必须有准确版本段");
    if bad {
        let name = b"AdminPolicyApi_personal_multisig_cid_mandated";
        let positions: Vec<_> = wasm.windows(name.len()).enumerate().filter_map(|(i, part)| (part == name).then_some(i)).collect();
        assert!(!positions.is_empty());
        for index in positions { wasm[index] = b'X'; }
    }
    // 使用产品已声明的Node内置Zstd，保持真实升级5MiB边界；夹具只在内存中压缩。 / Use the declared Node builtin Zstd so fixtures respect the real 5 MiB upgrade limit.
    use std::io::Write;
    let mut child = std::process::Command::new(std::env::var_os("NODE").expect("产品Node"))
        .args(["--input-type=module", "-e", "import {zstdCompressSync,constants} from 'node:zlib';const chunks=[];for await(const c of process.stdin)chunks.push(c);process.stdout.write(Buffer.concat([Buffer.from('52bc537646db8e05','hex'),zstdCompressSync(Buffer.concat(chunks),{params:{[constants.ZSTD_c_compressionLevel]:19}})]));"])
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(&wasm).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "产品Node压缩测试WASM失败");
    assert!(output.stdout.len() < 5 * 1024 * 1024);
    output.stdout
}

fn upgrade_block_params(client: &Arc<FullClient>, calls: &[sp_runtime::OpaqueExtrinsic]) -> BlockImportParams<Block> {
    let parent = client.info().best_hash;
    let author = sr25519::Pair::from_string("//Alice//pow", None).unwrap();
    let mut digest = sp_runtime::Digest::default();
    digest.push(sp_runtime::DigestItem::PreRuntime(POW_ENGINE_ID, author.public().encode()));
    let mut builder = sc_block_builder::BlockBuilderBuilder::new(&**client).on_parent_block(parent)
        .fetch_parent_block_number(&**client).unwrap().with_inherent_digests(digest).build().unwrap();
    builder.push(timestamp_extrinsic(1_782_950_406_000)).unwrap();
    for (index, call) in calls.iter().enumerate() {
        builder.push(call.clone()).unwrap_or_else(|error| panic!("第{index}笔测试交易无法进入真实区块（编码长度{}）:{error:?}", call.encode().len()));
    }
    let (block, _) = builder.build().unwrap().into_inner();
    let (header, body) = block.deconstruct();
    let mut params = BlockImportParams::new(BlockOrigin::Own, header); params.body = Some(body); params
}

#[test]
fn rejected_wasm_is_attributed_without_committing_or_removing_legal_upgrades() {
    use sp_runtime::traits::{BlakeTwo256, Hash as _};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (config, cid, role) = upgrade_test_config(rt.handle().clone());
    let partial = { let _entered = rt.enter(); node::service::testing::new_partial_for_test(&config).unwrap() };
    let client = partial.client.clone();
    let parent = client.info().best_hash;
    let version = client.runtime_api().version(parent).unwrap();
    let params = sp_state_machine::BasicExternalities::new(config.chain_spec.as_storage_builder().build_storage().unwrap())
        .execute_with(|| runtime::Difficulty::active_params().encode());
    let signed = |code: Vec<u8>, nonce| -> sp_runtime::OpaqueExtrinsic {
        runtime::Transaction::build_signed_extrinsic_with_pair(decoded_upgrade_call(cid.clone(), role.clone(), code, &params),
            parent, nonce, version.spec_version, version.transaction_version,
            &sr25519::Pair::from_string("//Alice", None).unwrap()).into()
    };
    let legal = signed(upgrade_test_wasm(false), 0);
    let illegal_code = upgrade_test_wasm(true);
    let illegal_code_hash: sp_core::H256 = sp_crypto_hashing::blake2_256(&illegal_code).into();
    let illegal = signed(illegal_code, 1);
    let build = || upgrade_block_params(&client, &[legal.clone(), illegal.clone()]);
    let identity = crate::guard::testing::TestGenesisIdentity::from_chain_spec(config.chain_spec.as_ref()).unwrap();
    let genesis = crate::guard::testing::TestGenesisIdentity::genesis_state(config.chain_spec.as_ref());
    let removed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let output = removed.clone();
    let callback: crate::guard::UpgradeRejection = Arc::new(move |at, hash| {
        output.lock().unwrap().push((at, hash)); Box::pin(async {})
    });
    let guard = NodeGuard::new_for_test(CountingImport::default(), client.clone(), partial.backend.clone(), identity, genesis.clone())
        .with_upgrade_rejection(callback.clone());
    guard.check_identity().expect("隔离链创世身份必须可验证");
    assert!(guard.cid_lifecycle.is_some(), "隔离链CID基准必须可验证");
    assert_eq!(guard.detect_violation(&mut build()), Ok((true, Some(illegal_code_hash))), "必须由明确规则拒绝，而非检查故障");
    assert_eq!(crate::guard::rejected_upgrades(&client, &build(), Some(illegal_code_hash), |prefix| guard.check_block_rules(prefix, false, true, &mut None)),
        Ok(vec![BlakeTwo256::hash(&illegal.encode())]), "拒绝后必须准确归因");
    let guard = crate::constitution::guard::ConstitutionGuard::new(guard, client.clone(), partial.backend.clone(), genesis)
        .with_upgrade_rejection(callback);
    let before_code = client.storage(parent, &sp_storage::StorageKey(sp_storage::well_known_keys::CODE.to_vec())).unwrap();
    assert_eq!(rt.block_on(guard.import_block(build())).unwrap(), ImportResult::KnownBad);
    assert_eq!(*removed.lock().unwrap(), vec![(parent, BlakeTwo256::hash(&illegal.encode()))]);
    assert_ne!(BlakeTwo256::hash(&legal.encode()), BlakeTwo256::hash(&illegal.encode()));
    assert_eq!(client.info().best_hash, parent);
    assert_eq!(client.storage(parent, &sp_storage::StorageKey(sp_storage::well_known_keys::CODE.to_vec())).unwrap(), before_code);
    removed.lock().unwrap().clear();
    let mut forged = build(); forged.header.set_state_root(sp_core::H256::repeat_byte(9));
    assert_eq!(rt.block_on(guard.import_block(forged)).unwrap(), ImportResult::KnownBad);
    assert!(removed.lock().unwrap().is_empty(), "网络伪造区块根不能导致删池");
    assert_eq!(rt.block_on(guard.import_block(legal_remark_block_params(&client))).unwrap(), ImportResult::AlreadyInChain);
    drop((guard, client)); node::service::testing::stop_partial(partial, &rt);
}

#[test]
#[ignore = "requires explicitly supplied WASM_FILE"]
fn candidate_runtime_interface_rules_are_enforced() {
    let wasm = std::fs::read(std::env::var_os("WASM_FILE").expect("WASM_FILE is required; no skipped assertion")).expect("必须读取本轮准确Wasm");
    // 当前父metadata包含成功收费标记与Utility27；旧Wasm不能冒充本轮候选。 / The current parent metadata contains the successful charging mark and Utility27; the old Wasm cannot be a candidate for this round.
    let parent_metadata = runtime::Runtime::metadata_at_version(16).expect("V16 metadata");
    assert_eq!(crate::guard::runtime_policy::transfer_policy(parent_metadata.as_slice()).unwrap(),(true,true));
    let backend: sp_state_machine::InMemoryBackend<sp_runtime::traits::BlakeTwo256> = (
        sp_runtime::Storage::default(),
        sp_core::storage::StateVersion::V1,
    )
        .into();
    crate::guard::runtime_policy::check_candidate_runtime(
        &backend,
        sp_core::H256::repeat_byte(1),
        &BTreeMap::new(),
        &wasm,
        Some(parent_metadata.as_slice()),
        false,
    )
    .unwrap();
    // 用旧父块布局触发首次启用检查，待办从升级块后置状态读取。 / Exercise first activation with old parent metadata and pending work in the post-state overlay.
    let mut previous = nodeclient::codec::decode_runtime_metadata(parent_metadata.as_slice()).unwrap();
    let frame_metadata::RuntimeMetadata::V16(previous_layout) = &mut previous else {
        panic!("父块夹具必须是 V16");
    };
    let personal = previous_layout.pallets.iter_mut()
        .find(|pallet| pallet.name == "Personal").unwrap();
    personal.storage.as_mut().unwrap().entries.retain(|entry| entry.name != "Operations");
    let previous_metadata = frame_metadata::RuntimeMetadataPrefixed(
        frame_metadata::META_RESERVED, previous,
    ).encode();
    let at = sp_core::H256::repeat_byte(1);
    crate::guard::runtime_policy::check_candidate_runtime(
        &backend, at, &BTreeMap::new(), &wasm, Some(&previous_metadata),
        false,
    ).expect("空旧状态允许启用个人终态");

    let mut pending = sp_io::hashing::twox_128(b"InternalVote").to_vec();
    pending.extend(sp_io::hashing::twox_128(b"PendingPersonalThresholds"));
    pending.push(1);
    let post = BTreeMap::from([(pending, Some(2u32.encode()))]);
    let rejected = crate::guard::runtime_policy::check_candidate_runtime(
        &backend, at, &post, &wasm, Some(&previous_metadata),
        false,
    ).unwrap_err();
    assert!(rejected.to_string().contains("旧个人多签状态尚不能完整迁移"));
    assert!(crate::guard::runtime_policy::check_candidate_runtime(
        &backend,
        sp_core::H256::repeat_byte(1),
        &BTreeMap::new(),
        b"invalid WASM",
        None,
        false,
    )
    .is_err());
}

// 注册局归属迁移真实要求联邦注册局存在。补全合成状态的前置机构，
// 不写迁移完成标志，不跳过迁移，也不改余额保持与账户改名断言。
fn candidate_genesis() -> sp_storage::Storage {
    let mut storage = sp_storage::Storage::default();
    let cid: publicentity::CidNumberOf<runtime::Runtime> = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes().to_vec().try_into().unwrap();
    let name = b"Fixture federal registry".to_vec();
    let record = publicentity::InstitutionInfoOf::<runtime::Runtime> {
        full_name: name.clone().try_into().unwrap(), short_name: name.clone().try_into().unwrap(),
        full_name_zh: name.clone().try_into().unwrap(), short_name_zh: name.clone().try_into().unwrap(),
        full_name_en: name.clone().try_into().unwrap(), short_name_en: name.try_into().unwrap(),
        town_code: Default::default(), legal_representative: None,
        institution_code: genesis::cid::code::FRG, created_at: 0,
    };
    storage.top.insert(publicentity::Institutions::<runtime::Runtime>::hashed_key_for(&cid), record.encode());
    storage
}

#[test]
#[ignore = "requires explicitly supplied WASM_FILE"]
fn candidate_wasm_renames_pay_account_in_upgrade_block() {
    use crate::guard::cid_lifecycle::{check_transition, storage_key, GenesisReference, Namespace};
    use codec::DecodeAll;
    use genesis::accounts::{AccountKind, RESERVED_NAME_MAIN, RESERVED_NAME_PAY};
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::{BlakeTwo256, Header as _};

    let wasm = std::fs::read(std::env::var_os("WASM_FILE").expect("candidate WASM_FILE")).unwrap();
    let byte_cid = b"NX013-CREGN-937676656-2026";
    let cid: publicentity::CidNumberOf<runtime::Runtime> = byte_cid.to_vec().try_into().unwrap();
    let namespace = Namespace::Public;
    let old_name = "费用账户".as_bytes();
    let address = AccountKind::InstitutionPay { cid_number: byte_cid }.derive(genesis::core_const::CC58_FORMAT);
    let pay = sp_runtime::AccountId32::new(address);
    let alice = Sr25519Keyring::Alice.to_account_id();
    let genesis = sp_core::H256::repeat_byte(17);
    let old_key = storage_key::institution_account_id(namespace, byte_cid, old_name);
    let new_key = storage_key::institution_account_id(namespace, byte_cid, RESERVED_NAME_PAY);
    let reverse_key = storage_key::account_registered(namespace, &address);
    let pay_balance_key = frame_system::Account::<runtime::Runtime>::hashed_key_for(&pay);
    let mut storage = candidate_genesis();
    let top = &mut storage.top;
    top.insert(frame_system::BlockHash::<runtime::Runtime>::hashed_key_for(0), genesis.encode());
    top.insert(publicentity::PresidentialOfficeInitialized::<runtime::Runtime>::hashed_key().to_vec(), true.encode());
    // 当前合同只在升级块消费待完成旧迁移键，并在该块原子完成；不再依赖普通块分批处理。
    top.insert(nodedesktop::storage::prefix(b"InstitutionPayAccountRename", b"State"), vec![0]);
    for (id, amount) in [(&alice, 1_000_000_000_000u128), (&pay, 123_456)] {
        let mut account = sp_io::TestExternalities::default().execute_with(|| runtime::System::account(id));
        account.providers = 1;
        account.data.free = amount;
        top.insert(frame_system::Account::<runtime::Runtime>::hashed_key_for(id), account.encode());
    }
    top.insert(nodedesktop::storage::prefix(b"Balances", b"TotalIssuance"), 1_000_000_123_456u128.encode());
    let balance = top[&pay_balance_key].clone();
    let info = publicentity::InstitutionInfoOf::<runtime::Runtime> {
        full_name: b"Pay registry test".to_vec().try_into().unwrap(),
        short_name: b"Registry".to_vec().try_into().unwrap(),
        full_name_zh: b"Pay registry test".to_vec().try_into().unwrap(),
        short_name_zh: b"Registry".to_vec().try_into().unwrap(),
        full_name_en: b"Pay registry test".to_vec().try_into().unwrap(),
        short_name_en: b"Registry".to_vec().try_into().unwrap(),
        town_code: Default::default(),
        legal_representative: None,
        institution_code: *b"CREG",
        created_at: 0,
    };
    top.insert(publicentity::Institutions::<runtime::Runtime>::hashed_key_for(&cid), info.encode());
    for (name, account_id) in [(old_name, pay.clone()), (RESERVED_NAME_MAIN,
        sp_runtime::AccountId32::new(AccountKind::InstitutionMain { cid_number: byte_cid }.derive(genesis::core_const::CC58_FORMAT)))] {
        let name: publicentity::AccountNameOf<runtime::Runtime> = name.to_vec().try_into().unwrap();
        let record = publicentity::InstitutionAccountInfoOf::<runtime::Runtime> { account_id: account_id.clone(), initial_balance: 123, created_at: 0 };
        top.insert(publicentity::InstitutionAccounts::<runtime::Runtime>::hashed_key_for(&cid, &name), record.encode());
        top.insert(publicentity::AccountRegisteredCid::<runtime::Runtime>::hashed_key_for(&account_id),
            entitybase::RegisteredInstitution { cid_number: cid.clone(), account_name: name }.encode());
    }
    let account = top[&old_key].clone();
    let fetcher = WrappedRuntimeCode(wasm.as_slice().into());
    let code = RuntimeCode {
        code_fetcher: &fetcher, heap_pages: None, hash: sp_crypto_hashing::blake2_256(&wasm).to_vec(),
    };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let mut parent = genesis;
    let version = sp_storage::StateVersion::V1;
    for number in 1..=3u32 {
        let backend: sp_state_machine::InMemoryBackend<BlakeTwo256> = (storage.clone(), version).into();
        let mut overlay = sp_state_machine::OverlayedChanges::default();
        let mut context = sp_state_machine::BasicExternalities::new_empty();
        let mut call = |method: &str, input: &[u8]| {
            sp_state_machine::StateMachine::new(&backend, &mut overlay, &executor, method,
                input, context.extensions(), &code, CallContext::Onchain { import: false })
                .execute().unwrap_or_else(|error| panic!("candidate block {number} {method}: {error}"))
        };

        let mut digest = sp_runtime::Digest::default();
        digest.push(sp_runtime::DigestItem::PreRuntime(POW_ENGINE_ID, alice.encode()));
        let header = runtime::opaque::Header::new(number, Default::default(), Default::default(), parent, digest);
        let mode = call("Core_initialize_block", &header.encode());
        assert_eq!(sp_runtime::ExtrinsicInclusionMode::decode_all(&mut mode.as_slice()).unwrap(), sp_runtime::ExtrinsicInclusionMode::AllExtrinsics);
        let timestamp = timestamp_extrinsic(1_782_950_400_000 + u64::from(number) * 60_000);
        let remark = blockchain_harness::alice_system_remark_extrinsic_hex(
            &format!("{genesis:?}"), number - 1, runtime::VERSION.spec_version, runtime::VERSION.transaction_version, b"local pay rename fixture",
        ).unwrap();
        for xt in [timestamp.encode(), hex::decode(remark.trim_start_matches("0x")).unwrap()] {
            let result = call("BlockBuilder_apply_extrinsic", &xt);
            assert_eq!(sp_runtime::ApplyExtrinsicResult::decode_all(&mut result.as_slice()).unwrap(), Ok(Ok(())));
        }
        let finalized = call("BlockBuilder_finalize_block", &[]);
        parent = runtime::opaque::Header::decode_all(&mut finalized.as_slice()).unwrap().hash();
        let changes = overlay.drain_storage_changes(&backend, version).unwrap();
        let delta: BTreeMap<_, _> = changes.main_storage_changes.into_iter().collect();
        check_transition(number, &delta, |key| storage.top.get(key).cloned(),
            |key| delta.get(key).cloned().unwrap_or_else(|| storage.top.get(key).cloned()),
            &GenesisReference::default()).unwrap();
        for (key, value) in delta {
            if let Some(value) = value { storage.top.insert(key, value); } else { storage.top.remove(&key); }
        }
        assert_eq!(storage.top[&pay_balance_key], balance);
        assert!(!storage.top.contains_key(&old_key), "升级块必须完成更名，后续普通块不得恢复旧名");
        assert_eq!(storage.top[&new_key], account);
        assert_eq!(storage.top[&reverse_key], (cid.clone(), RESERVED_NAME_PAY.to_vec()).encode());
        assert!(!storage.top.contains_key(&nodedesktop::storage::prefix(b"InstitutionPayAccountRename", b"State")));
    }
}

#[test]
#[ignore = "requires explicitly supplied WASM_FILE"]
fn candidate_initialization_preserves_account_balances() {
    use codec::DecodeAll;
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::Header as _;

    let wasm = std::fs::read(std::env::var_os("WASM_FILE").expect("candidate WASM_FILE"))
        .expect("candidate Wasm");
    let payer = sp_runtime::AccountId32::new([0x51; 32]);
    let payee = sp_runtime::AccountId32::new([0x53; 32]);
    let now = 1_782_950_400_000u64;
    let balances: Vec<_> = [&payer, &payee]
        .into_iter()
        .map(|who| {
            let raw = who.encode();
            let key = [
                nodedesktop::storage::prefix(b"System", b"Account").as_slice(),
                &sp_io::hashing::blake2_128(&raw),
                &raw,
            ]
            .concat();
            let mut account =
                sp_io::TestExternalities::default().execute_with(|| runtime::System::account(who));
            account.providers = 1;
            account.data.free = 1_000_000;
            (key, account.encode())
        })
        .collect();

    let mut storage = candidate_genesis();
    storage.top.extend(balances.iter().cloned());
    storage.top.insert(nodedesktop::storage::prefix(b"System", b"Number"), 1u32.encode());
    storage.top.insert(
        nodedesktop::storage::prefix(b"Timestamp", b"Now").to_vec(),
        now.encode(),
    );
    let version = sp_storage::StateVersion::V1;
    let backend: sp_state_machine::InMemoryBackend<sp_runtime::traits::BlakeTwo256> =
        (storage, version).into();
    let fetcher = WrappedRuntimeCode(wasm.as_slice().into());
    let code = RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_crypto_hashing::blake2_256(&wasm).to_vec(),
    };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let mut overlay = sp_state_machine::OverlayedChanges::default();
    let mut context = sp_state_machine::BasicExternalities::new_empty();
    let header = runtime::opaque::Header::new(
        2,
        Default::default(),
        Default::default(),
        Default::default(),
        Default::default(),
    );
    sp_state_machine::StateMachine::new(
        &backend,
        &mut overlay,
        &executor,
        "Core_initialize_block",
        &header.encode(),
        context.extensions(),
        &code,
        CallContext::Onchain { import: false },
    )
    .execute()
    .expect("candidate initializes a block");
    let changes = overlay.drain_storage_changes(&backend, version).unwrap();
    for (key, value) in &balances {
        let write = changes
            .main_storage_changes
            .iter()
            .find(|(changed, _)| changed == key);
        assert!(write.is_none_or(|(_, current)| current.as_deref() == Some(value.as_slice())));
    }

    let mut metadata_overlay = sp_state_machine::OverlayedChanges::default();
    let bytes = sp_state_machine::StateMachine::new(
        &backend,
        &mut metadata_overlay,
        &executor,
        "Metadata_metadata_at_version",
        &15u32.encode(),
        context.extensions(),
        &code,
        CallContext::Onchain { import: false },
    )
    .execute()
    .expect("candidate Wasm exposes V15 metadata");
    let wasm_metadata = Option::<Vec<u8>>::decode_all(&mut bytes.as_slice()).unwrap();
    let native_metadata = runtime::Runtime::metadata_at_version(15).unwrap();
    assert_eq!(wasm_metadata.as_deref(), Some(native_metadata.as_slice()));
}

#[test]
#[ignore = "requires explicitly supplied WASM_FILE"]
fn normal_import_uses_only_its_verified_execution_result() {
    struct ObserveImport {
        changes: Arc<std::sync::Mutex<Vec<(Vec<u8>, Option<Vec<u8>>)>>>,
    }
    #[async_trait::async_trait]
    impl BlockImport<Block> for ObserveImport {
        type Error = ConsensusError;
        async fn check_block(
            &self,
            _: BlockCheckParams<Block>,
        ) -> Result<ImportResult, Self::Error> {
            Ok(ImportResult::AlreadyInChain)
        }
        async fn import_block(
            &self,
            p: BlockImportParams<Block>,
        ) -> Result<ImportResult, Self::Error> {
            let StateAction::ApplyChanges(StorageChanges::Changes(c)) = p.state_action else {
                panic!("verified execution changes required")
            };
            *self.changes.lock().unwrap() = c.main_storage_changes;
            Ok(ImportResult::Imported(Default::default()))
        }
    }
    assert!(runtime::WASM_BINARY.is_some(), "WASM_FILE required");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let config = test_config(rt.handle().clone());
    let sc_service::PartialComponents {
        client,
        backend,
        task_manager: _task_manager,
        ..
    } = node::service::testing::new_partial_for_test(&config).unwrap();
    let mut p = legal_remark_block_params(&client);
    let StateAction::ApplyChanges(StorageChanges::Changes(c)) = &mut p.state_action else {
        panic!("builder changes")
    };
    let expected = c.main_storage_changes.clone();
    c.main_storage_changes
        .push((b"external-unverified-state".to_vec(), Some(vec![1])));
    let changes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let identity =
        crate::guard::testing::TestGenesisIdentity::from_chain_spec(config.chain_spec.as_ref())
            .unwrap();
    let genesis =
        crate::guard::testing::TestGenesisIdentity::genesis_state(config.chain_spec.as_ref());
    let guard = NodeGuard::new_for_test(
        ObserveImport {
            changes: changes.clone(),
        },
        client.clone(),
        backend.clone(),
        identity,
        genesis.clone(),
    );
    // 与生产导入顺序一致，独立宪法包装器也必须实际执行；不能只覆盖内层制度守卫。 / Consistent with the order of production introduction, the independent constitutional packager must also be actually implemented; it cannot only cover the inner system guard.
    let guard = crate::constitution::guard::ConstitutionGuard::new(guard, client, backend, genesis);
    let result = rt.block_on(guard.import_block(p)).unwrap();
    assert!(matches!(result, ImportResult::Imported(_)));
    assert_eq!(*changes.lock().unwrap(), expected);
}

#[test]
#[ignore = "requires explicitly supplied WASM_FILE"]
fn private_registration_import_accepts_unnamed_representative_in_both_paths() {
    use crate::guard::cid_lifecycle::{check_full_state, storage_key, GenesisReference, Namespace};
    use crate::guard::runtime_policy::anonymous_probe::{Fixture, TIMESTAMP};
    use codec::DecodeAll;

    let code = runtime::WASM_BINARY.expect("the requested registration WASM is required");
    crate::guard::runtime_policy::check_candidate_runtime(
        &sp_state_machine::new_in_mem::<BlakeTwo256>(),
        sp_core::H256::zero(),
        &BTreeMap::new(),
        code,
        None,
        true,
    )
    .expect("the same WASM must pass all four anonymous name probes");

    let fixture = Fixture::new();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut config = test_config(rt.handle().clone());
    let storage = config
        .chain_spec
        .as_storage_builder()
        .build_storage()
        .unwrap();
    let mut ext = sp_state_machine::BasicExternalities::new(storage);
    ext.execute_with(|| fixture.seed(true));
    let storage = ext.into_storages();
    let parent_state = storage.top.clone();
    let parent_keys: Vec<_> = parent_state.keys().cloned().collect();
    let reference =
        GenesisReference::from_genesis(&parent_keys, |key| parent_state.get(key).cloned()).unwrap();
    config.chain_spec.set_storage(storage);
    let sc_service::PartialComponents {
        client,
        backend,
        task_manager: _task_manager,
        ..
    } = node::service::testing::new_partial_for_test(&config).unwrap();
    let genesis_hash = client.info().genesis_hash;
    let version = client.runtime_api().version(genesis_hash).unwrap();
    let identity =
        crate::guard::testing::TestGenesisIdentity::from_chain_spec(config.chain_spec.as_ref())
            .unwrap();
    let genesis =
        crate::guard::testing::TestGenesisIdentity::genesis_state(config.chain_spec.as_ref());
    let imported = Arc::new(AtomicUsize::new(0));
    let guard = NodeGuard::new_for_test(
        CountingImport {
            imports: imported.clone(),
        },
        client.clone(),
        backend.clone(),
        identity,
        genesis.clone(),
    );
    let guard =
        crate::constitution::guard::ConstitutionGuard::new(guard, client.clone(), backend, genesis);

    for test in fixture.registrations(genesis_hash) {
        let extrinsic = runtime::Transaction::build_pq_signed_extrinsic(
            test.call,
            genesis_hash,
            0,
            version.spec_version,
            version.transaction_version,
            &test.seed,
            true,
        );
        let params = block_with_user_extrinsic(&client, TIMESTAMP, extrinsic.into());
        let StateAction::ApplyChanges(StorageChanges::Changes(changes)) = &params.state_action
        else {
            panic!("registration must execute in the test block");
        };
        let key = storage_key::institution(Namespace::Private, &test.cid);
        let record = changes
            .main_storage_changes
            .iter()
            .find(|(entry, _)| entry == &key)
            .and_then(|(_, value)| value.as_deref())
            .expect("the signed registration must succeed");
        let institution =
            entitybase::InstitutionInfo::<u32, Vec<u8>, Vec<u8>>::decode_all(&mut &record[..])
                .unwrap();
        let legal = institution.legal_representative.unwrap();
        assert_eq!(legal.person_cid, test.representative.as_slice());
        assert!(legal.family_name.is_empty() && legal.given_name.is_empty());
        let mut post_state = parent_state.clone();
        for (key, value) in &changes.main_storage_changes {
            if let Some(value) = value {
                post_state.insert(key.clone(), value.clone());
            } else {
                post_state.remove(key);
            }
        }
        let keys: Vec<_> = post_state.keys().cloned().collect();
        check_full_state(&keys, |key| post_state.get(key).cloned(), &reference).unwrap();
        let result = rt.block_on(guard.import_block(params)).unwrap();
        assert_eq!(
            result,
            ImportResult::AlreadyInChain,
            "the guard must delegate the verified block"
        );
    }
    assert_eq!(imported.load(Ordering::SeqCst), 2);
}

#[test]
fn anonymous_registration_probe_rejects_identity_written_by_candidate() {
    use crate::guard::runtime_policy::anonymous_probe::check_anonymous_identity;
    use runtime::Runtime;

    let cid = voteengine::types::CidNumber::truncate_from(b"anonymous-fixture".to_vec());
    let identity_keys = [
        identity::RealNameIdentityByCid::<Runtime>::hashed_key_for(&cid),
        identity::VotingIdentityByCid::<Runtime>::hashed_key_for(&cid),
        identity::CandidateIdentityByCid::<Runtime>::hashed_key_for(&cid),
    ];
    assert!(check_anonymous_identity(&mut Default::default(), &cid).is_ok());
    for key in identity_keys {
        let mut overlay = sp_state_machine::OverlayedChanges::default();
        overlay.set_storage(key, Some(vec![1]));
        assert!(matches!(
            check_anonymous_identity(&mut overlay, &cid),
            Err(GuardFailure::Violation(_))
        ));
    }
}

#[test]
#[ignore = "requires the archived Runtime with mandatory private representative names"]
fn candidate_anonymous_registration_rejects_mandatory_private_names() {
    use crate::guard::runtime_policy::{check_candidate_runtime, enforce_anonymous_name_policy};
    let path = std::env::var_os("CITIZENCHAIN_PREVIOUS_WASM_FILE").expect("archived Runtime WASM");
    let code = std::fs::read(path).expect("read archived Runtime");
    let genesis: sp_core::H256 = "18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd"
        .parse()
        .unwrap();
    assert!(!enforce_anonymous_name_policy(genesis, 1704, None));
    assert!(!enforce_anonymous_name_policy(genesis, 1705, Some(&code)));
    assert!(enforce_anonymous_name_policy(genesis, 1705, None));
    assert!(enforce_anonymous_name_policy(
        genesis,
        1705,
        Some(b"other snapshot code")
    ));
    assert!(!enforce_anonymous_name_policy(
        sp_core::H256::zero(),
        1705,
        None
    ));
    let result = check_candidate_runtime(
        &sp_state_machine::new_in_mem::<BlakeTwo256>(),
        sp_core::H256::zero(),
        &BTreeMap::new(),
        &code,
        None,
        true,
    );
    assert!(
        matches!(&result, Err(GuardFailure::Violation(reason))
        if reason.contains("私权自主注册")),
        "candidate with mandatory names must be rejected after anonymous occupancy: {result:?}"
    );
}

#[test]
fn complete_state_import_checks_root_rules_and_runtime_before_delegating() {
    // 保留生产拒绝原因，避免完整状态回归只剩 KnownBad 断言而无法定位规则。 / Retain the reason for production rejection to avoid the complete state regression testing leaving only KnownBad assertions and unable to locate the rules.
    struct GuardLogger;
    impl log::Log for GuardLogger {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.target() == "node-guard" && metadata.level() == log::Level::Error
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                eprintln!("{}", record.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: GuardLogger = GuardLogger;
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Error);
    use sc_consensus::{ImportedState, StateAction, StorageChanges};
    use sp_runtime::traits::Header as _;
    assert!(
        runtime::WASM_BINARY.is_some(),
        "完整状态回归必须内置本轮测试WASM"
    );
    let rt = tokio::runtime::Runtime::new().unwrap();
    let config = test_config(rt.handle().clone());
    let root = config.base_path.path().to_path_buf();
    let partial = {
        let _enter = rt.enter();
        node::service::testing::new_partial_for_test(&config).unwrap()
    };
    let identity =
        crate::guard::testing::TestGenesisIdentity::from_chain_spec(config.chain_spec.as_ref())
            .unwrap();
    let genesis =
        crate::guard::testing::TestGenesisIdentity::genesis_state(config.chain_spec.as_ref());
    let imports = Arc::new(AtomicUsize::new(0));
    let guard = NodeGuard::new_for_test(
        CountingImport {
            imports: imports.clone(),
        },
        partial.client.clone(),
        partial.backend.clone(),
        identity,
        genesis.clone(),
    );
    let guard = crate::constitution::guard::ConstitutionGuard::new(
        guard,
        partial.client.clone(),
        partial.backend.clone(),
        genesis,
    );
    let original = config
        .chain_spec
        .as_storage_builder()
        .build_storage()
        .unwrap();
    for case in ["fee", "runtime", "root", "valid"] {
        let mut storage = original.clone();
        match case {
            "fee" => {
                storage.top.insert(
                    crate::guard::runtime_policy::storage_key::max_rate(),
                    11u32.encode(),
                );
            }
            "runtime" => {
                storage
                    .top
                    .insert(sp_storage::well_known_keys::CODE.to_vec(), vec![0]);
            }
            "root" => {
                storage
                    .top
                    .insert(b"invalid-root-fixture".to_vec(), vec![1]);
            }
            _ => {}
        }
        let declared = if case == "root" {
            original.clone()
        } else {
            storage.clone()
        };
        let memory =
            crate::guard::GenesisState::from_storage(declared, runtime::VERSION.state_version());
        let mut params = import_params(1);
        params
            .header
            .set_parent_hash(partial.client.info().genesis_hash);
        params.header.set_state_root(memory.state_root);
        params.state_action = StateAction::ApplyChanges(StorageChanges::Import(ImportedState {
            block: params.post_hash(),
            state: sc_client_api::KeyValueStates::from([(
                Vec::new(),
                (storage.top.into_iter().collect::<Vec<_>>(), Vec::new()),
            )]),
        }));
        let result = rt.block_on(guard.import_block(params)).unwrap();
        if case == "valid" {
            assert_eq!(result, ImportResult::AlreadyInChain);
            assert_eq!(imports.load(Ordering::SeqCst), 1);
        } else {
            assert_eq!(result, ImportResult::KnownBad, "{case}");
            assert_eq!(imports.load(Ordering::SeqCst), 0, "{case}");
        }
        assert_eq!(partial.client.info().best_number, 0);
    }
    drop(guard);
    node::service::testing::stop_partial(partial, &rt);
    drop(config);
    std::fs::remove_dir_all(root).unwrap();
}

/// 复核真实v9状态的完整CID关系，不使用账户样本替代机构全表。
/// Check every institution and account in the authenticated v9 snapshot.
#[test]
#[ignore = "由塔塔控制台显式交付第1229块完整公开状态"]
fn names_layout_checks_full_finalized_cid_state() {
    use sc_service::ChainSpec as _;
    let snapshot: serde_json::Value = serde_json::from_slice(
        &std::fs::read(std::env::var_os("CITIZENCHAIN_FULL_SNAPSHOT").expect("完整状态")).unwrap(),
    )
    .unwrap();
    let bytes =
        |v: &serde_json::Value| hex::decode(v.as_str().unwrap().trim_start_matches("0x")).unwrap();
    let state: BTreeMap<Vec<u8>, Vec<u8>> = snapshot["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (bytes(&r[0]), bytes(&r[1])))
        .collect();
    assert!(state.len() > 500_000);
    let layout = RuntimeStorage::from_metadata(&bytes(&snapshot["metadata"]))
        .unwrap()
        .with_state(|k| Ok(state.get(k).cloned()))
        .unwrap();
    let spec = node::chain::ChainSpec::from_json_bytes(
        include_bytes!("../../../chains/citizenchain-cn.json").to_vec(),
    )
    .unwrap();
    let storage = spec.as_storage_builder().build_storage().unwrap();
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let version =
        sc_service::resolve_state_version_from_wasm::<_, sp_runtime::traits::BlakeTwo256>(
            &storage, &executor,
        )
        .unwrap();
    let frozen = crate::guard::GenesisState::new(storage, version).unwrap();
    let reference = crate::guard::cid_lifecycle::GenesisReference::from_frozen(&frozen).unwrap();
    let keys: Vec<_> = state
        .keys()
        .map(|k| layout.logical_key(k).unwrap())
        .collect();
    let error = std::cell::RefCell::new(None);
    let read = |key: &[u8]| match layout.read(key, |k| Ok(state.get(k).cloned())) {
        Ok(v) => v,
        Err(e) => {
            *error.borrow_mut() = Some(e);
            None
        }
    };
    assert_eq!(
        crate::guard::cid_lifecycle::check_full_state(&keys, read, &reference),
        Ok(())
    );
    assert!(error.into_inner().is_none());
    let completed:serde_json::Value=serde_json::from_slice(&std::fs::read(std::env::var_os("CITIZENCHAIN_NAME_STATE").expect("本轮Wasm完成状态")).unwrap()).unwrap();
    let final_state:BTreeMap<Vec<u8>,Vec<u8>>=completed["rows"].as_array().unwrap().iter().map(|r|(bytes(&r[0]),bytes(&r[1]))).collect();
    let final_layout=RuntimeStorage::from_metadata(&bytes(&completed["metadata"])).unwrap().with_state(|k|Ok(final_state.get(k).cloned())).unwrap();
    assert_eq!(final_layout.migration(),runtime::MigrationState::Complete);
    let final_keys:Vec<_>=final_state.keys().map(|k|final_layout.logical_key(k).unwrap()).collect();
    assert_eq!(crate::guard::cid_lifecycle::check_full_state(&final_keys,|k|final_layout.read(k,|p|Ok(final_state.get(p).cloned())).unwrap(),&reference),Ok(()));
    let mut orphan = state.clone();
    let table = nodedesktop::storage::prefix(b"PublicEntity", b"Institutions");
    let key = orphan
        .keys()
        .find(|k| k.starts_with(&table))
        .unwrap()
        .clone();
    orphan.remove(&key);
    assert!(
        crate::guard::cid_lifecycle::check_full_state(
            &keys,
            |k| layout.read(k, |p| Ok(orphan.get(p).cloned())).unwrap(),
            &reference
        )
        .is_err(),
        "真实孤立账户仍须拒绝"
    );
}

#[test]
#[ignore = "requires explicitly supplied WASM_FILE"]
fn candidate_citizenpay_single_payment_receipt() {
    use codec::DecodeAll;
    use sp_core::traits::{CallContext, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::{traits::{Dispatchable, Header as _}, BuildStorage};

    let wasm = std::fs::read(std::env::var_os("WASM_FILE").expect("candidate WASM_FILE"))
        .expect("candidate Wasm");
    let patch = genesis::chain::genesis_config::<runtime::RuntimeGenesisConfig>();
    let genesis: runtime::RuntimeGenesisConfig = serde_json::from_value(patch).unwrap();
    let mut state = sp_state_machine::BasicExternalities::new(genesis.build_storage().unwrap());
    let payer = sp_runtime::AccountId32::new([0x51; 32]);
    let recipient_cid = b"CN220-CTZN2-198805200-2026".as_slice();
    let payee = sp_runtime::AccountId32::new(
        genesis::accounts::derive_personal_pay_account(recipient_cid, genesis::core_const::CC58_FORMAT)
            .expect("personal CitizenPay account"),
    );
    let auth = [0x7cu8; 32];
    let amount = 100_000u128;
    let subject = (1u8, recipient_cid);
    let cid: identity::CidNumberBound = recipient_cid.to_vec().try_into().unwrap();
    let initial_wallet = sp_runtime::AccountId32::new([0x52; 32]);
    let anchor = 1_706_659_200_000u64;
    let payment_id = sp_io::hashing::blake2_256(&(b"citizenpay/v1", &payer, auth).encode());
    let key = [
        nodedesktop::storage::prefix(b"CitizenPay", b"Payments").as_slice(),
        &sp_io::hashing::blake2_128(&payment_id), &payment_id,
    ].concat();
    let receipt = state.execute_with(|| {
        runtime::System::set_block_number(2);
        runtime::Timestamp::set_timestamp(anchor);
        if let Some(wallet) = identity::AccountIdByCid::<runtime::Runtime>::get(&cid) {
            identity::CidByAccountId::<runtime::Runtime>::remove(wallet);
        }
        identity::CidRegistry::<runtime::Runtime>::insert(&cid, identity::CidRecord {
            registrar_cid_number: Default::default(), commitment: [0; 32],
            residence_province_code: Default::default(), residence_city_code: Default::default(),
            status: identity::CidRecordStatus::Active, registered_at: 1, revoked_at: None,
        });
        identity::AccountIdByCid::<runtime::Runtime>::insert(&cid, &initial_wallet);
        identity::CidByAccountId::<runtime::Runtime>::insert(&initial_wallet, &cid);
        runtime::Balances::force_set_balance(runtime::RuntimeOrigin::root(),
            sp_runtime::MultiAddress::Id(payer.clone()), 1_000_000).unwrap();
        let mut raw = vec![23, 0];
        raw.extend((&payer, &payee, subject, amount, auth, anchor + 1, Option::<u8>::None, Option::<u8>::None).encode());
        runtime::RuntimeCall::decode_all(&mut raw.as_slice()).unwrap()
            .dispatch(runtime::RuntimeOrigin::signed(payer.clone())).unwrap();
        sp_io::storage::get(&key).expect("single payment receipt").to_vec()
    });

    let version = sp_storage::StateVersion::V1;
    let backend: sp_state_machine::InMemoryBackend<sp_runtime::traits::BlakeTwo256> =
        (state.into_storages(), version).into();
    let fetcher = WrappedRuntimeCode(wasm.as_slice().into());
    let code = RuntimeCode { code_fetcher: &fetcher, heap_pages: None, hash: sp_io::hashing::blake2_256(&wasm).to_vec() };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let mut overlay = sp_state_machine::OverlayedChanges::default();
    let mut context = sp_state_machine::BasicExternalities::new_empty();
    let header = runtime::opaque::Header::new(3, Default::default(), Default::default(), Default::default(), Default::default());
    sp_state_machine::StateMachine::new(
        &backend, &mut overlay, &executor, "Core_initialize_block", &header.encode(),
        context.extensions(), &code, CallContext::Onchain { import: false },
    ).execute().expect("candidate initializes the next block");
    let changes = overlay.drain_storage_changes(&backend, version).unwrap();
    assert!(!changes.main_storage_changes.iter().any(|(changed, _)| changed == &key));
    let fee = genesis::core_const::calculate_onchain_fee(amount);
    assert_eq!(receipt, (&payer, &payee, amount, fee, 2u64, subject).encode());
    if let Some(path) = std::env::var_os("CITIZENPAY_TEST_RECEIPT") {
        std::fs::write(path, receipt).expect("export isolated Runtime payment receipt");
    }
    if let Some(path) = std::env::var_os("CITIZENPAY_TEST_METADATA") {
        let mut metadata_overlay = sp_state_machine::OverlayedChanges::default();
        let response = sp_state_machine::StateMachine::new(
            &backend, &mut metadata_overlay, &executor, "Metadata_metadata_at_version",
            &15u32.encode(), context.extensions(), &code, CallContext::Onchain { import: false },
        ).execute().expect("candidate Wasm returns Metadata V15");
        let wasm = Option::<Vec<u8>>::decode_all(&mut response.as_slice()).unwrap().unwrap();
        let native = runtime::Runtime::metadata_at_version(15).unwrap();
        assert_eq!(wasm, native.as_slice());
        std::fs::write(path, format!("0x{}\n", hex::encode(wasm))).expect("export candidate Wasm metadata");
    }
}

/// 隔离重放升级后首块，按父状态写入者与执行者各自的元数据核对守卫。
/// Check the first recovery block with separate writer and execution metadata.
#[test]
#[ignore = "requires the isolated finalized v14 recovery bundle"]
fn rescue_v14_transition() {
    use codec::{Decode, DecodeAll};
    use sc_service::ChainSpec as _;
    use sp_core::traits::{CodeExecutor as _, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::Header as _;
    let dir = std::path::PathBuf::from(std::env::var_os("RESCUE_BUNDLE").unwrap());
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    let spec = node::chain::ChainSpec::from_json_bytes(read("rescue.json")).unwrap();
    let substitutes = spec.code_substitutes();
    let wasm = &substitutes["1679"];
    assert_eq!(wasm, &read("artifact/runtime.compact.compressed.wasm"));
    let fetcher = WrappedRuntimeCode(wasm.as_slice().into());
    let code = RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_crypto_hashing::blake2_256(wasm).to_vec(),
    };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let (result, _) = executor.call(
        &mut sp_state_machine::BasicExternalities::new_empty(),
        &code, "Metadata_metadata", &[], sp_core::traits::CallContext::Onchain { import: false },
    );
    let metadata = sp_core::OpaqueMetadata::decode_all(&mut result.unwrap().as_slice()).unwrap();
    let snapshot: serde_json::Value = serde_json::from_slice(&read("state.json")).unwrap();
    let bytes = |x: &serde_json::Value| hex::decode(x.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap();
    let mut state: BTreeMap<_, _> = snapshot["rows"].as_array().unwrap().iter()
        .map(|row| (bytes(&row[0]), bytes(&row[1]))).collect();
    let delta = BTreeMap::<Vec<u8>, Option<Vec<u8>>>::decode_all(&mut read("delta.scale").as_slice()).unwrap();
    let sealed = runtime::opaque::Header::decode_all(&mut read("sealed.bin").as_slice()).unwrap();
    assert_eq!(*sealed.number(), 1680);
    assert_eq!(sealed.parent_hash().as_bytes(), bytes(&snapshot["at"]));
    let raw = read("block.bin");
    let mut input = raw.as_slice();
    let header = runtime::opaque::Header::decode(&mut input).unwrap();
    assert_eq!(header.state_root(), sealed.state_root());
    let body = Vec::<sp_runtime::OpaqueExtrinsic>::decode_all(&mut input).unwrap();
    let parent = |key: &[u8]| Ok(state.get(key).cloned());
    let post = |key: &[u8]| Ok(delta.get(key).cloned().unwrap_or_else(|| state.get(key).cloned()));
    let before = RuntimeStorage::from_metadata(&read("parent.meta")).unwrap().with_state(parent).unwrap();
    let after = RuntimeStorage::from_metadata(metadata.as_slice()).unwrap().with_state(post).unwrap();
    let reference = crate::constitution::guard::ConstitutionGuard::<CountingImport>::build_reference(Ok(
        Arc::new(GenesisState::new(spec.as_storage_builder().build_storage().unwrap(), sp_storage::StateVersion::V0).unwrap()),
    )).unwrap();
    let version = nodedesktop::storage::prefix(b"Address", b":__STORAGE_VERSION__:").to_vec();
    let retired = nodedesktop::storage::prefix(b"RuntimeMigrations", b"AddressRetired").to_vec();
    assert_eq!(state.get(&version).unwrap(), &[0, 0]);
    assert_eq!(delta.get(&version), Some(&None));
    for invalid in [
        BTreeMap::from([(version.clone(), None)]),
        BTreeMap::from([(retired.clone(), Some(vec![1]))]),
        BTreeMap::from([(retired.clone(), Some(vec![1])), (version.clone(), Some(vec![0, 0]))]),
        BTreeMap::from([([version.clone(), vec![0]].concat(), None)]),
    ] {
        assert!(before.transition_changes(&after, &invalid, parent).is_err());
    }
    for table in [b"CurrentGrandpaKeys".as_slice(), b"GrandpaKeyOwnerByKey", b":__STORAGE_VERSION__:"] {
        let prefix = nodedesktop::storage::prefix(b"GrandpaKey", table);
        let mut count = 0;
        for key in state.keys().filter(|k| k.starts_with(&prefix)) {
            let target = after.key(&before.logical_key(key).unwrap(), true);
            assert_eq!(delta.get(key), Some(&None));
            let value = delta[&target].as_ref().unwrap();
            let mut pair = BTreeMap::from([(key.clone(), None), (target.clone(), Some(value.clone()))]);
            before.transition_changes(&after, &pair, parent).unwrap();
            pair.get_mut(&target).unwrap().as_mut().unwrap()[0] ^= 1;
            assert!(before.transition_changes(&after, &pair, parent).is_err());
            count += 1;
        }
        assert_eq!(count, if table == b":__STORAGE_VERSION__:" { 1 } else { 44 });
    }
    crate::constitution::guard::check_transition(&reference, &before, &after, &delta, parent).unwrap();
    let logical = before.transition_changes(&after, &delta, parent).unwrap();
    let read_post = |key: &[u8]| after.read(key, post).unwrap();
    crate::guard::runtime_policy::check_transition(&logical, read_post).unwrap();
    crate::guard::runtime_policy::check_block(&body, read_post, metadata.as_slice()).unwrap();
    assert!(!delta.contains_key(sp_storage::well_known_keys::CODE));
    let frozen = GenesisState::new(spec.as_storage_builder().build_storage().unwrap(), sp_storage::StateVersion::V0).unwrap();
    let cid = crate::guard::cid_lifecycle::GenesisReference::from_frozen(&frozen).unwrap();
    let read_parent = |key: &[u8]| before.read(key, parent).unwrap();
    crate::guard::genesis_pallet::check_transition(&logical, &read_parent, &read_post).unwrap();
    crate::guard::cid_lifecycle::check_transition(1680, &logical, read_parent, read_post, &cid).unwrap();

    // 重新执行到 finalize 前，核对发行和余额变化。 / Replay before finalization to verify issuance and balances.
    let mut mem = sp_state_machine::new_in_mem::<sp_runtime::traits::BlakeTwo256>();
    mem.insert([(None, state.iter().map(|(k,v)| (k.clone(), Some(v.clone()))).collect::<Vec<_>>())], sp_storage::StateVersion::V0);
    assert_eq!(mem.root().as_bytes(), bytes(&snapshot["header"]["stateRoot"]));
    let mut overlay = sp_state_machine::OverlayedChanges::default();
    let mut invoke = |method: &str, data: &[u8]| {
        let mut context = sp_state_machine::BasicExternalities::new_empty();
        let result = sp_state_machine::StateMachine::new(
            &mem, &mut overlay, &executor, method, data, context.extensions(), &code,
            sp_core::traits::CallContext::Onchain { import: false },
        ).execute().unwrap();
        result
    };
    let digest = sp_runtime::Digest { logs: header.digest().logs.iter()
        .filter(|x| matches!(x,sp_runtime::DigestItem::PreRuntime(..))).cloned().collect() };
    let start = runtime::opaque::Header::new(1680, Default::default(), Default::default(), *header.parent_hash(), digest);
    invoke("Core_initialize_block", &start.encode());
    for xt in &body {
        let result = invoke("BlockBuilder_apply_extrinsic", &xt.encode());
        assert_eq!(sp_runtime::ApplyExtrinsicResult::decode_all(&mut result.as_slice()).unwrap(), Ok(Ok(())));
    }
    let changes = overlay.drain_storage_changes(&mem, sp_storage::StateVersion::V0).unwrap();
    let pre = changes.main_storage_changes.into_iter().collect::<BTreeMap<_,_>>();
    let raw_pre = |key: &[u8]| Ok(pre.get(key).cloned().unwrap_or_else(||state.get(key).cloned()));
    let pre_layout = RuntimeStorage::from_metadata(metadata.as_slice()).unwrap().with_state(raw_pre).unwrap();
    let pre_delta = before.transition_changes(&pre_layout, &pre, parent).unwrap();
    let read_pre = |key: &[u8]| pre_layout.read(key, raw_pre).unwrap();
    let mut plan = FinalizeIssuancePlan::default();
    fullnode_issuance::check_transition(1680, fullnode_issuance::author_from_header(&header),
        read_parent, read_pre, read_post, &mut plan).unwrap();
    citizen_issuance::check_transition(&logical, &read_parent, &read_pre, &read_post, &mut plan).unwrap();
    provincialbank_interest::check_transition(1680, &pre_delta, &logical,
        &read_parent, &read_pre, &read_post, &mut plan).unwrap();
    verify_finalize_issuance(&read_pre, &read_post, &plan).unwrap();
    for (key, value) in delta {
        if let Some(value) = value { state.insert(key, value); } else { state.remove(&key); }
    }
    let keys = state.keys().map(|key| after.logical_key(key).unwrap()).collect::<Vec<_>>();
    let read_final = |key: &[u8]| after.read(key, |k| Ok(state.get(k).cloned())).unwrap();
    cid_lifecycle::check_full_state(&keys, read_final, &cid).unwrap();
    crate::constitution::guard::check_imported_constitution(&reference, &after, sealed.hash(), &state).unwrap();
}

#[test]
fn manage_storage_migration_checks_both_key_indices_at_the_same_height() {
    let before = RuntimeStorage::from_metadata(&metadata_with_pallet_name("Manage", "manage")).unwrap();
    let after = RuntimeStorage::from_metadata(runtime::Runtime::metadata_at_version(16).unwrap().as_slice()).unwrap();
    let cid = b"test-bank".to_vec().encode();
    let public = [7u8; 32].encode();
    let mut state = BTreeMap::new();
    let mut changes = BTreeMap::new();
    for (name, key, value) in [
        (b"CurrentGrandpaKeys".as_slice(), &cid, &public),
        (b"GrandpaKeyOwnerByKey".as_slice(), &public, &cid),
    ] {
        let source = nodedesktop::storage::blake2_map(b"manage", name, key).to_vec();
        let target = nodedesktop::storage::blake2_map(b"Manage", name, key).to_vec();
        state.insert(source.clone(), value.clone());
        changes.insert(source, None);
        changes.insert(target, Some(value.clone()));
    }
    let parent = |key: &[u8]| Ok(state.get(key).cloned());
    assert!(before.transition_changes(&after, &changes, parent).unwrap().is_empty());
    let reverse = nodedesktop::storage::blake2_map(b"Manage", b"GrandpaKeyOwnerByKey", &public).to_vec();
    changes.insert(reverse, Some(vec![0]));
    assert!(before.transition_changes(&after, &changes, parent).is_err());
}

#[test]
fn runtime_real_genesis_version_and_metadata_match_the_guarded_executor() {
    use sp_core::traits::RuntimeCode;
    use sc_executor::RuntimeVersionOf;
    let spec: serde_json::Value = serde_json::from_str(include_str!("../../../chains/citizenchain-cn.json")).unwrap();
    let encoded = spec["genesis"]["runtimeGenesis"]["code"].as_str().unwrap();
    let wasm = hex::decode(encoded.trim_start_matches("0x")).unwrap();
    use std::sync::atomic::{AtomicUsize, Ordering};
    use sp_core::traits::FetchRuntimeCode;
    struct Code(Vec<u8>, AtomicUsize);
    impl FetchRuntimeCode for Code {
        fn fetch_runtime_code(&self) -> Option<std::borrow::Cow<'_,[u8]>> {
            self.1.fetch_add(1,Ordering::SeqCst); Some(self.0.as_slice().into())
        }
    }
    let fetcher = Code(wasm.clone(), AtomicUsize::new(0));
    let code = RuntimeCode { code_fetcher: &fetcher, heap_pages: None, hash: sp_io::hashing::blake2_256(&wasm).to_vec() };
    use sp_core::traits::{CallContext, CodeExecutor};
    let raw = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let guarded = nodeclient::types::Executor::new(sc_executor::WasmExecutor::builder()
        .with_runtime_cache_size(1).build());
    let mut ext = sp_state_machine::BasicExternalities::new_empty();
    let start = std::time::Instant::now();
    let expected = raw.runtime_version(&mut ext, &code).unwrap();
    eprintln!("Legacy version query elapsed {:?}", start.elapsed());
    let expected_metadata = raw.call(&mut ext, &code, "Metadata_metadata", &[], CallContext::Offchain).0.unwrap();
    let start = std::time::Instant::now();
    for _ in 0..100 { assert_eq!(guarded.runtime_version(&mut ext, &code).unwrap(), expected); }
    eprintln!("Guarded 100 version queries elapsed {:?}", start.elapsed());
    assert_eq!(guarded.call(&mut ext, &code, "Metadata_metadata", &[], CallContext::Offchain).0.unwrap(), expected_metadata);
    // 内层缓存只有一个槽。模拟另一个历史代码标识占用该槽后，再查原元数据不能触发重新准备。
    let historical = RuntimeCode { hash: vec![0x77;32], ..code.clone() };
    assert!(guarded.call(&mut ext, &historical, "Core_version", &[], CallContext::Offchain).0.is_ok());
    let prepared_reads = fetcher.1.load(Ordering::SeqCst);
    for _ in 0..100 {
        assert_eq!(guarded.call(&mut ext, &code, "Metadata_metadata", &[], CallContext::Offchain).0.unwrap(), expected_metadata);
    }
    assert_eq!(fetcher.1.load(Ordering::SeqCst), prepared_reads);
    eprintln!("100 repeated metadata queries after inner-cache eviction: 0 new code reads");
    let unsupported = 999u32.encode();
    assert_eq!(guarded.call(&mut ext, &code, "Metadata_metadata_at_version", &unsupported, CallContext::Offchain).0.unwrap(), vec![0]);
    assert!(guarded.call(&mut ext, &historical, "Core_version", &[], CallContext::Offchain).0.is_ok());
    let reads = fetcher.1.load(Ordering::SeqCst);
    for _ in 0..100 {
        assert_eq!(guarded.call(&mut ext, &code, "Metadata_metadata_at_version", &unsupported, CallContext::Offchain).0.unwrap(), vec![0]);
    }
    assert_eq!(fetcher.1.load(Ordering::SeqCst), reads);
    eprintln!("100 unsupported-version queries after eviction: 0 new code reads");

}

#[test]
fn runtime_failed_preparation_is_shared_by_concurrent_queries_and_code_changes_retry() {
    use sp_core::traits::{CallContext, CodeExecutor, FetchRuntimeCode, RuntimeCode};
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    struct Invalid(AtomicUsize);
    impl FetchRuntimeCode for Invalid {
        fn fetch_runtime_code(&self) -> Option<std::borrow::Cow<'_, [u8]>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Some(std::borrow::Cow::Borrowed(b"invalid wasm"))
        }
    }
    let source = Invalid(AtomicUsize::new(0));
    let executor = Arc::new(nodeclient::types::Executor::new(Default::default()));
    let gate = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        let jobs = (0..8).map(|_| scope.spawn(|| {
            let clone = executor.as_ref().clone();
            gate.wait();
            let code = RuntimeCode { code_fetcher: &source, heap_pages: None, hash: vec![1; 32] };
            let mut ext = sp_state_machine::BasicExternalities::new_empty();
            let (result, native) = clone.call(&mut ext, &code, "Metadata_metadata", &[], CallContext::Offchain);
            assert!(!native);
            result.unwrap_err().to_string()
        })).collect::<Vec<_>>();
        let results = jobs.into_iter().map(|j|j.join().unwrap()).collect::<Vec<_>>();
        assert!(results.windows(2).all(|w|w[0]==w[1]));
    });
    // 同一份失败代码只读取和准备一次。改变 Runtime 后不沿用旧错误。
    assert_eq!(source.0.load(Ordering::SeqCst), 1);
    let mut ext = sp_state_machine::BasicExternalities::new_empty();
    let code = RuntimeCode { code_fetcher: &source, heap_pages: None, hash: vec![2; 32] };
    assert!(executor.call(&mut ext, &code, "Metadata_metadata", &[], CallContext::Offchain).0.is_err());
    assert_eq!(source.0.load(Ordering::SeqCst), 2);
    let code = RuntimeCode { heap_pages: Some(64), ..code };
    assert!(executor.call(&mut ext, &code, "Metadata_metadata", &[], CallContext::Offchain).0.is_err());
    assert_eq!(source.0.load(Ordering::SeqCst), 3);
}

#[test]
fn runtime_version_queries_do_not_compile_a_module_with_embedded_version() {
    use codec::{DecodeAll, Encode};
    use sp_core::traits::{CallContext, CodeExecutor, FetchRuntimeCode, RuntimeCode};
    use sc_executor::RuntimeVersionOf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    fn leb(mut n: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        loop { let b = (n & 127) as u8; n >>= 7; bytes.push(b | if n == 0 { 0 } else { 128 }); if n == 0 { return bytes; } }
    }
    fn section(wasm: &mut Vec<u8>, name: &str, content: &[u8]) {
        let mut body=leb(name.len()); body.extend(name.as_bytes()); body.extend(content);
        wasm.push(0); wasm.extend(leb(body.len())); wasm.extend(body);
    }
    struct Code(Vec<u8>, AtomicUsize);
    impl FetchRuntimeCode for Code {
        fn fetch_runtime_code(&self) -> Option<std::borrow::Cow<'_,[u8]>> {
            self.1.fetch_add(1, Ordering::SeqCst); Some(self.0.as_slice().into())
        }
    }
    let mut expected=runtime::VERSION.clone();
    let apis=expected.apis.clone(); expected.apis=Default::default();
    let mut wasm=b"\0asm\x01\0\0\0".to_vec();
    // 版本段完整，但导入本机不存在的函数。完整实例化必定失败，静态版本读取仍应成功。
    wasm.extend([1, 4, 1, 0x60, 0, 0]);
    wasm.extend([2, 15, 1, 3, b'e', b'n', b'v', 7, b'm', b'i', b's', b's', b'i', b'n', b'g', 0, 0]);
    section(&mut wasm,"runtime_version",&expected.encode());
    section(&mut wasm,"runtime_apis",&apis.iter().flat_map(|(id,version)|[id.as_slice(),version.to_le_bytes().as_slice()].concat()).collect::<Vec<_>>());
    expected.apis=apis;
    let source=Code(wasm,AtomicUsize::new(0));
    let code=RuntimeCode {code_fetcher:&source,hash:vec![3;32],heap_pages:None};
    let executor=nodeclient::types::Executor::new(Default::default());
    for _ in 0..100 {
        let mut ext=sp_state_machine::BasicExternalities::new_empty();
        assert_eq!(executor.runtime_version(&mut ext,&code).unwrap(),expected);
    }
    assert_eq!(source.1.load(Ordering::SeqCst),1);
    let mut original_error = None;
    for _ in 0..100 {
        let mut ext=sp_state_machine::BasicExternalities::new_empty();
        let clone=executor.clone();
        let error=clone.call(&mut ext,&code,"Metadata_metadata",&[],CallContext::Offchain).0.unwrap_err().to_string();
        if let Some(first)=&original_error { assert_eq!(first,&error); } else { original_error=Some(error); }
    }
    assert_eq!(source.1.load(Ordering::SeqCst),2,"真正的模块准备失败只能尝试一次");
    // 缺失导入必须继续阻止实际执行。版本查询不应为读取静态版本而触发编译。
    let mut ext=sp_state_machine::BasicExternalities::new_empty();
    let raw=sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    assert!(raw.runtime_version(&mut ext,&code).is_err());
    assert!(sc_executor::RuntimeVersion::decode_all(&mut expected.encode().as_slice()).is_ok());
}
