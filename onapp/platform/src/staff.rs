//! 链上应用共用的设备配对、员工会话及业务请求重投回执。

use crate::web::{App, Http, fail, invalid, same_origin, staff_manager};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use onstate::qr;
use onpsql::institution::{StaffDevice, StaffStore, WriteReceipt};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const SESSION: i64 = 900;
const CHALLENGE: i64 = 120;

const INSTITUTION: &str = "x-staff-institution";
const REQUEST: &str = "idempotency-key";

pub(crate) fn router() -> Router<App> {
    Router::new()
        .route("/devices", get(devices).post(invite))
        .route("/devices/{grant}/revoke", post(revoke))
        .route("/challenge", post(challenge))
        .route("/session", post(login))
        .route("/logout", post(logout))
        .route("/call", post(call))
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn digest(value: &[u8]) -> String {
    hex::encode(Sha256::digest(value))
}
fn random() -> String {
    Uuid::new_v4().simple().to_string()
}
fn id(value: &str) -> Http<()> {
    Uuid::parse_str(value)
        .map(|_| ())
        .map_err(|_| invalid("设备或请求编号无效".into()))
}

fn store(app: &App, cid: &str) -> Http<StaffStore> {
    app.auth
        .store
        .staff(
            cid,
            &app.auth.module_id,
            &format!("0x{}", hex::encode(app.auth.genesis)),
        )
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "机构应用或员工会话无效"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Invite {
    person_cid: String,
    user_name: String,
    can_charge: bool,
}

async fn devices(State(app): State<App>, headers: HeaderMap) -> Http<Json<Value>> {
    let access = staff_manager(&app, &headers).await?;
    let devices = store(&app, &access.cid)?.devices().map_err(invalid)?;
    Ok(Json(json!({"devices":devices})))
}

async fn invite(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Invite>,
) -> Http<Json<Value>> {
    same_origin(&app, &headers)?;
    let access = staff_manager(&app, &headers).await?;
    let cid = genesis::cid::number::validate_cid_number_format(&input.person_cid)
        .map_err(|e| invalid(e.into()))?;
    let name = input.user_name.trim();
    if !app.module.valid_employee(name) {
        return Err(invalid("员工账号无效".into()));
    }
    let device = StaffDevice {
        grant_id: random(),
        person_cid: cid,
        user_name: name.into(),
        can_charge: input.can_charge,
        paired: false,
    };
    let code = format!("{}{}", random(), random());
    let expiry = now() + 600;
    store(&app, &access.cid)?
        .invite(&device, &digest(code.as_bytes()), expiry)
        .map_err(invalid)?;
    Ok(Json(
        json!({"origin":app.auth.origin.as_ref(),"moduleId":app.auth.module_id.as_ref(),"institutionCid":access.cid,
        "grantId":device.grant_id,"inviteCode":code,"expiresAt":expiry}),
    ))
}

async fn revoke(
    State(app): State<App>,
    headers: HeaderMap,
    Path(grant): Path<String>,
) -> Http<StatusCode> {
    same_origin(&app, &headers)?;
    let access = staff_manager(&app, &headers).await?;
    id(&grant)?;
    store(&app, &access.cid)?
        .revoke(&grant, now())
        .map_err(invalid)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Start {
    institution_cid: String,
    grant_id: String,
    device_id: String,
    wallet_code: String,
    invite_code: Option<String>,
}

async fn challenge(State(app): State<App>, Json(input): Json<Start>) -> Http<Json<Value>> {
    id(&input.grant_id)?;
    id(&input.device_id)?;
    let wallet = qr::parse_account_id_code(&input.wallet_code)
        .map_err(|error| invalid(error.to_string()))?;
    let request = Uuid::new_v4().to_string();
    let start = now();
    let invite = input
        .invite_code
        .as_deref()
        .map(|value| digest(value.as_bytes()));
    let challenge = store(&app, &input.institution_cid)?
        .challenge(
            &input.grant_id,
            &input.device_id,
            invite.as_deref(),
            &wallet,
            &request,
            start,
            start + CHALLENGE,
        )
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "配对码或设备无效"))?;
    app.auth
        .staff_wallet(&challenge.person_cid, &wallet)
        .await
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "钱包与员工链上身份不符"))?;
    Ok(Json(
        json!({"requestId":request,"accountId":wallet,"expiresAt":challenge.expires}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Login {
    institution_cid: String,
    grant_id: String,
    device_id: String,
    request_id: String,
    signature: String,
    password: String,
}

async fn login(State(app): State<App>, Json(input): Json<Login>) -> Http<Json<Value>> {
    id(&input.grant_id)?;
    id(&input.device_id)?;
    id(&input.request_id)?;
    let staff = store(&app, &input.institution_cid)?;
    if !matches!(
        input.signature.strip_prefix("0x").map(str::len),
        Some(128 | 10522)
    ) {
        return Err(invalid("员工钱包签名长度无效".into()));
    }
    let (challenge, name) = staff
        .consume(&input.grant_id, &input.device_id, &input.request_id, now())
        .map_err(invalid)?
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "员工签名请求已失效"))?;
    let message = signing_message(&app.auth.origin, &app.auth.module_id, &input, &challenge);
    if !onstate::authentication::login::verify_admin_signature_bytes(
        &challenge.wallet,
        message.as_bytes(),
        &input.signature,
    ) {
        return Err(fail(StatusCode::UNAUTHORIZED, "员工钱包签名与配对请求不符"));
    }
    app.auth
        .staff_wallet(&challenge.person_cid, &challenge.wallet)
        .await
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "员工钱包任职身份已变化"))?;
    let upstream = app
        .module
        .employee(&input.institution_cid, &name, &input.password)
        .await?;
    let token = format!("{}{}", random(), random());
    let key = digest(token.as_bytes());
    let time = now();
    let expires = time + SESSION;
    if !staff
        .activate(
            &input.grant_id,
            &input.device_id,
            &challenge.wallet,
            &key,
            time,
            expires,
        )
        .map_err(invalid)?
    {
        return Err(fail(StatusCode::UNAUTHORIZED, "配对授权已失效"));
    }
    let mut sessions = app.staff.lock().await;
    sessions.retain(|_, (until, _)| *until > time);
    sessions.insert(key, (expires, upstream));
    Ok(Json(
        json!({"token":token,"expiresAt":expires,"identity":name,"modules":[app.auth.module_id.as_ref()]}),
    ))
}

// 登录挑战是普通业务授权。独立域把签名绑定到本机构、本设备和原请求。
fn signing_message(
    origin: &str,
    module: &str,
    input: &Login,
    challenge: &onpsql::institution::StaffChallenge,
) -> String {
    format!(
        "TUYUSTAFF|1|{origin}|{module}|{}|{}|{}|{}|{}|{}",
        input.institution_cid,
        input.grant_id,
        input.device_id,
        input.request_id,
        challenge.expires,
        challenge.wallet
    )
}

fn employee(app: &App, headers: &HeaderMap) -> Http<(StaffStore, StaffDevice, String)> {
    let denied = || fail(StatusCode::UNAUTHORIZED, "员工会话已失效");
    let cid = headers
        .get(INSTITUTION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(denied)?;
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(denied)?;
    let staff = store(app, cid)?;
    let key = digest(token.as_bytes());
    let device = staff
        .session(&key, now())
        .map_err(invalid)?
        .ok_or_else(denied)?;
    Ok((staff, device, key))
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> Http<StatusCode> {
    let (staff, _, key) = employee(&app, &headers)?;
    staff.sign_out(&key).map_err(invalid)?;
    app.staff.lock().await.remove(&key);
    Ok(StatusCode::NO_CONTENT)
}

async fn call(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> Http<Response> {
    let (staff, device, key) = employee(&app, &headers)?;
    let mutates = app.module.authorize(&input, device.can_charge)?;
    let upstream = app
        .staff
        .lock()
        .await
        .get(&key)
        .cloned()
        .filter(|(expires, _)| *expires > now())
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "请重新登录员工端"))?
        .1;
    let request = if mutates {
        let idempotency = headers
            .get(REQUEST)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| invalid("业务操作缺少请求号".into()))?;
        id(idempotency)?;
        let payload = serde_json::to_vec(&json!([
            input["method"],
            input["path"],
            input.get("query").cloned().unwrap_or_else(|| json!({})),
            input["body"]
        ]))
        .map_err(|_| invalid("业务参数无效".into()))?;
        match staff
            .claim(&device.grant_id, idempotency, &digest(&payload))
            .map_err(invalid)?
        {
            WriteReceipt::First => Some(idempotency),
            WriteReceipt::Pending => {
                return Err(fail(
                    StatusCode::CONFLICT,
                    "原请求状态待确认，请先查询业务记录",
                ));
            }
            WriteReceipt::Done(status, body) => return reply(status, body),
        }
    } else {
        None
    };
    let result = upstream.call(input).await?;
    if let Some(request) = request.filter(|_| result.status < 500) {
        staff
            .finish(&device.grant_id, request, result.status, &result.body)
            .map_err(invalid)?;
    }
    reply(result.status, result.body)
}

fn reply(status: u16, body: String) -> Http<Response> {
    let status = StatusCode::from_u16(status)
        .map_err(|_| fail(StatusCode::BAD_GATEWAY, "业务回执状态无效"))?;
    Ok((status, [(header::CONTENT_TYPE, "application/json")], body).into_response())
}

#[cfg(test)]
#[test]
fn staff_signature_is_bound_to_the_selected_device_and_institution() {
    use sp_core::Pair;
    let signer = sp_core::sr25519::Pair::from_seed(&[17; 32]);
    let account = format!("0x{}", hex::encode(signer.public().0));
    let mut input = Login {
        institution_cid: "institution".into(),
        grant_id: "grant".into(),
        device_id: "device".into(),
        request_id: "request".into(),
        signature: String::new(),
        password: String::new(),
    };
    let challenge = onpsql::institution::StaffChallenge {
        person_cid: "person".into(),
        wallet: account.clone(),
        expires: 1800,
    };
    let origin = "https://food.example.invalid";
    let message = signing_message(origin, "example", &input, &challenge);
    assert_eq!(
        message,
        format!(
            "TUYUSTAFF|1|https://food.example.invalid|example|institution|grant|device|request|1800|{account}"
        )
    );
    let signature = format!("0x{}", hex::encode(signer.sign(message.as_bytes()).0));
    let verify = onstate::authentication::login::verify_admin_signature_bytes;
    assert!(verify(&account, message.as_bytes(), &signature));
    input.device_id = "other-device".into();
    assert!(!verify(
        &account,
        signing_message(origin, "example", &input, &challenge).as_bytes(),
        &signature
    ));
    input.device_id = "device".into();
    input.institution_cid = "other-institution".into();
    assert!(!verify(
        &account,
        signing_message(origin, "example", &input, &challenge).as_bytes(),
        &signature
    ));
}
