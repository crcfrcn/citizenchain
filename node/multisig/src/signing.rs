//! 共享付款调用编码、机构账源选择及链上付款确认。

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

pub fn build_confirm_transfer_call(cid: &str, request_id: &str) -> Result<Vec<u8>, String> {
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

/// 发起工作台付款。传入业务类型，由本包选择账源和链调用。
pub fn governance_transfer(cid: &str, role: &str, kind: &str, recipient: &str, amount: u128, remark: &str) -> Result<Vec<u8>, String> {
    use genesis::cid::{code::{NRC, PRB, PRC}, country::country_cb::{NRC_HE_ACCOUNT, SAFETY_FUND_ACCOUNT}};
    if amount < genesis::core_const::ACCOUNT_EXISTENTIAL_DEPOSIT {
        return Err("付款金额低于链上原生账户最低转账额".into());
    }
    let code = genesis::cid::code::institution_code_from_cid_number(cid)
        .filter(|value| matches!(*value, NRC | PRC | PRB)).ok_or("机构码无效")?;
    let fixed = entitybase::institution::fixed_institution_by_identity(code, cid.as_bytes())
        .ok_or("机构 CID 无效")?;
    let (payment_kind, source) = match kind {
        "transfer" => (0, fixed.main_account),
        "safety_fund" if code == NRC => (1, SAFETY_FUND_ACCOUNT),
        "reconciliation_fund" if code == NRC => (0, NRC_HE_ACCOUNT),
        _ => return Err("该机构不能使用此基金账源".into()),
    };
    let recipient = nodeclient::signing::resolve_recipient_account_id(recipient)?;
    encode_start_transfer(payment_kind, cid, role, &source, &recipient, amount, remark.as_bytes())
}

/// 旧名目账户的原生付款也沿用完整原单，当前账源和冻结名册由 Runtime 审核。
pub fn governance_confirmation(cid: &str, id: &str) -> Result<Vec<u8>, String> {
    use codec::DecodeAll;
    use entitybase::payment::InstitutionPayment;

    let fixed = entitybase::institution::fixed_institution_by_cid(cid.as_bytes()).ok_or("机构 CID 无效")?;
    let call = build_confirm_transfer_call(cid, id)?;
    let (_, payment): (u128, InstitutionPayment<[u8; 32]>) =
        DecodeAll::decode_all(&mut &call[2..]).map_err(|error| error.to_string())?;
    if !reserve_confirmation_source(fixed.code, &payment) {
        return Err("该付款不能在储备机构治理工作台确认".into());
    }
    Ok(call)
}

pub(crate) fn reserve_confirmation_source(
    code: genesis::cid::code::InstitutionCode,
    payment: &entitybase::payment::InstitutionPayment<[u8; 32]>,
) -> bool {
    use entitybase::payment::InstitutionPaymentKind;
    use genesis::cid::country::country_cb::SAFETY_FUND_ACCOUNT;
    match payment.kind {
        InstitutionPaymentKind::Native => true,
        InstitutionPaymentKind::SafetyFund => code == genesis::cid::code::NRC && payment.source == SAFETY_FUND_ACCOUNT,
        _ => false,
    }
}
