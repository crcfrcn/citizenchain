//! 注册局任免决定绑定当前经办局与详情机构，签署和投递沿用宿主任免接口。
use crate::citizens::chain_identity::{IdentityOperations, ensure_record_in_admin_scope};
use axum::{
    Json,
    body::to_bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use entitybase::roles::{
    ROLE_CODE_ACCOUNT_ADMINISTRATOR, ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
    ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER, ROLE_CODE_LEGAL_REPRESENTATIVE,
    ROLE_CODE_SYSTEM_ADMINISTRATOR,
};
use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
use nodeon::institutions::{
    AppointmentChange, AppointmentInput, ConfigurationProof, ConfigurationSigning,
    prepare_module_appointment, recheck_appointment,
};
use nodeon::{
    AppState, Db, api_error,
    authentication::login::AdminAuthContext,
    chain_identity, chain_runtime,
    modules::model::SubmitFailure,
    require_admin_any,
    response::ApiResponse,
    transactions::{
        handler::{self, ChainSubmitInput},
        session::{ChainSignSession, SessionLease},
    },
};
use onpsql::institution::appointment;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub(super) const PURPOSE: &str = "registry_appointment";

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Decision {
    cid_number: String,
    change: Value,
    mode: Option<u8>,
    expected_state_hash: Option<String>,
    expires_at: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Sign {
    id: Uuid,
    decision: Decision,
    actor_role_code: String,
    step: Step,
}

#[derive(Deserialize)]
#[serde(
    tag = "phase",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Step {
    Review,
    Approval {
        role_code: String,
        person_cid: String,
    },
    Save {
        proof: Proof,
    },
    Transaction,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Proof {
    role_code: String,
    person_cid: String,
    account_id: String,
    signature: String,
}

#[derive(Deserialize)]
pub(super) struct Page {
    page: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct PersonQuery {
    wallet: Option<String>,
    person_cid: Option<String>,
}

enum PersonLookup {
    Wallet([u8; 32]),
    Cid(String),
}

impl PersonQuery {
    fn lookup(self) -> Result<PersonLookup, Response> {
        match (self.wallet, self.person_cid) {
            (Some(wallet), None) => nodeon::parse_account_id_bytes(wallet.trim())
                .map(PersonLookup::Wallet)
                .ok_or_else(|| invalid("钱包账户无效")),
            (None, Some(cid)) => {
                let cid = cid.trim();
                let parts = genesis::cid::number::parse_cid_number_parts(cid)
                    .map_err(|_| invalid("人员 CID 无效"))?;
                if !matches!(&parts.institution, b"CTZN" | b"NATP") {
                    return Err(invalid("人员 CID 无效"));
                }
                Ok(PersonLookup::Cid(cid.to_owned()))
            }
            _ => Err(invalid("请提供一个钱包账户或人员 CID")),
        }
    }
}

fn invalid(message: &str) -> Response {
    api_error(StatusCode::BAD_REQUEST, 1001, message)
}
fn denied() -> Response {
    api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权办理该机构任免")
}
fn missing() -> Response {
    api_error(StatusCode::NOT_FOUND, 1004, "任免记录不存在")
}
fn conflict() -> Response {
    api_error(StatusCode::CONFLICT, 1001, "任免记录已变化，请重新打开详情")
}
fn unavailable(error: String) -> Response {
    tracing::warn!(%error, "注册局任免处理失败");
    api_error(StatusCode::BAD_GATEWAY, 2004, "暂无法核验任免状态")
}
fn response(data: Value) -> Response {
    Json(ApiResponse {
        code: 0,
        message: "ok".into(),
        data,
    })
    .into_response()
}

fn context(state: &AppState, headers: &HeaderMap) -> Result<AdminAuthContext, Response> {
    let ctx = require_admin_any(state, headers)?;
    if ctx.private_application || !onstate::access::is_registry_context(&ctx) {
        return Err(denied());
    }
    Ok(ctx)
}

fn in_scope(actor: &str, target: &str, registrar: Option<&str>) -> bool {
    if actor == target {
        return true;
    }
    registrar == Some(actor)
        && (actor == FEDERAL_REGISTRY_CID
            || genesis::cid::number::cid_scope_codes(actor.as_bytes()).is_ok_and(|area| {
                genesis::cid::number::cid_scope_codes(target.as_bytes()) == Ok(area)
            }))
}

async fn target(
    state: &AppState,
    headers: &HeaderMap,
    cid: &str,
) -> Result<AdminAuthContext, Response> {
    let ctx = context(state, headers)?;
    genesis::cid::number::parse_cid_number_parts(cid).map_err(|_| invalid("机构 CID 无效"))?;
    if cid != ctx.institution_cid_number {
        onstate::access::ensure_registry_business(&ctx)?;
        let entry = chain_runtime::read_institution_directory_entry(cid)
            .await
            .map_err(unavailable)?
            .ok_or_else(missing)?;
        if !in_scope(&ctx.institution_cid_number, cid, entry.registrar.as_deref()) {
            return Err(denied());
        }
    }
    Ok(ctx)
}

fn actor_roles(ctx: &AdminAuthContext, cid: &str) -> Vec<String> {
    let own = ctx.institution_cid_number == cid;
    ctx.roles
        .iter()
        .filter(|role| {
            let code = role.code.as_bytes();
            if own {
                matches!(
                    code,
                    ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_SYSTEM_ADMINISTRATOR
                )
            } else {
                entitybase::roles::is_registry_commissioner_role(
                    ctx.institution_cid_number.as_bytes(),
                    code,
                )
            }
        })
        .map(|role| role.code.clone())
        .collect()
}

fn validate_decision(
    ctx: &AdminAuthContext,
    cid: &str,
    decision: &Decision,
    role: &str,
) -> Result<(), Response> {
    let own = ctx.institution_cid_number == cid;
    if decision.cid_number != cid || !actor_roles(ctx, cid).iter().any(|code| code == role) {
        return Err(denied());
    }
    if !matches!((own, decision.mode), (true, Some(0 | 1)) | (false, None))
        || (decision.mode == Some(1) && role.as_bytes() != ROLE_CODE_SYSTEM_ADMINISTRATOR)
    {
        return Err(invalid("任免决定和签署方式不匹配"));
    }
    match decision.change.get("kind").and_then(Value::as_str) {
        Some("representative" | "administrator" | "accountAdministrators") => Ok(()),
        Some("registryCommissioners") if own => Ok(()),
        _ => Err(invalid("该岗位不属于注册局任职办理范围")),
    }
}

fn appointment_input(
    decision: &Decision,
    actor_role_code: String,
    signing: Option<ConfigurationSigning>,
) -> Result<AppointmentInput, Response> {
    let change: AppointmentChange =
        serde_json::from_value(decision.change.clone()).map_err(|_| invalid("任免资料格式无效"))?;
    Ok(AppointmentInput {
        cid_number: decision.cid_number.clone(),
        mode: decision.mode,
        actor_role_code,
        change,
        expected_state_hash: decision.expected_state_hash.clone(),
        expires_at: decision.expires_at,
        signing,
    })
}

fn summary(ctx: &AdminAuthContext, row: appointment::ListEntry) -> Result<Value, String> {
    let record = row.record;
    let failure = row.failure_reason.or_else(|| {
        row.unsubmitted_session_unavailable
            .then(|| "交易未提交，签名会话已失效".into())
    });
    let proofs: Vec<Proof> =
        serde_json::from_value(record.approval_list).map_err(|error| error.to_string())?;
    let approvals: Vec<_> = proofs.into_iter().map(|proof| json!({
        "roleCode":proof.role_code, "personCid":proof.person_cid, "currentWallet":proof.account_id == ctx.account_id,
    })).collect();
    Ok(json!({
        "id":row.id, "decision":record.decision_body, "approvals":approvals, "requestId":record.request_id,
        "txHash":record.receipt_hash, "blockNumber":record.receipt_block, "failure":failure,
    }))
}

pub(super) async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cid): Path<String>,
    Query(page): Query<Page>,
) -> Response {
    let result = async {
        let ctx = target(&state, &headers, &cid).await?;
        let rows = state
            .db
            .with_client(|db| appointment::list_for_target(db, &cid, page.page.unwrap_or_default()))
            .map_err(unavailable)?;
        let has_more = rows.len() > 20;
        let items = rows
            .into_iter()
            .take(20)
            .map(|row| summary(&ctx, row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(unavailable)?;
        Ok(response(
            json!({"items":items,"hasMore":has_more,"actorRoles":actor_roles(&ctx,&cid)}),
        ))
    }
    .await;
    result.unwrap_or_else(|error| error)
}

pub(super) async fn detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((cid, id)): Path<(String, Uuid)>,
) -> Response {
    let result = async {
        let ctx = target(&state, &headers, &cid).await?;
        let row = state
            .db
            .with_client(|db| appointment::find_for_target(db, &cid, &id.to_string()))
            .map_err(unavailable)?
            .ok_or_else(missing)?;
        Ok(response(summary(&ctx, row).map_err(unavailable)?))
    }
    .await;
    result.unwrap_or_else(|error| error)
}

pub(super) async fn options(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cid): Path<String>,
) -> Response {
    let result = async {
        let ctx = target(&state, &headers, &cid).await?;
        let actors = actor_roles(&ctx, &cid);
        if actors.is_empty() {
            return Err(denied());
        }
        let code = genesis::cid::code::institution_code_from_cid_number(&cid)
            .and_then(|code| genesis::cid::code::institution_code_text(&code))
            .ok_or_else(|| invalid("机构 CID 无效"))?;
        let identity =
            chain_runtime::identity_from_binding_parts(code, Some(&cid)).map_err(unavailable)?;
        let governance = nodeon::institutions::fetch_governance_state(
            &identity,
            state.modules.specialized_roles(),
        )
        .await
        .map_err(unavailable)?;
        let own = cid == ctx.institution_cid_number;
        let roles: Vec<_> = governance
            .roles
            .into_iter()
            .filter(|role| {
                role.active
                    && (matches!(
                        role.role_code.as_bytes(),
                        ROLE_CODE_LEGAL_REPRESENTATIVE
                            | ROLE_CODE_SYSTEM_ADMINISTRATOR
                            | ROLE_CODE_ACCOUNT_ADMINISTRATOR
                    ) || own
                        && matches!(
                            role.role_code.as_bytes(),
                            ROLE_CODE_CITY_REGISTRY_COMMISSIONER
                                | ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
                        ))
            })
            .collect();
        Ok(response(
            json!({"roles":roles,"actorRoles":actors,"own":own}),
        ))
    }
    .await;
    result.unwrap_or_else(|error| error)
}

pub(super) async fn person(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cid): Path<String>,
    Query(query): Query<PersonQuery>,
) -> Response {
    let result = async {
        let ctx = target(&state, &headers, &cid).await?;
        if actor_roles(&ctx, &cid).is_empty() {
            return Err(denied());
        }
        let lookup = query.lookup()?;
        let view = chain_runtime::FinalizedChainView::connect()
            .await
            .map_err(unavailable)?;
        let storage = view.storage();
        let person_cid = match lookup {
            PersonLookup::Wallet(wallet) => {
                chain_identity::read_personal_wallet_at(&storage, wallet)
                    .await
                    .map_err(unavailable)?
                    .map(|(cid, _)| cid)
                    .ok_or_else(|| invalid("钱包没有有效的人员 CID 绑定"))?
            }
            PersonLookup::Cid(cid) => cid,
        };
        let (mut family_name, mut given_name) =
            chain_identity::read_candidate_name_at(&storage, &person_cid)
                .await
                .map_err(unavailable)?;
        if family_name.trim().is_empty() && given_name.trim().is_empty() {
            // 链下姓名仅从经办局有权访问的档案补充。
            if let Some(record) = state
                .db
                .find_citizen_by_cid(&person_cid)
                .map_err(unavailable)?
                .filter(|record| ensure_record_in_admin_scope(&ctx, record).is_ok())
            {
                family_name = record.family_name;
                given_name = record.given_name;
            }
        }
        Ok(response(json!({
            "personCid":person_cid, "familyName":family_name.trim(), "givenName":given_name.trim(),
        })))
    }
    .await;
    result.unwrap_or_else(|error| error)
}

fn verify(proof: &Proof) -> ConfigurationSigning {
    ConfigurationSigning::Verify {
        role_code: proof.role_code.clone(),
        person_cid: proof.person_cid.clone(),
        account_id: proof.account_id.clone(),
        signature: proof.signature.clone(),
    }
}

fn append_proof(proofs: &mut Vec<Proof>, proof: Proof, own: bool) -> Result<(), Response> {
    if proofs.contains(&proof) {
        return Ok(());
    }
    if proofs.len() >= 64
        || proofs.iter().any(|previous| {
            previous.person_cid == proof.person_cid
                && (!own || previous.role_code == proof.role_code)
        })
    {
        return Err(invalid("同一人员或岗位已签署"));
    }
    proofs.push(proof);
    Ok(())
}

pub(super) async fn sign(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cid): Path<String>,
    Json(input): Json<Sign>,
) -> Response {
    let result = async {
        let ctx = target(&state, &headers, &cid).await?;
        let Sign {
            id,
            decision,
            actor_role_code,
            step,
        } = input;
        validate_decision(&ctx, &cid, &decision, &actor_role_code)?;
        let address = id.to_string();
        let body = serde_json::to_value(&decision).map_err(|_| invalid("任免决定无效"))?;
        let record = state
            .db
            .with_client(|db| appointment::find(db, &address))
            .map_err(unavailable)?;
        if record
            .as_ref()
            .is_some_and(|value| value.decision_body != body || value.request_id.is_some())
        {
            return Err(conflict());
        }
        match step {
            Step::Review => {
                let prepare = appointment_input(&decision, actor_role_code, None)?;
                let result =
                    prepare_module_appointment(state, headers, prepare, PURPOSE, None).await;
                if !result.status().is_success() {
                    return Err(result);
                }
                let raw = to_bytes(result.into_body(), 512 * 1024)
                    .await
                    .map_err(|error| unavailable(error.to_string()))?;
                let mut review: Value =
                    serde_json::from_slice(&raw).map_err(|error| unavailable(error.to_string()))?;
                if let Some(expected) = &decision.expected_state_hash {
                    if review["data"]["expectedStateHash"].as_str() != Some(expected) {
                        return Err(conflict());
                    }
                }
                review["data"]["expiresAt"] = json!(
                    decision
                        .expires_at
                        .unwrap_or_else(|| chrono::Utc::now().timestamp() as u64
                            + genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS)
                );
                Ok(Json(review).into_response())
            }
            Step::Approval {
                role_code,
                person_cid,
            } => {
                let account_id = (person_cid == ctx.person_cid).then_some(ctx.account_id);
                let signing = ConfigurationSigning::Approval {
                    role_code,
                    person_cid,
                    account_id,
                };
                let prepare = appointment_input(&decision, actor_role_code, Some(signing))?;
                Ok(prepare_module_appointment(state, headers, prepare, PURPOSE, None).await)
            }
            Step::Save { proof } => {
                let prepare = appointment_input(&decision, actor_role_code, Some(verify(&proof)))?;
                let verified =
                    prepare_module_appointment(state.clone(), headers, prepare, PURPOSE, None)
                        .await;
                if !verified.status().is_success() {
                    return Err(verified);
                }
                let mut approvals = match record {
                    Some(value) => serde_json::from_value(value.approval_list)
                        .map_err(|error| unavailable(error.to_string()))?,
                    None => Vec::new(),
                };
                append_proof(&mut approvals, proof, cid == ctx.institution_cid_number)?;
                let saved = state
                    .db
                    .with_client(|db| {
                        appointment::save(db, &address, &body, &json!(approvals), None)
                    })
                    .map_err(unavailable)?;
                if !saved {
                    return Err(conflict());
                }
                Ok(response(json!({"id":id})))
            }
            Step::Transaction => {
                let record = record.ok_or_else(missing)?;
                let approvals: Vec<Proof> = serde_json::from_value(record.approval_list.clone())
                    .map_err(|error| unavailable(error.to_string()))?;
                let signing = ConfigurationSigning::Transaction {
                    role_code: actor_role_code.clone(),
                    approvals: approvals
                        .into_iter()
                        .map(|proof| ConfigurationProof {
                            role_code: proof.role_code,
                            account_id: proof.account_id,
                            signature: proof.signature,
                        })
                        .collect(),
                };
                let prepare = appointment_input(&decision, actor_role_code, Some(signing))?;
                let binding =
                    json!({"decisionId":address,"body":body,"approvals":record.approval_list});
                Ok(
                    prepare_module_appointment(state, headers, prepare, PURPOSE, Some(&binding))
                        .await,
                )
            }
        }
    }
    .await;
    result.unwrap_or_else(|error| error)
}

fn decision_id(session: &ChainSignSession) -> Result<&str, String> {
    if session.purpose != PURPOSE {
        return Err("签名用途不是注册局任免".into());
    }
    session.context["module"]["decisionId"]
        .as_str()
        .ok_or_else(|| "缺少任免决定编号".into())
}

fn matches_call(mode: Option<u8>, call: &[u8]) -> bool {
    match mode {
        None => matches!(call.get(..2), Some([30 | 31, 2])),
        Some(index @ (0 | 1)) => call.starts_with(&[15, index]),
        _ => false,
    }
}

pub(super) async fn submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((cid, id)): Path<(String, Uuid)>,
    Json(input): Json<ChainSubmitInput>,
) -> Response {
    let result = async {
        let ctx = target(&state, &headers, &cid).await?;
        let address = id.to_string();
        let row = state
            .db
            .with_client(|db| appointment::find_for_target(db, &cid, &address))
            .map_err(unavailable)?
            .ok_or_else(missing)?;
        let record = row.record;
        if row.failure_reason.is_some()
            || record
                .request_id
                .as_ref()
                .is_some_and(|previous| *previous != input.request_id)
        {
            return Err(conflict());
        }
        if let (Some(hash), Some(block)) = (&record.receipt_hash, record.receipt_block) {
            return Ok(response(json!({"txHash":hash,"blockNumber":block})));
        }
        let session = state
            .db
            .find_chain_sign_session(&input.request_id)
            .map_err(unavailable)?
            .ok_or_else(missing)?;
        let decision: Decision = serde_json::from_value(record.decision_body.clone())
            .map_err(|error| unavailable(error.to_string()))?;
        let role = session.context["actor_role_code"]
            .as_str()
            .ok_or_else(denied)?;
        validate_decision(&ctx, &cid, &decision, role)?;
        let binding = &session.context["module"];
        if decision_id(&session).ok() != Some(address.as_str())
            || binding["body"] != record.decision_body
            || binding["approvals"] != record.approval_list
            || session.account_id != ctx.account_id
            || input.account_id != session.account_id
            || !matches_call(decision.mode, &session.call_data)
        {
            return Err(invalid("交易签名与任免决定不匹配"));
        }
        if record.request_id.is_none() {
            recheck_appointment(&state, &ctx, &session.call_data).await?;
            nodeon::transactions::chain_submit::assemble_approved_call(
                &session.call_data,
                &input.account_id,
                &input.signature,
                session.nonce,
                &session.signing_hash,
            )
            .await
            .map_err(|_| invalid("任免交易签名无效"))?;
            if !state
                .db
                .with_client(|db| {
                    appointment::save(
                        db,
                        &address,
                        &record.decision_body,
                        &record.approval_list,
                        Some(&input.request_id),
                    )
                })
                .map_err(unavailable)?
            {
                return Err(conflict());
            }
        }
        Ok(
            handler::submit_chain_sign(State(state), headers, Json(input))
                .await
                .into_response(),
        )
    }
    .await;
    result.unwrap_or_else(|error| error)
}

pub(super) async fn recheck(
    state: &AppState,
    ctx: &AdminAuthContext,
    session: &ChainSignSession,
) -> Result<(), Response> {
    let id = decision_id(session).map_err(unavailable)?;
    let binding = &session.context["module"];
    let decision: Decision = serde_json::from_value(binding["body"].clone())
        .map_err(|error| unavailable(error.to_string()))?;
    let role = session.context["actor_role_code"]
        .as_str()
        .ok_or_else(denied)?;
    validate_decision(ctx, &decision.cid_number, &decision, role)?;
    if !matches_call(decision.mode, &session.call_data)
        || !state
            .db
            .with_client(|db| {
                appointment::matches_submission(
                    db,
                    id,
                    &session.request_id,
                    &binding["body"],
                    &binding["approvals"],
                )
            })
            .map_err(unavailable)?
    {
        return Err(conflict());
    }
    recheck_appointment(state, ctx, &session.call_data).await
}

pub(super) fn failure(
    db: &Db,
    session: &ChainSignSession,
    failure: SubmitFailure,
) -> Result<bool, String> {
    let id = decision_id(session)?;
    let reason = match failure {
        SubmitFailure::PoolRejected => "交易池拒绝任免交易",
        SubmitFailure::Finalized => "链上执行失败",
    };
    if !db.with_client(|conn| appointment::record_failure(conn, id, &session.request_id, reason))? {
        return Err("任免失败回执未匹配原提交".into());
    }
    Ok(true)
}

pub(super) fn complete(
    db: &Db,
    session: &ChainSignSession,
    lease: &SessionLease,
    finalized: &nodeon::chain_submit::FinalizedChainSubmit,
) -> Result<Option<Value>, Response> {
    let id = decision_id(session).map_err(unavailable)?;
    let block =
        i64::try_from(finalized.block_number).map_err(|error| unavailable(error.to_string()))?;
    handler::commit_projection(db, session, lease, &finalized.tx_hash, |tx| {
        if !appointment::complete(tx, id, &session.request_id, &finalized.tx_hash, block)? {
            return Err("任免成功回执未匹配原提交".into());
        }
        Ok(None)
    })
    .map_err(unavailable)
}

#[cfg(test)]
mod tests {
    registry_appointments_tests!();
}
