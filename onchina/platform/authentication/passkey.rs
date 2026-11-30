//! 执行WebAuthn注册与断言流程，签发一次性管理员授权令牌。 / Perform the WebAuthn registration and assertions process and issue a one-time administrator authorization token.

#![allow(clippy::result_large_err)]

#[path = "passkey_store.rs"]
mod store;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use webauthn_rs::prelude::{
    PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential,
    Url, Webauthn, WebauthnBuilder,
};

use crate::authentication::login::{
    admin_session, bearer_token, require_admin_any, require_admin_session,
};
use crate::response::ApiResponse;
use crate::{api_error, AppState};

const CEREMONY_TTL_SECONDS: i64 = 300;
const ASSERTION_TTL_SECONDS: i64 = 120;

/// X-Passkey-Assertion 头:携一次性断言令牌,Passkey / PasskeyColdSign 档提交时消费。 / X-Passkey-Assertion header: carry a one-time assertions token, Passkey / PasskeyColdSign file is consumed when submitted.
pub(crate) const PASSKEY_ASSERTION_HEADER: &str = "x-passkey-assertion";

/// 人员Passkey user handle命名空间，绑定人员CID、账户和identity真实版本。 / Personnel Passkey user handle namespace, bind personnel CID, account and identity real version.
const PASSKEY_USER_NS: Uuid = Uuid::from_bytes([
    0x6f, 0x6e, 0x63, 0x68, 0x69, 0x6e, 0x61, 0x70, 0x61, 0x73, 0x6b, 0x65, 0x79, 0x75, 0x69, 0x64,
]);

/// 按指定 RP ID / Origin 构造 WebAuthn；测试与固定入口共用真实校验。 / Construct WebAuthn according to the specified RP ID / Origin; test and fixed entrance share real verification.
fn build_webauthn_from(rp_id: &str, origin: &str) -> Result<Webauthn, String> {
    let rp_origin =
        Url::parse(origin.trim()).map_err(|e| format!("invalid passkey origin: {e}"))?;
    WebauthnBuilder::new(rp_id.trim(), &rp_origin)
        .map_err(|e| format!("webauthn rp config invalid: {e}"))?
        .rp_name("onchina")
        .build()
        .map_err(|e| format!("webauthn build failed: {e}"))
}

fn build_webauthn() -> Result<Webauthn, String> {
    build_webauthn_from(crate::PLATFORM_HOST, &crate::platform_url())
}

fn person_user_uuid(ctx: &crate::authentication::login::AdminAuthContext) -> Uuid {
    Uuid::new_v5(
        &PASSKEY_USER_NS,
        format!(
            "{}|{}|{}",
            ctx.person_cid, ctx.account_id, ctx.binding_revision
        )
        .as_bytes(),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasskeyBeginOutput<T: Serialize> {
    ceremony_id: String,
    challenge: T,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasskeyRegisterFinishInput {
    ceremony_id: String,
    credential: RegisterPublicKeyCredential,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasskeyAssertFinishInput {
    ceremony_id: String,
    credential: PublicKeyCredential,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasskeyAssertionOutput {
    assertion_id: String,
    expires_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasskeyStatusOutput {
    registered: bool,
}

fn passkey_config_error() -> Response {
    api_error(
        StatusCode::SERVICE_UNAVAILABLE,
        5003,
        "passkey not configured",
    )
}

fn passkey_error(err: String) -> Response {
    if let Some(rest) = err.strip_prefix("http:forbidden:") {
        return api_error(StatusCode::FORBIDDEN, 2003, rest);
    }
    if let Some(rest) = err.strip_prefix("http:bad_request:") {
        return api_error(StatusCode::BAD_REQUEST, 1001, rest);
    }
    tracing::error!(error = %err, "passkey operation failed");
    api_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        5001,
        "passkey operation failed",
    )
}

/// 开始注册:为登录管理员生成 passkey 注册挑战。 / Start registration: Generate a passkey registration challenge for the login administrator.
pub(crate) async fn register_begin(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let ctx = match require_admin_session(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let webauthn = match build_webauthn() {
        Ok(v) => v,
        Err(err) => {
            tracing::error!(error = %err, "passkey config invalid");
            return passkey_config_error();
        }
    };
    let account_id = ctx.account_id.clone();
    let user_uuid = person_user_uuid(&ctx);
    let now = Utc::now();
    let result = state.db.with_client(move |conn| {
        store::cleanup_passkey_state_conn(conn, now)?;
        let existing = store::list_credentials_conn(conn, &ctx)?;
        let exclude = existing
            .iter()
            .map(|p| p.cred_id().clone())
            .collect::<Vec<_>>();
        let (ccr, reg_state) = webauthn
            .start_passkey_registration(
                user_uuid,
                account_id.as_str(),
                account_id.as_str(),
                if exclude.is_empty() {
                    None
                } else {
                    Some(exclude)
                },
            )
            .map_err(|e| format!("start passkey registration failed: {e}"))?;
        let ceremony_id = format!("pk-reg-{}", Uuid::new_v4());
        let state_json = serde_json::to_value(&reg_state)
            .map_err(|e| format!("encode reg state failed: {e}"))?;
        store::insert_ceremony_conn(
            conn,
            ceremony_id.as_str(),
            &ctx,
            "REG",
            &state_json,
            now + Duration::seconds(CEREMONY_TTL_SECONDS),
        )?;
        Ok((ceremony_id, ccr))
    });
    match result {
        Ok((ceremony_id, challenge)) => Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PasskeyBeginOutput {
                ceremony_id,
                challenge,
            },
        })
        .into_response(),
        Err(err) => passkey_error(err),
    }
}

/// 完成注册:校验认证器响应并落库 passkey 凭证。 / Complete registration by validating the authenticator response and storing the passkey credential.
pub(crate) async fn register_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<PasskeyRegisterFinishInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_session(&state, &headers) {
        Ok(ctx) => ctx,
        Err(response) => return response,
    };
    let webauthn = match build_webauthn() {
        Ok(value) => value,
        Err(error) => {
            tracing::error!(error = %error, "passkey config invalid");
            return passkey_config_error();
        }
    };
    let token = bearer_token(&headers).unwrap_or_default();
    let assertion = headers
        .get(PASSKEY_ASSERTION_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let result = state.db.with_client(move |conn| {
        let mut tx = conn.transaction().map_err(|error| error.to_string())?;
        crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
        let hash = crate::authentication::repo::admin_session_token_hash(&token);
        if tx
            .query_opt(
                "SELECT token_hash FROM session WHERE token_hash=$1 FOR UPDATE",
                &[&hash],
            )
            .map_err(|error| error.to_string())?
            .is_none()
        {
            return Err("http:forbidden:login session is no longer valid".into());
        }
        // 等待绑定及会话锁后再判断期限，不能使用锁前时间接受过期注册或断言。 / Wait for the binding and session lock to judge the period. You can't use the pre-lock time to accept expired registrations or assertions.
        let now = Utc::now();
        let session = crate::authentication::repo::get_admin_session_conn(&mut tx, &token)?
            .ok_or("http:forbidden:login session is no longer valid")?;
        let _binding = crate::authentication::repo::get_active_node_binding_conn(&mut tx)?
            .ok_or("http:forbidden:node binding missing")?;
        if session.account_id != ctx.account_id
            || session.person_cid != ctx.person_cid
            || session.role_code != ctx.role_code
            || session.binding_revision != ctx.binding_revision
            || now > session.expires_at
        {
            return Err("http:forbidden:login session is no longer valid".into());
        }
        let existing = has_credential(&mut tx, &ctx)?;
        if existing {
            // 已有密钥的新增/更新是本地安全写，必须消费已有凭证的一次断言。 / The addition/update of the existing key is a local secure write, and an assertion of the existing credentials must be consumed.
            let assertion = assertion
                .as_deref()
                .ok_or("http:forbidden:passkey assertion required")?;
            if !store::consume_assertion_conn(&mut tx, assertion, &ctx, now)? {
                return Err("http:forbidden:passkey assertion invalid or expired".into());
            }
        } else if !session.setup_required {
            return Err("http:forbidden:passkey setup state invalid".into());
        }
        let state_json = store::take_ceremony_conn(&mut tx, &input.ceremony_id, &ctx, "REG", now)?
            .ok_or("http:forbidden:passkey ceremony invalid or expired")?;
        let reg_state: PasskeyRegistration = serde_json::from_value(state_json)
            .map_err(|error| format!("decode reg state failed: {error}"))?;
        let passkey = webauthn
            .finish_passkey_registration(&input.credential, &reg_state)
            .map_err(|error| {
                format!("http:bad_request:passkey registration verify failed: {error}")
            })?;
        store::insert_credential_conn(
            &mut tx,
            &hex::encode(passkey.cred_id().as_ref()),
            &ctx,
            &passkey,
        )?;
        crate::authentication::repo::complete_passkey_setup_conn(&mut tx, &ctx)?;
        tx.commit().map_err(|error| error.to_string())?;
        Ok(())
    });
    match result {
        Ok(()) => Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data: "passkey registered",
        })
        .into_response(),
        Err(error) => passkey_error(error),
    }
}

/// 开始断言：已完成设置的会话取得一次性Passkey挑战。 / Start assertions: The session that has been set up will get a one-time Passkey challenge.

pub(crate) async fn assert_begin(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let webauthn = match build_webauthn() {
        Ok(v) => v,
        Err(err) => {
            tracing::error!(error = %err, "passkey config invalid");
            return passkey_config_error();
        }
    };
    let now = Utc::now();
    let result = state.db.with_client(move |conn| {
        store::cleanup_passkey_state_conn(conn, now)?;
        let passkeys = store::list_credentials_conn(conn, &ctx)?;
        if passkeys.is_empty() {
            return Err("http:forbidden:no passkey registered".to_string());
        }
        let (rcr, auth_state) = webauthn
            .start_passkey_authentication(&passkeys)
            .map_err(|e| format!("start passkey authentication failed: {e}"))?;
        let ceremony_id = format!("pk-auth-{}", Uuid::new_v4());
        let state_json = serde_json::to_value(&auth_state)
            .map_err(|e| format!("encode auth state failed: {e}"))?;
        store::insert_ceremony_conn(
            conn,
            ceremony_id.as_str(),
            &ctx,
            "AUTH",
            &state_json,
            now + Duration::seconds(CEREMONY_TTL_SECONDS),
        )?;
        Ok((ceremony_id, rcr))
    });
    match result {
        Ok((ceremony_id, challenge)) => Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PasskeyBeginOutput {
                ceremony_id,
                challenge,
            },
        })
        .into_response(),
        Err(err) => passkey_error(err),
    }
}

/// 完成断言:校验认证器响应,更新凭证 counter,签发一次性断言令牌。 / Complete assertions: check the authenticator response, update the voucher counter, and issue a one-time assertions token.
pub(crate) async fn assert_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<PasskeyAssertFinishInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let webauthn = match build_webauthn() {
        Ok(v) => v,
        Err(err) => {
            tracing::error!(error = %err, "passkey config invalid");
            return passkey_config_error();
        }
    };
    let now = Utc::now();
    let result = state.db.with_client(move |conn| {
        let Some(state_json) =
            store::take_ceremony_conn(conn, input.ceremony_id.as_str(), &ctx, "AUTH", now)?
        else {
            return Err("http:forbidden:passkey ceremony invalid or expired".to_string());
        };
        let auth_state: PasskeyAuthentication = serde_json::from_value(state_json)
            .map_err(|e| format!("decode auth state failed: {e}"))?;
        let auth_result = webauthn
            .finish_passkey_authentication(&input.credential, &auth_state)
            .map_err(|e| format!("http:forbidden:passkey authentication verify failed: {e}"))?;
        // counter 递增 / backup 状态变化时回写匹配凭证(webauthn-rs 已做 counter 回退安全校验)。 / Counter increment / backup write back the matching credentials when the status changes (webauthn-rs has done the counter return security check).
        if auth_result.needs_update() {
            let mut passkeys = store::list_credentials_conn(conn, &ctx)?;
            for passkey in passkeys.iter_mut() {
                if passkey.update_credential(&auth_result) == Some(true) {
                    let credential_id = hex::encode(passkey.cred_id().as_ref());
                    store::update_credential_conn(conn, credential_id.as_str(), &ctx, passkey)?;
                }
            }
        }
        let assertion_id = format!("pk-assert-{}", Uuid::new_v4());
        let expires_at = now + Duration::seconds(ASSERTION_TTL_SECONDS);
        store::insert_assertion_conn(conn, assertion_id.as_str(), &ctx, expires_at)?;
        Ok((assertion_id, expires_at.timestamp()))
    });
    match result {
        Ok((assertion_id, expires_at)) => Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PasskeyAssertionOutput {
                assertion_id,
                expires_at,
            },
        })
        .into_response(),
        Err(err) => passkey_error(err),
    }
}

/// 查询当前管理员是否已注册 passkey(操作列红点 / 登录默认跳转用)。 / Query whether the current administrator has registered passkey (operation column red dot / login default jump).
pub(crate) async fn passkey_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    match admin_session(&state, &headers) {
        Ok(session) => Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data: PasskeyStatusOutput {
                registered: !session.setup_required,
            },
        })
        .into_response(),
        Err(response) => response,
    }
}

/// 仅登录签发和密钥初始化读取凭证事实；业务读取直接使用会话阶段。 / Only log in to issue and initialize to read the certificate fact; business reading directly uses the session stage.
pub(crate) fn has_credential(
    conn: &mut impl postgres::GenericClient,
    ctx: &crate::authentication::login::AdminAuthContext,
) -> Result<bool, String> {
    store::has_credential_conn(conn, ctx)
}

/// passkey 断言已成功消费的凭证。 / Passkey assertions credentials that have been successfully consumed.
///
/// 字段私有且本模块不提供任何公开构造函数,全仓唯一产出点是 / The field is private and this module does not provide any public constructors. The only output point of the whole warehouse is
/// [`require_passkey_assertion`]。凡是要求"链上写必须先过 passkey"的下游入口 / [`require_passkey_assertion`]. Any downstream entrance that requires "on-chain writing must passkey first"
/// (如冷签会话创建)都把它作为必填参数,于是"忘记做 passkey 就发链交易" / (Such as cold signature session creation) is used as a required parameter, so "forget to do passkey and send chain transactions"
/// 变成编译期错误,而不是靠每个 handler 自觉调用——那正是本轮审计发现 / It becomes a compilation error, instead of relying on each handler to call consciously - that's what this round of audit found.
/// 8 个冷签会话创建点里有 4 个漏做 passkey 的根因。 / There are 4 root causes of missing passkey in the 8 cold signature session creation points.
#[derive(Debug)]
pub struct PasskeyProof {
    pub(crate) binding_revision: String,
    pub(crate) person_cid: String,
    pub(crate) role_code: String,
    pub(crate) institution_cid_number: String,
    pub(crate) institution_code: String,
    account_id: String,
    binding: crate::authentication::login::NodeInstitutionBinding,
}
impl PasskeyProof {
    pub fn binding_id(&self) -> &str {
        &self.binding.binding_id
    }
    pub(crate) fn matches_binding(
        &self,
        account: &str,
        binding: &crate::authentication::login::NodeInstitutionBinding,
    ) -> bool {
        self.account_id == account && self.binding.binding_id == binding.binding_id
    }
}

/// Passkey / PasskeyColdSign 档 step-up:消费 `X-Passkey-Assertion` 头的一次性断言令牌。 / Passkey / PasskeyColdSign file step-up: A one-time assertions token that consumes the `X-Passkey-Assertion` header.
///
/// 头缺失 / 令牌无效过期 / RP 未配 → 拒(fail-closed,绝不降档到 Session)。 / Missing header / Token invalid expired / RP not matched → rejected (fail-closed, never downgraded to Session).
///
/// 成功时返回 [`PasskeyProof`],作为下游链上写入口的通行凭证。 / Return [`PasskeyProof`] when successful, as a pass certificate for writing the entrance on the downstream chain.
pub fn require_passkey_assertion(
    state: &AppState,
    headers: &HeaderMap,
    account_id: &str,
) -> Result<PasskeyProof, Response> {
    // RP 未配置(部署缺 env / 非安全上下文)→ 直接拒,不放行。 / RP is not configured (deployment lacks env / non-secure context) → directly reject, do not release.
    if let Err(err) = build_webauthn() {
        tracing::error!(error = %err, "passkey config invalid; rejecting step-up");
        return Err(passkey_config_error());
    }
    let session = admin_session(state, headers)?;
    if session.account_id != account_id {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            2003,
            "Passkey account differs from session",
        ));
    }
    let assertion_id = headers
        .get(PASSKEY_ASSERTION_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 2003, "passkey assertion required"))?
        .to_string();
    let account_id = account_id.to_string();
    let proof = state
        .db
        .with_client(move |conn| {
            let mut tx = conn.transaction().map_err(|e| e.to_string())?;
            crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
            let Some(binding) = crate::authentication::repo::get_active_node_binding_conn(&mut tx)?
            else {
                return Ok(None);
            };
            if !store::consume_assertion_conn(
                &mut tx,
                assertion_id.as_str(),
                &session.context(),
                Utc::now(),
            )? {
                return Ok(None);
            }
            tx.commit().map_err(|e| e.to_string())?;
            Ok(Some(PasskeyProof {
                binding_revision: session.binding_revision,
                person_cid: session.person_cid,
                role_code: session.role_code,
                institution_cid_number: session.institution_cid_number,
                institution_code: session.institution_code,
                account_id,
                binding,
            }))
        })
        .map_err(|err| {
            tracing::error!(error = %err, "passkey assertion check failed");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                5001,
                "passkey assertion check failed",
            )
        })?;
    proof.ok_or_else(|| {
        api_error(
            StatusCode::FORBIDDEN,
            2003,
            "passkey assertion invalid or expired",
        )
    })
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/authentication_passkey.rs"]
mod tests;
