//! 验证服务RPC错误链、映射审计及阶段失败反馈。 / Verification service RPC error chain, mapping audit and stage failure feedback.

use super::*;
use codec::Decode;
use frame_metadata::RuntimeMetadataPrefixed;
use sp_core::Pair as _;

use crate::service::ethereum_rpc_available;

use crate::service::rpc_stage_error;

use crate::service::mining_ready_transactions;

use runtime;

/// 每个用例独占临时审计目录，不读取或写入正式节点数据。 / Each use case monopolizes the temporary audit directory and does not read or write the official node data.
struct MappingAuditDirectory(std::path::PathBuf);

impl MappingAuditDirectory {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "gmb-mapping-audit-node-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn records(&self) -> Vec<serde_json::Value> {
        std::fs::read_to_string(self.0.join("security-audit.log"))
            .unwrap()
            .lines()
            .map(|line| {
                let (prefix, status) = line.split_once("\tstatus=").unwrap();
                assert!(prefix.ends_with("\taction=evm_mapping"));
                serde_json::from_str(status).unwrap()
            })
            .collect()
    }
}

impl Drop for MappingAuditDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn rpc_stage_preserves_original_error_chain() {
    let original = std::io::Error::other("固定上游错误(4003)");
    let error = rpc_stage_error("Ethereum客户端初始化", original);
    assert_eq!(
        error.to_string(),
        "Ethereum客户端初始化: 固定上游错误(4003)"
    );
    assert_eq!(error.source().unwrap().to_string(), "固定上游错误(4003)");
}

#[test]
fn rejected_upgrade_pool_removal_preserves_dependents_and_other_senders() {
    use sc_transaction_pool_api::{TransactionPool, TransactionSource, InPoolTransaction};
    use sp_api::Core as _;
    use sp_blockchain::HeaderBackend as _;
    use sp_runtime::traits::{BlakeTwo256, Hash as _};
    use sp_core::crypto::{Cc58Codec, Cc58AddressFormat};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut config = super::p2p_bad_block_tests::test_config("upgrade-pool", rt.handle().clone());
    let mut patch = genesis::config::genesis_config::<runtime::RuntimeGenesisConfig>();
    for seed in ["//Alice", "//Bob"] {
        let account = runtime::AccountId::from(sp_core::sr25519::Pair::from_string(seed, None).unwrap().public());
        let address = account.to_cc58check_with_version(Cc58AddressFormat::custom(primitives::core_const::CC58_FORMAT));
        patch["balances"]["balances"].as_array_mut().unwrap().push(serde_json::json!([address, 1_000_000_000_000u128]));
    }
    config.chain_spec = Box::new(crate::chain::ChainSpec::builder(runtime::WASM_BINARY.expect("显式测试WASM"), Default::default())
        .with_name("upgrade-pool").with_id("upgrade-pool").with_chain_type(sc_chain_spec::ChainType::Development)
        .with_genesis_config_patch(patch).build());
    let partial = { let _entered = rt.enter(); crate::service::testing::new_partial_for_test(&config).unwrap() };
    let at = partial.client.info().best_hash;
    let version = partial.client.runtime_api().version(at).unwrap();
    let signed = |seed, nonce, remark| -> sp_runtime::OpaqueExtrinsic {
        chain_signing::build_signed_extrinsic_with_pair(
            runtime::RuntimeCall::System(runtime::SystemCall::remark { remark }), at, nonce,
            version.spec_version, version.transaction_version, &sp_core::sr25519::Pair::from_string(seed, None).unwrap(),
        ).into()
    };
    // 交易池测试使用公开合成账户；守卫归因测试另行约束只交付非法WASM的哈希。 / Use public test keys here; guard tests constrain invalidation to attributed WASM hashes.
    let bad = signed("//Alice", 0, b"synthetic-rejected-upgrade".to_vec());
    let dependent = signed("//Alice", 1, b"valid-dependent".to_vec());
    let ordinary = signed("//Bob", 0, b"valid-independent".to_vec());
    let hash = |xt: &sp_runtime::OpaqueExtrinsic| BlakeTwo256::hash(&xt.encode());
    let bad_hash = hash(&bad);
    let dependent_hash = hash(&dependent);
    let ordinary_hash = hash(&ordinary);
    rt.block_on(async {
        partial.transaction_pool.submit_one(at, TransactionSource::External, bad.clone()).await.unwrap();
        partial.transaction_pool.submit_one(at, TransactionSource::External, dependent).await.unwrap();
        partial.transaction_pool.submit_one(at, TransactionSource::External, ordinary).await.unwrap();
        assert_eq!(partial.transaction_pool.status().ready, 3);
        assert_eq!(invalidate_upgrade(&*partial.transaction_pool, at, bad_hash).await.unwrap(), 1);
        assert!(partial.transaction_pool.ready().all(|tx| *tx.hash() != bad_hash));
        assert!(partial.transaction_pool.ready().any(|tx| *tx.hash() == ordinary_hash));
        assert!(partial.transaction_pool.futures().iter().any(|tx| *tx.hash() == dependent_hash));
        assert!(partial.transaction_pool.submit_one(at, TransactionSource::External, bad).await.is_err(), "责任哈希必须禁入");
    });
    crate::service::testing::stop_partial(partial, &rt);
}

#[tokio::test]
async fn local_mining_does_not_count_known_bad_as_success() {
    use sc_consensus::{BlockImport, BlockImportParams, BlockCheckParams, ImportResult};
    use sp_runtime::traits::Header as _;
    struct Import(bool);
    #[jsonrpsee::core::async_trait]
    impl BlockImport<Block> for Import {
        type Error = sp_consensus::Error;
        async fn check_block(&self, _: BlockCheckParams<Block>) -> Result<ImportResult, Self::Error> { Ok(ImportResult::AlreadyInChain) }
        async fn import_block(&self, _: BlockImportParams<Block>) -> Result<ImportResult, Self::Error> {
            Ok(if self.0 { ImportResult::KnownBad } else { ImportResult::AlreadyInChain })
        }
    }
    let params = || BlockImportParams::new(sp_consensus::BlockOrigin::Own,
        runtime::opaque::Header::new(1, Default::default(), Default::default(), Default::default(), Default::default()));
    assert!(MiningImport(Import(true)).import_block(params()).await.is_err());
    assert_eq!(MiningImport(Import(false)).import_block(params()).await.unwrap(), ImportResult::AlreadyInChain);
}

#[test]
fn ethereum_rpc_requires_runtime_revive_after_genesis() {
    let metadata: Vec<u8> = runtime::Runtime::metadata().into();
    assert_eq!(ethereum_rpc_available(&metadata, 0), Ok(true));
    assert_eq!(ethereum_rpc_available(&metadata, 1), Ok(true));

    let mut input = metadata.as_slice();
    let mut old = RuntimeMetadataPrefixed::decode(&mut input).expect("metadata decodes");
    assert!(input.is_empty());
    match &mut old.1 {
        RuntimeMetadata::V14(value) => value.pallets.retain(|pallet| pallet.name != "Revive"),
        RuntimeMetadata::V15(value) => value.pallets.retain(|pallet| pallet.name != "Revive"),
        RuntimeMetadata::V16(value) => value.pallets.retain(|pallet| pallet.name != "Revive"),
        _ => panic!("unsupported metadata version"),
    }
    let old_metadata = old.encode();
    assert_eq!(ethereum_rpc_available(&old_metadata, 0), Ok(false));
    assert!(ethereum_rpc_available(&old_metadata, 1).is_err());
    assert!(ethereum_rpc_available(&[0, 1, 2], 0).is_err());

    let mut trailing = metadata;
    trailing.push(0);
    assert!(ethereum_rpc_available(&trailing, 0).is_err());
}

#[test]
fn mining_ready_transactions_keeps_nonempty_pool_when_not_major_syncing() {
    // peer 状态不再是参数：没有 peer 不能抹掉交易池中的有效交易。 / Peer status is no longer a parameter: valid transactions in the trading pool cannot be erased without peer.
    assert_eq!(mining_ready_transactions(3, false), 3);
}

#[test]
fn mining_ready_transactions_keeps_empty_pool_blocked() {
    assert_eq!(mining_ready_transactions(0, false), 0);
}

#[test]
fn mining_ready_transactions_blocks_during_major_sync() {
    assert_eq!(mining_ready_transactions(3, true), 0);
}

#[test]
fn mapping_backfill_requires_a_valid_completion_marker() {
    assert_eq!(mapping_cursor(None, Some(vec![1])).unwrap(), None);
    assert_eq!(
        mapping_cursor(Some(vec![1, 0]), None).unwrap(),
        Some(vec![1, 0])
    );
    for (cursor, marker) in [
        (None, None),
        (None, Some(vec![0])),
        (None, Some(vec![2])),
        (None, Some(vec![1, 0])),
        (Some(vec![]), None),
        (Some(vec![1, 0]), Some(vec![1])),
    ] {
        assert!(mapping_cursor(cursor, marker).is_err());
    }
}

#[test]
fn mapping_backfill_waits_for_sync_finality_and_ordinary_transactions() {
    assert!(mapping_idle(false, true, 0, 0));
    assert!(!mapping_idle(true, true, 0, 0));
    assert!(!mapping_idle(false, false, 0, 0));
    assert!(!mapping_idle(false, true, 1, 0));
    assert!(!mapping_idle(false, true, 0, 1));
    // 原有挖矿门控仍禁止空池构造区块。 / The original mining gate control still prohibits the construction of empty pools.
    assert_eq!(mining_ready_transactions(0, false), 0);
}

#[test]
fn mapping_backfill_stops_on_a_stuck_cursor_and_finishes_only_at_completion() {
    assert!(mapping_progressed(&[1, 0], Some(vec![1, 0])).is_err());
    assert!(!mapping_progressed(&[1, 0], Some(vec![1, 1])).unwrap());
    assert!(mapping_progressed(&[1, 0], None).unwrap());
}

#[test]
fn mapping_backfill_requires_success_of_its_exact_extrinsic() {
    let metadata = runtime::Runtime::metadata_at_version(16).unwrap();
    let succeeded = |bytes: &[u8], index| {
        nodeguard::guard::runtime_policy::extrinsic_succeeded(bytes, metadata.as_slice(), index)
    };
    let record = frame_system::EventRecord::<runtime::RuntimeEvent, runtime::Hash> {
        phase: frame_system::Phase::ApplyExtrinsic(1),
        event: runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicSuccess {
            dispatch_info: Default::default(),
        }),
        topics: vec![],
    };
    let mut bytes = vec![record].encode();
    assert!(succeeded(&bytes, 1).is_ok());
    assert!(succeeded(&bytes, 2).is_err());
    bytes.push(0);
    assert!(succeeded(&bytes, 1).is_err());
    assert!(succeeded(&[0], 1).is_err());
    assert!(succeeded(&[255], 1).is_err());
}

#[test]
fn mapping_backfill_remarks_bind_to_the_exact_cursor() {
    let runtime::RuntimeCall::System(frame_system::Call::remark { remark }) =
        mapping_remark(&[1, 0])
    else {
        panic!("维护只能构造既有System.remark");
    };
    assert_eq!(&remark[..20], b"evm-account-mapping:");
    assert_eq!(&remark[20..], &blake2_256(&[1, 0]));
    assert_ne!(
        mapping_remark(&[1, 0]).encode(),
        mapping_remark(&[1, 1]).encode()
    );
}

#[tokio::test]
async fn mapping_backfill_waits_for_finality_instead_of_inclusion() {
    use sc_transaction_pool_api::TransactionStatus;
    let hash = runtime::Hash::repeat_byte(7);
    let stream = futures::stream::iter([
        TransactionStatus::Ready,
        TransactionStatus::Broadcast(vec![]),
        TransactionStatus::InBlock((hash, 1)),
        TransactionStatus::Finalized((hash, 1)),
    ]);
    let directory = MappingAuditDirectory::new();
    let mut audit = MappingAudit::new(directory.0.clone());
    audit.tx = Some(format!("{hash:?}"));
    audit.step("waiting_finality", serde_json::json!({}));
    assert_eq!(
        mapping_finalized(Box::pin(stream), &mut audit)
            .await
            .unwrap(),
        (hash, 1)
    );
    let records = directory.records();
    let statuses = records
        .iter()
        .filter(|r| r["phase"] == "transaction_status")
        .collect::<Vec<_>>();
    assert_eq!(statuses.len(), 4);
    assert_eq!(statuses[0]["lastStatus"], "Ready");
    assert!(statuses[2]["lastStatus"]
        .as_str()
        .unwrap()
        .starts_with("InBlock("));
    assert!(statuses[3]["lastStatus"]
        .as_str()
        .unwrap()
        .starts_with("Finalized("));
    assert!(statuses
        .iter()
        .all(|r| r["at"] == "waiting_finality" && r["tx"] == format!("{hash:?}")));
    assert!(!records.iter().any(|r| r["phase"] == "complete"));
}

#[tokio::test]
async fn mapping_backfill_retracted_transaction_waits_for_its_canonical_finality() {
    use sc_transaction_pool_api::TransactionStatus;
    let old = runtime::Hash::repeat_byte(7);
    let canonical = runtime::Hash::repeat_byte(8);
    let tx = format!("{:?}", runtime::Hash::repeat_byte(9));
    let directory = MappingAuditDirectory::new();
    let mut audit = MappingAudit::new(directory.0.clone());
    audit.tx = Some(tx.clone());
    audit.step("waiting_finality", serde_json::json!({}));
    let stream = futures::stream::iter([
        TransactionStatus::Ready,
        TransactionStatus::InBlock((old, 1)),
        TransactionStatus::Retracted(old),
        TransactionStatus::Future,
        TransactionStatus::Ready,
        TransactionStatus::InBlock((canonical, 2)),
        TransactionStatus::Finalized((canonical, 2)),
    ]);
    assert_eq!(
        mapping_finalized(Box::pin(stream), &mut audit)
            .await
            .unwrap(),
        (canonical, 2),
        "只能返回同一交易在规范块中的最终位置"
    );
    let records = directory.records();
    let statuses = records
        .iter()
        .filter(|r| r["phase"] == "transaction_status")
        .collect::<Vec<_>>();
    assert_eq!(statuses.len(), 7);
    assert!(statuses[2]["lastStatus"]
        .as_str()
        .unwrap()
        .starts_with("Retracted("));
    assert!(statuses[6]["lastStatus"]
        .as_str()
        .unwrap()
        .starts_with("Finalized("));
    assert!(statuses
        .iter()
        .all(|r| r["tx"] == tx && r["at"] == "waiting_finality"));
    assert!(!records
        .iter()
        .any(|r| r["phase"] == "submitting" || r["phase"] == "failed" || r["phase"] == "complete"));
}

#[tokio::test]
async fn mapping_backfill_repeated_retractions_keep_the_same_pending_wait() {
    use futures::StreamExt;
    use sc_transaction_pool_api::TransactionStatus;
    let old = runtime::Hash::repeat_byte(7);
    let next = runtime::Hash::repeat_byte(8);
    let directory = MappingAuditDirectory::new();
    let base = directory.0.clone();
    let pending = async move {
        let mut audit = MappingAudit::new(base);
        audit.tx = Some(format!("{:?}", runtime::Hash::repeat_byte(9)));
        audit.step("waiting_finality", serde_json::json!({}));
        let stream = futures::stream::iter([
            TransactionStatus::InBlock((old, 1)),
            TransactionStatus::Retracted(old),
            TransactionStatus::Ready,
            TransactionStatus::InBlock((next, 1)),
            TransactionStatus::Retracted(next),
        ])
        .chain(futures::stream::pending());
        mapping_finalized(Box::pin(stream), &mut audit).await
    };
    // 同一次外层等待预算仍可取消 Future；撤块不能自行完成、退出或开启新等待。 / The same outer waiting budget can still cancel Future; the withdrawal cannot be completed, exited or started by itself.
    assert!(tokio::time::timeout(Duration::from_millis(10), pending)
        .await
        .is_err());
    let records = directory.records();
    assert_eq!(
        records
            .iter()
            .filter(|r| r["phase"] == "transaction_status")
            .count(),
        5
    );
    assert_eq!(records.last().unwrap()["phase"], "cancelled");
    assert!(records.last().unwrap()["lastStatus"]
        .as_str()
        .unwrap()
        .starts_with("Retracted("));
    assert!(!records
        .iter()
        .any(|r| r["phase"] == "submitting" || r["phase"] == "failed" || r["phase"] == "complete"));
}

#[tokio::test]
async fn mapping_backfill_stops_on_terminal_rejection_or_unknown_result() {
    use sc_transaction_pool_api::TransactionStatus;
    let hash = runtime::Hash::repeat_byte(7);
    for event in [
        TransactionStatus::Usurped(hash),
        TransactionStatus::Dropped,
        TransactionStatus::Invalid,
        TransactionStatus::FinalityTimeout(hash),
    ] {
        let directory = MappingAuditDirectory::new();
        let mut audit = MappingAudit::new(directory.0.clone());
        audit.step("waiting_finality", serde_json::json!({}));
        let expected = format!("{event:?}");
        let stream = futures::stream::iter([
            TransactionStatus::InBlock((hash, 1)),
            TransactionStatus::Retracted(hash),
            event,
        ]);
        let result = mapping_finalized(Box::pin(stream), &mut audit).await;
        assert!(result.is_err());
        audit.finish(&result.map(|_| ()));
        drop(audit);
        let records = directory.records();
        let last = records.last().unwrap();
        assert_eq!(last["phase"], "failed");
        assert_eq!(last["at"], "waiting_finality");
        assert_eq!(last["lastStatus"], expected);
        assert!(last["details"]["reason"]
            .as_str()
            .unwrap()
            .contains(&expected));
        assert!(!records
            .iter()
            .any(|r| r["phase"] == "cancelled" || r["phase"] == "complete"));
    }
    for events in [vec![], vec![TransactionStatus::Retracted(hash)]] {
        let directory = MappingAuditDirectory::new();
        let mut audit = MappingAudit::new(directory.0.clone());
        let result = mapping_finalized(Box::pin(futures::stream::iter(events)), &mut audit).await;
        assert!(result.is_err());
        audit.finish(&result.map(|_| ()));
        assert_eq!(
            directory.records().last().unwrap()["details"]["reason"],
            "维护备注状态流结束，结果不明，停止且不重发"
        );
    }
    // 尚未最终确定的流保持等待，不能签发下一笔备注。 / The flow that has not been finalized will remain waiting and cannot issue the next note.
    let pending_directory = MappingAuditDirectory::new();
    let base = pending_directory.0.clone();
    let pending = async move {
        let mut audit = MappingAudit::new(base);
        audit.step("waiting_finality", serde_json::json!({}));
        mapping_finalized(Box::pin(futures::stream::pending()), &mut audit).await
    };
    assert!(tokio::time::timeout(Duration::from_millis(1), pending,)
        .await
        .is_err());
    let records = pending_directory.records();
    assert_eq!(records.last().unwrap()["phase"], "cancelled");
    assert_eq!(records.last().unwrap()["at"], "waiting_finality");
    assert!(!records
        .iter()
        .any(|r| r["phase"] == "failed" || r["phase"] == "complete"));
}

#[test]
fn mapping_backfill_audit_keeps_wait_conditions_and_cancellation_distinct() {
    let directory = MappingAuditDirectory::new();
    {
        let mut audit = MappingAudit::new(directory.0.clone());
        let snapshot = serde_json::json!({
            "syncing": false, "best": runtime::Hash::repeat_byte(1),
            "finalized": runtime::Hash::repeat_byte(2), "bestHeight": 127,
            "finalizedHeight": 127, "ready": 0, "future": 1,
        });
        assert!(!mapping_idle(false, false, 0, 1));
        audit.wait(snapshot.clone());
        audit.wait(snapshot.clone());
        let records = directory.records();
        let waits = records
            .iter()
            .filter(|r| r["phase"] == "waiting_idle")
            .collect::<Vec<_>>();
        assert_eq!(waits.len(), 1, "不变等待条件不能刷屏或产生停滞错误");
        assert_eq!(waits[0]["details"], snapshot);
        assert_ne!(
            waits[0]["details"]["best"],
            waits[0]["details"]["finalized"]
        );
        assert_eq!(waits[0]["details"]["future"], 1);
        assert!(!records
            .iter()
            .any(|r| r["phase"] == "failed" || r["phase"] == "complete"));
        audit.last_wait = None;
        audit.wait(snapshot);
        assert_eq!(
            directory
                .records()
                .iter()
                .filter(|r| r["phase"] == "waiting_idle")
                .count(),
            2
        );
    }
    let records = directory.records();
    assert_eq!(records.last().unwrap()["phase"], "cancelled");
    assert_eq!(records.last().unwrap()["at"], "waiting_idle");
}

#[test]
fn mapping_backfill_audit_distinguishes_panic_from_cancellation() {
    let directory = MappingAuditDirectory::new();
    let result = std::panic::catch_unwind(|| {
        let mut audit = MappingAudit::new(directory.0.clone());
        audit.step("checking_result", serde_json::json!({}));
        panic!("合成维护任务panic");
    });
    assert!(result.is_err());
    let records = directory.records();
    assert_eq!(records.last().unwrap()["phase"], "panicked");
    assert_eq!(records.last().unwrap()["at"], "checking_result");
    assert!(!records.iter().any(|r| r["phase"] == "cancelled"));
}

#[test]
fn mapping_backfill_audit_records_completion_and_multiline_failure() {
    for result in [Ok(()), Err("固定错误\n第二行\t字段".to_owned())] {
        let directory = MappingAuditDirectory::new();
        let mut audit = MappingAudit::new(directory.0.clone());
        audit.step(
            "checking_progress",
            serde_json::json!({"complete": result.is_ok()}),
        );
        audit.finish(&result);
        drop(audit);
        let records = directory.records();
        let last = records.last().unwrap();
        assert_eq!(last["at"], "checking_progress");
        match result {
            Ok(()) => assert_eq!(last["phase"], "complete"),
            Err(error) => {
                assert_eq!(last["phase"], "failed");
                assert_eq!(last["details"]["reason"], error);
            }
        }
        assert_eq!(records.len(), 3, "换行和制表符不能注入其它审计记录");
        assert!(!records.iter().any(|r| r["phase"] == "cancelled"));
    }
}

#[tokio::test]
async fn mapping_backfill_audit_write_failure_preserves_original_result() {
    use sc_transaction_pool_api::TransactionStatus;
    let directory = MappingAuditDirectory::new();
    let base = directory.0.join("missing");
    let mut audit = MappingAudit::new(base.clone());
    audit.step("waiting_finality", serde_json::json!({}));
    let hash = runtime::Hash::repeat_byte(9);
    let status = futures::stream::iter([TransactionStatus::Finalized((hash, 1))]);
    assert_eq!(
        mapping_finalized(Box::pin(status), &mut audit)
            .await
            .unwrap(),
        (hash, 1)
    );
    let result = mapping_finalized(
        Box::pin(futures::stream::iter([TransactionStatus::Invalid])),
        &mut audit,
    )
    .await;
    assert_eq!(result.as_ref().unwrap_err(), "维护备注未最终确认: Invalid");
    audit.finish(&result.map(|_| ()));
    assert!(!base.exists(), "审计接口不能创建节点数据目录");
}

#[test]
fn service_configuration_uses_sdk_canonical_and_pruned_modes() {
    use sc_cli::CliConfiguration;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    for value in ["archive-canonical", "512"] {
        let state = format!("--state-pruning={value}");
        let blocks = format!("--blocks-pruning={value}");
        let cli = crate::cli::Cli::parse_archive_from(["node", "--tmp", &state, &blocks]).unwrap();
        let config = cli.run.create_configuration(&cli, runtime.handle().clone()).unwrap();
        let sdk: sc_cli::DatabasePruningMode = value.parse().unwrap();
        assert_eq!(config.state_pruning, Some(sdk.into()));
        assert_eq!(config.blocks_pruning, sdk.into());
    }
}

#[test]
fn boot_and_finality_roles_require_both_sdk_canonical_settings() {
    use sc_cli::CliConfiguration;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let cli = crate::cli::Cli::parse_archive_from(["node", "--tmp"]).unwrap();
    let mut config = cli.run.create_configuration(&cli, runtime.handle().clone()).unwrap();
    for (state, blocks, canonical) in [
        (sc_service::PruningMode::ArchiveCanonical, sc_service::BlocksPruning::KeepFinalized, true),
        (sc_service::PruningMode::blocks_pruning(512), sc_service::BlocksPruning::KeepFinalized, false),
        (sc_service::PruningMode::ArchiveCanonical, sc_service::BlocksPruning::Some(512), false),
        (sc_service::PruningMode::ArchiveAll, sc_service::BlocksPruning::KeepAll, false),
    ] {
        config.state_pruning = Some(state);
        config.blocks_pruning = blocks;
        for (bootnode, finality) in [(true, false), (false, true), (true, true)] {
            assert_eq!(crate::service::check_archive_mode(&config, bootnode, finality).is_ok(), canonical);
        }
        assert!(crate::service::check_archive_mode(&config, false, false).is_ok());
    }
}

#[test]
fn explicit_finality_pruning_is_rejected_before_opening_the_ledger() {
    use sc_cli::CliConfiguration;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let directory = MappingAuditDirectory::new();
    let cli = crate::cli::Cli::parse_archive_from([
        std::ffi::OsStr::new("node"),
        std::ffi::OsStr::new("--base-path"),
        directory.0.as_os_str(),
    ])
    .unwrap();
    let mut config = cli.run.create_configuration(&cli, runtime.handle().clone()).unwrap();
    config.role = sc_service::Role::Authority;
    config.state_pruning = Some(sc_service::PruningMode::blocks_pruning(512));
    config.blocks_pruning = sc_service::BlocksPruning::Some(512);
    let ledger = config.database.path().unwrap().to_path_buf();
    assert!(!ledger.exists());
    let error = crate::service::ensure_archive_role(&config).unwrap_err();
    assert!(error.to_string().contains(nodecontrol::mode::ARCHIVE_REQUIRED));
    assert!(!ledger.exists());
    config.state_pruning = Some(sc_service::PruningMode::ArchiveCanonical);
    config.blocks_pruning = sc_service::BlocksPruning::KeepFinalized;
    assert!(crate::service::ensure_archive_role(&config).is_ok());
    assert!(!ledger.exists());
}

#[test]
fn ordinary_identity_and_finality_observer_can_still_use_pruning() {
    use sc_cli::CliConfiguration;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let cli = crate::cli::Cli::parse_archive_from(["node", "--tmp"]).unwrap();
    let mut config = cli.run.create_configuration(&cli, runtime.handle().clone()).unwrap();
    config.role = sc_service::Role::Full;
    config.network.node_key = sc_network::config::NodeKeyConfig::Ed25519(sc_network::config::Secret::New);
    config.keystore = sc_service::config::KeystoreConfig::InMemory;
    config.disable_grandpa = false;
    config.state_pruning = Some(sc_service::PruningMode::blocks_pruning(512));
    config.blocks_pruning = sc_service::BlocksPruning::Some(512);
    assert!(crate::service::ensure_archive_role(&config).is_ok());
    // 合成普通P2P身份不命中引导目录，不能因为存在密钥就要求归档。 / A synthetic ordinary P2P identity must not be treated as a bootnode merely because it has a key.
    config.network.node_key = sc_network::config::NodeKeyConfig::Ed25519(
        sc_network::config::Secret::Input(sc_network::config::ed25519::SecretKey::try_from_bytes([0x33; 32]).unwrap()));
    assert!(crate::service::ensure_archive_role(&config).is_ok());
}

#[test]
fn archive_frozen_genesis_is_verified_once_without_chain_database() {
    let first =
        crate::chain::guard_genesis().unwrap_or_else(|error| panic!("冻结输入校验失败:{error}"));
    let second = crate::chain::guard_genesis().unwrap();
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "网络和挖矿必须共享同一只读输入"
    );
}

#[cfg(feature = "runtime-tests")]
#[test]
fn guard_startup_failure_keeps_service_rpc_alive_and_imports_closed() {
    use sc_client_api::StorageProvider;
    use sc_consensus::{BlockImport, ImportResult};
    use sc_rpc_api::chain::ChainApiServer;
    use sp_blockchain::HeaderBackend;
    use std::sync::Arc;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut config = super::p2p_bad_block_tests::test_config(
        "guard-startup-diagnostics",
        runtime.handle().clone(),
    );
    let root = config.base_path.path().to_path_buf();
    // 只在隔离声明的测试创世中删除宪法记录，验证原先导致整项启动失败的实际分支。 / Delete the constitutional record only in the test creation of the quarantine statement, and verify the actual branch that originally caused the failure of the whole project to start.
    let mut storage = config
        .chain_spec
        .as_storage_builder()
        .build_storage()
        .unwrap();
    storage
        .top
        .remove(&nodeguard::constitution::storage_key::law(0));
    config.chain_spec.set_storage(storage);
    let partial = {
        let _entered = runtime.enter();
        crate::service::testing::new_partial_for_test(&config).unwrap()
    };
    let genesis = partial.client.info().genesis_hash;
    assert!(partial
        .client
        .storage(
            genesis,
            &sp_storage::StorageKey(nodeguard::constitution::storage_key::law(0))
        )
        .unwrap()
        .is_none());
    let spawn: Arc<dyn sp_core::traits::SpawnNamed> = Arc::new(partial.task_manager.spawn_handle());
    let rpc = sc_rpc::chain::new_full(partial.client.clone(), spawn).into_rpc();
    let header: serde_json::Value = runtime
        .block_on(rpc.call("chain_getHeader", jsonrpsee::rpc_params![genesis]))
        .unwrap();
    assert_eq!(header["number"], "0x0");
    let identity =
        nodeguard::guard::testing::TestGenesisIdentity::from_chain_spec(config.chain_spec.as_ref())
            .unwrap();
    let inner = super::p2p_bad_block_tests::CountingImport::default();
    let imports = inner.imports.clone();
    let guard = nodeguard::guard::NodeGuard::new_for_test(
        inner,
        partial.client.clone(),
        partial.backend.clone(),
        identity,
        Err("固定基准读取故障".into()),
    );
    let params = super::p2p_bad_block_tests::legal_remark_block_params(&partial.client);
    assert_eq!(
        runtime.block_on(guard.import_block(params)).unwrap(),
        ImportResult::KnownBad
    );
    assert_eq!(imports.load(std::sync::atomic::Ordering::SeqCst), 0);
    drop(guard);
    let inner = super::p2p_bad_block_tests::CountingImport::default();
    let imports = inner.imports.clone();
    assert_ne!(
        partial.client.info().genesis_hash,
        sp_core::H256::from(primitives::genesis::GENESIS_HASH)
    );
    // 直接覆盖旧生产构造器的身份硬拒绝分支：输入是真正冻结基准，客户端属于隔离测试链。 / Directly overwrite the identity of the old production constructor and hard reject the branch: the input is the real frozen benchmark, and the client belongs to the isolated test chain.
    let guard = nodeguard::guard::NodeGuard::new(
        inner,
        partial.client.clone(),
        partial.backend.clone(),
        Ok(crate::chain::guard_genesis().expect("冻结基准必须真实有效")),
    );
    let params = super::p2p_bad_block_tests::legal_remark_block_params(&partial.client);
    assert_eq!(
        runtime.block_on(guard.import_block(params)).unwrap(),
        ImportResult::KnownBad
    );
    assert_eq!(imports.load(std::sync::atomic::Ordering::SeqCst), 0);
    drop(guard);

    let inner = super::p2p_bad_block_tests::CountingImport::default();
    let imports = inner.imports.clone();
    let guard = nodeguard::constitution::guard::ConstitutionGuard::new(
        inner,
        partial.client.clone(),
        partial.backend.clone(),
        nodeguard::guard::testing::TestGenesisIdentity::genesis_state(config.chain_spec.as_ref()),
    );
    let params = super::p2p_bad_block_tests::legal_remark_block_params(&partial.client);
    assert_eq!(
        runtime.block_on(guard.import_block(params)).unwrap(),
        ImportResult::KnownBad
    );
    assert_eq!(imports.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(partial.client.info().best_number, 0);
    let header: serde_json::Value = runtime
        .block_on(rpc.call("chain_getHeader", jsonrpsee::rpc_params![genesis]))
        .unwrap();
    assert_eq!(header["number"], "0x0", "连续拒绝后RPC仍须响应");
    drop((rpc, guard));
    crate::service::testing::stop_partial(partial, &runtime);
    drop(config);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn archive_old_constrained_database_is_not_silently_relabelled() {
    use sc_cli::CliConfiguration;
    use std::sync::Arc;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cli = crate::cli::Cli::parse_archive_from(["node", "--tmp"]).unwrap();
    let mut config = cli
        .run
        .create_configuration(&cli, rt.handle().clone())
        .unwrap();
    // SDK已有库的模式不能被产品开关伪改；数值窗口仍由SDK解释。 / A product switch cannot relabel an existing SDK database mode.
    config.state_pruning = Some(sc_service::PruningMode::blocks_pruning(256));
    let executor = sc_service::new_wasm_executor::<sp_io::SubstrateHostFunctions>(&config.executor);
    let (client, backend, keys, manager) = {
        let _enter = rt.enter();
        sc_service::new_full_parts::<runtime::opaque::Block, runtime::apis::RuntimeApi, _>(
            &config,
            None,
            executor,
            Vec::new(),
        )
        .unwrap()
    };
    let released = Arc::downgrade(&backend);
    let tasks = manager.into_task_registry();
    drop((client, backend, keys));
    rt.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            while released.upgrade().is_some() || !tasks.running_tasks().is_empty() {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    });
    config.state_pruning = Some(sc_service::PruningMode::ArchiveAll);
    let error = sc_service::new_db_backend::<runtime::opaque::Block>(config.db_config())
        .err()
        .expect("旧式模式必须被明确拒绝");
    assert!(error.to_string().contains("pruning"), "{error}");
    let mut old = config.db_config();
    old.state_pruning = Some(sc_service::PruningMode::blocks_pruning(256));
    drop(sc_service::new_db_backend::<runtime::opaque::Block>(old).unwrap());
    assert!(
        sc_service::new_db_backend::<runtime::opaque::Block>(config.db_config()).is_err(),
        "不得偷偷改写旧库模式"
    );
}

#[test]
fn ethereum_index_work_and_failure_do_not_block_the_single_native_worker() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let mut manager = sc_service::TaskManager::new(runtime.handle().clone(), None).unwrap();
    let (started, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let (finished, done) = tokio::sync::oneshot::channel();
    spawn_ethereum_index(&manager, async move {
        started.send(()).unwrap();
        wait.recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        finished.send(()).unwrap();
        Err(rpc_stage_error(
            "固定初始化故障",
            std::io::Error::other("固定收据失败"),
        ))
    });
    runtime.block_on(async {
        ready.await.unwrap();
        let before = std::time::Instant::now();
        let native = tokio::spawn(async {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            7
        });
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(1), native)
                .await
                .unwrap()
                .unwrap(),
            7
        );
        assert!(
            before.elapsed() < std::time::Duration::from_secs(1),
            "Ethereum工作不能占用唯一原生工作线程"
        );
        release.send(()).unwrap();
        done.await.unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(30), manager.future())
                .await
                .is_err(),
            "Ethereum失败不能结束节点任务管理器"
        );
    });
    drop(manager.into_task_registry());
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
}

#[test]
fn institution_maintenance_state_errors_never_become_completion() {
    use crate::service::institution_progress;
    assert!(institution_progress(|_| Ok(None)).unwrap().is_none());
    assert!(institution_progress(|_| Err("读取失败".into())).is_err());
    assert!(institution_progress(|key| Ok(
        (key == b":citizenchain:entity-migration:progress:v1").then(|| vec![255])
    ))
    .is_err());
    assert!(institution_progress(|key| Ok(
        (key == b":citizenchain:entity-migration:result:v1").then(|| vec![])
    ))
    .is_err());
}

#[test]
fn runtime_upgrade_maintenance_triggers_initialization_then_stops() {
    use crate::service::runtime_upgrade_cursor;
    use codec::Encode;
    let mut current = runtime::VERSION;
    current.spec_version = 10;
    let mut previous = current.clone();
    previous.spec_version = 9;
    let raw = frame_system::LastRuntimeUpgradeInfo::from(previous.clone()).encode();
    let pending = runtime_upgrade_cursor(Ok(Some(raw.clone())), |last| {
        Ok(last.map(|value| value.was_upgraded(&current)).unwrap_or(true))
    }).unwrap().unwrap();
    assert_eq!(pending.len(), 33);
    assert_eq!(pending[0], 0, "首块使用原机构维护备注路径");
    assert!(runtime_upgrade_cursor(Ok(Some(raw)), |last| {
        Ok(last.unwrap().was_upgraded(&previous))
    }).unwrap().is_none(), "尚未升级时不触发备注");
    let initialized = frame_system::LastRuntimeUpgradeInfo::from(current.clone()).encode();
    let after = runtime_upgrade_cursor(Ok(Some(initialized)), |last| {
        Ok(last.unwrap().was_upgraded(&current))
    }).unwrap();
    assert!(after.is_none(), "初始化完成后不重复触发");
    assert!(mapping_progressed(&pending, after).unwrap());
    assert!(runtime_upgrade_cursor(Ok(None), |last| {
        Ok(last.map(|value| value.was_upgraded(&current)).unwrap_or(true))
    }).unwrap().is_some(), "缺少首次初始化记录时沿用SDK判断");
}

#[test]
fn runtime_upgrade_maintenance_read_errors_never_submit() {
    use crate::service::runtime_upgrade_cursor;
    use codec::Encode;
    assert!(runtime_upgrade_cursor(Err("读取失败".into()), |_| {
        panic!("存储读取失败不能进入升级判断")
    }).is_err());
    let mut trailing = frame_system::LastRuntimeUpgradeInfo::from(runtime::VERSION).encode();
    trailing.push(0);
    for raw in [vec![255], trailing] {
        assert!(runtime_upgrade_cursor(Ok(Some(raw)), |_| {
            panic!("损坏或尾随字节不能进入升级判断")
        }).is_err());
    }
    assert!(runtime_upgrade_cursor(Ok(Some(
        frame_system::LastRuntimeUpgradeInfo::from(runtime::VERSION).encode()
    )), |_| Err("Runtime版本读取失败".into())).is_err());
}

#[test]
fn pending_maintenance_requires_exact_known_transaction_and_snapshot() {
    use crate::service::pending_maintenance;
    let good = serde_json::json!({"hash":format!("0x{}","11".repeat(32)),"from":757,"cursor":format!("00{}","22".repeat(32))});
    assert_eq!(
        pending_maintenance(&serde_json::to_vec(&good).unwrap())
            .unwrap()
            .1,
        757
    );
    for field in ["hash", "from", "cursor"] {
        let mut bad = good.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(pending_maintenance(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
    let mut bad = good.clone();
    bad["cursor"] = serde_json::json!("02");
    assert!(pending_maintenance(&serde_json::to_vec(&bad).unwrap()).is_err());
}

// 来自已核对最终块0xbb9bf93aa5ee00dd4084d5b085fa9af1b82a5deb591611277a719afa958a124f的公开不透明进度，不复制游标结构。 / From the checked final block 0xbb9bf93aa5ee00dd4084d5b085fa9af1b82a5deb591611277a719afa958a124f open and non-transparent progress, do not copy the cursor structure.
#[test]
fn institution_maintenance_uses_owned_runtime_validator_and_detects_stall() {
    let raw=hex::decode("000179013fdf0b7e6001a27b1f4c2913ca162bf712dec7a3b586af00e7521974205e2036182e1e1881dfca99a361b90192d3b664685a4a3036382d43474f564c2d3533353634333535332d32303236e34d779621eb58fc1dac4213d790bcfa084c520000000000000000000000000000000000000000000000000000000000000000000000000000000000000000").unwrap();
    let cursor = crate::service::institution_progress(|key| {
        Ok((key == b":citizenchain:entity-migration:progress:v1").then(|| raw.clone()))
    })
    .unwrap()
    .unwrap();
    assert_eq!(cursor.len(), 33);
    assert_eq!(cursor[0], 0);
    assert!(mapping_progressed(&cursor, Some(cursor.clone())).is_err());
}

#[test]
fn country_chain_headers_preserve_frozen_genesis_identity() {
    use primitives::core_const::{CHAIN_ID, CHAIN_NAME};
    use sc_chain_spec::ChainSpec as _;
    use sc_cli::SubstrateCli;

    let frozen = include_bytes!("../../../chains/citizenchain-cn.json");
    let document: serde_json::Value = serde_json::from_slice(frozen).unwrap();
    assert_eq!(document["name"], CHAIN_NAME);
    assert_eq!(document["id"], CHAIN_ID);
    assert_eq!(document["protocolId"], CHAIN_ID);
    let raw = crate::chain::ChainSpec::from_json_bytes(frozen.to_vec()).unwrap();
    let current = crate::chain::chain_config_from_bytes(frozen).unwrap();
    let exported: serde_json::Value =
        serde_json::from_str(&current.as_json(false).unwrap()).unwrap();
    assert_eq!(exported["genesis"], document["genesis"]);
    assert_eq!(
        raw.as_storage_builder().build_storage().unwrap().top,
        current.as_storage_builder().build_storage().unwrap().top
    );
    // 从冻结WASM取得真实状态版本，原生守卫仍验证块0哈希和状态根。 / Keep the actual frozen genesis verification.
    crate::chain::guard_genesis().unwrap();
    let cli = crate::cli::Cli::parse_archive_from(["node"]).unwrap();
    let spec = cli.load_spec(CHAIN_ID).unwrap();
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../chains/citizenchain-cn.json");
    let loaded = cli.load_spec(path.to_str().unwrap()).unwrap();
    assert_eq!(spec.name(), CHAIN_NAME);
    assert_eq!(loaded.id(), CHAIN_ID);
    assert_eq!(loaded.protocol_id(), Some(CHAIN_ID));
}

#[test]
fn national_chain_rejects_invalid_metadata_instead_of_rewriting_it() {
    let document: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../../chains/citizenchain-cn.json")).unwrap();
    for (path, value) in [
        ("/name", serde_json::json!("OtherCountry")),
        ("/id", serde_json::json!("citizenchain-other")),
        ("/protocolId", serde_json::json!("citizenchain-other")),
        ("/chainType", serde_json::json!("Development")),
        ("/properties/enabled", serde_json::json!(false)),
        ("/properties/enabled", serde_json::Value::Null),
        ("/properties/countryCode", serde_json::json!("AD")),
        ("/properties/cc58Format", serde_json::json!(42)),
        ("/properties/tokenSymbol", serde_json::json!("OTHER")),
        ("/properties/tokenDecimals", serde_json::json!(6)),
        ("/properties/signatureAlgorithms/transaction", serde_json::json!(["unsupported"])),
        ("/properties/signatureAlgorithms/finality", serde_json::json!([])),
        ("/properties/ethereumChainId", serde_json::json!(1)),
        ("/properties/evmDecimals", serde_json::json!(6)),
        (
            "/properties/website",
            serde_json::json!("https://other.example/"),
        ),
        (
            "/properties/rpcUrl",
            serde_json::json!("http://rpc.synthetic.example/"),
        ),
        (
            "/properties/rpcUrl",
            serde_json::json!("https://user@rpc.synthetic.example/"),
        ),
        (
            "/properties/rpcUrl",
            serde_json::json!("https://rpc.synthetic.example/?key=fixture"),
        ),
        ("/properties/rpcUrl", serde_json::Value::Null),
    ] {
        let mut changed = document.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(
            crate::chain::chain_config_from_bytes(&serde_json::to_vec(&changed).unwrap()).is_err(),
            "{path}"
        );
    }
    assert!(crate::chain::chain_config_from_bytes(b"{broken").is_err());
    assert!(crate::chain::chain_config_from_bytes(b"{}").is_err());
}

#[test]
fn national_chain_runtime_registration_uses_cc58_metadata() {
    use frame_support::traits::Get;
    use sc_chain_spec::ChainSpec as _;
    let entry = primitives::cid::code::COUNTRY_ENTRY;
    let registered = crosschain::RegisteredNetwork::from_entry(entry).unwrap();
    assert_eq!(
        <runtime::configs::CrossChainRegistrationMetadata as Get<sp_core::H256>>::get(),
        registered.metadata
    );
    let frozen = crate::chain::chain_config().unwrap();
    assert_eq!(frozen.name(), entry.name);
    assert_eq!(frozen.id(), entry.id);
    assert_eq!(frozen.protocol_id(), Some(entry.protocol_id));
    assert_eq!(
        serde_json::to_value(frozen.chain_type()).unwrap(),
        serde_json::json!(entry.chain_type)
    );
}

#[test]
fn national_files_have_exact_country_set_and_fail_closed() {
    // 测试金标只核对国家范围，不供生产加载器读取。 / This golden set is used only by this test.
    let expected = "ad ae af ag al am ao ar at au az ba bb bd be bf bg bh bi bj bn bo br bs bt bw by bz ca cd cf cg ch ci cl cm cn co cr cu cv cy cz de dj dk dm do dz ec ee eg er es et fi fj fm fr ga gb gd ge gh gm gn gq gr gt gw gy hn hr ht hu id ie il in iq ir is it jm jo jp ke kg kh ki km kn kp kr kw kz la lb lc li lk lr ls lt lu lv ly ma mc md me mg mh mk ml mm mn mr mt mu mv mw mx my mz na ne ng ni nl no np nr nz om pa pe pg ph pk pl ps pt pw py qa ro rs ru rw sa sb sc sd se sg si sk sl sm sn so sr ss st sv sy sz td tg th tj tl tm tn to tr tt tv tz ua ug us uy uz va vc ve vn vu ws ye za zm zw".split_whitespace().map(str::to_owned)
        .collect::<std::collections::BTreeSet<_>>();
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../chains");
    let mut actual = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        assert!(entry.file_type().unwrap().is_file());
        let filename = entry.file_name().into_string().unwrap();
        let country = filename
            .strip_prefix("citizenchain-")
            .unwrap()
            .strip_suffix(".json")
            .unwrap();
        assert!(actual.insert(country.to_owned()));
        let bytes = std::fs::read(entry.path()).unwrap();
        // 各国原件按自身登记校验，节点加载限制另行验证。 / Validate each original against its own registration, then check node loading restrictions.
        let document = chains::parse(&country.to_ascii_uppercase(), &bytes)
            .unwrap_or_else(|error| panic!("{country}: {error}"));
        assert_eq!(document["id"], format!("citizenchain-{country}"));
        assert_eq!(
            document["properties"]["countryCode"],
            country.to_ascii_uppercase()
        );
        // 未启用国家也保留完整公共布局，不借空缺字段改变加载限制。 / Disabled countries retain the complete layout and still fail closed.
        let root = document.as_object().unwrap();
        assert_eq!(root.len(), chains::ROOT_FIELDS.len());
        for key in chains::ROOT_FIELDS {
            assert!(root.contains_key(*key), "{country}.{key}");
        }
        let properties = document["properties"].as_object().unwrap();
        assert_eq!(properties.len(), chains::PROPERTY_FIELDS.len());
        for key in chains::PROPERTY_FIELDS {
            assert!(properties.contains_key(*key), "{country}.{key}");
        }
        if country == "cn" {
            assert_eq!(document["properties"]["enabled"], true);
            assert_eq!(
                document["properties"]["institutionCatalog"]
                    .as_array()
                    .unwrap()
                    .len(),
                44
            );
            assert!(crate::chain::chain_config_from_bytes(&bytes).is_ok());
        } else {
            assert_eq!(document["properties"]["enabled"], false);
            assert_eq!(document["properties"]["status"], "待完善");
            assert!(document["genesis"].is_null());
            assert!(document["bootNodes"].as_array().unwrap().is_empty());
            for key in ["ethereumChainId", "evmDecimals", "rpcUrl", "institutionCatalog"] {
                assert!(properties[key].is_null(), "{country}.{key}");
            }
            let error = crate::chain::chain_config_from_bytes(&bytes)
                .err()
                .unwrap_or_else(|| panic!("{country}: 全节点接受了外链链规"));
            assert!(error.contains("与登记不一致"), "{country}: {error}");
        }
    }
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), 195);
}

#[test]
fn crosschain_index_and_runtime_fee_routes_charge_only_sending_calls() {
    use onchain::CallFeeRoute;
    use primitives::fee_policy::{FeeRoute, FeeTiming};
    sp_io::TestExternalities::default().execute_with(|| {
        // 本币报价从测试存储读取同一块0身份。 / Native fee quotes read the same block-zero identity from test storage.
        let local = sp_core::H256::from(primitives::genesis::GENESIS_HASH);
        frame_system::BlockHash::<runtime::Runtime>::insert(0u32, local);
        let who = runtime::AccountId::new([1; 32]);
        let call = runtime::RuntimeCall::CrossChain(runtime::crosschain::Call::send {
            destination: sp_core::H256::repeat_byte(2),
            asset_origin: local,
            recipient: who.clone(),
            amount: 100,
            expires_at: 100_000,
        });
        assert_eq!(call.encode()[0], 28);
        assert!(matches!(
            runtime::configs::RuntimeFeeRouter::fee_route(&who, &call),
            FeeRoute::Onchain {
                timing: FeeTiming::Execution,
                ..
            }
        ));
        let call = runtime::RuntimeCall::CrossChain(runtime::crosschain::Call::acknowledge {
            nonce: 1,
            proof: vec![].try_into().unwrap(),
        });
        assert!(matches!(
            runtime::configs::RuntimeFeeRouter::fee_route(&who, &call),
            FeeRoute::Free
        ));
    });
}

#[test]
fn crosschain_bootstrap_accepts_actual_frozen_china_genesis_proof() {
    use sc_chain_spec::ChainSpec as _;
    use sp_runtime::traits::{BlakeTwo256, Hash as _, Header as _};
    let storage = crate::chain::chain_config()
        .unwrap()
        .as_storage_builder()
        .build_storage()
        .unwrap();
    let executor = sc_service::new_wasm_executor::<sp_io::SubstrateHostFunctions>(
        &sc_service::config::ExecutorConfiguration::default(),
    );
    let version =
        sc_service::resolve_state_version_from_wasm::<_, BlakeTwo256>(&storage, &executor).unwrap();
    let code = storage.top.get(b":code".as_slice()).unwrap().clone();
    let mut ext = sp_io::TestExternalities::new_with_code_and_state(&code, storage, version);
    let backend = ext.as_backend();
    let header = runtime::crosschain::proof::ChainHeader::new(
        0,
        BlakeTwo256::trie_root(vec![], version),
        *backend.root(),
        Default::default(),
        Default::default(),
    );
    assert_eq!(
        header.hash(),
        sp_core::H256::from(primitives::genesis::GENESIS_HASH)
    );
    let keys = [
        runtime::crosschain::proof::storage_key(b"Grandpa", b"Authorities"),
        runtime::crosschain::proof::storage_key(b"GrandpaFinality", b"Authorities"),
        runtime::crosschain::proof::storage_key(b"CrossChain", b"LocalDescriptor"),
    ];
    let proof = sp_state_machine::prove_read::<_, sp_core::Blake2Hasher, _>(backend, keys)
        .unwrap()
        .into_nodes()
        .into_iter()
        .collect::<Vec<_>>()
        .encode()
        .try_into()
        .unwrap();
    let client = runtime::crosschain::proof::bootstrap(header, &proof).unwrap();
    assert!(!client.authorities.is_empty());
    assert_eq!(client.set_id, 0);
}

#[test]
fn crosschain_general_transaction_uses_sdk_authorization_without_nonce_or_balance() {
    use runtime::crosschain::{self, proof::ChainHeader};
    use sp_runtime::{
        traits::{BlakeTwo256, Hash as _, Header as _},
        transaction_validity::TransactionSource,
    };
    let pair = sp_core::ed25519::Pair::from_seed(&[3; 32]);
    let authority: sp_consensus_grandpa::AuthorityId = pair.public().into();
    let mut storage = sp_core::storage::Storage::default();
    let authority_key = crosschain::proof::storage_key(b"Grandpa", b"Authorities");
    let info_key = crosschain::proof::storage_key(b"CrossChain", b"LocalDescriptor");
    storage
        .top
        .insert(authority_key.clone(), vec![(authority, 1u64)].encode());
    storage.top.insert(
        info_key.clone(),
        crosschain::Descriptor {
            version: 1,
            country: *b"AA",
            decimals: 2,
        }
        .encode(),
    );
    let metadata_key = crosschain::proof::storage_key(b"CrossChain", b"LocalRegistrationHash");
    let metadata = sp_core::H256::repeat_byte(4);
    storage.top.insert(metadata_key.clone(), metadata.encode());
    let mut peer =
        sp_io::TestExternalities::new_with_state_version(storage, sp_runtime::StateVersion::V1);
    let backend = peer.as_backend();
    let genesis = ChainHeader::new(
        0,
        BlakeTwo256::trie_root(vec![], sp_runtime::StateVersion::V1),
        *backend.root(),
        Default::default(),
        Default::default(),
    );
    let id = genesis.hash();
    let proof = sp_state_machine::prove_read::<_, sp_core::Blake2Hasher, _>(
        backend,
        [authority_key, info_key, metadata_key],
    )
    .unwrap()
    .into_nodes()
    .into_iter()
    .collect::<Vec<_>>()
    .encode()
    .try_into()
    .unwrap();
    sp_io::TestExternalities::default().execute_with(|| {
        crosschain::install_registration_fixture(crosschain::RegisteredNetwork {
            genesis: id,
            country: *b"AA",
            decimals: 2,
            metadata,
        });
        let local = sp_core::H256::repeat_byte(1);
        frame_system::BlockHash::<runtime::Runtime>::insert(0u32, local);
        let call = runtime::RuntimeCall::CrossChain(crosschain::Call::register_chain {
            genesis: Box::new(genesis),
            proof,
        });
        let extrinsic =
            runtime::UncheckedExtrinsic(sp_runtime::generic::UncheckedExtrinsic::new_transaction(
                call,
                chain_signing::build_tx_extension(0),
            ));
        let result = runtime::Executive::validate_transaction(
            TransactionSource::External,
            extrinsic.clone(),
            local,
        );
        assert!(result.is_ok(), "{result:?}");
        assert!(!crosschain::Clients::<runtime::Runtime>::contains_key(id));
        let applied = runtime::Executive::apply_extrinsic(extrinsic);
        assert!(matches!(applied, Ok(Ok(()))), "{applied:?}");
        assert!(crosschain::Clients::<runtime::Runtime>::contains_key(id));
    });
}

#[test]
fn crosschain_max_authority_header_batch_fits_normal_transaction_budget() {
    use frame_support::{dispatch::DispatchClass, traits::Get};
    use runtime::crosschain::{
        proof::{self, data, ChainHeader, ClientState},
        weights::WeightInfo,
    };
    use sp_runtime::traits::Header as _;
    let state = ClientState {
        header: ChainHeader::new(
            0,
            sp_core::H256::zero(),
            sp_core::H256::zero(),
            sp_core::H256::zero(),
            Default::default(),
        ),
        authorities: data::authorities(proof::MAX_AUTHORITIES),
        set_id: 0,
        pending: None,
    };
    let headers = data::headers(
        &state.header,
        proof::MAX_HEADERS,
        sp_core::H256::repeat_byte(3),
    );
    let justification = data::justification(headers.last().unwrap(), proof::MAX_AUTHORITIES, 0);
    let key = proof::storage_key(b"CrossChain", b"LocalDescriptor");
    let (_, state_proof) = data::state(
        &[(
            key.clone(),
            runtime::crosschain::Descriptor {
                version: 1,
                country: *b"AA",
                decimals: 2,
            }
            .encode(),
        )],
        &[key],
        0,
    );
    let weight = <runtime::Runtime as runtime::crosschain::Config>::WeightInfo::proof(
        (headers.encoded_size() + justification.len() + state_proof.len()) as u32,
        proof::MAX_HEADERS,
    )
    .saturating_mul(2);
    let limits = runtime::configs::RuntimeBlockWeights::get();
    let maximum = limits.get(DispatchClass::Normal).max_extrinsic.unwrap();
    assert!(
        weight.all_lte(maximum),
        "授权和执行两次证明预算必须容纳最大权威及头部批次: {weight:?} > {maximum:?}"
    );
}

#[test]
fn institution_names_completion_is_not_a_new_v1_migration_or_a_forged_completion() {
    use crate::service::institution_progress;
    use codec::Encode;
    let version = |name: &[u8]| nodedesktop::storage::prefix(name, b":__STORAGE_VERSION__:");
    let mut state = std::collections::BTreeMap::from([
        (
            b":citizenchain:entity-migration:result:v1".to_vec(),
            [0u64; 5].encode(),
        ),
        (
            b":citizenchain:institution-names:result:v2".to_vec(),
            [0u64; 2].encode(),
        ),
        (version(b"PublicEntity"), 2u16.encode()),
        (version(b"PrivateEntity"), 2u16.encode()),
    ]);
    assert!(institution_progress(|k| Ok(state.get(k).cloned()))
        .unwrap()
        .is_none());
    state.insert(
        b":citizenchain:institution-names:progress:v2".to_vec(),
        vec![255],
    );
    assert!(institution_progress(|k| Ok(state.get(k).cloned())).is_err());
    state.remove(b":citizenchain:institution-names:progress:v2".as_slice());
    state.insert(version(b"PublicEntity"), 1u16.encode());
    assert!(institution_progress(|k| Ok(state.get(k).cloned())).is_err());
}
