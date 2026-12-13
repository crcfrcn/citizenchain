//! 按最终块元数据读取公民付，并检查机构发起操作所需的接口。 / Read CitizenPay at finalized metadata and check the interfaces required for institutional operations.

use codec::DecodeAll;
use onchina::chain_runtime::FinalizedChainView;
use serde::Serialize;
use subxt::dynamic::{storage, Value};

pub type Hash = [u8; 32];

const PALLET: &str = "CitizenPay";

pub fn hex_id(value: &Hash) -> String {
    format!("0x{}", hex::encode(value))
}

pub fn parse_id(value: &str) -> Result<Hash, String> {
    let value = value
        .strip_prefix("0x")
        .ok_or("缺少账户或合约的十六进制前缀")?;
    hex::decode(value)
        .map_err(|_| "无效的账户或合约编码".to_string())?
        .try_into()
        .map_err(|_| "账户或合约编号长度错误".into())
}

pub fn legacy_available(view: &FinalizedChainView) -> bool {
    let metadata = view.metadata();
    metadata.pallet_by_index(23).is_some_and(|pallet| {
        pallet.name() == PALLET
            && pallet
                .call_variant_by_index(0)
                .is_some_and(|call| {
                    call.name == "pay_once"
                        && call.fields.iter().map(|field| field.name.as_deref()).eq([
                            Some("payer_account_id"), Some("recipient_account_id"),
                            Some("recipient_subject"), Some("amount"), Some("authorization_id"),
                            Some("valid_until_ms"), Some("actor"), Some("payer_cid"),
                        ])
                })
            && pallet
                .call_variant_by_index(2)
                .is_some_and(|call| call.name == "terminate" && call.fields.len() == 5)
    })
}

pub fn ensure_legacy(view: &FinalizedChainView) -> Result<(), String> {
    legacy_available(view)
        .then_some(())
        .ok_or_else(|| "当前最终块尚未提供可用的公民付接口".into())
}

/// 个人回执存储早于付款人的可选 CID 参数，历史读取以存储和事件为准。 / Personal receipts predate the optional payer CID; use storage and events for historical reads.
pub fn receipts_available(metadata: &subxt::Metadata) -> bool {
    metadata.pallet_by_index(23).is_some_and(|pallet| {
        pallet.name() == PALLET
            && pallet.storage().is_some_and(|storage| {
                ["Payments", "PaymentsByRecipientSubject", "PersonalRecipientsByAccount"]
                    .iter().all(|name| storage.entry_by_name(name).is_some())
            })
            && pallet.event_variants().is_some_and(|events| {
                events.iter().any(|event| event.name == "PaymentUpdated"
                    && event.fields.iter().map(|field| field.name.as_deref())
                        .eq([Some("agreement_id"), Some("period"), Some("status")]))
            })
    })
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub genesis_hash: String,
    pub block_hash: String,
    pub block_height: u32,
}

impl Anchor {
    pub fn from_view(view: &FinalizedChainView) -> Self {
        Self {
            genesis_hash: hex_id(&view.genesis()),
            block_hash: hex_id(&view.hash()),
            block_height: view.block_height(),
        }
    }
}

pub async fn institution_account(
    view: &FinalizedChainView,
    cid: &str,
    code: &str,
) -> Result<Hash, String> {
    let code = primitives::cid::code::institution_code_from_str(code).ok_or("无效的机构类型")?;
    let accounts = onchina::chain_runtime::institution_accounts_lookup_at(&code, cid, view).await?;
    let mut matches = accounts.iter().filter(|row| {
        row.account_name.as_slice() == primitives::account_derive::RESERVED_NAME_PAY
            && row.cid_number == cid.as_bytes()
            && primitives::account_derive::is_institution_pay_account(
                cid.as_bytes(),
                &row.account_id,
                primitives::core_const::CC58_FORMAT,
            )
    });
    let account = matches.next().ok_or("本机构链上公民付账户缺失")?.account_id;
    if matches.next().is_some()
        || verified_institution_owner(view, account).await?.as_deref() != Some(cid)
    {
        return Err("公民付账户归属不一致".into());
    }
    Ok(account)
}

async fn owner_index(
    view: &FinalizedChainView,
    account: Hash,
) -> Result<Option<(String, String)>, String> {
    let at = view.storage();
    let mut owner = None;
    let mut found = false;
    for index in [30, 31] {
        let metadata = view.metadata();
        let Some(pallet) = metadata.pallet_by_index(index) else {
            continue;
        };
        let entry = at
            .fetch(&storage(
                pallet.name(),
                "AccountRegisteredCid",
                vec![Value::from_bytes(account)],
            ))
            .await
            .map_err(|e| e.to_string())?;
        if let Some(entry) = entry {
            let record = entitybase::RegisteredInstitution::<Vec<u8>, Vec<u8>>::decode_all(
                &mut entry.encoded(),
            )
            .map_err(|e| e.to_string())?;
            if found {
                return Err("机构账户在两套登记中重复".into());
            }
            found = true;
            if record.account_name.as_slice() == primitives::account_derive::RESERVED_NAME_PAY {
                let cid = String::from_utf8(record.cid_number).map_err(|e| e.to_string())?;
                owner = Some((cid, pallet.name().to_owned()));
            }
        }
    }
    Ok(owner)
}

pub async fn verified_institution_owner(
    view: &FinalizedChainView,
    account: Hash,
) -> Result<Option<String>, String> {
    let Some((cid, pallet)) = owner_index(view, account).await? else {
        return Ok(None);
    };
    if !primitives::account_derive::is_institution_pay_account(
        cid.as_bytes(),
        &account,
        primitives::core_const::CC58_FORMAT,
    ) {
        return Err("账户地址与机构公民付派生规则不符".into());
    }
    let at = view.storage();
    if at
        .fetch(&storage(
            pallet.as_str(),
            "Institutions",
            vec![Value::from_bytes(cid.as_bytes())],
        ))
        .await
        .map_err(|e| e.to_string())?
        .is_none()
    {
        return Ok(None);
    }
    let row = at
        .fetch(&storage(
            pallet,
            "InstitutionAccounts",
            vec![
                Value::from_bytes(cid.as_bytes()),
                Value::from_bytes(primitives::account_derive::RESERVED_NAME_PAY),
            ],
        ))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("机构公民付账户正向登记缺失")?;
    // The first field in the registered account record is the AccountId.
    if row.encoded().get(..32) != Some(account.as_slice()) {
        return Err("机构公民付账户正反登记不一致".into());
    }
    Ok(Some(cid))
}

pub async fn agreement(
    view: &FinalizedChainView,
    id: Hash,
) -> Result<Option<citizenpay::Agreement<Hash>>, String> {
    ensure_legacy(view)?;
    view.storage()
        .fetch(&storage(PALLET, "Agreements", vec![Value::from_bytes(id)]))
        .await
        .map_err(|e| e.to_string())?
        .map(|value| {
            citizenpay::Agreement::<Hash>::decode_all(&mut value.encoded())
                .map_err(|e| e.to_string())
        })
        .transpose()
}

pub async fn payment(
    view: &FinalizedChainView,
    id: Hash,
    period: u64,
) -> Result<Option<citizenpay::Payment<Hash>>, String> {
    if !receipts_available(&view.metadata()) {
        return Err("当前最终块缺少公民付回执存储".into());
    }
    view.storage()
        .fetch(&storage(
            PALLET,
            "Payments",
            vec![Value::from_bytes(id), Value::u128(period.into())],
        ))
        .await
        .map_err(|e| e.to_string())?
        .map(|value| {
            citizenpay::Payment::<Hash>::decode_all(&mut value.encoded()).map_err(|e| e.to_string())
        })
        .transpose()
}

pub async fn credited_personal_recipient(
    view: &FinalizedChainView,
    account: Hash,
) -> Result<Option<Vec<u8>>, String> {
    view.storage()
        .fetch(&storage(PALLET, "PersonalRecipientsByAccount", vec![Value::from_bytes(account)]))
        .await
        .map_err(|error| error.to_string())?
        .map(|value| Vec::<u8>::decode_all(&mut value.encoded()).map_err(|error| error.to_string()))
        .transpose()
}

#[cfg(test)]
#[path = "tests/chain.rs"]
mod tests;


use axum::{extract::{Extension, State}, http::{HeaderMap, StatusCode}, response::Response, Json};
use codec::Encode;
use onchina::{api_error, authentication::personal::RecipientSession, chain_submit, AppState};
use serde::Deserialize;
use serde_json::{json, Value as JsonValue};

type Payout = citizenpay::PayoutOf<runtime::Runtime>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PayoutQuote {
    recipient: String,
    amount: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PayoutReview {
    payload: String,
    signer: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Approval {
    account_id: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PayoutPrepare {
    payload: String,
    submitter: String,
    approvals: Vec<Approval>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SignedPayout {
    call: String,
    submitter: String,
    nonce: u32,
    signing_hash: String,
    signature: String,
    tx_hash: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PayoutCursor {
    height: u64,
    hash: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PayoutStatus {
    payout_id: String,
    tx_hash: String,
    from: PayoutCursor,
    cursor: Option<PayoutCursor>,
}

fn invalid(message: impl std::fmt::Display) -> Response {
    api_error(StatusCode::BAD_REQUEST, 1001, &message.to_string())
}

fn payout_ok(value: JsonValue) -> Response {
    use axum::response::IntoResponse;
    Json(json!({ "code": 0, "message": "ok", "data": value })).into_response()
}

fn payout_ms() -> Result<u64, Response> {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .ok().and_then(|duration| duration.as_millis().try_into().ok())
        .ok_or_else(|| invalid("当前时间无效"))
}

fn decode_payout_hex<T: DecodeAll>(value: &str) -> Result<T, Response> {
    let bytes = hex::decode(value.strip_prefix("0x").ok_or_else(|| invalid("缺少 0x 前缀"))?)
        .map_err(invalid)?;
    T::decode_all(&mut bytes.as_slice()).map_err(invalid)
}

fn source(merchant: &crate::access::Merchant) -> Result<citizenpay::PayoutSource, Response> {
    if merchant.kind != crate::access::Kind::Personal {
        return Err(invalid("个人公民付出款入口只接受个人账户"));
    }
    let cid = merchant.cid.as_bytes().to_vec().try_into().map_err(|_| invalid("出款 CID 无效"))?;
    Ok(citizenpay::PayoutSource::Person(cid))
}

fn validate_payout(merchant: &crate::access::Merchant, payout: &Payout) -> Result<(), Response> {
    if payout.genesis_hash.0 != merchant.view.genesis() || payout.source != source(merchant)? ||
        payout.source_account_id != runtime::AccountId::new(merchant.account) ||
        payout.recipient_account_id == payout.source_account_id ||
        payout.amount == 0 || payout.valid_until_ms <= payout_ms()?
    {
        return Err(invalid("出款来源、金额或有效期无效"));
    }
    Ok(())
}

fn payout_available(view: &FinalizedChainView) -> bool {
    let meta = view.metadata();
     meta.pallet_by_index(23).is_some_and(|pallet| pallet.name() == PALLET &&
        pallet.call_variant_by_index(3).is_some_and(|call| call.name == "citizenpay_perout" &&
            call.fields.iter().map(|field| field.name.as_deref()).eq([Some("payout"), Some("approvals")])))
}

fn payout_threshold(merchant: &crate::access::Merchant) -> Result<u32, Response> {
    source(merchant)?;
    if !payout_available(&merchant.view) {
        return Err(invalid("当前最终区块尚未开放个人公民付出款"));
    }
    merchant.wallets.as_ref().and_then(|wallets| wallets.backups.as_ref())
        .map(|_| 2).ok_or_else(|| invalid("个人出款需要三个有效绑定钱包"))
}

async fn payout_signer(merchant: &crate::access::Merchant, account: Hash) -> Result<(), Response> {
    let (cid, _) = onchina::chain_identity::read_personal_wallets_at(&merchant.view.storage(), account)
        .await.map_err(crate::access::chain_error)?
        .ok_or_else(|| invalid("出款签名钱包当前没有有效绑定"))?;
    if cid != merchant.cid {
        return Err(invalid("签名钱包不属于本次个人出款"));
    }
    Ok(())
}

async fn approve_qr(
    merchant: &crate::access::Merchant, payout: &Payout, account: Hash,
) -> Result<JsonValue, Response> {
    validate_payout(merchant, payout)?;
    payout_signer(merchant, account).await?;
    let request_id = uuid::Uuid::new_v4().simple().to_string();
    let expires_at = (payout.valid_until_ms / 1000) as i64;
    let request = onchina::qr::build_sign_request_bytes(
        &request_id, (payout_ms()? / 1000) as i64, expires_at, &hex_id(&account), &payout.encode(),
        primitives::sign::QR_ACTION_CITIZENPAY_PAYOUT_APPROVAL,
    )?;
    Ok(json!({ "requestId": request_id, "signRequest": request, "expiresAt": expires_at }))
}

pub async fn payout_quote(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<PayoutQuote>,
) -> Result<Response, Response> {
    let merchant = crate::access::merchant(&state, &session).await?;
    let threshold = payout_threshold(&merchant)?;
    let amount = input.amount.parse::<u128>().ok().filter(|amount| *amount > 0)
        .ok_or_else(|| invalid("出款金额无效"))?;
    let recipient = parse_id(&input.recipient).map_err(invalid)?;
    let fee = primitives::fee_policy::calculate_onchain_fee(amount);
    let free = onchina::chain_runtime::account_free_balance_at(&merchant.view, &merchant.account)
        .await.map_err(crate::access::chain_error)?;
    if amount.checked_add(fee).and_then(|debit| debit.checked_add(runtime::EXISTENTIAL_DEPOSIT))
        .is_none_or(|required| free < required)
    {
        return Err(invalid("公民付余额不足以支付本金和执行费"));
    }
    let mut id = [0u8; 32];
    id[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    id[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    let payout = Payout {
        genesis_hash: merchant.view.genesis().into(), source: source(&merchant)?,
        source_account_id: merchant.account.into(), recipient_account_id: recipient.into(),
        amount, max_fee: fee, valid_until_ms: payout_ms()? + 300_000, payout_id: id,
    };
    validate_payout(&merchant, &payout)?;
    let wallets = merchant.wallets.as_ref().map(|wallets| {
        std::iter::once(wallets.main).chain(wallets.backups.into_iter().flatten())
            .map(|account| hex_id(&account)).collect::<Vec<_>>()
    });
    Ok(payout_ok(json!({
        "payload": format!("0x{}", hex::encode(payout.encode())), "payoutId": hex_id(&id),
        "threshold": threshold, "wallets": wallets, "source": hex_id(&merchant.account),
        "recipient": hex_id(&recipient), "amount": amount.to_string(), "maxFee": fee.to_string(),
        "validUntilMs": payout.valid_until_ms, "anchor": merchant.anchor(),
    })))
}

pub async fn payout_review(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<PayoutReview>,
) -> Result<Response, Response> {
    let merchant = crate::access::merchant(&state, &session).await?;
    let payout = decode_payout_hex(&input.payload)?;
    let signer = parse_id(&input.signer).map_err(invalid)?;
    Ok(payout_ok(approve_qr(&merchant, &payout, signer).await?))
}

pub async fn payout_prepare(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<PayoutPrepare>,
) -> Result<Response, Response> {
    let merchant = crate::access::merchant(&state, &session).await?;
    let threshold = payout_threshold(&merchant)?;
    let payout: Payout = decode_payout_hex(&input.payload)?;
    validate_payout(&merchant, &payout)?;
    if input.approvals.len() != threshold as usize
    {
        return Err(invalid("出款批准人数不满足门槛"));
    }
    let mut people = std::collections::BTreeSet::new();
    let mut approvals = citizenpay::PayoutApprovalsOf::<runtime::Runtime>::default();
    for approval in input.approvals {
        let account = parse_id(&approval.account_id).map_err(invalid)?;
        let (cid, _) = onchina::chain_identity::read_personal_wallets_at(&merchant.view.storage(), account)
            .await.map_err(crate::access::chain_error)?
            .ok_or_else(|| invalid("出款批准钱包当前无有效绑定"))?;
        if cid != merchant.cid { return Err(invalid("批准钱包不属于本次个人出款")); }
        if !people.insert(account) { return Err(invalid("批准重复")); }
        let raw = hex::decode(approval.signature.strip_prefix("0x").ok_or_else(|| invalid("签名格式无效"))?)
            .map_err(invalid)?;
        if !matches!(raw.len(), 64 | 3309 | 5261) { return Err(invalid("签名长度无效")); }
        approvals.try_push(citizenpay::PayoutApproval {
            account_id: account.into(),
            signature: raw.try_into().map_err(|_| invalid("签名长度无效"))?,
        }).map_err(|_| invalid("批准数超出上限"))?;
    }
    let submitter = parse_id(&input.submitter).map_err(invalid)?;
    let call = runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout { payout: payout.clone(), approvals }).encode();
    let prepared = chain_submit::prepare_signing(&call, &hex_id(&submitter))
        .await.map_err(crate::access::chain_error)?;
    let request_id = uuid::Uuid::new_v4().simple().to_string();
    let expires_at = (payout.valid_until_ms / 1000) as i64;
    let sign_request = onchina::qr::build_sign_request_bytes(
        &request_id, (payout_ms()? / 1000) as i64, expires_at, &hex_id(&submitter), &prepared.payload, 0x1703,
    )?;
    Ok(payout_ok(json!({
        "requestId": request_id, "signRequest": sign_request, "expiresAt": expires_at,
        "nonce": prepared.nonce, "signingHash": prepared.signing_hash_hex, "call":format!("0x{}",hex::encode(call)),
    })))
}

async fn signed_call(
    state: &AppState, session: &RecipientSession, input: &SignedPayout,
) -> Result<(Vec<u8>, Anchor), Response> {
    let merchant = crate::access::merchant(state, session).await?;
    if !payout_available(&merchant.view) {
        return Err(invalid("当前最终区块尚未开放公民付出款"));
    }
    let call = decode_payout_hex(&input.call)?;
    let runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout { payout, .. }) = call else {
        return Err(invalid("仅接受公民付余额出款"));
    };
    validate_payout(&merchant, &payout)?;
    let bytes = hex::decode(input.call.strip_prefix("0x").unwrap_or_default()).map_err(invalid)?;
    Ok((bytes, merchant.anchor()))
}

pub async fn payout_pack(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<SignedPayout>,
) -> Result<Response, Response> {
    let (call, anchor) = signed_call(&state, &session, &input).await?;
    let hash = chain_submit::signed_payout_hash(&call, &input.submitter, &input.signature, input.nonce, &input.signing_hash)
        .await.map_err(invalid)?;
    Ok(payout_ok(json!({ "txHash": hash, "anchor": anchor })))
}

pub async fn payout_submit(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<SignedPayout>,
) -> Result<Response, Response> {
    let (call, _) = match signed_call(&state, &session, &input).await {
        Ok(value) => value,
        Err(_) => return Ok(payout_ok(json!({
            "status":"notSubmitted", "message":"出款条件已变化，请重新核对",
        }))),
    };
    let hash = input.tx_hash.as_deref().ok_or_else(|| invalid("缺少原交易哈希"))?;
    parse_id(hash).map_err(invalid)?;
    use chain_submit::PayoutSubmission;
    let result = match chain_submit::submit_payout(
        &call, &input.submitter, &input.signature, input.nonce, &input.signing_hash, hash,
    ).await {
        PayoutSubmission::Finalized(finalized) => json!({
            "status":"finalized", "txHash": finalized.tx_hash, "blockNumber": finalized.block_number,
        }),
        PayoutSubmission::Pending => json!({"status":"pending", "txHash":hash}),
        PayoutSubmission::Unsubmitted(message) => json!({"status":"notSubmitted", "message":message}),
    };
    Ok(payout_ok(result))
}

pub async fn payout_status(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<PayoutStatus>,
) -> Result<Response, Response> {
    let merchant = crate::access::merchant(&state, &session).await?;
    source(&merchant)?;
    let id = parse_id(&input.payout_id).map_err(invalid)?;
    parse_id(&input.tx_hash).map_err(invalid)?;
    let cursor = input.cursor.map(|cursor| parse_id(&cursor.hash).map(|hash| (cursor.height, hash)))
        .transpose().map_err(invalid)?;
    let key = storage(PALLET, "Payouts", vec![Value::from_bytes(merchant.account), Value::from_bytes(id)]);
    if let Some(raw) = merchant.view.storage().fetch(&key).await.map_err(|error| crate::access::chain_error(error.to_string()))? {
        let receipt = citizenpay::PayoutReceipt::<Hash, u32>::decode_all(&mut raw.encoded())
            .map_err(|error| crate::access::chain_error(error.to_string()))?;
        let block = merchant.view.at_height(receipt.block_number).await.map_err(crate::access::chain_error)?;
        if chain_submit::verify_payout_receipt(&input.tx_hash, block.hash(), merchant.account, id)
            .await.map_err(crate::access::chain_error)?
        {
            return Ok(payout_ok(json!({"status": "finalized", "txHash": input.tx_hash, "payoutId": input.payout_id,
                "amount": receipt.amount.to_string(), "fee": receipt.fee.to_string(), "blockNumber": receipt.block_number })));
        }
    }
    let mut status = chain_submit::recover_payout(&input.tx_hash, input.from.height,
        parse_id(&input.from.hash).map_err(invalid)?, cursor).await.map_err(crate::access::chain_error)?;
    if status["status"] == "finalized" {
        status = json!({"status":"receiptMismatch"});
    }
    Ok(payout_ok(status))
}

/// 机构发起和投票各只准备一笔链交易。
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum OrgoutPrepare {
    Propose { role: String, recipient: String, amount: String, valid_until_ms: u64 },
    Vote { proposal_id: String, role: String, approve: bool },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrgoutLookup {
    proposal_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrgoutStatus {
    tx_hash: String,
    from: PayoutCursor,
    cursor: Option<PayoutCursor>,
}

fn organization(session: &RecipientSession) -> Result<&onchina::authentication::login::AdminAuthContext, Response> {
    match session {
        RecipientSession::Institution(actor) => Ok(actor),
        RecipientSession::Personal(_) => Err(api_error(StatusCode::FORBIDDEN, 2002, "需要本机构岗位会话")),
    }
}

async fn proposal_value<T: DecodeAll>(
    view: &FinalizedChainView, pallet: &str, item: &str, keys: Vec<Value>,
) -> Result<Option<T>, Response> {
    let key = storage(pallet, item, keys);
    let value = view.storage().fetch(&key).await.map_err(|error| crate::access::chain_error(error.to_string()))?;
    value.map(|raw| T::decode_all(&mut raw.encoded()).map_err(|error| crate::access::chain_error(error.to_string()))).transpose()
}

async fn proposal_read<K, T: DecodeAll>(
    view: &FinalizedChainView, item: &str, id: u128, _getter: fn(K) -> Option<T>,
) -> Result<Option<T>, Response> {
    proposal_value(view, "VotingEngine", item, vec![Value::u128(id)]).await
}

async fn orgout_details(
    merchant: &crate::access::Merchant,
    actor: &onchina::authentication::login::AdminAuthContext,
    id: u128,
) -> Result<JsonValue, Response> {
    let view = &merchant.view;
    let proposal = proposal_read::<u128, _>(view, "Proposals", id, runtime::VotingEngine::proposals)
        .await?.ok_or_else(|| invalid("未找到该出款提案"))?;
    let owner = proposal_read::<u128, _>(view, "ProposalOwner", id, runtime::VotingEngine::proposal_owner).await?;
    if proposal.kind != 0
        || proposal.actor_cid_number.as_ref().map(|cid| cid.as_slice()) != Some(merchant.cid.as_bytes())
        || owner.as_ref().map(|tag| tag.as_slice()) != Some(entitybase::business_action::MODULE_CITIZENPAY)
    {
        return Err(invalid("该提案不属于本机构公民付出款"));
    }
    let data = proposal_read::<u128, _>(view, "ProposalData", id, runtime::VotingEngine::proposal_data)
        .await?.ok_or_else(|| invalid("出款提案缺少条款"))?;
    let payout = citizenpay::OrgPayoutOf::<runtime::Runtime>::decode_all(&mut data.as_slice()).map_err(invalid)?;
    if payout.source_account_id != runtime::AccountId::new(merchant.account) {
        return Err(invalid("出款提案来源与机构公民付账户不符"));
    }
    let plan = proposal_read::<u128, _>(view, "ProposalVotePlans", id, runtime::VotingEngine::proposal_vote_plan)
        .await?.ok_or_else(|| invalid("出款提案缺少投票计划"))?;
    let mut vote_roles = Vec::new();
    let metadata = view.metadata();
    let vote_pallet = metadata.pallet_by_index(20).ok_or_else(|| invalid("缺少内部投票模块"))?.name();
    let can_vote = payout_ms()? < payout.valid_until_ms && proposal.status == 0
        && proposal.stage == 0 && view.block_height() <= proposal.end;
    for subject in plan.voter_subjects {
        let entitybase::AuthorizationSubject::Institution(role) = subject else { continue; };
        if role.cid_number.as_slice() != merchant.cid.as_bytes()
            || !actor.roles.iter().any(|member| member.code.as_bytes() == role.role_code.as_slice())
        {
            continue;
        }
        let role_value = || Value::named_composite([
            ("cid_number", Value::from_bytes(&role.cid_number)),
            ("role_code", Value::from_bytes(&role.role_code)),
        ]);
        let voters = proposal_value::<Vec<Vec<u8>>>(view, "VotingEngine", "RoleVoters",
            vec![Value::u128(id), role_value()]).await?;
        if !voters.is_some_and(|rows| rows.iter().any(|person| person == actor.person_cid.as_bytes())) {
            continue;
        }
        let ticket = Value::unnamed_variant("Institution", [Value::named_composite([
            ("role_subject", role_value()), ("person_cid", Value::from_bytes(actor.person_cid.as_bytes())),
        ])]);
        let voted = proposal_value::<bool>(view, vote_pallet, "InternalVotesByTicket",
            vec![Value::u128(id), ticket]).await?;
        if can_vote && voted.is_none() {
            vote_roles.push(String::from_utf8(role.role_code.to_vec()).map_err(invalid)?);
        }
    }
    let keys = || vec![Value::u128(id)];
    let tally = proposal_value::<(u32, u32)>(view, vote_pallet, "InternalTallies", keys()).await?.unwrap_or_default();
    let threshold = proposal_value::<u32>(view, vote_pallet, "InternalThresholdSnapshot", keys()).await?;
    let receipt = proposal_value::<citizenpay::OrgPayoutReceipt<Hash, u32>>(view, PALLET, "OrgPayouts", keys()).await?
        .filter(|receipt| receipt.source_account_id == merchant.account)
        .map(|receipt| json!({ "amount": receipt.payout.amount.to_string(), "fee": receipt.payout.fee.to_string(),
            "blockNumber": receipt.payout.block_number }));
    Ok(json!({
        "proposalId": id.to_string(), "state": proposal.status, "endBlock": proposal.end,
        "yes": tally.0, "no": tally.1, "threshold": threshold, "voteRoles": vote_roles, "receipt": receipt,
        "source": hex_id(&merchant.account), "recipient": format!("0x{}", hex::encode(payout.recipient_account_id.as_ref() as &[u8])),
        "amount": payout.amount.to_string(), "maxFee": payout.max_fee.to_string(), "validUntilMs": payout.valid_until_ms,
    }))
}

fn require_role(actor: &onchina::authentication::login::AdminAuthContext, role: &str) -> Result<(), Response> {
    if !role.is_empty() && actor.roles.iter().any(|assignment| assignment.code == role) {
        Ok(())
    } else {
        Err(invalid("该岗位不属于当前机构签名账户"))
    }
}

pub async fn orgout_prepare(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<OrgoutPrepare>,
) -> Result<Response, Response> {
    let who = organization(&session)?;
    let merchant = crate::access::merchant(&state, &session).await?;
    let (call, action) = match input {
        OrgoutPrepare::Propose { role, recipient, amount, valid_until_ms } => {
            require_role(who, &role)?;
            if !merchant.view.metadata().pallet_by_index(23).is_some_and(|pallet|
                pallet.call_variant_by_index(4).is_some_and(|call| call.name == "citizenpay_orgout"))
            {
                return Err(invalid("当前最终区块尚未开放机构出款提案"));
            }
            let target = parse_id(&recipient).map_err(invalid)?;
            let amount = amount.parse::<u128>().map_err(invalid)?;
            if target == merchant.account || amount == 0 || valid_until_ms <= payout_ms()? {
                return Err(invalid("出款账户、金额或有效期无效"));
            }
            let actor = citizenpay::OrgPayoutActor {
                cid: merchant.cid.as_bytes().to_vec().try_into().map_err(|_| invalid("机构 CID 无效"))?,
                role: role.into_bytes().try_into().map_err(|_| invalid("岗位码无效"))?,
            };
            let payout = citizenpay::OrgPayout {
                source_account_id: merchant.account.into(),
                recipient_account_id: target.into(),
                amount,
                max_fee: primitives::fee_policy::calculate_onchain_fee(amount),
                valid_until_ms,
            };
            (runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_orgout { actor, payout }).encode(), 0x1704)
        }
        OrgoutPrepare::Vote { proposal_id, role, approve } => {
            let id = proposal_id.parse::<u128>().map_err(invalid)?;
            let details = orgout_details(&merchant, who, id).await?;
            if !details["voteRoles"].as_array().is_some_and(|roles| roles.iter().any(|entry| entry.as_str() == Some(&role))) {
                return Err(invalid("该岗位当前不能对本提案投票"));
            }
            let call = onchina::institutions::encode_funds_vote(id, role.as_bytes(), approve);
            (call.call_data, call.action)
        }
    };
    let signer = hex_id(&parse_id(&who.account_id).map_err(invalid)?);
    let prepared = chain_submit::prepare_signing(&call, &signer).await.map_err(crate::access::chain_error)?;
    let request_id = uuid::Uuid::new_v4().simple().to_string();
    let issued = (payout_ms()? / 1000) as i64;
    let expiry = issued + 300;
    let sign_request = onchina::qr::build_sign_request_bytes(&request_id, issued, expiry, &signer, &prepared.payload, action)?;
    Ok(payout_ok(json!({
        "requestId": request_id, "signRequest": sign_request, "expiresAt": expiry, "submitter": signer,
        "nonce": prepared.nonce, "signingHash": prepared.signing_hash_hex, "call": format!("0x{}", hex::encode(call)),
    })))
}

async fn signed_orgout_call(
    state: &AppState, session: &RecipientSession, input: &SignedPayout,
) -> Result<(Vec<u8>, Anchor), Response> {
    let who = organization(session)?;
    let merchant = crate::access::merchant(state, session).await?;
    if parse_id(&input.submitter).map_err(invalid)? != parse_id(&who.account_id).map_err(invalid)? {
        return Err(invalid("签名账户与机构会话不一致"));
    }
    let call: runtime::RuntimeCall = decode_payout_hex(&input.call)?;
    let bytes = call.encode();
    match call {
        runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_orgout { actor, payout }) => {
            if actor.cid.as_slice() != merchant.cid.as_bytes()
                || payout.source_account_id != runtime::AccountId::new(merchant.account)
            {
                return Err(invalid("出款提案不属于本机构"));
            }
            require_role(who, std::str::from_utf8(&actor.role).map_err(invalid)?)?;
        }
        runtime::RuntimeCall::InternalVote(_) if bytes.starts_with(&[20, 0]) => {
            let (id, claim, role, _): (u128, u8, Vec<u8>, bool) =
                DecodeAll::decode_all(&mut &bytes[2..]).map_err(invalid)?;
            let role = std::str::from_utf8(&role).map_err(invalid)?;
            let details = orgout_details(&merchant, who, id).await?;
            if claim != 1 || !details["voteRoles"].as_array().is_some_and(|roles| roles.iter().any(|entry| entry.as_str() == Some(role))) {
                return Err(invalid("该岗位当前不能对本提案投票"));
            }
        }
        _ => return Err(invalid("仅接受机构出款建案和该提案的单笔内部投票")),
    }
    Ok((bytes, merchant.anchor()))
}

pub async fn orgout_pack(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<SignedPayout>,
) -> Result<Response, Response> {
    let (call, anchor) = signed_orgout_call(&state, &session, &input).await?;
    let hash = chain_submit::signed_orgout_hash(&call, &input.submitter, &input.signature, input.nonce, &input.signing_hash)
        .await.map_err(invalid)?;
    Ok(payout_ok(json!({ "txHash": hash, "anchor": anchor })))
}

pub async fn orgout_submit(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    headers: HeaderMap, Json(input): Json<SignedPayout>,
) -> Result<Response, Response> {
    let who = organization(&session)?;
    let (call, _) = match signed_orgout_call(&state, &session, &input).await {
        Ok(value) => value,
        Err(_) => return Ok(payout_ok(json!({"status":"notSubmitted", "message":"出款或投票条件已变化"}))),
    };
    if onchina::authentication::passkey::require_passkey_assertion(&state, &headers, &who.account_id).is_err() {
        return Ok(payout_ok(json!({"status":"notSubmitted", "message":"本次提交的 Passkey 验证未通过"})));
    }
    let hash = input.tx_hash.as_deref().ok_or_else(|| invalid("缺少原交易哈希"))?;
    parse_id(hash).map_err(invalid)?;
    use chain_submit::PayoutSubmission;
    let result = match chain_submit::submit_orgout(
        &call, &input.submitter, &input.signature, input.nonce, &input.signing_hash, hash,
    ).await {
        PayoutSubmission::Finalized(_) | PayoutSubmission::Pending => json!({"status":"pending", "txHash":hash}),
        PayoutSubmission::Unsubmitted(message) => json!({"status":"notSubmitted", "message":message}),
    };
    Ok(payout_ok(result))
}

pub async fn orgout_status(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<OrgoutStatus>,
) -> Result<Response, Response> {
    let who = organization(&session)?;
    let merchant = crate::access::merchant(&state, &session).await?;
    parse_id(&input.tx_hash).map_err(invalid)?;
    let cursor = input.cursor.map(|cursor| parse_id(&cursor.hash).map(|hash| (cursor.height, hash)))
        .transpose().map_err(invalid)?;
    let mut result = chain_submit::recover_payout(&input.tx_hash, input.from.height,
        parse_id(&input.from.hash).map_err(invalid)?, cursor).await.map_err(crate::access::chain_error)?;
    if let Some(block_hash) = result["blockHash"].as_str() {
        if let Some(id) = chain_submit::orgout_proposal_id(&input.tx_hash, parse_id(block_hash).map_err(invalid)?)
            .await.map_err(crate::access::chain_error)?
        {
            orgout_details(&merchant, who, id).await?;
            result["proposalId"] = json!(id.to_string());
        }
    }
    Ok(payout_ok(result))
}

pub async fn orgout_proposal(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<OrgoutLookup>,
) -> Result<Response, Response> {
    let who = organization(&session)?;
    let merchant = crate::access::merchant(&state, &session).await?;
    let id = input.proposal_id.parse::<u128>().map_err(invalid)?;
    Ok(payout_ok(orgout_details(&merchant, who, id).await?))
}
