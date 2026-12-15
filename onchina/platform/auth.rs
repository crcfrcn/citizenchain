// Authentication, sessions and operation grants.

#[cfg(test)]
include!("tests/auth.rs");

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
    pub(crate) const OPERATION_TTL_SECONDS: i64 = primitives::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;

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
        // 治理动作走统一哈希域:signing_message(OP_SIGN_ONCHINA_CONFIRM, payload) / Governance action to unify hash domain: signing_message(OP_SIGN_ONCHINA_CONFIRM, payload)
        // = blake2_256(GMB || 0x20 || payload)。此前对裸 JSON 文本直签,无 GMB 前缀、 / = blake2_256(GMB || 0x20 || payload). Previously, the naked JSON text was signed directly, without GMB prefix,
        // 无 op_tag、不进 SIGN_OP_TAGS,域分离只靠 JSON 里一个 domain 字符串字段。 / No op_tag, no SIGN_OP_TAGS, domain separation only depends on a domain string field in JSON.
        let signing_bytes = primitives::sign::signing_message(
            primitives::sign::OP_SIGN_ONCHINA_CONFIRM,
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
                    domain: "onchina_admin_governance",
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
                    crate::qr::action_onchina_confirm(),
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
                let mut tx = conn.transaction().map_err(|e| format!("begin action commit failed: {e}"))?;
                repo::lock_node_binding_conn(&mut tx)?;
                // 同一挑战的并发提交串行化，绑定改变也不能与正式写入交错。 / Serialize concurrent submissions of the same challenge; binding changes must not interleave with the authoritative write either.
                tx.query_opt("SELECT payload_json->>'actionId' FROM challenge WHERE payload_json->>'actionId'=$1 AND payload_json->>'actorAccountId'=$2 FOR UPDATE", &[&challenge.action_id, &ctx.account_id])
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
            let mut tx = conn.transaction().map_err(|e| format!("begin grant consumption failed: {e}"))?;
            repo::lock_node_binding_conn(&mut tx)?;
            tx.query_opt("SELECT payload_json->>'grantId' FROM \"grant\" WHERE payload_json->>'grantId'=$1 AND payload_json->>'actorAccountId'=$2 FOR UPDATE", &[&grant_id, &ctx.account_id])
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
/// 平台管理员登录认证能力。 / Platform administrator login authentication ability.
pub mod login {
    //! 组织管理员登录模型、二维码认证、会话守卫及签名工具。 / Organize administrator login models, QR authentication, session guards, and signing utilities.

    mod guards {
        //! 校验已签发管理员会话，并向业务处理提供认证上下文。 / Validate an issued administrator session and provide authentication context to business handlers.

        #![allow(clippy::result_large_err)]

        use axum::http::{HeaderMap, StatusCode};
        use chrono::{Duration, Utc};
        use std::sync::atomic::{AtomicI64, Ordering};

        use crate::authentication::repo;
        use crate::*;

        use super::model::AdminAuthContext;

        /// 本地会话不授予当前资格；HTTP中间件及广播前复核最终块人员绑定、岗位与辖区。 / The local session does not grant the current qualification; HTTP middleware and pre-broadcast review of the final block personnel binding, position and jurisdiction.
        pub(crate) fn admin_session(
            state: &AppState,
            headers: &HeaderMap,
        ) -> Result<super::model::AdminSession, axum::response::Response> {
            let token = bearer_token(headers)
                .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 1002, "admin auth required"))?;
            let now = Utc::now();
            let idle_timeout_minutes = std::env::var("ONCHINA_ADMIN_IDLE_TIMEOUT_MINUTES")
                .ok()
                .and_then(|value| value.parse::<i64>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(10);
            static LAST_CLEANUP: AtomicI64 = AtomicI64::new(0);
            let last = LAST_CLEANUP.load(Ordering::Relaxed);
            let cleanup = now.timestamp() - last > 60
                && LAST_CLEANUP
                    .compare_exchange(last, now.timestamp(), Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok();
            let result = state.db.with_client(move |conn| {
                if cleanup {
                    repo::cleanup_admin_sessions_conn(conn, now, idle_timeout_minutes)?;
                }
                let Some(mut session) = repo::get_admin_session_conn(conn, &token)? else {
                    return Err("http:unauthorized:invalid access token".to_string());
                };
                let expired = now > session.expires_at
                    || (crate::chain_runtime::is_subordinate_registry(&session.institution_code)
                        && now > session.last_active_at + Duration::minutes(idle_timeout_minutes));
                if expired {
                    conn.execute(
                        "DELETE FROM session WHERE token_hash=$1",
                        &[&repo::admin_session_token_hash(&token)],
                    )
                    .map_err(|error| error.to_string())?;
                    return Err("http:unauthorized:access token expired".to_string());
                }
                // 节点归属只控制宿主初始化状态，不把其缓存操作者作为人员授权真源。 / Node attribution only controls the initialization state of the host, and does not use its cache operator as a personnel authorized true source.
                if repo::get_active_node_binding_conn(conn)?.is_none() {
                    conn.execute(
                        "DELETE FROM session WHERE token_hash=$1",
                        &[&repo::admin_session_token_hash(&token)],
                    )
                    .map_err(|error| error.to_string())?;
                    return Err("http:unauthorized:invalid access token".to_string());
                }
                session.last_active_at = now;
                repo::touch_admin_session_conn(conn, &session)?;
                Ok(session)
            });
            result.map_err(|error| match error.as_str() {
                "http:unauthorized:invalid access token" => {
                    api_error(StatusCode::UNAUTHORIZED, 1002, "invalid access token")
                }
                "http:unauthorized:access token expired" => {
                    api_error(StatusCode::UNAUTHORIZED, 1002, "access token expired")
                }
                _ => api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    &format!("admin session failed: {error}"),
                ),
            })
        }

        /// 设置初始化、会话检查等入口使用有效会话，不要求已有凭证。 / Set initialization, session check and other entrances to use valid sessions, and existing credentials are not required.
        pub fn require_admin_session(
            state: &AppState,
            headers: &HeaderMap,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            admin_session(state, headers).map(|session| session_context(&session))
        }

        /// 本地就绪门不消费Passkey；完整HTTP入口先经中间件复核链上任职，处理函数保留原业务范围。 / The local readiness door does not consume Passkey; the complete HTTP entrance is served on the middleware review chain first, and the processing function retains the original business scope.
        pub fn require_admin_any(
            state: &AppState,
            headers: &HeaderMap,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let session = admin_session(state, headers)?;
            if session.setup_required {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    2003,
                    "passkey setup required",
                ));
            }
            Ok(session_context(&session))
        }

        pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<String> {
            let auth = headers.get("authorization")?.to_str().ok()?.trim();
            let token = auth.strip_prefix("Bearer ")?;
            if token.trim().is_empty() {
                return None;
            }
            Some(token.trim().to_string())
        }

        tokio::task_local! {
            static VERIFIED_ADMIN: (String, AdminAuthContext);
        }

        pub(super) async fn with_verified_admin<T>(
            token: String,
            ctx: AdminAuthContext,
            request: impl std::future::Future<Output = T>,
        ) -> T {
            VERIFIED_ADMIN.scope((token, ctx), request).await
        }

        fn session_context(session: &super::model::AdminSession) -> AdminAuthContext {
            VERIFIED_ADMIN.try_with(|(token, ctx)| {
                (token == &session.token).then(|| ctx.clone())
            }).ok().flatten().unwrap_or_else(|| session.context())
        }

        async fn current_roles_at(
            state: &AppState,
            ctx: &AdminAuthContext,
            view: &crate::chain_runtime::FinalizedChainView,
        ) -> Result<Vec<super::model::AdminRole>, String> {
            let identity = crate::chain_runtime::identity_from_binding_parts(
                &ctx.institution_code, Some(&ctx.institution_cid_number),
            )?;
            let assignments = crate::institutions::fetch_active_assignments_at(
                &identity, view, Some(&ctx.account_id),
            ).await?;
            if !super::wallet::valid_epoch(&state.db, view, ctx).await?
            {
                return Ok(Vec::new());
            }
            let mut local = crate::local_roles::memberships(&state.db, &ctx.institution_cid_number, &ctx.person_cid)?;
            if !assignments.iter().any(|a| ctx.matches_assignment(a)) {
                return Ok(local);
            }
            let snapshot = crate::institutions::registration_snapshot_at(&ctx.institution_cid_number, view).await?;
            let chain_roles: Result<Vec<_>, String> = assignments.into_iter().filter(|assignment| ctx.matches_assignment(assignment))
                .map(|assignment| {
                    let (province, city, town) = crate::chain_runtime::role_scope(
                        &snapshot.institution.institution_code,
                        &ctx.institution_cid_number,
                        &assignment.role_code,
                        &snapshot.institution.town_code,
                    )?;
                    Ok(super::model::AdminRole { code: assignment.role_code, province, city, town })
                }).collect();
            local.extend(chain_roles?);
            Ok(local)
        }

        fn assignment_error(error: String) -> axum::response::Response {
            tracing::warn!(%error, "read current assignment failed");
            api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "current assignment unavailable")
        }

        fn revoked() -> axum::response::Response {
            api_error(StatusCode::UNAUTHORIZED, 1002, "current person assignment changed")
        }

        #[cfg(test)]
        fn fixture_context(state: &AppState, ctx: &AdminAuthContext) -> Option<Result<AdminAuthContext, axum::response::Response>> {
            let fixture = state.db.role_snapshot.lock().ok()?.clone()?;
            Some(if (&ctx.account_id, &ctx.person_cid, &ctx.wallet_epoch, &ctx.institution_cid_number, &ctx.institution_code)
                == (&fixture.account_id, &fixture.person_cid, &fixture.wallet_epoch, &fixture.institution_cid_number, &fixture.institution_code) && !fixture.roles.is_empty() {
                Ok(fixture)
            } else {
                Err(revoked())
            })
        }

        /// 机构会话的授权范围只从当前最终块的任职派生。 / Derive institutional authority from current finalized assignments.
        pub(crate) async fn current_context(
            state: &AppState,
            ctx: &AdminAuthContext,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            current_context_with_view(state, ctx).await.map(|(context, _)| context)
        }

        pub(super) async fn current_context_with_view(
            state: &AppState,
            ctx: &AdminAuthContext,
        ) -> Result<(AdminAuthContext, Option<crate::chain_runtime::FinalizedChainView>), axum::response::Response> {
            #[cfg(test)]
            if let Some(fixture) = fixture_context(state, ctx) {
                return fixture.map(|context| (context, None));
            }
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(assignment_error)?;
            let roles = current_roles_at(state, ctx, &view).await.map_err(assignment_error)?;
            if roles.is_empty() {
                return Err(revoked());
            }
            Ok((ctx.clone().with_roles(roles), Some(view)))
        }

        pub(crate) async fn current_chain_context(
            state: &AppState, ctx: &AdminAuthContext,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let current = current_context(state, ctx).await?;
            let roles: Vec<_> = current.roles.iter().filter(|role| !crate::local_roles::is_local(&role.code)).cloned().collect();
            if roles.is_empty() { return Err(revoked()); }
            Ok(current.with_roles(roles))
        }

        pub(crate) async fn validate_current_assignment(
            state: &AppState,
            ctx: &AdminAuthContext,
        ) -> Result<(), axum::response::Response> {
            current_context(state, ctx).await.map(|_| ())
        }

        /// 从完整满足操作权限的有效岗位中选择，明确指定的岗位必须独立满足条件。 / Select an eligible role, requiring a specified role to qualify on its own.
        pub(super) async fn permission_context(
            state: &AppState,
            ctx: &AdminAuthContext,
            module: Option<&[u8]>,
            action: Option<u32>,
            requested: Option<&str>,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let allows = |p: &entitybase::RoleBusinessPermission<Vec<u8>, Vec<u8>, Vec<u8>>| {
                p.role_subject.cid_number == ctx.institution_cid_number.as_bytes()
                    && p.operation == entitybase::RolePermissionOperation::Propose
                    && module.is_none_or(|m| p.business_action_id.module_tag == m)
                    && action.is_none_or(|a| p.business_action_id.action_code == a)
            };
            let select = |current: &AdminAuthContext, codes: &[String]| {
                let roles: Vec<_> = current.roles.iter().filter(|role| {
                    requested.is_none_or(|code| code == role.code)
                        && (ctx.roles.is_empty() || ctx.roles.iter().any(|candidate| candidate.code == role.code))
                        && codes.contains(&role.code)
                }).cloned().collect();
                if roles.is_empty() {
                    Err(api_error(StatusCode::FORBIDDEN, 1003, "当前岗位没有该业务发起权限"))
                } else {
                    Ok(current.clone().with_roles(roles))
                }
            };
            #[cfg(test)]
            if let Some(fixture) = fixture_context(state, ctx) {
                let current = fixture?;
                let codes: Vec<_> = state.db.role_permissions.lock()
                    .map_err(|_| assignment_error("test permissions unavailable".into()))?
                    .iter().filter(|p| allows(p))
                    .map(|p| String::from_utf8_lossy(&p.role_subject.role_code).into_owned())
                    .collect();
                return select(&current, &codes);
            }
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(assignment_error)?;
            let roles = current_roles_at(state, ctx, &view).await.map_err(assignment_error)?;
            if roles.is_empty() {
                return Err(revoked());
            }
            let snapshot = crate::institutions::registration_snapshot_at(&ctx.institution_cid_number, &view)
                .await.map_err(assignment_error)?;
            let codes: Vec<_> = snapshot.permissions.iter().filter(|(_, permissions)| {
                permissions.iter().any(|p| allows(p) && (module.is_some() || p.business_action_id.module_tag == snapshot.module_tag()))
            }).map(|(role, _)| String::from_utf8_lossy(role).into_owned()).collect();
            select(&ctx.clone().with_roles(roles), &codes)
        }

        pub async fn select_permission_role(
            state: &AppState,
            ctx: &AdminAuthContext,
            module: Option<&[u8]>,
            action: Option<u32>,
            requested: Option<&str>,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let current = permission_context(state, ctx, module, action, requested).await?;
            current.roles.first().and_then(|role| current.for_role(&role.code))
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前岗位没有该业务发起权限"))
        }

        /// 注册局人员及机构办理以当前专员任职为准。
        pub async fn registry_commissioner_context(
            state: &AppState,
            ctx: &AdminAuthContext,
            requested: Option<&str>,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            crate::authorization::rules::ensure_registry_admin(ctx)?;
            let current = current_context(state, ctx).await?;
            let roles: Vec<_> = current.roles.iter().filter(|role| {
                requested.is_none_or(|code| code == role.code)
                    && ctx.roles.iter().any(|candidate| candidate.code == role.code)
                    && primitives::institution_constraints::is_registry_commissioner_role(
                        ctx.institution_cid_number.as_bytes(), role.code.as_bytes(),
                    )
            }).cloned().collect();
            if roles.is_empty() {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前人员没有有效的注册局专员任职"));
            }
            Ok(current.with_roles(roles))
        }

        pub(super) async fn citizen_occupy_context(
            state: &AppState,
            ctx: &AdminAuthContext,
            requested: Option<&str>,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let current = registry_commissioner_context(state, ctx, requested).await?;
            if !crate::authorization::get_visible_scope(&current).can_write {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前注册局缺少有效办理辖区"));
            }
            Ok(current)
        }

        pub async fn select_citizen_occupy_role(
            state: &AppState,
            ctx: &AdminAuthContext,
            requested: Option<&str>,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let current = citizen_occupy_context(state, ctx, requested).await?;
            match current.roles.as_slice() {
                [] => Err(api_error(StatusCode::FORBIDDEN, 1003, "当前登录无办理权限")),
                [_] => Ok(current),
                _ => Err(api_error(StatusCode::BAD_REQUEST, 1001, "请选择本次办理岗位")),
            }
        }

        pub async fn validate_selected_permission(
            state: &AppState,
            ctx: &AdminAuthContext,
            module: Option<&[u8]>,
            action: Option<u32>,
        ) -> Result<(), axum::response::Response> {
            select_permission_role(state, ctx, module, action, None).await.map(|_| ())
        }
    }
    mod handler {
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
            if request.uri().path() == "/api/admin/chain/submit" {
                return next.run(request).await;
            }
            let mut context = match super::guards::current_context(&state, &context).await {
                Ok(context) => context,
                Err(response) => return response,
            };
            let path = request.uri().path();
            if context.roles.iter().all(|role| crate::local_roles::is_local(&role.code)) {
                let read = matches!(*request.method(), axum::http::Method::GET | axum::http::Method::HEAD);
                let allowed = bootstrap
                    || path.starts_with("/api/admin/auth/")
                    || (read && (path == "/api/admin/institution/local-roles"));
                let profile = read && (path == "/api/admin/own-institution"
                    || path.strip_prefix("/api/institutions/") == Some(context.institution_cid_number.as_str()))
                    && crate::local_roles::permissions(&state.db, &context)
                        .is_ok_and(|permissions| crate::local_roles::profile_allowed(&permissions));
                if !allowed && !profile {
                    return api_error(StatusCode::FORBIDDEN, 1003, "链下岗位未获准访问此功能");
                }
            }
            let local_write = !matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS")
                && (path.starts_with("/api/institutions/")
                    && (request.method() == axum::http::Method::PATCH
                        || path.contains("/docs")
                        || path.contains("legal-representative/photo"))
                    || path.starts_with("/api/admin/citizens/")
                        && (path.ends_with("/edit") || path.contains("/documents")));
            if local_write {
                let permission = if path.starts_with("/api/admin/citizens/")
                    || matches!(context.institution_code.as_str(), "FRG" | "CREG")
                {
                    super::guards::registry_commissioner_context(&state, &context, None).await
                } else {
                    super::guards::permission_context(
                        &state,
                        &context,
                        None,
                        Some(entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE),
                        None,
                    )
                    .await
                };
                context = match permission {
                    Ok(context) => context,
                    Err(response) => return response,
                };
            }
            let Some(token) = bearer_token(request.headers()) else {
                return api_error(StatusCode::UNAUTHORIZED, 1002, "admin auth required");
            };
            super::guards::with_verified_admin(token, context, next.run(request)).await
        }

        pub(crate) async fn admin_auth_check(
            State(state): State<AppState>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            let session = match admin_session(&state, &headers) {
                Ok(session) => session,
                Err(response) => return response,
            };
            let (ctx, view) = match super::guards::current_context_with_view(&state, &session.context()).await {
                Ok(ctx) => ctx,
                Err(response) => return response,
            };
            let role_codes = ctx.role_codes();
            let local_permissions = if role_codes.iter().any(|code| crate::local_roles::is_local(code)) {
                crate::local_roles::permissions(&state.db, &ctx).unwrap_or_default()
            } else { Vec::new() };
            let scope_province_names = ctx.province_names();
            let occupy_roles = super::guards::citizen_occupy_context(&state, &ctx, None)
                .await.map(|current| current.roles).unwrap_or_default();
            let capabilities = session.capabilities;
            let workspace = session.workspace.clone();
            let (family_name, given_name) = if let Some(view) = &view {
                super::super::header_person_name(&state.db, view, &ctx.person_cid).await
            } else {
                Default::default()
            };
            let institution_cid = ctx.institution_cid_number.clone();
            let short_name = state.db.with_client(move |conn| {
                super::super::repo::resolve_binding_candidate_metadata_conn(conn, &institution_cid)
                    .map(|metadata| metadata.and_then(|row| row.2))
            }).unwrap_or_else(|_| {
                tracing::warn!("session header institution name unavailable");
                None
            });
            ([(axum::http::header::CACHE_CONTROL, "no-store")], Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: AdminAuthOutput {
                    setup_required: session.setup_required,
                    ok: true,
                    wallet_epoch: ctx.wallet_epoch,
                    person_cid: ctx.person_cid,
                    role_codes,
                    local_permissions,
                    occupy_roles,
                    scope_province_names,
                    account_id: ctx.account_id,
                    institution_cid_number: ctx.institution_cid_number,
                    institution_code: ctx.institution_code,
                    admin_level: ctx.admin_level,
                    capabilities,
                    workspace,
                    family_name,
                    given_name,
                    scope_province_name: ctx.scope_province_name,
                    scope_city_name: ctx.scope_city_name,
                    scope_town_name: ctx.scope_town_name,
                    short_name,
                },
            }))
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
    }
    mod model {
        //! 定义登录挑战、签名请求、管理员会话和接口响应模型。 / Define login challenges, signing requests, administrator sessions, and API response models.

        use chrono::{DateTime, Utc};
        use serde::{Deserialize, Serialize};

        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct LoginSignRequest {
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
        pub(crate) struct AdminSession {
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub(crate) wallet_epoch: String,
            pub(crate) person_cid: String,
            /// 明文只来自本次请求，Serde不写入数据库；定位键另存原SHA-256。 / The plaintext only comes from this request, and Serde does not write to the database; the location key saves the original SHA-256.
            #[serde(skip)]
            pub(crate) token: String,
            pub(crate) account_id: String,
            pub(crate) institution_code: String,
            /// 本次所选准确机构；受保护请求和广播前复核人员绑定及有效任职。 / The accurate institution selected this time; the protected request and the pre-broadcast review personnel bind and serve effectively.
            pub(crate) institution_cid_number: String,
            pub(crate) admin_level: Option<String>,
            pub(crate) family_name: String,
            pub(crate) given_name: String,
            pub(crate) short_name: Option<String>,
            pub(crate) capabilities: crate::modules::capability::CapabilitySet,
            pub(crate) workspace: crate::workspace::InstitutionWorkspace,
            /// 首次密钥设置未完成时，只允许初始化通路；不保存凭证副本。 / When the first key setting is not completed, only the initialization path is allowed; the copy of the certificate is not saved.
            pub(crate) setup_required: bool,
            #[serde(with = "chrono::serde::ts_milliseconds")]
            pub(crate) expires_at: DateTime<Utc>,
            #[serde(with = "chrono::serde::ts_milliseconds")]
            pub(crate) last_active_at: DateTime<Utc>,
        }

        impl AdminSession {
            pub(crate) fn new(
                token: String,
                now: DateTime<Utc>,
                admin: AdminIdentifyOutput,
            ) -> Self {
                Self {
                    token,
                    expires_at: now + chrono::Duration::hours(8),
                    last_active_at: now,
                    wallet_epoch: admin.wallet_epoch,
                    person_cid: admin.person_cid,
                    account_id: admin.account_id,
                    institution_code: admin.institution_code,
                    institution_cid_number: admin.institution_cid_number,
                    admin_level: admin.admin_level,
                    family_name: admin.family_name,
                    given_name: admin.given_name,
                    short_name: admin.short_name,
                    capabilities: admin.capabilities,
                    workspace: admin.workspace,
                    setup_required: admin.setup_required,
                }
            }

            pub(crate) fn context(&self) -> AdminAuthContext {
                AdminAuthContext {
                    wallet_epoch: self.wallet_epoch.clone(),
                    person_cid: self.person_cid.clone(),
                    roles: Vec::new(),
                    account_id: self.account_id.clone(),
                    institution_code: self.institution_code.clone(),
                    institution_cid_number: self.institution_cid_number.clone(),
                    admin_level: self.admin_level.clone(),
                    family_name: self.family_name.clone(),
                    given_name: self.given_name.clone(),
                    scope_province_name: None,
                    scope_city_name: None,
                    scope_town_name: None,
                    short_name: self.short_name.clone(),
                }
            }

            pub(crate) fn identify(&self, ctx: &AdminAuthContext) -> AdminIdentifyOutput {
                AdminIdentifyOutput {
                    wallet_epoch: self.wallet_epoch.clone(),
                    person_cid: self.person_cid.clone(),
                    role_codes: ctx.role_codes(),
                    account_id: self.account_id.clone(),
                    institution_code: self.institution_code.clone(),
                    institution_cid_number: self.institution_cid_number.clone(),
                    admin_level: self.admin_level.clone(),
                    family_name: self.family_name.clone(),
                    given_name: self.given_name.clone(),
                    scope_province_names: ctx.province_names(),
                    scope_province_name: ctx.scope_province_name.clone(),
                    scope_city_name: ctx.scope_city_name.clone(),
                    scope_town_name: ctx.scope_town_name.clone(),
                    short_name: self.short_name.clone(),
                    capabilities: self.capabilities,
                    workspace: self.workspace.clone(),
                    setup_required: self.setup_required,
                }
            }
        }

        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub struct AdminInstitutionCandidate {
            pub candidate_id: String,
            pub person_cid: String,
            pub role_code: String,
            pub role_name: String,
            pub institution_code: String,
            pub admin_level: Option<String>,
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

        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub struct NodeInstitutionBinding {
            pub binding_id: String,
            /// 绑定只持久化链上身份键；名称和行政权限禁止写入绑定表，使用时从各自真源派生。 / Persist only on-chain identity keys in the binding; names and administrative permissions must not enter the binding table and are derived from their own authoritative sources when used.
            pub candidate_id: String,
            pub institution_code: String,
            pub institution_cid_number: String,
            pub bound_account_id: String,
            pub bound_at: DateTime<Utc>,
            pub status: String,
        }

        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct NodeBindingChallenge {
            pub(crate) binding_challenge_id: String,
            pub(crate) account_id: String,
            pub(crate) candidates: Vec<AdminInstitutionCandidate>,
            #[serde(with = "chrono::serde::ts_milliseconds")]
            pub(crate) expires_at: DateTime<Utc>,
            pub(crate) consumed: bool,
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

        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct AdminAuthContext {
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub wallet_epoch: String,
            pub person_cid: String,
            pub roles: Vec<AdminRole>,
            pub account_id: String,
            /// 当前会话绑定的准确机构 CID；机构码只负责分类，不能代替机构唯一身份。 / The exact institution CID bound to this session; the institution code classifies institutions and cannot replace their unique identity.
            pub institution_cid_number: String,
            /// 所属机构码(3/4 字符文本,前端据此渲染工作台入口与能力)。 / Belonging agency code (3/4 character text, the front-end renders the workbench entrance and ability according to it).
            pub institution_code: String,
            /// 行政层级标签(NATIONAL/PROVINCE/CITY/TOWN);私权法人/非法人无层级为 None。 / Administrative hierarchy label (NATIONAL/PROVINCE/CITY/TOWN); private legal person/unincorporated person has no hierarchy of None.
            pub admin_level: Option<String>,
            pub family_name: String,
            pub given_name: String,
            pub scope_province_name: Option<String>,
            /// 市级及以下机构有值：登记的市（用于列表按市过滤、生成时强制锁定）。 / Institutions at the municipal level and below have value: registered cities (used to filter the list by city, forced pinned when generating).
            pub scope_city_name: Option<String>,
            /// 镇级机构有值：登记的镇（用于列表按镇过滤、生成时强制锁定）。 / Town-level institutions have values: registered towns (used to filter the list by town and force pinned when generating).
            pub scope_town_name: Option<String>,
            /// 当前管理员所属机构简称,字段名与 subjects.short_name 保持唯一命名。 / The abbreviation of the current administrator's institution, the field name and subjects.short_name are uniquely named.
            pub short_name: Option<String>,
        }

        #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct AdminRole {
            pub code: String,
            pub province: Option<String>,
            pub city: Option<String>,
            pub town: Option<String>,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminAuthOutput {
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub(crate) wallet_epoch: String,
            pub(crate) person_cid: String,
            pub(crate) role_codes: Vec<String>,
            pub(crate) local_permissions: Vec<String>,
            pub(crate) occupy_roles: Vec<AdminRole>,
            pub(crate) scope_province_names: Vec<String>,
            pub(crate) setup_required: bool,
            pub(crate) ok: bool,
            pub(crate) account_id: String,
            pub(crate) institution_cid_number: String,
            pub(crate) institution_code: String,
            pub(crate) admin_level: Option<String>,
            /// 机构能力位(后端单源,前端据此渲染工作台入口)。 / Institutional capability position (back-end single source, front-end rendering workbench entrance according to it).
            pub(crate) capabilities: crate::modules::capability::CapabilitySet,
            /// 当前机构工作台清单,用于前端按机构类型挂载 UI。 / The current institutional workbench list is used for the front-end to mount UI by institutional type.
            pub(crate) workspace: crate::workspace::InstitutionWorkspace,
            pub(crate) family_name: String,
            pub(crate) given_name: String,
            pub(crate) scope_province_name: Option<String>,
            pub(crate) scope_city_name: Option<String>,
            pub(crate) scope_town_name: Option<String>,
            pub(crate) short_name: Option<String>,
        }

        #[derive(Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminIdentifyOutput {
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub(crate) wallet_epoch: String,
            pub(crate) person_cid: String,
            pub(crate) role_codes: Vec<String>,
            pub(crate) scope_province_names: Vec<String>,
            pub(crate) setup_required: bool,
            pub(crate) account_id: String,
            /// 扫码登录成功后由节点激活绑定派生，禁止浏览器自报。 / Derive this from the node's activation binding after successful QR login; the browser must not supply its own value.
            pub(crate) institution_cid_number: String,
            pub(crate) institution_code: String,
            pub(crate) admin_level: Option<String>,
            /// 机构能力位(后端单源,前端据此渲染工作台入口)。 / Institutional capability position (back-end single source, front-end rendering workbench entrance according to it).
            pub(crate) capabilities: crate::modules::capability::CapabilitySet,
            /// 当前机构工作台清单,用于前端按机构类型挂载 UI。 / The current institutional workbench list is used for the front-end to mount UI by institutional type.
            pub(crate) workspace: crate::workspace::InstitutionWorkspace,
            pub(crate) family_name: String,
            pub(crate) given_name: String,
            pub(crate) scope_province_name: Option<String>,
            pub(crate) scope_city_name: Option<String>,
            pub(crate) scope_town_name: Option<String>,
            pub(crate) short_name: Option<String>,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminQrSignRequestInput {
            /// 管理员先出示的完整 QR_V1/k=5 钱包码；后端只从中读取规范 `b.account_id`。 / The administrator first shows the complete QR_V1/k=5 wallet code; the back-end only reads the specification `b.account_id` from it.
            pub(crate) identity_qr: String,
            pub(crate) origin: Option<String>,
            pub(crate) domain: Option<String>,
            pub(crate) session_id: Option<String>,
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
            pub(crate) challenge_id: String,
            pub(crate) session_id: String,
            pub(crate) candidate_cid: String,
            pub(crate) account_id: String,
            pub(crate) signature: String,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminQrResultQuery {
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

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct NodeBindingConfirmInput {
            pub(crate) binding_challenge_id: String,
            pub(crate) candidate_id: String,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct NodeBindingRequiredOutput {
            pub(crate) binding_challenge_id: String,
            pub(crate) account_id: String,
            pub(crate) candidates: Vec<AdminInstitutionCandidate>,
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

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminVerifyOutput {
            pub(crate) access_token: String,
            pub(crate) expires_at: i64,
            pub(crate) admin: AdminIdentifyOutput,
        }

        impl AdminAuthContext {
            pub fn role_codes(&self) -> Vec<String> {
                self.roles.iter().map(|role| role.code.clone()).collect()
            }

            pub fn province_names(&self) -> Vec<String> {
                let mut names: Vec<_> = self.roles.iter()
                    .filter_map(|role| role.province.clone()).collect();
                names.sort();
                names.dedup();
                names
            }

            pub fn with_roles(mut self, mut roles: Vec<AdminRole>) -> Self {
                roles.sort_by(|a, b| a.code.cmp(&b.code));
                roles.dedup_by(|a, b| a.code == b.code);
                self.roles = roles;
                let provinces = self.province_names();
                self.scope_province_name = (provinces.len() == 1).then(|| provinces[0].clone());
                self.scope_city_name = self.roles.iter().find_map(|role| role.city.clone());
                self.scope_town_name = self.roles.iter().find_map(|role| role.town.clone());
                self
            }

            pub fn for_role(&self, code: &str) -> Option<Self> {
                let role = self.roles.iter().find(|role| role.code == code)?.clone();
                Some(self.clone().with_roles(vec![role]))
            }

            pub fn role(&self) -> Option<&AdminRole> {
                match self.roles.as_slice() {
                    [role] => Some(role),
                    _ => None,
                }
            }

            pub(crate) fn matches_assignment(
                &self,
                a: &crate::institutions::InstitutionAssignmentView,
            ) -> bool {
                self.account_id == a.account_id
                    && self.person_cid == a.person_cid
            }
        }
    }
    mod wallet {
        use super::model::AdminAuthContext;
        use crate::{chain_identity, chain_runtime::FinalizedChainView, Db};

        pub(super) async fn valid_epoch(
            db: &Db,
            view: &FinalizedChainView,
            context: &AdminAuthContext,
        ) -> Result<bool, String> {
            Ok(observe(db, view, &context.person_cid, Some(&context.wallet_epoch)).await?
                .is_some())
        }

        pub(super) async fn current_epoch(
            db: &Db,
            view: &FinalizedChainView,
            cid: &str,
        ) -> Result<String, String> {
            observe(db, view, cid, None).await?.ok_or("institution wallet epoch missing".into())
        }

        fn new_epoch() -> String {
            // 旧链修订是 u64。本地随机标识使用 u128 的高位范围，旧凭证不会命中。
            (uuid::Uuid::new_v4().as_u128() | (1u128 << 127)).to_string()
        }

        async fn observe(
            db: &Db,
            view: &FinalizedChainView,
            cid: &str,
            expected_epoch: Option<&str>,
        ) -> Result<Option<String>, String> {
            observe_at(
                db, view.client.genesis_hash().0, (view.block_number, view.block_hash.0),
                cid, expected_epoch,
                |height, hash| chain_identity::personal_binding_changed_since(view, height, hash, cid),
            ).await
        }

        async fn observe_at<F>(
            db: &Db,
            genesis: [u8; 32],
            (height, hash): (u32, [u8; 32]),
            cid: &str,
            expected_epoch: Option<&str>,
            verify_history: impl Fn(u32, [u8; 32]) -> F,
        ) -> Result<Option<String>, String>
        where
            F: std::future::Future<Output = Result<bool, String>>,
        {
            let height = i64::from(height);
            for _ in 0..4 {
                let previous = db.with_client(|conn| {
                    conn.query_opt(
                        "SELECT wallet_epoch,checked_height,checked_hash FROM wallet WHERE genesis_hash=$1 AND person_cid=$2",
                        &[&&genesis[..], &cid],
                    ).map_err(|error| error.to_string())
                })?;
                let Some(previous) = previous else {
                    if expected_epoch.is_some() {
                        return Ok(None);
                    }
                    let epoch = new_epoch();
                    let inserted = db.with_client(|conn| conn.execute(
                        "INSERT INTO wallet(genesis_hash,person_cid,wallet_epoch,checked_height,checked_hash)
                         VALUES($1,$2,$3,$4,$5) ON CONFLICT(genesis_hash,person_cid) DO NOTHING",
                        &[&&genesis[..], &cid, &epoch, &height, &&hash[..]],
                    ).map_err(|error| error.to_string()))?;
                    if inserted == 1 {
                        return Ok(Some(epoch));
                    }
                    continue;
                };
                let epoch: String = previous.get(0);
                if expected_epoch.is_some_and(|expected| expected != epoch) {
                    return Ok(None);
                }
                let old_height = previous.get::<_, i64>(1);
                let old_hash = previous.get::<_, Vec<u8>>(2);
                let changed = verify_history(
                    u32::try_from(old_height).map_err(|error| error.to_string())?,
                    old_hash.as_slice().try_into().map_err(|_| "invalid wallet checkpoint")?,
                ).await?;
                if old_height == height {
                    return Ok(Some(epoch));
                }
                let next = if changed { new_epoch() } else { epoch.clone() };
                let updated = db.with_client(|conn| {
                    let mut tx = conn.transaction().map_err(|error| error.to_string())?;
                    let updated = tx.execute(
                        "UPDATE wallet SET wallet_epoch=$6,checked_height=$7,checked_hash=$8
                         WHERE genesis_hash=$1 AND person_cid=$2 AND wallet_epoch=$3 AND checked_height=$4 AND checked_hash=$5",
                        &[&&genesis[..], &cid, &epoch, &old_height, &old_hash, &next, &height, &&hash[..]],
                    ).map_err(|error| error.to_string())?;
                    if updated == 1 && changed {
                        tx.execute("DELETE FROM session WHERE payload_json->>'walletEpoch'=$1", &[&epoch])
                            .map_err(|error| error.to_string())?;
                    }
                    tx.commit().map_err(|error| error.to_string())?;
                    Ok(updated)
                })?;
                if updated == 1 {
                    return Ok((expected_epoch.is_none() || !changed).then_some(next));
                }
            }
            Err("wallet session checkpoint changed concurrently".into())
        }
        #[cfg(test)]
        mod tests {
            use super::*;

            #[tokio::test]
            #[ignore = "由控制台为机构会话提供隔离 PostgreSQL"]
            async fn institutional_wallet_checkpoint_rotates_epoch_on_hidden_rebinding() {
                let sandbox = crate::database::IsolatedTestDb::new();
                let db = &sandbox.db;
                let cid = crate::testing::person_cid();
                let genesis = [19; 32];
                let from = (1, [1; 32]);
                let unchanged = |_, _| std::future::ready(Ok(false));
                let epoch = observe_at(db, genesis, from, &cid, None, unchanged).await.unwrap().unwrap();
                let token_hash = "42".repeat(32);
                let payload = serde_json::json!({"accountId":format!("0x{}", "11".repeat(32)),
                    "personCid":cid,"institutionCode":"CREG","candidateId":"synthetic",
                    "walletEpoch":epoch,"expiresAt":2_000_000_000_000i64,"lastActiveAt":1});
                db.with_client(|conn| conn.execute(
                    "INSERT INTO session(token_hash,payload_json) VALUES($1,$2)", &[&token_hash,&payload],
                ).map_err(|error| error.to_string())).unwrap();
                let old = Some(epoch.as_str());
                assert_eq!(
                    observe_at(db, genesis, (2, [2; 32]), &cid, old, unchanged).await.unwrap(),
                    Some(epoch.clone()),
                );
                let history_unavailable = |_, _| std::future::ready(Err("historical block unavailable".into()));
                assert!(observe_at(db, genesis, (4, [4; 32]), &cid, old, history_unavailable).await.is_err());
                let has_token = || db.with_client(|conn| conn.query_one(
                    "SELECT EXISTS(SELECT 1 FROM session WHERE token_hash=$1)", &[&token_hash],
                ).map(|row| row.get::<_, bool>(0)).map_err(|error| error.to_string())).unwrap();
                assert!(has_token());
                let rebound_and_restored = |height, hash| {
                    assert_eq!((height, hash), (2, [2; 32]));
                    std::future::ready(Ok(true))
                };
                assert_eq!(
                    observe_at(db, genesis, (4, [4; 32]), &cid, old, rebound_and_restored).await.unwrap(),
                    None,
                );
                assert!(!has_token());
                assert_eq!(observe_at(db, genesis, (4, [4; 32]), &cid, old, unchanged).await.unwrap(), None);
                let fresh = observe_at(db, genesis, (4, [4; 32]), &cid, None, unchanged).await.unwrap().unwrap();
                assert_ne!(fresh, epoch);
                assert!(observe_at(db, [20; 32], (4, [4; 32]), &cid, Some(&fresh), unchanged).await.unwrap().is_none());
            }
        }
    }

    mod onchain_gate {
        //! 验证人员当前绑定和真实有效任职，再选择本次机构岗位并签发会话。 / Verify the current binding and real and effective position of the personnel, and then select the position of this institution and issue the session.
        use super::model::{
            AdminIdentifyOutput, AdminInstitutionCandidate, AdminSession, NodeBindingChallenge,
            NodeBindingRequiredOutput, NodeInstitutionBinding,
        };
        use crate::{authentication::repo, chain_runtime, *};
        use chrono::{DateTime, Duration, Utc};
        use uuid::Uuid;
        pub(super) enum GateError {
            NoUser,
            NoAssignment,
            ChainUnreachable(String),
            BindingInvalid(String),
            BindingExpired,
            BindingMismatch,
            AuthorizationScopeUnavailable(String),
            Db(String),
        }
        fn classify_state_error(message: String) -> GateError {
            match message.strip_prefix(repo::SCOPE_ERROR_PREFIX) {
                Some(s) => GateError::AuthorizationScopeUnavailable(s.into()),
                None => GateError::Db(message),
            }
        }
        pub(super) enum GateOutcome {
            Session {
                access_token: String,
                expires_at: DateTime<Utc>,
                admin: Box<AdminIdentifyOutput>,
            },
            BindingRequired(NodeBindingRequiredOutput),
        }
        pub(super) fn gate_error_response(error: GateError) -> axum::response::Response {
            use axum::http::StatusCode;
            match error {
                GateError::NoUser => api_error(
                    StatusCode::FORBIDDEN,
                    2002,
                    "该二维码没有链上用户，请更换账户后重试。",
                ),
                GateError::NoAssignment | GateError::BindingMismatch => {
                    api_error(StatusCode::FORBIDDEN, 2002, "没有当前有效的机构岗位任职")
                }
                GateError::ChainUnreachable(e) => {
                    tracing::warn!(error=%e,"read current person assignments failed");
                    api_error(StatusCode::BAD_GATEWAY, 5002, "chain unreachable")
                }
                GateError::BindingInvalid(e) => api_error(StatusCode::BAD_REQUEST, 1001, &e),
                GateError::BindingExpired => {
                    api_error(StatusCode::GONE, 1007, "role selection challenge expired")
                }
                GateError::AuthorizationScopeUnavailable(e) => {
                    api_error(StatusCode::UNPROCESSABLE_ENTITY, 2005, &e)
                }
                GateError::Db(e) => {
                    tracing::error!(error=%e,"login state failed");
                    api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "login state error")
                }
            }
        }
        pub(super) fn candidate_from_membership_conn(
            conn: &mut postgres::Client,
            m: &chain_runtime::ActiveMembership,
        ) -> Result<AdminInstitutionCandidate, String> {
            let code = chain_runtime::institution_code_label(&m.institution_code);
            let mut candidate = AdminInstitutionCandidate {
                candidate_id: m.cid_number.clone(),
                person_cid: m.person_cid.clone(),
                role_code: m.role_code.clone(),
                role_name: m.role_name.clone(),
                institution_code: code.clone(),
                admin_level: chain_runtime::admin_level_label_for(&code),
                institution_cid_number: Some(m.cid_number.clone()),
                full_name: None,
                short_name: None,
                full_name_zh: None,
                short_name_zh: None,
                full_name_en: None,
                short_name_en: None,
                scope_province_name: None,
                scope_city_name: None,
                scope_town_name: None,
            };
            let (p, c, t) = chain_runtime::role_scope(
                &m.institution_code,
                &m.cid_number,
                &m.role_code,
                &m.town_code,
            )?;
            candidate.scope_province_name = p;
            candidate.scope_city_name = c;
            candidate.scope_town_name = t;
            // 本地资料仅补机构名称，不能覆盖链上任职、人员或授权辖区。 / Local records may supply only the institution name; they cannot override on-chain appointments, people, or authorized jurisdiction.
            repo::hydrate_candidate_institution_metadata_conn(conn, &mut candidate)?;
            Ok(candidate)
        }
        pub(super) async fn validate_login_identity(
            account: &str,
        ) -> Result<(String, Vec<chain_runtime::ActiveMembership>), GateError> {
            let normalized = chain_runtime::normalize_account_id(account).ok_or(GateError::NoAssignment)?;
            let memberships = chain_runtime::find_active_memberships(&normalized)
                .await
                .map_err(GateError::ChainUnreachable)?;
            let memberships = require_memberships(memberships)?;
            Ok((normalized, memberships))
        }

        // 无绑定用户与无有效任职分别拒绝，不能混为同一种登录错误。 / Reject an unbound user and a user without an active appointment separately; do not conflate them into one login error.
        fn require_memberships(
            memberships: Option<Vec<chain_runtime::ActiveMembership>>,
        ) -> Result<Vec<chain_runtime::ActiveMembership>, GateError> {
            let memberships = memberships.ok_or(GateError::NoUser)?;
            if memberships.is_empty() {
                return Err(GateError::NoAssignment);
            }
            Ok(memberships)
        }
        pub(super) async fn issue_session_after_onchain_gate(
            state: &AppState,
            account: &str,
            selected: &str,
            now: DateTime<Utc>,
        ) -> Result<GateOutcome, GateError> {
            let account = chain_runtime::normalize_account_id(account).ok_or(GateError::NoAssignment)?;
            let wallet = super::parse_account_id_bytes(&account).ok_or(GateError::NoAssignment)?;
            let view = chain_runtime::FinalizedChainView::connect().await.map_err(GateError::ChainUnreachable)?;
            let person = crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
                .await.map_err(GateError::ChainUnreachable)?.ok_or(GateError::NoUser)?;
            let person = String::from_utf8(person).map_err(|e| GateError::BindingInvalid(e.to_string()))?;
            let mut memberships = chain_runtime::find_active_memberships_at(&view, wallet, &person)
                .await.map_err(GateError::ChainUnreachable)?;
            memberships.extend(crate::local_roles::login_memberships(&state.db, &person).map_err(GateError::Db)?);
            let membership = memberships.iter()
                .find(|membership| membership.cid_number == selected)
                .ok_or(GateError::BindingMismatch)?;
            let candidate = state.db
                .with_client(|conn| candidate_from_membership_conn(conn, membership))
                .map_err(classify_state_error)?;
            if repo::active_node_binding(&state.db).map_err(GateError::Db)?.is_some() {
                let (access_token, expires_at, admin) =
                    issue_session_for_candidate(state, &account, &candidate, now).await?;
                return Ok(GateOutcome::Session {
                    access_token,
                    expires_at,
                    admin: Box::new(admin),
                });
            }
            let candidates = vec![candidate];
            let id = Uuid::new_v4().to_string();
            let challenge = NodeBindingChallenge {
                binding_challenge_id: id.clone(),
                account_id: account.clone(),
                candidates: candidates.clone(),
                expires_at: now + Duration::minutes(10),
                consumed: false,
            };
            state
                .db
                .with_client(|conn| repo::insert_node_binding_challenge_conn(conn, &challenge))
                .map_err(GateError::Db)?;
            Ok(GateOutcome::BindingRequired(NodeBindingRequiredOutput {
                binding_challenge_id: id,
                account_id: account,
                candidates,
            }))
        }
        pub(super) async fn confirm_node_binding_after_onchain_gate(
            state: &AppState,
            id: &str,
            selected: &str,
            now: DateTime<Utc>,
        ) -> Result<(String, DateTime<Utc>, AdminIdentifyOutput), GateError> {
            let challenge = state
                .db
                .with_client(|c| repo::get_node_binding_challenge_conn(c, id))
                .map_err(GateError::Db)?
                .ok_or_else(|| GateError::BindingInvalid("role selection challenge missing".into()))?;
            if challenge.consumed {
                return Err(GateError::BindingInvalid("role selection consumed".into()));
            }
            if now > challenge.expires_at {
                return Err(GateError::BindingExpired);
            }
            if !challenge
                .candidates
                .iter()
                .any(|c| c.candidate_id == selected)
            {
                return Err(GateError::BindingMismatch);
            }
            let (_, memberships) = validate_login_identity(&challenge.account_id).await?;
            let membership = memberships
                .iter()
                .find(|m| m.cid_number == selected)
                .ok_or(GateError::BindingMismatch)?;
            let candidate = state
                .db
                .with_client(|c| candidate_from_membership_conn(c, membership))
                .map_err(classify_state_error)?;
            state
                .db
                .with_client(|conn| {
                    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
                    repo::lock_node_binding_conn(&mut tx)?;
                    let fresh = repo::get_node_binding_challenge_conn(&mut tx, id)?
                        .ok_or("role selection missing")?;
                    if fresh.consumed || Utc::now() > fresh.expires_at {
                        return Err("role selection expired or consumed".into());
                    }
                    // 只有首次初始化创建节点归属；选择其它任职不会更换现有节点绑定。 / Only the first initialization creates node affiliation; selecting other positions will not replace the existing node binding.
                    if repo::get_active_node_binding_conn(&mut tx)?.is_none() {
                        repo::upsert_active_node_binding_conn(
                            &mut tx,
                            &NodeInstitutionBinding {
                                binding_id: Uuid::new_v4().to_string(),
                                candidate_id: candidate.candidate_id.clone(),
                                institution_code: candidate.institution_code.clone(),
                                institution_cid_number: candidate
                                    .institution_cid_number
                                    .clone()
                                    .ok_or("institution missing")?,
                                bound_account_id: challenge.account_id.clone(),
                                bound_at: now,
                                status: "ACTIVE".into(),
                            },
                        )?;
                    }
                    repo::consume_node_binding_challenge_conn(&mut tx, &challenge)?;
                    tx.commit().map_err(|e| e.to_string())
                })
                .map_err(GateError::Db)?;
            issue_session_for_candidate(state, &challenge.account_id, &candidate, now).await
        }
        async fn issue_session_for_candidate(
            state: &AppState,
            account: &str,
            candidate: &AdminInstitutionCandidate,
            now: DateTime<Utc>,
        ) -> Result<(String, DateTime<Utc>, AdminIdentifyOutput), GateError> {
            let cid = candidate
                .institution_cid_number
                .as_deref()
                .ok_or(GateError::BindingMismatch)?;
            let identity =
                chain_runtime::identity_from_binding_parts(&candidate.institution_code, Some(cid))
                    .map_err(GateError::BindingInvalid)?;
            let view = chain_runtime::FinalizedChainView::connect()
                .await
                .map_err(GateError::ChainUnreachable)?;
            let rows = crate::institutions::fetch_active_assignments_at(&identity, &view, Some(account))
                .await
                .map_err(GateError::ChainUnreachable)?;
            let wallet = super::parse_account_id_bytes(account).ok_or(GateError::NoAssignment)?;
            if crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
                .await.map_err(GateError::ChainUnreachable)?.as_deref() != Some(candidate.person_cid.as_bytes())
            { return Err(GateError::NoAssignment); }
            let assignments = rows.iter().filter(|assignment| assignment.person_cid == candidate.person_cid);
            let onchain_assignment = assignments.clone().next();
            let local_roles = crate::local_roles::memberships(&state.db, cid, &candidate.person_cid).map_err(GateError::Db)?;
            if onchain_assignment.is_none() && local_roles.is_empty() { return Err(GateError::NoAssignment); }
            let snapshot = crate::institutions::registration_snapshot_at(cid, &view)
                .await.map_err(GateError::ChainUnreachable)?;
            let mut role_codes: Vec<_> = local_roles.into_iter().map(|role| role.code).collect();
            let mut scope_province_names = Vec::new();
            let mut scope_city_name = None;
            let mut scope_town_name = None;
            for row in assignments {
                let (province, city, town) = chain_runtime::role_scope(
                    &snapshot.institution.institution_code, cid, &row.role_code, &snapshot.institution.town_code,
                ).map_err(GateError::AuthorizationScopeUnavailable)?;
                role_codes.push(row.role_code.clone());
                scope_province_names.extend(province);
                scope_city_name = scope_city_name.or(city);
                scope_town_name = scope_town_name.or(town);
            }
            role_codes.sort();
            role_codes.dedup();
            scope_province_names.sort();
            scope_province_names.dedup();
            let scope_province_name = (scope_province_names.len() == 1).then(|| scope_province_names[0].clone());
            let token = Uuid::new_v4().to_string();
            let expires = now + Duration::hours(8);
            let caps = if onchain_assignment.is_some() {
                crate::modules::capability::capabilities_for(&state.modules, &candidate.institution_code)
            } else { crate::modules::capability::EMPTY };
            let workspace = crate::workspace::build_institution_workspace(
                &state.modules,
                &candidate.institution_code,
                candidate.short_name.as_deref(),
                caps,
                Vec::new(),
            );
            let mut identify = AdminIdentifyOutput {
                wallet_epoch: super::wallet::current_epoch(&state.db, &view, &candidate.person_cid)
                    .await.map_err(GateError::ChainUnreachable)?,
                person_cid: candidate.person_cid.clone(),
                role_codes,
                account_id: account.into(),
                institution_cid_number: cid.into(),
                institution_code: candidate.institution_code.clone(),
                admin_level: candidate.admin_level.clone(),
                family_name: onchain_assignment.map(|assignment| assignment.family_name.clone()).unwrap_or_default(),
                given_name: onchain_assignment.map(|assignment| assignment.given_name.clone()).unwrap_or_default(),
                scope_province_names,
                scope_province_name,
                scope_city_name,
                scope_town_name,
                short_name: candidate.short_name.clone(),
                capabilities: caps,
                workspace,
                setup_required: false,
            };
            state
                .db
                .with_client(|conn| {
                    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
                    repo::lock_node_binding_conn(&mut tx)?;
                    if repo::get_active_node_binding_conn(&mut tx)?.is_none() {
                        return Err("node binding missing".into());
                    }
                    if tx.query_opt(
                        "SELECT wallet_epoch FROM wallet WHERE wallet_epoch=$1 AND person_cid=$2 FOR UPDATE",
                        &[&identify.wallet_epoch, &identify.person_cid],
                    ).map_err(|error| error.to_string())?.is_none() {
                        return Err("institution wallet binding changed during sign-in".into());
                    }
                    identify.setup_required = !crate::authentication::passkey::has_credential(
                        &mut tx,
                        &AdminSession::new(
                            token.clone(),
                            now,
                            identify.clone(),
                        )
                        .context(),
                    )?;
                    repo::insert_admin_session_conn(
                        &mut tx,
                        &AdminSession::new(
                            token.clone(),
                            now,
                            identify.clone(),
                        ),
                    )?;
                    tx.commit().map_err(|e| e.to_string())
                })
                .map_err(GateError::Db)?;
            identify.workspace.workspace_modules = state
                .modules
                .workspace_modules(cid, &crate::modules::session_headers(&token))
                .await;
            state
                .db
                .with_client(|conn| repo::update_session_workspace_conn(conn, &token, &identify.workspace))
                .map_err(GateError::Db)?;
            Ok((token, expires, identify))
        }
        pub(crate) async fn revoke_stale_admin_sessions_loop(db: Db) {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(45));
            loop {
                ticker.tick().await;
                if let Err(e) = revoke_stale_admin_sessions_once(&db).await {
                    tracing::warn!(error=%e,"recheck institution role sessions failed");
                }
            }
        }
        pub(crate) async fn revoke_stale_admin_sessions_once(db: &Db) -> Result<(), String> {
            let sessions = db.with_client(|conn| {
                conn.query("SELECT token_hash,payload_json FROM session WHERE payload_json ? 'walletEpoch'", &[])
                    .map_err(|error| error.to_string())
            })?;
            if sessions.is_empty() {
                return Ok(());
            }
            let view = chain_runtime::FinalizedChainView::connect().await?;
            for row in sessions {
                let value: serde_json::Value = row.get(1);
                let session: AdminSession = serde_json::from_value(value)
                    .map_err(|error| error.to_string())?;
                let identity = chain_runtime::identity_from_binding_parts(
                    &session.institution_code, Some(&session.institution_cid_number),
                )?;
                let active = crate::institutions::fetch_active_assignments_at(
                    &identity, &view, Some(&session.account_id),
                ).await?;
                if (!active.iter().any(|assignment| session.context().matches_assignment(assignment))
                    && crate::local_roles::memberships(db, &session.institution_cid_number, &session.person_cid)?.is_empty())
                    || !super::wallet::valid_epoch(db, &view, &session.context()).await?
                {
                    let hash: String = row.get(0);
                    db.with_client(|conn| {
                        conn.execute("DELETE FROM session WHERE token_hash=$1", &[&hash])
                            .map_err(|error| error.to_string())?;
                        Ok(())
                    })?;
                }
            }
            Ok(())
        }

        #[cfg(test)]
        mod login_tests {
            use super::*;
            #[tokio::test]
            async fn absent_identity_and_missing_assignment_have_distinct_errors() {
                let absent = require_memberships(None).err().unwrap();
                assert!(matches!(absent, GateError::NoUser));
                let response = gate_error_response(absent);
                assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
                let body = axum::body::to_bytes(response.into_body(), 4096)
                    .await
                    .unwrap();
                let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["message"], "该二维码没有链上用户，请更换账户后重试。");
                assert_eq!(body["errorCode"], "ONCHINA_LOGIN_USER_NOT_ONCHAIN");
                let no_job = require_memberships(Some(Vec::new())).err().unwrap();
                assert!(matches!(no_job, GateError::NoAssignment));
                let response = gate_error_response(no_job);
                let body = axum::body::to_bytes(response.into_body(), 4096)
                    .await
                    .unwrap();
                let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["message"], "没有当前有效的机构岗位任职");
            }
        }
    }
    mod qr_login {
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
            let binding = match crate::authentication::personal::verify_wallet(&scanned_account_id).await {
                Ok(binding) => binding,
                Err(response) => return response,
            };
            let mut memberships = match binding.memberships().await {
                Ok(memberships) => memberships,
                Err(error) => return onchain_gate::gate_error_response(onchain_gate::GateError::ChainUnreachable(error)),
            };
            match crate::local_roles::login_memberships(&state.db, &binding.identity.cid) {
                Ok(local) => memberships.extend(local),
                Err(error) => return onchain_gate::gate_error_response(onchain_gate::GateError::Db(error)),
            }
            build_login_request(
                &state.db,
                binding.identity.wallet,
                origin,
                derived_domain,
                session_id,
                Some(binding.identity.cid),
                &memberships,
            )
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
            build_login_request(db, account_id, origin, domain, session_id, None, memberships)
        }

        fn build_login_request(
            db: &Db, account_id: String, origin: String, domain: String, session_id: String,
            person_cid: Option<String>,
            memberships: &[crate::chain_runtime::ActiveMembership],
        ) -> Response {
            let result = db.with_client(move |conn| {
                use std::collections::BTreeMap;
                let mut institutions = BTreeMap::new();
                for membership in memberships {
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
                let candidates: Vec<_> = person_cid.into_iter().map(|cid| LoginCandidate {
                    cid, kind: LoginKind::Personal, name: None,
                }).chain(institutions.into_values()).collect();
                let mut tx = conn.transaction().map_err(|error| error.to_string())?;
                if candidates.iter().any(|candidate| candidate.kind == LoginKind::Institution) {
                    repo::lock_node_binding_conn(&mut tx)?;
                }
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
            let client_session_id = input.session_id.trim();
            let selected = input.candidate_cid.trim();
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
                if challenge.session_id != client_session_id {
                    return Err("http:forbidden:sign request session mismatch".to_string());
                }
                let kind = challenge.candidates.iter()
                    .find(|candidate| candidate.cid == selected)
                    .ok_or("http:forbidden:login candidate mismatch")?.kind;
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
                if !repo::consume_login_sign_request_conn(conn, &challenge)? {
                    return Err("http:conflict:sign request already consumed".to_string());
                }
                Ok((session_id, verified_account_id, kind))
            });

            let (session_id, verified_account_id, kind) = match result {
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
                let binding = match crate::authentication::personal::verify_wallet(&verified_account_id).await {
                    Ok(binding) => binding,
                    Err(response) => return response,
                };
                if binding.identity.cid != selected {
                    return api_error(StatusCode::UNAUTHORIZED, 2002, "personal CID changed");
                }
                let identity = binding.identity.clone();
                let (access_token, expires_at) = match crate::authentication::personal::issue(
                    &state.db, binding, now, input.challenge_id.trim(), session_id,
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
                }).into_response();
            }

            // 链上集合鉴权;未绑定节点时返回候选机构,由浏览器二次确认后再签发会话。 / On-chain collection authentication; return to the candidate institution when the node is not bound, and the session is issued after the second confirmation by the browser.
            let outcome =
                match onchain_gate::issue_session_after_onchain_gate(&state, &verified_account_id, selected, now)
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

            // 写入 QR 轮询结果,供网页端取回 access_token。 / Write the QR poll results for the web terminal to retrieve access_token.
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
                repo::insert_qr_login_result_conn(conn, challenge_id_for_result.as_str(), &qr_result)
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
                if result.personal {
                    let identity = match crate::authentication::personal::require_personal(&state, &session_headers).await {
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
                    }).into_response();
                }
                let session = match super::guards::admin_session(&state, &session_headers) {
                    Ok(session) => session,
                    Err(response) => return response,
                };
                let ctx = match super::guards::current_context(&state, &session.context()).await {
                    Ok(ctx) => ctx,
                    Err(response) => return response,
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
    }
    mod signature {
        //! 解析账户公钥、验证岗位人员登录签名并清理过期挑战。 / Parse account public keys, verify login signatures by role holders, and clear expired challenges.

        use hex::FromHex;
        use schnorrkel::{signing_context, PublicKey as Sr25519PublicKey, Signature as Sr25519Signature};

        /// 校验签名钱包对**规范文本**的 sr25519 / ML-DSA 签名。 / Verify the signing wallet's sr25519 or ML-DSA signature over the canonical text.
        ///
        /// 只接受一种编码。此前还额外接受 `<Bytes>{message}</Bytes>` 包裹形式, / Only one code is accepted. Previously, the package form of `<Bytes>{message}</Bytes>` was also accepted additionally,
        /// 即同一条逻辑消息有两种合法字节 —— 而全仓**没有任何一端产生**这种包裹 / That is, the same logical message has two legal bytes - and the whole warehouse ** does not produce any end ** such a package.
        /// (那是 polkadot.js 签任意文本的约定,本项目冷端签的是裸字节)。 / (That's the agreement for polkadot.js to sign arbitrary text, and the cold end of this project is to sign naked bytes).
        /// 纯粹是白白扩大的攻击面,已删除。 / It is purely an expanded attack surface in vain, which has been deleted.
        pub(crate) fn verify_admin_signature(
            account_id: &str,
            message: &str,
            signature_text: &str,
        ) -> bool {
            verify_admin_signature_bytes(account_id, message.as_bytes(), signature_text)
        }

        /// 校验岗位人员使用的签名钱包对原始字节的 sr25519 / ML-DSA 签名。 / Verify the role holder's signing wallet's sr25519 or ML-DSA signature over the raw bytes.
        ///
        /// 登录、机构接收证明和既有治理动作共用底层验签，消息域由调用方固定。 / Login, institution acceptance proofs, and existing governance actions share low-level signature verification; callers fix the message domain.
        /// - 扫码登录:`verify_admin_signature` 传管道分隔的登录原文 / - Scan the code to log in: `verify_admin_signature` transmit the original login text separated by the pipeline
        ///   (`QR_V1|k|id|system|expires|principal`,与冷端 `signature_message.dart` 同源); / (`QR_V1|k|id|system|expires|principal`, same source as the cold end `signature_message.dart`);
        /// - 治理动作:`action_sign::verify_account_signature` 传 / - Governance action: `action_sign::verify_account_signature` transmission
        ///   `signing_message(OP_SIGN_ONCHINA_CONFIRM, payload)` 的 32 字节摘要。 / The 32-byte summary of `signing_message(OP_SIGN_ONCHINA_CONFIRM, payload)`.
        pub fn verify_admin_signature_bytes(
            account_id: &str,
            message: &[u8],
            signature_text: &str,
        ) -> bool {
            // 当前绑定钱包首次登录也可携带ML-DSA公钥信封；签名原文不变。 / The currently bound wallet may include an ML-DSA public-key envelope on its first login; the signed text remains unchanged.
            if let Ok(wire) = hex::decode(signature_text.trim_start_matches("0x")) {
                if let Ok((public, signature)) = runtime::transaction::mldsa::decode_pq_signature(&wire) {
                    if let Some(account) = parse_account_id_bytes(account_id) {
                        return runtime::transaction::mldsa::verify_account_signature(
                            &account, &public, message, &signature,
                        );
                    }
                    return false;
                }
            }
            let Some(public_key_bytes) = parse_sr25519_public_key_bytes(account_id) else {
                return false;
            };
            let normalized_sig = strip_0x_prefix(signature_text);
            let sig_bytes = match Vec::from_hex(normalized_sig) {
                Ok(v) if v.len() == 64 => v,
                _ => return false,
            };
            let sig_arr: [u8; 64] = match sig_bytes.as_slice().try_into() {
                Ok(v) => v,
                Err(_) => return false,
            };
            let public_key = match Sr25519PublicKey::from_bytes(&public_key_bytes) {
                Ok(v) => v,
                Err(_) => return false,
            };
            let signature = match Sr25519Signature::from_bytes(&sig_arr) {
                Ok(v) => v,
                Err(_) => return false,
            };
            let ctx = signing_context(b"substrate");
            public_key.verify(ctx.bytes(message), &signature).is_ok()
        }

        /// 解析 sr25519 签名公钥，返回小写 `0x` 加 64 位十六进制。 / Parse an sr25519 signing public key and return lowercase 0x followed by 64 hexadecimal digits.
        pub(crate) fn parse_sr25519_public_key(public_key: &str) -> Option<String> {
            let public_key = public_key.trim();
            if public_key.len() != 66 || !public_key.starts_with("0x") {
                return None;
            }
            let raw = &public_key[2..];
            if raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                return Some(public_key.to_string());
            }
            None
        }

        pub(crate) fn parse_sr25519_public_key_bytes(public_key: &str) -> Option<[u8; 32]> {
            let public_key = parse_sr25519_public_key(public_key)?;
            let bytes = Vec::from_hex(strip_0x_prefix(&public_key)).ok()?;
            bytes.as_slice().try_into().ok()
        }

        /// 把规范账户 ID 解码为当前 runtime 使用的 32 字节账户值。 / Decode the standard account ID into the 32-byte account value used by the current runtime.
        pub fn parse_account_id_bytes(account_id: &str) -> Option<[u8; 32]> {
            let account_id = crate::crypto::pubkey::normalize_account_id(account_id)?;
            let bytes = Vec::from_hex(&account_id[2..]).ok()?;
            bytes.as_slice().try_into().ok()
        }

        /// 去掉 0x/0X 前缀，仅用于 hex::decode 前的临时处理，不用于存储。 / Remove the 0x/0X prefix, which is only used for temporary processing before hex::decode, not for storage.
        fn strip_0x_prefix(value: &str) -> &str {
            value
                .trim()
                .strip_prefix("0x")
                .or_else(|| value.trim().strip_prefix("0X"))
                .unwrap_or(value.trim())
        }

        pub(super) fn extract_domain_from_origin(origin: &str) -> Option<String> {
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
    }

    const LOGIN_SIGN_REQUEST_TTL_SECONDS: i64 = primitives::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;

    pub(crate) use guards::{
        admin_session, bearer_token, current_context, validate_current_assignment,
    };
    #[cfg(any(test, feature = "test-support"))]
    pub async fn with_test_admin<T>(
        token: &str,
        context: AdminAuthContext,
        request: impl std::future::Future<Output = T>,
    ) -> T {
        guards::with_verified_admin(token.to_owned(), context, request).await
    }

    pub(crate) use guards::current_chain_context;
    pub use guards::{registry_commissioner_context, require_admin_any, require_admin_session, select_citizen_occupy_role, select_permission_role, validate_selected_permission};
    pub(crate) use handler::{
        admin_auth_check, admin_auth_confirm_node_binding, admin_logout,
        require_admin_session_middleware,
    };
    pub use model::{AdminAuthContext, AdminRole, NodeInstitutionBinding};
    pub(crate) use model::{
        AdminInstitutionCandidate, AdminSession, LoginSignRequest, NodeBindingChallenge,
        QrLoginResultRecord,
    };
    pub(crate) use onchain_gate::revoke_stale_admin_sessions_loop;
    pub(crate) use qr_login::{
        admin_auth_qr_complete, admin_auth_qr_result, admin_auth_qr_sign_request,
    };
    pub use signature::parse_account_id_bytes;
    pub use signature::verify_admin_signature_bytes;

    // 既有测试目录直接调用原挑战创建函数，生产接口不增加旁路。 / The existing test directory directly calls the original challenge to create the function, and the production interface does not add bypass.
    #[cfg(test)]
    pub(crate) use qr_login::create_login_request;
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
        /// 本地写:会话 + WebAuthn passkey 断言;只改 onchina 本地库、不产生 extrinsic。 / Local write: session + WebAuthn passkey assertions; only change onchina local library, do not generate extrinsic.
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
        // ───────── 立法与表决(卡 20260630-onchina-legislation-console-framework)───────── / ───────── Legislation and voting (card 20260630-onchina-legislation-console-framework)─────────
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
                // 本地写(Passkey):只改 onchina 本地库,不产生 extrinsic。 / Local write (Passkey): only change the local library of onchina and do not generate extrinsic.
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
/// WebAuthn passkey 鉴权(Passkey / PasskeyColdSign 档 step-up)。 / WebAuthn passkey authentication (Passkey / PasskeyColdSign file step-up).
pub mod passkey {
    //! 执行WebAuthn注册与断言流程，签发一次性管理员授权令牌。 / Perform the WebAuthn registration and assertions process and issue a one-time administrator authorization token.

    #![allow(clippy::result_large_err)]

    mod store {
        //! Passkey凭证绑定真实人员和identity绑定；仪式及一次性断言同时锁定当前机构岗位。 / Passkey credentials bind real personnel and identity binding; rituals and one-time assertions pinned the current institutional position at the same time.
        use crate::authentication::login::AdminAuthContext;
        use chrono::{DateTime, Utc};
        use postgres::GenericClient;
        use webauthn_rs::prelude::Passkey;
        pub(super) fn insert_credential_conn(
            conn: &mut impl GenericClient,
            id: &str,
            subject: &AdminAuthContext,
            passkey: &Passkey,
        ) -> Result<(), String> {
            let data = serde_json::to_value(passkey).map_err(|e| e.to_string())?;
            let count=conn.execute("INSERT INTO credential(credential_id,person_cid,wallet_epoch,account_id,passkey_data,created_at) VALUES($1,$2,$3,$4,$5,now()) ON CONFLICT(credential_id) DO UPDATE SET passkey_data=EXCLUDED.passkey_data WHERE credential.person_cid=EXCLUDED.person_cid AND credential.wallet_epoch=EXCLUDED.wallet_epoch AND credential.account_id=EXCLUDED.account_id",&[&id,&subject.person_cid,&subject.wallet_epoch,&subject.account_id,&data]).map_err(|e|e.to_string())?;
            if count != 1 {
                return Err("http:forbidden:credential belongs to another person binding".into());
            }
            Ok(())
        }
        pub(super) fn list_credentials_conn(
            conn: &mut impl GenericClient,
            subject: &AdminAuthContext,
        ) -> Result<Vec<Passkey>, String> {
            conn.query("SELECT passkey_data FROM credential WHERE person_cid=$1 AND wallet_epoch=$2 AND account_id=$3",&[&subject.person_cid,&subject.wallet_epoch,&subject.account_id]).map_err(|e|e.to_string())?.iter().map(|r|serde_json::from_value(r.get(0)).map_err(|e|e.to_string())).collect()
        }
        pub(super) fn update_credential_conn(
            conn: &mut impl GenericClient,
            id: &str,
            subject: &AdminAuthContext,
            passkey: &Passkey,
        ) -> Result<(), String> {
            let data = serde_json::to_value(passkey).map_err(|e| e.to_string())?;
            conn.execute("UPDATE credential SET passkey_data=$2 WHERE credential_id=$1 AND person_cid=$3 AND wallet_epoch=$4 AND account_id=$5",&[&id,&data,&subject.person_cid,&subject.wallet_epoch,&subject.account_id]).map_err(|e|e.to_string())?;
            Ok(())
        }
        pub(super) fn insert_ceremony_conn(
            conn: &mut impl GenericClient,
            id: &str,
            subject: &AdminAuthContext,
            kind: &str,
            state: &serde_json::Value,
            expires: DateTime<Utc>,
        ) -> Result<(), String> {
            conn.execute("INSERT INTO ceremony(ceremony_id,person_cid,wallet_epoch,account_id,institution_cid,record_kind,state_data,expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8)",&[&id,&subject.person_cid,&subject.wallet_epoch,&subject.account_id,&subject.institution_cid_number,&kind,state,&expires]).map_err(|e|e.to_string())?;
            Ok(())
        }
        pub(super) fn take_ceremony_conn(
            conn: &mut impl GenericClient,
            id: &str,
            subject: &AdminAuthContext,
            kind: &str,
            now: DateTime<Utc>,
        ) -> Result<Option<serde_json::Value>, String> {
            conn.query_opt("DELETE FROM ceremony WHERE ceremony_id=$1 AND person_cid=$2 AND wallet_epoch=$3 AND account_id=$4 AND institution_cid=$5 AND record_kind=$6 AND expires_at>$7 RETURNING state_data",&[&id,&subject.person_cid,&subject.wallet_epoch,&subject.account_id,&subject.institution_cid_number,&kind,&now]).map(|r|r.map(|r|r.get(0))).map_err(|e|e.to_string())
        }
        pub(super) fn insert_assertion_conn(
            conn: &mut impl GenericClient,
            id: &str,
            subject: &AdminAuthContext,
            expires: DateTime<Utc>,
        ) -> Result<(), String> {
            conn.execute("INSERT INTO assertion(assertion_id,person_cid,wallet_epoch,account_id,institution_cid,expires_at) VALUES($1,$2,$3,$4,$5,$6)",&[&id,&subject.person_cid,&subject.wallet_epoch,&subject.account_id,&subject.institution_cid_number,&expires]).map_err(|e|e.to_string())?;
            Ok(())
        }
        pub(super) fn has_credential_conn(
            conn: &mut impl GenericClient,
            subject: &AdminAuthContext,
        ) -> Result<bool, String> {
            conn.query_one("SELECT EXISTS(SELECT 1 FROM credential WHERE person_cid=$1 AND wallet_epoch=$2 AND account_id=$3)",&[&subject.person_cid,&subject.wallet_epoch,&subject.account_id]).map(|r|r.get(0)).map_err(|e|e.to_string())
        }
        /// 只消费当前人员绑定和所选机构岗位的断言；事务回滚会保留它。 / Only consume the assertions of the current personnel binding and the selected institutional position; the transaction rollback will keep it.
        pub(super) fn consume_assertion_conn(
            conn: &mut impl GenericClient,
            id: &str,
            subject: &AdminAuthContext,
            now: DateTime<Utc>,
        ) -> Result<bool, String> {
            conn.query_opt("DELETE FROM assertion WHERE assertion_id=$1 AND person_cid=$2 AND wallet_epoch=$3 AND account_id=$4 AND institution_cid=$5 AND expires_at>$6 RETURNING assertion_id",&[&id,&subject.person_cid,&subject.wallet_epoch,&subject.account_id,&subject.institution_cid_number,&now]).map(|r|r.is_some()).map_err(|e|e.to_string())
        }
        pub(super) fn cleanup_passkey_state_conn(
            conn: &mut impl GenericClient,
            now: DateTime<Utc>,
        ) -> Result<(), String> {
            conn.execute("DELETE FROM ceremony WHERE expires_at<$1", &[&now])
                .map_err(|e| e.to_string())?;
            conn.execute("DELETE FROM assertion WHERE expires_at<$1", &[&now])
                .map_err(|e| e.to_string())?;
            Ok(())
        }
    }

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

    /// 人员 Passkey 的用户句柄绑定 CID、钱包账户和本地钱包安全标识。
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
                ctx.person_cid, ctx.account_id, ctx.wallet_epoch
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
                || session.institution_cid_number != ctx.institution_cid_number
                || session.wallet_epoch != ctx.wallet_epoch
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
        pub(crate) wallet_epoch: String,
        pub(crate) person_cid: String,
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
                    wallet_epoch: session.wallet_epoch,
                    person_cid: session.person_cid,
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
    mod tests {
        auth_tests!(authentication_passkey);
    }
}
/// 管理员结构化表读写，唯一持久化入口。 / Administrator structured table reading and writing, the only persistent entrance.
pub mod repo {
    //! 读写登录挑战、会话、机构绑定及安全动作记录。 / Read and write login challenges, sessions, institutional binding and security action records.

    use chrono::{DateTime, Duration, Utc};
    use sha2::{Digest, Sha256};

    use crate::authentication::login::{
        AdminInstitutionCandidate, AdminSession, LoginSignRequest, NodeBindingChallenge,
        NodeInstitutionBinding, QrLoginResultRecord,
    };
    use crate::authentication::security_model::{AdminActionChallenge, AdminSecurityGrant};
    use crate::database::postgres_error_text;
    use crate::Db;

    fn binding_from_row(row: &postgres::Row) -> Result<NodeInstitutionBinding, String> {
        Ok(NodeInstitutionBinding {
            binding_id: row.get(0),
            candidate_id: row.get(1),
            institution_code: row.get(2),
            institution_cid_number: row.get(3),
            bound_account_id: row.get(4),
            bound_at: row.get(5),
            status: row.get(6),
        })
    }

    /// 候选展示资料只从所属机构投影读取，不授予任职或业务权限。 / Candidate display materials are only read from the projection of the affiliated institution, and are not granted position or business rights.
    type BindingCandidateMetadata = (
        String,
        Option<String>,
        Option<String>,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );

    pub(crate) fn resolve_binding_candidate_metadata_conn(
        conn: &mut impl postgres::GenericClient,
        cid_number: &str,
    ) -> Result<Option<BindingCandidateMetadata>, String> {
        let row = conn
            .query_opt(
                "SELECT s.cid_number, s.full_name, s.short_name,
                    s.province_code, COALESCE(s.city_code, ''), COALESCE(s.town_code, ''), s.full_name_zh, s.short_name_zh, s.full_name_en, s.short_name_en
             FROM subject s
             WHERE s.cid_number = $1
             ORDER BY s.updated_at DESC
             LIMIT 1",
                &[&cid_number],
            )
            .map_err(|e| {
                format!(
                    "query binding candidate metadata failed: {}",
                    postgres_error_text(&e)
                )
            })?;
        Ok(row.map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5), r.get(6), r.get(7), r.get(8), r.get(9))))
    }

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

    pub fn get_active_node_binding_conn(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<Option<NodeInstitutionBinding>, String> {
        let row = conn
            .query_opt(
                "SELECT binding_id, candidate_id, institution_code, institution_cid,
                    bound_account, bound_at, state_code
             FROM binding
             WHERE state_code = 'ACTIVE'
             ORDER BY bound_at DESC
             LIMIT 1",
                &[],
            )
            .map_err(|e| {
                format!(
                    "query active node binding failed: {}",
                    postgres_error_text(&e)
                )
            })?;
        row.as_ref().map(binding_from_row).transpose()
    }

    pub fn active_node_binding(db: &Db) -> Result<Option<NodeInstitutionBinding>, String> {
        db.with_client(get_active_node_binding_conn)
    }

    /// 绑定确认、治理写入和实体投影共用事务锁；调用方必须持有数据库事务。 / Binding confirmation, governance writing and entity projection share the transaction lock; the caller must hold the database transaction.
    pub fn lock_node_binding_conn(conn: &mut impl postgres::GenericClient) -> Result<(), String> {
        conn.query_one(
            "SELECT pg_advisory_xact_lock(hashtextextended('onchina-node-binding', 0))",
            &[],
        )
        .map_err(|e| format!("lock node binding failed: {e}"))?;
        Ok(())
    }

    pub fn upsert_active_node_binding_conn(
        conn: &mut impl postgres::GenericClient,
        binding: &NodeInstitutionBinding,
    ) -> Result<(), String> {
        conn.execute(
            "UPDATE binding
         SET state_code = 'INACTIVE'
         WHERE state_code = 'ACTIVE'",
            &[],
        )
        .map_err(|e| {
            format!(
                "deactivate old node binding failed: {}",
                postgres_error_text(&e)
            )
        })?;
        conn.execute(
            "INSERT INTO binding (
            binding_id, candidate_id, institution_code, institution_cid,
            bound_account, bound_at, state_code
         )
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
            &[
                &binding.binding_id,
                &binding.candidate_id,
                &binding.institution_code,
                &binding.institution_cid_number,
                &binding.bound_account_id,
                &binding.bound_at,
                &binding.status,
            ],
        )
        .map_err(|e| format!("insert node binding failed: {}", postgres_error_text(&e)))?;
        Ok(())
    }

    pub fn deactivate_active_node_binding_conn(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<u64, String> {
        let changed = conn
            .execute(
                "UPDATE binding
             SET state_code = 'INACTIVE'
             WHERE state_code = 'ACTIVE'",
                &[],
            )
            .map_err(|e| {
                format!(
                    "deactivate active node binding failed: {}",
                    postgres_error_text(&e)
                )
            })?;
        Ok(changed)
    }

    pub(crate) fn insert_node_binding_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &NodeBindingChallenge,
    ) -> Result<(), String> {
        let payload = serde_json::to_value(challenge)
            .map_err(|e| format!("encode authentication record failed: {e}"))?;
        conn.execute("INSERT INTO enrollment(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'bindingChallengeId')) DO UPDATE SET payload_json=EXCLUDED.payload_json", &[&payload]).map_err(|e| format!("store authentication record failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn get_node_binding_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        binding_challenge_id: &str,
    ) -> Result<Option<NodeBindingChallenge>, String> {
        let row = conn
            .query_opt(
                "SELECT payload_json FROM enrollment WHERE payload_json->>'bindingChallengeId' = $1",
                &[&binding_challenge_id],
            )
            .map_err(|e| format!("query NodeBindingChallenge failed: {e}"))?;
        row.map(|row| serde_json::from_value::<NodeBindingChallenge>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode NodeBindingChallenge failed: {e}"))
    }

    pub(crate) fn consume_node_binding_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &NodeBindingChallenge,
    ) -> Result<(), String> {
        let count = conn.execute("UPDATE enrollment SET payload_json=jsonb_set(payload_json,'{consumed}','true') WHERE payload_json->>'bindingChallengeId'=$1 AND (payload_json->>'consumed')::boolean=false", &[&challenge.binding_challenge_id]).map_err(|e| format!("consume binding challenge failed: {e}"))?;
        if count != 1 {
            return Err("binding challenge missing or consumed".into());
        }
        Ok(())
    }

    pub fn delete_admin_runtime_state_conn(
        conn: &mut impl postgres::GenericClient,
        account_id: &str,
    ) -> Result<(), String> {
        conn.execute(
            "DELETE FROM session WHERE payload_json->>'accountId' = $1",
            &[&account_id],
        )
        .map_err(|e| format!("delete admin sessions failed: {e}"))?;
        conn.execute(
            "DELETE FROM challenge WHERE payload_json->>'actorAccountId' = $1",
            &[&account_id],
        )
        .map_err(|e| format!("delete admin action challenges failed: {e}"))?;
        conn.execute(
            "DELETE FROM \"grant\" WHERE payload_json->>'actorAccountId' = $1",
            &[&account_id],
        )
        .map_err(|e| format!("delete admin security grants failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn delete_all_admin_sessions_conn(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<u64, String> {
        conn.execute("DELETE FROM session WHERE payload_json->>'kind' IS DISTINCT FROM 'personal'", &[])
            .map_err(|e| format!("delete all admin sessions failed: {e}"))
    }

    pub(crate) fn cleanup_security_state_conn(
        conn: &mut impl postgres::GenericClient,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let now = now.timestamp_millis();
        conn.execute("DELETE FROM challenge WHERE (payload_json->>'consumed')::boolean OR (payload_json->>'expiresAt')::bigint < $1", &[&now]).map_err(|e| format!("cleanup action challenges failed: {e}"))?;
        conn.execute("DELETE FROM \"grant\" WHERE (payload_json->>'consumed')::boolean OR (payload_json->>'expiresAt')::bigint < $1", &[&now]).map_err(|e| format!("cleanup security grants failed: {e}"))?;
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
        let row = conn
            .query_opt(
                "SELECT payload_json FROM challenge WHERE payload_json->>'actionId' = $1 AND payload_json->>'actorAccountId' = $2",
                &[&action_id,&actor_account_id],
            )
            .map_err(|e| format!("query AdminActionChallenge failed: {e}"))?;
        row.map(|row| serde_json::from_value::<AdminActionChallenge>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode AdminActionChallenge failed: {e}"))
    }

    pub(crate) fn upsert_action_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &AdminActionChallenge,
    ) -> Result<(), String> {
        let payload = serde_json::to_value(challenge)
            .map_err(|e| format!("encode authentication record failed: {e}"))?;
        conn.execute("INSERT INTO challenge(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'actionId')) DO UPDATE SET payload_json=EXCLUDED.payload_json", &[&payload]).map_err(|e| format!("store authentication record failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn insert_security_grant_conn(
        conn: &mut impl postgres::GenericClient,
        grant: &AdminSecurityGrant,
    ) -> Result<(), String> {
        let payload = serde_json::to_value(grant)
            .map_err(|e| format!("encode authentication record failed: {e}"))?;
        conn.execute("INSERT INTO \"grant\"(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'grantId')) DO UPDATE SET payload_json=EXCLUDED.payload_json", &[&payload]).map_err(|e| format!("store authentication record failed: {e}"))?;
        Ok(())
    }

    /// 按 grant_id 取冷签授权,同时以 actor_account_id 做先验隔离——只能读自己持有的授权。 / Take the cold signature authorization according to grant_id, and use actor_account_id for a priori isolation - you can only read the authorization you hold.
    /// 非本人 grant_id 直接当作不存在(返回 None),不在 DB 层暴露他人授权。 / Non-personal grant_id directly pretends not to exist (returns None) and does not expose the authorization of others at the DB layer.
    pub(crate) fn get_security_grant_conn(
        conn: &mut impl postgres::GenericClient,
        grant_id: &str,
        actor_account_id: &str,
    ) -> Result<Option<AdminSecurityGrant>, String> {
        let row = conn.query_opt("SELECT payload_json FROM \"grant\" WHERE payload_json->>'grantId'=$1 AND payload_json->>'actorAccountId'=$2", &[&grant_id,&actor_account_id]).map_err(|e| format!("query security grant failed: {e}"))?;
        row.map(|row| serde_json::from_value::<AdminSecurityGrant>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode security grant failed: {e}"))
    }

    pub(crate) fn cleanup_login_state_conn(
        conn: &mut impl postgres::GenericClient,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let stale_login = (now - Duration::minutes(10)).timestamp_millis();
        let consumed_login = now.timestamp_millis();
        conn.execute("DELETE FROM login WHERE (payload_json->>'expiresAt')::bigint < $1 OR ((payload_json->>'consumed')::boolean AND (payload_json->>'expiresAt')::bigint < $2)", &[&stale_login,&consumed_login]).map_err(|e| format!("cleanup login requests failed: {e}"))?;
        let stale_created = now - Duration::hours(1);
        conn.execute("DELETE FROM result WHERE (payload_json->>'createdAt')::timestamptz < $1 OR (payload_json->>'expiresAt')::bigint < $2", &[&stale_created,&stale_login]).map_err(|e| format!("cleanup QR results failed: {e}"))?;
        conn.execute("DELETE FROM enrollment WHERE (payload_json->>'expiresAt')::bigint < $1 OR ((payload_json->>'consumed')::boolean AND (payload_json->>'expiresAt')::bigint < $2)", &[&stale_login,&consumed_login]).map_err(|e| format!("cleanup binding challenges failed: {e}"))?;
        Ok(())
    }

    /// 调用方在同一绑定锁事务中完成机构匹配后保存挑战，不另开连接或提交事务。 / The caller saves the challenge after completing the institutional matching in the same binding lock transaction, and does not open a separate connection or submit the transaction.
    pub(crate) fn insert_login_sign_request_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &LoginSignRequest,
    ) -> Result<(), String> {
        cleanup_login_state_conn(conn, Utc::now())?;
        let payload =
            serde_json::to_value(challenge).map_err(|e| format!("encode login request failed: {e}"))?;
        conn.execute("INSERT INTO login(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'challengeId')) DO UPDATE SET payload_json=EXCLUDED.payload_json", &[&payload])
            .map_err(|e| format!("store login request failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn get_login_sign_request_conn(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
    ) -> Result<Option<LoginSignRequest>, String> {
        let row = conn
            .query_opt(
                "SELECT payload_json FROM login WHERE payload_json->>'challengeId' = $1",
                &[&challenge_id],
            )
            .map_err(|e| format!("query LoginSignRequest failed: {e}"))?;
        row.map(|row| serde_json::from_value::<LoginSignRequest>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode LoginSignRequest failed: {e}"))
    }

    pub(crate) fn consume_login_sign_request_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &LoginSignRequest,
    ) -> Result<bool, String> {
        let payload =
            serde_json::to_value(challenge).map_err(|e| format!("encode login request failed: {e}"))?;
        let count = conn
            .execute(
                "UPDATE login SET payload_json=$2 WHERE payload_json->>'challengeId'=$1 AND payload_json->>'consumed'='false'",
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
        let payload =
            serde_json::to_value(session).map_err(|e| format!("encode session failed: {e}"))?;
        conn.execute("INSERT INTO session(token_hash,payload_json) VALUES($1,$2) ON CONFLICT(token_hash) DO UPDATE SET payload_json=EXCLUDED.payload_json", &[&token_hash,&payload]).map_err(|e| format!("store session failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn delete_admin_session(db: &Db, token: &str) -> Result<(), String> {
        let token_hash = admin_session_token_hash(token.trim());
        db.with_client(move |conn| {
            conn.execute("DELETE FROM session WHERE token_hash = $1 AND payload_json->>'kind' IS DISTINCT FROM 'personal'", &[&token_hash])
                .map_err(|e| format!("delete admin session failed: {e}"))?;
            Ok(())
        })
    }

    pub(crate) fn get_admin_session_conn(
        conn: &mut impl postgres::GenericClient,
        token: &str,
    ) -> Result<Option<AdminSession>, String> {
        let token_hash = admin_session_token_hash(token);
        let row = conn
            .query_opt(
                "SELECT payload_json FROM session WHERE token_hash=$1",
                &[&token_hash],
            )
            .map_err(|e| format!("query session failed: {e}"))?;
        // 缺少完整登录快照的旧会话无效，要求重新登录；不建立旧结构兼容分支。 / The old session that lacks a complete login snapshot is invalid and requires re-login; do not establish the old structure compatibility branch.
        let mut session = row.and_then(|row| serde_json::from_value::<AdminSession>(row.get(0)).ok());
        // 只有本次请求持有原令牌；JSON不保存其副本，后续touch仍按同一输入定位。 / Only this request holds the original token; JSON does not save its copy, and the subsequent touch is still located according to the same input.
        if let Some(session) = session.as_mut() {
            session.token = token.to_string();
        }
        Ok(session)
    }

    pub(crate) fn touch_admin_session_conn(
        conn: &mut impl postgres::GenericClient,
        session: &AdminSession,
    ) -> Result<(), String> {
        // 活动时间不能覆盖并发完成的密钥设置阶段或登录上下文。 / The activity time cannot override the key setting stage or the login context completed concurrently.
        let token_hash = admin_session_token_hash(&session.token);
        let active_at = session.last_active_at.timestamp_millis();
        conn.execute("UPDATE session SET payload_json=jsonb_set(payload_json,'{lastActiveAt}',to_jsonb($2::bigint)) WHERE token_hash=$1", &[&token_hash,&active_at])
            .map_err(|e| format!("touch session failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn complete_passkey_setup_conn(
        conn: &mut impl postgres::GenericClient,
        ctx: &crate::authentication::login::AdminAuthContext,
    ) -> Result<(), String> {
        conn.execute("UPDATE session SET payload_json=jsonb_set(payload_json,'{setupRequired}','false'::jsonb) WHERE payload_json->>'accountId'=$1 AND payload_json->>'personCid'=$2 AND payload_json->>'walletEpoch'=$3 AND payload_json ? 'setupRequired'", &[&ctx.account_id,&ctx.person_cid,&ctx.wallet_epoch])
            .map_err(|e| format!("complete session setup failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn update_session_workspace_conn(
        conn: &mut impl postgres::GenericClient,
        token: &str,
        workspace: &crate::workspace::InstitutionWorkspace,
    ) -> Result<(), String> {
        let token_hash = admin_session_token_hash(token);
        let workspace = serde_json::to_value(workspace).map_err(|e| e.to_string())?;
        let count = conn.execute("UPDATE session SET payload_json=jsonb_set(payload_json,'{workspace}',$2) WHERE token_hash=$1", &[&token_hash,&workspace])
            .map_err(|e| format!("complete login workspace failed: {e}"))?;
        if count != 1 {
            return Err("login session is no longer valid".into());
        }
        Ok(())
    }

    pub(crate) fn cleanup_admin_sessions_conn(
        conn: &mut impl postgres::GenericClient,
        now: DateTime<Utc>,
        idle_timeout_minutes: i64,
    ) -> Result<(), String> {
        let expires_before = now.timestamp_millis();
        conn.execute(
            "DELETE FROM session WHERE (payload_json->>'expiresAt')::bigint < $1",
            &[&expires_before],
        )
        .map_err(|e| format!("cleanup expired sessions failed: {e}"))?;
        let idle_before = (now - Duration::minutes(idle_timeout_minutes)).timestamp_millis();
        conn.execute("DELETE FROM session WHERE payload_json->>'institutionCode'='CREG' AND (payload_json->>'lastActiveAt')::bigint < $1", &[&idle_before]).map_err(|e| format!("cleanup idle sessions failed: {e}"))?;
        Ok(())
    }

    /// 列出某机构当前有会话的去重管理员账户(链上集合复查用)。 / List the de-re-administrator accounts that an institution currently has a session (for on-chain collection review).

    pub(crate) fn insert_qr_login_result_conn(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
        result: &QrLoginResultRecord,
    ) -> Result<(), String> {
        let payload =
            serde_json::to_value(result).map_err(|e| format!("encode QR result failed: {e}"))?;
        conn.execute("INSERT INTO result(challenge_id,payload_json) VALUES($1,$2) ON CONFLICT(challenge_id) DO UPDATE SET payload_json=EXCLUDED.payload_json", &[&challenge_id,&payload]).map_err(|e| format!("store QR result failed: {e}"))?;
        Ok(())
    }

    pub(crate) fn get_qr_login_result_conn(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
    ) -> Result<Option<QrLoginResultRecord>, String> {
        let row = conn
            .query_opt(
                "SELECT payload_json FROM result WHERE challenge_id = $1",
                &[&challenge_id],
            )
            .map_err(|e| format!("query QrLoginResultRecord failed: {e}"))?;
        row.map(|row| serde_json::from_value::<QrLoginResultRecord>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode QrLoginResultRecord failed: {e}"))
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
            primitives::cid::number::cid_scope_codes(binding.institution_cid_number.as_bytes())?;
        let town = metadata.as_ref().map(|m| m.5.as_str());
        let (p, c, t) = crate::codes::china::area_display_names(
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

/// The receiving workspaces share the platform's wallet and session authority.
pub mod personal {
    use axum::{
        extract::{Request, State},
        http::{HeaderMap, StatusCode},
        middleware::Next,
        response::{IntoResponse, Response},
        Json,
    };
    use chrono::{DateTime, Duration, Utc};
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use crate::{
        api_error,
        authentication::{
            login::{bearer_token, require_admin_any, AdminAuthContext},
            repo::admin_session_token_hash,
        },
        chain_identity, chain_runtime, ApiResponse, AppState, Db,
    };

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct PersonalIdentity {
        pub cid: String,
        pub wallet: String,
        pub main_wallet: String,
        pub genesis_hash: String,
    }

    #[derive(Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct PersonalSession {
        kind: SessionKind,
        identity: PersonalIdentity,
        checked: PersonalCheckpoint,
        #[serde(with = "chrono::serde::ts_milliseconds")]
        expires_at: DateTime<Utc>,
    }

    #[derive(Clone, Copy, Serialize, Deserialize)]
    struct PersonalCheckpoint {
        height: u32,
        hash: [u8; 32],
    }

    enum PersonalHistory {
        Chain(chain_runtime::FinalizedChainView),
        #[cfg(test)]
        Fixture,
    }

    pub(crate) struct VerifiedPersonalWallet {
        pub(crate) identity: PersonalIdentity,
        checkpoint: PersonalCheckpoint,
        history: PersonalHistory,
    }

    impl VerifiedPersonalWallet {
        pub(crate) async fn memberships(&self) -> Result<Vec<chain_runtime::ActiveMembership>, String> {
            match &self.history {
                PersonalHistory::Chain(view) => {
                    let account = super::login::parse_account_id_bytes(&self.identity.wallet)
                        .ok_or("invalid signer account")?;
                    chain_runtime::find_active_memberships_at(view, account, &self.identity.cid).await
                }
                #[cfg(test)]
                PersonalHistory::Fixture => Ok(Vec::new()),
            }
        }

        async fn changed_since(&self, checkpoint: PersonalCheckpoint) -> Result<bool, String> {
            match &self.history {
                PersonalHistory::Chain(view) => chain_identity::personal_binding_changed_since(
                    view, checkpoint.height, checkpoint.hash, &self.identity.cid,
                ).await,
                #[cfg(test)]
                PersonalHistory::Fixture => PERSONAL_BINDING.with(|fixture| {
                    let fixture = fixture.borrow();
                    if fixture.history_unavailable { return Err("fixture history missing".into()) }
                    Ok(fixture.binding_events.iter().any(|height| {
                        *height > checkpoint.height && *height <= self.checkpoint.height
                    }))
                }),
            }
        }
    }

    #[derive(Deserialize, Serialize)]
    #[serde(rename_all = "snake_case")]
    enum SessionKind {
        Personal,
    }

    #[derive(Clone)]
    pub enum RecipientSession {
        Personal(PersonalIdentity),
        Institution(AdminAuthContext),
    }

    #[cfg(test)]
    struct PersonalBindingFixture {
        cid: String,
        genesis_hash: [u8; 32],
        main: [u8; 32],
        backups: [[u8; 32]; 2],
        height: u32,
        binding_events: Vec<u32>,
        history_unavailable: bool,
    }

    #[cfg(test)]
    tokio::task_local! {
        static PERSONAL_BINDING: std::cell::RefCell<PersonalBindingFixture>;
    }

    pub(crate) async fn verify_wallet(wallet: &str) -> Result<VerifiedPersonalWallet, Response> {
        let wallet = super::login::parse_account_id_bytes(wallet)
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "无效的钱包账户"))?;
        #[cfg(test)]
        if let Ok(result) = PERSONAL_BINDING.try_with(|fixture| {
            let fixture = fixture.borrow();
            if !chain_identity::is_current_cid_wallet(wallet, fixture.main, Some(fixture.backups)) {
                return Err(api_error(StatusCode::UNAUTHORIZED, 2002, "该钱包没有有效的个人 CID"));
            }
            Ok(VerifiedPersonalWallet {
                identity: PersonalIdentity {
                    cid: fixture.cid.clone(),
                    wallet: format!("0x{}", hex::encode(wallet)),
                    main_wallet: format!("0x{}", hex::encode(fixture.main)),
                    genesis_hash: format!("0x{}", hex::encode(fixture.genesis_hash)),
                },
                checkpoint: PersonalCheckpoint { height: fixture.height, hash: [0; 32] },
                history: PersonalHistory::Fixture,
            })
        }) {
            return result;
        }

        let view = chain_runtime::FinalizedChainView::connect().await.map_err(chain_error)?;
        let (cid, main_wallet) = chain_identity::read_personal_wallet_at(&view.storage(), wallet)
            .await
            .map_err(chain_error)?
            .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 2002, "该钱包没有有效的个人 CID"))?;
        Ok(VerifiedPersonalWallet {
            identity: PersonalIdentity {
                cid,
                wallet: format!("0x{}", hex::encode(wallet)),
                main_wallet: format!("0x{}", hex::encode(main_wallet)),
                genesis_hash: format!("0x{}", hex::encode(view.client.genesis_hash().0)),
            },
            checkpoint: PersonalCheckpoint { height: view.block_number, hash: view.block_hash.0 },
            history: PersonalHistory::Chain(view),
        })
    }

    fn chain_error(error: String) -> Response {
        tracing::warn!(%error, "could not verify personal wallet on finalized chain");
        api_error(StatusCode::BAD_GATEWAY, 5002, "暂无法核验链上个人身份")
    }

    fn storage_error(error: String) -> Response {
        tracing::error!(%error, "personal session storage failed");
        api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "个人会话读取或保存失败")
    }

    pub(crate) fn issue(
        db: &Db,
        binding: VerifiedPersonalWallet,
        now: DateTime<Utc>,
        challenge_id: &str,
        browser_session: String,
    ) -> Result<(String, i64), Response> {
        let expires_at = now + Duration::hours(8);
        let token = Uuid::new_v4().to_string();
        let token_hash = admin_session_token_hash(&token);
        let result = super::login::QrLoginResultRecord {
            personal: true,
            session_id: browser_session,
            access_token: token.clone(),
            expires_at,
            account_id: binding.identity.wallet.clone(),
            institution_code: String::new(),
            created_at: now,
        };
        db.with_client(|conn| {
            let mut tx = conn.transaction().map_err(|e| e.to_string())?;
            let payload = serde_json::to_value(PersonalSession {
                kind: SessionKind::Personal,
                identity: binding.identity,
                checked: binding.checkpoint,
                expires_at,
            }).map_err(|e| e.to_string())?;
            tx.execute("INSERT INTO session(token_hash,payload_json) VALUES($1,$2)", &[&token_hash,&payload])
                .map_err(|e| e.to_string())?;
            super::repo::insert_qr_login_result_conn(&mut tx, challenge_id, &result)?;
            tx.commit().map_err(|e| e.to_string())
        }).map_err(storage_error)?;
        Ok((token, expires_at.timestamp()))
    }

    async fn find(db: &Db, token: &str) -> Result<Option<VerifiedPersonalWallet>, Response> {
        let token_hash = admin_session_token_hash(token);
        let session = db.with_client(|conn| {
            let row = conn.query_opt(
                "SELECT payload_json FROM session WHERE token_hash=$1 AND payload_json->>'kind'='personal'",
                &[&token_hash],
            ).map_err(|e| e.to_string())?;
            row.map(|row| serde_json::from_value::<PersonalSession>(row.get(0)))
                .transpose().map_err(|e| e.to_string())
        }).map_err(storage_error)?;
        let Some(session) = session else { return Ok(None) };
        if session.expires_at <= Utc::now() {
            return Err(api_error(StatusCode::UNAUTHORIZED, 2002, "个人会话已过期"));
        }
        let current = match verify_wallet(&session.identity.wallet).await {
            Err(response) if response.status() == StatusCode::UNAUTHORIZED => {
                // 已确认解绑的登录钱包即使日后重新绑定，也不能复用旧令牌。
                delete(db, token).map_err(storage_error)?;
                return Err(response);
            }
            result => result?,
        };
        if current.identity != session.identity
            || current.changed_since(session.checked).await.map_err(chain_error)?
        {
            delete(db, token).map_err(storage_error)?;
            return Err(api_error(StatusCode::UNAUTHORIZED, 2002, "个人钱包绑定已变更，请重新登录"));
        }
        let checkpoint = serde_json::to_value(current.checkpoint).map_err(|error| storage_error(error.to_string()))?;
        let updated = db.with_client(|conn| conn.execute(
            "UPDATE session SET payload_json = CASE WHEN (payload_json #>> '{checked,height}')::bigint < $3
             THEN jsonb_set(payload_json, '{checked}', $2) ELSE payload_json END
             WHERE token_hash=$1 AND payload_json->>'kind'='personal'",
            &[&token_hash, &checkpoint, &i64::from(current.checkpoint.height)],
        ).map_err(|error| error.to_string())).map_err(storage_error)?;
        Ok((updated == 1).then_some(current))
    }

    fn delete(db: &Db, token: &str) -> Result<(), String> {
        let token_hash = admin_session_token_hash(token);
        db.with_client(|conn| {
            conn.execute(
                "DELETE FROM session WHERE token_hash=$1 AND payload_json->>'kind'='personal'",
                &[&token_hash],
            ).map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub(crate) async fn require_personal(state: &AppState, headers: &HeaderMap) -> Result<PersonalIdentity, Response> {
        require_verified_personal(state, headers).await.map(|current| current.identity)
    }

    async fn require_verified_personal(state: &AppState, headers: &HeaderMap) -> Result<VerifiedPersonalWallet, Response> {
        let token = bearer_token(headers)
            .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 2002, "请先登录个人工作台"))?;
        find(&state.db, &token).await?
            .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 2002, "请先登录个人工作台"))
    }

    pub(crate) async fn require_recipient_session(
        State(state): State<AppState>,
        mut request: Request,
        next: Next,
    ) -> Response {
        let Some(token) = bearer_token(request.headers()) else {
            return api_error(StatusCode::UNAUTHORIZED, 2002, "请先登录收款后台");
        };
        let session = match find(&state.db, &token).await {
            Ok(Some(current)) => RecipientSession::Personal(current.identity),
            Ok(None) => {
                let admin = match require_admin_any(&state, request.headers()) {
                    Ok(admin) => admin,
                    Err(response) => return response,
                };
                match super::login::current_context(&state, &admin).await {
                    Ok(ctx) => RecipientSession::Institution(ctx),
                    Err(response) => return response,
                }
            }
            Err(response) => return response,
        };
        request.extensions_mut().insert(session);
        next.run(request).await
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct PersonalAuthCheck {
        #[serde(flatten)]
        identity: PersonalIdentity,
        family_name: String,
        given_name: String,
    }

    pub(crate) async fn check(State(state): State<AppState>, headers: HeaderMap) -> Response {
        let current = match require_verified_personal(&state, &headers).await {
            Ok(current) => current,
            Err(response) => return response,
        };
        let (family_name, given_name) = match &current.history {
            PersonalHistory::Chain(view) => {
                super::header_person_name(&state.db, view, &current.identity.cid).await
            }
            #[cfg(test)]
            PersonalHistory::Fixture => Default::default(),
        };
        let data = PersonalAuthCheck { identity: current.identity, family_name, given_name };
        ([(axum::http::header::CACHE_CONTROL, "no-store")],
            Json(ApiResponse { code: 0, message: "ok".into(), data })).into_response()
    }

    pub(crate) async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
        let Some(token) = bearer_token(&headers) else {
            return api_error(StatusCode::UNAUTHORIZED, 2002, "缺少会话凭证");
        };
        match delete(&state.db, &token) {
            Ok(()) => Json(ApiResponse { code: 0, message: "ok".into(), data: () }).into_response(),
            Err(error) => storage_error(error),
        }
    }

    #[cfg(test)]
    mod tests {
        auth_tests!(authentication_personal_login);
    }

}
