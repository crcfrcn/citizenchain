//! 经营台只验证本机登记机构，身份、出款和后台资金签名器相互隔离。
#[cfg(test)]
#[macro_use]
#[path = "../tests/workspace.rs"]
mod tests;

pub mod operations;

use axum::{
    body::to_bytes,
    extract::Request,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use nodeon::qr;
use onpsql::Store;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use uuid::Uuid;

pub const ID: &str = "offbank";
pub const ORIGIN: &str = "https://offbank.crcfrcn.com";
const FLOW: &str = "__Host-onapp-flow";
const COOKIE: &str = "__Host-offbank-management";
const START: &str = "/api/node/auth/qr/sign-request";
const COMPLETE: &str = "/api/node/auth/qr/complete";
const LOGOUT: &str = "/api/onapp/offbank/logout";
const ROUTES: &[&str] = &[
    START,
    COMPLETE,
    LOGOUT,
    "/api/onapp/offbank/overview",
    "/api/onapp/offbank/accounts",
    "/api/onapp/offbank/entries",
    "/api/onapp/offbank/settlements",
    "/api/onapp/offbank/audit",
    "/api/onapp/offbank/quote",
    "/api/onapp/offbank/prepare",
    "/api/onapp/offbank/submit",
    "/api/onapp/offbank/result",
];

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let mut parts = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|v| v.trim().split_once('='))
        .filter_map(|(k, v)| (k == name).then_some(v));
    let first = parts.next()?;
    if parts.next().is_some() || first.len() != 32 || Uuid::parse_str(first).is_err() {
        return None;
    }
    Some(first.to_owned())
}
fn request_allowed(method: &str, path: &str, host: &str, origin: &str) -> bool {
    method == "POST"
        && ROUTES.contains(&path)
        && origin == ORIGIN
        && matches!(host, "offbank.crcfrcn.com" | "offbank.crcfrcn.com:443")
}
fn error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(json!({"code":status.as_u16(),"message":message})),
    )
        .into_response()
}
fn response(data: Value) -> Response {
    Json(json!({"code":0,"message":"ok","data":data})).into_response()
}
fn session(data: Value, token: &str, seconds: u64) -> Response {
    let mut result = response(data);
    let cookie =
        format!("{COOKIE}={token}; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age={seconds}");
    if let Ok(v) = cookie.parse() {
        result.headers_mut().insert(header::SET_COOKIE, v);
    }
    result
}
fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    value
        .get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "参数无效".into())
}
fn now_secs() -> Result<u64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|v| v.as_secs())
        .map_err(|_| "时钟无效".into())
}

fn account_code(raw: &str) -> Result<String, String> {
    qr::parse_account_id_code(raw).map_err(|_| "请扫描规范账户码".into())
}

fn challenge(wallet: &str, id: &str, expires: u64) -> Result<String, String> {
    let body = qr::login_request_body(ORIGIN, wallet).map_err(|_| "登录钱包无效")?;
    let request = qr::SignRequestEnvelope::new(
        id.into(),
        0,
        expires.try_into().map_err(|_| "无效期限")?,
        body,
    );
    serde_json::to_string(&request).map_err(|_| "登录码生成失败".into())
}

fn verify(wallet: &str, id: &str, expires: u64, now: u64, raw: &str) -> Result<(), String> {
    let signed = qr::parse_sign_response(raw).map_err(|_| "请扫描完整签名回执")?;
    let end = i64::try_from(expires).map_err(|_| "无效期限")?;
    if signed.id.as_deref() != Some(id)
        || signed.expires_at != Some(end)
        || expires <= now
        || signed.body.account_id != wallet
        || signed.body.current_account_id.is_some()
    {
        return Err("回执不匹配或已过期".into());
    }
    let message = qr::build_signature_message(
        qr::QrKind::SignResponse,
        id,
        Some(ORIGIN),
        Some(end),
        wallet,
    );
    if !nodeon::authentication::login::verify_admin_signature_bytes(
        wallet,
        message.as_bytes(),
        &signed.body.signature,
    ) {
        return Err("登录验签失败".into());
    }
    Ok(())
}

#[derive(Clone)]
pub struct Workspace {
    store: Store,
    cid: String,
    // 限制同一工作台的并发链查询，避免大量浏览器请求耗尽节点后台线程。
    slots: Arc<tokio::sync::Semaphore>,
    pending: Arc<std::sync::Mutex<std::collections::BTreeMap<String, operations::settlement::Pending>>>,
    receipts: Arc<std::sync::Mutex<std::collections::BTreeMap<String, (String, u64)>>>,
}
impl Workspace {
    pub fn new(store: Store, cid: String) -> Result<Self, String> {
        if cid.is_empty() || cid.len() > 32 {
            return Err("未绑定清算行".into());
        }
        Ok(Self {
            store,
            cid,
            slots: Arc::new(tokio::sync::Semaphore::new(16)),
            pending: Arc::default(),
            receipts: Arc::default(),
        })
    }
    pub async fn handle(&self, req: Request) -> Response {
        let mut result = self.dispatch(req).await;
        result.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("no-store"),
        );
        result
    }
    async fn dispatch(&self, req: Request) -> Response {
        let (parts, body) = req.into_parts();
        let get = |k| {
            parts
                .headers
                .get(k)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
        };
        let path = parts.uri.path();
        if parts.uri.query().is_some()
            || !request_allowed(
                parts.method.as_str(),
                path,
                get(header::HOST),
                get(header::ORIGIN),
            )
        {
            return error(StatusCode::NOT_FOUND, "无此入口");
        }
        if get(header::CONTENT_TYPE).split(';').next() != Some("application/json") {
            return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "需要 JSON 请求");
        }
        let Some(flow) = cookie(&parts.headers, FLOW) else {
            return error(StatusCode::UNAUTHORIZED, "请从本机工作台登录");
        };
        let token = cookie(&parts.headers, COOKIE);
        if !matches!(path, START | COMPLETE) && token.is_none() {
            return error(StatusCode::UNAUTHORIZED, "请重新登录");
        }
        let Ok(permit) = self.slots.clone().try_acquire_owned() else {
            return error(StatusCode::TOO_MANY_REQUESTS, "请稍后重试");
        };
        let Ok(bytes) = to_bytes(body, 65536).await else {
            return error(StatusCode::BAD_REQUEST, "请求过大");
        };
        let Ok(data) = serde_json::from_slice::<Value>(&bytes) else {
            return error(StatusCode::BAD_REQUEST, "请求格式错误");
        };
        let state = self.clone();
        let path = path.to_owned();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            state
                .execute(&path, &flow, token.as_deref(), data)
                .unwrap_or_else(|_| error(StatusCode::FORBIDDEN, "登录失效、岗位无权或本行未就绪"))
        })
        .await
        .unwrap_or_else(|_| error(StatusCode::SERVICE_UNAVAILABLE, "工作台暂时不可用"))
    }
    fn execute(
        &self,
        path: &str,
        flow: &str,
        token: Option<&str>,
        input: Value,
    ) -> Result<Response, String> {
        if !input.is_object() {
            return Err("无效参数".into());
        }
        let now = now_secs()?;
        let snapshot = operations::current(&self.cid)?;
        // 清算库及认证角色由资金服务准备，浏览器无权触发建库。
        let store = self
            .store
            .application(&self.cid, ID, snapshot.genesis.clone(), false)?;
        // 会话和挑战同时绑定当前机构、登记代次以及浏览器流程。撤销后重登不得恢复旧权限。
        let scope = format!("{}:{}:{flow}", self.cid, snapshot.registration);
        let digest =
            |secret: &str| hex::encode(Sha256::digest(format!("{scope}:{secret}").as_bytes()));
        if matches!(path, START | COMPLETE) {
            let sid = text(&input, "sessionId")?;
            if sid.len() > 80 || !sid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err("浏览器流程无效".into());
            }
            let login = format!("{scope}:{sid}");
            if path == START {
                if text(&input, "origin")? != ORIGIN
                    || input.get("candidateCid").is_some_and(|v| v != &self.cid)
                {
                    return Err("机构不符".into());
                }
                let wallet = account_code(text(&input, "identityQr")?)?;
                snapshot.actor(&self.cid, &wallet)?;
                store.initialize()?;
                let id = Uuid::new_v4().to_string();
                let end = now + 120;
                let wire = challenge(&wallet, &id, end)?;
                store.put_challenge(&id, &login, &self.cid, &wallet, now as i64, end as i64)?;
                return Ok(response(
                    json!({"candidates":[{"kind":"institution","cid":self.cid}],
                    "sessionId":sid,"challengeId":id,"loginQrPayload":wire,"expiresAt":end}),
                ));
            }
            let id = text(&input, "challengeId")?;
            let (cid, wallet, end) = store.challenge(id, &login)?;
            if cid != self.cid
                || text(&input, "candidateCid")? != cid
                || text(&input, "accountId")? != wallet
            {
                return Err("账户不符".into());
            }
            verify(
                &wallet,
                id,
                end.try_into().map_err(|_| "无效期限")?,
                now,
                text(&input, "response")?,
            )?;
            snapshot.actor(&cid, &wallet)?;
            let session_id = Uuid::new_v4().simple().to_string();
            store.redeem_challenge(
                id,
                &login,
                &digest(&session_id),
                now_secs()? as i64,
                now as i64 + 900,
            )?;
            return Ok(session(
                json!({"status":"SUCCESS","path":"/workbench"}),
                &session_id,
                900,
            ));
        }
        let hash = digest(token.ok_or("缺少会话")?);
        if path == LOGOUT {
            store.remove_session(&hash)?;
            self.pending
                .lock()
                .map_err(|_| "会话锁异常")?
                .retain(|_, p| p.owner != hash);
            return Ok(session(Value::Null, "", 0));
        }
        let (cid, wallet) = store.session_actor(&hash, now as i64)?.ok_or("会话无效")?;
        if cid != self.cid {
            return Err("机构不符".into());
        }
        let actor = match snapshot.actor(&cid, &wallet) {
            Ok(actor) => actor,
            Err(e) => {
                store.remove_session(&hash)?;
                return Err(e);
            }
        };
        // 只查本次会话实际提交的交易。请求方知道其他机构的哈希也不能据此查询。
        if path == "/api/onapp/offbank/result" {
            let transaction = text(&input, "txHash")?;
            let mut receipts = self.receipts.lock().map_err(|_| "会话锁异常")?;
            receipts.retain(|_, (_, until)| *until > now);
            if !receipts
                .get(transaction)
                .is_some_and(|(owner, _)| owner == &hash)
            {
                return Err("回执不属于本次登录".into());
            }
        }
        match operations::run(self, &snapshot, &actor, &hash, path, input) {
            Ok(value) => Ok(response(value)),
            Err(_) => Ok(error(
                StatusCode::CONFLICT,
                "操作未完成，请核对最终块、账本及签名状态",
            )),
        }
    }
}
