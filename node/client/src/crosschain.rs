//! 通过现有 HTTPS JSON-RPC 和 FRAME 授权交易转发28号证明。 / Forward Certificate No. 28 through the existing HTTPS JSON-RPC and FRAME authorized transactions.
use codec::{DecodeAll, Encode};
use runtime::crosschain::{
    self,
    proof::{ChainHeader, ClientState, EncodedProof, Headers},
    Outgoing, Receipt,
};
use serde_json::{json, Value};
use sp_core::H256;
use sp_runtime::traits::Header as _;
use std::time::{Duration, Instant};

pub mod transaction;

fn rpc(url: &str, method: &str, params: Value) -> Result<Value, String> {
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
fn unhex(value: &Value) -> Result<Vec<u8>, String> {
    hex::decode(
        value
            .as_str()
            .ok_or("RPC缺少十六进制值")?
            .strip_prefix("0x")
            .ok_or("RPC十六进制缺少前缀")?,
    )
    .map_err(|e| e.to_string())
}
fn decode<T: DecodeAll>(value: &Value) -> Result<T, String> {
    T::decode_all(&mut &unhex(value)?[..]).map_err(|e| format!("链上SCALE解码失败: {e}"))
}
fn hash_at(url: &str, number: u32) -> Result<H256, String> {
    serde_json::from_value(rpc(url, "chain_getBlockHash", json!([number]))?)
        .map_err(|e| e.to_string())
}
fn finalized(url: &str) -> Result<H256, String> {
    serde_json::from_value(rpc(url, "chain_getFinalizedHead", json!([]))?)
        .map_err(|e| e.to_string())
}
fn header(url: &str, hash: H256) -> Result<ChainHeader, String> {
    serde_json::from_value(rpc(url, "chain_getHeader", json!([hash]))?).map_err(|e| e.to_string())
}
fn storage(url: &str, key: &[u8], at: H256) -> Result<Value, String> {
    rpc(
        url,
        "state_getStorage",
        json!([format!("0x{}", hex::encode(key)), at]),
    )
}
fn read<T: DecodeAll>(url: &str, key: &[u8], at: H256) -> Result<Option<T>, String> {
    let value = storage(url, key, at)?;
    if value.is_null() {
        Ok(None)
    } else {
        decode(&value).map(Some)
    }
}
fn storage_proof(url: &str, keys: &[Vec<u8>], at: H256) -> Result<EncodedProof, String> {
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
struct Endpoint {
    url: String,
    genesis: H256,
}
impl Endpoint {
    fn new(url: &str) -> Result<Self, String> {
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
    fn submit(&self, call: runtime::RuntimeCall) -> Result<(), String> {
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
    fn submit_encoded(&self, encoded: &str, before: H256, start: u32) -> Result<Value, String> {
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
fn dispatch_result(url: &str, block: H256, index: u32) -> Result<(), String> {
    let parent = *header(url, block)?.parent_hash();
    let bytes = unhex(&rpc(url, "state_getMetadata", json!([parent]))?)?;
    let raw = unhex(&storage(
        url,
        &crosschain::proof::storage_key(b"System", b"Events"),
        block,
    )?)?;
    decode_dispatch_result(&bytes, &raw, index)
}

fn decode_event_value(bytes: &[u8], raw: &[u8]) -> Result<scale_value::Value<u32>, String> {
    use frame_metadata::{v14::StorageEntryType, RuntimeMetadata};
    let metadata = crate::codec::decode_runtime_metadata(bytes)?;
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

fn decode_dispatch_result(bytes: &[u8], raw: &[u8], index: u32) -> Result<(), String> {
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

fn sent_at(url: &str, block: H256, index: u32) -> Result<Option<crosschain::PacketId>, String> {
    let parent = *header(url, block)?.parent_hash();
    let metadata = unhex(&rpc(url, "state_getMetadata", json!([parent]))?)?;
    let raw = unhex(&storage(
        url,
        &crosschain::proof::storage_key(b"System", b"Events"),
        block,
    )?)?;
    sent_event(&metadata, &raw, index)
}
fn sent_event(
    metadata: &[u8],
    raw: &[u8],
    index: u32,
) -> Result<Option<crosschain::PacketId>, String> {
    Ok(packet_event(metadata, raw, Some(index), "Sent", None)?.map(|v| v.0))
}
fn packet_event(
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

fn submit(endpoint: &Endpoint, call: crosschain::Call<runtime::Runtime>) -> Result<(), String> {
    endpoint.submit(runtime::RuntimeCall::CrossChain(call))
}
fn info_key() -> Vec<u8> {
    crosschain::proof::storage_key(b"CrossChain", b"LocalDescriptor")
}
fn registration_key() -> Vec<u8> {
    crosschain::proof::storage_key(b"CrossChain", b"LocalRegistrationHash")
}

fn client_key(chain: H256) -> Vec<u8> {
    crosschain::Clients::<runtime::Runtime>::hashed_key_for(chain)
}

/// 同步一个有已保存最终性证明的检查点；资料尚未齐全时留到后续轮次。 / Synchronize a checkpoint with a persisted finality proof; defer it to a later round if the required data is incomplete.
fn sync(source: &Endpoint, target: &Endpoint) -> Result<H256, String> {
    let target_head = finalized(&target.url)?;
    let mut state: Option<ClientState> =
        read(&target.url, &client_key(source.genesis), target_head)?;
    if state.is_none() {
        let proof = storage_proof(
            &source.url,
            &[
                crosschain::proof::storage_key(b"Grandpa", b"Authorities"),
                crosschain::proof::storage_key(b"GrandpaFinality", b"Authorities"),
                info_key(),
                registration_key(),
            ],
            source.genesis,
        )?;
        submit(
            target,
            crosschain::Call::register_chain {
                genesis: Box::new(header(&source.url, source.genesis)?),
                proof,
            },
        )?;
        state = read(
            &target.url,
            &client_key(source.genesis),
            finalized(&target.url)?,
        )?;
    }
    let state = state.ok_or("登记后缺少链状态")?;
    let head = finalized(&source.url)?;
    let height = *header(&source.url, head)?.number();
    if height <= *state.header.number() {
        return Ok(state.header.hash());
    }
    let end = height.min(
        state
            .header
            .number()
            .saturating_add(crosschain::proof::MAX_HEADERS),
    );
    let mut batch = CheckpointBatch::new(&state);
    for number in state.header.number().saturating_add(1)..=end {
        let hash = hash_at(&source.url, number)?;
        let block = rpc(&source.url, "chain_getBlock", json!([hash]))?;
        let proof = finality_proof(&block["justifications"])?;
        if batch.push(header(&source.url, hash)?, proof)? {
            break;
        }
    }
    if let Some((headers, justification)) = batch.finish()? {
        let hash = headers.last().ok_or("头部批次为空")?.hash();
        let state_proof = storage_proof(&source.url, &[info_key(), registration_key()], hash)?;
        submit(
            target,
            crosschain::Call::submit_headers {
                chain: source.genesis,
                headers,
                justification,
                state_proof,
            },
        )?;
        return Ok(hash);
    }
    // 复用已验证头部，以允许旧检查点的未处理消息继续转发。 / Reuse the verified header to allow the unprocessed messages of the old checkpoint to continue forwarding.
    Ok(state.header.hash())
}

/// 只选择当前权威集合可证明的最远检查点，最终性仍由同一 SDK 验证器验收。 / Only select the farthest checkpoint that can be proved by the current authoritative set, and the finality is still accepted by the same SDK validator.
struct CheckpointBatch<'a> {
    state: &'a ClientState,
    headers: Vec<ChainHeader>,
    boundary: Option<u32>,
    selected: Option<(usize, EncodedProof)>,
}
impl<'a> CheckpointBatch<'a> {
    fn new(state: &'a ClientState) -> Self {
        Self {
            state,
            headers: Vec::new(),
            boundary: state.pending.as_ref().map(|p| p.activate_at),
            selected: None,
        }
    }
    /// true 表示已达到权威生效边界；不得跨过缺失证明的换届块。 / True means that the effective boundary of authority has been reached; it is not allowed to cross the replacement block of missing certificate.
    fn push(&mut self, header: ChainHeader, proof: Option<Vec<u8>>) -> Result<bool, String> {
        use sp_consensus_grandpa::ConsensusLog;
        let previous = self.headers.last().unwrap_or(&self.state.header);
        if previous.number().checked_add(1) != Some(*header.number())
            || *header.parent_hash() != previous.hash()
        {
            return Err("同步头部不连续".into());
        }
        if self.headers.len() >= crosschain::proof::MAX_HEADERS as usize
            || self.boundary.is_some_and(|limit| *header.number() > limit)
        {
            return Err("同步批次越过协议或权威边界".into());
        }
        for log in header.digest().logs() {
            if let Some((engine, value)) = log.as_consensus() {
                if engine != crosschain::proof::GRANDPA_ENGINE_ID {
                    continue;
                }
                match ConsensusLog::<u32>::decode_all(&mut &value[..])
                    .map_err(|_| "GRANDPA日志无效")?
                {
                    ConsensusLog::ScheduledChange(change) => {
                        if self.boundary.is_some() {
                            return Err("重叠权威变更".into());
                        }
                        self.boundary = Some(
                            header
                                .number()
                                .checked_add(change.delay)
                                .ok_or("权威生效高度溢出")?,
                        );
                    }
                    ConsensusLog::ForcedChange(_, _) => return Err("协议不支持强制权威变更".into()),
                    _ => {}
                }
            }
        }
        let stop = self.boundary == Some(*header.number());
        self.headers.push(header);
        if let Some(proof) = proof {
            self.selected = Some((
                self.headers.len(),
                proof.try_into().map_err(|_| "最终性证明超过协议上限")?,
            ));
        }
        Ok(stop)
    }
    fn finish(mut self) -> Result<Option<(Headers, EncodedProof)>, String> {
        let Some((count, proof)) = self.selected else {
            return Ok(None);
        };
        self.headers.truncate(count);
        let headers: Headers = self.headers.try_into().map_err(|_| "头部批次过长")?;
        crosschain::proof::advance(self.state, &headers, &proof)
            .map_err(|e| format!("检查点验证失败: {e}"))?;
        Ok(Some((headers, proof)))
    }
}

fn finality_proof(value: &Value) -> Result<Option<Vec<u8>>, String> {
    let proofs: Option<sp_runtime::Justifications> =
        serde_json::from_value(value.clone()).map_err(|e| format!("RPC最终性证明格式无效: {e}"))?;
    Ok(proofs.and_then(|items| {
        items
            .into_iter()
            .find(|(engine, _)| *engine == crosschain::proof::GRANDPA_ENGINE_ID)
            .map(|(_, bytes)| bytes)
    }))
}

fn outgoing(source: &Endpoint, at: H256) -> Result<Vec<Outgoing>, String> {
    let prefix = crosschain::proof::storage_key(b"CrossChain", b"Outbound");
    let prefix_hex = format!("0x{}", hex::encode(prefix));
    let mut cursor: Option<String> = None;
    let mut result = Vec::new();
    loop {
        let page = rpc(
            &source.url,
            "state_getKeysPaged",
            json!([prefix_hex, 128, cursor, at]),
        )?;
        let page = page.as_array().ok_or("RPC存储分页无效")?;
        if page.is_empty() {
            break;
        }
        for key in page {
            let key = unhex(key)?;
            let value = read(&source.url, &key, at)?.ok_or("消息存储缺失")?;
            result.push(value);
        }
        cursor = page.last().and_then(Value::as_str).map(str::to_string);
    }
    Ok(result)
}

fn relay_pair(source: &Endpoint, target: &Endpoint) -> Result<(), String> {
    let at = sync(source, target)?;
    for outgoing in outgoing(source, at)? {
        let packet = outgoing.packet;
        if packet.target != target.genesis {
            continue;
        }
        let receipt_key = crosschain::Pallet::<runtime::Runtime>::receipt_key(packet.id);
        let receipt: Option<Receipt> = read(&target.url, &receipt_key, finalized(&target.url)?)?;
        if receipt.is_none() {
            let time: u64 = read(
                &target.url,
                &crosschain::proof::storage_key(b"Timestamp", b"Now"),
                finalized(&target.url)?,
            )?
            .unwrap_or(0);
            if time < packet.expires_at {
                let proof = storage_proof(
                    &source.url,
                    &[crosschain::Pallet::<runtime::Runtime>::outbound_key(
                        packet.id.nonce,
                    )],
                    at,
                )?;
                submit(target, crosschain::Call::receive { packet, proof })?;
            }
        }
    }
    // 对端头部同步后，按已验证快照确认执行回执或证明到期未接收。 / After the header is synchronized, confirm the receipt according to the verified snapshot or prove that the expiration has not been received.
    let at_target = sync(target, source)?;
    for outgoing in outgoing(source, finalized(&source.url)?)? {
        let packet = outgoing.packet;
        if packet.target != target.genesis {
            continue;
        }
        let receipt_key = crosschain::Pallet::<runtime::Runtime>::receipt_key(packet.id);
        let receipt: Option<Receipt> = read(&target.url, &receipt_key, at_target)?;
        match receipt {
            Some(Receipt::Success | Receipt::Rejected) => {
                let proof = storage_proof(&target.url, &[receipt_key], at_target)?;
                submit(
                    source,
                    crosschain::Call::acknowledge {
                        nonce: packet.id.nonce,
                        proof,
                    },
                )?;
            }
            None => {
                let time_key = crosschain::proof::storage_key(b"Timestamp", b"Now");
                let time: u64 = read(&target.url, &time_key, at_target)?.unwrap_or(0);
                if time >= packet.expires_at {
                    let proof = storage_proof(&target.url, &[receipt_key, time_key], at_target)?;
                    submit(
                        source,
                        crosschain::Call::refund {
                            nonce: packet.id.nonce,
                            proof,
                        },
                    )?;
                }
            }
            Some(Receipt::Forwarded(_)) => {}
        }
    }
    Ok(())
}

/// 在提供的公民链端点间自动登记和双向转发，证明通过 SDK 授权交易提交。 / Automatic registration and two-way forwarding between the provided CitizenChain endpoints prove that the transaction is submitted through the SDK.
pub fn relay(urls: &[String], once: bool, interval_secs: u64) -> Result<(), String> {
    if urls.len() < 2 || interval_secs == 0 {
        return Err("至少需要两个HTTPS端点，轮询间隔须大于零".into());
    }
    loop {
        let mut failure = None;
        let mut endpoints = Vec::new();
        for url in urls {
            match Endpoint::new(url) {
                Ok(endpoint) => endpoints.push(endpoint),
                Err(error) => {
                    eprintln!("跨链端点暂不可用: {error}");
                    failure = Some(error);
                }
            }
        }
        for source in &endpoints {
            for target in &endpoints {
                if source.genesis == target.genesis {
                    continue;
                }
                if let Err(error) = relay_pair(source, target) {
                    eprintln!(
                        "跨链转发 {} → {}: {}",
                        source.genesis, target.genesis, error
                    );
                    failure = Some(error);
                }
            }
        }
        if once {
            return failure.map_or(Ok(()), Err);
        }
        std::thread::sleep(Duration::from_secs(interval_secs));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "test-support")]
    #[test]
    fn endpoint_checks_actual_block_zero_instead_of_trusting_reported_hash() {
        let zero = ChainHeader::new(
            0,
            H256::repeat_byte(1),
            H256::repeat_byte(2),
            H256::zero(),
            Default::default(),
        );
        let mut nonzero = zero.clone();
        nonzero.set_number(1);
        let mut parent = zero.clone();
        parent.set_parent_hash(H256::repeat_byte(3));
        for (block, reported, valid) in [
            (zero.clone(), zero.hash(), true),
            (zero.clone(), H256::repeat_byte(4), false),
            (nonzero.clone(), nonzero.hash(), false),
            (parent.clone(), parent.hash(), false),
        ] {
            testing::with_rpc(
                move |_, method, _| match method {
                    "chain_getBlockHash" => Ok(json!(reported)),
                    "chain_getHeader" => Ok(json!(block)),
                    _ => Err("unexpected RPC".into()),
                },
                || assert_eq!(Endpoint::new("https://isolated").is_ok(), valid),
            );
        }
    }

    #[test]
    fn relay_reads_sdk_justifications_without_custom_json_encoding() {
        let proofs =
            sp_runtime::Justifications::from((crosschain::proof::GRANDPA_ENGINE_ID, vec![1, 2, 3]));
        assert_eq!(
            finality_proof(&serde_json::to_value(proofs).unwrap()).unwrap(),
            Some(vec![1, 2, 3])
        );
        assert_eq!(finality_proof(&Value::Null).unwrap(), None);
        assert!(finality_proof(&json!([["fake", "proof"]])).is_err());
    }

    #[test]
    fn relay_checks_exact_finalized_extrinsic_result_using_runtime_metadata() {
        let metadata: Vec<u8> = runtime::Runtime::metadata().into();
        let events: Vec<frame_system::EventRecord<runtime::RuntimeEvent, H256>> = vec![
            frame_system::EventRecord {
                phase: frame_system::Phase::ApplyExtrinsic(2),
                event: runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicFailed {
                    dispatch_error: sp_runtime::DispatchError::Other("test failure"),
                    dispatch_info: Default::default(),
                }),
                topics: vec![],
            },
            frame_system::EventRecord {
                phase: frame_system::Phase::ApplyExtrinsic(3),
                event: runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicSuccess {
                    dispatch_info: Default::default(),
                }),
                topics: vec![],
            },
        ];
        let encoded = events.encode();
        assert!(decode_dispatch_result(&metadata, &encoded, 3).is_ok());
        assert!(decode_dispatch_result(&metadata, &encoded, 2).is_err());
        assert!(decode_dispatch_result(&metadata, &encoded, 1).is_err());
        let mut trailing = encoded;
        trailing.push(0);
        assert!(decode_dispatch_result(&metadata, &trailing, 3).is_err());
    }
    fn checkpoint_state() -> ClientState {
        ClientState {
            header: ChainHeader::new(
                0,
                H256::zero(),
                H256::zero(),
                H256::zero(),
                Default::default(),
            ),
            authorities: crosschain::proof::data::authorities(1),
            set_id: 0,
            pending: None,
        }
    }
    #[test]
    fn batch_uses_farthest_proof_instead_of_first_block() {
        let state = checkpoint_state();
        let headers = crosschain::proof::data::headers(&state.header, 1024, H256::repeat_byte(3));
        let mut batch = CheckpointBatch::new(&state);
        for h in &headers {
            assert!(!batch
                .push(
                    h.clone(),
                    Some(crosschain::proof::data::justification(h, 1, 0).into_inner())
                )
                .unwrap());
        }
        let (selected, proof) = batch.finish().unwrap().unwrap();
        assert_eq!(selected.len(), 1024);
        assert_eq!(
            *crosschain::proof::advance(&state, &selected, &proof)
                .unwrap()
                .header
                .number(),
            1024
        );
    }
    #[test]
    fn batch_stops_at_rotation_and_waits_for_activation_proof() {
        use sp_consensus_grandpa::{ConsensusLog, ScheduledChange};
        use sp_runtime::DigestItem;
        let state = checkpoint_state();
        let mut previous = state.header.clone();
        let mut headers = Vec::new();
        for n in 1..=8 {
            let mut digest = sp_runtime::generic::Digest::default();
            if n == 2 {
                digest.push(DigestItem::Consensus(
                    crosschain::proof::GRANDPA_ENGINE_ID,
                    ConsensusLog::<u32>::ScheduledChange(ScheduledChange {
                        next_authorities: state.authorities.to_vec(),
                        delay: 3,
                    })
                    .encode(),
                ));
            }
            let h = ChainHeader::new(
                n,
                H256::zero(),
                H256::repeat_byte(3),
                previous.hash(),
                digest,
            );
            headers.push(h.clone());
            previous = h;
        }
        let mut batch = CheckpointBatch::new(&state);
        for h in &headers[..5] {
            let stop = batch
                .push(
                    h.clone(),
                    Some(crosschain::proof::data::justification(h, 1, 0).into_inner()),
                )
                .unwrap();
            assert_eq!(stop, *h.number() == 5);
        }
        let (selected, proof) = batch.finish().unwrap().unwrap();
        let next = crosschain::proof::advance(&state, &selected, &proof).unwrap();
        assert_eq!(next.set_id, 1);
        assert!(next.pending.is_none());
        let mut batch = CheckpointBatch::new(&state);
        for h in &headers[..5] {
            batch
                .push(
                    h.clone(),
                    (*h.number() != 5)
                        .then(|| crosschain::proof::data::justification(h, 1, 0).into_inner()),
                )
                .unwrap();
        }
        let (selected, proof) = batch.finish().unwrap().unwrap();
        let before = crosschain::proof::advance(&state, &selected, &proof).unwrap();
        assert_eq!(*before.header.number(), 4);
        let mut waiting = CheckpointBatch::new(&before);
        assert!(waiting.push(headers[4].clone(), None).unwrap());
        assert!(waiting.finish().unwrap().is_none());
        let mut batch = CheckpointBatch::new(&next);
        for h in &headers[5..] {
            batch
                .push(
                    h.clone(),
                    Some(crosschain::proof::data::justification(h, 1, 1).into_inner()),
                )
                .unwrap();
        }
        assert_eq!(batch.finish().unwrap().unwrap().0.len(), 3);
    }
    #[test]
    fn batch_rejects_forged_checkpoint_and_noncontiguous_headers() {
        let state = checkpoint_state();
        let headers = crosschain::proof::data::headers(&state.header, 2, H256::repeat_byte(3));
        assert!(CheckpointBatch::new(&state)
            .push(headers[1].clone(), None)
            .is_err());
        let mut batch = CheckpointBatch::new(&state);
        batch.push(headers[0].clone(), Some(vec![0; 10])).unwrap();
        assert!(batch.finish().is_err());
    }
    #[test]
    fn metadata_events_return_exact_packet_and_terminal_refund() {
        let id = crosschain::PacketId {
            source: H256::repeat_byte(7),
            nonce: 42,
        };
        let events: Vec<frame_system::EventRecord<runtime::RuntimeEvent, H256>> = vec![
            frame_system::EventRecord {
                phase: frame_system::Phase::ApplyExtrinsic(3),
                event: runtime::RuntimeEvent::CrossChain(crosschain::Event::Sent {
                    id,
                    target: H256::repeat_byte(8),
                    fee: 10,
                }),
                topics: vec![],
            },
            frame_system::EventRecord {
                phase: frame_system::Phase::ApplyExtrinsic(4),
                event: runtime::RuntimeEvent::CrossChain(crosschain::Event::Settled {
                    id,
                    refunded: true,
                }),
                topics: vec![],
            },
        ];
        let metadata: Vec<u8> = runtime::Runtime::metadata().into();
        assert_eq!(
            sent_event(&metadata, &events.encode(), 3).unwrap(),
            Some(id)
        );
        assert!(sent_event(&metadata, &events.encode(), 4)
            .unwrap()
            .is_none());
        assert_eq!(
            packet_event(&metadata, &events.encode(), None, "Settled", Some(id)).unwrap(),
            Some((id, Some(true)))
        );
        assert!(packet_event(
            &metadata,
            &events.encode(),
            None,
            "Settled",
            Some(crosschain::PacketId {
                source: id.source,
                nonce: 41
            })
        )
        .unwrap()
        .is_none());
    }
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
