//! 核验桌面导出的原冻结票据及原签名，不替签或重建已签请求。

use crate::{query, types::FrozenVoteBinding, vote};
use nodeclient::signing;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportedVote {
    pub binding: FrozenVoteBinding,
    request: ExportedRequest,
    response: String,
    approve: bool,
    tx_hash: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExportedRequest {
    request_id: String,
    request_json: String,
    call_data_hex: String,
    expected_payload_hash: String,
    sign_nonce: u32,
    sign_block_number: u64,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Recovery {
    Recorded {
        tx_hash: Option<String>,
    },
    Unverified {
        tx_hash: String,
    },
    Ready {
        id: String,
        expires_at: u64,
        call_hex: String,
        nonce: u32,
        signing_hash: String,
        signature: String,
        role: String,
        proposal_id: String,
        approve: bool,
    },
}

pub(crate) fn check_record(
    view: &crate::types::FrozenVoteView,
    binding: &FrozenVoteBinding,
    approve: bool,
    tx_hash: Option<&str>,
) -> Result<Option<Recovery>, String> {
    let voter = vote::frozen_ticket(view, binding)?;
    vote::current_binding(voter, binding)?;
    if let Some(recorded) = voter.vote {
        if recorded != approve {
            return Err("链上已记录相反票".into());
        }
        return Ok(Some(Recovery::Recorded { tx_hash: None }));
    }
    if let Some(tx_hash) = tx_hash {
        if tx_hash.len() != 66 || !tx_hash.starts_with("0x") || hex::decode(&tx_hash[2..]).is_err()
        {
            return Err("原交易哈希无效".into());
        }
        return Ok(Some(Recovery::Unverified {
            tx_hash: tx_hash.into(),
        }));
    }
    vote::ensure_open(view)?;
    Ok(None)
}

pub fn recover(
    cid: &str,
    person: &str,
    account: &str,
    export: ExportedVote,
) -> Result<Recovery, String> {
    let binding = &export.binding;
    if binding.cid_number != cid || binding.person_cid != person || binding.account_id != account {
        return Err("原记录与登录机构、人员或账户不符".into());
    }
    let id = binding.proposal_id.parse().map_err(|_| "原提案编号无效")?;
    let view = query::load_frozen_vote_view(id)?;
    if let Some(result) = check_record(&view, binding, export.approve, export.tx_hash.as_deref())? {
        return Ok(result);
    }
    let (_, call) =
        vote::governance_vote(id, cid, person, account, &binding.role_code, export.approve)?;
    let req = export.request;
    let request: signing::QrSignRequest =
        serde_json::from_str(&req.request_json).map_err(|_| "原签名请求无效")?;
    let response: signing::QrSignResponse =
        serde_json::from_str(&export.response).map_err(|_| "原签名回执无效")?;
    let now = signing::now_secs()?;
    let wallet: [u8; 32] = hex::decode(account.trim_start_matches("0x"))
        .map_err(|_| "钱包无效")?
        .try_into()
        .map_err(|_| "钱包无效")?;
    let (spec, tx) = signing::fetch_runtime_version()?;
    let genesis = signing::fetch_genesis_hash()?;
    let (payload, bytes) =
        signing::build_signing_payloads(&wallet, &call, &genesis, req.sign_nonce, spec, tx)?;
    if req
        .request_id
        .strip_prefix("vote-")
        .is_none_or(|value| value.len() != 32 || hex::decode(value).is_err())
        || request.id != req.request_id
        || response.id != req.request_id
        || request.proto != signing::QR_V1
        || response.proto != signing::QR_V1
        || request.kind != signing::QR_KIND_SIGN_REQUEST
        || response.kind != signing::QR_KIND_SIGN_RESPONSE
        || request.expires_at <= now
        || request.expires_at - now > signing::DEFAULT_TTL_SECS
        || request.expires_at != response.expires_at
        || req.sign_block_number != 0
        || request.body.action != signing::chain_action_code(&call)?
        || request.body.signer_public_key != signing::public_key_b64(&wallet)?
        || response.body.signer_public_key != account
        || request.body.payload != signing::payload_b64(&payload)
        || req.expected_payload_hash != format!("0x{}", hex::encode(Sha256::digest(&payload)))
        || req.call_data_hex != hex::encode(&call)
        || signing::fetch_nonce(account)? != req.sign_nonce
        || !signing::verify_message_signature(&wallet, &bytes, &response.body)?
    {
        return Err("原签名材料已变化、过期或无效，请保留记录核对".into());
    }
    Ok(Recovery::Ready {
        id: req.request_id,
        expires_at: request.expires_at,
        call_hex: hex::encode(call),
        nonce: req.sign_nonce,
        signing_hash: hex::encode(Sha256::digest(&bytes)),
        signature: format!(
            "0x{}",
            hex::encode(signing::message_signature_wire(&response.body)?)
        ),
        role: binding.role_code.clone(),
        proposal_id: binding.proposal_id.clone(),
        approve: export.approve,
    })
}
