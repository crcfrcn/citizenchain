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
#[derive(Clone, Debug, Serialize, Deserialize)]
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
        runtime::RuntimeCall::AssetConversion(_) => crate::swap::review(call),
        _ => Err("只允许跨链转账或上游兑换调用".into()),
    }
}
pub(crate) fn material(request: &Prepared) -> Result<chain_signing::SigningMaterial, String> {
    let call = chain_signing::decode_runtime_call(&hex_bytes(&request.call_hex)?)?;
    if review(&call)? != request.review
        || !runtime::configs::exchange_same_account(
            &sp_runtime::AccountId32::new(*request.account.as_fixed_bytes()),
            &call,
        )
    {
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

/// 宿主提供已验证快照，避免RPC处理器再同步调用自身HTTPS。 / Hosts supply a verified snapshot instead of synchronously calling their own HTTPS RPC.
pub fn decode_request(request: &Prepared) -> Result<runtime::RuntimeCall, String> {
    material(request)?;
    chain_signing::decode_runtime_call(&hex_bytes(&request.call_hex)?)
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
    let call = chain_signing::decode_runtime_call(&hex_bytes(&request.call_hex)?)?;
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
    let call = validate_request(url, request)?;
    if version(url, at)? != (request.spec_version, request.transaction_version)
        || quote_call(url, at, &call)?.to_string() != request.fee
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
