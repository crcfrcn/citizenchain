//! 跨链转账和兑换复用既有节点接口与SDK；不自建账本或密码学实现。 / Cross-chain transfers and swaps reuse node interfaces and SDKs, without another ledger or cryptographic implementation.
use crate::chain::*;
use crate::transaction::Prepared;
#[cfg(test)]
use crate::transaction::{assemble, material};
use crate::transfer::delivery::*;
#[cfg(test)]
use codec::Encode;
use runtime::crosschain::{self, proof::ClientState, Outgoing, Receipt};
use serde_json::{json, Value};
#[cfg(test)]
use sp_core::Pair;
use sp_core::H256;
use sp_runtime::traits::Header as _;
use sp_runtime::AccountId32;
pub(crate) fn review(call: &runtime::RuntimeCall) -> Result<Value, String> {
    match call {
        runtime::RuntimeCall::CrossChain(crosschain::Call::send {
            destination,
            asset_origin,
            recipient,
            amount,
            expires_at,
        }) if *amount > 0 => Ok(json!({"action":"send", "destination":destination,
            "assetOrigin":asset_origin, "recipient":format!("0x{}",hex::encode(recipient.as_ref() as &[u8])),
            "amount":amount.to_string(), "expiresAt":expires_at})),
        runtime::RuntimeCall::CrossChain(crosschain::Call::transfer_foreign {
            asset_origin,
            to,
            amount,
        }) if *amount > 0 => Ok(
            json!({"action":"transferForeign", "assetOrigin":asset_origin,
                "recipient":format!("0x{}",hex::encode(to.as_ref() as &[u8])), "amount":amount.to_string()}),
        ),
        _ => Err("只允许非零跨链发送或外来资产本链转账".into()),
    }
}
pub fn prepare(
    url: &str,
    account: H256,
    destination: Option<H256>,
    issuer: Option<H256>,
    recipient: H256,
    amount: u128,
    expires_at: Option<u64>,
) -> Result<Prepared, String> {
    let endpoint = Endpoint::new(url)?;
    let at = finalized(url)?;
    let issuer = issuer.unwrap_or(endpoint.genesis);
    let call = if let Some(destination) = destination {
        if destination == endpoint.genesis {
            return Err("跨链目标不能为本链".into());
        }
        for peer in [destination, issuer] {
            if peer != endpoint.genesis
                && read::<H256>(
                    url,
                    &crosschain::VerifiedRegistrations::<runtime::Runtime>::hashed_key_for(peer),
                    at,
                )?
                .is_none()
            {
                return Err("目标链或发行链尚未通过CC58完整登记验收".into());
            }
            if peer != endpoint.genesis
                && read::<crosschain::Descriptor>(
                    url,
                    &crosschain::Peers::<runtime::Runtime>::hashed_key_for(peer),
                    at,
                )?
                .is_none()
            {
                return Err("目标链或发行链尚未完成登记".into());
            }
        }
        let expiry = expires_at.ok_or("跨链发送必须提供expires-at绝对毫秒时间")?;
        let now: u64 = read(
            url,
            &crosschain::proof::storage_key(b"Timestamp", b"Now"),
            at,
        )?
        .unwrap_or(0);
        if expiry <= now {
            return Err("到期时间不晚于发送链时间".into());
        }
        runtime::RuntimeCall::CrossChain(crosschain::Call::send {
            destination,
            asset_origin: issuer,
            recipient: AccountId32::new(*recipient.as_fixed_bytes()),
            amount,
            expires_at: expiry,
        })
    } else {
        if issuer == endpoint.genesis || expires_at.is_some() {
            return Err("本链外来资产转账须指定外来发行链且不设置到期时间".into());
        }
        runtime::RuntimeCall::CrossChain(crosschain::Call::transfer_foreign {
            asset_origin: issuer,
            to: AccountId32::new(*recipient.as_fixed_bytes()),
            amount,
        })
    };
    crate::transaction::prepare_call(url, account, call)
}
fn receipt_json(receipt: Option<&Receipt>) -> Value {
    match receipt {
        None => Value::Null,
        Some(Receipt::Success) => json!({"state":"Success"}),
        Some(Receipt::Rejected) => json!({"state":"Rejected"}),
        Some(Receipt::Forwarded(id)) => {
            json!({"state":"Forwarded","source":id.source,"nonce":id.nonce})
        }
    }
}
/// 本机时间只用于提示等待，不构成退款证明。 / This machine time is only used to prompt and wait, and does not constitute a refund certificate.
fn pending_state(
    receipt: Option<&Receipt>,
    verified: Option<&Receipt>,
    peer_time: u64,
    verified_time: u64,
    expiry: u64,
    local_time: u64,
) -> &'static str {
    match receipt {
        Some(Receipt::Success | Receipt::Rejected) => "AwaitingSettlement",
        Some(Receipt::Forwarded(_)) => "Forwarding",
        None if verified_time >= expiry && verified.is_none() => "RefundReady",
        None if peer_time >= expiry => "AwaitingExpiryProof",
        None if local_time >= expiry => "AwaitingPeerFinality",
        None => "AwaitingDelivery",
    }
}
/// 每条链均按一个最终确认快照查询；第三链跟踪发行链的child消息。 / Each chain is queried by a final confirmation snapshot; the third chain tracks the child message of the distribution chain.
pub fn status(urls: &[String], source: H256, nonce: u64) -> Result<Value, String> {
    status_from(urls, source, nonce, None)
}
pub fn status_from(
    urls: &[String],
    source: H256,
    nonce: u64,
    from: Option<u32>,
) -> Result<Value, String> {
    let mut endpoints = Vec::new();
    let mut errors = Vec::new();
    for url in urls {
        match Endpoint::new(url) {
            Ok(endpoint) => endpoints.push(endpoint),
            Err(error) => errors.push(error),
        }
    }
    if !endpoints.iter().any(|e| e.genesis == source) {
        return Ok(
            json!({"source":source,"nonce":nonce,"state":"SourceUnavailable","rpcErrors":errors}),
        );
    }
    let mut result = status_at(&endpoints, crosschain::PacketId { source, nonce }, 0)?;
    if result["state"] == "NotPending" {
        if let Some(from) = from {
            let endpoint = endpoints
                .iter()
                .find(|e| e.genesis == source)
                .ok_or("缺少源链")?;
            let end = finalized(&endpoint.url)?;
            let end = *header(&endpoint.url, end)?.number();
            let id = crosschain::PacketId { source, nonce };
            for number in (from.max(1)..=end).rev() {
                let block = hash_at(&endpoint.url, number)?;
                let raw = storage(
                    &endpoint.url,
                    &crosschain::proof::storage_key(b"System", b"Events"),
                    block,
                )?;
                if raw.is_null() {
                    continue;
                }
                let parent = *header(&endpoint.url, block)?.parent_hash();
                let metadata = unhex(&rpc(&endpoint.url, "state_getMetadata", json!([parent]))?)?;
                if let Some((_, Some(refunded))) =
                    packet_event(&metadata, &unhex(&raw)?, None, "Settled", Some(id))?
                {
                    result["state"] = json!(if refunded {
                        "Refunded"
                    } else {
                        "SettledSuccess"
                    });
                    result["settledBlock"] = json!(block);
                    result["settledNumber"] = json!(number);
                    break;
                }
            }
        }
    }
    result["rpcErrors"] = json!(errors);
    Ok(result)
}

pub(crate) fn status_at(
    endpoints: &[Endpoint],
    id: crosschain::PacketId,
    depth: u8,
) -> Result<Value, String> {
    let source = endpoints
        .iter()
        .find(|e| e.genesis == id.source)
        .ok_or("缺少消息发送链端点")?;
    let at = finalized(&source.url)?;
    let outgoing: Option<Outgoing> = read(
        &source.url,
        &crosschain::Pallet::<runtime::Runtime>::outbound_key(id.nonce),
        at,
    )?;
    let Some(outgoing) = outgoing else {
        return Ok(
            json!({"source":id.source,"nonce":id.nonce,"at":at,"state":"NotPending",
            "note":"无待结算消息；可能已结算或不存在，请核对已保存的Sent与Settled事件"}),
        );
    };
    if outgoing.packet.id != id {
        return Err("消息身份不匹配".into());
    }
    let Some(target) = endpoints
        .iter()
        .find(|e| e.genesis == outgoing.packet.target)
    else {
        return Ok(
            json!({"source":id.source,"nonce":id.nonce,"at":at,"target":outgoing.packet.target,
            "state":"PeerUnavailable","expiresAt":outgoing.packet.expires_at}),
        );
    };
    let target_at = finalized(&target.url)?;
    let key = crosschain::Pallet::<runtime::Runtime>::receipt_key(id);
    let receipt: Option<Receipt> = read(&target.url, &key, target_at)?;
    let peer_time = read::<u64>(
        &target.url,
        &crosschain::proof::storage_key(b"Timestamp", b"Now"),
        target_at,
    )?
    .unwrap_or(0);
    let client: Option<ClientState> = read(&source.url, &client_key(target.genesis), at)?;
    let (verified_time, verified_receipt) = if let Some(client) = &client {
        let hash = client.header.hash();
        (
            read::<u64>(
                &target.url,
                &crosschain::proof::storage_key(b"Timestamp", b"Now"),
                hash,
            )?
            .unwrap_or(0),
            read::<Receipt>(&target.url, &key, hash)?,
        )
    } else {
        (0, None)
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis()
        .min(u64::MAX as u128) as u64;
    let child = match receipt.as_ref() {
        Some(Receipt::Forwarded(child)) if depth == 0 => {
            Some(status_at(endpoints, *child, depth + 1)?)
        }
        Some(Receipt::Forwarded(_)) => return Err("转发路径超过协议支持层数".into()),
        _ => None,
    };
    Ok(
        json!({"source":id.source,"nonce":id.nonce,"at":at,"target":target.genesis,"targetAt":target_at,
        "state":pending_state(receipt.as_ref(),verified_receipt.as_ref(),peer_time,verified_time,outgoing.packet.expires_at,now),
        "receipt":receipt_json(receipt.as_ref()),"verifiedReceipt":receipt_json(verified_receipt.as_ref()),
        "peerFinalizedTime":peer_time,"verifiedPeerTime":verified_time,"expiresAt":outgoing.packet.expires_at,
        "verifiedHeight":client.as_ref().map(|c|*c.header.number()),"child":child}),
    )
}

#[cfg(test)]
#[path = "../tests/transfer.rs"]
mod tests;
