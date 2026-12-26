//! 按最终块元数据读取公民付，并检查机构发起操作所需的接口。 / Read CitizenPay at finalized metadata and check the interfaces required for institutional operations.

use codec::DecodeAll;
use nodeon::chain_runtime::FinalizedChainView;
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
        .ok_or("缺少账户或付款的十六进制前缀")?;
    hex::decode(value)
        .map_err(|_| "无效的账户或付款编码".to_string())?
        .try_into()
        .map_err(|_| "账户或付款编号长度错误".into())
}

pub fn pay_available(metadata: &subxt::Metadata) -> bool {
    receipts_available(metadata) && metadata.pallet_by_index(23)
        .and_then(|p| p.call_variant_by_index(0))
        .is_some_and(|call| call.name == "pay_once" && call.fields.iter().map(|f| f.name.as_deref())
            .eq(["payer_account_id", "recipient_account_id", "recipient_subject", "amount",
              "authorization_id", "valid_until_ms", "actor", "payer_cid"].map(Some)))
}

pub fn transfers_available(metadata: &subxt::Metadata) -> bool {
    metadata.pallet_by_name("Balances").and_then(|p| p.event_variants()).is_some_and(|events| {
        events.iter().any(|event| event.name == "Transfer" && event.fields.iter()
            .map(|f| f.name.as_deref()).eq([Some("from"), Some("to"), Some("amount")]))
    })
}

pub fn personal_index_available(metadata: &subxt::Metadata) -> bool {
    metadata.pallet_by_name(PALLET).and_then(|p| p.storage())
        .is_some_and(|storage| storage.entry_by_name("PersonalRecipientsByAccount").is_some())
}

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
                        .eq([Some("payment_id"), Some("fee")]))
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
    let code = genesis::cid::code::institution_code_from_str(code).ok_or("无效的机构类型")?;
    let accounts = nodeon::chain_runtime::institution_accounts_lookup_at(&code, cid, view).await?;
    let mut matches = accounts.iter().filter(|row| {
        row.cid_number == cid.as_bytes()
            && nodeon::chain_runtime::is_registered_pay_account(
                cid.as_bytes(), &row.account_name, &row.account_id,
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

struct AccountOwner {
    cid: String,
    pallet: String,
    registered_name: Vec<u8>,
}

// 只使用公共账户登记和协议派生地址，不读取业务流水。
#[derive(Clone, Copy)]
enum AccountType {
    Pay,
    Clearing,
}

fn matches_account(kind: AccountType, cid: &[u8], name: &[u8], account: &Hash) -> Result<bool, String> {
    use genesis::accounts::{AccountKind, RESERVED_NAME_CLEARING, RESERVED_NAME_PAY};
    let (expected, valid) = match kind {
        AccountType::Pay => (name == RESERVED_NAME_PAY,
            nodeon::chain_runtime::is_registered_pay_account(cid, name, account)),
        AccountType::Clearing => (name == RESERVED_NAME_CLEARING,
            name == RESERVED_NAME_CLEARING && AccountKind::InstitutionClearing { cid_number: cid }
                .derive(genesis::core_const::CC58_FORMAT) == *account),
    };
    if expected && !valid {
        return Err("机构登记地址与协议账户不符".into());
    }
    Ok(valid)
}

async fn owner_index(
    kind: AccountType,
    view: &FinalizedChainView,
    account: Hash,
) -> Result<Option<AccountOwner>, String> {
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
            if matches_account(kind, &record.cid_number, &record.account_name, &account)? {
                let cid = String::from_utf8(record.cid_number).map_err(|e| e.to_string())?;
                owner = Some(AccountOwner {
                    cid, pallet: pallet.name().to_owned(), registered_name: record.account_name,
                });
            }
        }
    }
    Ok(owner)
}

pub async fn verified_institution_owner(
    view: &FinalizedChainView,
    account: Hash,
) -> Result<Option<String>, String> {
    registered_owner(view, account, AccountType::Pay).await
}

pub async fn clearing_owner(view: &FinalizedChainView, account: Hash) -> Result<Option<String>, String> {
    registered_owner(view, account, AccountType::Clearing).await
}

async fn registered_owner(
    view: &FinalizedChainView, account: Hash, kind: AccountType,
) -> Result<Option<String>, String> {
    let Some(AccountOwner { cid, pallet, registered_name }) = owner_index(kind, view, account).await? else {
        return Ok(None);
    };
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
                Value::from_bytes(registered_name),
            ],
        ))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("机构账户正向登记缺失")?;
    // The first field in the registered account record is the AccountId.
    if row.encoded().get(..32) != Some(account.as_slice()) {
        return Err("机构账户正反登记不一致".into());
    }
    Ok(Some(cid))
}

pub async fn payment(
    view: &FinalizedChainView,
    id: Hash,
) -> Result<Option<citizenpay::Payment<Hash>>, String> {
    if !receipts_available(&view.metadata()) {
        return Err("当前最终块缺少公民付回执存储".into());
    }
    view.storage()
        .fetch(&storage(
            PALLET,
            "Payments",
            vec![Value::from_bytes(id)],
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
#[macro_use]
#[path = "../tests/chain.rs"]
mod tests;


use axum::{extract::{Extension, State}, http::{HeaderMap, StatusCode}, response::Response, Json};
use codec::Encode;
use nodeon::{api_error, authentication::personal::RecipientSession, chain_submit, AppState};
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
        pallet.call_variant_by_index(1).is_some_and(|call| call.name == "citizenpay_perout" &&
            call.fields.iter().map(|field| field.name.as_deref()).eq([Some("payout"), Some("approvals")])))
}

// 报价、批准、打包及提交均以同一最终块的完整三钱包登记为准。
fn bound_wallets(wallets: &nodeon::chain_identity::PersonalWallets) -> Result<[Hash; 3], Response> {
    let [first, second] = wallets.backups.ok_or_else(|| invalid("个人出款需要三个有效绑定钱包"))?;
    if wallets.main == first || wallets.main == second || first == second {
        return Err(invalid("个人出款钱包登记重复"));
    }
    Ok([wallets.main, first, second])
}

fn payout_wallets(merchant: &crate::access::Merchant) -> Result<[Hash; 3], Response> {
    source(merchant)?;
    if !payout_available(&merchant.view) {
        return Err(invalid("当前最终区块尚未开放个人公民付出款"));
    }
    bound_wallets(merchant.wallets.as_ref().ok_or_else(|| invalid("缺少个人钱包登记"))?)
}

// 本地只核对批准范围。签名算法、签名域及最终验签由 Runtime 统一执行。
fn check_approvals(wallets: &[Hash; 3], approvals: &citizenpay::PayoutApprovalsOf<runtime::Runtime>) -> Result<(), Response> {
    if approvals.len() != 2 || approvals[0].account_id == approvals[1].account_id {
        return Err(invalid("需要两个不同钱包批准"));
    }
    for approval in approvals {
        let account: &Hash = approval.account_id.as_ref();
        if !wallets.contains(account) { return Err(invalid("批准钱包不属于本次个人出款")); }
        if !matches!(approval.signature.len(), 64 | 3309 | 5261) { return Err(invalid("签名长度无效")); }
    }
    Ok(())
}

async fn approve_qr(
    merchant: &crate::access::Merchant, payout: &Payout, account: Hash,
) -> Result<JsonValue, Response> {
    validate_payout(merchant, payout)?;
    if !payout_wallets(merchant)?.contains(&account) {
        return Err(invalid("签名钱包不属于本次个人出款"));
    }
    let request_id = uuid::Uuid::new_v4().simple().to_string();
    let expires_at = (payout.valid_until_ms / 1000) as i64;
    let request = nodeon::qr::build_sign_request_bytes(
        &request_id, (payout_ms()? / 1000) as i64, expires_at, &hex_id(&account), &payout.encode(),
        genesis::sign::QR_ACTION_CITIZENPAY_PAYOUT_APPROVAL,
    )?;
    Ok(json!({ "requestId": request_id, "signRequest": request, "expiresAt": expires_at }))
}

// 按整分校验本金、当前执行费和保活余额。预核不冻结资金，最终由链上原子结算。
fn payout_required(amount: u128, fee: u128) -> Result<u128, Response> {
    amount.checked_add(fee).and_then(|n| n.checked_add(runtime::EXISTENTIAL_DEPOSIT))
        .ok_or_else(|| invalid("出款金额越界"))
}

fn payout_amount(value: &str) -> Result<u128, Response> {
    let amount = value.parse::<u128>().ok()
        .filter(|n| *n > 0 && n.to_string() == value)
        .ok_or_else(|| invalid("出款金额无效"))?;
    payout_required(amount, genesis::core_const::calculate_onchain_fee(amount))?;
    Ok(amount)
}

fn check_funds(free: u128, amount: u128, max_fee: u128) -> Result<(), Response> {
    let fee = genesis::core_const::calculate_onchain_fee(amount);
    if fee > max_fee { return Err(invalid("执行费超过出款上限")); }
    if free < payout_required(amount, fee)? {
        return Err(invalid("公民付余额不足以支付本金和执行费"));
    }
    Ok(())
}

async fn preflight(merchant: &crate::access::Merchant, amount: u128, max_fee: u128) -> Result<(), Response> {
    let free = nodeon::chain_runtime::account_free_balance_at(&merchant.view, &merchant.account)
        .await.map_err(crate::access::chain_error)?;
    check_funds(free, amount, max_fee)
}

pub async fn payout_quote(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<PayoutQuote>,
) -> Result<Response, Response> {
    let merchant = crate::access::merchant(&state, &session).await?;
    let wallets = payout_wallets(&merchant)?;
    let amount = payout_amount(&input.amount)?;
    let recipient = parse_id(&input.recipient).map_err(invalid)?;
    let fee = genesis::core_const::calculate_onchain_fee(amount);
    preflight(&merchant, amount, fee).await?;
    let mut id = [0u8; 32];
    id[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    id[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    let payout = Payout {
        genesis_hash: merchant.view.genesis().into(), source: source(&merchant)?,
        source_account_id: merchant.account.into(), recipient_account_id: recipient.into(),
        amount, max_fee: fee, valid_until_ms: payout_ms()? + 300_000, payout_id: id,
    };
    validate_payout(&merchant, &payout)?;
    let wallets = wallets.each_ref().map(hex_id);
    Ok(payout_ok(json!({
        "payload": format!("0x{}", hex::encode(payout.encode())), "payoutId": hex_id(&id),
        "threshold": 2, "wallets": wallets, "source": hex_id(&merchant.account),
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
    let wallets = payout_wallets(&merchant)?;
    let payout: Payout = decode_payout_hex(&input.payload)?;
    validate_payout(&merchant, &payout)?;
    let mut approvals = citizenpay::PayoutApprovalsOf::<runtime::Runtime>::default();
    for approval in input.approvals {
        let account = parse_id(&approval.account_id).map_err(invalid)?;
        let raw = hex::decode(approval.signature.strip_prefix("0x").ok_or_else(|| invalid("签名格式无效"))?)
            .map_err(invalid)?;
        approvals.try_push(citizenpay::PayoutApproval {
            account_id: account.into(),
            signature: raw.try_into().map_err(|_| invalid("签名长度无效"))?,
        }).map_err(|_| invalid("批准数超出上限"))?;
    }
    check_approvals(&wallets, &approvals)?;
    preflight(&merchant, payout.amount, payout.max_fee).await?;
    let submitter = parse_id(&input.submitter).map_err(invalid)?;
    let call = runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout { payout: payout.clone(), approvals }).encode();
    let prepared = chain_submit::prepare_signing(&call, &hex_id(&submitter))
        .await.map_err(crate::access::chain_error)?;
    let request_id = uuid::Uuid::new_v4().simple().to_string();
    let expires_at = (payout.valid_until_ms / 1000) as i64;
    let sign_request = nodeon::qr::build_sign_request_bytes(
        &request_id, (payout_ms()? / 1000) as i64, expires_at, &hex_id(&submitter), &prepared.payload, 0x1701,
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
    let wallets = payout_wallets(&merchant)?;
    let call = decode_payout_hex(&input.call)?;
    let runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout { payout, approvals }) = call else {
        return Err(invalid("仅接受公民付余额出款"));
    };
    validate_payout(&merchant, &payout)?;
    check_approvals(&wallets, &approvals)?;
    preflight(&merchant, payout.amount, payout.max_fee).await?;
    let bytes = hex::decode(input.call.strip_prefix("0x").unwrap_or_default()).map_err(invalid)?;
    Ok((bytes, merchant.anchor()))
}

pub async fn payout_pack(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<SignedPayout>,
) -> Result<Response, Response> {
    let (call, anchor) = signed_call(&state, &session, &input).await?;
    let hash = submission::signed_payout_hash(&call, &input.submitter, &input.signature, input.nonce, &input.signing_hash)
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
    use submission::PayoutSubmission;
    let result = match submission::submit_payout(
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

// 恢复时只检查原签署内容，不能用当前钱包名单、当前费率或当前时间否定已执行的交易。
fn matches_payout(
    mut call: &[u8], genesis: Hash, person: &citizenpay::PayoutSource,
    expected: &(Hash, Hash, citizenpay::PayoutReceipt<Hash, u32>),
) -> bool {
    let Ok(runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout { payout, .. })) =
        runtime::RuntimeCall::decode_all(&mut call) else { return false };
    let (account, id, receipt) = expected;
    payout.genesis_hash.0 == genesis && &payout.source == person
        && payout.source_account_id == runtime::AccountId::new(*account)
        && payout.payout_id == *id && receipt.amount > 0 && payout.amount == receipt.amount
        && payout.recipient_account_id == runtime::AccountId::new(receipt.recipient_account_id)
        && payout.max_fee >= receipt.fee
}

pub async fn payout_status(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<PayoutStatus>,
) -> Result<Response, Response> {
    let merchant = crate::access::merchant(&state, &session).await?;
    let person = source(&merchant)?;
    let id = parse_id(&input.payout_id).map_err(invalid)?;
    let tx_hash = parse_id(&input.tx_hash).map_err(invalid)?;
    let mismatch = || payout_ok(json!({"status":"receiptMismatch"}));
    let from_hash = parse_id(&input.from.hash).map_err(invalid)?;
    let from_height = u32::try_from(input.from.height).map_err(invalid)?;
    if from_height > merchant.view.block_height() { return Ok(mismatch()); }
    let from = merchant.view.at_height(from_height).await.map_err(crate::access::chain_error)?;
    if from.hash() != from_hash { return Ok(mismatch()); }
    let key = storage(PALLET, "Payouts", vec![Value::from_bytes(merchant.account), Value::from_bytes(id)]);
    if let Some(raw) = merchant.view.storage().fetch(&key).await.map_err(|error| crate::access::chain_error(error.to_string()))? {
        let Ok(receipt) = citizenpay::PayoutReceipt::<Hash, u32>::decode_all(&mut raw.encoded())
            else { return Ok(mismatch()) };
        if u64::from(receipt.block_number) <= input.from.height
            || receipt.block_number > merchant.view.block_height() {
            return Ok(mismatch());
        }
        let block = merchant.view.at_height(receipt.block_number).await.map_err(crate::access::chain_error)?;
        let expected = (merchant.account, id, receipt);
        if !submission::verify_payout_receipt(&block, tx_hash, &expected,
            |call| matches_payout(call, block.genesis(), &person, &expected))
            .await.map_err(crate::access::chain_error)? {
            return Ok(mismatch());
        }
        let receipt = expected.2;
        return Ok(payout_ok(json!({"status": "finalized", "txHash": input.tx_hash, "payoutId": input.payout_id,
            "recipient":hex_id(&receipt.recipient_account_id), "amount": receipt.amount.to_string(),
            "fee": receipt.fee.to_string(), "blockNumber": receipt.block_number })));
    }
    // 分页位置仅用于查找，不允许脱离原锚点或从非最终区块得出失败结论。
    let cursor = if let Some(cursor) = input.cursor {
        let height = u32::try_from(cursor.height).map_err(invalid)?;
        if height < from_height || height > merchant.view.block_height() { return Ok(mismatch()); }
        let hash = parse_id(&cursor.hash).map_err(invalid)?;
        let view = merchant.view.at_height(height).await.map_err(crate::access::chain_error)?;
        if view.hash() != hash { return Ok(mismatch()); }
        Some((cursor.height, hash))
    } else { None };
    let mut status = chain_submit::recover_payout(&input.tx_hash, input.from.height, from_hash, cursor)
        .await.map_err(crate::access::chain_error)?;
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
    Sign { proposal_id: String },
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

fn organization(session: &RecipientSession) -> Result<&nodeon::authentication::login::AdminAuthContext, Response> {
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

async fn orgout_payment(
    merchant: &crate::access::Merchant, id: u128,
) -> Result<citizenpay::OrgPayoutRequest<runtime::AccountId, u32>, Response> {
    let request = proposal_value::<citizenpay::OrgPayoutRequest<runtime::AccountId, u32>>(
        &merchant.view, PALLET, "OrgPayoutRequests",
        vec![Value::from_bytes(merchant.cid.as_bytes()), Value::u128(id)],
    ).await?.ok_or_else(|| invalid("未找到该出款请求"))?;
    if request.payout.source_account_id != runtime::AccountId::new(merchant.account) {
        return Err(invalid("该出款不属于本机构公民付账户"));
    }
    Ok(request)
}

// 已执行提案必须具有同一账户、收款地址、本金、执行块及费用上限内的回执。
fn checked_receipt(
    request: &citizenpay::OrgPayoutRequest<runtime::AccountId, u32>,
    receipt: Option<citizenpay::OrgPayoutReceipt<runtime::AccountId, u32>>,
) -> Result<Option<JsonValue>, Response> {
    match (request.executed_at, receipt) {
        (None, None) => Ok(None),
        (Some(height), Some(row)) if row.source_account_id == request.payout.source_account_id
            && row.payout.recipient_account_id == request.payout.recipient_account_id
            && row.payout.amount == request.payout.amount && row.payout.fee <= request.payout.max_fee
            && row.payout.block_number == height && request.signers.len() == request.required as usize =>
            Ok(Some(json!({ "amount": row.payout.amount.to_string(),
                "fee": row.payout.fee.to_string(), "blockNumber": height }))),
        _ => Err(invalid("机构出款提案与执行回执不一致")),
    }
}

async fn orgout_details(
    merchant: &crate::access::Merchant,
    actor: &nodeon::authentication::login::AdminAuthContext,
    id: u128,
) -> Result<JsonValue, Response> {
    let request = orgout_payment(merchant, id).await?;
    let payout = &request.payout;
    let status = if request.executed_at.is_some() { 3 }
        else if payout_ms()? >= payout.valid_until_ms { 2 } else { 0 };
    let can_sign = if status == 0 {
        nodeon::chain_runtime::can_sign_org_payout(&merchant.view, &merchant.cid, id,
            parse_id(&actor.account_id).map_err(invalid)?).await.map_err(crate::access::chain_error)?
    } else { false };
    let receipt = checked_receipt(&request, proposal_value(
        &merchant.view, PALLET, "OrgPayoutReceipts",
        vec![Value::from_bytes(merchant.cid.as_bytes()), Value::u128(id)],
    ).await?)?;
    Ok(json!({
        "proposalId": id.to_string(), "state": status,
        "signed": request.signers.len(), "required": request.required, "canSign": can_sign, "receipt": receipt,
        "source": hex_id(&merchant.account),
        "recipient": format!("0x{}", hex::encode(payout.recipient_account_id.as_ref() as &[u8])),
        "amount": payout.amount.to_string(), "maxFee": payout.max_fee.to_string(), "validUntilMs": payout.valid_until_ms,
    }))
}

fn require_role(actor: &nodeon::authentication::login::AdminAuthContext, role: &str) -> Result<(), Response> {
    if role.as_bytes() == entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR
        && actor.roles.iter().any(|assignment| assignment.code == role) {
        Ok(())
    } else {
        Err(invalid("该岗位不属于当前机构签名账户"))
    }
}

// 仅可能触发执行的批准需要即时余额，查询和未达门槛的批准不受余额影响。
fn reaches_threshold(signed: usize, required: u32) -> Result<bool, Response> {
    if required == 0 || signed >= required as usize {
        return Err(invalid("机构出款签署进度异常"));
    }
    Ok(signed + 1 == required as usize)
}

async fn preflight_vote(
    merchant: &crate::access::Merchant,
    request: &citizenpay::OrgPayoutRequest<runtime::AccountId, u32>,
) -> Result<(), Response> {
    if reaches_threshold(request.signers.len(), request.required)? {
        preflight(merchant, request.payout.amount, request.payout.max_fee).await?;
    }
    Ok(())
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
                pallet.name() == PALLET && pallet.call_variant_by_index(2).is_some_and(|call| call.name == "citizenpay_orgout" && call.fields.iter().map(|f| f.name.as_deref()).eq(["actor","payout"].map(Some))))
            {
                return Err(invalid("当前最终区块尚未开放机构出款提案"));
            }
            let target = parse_id(&recipient).map_err(invalid)?;
            let amount = payout_amount(&amount)?;
            if target == merchant.account || valid_until_ms <= payout_ms()? {
                return Err(invalid("出款账户、金额或有效期无效"));
            }
            let fee = genesis::core_const::calculate_onchain_fee(amount);
            preflight(&merchant, amount, fee).await?;
            let actor = citizenpay::OrgPayoutActor {
                cid: merchant.cid.as_bytes().to_vec().try_into().map_err(|_| invalid("机构 CID 无效"))?,
                role: role.into_bytes().try_into().map_err(|_| invalid("岗位码无效"))?,
            };
            let payout = citizenpay::OrgPayout {
                source_account_id: merchant.account.into(),
                recipient_account_id: target.into(),
                amount,
                max_fee: fee,
                valid_until_ms,
            };
            (runtime::RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_orgout { actor, payout }).encode(), 0x1702)
        }
        OrgoutPrepare::Sign { proposal_id } => {
            if !merchant.view.metadata().pallet_by_index(23).is_some_and(|p|
                p.name() == PALLET && p.call_variant_by_index(3).is_some_and(|c| c.name == "sign_org_payout"
                    && c.fields.iter().map(|f| f.name.as_deref()).eq(["institution","payout_id","payout"].map(Some)))) {
                return Err(invalid("机构审批调用与最终块不符"));
            }
            let id = proposal_id.parse::<u128>().map_err(invalid)?;
            if orgout_details(&merchant, who, id).await?["canSign"] != true {
                return Err(invalid("当前账户管理员不能签署该出款"));
            }
            let request = orgout_payment(&merchant, id).await?;
            preflight_vote(&merchant, &request).await?;
            let institution = merchant.cid.as_bytes().to_vec().try_into().map_err(|_| invalid("机构 CID 无效"))?;
            let call = runtime::RuntimeCall::CitizenPay(citizenpay::Call::sign_org_payout {
                institution, payout_id: id, payout: request.payout,
            });
            (call.encode(), 0x1703)
        }

    };
    let signer = hex_id(&parse_id(&who.account_id).map_err(invalid)?);
    let prepared = chain_submit::prepare_signing(&call, &signer).await.map_err(crate::access::chain_error)?;
    let request_id = uuid::Uuid::new_v4().simple().to_string();
    let issued = (payout_ms()? / 1000) as i64;
    let expiry = issued + genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;
    let sign_request = nodeon::qr::build_sign_request_bytes(&request_id, issued, expiry, &signer, &prepared.payload, action)?;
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
            if payout.source_account_id == payout.recipient_account_id || payout.amount == 0
                || payout.valid_until_ms <= payout_ms()?
                || payout.max_fee != genesis::core_const::calculate_onchain_fee(payout.amount) {
                return Err(invalid("机构出款金额、费用或有效期无效"));
            }
            preflight(&merchant, payout.amount, payout.max_fee).await?;
        }
        runtime::RuntimeCall::CitizenPay(citizenpay::Call::sign_org_payout { institution, payout_id, payout }) => {
            let request = orgout_payment(&merchant, payout_id).await?;
            if institution.as_slice() != merchant.cid.as_bytes() || request.payout != payout
                || orgout_details(&merchant, who, payout_id).await?["canSign"] != true {
                return Err(invalid("该出款不再接受当前签名"));
            }
            preflight_vote(&merchant, &request).await?;
        }
        _ => return Err(invalid("仅接受本机构的公民付出款及逐笔签名")),

    }
    Ok((bytes, merchant.anchor()))
}

pub async fn orgout_pack(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<SignedPayout>,
) -> Result<Response, Response> {
    let (call, anchor) = signed_orgout_call(&state, &session, &input).await?;
    let hash = submission::signed_orgout_hash(&call, &input.submitter, &input.signature, input.nonce, &input.signing_hash)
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
        Err(_) => return Ok(payout_ok(json!({"status":"notSubmitted", "message":"出款或签名条件已变化"}))),
    };
    if nodeon::authentication::passkey::require_passkey_assertion(&state, &headers, &who.account_id).is_err() {
        return Ok(payout_ok(json!({"status":"notSubmitted", "message":"本次提交的 Passkey 验证未通过"})));
    }
    let hash = input.tx_hash.as_deref().ok_or_else(|| invalid("缺少原交易哈希"))?;
    parse_id(hash).map_err(invalid)?;
    use submission::PayoutSubmission;
    let result = match submission::submit_orgout(
        &call, &input.submitter, &input.signature, input.nonce, &input.signing_hash, hash,
    ).await {
        PayoutSubmission::Finalized(_) | PayoutSubmission::Pending => json!({"status":"pending", "txHash":hash}),
        PayoutSubmission::Unsubmitted(message) => json!({"status":"notSubmitted", "message":message}),
    };
    Ok(payout_ok(result))
}

// 提案和批准事件的末项分别为门槛和已签人数。仅从本机构、本人的原交易取编号。
fn orgout_event_id(fields: &[u8], institution: &str, person: &str) -> Result<u128, String> {
    let (cid, id, signer, _) = <(Vec<u8>, u128, Vec<u8>, u32)>::decode_all(&mut &fields[..])
        .map_err(|e| e.to_string())?;
    if cid != institution.as_bytes() || signer != person.as_bytes() {
        return Err("出款事件与机构或签署人不符".into());
    }
    Ok(id)
}

async fn confirmed_proposal(
    block: &FinalizedChainView, tx_hash: Hash, institution: &str, person: &str,
) -> Result<u128, String> {
    let calls = block.extrinsics().await?;
    let tx = calls.iter().find(|xt| xt.hash().0 == tx_hash)
        .ok_or("最终块中未找到原出款交易")?;
    let mut found = None;
    for event in block.events().await?.iter() {
        let event = event.map_err(|e| e.to_string())?;
        if event.phase() != subxt::events::Phase::ApplyExtrinsic(tx.index())
            || event.pallet_name() != PALLET
            || !matches!(event.variant_name(), "OrgPayoutRequested" | "OrgPayoutSigned") {
            continue;
        }
        if found.is_some() { return Err("同一交易存在多个机构出款事件".into()); }
        found = Some(orgout_event_id(event.field_bytes(), institution, person)?);
    }
    found.ok_or_else(|| "未核实原交易的机构出款事件".into())
}

pub async fn orgout_status(
    State(state): State<AppState>, Extension(session): Extension<RecipientSession>,
    Json(input): Json<OrgoutStatus>,
) -> Result<Response, Response> {
    let who = organization(&session)?;
    let merchant = crate::access::merchant(&state, &session).await?;
    let tx_hash = parse_id(&input.tx_hash).map_err(invalid)?;
    let cursor = input.cursor.map(|cursor| parse_id(&cursor.hash).map(|hash| (cursor.height, hash)))
        .transpose().map_err(invalid)?;
    let mut result = chain_submit::recover_payout(&input.tx_hash, input.from.height,
        parse_id(&input.from.hash).map_err(invalid)?, cursor).await.map_err(crate::access::chain_error)?;
    if result["status"] == "finalized" {
        let height = result["height"].as_u64().and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| invalid("原交易最终高度无效"))?;
        let block = merchant.view.at_height(height).await.map_err(crate::access::chain_error)?;
        if result["blockHash"] != hex_id(&block.hash()) {
            return Err(invalid("原交易最终块不一致"));
        }
        let id = confirmed_proposal(&block, tx_hash,
            &merchant.cid, &who.person_cid).await.map_err(crate::access::chain_error)?;
        orgout_details(&merchant, who, id).await?;
        result["proposalId"] = json!(id.to_string());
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

mod submission {
    //! 公民付签名提交和原交易回执核对。

    use nodeon::chain_runtime::FinalizedChainView;
    use nodeon::chain_submit::{assemble_approved_call, assemble_and_submit, FinalizedChainSubmit};
    use nodeon::chain_url::{chain_ws_url, online_client};
    use subxt::tx::SubmittableTransaction;

    fn ensure_payout_call(call: &[u8]) -> Result<(), String> {
        use codec::DecodeAll;
        if call.starts_with(&[23, 1]) && matches!(
            runtime::RuntimeCall::decode_all(&mut &call[..]),
            Ok(runtime::RuntimeCall::CitizenPay(_))
        ) {
            return Ok(());
        }
        Err("出款接口只接受公民付余额出款调用".into())
    }

    fn ensure_orgout_call(call: &[u8]) -> Result<(), String> {
        use codec::DecodeAll;
        match runtime::RuntimeCall::decode_all(&mut &call[..]) {
            Ok(runtime::RuntimeCall::CitizenPay(_)) if matches!(call.get(1), Some(2 | 3)) => Ok(()),
            _ => Err("机构出款接口只接受发起付款或单笔签名".into()),
        }
    }

    /// 计算待广播字节的哈希，供调用方在提交前保存。
    pub async fn signed_payout_hash(
        call: &[u8], account: &str, signature: &str, nonce: u32, signing_hash: &str,
    ) -> Result<String, String> {
        ensure_payout_call(call)?;
        signed_call_hash(call, account, signature, nonce, signing_hash).await
    }

    pub async fn signed_orgout_hash(
        call: &[u8], account: &str, signature: &str, nonce: u32, signing_hash: &str,
    ) -> Result<String, String> {
        ensure_orgout_call(call)?;
        signed_call_hash(call, account, signature, nonce, signing_hash).await
    }

    async fn signed_call_hash(
        call: &[u8], account: &str, signature: &str, nonce: u32, signing_hash: &str,
    ) -> Result<String, String> {
        let bytes = assemble_approved_call(call, account, signature, nonce, signing_hash)
            .await.map_err(|error| error.to_string())?;
        let client = online_client(chain_ws_url()?.as_str()).await.map_err(|e| e.to_string())?;
        Ok(format!("{:#x}", SubmittableTransaction::from_bytes(client, bytes).hash()))
    }

    pub enum PayoutSubmission {
        Finalized(FinalizedChainSubmit),
        Pending,
        Unsubmitted(String),
    }

    /// 通过交易池提交出款，广播前核对原交易哈希。 / Submit the payout through the pool after checking its original hash.
    pub async fn submit_payout(
        call: &[u8], account: &str, signature: &str, nonce: u32, signing_hash: &str,
        original_hash: &str,
    ) -> PayoutSubmission {
        if let Err(error) = ensure_payout_call(call) {
            return PayoutSubmission::Unsubmitted(error);
        }
        submit_original_call(call, account, signature, nonce, signing_hash, original_hash).await
    }

    pub async fn submit_orgout(
        call: &[u8], account: &str, signature: &str, nonce: u32, signing_hash: &str,
        original_hash: &str,
    ) -> PayoutSubmission {
        if let Err(error) = ensure_orgout_call(call) {
            return PayoutSubmission::Unsubmitted(error);
        }
        submit_original_call(call, account, signature, nonce, signing_hash, original_hash).await
    }

    async fn submit_original_call(
        call: &[u8], account: &str, signature: &str, nonce: u32, signing_hash: &str,
        original_hash: &str,
    ) -> PayoutSubmission {
        match assemble_and_submit(call, account, signature, nonce, signing_hash, |attempt| {
            if attempt.tx_hash == original_hash {
                Ok(())
            } else {
                Err("已签交易字节发生变化，拒绝替换原哈希".into())
            }
        }).await {
            Ok(finalized) => PayoutSubmission::Finalized(finalized),
            Err(error) if error.submitted_tx_hash().is_some() && !error.pool_rejected() => PayoutSubmission::Pending,
            Err(error) => PayoutSubmission::Unsubmitted(error.to_string()),
        }
    }

    // 按交易位置只接受一次出款事件和一次执行成功。由公民付提供真实回执类型，
    // 完整解码可同时拒绝相同前缀、截断和附加字段，不另建事件结构。
    #[derive(Default)]
    struct PayoutCheck {
        paid: bool,
        success: bool,
    }

    impl PayoutCheck {
        fn observe<R: codec::Decode + PartialEq>(
            &mut self, index: u32, expected: &R, phase: subxt::events::Phase,
            pallet: &str, name: &str, mut fields: &[u8],
        ) -> bool {
            use codec::DecodeAll;
            if phase != subxt::events::Phase::ApplyExtrinsic(index) { return true; }
            match (pallet, name) {
                ("System", "ExtrinsicFailed") => return false,
                ("System", "ExtrinsicSuccess") => {
                    if self.success { return false; }
                    self.success = true;
                }
                ("CitizenPay", "PayoutExecuted") => {
                    if self.paid || self.success || R::decode_all(&mut fields).as_ref().ok() != Some(expected) {
                        return false;
                    }
                    self.paid = true;
                }
                _ => {}
            }
            true
        }

        fn confirmed(self) -> bool { self.paid && self.success }
    }

    /// 从同一最终块视图读取原交易和执行事件，避免重新连接后混用另一条链的状态。
    pub async fn verify_payout_receipt<R: codec::Decode + PartialEq>(
        block: &FinalizedChainView,
        tx_hash: [u8; 32],
        expected: &R,
        matches_call: impl FnOnce(&[u8]) -> bool,
    ) -> Result<bool, String> {
        let calls = block.extrinsics().await?;
        let mut matching = calls.iter().filter(|tx| tx.hash().0 == tx_hash);
        let Some(tx) = matching.next() else { return Ok(false) };
        if matching.next().is_some() || !matches_call(tx.call_bytes()) { return Ok(false); }
        let mut check = PayoutCheck::default();
        for event in block.events().await?.iter() {
            let event = event.map_err(|e| e.to_string())?;
            if !check.observe(tx.index(), expected, event.phase(), event.pallet_name(),
                event.variant_name(), event.field_bytes()) {
                return Ok(false);
            }
        }
        Ok(check.confirmed())
    }

    #[cfg(test)]
    mod tests {
        submission_tests!();
    }
}
