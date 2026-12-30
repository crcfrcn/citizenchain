//! 个人应用会话入口，底层会话校验与撤销由节点认证提供。

use axum::{
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header::CACHE_CONTROL},
    response::{IntoResponse, Response},
    Json,
};
use crate::web::{self, App, Http, HttpError};
use chrono::{Datelike, Utc};
use codec::Encode;
use nodeon::{AppState, authentication::{login::verify_admin_signature_bytes, personal},
    chain_runtime::FinalizedChainView, chain_submit::{self, FinalizedRecoveryScan}, qr};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub(super) async fn check(State(app): State<AppState>, headers: HeaderMap) -> Response {
    let (identity, family_name, given_name) = match personal::session_details(&app, &headers).await {
        Ok(result) => result,
        Err(response) => return response,
    };
    ([(CACHE_CONTROL, "no-store")], Json(json!({
        "code": 0, "message": "ok",
        "data": {
            "cid": identity.cid,
            "wallet": identity.wallet,
            "mainWallet": identity.main_wallet,
            "genesisHash": identity.genesis_hash,
            "familyName": family_name,
            "givenName": given_name
        }
    }))).into_response()
}

pub(super) async fn logout(State(app): State<AppState>, headers: HeaderMap) -> Response {
    match personal::logout(&app, &headers) {
        Ok(()) => ([(CACHE_CONTROL, "no-store")], Json(json!({
            "code": 0, "message": "ok", "data": null
        }))).into_response(),
        Err(response) => response,
    }
}

const BACKUP_ACTION: u16 = 10;
const REGISTER_ACTION: u16 = 0x0a05;
const WALLET_LABELS: [&str; 3] = ["主账户", "副账户 1", "副账户 2"];
const LIFETIME: i64 = genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;

#[derive(Clone, Copy, Deserialize, Serialize)]
enum Kind {
    #[serde(rename = "NATP")]
    Resident,
    #[serde(rename = "CTZN")]
    Citizen,
}

impl Kind {
    fn code(self) -> &'static str {
        match self { Self::Resident => "NATP", Self::Citizen => "CTZN" }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Prepare {
    kind: Kind,
    wallets: [String; 3],
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Draft {
    id: String,
    kind: Kind,
    cid: String,
    wallets: [String; 3],
    expires_at: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Approval {
    draft: Draft,
    slot: usize,
    response: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Material {
    draft: Draft,
    backups: [String; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MainSign {
    nonce: u32,
    signing_hash: String,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Signed {
    draft: Draft,
    backups: [String; 2],
    material: MainSign,
    response: String,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Receipt {
    Pending,
    Failed { message: String },
    Finalized { cid: String },
}

#[derive(Deserialize, Serialize)]
struct Attempt {
    hash: String,
    from: (u64, [u8; 32]),
    cursor: Option<(u64, [u8; 32])>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Receipt>,
}

fn problem(status: StatusCode, code: &'static str, message: impl Into<String>) -> HttpError {
    (status, Json(json!({"errorCode": code, "message": message.into()})))
}

fn bad(code: &'static str, message: impl Into<String>) -> HttpError {
    problem(StatusCode::BAD_REQUEST, code, message)
}

fn reply(data: impl Serialize) -> Json<Value> {
    Json(json!({"code": 0, "message": "ok", "data": data}))
}

fn input<T>(body: Result<Json<T>, JsonRejection>) -> Http<T> {
    body.map(|value| value.0).map_err(|_| bad("registration_input_invalid", "注册参数无效"))
}

fn flow(headers: &HeaderMap) -> Http<&str> {
    let flow = web::flow(headers)?;
    Uuid::parse_str(flow).map_err(|_| problem(StatusCode::UNAUTHORIZED, "registration_session_invalid", "请重新打开个人应用登录页"))?;
    Ok(flow)
}

fn read_error(error: impl std::fmt::Display) -> HttpError {
    eprintln!("个人注册链状态读取失败：{error}");
    problem(StatusCode::SERVICE_UNAVAILABLE, "registration_chain_unavailable", "无法核对链上注册状态")
}

fn record_error(error: impl std::fmt::Display) -> HttpError {
    eprintln!("个人注册记录操作失败：{error}");
    problem(StatusCode::SERVICE_UNAVAILABLE, "registration_storage_unavailable", "无法访问注册记录")
}

fn wallet_ids(wallets: &[String; 3]) -> Http<[[u8; 32]; 3]> {
    let mut parsed = [[0; 32]; 3];
    for (slot, text) in wallets.iter().enumerate() {
        let key = chain_submit::parse_hex32(text)
            .filter(|bytes| *bytes != [0; 32] && format!("0x{}", hex::encode(bytes)) == *text)
            .ok_or_else(|| bad("wallet_invalid", format!("{} 地址无效", WALLET_LABELS[slot])))?;
        if let Some(first) = parsed[..slot].iter().position(|entry| entry == &key) {
            return Err(bad("wallet_duplicate", format!("{}与{}地址相同", WALLET_LABELS[first], WALLET_LABELS[slot])));
        }
        parsed[slot] = key;
    }
    Ok(parsed)
}

fn cid_for(kind: Kind, main: &str, expires_at: i64) -> Http<String> {
    let issued = chrono::DateTime::from_timestamp(expires_at.saturating_sub(LIFETIME), 0)
        .ok_or_else(|| bad("signature_expired", "签名已过期，请重新签名"))?;
    genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput {
        public_key: main, p1: "1", province_code: "", province_name: "", city_code: "", city_name: "",
        year: u32::try_from(issued.year()).map_err(|_| bad("cid_invalid", "注册年份无效"))?,
        institution: kind.code(),
    }).map_err(|_| bad("cid_invalid", "无法生成有效 CID"))
}

fn ticket(genesis: [u8; 32], flow: &str, draft: &Draft) -> String {
    let hash = sp_crypto_hashing::blake2_128(&(super::ID, genesis, flow, &draft.cid, &draft.wallets, draft.expires_at).encode());
    format!("{}.{}", draft.cid, Uuid::from_bytes(hash))
}

fn qr_id(id: &str, slot: usize, material: &str) -> String {
    let hash = sp_crypto_hashing::blake2_128(&(id, slot as u8, material).encode());
    Uuid::from_bytes(hash).to_string()
}

fn verify_draft(app: &App, flow: &str, draft: &Draft) -> Http<[[u8; 32]; 3]> {
    let now = Utc::now().timestamp();
    if draft.expires_at <= now { return Err(bad("signature_expired", "签名已过期，请重新签名")); }
    let wallets = wallet_ids(&draft.wallets)?;
    if draft.expires_at > now.saturating_add(LIFETIME)
        || draft.cid != cid_for(draft.kind, &draft.wallets[0], draft.expires_at)?
        || draft.id != ticket(app.auth.genesis, flow, draft)
    {
        return Err(bad("registration_mismatch", "注册请求与本次流程不符"));
    }
    Ok(wallets)
}

fn consent(genesis: [u8; 32], draft: &Draft, wallets: &[[u8; 32]; 3]) -> Vec<u8> {
    // 与链端 CidOccupyAuthorization 的 SCALE 原文一致。false 表示首次绑定。
    (genesis, draft.cid.as_bytes(), wallets, false, draft.expires_at as u64).encode()
}

fn registration_call(draft: &Draft, wallets: &[[u8; 32]; 3], proofs: [Vec<u8>; 2]) -> Vec<u8> {
    let mut call = REGISTER_ACTION.to_be_bytes().to_vec();
    (draft.cid.as_bytes(), [wallets[1], wallets[2]], draft.expires_at as u64, proofs).encode_to(&mut call);
    call
}

fn signature(draft: &Draft, slot: usize, request_id: &str, raw: &str) -> Http<String> {
    let value = qr::parse_sign_response(raw).map_err(|error| match error {
        qr::QrParseError::BadKind(_) => bad("signature_code_invalid", "请扫描签名回执"),
        _ => bad("signature_code_invalid", "签名回执格式无效"),
    })?;
    if value.body.account_id != draft.wallets[slot] {
        return Err(bad("signature_wallet_mismatch", format!("请用{}签名", WALLET_LABELS[slot])));
    }
    if value.id.as_deref() != Some(request_id) || value.expires_at != Some(draft.expires_at) {
        return Err(bad("signature_request_mismatch", "签名回执与本次注册不符"));
    }
    Ok(value.body.signature)
}

fn backup_signature(genesis: [u8; 32], draft: &Draft, wallets: &[[u8; 32]; 3], slot: usize, raw: &str) -> Http<Vec<u8>> {
    let proof = signature(draft, slot, &qr_id(&draft.id, slot, ""), raw)?;
    let message = genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_OCCUPY, &consent(genesis, draft, wallets));
    let invalid = || bad("signature_invalid", format!("{}签名无效", WALLET_LABELS[slot]));
    if !verify_admin_signature_bytes(&draft.wallets[slot], &message, &proof) { return Err(invalid()); }
    hex::decode(proof.trim_start_matches("0x")).map_err(|_| invalid())
}

fn sign_request(draft: &Draft, slot: usize, action: u16, payload: &[u8], material: &str) -> Http<Value> {
    let id = qr_id(&draft.id, slot, material);
    let wire = qr::build_sign_request_bytes(&id, Utc::now().timestamp(), draft.expires_at,
        &draft.wallets[slot], payload, action)
        .map_err(|_| bad("signature_request_invalid", format!("无法生成{}签名请求", WALLET_LABELS[slot])))?;
    Ok(json!({"requestId": id, "signRequest": wire}))
}

async fn chain(app: &App) -> Http<FinalizedChainView> {
    let head = FinalizedChainView::connect().await.map_err(read_error)?;
    if head.genesis() != app.auth.genesis {
        return Err(bad("chain_changed", "当前链已变化，请重新打开注册页"));
    }
    Ok(head)
}

async fn available(app: &App, draft: &Draft, wallets: &[[u8; 32]; 3]) -> Http<FinalizedChainView> {
    let head = chain(app).await?;
    let metadata = head.signing_metadata().await.map_err(read_error)?;
    let call = metadata.pallet_by_index(10).and_then(|pallet| pallet.call_variant_by_index(5));
    if !call.is_some_and(|call| call.name == "self_occupy_cid"
        && call.fields.iter().map(|field| field.name.as_deref()).eq([
            Some("cid_number"), Some("backups"), Some("expires_at"), Some("signatures"),
        ]))
    {
        return Err(bad("runtime_unsupported", "当前链上版本不支持一主两副注册"));
    }
    let (bound, occupied) = nodeon::chain_identity::personal_registration_conflicts(&head.storage(), &draft.cid, wallets)
        .await.map_err(read_error)?;
    if let Some(slot) = bound.iter().position(|bound| *bound) {
        return Err(problem(StatusCode::CONFLICT, "wallet_bound", format!("{}已绑定身份", WALLET_LABELS[slot])));
    }
    if occupied { return Err(problem(StatusCode::CONFLICT, "cid_occupied", "该 CID 已被占用")); }
    Ok(head)
}

pub(super) async fn prepare(State(app): State<App>, headers: HeaderMap,
    body: Result<Json<Prepare>, JsonRejection>,
) -> Http<Json<Value>> {
    web::same_origin(&app, &headers)?;
    let flow = flow(&headers)?;
    let Prepare { kind, wallets } = input(body)?;
    let parsed = wallet_ids(&wallets)?;
    let expires_at = Utc::now().timestamp() + LIFETIME;
    let cid = cid_for(kind, &wallets[0], expires_at)?;
    let mut draft = Draft { id: String::new(), kind, cid, wallets, expires_at };
    draft.id = ticket(app.auth.genesis, flow, &draft);
    available(&app, &draft, &parsed).await?;
    let payload = consent(app.auth.genesis, &draft, &parsed);
    Ok(reply(json!({"backups":[sign_request(&draft, 1, BACKUP_ACTION, &payload, "")?,
        sign_request(&draft, 2, BACKUP_ACTION, &payload, "")?], "draft":draft})))
}

pub(super) async fn approve(State(app): State<App>, headers: HeaderMap,
    body: Result<Json<Approval>, JsonRejection>,
) -> Http<Json<Value>> {
    web::same_origin(&app, &headers)?;
    let Approval { draft, slot, response } = input(body)?;
    if slot > 1 { return Err(bad("wallet_slot_invalid", "副账户位置无效")); }
    let parsed = verify_draft(&app, flow(&headers)?, &draft)?;
    backup_signature(app.auth.genesis, &draft, &parsed, slot + 1, &response)?;
    Ok(reply(()))
}

fn call(app: &App, flow: &str, draft: &Draft, backups: &[String; 2]) -> Http<(Vec<u8>, [[u8; 32]; 3])> {
    let parsed = verify_draft(app, flow, draft)?;
    let proofs = [backup_signature(app.auth.genesis, draft, &parsed, 1, &backups[0])?,
        backup_signature(app.auth.genesis, draft, &parsed, 2, &backups[1])?];
    Ok((registration_call(draft, &parsed, proofs), parsed))
}

pub(super) async fn main_sign(State(app): State<App>, headers: HeaderMap,
    body: Result<Json<Material>, JsonRejection>,
) -> Http<Json<Value>> {
    web::same_origin(&app, &headers)?;
    let Material { draft, backups } = input(body)?;
    let flow = flow(&headers)?;
    let (bytes, parsed) = call(&app, flow, &draft, &backups)?;
    available(&app, &draft, &parsed).await?;
    let prepared = chain_submit::prepare_signing(&bytes, &draft.wallets[0]).await.map_err(read_error)?;
    verify_draft(&app, flow, &draft)?;
    let sign = sign_request(&draft, 0, REGISTER_ACTION, &prepared.payload, &prepared.signing_hash_hex)?;
    Ok(reply(json!({"nonce":prepared.nonce,"signingHash":prepared.signing_hash_hex,
        "requestId":sign["requestId"],"sign":sign})))
}

async fn verify_main(app: &App, flow: &str, signed: &Signed) -> Http<(Vec<u8>, FinalizedChainView)> {
    let Signed { draft, backups, material, response } = signed;
    let (call, parsed) = call(app, flow, draft, backups)?;
    if material.request_id != qr_id(&draft.id, 0, &material.signing_hash) {
        return Err(bad("signature_request_mismatch", "签名回执与本次注册不符"));
    }
    let proof = signature(draft, 0, &material.request_id, response)?;
    let head = available(app, draft, &parsed).await?;
    let current = chain_submit::prepare_signing(&call, &draft.wallets[0]).await.map_err(read_error)?;
    if current.nonce != material.nonce {
        return Err(bad("nonce_changed", "主账户交易序号已变化，请重新签主账户"));
    }
    if current.signing_hash_hex != material.signing_hash {
        return Err(bad("runtime_changed", "签名上下文已变化，请重新签主账户"));
    }
    let bytes = chain_submit::assemble_approved_call(&call, &draft.wallets[0], &proof, material.nonce, &material.signing_hash)
        .await.map_err(|error| {
            let detail = error.to_string();
            if detail.contains("签名载荷与会话不一致") {
                bad("runtime_changed", "签名上下文已变化，请重新签主账户")
            } else if detail.contains("签名") || detail.contains("signature") {
                bad("signature_invalid", "主账户签名无效")
            } else { read_error(error) }
        })?;
    verify_draft(app, flow, draft)?;
    Ok((bytes, head))
}

pub(super) async fn review(State(app): State<App>, headers: HeaderMap,
    body: Result<Json<Signed>, JsonRejection>,
) -> Http<Json<Value>> {
    web::same_origin(&app, &headers)?;
    verify_main(&app, flow(&headers)?, &input(body)?).await?;
    Ok(reply(()))
}

fn records<'a>(app: &'a App, cid: &str, create: bool) -> Http<onpsql::institution::ApplicationStore<'a>> {
    app.auth.store.application(cid, super::ID, format!("0x{}", hex::encode(app.auth.genesis)), create)
        .map_err(|error| if !create && error == "未开通该主体模块或数据库归属不符" { missing() } else { record_error(error) })
}

fn missing() -> HttpError {
    problem(StatusCode::NOT_FOUND, "registration_not_found", "未找到本次注册记录")
}

pub(super) async fn submit(State(app): State<App>, headers: HeaderMap,
    body: Result<Json<Signed>, JsonRejection>,
) -> Http<Json<Value>> {
    web::same_origin(&app, &headers)?;
    let flow = flow(&headers)?;
    let signed = input(body)?;
    let draft = &signed.draft;
    if draft.id == ticket(app.auth.genesis, flow, draft) {
        match read_status(&app, flow, &draft.id).await {
            Ok(receipt) => return Ok(reply(receipt)),
            Err((StatusCode::NOT_FOUND, _)) => {},
            Err(error) => return Err(error),
        }
    }
    let (bytes, head) = verify_main(&app, flow, &signed).await?;
    let hash = format!("0x{}", hex::encode(sp_crypto_hashing::blake2_256(&bytes)));
    let attempt = Attempt { hash: hash.clone(), from: (head.block_height().into(), head.hash()), cursor: None, result: None };
    let db = records(&app, &draft.cid, true)?;
    if !db.begin_personal_registration(&draft.id, flow, signed.material.nonce, &signed.material.signing_hash,
        draft.expires_at, &json!(draft), &json!(attempt)).map_err(record_error)?
    {
        return Ok(reply(read_status(&app, flow, &draft.id).await?));
    }
    if let Err(error) = chain_submit::submit_approved_bytes(&bytes, &hash).await {
        let failure = error.pool_rejection().map(|(code, reason)| registration_rejection(code, reason))
            .or_else(|| error.submitted_tx_hash().is_none().then(|| error.to_string()));
        if let Some(message) = failure {
            let receipt = Receipt::Failed { message };
            db.update_personal_registration(&draft.id, flow, &hash, &json!({"result":receipt})).map_err(record_error)?;
            return Ok(reply(receipt));
        }
    }
    Ok(reply(Receipt::Pending))
}

pub(super) async fn status(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>) -> Http<Json<Value>> {
    Ok(reply(read_status(&app, flow(&headers)?, &id).await?))
}

async fn read_status(app: &App, flow: &str, id: &str) -> Http<Receipt> {
    let (cid, nonce) = id.split_once('.').ok_or_else(missing)?;
    if Uuid::parse_str(nonce).is_err() || !genesis::cid::number::parse_cid_number_parts(cid)
        .is_ok_and(|parts| matches!(&parts.institution, b"NATP" | b"CTZN"))
    { return Err(missing()); }
    let db = records(app, cid, false)?;
    let (draft, attempt) = db.registration(id, flow).map_err(record_error)?.ok_or_else(missing)?;
    let draft: Draft = serde_json::from_value(draft).map_err(record_error)?;
    let attempt: Attempt = serde_json::from_value(attempt.ok_or_else(missing)?).map_err(record_error)?;
    if let Some(receipt) = attempt.result { return Ok(receipt); }
    let (height, anchor) = attempt.from;
    let receipt = match chain_submit::find_finalized_registration(&attempt.hash, height, anchor, attempt.cursor).await {
        Ok(FinalizedRecoveryScan::Found(finalized)) => {
            let at = FinalizedChainView::connect_at(Some(finalized.block_hash)).await.map_err(read_error)?;
            let [main, first, second] = wallet_ids(&draft.wallets)?;
            let binding = nodeon::chain_identity::read_personal_wallets_at(&at.storage(), main).await.map_err(read_error)?;
            if binding.is_some_and(|(cid, wallets)| cid == draft.cid && wallets.main == main && wallets.backups == Some([first, second])) {
                Receipt::Finalized { cid: draft.cid }
            } else {
                Receipt::Failed { message: "注册交易已执行，最终钱包绑定与请求不符".into() }
            }
        }
        Ok(FinalizedRecoveryScan::Continue { cursor_block_number, cursor_block_hash }) => {
            db.update_personal_registration(id, flow, &attempt.hash,
                &json!({"cursor":[cursor_block_number,cursor_block_hash]})).map_err(record_error)?;
            return Ok(Receipt::Pending);
        }
        Ok(FinalizedRecoveryScan::Exhausted) => {
            if attempt.cursor.is_some() {
                db.update_personal_registration(id, flow, &attempt.hash, &json!({"cursor":null})).map_err(record_error)?;
            }
            return Ok(Receipt::Pending);
        }
        Err(error) => match error.strip_prefix("registration failed: ") {
            Some(code) => Receipt::Failed { message: dispatch_failure(code).into() },
            None => return Err(read_error(error)),
        },
    };
    db.update_personal_registration(id, flow, &attempt.hash, &json!({"result":receipt})).map_err(record_error)?;
    Ok(receipt)
}

fn registration_rejection(code: i32, reason: &str) -> String {
    let message = match (code, reason) {
        (-32601, _) => "节点未开放注册交易提交接口",
        (-32602, _) => "注册交易提交参数无效",
        (1001, _) => "注册交易格式无效",
        (1002, _) => "节点无法校验注册交易",
        (1010, "Inability to pay some fees (e.g. account balance too low)") => "主钱包余额不足以支付手续费",
        (1010, "Transaction is outdated") => "主账户交易序号已过期，请重新签名",
        (1010, "Transaction will be valid in the future") | (1021, _) => "主账户交易序号超前，请重新签名",
        (1010, "Transaction has a bad signature") => "主账户签名无效",
        (1010, "Invalid signing address") => "主账户签名地址无效",
        (1010, "Transaction has an ancient birth block") => "注册交易已过期，请重新签名",
        (1010, "Transaction call is not expected") => "当前链上状态不允许注册",
        (1010, "Transaction would exhaust the block limits") => "注册交易超过区块资源限制",
        (1010, "The implicit data was unable to be calculated") => "节点无法计算交易签名上下文",
        (1010, "The transaction extension did not authorize any origin") => "主账户未通过交易授权校验",
        (1010, "A call was labelled as mandatory, but resulted in an Error.") => "注册交易的强制调用执行失败",
        (1010, "Transaction dispatch is mandatory; transactions must not be validated.") => "节点拒绝校验强制调用",
        (1011, _) => "节点无法判定注册交易是否有效",
        (1012, _) => "注册交易被节点暂时禁止",
        (1014, _) => "注册交易优先级过低",
        (1015, _) => "注册交易存在循环依赖",
        (1016, _) => "节点交易池已满",
        (1018, _) => "当前节点无法接收此注册交易",
        (1019, _) => "注册交易缺少交易标识",
        (1020, _) => "节点无法找到用于校验的区块",
        (1010, _) => {
            if let Some(number) = reason.strip_prefix("Custom error: ").and_then(|value| value.parse::<u8>().ok()) {
                if number == runtime::extrinsic::SENDER_BALANCE_ZERO {
                    return "主钱包原生币余额为 0".into();
                }
                return format!("注册交易校验未通过（错误码 {number}）");
            }
            return format!("注册交易校验未通过（RPC {code}）");
        }
        _ => return format!("节点拒绝注册交易（RPC {code}）"),
    };
    message.into()
}

fn dispatch_failure(code: &str) -> &str {
    match code {
        "Identity::CidAlreadyOccupied" => "该 CID 已被占用",
        "Identity::AccountIdAlreadyBoundToAnotherCid" => "有钱包已绑定身份，请重新核对",
        "Identity::DuplicateBindingAccount" => "三个钱包地址必须不同",
        "Identity::InvalidOccupySignature" => "副账户授权签名无效",
        "Identity::CidAuthorizationExpired" => "签名已过期，请重新签名",
        "Identity::CidAuthorizationLifetimeTooLong" => "签名期限超出链上限制",
        "Identity::InvalidCitizenCode" => "CID 身份类型无效",
        "Unknown" => "注册交易已在链上执行失败",
        _ => code,
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use codec::DecodeAll;
    use sp_core::{Pair, sr25519};

    #[test]
    fn personal_registration_reports_actual_pool_rejection() {
        for (code, reason, expected) in [
            (1010, "Custom error: 1", "主钱包原生币余额为 0"),
            (1010, "Inability to pay some fees (e.g. account balance too low)", "主钱包余额不足以支付手续费"),
            (1010, "Transaction is outdated", "主账户交易序号已过期，请重新签名"),
            (1010, "Transaction has a bad signature", "主账户签名无效"),
            (1010, "Custom error: 11", "注册交易校验未通过（错误码 11）"),
        ] {
            assert_eq!(registration_rejection(code, reason), expected);
        }
    }

    #[test]
    fn personal_registration_encodes_both_wallet_signatures_and_binds_each_receipt() {
        let pairs = [1, 2, 3].map(|seed| sr25519::Pair::from_seed(&[seed; 32]));
        let wallets = pairs.each_ref().map(|pair| pair.public().0);
        let text = wallets.map(|wallet| format!("0x{}", hex::encode(wallet)));
        let genesis = [4; 32];
        let expires_at = Utc::now().timestamp() + LIFETIME;
        let kind = Kind::Resident;
        let cid = cid_for(kind, &text[0], expires_at).unwrap();
        let mut draft = Draft { id: String::new(), kind, cid, wallets: text, expires_at };
        draft.id = ticket(genesis, "browser", &draft);
        assert_ne!(draft.id, ticket(genesis, "other-browser", &draft));
        let message = genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_OCCUPY, &consent(genesis, &draft, &wallets));
        let receipt = |slot: usize, sign: [u8; 64]| json!({
            "p":"QR_V1", "k":2, "i":qr_id(&draft.id, slot, ""), "e":expires_at,
            "b":{"u":URL_SAFE_NO_PAD.encode(wallets[slot]),"s":URL_SAFE_NO_PAD.encode(sign)}
        }).to_string();
        let first = receipt(1, pairs[1].sign(&message).0);
        let second = receipt(2, pairs[2].sign(&message).0);
        assert!(backup_signature(genesis, &draft, &wallets, 1, &second).is_err());
        assert!(backup_signature(genesis, &draft, &wallets, 1, &receipt(1, [0; 64])).is_err());
        let proofs = [backup_signature(genesis, &draft, &wallets, 1, &first).unwrap(),
            backup_signature(genesis, &draft, &wallets, 2, &second).unwrap()];
        let call = registration_call(&draft, &wallets, proofs);
        assert_eq!(&call[..2], &[10, 5]);
        let decoded = runtime::RuntimeCall::decode_all(&mut call.as_slice()).unwrap();
        assert!(matches!(decoded, runtime::RuntimeCall::Identity(_)));
        assert_eq!(decoded.encode(), call);
    }
}
