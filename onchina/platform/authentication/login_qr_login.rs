//! 生成二维码登录请求，接收签名响应并提供结果轮询。 / Generate QR login requests, receive signature responses, and provide result polling.

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Duration, Utc};
use tracing::warn;
use uuid::Uuid;

use crate::authentication::repo;
use crate::crypto::pubkey::same_account_id;
use crate::*;

use super::model::*;
use super::onchain_gate;
use super::signature::{extract_domain_from_origin, verify_admin_signature};
use super::LOGIN_SIGN_REQUEST_TTL_SECONDS;

const LOGIN_QR_SYSTEM: &str = "onchina";

pub(crate) async fn admin_auth_qr_sign_request(
    State(state): State<AppState>,
    Json(input): Json<AdminQrSignRequestInput>,
) -> impl IntoResponse {
    let origin = input.origin.unwrap_or_default().trim().to_string();
    if origin.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, 1001, "origin is required");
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
    let (account_id, memberships) =
        match onchain_gate::validate_login_identity(&scanned_account_id).await {
            Ok(value) => value,
            Err(error) => return onchain_gate::gate_error_response(error),
        };

    create_login_request(
        &state.db,
        account_id,
        &memberships,
        origin,
        derived_domain,
        session_id,
    )
}

/// 链查询已完成；绑定匹配、挑战生成和入库共用一个短事务，网络不占用绑定锁。 / The chain query has been completed; binding matching, challenge generation and storage share a short transaction, and the network does not occupy the binding lock.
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
    let result = db.with_client(move |conn| {
        let mut tx = conn.transaction().map_err(|error| error.to_string())?;
        repo::lock_node_binding_conn(&mut tx)?;
        // 无绑定仅供首次绑定引导；签名回扫后仍须按最新链上状态确认候选。 / An unbound state is only for initial-binding guidance; after scanning the signed response, still confirm the candidate against the latest on-chain state.
        let now = Utc::now();
        let expires_at = now + Duration::seconds(LOGIN_SIGN_REQUEST_TTL_SECONDS);
        let challenge_id = Uuid::new_v4().to_string();
        let challenge_text = format!(
            "{}|{}|{}|{}|{}|",
            crate::qr::QR_V1,
            crate::qr::QrKind::SignResponse.code(),
            challenge_id,
            LOGIN_QR_SYSTEM,
            expires_at.timestamp()
        );
        // 账户码锁定签名账户；机构权限不接受二维码自述或前端传入。 / The account code fixes the signing account; institution authority cannot come from QR assertions or frontend input.
        let login_body = crate::qr::login_request_body(LOGIN_QR_SYSTEM, &account_id)
            .map_err(|error| format!("build targeted login request failed: {error}"))?;
        let login_qr_payload = serde_json::to_string(&crate::qr::SignRequestEnvelope::new(
            challenge_id.clone(),
            now.timestamp(),
            expires_at.timestamp(),
            login_body,
        ))
        .map_err(|error| format!("encode login qr request failed: {error}"))?;
        repo::insert_login_sign_request_conn(
            &mut tx,
            &LoginSignRequest {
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
    Json(input): Json<AdminQrCompleteInput>,
) -> impl IntoResponse {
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
    let client_session_id = input.session_id.clone();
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
        repo::cleanup_login_state_conn(conn, now)?;
        let Some(mut challenge) = repo::get_login_sign_request_conn(conn, challenge_id.as_str())?
        else {
            return Err("http:not_found:sign request not found".to_string());
        };
        if challenge.consumed {
            return Err("http:conflict:sign request already consumed".to_string());
        }
        if let Some(client_sid) = client_session_id.as_ref() {
            if challenge.session_id != client_sid.trim() {
                return Err("http:forbidden:sign request session mismatch".to_string());
            }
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
        let verify_message = crate::qr::build_signature_message(
            crate::qr::QrKind::SignResponse,
            challenge_id.as_str(),
            Some(LOGIN_QR_SYSTEM),
            Some(challenge_expire_at),
            &verify_public_key,
        );
        if !verify_admin_signature(&verify_public_key, &verify_message, signature.as_str()) {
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
        repo::update_login_sign_request_conn(conn, &challenge)?;
        Ok((session_id, verified_account_id))
    });

    let (session_id, verified_account_id) = match result {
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

    // 链上集合鉴权;未绑定节点时返回候选机构,由浏览器二次确认后再签发会话。 / On-chain collection authentication; return to the candidate institution when the node is not bound, and the session is issued after the second confirmation by the browser.
    let outcome =
        match onchain_gate::issue_session_after_onchain_gate(&state, &verified_account_id, now)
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

    // 写入 QR 轮询结果,供网页端取回 access_token。 / Write the QR poll results for the web terminal to retrieve access_token.
    let challenge_id_for_result = input.challenge_id.trim().to_string();
    let qr_result = QrLoginResultRecord {
        session_id,
        access_token: access_token.clone(),
        expires_at,
        account_id: output.account_id.clone(),
        institution_code: output.institution_code.clone(),
        created_at: now,
    };
    if let Err(err) = state.db.with_client(move |conn| {
        repo::insert_qr_login_result_conn(conn, challenge_id_for_result.as_str(), &qr_result)
    }) {
        let message = format!("persist qr login result failed: {err}");
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
    }

    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: AdminLoginCompleteOutput {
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
        repo::cleanup_login_state_conn(conn, now)?;
        let result = repo::get_qr_login_result_conn(conn, challenge_id.as_str())?;
        let challenge = repo::get_login_sign_request_conn(conn, challenge_id.as_str())?;
        Ok((result, challenge))
    });
    let (qr_result, challenge) = match result {
        Ok(v) => v,
        Err(err) => {
            let message = format!("query qr login result failed: {err}");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
        }
    };

    if let Some(result) = qr_result {
        if result.session_id != query.session_id.trim() {
            return api_error(StatusCode::FORBIDDEN, 1003, "challenge session mismatch");
        }
        let session_headers = crate::modules::session_headers(&result.access_token);
        let session = match super::guards::admin_session(&state, &session_headers) {
            Ok(session) => session,
            Err(response) => return response,
        };
        return Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AdminQrResultOutput {
                status: "SUCCESS".to_string(),
                message: "login success".to_string(),
                access_token: Some(result.access_token.clone()),
                expires_at: Some(result.expires_at.timestamp()),
                admin: Some(session.identify()),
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
            status: "PENDING".to_string(),
            message: "waiting mobile scan".to_string(),
            access_token: None,
            expires_at: None,
            admin: None,
        },
    })
    .into_response()
}
