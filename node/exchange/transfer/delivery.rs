//! 跨链转账和兑换复用既有节点接口与SDK；不自建账本或密码学实现。 / Cross-chain transfers and swaps reuse node interfaces and SDKs, without another ledger or cryptographic implementation.
use crate::chain::*;
use codec::DecodeAll;
use runtime::crosschain::{
    self,
    proof::{ChainHeader, ClientState, EncodedProof, Headers},
    Outgoing, Receipt,
};
use serde_json::{json, Value};
use sp_core::H256;
use sp_runtime::traits::Header as _;
use std::time::Duration;
pub(crate) fn submit(
    endpoint: &Endpoint,
    call: crosschain::Call<runtime::Runtime>,
) -> Result<(), String> {
    endpoint.submit(runtime::RuntimeCall::CrossChain(call))
}
pub(crate) fn info_key() -> Vec<u8> {
    crosschain::proof::storage_key(b"CrossChain", b"LocalDescriptor")
}
pub(crate) fn registration_key() -> Vec<u8> {
    crosschain::proof::storage_key(b"CrossChain", b"LocalRegistrationHash")
}

pub(crate) fn client_key(chain: H256) -> Vec<u8> {
    crosschain::Clients::<runtime::Runtime>::hashed_key_for(chain)
}

/// 同步一个有已保存最终性证明的检查点；资料尚未齐全时留到后续轮次。 / Synchronize a checkpoint with a persisted finality proof; defer it to a later round if the required data is incomplete.
pub(crate) fn sync(source: &Endpoint, target: &Endpoint) -> Result<H256, String> {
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
    let base = state.header.hash();
    let cached = crate::transaction::checkpoint_cache(source.genesis, target.genesis, base);
    let bounded = cached.is_some();
    let mut history = cached.unwrap_or_default();
    let mut batch = CheckpointBatch::new(&state);
    let mut boundary = false;
    for (header, proof) in &history {
        boundary = batch.push(header.clone(), proof.clone())?;
        if boundary {
            break;
        }
    }
    let start = history
        .last()
        .map_or(*state.header.number(), |(h, _)| *h.number());
    let limit = state
        .header
        .number()
        .saturating_add(crosschain::proof::MAX_HEADERS);
    let end = height.min(limit).min(if bounded {
        start.saturating_add(32)
    } else {
        limit
    });
    let progress = (|| {
        // 已缓存末块的证明可能稍后才被RPC持久化，空闲轮次也重新读取。
        if start >= end && !history.is_empty() && batch.selected.is_none() {
            let last = history.last_mut().ok_or("头部缓存为空")?;
            let block = rpc(&source.url, "chain_getBlock", json!([last.0.hash()]))?;
            last.1 = finality_proof(&block["justifications"])?;
            batch = CheckpointBatch::new(&state);
            for (header, proof) in &history {
                if batch.push(header.clone(), proof.clone())? {
                    break;
                }
            }
        }
        if !boundary {
            for number in start.saturating_add(1)..=end {
                let hash = hash_at(&source.url, number)?;
                let block = rpc(&source.url, "chain_getBlock", json!([hash]))?;
                let proof = finality_proof(&block["justifications"])?;
                let header = header(&source.url, hash)?;
                let stop = batch.push(header.clone(), proof.clone())?;
                history.push((header, proof));
                if stop {
                    break;
                }
            }
        }
        Ok::<(), String>(())
    })();
    crate::transaction::save_checkpoint_cache(source.genesis, target.genesis, base, history);
    progress?;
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

pub(crate) fn finality_proof(value: &Value) -> Result<Option<Vec<u8>>, String> {
    let proofs: Option<sp_runtime::Justifications> =
        serde_json::from_value(value.clone()).map_err(|e| format!("RPC最终性证明格式无效: {e}"))?;
    Ok(proofs.and_then(|items| {
        items
            .into_iter()
            .find(|(engine, _)| *engine == crosschain::proof::GRANDPA_ENGINE_ID)
            .map(|(_, bytes)| bytes)
    }))
}

pub(crate) fn outgoing(source: &Endpoint, at: H256) -> Result<Vec<Outgoing>, String> {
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

pub(crate) fn relay_pair(source: &Endpoint, target: &Endpoint) -> Result<(), String> {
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
#[path = "../tests/delivery.rs"]
mod tests;
