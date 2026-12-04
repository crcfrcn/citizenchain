//! 只处理已签跨链发送的指定消息；不执行同钱包兑换。 / Process only the selected signed transfer's messages, never swaps.
use super::delivery::*;
use crate::{
    chain::*,
    transaction::{Confirmed, Job, Outcome, Service},
};
use runtime::crosschain::{self, Outgoing, Receipt};
use serde_json::json;
use sp_core::H256;
use sp_runtime::traits::Header as _;
use std::sync::Arc;

/// 有向登记对：只包含本链、所选链及必要发行链。 / Directed registration pairs contain only the source, destination and required issuer.
pub fn route_pairs(source: H256, destination: H256, issuer: H256) -> Vec<(H256, H256)> {
    if destination == source {
        return Vec::new();
    }
    let mut pairs = vec![(destination, source)];
    if issuer == source {
        pairs.push((source, destination));
    } else {
        pairs.push((issuer, source));
        pairs.push((source, issuer));
        if destination != issuer {
            pairs.push((destination, issuer));
            pairs.push((issuer, destination));
        }
    }
    pairs.dedup();
    pairs
}
fn admitted(service: &Service, peer: H256, host: H256) -> Result<bool, String> {
    let host = service.endpoint(host)?;
    let at = finalized(&host.url)?;
    let descriptor = read::<crosschain::Descriptor>(
        &host.url,
        &crosschain::Peers::<runtime::Runtime>::hashed_key_for(peer),
        at,
    )?;
    let metadata = read::<H256>(
        &host.url,
        &crosschain::VerifiedRegistrations::<runtime::Runtime>::hashed_key_for(peer),
        at,
    )?;
    let Some(descriptor) = descriptor else {
        return Ok(false);
    };
    let Some(metadata) = metadata else {
        return Ok(false);
    };
    if let Some(expected) = registration(peer) {
        return Ok(descriptor.country == expected.country
            && descriptor.decimals == expected.decimals
            && descriptor.version == crosschain::PROTOCOL_VERSION
            && metadata == expected.metadata);
    }
    #[cfg(any(test, feature = "test-support"))]
    return Ok(true);
    #[cfg(not(any(test, feature = "test-support")))]
    Err("对端不在当前节点登记版本中".into())
}
pub(crate) fn prepare(service: &Service, pairs: &[(H256, H256)]) -> Result<bool, String> {
    let mut ready = true;
    for &(peer, host) in pairs {
        if admitted(service, peer, host)? {
            continue;
        }
        let peer = service.endpoint(peer)?;
        let host = service.endpoint(host)?;
        match sync(&peer, &host) {
            Ok(_) => {}
            Err(error) if error == "等待证明交易最终确认" || error == "跨链步骤等待下一轮继续" =>
            {
                ready = false;
                continue;
            }
            Err(error) => return Err(error),
        }
        if !admitted(service, peer.genesis, host.genesis)? {
            ready = false;
        }
    }
    Ok(ready)
}

pub(crate) fn advance(service: &Arc<Service>, job: &mut Job) -> Result<Option<Outcome>, String> {
    let confirmed = job.confirmed.as_ref().ok_or("源链尚未确认")?.clone();
    let source = service.endpoint(service.genesis)?;
    let id = sent_at(&source.url, confirmed.block, confirmed.index)?
        .ok_or("源链成功回执缺少本笔Sent，拒绝猜测到账")?;
    if id.source != service.genesis {
        return Err("源链消息身份不匹配".into());
    }
    let local_at = finalized(&source.url)?;
    let outgoing = read::<Outgoing>(
        &source.url,
        &crosschain::Pallet::<runtime::Runtime>::outbound_key(id.nonce),
        local_at,
    )?;
    let Some(outgoing) = outgoing else {
        return settled(&source, id, &confirmed, &mut job.settlement_cursor);
    };
    let runtime::RuntimeCall::CrossChain(crosschain::Call::send {
        destination,
        asset_origin,
        recipient,
        amount,
        expires_at,
    }) = crate::transaction::decode_request(&job.request)?
    else {
        return Err("非转账调用不能递送".into());
    };
    let packet = &outgoing.packet;
    if packet.id != id
        || packet.destination != destination
        || packet.origin != asset_origin
        || packet.recipient != recipient
        || packet.amount != amount
        || packet.expires_at != expires_at
        || <sp_runtime::AccountId32 as AsRef<[u8]>>::as_ref(&packet.sender)
            != job.request.account.as_bytes()
    {
        return Err("链上消息与签名转账不一致".into());
    }
    if !prepare(
        service,
        &route_pairs(service.genesis, destination, asset_origin),
    )? {
        return Ok(None);
    }
    let target = service.endpoint(packet.target)?;
    deliver_one(&source, &target, &outgoing)?;
    let target_at = finalized(&target.url)?;
    let receipt = read::<Receipt>(
        &target.url,
        &crosschain::Pallet::<runtime::Runtime>::receipt_key(id),
        target_at,
    )?;
    if let Some(Receipt::Forwarded(child)) = receipt {
        if child.source != target.genesis
            || packet.origin != target.genesis
            || destination == target.genesis
        {
            return Err("发行链转发身份不匹配".into());
        }
        let child_out = read::<Outgoing>(
            &target.url,
            &crosschain::Pallet::<runtime::Runtime>::outbound_key(child.nonce),
            target_at,
        )?;
        if let Some(child_out) = child_out {
            if child_out.parent != Some((id, source.genesis))
                || child_out.packet.id != child
                || child_out.packet.destination != destination
                || child_out.packet.origin != asset_origin
                || child_out.packet.amount != amount
                || child_out.packet.recipient != recipient
                || child_out.packet.sender != packet.sender
                || child_out.packet.expires_at != expires_at
            {
                return Err("发行链子消息与原转账不一致".into());
            }
            let destination = service.endpoint(destination)?;
            deliver_one(&target, &destination, &child_out)?;
            settle_one(&target, &destination, &child_out)?;
        }
    }
    settle_one(&source, &target, &outgoing)?;
    Ok(None)
}

fn deliver_one(source: &Endpoint, target: &Endpoint, outgoing: &Outgoing) -> Result<(), String> {
    let packet = &outgoing.packet;
    let target_at = finalized(&target.url)?;
    if read::<Receipt>(
        &target.url,
        &crosschain::Pallet::<runtime::Runtime>::receipt_key(packet.id),
        target_at,
    )?
    .is_some()
    {
        return Ok(());
    }
    let time = read::<u64>(
        &target.url,
        &crosschain::proof::storage_key(b"Timestamp", b"Now"),
        target_at,
    )?
    .ok_or("接收链缺少已确认时间")?;
    if time >= packet.expires_at {
        return Ok(());
    }
    // 已有回执或已到期时直接进入反向证明结算，避免两边追逐最新头部。
    let at = sync(source, target)?;
    // 检查点未包含本消息时先推进头部，不提交错误快照证明。
    let proven = read::<Outgoing>(
        &source.url,
        &crosschain::Pallet::<runtime::Runtime>::outbound_key(packet.id.nonce),
        at,
    )?;
    if proven.as_ref() != Some(outgoing) {
        return Err("等待发送消息所在检查点最终确认".into());
    }
    let proof = storage_proof(
        &source.url,
        &[crosschain::Pallet::<runtime::Runtime>::outbound_key(
            packet.id.nonce,
        )],
        at,
    )?;
    submit(
        target,
        crosschain::Call::receive {
            packet: packet.clone(),
            proof,
        },
    )
}
fn settle_one(source: &Endpoint, target: &Endpoint, outgoing: &Outgoing) -> Result<(), String> {
    let at = sync(target, source)?;
    let key = crosschain::Pallet::<runtime::Runtime>::receipt_key(outgoing.packet.id);
    match read::<Receipt>(&target.url, &key, at)? {
        Some(Receipt::Success | Receipt::Rejected) => {
            let proof = storage_proof(&target.url, &[key], at)?;
            submit(
                source,
                crosschain::Call::acknowledge {
                    nonce: outgoing.packet.id.nonce,
                    proof,
                },
            )
        }
        Some(Receipt::Forwarded(_)) => Ok(()),
        None => {
            let time_key = crosschain::proof::storage_key(b"Timestamp", b"Now");
            let time =
                read::<u64>(&target.url, &time_key, at)?.ok_or("已验证对端检查点缺少时间")?;
            if time < outgoing.packet.expires_at {
                return Ok(());
            }
            let proof = storage_proof(&target.url, &[key, time_key], at)?;
            submit(
                source,
                crosschain::Call::refund {
                    nonce: outgoing.packet.id.nonce,
                    proof,
                },
            )
        }
    }
}
fn settled(
    source: &Endpoint,
    id: crosschain::PacketId,
    confirmed: &Confirmed,
    cursor: &mut u32,
) -> Result<Option<Outcome>, String> {
    if *cursor == 0 {
        *cursor = confirmed.number;
    }
    let head = finalized(&source.url)?;
    let height = *header(&source.url, head)?.number();
    let end = height.min(cursor.saturating_add(15));
    while *cursor <= end {
        let hash = hash_at(&source.url, *cursor)?;
        let parent = *header(&source.url, hash)?.parent_hash();
        let metadata = unhex(&rpc(&source.url, "state_getMetadata", json!([parent]))?)?;
        let events = unhex(&storage(
            &source.url,
            &crosschain::proof::storage_key(b"System", b"Events"),
            hash,
        )?)?;
        if let Some((_, Some(refunded))) =
            packet_event(&metadata, &events, None, "Settled", Some(id))?
        {
            return Ok(Some(Outcome {
                success: !refunded,
                refunded,
                message: if refunded {
                    "跨链转账未完成，本金已按链上证明退回；已收发送费保留".into()
                } else {
                    String::new()
                },
            }));
        }
        *cursor = cursor.checked_add(1).ok_or("结算游标溢出")?;
    }
    Ok(None)
}

/// 旧状态接口保留形状，端点仅由指定链及真实消息决定。
pub(crate) fn selected_status(service: &Service, nonce: u64) -> Result<serde_json::Value, String> {
    let source = service.endpoint(service.genesis)?;
    let at = finalized(&source.url)?;
    let outgoing = read::<Outgoing>(
        &source.url,
        &crosschain::Pallet::<runtime::Runtime>::outbound_key(nonce),
        at,
    )?;
    let mut endpoints = vec![source];
    if let Some(outgoing) = outgoing {
        for id in [
            outgoing.packet.target,
            outgoing.packet.destination,
            outgoing.packet.origin,
        ] {
            if !endpoints.iter().any(|e| e.genesis == id) {
                endpoints.push(service.endpoint(id)?);
            }
        }
    }
    super::transfer::status_at(
        &endpoints,
        crosschain::PacketId {
            source: service.genesis,
            nonce,
        },
        0,
    )
}
