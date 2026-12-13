//! 跨链转账和兑换复用既有节点接口与SDK；不自建账本或密码学实现。 / Cross-chain transfers and swaps reuse node interfaces and SDKs, without another ledger or cryptographic implementation.
use crate::chain::*;
use codec::{DecodeAll, Encode};
use runtime::crosschain;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sp_core::Pair;
use sp_core::H256;
use sp_runtime::traits::Header as _;
use sp_runtime::AccountId32;
use std::path::Path;
use zeroize::Zeroizing;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Prepared {
    pub genesis: H256,
    pub account: H256,
    pub nonce: u32,
    pub spec_version: u32,
    pub transaction_version: u32,
    pub call_hex: String,
    pub review: Value,
    pub payload_hex: String,
    pub signing_message: String,
    pub fee: String,
    pub pq_registered: bool,
}
fn hex_bytes(value: &str) -> Result<Vec<u8>, String> {
    unhex(&json!(value.trim()))
}
pub(crate) fn review(call: &runtime::RuntimeCall) -> Result<Value, String> {
    match call {
        runtime::RuntimeCall::CrossChain(_) => crate::transfer::review(call),
        runtime::RuntimeCall::AssetConversion(_) => crate::crosschain::review(call),
        _ => Err("只允许跨链转账或上游兑换调用".into()),
    }
}
pub(crate) fn material(request: &Prepared) -> Result<runtime::transaction::SigningMaterial, String> {
    let call = runtime::transaction::decode_runtime_call(&hex_bytes(&request.call_hex)?)?;
    if review(&call)? != request.review
        || !runtime::configs::exchange_same_account(
            &sp_runtime::AccountId32::new(*request.account.as_fixed_bytes()),
            &call,
        )
    {
        return Err("审阅字段与调用不一致".into());
    }
    let result = runtime::transaction::build_signing_material_from_call(
        call,
        request.genesis,
        request.nonce,
        request.spec_version,
        request.transaction_version,
    );
    if hex_bytes(&request.payload_hex)? != result.payload
        || hex_bytes(&request.signing_message)?
            != result.signing_message(request.account.as_fixed_bytes())
    {
        return Err("签名材料不一致".into());
    }
    Ok(result)
}
pub(crate) fn version(url: &str, at: H256) -> Result<(u32, u32), String> {
    let v = rpc(url, "state_getRuntimeVersion", json!([at]))?;
    let number = |key: &str| {
        v[key]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| format!("无效Runtime版本: {key}"))
    };
    Ok((number("specVersion")?, number("transactionVersion")?))
}
/// 报价只调用发起链API，客户端不复制费用公式。 / Quotes use the initiating chain API without copying fee formulas.
pub fn quote_call(url: &str, at: H256, call: &runtime::RuntimeCall) -> Result<u128, String> {
    match call {
        runtime::RuntimeCall::CrossChain(
            crosschain::Call::send {
                asset_origin,
                amount,
                ..
            }
            | crosschain::Call::transfer_foreign {
                asset_origin,
                amount,
                ..
            },
        ) => {
            let raw = unhex(&rpc(
                url,
                "state_call",
                json!([
                    "CrossChainFeeApi_quote_fee",
                    format!("0x{}", hex::encode((asset_origin, amount).encode())),
                    at
                ]),
            )?)?;
            Result::<u128, sp_runtime::DispatchError>::decode_all(&mut raw.as_slice())
                .map_err(|e| e.to_string())?
                .map_err(|e| format!("跨链费用报价失败: {e:?}"))
        }
        runtime::RuntimeCall::AssetConversion(_) => Ok(0),
        _ => Err("不支持的交易类型".into()),
    }
}

pub fn prepare_call(
    url: &str,
    account: H256,
    call: runtime::RuntimeCall,
) -> Result<Prepared, String> {
    let endpoint = Endpoint::new(url)?;
    let at = finalized(url)?;
    if !runtime::configs::exchange_same_account(
        &sp_runtime::AccountId32::new(*account.as_fixed_bytes()),
        &call,
    ) {
        return Err("兑换所得必须属于同一签名账户".into());
    }
    let review = review(&call)?;
    let nonce: u32 = serde_json::from_value(rpc(
        url,
        "system_accountNextIndex",
        json!([AccountId32::new(*account.as_fixed_bytes())]),
    )?)
    .map_err(|e| e.to_string())?;
    let (spec_version, transaction_version) = version(url, at)?;
    let fee = quote_call(url, at, &call)?.to_string();
    let pq_registered = !storage(
        url,
        &runtime::transaction::mldsa::PqPublicKey::<runtime::Runtime>::hashed_key_for(AccountId32::new(
            *account.as_fixed_bytes(),
        )),
        at,
    )?
    .is_null();
    let m = runtime::transaction::build_signing_material_from_call(
        call.clone(),
        endpoint.genesis,
        nonce,
        spec_version,
        transaction_version,
    );
    Ok(Prepared {
        genesis: endpoint.genesis,
        account,
        nonce,
        spec_version,
        transaction_version,
        call_hex: format!("0x{}", hex::encode(call.encode())),
        review,
        payload_hex: format!("0x{}", hex::encode(&m.payload)),
        signing_message: format!(
            "0x{}",
            hex::encode(m.signing_message(account.as_fixed_bytes()))
        ),
        fee,
        pq_registered,
    })
}

/// 宿主提供已验证快照，避免RPC处理器再同步调用自身HTTPS。 / Hosts supply a verified snapshot instead of synchronously calling their own HTTPS RPC.
pub fn decode_request(request: &Prepared) -> Result<runtime::RuntimeCall, String> {
    material(request)?;
    runtime::transaction::decode_runtime_call(&hex_bytes(&request.call_hex)?)
}
/// 冷签会话必须签署制备时的同一份材料，避免刷新nonce后错记恢复任务。 / A cold session must sign the exact prepared material, including its nonce.
pub(crate) fn validate_cold_context(
    request: &Prepared,
    nonce: u32,
    payload_hash: &str,
) -> Result<(), String> {
    material(request)?;
    if nonce != request.nonce
        || hex_bytes(payload_hash)?
            != sp_crypto_hashing::sha2_256(&hex_bytes(&request.payload_hex)?)
    {
        return Err("冷签会话的nonce、链身份或版本与制备材料不一致，请重新制备".into());
    }
    Ok(())
}
pub fn validate_snapshot(
    request: &Prepared,
    genesis: H256,
    nonce: u32,
    version: (u32, u32),
    fee: u128,
) -> Result<runtime::RuntimeCall, String> {
    if request.genesis != genesis
        || request.nonce != nonce
        || (request.spec_version, request.transaction_version) != version
        || request.fee != fee.to_string()
    {
        return Err("链身份、nonce、版本或费用已变化，请重新制备".into());
    }
    decode_request(request)
}
/// 提交前核对账户、链身份、nonce、版本和实时费用。 / Before submission verify the account, chain identity, nonce, version, and current fees.
pub fn validate_request(url: &str, request: &Prepared) -> Result<runtime::RuntimeCall, String> {
    material(request)?;
    if Endpoint::new(url)?.genesis != request.genesis {
        return Err("签名请求不属于当前链".into());
    }
    let nonce: u32 = serde_json::from_value(rpc(
        url,
        "system_accountNextIndex",
        json!([sp_runtime::AccountId32::new(
            *request.account.as_fixed_bytes()
        )]),
    )?)
    .map_err(|e| e.to_string())?;
    if nonce != request.nonce {
        return Err("账户nonce已变化，请重新制备".into());
    }
    let at = finalized(url)?;
    let call = runtime::transaction::decode_runtime_call(&hex_bytes(&request.call_hex)?)?;
    if version(url, at)? != (request.spec_version, request.transaction_version)
        || quote_call(url, at, &call)?.to_string() != request.fee
    {
        return Err("链上版本或费用已变化，请重新制备".into());
    }
    Ok(call)
}
/// 只读取用户指定的既有密钥文件，复用SDK与现有ML-DSA签名；不导出或打印密钥。 / Read only the existing key file specified by the user and reuse the SDK and existing ML-DSA signing; never export or print keys.
pub fn sign(request: &Prepared, scheme: &str, key_file: &Path) -> Result<String, String> {
    let m = material(request)?;
    let secret = Zeroizing::new(std::fs::read_to_string(key_file).map_err(|_| "读取密钥文件失败")?);
    let wire = match scheme {
        "sr25519" => {
            let pair = sp_core::sr25519::Pair::from_string(secret.trim(), None)
                .map_err(|_| "sr25519密钥格式无效")?;
            if pair.public().0 != *request.account.as_fixed_bytes() {
                return Err("签名密钥与发送账户不匹配".into());
            }
            runtime::transaction::sign_material_with_pair(&m, &pair).0.to_vec()
        }
        "mldsa65" => {
            let mut seed = Zeroizing::new([0u8; 32]);
            hex::decode_to_slice(
                secret.trim().strip_prefix("0x").unwrap_or(secret.trim()),
                seed.as_mut(),
            )
            .map_err(|_| "ML-DSA账户child须为32字节hex")?;
            let (public, signature) = runtime::transaction::mldsa::sign_with_public(
                &seed,
                &m.signing_message(request.account.as_fixed_bytes()),
            )?;
            if runtime::transaction::mldsa::account_id(&public) != *request.account.as_fixed_bytes() {
                return Err("签名密钥与发送账户不匹配".into());
            }
            runtime::transaction::mldsa::encode_pq_signature(&public, &signature)
        }
        _ => return Err("签名算法须为sr25519或mldsa65".into()),
    };
    Ok(format!("0x{}", hex::encode(wire)))
}
pub fn assemble(request: &Prepared, signature: &str) -> Result<String, String> {
    let extrinsic = runtime::transaction::assemble_account_signed_extrinsic(
        material(request)?,
        *request.account.as_fixed_bytes(),
        &hex_bytes(signature)?,
        request.pq_registered,
    )?;
    Ok(runtime::transaction::signed_extrinsic_hex(&extrinsic))
}
pub fn submit_signed(url: &str, request: &Prepared, signature: &str) -> Result<Value, String> {
    let endpoint = Endpoint::new(url)?;
    if endpoint.genesis != request.genesis {
        return Err("发送链创世身份与签名请求不一致".into());
    }
    let at = finalized(url)?;
    let height = *header(url, at)?.number();
    let call = decode_request(request)?;
    let encoded = assemble(request, signature)?;
    let current_nonce: u32 = serde_json::from_value(rpc(
        url, "system_accountNextIndex", json!([AccountId32::new(*request.account.as_fixed_bytes())]),
    )?).map_err(|e| e.to_string())?;
    let can_submit = current_nonce == request.nonce
        && version(url, at)? == (request.spec_version, request.transaction_version)
        && quote_call(url, at, &call)?.to_string() == request.fee;
    let mut result = if can_submit {
        endpoint.submit_encoded(&encoded, height)?
    } else {
        // 重启后只能认原签名交易，查询不到时报告原哈希，由调用方处理。 / After a restart, look up only the original signed transaction.
        let hash = signed_hash(&encoded)?;
        endpoint.recover_recent(&encoded, height)?.ok_or_else(|| {
            format!("nonce、链上版本或费用已变化；最近 256 个最终块未查到原交易 {hash}")
        })?
    };
    let block: H256 =
        serde_json::from_value(result["finalizedBlock"].clone()).map_err(|e| e.to_string())?;
    let index = u32::try_from(result["extrinsicIndex"].as_u64().ok_or("缺少交易索引")?)
        .map_err(|e| e.to_string())?;
    if let Some(id) = sent_at(url, block, index)? {
        result["packet"] = json!({"source":id.source,"nonce":id.nonce});
    }
    Ok(result)
}

// 节点拥有的通用签名交易日志；业务执行分别委托transfer和crosschain。 / Node-owned signed transaction journal; business execution remains separate.
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, OnceLock, Weak,
    },
    time::{Duration, Instant},
};

const JOURNAL_SCHEMA: u32 = 1;
const MAX_JOURNAL_BYTES: u64 = 32 * 1024 * 1024;
const MAX_ACTIVE: usize = 256;
static SERVICES: OnceLock<Mutex<BTreeMap<H256, Weak<Service>>>> = OnceLock::new();
thread_local! { static STEP: RefCell<Option<(Arc<Service>, Instant)>> = const { RefCell::new(None) }; }

pub(crate) fn check_step() -> Result<(), String> {
    STEP.with(|s| match s.borrow().as_ref() {
        Some((service, _)) if service.stopped.load(Ordering::Acquire) => {
            Err("节点已停止，任务保留待恢复".into())
        }
        Some((_, deadline)) if Instant::now() >= *deadline => Err("跨链步骤等待下一轮继续".into()),
        _ => Ok(()),
    })
}
pub(crate) fn rpc_timeout() -> Duration {
    STEP.with(|s| {
        s.borrow()
            .as_ref()
            .map_or(Duration::from_secs(30), |(_, d)| {
                d.saturating_duration_since(Instant::now())
                    .max(Duration::from_millis(1))
            })
    })
}
type CheckpointHeaders = Vec<(crosschain::proof::ChainHeader, Option<Vec<u8>>)>;
struct CheckpointCache {
    base: H256,
    headers: CheckpointHeaders,
}
pub(crate) fn checkpoint_cache(
    source: H256,
    target: H256,
    base: H256,
) -> Option<CheckpointHeaders> {
    STEP.with(|s| {
        let step = s.borrow();
        let (service, _) = step.as_ref()?;
        let cache = service.checkpoints.lock().ok()?;
        Some(
            cache
                .get(&(source, target))
                .filter(|c| c.base == base)
                .map(|c| c.headers.clone())
                .unwrap_or_default(),
        )
    })
}
pub(crate) fn save_checkpoint_cache(
    source: H256,
    target: H256,
    base: H256,
    headers: CheckpointHeaders,
) {
    STEP.with(|s| {
        let step = s.borrow();
        let Some((service, _)) = step.as_ref() else {
            return;
        };
        let Ok(mut cache) = service.checkpoints.lock() else {
            return;
        };
        cache.remove(&(source, target));
        // 公共头部可重建，只缓存正在使用的有向链对，限制总内存。
        let bytes = headers.encoded_size();
        if bytes > 12 * 1024 * 1024 {
            return;
        }
        while cache.len() >= 256
            || cache
                .values()
                .map(|v| v.headers.encoded_size())
                .sum::<usize>()
                + bytes
                > 12 * 1024 * 1024
        {
            let Some(key) = cache.keys().next().copied() else {
                break;
            };
            cache.remove(&key);
        }
        cache.insert((source, target), CheckpointCache { base, headers });
    });
}
fn with_step<R>(service: Arc<Service>, run: impl FnOnce() -> R) -> R {
    struct Reset(Option<(Arc<Service>, Instant)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            STEP.with(|s| *s.borrow_mut() = self.0.take());
        }
    }
    let _reset =
        Reset(STEP.with(|s| s.replace(Some((service, Instant::now() + Duration::from_secs(8))))));
    run()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Pending {
    pub encoded: String,
    pub hash: String,
    pub from: u32,
    pub cursor: u32,
    pub next_submit: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Confirmed {
    pub block: H256,
    pub number: u32,
    pub index: u32,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub success: bool,
    pub refunded: bool,
    pub message: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Job {
    pub request: Prepared,
    pub pending: Pending,
    pub confirmed: Option<Confirmed>,
    #[serde(skip)]
    pub confirmation_checked: bool,
    pub outcome: Option<Outcome>,
    pub settlement_cursor: u32,
    pub last_error: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Journal {
    schema: u32,
    genesis: H256,
    jobs: BTreeMap<String, Job>,
    protocols: BTreeMap<String, Pending>,
}

/// 本节点的持久提交服务，所有资金结果以最终链为准。 / Durable submissions owned by this node; final chain facts determine outcomes.
pub struct Service {
    pub genesis: H256,
    pub local_url: String,
    path: PathBuf,
    journal: Mutex<Journal>,
    stopped: AtomicBool,
    schedule: AtomicUsize,
    proof_schedule: AtomicUsize,
    local_rpc: Mutex<Option<crate::chain::LocalRpc>>,
    checkpoints: Mutex<BTreeMap<(H256, H256), CheckpointCache>>,
}
fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn signed_hash(encoded: &str) -> Result<String, String> {
    let bytes = hex_bytes(encoded)?;
    let opaque = sp_runtime::OpaqueExtrinsic::decode_all(&mut bytes.as_slice())
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "0x{}",
        hex::encode(sp_crypto_hashing::blake2_256(&opaque.encode()))
    ))
}
fn request_key(request: &Prepared) -> Result<String, String> {
    material(request)?;
    Ok(format!(
        "0x{}",
        hex::encode(sp_crypto_hashing::blake2_256(
            &(request.account, hex_bytes(&request.payload_hex)?).encode()
        ))
    ))
}
pub(crate) fn fresh_pending(encoded: String, from: u32) -> Result<Pending, String> {
    Ok(Pending {
        hash: signed_hash(&encoded)?,
        encoded,
        from,
        cursor: from.saturating_add(1),
        next_submit: now_seconds() + 2,
    })
}

impl Service {
    pub fn new(path: PathBuf, genesis: H256) -> Result<Arc<Self>, String> {
        if genesis == H256::zero() {
            return Err("跨链服务缺少真实创世身份".into());
        }
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_JOURNAL_BYTES) {
            return Err("跨链日志超过容量上限".into());
        }
        let mut journal = match nodedesktop::security::read_text(&path)? {
            Some(raw) => serde_json::from_str::<Journal>(&raw)
                .map_err(|e| format!("跨链日志无法校验: {e}"))?,
            None => Journal {
                schema: JOURNAL_SCHEMA,
                genesis,
                jobs: BTreeMap::new(),
                protocols: BTreeMap::new(),
            },
        };
        if journal.schema != JOURNAL_SCHEMA || journal.genesis != genesis {
            return Err("跨链日志格式或国家链身份不匹配".into());
        }
        // 重启不信任本地终态，重新核对确切签名交易和最终链。 / Recheck exact signed transactions and final-chain facts after restart.
        for (key, job) in &mut journal.jobs {
            if request_key(&job.request)? != *key
                || job.request.genesis != genesis
                || signed_hash(&job.pending.encoded)? != job.pending.hash
            {
                return Err("跨链日志交易身份不匹配".into());
            }
            let extrinsic = runtime::UncheckedExtrinsic::decode_all(
                &mut hex_bytes(&job.pending.encoded)?.as_slice(),
            )
            .map_err(|e| e.to_string())?;
            if extrinsic.0.function.encode() != hex_bytes(&job.request.call_hex)? {
                return Err("跨链日志调用不匹配".into());
            }
            if job.confirmed.is_none() {
                job.pending.cursor = job.pending.from.saturating_add(1);
            }
            job.pending.next_submit = now_seconds() + 2;
            job.confirmation_checked = false;
            job.outcome = None;
            job.last_error = None;
        }
        journal.protocols.clear();
        let service = Arc::new(Self {
            genesis,
            local_url: format!("node://{:x}/", genesis),
            path,
            journal: Mutex::new(journal),
            stopped: AtomicBool::new(false),
            schedule: AtomicUsize::new(0),
            proof_schedule: AtomicUsize::new(0),
            local_rpc: Mutex::new(None),
            checkpoints: Mutex::new(BTreeMap::new()),
        });
        let mut registry = SERVICES
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| "跨链服务锁异常")?;
        if registry
            .get(&genesis)
            .and_then(Weak::upgrade)
            .is_some_and(|s| !s.stopped.load(Ordering::Acquire))
        {
            return Err("该国家链跨链服务已经运行".into());
        }
        registry.insert(genesis, Arc::downgrade(&service));
        Ok(service)
    }
    pub fn get(genesis: H256) -> Result<Arc<Self>, String> {
        SERVICES
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| "跨链服务锁异常")?
            .get(&genesis)
            .and_then(Weak::upgrade)
            .filter(|s| !s.stopped.load(Ordering::Acquire))
            .ok_or_else(|| "本节点跨链后台尚未就绪".into())
    }
    pub fn attach(
        &self,
        transport: Arc<dyn Fn(&str, Value) -> Result<Value, String> + Send + Sync>,
    ) -> Result<(), String> {
        let lease = crate::chain::LocalRpc::attach(self.genesis, transport)?;
        *self.local_rpc.lock().map_err(|_| "跨链RPC状态锁异常")? = Some(lease);
        Ok(())
    }
    pub fn stop(&self) {
        // 与日志写入互斥；旧后台不能在新节点恢复后覆盖同一个文件。
        match self.journal.lock() {
            Ok(_state) => self.stopped.store(true, Ordering::Release),
            Err(_) => self.stopped.store(true, Ordering::Release),
        }
        if let Ok(mut lease) = self.local_rpc.lock() {
            lease.take();
        }
    }
    pub fn stop_all() {
        let services = SERVICES
            .get_or_init(Default::default)
            .lock()
            .map(|s| s.values().filter_map(Weak::upgrade).collect::<Vec<_>>())
            .unwrap_or_default();
        for service in services {
            service.stop();
        }
    }
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    fn persist(&self, journal: &Journal) -> Result<(), String> {
        if self.is_stopped() {
            return Err("节点已停止，旧后台不再写入日志".into());
        }
        let json = serde_json::to_string(journal).map_err(|e| e.to_string())?;
        if json.len() as u64 > MAX_JOURNAL_BYTES {
            return Err("跨链日志超过容量上限，拒绝新提交".into());
        }
        nodedesktop::security::write_text_atomic_restricted(&self.path, &json)
    }
    pub fn existing(&self, request: &Prepared) -> Result<Option<String>, String> {
        let key = request_key(request)?;
        Ok(self
            .journal
            .lock()
            .map_err(|_| "跨链日志锁异常")?
            .jobs
            .get(&key)
            .map(|j| j.pending.hash.clone()))
    }
    /// 在首次广播之前调用，原交易字节不可替换。 / Called before first broadcast; the original transaction bytes are immutable.
    pub fn track(&self, request: &Prepared, encoded: &str, from: u32) -> Result<String, String> {
        if self.is_stopped() || request.genesis != self.genesis {
            return Err("跨链节点已停止或签名链身份不匹配".into());
        }
        let key = request_key(request)?;
        let extrinsic =
            runtime::UncheckedExtrinsic::decode_all(&mut hex_bytes(encoded)?.as_slice())
                .map_err(|e| e.to_string())?;
        if extrinsic.0.function.encode() != hex_bytes(&request.call_hex)? {
            return Err("签名交易与制备调用不匹配".into());
        }
        let pending = fresh_pending(encoded.to_string(), from)?;
        let mut state = self.journal.lock().map_err(|_| "跨链日志锁异常")?;
        if let Some(old) = state.jobs.get(&key) {
            return if old.pending.hash == pending.hash {
                Ok(old.pending.hash.clone())
            } else {
                Err("该请求已有已保存交易，继续等待原交易".into())
            };
        }
        if state.jobs.values().filter(|j| j.outcome.is_none()).count() >= MAX_ACTIVE {
            return Err("跨链待处理交易达到上限".into());
        }
        // 完成记录仅保留最近64项，未完成任务永不因清理而丢弃。
        if state.jobs.values().filter(|j| j.outcome.is_some()).count() >= 64 {
            if let Some(key) = state
                .jobs
                .iter()
                .filter(|(_, j)| j.outcome.is_some())
                .min_by_key(|(_, j)| j.pending.from)
                .map(|(k, _)| k.clone())
            {
                state.jobs.remove(&key);
            }
        }
        let hash = pending.hash.clone();
        state.jobs.insert(
            key.clone(),
            Job {
                request: request.clone(),
                pending,
                confirmed: None,
                confirmation_checked: false,
                outcome: None,
                settlement_cursor: 0,
                last_error: None,
            },
        );
        if let Err(error) = self.persist(&state) {
            state.jobs.remove(&key);
            return Err(error);
        }
        Ok(hash)
    }
    pub async fn wait(&self, hash: &str) -> Result<Value, String> {
        loop {
            let outcome = self
                .journal
                .lock()
                .map_err(|_| "跨链日志锁异常")?
                .jobs
                .values()
                .find(|j| j.pending.hash == hash)
                .map(|j| j.outcome.clone())
                .ok_or("交易未进入持久日志")?;
            if let Some(result) = outcome {
                return if result.success {
                    Ok(json!({"txHash":hash}))
                } else {
                    Err(result.message)
                };
            }
            if self.is_stopped() {
                return Err("节点已停止；已签交易保留，重启后自动继续，尚不能判为失败".into());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    pub fn result(&self, hash: &str) -> Result<Option<Value>, String> {
        let state = self.journal.lock().map_err(|_| "跨链日志锁异常")?;
        Ok(state.jobs.values().find(|j|j.pending.hash==hash).map(|j|match &j.outcome {
            Some(o)=>json!({"state":if o.success {"finalized"} else {"failed"},"refunded":o.refunded,"txHash":hash,"error":if o.success {None}else{Some(&o.message)}}),
            None=>json!({"state":"pending","txHash":hash,"detail":j.last_error}),
        }))
    }
    pub fn run(self: Arc<Self>) -> impl std::future::Future<Output = ()> + Send {
        struct Stop(Arc<Service>);
        impl Drop for Stop {
            fn drop(&mut self) {
                self.0.stop();
            }
        }
        let stop = Stop(self.clone());
        async move {
            let _stop = stop;
            while !self.is_stopped() {
                let service = self.clone();
                if let Err(error) = tokio::task::spawn_blocking(move || service.tick()).await {
                    eprintln!("[crosschain] 后台步骤异常: {error}");
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    }
    pub fn tick(self: &Arc<Self>) {
        let service = self.clone();
        let _ = with_step(service, || self.prune_protocol());
        let jobs = match self.journal.lock() {
            Ok(s) => s
                .jobs
                .iter()
                .filter(|(_, j)| j.outcome.is_none())
                .map(|(k, j)| (k.clone(), j.clone()))
                .collect::<Vec<_>>(),
            Err(_) => return,
        };
        if jobs.is_empty() {
            return;
        }
        let start = self.schedule.fetch_add(8, Ordering::Relaxed) % jobs.len();
        let mut changed = false;
        for offset in 0..jobs.len().min(8) {
            let (key, mut job) = jobs[(start + offset) % jobs.len()].clone();
            if self.is_stopped() {
                break;
            }
            let result = with_step(self.clone(), || self.advance(&mut job));
            job.last_error = result.err().map(|e| e.chars().take(500).collect());
            if let Ok(mut state) = self.journal.lock() {
                changed |= state.jobs.get(&key) != Some(&job);
                state.jobs.insert(key, job);
            }
        }
        if changed {
            if let Ok(state) = self.journal.lock() {
                if let Err(error) = self.persist(&state) {
                    eprintln!("[crosschain] 进度保存失败: {error}");
                }
            }
        }
    }
    fn advance(self: &Arc<Self>, job: &mut Job) -> Result<(), String> {
        let endpoint = Endpoint::expected(&self.local_url, self.genesis)?;
        if !job.confirmation_checked {
            if let Some(confirmed) = job.confirmed.as_ref() {
                if hash_at(&endpoint.url, confirmed.number)? != confirmed.block {
                    return Err("保存的确认区块不在当前最终链".into());
                }
                let block = rpc(&endpoint.url, "chain_getBlock", json!([confirmed.block]))?;
                let raw = block["block"]["extrinsics"]
                    .as_array()
                    .and_then(|v| v.get(confirmed.index as usize))
                    .ok_or("保存的交易序号不存在")?;
                if unhex(raw)? != hex_bytes(&job.pending.encoded)? {
                    return Err("保存的确认信息与签名交易不匹配".into());
                }
                let success = execution_succeeded(&endpoint.url, confirmed.block, confirmed.index)?;
                job.confirmed.as_mut().unwrap().error =
                    (!success).then(|| "链上ExtrinsicFailed".into());
                job.confirmation_checked = true;
            }
        }
        if job.confirmed.is_none() {
            job.confirmed = poll_confirmation(&endpoint, &mut job.pending)?;
            if job.confirmed.is_none() {
                if job.pending.cursor > job.pending.from.saturating_add(1) {
                    let scanned = hash_at(&endpoint.url, job.pending.cursor - 1)?;
                    let who = AccountId32::new(*job.request.account.as_fixed_bytes());
                    let info =
                        read::<frame_system::AccountInfo<u32, pallet_balances::AccountData<u128>>>(
                            &endpoint.url,
                            &frame_system::Account::<runtime::Runtime>::hashed_key_for(who),
                            scanned,
                        )?;
                    let expired = match decode_request(&job.request)? {
                        runtime::RuntimeCall::CrossChain(crosschain::Call::send {
                            expires_at,
                            ..
                        }) => read::<u64>(
                            &endpoint.url,
                            &crosschain::proof::storage_key(b"Timestamp", b"Now"),
                            scanned,
                        )?
                        .is_some_and(|time| time >= expires_at),
                        _ => false,
                    };
                    if info.is_some_and(|i| i.nonce > job.request.nonce)
                        || version(&endpoint.url, scanned)?
                            != (job.request.spec_version, job.request.transaction_version)
                        || expired
                    {
                        job.outcome = Some(Outcome {
                            success: false,
                            refunded: false,
                            message: if expired {
                                "源链最终时间已到期，原转账未在已核对区块执行，不能再扣款；不会另签新交易".into()
                            } else {
                                "原交易未在已核对的最终区块执行，nonce或Runtime版本已变化；不会另签新交易".into()
                            },
                        });
                        return Ok(());
                    }
                }
                match retry_encoded(&endpoint, &mut job.pending) {
                    Ok(()) => return Ok(()),
                    Err(BroadcastError::Unconfirmed(error)) => return Err(error),
                    Err(BroadcastError::Rejected(reason)) => {
                        // 新的最终块可能已包含原交易，先按原字节复查。 / Check the original bytes again before concluding rejection.
                        job.confirmed = poll_confirmation(&endpoint, &mut job.pending)?;
                        if job.confirmed.is_none() {
                            let head = finalized(&endpoint.url)?;
                            if job.pending.cursor > *header(&endpoint.url, head)?.number() {
                                job.outcome = Some(Outcome {
                                    success: false,
                                    refunded: false,
                                    message: format!("交易池拒绝原交易 {}: {reason}", job.pending.hash),
                                });
                            }
                            return Ok(());
                        }
                    }
                }
            }
        }
        let confirmed = job.confirmed.as_ref().unwrap();
        job.confirmation_checked = true;
        if let Some(error) = &confirmed.error {
            job.outcome = Some(Outcome {
                success: false,
                refunded: false,
                message: format!("源链执行失败，资金按链上事务回滚: {error}"),
            });
            return Ok(());
        }
        let call = decode_request(&job.request)?;
        job.outcome = match call {
            runtime::RuntimeCall::CrossChain(crosschain::Call::send { .. }) => {
                crate::transfer::tasks::advance(self, job)?
            }
            runtime::RuntimeCall::CrossChain(crosschain::Call::transfer_foreign { .. }) => {
                Some(crate::transfer::commands::completed())
            }
            runtime::RuntimeCall::AssetConversion(_) => {
                Some(crate::crosschain::commands::completed())
            }
            _ => return Err("日志存在不支持的交易".into()),
        };
        Ok(())
    }
    pub async fn prepare_routes(
        self: &Arc<Self>,
        destination: H256,
        issuer: H256,
    ) -> Result<(), String> {
        if destination == self.genesis {
            return Ok(());
        }
        registered_rpc(destination)?;
        if issuer != self.genesis {
            registered_rpc(issuer)?;
        }
        let routes = crate::transfer::tasks::route_pairs(self.genesis, destination, issuer);
        loop {
            if self.is_stopped() {
                return Err("节点已停止，尚未签名或扣款".into());
            }
            let service = self.clone();
            let pairs = routes.clone();
            let ready = tokio::task::spawn_blocking(move || {
                with_step(service.clone(), || {
                    crate::transfer::tasks::prepare(&service, &pairs)
                })
            })
            .await
            .map_err(|e| e.to_string())?;
            match ready {
                Ok(true) => return Ok(()),
                Err(e) if e.contains("实际创世身份") => return Err(e),
                _ => {}
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn prepare_step(self: &Arc<Self>, destination: H256, issuer: H256) -> Result<bool, String> {
        with_step(self.clone(), || {
            crate::transfer::tasks::prepare(
                self,
                &crate::transfer::tasks::route_pairs(self.genesis, destination, issuer),
            )
        })
    }
    pub(crate) fn endpoint(&self, genesis: H256) -> Result<Endpoint, String> {
        if genesis == self.genesis {
            Endpoint::expected(&self.local_url, genesis)
        } else {
            Endpoint::expected(&registered_rpc(genesis)?, genesis)
        }
    }
    fn submit_protocol(
        &self,
        endpoint: &Endpoint,
        call: &runtime::RuntimeCall,
    ) -> Result<(), String> {
        let slot = protocol_slot(endpoint.genesis, call)?;
        let old = self
            .journal
            .lock()
            .map_err(|_| "跨链日志锁异常")?
            .protocols
            .get(&slot)
            .cloned();
        if let Some(mut pending) = old {
            let outcome = poll_confirmation(endpoint, &mut pending)?;
            if let Some(outcome) = outcome {
                let mut state = self.journal.lock().map_err(|_| "跨链日志锁异常")?;
                state.protocols.remove(&slot);
                self.persist(&state)?;
                if let Some(error) = outcome.error {
                    return Err(format!("证明交易未执行，重新读取链状态: {error}"));
                }
                let prior = runtime::UncheckedExtrinsic::decode_all(
                    &mut hex_bytes(&pending.encoded)?.as_slice(),
                )
                .map_err(|e| e.to_string())?;
                if prior.0.function.encode() == call.encode() {
                    return Ok(());
                }
                // 同一槽位上的旧检查点成功，不代表本轮新检查点已执行。
                drop(state);
            } else {
                let retry = retry_encoded(endpoint, &mut pending);
                let mut state = self.journal.lock().map_err(|_| "跨链日志锁异常")?;
                let changed = state.protocols.get(&slot) != Some(&pending);
                state.protocols.insert(slot, pending);
                if changed {
                    self.persist(&state)?;
                }
                retry?;
                return Err("等待证明交易最终确认".into());
            }
        }
        let at = finalized(&endpoint.url)?;
        let from = *header(&endpoint.url, at)?.number();
        let extrinsic =
            runtime::UncheckedExtrinsic(sp_runtime::generic::UncheckedExtrinsic::new_transaction(
                call.clone(),
                runtime::transaction::build_tx_extension(0),
            ));
        let encoded = runtime::transaction::signed_extrinsic_hex(&extrinsic);
        let mut pending = fresh_pending(encoded, from)?;
        pending.next_submit = 0;
        {
            let mut state = self.journal.lock().map_err(|_| "跨链日志锁异常")?;
            if pending.encoded.len() > 12 * 1024 * 1024 {
                return Err("证明交易超过后台容量上限".into());
            }
            // 仅淘汰可重建的公共证明缓存，绝不淘汰未完成的用户签名交易。
            while state
                .protocols
                .values()
                .map(|p| p.encoded.len())
                .sum::<usize>()
                + pending.encoded.len()
                > 12 * 1024 * 1024
            {
                let oldest = state
                    .protocols
                    .iter()
                    .min_by_key(|(_, p)| p.from)
                    .map(|(k, _)| k.clone())
                    .ok_or("证明容量不足")?;
                state.protocols.remove(&oldest);
            }
            state.protocols.insert(slot.clone(), pending.clone());
            if let Err(error) = self.persist(&state) {
                state.protocols.remove(&slot);
                return Err(error);
            }
        }
        // Runtime的AuthorizeCall在正常交易池中完整验真；不需要中继私钥。
        let result = retry_encoded(endpoint, &mut pending);
        let mut state = self.journal.lock().map_err(|_| "跨链日志锁异常")?;
        state.protocols.insert(slot, pending);
        self.persist(&state)?;
        result?;
        Err("等待证明交易最终确认".into())
    }

    fn prune_protocol(&self) -> Result<(), String> {
        let items = self
            .journal
            .lock()
            .map_err(|_| "跨链日志锁异常")?
            .protocols
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<Vec<_>>();
        if items.is_empty() {
            return Ok(());
        }
        let (slot, pending) =
            &items[self.proof_schedule.fetch_add(1, Ordering::Relaxed) % items.len()];
        let chain = slot
            .split(':')
            .next()
            .ok_or("证明槽位无效")?
            .parse::<H256>()
            .map_err(|e| e.to_string())?;
        let endpoint = self.endpoint(chain)?;
        let at = finalized(&endpoint.url)?;
        let tx =
            runtime::UncheckedExtrinsic::decode_all(&mut hex_bytes(&pending.encoded)?.as_slice())
                .map_err(|e| e.to_string())?;
        let runtime::RuntimeCall::CrossChain(call) = tx.0.function else {
            return Err("证明日志包含资金调用".into());
        };
        let obsolete = match call {
            crosschain::Call::register_chain { genesis, .. } => {
                read::<crosschain::proof::ClientState>(
                    &endpoint.url,
                    &crosschain::Clients::<runtime::Runtime>::hashed_key_for(genesis.hash()),
                    at,
                )?
                .is_some()
            }
            crosschain::Call::submit_headers { chain, headers, .. } => {
                read::<crosschain::proof::ClientState>(
                    &endpoint.url,
                    &crosschain::Clients::<runtime::Runtime>::hashed_key_for(chain),
                    at,
                )?
                .is_some_and(|c| {
                    headers
                        .last()
                        .is_some_and(|h| c.header.number() >= h.number())
                })
            }
            crosschain::Call::receive { packet, .. } => read::<crosschain::Receipt>(
                &endpoint.url,
                &crosschain::Pallet::<runtime::Runtime>::receipt_key(packet.id),
                at,
            )?
            .is_some(),
            crosschain::Call::acknowledge { nonce, .. }
            | crosschain::Call::refund { nonce, .. } => read::<crosschain::Outgoing>(
                &endpoint.url,
                &crosschain::Pallet::<runtime::Runtime>::outbound_key(nonce),
                at,
            )?
            .is_none(),
            _ => false,
        };
        if obsolete {
            let mut state = self.journal.lock().map_err(|_| "跨链日志锁异常")?;
            if state
                .protocols
                .get(slot)
                .is_some_and(|p| p.hash == pending.hash)
            {
                state.protocols.remove(slot);
                self.persist(&state)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn poll_confirmation(
    endpoint: &Endpoint,
    pending: &mut Pending,
) -> Result<Option<Confirmed>, String> {
    let head = finalized(&endpoint.url)?;
    let height = *header(&endpoint.url, head)?.number();
    if pending.cursor == 0 {
        pending.cursor = pending.from.saturating_add(1);
    }
    let end = height.min(pending.cursor.saturating_add(15));
    while pending.cursor <= end {
        check_step()?;
        let number = pending.cursor;
        let block_hash = hash_at(&endpoint.url, number)?;
        let block = rpc(&endpoint.url, "chain_getBlock", json!([block_hash]))?;
        let body = block["block"]["extrinsics"]
            .as_array()
            .ok_or("最终区块缺少交易列表")?;
        for (index, raw) in body.iter().enumerate() {
            if unhex(raw)? == hex_bytes(&pending.encoded)? {
                let succeeded = execution_succeeded(&endpoint.url, block_hash, index as u32)?;
                return Ok(Some(Confirmed {
                    block: block_hash,
                    number,
                    index: u32::try_from(index).map_err(|e| e.to_string())?,
                    error: (!succeeded).then(|| "链上ExtrinsicFailed".to_string()),
                }));
            }
        }
        pending.cursor = number.checked_add(1).ok_or("最终区块游标溢出")?;
    }
    Ok(None)
}
fn retry_encoded(endpoint: &Endpoint, pending: &mut Pending) -> Result<(), BroadcastError> {
    if now_seconds() < pending.next_submit {
        return Ok(());
    }
    check_step().map_err(BroadcastError::Unconfirmed)?;
    pending.next_submit = now_seconds() + 5;
    endpoint.broadcast(&pending.encoded, &pending.hash)
}
fn protocol_slot(chain: H256, call: &runtime::RuntimeCall) -> Result<String, String> {
    let runtime::RuntimeCall::CrossChain(call) = call else {
        return Err("后台仅提交已支持的证明调用".into());
    };
    let id = match call {
        crosschain::Call::register_chain { genesis, .. } => (0u8, genesis.hash()).encode(),
        crosschain::Call::submit_headers { chain, .. } => (1u8, chain).encode(),
        crosschain::Call::receive { packet, .. } => {
            (2u8, packet.id.source, packet.id.nonce).encode()
        }
        crosschain::Call::acknowledge { nonce, .. } | crosschain::Call::refund { nonce, .. } => {
            (3u8, nonce).encode()
        }
        _ => return Err("后台禁止代签用户资金调用".into()),
    };
    Ok(format!("{:x}:{}", chain, hex::encode(id)))
}
pub(crate) fn protocol_submit(
    endpoint: &Endpoint,
    call: &runtime::RuntimeCall,
) -> Option<Result<(), String>> {
    STEP.with(|s| {
        s.borrow()
            .as_ref()
            .map(|(service, _)| service.submit_protocol(endpoint, call))
    })
}

#[cfg(test)]
#[path = "tests/recovery.rs"]
mod recovery_tests;
