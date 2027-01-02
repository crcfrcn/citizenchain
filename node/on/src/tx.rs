//! 工作台交易签名、广播和最终块恢复。

#[cfg(any(test, feature = "test-support"))]
include!("../tests/tx.rs");

// 平台通用链签会话和业务提交入口；保持现有单进程调用方式。 / The platform's general chain signature session and business submission entrance; maintain the existing single-process call method.
pub mod handler {
    //! 平台统一链交易提交与恢复；业务投影仍调用原所属业务实现。 / The platform unifies the submission and recovery of chain transactions; the business projection still calls the original business implementation.
    use onpsql::db::SqlConnection;
    use super::session::{ChainSignSession, SessionLease};
    use crate::authentication::login::AdminAuthContext;
    use crate::chain_submit;
    use crate::chain_submit::parse_hex32;
    use crate::crypto::pubkey::same_account_id;
    use crate::*;
    use axum::{
        extract::State,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use chrono::Utc;
    use serde::{Deserialize, Serialize};

    #[derive(Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct ChainSubmitInput {
        pub request_id: String,
        /// 冷钱包扫码回签(前端已从响应 QR 解析);后端按会话签名字节重新验签。 / The cold wallet scans the code to sign back (the front-end has been resolved from the response QR); the back-end re-signature verification according to the session signature byte.
        pub account_id: String,
        pub signature: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct ChainSubmitOutput {
        pub(crate) purpose: String,
        pub(crate) cid_number: String,
        pub(crate) tx_hash: String,
        pub(crate) block_number: Option<u64>,
        pub(crate) citizen: Option<serde_json::Value>,
    }

    pub fn delete_session_best_effort(state: &AppState, request_id: &str, reason: &str) {
        if let Err(err) = state.db.delete_chain_sign_session(request_id) {
            tracing::error!(
                error = %err,
                request_id = %request_id,
                reason = %reason,
                "delete chain sign session failed"
            );
        }
    }

    fn funds_purpose(purpose: &str) -> bool {
        matches!(purpose, crate::institutions::PURPOSE_FUNDS_TRANSFER
            | crate::institutions::PURPOSE_FUNDS_FUND
            | crate::institutions::PURPOSE_FUNDS_SIGN)
    }

    // 原请求回执可重复读取，原交易提交和业务投影只执行一次。
    fn retains_completed_receipt(modules: &crate::modules::ModuleCatalog, purpose: &str) -> bool {
        funds_purpose(purpose) || modules.retains_signing_receipt(purpose)
    }

    /// A missing local row is inconclusive. Only persisted chain outcomes or a
    /// failure held under the original submission lease can close the receipt.
    pub(crate) fn governance_receipt(session: Option<&ChainSignSession>) -> serde_json::Value {
        let Some(session) = session else { return serde_json::json!({"status":"unknown"}); };
        if session.consumed_at.is_some() {
            if let Some(finalized) = stored_finalized_submit(session) {
                return serde_json::json!({"status":"finalized","txHash":finalized.tx_hash});
            }
        }
        if let Some(status) = session.context["governance_terminal"].as_str() {
            return serde_json::json!({"status":status,"txHash":session.context["submitted_tx_hash"]});
        }
        match chain_resume_phase(session) {
            Ok(ChainResumePhase::Submit) => serde_json::json!({"status":"awaiting_submission"}),
            Ok(ChainResumePhase::Recover(attempt)) => serde_json::json!({"status":"pending","txHash":attempt.tx_hash}),
            Ok(ChainResumePhase::Project(result)) => serde_json::json!({"status":"pending","txHash":result.tx_hash}),
            Err(_) => serde_json::json!({"status":"unknown"}),
        }
    }

    /// 旧桌面导出文件只有交易哈希。只有 Node 原请求已落库的锚点可用于回扫，
    /// 该入口只查询最终块，绝不组装或发送原交易。
    pub(crate) async fn recover_legacy_vote_receipt(
        session: &ChainSignSession, tx_hash: &str,
    ) -> Result<Option<serde_json::Value>, String> {
        if let Some(finalized) = stored_finalized_submit(session).filter(|row| row.tx_hash == tx_hash) {
            chain_submit::verify_finalized_submit(&finalized).await?;
            return Ok(Some(serde_json::json!({"status":"finalized", "txHash":tx_hash})));
        }
        if session.context["submitted_tx_hash"] == tx_hash {
            let status = match session.context["governance_terminal"].as_str() {
                Some("finalized_failed") => Some("failed"),
                Some("pool_rejected") => Some("pool_rejected"),
                _ => None,
            };
            if let Some(status) = status {
                return Ok(Some(serde_json::json!({"status":status, "txHash":tx_hash})));
            }
        }
        let Some(attempt) = stored_submission_attempt(session).filter(|row| row.tx_hash == tx_hash) else {
            return Ok(None);
        };
        let cursor = attempt.recovery_block_number.zip(attempt.recovery_block_hash);
        let mut receipt = chain_submit::recover_payout(tx_hash, attempt.from_block_number, attempt.from_block_hash, cursor).await?;
        receipt["txHash"] = serde_json::json!(tx_hash);
        Ok(Some(receipt))
    }

    fn stop_governance_session(
        session: &ChainSignSession, lease: &SessionLease, status: &'static str, tx_hash: Option<&str>,
    ) -> Result<(), String> {
        let mut context = session.context.clone();
        context.as_object_mut().ok_or("signing context must be an object")?
            .insert("governance_terminal".into(), serde_json::json!(status));
        if let Some(tx_hash) = tx_hash {
            context["submitted_tx_hash"] = serde_json::json!(tx_hash);
        }
        lease.update_context(&context)
    }

    fn reject_before_broadcast(state: &AppState, session: &ChainSignSession, lease: &SessionLease, reason: &str) {
        if state.modules.retains_signing_receipt(&session.purpose) {
            if let Err(error) = stop_governance_session(session, lease, "not_broadcast", None) {
                tracing::warn!(%error, "governance rejection could not be persisted");
            }
        } else {
            delete_session_best_effort(state, &session.request_id, reason);
        }
    }

    fn completed_receipt(modules: &crate::modules::ModuleCatalog, session: &ChainSignSession, ctx: &AdminAuthContext, input: &ChainSubmitInput)
        -> Result<ChainSubmitOutput, axum::response::Response>
    {
        if !retains_completed_receipt(modules, &session.purpose) || session.consumed_at.is_none() {
            return Err(api_error(StatusCode::CONFLICT, 1005, "冷签会话已被消费"));
        }
        if session.context["origin_person_cid"].as_str() != Some(ctx.person_cid.as_str())
            || session.context["origin_institution_cid"].as_str() != Some(ctx.institution_cid_number.as_str())
            || !same_account_id(&input.account_id, &session.account_id)
        {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "回执不属于当前人员和机构"));
        }
        let finalized = stored_finalized_submit(session)
            .ok_or_else(|| api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "原交易回执损坏，禁止重提"))?;
        Ok(ChainSubmitOutput {
            purpose: session.purpose.clone(),
            cid_number: session.context["cid_number"].as_str().unwrap_or_default().to_owned(),
            tx_hash: finalized.tx_hash, block_number: Some(finalized.block_number), citizen: None,
        })
    }

    fn stored_submission_attempt(
        session: &ChainSignSession,
    ) -> Option<chain_submit::SubmissionAttempt> {
        let recovery_block_number = session
            .context
            .get("recovery_block_number")
            .and_then(|value| value.as_u64());
        let recovery_block_hash = session
            .context
            .get("recovery_block_hash")
            .and_then(|value| value.as_str())
            .and_then(parse_hex32);
        if recovery_block_number.is_some() != recovery_block_hash.is_some() {
            return None;
        }
        let tx_hash = session.context.get("submitted_tx_hash")?.as_str()?;
        parse_hex32(tx_hash)?;
        Some(chain_submit::SubmissionAttempt {
            tx_hash: tx_hash.to_string(),
            from_block_number: session.context.get("submitted_block_number")?.as_u64()?,
            from_block_hash: session
                .context
                .get("submitted_block_hash")?
                .as_str()
                .and_then(parse_hex32)?,
            recovery_block_number,
            recovery_block_hash,
        })
    }

    fn stored_finalized_submit(
        session: &ChainSignSession,
    ) -> Option<chain_submit::FinalizedChainSubmit> {
        let tx_hash = session.context.get("finalized_tx_hash")?.as_str()?;
        parse_hex32(tx_hash)?;
        Some(chain_submit::FinalizedChainSubmit {
            tx_hash: tx_hash.to_string(),
            block_number: session.context.get("finalized_block_number")?.as_u64()?,
            block_hash: session
                .context
                .get("finalized_block_hash")?
                .as_str()
                .and_then(parse_hex32)?,
        })
    }

    #[derive(Debug, PartialEq, Eq)]
    enum ChainResumePhase {
        /// 尚未尝试网络提交，先复查授权，再提交交易池。 / Recheck authorization before first submission to the pool.
        Submit,
        /// 已持久化提交哈希与 finalized 锚点，必须先恢复结果，禁止直接盲目重提。 / The persistent submission of the hash and finalized anchor point must be restored first, and it is forbidden to mention it directly and blindly.
        Recover(chain_submit::SubmissionAttempt),
        /// 链上结果已确认并持久化，本次重试只能核对 finalized 状态并补本地投影。 / The results on the chain have been confirmed and persisted. This retry can only check the finalized status and make up for the local projection.
        Project(chain_submit::FinalizedChainSubmit),
    }

    fn chain_resume_phase(session: &ChainSignSession) -> Result<ChainResumePhase, String> {
        let has_finalized_marker = [
            "finalized_tx_hash",
            "finalized_block_number",
            "finalized_block_hash",
        ]
        .iter()
        .any(|key| session.context.get(*key).is_some());
        if has_finalized_marker {
            return stored_finalized_submit(session)
                .map(ChainResumePhase::Project)
                .ok_or_else(|| {
                    "finalized chain submit context is incomplete or malformed".to_string()
                });
        }

        let has_submission_marker = [
            "submitted_tx_hash",
            "submitted_block_number",
            "submitted_block_hash",
            "recovery_block_number",
            "recovery_block_hash",
        ]
        .iter()
        .any(|key| session.context.get(*key).is_some());
        if has_submission_marker {
            return stored_submission_attempt(session)
                .map(ChainResumePhase::Recover)
                .ok_or_else(|| "submission recovery context is incomplete or malformed".to_string());
        }

        Ok(ChainResumePhase::Submit)
    }

    fn persist_submission_attempt(
        session: &ChainSignSession,
        lease: &SessionLease,
        attempt: &chain_submit::SubmissionAttempt,
    ) -> Result<(), String> {
        let mut context = session.context.clone();
        let map = context
            .as_object_mut()
            .ok_or_else(|| "chain sign session context must be object".to_string())?;
        map.insert(
            "submitted_tx_hash".to_string(),
            serde_json::Value::String(attempt.tx_hash.clone()),
        );
        map.insert(
            "submitted_block_number".to_string(),
            serde_json::Value::from(attempt.from_block_number),
        );
        map.insert(
            "submitted_block_hash".to_string(),
            serde_json::Value::String(format!("0x{}", hex::encode(attempt.from_block_hash))),
        );
        // 每次真正重提都会建立新的 finalized 锚点；旧扫描游标必须清除。 / Every time it is really repeated, a new finalized anchor point will be established; the old scanning cursor must be cleared.
        map.remove("recovery_block_number");
        map.remove("recovery_block_hash");
        lease.update_context(&context)
    }

    fn persist_recovery_cursor(
        session: &ChainSignSession,
        lease: &SessionLease,
        cursor_block_number: u64,
        cursor_block_hash: [u8; 32],
    ) -> Result<(), String> {
        let mut context = session.context.clone();
        let map = context
            .as_object_mut()
            .ok_or_else(|| "chain sign session context must be object".to_string())?;
        map.insert(
            "recovery_block_number".to_string(),
            serde_json::Value::from(cursor_block_number),
        );
        map.insert(
            "recovery_block_hash".to_string(),
            serde_json::Value::String(format!("0x{}", hex::encode(cursor_block_hash))),
        );
        lease.update_context(&context)
    }

    fn clear_recovery_cursor(session: &ChainSignSession, lease: &SessionLease) -> Result<(), String> {
        let mut context = session.context.clone();
        let map = context
            .as_object_mut()
            .ok_or_else(|| "chain sign session context must be object".to_string())?;
        map.remove("recovery_block_number");
        map.remove("recovery_block_hash");
        lease.update_context(&context)
    }

    fn persist_finalized_submit(
        session: &ChainSignSession,
        lease: &SessionLease,
        finalized: &chain_submit::FinalizedChainSubmit,
    ) -> Result<(), String> {
        let mut context = session.context.clone();
        let map = context
            .as_object_mut()
            .ok_or_else(|| "chain sign session context must be object".to_string())?;
        map.insert(
            "finalized_tx_hash".to_string(),
            serde_json::Value::String(finalized.tx_hash.clone()),
        );
        map.insert(
            "finalized_block_number".to_string(),
            serde_json::Value::from(finalized.block_number),
        );
        map.insert(
            "finalized_block_hash".to_string(),
            serde_json::Value::String(format!("0x{}", hex::encode(finalized.block_hash))),
        );
        map.remove("recovery_block_number");
        map.remove("recovery_block_hash");
        lease.update_context(&context)
    }

    async fn submit_with_persisted_attempt(
        session: &ChainSignSession,
        signature: &str,
        lease: &SessionLease,
    ) -> Result<chain_submit::FinalizedChainSubmit, chain_submit::ChainSubmitError> {
        #[cfg(test)]
        assert!(chain_submit::ROUTE_TEST_CHAIN.try_with(|_| ()).is_err(), "test unexpectedly reached broadcast");
        chain_submit::assemble_and_submit(
            &session.call_data,
            session.account_id.as_str(),
            signature,
            session.nonce,
            session.signing_hash.as_str(),
            |attempt| persist_submission_attempt(session, lease, attempt),
        )
        .await
    }

    /// 首次提交和安全重提共用同一套应用层授权复查；finalized 恢复与投影补写不复查， / The first submission and security re-re-refer to share the same set of application layer authorization review; finalized recovery and projection supplementary writing do not review,
    /// 否则管理员在链交易成功后被撤权会导致本地投影永久无法完成。 / Otherwise, if the administrator is de-powered after the chain transaction is successful, the local projection will not be completed permanently.
    async fn recheck_chain_submit_authorization(
        state: &AppState,
        ctx: &AdminAuthContext,
        session: &ChainSignSession,
    ) -> Result<(), axum::response::Response> {
        let role = session.context["origin_role_code"].as_str();
        if let Some((actor, encoded_role)) = validate_institution_write(&session.call_data)
            .map_err(|e| api_error(StatusCode::GONE, 1005, e))?
        {
            if actor != ctx.institution_cid_number.as_bytes()
                || role.map(str::as_bytes) != Some(encoded_role.as_slice())
            {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    1003,
                    "原调用的机构或岗位与当前会话不一致",
                ));
            }
        }
        if session.context["origin_wallet_epoch"].as_str() != Some(ctx.wallet_epoch.as_str())
            || session.context["origin_person_cid"].as_str() != Some(ctx.person_cid.as_str())
            || session.context["origin_institution_cid"].as_str()
                != Some(ctx.institution_cid_number.as_str())
        {
            return Err(api_error(
                StatusCode::CONFLICT,
                1005,
                "原人员绑定或所选岗位已变化",
            ));
        }
        if let Some(ballot) = crate::authentication::login::historical_admin() {
            if !ballot.owns_session(&state.modules, session) {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "原签名不属于本历史票据"));
            }
            crate::governance::check_historical_ballot(&state.modules, &ballot, &ctx.person_cid, &ctx.account_id).await?;
            return recheck_business_submit_authorization(state, ctx, session).await;
        }
        let current = crate::authentication::login::current_chain_context(state, ctx).await?;
        let actor = match role {
            Some(role) => current.for_role(role)
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "原办理岗位已失效"))?,
            None => current,
        };
        recheck_business_submit_authorization(state, &actor, session).await
    }

    /// 现有岗位、辖区和所属业务回调；统一钱包复核通过后才进入。 / The existing position, jurisdiction and affiliated business will be returned; only enter after the unified wallet review is passed.
    async fn recheck_business_submit_authorization(
        state: &AppState,
        ctx: &AdminAuthContext,
        session: &ChainSignSession,
    ) -> Result<(), axum::response::Response> {
        if let Some(owner) = state.modules.owner_of_purpose(&session.purpose) {
            if state.modules.local_owns(&owner) {
                return state
                    .modules
                    .local
                    .as_ref()
                    .ok_or_else(|| {
                        api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "module unavailable")
                    })?
                    .recheck_submit(state, ctx, session)
                    .await;
            }
            return Err(api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                1503,
                "module unavailable",
            ));
        }
        if builtin_purposes().contains(&session.purpose.as_str()) && state.modules.local.is_none() {
            if matches!(session.purpose.as_str(), crate::institutions::PURPOSE_FUNDS_TRANSFER
                | crate::institutions::PURPOSE_FUNDS_FUND
                | crate::institutions::PURPOSE_FUNDS_SIGN) {
                return crate::institutions::recheck_funds(ctx, session).await;
            }
            if session.purpose == crate::institutions::PURPOSE_INSTITUTION_APPOINTMENT {
                return crate::institutions::recheck_appointment(state, ctx, &session.call_data).await;
            }
            if session.purpose == crate::institutions::PURPOSE_INSTITUTION_CONFIGURATION {
                return crate::institutions::recheck_configuration(ctx, &session.call_data).await;
            }
            match session.purpose.as_str() {
                crate::institutions::PURPOSE_INSTITUTION_ADD_ACCOUNT => {
                    return crate::institutions::recheck_account_operation(ctx, &session.call_data, 5).await;
                }
                crate::institutions::PURPOSE_INSTITUTION_CLOSE_ACCOUNT => {
                    return crate::institutions::recheck_account_operation(ctx, &session.call_data, 6).await;
                }
                _ => {}
            }
            let (matches_call, action) = match session.purpose.as_str() {
                crate::institutions::PURPOSE_INSTITUTION_GOVERNANCE => (
                    session.call_data.get(1) == Some(&4),
                    entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
                ),
                _ => return Err(api_error(StatusCode::GONE, 1005, "未知机构业务")),
            };
            if !matches!(session.call_data.first(), Some(30) | Some(31)) || !matches_call {
                return Err(api_error(
                    StatusCode::GONE,
                    1005,
                    "会话用途与机构调用不一致",
                ));
            }
            return crate::authentication::login::validate_selected_permission(
                state,
                ctx,
                Some(if session.call_data.first() == Some(&30) {
                    entitybase::business_action::MODULE_PUBLIC_MANAGE
                } else {
                    entitybase::business_action::MODULE_PRIVATE_MANAGE
                }),
                Some(action),
            )
            .await;
        }
        Err(api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            1503,
            "module unavailable",
        ))
    }

    // 内置任免只接收公共会话字段；携带未知业务上下文的旧会话留作人工核对。
    fn validate_builtin_appointment_context(session: &ChainSignSession) -> Result<(), String> {
        if session.purpose != crate::institutions::PURPOSE_INSTITUTION_APPOINTMENT {
            return Ok(());
        }
        let context = session.context.as_object().ok_or("任免会话缺少公共上下文")?;
        if !context.iter().all(|(key, value)| match key.as_str() {
            "module" => value.is_null(),
            "cid_number" | "actor_cid_number" | "actor_role_code"
            | "origin_person_cid" | "origin_wallet_epoch" | "origin_role_code"
            | "origin_binding_id" | "origin_institution_cid" | "origin_institution_code"
            | "submitted_tx_hash" | "submitted_block_number" | "submitted_block_hash"
            | "recovery_block_number" | "recovery_block_hash"
            | "finalized_tx_hash" | "finalized_block_number" | "finalized_block_hash" => true,
            _ => false,
        }) {
            return Err("内置任免用途不接受额外业务上下文，请先核对原交易状态".into());
        }
        Ok(())
    }

    // 只有已证实的失败才通知业务模块。仍可能最终确认的广播不改变业务状态。
    async fn notify_terminal_failure(
        state: &AppState, session: &ChainSignSession,
        failure: crate::modules::model::SubmitFailure,
    ) -> Result<(), String> {
        if let Some(module) = &state.modules.local {
            if module.record_submit_failure(&state.db, session, failure).await? {
                delete_session_best_effort(state, &session.request_id, "module terminal failure");
            }
        }
        Ok(())
    }

    async fn notify_finalized_failure(
        state: &AppState,
        session: &ChainSignSession,
        lease: &SessionLease,
        tx_hash: &str,
    ) -> Result<(), String> {
        if state.modules.retains_signing_receipt(&session.purpose) {
            return stop_governance_session(session, lease, "finalized_failed", Some(tx_hash));
        }
        if let Some(module) = &state.modules.local {
            if module.record_finalized_submit_failure(&state.db, session, lease, tx_hash).await? {
                delete_session_best_effort(state, &session.request_id, "module finalized failure");
            }
        }
        Ok(())
    }

    /// 核验签名者，组装并提交交易池，确认最终块成功后按用途更新投影。 / Verify the signer, submit the assembled transaction to the pool, and update projections after finalized success.
    pub async fn submit_chain_sign(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<ChainSubmitInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        // 链上写(PasskeyColdSign 档)由两原语搭成:passkey 在冷签会话创建那一步消费 / On-chain writing (PasskeyColdSign file) is composed of two original words: passkey is consumed in the step of creating the cold signature session.
        // (由 `PasskeyProof` 类型强制),钱包冷签在本步消费。故本步不再要求第二次 / (Forced by `PasskeyProof` type), the wallet is coldly signed for consumption at this step. Therefore, this step will no longer require a second time.
        // passkey——那会变成"一个操作两次 passkey",与三档契约的"一次"相违。 / Passkey - that will become "one operation twice passkey", which is contrary to the "one time" of the three-speed contract.
        // 本步的会话归属校验(session.account_id == ctx.account_id)+ 签名者一致校验 / Session attribution check in this step (session.account_id == ctx.account_id) + signer consistency check
        // + 链上授权复核共同保证提交方就是发起方。 / + On-chain authorization review jointly guarantees that the submitter is the initiator.
        let session = match state.db.find_chain_sign_session(input.request_id.as_str()) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "冷签会话不存在"),
            Err(err) => {
                tracing::error!(error = %err, "query chain sign session failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "冷签会话查询失败");
            }
        };
        if crate::authentication::login::historical_admin().is_some_and(|ballot| !ballot.owns_session(&state.modules, &session)
            || session.context["origin_person_cid"] != ctx.person_cid
            || !same_account_id(&session.account_id, &ctx.account_id)) {
            return api_error(StatusCode::FORBIDDEN, 1003, "原请求不属于本历史票据");
        }
        if let Some(owner) = state.modules.owner_of_purpose(&session.purpose) {
            if !state.modules.local_owns(&owner) {
                return crate::modules::forward_json(
                    &state,
                    &owner,
                    "/api/node/chain/submit",
                    &headers,
                    &input,
                )
                .await;
            }
        } else if !builtin_purposes().contains(&session.purpose.as_str())
            || state.modules.local.is_some()
        {
            return api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "module unavailable");
        }
        if let Err(error) = validate_builtin_appointment_context(&session) {
            return api_error(StatusCode::CONFLICT, 1005, &error);
        }
        if session.consumed_at.is_some() {
            if retains_completed_receipt(&state.modules, &session.purpose) {
                return match completed_receipt(&state.modules, &session, &ctx, &input) {
                    Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(),
                    Err(response) => response,
                };
            }
            delete_session_best_effort(&state, &session.request_id, "consumed residue");
            return api_error(StatusCode::CONFLICT, 1005, "冷签会话已被消费");
        }
        let lease = match SessionLease::acquire(&state.db, &input.request_id) {
            Ok(Some(lease)) => lease,
            Ok(None) => {
                return api_error(
                    StatusCode::CONFLICT,
                    1005,
                    "冷签会话不存在、已完成或正在处理中",
                )
            }
            Err(_) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "冷签会话查询失败"),
        };
        let session = match state.db.find_chain_sign_session(&input.request_id) {
            Ok(Some(session)) => session,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "冷签会话不存在"),
            Err(_) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "冷签会话查询失败"),
        };
        if session.consumed_at.is_some() {
            if retains_completed_receipt(&state.modules, &session.purpose) {
                return match completed_receipt(&state.modules, &session, &ctx, &input) {
                    Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(),
                    Err(response) => response,
                };
            }
            delete_session_best_effort(&state, session.request_id.as_str(), "consumed residue");
            return api_error(StatusCode::CONFLICT, 1005, "冷签会话已被消费");
        }
        let resume_phase = match chain_resume_phase(&session) {
            Ok(value) => value,
            Err(err) => {
                tracing::error!(error = %err, "chain resume context invalid");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "冷签会话的链恢复数据损坏，已保留会话并禁止重提",
                );
            }
        };
        let has_chain_attempt = !matches!(resume_phase, ChainResumePhase::Submit);
        // 同一人员的新绑定只能核对已有链上尝试，不能提交或重签原钱包调用。 / The new binding of the same person can only check the existing on-chain attempts, and cannot submit or re-sign the original wallet call.
        let person_recovery = has_chain_attempt
            && session.context["origin_person_cid"].as_str() == Some(ctx.person_cid.as_str())
            && session.context["origin_institution_cid"].as_str()
                == Some(ctx.institution_cid_number.as_str());
        if !same_account_id(session.account_id.as_str(), ctx.account_id.as_str()) && !person_recovery {
            if !has_chain_attempt && !state.modules.retains_signing_receipt(&session.purpose) {
                delete_session_best_effort(&state, session.request_id.as_str(), "actor mismatch");
            }
            return api_error(StatusCode::FORBIDDEN, 1003, "只有发起管理员可以提交本会话");
        }
        if !same_account_id(input.account_id.as_str(), session.account_id.as_str()) {
            if !has_chain_attempt && !state.modules.retains_signing_receipt(&session.purpose) {
                delete_session_best_effort(&state, session.request_id.as_str(), "signer mismatch");
            }
            return api_error(StatusCode::FORBIDDEN, 1003, "签名钱包与会话管理员不一致");
        }
        let origin_cid = session
            .context
            .get("origin_institution_cid")
            .and_then(|value| value.as_str());
        if origin_cid != Some(ctx.institution_cid_number.as_str()) {
            return api_error(StatusCode::FORBIDDEN, 1003, "冷签会话不属于当前机构");
        }
        if session.context.get("governance_terminal").is_some() {
            return api_error(StatusCode::GONE, 1005, "原治理请求已有终态，请查询回执");
        }
        if session.expires_at <= Utc::now() && !has_chain_attempt {
            reject_before_broadcast(&state, &session, &lease, "expired");
            return api_error(StatusCode::GONE, 1005, "冷签会话已过期,请重新发起");
        }
        if !has_chain_attempt {
            if let Err(resp) = recheck_chain_submit_authorization(&state, &ctx, &session).await {
                reject_before_broadcast(&state, &session, &lease, "chain submit authorization recheck failed");
                return resp;
            }
        }

        if let Some(module) = &state.modules.local {
            if let Err(err) = module.validate_submit_context(&session) {
                tracing::error!(error = %err, "finalized binding context invalid");
                if !has_chain_attempt {
                    delete_session_best_effort(
                        &state,
                        &session.request_id,
                        "finalized binding context invalid",
                    );
                }
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "CID 绑定会话数据损坏",
                );
            }
        }
        let had_stored_finalized = matches!(resume_phase, ChainResumePhase::Project(_));
        let submit_result = match resume_phase {
            ChainResumePhase::Project(finalized) => {
                match chain_submit::verify_finalized_submit(&finalized).await {
                    Ok(()) => Ok(finalized),
                    Err(error) => return api_error(StatusCode::BAD_GATEWAY, 2004, &error),
                }
            }
            ChainResumePhase::Recover(attempt) => {
                match chain_submit::find_finalized_success(
                    attempt.tx_hash.as_str(),
                    attempt.from_block_number,
                    attempt.from_block_hash,
                    attempt.recovery_block_number,
                    attempt.recovery_block_hash,
                )
                .await
                {
                    Ok(chain_submit::FinalizedRecoveryScan::Found(finalized)) => Ok(finalized),
                    Ok(chain_submit::FinalizedRecoveryScan::Continue {
                        cursor_block_number,
                        cursor_block_hash,
                    }) => {
                        if let Err(err) = persist_recovery_cursor(
                            &session,
                            &lease,
                            cursor_block_number,
                            cursor_block_hash,
                        ) {
                            tracing::error!(error = %err, "persist finalized recovery cursor failed");
                            return api_error(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                2004,
                                "finalized 恢复游标保存失败；会话已保留，请重试",
                            );
                        }
                        let detail = format!(
                            "交易 {} 的 finalized 历史仍在分批核对；本批游标已保存到区块 {}，请用同一请求继续",
                            attempt.tx_hash, cursor_block_number
                        );
                        return api_error(StatusCode::BAD_GATEWAY, 2004, detail.as_str());
                    }
                    Ok(chain_submit::FinalizedRecoveryScan::Exhausted) => {
                        // 已完整扫描到原始 finalized 锚点。先清除旧游标，让后续任何失败重试 / It has been completely scanned to the original finalized anchor point. Clear the old cursor first and let any subsequent failures try again.
                        // 都会从新的 finalized head 再扫，避免漏掉扫描期间刚进块的原交易。 / It will be scanned from the new finalized head to avoid missing the original transaction that has just entered the block during the scanning.
                        if let Err(err) = clear_recovery_cursor(&session, &lease) {
                            tracing::error!(error = %err, "clear finalized recovery cursor failed");
                            return api_error(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                2004,
                                "finalized 恢复游标重置失败；会话已保留并禁止重提",
                            );
                        }

                        // system_accountNextIndex 等于原 nonce，才表明查询节点尚未消费该 nonce， / system_accountNextIndex is equal to the original nonce, indicating that the query node has not consumed the nonce.
                        // 且未把同 nonce 计入本地交易池；此时重发完全相同的 extrinsic（同一 / And the same nonce is not included in the local trading pool; at this time, the exact same extrinsic (the same
                        // tx hash）不会创建第二个业务动作。nonce 不等时只恢复，禁止盲重放。 / Tx hash) will not create a second business action. Nonce can only be restored when it is not waiting, and blind replay is prohibited.
                        let nonce_is_available = match chain_submit::fetch_nonce(
                            session.account_id.as_str(),
                        )
                        .await
                        {
                            Ok(nonce) => nonce == session.nonce,
                            Err(err) => {
                                tracing::error!(error = %err, "read nonce for safe resubmit failed");
                                false
                            }
                        };
                        let target_is_pending = match &state.modules.local {
                            Some(module) => module.safe_to_resubmit(&session).await,
                            None => true,
                        };
                        if nonce_is_available && target_is_pending {
                            // 首次提交和重提都复用相同授权复查；恢复/投影本身不依赖当前岗位。 / The same authorization review is used for the first submission and re-re-examination; the recovery/projection itself does not depend on the current position.
                            if let Err(resp) =
                                recheck_chain_submit_authorization(&state, &ctx, &session).await
                            {
                                return resp;
                            }
                            submit_with_persisted_attempt(&session, input.signature.as_str(), &lease)
                                .await
                        } else {
                            let detail = format!(
                                "交易 {} 已完整扫描到提交锚点但当前不满足安全重提条件；已重置恢复游标并保留会话，稍后重试将从新的 finalized head 核对",
                                attempt.tx_hash
                            );
                            return api_error(StatusCode::BAD_GATEWAY, 2004, detail.as_str());
                        }
                    }
                    Err(err) => {
                        if err == chain_submit::FINALIZED_EXECUTION_FAILED {
                            if let Err(error) = notify_finalized_failure(&state, &session, &lease, &attempt.tx_hash).await {
                                tracing::error!(%error, "module terminal receipt retained for recovery");
                            }
                            let detail = format!("交易 {} 已最终确认，但链上执行失败", attempt.tx_hash);
                            return api_error(StatusCode::UNPROCESSABLE_ENTITY, 2004, &detail);
                        }
                        tracing::error!(
                            error = %err,
                            tx_hash = %attempt.tx_hash,
                            "recover finalized chain submit failed"
                        );
                        let detail = format!(
                            "交易 {} 的 finalized 结果暂无法恢复；会话与待落库数据已保留: {err}",
                            attempt.tx_hash
                        );
                        return api_error(StatusCode::BAD_GATEWAY, 2004, detail.as_str());
                    }
                }
            }
            ChainResumePhase::Submit => {
                submit_with_persisted_attempt(&session, input.signature.as_str(), &lease).await
            }
        };
        let finalized_submit = match submit_result {
            Ok(finalized) => finalized,
            Err(err) => {
                tracing::error!(error = %err, "chain submit failed");
                if let Some(tx_hash) = err.submitted_tx_hash() {
                    let audit_action = if err.pool_rejected() {
                        "CHAIN_SUBMIT_REJECTED"
                    } else if err.finalized_failed() {
                        "CHAIN_SUBMIT_FINALIZED_FAILED"
                    } else {
                        "CHAIN_SUBMIT_FINALIZED_UNCERTAIN"
                    };
                    crate::audit_runtime::append_audit_log(
                        &state,
                        audit_action,
                        &ctx.account_id,
                        session
                            .context
                            .get("cid_number")
                            .and_then(|value| value.as_str())
                            .map(str::to_string),
                        serde_json::json!({
                            "requestId": session.request_id.clone(),
                            "purpose": session.purpose.clone(),
                            "txHash": tx_hash,
                            "error": err.to_string(),
                        }),
                    );
                    if err.pool_rejected() {
                        let result = if state.modules.retains_signing_receipt(&session.purpose) {
                            // A rejection of a retry does not prove that an earlier send failed.
                            if has_chain_attempt { Ok(()) }
                            else {
                                stop_governance_session(&session, &lease, "pool_rejected", Some(tx_hash))
                            }
                        } else {
                            notify_terminal_failure(&state, &session, crate::modules::model::SubmitFailure::PoolRejected).await
                        };
                        if let Err(error) = result {
                                tracing::error!(%error, "module terminal receipt retained for recovery");
                            }
                        let detail = format!("链节点拒绝交易({tx_hash}): {err}");
                        return api_error(StatusCode::UNPROCESSABLE_ENTITY, 2004, &detail);
                    }
                    if err.finalized_failed() {
                        if let Err(error) = notify_finalized_failure(&state, &session, &lease, tx_hash).await {
                                tracing::error!(%error, "module terminal receipt retained for recovery");
                            }
                        let detail = format!("交易 {tx_hash} 已最终确认，但链上执行失败: {err}");
                        return api_error(StatusCode::UNPROCESSABLE_ENTITY, 2004, &detail);
                    }
                    let detail = format!(
                        "交易提交结果未知({tx_hash})；会话与待落库数据已保留，请稍后用同一请求重试"
                    );
                    return api_error(StatusCode::BAD_GATEWAY, 2004, detail.as_str());
                }
                if has_chain_attempt {
                    let detail = format!(
                        "恢复后的安全重提在网络提交前被拒绝；原提交锚点与会话仍保留，将继续按 finalized 结果恢复: {err}"
                    );
                    return api_error(StatusCode::UNPROCESSABLE_ENTITY, 2004, detail.as_str());
                }
                reject_before_broadcast(&state, &session, &lease, "chain submit rejected before submission");
                let detail = format!("链交易提交失败: {err}");
                return api_error(StatusCode::UNPROCESSABLE_ENTITY, if funds_purpose(&session.purpose) { 2005 } else { 2004 }, detail.as_str());
            }
        };
        finish_finalized_session(
            &state,
            &headers,
            &session,
            &finalized_submit,
            had_stored_finalized,
            &lease,
        )
        .await
    }

    /// 只消费已证实的链上结果；不读取当前成员权限、不重新签名或提交网络交易。 / Only consume verified on-chain results; do not read the current member permissions, do not re-sign or submit network transactions.
    async fn finish_finalized_session(
        state: &AppState,
        headers: &HeaderMap,
        session: &ChainSignSession,
        finalized_submit: &chain_submit::FinalizedChainSubmit,
        had_stored_finalized: bool,
        lease: &SessionLease,
    ) -> axum::response::Response {
        let tx_hash = finalized_submit.tx_hash.clone();
        let finalized_cid_snapshot = match &state.modules.local {
            Some(module) => match module
                .verify_finalized_binding(session, finalized_submit)
                .await
            {
                Ok(value) => value,
                Err(response) => return response,
            },
            None => None,
        };
        if !had_stored_finalized {
            if let Err(err) = persist_finalized_submit(session, lease, finalized_submit) {
                tracing::error!(
                    error = %err,
                    tx_hash = %tx_hash,
                    "persist finalized chain submit state failed"
                );
                let detail = format!(
                    "交易 {tx_hash} 已 finalized 成功，但本地两阶段状态保存失败；提交锚点与待落库数据仍保留，禁止重提"
                );
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 2004, detail.as_str());
            }
        }
        let block_number = Some(finalized_submit.block_number);

        let cid_number = session
            .context
            .get("cid_number")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        // 业务模块回写与共有会话完成器保持同一事务；恢复不要求原管理员仍在职。 / The business module writeback maintains the same transaction as the shared session finisher; the recovery does not require the original administrator to remain on duty.
        let result = match &state.modules.local {
            Some(module) => module.commit_projection(&state.db, session, lease, finalized_submit, finalized_cid_snapshot.as_ref()).await,
            None => commit_projection(&state.db, session, lease, &tx_hash, |_| Ok(None)).map_err(|error| {
                tracing::error!(error = %error, "finalized business projection retained for recovery");
                api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "链上交易已完成，本地投影尚未完成，会话已保留")
            }),
        };
        let citizen_output = match result {
            Ok(output) => output,
            Err(response) => return response,
        };
        // 已完成事务后才清理短期会话；清理失败也不会再次执行投影。 / The short-term session will not be cleaned up until the transaction is completed; if the cleaning fails, the projection will not be executed again.
        if !retains_completed_receipt(&state.modules, &session.purpose) {
            delete_session_best_effort(state, &session.request_id, "completed");
        }
        if let Some(citizen) = &citizen_output {
            crate::audit_runtime::append_audit_log(
                state,
                "CITIZEN_CREATE",
                &session.account_id,
                Some(cid_number.clone()),
                serde_json::json!({
                    "cidNumber":cid_number,"passportNo":citizen["passportNo"],"familyName":citizen["familyName"],"givenName":citizen["givenName"],
                    "provinceCode":citizen["provinceCode"],"cityCode":citizen["cityCode"],"townCode":citizen["townCode"],
                    "birthProvinceCode":citizen["birthProvinceCode"],"birthCityCode":citizen["birthCityCode"],"birthTownCode":citizen["birthTownCode"],
                    "votingEligible":citizen["votingEligible"],"onchainTxHash":tx_hash,
                    "requestId":request_id_from_headers(headers),"actorIp":actor_ip_from_headers(headers),
                }),
            );
        }

        crate::audit_runtime::append_audit_log(
            &state,
            "CHAIN_SIGN_SUBMIT",
            &session.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "purpose": session.purpose,
                "cidNumber": cid_number,
                "txHash": tx_hash,
                "blockNumber": block_number,
                "requestId": session.request_id,
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: ChainSubmitOutput {
                purpose: session.purpose.clone(),
                cid_number,
                tx_hash,
                block_number,
                citizen: citizen_output,
            },
        })
        .into_response()
    }

    pub fn commit_projection(
        db: &Db,
        session: &ChainSignSession,
        lease: &SessionLease,
        tx_hash: &str,
        apply: impl FnOnce(&mut postgres::Transaction<'_>) -> Result<Option<serde_json::Value>, String>
            + Send,
    ) -> Result<Option<serde_json::Value>, String> {
        db.with_client(|conn| {
            let mut tx = conn.begin().map_err(|e| format!("begin chain completion failed: {e}"))?;
            crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
            lease.verify_conn(&mut tx)?;
            let binding = crate::authentication::repo::get_active_node_binding_conn(&mut tx)?.ok_or("chain completion requires original institution binding")?;
            if !origin_matches_binding(session, &binding) { return Err("chain session original institution does not match current binding".into()); }
            let output = apply(&mut tx)?;
            let updated = tx.write_rows(onpsql::db::sql::transactions::COMMIT_PROJECTION_UPDATE, &[&session.request_id,&tx_hash]).map_err(|e| e.to_string())?;
            if updated != 1 { return Err("chain completion did not consume exactly one session".into()); }
            tx.commit().map_err(|e| format!("commit chain completion failed: {e}"))?;
            Ok(output)
        })
    }

    pub fn builtin_purposes() -> Vec<&'static str> {
        vec![
            crate::institutions::PURPOSE_FUNDS_TRANSFER,
            crate::institutions::PURPOSE_FUNDS_FUND,
            crate::institutions::PURPOSE_FUNDS_SIGN,
            crate::institutions::PURPOSE_INSTITUTION_APPOINTMENT,
            crate::institutions::PURPOSE_INSTITUTION_CONFIGURATION,
            crate::institutions::PURPOSE_INSTITUTION_GOVERNANCE,
            crate::institutions::PURPOSE_INSTITUTION_ADD_ACCOUNT,
            crate::institutions::PURPOSE_INSTITUTION_CLOSE_ACCOUNT,
        ]
    }

    pub fn origin_matches_binding(
        session: &ChainSignSession,
        binding: &crate::authentication::login::NodeInstitutionBinding,
    ) -> bool {
        session.context["origin_binding_id"].as_str() == Some(binding.binding_id.as_str())
    }

    /// 后台只恢复已留有提交/最终确认锚点的会话；不需要原管理员仍在职，不会代替用户签名或重提。 / The background only restores sessions with submission/final confirmation anchor points; the original administrator does not need to be still on duty, and will not sign or re-re-replace on behalf of the user.
    pub async fn recover_chain_sessions_loop(state: AppState) {
        loop {
            if let Err(error) = recover_chain_sessions_once(&state).await {
                tracing::warn!(error = %error, "chain session recovery paused");
            }
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    }

    async fn recover_chain_sessions_once(state: &AppState) -> Result<(), String> {
        let purposes = if state.modules.local.is_some() {
            state.modules.local_purposes()
        } else {
            builtin_purposes().into_iter().map(str::to_string).collect()
        };
        let ids = state.db.with_client(|conn| conn.read_rows(onpsql::db::sql::transactions::RECOVER_CHAIN_SESSIONS_ONCE_SELECT, &[&purposes])
            .map(|rows| rows.iter().map(|row| row.get::<_, String>(0)).collect::<Vec<_>>()).map_err(|e| e.to_string()))?;
        for id in ids {
            if let Err(error) = recover_one_chain_session(state, &id).await {
                tracing::warn!(request_id = %id, error = %error, "chain session recovery retained for retry");
            }
        }
        Ok(())
    }

    async fn may_check_submission_after_binding_change(
        state: &AppState, session: &ChainSignSession,
    ) -> Result<bool, String> {
        let Some(module) = &state.modules.local else { return Ok(false) };
        let Some(subject) = state.db.worker_subject() else { return Ok(false) };
        if session.context["origin_institution_cid"].as_str() != Some(subject) {
            return Ok(false);
        }
        module.may_check_submission_after_binding_change(&state.db, session).await
    }

    async fn recover_one_chain_session(state: &AppState, id: &str) -> Result<(), String> {
        recover_chain_session_with(state, id, async |attempt| {
            chain_submit::find_finalized_success(
                &attempt.tx_hash, attempt.from_block_number, attempt.from_block_hash,
                attempt.recovery_block_number, attempt.recovery_block_hash,
            ).await
        }).await
    }

    async fn recover_chain_session_with(
        state: &AppState, id: &str,
        scan: impl AsyncFnOnce(&chain_submit::SubmissionAttempt) -> Result<chain_submit::FinalizedRecoveryScan, String>,
    ) -> Result<(), String> {
        let Some(lease) = SessionLease::acquire(&state.db, id)? else {
            return Ok(());
        };
        let Some(session) = state.db.find_chain_sign_session(id)? else {
            return Ok(());
        };
        validate_builtin_appointment_context(&session)?;
        let binding = crate::authentication::repo::active_node_binding(&state.db)?;
        let original_binding = binding.as_ref().is_some_and(|binding| origin_matches_binding(&session, binding));
        let phase = chain_resume_phase(&session)?;
        if !original_binding {
            if !matches!(phase, ChainResumePhase::Recover(_))
                || !may_check_submission_after_binding_change(state, &session).await?
            {
                return Ok(());
            }
        }
        let finalized = match phase {
            ChainResumePhase::Submit => return Ok(()),
            ChainResumePhase::Project(finalized) => {
                chain_submit::verify_finalized_submit(&finalized).await?;
                finalized
            }
            ChainResumePhase::Recover(attempt) => match scan(&attempt).await {
                Err(error) if error == chain_submit::FINALIZED_EXECUTION_FAILED => {
                    notify_finalized_failure(state, &session, &lease, &attempt.tx_hash).await?;
                    return Ok(());
                }
                Err(error) => return Err(error),
                Ok(chain_submit::FinalizedRecoveryScan::Found(finalized)) => {
                    persist_finalized_submit(&session, &lease, &finalized)?;
                    finalized
                }
                Ok(chain_submit::FinalizedRecoveryScan::Continue {
                    cursor_block_number,
                    cursor_block_hash,
                }) => {
                    persist_recovery_cursor(&session, &lease, cursor_block_number, cursor_block_hash)?;
                    return Ok(());
                }
                Ok(chain_submit::FinalizedRecoveryScan::Exhausted) => {
                    clear_recovery_cursor(&session, &lease)?;
                    return Ok(());
                }
            },
        };
        if original_binding {
            let _ = finish_finalized_session(state, &HeaderMap::new(), &session, &finalized, true, &lease)
                .await;
        }
        Ok(())
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    pub mod tests {
        tx_tests!(transactions_handler);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub mod test_support {
        tx_tests!(transactions_support);
    }

    /// 解码机构调用并提取办理主体。 / Decode the entity call and extract the signing authority.
    pub(super) fn validate_institution_write(call: &[u8]) -> Result<Option<(Vec<u8>, Vec<u8>)>, &'static str> {
        use codec::DecodeAll;
        if !matches!(call.first(), Some(30) | Some(31)) {
            return Ok(None);
        }
        let payload = call.get(2..).ok_or("机构调用损坏")?;
        let claim = match call.get(1) {
            Some(0) => {
                let (_, _, actor, role): (Vec<u8>, entitybase::institution_governance::NewInstitutionRegistration, Vec<u8>, Vec<u8>) =
                    DecodeAll::decode_all(&mut &*payload).map_err(|_| "机构登记调用损坏")?;
                Some((actor, role))
            }
            Some(1) if call[0] == 30 => {
                let (_, _, actor, role): (Vec<u8>, [Vec<u8>; 6], Vec<u8>, Vec<u8>) =
                    DecodeAll::decode_all(&mut &*payload).map_err(|_| "机构资料调用损坏")?;
                Some((actor, role))
            }
            Some(1) => {
                use codec::Decode;
                // Runtime 消费完整私权资料调用，再从参数前缀提取迁出局和岗位供提交门禁比较。
                runtime::RuntimeCall::decode_all(&mut &*call).map_err(|_| "私权机构登记资料调用损坏")?;
                let (_, source, role) = <(Vec<u8>, Vec<u8>, Vec<u8>)>::decode(&mut &*payload)
                    .map_err(|_| "私权机构登记资料调用损坏")?;
                Some((source, role))
            }
            Some(2) => {
                use entitybase::institution_governance::{AppointmentRequest, RoleApproval};
                let (_, actor, role, _, _): (Vec<u8>, Vec<u8>, Vec<u8>, AppointmentRequest, Vec<RoleApproval<[u8;32]>>) =
                    DecodeAll::decode_all(&mut &*payload).map_err(|_| "机构联署任免调用损坏")?;
                Some((actor, role))
            }
            Some(3) => {
                let (cid, role, _, _) = crate::institutions::decode_configuration_call(call)?;
                Some((cid, role))
            }
            Some(7) if call[0] == 30 => {
                let (_, role, _, _) = crate::institutions::decode_external_configuration_call(call, [30, 7])?;
                Some((entitybase::institution::presidential_office_cid().to_vec(), role))
            }
            Some(4) => {
                let (cid, action, actor, role): (
                    Vec<u8>,
                    entitybase::InstitutionGovernanceAction,
                    Vec<u8>,
                    Vec<u8>,
                ) = DecodeAll::decode_all(&mut &*payload).map_err(|_| "机构治理调用损坏")?;
                let code = std::str::from_utf8(&cid).ok()
                    .and_then(genesis::cid::code::institution_code_from_cid_number)
                    .ok_or("机构 CID 无效")?;
                if cid != actor || !action.is_independent_appointment(code, &cid, call[0] == 31) {
                    return Err("该入口只办理有独立制度的岗位任职");
                }
                Some((actor, role))
            }
            Some(5) => {
                let (cid, _, role): (Vec<u8>, Vec<Vec<u8>>, Vec<u8>) =
                    DecodeAll::decode_all(&mut &*payload).map_err(|_| "新增账户调用损坏")?;
                Some((cid, role))
            }
            Some(6) => {
                let (cid, role, _, _): (Vec<u8>, Vec<u8>, [u8; 32], [u8; 32]) =
                    DecodeAll::decode_all(&mut &*payload).map_err(|_| "关闭账户调用损坏")?;
                Some((cid, role))
            }
            _ => return Err("未知机构调用"),
        };
        Ok(claim)
    }
}
pub mod session {
    //! 平台统一冷签会话、原机构恢复锚点与互斥租约；有效期不变。 / The platform unifies the cold signing session, the original institution restores the anchor point and the mutual exclusion lease; the validity period remains unchanged.
    use onpsql::db::SqlConnection;
    use crate::Db;
    use chrono::{DateTime, Utc};
    /// 冷签会话有效期(秒)，沿用现有值。 / The validity period (seconds) of the cold signature session, using the existing value.
    pub const SESSION_TTL_SECS: i64 = genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;

    /// 链冷签会话:prepare 只保存短期签名 payload。 / Chain cold signature session: prepare only save short-term signature payload.
    ///
    /// 这不是公民或机构的业务草稿状态。提交前失败可删除；一旦已经尝试网络提交， / This is not the business draft status of citizens or institutions. Failure before submission can be deleted; once the network submission has been attempted,
    /// 必须保留恢复锚点，直到确认 finalized+ExtrinsicSuccess 并完成本地投影。 / The recovery anchor point must be kept until finalized+ExtrinsicSuccess is confirmed and the local projection is completed.
    /// 公民/机构正式数据只能在链上确认成功后写入正式投影表。 / The official data of citizens/institutions can only be written into the official projection table after successful confirmation on the chain.
    pub struct ChainSignSession {
        pub request_id: String,
        pub purpose: String,
        /// 发起管理员的钱包账户 account_id（提交时签名者账户必须与之一致）。 / Initiate the administrator's wallet account account_id (the signature account must be consistent with it at the time of submission).
        pub account_id: String,
        pub call_data: Vec<u8>,
        pub nonce: u32,
        /// sha256(签名输入) hex,submit 阶段重建校验防 runtime 漂移。 / Sha256 (signature input) hex, submit stage reconstruction verification to prevent runtime drift.
        pub signing_hash: String,
        pub context: serde_json::Value,
        pub expires_at: DateTime<Utc>,
        pub consumed_at: Option<DateTime<Utc>>,
    }

    impl Db {
        /// 创建冷签会话 = 发起一次链上写。 / Create a cold signature session = initiate an on-chain writing.
        ///
        /// `passkey` 是 [`PasskeyProof`](crate::authentication::passkey::PasskeyProof), / `passkey` is [`PasskeyProof`](crate::authentication::passkey::PasskeyProof),
        /// 只能由 `require_passkey_assertion` 产出。三档鉴权铁律要求链上写 = / It can only be output by `require_passkey_assertion`. The third-speed authentication iron rule requires writing on the chain =
        /// 会话 + passkey + 冷签,这里用类型把 passkey 这一半钉死: / Session + passkey + cold sign, here use the type to nail the half of passkey:
        /// 没做 passkey 就调本函数会编译失败,不再依赖各 handler 自觉。 / If you don't do the passkey, the compilation of the original function will fail, and you will no longer rely on the consciousness of each handler.
        pub fn insert_chain_sign_session(
            &self,
            s: &ChainSignSession,
            passkey: &crate::authentication::passkey::PasskeyProof,
            expected_institution_cid: &str,
        ) -> Result<(), String> {
            let mut s = ChainSignSession {
                request_id: s.request_id.clone(),
                purpose: s.purpose.clone(),
                account_id: s.account_id.clone(),
                call_data: s.call_data.clone(),
                nonce: s.nonce,
                signing_hash: s.signing_hash.clone(),
                context: s.context.clone(),
                expires_at: s.expires_at,
                consumed_at: s.consumed_at,
            };
            self.with_client(move |conn| {
                let mut tx = conn.begin().map_err(|e| e.to_string())?;
                crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
                let binding = crate::authentication::repo::get_active_node_binding_conn(&mut tx)?
                    .ok_or("node binding required for chain session")?;
                if passkey.institution_cid_number != expected_institution_cid
                    || !passkey.matches_binding(&s.account_id, &binding)
                {
                    return Err("Passkey proof belongs to another account or binding".into());
                }
                let context = s
                    .context
                    .as_object_mut()
                    .ok_or("chain session context must be an object")?;
                context.insert(
                    "origin_person_cid".into(),
                    serde_json::json!(passkey.person_cid),
                );
                context.insert(
                    "origin_wallet_epoch".into(),
                    serde_json::json!(passkey.wallet_epoch),
                );
                let explicit_role = context.get("actor_role_code").and_then(serde_json::Value::as_str);
                let encoded = super::handler::validate_institution_write(&s.call_data)?;
                let signed_role = encoded.as_ref()
                    .map(|(_, role)| std::str::from_utf8(role))
                    .transpose().map_err(|error| error.to_string())?;
                if explicit_role.zip(signed_role).is_some_and(|(a, b)| a != b) {
                    return Err("operation role does not match the encoded call".into());
                }
                if let Some(role) = explicit_role.or(signed_role) {
                    context.insert("origin_role_code".into(), serde_json::json!(role));
                }
                context.insert(
                    "origin_binding_id".into(),
                    serde_json::json!(binding.binding_id),
                );
                context.insert(
                    "origin_institution_cid".into(),
                    serde_json::json!(passkey.institution_cid_number),
                );
                context.insert(
                    "origin_institution_code".into(),
                    serde_json::json!(passkey.institution_code),
                );
                tx.write_rows(
                    onpsql::db::sql::transactions::INSERT_CHAIN_SIGN_SESSION_INSERT,
                    &[
                        &s.request_id,
                        &s.purpose,
                        &s.account_id,
                        &hex::encode(&s.call_data),
                        &(s.nonce as i64),
                        &s.signing_hash,
                        &s.context,
                        &s.expires_at,
                    ],
                )
                .map_err(|e| format!("insert chain sign session failed: {e}"))?;
                tx.commit().map_err(|e| e.to_string())
            })
        }

        pub fn find_chain_sign_session(
            &self,
            request_id: &str,
        ) -> Result<Option<ChainSignSession>, String> {
            let request_id = request_id.trim().to_string();
            self.with_client(move |conn| {
                let row = conn
                    .read_optional(
                        onpsql::db::sql::transactions::FIND_CHAIN_SIGN_SESSION_SELECT,
                        &[&request_id],
                    )
                    .map_err(|e| format!("query chain sign session failed: {e}"))?;
                row.map(|r| -> Result<ChainSignSession, String> { Ok(ChainSignSession {
                    request_id: r.get(0),
                    purpose: r.get(1),
                    account_id: r.get(2),
                    call_data: hex::decode(r.get::<_, String>(3)).map_err(|_| "invalid chain session call data")?,
                    nonce: u32::try_from(r.get::<_, i64>(4)).map_err(|_| "invalid chain session nonce")?,
                    signing_hash: r.get(5),
                    context: r.get(6),
                    expires_at: r.get(7),
                    consumed_at: r.get(8),
                }) }).transpose()
            })
        }

        pub(crate) fn delete_chain_sign_session(&self, request_id: &str) -> Result<(), String> {
            let request_id = request_id.trim().to_string();
            self.with_client(move |conn| {
                conn.write_rows(onpsql::db::sql::transactions::DELETE_CHAIN_SIGN_SESSION_DELETE, &[&request_id])
                    .map_err(|e| format!("delete chain sign session failed: {e}"))?;
                Ok(())
            })
        }

        /// 把占号 pending 会话(用户签名收集前的占位)升级为可提交的冷签会话: / Upgrade the pending session (occupation before the user's signature collection) to a submitable cold signature session:
        /// 用户签名回来后回填 call_data/nonce/signing_hash + 转正 purpose + 追加 account_id。 / After the user's signature comes back, fill in call_data/nonce/signing_hash + turn to regular purpose + add account_id.
        pub fn promote_chain_sign_session(
            &self,
            request_id: &str,
            purpose: &str,
            call_data: &[u8],
            nonce: u32,
            signing_hash: &str,
            context: &serde_json::Value,
        ) -> Result<u64, String> {
            let request_id = request_id.trim().to_string();
            let purpose = purpose.to_string();
            let call_data = hex::encode(call_data);
            let signing_hash = signing_hash.to_string();
            let context = context.clone();
            self.with_client(move |conn| {
                conn.write_rows(
                    onpsql::db::sql::transactions::PROMOTE_CHAIN_SIGN_SESSION_UPDATE,
                    &[
                        &request_id,
                        &purpose,
                        &call_data,
                        &(nonce as i64),
                        &signing_hash,
                        &context,
                    ],
                )
                .map_err(|e| format!("promote chain sign session failed: {e}"))
            })
        }
    }

    /// HTTP 提交与后台恢复共用数据库租约；网络等待期间只持有租约，不占用 SQL 连接/事务。 / HTTP submits and restores the shared database lease; only holds the lease during the network waiting period and does not occupy the SQL connection/transaction.
    pub struct SessionLease {
        db: Db,
        request_id: String,
        token: String,
        renew: tokio::task::JoinHandle<()>,
    }
    impl SessionLease {
        pub fn acquire(db: &Db, request_id: &str) -> Result<Option<Self>, String> {
            let request_id = request_id.to_string();
            let token = uuid::Uuid::new_v4().to_string();
            let claimed = db.with_client(|conn| conn.write_rows(onpsql::db::sql::transactions::ACQUIRE_UPDATE, &[&request_id,&token]).map_err(|e| e.to_string()))?;
            if claimed != 1 {
                return Ok(None);
            }
            let renew_db = db.clone();
            let renew_id = request_id.clone();
            let renew_token = token.clone();
            let renew = tokio::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                    let renewed = renew_db.with_client(|conn| conn.write_rows(onpsql::db::sql::transactions::ACQUIRE_UPDATE_2, &[&renew_id,&renew_token]).map_err(|e| e.to_string()));
                    if !matches!(renewed, Ok(1)) {
                        break;
                    }
                }
            });
            Ok(Some(Self {
                db: db.clone(),
                request_id,
                token,
                renew,
            }))
        }

        pub(crate) fn update_context(&self, context: &serde_json::Value) -> Result<(), String> {
            let updated = self.db.with_client(|conn| conn.write_rows(onpsql::db::sql::transactions::UPDATE_CONTEXT_UPDATE, &[&self.request_id,&self.token,&context]).map_err(|e| e.to_string()))?;
            if updated != 1 {
                return Err("chain session lease lost while saving recovery context".into());
            }
            Ok(())
        }

        /// 在正式写事务中核对租约并锁住会话，防止超时请求覆盖另一个恢复者。 / Check the lease and lock the session in the formal write transaction to prevent the timeout request from overwriting another restorer.
        pub fn verify_conn(
            &self,
            conn: &mut impl postgres::GenericClient,
        ) -> Result<(), String> {
            let row = conn.read_optional(onpsql::db::sql::transactions::VERIFY_CONN_SELECT, &[&self.request_id,&self.token]).map_err(|e| e.to_string())?;
            if row.is_none() {
                return Err("chain session lease lost or already consumed".into());
            }
            Ok(())
        }
    }
    impl Drop for SessionLease {
        fn drop(&mut self) {
            self.renew.abort();
            let _ = self.db.with_client(|conn| conn.write_rows(onpsql::db::sql::transactions::DROP_UPDATE, &[&self.request_id,&self.token]).map(|_| ()).map_err(|e| e.to_string()));
        }
    }
}

pub mod chain_submit {
    //! 组装冷签交易，核验签名材料后提交并读取准确最终执行结果。 / Assemble the cold signature transaction, check the signature verification materials, submit and read the accurate final execution result.

    use codec::Encode;
    use serde_json::{json, Value};
    use sp_core::crypto::Cc58Codec;
    use subxt::tx::SubmittableTransaction;

    use crate::chain_url::{chain_http_url, chain_ws_url, online_client};

    const RPC_TIMEOUT_SECS: u64 = 10;
    /// 客户端等待确认的观察窗口，不是 PoW 最晚出块期限；窗口结束后交易仍可能继续等待进块。 / The observation window where the client is waiting for confirmation is not the latest block period of PoW; after the end of the window, the transaction may continue to wait for the block.
    const WAIT_CONFIRMATION_OBSERVATION_SECS: u64 = 20 * 60;
    /// 单次请求最多扫描的 finalized 块数，防止长期会话把一次 HTTP 请求放大成无界 O(N)。 / The maximum number of finalized blocks scanned in a single request prevents a long-term session from enlarging an HTTP request into an boundless O(N).
    const FINALIZED_RECOVERY_BATCH_BLOCKS: usize = 128;

    #[derive(Debug, PartialEq, Eq)]
    #[cfg_attr(test, derive(Clone))]
    pub struct FinalizedChainSubmit {
        pub tx_hash: String,
        pub block_number: u64,
        pub block_hash: [u8; 32],
    }

    #[derive(Debug, PartialEq, Eq)]
    pub struct SubmissionAttempt {
        pub tx_hash: String,
        pub(crate) from_block_number: u64,
        pub(crate) from_block_hash: [u8; 32],
        pub(crate) recovery_block_number: Option<u64>,
        pub(crate) recovery_block_hash: Option<[u8; 32]>,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub enum FinalizedRecoveryScan {
        Found(FinalizedChainSubmit),
        /// 本批尚未抵达提交前锚点；游标指向下一批第一个尚未扫描的块。 / This batch has not yet reached the anchor point before submission; the cursor points to the next batch of the first block that has not been scanned.
        Continue {
            cursor_block_number: u64,
            cursor_block_hash: [u8; 32],
        },
        /// 已完整扫描到提交前 finalized 锚点，目标交易不在该区间内。 / It has been completely scanned to the finalized anchor point before submission, and the target transaction is not in this interval.
        Exhausted,
    }

    pub(crate) const FINALIZED_EXECUTION_FAILED: &str = "submitted extrinsic finalized with ExtrinsicFailed";

    #[derive(Debug, PartialEq, Eq)]
    enum SubmitOutcome {
        Unconfirmed,
        PoolRejected,
        FinalizedFailed,
    }

    #[derive(Debug)]
    pub struct ChainSubmitError {
        message: String,
        submitted_tx_hash: Option<String>,
        outcome: SubmitOutcome,
        rejection: Option<(i32, String)>,
    }

    impl ChainSubmitError {
        fn submitted_unconfirmed(tx_hash: String, message: String) -> Self {
            Self {
                message,
                submitted_tx_hash: Some(tx_hash),
                outcome: SubmitOutcome::Unconfirmed,
                rejection: None,
            }
        }

        fn from_submit_rpc(
            tx_hash: &str,
            error: subxt::Error,
        ) -> Self {
            use subxt::{error::RpcError, ext::subxt_rpcs::Error as RpcClientError};

            // 保留明确拒收的 author RPC 原因。既有交易会话仍按原 1010 判定终态。
            match &error {
                subxt::Error::Rpc(RpcError::ClientError(RpcClientError::User(rejection)))
                    if matches!(rejection.code, -32602 | -32601 | 1001 | 1002 | 1010..=1012 | 1014..=1016 | 1018..=1021) =>
                {
                    let reason = rejection
                        .data
                        .as_ref()
                        .and_then(|data| serde_json::from_str::<String>(data.get()).ok())
                        .filter(|reason| !reason.trim().is_empty())
                        .unwrap_or_else(|| rejection.message.clone());
                    let (message, outcome) = if rejection.code == 1010 {
                        (format!("节点交易池校验失败（1010），{reason}"), SubmitOutcome::PoolRejected)
                    } else {
                        (format!("submit and watch extrinsic failed: {error}"), SubmitOutcome::Unconfirmed)
                    };
                    Self {
                        message,
                        submitted_tx_hash: Some(tx_hash.to_string()),
                        outcome,
                        rejection: Some((rejection.code, reason)),
                    }
                }
                _ => Self::submitted_unconfirmed(
                    tx_hash.to_string(),
                    format!("submit and watch extrinsic failed: {error}"),
                ),
            }
        }

        pub fn pool_rejected(&self) -> bool {
            self.outcome == SubmitOutcome::PoolRejected
        }

        pub fn pool_rejection(&self) -> Option<(i32, &str)> {
            self.rejection.as_ref().map(|(code, reason)| (*code, reason.as_str()))
        }

        pub(crate) fn finalized_failed(&self) -> bool {
            self.outcome == SubmitOutcome::FinalizedFailed
        }

        pub fn submitted_tx_hash(&self) -> Option<&str> {
            self.submitted_tx_hash.as_deref()
        }
    }

    impl std::fmt::Display for ChainSubmitError {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str(&self.message)
        }
    }

    impl From<String> for ChainSubmitError {
        fn from(message: String) -> Self {
            Self {
                message,
                submitted_tx_hash: None,
                outcome: SubmitOutcome::Unconfirmed,
                rejection: None,
            }
        }
    }

    /// prepare 阶段产物:随会话持久化,submit 阶段重建校验。 / Prepare stage artifacts: with session persistence, rebuild verification in the submit stage.
    pub struct PreparedChainSign {
        pub nonce: u32,
        pub(crate) genesis_hash: [u8; 32],
        /// 给 QR 的审阅载荷，协议升级沿用钱包支持的 32 字节签名模式。
        pub payload: Vec<u8>,
        /// sha256(签名输入) hex,submit 阶段重建校验防 runtime 漂移。 / Sha256 (signature input) hex, submit stage reconstruction verification to prevent runtime drift.
        pub signing_hash_hex: String,
    }

    async fn rpc_post(method: &str, params: Value) -> Result<Value, String> {
        let url = chain_http_url()?;
        // 与链读入口共用桌面证书信任，超时仍按每次 RPC 请求单独限制。 / Share desktop certificate trust with the chain read portal, and the timeout is still limited separately for each RPC request.
        let client = crate::chain_url::rpc_http_client()?;
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let resp: Value = client
            .post(url)
            .timeout(std::time::Duration::from_secs(RPC_TIMEOUT_SECS))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("rpc {method} request failed: {e}"))?
            .json()
            .await
            .map_err(|e| format!("rpc {method} response decode failed: {e}"))?;
        if let Some(err) = resp.get("error") {
            return Err(format!("rpc {method} error: {err}"));
        }
        resp.get("result")
            .cloned()
            .ok_or_else(|| format!("rpc {method} missing result"))
    }

    pub(crate) async fn fetch_runtime_version() -> Result<(u32, u32), String> {
        let result = rpc_post("state_getRuntimeVersion", Value::Array(vec![])).await?;
        let spec = result
            .get("specVersion")
            .and_then(|v| v.as_u64())
            .ok_or("runtime version missing specVersion")?;
        let tx = result
            .get("transactionVersion")
            .and_then(|v| v.as_u64())
            .ok_or("runtime version missing transactionVersion")?;
        Ok((spec as u32, tx as u32))
    }

    pub(crate) async fn fetch_genesis_hash() -> Result<[u8; 32], String> {
        let result = rpc_post("chain_getBlockHash", Value::Array(vec![Value::from(0)])).await?;
        let text = result.as_str().ok_or("genesis hash malformed")?;
        let bytes = hex::decode(text.strip_prefix("0x").unwrap_or(text))
            .map_err(|e| format!("genesis hash decode failed: {e}"))?;
        <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| "genesis hash must be 32 bytes".to_string())
    }

    fn public_key_to_cc58(account_id: &str) -> Result<String, String> {
        let public = runtime::Transaction::parse_sr25519_public_key(account_id)?;
        Ok(public.to_cc58check_with_version(sp_core::crypto::Cc58AddressFormat::custom(2027)))
    }

    #[cfg(test)]
    tokio::task_local! {
        // The route test drives recovery through the HTTP handler without reaching a live chain.
        pub(crate) static ROUTE_TEST_CHAIN: FinalizedChainSubmit;
    }

    /// 实时读链上 nonce(死规则 P-SIGN-001:nonce 只来自链,不缓存不自增)。 / Real-time reading on the chain nonce (dead rule P-SIGN-001:nonce only comes from the chain, no cache and no self-increment).
    pub async fn fetch_nonce(account_id: &str) -> Result<u32, String> {
        #[cfg(test)]
        if ROUTE_TEST_CHAIN.try_with(|_| ()).is_ok() {
            return Ok(3);
        }
        let cc58 = public_key_to_cc58(account_id)?;
        let result = rpc_post(
            "system_accountNextIndex",
            Value::Array(vec![Value::from(cc58)]),
        )
        .await?;
        result
            .as_u64()
            .map(|v| v as u32)
            .ok_or_else(|| "accountNextIndex malformed".to_string())
    }

    /// prepare:实时取 nonce/版本/创世哈希,构建 QR 审阅载荷与签名校验哈希。 / Prepare: take nonce/version/creation hash in real time, build QR review load and signature verification hash.
    pub async fn prepare_signing(
        call_data: &[u8],
        account_id: &str,
    ) -> Result<PreparedChainSign, String> {
        let nonce = fetch_nonce(account_id).await?;
        let (spec_version, tx_version) = fetch_runtime_version().await?;
        let genesis_hash = fetch_genesis_hash().await?;
        let material = runtime::Transaction::build_signing_material(
            call_data,
            &genesis_hash,
            nonce,
            spec_version,
            tx_version,
        )?;
        let message = material.signing_message(&runtime::Transaction::parse_sr25519_public_key(account_id)?.0);
        let payload = if call_data.starts_with(&[12, 0]) && message.len() == 32 {
            // 升级沿用现有钱包 hash-only 行为，完整 WASM 保存在服务端签名会话。
            message.to_vec()
        } else {
            material.payload
        };
        Ok(PreparedChainSign {
            nonce,
            genesis_hash,
            signing_hash_hex: runtime::Transaction::sha256_hex(&message),
            payload,
        })
    }

    pub async fn assemble_approved_call(
        call_data: &[u8], account_id: &str, signature_hex: &str, nonce: u32,
        expected_signing_hash: &str,
    ) -> Result<Vec<u8>, ChainSubmitError> {
        let (spec_version, tx_version) = fetch_runtime_version().await?;
        let genesis_hash = fetch_genesis_hash().await?;
        let material = runtime::Transaction::build_signing_material(
            call_data,
            &genesis_hash,
            nonce,
            spec_version,
            tx_version,
        )?;
        // 会话期间 runtime 版本/创世哈希不得漂移,否则签名对不上载荷。 / During the session, the runtime version/Genesis hash must not drift, otherwise the signature will not match the load.
        if runtime::Transaction::sha256_hex(
            &material.signing_message(&runtime::Transaction::parse_sr25519_public_key(account_id)?.0),
        ) != expected_signing_hash
        {
            return Err(
                "签名载荷与会话不一致(runtime 版本或创世哈希已变化),请重新发起"
                    .to_string()
                    .into(),
            );
        }

        let account = runtime::Transaction::parse_sr25519_public_key(account_id)?.0;
        let signature = hex::decode(signature_hex.strip_prefix("0x").unwrap_or(signature_hex))
            .map_err(|e| e.to_string())?;
        let registered = if runtime::extrinsic::signature_parts(&signature).map_err(str::to_string)?
            .0
            .is_some()
        {
            let key = runtime::extrinsic::PqPublicKey::hashed_key_for(
                runtime::AccountId::new(account),
            );
            let head = rpc_post("chain_getFinalizedHead", Value::Array(vec![])).await?;
            !rpc_post(
                "state_getStorage",
                serde_json::json!([format!("0x{}", hex::encode(key)), head]),
            )
            .await?
            .is_null()
        } else {
            false
        };
        let extrinsic = runtime::Transaction::assemble_account_signed_extrinsic(
            material, account, &signature, registered,
        )?;
        Ok(extrinsic.encode())

    }

    pub async fn submit_approved_bytes(bytes: &[u8], expected_hash: &str) -> Result<(), ChainSubmitError> {
        let url = chain_ws_url().map_err(|_| "本机节点地址不可用，注册交易未送出".to_owned())?;
        let rpc = crate::chain_url::rpc_client(&url).await
            .map_err(|_| "无法连接本机节点，注册交易未送出".to_owned())?;
        let methods = subxt::backend::legacy::LegacyRpcMethods::<subxt::PolkadotConfig>::new(rpc);
        match tokio::time::timeout(
            std::time::Duration::from_secs(RPC_TIMEOUT_SECS), methods.author_submit_extrinsic(bytes),
        ).await {
            Ok(Ok(hash)) if format!("{hash:#x}") == expected_hash => Ok(()),
            Ok(Err(error)) => Err(ChainSubmitError::from_submit_rpc(expected_hash, error.into())),
            _ => Err(ChainSubmitError::submitted_unconfirmed(expected_hash.into(), "提交结果待确认".into())),
        }
    }

    /// 本地验签后提交交易池，只在最终块确认执行成功时返回。 / Verify the signature locally, submit to the pool, and return after finalized execution succeeds.
    pub async fn assemble_and_submit<F>(
        call_data: &[u8],
        account_id: &str,
        signature_hex: &str,
        nonce: u32,
        expected_signing_hash: &str,
        before_submit: F,
    ) -> Result<FinalizedChainSubmit, ChainSubmitError>
    where
        F: FnOnce(&SubmissionAttempt) -> Result<(), String>,
    {
        let extrinsic_bytes = assemble_approved_call(
            call_data, account_id, signature_hex, nonce, expected_signing_hash,
        ).await?;
        let ws_url = chain_ws_url()?;
        let client = online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for finalized submit failed: {e}"))?;
        let transaction = SubmittableTransaction::from_bytes(client.clone(), extrinsic_bytes);
        let tx_hash = format!("{:#x}", transaction.hash());
        let from_block = client
            .blocks()
            .at_latest()
            .await
            .map_err(|e| format!("read pre-submit finalized block failed: {e}"))?;
        let attempt = SubmissionAttempt {
            tx_hash: tx_hash.clone(),
            from_block_number: u64::from(from_block.number()),
            from_block_hash: from_block.hash().0,
            recovery_block_number: None,
            recovery_block_hash: None,
        };
        // 在任何网络提交前先持久化 tx_hash 与 finalized 扫描锚点；DB 失败时绝不提交。 / Persistent tx_hash and finalized scanning anchor points before submitting any network; never submit when DB fails.
        before_submit(&attempt)?;
        // submit-and-watch 精确绑定本次 extrinsic；只有进入 finalized block 且出现 / Submit-and-watch accurately binds this extrinsic; only enter the finalized block and appear
        // System.ExtrinsicSuccess 才返回，Dropped/Invalid/ExtrinsicFailed/超时全部失败。 / System.ExtrinsicSuccess just returned, Dropped/Invalid/ExtrinsicFailed/Timeout all failed.
        let finalized_result = tokio::time::timeout(
            std::time::Duration::from_secs(WAIT_CONFIRMATION_OBSERVATION_SECS),
            async {
                let unconfirmed =
                    |message| ChainSubmitError::submitted_unconfirmed(tx_hash.clone(), message);
                let progress = transaction
                    .submit_and_watch()
                    .await
                    .map_err(|error| {
                        ChainSubmitError::from_submit_rpc(&tx_hash, error)
                    })?;
                let finalized = progress
                    .wait_for_finalized()
                    .await
                    .map_err(|e| unconfirmed(format!("wait extrinsic finalized failed: {e}")))?;
                let block_hash = finalized.block_hash();
                let events = finalized
                    .wait_for_success()
                    .await
                    .map_err(|error| match error {
                        subxt::Error::Runtime(cause) => ChainSubmitError {
                            message: cause.to_string(),
                            submitted_tx_hash: Some(tx_hash.clone()),
                            outcome: SubmitOutcome::FinalizedFailed,
                            rejection: None,
                        },
                        other => unconfirmed(format!("read finalized execution result failed: {other}")),
                    })?;
                let mut success = false;
                for event in events.iter() {
                    let event = event.map_err(|e| unconfirmed(format!("decode finalized event failed: {e}")))?;
                    if event.pallet_name() == "System" && event.variant_name() == "ExtrinsicSuccess" {
                        success = true;
                    }
                }
                if !success {
                    return Err(unconfirmed("submitted extrinsic finalized without System.ExtrinsicSuccess".into()));
                }
                let block = client
                    .blocks()
                    .at(block_hash)
                    .await
                    .map_err(|e| unconfirmed(format!("read finalized extrinsic block failed: {e}")))?;
                Ok::<_, ChainSubmitError>((u64::from(block.number()), block_hash.0))
            },
        )
        .await;
        let (block_number, block_hash) = match finalized_result {
            Ok(result) => result?,
            Err(_) => {
                return Err(ChainSubmitError::submitted_unconfirmed(
                    tx_hash,
                    format!(
                        "交易 finalized 观察窗口已结束({WAIT_CONFIRMATION_OBSERVATION_SECS} 秒)，结果未知"
                    ),
                ));
            }
        };

        Ok(FinalizedChainSubmit {
            tx_hash,
            block_number,
            block_hash,
        })
    }

    /// 恢复 submit-and-watch 断线/超时后的结果：从 finalized head（或持久化游标） / Restore the result after submit-and-watch disconnection/timeout: from finalized head (or persistent cursor)
    /// 分批向提交前锚点回扫，并要求目标 extrinsic 自身存在 System.ExtrinsicSuccess。 / Scan back to the anchor points before submission in batches, and require the target extrinsic itself to exist System.ExtrinsicSuccess.
    /// 只有确实扫描到锚点才返回 Exhausted；中途必须返回并持久化下一批游标。 / Only when it is really scanned to the anchor point will it return Exhausted; it must return halfway and persist the next batch of cursors.
    pub(crate) async fn find_finalized_success(
        tx_hash_hex: &str,
        from_block_number: u64,
        from_block_hash: [u8; 32],
        recovery_block_number: Option<u64>,
        recovery_block_hash: Option<[u8; 32]>,
    ) -> Result<FinalizedRecoveryScan, String> {
        scan_finalized(tx_hash_hex, from_block_number, from_block_hash,
            recovery_block_number, recovery_block_hash, false).await
    }

    pub async fn find_finalized_registration(
        tx_hash_hex: &str, from_block_number: u64, from_block_hash: [u8; 32],
        cursor: Option<(u64, [u8; 32])>,
    ) -> Result<FinalizedRecoveryScan, String> {
        scan_finalized(tx_hash_hex, from_block_number, from_block_hash,
            cursor.map(|entry| entry.0), cursor.map(|entry| entry.1), true).await
    }

    async fn scan_finalized(
        tx_hash_hex: &str, from_block_number: u64, from_block_hash: [u8; 32],
        recovery_block_number: Option<u64>, recovery_block_hash: Option<[u8; 32]>,
        registration: bool,
    ) -> Result<FinalizedRecoveryScan, String> {
        if recovery_block_number.is_some() != recovery_block_hash.is_some() {
            return Err("finalized recovery cursor is incomplete".to_string());
        }
        #[cfg(test)]
        if let Ok(result) = ROUTE_TEST_CHAIN.try_with(|finalized| {
            if finalized.tx_hash == tx_hash_hex {
                Ok(FinalizedRecoveryScan::Found(finalized.clone()))
            } else {
                Ok(FinalizedRecoveryScan::Exhausted)
            }
        }) {
            return result;
        }
        let raw = hex::decode(tx_hash_hex.strip_prefix("0x").unwrap_or(tx_hash_hex))
            .map_err(|e| format!("submitted tx hash decode failed: {e}"))?;
        let target_hash = subxt::utils::H256(
            <[u8; 32]>::try_from(raw.as_slice())
                .map_err(|_| "submitted tx hash must be 32 bytes".to_string())?,
        );
        let ws_url = chain_ws_url()?;
        let client = online_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain ws for finalized recovery failed: {e}"))?;
        let mut block = match (recovery_block_number, recovery_block_hash) {
            (Some(cursor_number), Some(cursor_hash)) => {
                let block = client
                    .blocks()
                    .at(subxt::utils::H256(cursor_hash))
                    .await
                    .map_err(|e| format!("read finalized recovery cursor block failed: {e}"))?;
                if u64::from(block.number()) != cursor_number {
                    return Err("finalized recovery cursor number/hash mismatch".to_string());
                }
                block
            }
            (None, None) => client
                .blocks()
                .at_latest()
                .await
                .map_err(|e| format!("read latest finalized block failed: {e}"))?,
            _ => unreachable!("cursor completeness checked above"),
        };

        for _ in 0..FINALIZED_RECOVERY_BATCH_BLOCKS {
            let block_hash = block.hash();
            let block_number = u64::from(block.number());
            if block_number < from_block_number {
                return Err("finalized recovery cursor moved below submission anchor".to_string());
            }
            if block_has_successful_extrinsic_at(&block, &target_hash, registration).await? {
                return Ok(FinalizedRecoveryScan::Found(FinalizedChainSubmit {
                    tx_hash: tx_hash_hex.to_string(),
                    block_number,
                    block_hash: block_hash.0,
                }));
            }
            if block_number == from_block_number {
                if block_hash.0 != from_block_hash {
                    return Err("finalized recovery anchor hash mismatch".to_string());
                }
                return Ok(FinalizedRecoveryScan::Exhausted);
            }
            let parent_hash = block.header().parent_hash;
            block = client
                .blocks()
                .at(parent_hash)
                .await
                .map_err(|e| format!("read parent finalized block failed: {e}"))?;
        }
        Ok(FinalizedRecoveryScan::Continue {
            cursor_block_number: u64::from(block.number()),
            cursor_block_hash: block.hash().0,
        })
    }

    /// 仅查找本次出款的原交易。上链失败与观察中分别返回。
    pub async fn recover_payout(
        tx_hash: &str, from_height: u64, from_hash: [u8; 32], cursor: Option<(u64, [u8; 32])>,
    ) -> Result<Value, String> {
        let (height, hash) = cursor.map_or((None, None), |(height, hash)| (Some(height), Some(hash)));
        match find_finalized_success(tx_hash, from_height, from_hash, height, hash).await {
            Ok(FinalizedRecoveryScan::Found(found)) => Ok(json!({
                "status": "finalized", "height": found.block_number,
                "blockHash": format!("0x{}", hex::encode(found.block_hash)),
            })),
            Ok(FinalizedRecoveryScan::Continue { cursor_block_number, cursor_block_hash }) => Ok(json!({
                "status": "pending", "cursor": { "height": cursor_block_number,
                    "hash": format!("0x{}", hex::encode(cursor_block_hash)) },
            })),
            Ok(FinalizedRecoveryScan::Exhausted) => Ok(json!({"status":"pending"})),
            Err(error) if error == FINALIZED_EXECUTION_FAILED =>
                Ok(json!({"status":"failed"})),
            Err(error) => Err(error),
        }
    }

    /// 只核对已持久化的最终结果，不提交交易；拒绝非 canonical/finalized 区块和失败 extrinsic。 / Only check the persistent final results and do not submit transactions; reject non-canonical/finalized blocks and failure extrinsic.
    pub(crate) async fn verify_finalized_submit(
        finalized: &FinalizedChainSubmit,
    ) -> Result<(), String> {
        #[cfg(test)]
        if let Ok(result) = ROUTE_TEST_CHAIN.try_with(|expected| {
            if expected.tx_hash == finalized.tx_hash
                && expected.block_number == finalized.block_number
                && expected.block_hash == finalized.block_hash
            {
                Ok(())
            } else {
                Err("stored result does not match the finalized test receipt".into())
            }
        }) {
            return result;
        }
        let view = crate::chain_runtime::FinalizedChainView::connect().await?;
        if finalized.block_number > u64::from(view.block_number) {
            return Err("stored result is not finalized".into());
        }
        let rpc_url = chain_ws_url()?;
        let rpc = subxt::backend::legacy::LegacyRpcMethods::<subxt::PolkadotConfig>::new(
            crate::chain_url::rpc_client(&rpc_url).await?,
        );
        let number = u32::try_from(finalized.block_number)
            .map_err(|_| "finalized block number exceeds runtime capacity")?;
        let hash = rpc
            .chain_get_block_hash(Some(number.into()))
            .await
            .map_err(|e| e.to_string())?
            .ok_or("finalized block missing")?;
        if hash.0 != finalized.block_hash {
            return Err("stored result has noncanonical block hash".into());
        }
        let block = view
            .client
            .blocks()
            .at(hash)
            .await
            .map_err(|e| e.to_string())?;
        let raw = hex::decode(
            finalized
                .tx_hash
                .strip_prefix("0x")
                .ok_or("invalid finalized transaction hash")?,
        )
        .map_err(|e| e.to_string())?;
        let target = subxt::utils::H256(
            <[u8; 32]>::try_from(raw.as_slice())
                .map_err(|_| "invalid finalized transaction hash length")?,
        );
        if !block_has_successful_extrinsic(&block, &target).await? {
            return Err("stored finalized transaction missing".into());
        }
        Ok(())
    }

    async fn block_has_successful_extrinsic(
        block: &subxt::blocks::Block<subxt::PolkadotConfig, subxt::OnlineClient<subxt::PolkadotConfig>>,
        target_hash: &subxt::utils::H256,
    ) -> Result<bool, String> {
        block_has_successful_extrinsic_at(block, target_hash, false).await
    }

    async fn block_has_successful_extrinsic_at(
        block: &subxt::blocks::Block<subxt::PolkadotConfig, subxt::OnlineClient<subxt::PolkadotConfig>>,
        target_hash: &subxt::utils::H256, registration: bool,
    ) -> Result<bool, String> {
        let extrinsics = block
            .extrinsics()
            .await
            .map_err(|e| format!("read finalized block extrinsics failed: {e}"))?;
        for extrinsic in extrinsics.iter() {
            if extrinsic.hash() != *target_hash {
                continue;
            }
            if registration {
                let view = crate::chain_runtime::FinalizedChainView::connect_at(Some(block.hash().0)).await?;
                for event in view.events().await?.iter() {
                    let event = event.map_err(|e| e.to_string())?;
                    if event.phase() != subxt::events::Phase::ApplyExtrinsic(extrinsic.index())
                        || event.pallet_name() != "System"
                    { continue; }
                    match event.variant_name() {
                        "ExtrinsicFailed" => {
                            let error = subxt::error::DispatchError::decode_from(event.field_bytes(), view.metadata());
                            let code = match error {
                                Ok(subxt::error::DispatchError::Module(module)) => module.details().ok()
                                    .map(|details| format!("{}::{}", details.pallet.name(), details.variant.name)),
                                _ => None,
                            };
                            return Err(format!("registration failed: {}", code.as_deref().unwrap_or("Unknown")));
                        }
                        "ExtrinsicSuccess" => return Ok(true),
                        _ => {}
                    }
                }
                return Err("缺少原注册交易执行回执".into());
            }
            let events = extrinsic
                .events()
                .await
                .map_err(|e| format!("read finalized extrinsic events failed: {e}"))?;
            let mut success = false;
            for event in events.iter() {
                let event =
                    event.map_err(|e| format!("decode finalized extrinsic event failed: {e}"))?;
                if event.pallet_name() == "System" && event.variant_name() == "ExtrinsicFailed" {
                    return Err(FINALIZED_EXECUTION_FAILED.into());
                }
                if event.pallet_name() == "System" && event.variant_name() == "ExtrinsicSuccess" {
                    success = true;
                }
            }
            if !success {
                return Err(
                    "submitted extrinsic finalized without System.ExtrinsicSuccess".to_string(),
                );
            }
            return Ok(true);
        }
        Ok(false)
    }

    #[cfg(test)]
    // 交易编码夹具失败即代表链调用契约回归，断言式解包仅限测试。 / The failure of transaction coding fixtures represents the chain call contract regression testing, and assertions unpacking is only for testing.
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        tx_tests!(transactions_submit);
    }

    /// 交易哈希固定32字节解析，沿用原实现。 / The transaction hash is fixed and parsed by 32 bytes, and the original implementation is used.
    pub fn parse_hex32(value: &str) -> Option<[u8; 32]> {
        let raw = hex::decode(value.strip_prefix("0x")?).ok()?;
        raw.try_into().ok()
    }
}
