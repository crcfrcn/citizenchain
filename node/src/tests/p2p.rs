//! 验证节点P2P连接及真实区块导入和停止行为。 / Verify node P2P connection and real block import and stop behavior.

use super::*;

use crate::service::testing::new_partial_for_test;
use crate::service::NetworkBackend;
use nodeclient::types::FullBackend;
use nodeclient::types::FullClient;
use nodeclient::types::FullSelectChain;
use nodemining::pow::hash_meets_difficulty;
use nodemining::pow::pow_hash;
use runtime;
use runtime::opaque::Block;
use sc_chain_spec::ChainType;
use sc_chain_spec::Properties;
use sc_client_api::StorageProvider;
use sc_client_api::TrieCacheContext;
use sc_consensus::BlockImport;
use sc_consensus::BlockImportParams;
use sc_consensus::ImportResult;
use sc_consensus::StateAction;
use sc_consensus::StorageChanges;
use sc_network::config::MultiaddrWithPeerId;
use sc_network::config::NetworkConfiguration;
use sc_network::service::traits::NetworkBlock;
use sc_network::service::traits::NetworkPeers;
use sc_network::service::traits::NetworkService;
use sc_network::service::traits::NetworkStateInfo;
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
use sc_service::TaskManager;
use sc_service::TransactionPoolOptions;
use sp_api::Core;
use sp_api::ProvideRuntimeApi;
use sp_blockchain::HeaderBackend;
use sp_consensus::BlockOrigin;
use sp_consensus_pow::POW_ENGINE_ID;
use sp_core::crypto::Cc58AddressFormat;
use sp_core::crypto::Cc58Codec;
use sp_core::sr25519;
use sp_core::Pair as _;
use sp_core::U256;
use sp_crypto_hashing::twox_128;
use sp_keyring::Sr25519Keyring;
use sp_runtime::traits::Block as BlockT;
use sp_runtime::traits::Header as HeaderT;
use sp_runtime::Digest;
use sp_runtime::DigestItem;
use sp_runtime::OpaqueExtrinsic;
use sp_state_machine::Backend as _;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Default)]
pub(super) struct CountingImport {
    pub(super) imports: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl BlockImport<Block> for CountingImport {
    type Error = sp_consensus::Error;

    async fn check_block(
        &self,
        _block: sc_consensus::BlockCheckParams<Block>,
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

struct TestNode {
    proposals: PoolProposals,
    queue: Box<dyn sc_consensus::import_queue::ImportQueueService<Block>>,
    config: Configuration,
    client: Arc<FullClient>,
    backend: std::sync::Weak<FullBackend>,
    network: Arc<dyn NetworkService>,
    sync: Arc<sc_network_sync::SyncingService<Block>>,
    _task_manager: TaskManager,
}

impl TestNode {
    // 消费节点时释放全部持有者；官方登记表仍可核对后台任务是否真正退出。 / All holders are released at the time of consumption node; the official registration form can still check whether the background task is really withdrawn.
    fn stop(self) -> sc_service::TaskRegistry {
        self._task_manager.into_task_registry()
    }
}

fn skip_without_wasm_binary(test_name: &str) -> bool {
    if runtime::WASM_BINARY.is_some() {
        return false;
    }
    eprintln!("{test_name}: 跳过 P2P 坏块注入验收；当前测试构建未内置 WASM_BINARY");
    true
}

fn test_chain_spec() -> crate::chain::ChainSpec {
    let wasm = runtime::WASM_BINARY.expect("test requires runtime wasm binary");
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

    crate::chain::ChainSpec::builder(wasm, crate::chain::Extensions::default())
        .with_name("CitizenChain P2P Bad Block Test")
        .with_id("citizenchain-p2p-bad-block-test")
        .with_chain_type(ChainType::Development)
        .with_protocol_id("citizenchain-p2p-bad-block-test")
        .with_properties(properties)
        .with_genesis_config_patch(genesis_patch)
        .build()
}

pub(super) fn test_config(node_name: &str, tokio_handle: tokio::runtime::Handle) -> Configuration {
    config_with_spec(node_name, tokio_handle, test_chain_spec())
}

fn config_with_spec(node_name: &str, tokio_handle: tokio::runtime::Handle, spec: crate::chain::ChainSpec) -> Configuration {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system time after unix epoch")
        .as_nanos();
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "gmb-p2p-bad-block-{node_name}-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("create unique p2p bad-block temp base");
    let base_path = BasePath::new(root.clone());
    let mut network = NetworkConfiguration::new(
        node_name,
        "citizenchain-p2p-bad-block-test/0.1",
        Default::default(),
        None,
    );
    network.allow_non_globals_in_dht = true;
    network
        .listen_addresses
        .push("/ip4/127.0.0.1/tcp/0".parse().expect("test listen address"));

    Configuration {
        impl_name: "citizenchain-p2p-bad-block-test".into(),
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
        chain_spec: Box::new(spec),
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
        disable_grandpa: true,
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
    nonce: u32,
) -> <Block as BlockT>::Extrinsic {
    let hex = blockchain_harness::alice_system_remark_extrinsic_hex(
        &format!("{genesis_hash:?}"),
        nonce,
        runtime::VERSION.spec_version,
        runtime::VERSION.transaction_version,
        b"node-guard-p2p-bad-block",
    )
    .expect("build signed remark extrinsic");
    let raw = hex::decode(hex.trim_start_matches("0x")).expect("decode remark extrinsic hex");
    OpaqueExtrinsic::try_from_encoded_extrinsic(&raw).expect("decode opaque remark extrinsic")
}

fn timestamp_extrinsic(now: u64) -> <Block as BlockT>::Extrinsic {
    let xt: runtime::UncheckedExtrinsic = sp_runtime::generic::UncheckedExtrinsic::new_bare(
        runtime::RuntimeCall::Timestamp(runtime::TimestampCall::set { now }),
    )
    .into();
    xt.into()
}

fn storage_value_key(pallet: &[u8], item: &[u8]) -> Vec<u8> {
    [twox_128(pallet).as_slice(), twox_128(item).as_slice()].concat()
}

pub(super) fn legal_remark_block_params(client: &Arc<FullClient>) -> BlockImportParams<Block> {
    let parent_hash = client.info().best_hash;
    let parent_number = client.info().best_number;
    let account = client
        .storage(
            parent_hash,
            &sp_storage::StorageKey(frame_system::Account::<runtime::Runtime>::hashed_key_for(
                Sr25519Keyring::Alice.to_account_id(),
            )),
        )
        .unwrap()
        .unwrap();
    let nonce = nodeclient::codec::decode_account(&account.0).unwrap().nonce;
    let pow_author =
        sr25519::Pair::from_string("//Alice//pow", None).expect("derive test pow author");
    let mut digest = Digest::default();
    digest.push(DigestItem::PreRuntime(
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
        .push(timestamp_extrinsic(
            1_782_950_406_000
                + u64::from(parent_number) * genesis::pow_const::POW_TARGET_BLOCK_TIME_MS,
        ))
        .expect("push timestamp inherent");
    builder
        .push(remark_extrinsic(client.info().genesis_hash, nonce))
        .expect("push signed remark");

    let built = builder.build().expect("build legal remark block");
    let (block, storage_changes) = built.into_inner();
    let (header, body) = block.deconstruct();
    let mut params = BlockImportParams::new(BlockOrigin::NetworkInitialSync, header);
    params.body = Some(body);
    params.state_action = StateAction::ApplyChanges(StorageChanges::Changes(storage_changes));
    params
}

fn mutate_to_self_consistent_guarded_state(
    params: &mut BlockImportParams<Block>,
    client: &Arc<FullClient>,
    backend: &Arc<FullBackend>,
) {
    let parent_hash = *params.header.parent_hash();
    let StateAction::ApplyChanges(StorageChanges::Changes(changes)) = &mut params.state_action
    else {
        panic!("legal remark block must carry precomputed storage changes");
    };
    assert!(
        changes.child_storage_changes.is_empty(),
        "本坏块样本只篡改主存储，若出现 child delta 必须显式扩展重算逻辑"
    );

    // Genesis::CitizenMax 是 NodeGuard 钉死的创世事实之一。 / Genesis::CitizenMax is one of the founding facts nailed by NodeGuard.
    // 这里写入一个自洽但非法的新值，证明 P2P 同步入口不是只靠 state root 拒绝。 / Write a self-coherrent but illegal new value here to prove that the P2P synchronization entrance is not rejected only by state root.
    let guarded_key = storage_value_key(b"Genesis", b"CitizenMax");
    let guarded_value = 1_443_497_379u64.encode();
    if let Some((_, value)) = changes
        .main_storage_changes
        .iter_mut()
        .find(|(key, _)| key == &guarded_key)
    {
        *value = Some(guarded_value);
    } else {
        changes
            .main_storage_changes
            .push((guarded_key, Some(guarded_value)));
    }

    let parent_state = backend
        .state_at(parent_hash, TrieCacheContext::Untrusted)
        .expect("open parent state");
    let state_version = client
        .runtime_api()
        .version(parent_hash)
        .expect("read runtime version")
        .state_version();
    let (bad_root, bad_transaction) = parent_state.full_storage_root(
        changes
            .main_storage_changes
            .iter()
            .map(|(key, value)| (&key[..], value.as_deref())),
        std::iter::empty::<(
            &sp_storage::ChildInfo,
            std::iter::Empty<(&[u8], Option<&[u8]>)>,
        )>(),
        state_version,
    );
    changes.transaction_storage_root = bad_root;
    changes.transaction = bad_transaction;
    params.header.set_state_root(bad_root);
}

/// 在预计算 delta 中直接篡改 manifest；测试随后移除 body，确保 ConstitutionGuard 走 / Directly tamper with manifest in the forecast delta; the test then removes the body to ensure that ConstitutionGuard goes
/// `ApplyChanges(Changes)` 的真实提交前分支，而不是靠执行失败间接拒块。 / The real pre-submission branch of `ApplyChanges(Changes)', instead of indirectly rejecting the block by execution failure.
fn mutate_precomputed_manifest(params: &mut BlockImportParams<Block>, client: &Arc<FullClient>) {
    let parent_hash = *params.header.parent_hash();
    let StateAction::ApplyChanges(StorageChanges::Changes(changes)) = &mut params.state_action
    else {
        panic!("legal remark block must carry precomputed storage changes");
    };
    let key = nodeguard::constitution::storage_key::manifest();
    let mut value = client
        .storage(parent_hash, &sp_storage::StorageKey(key.clone()))
        .expect("read parent manifest")
        .expect("parent manifest exists")
        .0;
    value[0] ^= 1;
    if let Some((_, existing)) = changes
        .main_storage_changes
        .iter_mut()
        .find(|(existing_key, _)| existing_key == &key)
    {
        *existing = Some(value);
    } else {
        changes.main_storage_changes.push((key, Some(value)));
    }
    params.body = None;
}

fn seal_with_valid_pow(params: &mut BlockImportParams<Block>, client: &Arc<FullClient>) {
    let parent_hash = *params.header.parent_hash();
    let pre_hash = params.header.hash();
    let difficulty = nodemining::pow::SimplePow::new(client.clone())
        .difficulty(parent_hash)
        .expect("read parent pow difficulty");
    let nonce = (0u64..)
        .find(|nonce| hash_meets_difficulty(&pow_hash(pre_hash.as_ref(), *nonce), difficulty))
        .expect("difficulty is finite in test genesis");
    let pow_author =
        sr25519::Pair::from_string("//Alice//pow", None).expect("derive test pow author");
    let signature = pow_author.sign(pre_hash.as_ref());
    params
        .post_digests
        .push(DigestItem::Seal(POW_ENGINE_ID, (nonce, signature).encode()));
}

fn import_bad_block_without_node_guard(
    block_import: sc_consensus_grandpa::GrandpaBlockImport<
        FullBackend,
        Block,
        FullClient,
        FullSelectChain,
    >,
    select_chain: FullSelectChain,
    client: &Arc<FullClient>,
    backend: &Arc<FullBackend>,
) -> <Block as BlockT>::Hash {
    let algorithm = nodemining::pow::SimplePow::new(client.clone());
    let raw_pow_import = PowBlockImport::new(
        block_import,
        client.clone(),
        algorithm,
        0,
        select_chain,
        |_, ()| async {
            let timestamp = sp_timestamp::InherentDataProvider::from_system_time();
            Ok((timestamp,))
        },
    );
    let mut params = legal_remark_block_params(client);
    mutate_to_self_consistent_guarded_state(&mut params, client, backend);
    seal_with_valid_pow(&mut params, client);
    let bad_hash = params.post_hash();
    params.post_hash = Some(bad_hash);
    params.insert_intermediate(
        sc_consensus_pow::INTERMEDIATE_KEY,
        sc_consensus_pow::PowIntermediate::<U256> { difficulty: None },
    );
    let result = futures::executor::block_on(raw_pow_import.import_block(params))
        .expect("raw pow import should accept self-consistent bad block");
    assert!(
        matches!(
            result,
            ImportResult::Imported(_) | ImportResult::AlreadyInChain
        ),
        "恶意节点底层导入必须先接受坏块，实际结果: {result:?}"
    );
    assert_eq!(
        client.info().best_number,
        1,
        "恶意节点必须把坏块作为 best，才能通过 P2P 暴露给诚实节点"
    );
    bad_hash
}

fn start_test_node(
    mut config: Configuration,
    import_bad_before_network: bool,
) -> (TestNode, Option<<Block as BlockT>::Hash>) {
    start_network_node(config, import_bad_before_network, false)
}

fn start_network_node(
    mut config: Configuration,
    import_bad_before_network: bool,
    recovery: bool,
) -> (TestNode, Option<<Block as BlockT>::Hash>) {
    let tls_cert = nodedesktop::certificate::load_or_generate_tls_cert(config.base_path.path())
        .expect("load or generate test TLS certificate");
    config.network.tls_private_key_der = Some(tls_cert.private_key_der);
    config.network.tls_certificate_chain_der = Some(tls_cert.certificate_chain_der);

    let sc_service::PartialComponents {
        client,
        backend,
        task_manager,
        import_queue,
        transaction_pool,
        select_chain,
        other: (block_import, grandpa_link, _telemetry),
        ..
    } = if recovery { crate::service::new_partial(&config) } else { new_partial_for_test(&config) }
        .expect("create partial service");
    let queue = sc_consensus::ImportQueue::service(&import_queue);

    let bad_hash = import_bad_before_network.then(|| {
        import_bad_block_without_node_guard(block_import, select_chain, &client, &backend)
    });

    let mut net_config = sc_network::config::FullNetworkConfiguration::<
        Block,
        <Block as BlockT>::Hash,
        NetworkBackend,
    >::new(&config.network, config.prometheus_registry().cloned());
    let metrics =
        crate::service::NetworkBackend::register_notification_metrics(config.prometheus_registry());
    let peer_store_handle = net_config.peer_store_handle();
    let grandpa_protocol_name = sc_consensus_grandpa::protocol_standard_name(
        &client
            .block_hash(0)
            .ok()
            .flatten()
            .expect("genesis block exists"),
        &config.chain_spec,
    );
    let (grandpa_protocol_config, _grandpa_notification_service) =
        sc_consensus_grandpa::grandpa_peers_set_config::<_, NetworkBackend>(
            grandpa_protocol_name,
            metrics.clone(),
            peer_store_handle,
        );
    net_config.add_notification_protocol(grandpa_protocol_config);
    let warp_sync = Arc::new(sc_consensus_grandpa::warp_proof::NetworkProvider::new(
        backend.clone(),
        grandpa_link.shared_authority_set().clone(),
        Vec::new(),
    ));

    let (network, _system_rpc_tx, _tx_handler_controller, sync) =
        sc_service::build_network(sc_service::BuildNetworkParams {
            config: &config,
            net_config,
            client: client.clone(),
            transaction_pool: transaction_pool.clone(),
            spawn_handle: task_manager.spawn_handle(),
            spawn_essential_handle: task_manager.spawn_essential_handle(),
            import_queue,
            block_announce_validator_builder: None,
            warp_sync_config: Some(WarpSyncConfig::WithProvider(warp_sync)),
            block_relay: None,
            metrics,
        })
        .expect("build test network");

    (
        TestNode {
            proposals: PoolProposals {
                spawn: task_manager.spawn_handle(),
                client: client.clone(),
                pool: transaction_pool.clone(),
            },
            queue,
            config,
            client,
            backend: Arc::downgrade(&backend),
            network,
            sync,
            _task_manager: task_manager,
        },
        bad_hash,
    )
}

async fn wait_until(label: &str, timeout: Duration, mut predicate: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if predicate() {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "等待 {label} 超时");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn wait_until_peer_reports_bad_best(honest: &TestNode, bad_hash: <Block as BlockT>::Hash) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let peers = honest
            .sync
            .peers_info()
            .await
            .expect("read honest peer info");
        if peers
            .iter()
            .any(|(_, info)| info.best_number >= 1 && info.best_hash == bad_hash)
        {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "诚实节点未观察到恶意 peer 的 block#1 坏块状态, peers={}",
            peers.len()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn first_listen_address(node: &TestNode) -> MultiaddrWithPeerId {
    let address = node
        .network
        .listen_addresses()
        .into_iter()
        .next()
        .expect("test node must publish a listen address");
    MultiaddrWithPeerId {
        multiaddr: address,
        peer_id: node.network.local_peer_id(),
    }
}

#[test]
fn constitution_guard_rejects_manifest_delta_and_then_accepts_legal_delta() {
    if skip_without_wasm_binary(
        "constitution_guard_rejects_manifest_delta_and_then_accepts_legal_delta",
    ) {
        return;
    }
    let runtime = tokio::runtime::Runtime::new().expect("create tokio runtime");
    let config = test_config("constitution-guard-direct", runtime.handle().clone());
    let base_path = config.base_path.path().to_path_buf();
    let sc_service::PartialComponents {
        client,
        backend,
        task_manager,
        ..
    } = new_partial_for_test(&config).expect("create partial service");
    let inner = crate::service::p2p_bad_block_tests::CountingImport::default();
    let imports = inner.imports.clone();
    let backend_released = Arc::downgrade(&backend);
    let guard = nodeguard::constitution::guard::ConstitutionGuard::new(
        inner,
        client.clone(),
        backend,
        nodeguard::guard::testing::TestGenesisIdentity::genesis_state(config.chain_spec.as_ref()),
    );

    let mut malicious = legal_remark_block_params(&client);
    mutate_precomputed_manifest(&mut malicious, &client);
    let rejected = runtime
        .block_on(guard.import_block(malicious))
        .expect("constitution guard rejection result");
    assert_eq!(rejected, ImportResult::KnownBad);
    assert_eq!(imports.load(Ordering::SeqCst), 0);
    assert_eq!(client.info().best_number, 0);

    // 同一个无状态守卫拒绝非法块后，下一份合法预计算 delta 仍能委派，节点无需重启。 / After the same stateless guard rejects the illegal block, the next legal precalculation delta can still be delegated, and the node does not need to be restarted.
    let mut legal = legal_remark_block_params(&client);
    legal.body = None;
    let accepted = runtime
        .block_on(guard.import_block(legal))
        .expect("legal import after manifest rejection");
    assert_eq!(accepted, ImportResult::AlreadyInChain);
    assert_eq!(imports.load(Ordering::SeqCst), 1);
    assert_eq!(client.info().best_number, 0);

    let released = Arc::downgrade(&client);
    drop(guard);
    drop(client);
    let tasks = task_manager.into_task_registry();
    runtime.block_on(wait_until(
        "守卫测试任务及数据库释放",
        Duration::from_secs(10),
        || {
            tasks.running_tasks().is_empty()
                && released.upgrade().is_none()
                && backend_released.upgrade().is_none()
        },
    ));
    std::fs::remove_dir_all(base_path).expect("remove constitution guard test temp base");
}

#[test]
fn p2p_sync_rejects_self_consistent_bad_node_guard_block() {
    if skip_without_wasm_binary("p2p_sync_rejects_self_consistent_bad_node_guard_block") {
        return;
    }
    let runtime = tokio::runtime::Runtime::new().expect("create tokio runtime");
    runtime.block_on(async {
        let malicious_config = test_config("p2p-bad-malicious", runtime.handle().clone());
        let honest_config = test_config("p2p-bad-honest", runtime.handle().clone());
        let (malicious, bad_hash) = start_test_node(malicious_config, true);
        let bad_hash = bad_hash.expect("malicious node imported bad block");
        let (honest, _) = start_test_node(honest_config, false);

        wait_until("恶意节点监听地址", Duration::from_secs(10), || {
            !malicious.network.listen_addresses().is_empty()
        })
        .await;
        let malicious_addr = first_listen_address(&malicious);
        honest
            .network
            .add_reserved_peer(malicious_addr)
            .expect("connect honest node to malicious peer");

        wait_until("P2P 已连接", Duration::from_secs(20), || {
            honest.sync.num_connected_peers() > 0 && malicious.sync.num_connected_peers() > 0
        })
        .await;

        malicious.sync.announce_block(bad_hash, None);

        wait_until_peer_reports_bad_best(&honest, bad_hash).await;
        tokio::time::sleep(Duration::from_secs(2)).await;

        assert_eq!(
            honest.client.info().best_number,
            0,
            "诚实节点不得把违反 NodeGuard 永久规则的 P2P 坏块设为 best"
        );
        assert!(
            honest
                .client
                .header(bad_hash)
                .expect("query honest client for bad hash")
                .is_none(),
            "诚实节点数据库不得保存 P2P 坏块 header"
        );
        assert_eq!(
            malicious.client.info().best_number,
            1,
            "恶意节点样本必须保持可服务坏块，避免测试退化为空同步"
        );
        assert!(
            malicious
                .config
                .base_path
                .path()
                .starts_with(std::env::temp_dir().canonicalize().unwrap()),
            "测试节点必须只使用临时目录"
        );
        assert!(
            honest
                .config
                .base_path
                .path()
                .starts_with(std::env::temp_dir().canonicalize().unwrap()),
            "测试节点必须只使用临时目录"
        );
        let malicious_base = malicious.config.base_path.path().to_path_buf();
        let honest_base = honest.config.base_path.path().to_path_buf();
        for node in [honest, malicious] {
            let released = Arc::downgrade(&node.client);
            let backend_released = node.backend.clone();
            let tasks = node.stop();
            wait_until(
                "P2P测试任务及数据库释放",
                Duration::from_secs(10),
                || {
                    tasks.running_tasks().is_empty()
                        && released.upgrade().is_none()
                        && backend_released.upgrade().is_none()
                },
            )
            .await;
        }
        std::fs::remove_dir_all(honest_base).expect("remove honest test temp base");
        std::fs::remove_dir_all(malicious_base).expect("remove malicious test temp base");
    });
}

/// 使用产品参数入口而非手写归档配置，真实执行257个含用户交易的最终块后重开同库。 / Use the product parameter entrance instead of handwritten archiving configuration, and reopen the same library after really executing 257 final blocks containing user transactions.
#[cfg(feature = "runtime-tests")]
#[test]
fn archive_default_survives_257_finalized_blocks_and_restart() {
    pruning_finalized_blocks_and_restart(false);
}

#[cfg(feature = "runtime-tests")]
#[test]
fn pruned_128_discards_old_state_and_body_but_keeps_headers_and_current_state() {
    pruning_finalized_blocks_and_restart(true);
}

#[cfg(feature = "runtime-tests")]
fn pruning_finalized_blocks_and_restart(pruned: bool) {
    use sc_cli::CliConfiguration;
    use sc_client_api::backend::Finalizer;
    use sc_client_api::BlockBackend;
    assert!(
        runtime::WASM_BINARY.is_some(),
        "归档整链回归必须内置本轮测试WASM"
    );
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut config = test_config(if pruned {"pruned-restart"} else {"archive-restart"}, rt.handle().clone());
    let root = config.base_path.path().to_path_buf();
    let args = if pruned {vec!["node","--tmp","--state-pruning=128","--blocks-pruning=128"]} else {vec!["node","--tmp"]};
    let cli = crate::cli::Cli::parse_archive_from(args).unwrap();
    let defaults = cli
        .run
        .create_configuration(&cli, rt.handle().clone())
        .unwrap();
    config.state_pruning = defaults.state_pruning;
    config.blocks_pruning = defaults.blocks_pruning;
    // 仅隔离夹具降低PoW工作量，全部签名、执行、两类守卫及真实数据库导入保持。 / Only isolate fixtures to reduce the workload of PoW, and all signatures, executions, two types of guards and real database import and maintenance.
    let mut storage = config
        .chain_spec
        .as_storage_builder()
        .build_storage()
        .unwrap();
    storage.top.insert(
        storage_value_key(b"Difficulty", b"CurrentDifficulty"),
        1u64.encode(),
    );
    config.chain_spec.set_storage(storage);
    let mut partial = {
        let _enter = rt.enter();
        new_partial_for_test(&config).unwrap()
    };
    assert_eq!(
        nodemining::pow::SimplePow::new(partial.client.clone())
            .difficulty(partial.client.info().genesis_hash)
            .unwrap(),
        U256::one(),
        "隔离夹具必须实际设置低PoW难度，不能仅写入无效存储键"
    );
    let identity =
        nodeguard::guard::testing::TestGenesisIdentity::from_chain_spec(config.chain_spec.as_ref())
            .unwrap();
    let genesis =
        nodeguard::guard::testing::TestGenesisIdentity::genesis_state(config.chain_spec.as_ref());
    let raw = PowBlockImport::new(
        partial.other.0.clone(),
        partial.client.clone(),
        nodemining::pow::SimplePow::new(partial.client.clone()),
        0,
        partial.select_chain.clone(),
        |_, ()| async { Ok((sp_timestamp::InherentDataProvider::from_system_time(),)) },
    );
    let inner = nodeguard::guard::NodeGuard::new_for_test(
        raw,
        partial.client.clone(),
        partial.backend.clone(),
        identity,
        genesis.clone(),
    );
    let importer = nodeguard::constitution::guard::ConstitutionGuard::new(
        inner,
        partial.client.clone(),
        partial.backend.clone(),
        genesis,
    );
    let initial_hash = partial.client.info().genesis_hash;
    let law = sp_storage::StorageKey(nodeguard::constitution::storage_key::law(0));
    let initial_law = partial.client.storage(initial_hash, &law).unwrap().unwrap();
    let mut first = initial_hash;
    let mut second = initial_hash;
    let count = if pruned {129} else {257};
    println!("SDK模式重启：开始{count}个真实执行块，pruned={pruned}");
    for number in 1..=count {
        let mut params = legal_remark_block_params(&partial.client);
        seal_with_valid_pow(&mut params, &partial.client);
        let hash = params.post_hash();
        params.post_hash = Some(hash);
        params.insert_intermediate(
            sc_consensus_pow::INTERMEDIATE_KEY,
            sc_consensus_pow::PowIntermediate::<U256> { difficulty: None },
        );
        let result = rt.block_on(importer.import_block(params)).unwrap();
        assert!(
            matches!(result, ImportResult::Imported(_)),
            "合法归档块{number}导入失败:{result:?}"
        );
        partial.client.finalize_block(hash, None, true).unwrap();
        assert_eq!(partial.client.info().finalized_number, number);
        if number == 1 {
            first = hash;
        } else if number == 2 {
            second = hash;
        }
        if number % 64 == 0 {
            println!("归档重启：已最终确定{number}块");
        }
    }
    let check = |partial: &crate::service::Service| {
        assert!(partial.client.header(first).unwrap().is_some());
        let best=partial.client.info().best_hash;
        assert_eq!(partial.client.storage(best,&law).unwrap(),Some(initial_law.clone()));
        if pruned {
            // 高度 129 时，第 1 块已出窗口，第 2 块仍在 128 块窗口内。
            assert!(partial.client.storage(first, &law).is_err(), "窗口外状态应由 SDK 剪裁");
            assert!(partial.client.block_body(first).unwrap().is_none(), "窗口外正文应由 SDK 剪裁");
            assert_eq!(partial.client.storage(second, &law).unwrap(), Some(initial_law.clone()));
            assert!(partial.client.block_body(second).unwrap().is_some(), "窗口内最早的正文应保留");
        } else {
            assert_eq!(partial.client.storage(initial_hash,&law).unwrap(),Some(initial_law.clone()));
            assert!(partial.client.block_body(first).unwrap().is_some());
        }
    };
    check(&partial);
    drop(importer);
    crate::service::testing::stop_partial(partial, &rt);
    partial = {
        let _enter = rt.enter();
        new_partial_for_test(&config).unwrap()
    };
    assert_eq!(partial.client.info().finalized_number, count);
    assert_eq!(partial.client.info().genesis_hash, initial_hash);
    check(&partial);
    crate::service::testing::stop_partial(partial, &rt);
    drop(config);
    std::fs::remove_dir_all(root).unwrap();
    println!("SDK模式重启：{count}个最终块、保存范围、同库重启及清场全部通过，pruned={pruned}");
}

/// 三个全节点各自打开隔离的最终链副本，只有第一个从夹具读入新区块。
/// Three full nodes use separate finalized database copies. Only the source sees the new block fixture.
#[test]
#[ignore = "requires three private copies of the finalized #1679 archive"]
fn recovery_full_network() {
    recovery_network(false);
}

/// 从真实交易池主动打包，隔离环境没有对外引导节点。 / Build from the real pool with no external bootnodes.
#[test]
#[ignore = "requires isolated #1679 archives and a signed transfer"]
fn recovery_pool_network() {
    recovery_network(true);
}

async fn propose_recovery_block(source: &mut TestNode, lab: &std::path::Path) -> (Block, runtime::opaque::Header) {
    use codec::DecodeAll;
    use sc_transaction_pool_api::{TransactionPool, TransactionSource};
    use sp_consensus::{Environment, Proposer};
    let parent = source.client.info().best_hash;
    let header = source.client.header(parent).unwrap().unwrap();
    let raw = std::fs::read(lab.join("transfer.bin")).unwrap();
    let transfer = OpaqueExtrinsic::decode_all(&mut raw.as_slice()).unwrap();
    let hash = source.proposals.pool.submit_one(parent, TransactionSource::External, transfer.clone()).await.unwrap();
    assert_eq!(hash.as_bytes(), &blake2_256(&raw));
    assert_eq!(source.proposals.pool.status().ready, 1);
    let miner = sr25519::Pair::generate().0;
    let mut args = sp_consensus::ProposeArgs::default();
    args.inherent_digests.push(DigestItem::PreRuntime(POW_ENGINE_ID, miner.public().encode()));
    args.inherent_data.put_data(sp_timestamp::INHERENT_IDENTIFIER, &1797880492000u64).unwrap();
    let start = std::time::Instant::now();
    let block = source.proposals.init(&header).await.unwrap().propose(args).await.unwrap().block;
    eprintln!("pool proposal elapsed {:?}, transaction {hash:?}", start.elapsed());
    assert_eq!(block.extrinsics.len(), 2);
    assert_eq!(block.extrinsics[1], transfer);
    assert_eq!(*block.header.parent_hash(), parent);
    assert_eq!(*block.header.number(), 1680);
    let difficulty = nodemining::pow::SimplePow::new(source.client.clone()).difficulty(parent).unwrap();
    let pre_hash = block.header.hash();
    let nonce = (0u64..).find(|n| hash_meets_difficulty(&pow_hash(pre_hash.as_ref(), *n), difficulty)).unwrap();
    let mut sealed = block.header.clone();
    sealed.digest_mut().push(DigestItem::Seal(POW_ENGINE_ID, (nonce, miner.sign(pre_hash.as_ref())).encode()));
    std::fs::write(lab.join("block.bin"), block.encode()).unwrap();
    std::fs::write(lab.join("sealed.bin"), sealed.encode()).unwrap();
    (block, sealed)
}

fn recovery_network(from_pool: bool) {
    use codec::DecodeAll;
    use sc_client_api::BlockBackend;
    use sc_service::ChainSpec as _;
    let lab = std::path::PathBuf::from(std::env::var_os("LAB").unwrap()).canonicalize().unwrap();
    let bundle = std::path::PathBuf::from(std::env::var_os("RESCUE_BUNDLE").unwrap());
    let read = |name: &str| std::fs::read(bundle.join(name)).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let launch = |name: &str| {
            let mut doc: serde_json::Value = serde_json::from_slice(&read("rescue.json")).unwrap();
            doc["bootNodes"] = serde_json::json!([]);
            doc["telemetryEndpoints"] = serde_json::Value::Null;
            doc["protocolId"] = serde_json::json!("citizen-recovery-lab");
            let spec = crate::chain::ChainSpec::from_json_bytes(serde_json::to_vec(&doc).unwrap()).unwrap();
            assert!(spec.boot_nodes().is_empty());
            let mut cfg = config_with_spec(name,rt.handle().clone(),spec);
            let path = lab.join(name);
            assert_eq!(path.canonicalize().unwrap(),path);
            assert!(path.join("CURRENT").is_file());
            cfg.database = DatabaseSource::RocksDb {path,cache_size:128};
            cfg.state_pruning=Some(PruningMode::ArchiveCanonical);
            let node=start_network_node(cfg,false,true).0;
            assert_eq!(node.client.info().finalized_number,1679);
            assert_eq!(node.client.info().best_number,1679);
            eprintln!("{name} opened #1679");
            node
        };
        let mut source=launch("source");
        let (block, sealed) = if from_pool {
            propose_recovery_block(&mut source, &lab).await
        } else {
            (Block::decode_all(&mut read("block.bin").as_slice()).unwrap(),
             runtime::opaque::Header::decode_all(&mut read("sealed.bin").as_slice()).unwrap())
        };
        let expected=sealed.hash();
        assert_eq!(*sealed.parent_hash(),source.client.info().best_hash);

        source.queue.import_blocks(BlockOrigin::NetworkBroadcast,vec![sc_consensus::IncomingBlock {
            hash:expected,header:Some(sealed.clone()),body:Some(block.extrinsics.clone()),
            indexed_body:None,justifications:None,origin:None,allow_missing_state:false,
            skip_execution:false,import_existing:false,state:None,
        }]);
        wait_until("source #1680", Duration::from_secs(1800),||source.client.info().best_hash==expected).await;
        eprintln!("source imported {expected:?}");
        let a=launch("follower-a");
        let b=launch("follower-b");
        for node in [&a,&b] {
            node.network.add_reserved_peer(first_listen_address(&source)).unwrap();
        }
        wait_until("connected",Duration::from_secs(90),||source.sync.num_connected_peers()>=2).await;
        source.sync.announce_block(expected,None);
        wait_until("sync #1680",Duration::from_secs(1800),||[&a,&b].iter().all(|n|n.client.info().best_hash==expected)).await;
        for node in [&source,&a,&b] {
            assert_eq!(node.client.header(expected).unwrap().unwrap(),sealed);
            assert_eq!(node.client.block_body(expected).unwrap().unwrap(),block.extrinsics);
            assert_eq!(node.client.runtime_api().version(expected).unwrap().spec_version,14);
            eprintln!("synced {:?} {:?}",node.client.info().best_hash,sealed.state_root());
        }
        for node in [source,a,b] {node.stop();}
    });
}

/// 从存档逐块执行正式历史，验证替代代码仅在指定父状态生效。
/// Execute canonical history and check the substitute boundary at its parent state.
#[test]
#[ignore = "requires an isolated canonical archive and the checked substitute"]
fn recovery_history() {
    use sc_client_api::BlockBackend;
    let lab = std::path::PathBuf::from(std::env::var_os("LAB").unwrap());
    let bundle = std::path::PathBuf::from(std::env::var_os("RESCUE_BUNDLE").unwrap());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _handle = rt.enter();
    let spec = crate::chain::chain_config_from_bytes(&std::fs::read(bundle.join("rescue.json")).unwrap()).unwrap();
    let mut config = config_with_spec("history",rt.handle().clone(),spec);
    let path = lab.join("archive");
    assert!(path.join("CURRENT").is_file());
    config.database = DatabaseSource::RocksDb { path,cache_size:128 };
    config.state_pruning = Some(PruningMode::ArchiveCanonical);
    let partial = crate::service::new_partial(&config).unwrap();
    let client = &partial.client;
    assert_eq!(client.info().finalized_number,1679);
    let head = client.info().finalized_hash;
    assert_eq!(client.code_at(head).unwrap(),std::fs::read(bundle.join("artifact/runtime.compact.compressed.wasm")).unwrap());
    let key=sp_core::storage::StorageKey(b":code".to_vec());
    assert_eq!(client.storage(head,&key).unwrap().unwrap().0,std::fs::read(bundle.join("original.wasm")).unwrap());
    let mut parent=client.info().genesis_hash;
    for n in 1..=1679 {
        let hash=client.hash(n).unwrap().unwrap();
        let mut header=client.header(hash).unwrap().unwrap();
        assert_eq!(header.hash(),hash);
        assert_eq!(*header.parent_hash(),parent);
        assert!(matches!(header.digest_mut().pop(),Some(DigestItem::Seal(POW_ENGINE_ID,_))));
        let extrinsics=client.block_body(hash).unwrap().unwrap();
        let block=Block {header,extrinsics};
        client.runtime_api().execute_block(parent,block.into()).unwrap_or_else(|e|panic!("history #{n} {e:?}"));
        parent=hash;
        if n%100==0 || n==1679 {eprintln!("replayed #{n} {hash:?}");}
    }
    assert_eq!(parent,head);
}

/// 同一替代记录对 v14 生效，对 v15 直接使用链上原码。 / The same mapping selects v14 only.
#[test]
#[ignore = "requires isolated v14 and v15 code fixtures"]
fn recovery_version_exit() {
    use sc_service::ChainSpec as _;
    let lab = std::path::PathBuf::from(std::env::var_os("LAB").unwrap());
    let bundle = std::path::PathBuf::from(std::env::var_os("RESCUE_BUNDLE").unwrap());
    let rt=tokio::runtime::Runtime::new().unwrap();
    let _handle=rt.enter();
    for version in [14,15] {
        let mut doc:serde_json::Value=serde_json::from_slice(&std::fs::read(bundle.join("rescue.json")).unwrap()).unwrap();
        let substitute=doc["codeSubstitutes"]["1679"].clone();
        doc["codeSubstitutes"]=serde_json::json!({"0":substitute});
        let mut spec=crate::chain::ChainSpec::from_json_bytes(serde_json::to_vec(&doc).unwrap()).unwrap();
        let mut storage=spec.as_storage_builder().build_storage().unwrap();
        let original=std::fs::read(if version==14 {bundle.join("original.wasm")} else {lab.join("artifact/runtime.compact.compressed.wasm")}).unwrap();
        storage.top.insert(b":code".to_vec(),original.clone());
        spec.set_storage(storage);
        let config=config_with_spec("exit",rt.handle().clone(),spec);
        let executor=nodeclient::types::Executor::new(sc_service::new_wasm_executor::<sp_io::SubstrateHostFunctions>(&config.executor));
        let (client, _backend, _keystore, _manager)=sc_service::new_full_parts::<Block,runtime::apis::RuntimeApi,_>(&config,None,executor,vec![]).unwrap();
        let hash=client.info().genesis_hash;
        assert_eq!(client.runtime_api().version(hash).unwrap().spec_version,version);
        let expected=if version==14 {std::fs::read(bundle.join("artifact/runtime.compact.compressed.wasm")).unwrap()} else {original};
        assert_eq!(client.code_at(hash).unwrap(),expected);
        eprintln!("v{version} code selection verified");
    }
}

/// 资源不足不得清除池中交易，空池、过时父块及取消的任务不得生成空块。
/// Keep transactions that cannot fit and reject empty, stale and cancelled proposals.
#[test]
#[ignore = "requires an isolated #1679 archive and a signed transfer"]
fn recovery_pool_boundaries() {
    use codec::DecodeAll;
    use sc_transaction_pool_api::{TransactionPool, TransactionSource};
    use sp_consensus::{Environment, Proposer};
    let lab = std::path::PathBuf::from(std::env::var_os("LAB").unwrap()).canonicalize().unwrap();
    let path = lab.join("limits");
    assert_eq!(path.canonicalize().unwrap(), path);
    assert!(path.join("CURRENT").is_file());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut config = config_with_spec("limits", rt.handle().clone(), crate::chain::chain_config().unwrap());
    config.database = DatabaseSource::RocksDb { path, cache_size: 128 };
    config.state_pruning = Some(PruningMode::ArchiveCanonical);
    let partial = {
        let _entered = rt.enter();
        crate::service::new_partial(&config).unwrap()
    };
    rt.block_on(async {
        let mut factory = PoolProposals {
            spawn: partial.task_manager.spawn_handle(),
            client: partial.client.clone(),
            pool: partial.transaction_pool.clone(),
        };
        let parent = factory.client.info().best_hash;
        let header = factory.client.header(parent).unwrap().unwrap();
        assert_eq!(*header.number(), 1679);
        let miner = sr25519::Pair::generate().0;
        let args = || {
            let mut args = sp_consensus::ProposeArgs::default();
            args.inherent_digests.push(DigestItem::PreRuntime(POW_ENGINE_ID, miner.public().encode()));
            args.inherent_data.put_data(sp_timestamp::INHERENT_IDENTIFIER, &1797880492000u64).unwrap();
            args
        };
        let previous = factory.client.header(*header.parent_hash()).unwrap().unwrap();
        let stale = factory.init(&previous).await.unwrap().propose(args()).await;
        assert!(stale.err().unwrap().to_string().contains("父块"));
        let (sender, receiver) = futures::channel::oneshot::channel();
        drop(receiver);
        let cancelled = factory.init(&header).await.unwrap().build(args(), &sender).await;
        assert!(cancelled.err().unwrap().to_string().contains("取消"));
        assert_eq!(factory.pool.status().ready, 0);
        let empty = factory.init(&header).await.unwrap().propose(args()).await;
        assert!(empty.err().unwrap().to_string().contains("没有可打包"));
        let raw = std::fs::read(lab.join("transfer.bin")).unwrap();
        let transfer = OpaqueExtrinsic::decode_all(&mut raw.as_slice()).unwrap();
        factory.pool.submit_one(parent, TransactionSource::External, transfer.clone()).await.unwrap();
        assert!(factory.pool.submit_one(parent, TransactionSource::External, transfer).await.is_err());
        let mut limited = args();
        limited.block_size_limit = Some(1);
        let oversized = factory.init(&header).await.unwrap().propose(limited).await;
        assert!(oversized.err().unwrap().to_string().contains("没有可打包"));
        assert_eq!(factory.pool.status().ready, 1);
        assert_eq!(factory.client.info().best_hash, parent);
    });
    crate::service::testing::stop_partial(partial, &rt);
}
