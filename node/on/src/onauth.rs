//! 链上应用和链上中国共用的扫码登录路由、挑战与签名响应。

use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{MethodRouter, get, post},
};
use chrono::{DateTime, Duration, Utc};
use onpsql::{db::SqlConnection, institution::authentication as database};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tracing::warn;
use uuid::Uuid;

use crate::authentication::repo;
use crate::crypto::pubkey::same_account_id;
use crate::*;

use crate::authentication::login::{
    admin_session, current_context,
    model::{AdminIdentifyOutput, NodeBindingRequiredOutput},
    onchain_gate, verify_admin_signature_bytes,
};
const LOGIN_SIGN_REQUEST_TTL_SECONDS: i64 = genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoginSignRequest {
    module: Option<String>,
    pub(crate) candidates: Vec<LoginCandidate>,
    pub(crate) challenge_id: String,
    /// 账户码确定唯一目标账户；签名请求创建后禁止再由响应方改写。 / The account code determines the sole target account; the responder must not change it after signing-request creation.
    pub(crate) account_id: String,
    pub(crate) challenge_text: String,
    pub(crate) challenge_token: String,
    pub(crate) qr_aud: String,
    pub(crate) qr_origin: String,
    pub(crate) origin: String,
    pub(crate) domain: String,
    pub(crate) session_id: String,
    pub(crate) nonce: String,
    pub(crate) issued_at: DateTime<Utc>,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) consumed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LoginCandidate {
    pub(crate) cid: String,
    pub(crate) kind: LoginKind,
    pub(crate) name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LoginKind {
    Personal,
    Institution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QrLoginResultRecord {
    #[serde(default)]
    pub(crate) personal: bool,
    pub(crate) session_id: String,
    pub(crate) access_token: String,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) account_id: String,
    pub(crate) institution_code: String,
    pub(crate) created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrSignRequestInput {
    module: Option<String>,
    /// 管理员先出示的完整 QR_V1/k=5 钱包码；后端只从中读取规范 `b.account_id`。 / The administrator first shows the complete QR_V1/k=5 wallet code; the back-end only reads the specification `b.account_id` from it.
    pub(crate) identity_qr: String,
    pub(crate) origin: Option<String>,
    pub(crate) domain: Option<String>,
    pub(crate) session_id: Option<String>,
    candidate_cid: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrSignRequestOutput {
    pub(crate) candidates: Vec<LoginCandidate>,
    pub(crate) challenge_id: String,
    pub(crate) challenge_payload: String,
    pub(crate) login_qr_payload: String,
    pub(crate) origin: String,
    pub(crate) domain: String,
    pub(crate) session_id: String,
    pub(crate) expires_at: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrCompleteInput {
    module: Option<String>,
    pub(crate) challenge_id: String,
    pub(crate) session_id: String,
    pub(crate) candidate_cid: String,
    pub(crate) account_id: String,
    pub(crate) signature: String,
    response: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrResultQuery {
    pub(crate) candidate_cid: Option<String>,
    pub(crate) challenge_id: String,
    pub(crate) session_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrResultOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) personal: Option<crate::authentication::personal::PersonalIdentity>,
    pub(crate) status: String,
    pub(crate) message: String,
    pub(crate) access_token: Option<String>,
    pub(crate) expires_at: Option<i64>,
    pub(crate) admin: Option<AdminIdentifyOutput>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminLoginCompleteOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) personal: Option<crate::authentication::personal::PersonalIdentity>,
    pub(crate) status: String,
    pub(crate) access_token: Option<String>,
    pub(crate) expires_at: Option<i64>,
    pub(crate) admin: Option<AdminIdentifyOutput>,
    pub(crate) binding: Option<NodeBindingRequiredOutput>,
}

fn extract_domain_from_origin(origin: &str) -> Option<String> {
    let url = reqwest::Url::parse(origin.trim()).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return None;
    }
    Some(url.host_str()?.to_string())
}

/// 依据链上主体类型选择工作台。无专属模块的公权机构使用 public。
pub(crate) fn subject_module(cid: &str) -> Result<onpsql::institution::Application, String> {
    use onpsql::institution::Application;
    use genesis::cid::code::*;
    let code = institution_code_from_cid_number(cid).ok_or("主体 CID 无效")?;
    let label = institution_code_text(&code).ok_or("机构类型无效")?;
    Ok(if is_person_code(&code) {
        Application::Personal
    } else if is_private_legal_code(&code) || is_unincorporated_code(&code) {
        Application::Private
    } else if crate::chain_runtime::is_tier1_registry(label) || crate::chain_runtime::is_subordinate_registry(label) {
        Application::Registry
    } else {
        match label {
            "NJD" => Application::Judicial,
            "PRS" if cid.as_bytes() == entitybase::institution::presidential_office_cid() => Application::Courtyard,
            "NRP" | "PRP" | "CLEG" | "NED" | "NSN" | "PSN" | "CEDU" | "CSLF" => Application::Legislation,
            _ => Application::Public,
        }
    })
}

/// 会话摘要覆盖完整令牌。未经数据库核验的 CID 只能作为已开库的定位提示。
pub(crate) fn token_subject(token: &str) -> Result<&str, String> {
    let (prefix, id) = token.rsplit_once('.').ok_or("缺少会话主体")?;
    Uuid::parse_str(id).map_err(|_| "无效会话")?;
    let cid = prefix.rsplit('.').next().ok_or("缺少主体")?;
    subject_module(cid)?;
    Ok(cid)
}

fn login_qr_system(audience: Option<crate::ApplicationAudience>) -> &'static str {
    audience
        .map(crate::ApplicationAudience::origin)
        .unwrap_or("onstate")
}

pub(crate) async fn admin_auth_qr_sign_request(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(input): Json<AdminQrSignRequestInput>,
) -> impl IntoResponse {
    let origin = input.origin.unwrap_or_default().trim().to_string();
    if origin.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, 1001, "origin is required");
    }
    if crate::ApplicationAudience::from_origin(&origin)
        != headers
            .get("origin")
            .and_then(|value| value.to_str().ok())
            .and_then(crate::ApplicationAudience::from_origin)
    {
        return api_error(StatusCode::FORBIDDEN, 1003, "应用登录来源不符");
    }
    let session_id = input.session_id.unwrap_or_default().trim().to_string();
    if session_id.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, 1001, "session_id is required");
    }
    let derived_domain = extract_domain_from_origin(&origin)
        .or_else(|| input.domain.clone())
        .unwrap_or_default();
    if derived_domain.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, 1001, "domain is required");
    }
    // 登录第 1 步只收钱包码：管理员私钥保管在离线的 CitizenWallet，钱包码由它自己 / Log in Step 1 Only receive the wallet code: the administrator's private key is kept in the offline CitizenWallet, and the wallet code is by itself.
    // 就能出示。二维码不携带 CID 与昵称——后端从链上管理员名册读取身份字段，并在 / You can show it. The QR code does not carry CID and nickname - the back-end reads the identity field from the on-chain administrator roster, and in
    // 同一个 finalized 区块按分层规则解析当前可签名账户，禁止信任二维码自述身份。 / Resolve currently authorized signing accounts using the layered rules at one finalized block; do not trust identities asserted by QR data.
    let scanned_account_id = match crate::qr::parse_account_id_code(&input.identity_qr) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("identity_qr must be a complete QR_V1 account_id_code: {error}");
            return api_error(StatusCode::BAD_REQUEST, 1001, &message);
        }
    };
    let binding = match crate::authentication::personal::verify_wallet(&scanned_account_id).await {
        Ok(binding) => binding,
        Err(response) => return response,
    };
    let mut memberships = Vec::new();
    if crate::ApplicationAudience::from_origin(&origin)
        != Some(crate::ApplicationAudience::Personal)
    {
        memberships = match binding.memberships(&state.db, input.module.as_deref()).await {
            Ok(memberships) => memberships,
            Err(error) => {
                return onchain_gate::gate_error_response(
                    onchain_gate::GateError::Membership(error),
                );
            }
        };
    }
    // 先用最终块确定候选，再为实际选择的主体创建挑战。不得用任意浏览器 CID 建库。
    let audience = crate::ApplicationAudience::from_origin(&origin);
    if audience.is_some() && input.module.is_some() {
        return api_error(StatusCode::FORBIDDEN, 1003, "登录模块与来源不符");
    }
    memberships.retain(|m| m.matches_login_audience(audience)
        && m.permits_module(&state.modules, input.module.as_deref()));
    let mut choices = std::collections::BTreeMap::new();
    if audience == Some(crate::ApplicationAudience::Personal) {
        choices.insert(binding.identity.cid.clone(), "个人".to_owned());
    } else {
        choices.extend(memberships.iter().map(|m| (m.cid_number.clone(), m.short_name.clone())));
    }
    let cid = match input.candidate_cid {
        Some(cid) if choices.contains_key(&cid) => cid,
        Some(_) => return api_error(StatusCode::FORBIDDEN, 1003, "身份已变化"),
        None if choices.len() > 1 => {
            let candidates = choices.into_iter().map(|(cid, name)| LoginCandidate {
                cid, kind: LoginKind::Institution, name: Some(name),
            }).collect::<Vec<_>>();
            return Json(ApiResponse { code: 0, message: "ok".into(), data: json!({"candidates": candidates}) }).into_response();
        }
        None => match choices.into_keys().next() {
            Some(cid) => cid,
            None => return onchain_gate::gate_error_response(onchain_gate::GateError::NoAssignment),
        }
    };
    memberships.retain(|m| m.cid_number == cid);
    state.db.institution(&cid, async {
        build_login_request(&state.db, binding.identity.wallet, origin, derived_domain,
            session_id, Some(binding.identity.cid), &memberships, input.module)
    }).await.unwrap_or_else(|_| api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "主体数据库不可用"))
}

/// 链查询已完成；绑定匹配、挑战生成和入库共用一个短事务，网络不占用绑定锁。 / The chain query has been completed; binding matching, challenge generation and storage share a short transaction, and the network does not occupy the binding lock.
#[cfg(test)]
pub(crate) fn create_login_request(
    db: &Db,
    account_id: String,
    memberships: &[crate::chain_runtime::ActiveMembership],
    origin: String,
    domain: String,
    session_id: String,
) -> Response {
    if memberships.is_empty() {
        return onchain_gate::gate_error_response(onchain_gate::GateError::NoAssignment);
    }
    build_login_request(
        db,
        account_id,
        origin,
        domain,
        session_id,
        None,
        memberships,
        None,
    )
}

fn build_login_request(
    db: &Db,
    account_id: String,
    origin: String,
    domain: String,
    session_id: String,
    person_cid: Option<String>,
    memberships: &[crate::chain_runtime::ActiveMembership],
    module: Option<String>,
) -> Response {
    let result = db.with_client(move |conn| {
        use std::collections::BTreeMap;
        let mut institutions = BTreeMap::new();
        let audience = crate::ApplicationAudience::from_origin(&origin);
        let personal_application = audience == Some(crate::ApplicationAudience::Personal);
        for membership in memberships {
            if !membership.matches_login_audience(audience) {
                continue;
            }
            if let std::collections::btree_map::Entry::Vacant(entry) =
                institutions.entry(membership.cid_number.clone())
            {
                let candidate = onchain_gate::candidate_from_membership_conn(conn, membership)?;
                entry.insert(LoginCandidate {
                    cid: membership.cid_number.clone(),
                    kind: LoginKind::Institution,
                    name: candidate.short_name.or(candidate.full_name),
                });
            }
        }
        let candidates: Vec<_> = person_cid
            .filter(|_| personal_application)
            .into_iter()
            .map(|cid| LoginCandidate {
                cid,
                kind: LoginKind::Personal,
                name: None,
            })
            .chain(institutions.into_values())
            .collect();
        if candidates.is_empty() {
            return Ok(None);
        }
        let mut tx = conn.begin().map_err(|error| error.to_string())?;
        if candidates
            .iter()
            .any(|candidate| candidate.kind == LoginKind::Institution)
        {
            repo::lock_node_binding_conn(&mut tx)?;
        }
        // 无绑定仅供首次绑定引导；签名回扫后仍须按最新链上状态确认候选。 / An unbound state is only for initial-binding guidance; after scanning the signed response, still confirm the candidate against the latest on-chain state.
        let now = Utc::now();
        let expires_at = now + Duration::seconds(LOGIN_SIGN_REQUEST_TTL_SECONDS);
        let system = login_qr_system(audience);
        let (challenge_id, login_qr_payload) =
            new_login_challenge(system, &account_id, now.timestamp(), expires_at.timestamp())?;
        let challenge_text = format!(
            "{}|{}|{}|{}|{}|",
            crate::qr::QR_V1,
            crate::qr::QrKind::SignResponse.code(),
            challenge_id,
            system,
            expires_at.timestamp()
        );
        // 账户码锁定签名账户；机构权限不接受二维码自述或前端传入。 / The account code fixes the signing account; institution authority cannot come from QR assertions or frontend input.
        database::insert_login_sign_request_conn(
            &mut tx,
            &LoginSignRequest {
                module,
                candidates: candidates.clone(),
                challenge_id: challenge_id.clone(),
                account_id,
                challenge_text: challenge_text.clone(),
                challenge_token: String::new(),
                qr_aud: String::new(),
                qr_origin: String::new(),
                origin: origin.clone(),
                domain: domain.clone(),
                session_id: session_id.clone(),
                nonce: String::new(),
                issued_at: now,
                expires_at,
                consumed: false,
            },
        )?;
        let output = AdminQrSignRequestOutput {
            candidates,
            challenge_id,
            challenge_payload: challenge_text,
            login_qr_payload,
            origin,
            domain,
            session_id,
            expires_at: expires_at.timestamp(),
        };
        tx.commit().map_err(|error| error.to_string())?;
        Ok(Some(output))
    });
    match result {
        Ok(Some(data)) => Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data,
        })
        .into_response(),
        Ok(None) => onchain_gate::gate_error_response(onchain_gate::GateError::NoAssignment),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            5001,
            &format!("insert qr sign request failed: {error}"),
        ),
    }
}

pub(crate) async fn admin_auth_qr_complete(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(input): Json<AdminQrCompleteInput>,
) -> impl IntoResponse {
    let cid = input.candidate_cid.clone();
    if !state.db.store.is_routed() {
        return scoped_complete(State(state), headers, Json(input)).await.into_response();
    }
    let db = state.db.clone();
    let Ok(module) = subject_module(&cid) else { return api_error(StatusCode::FORBIDDEN, 1003, "无效登录主体"); };
    if db.store.existing(&cid, module).is_err() { return api_error(StatusCode::FORBIDDEN, 1003, "未开通登录主体"); }
    db.institution(&cid, async {
        scoped_complete(State(state), headers, Json(input)).await.into_response()
    }).await.unwrap_or_else(|_| api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "主体数据库不可用"))
}

async fn scoped_complete(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(input): Json<AdminQrCompleteInput>,
) -> impl IntoResponse {
    if input.response.is_some() {
        return api_error(StatusCode::BAD_REQUEST, 1001, "当前入口使用标准签名字段");
    }
    if input.challenge_id.trim().is_empty()
        || input.account_id.trim().is_empty()
        || input.signature.trim().is_empty()
    {
        return api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "challenge_id, account_id, signature are required",
        );
    }

    let now = Utc::now();
    let challenge_id = input.challenge_id.trim().to_string();
    let client_session_id = input.session_id.trim();
    let selected = input.candidate_cid.trim();
    let requested = input.module.clone();
    let Some(account_id) = crate::crypto::pubkey::normalize_account_id(input.account_id.as_str())
    else {
        return api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "account_id must be lowercase 0x plus 64 hexadecimal characters",
        );
    };
    let signature = input.signature.trim().to_string();
    let result = state.db.with_client(move |conn| {
        database::cleanup_login_state_conn(conn, now)?;
        let Some(mut challenge) =
            database::get_login_sign_request_conn::<LoginSignRequest>(conn, challenge_id.as_str())?
        else {
            return Err("http:not_found:sign request not found".to_string());
        };
        if challenge.consumed {
            return Err("http:conflict:sign request already consumed".to_string());
        }
        let audience = crate::ApplicationAudience::from_origin(&challenge.origin);
        if audience
            != headers
                .get("origin")
                .and_then(|value| value.to_str().ok())
                .and_then(crate::ApplicationAudience::from_origin)
        {
            return Err("http:forbidden:sign request session mismatch".into());
        }
        if challenge.session_id != client_session_id || challenge.module != requested {
            return Err("http:forbidden:sign request session mismatch".to_string());
        }
        let kind = challenge
            .candidates
            .iter()
            .find(|candidate| candidate.cid == selected)
            .ok_or("http:forbidden:login candidate mismatch")?
            .kind;
        if (kind == LoginKind::Personal) != (audience == Some(crate::ApplicationAudience::Personal))
        {
            return Err("http:forbidden:login candidate mismatch".into());
        }
        if now > challenge.expires_at {
            return Err("http:gone:sign request expired".to_string());
        }
        let session_id = challenge.session_id.clone();
        let challenge_expire_at = challenge.expires_at.timestamp();
        let verify_public_key = account_id.clone();
        if !same_account_id(challenge.account_id.as_str(), verify_public_key.as_str()) {
            return Err("http:forbidden:account_id must match targeted account_id".to_string());
        }
        // 重建完整签名原文,与 CitizenWallet 端 k=2 登录签名响应规则一致。 / Reconstruct the complete signed text, matching CitizenWallet's k=2 login-signature response rules.
        if !verify_login_signature(
            &verify_public_key,
            &challenge_id,
            login_qr_system(audience),
            challenge_expire_at,
            &signature,
        ) {
            warn!(
                request = %challenge_id,
                account_id = %challenge.account_id,
                "qr login signature verify failed"
            );
            return Err("http:unprocessable:login signature verify failed".to_string());
        }
        // 响应只证明持有目标账户私钥，禁止用响应字段改写挑战绑定账户。 / The response proves possession of the target account's private key only; response fields must not change the account bound to the challenge.
        challenge.consumed = true;
        let verified_account_id = challenge.account_id.clone();
        if !database::consume_login_sign_request_conn(conn, &challenge.challenge_id, &challenge)? {
            return Err("http:conflict:sign request already consumed".to_string());
        }
        let private_application = audience == Some(crate::ApplicationAudience::Private);
        Ok((session_id, verified_account_id, kind, private_application))
    });

    let (session_id, verified_account_id, kind, private_application) = match result {
        Ok(v) => v,
        Err(err) if err == "http:not_found:sign request not found" => {
            return api_error(StatusCode::NOT_FOUND, 1004, "sign request not found");
        }
        Err(err) if err == "http:conflict:sign request already consumed" => {
            return api_error(StatusCode::CONFLICT, 1007, "sign request already consumed");
        }
        Err(err) if err == "http:forbidden:sign request session mismatch" => {
            return api_error(StatusCode::FORBIDDEN, 1003, "sign request session mismatch");
        }
        Err(err) if err == "http:forbidden:login candidate mismatch" => {
            return api_error(StatusCode::FORBIDDEN, 1003, "login candidate mismatch");
        }
        Err(err) if err == "http:gone:sign request expired" => {
            return api_error(StatusCode::GONE, 1007, "sign request expired");
        }
        Err(err) if err == "http:forbidden:account_id must match targeted account_id" => {
            return api_error(
                StatusCode::FORBIDDEN,
                1003,
                "account_id must match targeted account_id",
            );
        }
        Err(err) if err == "http:unprocessable:login signature verify failed" => {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                2004,
                "login signature verify failed",
            );
        }
        Err(err) => {
            let message = format!("complete qr login failed: {err}");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
        }
    };

    if kind == LoginKind::Personal {
        let binding =
            match crate::authentication::personal::verify_wallet(&verified_account_id).await {
                Ok(binding) => binding,
                Err(response) => return response,
            };
        if binding.identity.cid != selected {
            return api_error(StatusCode::UNAUTHORIZED, 2002, "personal CID changed");
        }
        let identity = binding.identity.clone();
        let (access_token, expires_at) = match crate::authentication::personal::issue(
            &state.db,
            binding,
            now,
            input.challenge_id.trim(),
            session_id,
        ) {
            Ok(session) => session,
            Err(response) => return response,
        };
        return Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AdminLoginCompleteOutput {
                status: "SUCCESS".to_string(),
                access_token: Some(access_token),
                expires_at: Some(expires_at),
                admin: None,
                binding: None,
                personal: Some(identity),
            },
        })
        .into_response();
    }

    // 链上集合鉴权;未绑定节点时返回候选机构,由浏览器二次确认后再签发会话。 / On-chain collection authentication; return to the candidate institution when the node is not bound, and the session is issued after the second confirmation by the browser.
    let outcome = match onchain_gate::issue_session_after_onchain_gate(
        &state,
        &verified_account_id,
        selected,
        now,
        private_application,
        input.module.as_deref(),
    )
    .await
    {
        Ok(v) => v,
        Err(err) => return onchain_gate::gate_error_response(err),
    };
    let (access_token, expires_at, output) = match outcome {
        onchain_gate::GateOutcome::Session {
            access_token,
            expires_at,
            admin,
        } => (access_token, expires_at, *admin),
        onchain_gate::GateOutcome::BindingRequired(binding) => {
            return Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: AdminLoginCompleteOutput {
                    personal: None,
                    status: "BINDING_REQUIRED".to_string(),
                    access_token: None,
                    expires_at: None,
                    admin: None,
                    binding: Some(binding),
                },
            })
            .into_response();
        }
    };

    // 保存回扫完成结果，供同一个浏览器会话读取。
    let challenge_id_for_result = input.challenge_id.trim().to_string();
    let qr_result = QrLoginResultRecord {
        personal: false,
        session_id,
        access_token: access_token.clone(),
        expires_at,
        account_id: output.account_id.clone(),
        institution_code: output.institution_code.clone(),
        created_at: now,
    };
    if let Err(err) = state.db.with_client(move |conn| {
        database::insert_qr_login_result_conn(conn, challenge_id_for_result.as_str(), &qr_result)
    }) {
        let message = format!("persist qr login result failed: {err}");
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
    }

    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: AdminLoginCompleteOutput {
            personal: None,
            status: "SUCCESS".to_string(),
            access_token: Some(access_token),
            expires_at: Some(expires_at.timestamp()),
            admin: Some(output),
            binding: None,
        },
    })
    .into_response()
}

pub(crate) async fn admin_auth_qr_result(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AdminQrResultQuery>,
) -> impl IntoResponse {
    let cid = query.candidate_cid.clone().unwrap_or_default();
    if !state.db.store.is_routed() {
        return scoped_result(State(state), headers, Query(query)).await.into_response();
    }
    let db = state.db.clone();
    let Ok(module) = subject_module(&cid) else { return api_error(StatusCode::FORBIDDEN, 1003, "无效登录主体"); };
    if db.store.existing(&cid, module).is_err() { return api_error(StatusCode::FORBIDDEN, 1003, "未开通登录主体"); }
    db.institution(&cid, async {
        scoped_result(State(state), headers, Query(query)).await.into_response()
    }).await.unwrap_or_else(|_| api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "主体数据库不可用"))
}

async fn scoped_result(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AdminQrResultQuery>,
) -> impl IntoResponse {
    if query.challenge_id.trim().is_empty() || query.session_id.trim().is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "challenge_id and session_id are required",
        );
    }

    let now = Utc::now();
    let challenge_id = query.challenge_id.trim().to_string();
    let session_id = query.session_id.trim().to_string();
    let result = state.db.with_client(move |conn| {
        database::cleanup_login_state_conn(conn, now)?;
        let result =
            database::get_qr_login_result_conn::<QrLoginResultRecord>(conn, challenge_id.as_str())?;
        let challenge =
            database::get_login_sign_request_conn::<LoginSignRequest>(conn, challenge_id.as_str())?;
        Ok((result, challenge))
    });
    let (qr_result, challenge) = match result {
        Ok(v) => v,
        Err(err) => {
            let message = format!("query qr login result failed: {err}");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
        }
    };

    if challenge.as_ref().is_some_and(|value| {
        crate::ApplicationAudience::from_origin(&value.origin)
            != headers
                .get("origin")
                .and_then(|header| header.to_str().ok())
                .and_then(crate::ApplicationAudience::from_origin)
    }) {
        return api_error(StatusCode::FORBIDDEN, 1003, "应用登录来源不符");
    }
    if let Some(result) = qr_result {
        if result.session_id != query.session_id.trim()
            || crate::ApplicationAudience::from_token(&result.access_token)
                != headers
                    .get("origin")
                    .and_then(|header| header.to_str().ok())
                    .and_then(crate::ApplicationAudience::from_origin)
        {
            return api_error(StatusCode::FORBIDDEN, 1003, "challenge session mismatch");
        }
        let session_headers = crate::modules::session_headers(&result.access_token);
        if result.personal {
            let identity =
                match crate::authentication::personal::require_personal(&state, &session_headers)
                    .await
                {
                    Ok(identity) => identity,
                    Err(response) => return response,
                };
            return Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: AdminQrResultOutput {
                    status: "SUCCESS".to_string(),
                    message: "login success".to_string(),
                    access_token: Some(result.access_token),
                    expires_at: Some(result.expires_at.timestamp()),
                    admin: None,
                    personal: Some(identity),
                },
            })
            .into_response();
        }
        let session = match admin_session(&state, &session_headers) {
            Ok(session) => session,
            Err(response) => return response,
        };
        let cid = session.institution_cid_number.clone();
        let ctx = match state.db.institution(&cid, current_context(&state, &session.context())).await {
            Ok(Ok(ctx)) => ctx,
            Ok(Err(response)) => return response,
            Err(error) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, &error),
        };
        return Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AdminQrResultOutput {
                personal: None,
                status: "SUCCESS".to_string(),
                message: "login success".to_string(),
                access_token: Some(result.access_token.clone()),
                expires_at: Some(result.expires_at.timestamp()),
                admin: Some(session.identify(&ctx)),
            },
        })
        .into_response();
    }

    let Some(challenge) = challenge else {
        return api_error(StatusCode::NOT_FOUND, 1004, "challenge not found");
    };
    if challenge.session_id != session_id {
        return api_error(StatusCode::FORBIDDEN, 1003, "challenge session mismatch");
    }
    if now > challenge.expires_at {
        return Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AdminQrResultOutput {
                personal: None,
                status: "EXPIRED".to_string(),
                message: "challenge expired".to_string(),
                access_token: None,
                expires_at: None,
                admin: None,
            },
        })
        .into_response();
    }

    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: AdminQrResultOutput {
            personal: None,
            status: "PENDING".to_string(),
            message: "waiting mobile scan".to_string(),
            access_token: None,
            expires_at: None,
            admin: None,
        },
    })
    .into_response()
}

const SIGN_REQUEST: &str = "/api/admin/auth/qr/sign-request";
const COMPLETE: &str = "/api/admin/auth/qr/complete";
const RESULT: &str = "/api/admin/auth/qr/result";

fn login_routes<S: Clone + Send + Sync + 'static>(
    start: MethodRouter<S>,
    complete: MethodRouter<S>,
    result: MethodRouter<S>,
) -> [(&'static str, &'static [&'static str], MethodRouter<S>); 3] {
    [
        (SIGN_REQUEST, &["POST"], start),
        (COMPLETE, &["POST"], complete),
        (RESULT, &["GET"], result),
    ]
}

/// 宿主白名单与扫码登录路由使用同一组路径。
pub fn allows(method: &str, path: &str) -> bool {
    matches!(
        (method, path),
        ("POST", SIGN_REQUEST | COMPLETE) | ("GET", RESULT)
    )
}

pub(crate) fn platform_routes() -> impl Iterator<Item = crate::modules::model::ModuleRoute> {
    login_routes(
        post(admin_auth_qr_sign_request),
        post(admin_auth_qr_complete),
        get(admin_auth_qr_result),
    )
    .into_iter()
    .map(|(path, methods, handler)| {
        crate::modules::model::ModuleRoute::new("auth", path, methods, handler)
    })
}

fn new_login_challenge(
    system: &str,
    wallet: &str,
    issued: i64,
    expires: i64,
) -> Result<(String, String), String> {
    let id = Uuid::new_v4().to_string();
    let body = crate::qr::login_request_body(system, wallet).map_err(|error| error.to_string())?;
    let wire = serde_json::to_string(&crate::qr::SignRequestEnvelope::new(
        id.clone(),
        issued,
        expires,
        body,
    ))
    .map_err(|error| error.to_string())?;
    Ok((id, wire))
}

fn verify_login_signature(
    wallet: &str,
    id: &str,
    system: &str,
    expires: i64,
    signature: &str,
) -> bool {
    let message = crate::qr::build_signature_message(
        crate::qr::QrKind::SignResponse,
        id,
        Some(system),
        Some(expires),
        wallet,
    );
    verify_admin_signature_bytes(wallet, message.as_bytes(), signature)
}

const MERCHANT_LOGIN_SECONDS: i64 = 120;
const MERCHANT_SESSION_SECONDS: i64 = 900;
/// 浏览器在指定模块的登录页领取的流程 Cookie。
pub const FLOW_COOKIE: &str = "__Host-onapp-flow";
/// 经营模块原有主机会话 Cookie。
pub const SESSION_COOKIE: &str = "__Host-onapp-session";

/// 工作台地址、已登记域名和机构库范围由经营模块宿主交付。
#[derive(Clone)]
pub struct MerchantLogin {
    pub store: onpsql::Store,
    pub genesis: [u8; 32],
    pub module: Arc<str>,
    pub origin: Arc<str>,
    pub workbench: &'static str,
}

impl MerchantLogin {
    /// 挂载节点登录路由，其他请求由宿主自己的路由处理。
    pub fn routes<S: Clone + Send + Sync + 'static>(self) -> Router<S> {
        login_routes(
            post(merchant_start),
            post(merchant_complete),
            get(merchant_result),
        )
        .into_iter()
        .fold(Router::new(), |router, (path, _, handler)| {
            router.route(path, handler)
        })
        .with_state(self)
    }

    fn persistence(&self, cid: &str, create: bool) -> Result<onpsql::institution::ApplicationStore<'_>, Response> {
        self.store
            .application(cid, &self.module, format!("0x{}", hex::encode(self.genesis)), create).map_err(merchant_error)
    }

    fn flow(&self, headers: &HeaderMap, session: &str, method: Method) -> Result<String, Response> {
        let origin = headers
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok());
        if (method == Method::POST || origin.is_some()) && origin != Some(self.origin.as_ref()) {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "请求来源不是当前模块",
            ));
        }
        let flow = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|line| line.split(';'))
            .filter_map(|part| part.trim().split_once('='))
            .find_map(|(name, value)| (name == FLOW_COOKIE).then_some(value));
        let flow = flow
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "请从当前模块登录页发起登录"))?;
        if session.is_empty()
            || session.len() > 80
            || !session
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "登录会话标识无效"));
        }
        Ok(format!("{flow}:{session}"))
    }

    async fn require_manager(&self, cid: &str, wallet: &str) -> Result<(), Response> {
        let head = crate::chain_runtime::FinalizedChainView::connect()
            .await
            .map_err(merchant_error)?;
        if head.genesis() != self.genesis {
            return Err(merchant_error("节点创世链已改变"));
        }
        if !crate::institutions::application_manager(cid, wallet, &head)
            .await
            .map_err(merchant_error)?
        {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "该钱包没有所选机构的现行主机管理岗位",
            ));
        }
        Ok(())
    }
}

fn merchant_error(error: impl ToString) -> Response {
    api_error(StatusCode::BAD_REQUEST, 1001, &error.to_string())
}

async fn merchant_start(
    State(auth): State<MerchantLogin>,
    headers: HeaderMap,
    Json(input): Json<AdminQrSignRequestInput>,
) -> Result<Response, Response> {
    let session = input
        .session_id
        .as_deref()
        .ok_or_else(|| merchant_error("缺少登录会话标识"))?;
    let flow = auth.flow(&headers, session, Method::POST)?;
    if input.origin.as_deref() != Some(auth.origin.as_ref()) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "请求来源不是当前模块",
        ));
    }
    let wallet = crate::qr::parse_account_id_code(&input.identity_qr).map_err(merchant_error)?;
    let verified = crate::authentication::personal::verify_wallet(&wallet).await?;
    if input.module.is_some() {return Err(merchant_error("经营入口不接受其他目标模块"));}
    let names = verified.merchant_institutions(auth.genesis).await.map_err(merchant_error)?;
    let institutions = names.keys().cloned().collect::<Vec<_>>();
    let candidates: Vec<_> = institutions.iter().map(|cid| LoginCandidate {
        cid: cid.clone(), kind: LoginKind::Institution, name: names.get(cid).cloned(),
    }).collect();
    let cid = match select_merchant_institution(&institutions, input.candidate_cid.as_deref())? {
        Some(cid) => cid,
        None => return Ok(Json(ApiResponse {
            code: 0, message: "ok".into(), data: json!({ "candidates": candidates }),
        }).into_response()),
    };
    let now = Utc::now().timestamp();
    let expires = now + MERCHANT_LOGIN_SECONDS;
    let (id, wire) =
        new_login_challenge(&auth.origin, &wallet, now, expires).map_err(merchant_error)?;
    auth.persistence(cid, true)?
        .put_challenge(&id, &flow, cid, &wallet, now, expires)
        .map_err(merchant_error)?;
    Ok(Json(ApiResponse {
        code: 0,
        message: "ok".into(),
        data: json!({
            "candidates": [{"cid": cid, "kind": "institution", "name": names.get(cid)}],
            "challengeId": id, "sessionId": input.session_id,
            "loginQrPayload": wire, "expiresAt": expires,
        }),
    })
    .into_response())
}

fn select_merchant_institution<'a>(
    eligible: &'a [String], selected: Option<&str>,
) -> Result<Option<&'a str>, Response> {
    match (selected, eligible) {
        (None, []) => {},
        (None, [only]) => return Ok(Some(only)),
        (None, _) => return Ok(None),
        (Some(selected), _) => {
            if let Some(cid) = eligible.iter().find(|cid| cid.as_str() == selected) {
                return Ok(Some(cid));
            }
        }
    }
    Err(api_error(StatusCode::FORBIDDEN, 1003, "该钱包没有所选机构的现行主机管理岗位"))
}

async fn merchant_complete(
    State(auth): State<MerchantLogin>,
    headers: HeaderMap,
    Json(input): Json<AdminQrCompleteInput>,
) -> Result<Response, Response> {
    let flow = auth.flow(&headers, &input.session_id, Method::POST)?;
    Uuid::parse_str(&input.challenge_id).map_err(merchant_error)?;
    let (cid, wallet, expires) = auth
        .persistence(&input.candidate_cid, false)?
        .challenge(&input.challenge_id, &flow)
        .map_err(merchant_error)?;
    let raw = input
        .response
        .as_deref()
        .ok_or_else(|| merchant_error("缺少完整签名响应"))?;
    let response = crate::qr::parse_sign_response(raw).map_err(merchant_error)?;
    let now = Utc::now().timestamp();
    if input.module.is_some() || input.candidate_cid != cid
        || input.account_id != wallet
        || response.id.as_deref() != Some(input.challenge_id.as_str())
        || response.expires_at != Some(expires)
        || expires <= now
        || response.body.account_id != wallet
    {
        return Err(merchant_error("登录签名与请求不匹配或已过期"));
    }
    if !verify_login_signature(
        &wallet,
        &input.challenge_id,
        &auth.origin,
        expires,
        &response.body.signature,
    ) {
        return Err(api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            2004,
            "登录签名无效",
        ));
    }
    auth.require_manager(&cid, &wallet).await?;
    let token = format!("{cid}.{}", Uuid::new_v4().simple());
    let digest = hex::encode(Sha256::digest(token.as_bytes()));
    auth.persistence(&cid, false)?
        .redeem_challenge(
            &input.challenge_id,
            &flow,
            &digest,
            Utc::now().timestamp(),
            now + MERCHANT_SESSION_SECONDS,
        )
        .map_err(merchant_error)?;
    let cookie = format!(
        "{SESSION_COOKIE}={token}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={MERCHANT_SESSION_SECONDS}"
    );
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data: json!({"status":"SUCCESS","path":auth.workbench}),
        }),
    )
        .into_response())
}

async fn merchant_result(
    State(auth): State<MerchantLogin>,
    headers: HeaderMap,
    Query(query): Query<AdminQrResultQuery>,
) -> Result<Response, Response> {
    let flow = auth.flow(&headers, &query.session_id, Method::GET)?;
    Uuid::parse_str(&query.challenge_id).map_err(merchant_error)?;
    let (_, _, expires) = auth
        .persistence(query.candidate_cid.as_deref().ok_or_else(|| merchant_error("缺少登录主体"))?, false)?
        .challenge(&query.challenge_id, &flow)
        .map_err(|_| api_error(StatusCode::NOT_FOUND, 1004, "登录请求不存在"))?;
    let status = if expires <= Utc::now().timestamp() {
        "EXPIRED"
    } else {
        "PENDING"
    };
    Ok(Json(ApiResponse {
        code: 0,
        message: "ok".into(),
        data: json!({"status":status}),
    })
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merchant_choice_uses_only_current_chain_candidates() {
        let candidates = vec!["first".to_owned(), "second".to_owned()];
        assert!(select_merchant_institution(&[], None).is_err());
        assert_eq!(select_merchant_institution(&candidates[..1], None).unwrap(), Some("first"));
        assert_eq!(select_merchant_institution(&candidates, None).unwrap(), None);
        assert_eq!(select_merchant_institution(&candidates, Some("second")).unwrap(), Some("second"));
        assert!(select_merchant_institution(&candidates[..1], Some("second")).is_err());
    }

    #[test]
    fn merchant_challenge_scope_binds_origin_and_browser_flow() {
        let auth = MerchantLogin {
            store: onpsql::Store::empty(),
            genesis: [3; 32],
            module: Arc::from("tuyufood"),
            origin: Arc::from("https://food.example.invalid"),
            workbench: "/workbench",
        };
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ORIGIN,
            "https://food.example.invalid".parse().unwrap(),
        );
        headers.insert(
            header::COOKIE,
            "__Host-onapp-flow=89152f38-4037-4c64-8752-bd11b95ffbc6"
                .parse()
                .unwrap(),
        );
        let first = auth.flow(&headers, "session-1", Method::POST).unwrap();
        assert_eq!(first, "89152f38-4037-4c64-8752-bd11b95ffbc6:session-1");
        assert_ne!(
            first,
            auth.flow(&headers, "session-2", Method::POST).unwrap()
        );
        headers.insert(
            header::ORIGIN,
            "https://foreign.example.invalid".parse().unwrap(),
        );
        assert!(auth.flow(&headers, "session-1", Method::POST).is_err());
        assert!(auth.flow(&headers, "session-1", Method::GET).is_err());
    }
}
