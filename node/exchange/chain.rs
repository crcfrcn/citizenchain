//! 跨链转账和兑换复用既有节点接口与SDK；不自建账本或密码学实现。 / Cross-chain transfers and swaps reuse node interfaces and SDKs, without another ledger or cryptographic implementation.
use codec::{DecodeAll, Encode};
use runtime::crosschain::{
    self,
    proof::{ChainHeader, EncodedProof},
};
use serde_json::{json, Value};
use sp_core::H256;
use sp_runtime::traits::Header as _;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

pub type LocalTransport = dyn Fn(&str, Value) -> Result<Value, String> + Send + Sync;
static LOCAL_TRANSPORTS: OnceLock<Mutex<HashMap<String, Weak<LocalTransport>>>> = OnceLock::new();

/// 节点持有的内部RPC租约；停机释放，不扩大公网RPC权限。 / A node-owned internal RPC lease, released on shutdown without widening public RPC access.
pub struct LocalRpc {
    pub url: String,
    transport: Arc<LocalTransport>,
}
impl LocalRpc {
    pub fn attach(genesis: H256, transport: Arc<LocalTransport>) -> Result<Self, String> {
        let url = format!("node://{:x}/", genesis);
        let mut map = LOCAL_TRANSPORTS
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| "本机RPC租约锁异常")?;
        if map.get(&url).and_then(Weak::upgrade).is_some() {
            return Err("本机跨链RPC已经绑定".into());
        }
        map.insert(url.clone(), Arc::downgrade(&transport));
        Ok(Self { url, transport })
    }
}
impl Drop for LocalRpc {
    fn drop(&mut self) {
        if let Ok(mut map) = LOCAL_TRANSPORTS.get_or_init(Default::default).lock() {
            if map
                .get(&self.url)
                .and_then(Weak::upgrade)
                .is_some_and(|p| Arc::ptr_eq(&p, &self.transport))
            {
                map.remove(&self.url);
            }
        }
    }
}

/// 仅查询本地固定登记，不探测其他国家端点。 / Resolve the pinned local registry without probing other networks.
pub fn registered_rpc(genesis: H256) -> Result<String, String> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(url) = testing::network(genesis) {
        return Ok(url);
    }
    let entry = cc58::REGISTRY
        .iter()
        .find(|entry| {
            runtime::crosschain::RegisteredNetwork::from_entry(entry)
                .is_some_and(|r| r.genesis == genesis)
        })
        .ok_or("国家链缺少完整、兼容的CC58登记")?;
    let url = entry.properties.rpc_url.ok_or("国家链未登记RPC")?;
    // HTTPS、凭据和重定向限制由既有RPC客户端继续强制执行。
    if !url.starts_with("https://") {
        return Err("国家链RPC必须使用HTTPS".into());
    }
    Ok(url.to_string())
}

pub(crate) fn registration(genesis: H256) -> Option<runtime::crosschain::RegisteredNetwork> {
    cc58::REGISTRY
        .iter()
        .filter_map(runtime::crosschain::RegisteredNetwork::from_entry)
        .find(|r| r.genesis == genesis)
}

pub(crate) fn rpc(url: &str, method: &str, params: Value) -> Result<Value, String> {
    crate::transaction::check_step()?;
    #[cfg(any(test, feature = "test-support"))]
    if let Some(result) = testing::call(url, method, params.clone()) {
        return result;
    }
    let transport = LOCAL_TRANSPORTS
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "本机RPC租约锁异常")?
        .get(url)
        .and_then(Weak::upgrade);
    if let Some(transport) = transport {
        let value = transport(method, params)?;
        crate::transaction::check_step()?;
        return Ok(value);
    }
    let value = nodedesktop::rpc::rpc_post_url(
        url,
        method,
        params,
        crate::transaction::rpc_timeout(),
        2 * primitives::core_const::MAX_BLOCK_BYTES as u64
            + nodedesktop::constants::RPC_RESPONSE_LIMIT_SMALL,
    )?;
    crate::transaction::check_step()?;
    Ok(value)
}
pub(crate) fn unhex(value: &Value) -> Result<Vec<u8>, String> {
    hex::decode(
        value
            .as_str()
            .ok_or("RPC缺少十六进制值")?
            .strip_prefix("0x")
            .ok_or("RPC十六进制缺少前缀")?,
    )
    .map_err(|e| e.to_string())
}
pub(crate) fn decode<T: DecodeAll>(value: &Value) -> Result<T, String> {
    T::decode_all(&mut &unhex(value)?[..]).map_err(|e| format!("链上SCALE解码失败: {e}"))
}
pub(crate) fn hash_at(url: &str, number: u32) -> Result<H256, String> {
    serde_json::from_value(rpc(url, "chain_getBlockHash", json!([number]))?)
        .map_err(|e| e.to_string())
}
pub(crate) fn finalized(url: &str) -> Result<H256, String> {
    serde_json::from_value(rpc(url, "chain_getFinalizedHead", json!([]))?)
        .map_err(|e| e.to_string())
}
pub(crate) fn header(url: &str, hash: H256) -> Result<ChainHeader, String> {
    serde_json::from_value(rpc(url, "chain_getHeader", json!([hash]))?).map_err(|e| e.to_string())
}
pub(crate) fn storage(url: &str, key: &[u8], at: H256) -> Result<Value, String> {
    rpc(
        url,
        "state_getStorage",
        json!([format!("0x{}", hex::encode(key)), at]),
    )
}
pub(crate) fn read<T: DecodeAll>(url: &str, key: &[u8], at: H256) -> Result<Option<T>, String> {
    let value = storage(url, key, at)?;
    if value.is_null() {
        Ok(None)
    } else {
        decode(&value).map(Some)
    }
}
pub(crate) fn storage_proof(url: &str, keys: &[Vec<u8>], at: H256) -> Result<EncodedProof, String> {
    let keys: Vec<_> = keys
        .iter()
        .map(|key| format!("0x{}", hex::encode(key)))
        .collect();
    let response = rpc(url, "state_getReadProof", json!([keys, at]))?;
    let nodes = response["proof"]
        .as_array()
        .ok_or("RPC缺少状态证明")?
        .iter()
        .map(unhex)
        .collect::<Result<Vec<_>, _>>()?;
    nodes
        .encode()
        .try_into()
        .map_err(|_| "状态证明超过协议上限".into())
}

/// 每个配置端点由实际块0标识；同一国家的 Fork 仍须通过链上国家码绑定校验。 / Each configuration endpoint is identified by the actual block 0; Fork in the same country still needs to be verified through the on-chain country code binding.
#[derive(Clone)]
pub(crate) struct Endpoint {
    pub(crate) url: String,
    pub(crate) genesis: H256,
}
impl Endpoint {
    pub(crate) fn expected(url: &str, expected: H256) -> Result<Self, String> {
        let endpoint = Self::new(url)?;
        if endpoint.genesis != expected {
            return Err("RPC实际创世身份与所选国家登记不一致".into());
        }
        Ok(endpoint)
    }
    pub(crate) fn new(url: &str) -> Result<Self, String> {
        let genesis = hash_at(url, 0)?;
        let block_zero = header(url, genesis)?;
        if *block_zero.number() != 0
            || *block_zero.parent_hash() != H256::zero()
            || block_zero.hash() != genesis
        {
            return Err("接入节点块0头部与其报告的创世哈希不一致".into());
        }
        Ok(Self {
            url: url.to_string(),
            genesis,
        })
    }
    pub(crate) fn submit(&self, call: runtime::RuntimeCall) -> Result<(), String> {
        if let Some(result) = crate::transaction::protocol_submit(self, &call) {
            return result;
        }
        let before = finalized(&self.url)?;
        let start = *header(&self.url, before)?.number();
        let extrinsic =
            runtime::UncheckedExtrinsic(sp_runtime::generic::UncheckedExtrinsic::new_transaction(
                call,
                runtime::transaction::build_tx_extension(0),
            ));
        let encoded = runtime::transaction::signed_extrinsic_hex(&extrinsic);
        self.submit_encoded(&encoded, start).map(|_| ())
    }
    pub(crate) fn submit_encoded(
        &self,
        encoded: &str,
        start: u32,
    ) -> Result<Value, String> {
        let mut pending = crate::transaction::fresh_pending(encoded.to_string(), start)?;
        let tx_hash = pending.hash.clone();
        let submission = self.broadcast(encoded, &tx_hash);
        let deadline = Instant::now() + Duration::from_secs(900);
        while Instant::now() < deadline {
            match crate::transaction::poll_confirmation(self, &mut pending) {
                Ok(Some(confirmed)) => return finalized_receipt(&tx_hash, confirmed),
                Ok(None) => {
                    if let Err(BroadcastError::Rejected(reason)) = &submission {
                        let caught_up = finalized(&self.url)
                            .and_then(|head| header(&self.url, head))
                            .is_ok_and(|head| pending.cursor > *head.number());
                        if caught_up {
                            return Err(format!("交易池拒绝原交易 {tx_hash}: {reason}"));
                        }
                    }
                }
                Err(error) => return Err(format!(
                    "原交易 {tx_hash} 的结果暂无法确认（提交前最终块 {start}）: {error}"
                )),
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Err(format!("原交易 {tx_hash} 等待最终确认超时（提交前最终块 {start}）"))
    }

    pub(crate) fn broadcast(&self, encoded: &str, tx_hash: &str) -> Result<(), BroadcastError> {
        let returned = rpc(&self.url, "author_submitExtrinsic", json!([encoded]))
            .map_err(BroadcastError::from_rpc)?;
        if returned.as_str() != Some(tx_hash) {
            return Err(BroadcastError::Unconfirmed(
                "提交应答与确切签名交易哈希不一致".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn recover_recent(&self, encoded: &str, height: u32) -> Result<Option<Value>, String> {
        let mut pending = crate::transaction::fresh_pending(encoded.to_string(), height.saturating_sub(256))?;
        while pending.cursor <= height {
            let before = pending.cursor;
            if let Some(confirmed) = crate::transaction::poll_confirmation(self, &mut pending)? {
                return finalized_receipt(&pending.hash, confirmed).map(Some);
            }
            if pending.cursor == before {
                return Err(format!("原交易 {} 的最终块扫描未推进", pending.hash));
            }
        }
        Ok(None)
    }
}

fn finalized_receipt(tx_hash: &str, confirmed: crate::transaction::Confirmed) -> Result<Value, String> {
    if let Some(error) = confirmed.error {
        return Err(format!("跨链转发交易 {tx_hash} 已最终确认但执行失败: {error}"));
    }
    Ok(json!({
        "txHash": tx_hash, "finalizedBlock": confirmed.block,
        "finalizedNumber": confirmed.number, "extrinsicIndex": confirmed.index
    }))
}

#[derive(Debug)]
pub(crate) enum BroadcastError {
    Rejected(String),
    Unconfirmed(String),
}
impl BroadcastError {
    fn from_rpc(error: String) -> Self {
        // 连接失败或重复导入不能证明交易未入块。 / Transport failure and duplicate import do not prove rejection.
        if let Some(start) = error.find('{') {
            if let Ok(raw) = serde_json::from_str::<Value>(&error[start..]) {
                if raw["code"].as_i64() == Some(1010) {
                    return Self::Rejected(raw["data"].as_str()
                        .or_else(|| raw["message"].as_str())
                        .unwrap_or("Invalid Transaction")
                        .to_string());
                }
            }
        }
        Self::Unconfirmed(error)
    }
}
impl From<BroadcastError> for String {
    fn from(error: BroadcastError) -> Self {
        match error {
            BroadcastError::Rejected(reason) => format!("交易池拒绝: {reason}"),
            BroadcastError::Unconfirmed(reason) => reason,
        }
    }
}

// 以执行区块的真实元数据解码事件，各国治理事件的类型可独立演进。 / By decoding events by the real metadata of the execution block, the types of governance events in each country can evolve independently.
pub(crate) fn execution_succeeded(url: &str, block: H256, index: u32) -> Result<bool, String> {
    let parent = *header(url, block)?.parent_hash();
    let bytes = unhex(&rpc(url, "state_getMetadata", json!([parent]))?)?;
    let raw = unhex(&storage(
        url,
        &crosschain::proof::storage_key(b"System", b"Events"),
        block,
    )?)?;
    decode_execution(&bytes, &raw, index)
}

pub(crate) fn decode_event_value(
    bytes: &[u8],
    raw: &[u8],
) -> Result<scale_value::Value<u32>, String> {
    use frame_metadata::{v14::StorageEntryType, RuntimeMetadata};
    let metadata = nodeclient::codec::decode_runtime_metadata(bytes)?;
    macro_rules! event_type {
        ($meta:expr) => {{
            let meta = $meta;
            let ty = meta
                .pallets
                .iter()
                .find(|p| p.name == "System")
                .and_then(|p| p.storage.as_ref())
                .and_then(|s| s.entries.iter().find(|e| e.name == "Events"))
                .and_then(|entry| match &entry.ty {
                    StorageEntryType::Plain(ty) => Some(ty.id),
                    _ => None,
                })
                .ok_or("元数据缺少System.Events")?;
            (meta.types, ty)
        }};
    }
    let (types, ty) = match metadata {
        RuntimeMetadata::V14(meta) => event_type!(meta),
        RuntimeMetadata::V15(meta) => event_type!(meta),
        RuntimeMetadata::V16(meta) => event_type!(meta),
        _ => return Err("不支持的Runtime元数据".into()),
    };
    let mut input = raw;
    let events =
        scale_value::scale::decode_as_type(&mut input, ty, &types).map_err(|e| e.to_string())?;
    if !input.is_empty() {
        return Err("事件存在尾随字节".into());
    }
    Ok(events)
}

#[cfg(test)]
pub(crate) fn decode_dispatch_result(bytes: &[u8], raw: &[u8], index: u32) -> Result<(), String> {
    if decode_execution(bytes, raw, index)? {
        Ok(())
    } else {
        Err("跨链转发交易已最终确认但执行失败".into())
    }
}
fn decode_execution(bytes: &[u8], raw: &[u8], index: u32) -> Result<bool, String> {
    use scale_value::{Composite, ValueDef};
    let events = decode_event_value(bytes, raw)?;
    let ValueDef::Composite(records) = events.value else {
        return Err("Events不是列表".into());
    };
    for record in records.values() {
        let ValueDef::Composite(Composite::Named(fields)) = &record.value else {
            continue;
        };
        let Some(phase) = fields
            .iter()
            .find(|(name, _)| name == "phase")
            .map(|(_, value)| value)
        else {
            continue;
        };
        let ValueDef::Variant(phase) = &phase.value else {
            continue;
        };
        if phase.name != "ApplyExtrinsic"
            || phase.values.values().next().and_then(|v| v.as_u128()) != Some(index.into())
        {
            continue;
        }
        let Some(event) = fields
            .iter()
            .find(|(name, _)| name == "event")
            .map(|(_, value)| value)
        else {
            continue;
        };
        let ValueDef::Variant(event) = &event.value else {
            continue;
        };
        if event.name != "System" {
            continue;
        }
        let Some(event) = event.values.values().next() else {
            continue;
        };
        let ValueDef::Variant(event) = &event.value else {
            continue;
        };
        match event.name.as_str() {
            "ExtrinsicSuccess" => return Ok(true),
            "ExtrinsicFailed" => return Ok(false),
            _ => {}
        }
    }
    Err("最终确认区块缺少本笔执行回执".into())
}

pub(crate) fn sent_at(
    url: &str,
    block: H256,
    index: u32,
) -> Result<Option<crosschain::PacketId>, String> {
    let parent = *header(url, block)?.parent_hash();
    let metadata = unhex(&rpc(url, "state_getMetadata", json!([parent]))?)?;
    let raw = unhex(&storage(
        url,
        &crosschain::proof::storage_key(b"System", b"Events"),
        block,
    )?)?;
    sent_event(&metadata, &raw, index)
}
pub(crate) fn sent_event(
    metadata: &[u8],
    raw: &[u8],
    index: u32,
) -> Result<Option<crosschain::PacketId>, String> {
    Ok(packet_event(metadata, raw, Some(index), "Sent", None)?.map(|v| v.0))
}
pub(crate) fn packet_event(
    metadata: &[u8],
    raw: &[u8],
    index: Option<u32>,
    name: &str,
    expected: Option<crosschain::PacketId>,
) -> Result<Option<(crosschain::PacketId, Option<bool>)>, String> {
    use scale_value::{Composite, ValueDef};
    fn field<'a>(
        value: &'a scale_value::Value<u32>,
        name: &str,
    ) -> Option<&'a scale_value::Value<u32>> {
        let ValueDef::Composite(Composite::Named(fields)) = &value.value else {
            return None;
        };
        fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
    fn hash(value: &scale_value::Value<u32>) -> Option<H256> {
        let ValueDef::Composite(fields) = &value.value else {
            return None;
        };
        if fields.len() == 1 {
            return hash(fields.values().next()?);
        }
        let bytes = fields
            .values()
            .map(|v| v.as_u128().and_then(|n| u8::try_from(n).ok()))
            .collect::<Option<Vec<_>>>()?;
        Some(H256::from(<[u8; 32]>::try_from(bytes).ok()?))
    }
    let events = decode_event_value(metadata, raw)?;
    let ValueDef::Composite(records) = events.value else {
        return Err("Events不是列表".into());
    };
    for record in records.values() {
        let Some(phase) = field(record, "phase") else {
            continue;
        };
        let ValueDef::Variant(phase) = &phase.value else {
            continue;
        };
        if phase.name != "ApplyExtrinsic"
            || index.is_some_and(|index| {
                phase.values.values().next().and_then(|v| v.as_u128()) != Some(index.into())
            })
        {
            continue;
        }
        let Some(event) = field(record, "event") else {
            continue;
        };
        let ValueDef::Variant(event) = &event.value else {
            continue;
        };
        if event.name != "CrossChain" {
            continue;
        }
        let Some(event) = event.values.values().next() else {
            continue;
        };
        let ValueDef::Variant(event) = &event.value else {
            continue;
        };
        if event.name != name {
            continue;
        }
        let Composite::Named(fields) = &event.values else {
            return Err("Sent字段无效".into());
        };
        let id = fields
            .iter()
            .find(|(k, _)| k == "id")
            .map(|(_, v)| v)
            .ok_or("Sent缺少id")?;
        let source = field(id, "source")
            .and_then(hash)
            .ok_or("Sent来源身份无效")?;
        let nonce = field(id, "nonce")
            .and_then(|v| v.as_u128())
            .and_then(|v| u64::try_from(v).ok())
            .ok_or("Sent序号无效")?;
        let id = crosschain::PacketId { source, nonce };
        if expected.is_some_and(|expected| expected != id) {
            continue;
        }
        let refunded = fields
            .iter()
            .find(|(key, _)| key == "refunded")
            .and_then(|(_, v)| v.as_bool());
        return Ok(Some((id, refunded)));
    }
    Ok(None)
}

/// 仅隔离节点验收使用：把同一客户端接到真实节点RPC模块，不改变生产HTTPS信任。 / Only isolate the node for acceptance and use: connect the same client to the real node RPC module without changing the production of HTTPS trust.
#[cfg(any(test, feature = "test-support"))]
pub mod testing {
    use super::*;
    use std::cell::RefCell;
    type Transport = Box<dyn Fn(&str, &str, Value) -> Result<Value, String>>;
    thread_local! {static RPC: RefCell<Option<Transport>> = RefCell::new(None);}
    thread_local! {static NETWORKS: RefCell<Vec<(H256,String)>> = const { RefCell::new(Vec::new()) };}
    pub(super) fn network(genesis: H256) -> Option<String> {
        NETWORKS.with(|n| {
            n.borrow()
                .iter()
                .find(|(id, _)| *id == genesis)
                .map(|(_, u)| u.clone())
        })
    }
    pub fn with_networks<R>(networks: Vec<(H256, String)>, run: impl FnOnce() -> R) -> R {
        struct Reset(Vec<(H256, String)>);
        impl Drop for Reset {
            fn drop(&mut self) {
                NETWORKS.with(|n| *n.borrow_mut() = std::mem::take(&mut self.0));
            }
        }
        let _reset = Reset(NETWORKS.with(|n| n.replace(networks)));
        run()
    }
    pub(super) fn call(url: &str, method: &str, params: Value) -> Option<Result<Value, String>> {
        RPC.with(|rpc| rpc.borrow().as_ref().map(|f| f(url, method, params)))
    }
    pub fn with_rpc<R>(
        transport: impl Fn(&str, &str, Value) -> Result<Value, String> + 'static,
        run: impl FnOnce() -> R,
    ) -> R {
        struct Reset(Option<Transport>);
        impl Drop for Reset {
            fn drop(&mut self) {
                RPC.with(|rpc| *rpc.borrow_mut() = self.0.take());
            }
        }
        let _reset = Reset(RPC.with(|rpc| rpc.replace(Some(Box::new(transport)))));
        run()
    }
}
