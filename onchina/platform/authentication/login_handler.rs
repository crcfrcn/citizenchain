//! 处理管理员会话检查、登出和节点机构绑定确认。 / Handle administrator session check, logout and node mechanism binding confirmation.

use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    middleware,
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;

use crate::authentication::repo;
use crate::*;

use super::guards::{admin_session, bearer_token};
use super::model::*;
use super::onchain_gate;

pub(crate) async fn require_admin_session_middleware(
    State(state): State<AppState>,
    request: Request,
    next: middleware::Next,
) -> Response {
    // 准确列出首次设置通路，不能用业务就绪门把尚未有凭证的管理员锁死。 / Accurately list the first setting path, and do not use the business readiness door to lock the administrator who does not have a certificate.
    let bootstrap = matches!(
        (request.method().as_str(), request.uri().path()),
        ("POST", "/api/admin/auth/passkey/register/begin")
            | ("POST", "/api/admin/auth/passkey/register/finish")
            | ("GET" | "HEAD", "/api/admin/auth/passkey/status")
    );
    let context = if bootstrap {
        super::guards::require_admin_session(&state, request.headers())
    } else {
        super::guards::require_admin_any(&state, request.headers())
    };
    let context = match context {
        Ok(ctx) => ctx,
        Err(resp) => return resp,
    };
    // 提交入口自己区分首次广播与只读恢复；已成功交易不受事后撤权影响。 / Submit the entrance to distinguish between the first broadcast and read-only recovery; the successful transaction is not affected by the withdrawal right.
    if request.uri().path() != "/api/admin/chain/submit" {
        if let Err(resp) = super::guards::validate_current_assignment(&state, &context).await {
            return resp;
        }
    }
    let path = request.uri().path();
    let local_write = !matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS")
        && (path.starts_with("/api/institutions/")
            && (request.method() == axum::http::Method::PATCH
                || path.contains("/docs")
                || path.contains("legal-representative/photo"))
            || path.starts_with("/api/admin/citizens/")
                && (path.ends_with("/edit") || path.contains("/documents")));
    if local_write {
        let permission = if path.starts_with("/api/admin/citizens/") {
            super::guards::validate_selected_permission(
                &state,
                &context,
                Some(entitybase::business_action::MODULE_CITIZEN_IDENTITY),
                None,
            )
            .await
        } else if matches!(context.institution_code.as_str(), "FRG" | "CREG") {
            super::guards::validate_selected_permission(
                &state,
                &context,
                Some(entitybase::business_action::MODULE_INSTITUTION_REGISTRATION),
                Some(entitybase::business_action::ACTION_REGISTER_INSTITUTION),
            )
            .await
        } else {
            super::guards::validate_selected_permission(
                &state,
                &context,
                None,
                Some(entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE),
            )
            .await
        };
        if let Err(response) = permission {
            return response;
        }
    }
    next.run(request).await
}

pub(crate) async fn admin_auth_check(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let session = match admin_session(&state, &headers) {
        Ok(session) => session,
        Err(response) => return response,
    };
    let ctx = session.context();
    if let Err(response) = super::guards::validate_current_assignment(&state, &ctx).await {
        return response;
    }
    let capabilities = session.capabilities;
    let workspace = session.workspace.clone();
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: AdminAuthOutput {
            setup_required: session.setup_required,
            ok: true,
            binding_revision: ctx.binding_revision,
            person_cid: ctx.person_cid,
            role_code: ctx.role_code,
            account_id: ctx.account_id,
            institution_cid_number: ctx.institution_cid_number,
            institution_code: ctx.institution_code,
            admin_level: ctx.admin_level,
            capabilities,
            workspace,
            family_name: ctx.family_name,
            given_name: ctx.given_name,
            scope_province_name: ctx.scope_province_name,
            scope_city_name: ctx.scope_city_name,
            scope_town_name: ctx.scope_town_name,
            cid_short_name: ctx.cid_short_name,
        },
    })
    .into_response()
}

/// 主动登出:从结构化会话表删除当前 session。 / Active logout: Delete the current session from the structured session table.
pub(crate) async fn admin_logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let token = match bearer_token(&headers) {
        Some(t) => t,
        None => return api_error(StatusCode::BAD_REQUEST, 1001, "missing token"),
    };
    if let Err(err) = repo::delete_admin_session(&state.db, token.as_str()) {
        let message = format!("delete session failed: {err}");
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
    }
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: "logged out",
    })
    .into_response()
}

pub(crate) async fn admin_auth_confirm_node_binding(
    State(state): State<AppState>,
    Json(input): Json<NodeBindingConfirmInput>,
) -> impl IntoResponse {
    let now = Utc::now();
    let (access_token, expires_at, admin) =
        match onchain_gate::confirm_node_binding_after_onchain_gate(
            &state,
            input.binding_challenge_id.as_str(),
            input.candidate_id.as_str(),
            now,
        )
        .await
        {
            Ok(v) => v,
            Err(err) => return onchain_gate::gate_error_response(err),
        };
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: AdminVerifyOutput {
            access_token,
            expires_at: expires_at.timestamp(),
            admin,
        },
    })
    .into_response()
}
