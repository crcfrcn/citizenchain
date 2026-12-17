//! 构造普通多签转账、安全基金和归集提案的冷签请求。 / Construct ordinary multi-sign transfer, safety fund and cold sign request for collection proposals.

/// 构建机构多签发起签名请求。

pub(crate) fn build_propose_transfer_sign_request(
    signer_public_key: &str,
    actor_cid_number: &str,
    proposer_role_code: &str,
    institution_account_id: &str,
    beneficiary_cc58_address: &str,
    amount_yuan: f64,
    remark: &str,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let signer_public_key = nodedesktop::validation::normalize_public_key(signer_public_key)?;
    let signer_public_key_bytes = hex::decode(signer_public_key.trim_start_matches("0x"))
        .map_err(|e| format!("公钥解码失败: {e}"))?;

    if amount_yuan < 1.11 {
        return Err("转账金额不能低于 1.11 元".to_string());
    }
    let amount_fen = (amount_yuan * 100.0).round() as u128;

    let remark_bytes = remark.as_bytes();
    if remark_bytes.len() > 256 {
        return Err(format!(
            "备注长度不能超过 256 字节，当前 {} 字节",
            remark_bytes.len()
        ));
    }

    let beneficiary_bytes =
        nodeclient::signing::resolve_recipient_account_id(beneficiary_cc58_address)?;

    let institution_account_id =
        crate::account::institution_account_from_id(institution_account_id)?;
    if beneficiary_bytes == institution_account_id {
        return Err("收款地址不能等于转出机构账户".to_string());
    }

    let call_data = build_transfer_call_data(
        actor_cid_number,
        proposer_role_code,
        &institution_account_id,
        &beneficiary_bytes,
        amount_fen,
        remark_bytes,
    )?;

    nodeclient::signing::build_sign_request_from_call_data(
        &signer_public_key,
        &signer_public_key_bytes,
        &call_data,
    )
}

/// 构建安全基金转账提案签名请求（pallet=17, call=1）。 / Build a safety fund transfer proposal signature request (pallet=17, call=1).
pub(crate) fn build_propose_safety_fund_sign_request(
    signer_public_key: &str,
    actor_cid_number: &str,
    proposer_role_code: &str,
    institution_account_id: &str,
    beneficiary_cc58_address: &str,
    amount_yuan: f64,
    remark: &str,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let signer_public_key_clean = normalize_signer_public_key(signer_public_key)?;
    let signer_public_key_bytes = hex::decode(signer_public_key_clean.trim_start_matches("0x"))
        .map_err(|e| format!("公钥解码失败: {e}"))?;
    let call_data = build_safety_fund_call_data(
        actor_cid_number,
        proposer_role_code,
        institution_account_id,
        beneficiary_cc58_address,
        amount_yuan,
        remark,
    )?;

    nodeclient::signing::build_sign_request_from_call_data(
        &signer_public_key_clean,
        &signer_public_key_bytes,
        &call_data,
    )
}

/// 安全基金转账 call_data，供签名构造和签名响应提交复用。 / Safety fund transfer call_data for signature construction and signature response submission and reuse.
pub(crate) fn build_safety_fund_call_data(
    actor_cid_number: &str,
    proposer_role_code: &str,
    institution_account_id: &str,
    beneficiary_cc58_address: &str,
    amount_yuan: f64,
    remark: &str,
) -> Result<Vec<u8>, String> {
    if amount_yuan < 1.11 {
        return Err("转账金额不能低于 1.11 元".to_string());
    }
    let amount_fen = (amount_yuan * 100.0).round() as u128;
    let remark_bytes = remark.as_bytes();
    if remark_bytes.len() > 256 {
        return Err(format!(
            "备注长度不能超过 256 字节，当前 {} 字节",
            remark_bytes.len()
        ));
    }
    let beneficiary_bytes =
        nodeclient::signing::resolve_recipient_account_id(beneficiary_cc58_address)?;
    let institution_account_id =
        crate::account::institution_account_from_id(institution_account_id)?;
    encode_start_transfer(1, actor_cid_number, proposer_role_code, &institution_account_id,
        &beneficiary_bytes, amount_fen, remark_bytes)
}

/// 普通机构多签转账 call_data，供签名构造和签名响应提交复用。 / Ordinary institutions sign multiple transfers call_data for signature construction and signature response submission and reuse.
pub(crate) fn build_transfer_call_data(
    actor_cid_number: &str,
    proposer_role_code: &str,
    institution_account_id: &[u8; 32],
    beneficiary_bytes: &[u8; 32],
    amount_fen: u128,
    remark_bytes: &[u8],
) -> Result<Vec<u8>, String> {
    encode_start_transfer(0, actor_cid_number, proposer_role_code, institution_account_id,
        beneficiary_bytes, amount_fen, remark_bytes)
}

fn encode_start_transfer(
    kind: u8,
    actor_cid_number: &str,
    proposer_role_code: &str,
    source: &[u8; 32],
    recipient: &[u8; 32],
    amount: u128,
    remark: &[u8],
) -> Result<Vec<u8>, String> {
    if proposer_role_code != "ACCOUNT_ADMINISTRATOR" || source == recipient || amount == 0 || remark.len() > 256 {
        return Err("机构转账签署岗位、账户、金额或备注无效".into());
    }
    let mut data = vec![17, 0, kind];
    data.extend(encode_actor_cid(actor_cid_number)?);
    data.extend_from_slice(source);
    data.extend_from_slice(recipient);
    data.extend_from_slice(&amount.to_le_bytes());
    data.extend(nodeclient::signing::encode_compact_u32_pub(remark.len() as u32));
    data.extend_from_slice(remark);
    Ok(data)
}

/// 按链上 `CID_NUMBER_MAX_BYTES` 约束 SCALE 编码机构交易唯一主键。 / PRESS THE `CID_NUMBER_MAX_BYTES` ON THE CHAIN TO CONSTRAIN THE SCALE ENCODING AGENCY TO TRADE THE UNIQUE PRIMARY KEY.
fn encode_actor_cid(actor_cid_number: &str) -> Result<Vec<u8>, String> {
    if actor_cid_number.is_empty()
        || actor_cid_number.len() > genesis::core_const::CID_NUMBER_MAX_BYTES as usize
    {
        return Err("actor_cid_number 长度必须在链上 CID_NUMBER_MAX_BYTES 范围内".to_string());
    }
    let mut encoded = nodeclient::signing::encode_compact_u32_pub(actor_cid_number.len() as u32);
    encoded.extend_from_slice(actor_cid_number.as_bytes());
    Ok(encoded)
}

fn normalize_signer_public_key(signer_public_key: &str) -> Result<String, String> {
    nodedesktop::validation::normalize_public_key(signer_public_key)
}


pub(crate) fn build_confirm_transfer_call(cid: &str, request_id: &str) -> Result<Vec<u8>, String> {
    use codec::{DecodeAll, Encode};
    let id = request_id.parse::<u128>().map_err(|_| "转账编号无效")?;
    if id.to_string() != request_id {
        return Err("转账编号必须使用规范十进制".into());
    }
    let mut key = nodedesktop::storage::blake2_map(
        b"Multisig", b"TransferRequests", &encode_actor_cid(cid)?,
    );
    key.extend(sp_crypto_hashing::twox_64(&id.to_le_bytes()));
    key.extend(id.to_le_bytes());
    let raw = nodeclient::query::fetch_finalized_storage(&nodedesktop::storage::to_hex(&key))?
        .ok_or("找不到本机构的转账请求")?;
    let raw = hex::decode(raw.trim_start_matches("0x")).map_err(|error| error.to_string())?;
    let request = multisig::PaymentRequest::<[u8; 32], u32>::decode_all(&mut raw.as_slice())
        .map_err(|error| error.to_string())?;
    if request.payment.institution.as_slice() != cid.as_bytes() || request.executed_at.is_some() {
        return Err("该转账请求已结算或机构不匹配".into());
    }
    let mut call = vec![17, 1];
    id.encode_to(&mut call);
    request.payment.encode_to(&mut call);
    Ok(call)
}
