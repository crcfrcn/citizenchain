// Authentication, sessions and operation grants.

#[cfg(test)]
include!("../tests/auth.rs");
#[path = "../../../node/src/auth.rs"]
mod node_auth;
pub use node_auth::{login, passkey, personal};


/// 页头姓名只读取当前已核验 CID 的展示资料。 / Header names use only the verified CID.
async fn header_person_name(
    db: &crate::Db,
    view: &crate::chain_runtime::FinalizedChainView,
    cid: &str,
) -> (String, String) {
    let storage = view.storage();
    let result = async {
        let voting = crate::chain_identity::read_voting_identity_at(&storage, cid).await?;
        if !voting.is_some_and(|identity| identity.citizen_status == 0) {
            return Ok(Default::default());
        }
        let candidate = crate::chain_identity::read_candidate_name_at(&storage, cid).await?;
        select_header_name(candidate, || {
            db.find_governance_citizen_by_cid(cid)
                .map(|record| record.map(|person| (person.family_name, person.given_name)))
        })
    }.await;
    result.unwrap_or_else(|_: String| {
        tracing::warn!("session header name unavailable");
        Default::default()
    })
}

fn select_header_name(
    candidate: (String, String),
    voting_name: impl FnOnce() -> Result<Option<(String, String)>, String>,
) -> Result<(String, String), String> {
    let (family, given) = if candidate.0.is_empty() && candidate.1.is_empty() {
        voting_name()?.unwrap_or_default()
    } else {
        candidate
    };
    let (family, given) = (family.trim(), given.trim());
    Ok(if family.is_empty() || given.is_empty() {
        Default::default()
    } else {
        (family.to_owned(), given.to_owned())
    })
}

#[cfg(test)]
mod header_tests {
    auth_tests!(authentication_header_name);
}

// 组织管理员身份、会话、Passkey和敏感动作认证模块。 / Organize administrator identity, sessions, Passkey, and sensitive-operation authentication modules.

pub mod action_sign {
    //! 构造岗位人员敏感操作的冷签原文和摘要，并验证账户签名。 / Build the cold-signing text and digest for sensitive operations by role holders, then verify the account signature.

    #![allow(clippy::result_large_err)]

    use axum::http::StatusCode;
    use serde::Serialize;
    use sha2::{Digest, Sha256};

    use crate::crypto::pubkey::same_account_id;
    use crate::*;

    /// 敏感动作挑战有效期(秒)。 / Sensitive action challenge validity period (seconds).
    pub(crate) const OPERATION_TTL_SECONDS: i64 = genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;

    /// 冷钱包扫码签名的结构化 payload(序列化为 JSON 文本后冷签)。 / The structured payload for cold-wallet QR signing, serialized as JSON text before cold signing.
    #[derive(Serialize)]
    // QR_V1 固定签名字节保持原 snake_case 与声明顺序；不属于 HTTP DTO。 / The fixed QR_V1 signing bytes retain their original snake_case names and declaration order; they are not an HTTP DTO.
    pub(crate) struct OperationPayload<'a> {
        pub(crate) domain: &'static str,
        pub(crate) qr_proto: &'static str,
        pub(crate) action_id: &'a str,
        pub(crate) action_type: &'a str,
        pub(crate) account_id: &'a str,
        pub(crate) actor_cid_number: &'a str,
        pub(crate) actor_province_name: &'a str,
        pub(crate) target: &'a str,
        pub(crate) request_hash: &'a str,
        pub(crate) before_hash: &'a str,
        pub(crate) after_hash: &'a str,
        pub(crate) expires_at: i64,
    }

    pub(crate) fn signed_payload_text(payload: OperationPayload<'_>) -> String {
        serde_json::to_string(&payload).unwrap_or_default()
    }

    pub(crate) fn payload_hash_for_text(text: &str) -> String {
        format!("0x{}", hex::encode(Sha256::digest(text.as_bytes())))
    }

    pub fn hash_json(value: &serde_json::Value) -> String {
        let encoded = serde_json::to_vec(value).unwrap_or_default();
        format!("0x{}", hex::encode(Sha256::digest(&encoded)))
    }

    /// 校验签名钱包对动作 payload 的扫码签名。 / Verify the signing wallet's QR signature over the action payload.
    ///
    /// ① signer 必须等于动作发起人;② 提交摘要与服务端预期摘要一致; / 1 The signer must be equal to the action initiator; 2 The submitted summary is consistent with the expected summary of the server;
    /// ③ sr25519 验签通过。调用方(actions::commit)还会额外校验 signer ∈ 本机构链上 Active 集合。 / Third, sr25519 verification succeeds. The caller, actions::commit, also verifies that the signer belongs to this institution's on-chain Active set.
    pub(crate) fn verify_account_signature(
        expected_actor_account: &str,
        account_id: &str,
        signature: &str,
        submitted_payload_hash: &str,
        expected_payload_hash: &str,
        payload_text: &str,
    ) -> Result<(), axum::response::Response> {
        if !same_account_id(expected_actor_account, account_id) {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "account_id does not match actor_account_id",
            ));
        }
        if submitted_payload_hash.trim().to_lowercase() != expected_payload_hash {
            return Err(api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                2004,
                "payload hash mismatch",
            ));
        }
        // 治理动作走统一哈希域:signing_message(OP_SIGN_ONSTATE_CONFIRM, payload) / Governance action to unify hash domain: signing_message(OP_SIGN_ONSTATE_CONFIRM, payload)
        // = blake2_256(GMB || 0x20 || payload)。此前对裸 JSON 文本直签,无 GMB 前缀、 / = blake2_256(GMB || 0x20 || payload). Previously, the naked JSON text was signed directly, without GMB prefix,
        // 无 op_tag、不进 SIGN_OP_TAGS,域分离只靠 JSON 里一个 domain 字符串字段。 / No op_tag, no SIGN_OP_TAGS, domain separation only depends on a domain string field in JSON.
        let signing_bytes = genesis::sign::signing_message(
            genesis::sign::OP_SIGN_ONSTATE_CONFIRM,
            payload_text.as_bytes(),
        );
        if !crate::authentication::login::verify_admin_signature_bytes(
            account_id,
            &signing_bytes,
            signature,
        ) {
            return Err(api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                2004,
                "signature verify failed",
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        auth_tests!(authentication_action_sign);
    }
}
/// 统一管理员安全动作入口；注册局办理调用所属模块，原有凭证规则保持不变。 / Unify the administrator's security action entrance; the registry handles the call to the module, and the original certificate rules remain unchanged.
pub mod actions {
    //! 准备和消费管理员安全动作，核验一次性Passkey授权及链上冷签。 / Prepare and consume the administrator's security actions, and verify the one-time Password authorization and on-chain cold signature.

    #![allow(clippy::result_large_err)]

    use onpsql::db::SqlConnection;
    use axum::{
        extract::State,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use chrono::{Duration, Utc};
    use serde::{Deserialize, Serialize};
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use uuid::Uuid;

    use crate::authentication::action_sign::{
        hash_json, payload_hash_for_text, signed_payload_text, verify_account_signature,
        OperationPayload, OPERATION_TTL_SECONDS,
    };
    use crate::authentication::login::AdminAuthContext;
    use crate::authentication::operation_auth::{
        ensure_action_role_allowed, parse_action_type, AdminActionType, AdminOperationAuth,
    };
    use crate::authentication::repo;
    use crate::authentication::security_model::{AdminActionChallenge, AdminSecurityGrant};
    use crate::crypto::pubkey::same_account_id;
    use crate::qr::build_sign_request;
    use crate::*;

    const ADMIN_SECURITY_GRANT_TTL_SECONDS: i64 = 120;
    pub(crate) const ADMIN_SECURITY_GRANT_HEADER: &str = "x-cid-security-grant";

    #[derive(Debug, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareAdminActionInput {
        action_type: AdminActionType,
        payload: serde_json::Value,
    }

    #[derive(Debug, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CommitAdminActionInput {
        action_id: String,
        /// 冷钱包扫码签名(PasskeyColdSign 档必填;Session 动作不走 commit)。 / Cold-wallet QR signing is required for PasskeyColdSign actions; Session actions do not use commit.
        #[serde(default)]
        account_id: Option<String>,
        #[serde(default)]
        signature: Option<String>,
        #[serde(default)]
        payload_hash: Option<String>,
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminSecurityGrantOutput {
        grant_id: String,
        action_type: String,
        actor_cid_number: String,
        auth_type: AdminOperationAuth,
        target: String,
        expires_at: i64,
    }

    #[derive(Debug, Serialize)]
    #[serde(untagged)]
    pub(crate) enum CommitAdminActionOutput {
        Applied(serde_json::Value),
        Grant(AdminSecurityGrantOutput),
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareAdminActionOutput {
        action_id: String,
        action_type: String,
        actor_cid_number: String,
        sign_request: Option<String>,
        payload_hash: String,
        auth_type: AdminOperationAuth,
        expires_at: i64,
    }

    pub struct ActionPreview {
        pub before_hash: String,
        pub after_hash: String,
        pub target: String,
        pub auth_type: AdminOperationAuth,
    }

    /// 从节点唯一 active 绑定读取当前机构 CID，并与登录上下文机构严格对齐。 / Read the current institution CID from the unique active binding of the node, and strictly align it with the login context mechanism.
    pub(crate) fn actor_cid_number_for_context(
        db: &Db,
        ctx: &AdminAuthContext,
    ) -> Result<String, axum::response::Response> {
        if repo::active_node_binding(db)
            .map_err(|_| {
                api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    "node binding unavailable",
                )
            })?
            .is_none()
        {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "node binding missing",
            ));
        }
        Ok(ctx.institution_cid_number.clone())
    }

    pub(crate) async fn prepare_admin_action(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<PrepareAdminActionInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Some(owner) = state.modules.owner_of_action(input.action_type.as_str()) {
            if !state.modules.local_owns(&owner) {
                return crate::modules::forward_json(
                    &state,
                    &owner,
                    "/api/admin/actions/prepare",
                    &headers,
                    &input,
                )
                .await;
            }
            if let Some(module) = &state.modules.local {
                if let Err(response) = module.authorize_action(&ctx, &input.action_type) {
                    return response;
                }
            }
        } else if input.action_type.requires_module() {
            return api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "module unavailable");
        }
        if let Err(resp) = ensure_action_role_allowed(&ctx, &input.action_type) {
            return resp;
        }
        if !input.action_type.can_prepare() {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "action does not support prepare",
            );
        }
        let ctx = if input.action_type == AdminActionType::NodeBindingUnbind {
            match crate::authentication::login::select_permission_role(
                &state,
                &ctx,
                None,
                Some(entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE),
                None,
            )
            .await
            {
                Ok(ctx) => ctx,
                Err(response) => return response,
            }
        } else {
            ctx
        };
        let actor_cid_number = match actor_cid_number_for_context(&state.db, &ctx) {
            Ok(value) => value,
            Err(resp) => return resp,
        };
        let (ctx, preview) = match state.db.with_client({
            let ctx = ctx.clone();
            let action_type = input.action_type.clone();
            let payload = input.payload.clone();
            let module = state.modules.local.clone();
            move |conn| {
                let mut rejected = "http:forbidden:no current assignment".to_string();
                for role in &ctx.roles {
                    let Some(actor) = ctx.for_role(&role.code) else { continue };
                    let preview = match &module {
                        Some(module) => module.preview_admin(conn, &actor, &action_type, &payload),
                        None => preview_action_conn(conn, &actor, &action_type, &payload),
                    };
                    match preview {
                        Ok(preview) => return Ok((actor, preview)),
                        Err(error) if error.starts_with("http:forbidden:") => rejected = error,
                        Err(error) => return Err(error),
                    }
                }
                Err(rejected)
            }
        }) {
            Ok(v) => v,
            Err(err) => return admin_action_error(err),
        };
        let now = Utc::now();
        let expires_at = now + Duration::seconds(OPERATION_TTL_SECONDS);
        let action_id = format!("cid-admin-action-{}", Uuid::new_v4());
        let province = ctx.scope_province_name.clone().unwrap_or_default();
        let request_hash = hash_json(&input.payload);
        let Some(role) = ctx.role() else {
            return api_error(StatusCode::FORBIDDEN, 1003, "no current assignment");
        };
        let (payload_text, payload_hash, sign_request) =
            if preview.auth_type == AdminOperationAuth::PasskeyColdSign {
                let payload_text = signed_payload_text(OperationPayload {
                    domain: "onstate_admin_governance",
                    qr_proto: crate::qr::QR_V1,
                    action_id: action_id.as_str(),
                    action_type: input.action_type.as_str(),
                    account_id: ctx.account_id.as_str(),
                    actor_cid_number: actor_cid_number.as_str(),
                    actor_province_name: province.as_str(),
                    target: preview.target.as_str(),
                    request_hash: request_hash.as_str(),
                    before_hash: preview.before_hash.as_str(),
                    after_hash: preview.after_hash.as_str(),
                    expires_at: expires_at.timestamp(),
                });
                let payload_hash = payload_hash_for_text(payload_text.as_str());
                let sign_request = match build_sign_request(
                    action_id.as_str(),
                    now.timestamp(),
                    expires_at.timestamp(),
                    ctx.account_id.as_str(),
                    payload_text.as_str(),
                    crate::qr::action_onstate_confirm(),
                ) {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                (payload_text, payload_hash, Some(sign_request))
            } else {
                (String::new(), request_hash.clone(), None)
            };
        let challenge = AdminActionChallenge {
            action_id: action_id.clone(),
            action_type: input.action_type.as_str().to_string(),
            actor_account_id: ctx.account_id.clone(),
            person_cid: ctx.person_cid.clone(),
            role_code: role.code.clone(),
            wallet_epoch: ctx.wallet_epoch.clone(),
            actor_institution_code: ctx.institution_code.clone(),
            actor_cid_number: actor_cid_number.clone(),
            actor_province_name: province,
            actor_city_name: ctx.scope_city_name.clone(),
            auth_type: preview.auth_type,
            target: preview.target,
            payload_text,
            payload_hash: payload_hash.clone(),
            before_hash: preview.before_hash,
            after_hash: preview.after_hash,
            request_payload: input.payload,
            issued_at: now,
            expires_at,
            consumed: false,
        };
        if let Err(err) = repo::insert_action_challenge(&state.db, &challenge) {
            let message = format!("insert admin action failed: {err}");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
        }
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PrepareAdminActionOutput {
                action_id,
                action_type: input.action_type.as_str().to_string(),
                actor_cid_number,
                sign_request,
                payload_hash,
                auth_type: preview.auth_type,
                expires_at: expires_at.timestamp(),
            },
        })
        .into_response()
    }

    pub(crate) async fn commit_admin_action(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<CommitAdminActionInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let dispatch_challenge = match state.db.with_client(|conn| {
            repo::get_action_challenge_conn(conn, &input.action_id, &ctx.account_id)
        }) {
            Ok(Some(challenge)) => challenge,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "admin action not found"),
            Err(err) => return admin_action_error(err),
        };
        if let Some(owner) = state
            .modules
            .owner_of_action(&dispatch_challenge.action_type)
        {
            if !state.modules.local_owns(&owner) {
                return crate::modules::forward_json(
                    &state,
                    &owner,
                    "/api/admin/actions/commit",
                    &headers,
                    &input,
                )
                .await;
            }
        } else if parse_action_type(&dispatch_challenge.action_type)
            .is_ok_and(|action| action.requires_module())
        {
            return api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "module unavailable");
        }
        let now = Utc::now();
        let challenge = match state.db.with_client({
            let action_id = input.action_id.clone();
            let actor_account_id = ctx.account_id.clone();
            move |conn| {
                repo::cleanup_security_state_conn(conn, now)?;
                repo::get_action_challenge_conn(conn, action_id.as_str(), actor_account_id.as_str())
            }
        }) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "admin action not found"),
            Err(err) => {
                let message = format!("query admin action failed: {err}");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
            }
        };
        if challenge.consumed || now > challenge.expires_at {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                2004,
                "admin action expired",
            );
        }
        let Some(ctx) = ctx.for_role(&challenge.role_code) else {
            return api_error(StatusCode::FORBIDDEN, 1003, "admin action owner mismatch");
        };
        if !same_account_id(challenge.actor_account_id.as_str(), ctx.account_id.as_str())
            || challenge.person_cid != ctx.person_cid
            || challenge.wallet_epoch != ctx.wallet_epoch
        {
            return api_error(StatusCode::FORBIDDEN, 1003, "admin action owner mismatch");
        }
        let actor_cid_number = match actor_cid_number_for_context(&state.db, &ctx) {
            Ok(value) => value,
            Err(resp) => return resp,
        };
        if challenge.actor_cid_number != actor_cid_number {
            return api_error(
                StatusCode::FORBIDDEN,
                1003,
                "admin action actor_cid_number mismatch",
            );
        }
        let action_type = match parse_action_type(challenge.action_type.as_str()) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if state
            .modules
            .owner_of_action(action_type.as_str())
            .is_some()
        {
            if let Some(module) = &state.modules.local {
                if let Err(response) = module.authorize_action(&ctx, &action_type) {
                    return response;
                }
            }
        }
        if let Err(resp) = ensure_action_role_allowed(&ctx, &action_type) {
            return resp;
        }
        // 防御:只读档(Session)不产生可 commit 的动作;历史残留 grant 一律拒绝。 / Defense: the read-only Session tier produces no committable action; reject every residual historical grant.
        if challenge.auth_type == AdminOperationAuth::Session {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "login state action cannot be committed",
            );
        }
        if challenge.auth_type != action_type.auth_type() {
            return api_error(
                StatusCode::FORBIDDEN,
                1003,
                "admin action auth type mismatch",
            );
        }
        // 本地目录维护和解绑只校验Passkey；三级动作验证钱包签名。 / Local directory maintenance and unbinding require only Passkey verification; level-three actions verify a wallet signature.
        if challenge.auth_type == AdminOperationAuth::PasskeyColdSign {
            let account_id = match input.account_id.as_deref() {
                Some(v) => v,
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "account_id is required"),
            };
            let signature = match input.signature.as_deref() {
                Some(v) => v,
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "signature is required"),
            };
            let payload_hash = match input.payload_hash.as_deref() {
                Some(v) => v,
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "payload_hash is required"),
            };
            if let Err(resp) = verify_account_signature(
                ctx.account_id.as_str(),
                account_id,
                signature,
                payload_hash,
                challenge.payload_hash.as_str(),
                challenge.payload_text.as_str(),
            ) {
                return resp;
            }
            if let Err(resp) =
                crate::authentication::login::validate_current_assignment(&state, &ctx).await
            {
                return resp;
            }
        }
        if action_type.is_governance() {
            if let Err(response) = crate::authentication::login::select_permission_role(
                &state, &ctx, None, Some(entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE),
                Some(&challenge.role_code),
            ).await {
                return response;
            }
            // 此分支会直接写业务数据，必须在写入前消费一次 Passkey。 / This branch will write business data directly and must consume Passkey once before writing.
            if let Err(resp) = crate::authentication::passkey::require_passkey_assertion(
                &state,
                &headers,
                &ctx.account_id,
            ) {
                return resp;
            }
        }
        let result = state.db.with_client({
            let ctx = ctx.clone();
            let challenge = challenge.clone();
            let module = state.modules.local.clone();
            move |conn| {
                let mut tx = conn.begin().map_err(|e| format!("begin action commit failed: {e}"))?;
                repo::lock_node_binding_conn(&mut tx)?;
                // 同一挑战的并发提交串行化，绑定改变也不能与正式写入交错。 / Serialize concurrent submissions of the same challenge; binding changes must not interleave with the authoritative write either.
                tx.read_optional(onpsql::db::sql::auth::COMMIT_ADMIN_ACTION_SELECT, &[&challenge.action_id, &ctx.account_id])
                    .map_err(|e| format!("lock action challenge failed: {e}"))?;
                let conn = &mut tx;
                let now = Utc::now(); // 等待事务锁后重新判断真实有效期。 / Wait for the transaction to be locked and re-judge the real validity period.
                repo::cleanup_security_state_conn(conn, now)?;
                let binding = repo::get_active_node_binding_conn(conn)?
                    .ok_or_else(|| "http:forbidden:node binding missing".to_string())?;
                if action_type == AdminActionType::NodeBindingUnbind && binding.institution_cid_number != ctx.institution_cid_number {
                    return Err("http:forbidden:node binding changed".to_string());
                }
                let mut current = repo::get_action_challenge_conn(
                    conn,
                    challenge.action_id.as_str(),
                    ctx.account_id.as_str(),
                )?
                .ok_or_else(|| "http:not_found:admin action not found".to_string())?;
                if current.consumed || now > current.expires_at {
                    return Err("http:unprocessable:admin action expired".to_string());
                }
                let output: Result<CommitAdminActionOutput, String> = if action_type.is_governance() {
                    recheck_preview_conn(conn, &ctx, &current, module.as_deref())?;
                    let applied = apply_action_conn(conn, &ctx, &current, module.as_deref())?;
                    current.consumed = true;
                    repo::upsert_action_challenge_conn(conn, &current)?;
                    Ok(CommitAdminActionOutput::Applied(applied))
                } else {
                    let grant_id = format!("cid-admin-grant-{}", Uuid::new_v4());
                    let grant_expires_at = now + Duration::seconds(ADMIN_SECURITY_GRANT_TTL_SECONDS);
                    let grant = AdminSecurityGrant {
                        grant_id: grant_id.clone(),
                        action_type: action_type.as_str().to_string(),
                        actor_account_id: ctx.account_id.clone(),
            person_cid:ctx.person_cid.clone(),
            role_code: current.role_code.clone(),
            wallet_epoch:ctx.wallet_epoch.clone(),
                        actor_institution_code: ctx.institution_code.clone(),
                        actor_cid_number: current.actor_cid_number.clone(),
                        actor_province_name: ctx.scope_province_name.clone().unwrap_or_default(),
                        actor_city_name: ctx.scope_city_name.clone(),
                        auth_type: current.auth_type,
                        target: current.target.clone(),
                        payload_hash: hash_json(&current.request_payload),
                        issued_at: now,
                        expires_at: grant_expires_at,
                        consumed: false,
                    };
                    repo::insert_security_grant_conn(conn, &grant)?;
                    current.consumed = true;
                    repo::upsert_action_challenge_conn(conn, &current)?;
                    Ok(CommitAdminActionOutput::Grant(AdminSecurityGrantOutput {
                        grant_id,
                        action_type: action_type.as_str().to_string(),
                        actor_cid_number: current.actor_cid_number,
                        auth_type: current.auth_type,
                        target: current.target,
                        expires_at: grant_expires_at.timestamp(),
                    }))
                };
                let output = output?;
                tx.commit().map_err(|e| format!("commit admin action failed: {e}"))?;
                Ok(output)
            }
        });
        let output = match result {
            Ok(v) => v,
            Err(err) => return admin_action_error(err),
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: output,
        })
        .into_response()
    }

    pub fn require_admin_security_grant(
        state: &AppState,
        headers: &HeaderMap,
        ctx: &AdminAuthContext,
        action_type: AdminActionType,
        target: &str,
        request_payload: Option<&serde_json::Value>,
        // 返回 `PasskeyProof` 而不是 `()`:该凭证是下游冷签会话创建入口 / Return `PasskeyProof` instead of `()`: This credential is the downstream cold signature session creation entrance.
        // (`Db::insert_chain_sign_session`)的必填参数,把"链上写必须先过 passkey" / (`Db::insert_chain_sign_session`)'s required parameters, put "on-chain writing must passkey first"
        // 从运行期约定升级成编译期约束,调用方拿不到凭证就发不出链交易。 / From the runtime agreement to the compilation period constraint, the caller cannot issue chain transactions if it can't get the credentials.
    ) -> Result<crate::authentication::passkey::PasskeyProof, axum::response::Response> {
        ensure_action_role_allowed(ctx, &action_type)?;
        // 本地写(Passkey):会话 + passkey 断言 + 角色校验;不再有只会话的写动作。 / Local writing (Passkey): session + passkey assertions + role verification; there is no more writing action for only session.
        if action_type.auth_type() == AdminOperationAuth::Passkey {
            let passkey = crate::authentication::passkey::require_passkey_assertion(
                state,
                headers,
                &ctx.account_id,
            )?;
            ensure_action_role_allowed(ctx, &action_type)?;
            return Ok(passkey);
        }
        consume_admin_security_grant(state, headers, ctx, action_type, target, request_payload)
            .map(|(_, passkey)| passkey)
    }

    pub(crate) fn consume_admin_security_grant(
        state: &AppState,
        headers: &HeaderMap,
        ctx: &AdminAuthContext,
        action_type: AdminActionType,
        target: &str,
        request_payload: Option<&serde_json::Value>,
        // 同时返回冷签 grant 与 passkey 凭证:grant 供本次动作防重放, / At the same time, return the cold sign grant and passkey credentials: grant for this action to prevent replay,
        // 凭证供下游冷签会话创建入口做编译期校验,两者都不能丢。 / The credential enables compile-time validation at the downstream cold-signing session creation entry point; neither may be omitted.
    ) -> Result<
        (
            AdminSecurityGrant,
            crate::authentication::passkey::PasskeyProof,
        ),
        axum::response::Response,
    > {
        ensure_action_role_allowed(ctx, &action_type)?;
        if action_type.auth_type() != AdminOperationAuth::PasskeyColdSign {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "security grant is not available for passkey action",
            ));
        }
        // 三级操作才消费冷签grant；本地写不得进入此分支。 / Only level-three operations consume a cold-signing grant; local writes must not enter this branch.
        let passkey =
            crate::authentication::passkey::require_passkey_assertion(state, headers, &ctx.account_id)?;
        let actor_cid_number = actor_cid_number_for_context(&state.db, ctx)?;
        let grant_id = headers
            .get(ADMIN_SECURITY_GRANT_HEADER)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "security grant required"))?
            .to_string();
        let ctx = ctx.clone();
        let target = normalize_security_target(target);
        let request_payload = request_payload.cloned();
        let result = state.db.with_client(move |conn| {
            let mut tx = conn.begin().map_err(|e| format!("begin grant consumption failed: {e}"))?;
            repo::lock_node_binding_conn(&mut tx)?;
            tx.read_optional(onpsql::db::sql::auth::CONSUME_ADMIN_SECURITY_GRANT_SELECT, &[&grant_id, &ctx.account_id])
                .map_err(|e| format!("lock security grant failed: {e}"))?;
            let conn = &mut tx;
            let now = Utc::now(); // 排队等待不能延长一次性授权的有效期。 / Waiting in the queue must not extend a one-time authorization's validity period.
            let binding = repo::get_active_node_binding_conn(conn)?.ok_or("http:forbidden:node binding missing")?;
            if action_type == AdminActionType::NodeBindingUnbind && binding.institution_cid_number != actor_cid_number {
                return Err("http:forbidden:security grant binding changed".into());
            }
            repo::cleanup_security_state_conn(conn, now)?;
            let Some(mut grant) =
                repo::get_security_grant_conn(conn, grant_id.as_str(), ctx.account_id.as_str())?
            else {
                return Err("http:forbidden:security grant not found".to_string());
            };
            if grant.consumed || now > grant.expires_at {
                return Err("http:forbidden:security grant expired".to_string());
            }
            if grant.action_type != action_type.as_str() {
                return Err("http:forbidden:security grant action mismatch".to_string());
            }
            if grant.auth_type != action_type.auth_type() {
                return Err("http:forbidden:security grant auth type mismatch".to_string());
            }
            let ctx = ctx.for_role(&grant.role_code)
                .ok_or("http:forbidden:security grant owner mismatch")?;
            if !same_account_id(grant.actor_account_id.as_str(), ctx.account_id.as_str())
                || grant.person_cid != ctx.person_cid
                || grant.wallet_epoch != ctx.wallet_epoch
                || grant.actor_institution_code != ctx.institution_code
                || grant.actor_cid_number != actor_cid_number
            {
                return Err("http:forbidden:security grant owner mismatch".to_string());
            }
            if grant.actor_province_name != ctx.scope_province_name.clone().unwrap_or_default()
                || grant.actor_city_name.as_deref() != ctx.scope_city_name.as_deref()
            {
                return Err("http:forbidden:security grant scope mismatch".to_string());
            }
            if grant.target != target {
                return Err("http:forbidden:security grant target mismatch".to_string());
            }
            if let Some(payload) = request_payload.as_ref() {
                if grant.payload_hash != hash_json(payload) {
                    return Err("http:forbidden:security grant payload mismatch".to_string());
                }
            }
            let consumed = grant.clone();
            grant.consumed = true;
            repo::insert_security_grant_conn(conn, &grant)?;
            tx.commit().map_err(|e| format!("commit grant consumption failed: {e}"))?;
            Ok(consumed)
        });
        match result {
            Ok(grant) => Ok((grant, passkey)),
            Err(err) => Err(admin_action_error(err)),
        }
    }

    pub fn preview_action_conn(
        conn: &mut impl postgres::GenericClient,
        ctx: &AdminAuthContext,
        action_type: &AdminActionType,
        payload: &serde_json::Value,
    ) -> Result<ActionPreview, String> {
        match action_type {
            AdminActionType::NodeBindingUnbind => preview_node_binding_unbind_conn(conn, action_type),
            AdminActionType::InstitutionCreateAccount
            | AdminActionType::InstitutionDeleteAccount
            | AdminActionType::InstitutionDeleteDocument => {
                precheck_institution_target_scope_conn(conn, ctx, payload)?;
                preview_security_action(action_type, payload)
            }
            action if action.requires_module() => {
                Err("http:forbidden:module action unavailable".into())
            }
            _ => preview_security_action(action_type, payload),
        }
    }

    /// 对已存在机构的特殊操作(建/删账户、删机构文档)在 prepare 阶段预检管辖权, / Pre-inspect the jurisdiction of the special operations of existing institutions (build/delete accounts, delete institutional documents) in the prepare stage,
    /// 与业务 handler 共用准确机构与注册局辖区规则；prepare 和最终写入均独立校验。 / Share accurate institutional and registry rules with business handler; prepare and final write are independently verified.
    pub fn precheck_institution_target_scope_conn(
        conn: &mut impl postgres::GenericClient,
        ctx: &AdminAuthContext,
        payload: &serde_json::Value,
    ) -> Result<(), String> {
        let cid_number = payload
            .get("target")
            .and_then(|v| v.as_str())
            .or_else(|| payload.get("cidNumber").and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| "http:bad_request:cid_number is required".to_string())?;
        let Some((inst, _accounts)) = Db::get_institution_with_accounts_conn(conn, cid_number)? else {
            return Err("http:not_found:institution not found".to_string());
        };
        let scope = crate::authorization::rules::get_visible_scope(ctx);
        if !scope.includes_institution(
            &inst.cid_number,
            &inst.province_name,
            &inst.city_name,
            &inst.town_name,
        ) {
            return Err("http:forbidden:institution out of current admin scope".to_string());
        }
        Ok(())
    }

    pub fn preview_security_action(
        action_type: &AdminActionType,
        payload: &serde_json::Value,
    ) -> Result<ActionPreview, String> {
        let target = payload
            .get("target")
            .and_then(|v| v.as_str())
            .or_else(|| payload.get("cidNumber").and_then(|v| v.as_str()))
            .or_else(|| payload.get("cidNumber").and_then(|v| v.as_str()))
            .or_else(|| payload.get("challengeId").and_then(|v| v.as_str()))
            .unwrap_or("*");
        let target = normalize_security_target(target);
        let request_hash = hash_json(payload);
        Ok(ActionPreview {
            before_hash: "security-grant".to_string(),
            after_hash: request_hash.clone(),
            target: target.clone(),
            auth_type: action_type.auth_type(),
        })
    }

    fn recheck_preview_conn(
        conn: &mut postgres::Transaction<'_>,
        ctx: &AdminAuthContext,
        challenge: &AdminActionChallenge,
        module: Option<&dyn crate::modules::model::ModuleBusiness>,
    ) -> Result<(), String> {
        let action = parse_action_type(&challenge.action_type)
            .map_err(|_| "http:bad_request:unknown action_type")?;
        let preview = match module {
            Some(module) => {
                module.preview_admin_transaction(conn, ctx, &action, &challenge.request_payload)?
            }
            None => preview_action_conn(conn, ctx, &action, &challenge.request_payload)?,
        };
        if preview.before_hash != challenge.before_hash {
            return Err("http:conflict:admin action state changed".into());
        }
        Ok(())
    }

    fn apply_action_conn(
        conn: &mut postgres::Transaction<'_>,
        ctx: &AdminAuthContext,
        challenge: &AdminActionChallenge,
        module: Option<&dyn crate::modules::model::ModuleBusiness>,
    ) -> Result<serde_json::Value, String> {
        let action = parse_action_type(&challenge.action_type)
            .map_err(|_| "http:bad_request:unknown action_type")?;
        if action == AdminActionType::NodeBindingUnbind {
            return apply_node_binding_unbind_conn(conn);
        }
        match module {
            Some(module) => module.apply_admin_transaction(conn, ctx, challenge),
            None => Err(
                "http:bad_request:business action cannot be applied by admin governance endpoint"
                    .into(),
            ),
        }
    }

    pub fn preview_node_binding_unbind_conn(
        conn: &mut impl postgres::GenericClient,
        action_type: &AdminActionType,
    ) -> Result<ActionPreview, String> {
        let Some(binding) = repo::get_active_node_binding_conn(conn)? else {
            return Err("http:conflict:node binding missing".to_string());
        };
        let binding_id = binding.binding_id.clone();
        let candidate_id = binding.candidate_id.clone();
        let institution_code = binding.institution_code.clone();
        let after = json!({
            "unbind": true,
            "bindingId": binding_id,
            "candidateId": candidate_id,
            "institutionCode": institution_code,
        });
        Ok(ActionPreview {
            before_hash: hash_serialized(&binding),
            after_hash: hash_json(&after),
            target: binding.candidate_id,
            auth_type: action_type.auth_type(),
        })
    }

    pub fn apply_node_binding_unbind_conn(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<serde_json::Value, String> {
        let Some(binding) = repo::get_active_node_binding_conn(conn)? else {
            return Err("http:conflict:node binding missing".to_string());
        };
        let changed = repo::deactivate_active_node_binding_conn(conn)?;
        if changed == 0 {
            return Err("http:conflict:node binding already inactive".to_string());
        }
        let removed_sessions = repo::delete_all_admin_sessions_conn(conn)?;
        Ok(json!({
            "bindingId": binding.binding_id,
            "candidateId": binding.candidate_id,
            "institutionCode": binding.institution_code,
            "status": "INACTIVE",
            "removedSessions": removed_sessions,
        }))
    }

    pub fn hash_serialized<T: Serialize>(value: &T) -> String {
        let encoded = serde_json::to_vec(value).unwrap_or_default();
        format!("0x{}", hex::encode(Sha256::digest(&encoded)))
    }

    fn normalize_security_target(target: &str) -> String {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            "*".to_string()
        } else {
            trimmed.to_string()
        }
    }

    fn admin_action_error(err: String) -> axum::response::Response {
        if let Some(message) = err.strip_prefix("http:bad_request:") {
            return api_error(StatusCode::BAD_REQUEST, 1001, message);
        }
        if let Some(message) = err.strip_prefix("http:forbidden:") {
            return api_error(StatusCode::FORBIDDEN, 1003, message);
        }
        if let Some(message) = err.strip_prefix("http:not_found:") {
            return api_error(StatusCode::NOT_FOUND, 1004, message);
        }
        if let Some(message) = err.strip_prefix("http:conflict:") {
            return api_error(StatusCode::CONFLICT, 1005, message);
        }
        if let Some(message) = err.strip_prefix("http:unprocessable:") {
            return api_error(StatusCode::UNPROCESSABLE_ENTITY, 2004, message);
        }
        let message = format!("admin action failed: {err}");
        api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str())
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod action_tests {
        auth_tests!(authentication_actions_action_tests);
    }
}
/// 管理端操作权限分级唯一入口。 / The only entrance to the management terminal operation permission classification.
pub mod operation_auth {
    //! 定义读取、本地写入和链上写入的认证等级及动作角色约束。 / Define authentication tiers and action-role constraints for reads, local writes, and on-chain writes.

    #![allow(clippy::result_large_err)]

    use axum::http::StatusCode;
    use serde::{Deserialize, Serialize};

    use crate::api_error;
    use crate::authentication::login::AdminAuthContext;

    #[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
    pub enum AdminOperationAuth {
        /// 只读查询:仅需有效会话(会话已是链上已证管理员)。写动作不属此档。 / Read-only query: only a valid session is required (the session is already a certified administrator on the chain). Writing actions does not belong to this file.
        Session,
        /// 本地写:会话 + WebAuthn passkey 断言;只改 onstate 本地库、不产生 extrinsic。 / Local write: session + WebAuthn passkey assertions; only change onstate local library, do not generate extrinsic.
        Passkey,
        /// 链上写:会话 + passkey + 冷钱包对真实链载荷签名(signer ∈ 本机构链上 Active 集合)。 / On-chain writes require a session, a passkey, and a cold-wallet signature over the actual chain payload; the signer must belong to this institution's on-chain Active set.
        PasskeyColdSign,
    }

    /// 管理端动作类型(Tier 中性命名,决策②)。 / Management-end action type (Tier neutral naming, decision-making 2).
    ///
    /// 注册局动作按分层命名——Governing = Tier1 创世注册局自身(本期 = 联邦注册局), / The actions of the registry are named hierarchically - Governance = Tier1 Genesis Registry itself (this issue = Federal Registry),
    /// Subordinate = 其供给的 Tier2 下级注册局(本期 = 市注册局)。命名与具体机构码解耦, / Subordinate = Tier2 sub-registry provided by it (current period = municipal registry). The naming is decoupled from the specific institutional code,
    /// 鉴权边界经 `is_tier1_registry` 谓词裁决,不再字面绑定 FRG/CREG。 / The authentication boundary is no longer literally bound to FRG/CREG by the predicate `is_tier1_registry`.
    #[derive(Debug, Clone, Serialize, PartialEq, Eq)]
    #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
    pub enum AdminActionType {
        InstitutionCreate,
        InstitutionUpdate,
        InstitutionCreateAccount,
        InstitutionDeleteAccount,
        InstitutionUploadDocument,
        InstitutionDeleteDocument,
        /// 本节点解除当前机构绑定;解绑后必须重新扫码登录并绑定机构。 / This node unbinds the current institution; after unbinding, you must re-scan the code to log in and bind the institution.
        NodeBindingUnbind,
        // ───────── 立法与表决(卡 20260630-onstate-legislation-console-framework)───────── / ───────── Legislation and voting (card 20260630-onstate-legislation-console-framework)─────────
        // 全部产生链上交易(提交 extrinsic / 改提案状态),归 PasskeyColdSign 特殊档。 / All on-chain transactions (submit extrinsic / change proposal status) and return to PasskeyColdSign special files.
        /// 发起立法(新法)法律案。 / Initiate legislation (new law) laws.
        ProposeEnactLaw,
        /// 发起修法法律案。 / Launch a law-refinding case.
        ProposeAmendLaw,
        /// 发起废法法律案。 / Initiate a legal case to abolish the law.
        ProposeRepealLaw,
        /// 代表机构表决（管理员按当前机构席位投票）。 / Vote on behalf of the agency (administrator votes according to the current seat of the institution).
        CastRepresentativeVote,
        /// 特别案立法公投。 / Legislative referendum on special cases.
        CastReferendumVote,
        /// 行政签署 / 否决(总统/省长/市长;另线程接入)。 / Administrative signature/veto (President/Governor/Mayor; another thread access).
        ExecutiveSign,
        /// 三人会签救济(院长 + 参议长 + 众议长;另线程接入)。 / Three people will sign the relief (President + Speaker of the Council + Speaker of the House of Representatives; another thread access).
        OverrideSign,
        /// 护宪大法官终审(修宪;另线程接入)。 / The constitutional justice's final trial (constitutional amendment; another thread access).
        GuardVote,
        /// 发起任免案(政府;Phase 4 接入)。 / Launch the appointment and dismissal case (government; Phase 4 access).
        ProposePersonnel,
        /// 发起预算案(政府;Phase 4 接入)。 / Launch the budget (government; Phase 4 access).
        ProposeBudget,
        /// 注册局推送公民身份上链(prepare 生成公民待签载荷 + complete 验签绑定, / The registry pushes the citizenship on-chain (prepare to generate the citizen's signature payload + complete signature verification binding,
        /// 公民上链操作：一次 Passkey 后进入短期业务操作会话，最终链签独立完成。 / Citizen on-chain operation: enter the short-term business operation session after a Passkey, and finally complete the chain signature independently.
        CitizenOnchainPush,
        /// 模块扩展动作必须有实际登记及所属模块授权；不能自行降为只会话写入。 / Module extension actions require an actual registration and authorization from their owning module; they cannot downgrade themselves to session-only writes.
        #[serde(untagged)]
        Module(String),
    }

    // JSON与公开调度共用原解析器；模块字符串不能绕过已撤销动作名的拒绝规则。 / JSON and public dispatch share the original parser; module strings cannot bypass rejection of revoked action names.
    impl<'de> Deserialize<'de> for AdminActionType {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let action = String::deserialize(deserializer)?;
            parse_action_type(&action).map_err(|_| serde::de::Error::custom("unknown action_type"))
        }
    }

    impl AdminActionType {
        pub fn as_str(&self) -> &str {
            match self {
                Self::InstitutionCreate => "INSTITUTION_CREATE",
                Self::InstitutionUpdate => "INSTITUTION_UPDATE",
                Self::InstitutionCreateAccount => "INSTITUTION_CREATE_ACCOUNT",
                Self::InstitutionDeleteAccount => "INSTITUTION_DELETE_ACCOUNT",
                Self::InstitutionUploadDocument => "INSTITUTION_UPLOAD_DOCUMENT",
                Self::InstitutionDeleteDocument => "INSTITUTION_DELETE_DOCUMENT",
                Self::NodeBindingUnbind => "NODE_BINDING_UNBIND",
                Self::ProposeEnactLaw => "PROPOSE_ENACT_LAW",
                Self::ProposeAmendLaw => "PROPOSE_AMEND_LAW",
                Self::ProposeRepealLaw => "PROPOSE_REPEAL_LAW",
                Self::CastRepresentativeVote => "CAST_REPRESENTATIVE_VOTE",
                Self::CastReferendumVote => "CAST_REFERENDUM_VOTE",
                Self::ExecutiveSign => "EXECUTIVE_SIGN",
                Self::OverrideSign => "OVERRIDE_SIGN",
                Self::GuardVote => "GUARD_VOTE",
                Self::ProposePersonnel => "PROPOSE_PERSONNEL",
                Self::ProposeBudget => "PROPOSE_BUDGET",
                Self::CitizenOnchainPush => "CITIZEN_ONCHAIN_PUSH",
                Self::Module(name) => name.as_str(),
            }
        }

        /// 动作 → 鉴权档(穷尽 match,新增动作漏标编译失败=默认拒绝)。 / Map actions to authentication tiers with an exhaustive match; omitting a new action causes compilation failure, enforcing default denial.
        ///
        /// 三档 = 读 / 本地写 / 链上写。AdminActionType 全是写动作,故只落 Passkey / PasskeyColdSign / Three gears = read / write locally / write on the chain. AdminActionType is all written actions, so only Passkey / PasskeyColdSign
        /// 两档;只读查询归 Session,由 `require_admin_any` 会话门保障,不经 AdminActionType。 / Two files; read-only query belongs to Session, which is guaranteed by the `require_admin_any` session gate, without AdminActionType.
        pub fn auth_type(&self) -> AdminOperationAuth {
            match self {
                // 本地写(Passkey):只改 onstate 本地库,不产生 extrinsic。 / Local write (Passkey): only change the local library of onstate and do not generate extrinsic.
                Self::InstitutionUpdate
                | Self::InstitutionUploadDocument
                | Self::InstitutionDeleteDocument
                | Self::NodeBindingUnbind
                // 最终管理员链签就是该角色唯一钱包签名,创建阶段只额外一次 passkey。 / The final administrator chain signature is the role's sole wallet signature; the creation stage adds only one passkey check.
                | Self::CitizenOnchainPush => AdminOperationAuth::Passkey,
                // 链上操作：创建链签会话时一次Passkey，最终真实交易载荷一次冷签。 / On-chain operation: One Passkey when creating a chain signature session, and the final real transaction load is a cold signature.
                Self::InstitutionCreate
                | Self::InstitutionCreateAccount
                | Self::InstitutionDeleteAccount
                // 立法与表决:全部产生链上交易。 / Legislation and voting: all generate on-chain transactions.
                | Self::ProposeEnactLaw
                | Self::ProposeAmendLaw
                | Self::ProposeRepealLaw
                | Self::CastRepresentativeVote
                | Self::CastReferendumVote
                | Self::ExecutiveSign
                | Self::OverrideSign
                | Self::GuardVote
                | Self::ProposePersonnel
                | Self::ProposeBudget
                | Self::Module(_) => AdminOperationAuth::PasskeyColdSign,
            }
        }

        pub(crate) fn requires_module(&self) -> bool {
            matches!(self, Self::InstitutionCreate | Self::Module(_))
        }

        /// 本地目录治理/解绑使用原挑战协议但不冷签；其它本地写直接消费Passkey。 / Local directory governance/unbinding uses the original challenge protocol but does not sign cold; other local writing directly consumes Passkey.
        pub(crate) fn can_prepare(&self) -> bool {
            self.auth_type() == AdminOperationAuth::PasskeyColdSign || self.is_governance()
        }

        pub(crate) fn is_governance(&self) -> bool {
            matches!(self, Self::NodeBindingUnbind)
        }
    }

    pub fn parse_action_type(action_type: &str) -> Result<AdminActionType, axum::response::Response> {
        match action_type {
            "INSTITUTION_CREATE" => Ok(AdminActionType::InstitutionCreate),
            "INSTITUTION_UPDATE" => Ok(AdminActionType::InstitutionUpdate),
            "INSTITUTION_CREATE_ACCOUNT" => Ok(AdminActionType::InstitutionCreateAccount),
            "INSTITUTION_DELETE_ACCOUNT" => Ok(AdminActionType::InstitutionDeleteAccount),
            "INSTITUTION_UPLOAD_DOCUMENT" => Ok(AdminActionType::InstitutionUploadDocument),
            "INSTITUTION_DELETE_DOCUMENT" => Ok(AdminActionType::InstitutionDeleteDocument),
            "NODE_BINDING_UNBIND" => Ok(AdminActionType::NodeBindingUnbind),
            "PROPOSE_ENACT_LAW" => Ok(AdminActionType::ProposeEnactLaw),
            "PROPOSE_AMEND_LAW" => Ok(AdminActionType::ProposeAmendLaw),
            "PROPOSE_REPEAL_LAW" => Ok(AdminActionType::ProposeRepealLaw),
            "CAST_REPRESENTATIVE_VOTE" => Ok(AdminActionType::CastRepresentativeVote),
            "CAST_REFERENDUM_VOTE" => Ok(AdminActionType::CastReferendumVote),
            "EXECUTIVE_SIGN" => Ok(AdminActionType::ExecutiveSign),
            "OVERRIDE_SIGN" => Ok(AdminActionType::OverrideSign),
            "GUARD_VOTE" => Ok(AdminActionType::GuardVote),
            "PROPOSE_PERSONNEL" => Ok(AdminActionType::ProposePersonnel),
            "PROPOSE_BUDGET" => Ok(AdminActionType::ProposeBudget),
            "CITIZEN_ONCHAIN_PUSH" => Ok(AdminActionType::CitizenOnchainPush),
            // 旧注册局名不是模块扩展动作，也不作为新名称的兼容别名。 / The old registry name is not a module extension, nor is it a compatible alias for the new name.
            other
                if !matches!(
                    other,
                    "CREATE_CITY_REGISTRY"
                        | "DELETE_CITY_REGISTRY"
                        | "CREATE_SUBORDINATE_REGISTRY"
                        | "DELETE_SUBORDINATE_REGISTRY"
                ) && !other.is_empty()
                    && other.len() <= 128
                    && other
                        .bytes()
                        .all(|v| v.is_ascii_uppercase() || v.is_ascii_digit() || v == b'_') =>
            {
                Ok(AdminActionType::Module(other.to_string()))
            }
            _ => Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "unknown action_type",
            )),
        }
    }

    pub(crate) fn ensure_action_role_allowed(
        ctx: &AdminAuthContext,
        action_type: &AdminActionType,
    ) -> Result<(), axum::response::Response> {
        if matches!(
            action_type,
            AdminActionType::InstitutionCreate
                | AdminActionType::CitizenOnchainPush
                | AdminActionType::InstitutionUpdate
                | AdminActionType::InstitutionUploadDocument
                | AdminActionType::InstitutionDeleteDocument
        ) {
            crate::authorization::rules::ensure_registry_admin(ctx)?;
        }
        Ok(())
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        auth_tests!(authentication_operation_auth);
    }
}
/// 管理员结构化表读写，唯一持久化入口。 / Administrator structured table reading and writing, the only persistent entrance.
pub mod repo {
    //! 读写登录挑战、会话、机构绑定及安全动作记录。 / Read and write login challenges, sessions, institutional binding and security action records.

    use onpsql::db::SqlConnection;
    use chrono::Utc;
    use sha2::{Digest, Sha256};

    use crate::authentication::login::{
        AdminInstitutionCandidate, AdminSession, LoginSignRequest, NodeBindingChallenge,
        NodeInstitutionBinding, QrLoginResultRecord,
    };
    use crate::authentication::security_model::{AdminActionChallenge, AdminSecurityGrant};
    pub use onpsql::institution::authentication::{
        get_active_node_binding_conn,
        lock_node_binding_conn,
        upsert_active_node_binding_conn,
        deactivate_active_node_binding_conn,
        delete_admin_runtime_state_conn,
        delete_all_admin_sessions_conn,
        cleanup_security_state_conn,
        cleanup_login_state_conn,
        cleanup_admin_sessions_conn,
        insert_node_binding_challenge_conn,
        upsert_action_challenge_conn,
        insert_security_grant_conn,
        insert_login_sign_request_conn,
        insert_qr_login_result_conn,
        resolve_binding_candidate_metadata_conn,
    };
    use crate::Db;

    /// 只补齐候选机构的展示元数据。该函数禁止写入任何授权作用域。 / Only complete the display metadata of the candidate institution. This function prohibits writing to any authorization scope.
    pub(crate) fn hydrate_candidate_institution_metadata_conn(
        conn: &mut impl postgres::GenericClient,
        candidate: &mut AdminInstitutionCandidate,
    ) -> Result<bool, String> {
        let Some(cid_number) = candidate
            .institution_cid_number
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
        else {
            return Err("binding candidate institution_cid_number is required".to_string());
        };
        let Some((cid_number, full_name, short_name, _, _, _, full_name_zh, short_name_zh, full_name_en, short_name_en)) =
            resolve_binding_candidate_metadata_conn(conn, cid_number.as_str())?
        else {
            return Ok(false);
        };
        let changed = candidate.institution_cid_number.as_deref() != Some(cid_number.as_str())
            || candidate.full_name != full_name
            || candidate.short_name != short_name
            || candidate.full_name_zh != full_name_zh
            || candidate.short_name_zh != short_name_zh
            || candidate.full_name_en != full_name_en
            || candidate.short_name_en != short_name_en;
        candidate.institution_cid_number = Some(cid_number);
        candidate.full_name = full_name;
        candidate.short_name = short_name;
        candidate.full_name_zh = full_name_zh;
        candidate.short_name_zh = short_name_zh;
        candidate.full_name_en = full_name_en;
        candidate.short_name_en = short_name_en;

        Ok(changed)
    }

    /// 授权作用域无法确定时的错误前缀。 / Error prefix when the authorization scope cannot be determined.
    ///
    /// 用于把「业务前置条件不满足」与「数据库故障」分开:前者重试永远不会成功,必须给出 / It is used to separate "business preconditions are not met" from "database failure": the former will never succeed in retrying and must be given
    /// 可操作原因,不能报成「保存失败,请稍后重试」。识别方在 / The reason for the operation cannot be reported as "save failed, please try again later". The identification party is in
    /// `authentication::login::onchain_gate`,与 `qr_login` 的 `http:<kind>:` 前缀约定同源。 / `authentication::login::onchain_gate` is the same as the `http:<kind>:` prefix of `qr_login`.
    pub(crate) const SCOPE_ERROR_PREFIX: &str = "scope:";

    pub fn active_node_binding(db: &Db) -> Result<Option<NodeInstitutionBinding>, String> {
        db.with_client(get_active_node_binding_conn)
    }

    /// 绑定确认、治理写入和实体投影共用事务锁；调用方必须持有数据库事务。 / Binding confirmation, governance writing and entity projection share the transaction lock; the caller must hold the database transaction.

    pub(crate) fn get_node_binding_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        binding_challenge_id: &str,
    ) -> Result<Option<NodeBindingChallenge>, String> {
        onpsql::institution::authentication::get_node_binding_challenge_conn(conn, binding_challenge_id)
    }

    pub(crate) fn consume_node_binding_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &NodeBindingChallenge,
    ) -> Result<(), String> {
        let count = conn.write_rows(onpsql::db::sql::auth::CONSUME_NODE_BINDING_CHALLENGE_CONN_UPDATE, &[&challenge.binding_challenge_id]).map_err(|e| format!("consume binding challenge failed: {e}"))?;
        if count != 1 {
            return Err("binding challenge missing or consumed".into());
        }
        Ok(())
    }

    pub(crate) fn insert_action_challenge(
        db: &Db,
        challenge: &AdminActionChallenge,
    ) -> Result<(), String> {
        let challenge = challenge.clone();
        db.with_client(move |conn| {
            cleanup_security_state_conn(conn, Utc::now())?;
            upsert_action_challenge_conn(conn, &challenge)
        })
    }

    /// 按 action_id 取挑战,同时以 actor_account_id 做先验隔离——只能读自己发起的挑战。 / Take the challenge according to action_id, and use actor_account_id to make a priori isolation - you can only read the challenge initiated by yourself.
    /// 非本人 action_id 直接当作不存在(返回 None),不在 DB 层暴露他人挑战。 / Non-personal action_id directly pretends not to exist (returns None), and does not expose other people's challenges at the DB layer.
    pub(crate) fn get_action_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        action_id: &str,
        actor_account_id: &str,
    ) -> Result<Option<AdminActionChallenge>, String> {
        onpsql::institution::authentication::get_action_challenge_conn(conn, action_id, actor_account_id)
    }

    /// 按 grant_id 取冷签授权,同时以 actor_account_id 做先验隔离——只能读自己持有的授权。 / Take the cold signature authorization according to grant_id, and use actor_account_id for a priori isolation - you can only read the authorization you hold.
    /// 非本人 grant_id 直接当作不存在(返回 None),不在 DB 层暴露他人授权。 / Non-personal grant_id directly pretends not to exist (returns None) and does not expose the authorization of others at the DB layer.
    pub(crate) fn get_security_grant_conn(
        conn: &mut impl postgres::GenericClient,
        grant_id: &str,
        actor_account_id: &str,
    ) -> Result<Option<AdminSecurityGrant>, String> {
        onpsql::institution::authentication::get_security_grant_conn(conn, grant_id, actor_account_id)
    }

    /// 调用方在同一绑定锁事务中完成机构匹配后保存挑战，不另开连接或提交事务。 / The caller saves the challenge after completing the institutional matching in the same binding lock transaction, and does not open a separate connection or submit the transaction.

    pub(crate) fn get_login_sign_request_conn(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
    ) -> Result<Option<LoginSignRequest>, String> {
        onpsql::institution::authentication::get_login_sign_request_conn(conn, challenge_id)
    }

    pub(crate) fn consume_login_sign_request_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &LoginSignRequest,
    ) -> Result<bool, String> {
        let payload =
            serde_json::to_value(challenge).map_err(|e| format!("encode login request failed: {e}"))?;
        let count = conn
            .write_rows(
                onpsql::db::sql::auth::CONSUME_LOGIN_SIGN_REQUEST_CONN_UPDATE,
                &[&challenge.challenge_id, &payload],
            )
            .map_err(|e| format!("update login request failed: {e}"))?;
        Ok(count == 1)
    }

    /// 会话只以原令牌SHA-256定位，JSON不存明文、空值占位或第二份哈希, / The session is only positioned with the original token SHA-256, and JSON does not store plaintext, empty value occupation or second hash,
    /// DB 被 dump 也拿不到可直接冒用的明文令牌(明文只在客户端 Cookie/请求头里)。 / DB is dumped and can't get a plaintext token that can be used directly (the plaintext is only in the client Cookie/request header).
    /// 令牌本身是高熵随机 UUID,无需加盐即可抵御彩虹表。 / The token itself is a high-entropy random UUID, which can resist the rainbow table without adding salt.
    pub(crate) fn admin_session_token_hash(raw_token: &str) -> String {
        hex::encode(Sha256::digest(raw_token.as_bytes()))
    }

    pub(crate) fn insert_admin_session_conn(
        conn: &mut impl postgres::GenericClient,
        session: &AdminSession,
    ) -> Result<(), String> {
        let token_hash = admin_session_token_hash(&session.token);
        let payload = serde_json::to_value(session).map_err(|error| format!("encode session failed: {error}"))?;
        onpsql::institution::authentication::save_session(conn, &token_hash, &payload)
    }

    pub(crate) fn delete_admin_session(db: &Db, token: &str) -> Result<(), String> {
        let token_hash = admin_session_token_hash(token.trim());
        db.with_client(move |conn| onpsql::institution::authentication::delete_session(conn, &token_hash))
    }

    pub(crate) fn get_admin_session_conn(
        conn: &mut impl postgres::GenericClient,
        token: &str,
    ) -> Result<Option<AdminSession>, String> {
        let token_hash = admin_session_token_hash(token);
        let raw = onpsql::institution::authentication::read_session(conn, &token_hash)?;
        let mut session = raw.and_then(|row| serde_json::from_value::<AdminSession>(row).ok());
        if let Some(session) = session.as_mut() {
            session.token = token.to_string();
        }
        Ok(session)
    }

    pub(crate) fn touch_admin_session_conn(
        conn: &mut impl postgres::GenericClient,
        session: &AdminSession,
    ) -> Result<(), String> {
        let token_hash = admin_session_token_hash(&session.token);
        onpsql::institution::authentication::touch_session(conn, &token_hash, session.last_active_at.timestamp_millis())
    }

    pub(crate) fn complete_passkey_setup_conn(
        conn: &mut impl postgres::GenericClient,
        ctx: &crate::authentication::login::AdminAuthContext,
    ) -> Result<(), String> {
        onpsql::institution::authentication::complete_passkey_setup(conn, &ctx.account_id, &ctx.person_cid, &ctx.wallet_epoch)
    }

    pub(crate) fn update_session_workspace_conn(
        conn: &mut impl postgres::GenericClient,
        token: &str,
        workspace: &crate::workspace::InstitutionWorkspace,
    ) -> Result<(), String> {
        let token_hash = admin_session_token_hash(token);
        let workspace = serde_json::to_value(workspace).map_err(|error| error.to_string())?;
        onpsql::institution::authentication::update_session_workspace(conn, &token_hash, &workspace)
    }

    /// 列出某机构当前有会话的去重管理员账户(链上集合复查用)。 / List the de-re-administrator accounts that an institution currently has a session (for on-chain collection review).

    pub(crate) fn get_qr_login_result_conn(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
    ) -> Result<Option<QrLoginResultRecord>, String> {
        onpsql::institution::authentication::get_qr_login_result_conn(conn, challenge_id)
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        auth_tests!(authentication_repo);
    }

    /// 节点看板只读取机构展示资料；该视图不含人员、岗位或登录授权。 / The node dashboard reads only institution display information; this view contains no personnel, roles, or login authorization.
    pub struct BindingInstitutionView {
        pub institution_code: String,
        pub institution_cid_number: Option<String>,
        pub full_name: Option<String>,
        pub short_name: Option<String>,
        pub full_name_zh: Option<String>,
        pub short_name_zh: Option<String>,
        pub full_name_en: Option<String>,
        pub short_name_en: Option<String>,
        pub scope_province_name: Option<String>,
        pub scope_city_name: Option<String>,
        pub scope_town_name: Option<String>,
    }
    pub fn candidate_for_binding_conn(
        conn: &mut impl postgres::GenericClient,
        binding: &NodeInstitutionBinding,
    ) -> Result<BindingInstitutionView, String> {
        let metadata = resolve_binding_candidate_metadata_conn(conn, &binding.institution_cid_number)?;
        let (province, city) =
            genesis::cid::number::cid_scope_codes(binding.institution_cid_number.as_bytes())?;
        let town = metadata.as_ref().map(|m| m.5.as_str());
        let (p, c, t) = crate::cid::china::area_display_names(
            std::str::from_utf8(&province).map_err(|_| "province invalid")?,
            Some(std::str::from_utf8(&city).map_err(|_| "city invalid")?),
            town,
        );
        Ok(BindingInstitutionView {
            institution_code: binding.institution_code.clone(),
            institution_cid_number: Some(binding.institution_cid_number.clone()),
            full_name: metadata.as_ref().and_then(|m| m.1.clone()),
            short_name: metadata.as_ref().and_then(|m| m.2.clone()),
            full_name_zh: metadata.as_ref().and_then(|m| m.6.clone()),
            short_name_zh: metadata.as_ref().and_then(|m| m.7.clone()),
            full_name_en: metadata.as_ref().and_then(|m| m.8.clone()),
            short_name_en: metadata.as_ref().and_then(|m| m.9.clone()),

            scope_province_name: (!p.is_empty()).then_some(p),
            scope_city_name: (!c.is_empty()).then_some(c),
            scope_town_name: (!t.is_empty()).then_some(t),
        })
    }
}
/// 管理员一次性安全授权模型(扫码签名挑战与 grant)。 / Models for one-time administrator security authorization: QR-signing challenges and grants.
pub mod security_model {
    //! 定义敏感动作扫码挑战和一次性安全授权模型。 / Define sensitive action scanning challenges and one-time security authorization models.

    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Serialize};

    use crate::authentication::operation_auth::AdminOperationAuth;

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct AdminActionChallenge {
        pub action_id: String,
        pub action_type: String,
        pub actor_account_id: String,
        pub person_cid: String,
        pub role_code: String,
        pub wallet_epoch: String,
        pub actor_institution_code: String,
        pub actor_cid_number: String,
        pub actor_province_name: String,
        #[serde(default)]
        pub actor_city_name: Option<String>,
        pub auth_type: AdminOperationAuth,
        pub target: String,
        pub payload_text: String,
        pub payload_hash: String,
        pub before_hash: String,
        pub after_hash: String,
        pub request_payload: serde_json::Value,
        pub issued_at: DateTime<Utc>,
        #[serde(with = "chrono::serde::ts_milliseconds")]
        pub expires_at: DateTime<Utc>,
        pub consumed: bool,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminSecurityGrant {
        pub(crate) grant_id: String,
        pub(crate) action_type: String,
        pub(crate) actor_account_id: String,
        pub(crate) person_cid: String,
        pub(crate) role_code: String,
        pub(crate) wallet_epoch: String,
        pub(crate) actor_institution_code: String,
        pub(crate) actor_cid_number: String,
        pub(crate) actor_province_name: String,
        #[serde(default)]
        pub(crate) actor_city_name: Option<String>,
        pub(crate) auth_type: AdminOperationAuth,
        pub(crate) target: String,
        pub(crate) payload_hash: String,
        pub(crate) issued_at: DateTime<Utc>,
        #[serde(with = "chrono::serde::ts_milliseconds")]
        pub(crate) expires_at: DateTime<Utc>,
        pub(crate) consumed: bool,
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        auth_tests!(authentication_security_model);
    }
}
