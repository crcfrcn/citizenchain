//! 总统府独占任免决定、岗位批准与回执；只通过宿主公开接口组装和提交交易。
use axum::{extract::State, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}, Json};
use nodeon::{api_error, require_admin_any, AppState, Db, response::ApiResponse};
use nodeon::institutions::{AppointmentInput, AppointmentChange, ConfigurationSigning, ConfigurationProof,
    appointment_review_at, configuration_review_at, fetch_governance_state, prepare_module_appointment,
    registration_snapshot_at, GovernanceRole};
use entitybase::appointments::InstitutionAppointment;
use entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
use onpsql::institution::appointment;
use serde::{Deserialize, Serialize};

pub(super) const PURPOSE: &str = "courtyard_appointment";

fn input_error(error: String) -> Response { api_error(StatusCode::BAD_REQUEST, 1001, &error) }
fn read_error(error: String) -> Response {
    tracing::warn!(%error, "总统府任免读取失败");
    api_error(StatusCode::BAD_GATEWAY, 2004, "暂无法核验总统府任免状态")
}

use nodeon::{modules::capability::{CapabilitySet, base_capabilities}, workspace::model::{WorkspaceKind, WorkspaceSection}};

pub(super) fn workspace(code: &str) -> Option<(CapabilitySet, WorkspaceKind, Vec<WorkspaceSection>)> {
    if code != "PRS" {
        return None;
    }
    let capabilities = base_capabilities(code);
    Some((capabilities, WorkspaceKind::Public, nodeon::workspace::manifest::own_institution_sections(capabilities)))
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CourtyardDecision {
    id: uuid::Uuid,
    cid_number: String,
    change: serde_json::Value,
    person_cid: String,
    operation: CourtyardOperation,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<u8>,
    #[serde(default)]
    expected_state_hash: String,
    #[serde(default)]
    expires_at: u64,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum CourtyardOperation { Appoint, Remove }

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CourtyardProof {
    role_code: String,
    person_cid: String,
    account_id: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CourtyardSave {
    decision: CourtyardDecision,
    approvals: Vec<CourtyardProof>,
    submission: Option<nodeon::transactions::handler::ChainSubmitInput>,
}

#[derive(Deserialize)]
#[serde(tag = "phase", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
enum CourtyardStep {
    Review,
    Approval { role_code: String, person_cid: String, account_id: Option<String> },
    Verify { proof: CourtyardProof },
    Transaction { approvals: Vec<CourtyardProof> },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CourtyardSign {
    decision: CourtyardDecision,
    actor_role_code: String,
    step: CourtyardStep,
}

fn courtyard_ctx(
    state: &AppState, headers: &HeaderMap,
) -> Result<nodeon::authentication::login::AdminAuthContext, axum::response::Response> {
    let ctx = require_admin_any(state, headers)?;
    if ctx.institution_cid_number.as_bytes() != entitybase::institution::presidential_office_cid()
        || !ctx.roles.iter().any(|role| matches!(role.code.as_str(), "LR" | "PRESIDENT") || role.code.as_bytes() == ROLE_CODE_SYSTEM_ADMINISTRATOR) {
        return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前身份不能使用总统府任免"));
    }
    Ok(ctx)
}

fn courtyard_json(data: serde_json::Value) -> axum::response::Response {
    Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response()
}

fn courtyard_input(
    decision: &CourtyardDecision, actor_role_code: String, signing: Option<ConfigurationSigning>,
) -> Result<AppointmentInput, axum::response::Response> {
    let change: AppointmentChange = serde_json::from_value(decision.change.clone())
        .map_err(|error| input_error(error.to_string()))?;
    Ok(AppointmentInput {
        cid_number: decision.cid_number.clone(), actor_role_code, change, mode: decision.mode,
        expected_state_hash: Some(decision.expected_state_hash.clone()),
        expires_at: Some(decision.expires_at), signing,
    })
}

async fn verify_courtyard_target(decision: &CourtyardDecision) -> Result<(), axum::response::Response> {
    let mismatch = || input_error("任免人员与实际链上操作不符".into());
    let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
    let snapshot = registration_snapshot_at(&decision.cid_number, &view).await.map_err(read_error)?;
    let state = snapshot.governance_state(&[]).map_err(read_error)?;
    let change = serde_json::from_value::<AppointmentChange>(decision.change.clone())
        .map_err(|error| input_error(error.to_string()))?;
    let person = &decision.person_cid;
    let valid = match (decision.operation, change) {
        (CourtyardOperation::Appoint, AppointmentChange::Representative { person_cid:Some(cid), .. }) => &cid == person,
        (CourtyardOperation::Remove, AppointmentChange::Representative { person_cid:None, .. }) =>
            state.representative.as_ref().is_some_and(|current| &current.person_cid == person),
        (CourtyardOperation::Appoint, AppointmentChange::Administrator { previous:None, person:Some(cid) }) => &cid == person,
        (CourtyardOperation::Remove, AppointmentChange::Administrator { previous:Some(cid), person:None }) => &cid == person,
        (operation, AppointmentChange::AccountAdministrators { people }) => {
            let mut expected = state.roles.iter().find(|role| role.role_code == "ACCOUNT_ADMINISTRATOR")
                .ok_or_else(mismatch)?.assignments.iter().filter(|row| row.effective)
                .map(|row| row.person_cid.clone()).collect::<std::collections::BTreeSet<_>>();
            let changed = match operation {
                CourtyardOperation::Appoint => expected.insert(person.clone()),
                CourtyardOperation::Remove => expected.remove(person),
            };
            changed && people.len() == expected.len() && people.iter().all(|cid| expected.remove(cid))
        }
        _ => false,
    };
    if !valid { return Err(mismatch()); }
    Ok(())
}

fn courtyard_immutability(
    db: &nodeon::Db, decision: &CourtyardDecision,
) -> Result<(), axum::response::Response> {
    if let Some(record) = db.with_client(|conn| appointment::find(conn, &decision.id.to_string())).map_err(read_error)? {
        let original = serde_json::from_value::<CourtyardDecision>(record.decision_body).map_err(|err| read_error(err.to_string()))?;
        if original != *decision || record.request_id.is_some() || record.receipt_hash.is_some() {
            return Err(api_error(StatusCode::CONFLICT, 1001, "任免决定已锁定或已提交"));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Flow { Presidential, System }

impl Flow {
    pub(super) fn allows_role(self, role: &str) -> bool {
        match self {
            Self::Presidential => matches!(role, "LR" | "PRESIDENT"),
            Self::System => role == "LR" || role.as_bytes() == ROLE_CODE_SYSTEM_ADMINISTRATOR,
        }
    }

    pub(super) fn accepts(self, mode: Option<u8>, own: bool) -> bool {
        match self {
            Self::Presidential => mode.is_none() && !own,
            Self::System => mode == Some(0) && own,
        }
    }

    fn validate(self, ctx: &nodeon::authentication::login::AdminAuthContext, decision: &CourtyardDecision)
        -> Result<(), Response> {
        if !self.accepts(decision.mode, decision.cid_number == ctx.institution_cid_number) {
            return Err(input_error("任免决定与当前签署流程不匹配".into()));
        }
        if !ctx.roles.iter().any(|role| self.allows_role(&role.code)) {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权办理此项任免"));
        }
        Ok(())
    }
}

async fn courtyard_sign(
    State(state): State<AppState>, headers: HeaderMap, Json(input): Json<CourtyardSign>,
) -> Response {
    sign(Flow::Presidential, state, headers, input).await
}

async fn system_sign(
    State(state): State<AppState>, headers: HeaderMap, Json(input): Json<CourtyardSign>,
) -> Response {
    sign(Flow::System, state, headers, input).await
}

async fn sign(flow: Flow, state: AppState, headers: HeaderMap, input: CourtyardSign) -> Response {
    let checked = (|| {
        let ctx = courtyard_ctx(&state, &headers)?;
        flow.validate(&ctx, &input.decision)?;
        if !flow.allows_role(&input.actor_role_code)
            || !ctx.roles.iter().any(|role| role.code == input.actor_role_code) {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前会话没有该签署岗位"));
        }
        let allowed = match &input.step {
            CourtyardStep::Review => true,
            CourtyardStep::Approval { role_code, .. } => flow.allows_role(role_code),
            CourtyardStep::Verify { proof } => flow.allows_role(&proof.role_code),
            CourtyardStep::Transaction { approvals } => approvals.iter().all(|proof| flow.allows_role(&proof.role_code)),
        };
        if !allowed { return Err(input_error("批准岗位不属于当前签署流程".into())); }
        courtyard_immutability(&state.db, &input.decision)
    })();
    if let Err(error) = checked { return error; }
    if let Err(error) = verify_courtyard_target(&input.decision).await { return error; }
    if matches!(flow, Flow::System) && matches!(&input.step, CourtyardStep::Review) {
        let target = &input.decision.cid_number;
        let check = async {
            let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
            let roster = configuration_review_at(target, &view).await.map_err(read_error)?
                .ok_or_else(|| input_error("本机构没有可用的任免联署名册".into()))?;
            if roster.signers.iter().filter(|signer| signer.role_code.as_bytes() == ROLE_CODE_SYSTEM_ADMINISTRATOR).count()
                < entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS {
                return Err(input_error("本机构有效系统管理员不足两人".into()));
            }
            Ok(())
        }.await;
        if let Err(error) = check { return error; }
    }
    let details = match &input.step {
        CourtyardStep::Transaction { approvals } => Some(serde_json::json!({
            "decisionId":input.decision.id,"body":input.decision,"approvals":approvals
        })),
        _ => None,
    };
    let signing = match input.step {
        CourtyardStep::Review => None,
        CourtyardStep::Approval { role_code, person_cid, account_id } =>
            Some(ConfigurationSigning::Approval { role_code, person_cid, account_id }),
        CourtyardStep::Verify { proof } => Some(ConfigurationSigning::Verify {
            role_code: proof.role_code, person_cid: proof.person_cid, account_id: proof.account_id, signature: proof.signature,
        }),
        CourtyardStep::Transaction { approvals } => Some(ConfigurationSigning::Transaction {
            role_code: input.actor_role_code.clone(),
            approvals: approvals.into_iter().map(|proof| ConfigurationProof {
                role_code: proof.role_code, account_id: proof.account_id, signature: proof.signature,
            }).collect(),
        }),
    };
    match courtyard_input(&input.decision, input.actor_role_code, signing) {
        Ok(prepare) => prepare_module_appointment(state, headers, prepare, PURPOSE, details.as_ref()).await,
        Err(error) => error,
    }
}

fn approvals_contain(previous: &serde_json::Value, current: &serde_json::Value) -> bool {
    match (previous.as_array(), current.as_array()) {
        (Some(previous), Some(current)) => previous.iter().all(|proof| current.contains(proof)),
        _ => false,
    }
}

// 首签只写任免决定。签名服务器复核与数据库写入是两个步骤，条件写入负责排除并发覆盖。
async fn courtyard_save(
    State(state): State<AppState>, headers: HeaderMap, Json(input): Json<CourtyardSave>,
) -> Response {
    save(Flow::Presidential, state, headers, input).await
}

async fn system_save(
    State(state): State<AppState>, headers: HeaderMap, Json(input): Json<CourtyardSave>,
) -> Response {
    save(Flow::System, state, headers, input).await
}

async fn save(flow: Flow, state: AppState, headers: HeaderMap, input: CourtyardSave) -> Response {
    let result = async {
        let ctx = courtyard_ctx(&state, &headers)?;
        flow.validate(&ctx, &input.decision)?;
        if input.approvals.iter().any(|proof| !flow.allows_role(&proof.role_code)) {
            return Err(input_error("批准岗位不属于当前签署流程".into()));
        }
        let id = input.decision.id.to_string();
        let body = serde_json::to_value(&input.decision).map_err(|error| input_error(error.to_string()))?;
        let approvals = serde_json::to_value(&input.approvals).map_err(|error| input_error(error.to_string()))?;
        let record = state.db.with_client(|conn| appointment::find(conn, &id)).map_err(read_error)?;
        let existing_request = record.as_ref().and_then(|row| row.request_id.as_deref());
        if let Some(existing) = &record {
            if existing.decision_body != body { return Err(api_error(StatusCode::CONFLICT, 1001, "任免决定已锁定")); }
            if let (Some(hash), Some(block)) = (&existing.receipt_hash, existing.receipt_block) {
                return Ok(courtyard_json(serde_json::json!({"id":id,"txHash":hash,"blockNumber":block})));
            }
            if existing_request.is_some() && existing_request != input.submission.as_ref().map(|submission| submission.request_id.as_str()) {
                return Err(api_error(StatusCode::CONFLICT,1001,"任免提交待确认"));
            }
        }
        if existing_request.is_none() {
            verify_courtyard_target(&input.decision).await?;
        }
        let unique = input.approvals.iter().map(|proof| (&proof.role_code, &proof.person_cid))
            .collect::<std::collections::BTreeSet<_>>();
        if input.approvals.is_empty() || input.approvals.len() > 32 || unique.len() != input.approvals.len()
            || (input.decision.mode.is_none() && input.submission.is_none() && input.approvals.len() != 1) {
            return Err(input_error("批准数量无效".into()));
        }
        if record.as_ref().is_some_and(|previous| !approvals_contain(&previous.approval_list, &approvals)) {
            return Err(api_error(StatusCode::CONFLICT, 1001, "已保存的岗位批准不能替换"));
        }
        if let Some(submission) = &input.submission {
            let session = state.db.find_chain_sign_session(&submission.request_id)
                .map_err(read_error)?.ok_or_else(|| input_error("任免交易签名请求已失效".into()))?;
            if session.purpose != PURPOSE
                || session.account_id != ctx.account_id
                || session.context["module"].get("decisionId").and_then(serde_json::Value::as_str) != Some(id.as_str())
                || session.context["module"].get("body").is_none_or(|expected| expected != &body)
                || session.context["module"].get("approvals").is_none_or(|expected| expected != &approvals)
                || !bound_call_matches(body.get("mode"), &session.call_data)
                || submission.account_id != session.account_id {
                return Err(input_error("交易签名请求与任免决定不匹配".into()));
            }
            if existing_request.is_none() {
                nodeon::transactions::chain_submit::assemble_approved_call(
                    &session.call_data, &submission.account_id, &submission.signature, session.nonce,
                    &session.signing_hash,
                ).await.map_err(|error| input_error(error.to_string()))?;
            }
        }
        if existing_request.is_none() {
            // 保存首签只锁定已核验的决定。提交交易仍要求发起岗位本人签名。
            let actor = ctx.roles.iter().find(|role| flow.allows_role(&role.code))
                .ok_or_else(|| input_error("当前岗位不能保存该任免决定".into()))?;
            for proof in &input.approvals {
                let signing = ConfigurationSigning::Verify {
                    role_code: proof.role_code.clone(), person_cid: proof.person_cid.clone(),
                    account_id: proof.account_id.clone(), signature: proof.signature.clone(),
                };
                let verified = prepare_module_appointment(state.clone(), headers.clone(),
                    courtyard_input(&input.decision, actor.code.clone(), Some(signing))?, PURPOSE, None).await;
                if !verified.status().is_success() { return Err(verified); }
            }
            let request = input.submission.as_ref().map(|tx|tx.request_id.as_str());
            let written = state.db.with_client(|conn| appointment::save(conn, &id, &body, &approvals, request))
                .map_err(read_error)?;
            if !written { return Err(api_error(StatusCode::CONFLICT,1001,"任免记录已变化，请刷新")); }
        }
        if let Some(submission) = input.submission {
            return Ok(nodeon::transactions::handler::submit_chain_sign(State(state), headers, Json(submission)).await.into_response());
        }
        Ok(courtyard_json(serde_json::json!({"id":id})))
    }.await;
    result.unwrap_or_else(|response| response)
}

async fn courtyard_list(State(state): State<AppState>, headers: HeaderMap) -> axum::response::Response {
    if let Err(error) = courtyard_ctx(&state, &headers) { return error; }
    match state.db.with_client(appointment::list) {
        Ok(rows) => courtyard_json(serde_json::json!(rows.into_iter().map(|entry| {
            let record = entry.record;
            let failure = entry.failure_reason.or_else(|| entry.unsubmitted_session_unavailable
                .then(|| "交易未提交，签名会话已失效".into()));
            serde_json::json!({
                "decision": record.decision_body,
                "approvals": record.approval_list,
                "requestId": record.request_id,
                "txHash": record.receipt_hash,
                "blockNumber": record.receipt_block,
                "failure": failure,
            })
        }).collect::<Vec<_>>())),
        Err(error) => read_error(error),
    }
}

pub(super) fn appointment_role_choices(roles: &[GovernanceRole], own: bool) -> Vec<&GovernanceRole> {
    roles.iter().filter(|post| post.active && (
        post.role_code == "LR" || post.role_code.as_bytes() == ROLE_CODE_SYSTEM_ADMINISTRATOR
        || own && post.role_code == "ACCOUNT_ADMINISTRATOR"
    )).collect()
}

pub(super) async fn target_roles(
    view: &nodeon::chain_runtime::FinalizedChainView, target: &str, own: bool,
    specialized: Option<&nodeon::institutions::SpecializedRolePolicy>,
) -> Result<Vec<GovernanceRole>, Response> {
    let code = genesis::cid::code::institution_code_from_cid_number(target)
        .and_then(|code| genesis::cid::code::institution_code_text(&code))
        .ok_or_else(|| input_error("目标机构 CID 无效".into()))?;
    let identity = nodeon::chain_runtime::identity_from_binding_parts(code, Some(target)).map_err(input_error)?;
    // 固定目录包含尚未补任的系统管理员岗位；目录只提供候选，不授予任免权。
    let data = fetch_governance_state(&identity, specialized).await.map_err(read_error)?;
    if data.block_hash != format!("0x{}", hex::encode(view.hash())) {
        return Err(api_error(StatusCode::CONFLICT, 1001, "链上状态已变化，请重新选择机构"));
    }
    Ok(appointment_role_choices(&data.roles, own).into_iter().cloned().collect())
}

#[derive(Deserialize)]
struct CourtyardLookup { account: Option<String>, target: Option<String>, query: Option<String> }

async fn courtyard_lookup(
    State(state): State<AppState>, headers: HeaderMap, axum::extract::Query(input): axum::extract::Query<CourtyardLookup>,
) -> axum::response::Response {
    lookup(Flow::Presidential, state, headers, input).await
}

async fn system_lookup(
    State(state): State<AppState>, headers: HeaderMap, axum::extract::Query(input): axum::extract::Query<CourtyardLookup>,
) -> Response {
    lookup(Flow::System, state, headers, input).await
}

async fn lookup(flow: Flow, state: AppState, headers: HeaderMap, input: CourtyardLookup) -> Response {
    let result = async {
        let ctx = courtyard_ctx(&state, &headers)?;
        let role = ctx.roles.iter().find(|role| flow.allows_role(&role.code))
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权办理此项任免"))?;
        let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
        if let Some(account) = input.account {
            let value = account.trim();
            let ethereum = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")).unwrap_or(value);
            let wallet = if ethereum.len() == 40 {
                let address = hex::decode(ethereum).map_err(|_| input_error("以太坊地址无效".into()))?;
                // Revive 的原账户映射使用 Identity 键。没有真实映射时不生成兜底账户身份。
                let mut key = [sp_crypto_hashing::twox_128(b"Revive"), sp_crypto_hashing::twox_128(b"OriginalAccount")].concat();
                key.extend(address);
                view.raw_storage(&key).await.map_err(read_error)?
                    .and_then(|raw| raw.try_into().ok())
            } else {
                nodeon::parse_account_id_bytes(value)
            }.ok_or_else(|| input_error("账户没有有效的人员钱包绑定".into()))?;
            let (person, _) = nodeon::chain_identity::read_personal_wallet_at(&view.storage(), wallet)
                .await.map_err(read_error)?.ok_or_else(|| input_error("该账户没有有效的个人身份CID号，请确认。".into()))?;
            let name = nodeon::chain_identity::read_candidate_name_at(&view.storage(), &person).await.map_err(read_error)?;
            return Ok(courtyard_json(serde_json::json!({"personCid":person,"familyName":name.0,"givenName":name.1})));
        }
        let lid = ctx.institution_cid_number.as_bytes();
        if matches!(flow, Flow::System) {
            if input.query.is_some() || input.target.as_deref().is_some_and(|target| target.as_bytes() != lid) {
                return Err(input_error("系统设置只办理本机构任免".into()));
            }
            let roles = target_roles(&view, &ctx.institution_cid_number, true, state.modules.specialized_roles()).await?;
            return Ok(courtyard_json(serde_json::json!({"roles":roles})));
        }
        let actor = role;
        let target_review = InstitutionAppointment::Representative(entitybase::InstitutionLegalRepresentativeChange::Clear);
        if let Some(target) = input.target {
            if target.as_bytes() == lid
                || appointment_review_at(&view,&ctx,target.as_bytes(),actor.code.as_bytes(),&target_review).await?.is_none() {
                return Err(input_error("当前岗位不能办理该机构的总统任免".into()));
            }
            let roles = target_roles(&view, &target, false, state.modules.specialized_roles()).await?;
            return Ok(courtyard_json(serde_json::json!({"roles":roles})));
        }
        let query = input.query.as_deref().unwrap_or("").trim();
        let mut entries = Vec::new();
        let federal = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        if (query.is_empty() || "联邦注册局".contains(query) || federal.contains(query))
            && appointment_review_at(&view,&ctx,federal.as_bytes(),actor.code.as_bytes(),&target_review).await?.is_some() {
            entries.push(serde_json::json!({"cidNumber":federal,"name":"联邦注册局"}));
        }
        if !query.is_empty() {
            let page = onstate::client::catalog::public_index(&state.db).and_then(|db| db.list_official_institutions_scope(&[],None,None,query,None,0,40)).map_err(read_error)?;
            for row in page.items {
                if row.cid_number == federal || row.cid_number.as_bytes() == lid
                    || !entitybase::institution::is_federal_government_institution(row.cid_number.as_bytes()) { continue; }
                if appointment_review_at(&view,&ctx,row.cid_number.as_bytes(),actor.code.as_bytes(),&target_review).await?.is_some() {
                    entries.push(serde_json::json!({"cidNumber":row.cid_number,"name":row.short_name.or(row.full_name)}));
                }
            }
        }
        Ok(courtyard_json(serde_json::json!(entries)))
    }.await;
    result.unwrap_or_else(|response| response)
}

pub(super) fn routes() -> Vec<nodeon::modules::model::ModuleRoute> {
    use axum::routing::{get, post};
    use nodeon::modules::model::ModuleRoute;
    vec![
        ModuleRoute::new("institution", "/api/onstate/courtyard/presidential-configuration/prepare", &["POST"], post(configuration::prepare)),
        ModuleRoute::new("institution","/api/onstate/courtyard/decisions",&["GET","POST"],get(courtyard_list).post(courtyard_save)),
        ModuleRoute::new("institution","/api/onstate/courtyard/sign",&["POST"],post(courtyard_sign)),
        ModuleRoute::new("institution","/api/onstate/courtyard/lookup",&["GET"],get(courtyard_lookup)),
        ModuleRoute::new("institution","/api/onstate/courtyard/system/decisions",&["POST"],post(system_save)),
        ModuleRoute::new("institution","/api/onstate/courtyard/system/sign",&["POST"],post(system_sign)),
        ModuleRoute::new("institution","/api/onstate/courtyard/system/lookup",&["GET"],get(system_lookup)),
    ]
}


/// 交易必须先与本模块决定绑定。经共用提交入口转发时也执行同样的校验。
fn decision_id(session: &nodeon::transactions::session::ChainSignSession) -> Result<&str, String> {
    if session.purpose != PURPOSE {
        return Err("交易用途不属于总统府任免".into());
    }
    session.context["module"]["decisionId"].as_str().ok_or_else(|| "缺少任免决定标识".into())
}

pub(super) async fn recheck_submit(
    state: &AppState, ctx: &nodeon::authentication::login::AdminAuthContext,
    session: &nodeon::transactions::session::ChainSignSession,
) -> Result<(), Response> {
    let id = decision_id(session).map_err(input_error)?;
    let body = &session.context["module"]["body"];
    // 已绑定的历史决定仍按其原调用复核；新入口只签发总统双签或法代联署。
    if !bound_call_matches(body.get("mode"), &session.call_data) {
        return Err(input_error("任免交易调用与签署流程不匹配".into()));
    }
    let confirmed = state.db.with_client(|conn| appointment::matches_submission(
        conn, id, &session.request_id, body, &session.context["module"]["approvals"],
    )).map_err(read_error)?;
    if !confirmed {
        return Err(api_error(StatusCode::CONFLICT, 1005, "任免决定尚未确认提交"));
    }
    nodeon::institutions::recheck_appointment(state, ctx, &session.call_data).await
}

pub(super) fn bound_call_matches(mode: Option<&serde_json::Value>, call: &[u8]) -> bool {
    match mode {
        None => matches!(call.get(..2), Some([30 | 31, 2])),
        Some(mode) => match mode.as_u64() {
            Some(index @ (0 | 1)) => call.starts_with(&[15, index as u8]),
            _ => false,
        },
    }
}

pub(super) fn record_failure(
    db: &Db, session: &nodeon::transactions::session::ChainSignSession,
    failure: nodeon::modules::model::SubmitFailure,
) -> Result<bool, String> {
    let id = decision_id(session)?;
    let text = match failure {
        nodeon::modules::model::SubmitFailure::PoolRejected => "交易池拒绝任免交易",
        nodeon::modules::model::SubmitFailure::Finalized => "链上执行失败",
    };
    if !db.with_client(|conn| appointment::record_failure(conn, id, &session.request_id, text))? {
        return Err("任免失败回执未匹配唯一提交".into());
    }
    Ok(true)
}

pub(super) fn commit_receipt(
    db: &Db, session: &nodeon::transactions::session::ChainSignSession,
    lease: &nodeon::transactions::session::SessionLease, finalized: &nodeon::chain_submit::FinalizedChainSubmit,
) -> Result<Option<serde_json::Value>, Response> {
    let id = decision_id(session).map_err(read_error)?;
    let block = i64::try_from(finalized.block_number).map_err(|error| read_error(error.to_string()))?;
    // 决定回执与短期签名会话同事务完成。回写失败时保留已最终确认的锚点，只补回执。
    nodeon::transactions::handler::commit_projection(db, session, lease, &finalized.tx_hash, |tx| {
        if !appointment::complete(tx, id, &session.request_id, &finalized.tx_hash, block)? {
            return Err("任免成功回执未匹配唯一提交".into());
        }
        Ok(None)
    }).map_err(read_error)
}

pub(super) mod configuration {
    //! 总统府专用配置签名路由与提交复核。
    use axum::{Json, extract::State, http::HeaderMap, response::Response};
    use nodeon::{AppState, authentication::login::AdminAuthContext, institutions::ConfigurationInput};
    use onstate::access::configuration::PRESIDENTIAL_CONFIGURATION;

    pub(crate) const PURPOSE: &str = PRESIDENTIAL_CONFIGURATION.purpose;

    pub(crate) async fn prepare(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<ConfigurationInput>,
    ) -> Response {
        nodeon::institutions::prepare_external_configuration(
            state,
            headers,
            input,
            &PRESIDENTIAL_CONFIGURATION,
        )
        .await
    }

    pub(crate) async fn recheck(ctx: &AdminAuthContext, call: &[u8]) -> Result<(), Response> {
        nodeon::institutions::recheck_external_configuration(ctx, call, &PRESIDENTIAL_CONFIGURATION)
            .await
    }
}
