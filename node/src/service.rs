//! 装配PoW出块、GRANDPA最终性、网络、RPC及全节点后台任务。 / Assemble PoW block, GRANDPA finality, network, RPC and full-node background tasks.

#![allow(clippy::result_large_err)]
use runtime;

use codec::Encode;
use frame_metadata::RuntimeMetadata;
use futures::FutureExt;
use nodeclient::codec::decode_runtime_metadata;
use nodeclient::network::LocalNetworkReader;
use nodeclient::types::{FullBackend, FullClient, FullSelectChain};
use nodemining::cpu::cpu_hashrate;
use nodemining::cpu::start_cpu_miner;
use nodemining::pow::POW_AUTHOR_KEY_TYPE;
use runtime::apis::RuntimeApi;
use runtime::opaque::Block;
use sc_client_api::Backend;
use sc_client_api::BlockBackend;
use sc_client_api::HeaderBackend;
use sc_client_api::StorageProvider;
#[cfg(test)]
use sc_consensus_pow::PowAlgorithm;
use sc_consensus_pow::PowBlockImport;
use sc_network::NetworkBackend as _;
use sc_service::error::Error as ServiceError;
use sc_service::Configuration;
use sc_service::TaskManager;
use sc_service::WarpSyncConfig;
use sc_telemetry::Telemetry;
use sc_telemetry::TelemetryWorker;
use sc_transaction_pool_api::OffchainTransactionPoolFactory;
use sp_api::Core as _;
use sp_api::Metadata as _;
use sp_api::ProvideRuntimeApi as _;
use sp_consensus::NoNetwork;
use sp_consensus::SyncOracle;
use sp_core::sr25519;
use sp_crypto_hashing::blake2_256;

/// 沿用SDK无效交易接口，只封禁责任哈希；被联动移出的依赖交易重新验证。 / Ban only the offending hash and revalidate dependents removed by the SDK.
async fn invalidate_upgrade<P>(pool: &P, parent: runtime::Hash, hash: runtime::Hash) -> Result<usize, String>
where
    P: sc_transaction_pool_api::TransactionPool<Block = Block, Hash = runtime::Hash>,
{
    use sc_transaction_pool_api::{InPoolTransaction, TransactionSource};
    let removed = pool.report_invalid(Some(parent), [(hash, None)].into_iter().collect()).await;
    let dependents = removed.iter().filter(|tx| *tx.hash() != hash)
        .map(|tx| (**tx.data()).clone()).collect::<Vec<_>>();
    let count = dependents.len();
    if count > 0 {
        let results = pool.submit_at(parent, TransactionSource::External, dependents).await
            .map_err(|_| "非法WASM已移除，但依赖交易重新验证不可用".to_string())?;
        if results.iter().any(Result::is_err) {
            return Err("非法WASM已移除，部分依赖交易未通过重新验证".into());
        }
    }
    log::warn!(target: "node-guard", "非法WASM已从交易池移除并禁入: {hash:?}；重新验证依赖交易{count}笔");
    Ok(count)
}

fn upgrade_rejection(
    client: Arc<FullClient>,
    pool: Arc<sc_transaction_pool::TransactionPoolHandle<Block, FullClient>>,
) -> nodeguard::guard::UpgradeRejection {
    Arc::new(move |parent, hash| {
        let pool = pool.clone();
        let client = client.clone();
        Box::pin(async move {
            if client.info().best_hash != parent { return; }
            if let Err(reason) = invalidate_upgrade(&*pool, parent, hash).await {
                log::error!(target: "node-guard", "{reason}；责任交易{hash:?}");
            }
        })
    })
}

/// 本地挖矿不能把KnownBad当成SDK的Ok成功；网络导入仍保留原拒块语义。 / A locally rejected block must not be counted as an SDK mining success.
struct MiningImport<I>(I);

#[jsonrpsee::core::async_trait]
impl<I> sc_consensus::BlockImport<Block> for MiningImport<I>
where
    I: sc_consensus::BlockImport<Block, Error = sp_consensus::Error> + Send + Sync,
{
    type Error = sp_consensus::Error;

    async fn check_block(&self, params: sc_consensus::BlockCheckParams<Block>) -> Result<sc_consensus::ImportResult, Self::Error> {
        self.0.check_block(params).await
    }

    async fn import_block(&self, params: sc_consensus::BlockImportParams<Block>) -> Result<sc_consensus::ImportResult, Self::Error> {
        match self.0.import_block(params).await? {
            sc_consensus::ImportResult::KnownBad => Err(sp_consensus::Error::ClientImport("本地候选块已被守卫拒绝".into())),
            result => Ok(result),
        }
    }
}
use sp_keystore::Keystore;
use sp_storage::StorageKey;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

const POW_MINING_TIMEOUT_SECS: u64 = 2;

const GRANDPA_JUSTIFICATION_PERIOD: u32 = 1;

/// Ethereum方法只在Runtime实际注册Revive时初始化；创世旧版只提供原生TLS RPC。 / The Ethereum method is only initialized when Runtime actually registers Revive; the old version of Genesis only provides native TLS RPC.
fn ethereum_rpc_available(metadata: &[u8], spec_version: u32) -> Result<bool, String> {
    let has_revive = match decode_runtime_metadata(metadata)? {
        RuntimeMetadata::V14(value) => value.pallets.iter().any(|pallet| pallet.name == "Revive"),
        RuntimeMetadata::V15(value) => value.pallets.iter().any(|pallet| pallet.name == "Revive"),
        RuntimeMetadata::V16(value) => value.pallets.iter().any(|pallet| pallet.name == "Revive"),
        _ => unreachable!("元数据版本已校验"),
    };
    if has_revive {
        return Ok(true);
    }
    if spec_version == 0 {
        return Ok(false);
    }
    Err("运行期Runtime缺少必需的Revive，拒绝启动Ethereum RPC".into())
}

/// 返回 (pre_digest 编码字节, 矿工公钥)。 / Return (pre_digest encoding byte, miner public key).
/// pre_digest 中存储的是 sr25519 公钥而非 AccountId，配合 seal 中的签名实现密码学绑定。 / The sr25519 public key is stored in pre_digest, not the AccountId, and the signature in the seal realizes cryptographic binding.
fn author_pre_digest(keystore: &sp_keystore::KeystorePtr) -> Option<(Vec<u8>, sr25519::Public)> {
    let keys = keystore.sr25519_public_keys(POW_AUTHOR_KEY_TYPE);
    let author_public = keys.into_iter().next()?;
    Some((author_public.encode(), author_public))
}

fn ensure_powr_key(keystore: &sp_keystore::KeystorePtr) -> Result<(), ServiceError> {
    let keys = keystore.sr25519_public_keys(POW_AUTHOR_KEY_TYPE);
    if !keys.is_empty() {
        return Ok(());
    }
    // 传 None 让 Substrate 生成 BIP39 助记词并写入 keystore 磁盘文件， / Pass None to let Substrate generate BIP39 mnemonic phrase and write it to the keystore disk file,
    // 节点桌面端后续能读取同一把密钥来签名绑定交易。 / The node desktop terminal can read the same key to sign and bind the transaction in the future.
    // 注意：传 Some(suri) 只存内存不写磁盘，重启后丢失。 / Note: Some(suri) only stores memory without writing disk, and it will be lost after restarting.
    keystore
        .sr25519_generate_new(POW_AUTHOR_KEY_TYPE, None)
        .map_err(|e| ServiceError::Other(format!("failed to generate powr key: {e}")))?;
    Ok(())
}

type RpcTaskError = Box<dyn std::error::Error + Send + Sync>;

/// 初始化和历史解码可能同步执行Wasm，使用独立阻塞任务避免占用原生RPC反应器。 / Initialization and historical decoding may execute Wasm synchronously, and use independent blocking tasks to avoid occupying the native RPC reactor.
fn spawn_ethereum_index(
    manager: &TaskManager,
    work: impl std::future::Future<Output = Result<(), RpcTaskError>> + Send + 'static,
) {
    manager
        .spawn_handle()
        .spawn_blocking("ethereum-index", Some("rpc"), async move {
            if let Err(error) = work.await {
                log::error!("Ethereum索引不可用，节点及原生RPC保持服务: {error}");
            }
        });
}

// 只增加阶段上下文，原错误仍作为 source 保留，不以清理错误或固定提示替代。 / Only add the stage context, and the original error is still reserved as a source, and it is not replaced by cleaning errors or fixed prompts.
#[derive(Debug)]
struct RpcStageError {
    stage: &'static str,
    source: RpcTaskError,
}

impl std::fmt::Display for RpcStageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.stage, self.source)
    }
}

impl std::error::Error for RpcStageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

fn rpc_stage_error(stage: &'static str, source: impl Into<RpcTaskError>) -> RpcTaskError {
    Box::new(RpcStageError {
        stage,
        source: source.into(),
    })
}

/// 返回当前允许矿工消费的 ready 交易数。 / Return the number of ready transactions currently allowed for miners to consume.
///
/// 只在 major sync 期间暂停挖矿；peer 连接状态不是 PoW 出块权限，调用方不得把 / Only suspend mining during major sync; peer connection status is not PoW block permission, and the caller must not
/// `is_offline()` 混入本门控。交易池为空时原样返回 0，继续禁止提交空块。 / `is_offline()` mixed into this gate control. When the trading pool is empty, it returns 0 as it is, and continues to prohibit the submission of empty blocks.
fn mining_ready_transactions(ready: usize, is_major_syncing: bool) -> usize {
    if is_major_syncing {
        0
    } else {
        ready
    }
}

#[derive(Clone)]
struct PoolProposals {
    spawn: sc_service::SpawnTaskHandle,
    client: Arc<FullClient>,
    pool: Arc<sc_transaction_pool::TransactionPoolHandle<Block, FullClient>>,
}

struct PoolProposal {
    factory: PoolProposals,
    parent: runtime::Hash,
    number: runtime::BlockNumber,
}

type ProposalResult = Result<sp_consensus::Proposal<Block>, sp_blockchain::Error>;

impl sp_consensus::Environment<Block> for PoolProposals {
    type Proposer = PoolProposal;
    type Error = sp_blockchain::Error;
    type CreateProposer = std::future::Ready<Result<PoolProposal, Self::Error>>;

    fn init(&mut self, header: &runtime::opaque::Header) -> Self::CreateProposer {
        use sp_runtime::traits::Header as _;
        std::future::ready(Ok(PoolProposal {
            factory: self.clone(),
            parent: header.hash(),
            number: *header.number(),
        }))
    }
}

impl sp_consensus::Proposer<Block> for PoolProposal {
    type Error = sp_blockchain::Error;
    type Proposal = futures::future::BoxFuture<'static, ProposalResult>;

    fn propose(self, args: sp_consensus::ProposeArgs<Block>) -> Self::Proposal {
        let (send, receive) = futures::channel::oneshot::channel();
        let spawn = self.factory.spawn.clone();
        spawn.spawn_blocking("pow-proposal", None, async move {
            let result = self.build(args, &send).await;
            let _ = send.send(result);
        });
        async move { receive.await? }.boxed()
    }
}

impl PoolProposal {
    /// 初始化和选取交易均不按墙钟截止。一次只遍历当前就绪集合。
    /// Process one ready set without a wall-clock deadline, including during upgrades.
    async fn build(
        self,
        args: sp_consensus::ProposeArgs<Block>,
        response: &futures::channel::oneshot::Sender<ProposalResult>,
    ) -> ProposalResult {
        use sc_transaction_pool_api::{InPoolTransaction, TransactionPool, TxInvalidityReportMap};
        use sp_blockchain::{ApplyExtrinsicFailed::Validity, Error, Error::ApplyExtrinsicFailed};
        const MAX_SKIPPED: usize = 8;
        let client = &self.factory.client;
        let pool = &self.factory.pool;
        let ensure_current = || {
            if response.is_canceled() || client.info().best_hash != self.parent {
                return Err(Error::Application("区块提案已取消或父块已变化".into()));
            }
            Ok(())
        };
        ensure_current()?;
        let limit = args.block_size_limit.unwrap_or(sc_basic_authorship::DEFAULT_BLOCK_SIZE_LIMIT);
        let mut builder = sc_block_builder::BlockBuilderBuilder::new(&**client)
            .on_parent_block(self.parent)
            .with_parent_block_number(self.number)
            .with_proof_recorder(args.storage_proof_recorder)
            .with_inherent_digests(args.inherent_digests)
            .with_extra_extensions(args.extra_extensions)
            .build()?;
        ensure_current()?;
        if builder.extrinsic_inclusion_mode() != sp_runtime::ExtrinsicInclusionMode::AllExtrinsics {
            return Err(Error::Application("当前区块只允许固有交易".into()));
        }
        for inherent in builder.create_inherents(args.inherent_data)? {
            builder.push(inherent)?;
        }

        let mut ready = pool.ready();
        let mut invalid = TxInvalidityReportMap::new();
        let mut included = 0;
        let mut skipped = 0;
        let count = pool.status().ready;
        for _ in 0..count {
            ensure_current()?;
            let Some(tx) = ready.next() else { break };
            let data = &**tx.data();
            if builder.estimate_block_size().saturating_add(data.encoded_size()) <= limit {
                match builder.push(data.clone()) {
                    Ok(()) => {
                        included += 1;
                        continue;
                    }
                    Err(ApplyExtrinsicFailed(Validity(error))) if error.exhausted_resources() => {}
                    Err(ApplyExtrinsicFailed(Validity(error))) => {
                        ready.report_invalid(&tx);
                        invalid.insert(*tx.hash(), Some(error));
                        continue;
                    }
                    Err(error) => return Err(error),
                }
            }
            // 本块放不下的交易只跳过当前迭代及其依赖，留在池中供后续区块使用。
            // Skip dependencies for this candidate only when a transaction cannot fit.
            ready.report_invalid(&tx);
            skipped += 1;
            if skipped >= MAX_SKIPPED && included > 0 {
                break;
            }
        }
        drop(ready);
        ensure_current()?;
        if !invalid.is_empty() {
            pool.report_invalid(Some(self.parent), invalid).await;
        }
        if included == 0 {
            return Err(Error::Application("没有可打包的有效业务交易".into()));
        }
        ensure_current()?;
        let (block, storage_changes) = builder.build()?.into_inner();
        ensure_current()?;
        Ok(sp_consensus::Proposal { block, storage_changes })
    }
}

/// 只记录维护任务的事实，不参与等待、超时、验签、提交或退出判断。 / Only record the facts of maintenance tasks, and do not participate in waiting, timeout, signature verification, submission or exit judgment.
struct RuntimeInitializationAudit {
    base: std::path::PathBuf,
    phase: &'static str,
    tx: Option<String>,
    last_status: Option<String>,
    last_wait: Option<serde_json::Value>,
    finished: bool,
}

impl RuntimeInitializationAudit {
    fn new(base: std::path::PathBuf) -> Self {
        let audit = Self {
            base,
            phase: "started",
            tx: None,
            last_status: None,
            last_wait: None,
            finished: false,
        };
        audit.record("started", serde_json::json!({}));
        audit
    }

    fn record(&self, phase: &str, details: serde_json::Value) {
        // JSON 转义换行，保证一个状态只有一条审计行；不记录密钥、签名或原始交易。 / JSON esapeses line to ensure that there is only one audit line in a state; no key, signature or original transaction is recorded.
        let status = serde_json::json!({
            "pid": std::process::id(), "phase": phase, "at": self.phase,
            "tx": self.tx, "lastStatus": self.last_status, "details": details,
        })
        .to_string();
        if let Err(error) =
            nodedesktop::security::append_audit_log_at(&self.base, "runtime_initialization", &status)
        {
            // 日志写入失败不改变原有维护任务的返回值和退出规则。 / Failure to write the log does not change the return value and exit rule of the original maintenance task.
            log::error!("Runtime初始化审计写入失败: {error}");
        }
    }

    fn step(&mut self, phase: &'static str, details: serde_json::Value) {
        self.phase = phase;
        self.record(phase, details);
    }

    fn wait(&mut self, details: serde_json::Value) {
        // 未变化的等待快照不重复落盘；不按等待时长判断异常。 / Unchanged waiting snapshots do not repeat the disk; do not judge the abnormality according to the waiting time.
        if self.last_wait.as_ref() != Some(&details) {
            self.step("waiting_idle", details.clone());
            self.last_wait = Some(details);
        }
    }

    fn transaction_status(&mut self, status: &str) {
        self.last_status = Some(status.to_owned());
        self.record("transaction_status", serde_json::json!({}));
    }

    fn finish(&mut self, result: &Result<(), String>) {
        self.finished = true;
        match result {
            Ok(()) => self.record("complete", serde_json::json!({})),
            Err(error) => self.record("failed", serde_json::json!({"reason": error})),
        }
    }
}

impl Drop for RuntimeInitializationAudit {
    fn drop(&mut self) {
        if !self.finished {
            // TaskManager 关闭会取消 Future；取消与维护函数主动报错分别记录。 / When TaskManager is closed, Future will be canceled; the active error of the cancellation and maintenance function will be recorded separately.
            let phase = if std::thread::panicking() {
                "panicked"
            } else {
                "cancelled"
            };
            self.record(phase, serde_json::json!({}));
        }
    }
}

fn initialization_idle(syncing: bool, best_is_finalized: bool, ready: usize, future: usize) -> bool {
    !syncing && best_is_finalized && ready == 0 && future == 0
}

fn runtime_upgrade_snapshot(
    raw: Result<Option<Vec<u8>>, String>,
    upgraded: impl FnOnce(Option<&frame_system::LastRuntimeUpgradeInfo>) -> Result<bool, String>,
) -> Result<Option<[u8; 32]>, String> {
    use codec::DecodeAll;
    let raw = raw?;
    let last = raw
        .as_deref()
        .map(|mut bytes| frame_system::LastRuntimeUpgradeInfo::decode_all(&mut bytes))
        .transpose()
        .map_err(|e| format!("读取Runtime初始化记录失败: {e}"))?;
    if !upgraded(last.as_ref())? {
        return Ok(None);
    }
    Ok(Some(blake2_256(&raw.encode())))
}

fn read_runtime_upgrade_snapshot(
    client: &FullClient,
    at: runtime::Hash,
) -> Result<Option<[u8; 32]>, String> {
    runtime_upgrade_snapshot(
        client
            .storage(
                at,
                &StorageKey(frame_system::LastRuntimeUpgrade::<runtime::Runtime>::hashed_key().to_vec()),
            )
            .map(|value| value.map(|value| value.0))
            .map_err(|e| e.to_string()),
        |last| {
            let current = client.runtime_api().version(at).map_err(|e| e.to_string())?;
            Ok(last.map(|value| value.was_upgraded(&current)).unwrap_or(true))
        },
    )
}

fn verify_runtime_initialized(client: &FullClient, at: runtime::Hash) -> Result<(), String> {
    if read_runtime_upgrade_snapshot(client, at)?.is_some() {
        return Err("首块备注已确认，但Runtime尚未初始化".into());
    }
    Ok(())
}

const RUNTIME_INITIALIZATION_PENDING: &[u8] = b":citizenchain:runtime-initialization:pending:v1";

/// 未决标记只归节点已有aux数据库，不写链上业务状态。 / The outstanding mark only belongs to the node's existing aux database, and does not write the business status on the chain.
fn maintenance_marker(
    client: &nodeclient::types::FullClient,
    value: Option<&serde_json::Value>,
) -> Result<(), String> {
    use sc_client_api::AuxStore;
    if let Some(value) = value {
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        client
            .insert_aux(&[(RUNTIME_INITIALIZATION_PENDING, bytes.as_slice())], &[])
            .map_err(|e| e.to_string())
    } else {
        client
            .insert_aux(&[], &[RUNTIME_INITIALIZATION_PENDING])
            .map_err(|e| e.to_string())
    }
}

fn pending_maintenance(raw: &[u8]) -> Result<(String, u32), String> {
    let pending: serde_json::Value = serde_json::from_slice(raw).map_err(|_| "维护未决记录损坏")?;
    let hash = pending
        .get("hash")
        .and_then(|v| v.as_str())
        .filter(|v| {
            v.len() == 66 && v.starts_with("0x") && v[2..].bytes().all(|b| b.is_ascii_hexdigit())
        })
        .ok_or("上次维护提交结果未知，停止且不重发")?
        .to_owned();
    let from = pending
        .get("from")
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
        .ok_or("维护起点损坏")?;
    Ok((hash, from))
}

/// 重启只核验已有最终结果；未知、失败或缺少哈希均停止，绝不补签重发。 / Restart only to verify the final result; unknown, failed or missing hashes will be stopped, and will never be re-signed and reissued.
fn recover_maintenance(client: &nodeclient::types::FullClient) -> Result<(), String> {
    use sc_client_api::{AuxStore, BlockBackend};
    use sp_runtime::traits::Header;
    let Some(raw) = client
        .get_aux(RUNTIME_INITIALIZATION_PENDING)
        .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    let (hash, from) = pending_maintenance(&raw)?;
    // 重启核对也有界，未找到不能占用后台线程无限追扫历史。 / There is also a boundary for restarting the check. If you can't find the background thread, you can't occupy the unlimited tracking history.
    let end = client.info().finalized_number.min(from.saturating_add(32));
    for number in from.saturating_add(1)..=end {
        let block = client
            .hash(number)
            .map_err(|e| e.to_string())?
            .ok_or("维护历史块缺失")?;
        let body = client
            .block_body(block)
            .map_err(|e| e.to_string())?
            .ok_or("维护历史区块体缺失")?;
        for (index, xt) in body.iter().enumerate() {
            if format!("0x{}", hex::encode(blake2_256(&xt.encode()))) != hash {
                continue;
            }
            let header = client
                .header(block)
                .map_err(|e| e.to_string())?
                .ok_or("维护历史头缺失")?;
            let metadata = client
                .runtime_api()
                .metadata(*header.parent_hash())
                .map_err(|e| e.to_string())?;
            let events = client
                .storage(
                    block,
                    &StorageKey(nodeguard::guard::runtime_policy::storage_key::events()),
                )
                .map_err(|e| e.to_string())?
                .ok_or("维护事件缺失")?;
            nodeguard::guard::runtime_policy::extrinsic_succeeded(
                &events.0,
                metadata.as_slice(),
                index as u32,
            )?;
            verify_runtime_initialized(client, block)?;
            return maintenance_marker(client, None);
        }
    }
    Err("未决维护在有界核对范围内没有可验证最终结果，停止且不重发".into())
}

/// 普通 V5 备注仍经过完整签名、资源、权限与交易池检查。 / Ordinary V5 notes are still checked for complete signatures, resources, permissions and trading pools.
fn initialization_remark(snapshot: &[u8; 32]) -> runtime::RuntimeCall {
    let mut remark = b"runtime-initialization:".to_vec();
    remark.extend_from_slice(snapshot);
    runtime::RuntimeCall::System(frame_system::Call::remark { remark })
}

async fn initialization_finalized(
    mut status: std::pin::Pin<
        Box<sc_transaction_pool_api::TransactionStatusStream<runtime::Hash, runtime::Hash>>,
    >,
    audit: &mut RuntimeInitializationAudit,
) -> Result<(runtime::Hash, usize), String> {
    use futures::StreamExt;
    use sc_transaction_pool_api::TransactionStatus;

    while let Some(event) = status.next().await {
        audit.transaction_status(&format!("{event:?}"));
        match event {
            TransactionStatus::Future
            | TransactionStatus::Ready
            | TransactionStatus::Broadcast(_)
            | TransactionStatus::InBlock(_)
            | TransactionStatus::Retracted(_) => {}
            TransactionStatus::Finalized(location) => return Ok(location),
            // 撤块后继续观察同一交易；终止状态仍退出，不重新签名或提交。 / Continue to observe the same transaction after withdrawing the block; the termination status is still exited, and there is no re-signature or submission.
            event => return Err(format!("维护备注未最终确认: {event:?}")),
        }
    }
    Err("维护备注状态流结束，结果不明，停止且不重发".into())
}

/// 无业务交易时，桌面节点用普通签名备注产生升级后的首个非空块。 / On idle chains, desktop nodes use a signed remark for the first non-empty block after a Runtime upgrade.
async fn run_runtime_initialization(
    client: Arc<nodeclient::types::FullClient>,
    pool: Arc<sc_transaction_pool::TransactionPoolHandle<Block, nodeclient::types::FullClient>>,
    keystore: sp_keystore::KeystorePtr,
    miner_signing: Arc<Mutex<()>>,
    syncing: Arc<dyn Fn() -> bool + Send + Sync>,
    audit: &mut RuntimeInitializationAudit,
) -> Result<(), String> {
    use sc_transaction_pool_api::TransactionPool;

    let mut interval = tokio::time::interval(Duration::from_secs(1));
    loop {
        interval.tick().await;
        let info = client.info();
        let status = pool.status();
        let syncing = syncing();
        let snapshot = serde_json::json!({
            "syncing": syncing, "best": info.best_hash, "finalized": info.finalized_hash,
            "bestHeight": info.best_number, "finalizedHeight": info.finalized_number,
            "ready": status.ready, "future": status.future,
        });
        if !initialization_idle(
            syncing,
            info.best_hash == info.finalized_hash,
            status.ready,
            status.future,
        ) {
            audit.wait(snapshot);
            continue;
        }
        audit.last_wait = None;
        audit.step("checking_upgrade", snapshot);
        recover_maintenance(&client)?;
        let Some(snapshot) = read_runtime_upgrade_snapshot(&client, info.finalized_hash)? else {
            return Ok(());
        };
        audit.step("submitting", serde_json::json!({"upgrade": hex::encode(snapshot)}));
        maintenance_marker(&client, Some(&serde_json::json!({"from": info.finalized_number})))?;
        let (hash, status) = crate::rpc::submit_powr_signed_tx(
            &client,
            &pool,
            &keystore,
            &miner_signing,
            initialization_remark(&snapshot),
            None,
            None,
        )
        .map_err(|error| format!("维护备注入池失败，停止且不重发: {error}"))?;
        log::info!("Runtime首块初始化备注已提交: {hash}");
        maintenance_marker(
            &client,
            Some(
                &serde_json::json!({"hash": hash, "from": info.finalized_number}),
            ),
        )?;
        audit.tx = Some(hash);
        audit.step("waiting_finality", serde_json::json!({}));
        let (finalized, index) =
            tokio::time::timeout(Duration::from_secs(3_600), initialization_finalized(status, audit))
                .await
                .map_err(|_| "维护备注一小时内未最终确认，结果不明，停止且不重发".to_string())??;

        audit.step(
            "checking_result",
            serde_json::json!({"block": finalized, "index": index}),
        );
        let events = client
            .storage(
                finalized,
                &StorageKey(nodeguard::guard::runtime_policy::storage_key::events()),
            )
            .map_err(|error| format!("读取维护备注执行结果失败: {error}"))?
            .ok_or("维护备注最终块缺少事件")?;
        let header = client
            .header(finalized)
            .map_err(|e| e.to_string())?
            .ok_or("维护最终块头缺失")?;
        let metadata = client
            .runtime_api()
            .metadata(header.parent_hash)
            .map_err(|e| e.to_string())?;
        nodeguard::guard::runtime_policy::extrinsic_succeeded(
            &events.0,
            metadata.as_slice(),
            index as u32,
        )?;
        verify_runtime_initialized(&client, finalized)?;
        maintenance_marker(&client, None)?;
        return Ok(());
    }
}

pub(crate) fn new_partial(config: &Configuration) -> Result<Service, ServiceError> {
    #[cfg(any(test, feature = "test-support"))]
    return new_partial_inner(config, None);
    #[cfg(not(any(test, feature = "test-support")))]
    new_partial_inner(config)
}

fn new_partial_inner(
    config: &Configuration,
    #[cfg(any(test, feature = "test-support"))] test_genesis_identity: Option<
        nodeguard::guard::testing::TestGenesisIdentity,
    >,
) -> Result<Service, ServiceError> {
    // 失败作为守卫诊断交付，不以 ? 传播成服务构造失败。 / Failure is delivered as a guard diagnosis, not with? Spread to service construction failure.
    #[cfg(any(test, feature = "test-support"))]
    let genesis = match test_genesis_identity {
        Some(_) => nodeguard::guard::testing::TestGenesisIdentity::genesis_state(
            config.chain_spec.as_ref(),
        ),
        None => crate::chain::guard_genesis(),
    };
    #[cfg(not(any(test, feature = "test-support")))]
    let genesis = crate::chain::guard_genesis();
    let telemetry = config
        .telemetry_endpoints
        .clone()
        .filter(|x| !x.is_empty())
        .map(|endpoints| -> Result<_, sc_telemetry::Error> {
            let worker = TelemetryWorker::new(16)?;
            let telemetry = worker.handle().new_telemetry(endpoints);
            Ok((worker, telemetry))
        })
        .transpose()?;

    // 验证实际使用的子目录和密钥文件，并保持父目录句柄。 / Validate actual directories and key files and retain parent handles.
    let mut key_directories = Vec::new();
    if let Some(path) = config.keystore.path() {
        let directory = private::Directory::open(path, true).map_err(ServiceError::Other)?;
        directory.validate_files().map_err(ServiceError::Other)?;
        key_directories.push(directory);
    }
    if let Some(path) = &config.network.net_config_path {
        key_directories.push(private::Directory::open(path, true).map_err(ServiceError::Other)?);
    }
    if let sc_network::config::NodeKeyConfig::Ed25519(sc_network::config::Secret::File(path)) = &config.network.node_key {
        let directory = private::Directory::open(path.parent().ok_or_else(||ServiceError::Other("network-key parent missing".into()))?, true).map_err(ServiceError::Other)?;
        directory.open_file(path.file_name().and_then(|v|v.to_str()).ok_or_else(||ServiceError::Other("invalid network-key filename".into()))?).map_err(ServiceError::Other)?;
        key_directories.push(directory);
    }
    let ledger_directory = config
        .database
        .path()
        .map(|path| private::Directory::open(path, true))
        .transpose()
        .map_err(ServiceError::Other)?;
    let executor = nodeclient::types::Executor::new(
        sc_service::new_wasm_executor::<sp_io::SubstrateHostFunctions>(&config.executor),
    );
    let (client, backend, keystore_container, mut task_manager) =
        sc_service::new_full_parts::<Block, RuntimeApi, _>(
            config,
            telemetry.as_ref().map(|(_, telemetry)| telemetry.handle()),
            executor,
            vec![Arc::new(sc_consensus_grandpa::GrandpaPruningFilter)],
        )?;
    task_manager.keep_alive((ledger_directory, key_directories));
    let client = Arc::new(client);

    let telemetry = telemetry.map(|(worker, telemetry)| {
        task_manager
            .spawn_handle()
            .spawn("telemetry", None, worker.run());
        telemetry
    });

    let select_chain = sc_consensus::LongestChain::new(backend.clone());

    let transaction_pool = Arc::from(
        sc_transaction_pool::Builder::new(
            task_manager.spawn_essential_handle(),
            client.clone(),
            config.role.is_authority().into(),
        )
        .with_options(config.transaction_pool.clone())
        .with_prometheus(config.prometheus_registry())
        .build(),
    );

    let (grandpa_block_import, grandpa_link) = sc_consensus_grandpa::block_import(
        client.clone(),
        GRANDPA_JUSTIFICATION_PERIOD,
        &(client.clone() as Arc<_>),
        select_chain.clone(),
        telemetry.as_ref().map(|x| x.handle()),
    )?;

    let algorithm = nodemining::pow::SimplePow::new(client.clone());
    let pow_block_import = PowBlockImport::new(
        grandpa_block_import.clone(),
        client.clone(),
        algorithm.clone(),
        0,
        select_chain.clone(),
        |_, ()| async {
            let timestamp = sp_timestamp::InherentDataProvider::from_system_time();
            Ok((timestamp,))
        },
    );

    // 节点守卫统一承载宪法以外的节点级死规则。启动自检只产生诊断； / The node guard uniformly carries the node-level death rules outside the Constitution. Starting self-examination only produces diagnosis;
    // 后续区块、完整状态和候选 runtime 导入仍由守卫强拒绝。 / Subsequent blocks, complete status and candidate runtime imports are still rejected by the guard.
    // 测试链只替换声明的创世信任输入，所有身份和导入规则仍完整核验。 / The test chain only replaces the declared Genesis trust input, and all identities and import rules are still fully verified.
    #[cfg(any(test, feature = "test-support"))]
    let node_guard = match test_genesis_identity {
        Some(identity) => nodeguard::guard::NodeGuard::new_for_test(
            pow_block_import,
            client.clone(),
            backend.clone(),
            identity,
            genesis.clone(),
        ),
        None => nodeguard::guard::NodeGuard::new(
            pow_block_import,
            client.clone(),
            backend.clone(),
            genesis.clone(),
        ),
    };
    #[cfg(not(any(test, feature = "test-support")))]
    let node_guard = nodeguard::guard::NodeGuard::new(
        pow_block_import,
        client.clone(),
        backend.clone(),
        genesis.clone(),
    );

    let rejection = upgrade_rejection(client.clone(), transaction_pool.clone());
    let node_guard = node_guard.with_upgrade_rejection(rejection.clone());
    // 宪法守卫保持独立且位于最外层(立法与宪法协议)：先执行整条链最高优先级的 / The constitutional guard remains independent and located at the outermost layer (legislation and constitutional agreement): implement the highest priority of the whole chain first.
    // 不可修改条款校验，再进入节点守卫及 PoW 导入；runtime 升级无法绕过两层执法。 / The clause verification cannot be modified, and then enter the node guard and PoW import; the runtime upgrade cannot bypass the two-layer law enforcement.
    let guarded_import = nodeguard::constitution::guard::ConstitutionGuard::new(
        node_guard,
        client.clone(),
        backend.clone(),
        genesis,
    ).with_upgrade_rejection(rejection);

    let import_queue = sc_consensus_pow::import_queue(
        Box::new(guarded_import),
        Some(Box::new(grandpa_block_import.clone())),
        algorithm,
        &task_manager.spawn_essential_handle(),
        config.prometheus_registry(),
    )?;

    Ok(sc_service::PartialComponents {
        client,
        backend,
        task_manager,
        import_queue,
        keystore_container,
        select_chain,
        transaction_pool,
        other: (grandpa_block_import, grandpa_link, telemetry),
    })
}

/// 网络后端类型：固定使用 libp2p 承载 WSS，P2P 身份由 Noise 验证。 / Network back-end type: fixed use of libp2p to carry WSS, and P2P identity is verified by Noise.
pub(crate) type NetworkBackend =
    sc_network::NetworkWorker<Block, <Block as sp_runtime::traits::Block>::Hash>;

/// 为全客户端构建新的服务。 / Builds a new service for a full client.
pub(crate) fn new_full(
    config: Configuration,
    mining_threads: usize,
    gpu_device: Option<usize>,
    desktop_rpc_tls: Option<nodedesktop::tls::RpcTls>,
    desktop_rpc_failure: Option<Arc<Mutex<Option<String>>>>,
    offbank_cid: Option<String>,
    offbank_role: Option<String>,
    offbank_access: Option<nodeoffbank::keystore::Access>,
    reserve_interval_secs: Option<u64>,
) -> Result<TaskManager, ServiceError> {
    new_full_with_network_reader(
        config,
        mining_threads,
        gpu_device,
        desktop_rpc_tls,
        desktop_rpc_failure,
        offbank_cid,
        offbank_role,
        offbank_access,
        reserve_interval_secs,
        Some(Box::new(|| std::env::var("DATABASE_URL").map_err(|_| "缺少本机数据库".into()))),
        None,
    )
}

fn canonical_pruning(config: &Configuration) -> bool {
    matches!(config.state_pruning.as_ref(), Some(sc_service::PruningMode::ArchiveCanonical))
        && config.blocks_pruning == sc_service::BlocksPruning::KeepFinalized
}

fn check_archive_mode(config: &Configuration, bootnode: bool, finality: bool) -> Result<(), ServiceError> {
    if nodecontrol::mode::archive_required(bootnode, finality) && !canonical_pruning(config) {
        return Err(ServiceError::Other(nodecontrol::mode::ARCHIVE_REQUIRED.into()));
    }
    Ok(())
}

/// 桌面和CLI在打开账本前共用同一限制；仅通过SDK读取本机身份及GRANDPA公钥。 / Desktop and CLI share the pre-database restriction; inspect identity and GRANDPA public keys through SDK interfaces.
fn ensure_archive_role(config: &Configuration) -> Result<(), ServiceError> {
    if canonical_pruning(config) {
        return Ok(());
    }
    if config.role.is_authority() {
        return check_archive_mode(config, false, true);
    }
    let inspect_identity = match &config.network.node_key {
        sc_network::config::NodeKeyConfig::Ed25519(sc_network::config::Secret::New) => false,
        sc_network::config::NodeKeyConfig::Ed25519(sc_network::config::Secret::Input(_)) => true,
        sc_network::config::NodeKeyConfig::Ed25519(sc_network::config::Secret::File(path)) => {
            if !path.try_exists().map_err(|e| ServiceError::Other(e.to_string()))? {
                false
            } else {
                let parent = path.parent().ok_or_else(|| ServiceError::Other("network-key parent missing".into()))?;
                let directory = private::Directory::open(parent, false).map_err(ServiceError::Other)?;
                directory.open_file(path.file_name().and_then(|v| v.to_str())
                    .ok_or_else(|| ServiceError::Other("invalid network-key filename".into()))?)
                    .map_err(ServiceError::Other)?.is_some()
            }
        }
    };
    if inspect_identity {
        let pair = config.network.node_key.clone().into_keypair()
            .map_err(|e| ServiceError::Other(format!("读取节点身份失败: {e}")))?;
        let peer_id = pair.public().to_peer_id().to_string();
        let bootnode = nodecontrol::bootnodes::is_genesis_bootnode_peer_id(&peer_id)
            .map_err(ServiceError::Other)?;
        check_archive_mode(config, bootnode, false)?;
    }
    let finality = match &config.keystore {
        sc_service::config::KeystoreConfig::Path { path, .. }
            if path.try_exists().map_err(|e| ServiceError::Other(e.to_string()))? => {
                let directory = private::Directory::open(path, false).map_err(ServiceError::Other)?;
                directory.validate_files().map_err(ServiceError::Other)?;
                !sc_service::KeystoreContainer::new(&config.keystore)?.keystore()
                    .keys(sp_consensus_grandpa::KEY_TYPE)
                    .map_err(|e| ServiceError::Other(format!("读取最终性身份失败: {e}")))?
                    .is_empty()
            }
        _ => false,
    };
    check_archive_mode(config, false, finality)
}

pub(crate) fn new_full_with_network_reader(
    mut config: Configuration,
    mining_threads: usize,
    gpu_device: Option<usize>,
    desktop_rpc_tls: Option<nodedesktop::tls::RpcTls>,
    desktop_rpc_failure: Option<Arc<Mutex<Option<String>>>>,
    // 未显式指定机构时，已启用的 HTTPS 仅提供身份探测。
    offbank_cid: Option<String>,
    // 清算批次提交岗位码；必须与 CID 和签名钱包任职同时匹配
    offbank_role: Option<String>,
    // 一次性岗位授权，仅在清算组件内部消费。
    offbank_access: Option<nodeoffbank::keystore::Access>,
    // nodeoffbank 对账周期(秒),None=默认 300,Some(0)=关闭 / Nodeoffbank reconciliation cycle (seconds), None=default 300,Some(0)=off
    reserve_interval_secs: Option<u64>,
    offbank_database: Option<nodeoffbank::Database>,
    local_network: Option<LocalNetworkReader>,
) -> Result<TaskManager, ServiceError> {
    ensure_archive_role(&config)?;
    // 复用现有桌面接线识别本机任务，不增加服务器或外部RPC入口。 / Reuse the existing desktop wiring to identify local tasks without adding server or external RPC entrances.
    let desktop_initialization = local_network.is_some();
    let initialization_base = config.base_path.path().to_path_buf();
    // 先装载可信 RPC 证书并取走端点，禁止上游 spawn_tasks 同时开启明文监听。 / First, load the trusted RPC certificate and remove the endpoint, and prohibit the upstream spawn_tasks from opening plaintext monitoring at the same time.
    // 进程内 RpcHandlers 仍正常创建，CLI 和桌面共用本服务入口。 / RpcHandlers is still created normally in the process, and CLI and desktop share the service entrance.
    let rpc_endpoints = config.rpc.addr.take().unwrap_or_default();
    // SDK 的显式空端点表示只保留进程内 RPC；None 会重开默认明文回环端口。 / The explicit empty endpoint of the SDK indicates that only the in-process RPC is kept; None will reopen the default plaintext loop port.
    config.rpc.addr = Some(Vec::new());
    let rpc_tls = if rpc_endpoints.is_empty() {
        None
    } else {
        let tls = desktop_rpc_tls.map_or_else(nodedesktop::tls::RpcTls::load, Ok);
        Some(tls.map_err(|error| ServiceError::Other(format!("装载 RPC TLS 失败: {error}")))?)
    };
    // 生成或加载 TLS 自签证书，注入到网络配置中。 / Generate or load TLS self-visa letter and inject it into the network configuration.
    let tls_cert = nodedesktop::certificate::load_or_generate_tls_cert(config.base_path.path())
        .map_err(ServiceError::Other)?;
    config.network.tls_private_key_der = Some(tls_cert.private_key_der);
    config.network.tls_certificate_chain_der = Some(tls_cert.certificate_chain_der);

    let sc_service::PartialComponents {
        client,
        backend,
        mut task_manager,
        import_queue,
        keystore_container,
        select_chain,
        transaction_pool,
        other: (block_import, grandpa_link, mut telemetry),
    } = new_partial(&config)?;

    let keystore = keystore_container.keystore();
    let role = config.role;
    let name = config.network.node_name.clone();
    let enable_grandpa = !config.disable_grandpa;
    let local_grandpa_keys = keystore.ed25519_public_keys(sp_consensus_grandpa::KEY_TYPE);
    let current_authorities = grandpa_link.shared_authority_set().current_authorities();
    let has_local_grandpa_authority = enable_grandpa
        && current_authorities.iter().any(|(id, _)| {
            local_grandpa_keys
                .iter()
                .any(|local| id.encode() == local.encode())
        });

    let mut net_config = sc_network::config::FullNetworkConfiguration::<
        Block,
        <Block as sp_runtime::traits::Block>::Hash,
        NetworkBackend,
    >::new(&config.network, config.prometheus_registry().cloned());
    let metrics =
        crate::service::NetworkBackend::register_notification_metrics(config.prometheus_registry());
    let peer_store_handle = net_config.peer_store_handle();
    let genesis_hash = client
        .block_hash(0)
        .map_err(|err| ServiceError::Other(format!("读取创世区块哈希失败: {err}")))?
        .ok_or_else(|| ServiceError::Other("创世区块不存在".to_string()))?;
    let grandpa_protocol_name =
        sc_consensus_grandpa::protocol_standard_name(&genesis_hash, &config.chain_spec);
    // 所有节点统一注册 GRANDPA 网络协议，保证协议栈一致，避免协议协商不对称导致连接断开。 / All nodes register the GRANDPA network protocol uniformly to ensure the consistency of the protocol stack and avoid disconnection due to asymmetry in protocol negotiation.
    // 权威节点启动 grandpa-voter 消费 notification_service；普通节点启动 grandpa-observer 消费。 / The authoritative node starts grandpa-voter consumption notification_service; the ordinary node starts grandpa-observer consumption.
    let (grandpa_protocol_config, grandpa_notification_service) =
        sc_consensus_grandpa::grandpa_peers_set_config::<_, NetworkBackend>(
            grandpa_protocol_name.clone(),
            metrics.clone(),
            peer_store_handle,
        );
    net_config.add_notification_protocol(grandpa_protocol_config);
    let warp_sync = Arc::new(sc_consensus_grandpa::warp_proof::NetworkProvider::new(
        backend.clone(),
        grandpa_link.shared_authority_set().clone(),
        Vec::new(),
    ));

    let (network, system_rpc_tx, tx_handler_controller, sync_service) =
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
        })?;

    if config.offchain_worker.enabled {
        let offchain_workers =
            sc_offchain::OffchainWorkers::new(sc_offchain::OffchainWorkerOptions {
                runtime_api_provider: client.clone(),
                is_validator: config.role.is_authority(),
                keystore: Some(keystore_container.keystore()),
                offchain_db: backend.offchain_storage(),
                transaction_pool: Some(OffchainTransactionPoolFactory::new(
                    transaction_pool.clone(),
                )),
                network_provider: Arc::new(network.clone()),
                enable_http_requests: true,
                custom_extensions: |_| vec![],
            })?;
        task_manager.spawn_handle().spawn(
            "offchain-workers-runner",
            "offchain-worker",
            offchain_workers
                .run(client.clone(), task_manager.spawn_handle())
                .boxed(),
        );
    }

    let prometheus_registry = config.prometheus_registry().cloned();

    // GPU 哈希率函数指针：仅在 gpu-mining feature 且用户启用 GPU 时传入。 / GPU hash rate function pointer: only passed in when gpu-mining feature and the user enables GPU.
    let gpu_hashrate_fn: Option<fn() -> f64> = {
        #[cfg(feature = "gpu-mining")]
        {
            if gpu_device.is_some() {
                Some(nodemining::gpu::gpu_hashrate as fn() -> f64)
            } else {
                None
            }
        }
        #[cfg(not(feature = "gpu-mining"))]
        {
            None
        }
    };

    // 清算行启动细节归入 `nodeoffbank`,service.rs 只做节点通用接线。
    use sc_network::service::traits::NetworkStateInfo as _;
    let endpoint = nodeoffbank::start_from_cli(
        offbank_cid.as_deref(),
        offbank_role.as_deref(),
        offbank_access,
        reserve_interval_secs,
        config.base_path.path(),
        client.clone(),
        transaction_pool.clone(),
        &task_manager,
        network.local_peer_id().to_string(),
        offbank_database,
    );

    if let Some(offbank) = endpoint {
        use sc_network::NetworkSigner as _;
        let identity = network.clone();
        task_manager.spawn_handle().spawn("offbank-https", Some("offbank"), async move {
            if let Err(reason) = crate::rpc::offbank::run(offbank, move |data| {
                // 仅签署身份探测专用原文，与岗位签名器完全隔离。
                let proof = identity.sign_with_local_identity(data).ok()?;
                Some((proof.public_key.encode_protobuf(), proof.bytes))
            }).await {
                log::warn!("清算行 HTTPS 未启用：{reason}");
            }
        });
    }

    // 跨链日志归当前节点国家目录；失败仅关闭跨链提交，不影响链同步。
    let crosschain_service = match exchange::transaction::Service::new(
        config.data_path.join("crosschain-transactions.json"), client.info().genesis_hash,
    ) {
        Ok(service) => Some(service),
        Err(error) => { eprintln!("[crosschain] 持久后台不可用: {error}"); None },
    };
    let miner_signing = Arc::new(Mutex::new(()));
    let rpc_extensions_builder = {
        let client = client.clone();
        let pool = transaction_pool.clone();
        let keystore = keystore_container.keystore();

        let miner_signing = miner_signing.clone();

        Box::new(move |_| {
            let deps = crate::rpc::FullDeps {
                client: client.clone(),
                pool: pool.clone(),
                keystore: keystore.clone(),
                miner_signing: miner_signing.clone(),
                cpu_hashrate_fn: cpu_hashrate as fn() -> f64,
                gpu_hashrate_fn,
            };
            crate::rpc::create_full(deps).map_err(Into::into)
        })
    };

    let rpc_handlers = sc_service::spawn_tasks(sc_service::SpawnTasksParams {
        network: Arc::new(network.clone()),
        client: client.clone(),
        keystore: keystore.clone(),
        task_manager: &mut task_manager,
        transaction_pool: transaction_pool.clone(),
        rpc_builder: rpc_extensions_builder,
        backend: backend.clone(),
        system_rpc_tx,
        tx_handler_controller,
        sync_service: sync_service.clone(),
        config,
        telemetry: telemetry.as_mut(),
        tracing_execute_block: None,
    })?;

    if let Some(service) = crosschain_service {
        let rpc = rpc_handlers.handle().clone();
        let runtime = tokio::runtime::Handle::current();
        let transport = Arc::new(move |method: &str, params: serde_json::Value| -> Result<serde_json::Value, String> {
            let args=params.as_array().cloned().ok_or("内部RPC参数必须为数组")?;
            let method=method.to_string();let rpc=rpc.clone();
            let (sender,receiver)=std::sync::mpsc::sync_channel(1);
            runtime.spawn(async move {
                let value=tokio::time::timeout(Duration::from_secs(4),rpc.call::<_,serde_json::Value>(&method,args)).await
                    .map_err(|_|"本机跨链RPC超时".to_string()).and_then(|v|v.map_err(|e|e.to_string()));
                let _=sender.send(value);
            });
            receiver.recv_timeout(Duration::from_secs(5)).map_err(|e|e.to_string())?
        });
        match service.attach(transport) {
            Ok(()) => task_manager.spawn_handle().spawn("crosschain-transactions",Some("crosschain"),service.run()),
            Err(error) => { service.stop(); eprintln!("[crosschain] RPC绑定失败: {error}"); },
        }
    }

    if let Some(reader) = local_network {
        reader
            .attach(rpc_handlers.handle(), tokio::runtime::Handle::current())
            .map_err(ServiceError::Other)?;
    }

    if let Some(rpc_tls) = rpc_tls {
        // 原生 TLS 立即监听，Ethereum 索引初始化和同步在独立任务中运行。 / Native TLS starts immediately. Ethereum indexing and synchronization run in independent tasks.
        let native = (*rpc_handlers.handle()).clone();
        let (modules, updates) = tokio::sync::watch::channel(native.clone());
        let rpc_client = client.clone();
        spawn_ethereum_index(&task_manager, async move {
            let finalized = rpc_client.info().finalized_hash;
            let metadata = rpc_client
                .runtime_api()
                .metadata(finalized)
                .map_err(|error| rpc_stage_error("读取Runtime元数据", error))?;
            let version = rpc_client
                .runtime_api()
                .version(finalized)
                .map_err(|error| rpc_stage_error("读取Runtime版本", error))?;
            if !ethereum_rpc_available(metadata.as_slice(), version.spec_version).map_err(
                |error| rpc_stage_error("核验Runtime的Revive能力", std::io::Error::other(error)),
            )? {
                return Ok(());
            }
            let (ethereum, synchronization) = crate::ethereum::initialize(native.clone())
                .await
                .map_err(|error| rpc_stage_error("Ethereum客户端初始化", error))?;
            let mut exposed = native;
            exposed
                .merge(ethereum)
                .map_err(|error| rpc_stage_error("Ethereum方法装配", error))?;
            modules.send_replace(exposed);
            synchronization
                .await
                .map_err(|error| rpc_stage_error("Ethereum同步任务", error))?;
            Ok(())
        });
        task_manager
            .spawn_essential_handle()
            .spawn("rpc-tls", Some("rpc"), async move {
                if let Err(error) = rpc_tls.run_updates(rpc_endpoints, updates).await {
                    if let Some(failure) = desktop_rpc_failure {
                        let mut saved = failure
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if saved.is_none() {
                            *saved = Some(format!("原生RPC/TLS必要任务失败: {error}"));
                        }
                    }
                    log::error!("原生RPC/TLS必要任务失败: {error}");
                }
            });
    }

    // 普通全节点不会像 GRANDPA voter 那样把交易池交给最终性组件持有。 / Unlike a GRANDPA voter, an ordinary full node does not transfer ownership of the transaction-pool handle to the finality component.
    // 这里显式让 TaskManager 持有一个 clone，避免 `new_full` 返回后交易池句柄提前释放， / Here, TaskManager is explicitly allowed to hold a clone to avoid the release of the trading pool handle in advance after `new_full` returns.
    // 导致 txpool-background 认为所有视图已关闭并触发 essential task 自退。 / Causes txpool-background to think that all views have been closed and trigger the essential task to retreat.
    let transaction_pool_keepalive = transaction_pool.clone();
    task_manager.spawn_handle().spawn(
        "transaction-pool-keepalive",
        Some("txpool"),
        futures::future::pending::<()>()
            .map(move |_| drop(transaction_pool_keepalive))
            .boxed(),
    );

    // 本链制度要求"安装全节点软件即可参与挖矿"，不再依赖 authority 角色开关。 / This chain system requires "installing full-node software to participate in mining" and no longer relies on authority role switches.
    ensure_powr_key(&keystore)?;

    if desktop_initialization {
        let client = client.clone();
        let pool = transaction_pool.clone();
        let keystore = keystore.clone();
        let sync = sync_service.clone();
        task_manager
            .spawn_handle()
            .spawn_blocking("runtime-initialization", None, async move {
                let mut audit = RuntimeInitializationAudit::new(initialization_base);
                let result = run_runtime_initialization(
                    client,
                    pool,
                    keystore,
                    miner_signing,
                    Arc::new(move || sync.is_major_syncing()),
                    &mut audit,
                )
                .await;
                audit.finish(&result);
                if let Err(error) = result {
                    // 维护失败只停止此任务，保留正常节点与全部共识安全检查。 / If the maintenance fails, only this task will be stopped, and the normal node and all consensus security checks will be kept.
                    log::error!("Runtime首块初始化任务停止: {error}");
                }
            });
    }

    let proposer_factory = PoolProposals {
        spawn: task_manager.spawn_handle(),
        client: client.clone(),
        pool: transaction_pool.clone(),
    };

    let algorithm = nodemining::pow::SimplePow::new(client.clone());
    let (pre_runtime, author_public) = author_pre_digest(&keystore)
        .ok_or_else(|| ServiceError::Other("powr key missing after generation attempt".into()))?;

    let pow_block_import = PowBlockImport::new(
        block_import,
        client.clone(),
        algorithm.clone(),
        0,
        select_chain.clone(),
        |_, ()| async {
            let timestamp = sp_timestamp::InherentDataProvider::from_system_time();
            Ok((timestamp,))
        },
    );

    // 空块不提交：构造一个闭包，返回交易池中允许打包的 ready 交易数。 / Empty block does not submit: construct a closure and return the number of ready transactions allowed to be packaged in the trading pool.
    // CPU 和 GPU 矿工在交易池为空时跳过挖矿；major sync 期间暂停挖矿， / CPU and GPU miners skip mining when the trading pool is empty; suspend mining during major sync,
    // 但 peer 连接状态不属于 PoW 出块权限，无 peer 且有有效交易时仍允许挖矿。 / However, the peer connection status does not belong to the PoW block authority. Mining is still allowed when there is no peer and there is a valid transaction.
    let pool_ready: Arc<dyn Fn() -> usize + Send + Sync> = {
        use sc_transaction_pool_api::TransactionPool;
        let pool = transaction_pool.clone();
        let sync_service_for_pool = sync_service.clone();
        Arc::new(move || {
            mining_ready_transactions(
                pool.status().ready,
                sync_service_for_pool.is_major_syncing(),
            )
        })
    };

    // PoW mining worker：在 propose 前检查 pool_ready，交易池为空时跳过 propose。 / PoW mining worker: Check pool_ready before propose, and skip propose when the trading pool is empty.
    // 新最佳块刚导入时，交易池维护可能尚未移除已打包交易；此时即使 ready 暂时非零， / When the new best block is first imported, the trading pool maintenance may not have removed the packaged transactions; at this time, even if ready is temporarily non-zero,
    // 也必须先跳过一轮，等待交易池在新链头上稳定，避免构造只有 timestamp 的空 proposal。 / You must also skip a round first and wait for the trading pool to stabilize on the new chain head to avoid constructing an empty proposal with only timestamp.
    // runtime 的空块断言仍是最终共识闸门，本地门控只负责减少诚实节点的无效提案。 / The empty block assertions of runtime is still the final consensus gate, and the local gate control is only responsible for reducing the invalid proposals of honest nodes.
    let should_propose = {
        let pr = pool_ready.clone();
        use sp_blockchain::HeaderBackend;

        let client = client.clone();
        let mining_enabled =
            mining_threads > 0 || cfg!(feature = "gpu-mining") && gpu_device.is_some();
        let stable_best_hash = Arc::new(Mutex::new(client.info().best_hash));

        move || {
            if !mining_enabled {
                return false;
            }

            let current_best = client.info().best_hash;
            let mut observed_best = stable_best_hash
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if *observed_best != current_best {
                *observed_best = current_best;
                return false;
            }

            pr() > 0
        }
    };
    // 本地挖矿导入路径与网络导入路径使用相同的节点守卫；启动自检不杀节点， / The local mining import path and the network import path use the same node guard; start the self-test without killing the node,
    // 挖出的坏块仍必须在委派 PoW/GRANDPA 前被拒绝。 / The bad blocks dug up must still be rejected before assigning PoW/GRANDPA.
    let genesis = crate::chain::guard_genesis();
    let mining_node_guard = nodeguard::guard::NodeGuard::new(
        pow_block_import,
        client.clone(),
        backend.clone(),
        genesis.clone(),
    ).with_upgrade_rejection(upgrade_rejection(client.clone(), transaction_pool.clone()));

    // 宪法守卫在挖矿路径同样保持独立最外层，确保最高规则不会被普通节点守卫 / The constitutional guard also maintains an independent outer layer in the mining path to ensure that the highest rule will not be guarded by ordinary nodes.
    // 的后续扩展、重排或 runtime 升级稀释。 / Subsequent expansion, rearrangement or runtime upgrade dilution.
    let guarded_mining_import = nodeguard::constitution::guard::ConstitutionGuard::new(
        mining_node_guard,
        client.clone(),
        backend.clone(),
        genesis,
    ).with_upgrade_rejection(upgrade_rejection(client.clone(), transaction_pool.clone()));

    let (worker, worker_task) = sc_consensus_pow::start_mining_worker(
        Box::new(MiningImport(guarded_mining_import)),
        client.clone(),
        select_chain,
        algorithm,
        proposer_factory,
        NoNetwork,
        (),
        Some(pre_runtime),
        |_, ()| async {
            let timestamp = sp_timestamp::InherentDataProvider::from_system_time();
            Ok((timestamp,))
        },
        Duration::from_secs(POW_MINING_TIMEOUT_SECS),
        // PoW 接口要求传入时长。节点按交易集合和资源限制结束提案。
        // The PoW API requires a duration. The node ends proposals on pool or resource limits.
        Duration::ZERO,
        should_propose,
    );

    task_manager.spawn_essential_handle().spawn(
        "pow-worker",
        Some("block-authoring"),
        worker_task.boxed(),
    );

    if mining_threads > 0 {
        let miners = start_cpu_miner(
            worker.clone(),
            mining_threads,
            pool_ready.clone(),
            keystore.clone(),
            author_public,
        );
        task_manager.keep_alive(miners);
    }

    // GPU 矿工（仅在 gpu-mining feature 编译时可用）。 / GPU miner (only available when compiling gpu-mining feature).
    #[cfg(feature = "gpu-mining")]
    if let Some(device) = gpu_device {
        match nodemining::gpu::try_start(
            worker.clone(),
            device,
            pool_ready.clone(),
            keystore.clone(),
            author_public,
        ) {
            Ok(()) => log::info!("GPU miner started on device {}", device),
            Err(e) => log::warn!("GPU not available, CPU only: {}", e),
        }
    }

    // 避免 unused 警告（无 gpu-mining feature 时 gpu_device 未使用）。 / Avoid unused warning (gpu_device is not used when there is no gpu-mining feature).
    #[cfg(not(feature = "gpu-mining"))]
    let _ = gpu_device;

    drop(worker);

    if enable_grandpa {
        if has_local_grandpa_authority {
            // 权威节点启动 grandpa-voter，参与最终性投票。 / Authority nodes run grandpa-voter and participate in finality voting.
            let grandpa_config = sc_consensus_grandpa::Config {
                gossip_duration: Duration::from_millis(333),
                justification_generation_period: GRANDPA_JUSTIFICATION_PERIOD,
                name: Some(name),
                observer_enabled: false,
                keystore: Some(keystore.clone()),
                local_role: role,
                telemetry: telemetry.as_ref().map(|x| x.handle()),
                protocol_name: grandpa_protocol_name,
            };

            let grandpa_params = sc_consensus_grandpa::GrandpaParams {
                config: grandpa_config,
                link: grandpa_link,
                network: network.clone(),
                sync: Arc::new(sync_service),
                notification_service: grandpa_notification_service,
                // (最终确认块读取 出块即固化)：`()` 是官方无约束投票规则， / (Final confirmation of block reading and solidification when the block comes out): `()` is the official unrestrained voting rule,
                // 允许 GRANDPA 投票到链尾(best)。默认规则集含 BeforeBestBlockBy(2)， / Allow GRANDPA to vote to the tail of the chain (best). The default rule set includes BeforeBestBlockBy(2),
                // 在"跳空块"链上会让链尾两块永不固化(死水期 finalized 卡在 best−2)； / On the "jumping block" chain, the two pieces at the end of the chain will never be solidified (finalized in the dead water period is stuck in best−2);
                // 全端 finalized 单一口径(最终确认块读取)依赖本规则放开。 / Full-end finalized single caliber (final confirmation block reading) depends on this rule to release.
                voting_rule: (),
                prometheus_registry,
                shared_voter_state: sc_consensus_grandpa::SharedVoterState::empty(),
                telemetry: telemetry.as_ref().map(|x| x.handle()),
                offchain_tx_pool_factory: OffchainTransactionPoolFactory::new(transaction_pool),
            };

            task_manager.spawn_essential_handle().spawn_blocking(
                "grandpa-voter",
                None,
                sc_consensus_grandpa::run_grandpa_voter(grandpa_params)?,
            );
        } else {
            // 普通节点启动 grandpa-observer，只接收最终性结果不投票， / Ordinary nodes run grandpa-observer to receive finality results without voting,
            // 同时消费 notification_service 避免空接收端导致 EssentialTaskClosed。 / At the same time, consume notification_service to avoid the empty receiver causing EssentialTaskClosed.
            let grandpa_config = sc_consensus_grandpa::Config {
                gossip_duration: Duration::from_millis(333),
                justification_generation_period: GRANDPA_JUSTIFICATION_PERIOD,
                name: Some(name),
                observer_enabled: false,
                keystore: None,
                local_role: role,
                telemetry: telemetry.as_ref().map(|x| x.handle()),
                protocol_name: grandpa_protocol_name,
            };

            task_manager.spawn_handle().spawn_blocking(
                "grandpa-observer",
                None,
                sc_consensus_grandpa::run_grandpa_observer(
                    grandpa_config,
                    grandpa_link,
                    network.clone(),
                    Arc::new(sync_service),
                    grandpa_notification_service,
                )?,
            );
        }
    }

    Ok(task_manager)
}
#[cfg(test)]
#[path = "tests/p2p.rs"]
mod p2p_bad_block_tests;

#[cfg(test)]
#[path = "tests/service.rs"]
mod tests;

#[cfg(any(test, feature = "test-support"))]
#[path = "tests/support.rs"]
pub mod testing;

#[cfg(test)]
#[path = "tests/performance.rs"]
mod performance_tests;

/// 节点部分服务装配类型；客户端、导入队列、交易池与最终性连接保持原样。 / Node partial-service assembly types; retain the existing client, import queue, transaction pool, and finality wiring.
pub type Service = sc_service::PartialComponents<
    FullClient,
    FullBackend,
    FullSelectChain,
    sc_consensus::DefaultImportQueue<Block>,
    sc_transaction_pool::TransactionPoolHandle<Block, FullClient>,
    (
        sc_consensus_grandpa::GrandpaBlockImport<FullBackend, Block, FullClient, FullSelectChain>,
        sc_consensus_grandpa::LinkHalf<Block, FullClient, FullSelectChain>,
        Option<Telemetry>,
    ),
>;
