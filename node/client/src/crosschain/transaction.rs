//! 用户交易制备、现有账户签名、最终确认和父子消息状态；不管理钱包或私钥存储。 / User transaction preparation, existing account signature, final confirmation and parent-child message status; wallet or private key storage is not managed.
use super::*;
use serde::{Deserialize, Serialize};
use sp_core::Pair;
use sp_runtime::AccountId32;
use std::path::Path;
use zeroize::Zeroizing;

#[derive(Debug, Serialize, Deserialize)]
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
fn review(call: &runtime::RuntimeCall) -> Result<Value, String> {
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
fn material(request: &Prepared) -> Result<chain_signing::SigningMaterial, String> {
    let call = chain_signing::decode_runtime_call(&hex_bytes(&request.call_hex)?)?;
    if review(&call)? != request.review {
        return Err("审阅字段与调用不一致".into());
    }
    let result = chain_signing::build_signing_material_from_call(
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
fn outbound_fee(url: &str, at: H256) -> Result<u128, String> {
    use frame_metadata::RuntimeMetadata;
    let bytes = unhex(&rpc(url, "state_getMetadata", json!([at]))?)?;
    macro_rules! constant {
        ($m:expr) => {
            $m.pallets
                .iter()
                .find(|p| p.index == 28 && p.name == "CrossChain")
                .and_then(|p| p.constants.iter().find(|c| c.name == "OutboundFee"))
                .map(|c| c.value.clone())
        };
    }
    let encoded = match crate::codec::decode_runtime_metadata(&bytes)? {
        RuntimeMetadata::V14(m) => constant!(m),
        RuntimeMetadata::V15(m) => constant!(m),
        RuntimeMetadata::V16(m) => constant!(m),
        _ => None,
    }
    .ok_or("对端缺少标准28号模块费用常量")?;
    u128::decode_all(&mut &encoded[..]).map_err(|e| e.to_string())
}
fn version(url: &str, at: H256) -> Result<(u32, u32), String> {
    let v = rpc(url, "state_getRuntimeVersion", json!([at]))?;
    let number = |key: &str| {
        v[key]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| format!("无效Runtime版本: {key}"))
    };
    Ok((number("specVersion")?, number("transactionVersion")?))
}
/// 金额为发行资产最小单位；所有账户参数为32字节，地址显示由各国客户端处理。 / The amount is the smallest unit of issued assets; all account parameters are 32 bytes, and the address is displayed by the clients of each country.
#[allow(clippy::too_many_arguments)]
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
    let review = review(&call)?;
    let nonce: u32 = serde_json::from_value(rpc(
        url,
        "system_accountNextIndex",
        json!([AccountId32::new(*account.as_fixed_bytes())]),
    )?)
    .map_err(|e| e.to_string())?;
    let (spec_version, transaction_version) = version(url, at)?;
    let fee = outbound_fee(url, at)?.to_string();
    let pq_registered = !storage(
        url,
        &chain_signing::mldsa::PqPublicKey::<runtime::Runtime>::hashed_key_for(AccountId32::new(
            *account.as_fixed_bytes(),
        )),
        at,
    )?
    .is_null();
    let m = chain_signing::build_signing_material_from_call(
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
            chain_signing::sign_material_with_pair(&m, &pair).0.to_vec()
        }
        "mldsa65" => {
            let mut seed = Zeroizing::new([0u8; 32]);
            hex::decode_to_slice(
                secret.trim().strip_prefix("0x").unwrap_or(secret.trim()),
                seed.as_mut(),
            )
            .map_err(|_| "ML-DSA账户child须为32字节hex")?;
            let (public, signature) = chain_signing::mldsa::sign_with_public(
                &seed,
                &m.signing_message(request.account.as_fixed_bytes()),
            )?;
            if chain_signing::mldsa::account_id(&public) != *request.account.as_fixed_bytes() {
                return Err("签名密钥与发送账户不匹配".into());
            }
            chain_signing::mldsa::encode_pq_signature(&public, &signature)
        }
        _ => return Err("签名算法须为sr25519或mldsa65".into()),
    };
    Ok(format!("0x{}", hex::encode(wire)))
}
pub fn assemble(request: &Prepared, signature: &str) -> Result<String, String> {
    let extrinsic = chain_signing::assemble_account_signed_extrinsic(
        material(request)?,
        *request.account.as_fixed_bytes(),
        &hex_bytes(signature)?,
        request.pq_registered,
    )?;
    Ok(chain_signing::signed_extrinsic_hex(&extrinsic))
}
pub fn submit_signed(url: &str, request: &Prepared, signature: &str) -> Result<Value, String> {
    let endpoint = Endpoint::new(url)?;
    if endpoint.genesis != request.genesis {
        return Err("发送链创世身份与签名请求不一致".into());
    }
    let at = finalized(url)?;
    if version(url, at)? != (request.spec_version, request.transaction_version)
        || outbound_fee(url, at)?.to_string() != request.fee
    {
        return Err("链上版本或费用已变化，请重新制备并签名".into());
    }
    let encoded = assemble(request, signature)?;
    let mut result = endpoint.submit_encoded(&encoded, at, *header(url, at)?.number())?;
    let block: H256 =
        serde_json::from_value(result["finalizedBlock"].clone()).map_err(|e| e.to_string())?;
    let index = u32::try_from(result["extrinsicIndex"].as_u64().ok_or("缺少交易索引")?)
        .map_err(|e| e.to_string())?;
    if let Some(id) = sent_at(url, block, index)? {
        result["packet"] = json!({"source":id.source,"nonce":id.nonce});
    }
    Ok(result)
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

fn status_at(endpoints: &[Endpoint], id: crosschain::PacketId, depth: u8) -> Result<Value, String> {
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
mod tests {
    use super::*;
    fn request(account: H256) -> Prepared {
        let call = runtime::RuntimeCall::CrossChain(crosschain::Call::send {
            destination: H256::repeat_byte(2),
            asset_origin: H256::repeat_byte(1),
            recipient: AccountId32::new([3; 32]),
            amount: 1000,
            expires_at: 9000,
        });
        let m = chain_signing::build_signing_material_from_call(
            call.clone(),
            H256::repeat_byte(1),
            0,
            1,
            1,
        );
        Prepared {
            genesis: H256::repeat_byte(1),
            account,
            nonce: 0,
            spec_version: 1,
            transaction_version: 1,
            call_hex: format!("0x{}", hex::encode(call.encode())),
            review: review(&call).unwrap(),
            payload_hex: format!("0x{}", hex::encode(&m.payload)),
            signing_message: format!(
                "0x{}",
                hex::encode(m.signing_message(account.as_fixed_bytes()))
            ),
            fee: "10".into(),
            pq_registered: false,
        }
    }
    #[test]
    fn signed_material_binds_chain_account_call_and_versions() {
        let pair = sp_core::sr25519::Pair::from_seed(&[7; 32]);
        let mut req = request(pair.public().0.into());
        let signature = chain_signing::sign_material_with_pair(&material(&req).unwrap(), &pair);
        let wire = format!("0x{}", hex::encode(signature.0));
        assert!(assemble(&req, &wire).is_ok());
        req.genesis = H256::repeat_byte(9);
        assert!(assemble(&req, &wire).is_err());
        req.genesis = H256::repeat_byte(1);
        req.review["amount"] = json!("1001");
        assert!(assemble(&req, &wire).is_err());
    }
    #[test]
    fn pq_and_sr_use_existing_verified_assembler() {
        let child = [4; 32];
        let public = chain_signing::mldsa::public_key(&child);
        let req = request(chain_signing::mldsa::account_id(&public).into());
        let m = material(&req).unwrap();
        let (public, sig) = chain_signing::mldsa::sign_with_public(
            &child,
            &m.signing_message(req.account.as_fixed_bytes()),
        )
        .unwrap();
        let wire = format!(
            "0x{}",
            hex::encode(chain_signing::mldsa::encode_pq_signature(&public, &sig))
        );
        assert!(assemble(&req, &wire).is_ok());
    }
    #[test]
    fn local_expiry_never_authorizes_a_refund() {
        assert_eq!(
            pending_state(None, None, 100, 100, 200, 1000),
            "AwaitingPeerFinality"
        );
        assert_eq!(
            pending_state(None, None, 300, 100, 200, 1000),
            "AwaitingExpiryProof"
        );
        assert_eq!(
            pending_state(None, None, 300, 300, 200, 1000),
            "RefundReady"
        );
        assert_eq!(
            pending_state(Some(&Receipt::Success), None, 300, 300, 200, 1000),
            "AwaitingSettlement"
        );
    }
    #[test]
    fn offline_sign_command_reads_only_matching_existing_key_files() {
        let directory = std::env::temp_dir().join(format!(
            "citizenchain-offline-sign-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let key = directory.join("account.key");
        let seed = [7u8; 32];
        let pair = sp_core::sr25519::Pair::from_seed(&seed);
        let sr = request(pair.public().0.into());
        std::fs::write(&key, format!("0x{}", hex::encode(seed))).unwrap();
        let signature = sign(&sr, "sr25519", &key).unwrap();
        assert!(assemble(&sr, &signature).is_ok());
        let public = chain_signing::mldsa::public_key(&seed);
        let pq = request(chain_signing::mldsa::account_id(&public).into());
        let signature = sign(&pq, "mldsa65", &key).unwrap();
        assert!(assemble(&pq, &signature).is_ok());
        std::fs::write(&key, "invalid-key").unwrap();
        assert!(sign(&sr, "sr25519", &key).is_err());
        assert!(sign(&pq, "mldsa65", &key).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
