//! 跨链转账和兑换复用既有节点接口与SDK；不自建账本或密码学实现。 / Cross-chain transfers and swaps reuse node interfaces and SDKs, without another ledger or cryptographic implementation.
use codec::{DecodeAll, Encode};
use runtime::crosschain::{
    self,
    proof::{ChainHeader, EncodedProof},
};
use serde_json::{json, Value};
use sp_core::H256;
use sp_runtime::traits::Header as _;
use std::time::{Duration, Instant};

pub(crate) fn rpc(url: &str, method: &str, params: Value) -> Result<Value, String> {
    #[cfg(feature = "test-support")]
    if let Some(result) = testing::call(url, method, params.clone()) {
        return result;
    }
    nodedesktop::rpc::rpc_post_url(
        url,
        method,
        params,
        Duration::from_secs(30),
        2 * primitives::core_const::MAX_BLOCK_BYTES as u64
            + nodedesktop::constants::RPC_RESPONSE_LIMIT_SMALL,
    )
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
pub(crate) struct Endpoint {
    pub(crate) url: String,
    pub(crate) genesis: H256,
}
impl Endpoint {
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
        let before = finalized(&self.url)?;
        let start = *header(&self.url, before)?.number();
        let extrinsic =
            runtime::UncheckedExtrinsic(sp_runtime::generic::UncheckedExtrinsic::new_transaction(
                call,
                chain_signing::build_tx_extension(0),
            ));
        let encoded = chain_signing::signed_extrinsic_hex(&extrinsic);
        self.submit_encoded(&encoded, before, start).map(|_| ())
    }
    pub(crate) fn submit_encoded(
        &self,
        encoded: &str,
        before: H256,
        start: u32,
    ) -> Result<Value, String> {
        let dry_run = rpc(&self.url, "system_dryRun", json!([encoded, before]))?;
        if dry_run.as_str() != Some("0x0000") {
            return Err("跨链转发交易 dry-run 被拒绝".into());
        }
        let tx_hash = rpc(&self.url, "author_submitExtrinsic", json!([encoded]))?;
        let deadline = Instant::now() + Duration::from_secs(900);
        let mut next = start.checked_add(1).ok_or("块高溢出")?;
        while Instant::now() < deadline {
            let head = finalized(&self.url)?;
            let height = *header(&self.url, head)?.number();
            while next <= height {
                let hash = hash_at(&self.url, next)?;
                let block = rpc(&self.url, "chain_getBlock", json!([hash]))?;
                let extrinsics = block["block"]["extrinsics"]
                    .as_array()
                    .ok_or("RPC区块交易无效")?;
                if let Some(index) = extrinsics
                    .iter()
                    .position(|value| value.as_str() == Some(encoded))
                {
                    dispatch_result(&self.url, hash, index as u32)?;
                    return Ok(
                        json!({"txHash": tx_hash, "finalizedBlock": hash, "finalizedNumber": next, "extrinsicIndex": index}),
                    );
                }
                next = next.checked_add(1).ok_or("块高溢出")?;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Err("转发交易等待最终确认超时，下一轮将按链上状态重试".into())
    }
}

// 以执行区块的真实元数据解码事件，各国治理事件的类型可独立演进。 / By decoding events by the real metadata of the execution block, the types of governance events in each country can evolve independently.
pub(crate) fn dispatch_result(url: &str, block: H256, index: u32) -> Result<(), String> {
    let parent = *header(url, block)?.parent_hash();
    let bytes = unhex(&rpc(url, "state_getMetadata", json!([parent]))?)?;
    let raw = unhex(&storage(
        url,
        &crosschain::proof::storage_key(b"System", b"Events"),
        block,
    )?)?;
    decode_dispatch_result(&bytes, &raw, index)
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

pub(crate) fn decode_dispatch_result(bytes: &[u8], raw: &[u8], index: u32) -> Result<(), String> {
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
            "ExtrinsicSuccess" => return Ok(()),
            "ExtrinsicFailed" => return Err("跨链转发交易已最终确认但执行失败".into()),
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
#[cfg(feature = "test-support")]
pub mod testing {
    use super::*;
    use std::cell::RefCell;
    type Transport = Box<dyn Fn(&str, &str, Value) -> Result<Value, String>>;
    thread_local! {static RPC: RefCell<Option<Transport>> = RefCell::new(None);}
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
