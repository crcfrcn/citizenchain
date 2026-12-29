//! Node 治理执行、回环连接与原请求校验。链上中国模块负责业务路由及机构授权。

use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    api_error,
    authentication::login::{select_permission_role, AdminAuthContext},
    institutions::{build_chain_sign_output, InstitutionChainSignRequest},
    modules::{
        ModuleCatalog,
        model::{HistoricalBallotDeclaration, HistoricalBallotRoute, ModuleDescription, SigningDeclaration},
    },
    transactions::session::ChainSignSession,
    AppState,
};

const ACCOUNT_ADMIN: &str = "ACCOUNT_ADMINISTRATOR";

/// 已发布的签名用途保留原值，用于识别旧模块和已保存的原请求。
pub fn purpose(id: &str) -> &'static str {
    match id {
        "nrc" => "NRC_WORKSPACE_GOVERNANCE",
        "prc" => "PRC_WORKSPACE_GOVERNANCE",
        "prb" => "PRB_WORKSPACE_GOVERNANCE",
        _ => "",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct HistoricalBallot {
    pub(crate) module: String,
    pub(crate) proposal_id: String,
    pub(crate) institution_cid: String,
    pub(crate) role: String,
    pub(crate) genesis_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) approve: Option<bool>,
}

pub(crate) const HISTORICAL_TOKEN: &str = "ballot.";

fn reserve_code(id: &str) -> Option<genesis::cid::code::InstitutionCode> {
    use genesis::cid::code::{NRC, PRB, PRC};
    match id {
        "nrc" => Some(NRC),
        "prc" => Some(PRC),
        "prb" => Some(PRB),
        _ => None,
    }
}

impl HistoricalBallot {
    pub(crate) fn institution_code(&self) -> Option<&'static str> {
        let code = reserve_code(&self.module)?;
        entitybase::institution::fixed_institution_by_identity(code, self.institution_cid.as_bytes())?;
        genesis::cid::code::institution_code_text(&code)
    }

    pub(crate) fn registration(&self, modules: &ModuleCatalog) -> Option<HistoricalBallotDeclaration> {
        modules.historical_ballot(&self.module, self.institution_code()?)
            .filter(|registered| registered.purpose == purpose(&self.module))
    }

    pub(crate) fn allows_route(&self, modules: &ModuleCatalog, method: &axum::http::Method, path: &str) -> bool {
        // Node 本机 Passkey 服务没有业务模块目录，且只完成会话本身的断言。
        if method == axum::http::Method::POST
            && matches!(path, "/api/node/auth/passkey/assert/begin" | "/api/node/auth/passkey/assert/finish")
        {
            return true;
        }
        self.registration(modules).is_some_and(|registration| {
            (method == axum::http::Method::POST && path == "/api/node/chain/submit")
                || (valid_historical_route(&self.module, method.as_str(), path)
                    && registration.routes.iter().any(|route| route.method == method.as_str() && route.path == path))
        })
    }

    fn allows_vote(&self, kind: Kind, role: &str, id: Option<&str>, approve: Option<bool>) -> bool {
        kind == Kind::Vote && role == self.role && id == Some(self.proposal_id.as_str())
            && self.approve.is_none_or(|expected| approve == Some(expected))
    }

    fn owns_purpose(&self, modules: &ModuleCatalog, purpose: &str) -> bool {
        self.registration(modules).is_some_and(|registration| registration.purpose == purpose)
    }

    pub(crate) fn owns_session(&self, modules: &ModuleCatalog, session: &ChainSignSession) -> bool {
        self.owns_purpose(modules, &session.purpose)
            && session.context["cid_number"] == self.institution_cid
            && session.context.get("historical_ballot").is_some_and(|value|
                serde_json::from_value::<Self>(value.clone()).is_ok_and(|mut stored| {
                    if stored.approve.is_none() {
                        stored.approve = self.approve;
                    }
                    &stored == self
                }))
            && self.allows_vote(Kind::Vote, session.context["role"].as_str().unwrap_or_default(),
                session.context["related"]["id"].as_str(), session.context["related"]["approve"].as_bool())
            && session.context["kind"] == json!(Kind::Vote)
    }
}

// 业务模块可收窄历史会话的入口，节点仍只允许票据准备、恢复和回执。
const HISTORICAL_ROUTES: [(&str, &str); 3] = [("POST", "prepare"), ("POST", "recover"), ("GET", "receipt")];

pub(crate) fn valid_historical_route(module: &str, method: &str, path: &str) -> bool {
    path.strip_prefix("/api/onstate/")
        .and_then(|route| route.split_once("/governance/"))
        .is_some_and(|(owner, operation)| owner == module && HISTORICAL_ROUTES.contains(&(method, operation)))
}

/// 已装载旧产物只有用途、路由和工作台三项声明，按原合同恢复签名能力。
pub(crate) fn legacy_signing_declaration(description: &ModuleDescription) -> Option<SigningDeclaration> {
    let code = genesis::cid::code::institution_code_text(&reserve_code(&description.id)?)?;
    let workspace = description.workspaces.get(code)?;
    let purpose = purpose(&description.id);
    if workspace.kind != crate::workspace::WorkspaceKind::Public
        || !description.purposes.iter().any(|owned| owned == purpose)
    {
        return None;
    }
    let routes: Vec<_> = HISTORICAL_ROUTES.iter().map(|(method, operation)| HistoricalBallotRoute {
        method: (*method).into(),
        path: format!("/api/onstate/{}/governance/{operation}", description.id),
    }).collect();
    if !routes.iter().all(|route| description.routes.iter().any(|owned|
        owned.group == "institution" && owned.path == route.path && owned.methods.contains(&route.method)))
    {
        return None;
    }
    Some(SigningDeclaration {
        receipt_purposes: vec![purpose.into()],
        historical_ballot: Some(HistoricalBallotDeclaration { purpose: purpose.into(), routes }),
    })
}

/// 钱包和冻结票据都按最终块复核，旧票登录时只读取已经初始化的机构库。
pub(crate) async fn check_historical_ballot(
    modules: &ModuleCatalog, ballot: &HistoricalBallot, person: &str, wallet: &str,
) -> Result<(), Response> {
    if ballot.registration(modules).is_none()
        || ballot.proposal_id.parse::<u128>().ok().is_none_or(|id| id.to_string() != ballot.proposal_id)
        || ballot.role.is_empty() || ballot.role.len() > 64 {
        return Err(forbidden());
    }
    let actor = Actor { cid: ballot.institution_cid.clone(), account: wallet.into(), person: person.into() };
    node_call(actor, NodeRequest::Ballot { ballot: ballot.clone() }).await?;
    Ok(())
}

fn scope<'a>(state: &'a AppState, ctx: &AdminAuthContext) -> Result<&'a ModuleDescription, Response> {
    let description = state.modules.local_description().ok_or_else(forbidden)?;
    let code = reserve_code(&description.id).ok_or_else(forbidden)?;
    if ctx.private_application
        || !description.workspaces.contains_key(&ctx.institution_code)
        || genesis::cid::code::institution_code_from_str(&ctx.institution_code) != Some(code)
        || entitybase::institution::fixed_institution_by_identity(code, ctx.institution_cid_number.as_bytes()).is_none()
    {
        return Err(forbidden());
    }
    Ok(description)
}

/// 模块传入自己声明的用途。节点再次校验本地模块及该机构的原签名范围。
fn require_signing_purpose(state: &AppState, ctx: &AdminAuthContext, purpose: &str) -> Result<(), Response> {
    let description = scope(state, ctx)?;
    if !description.purposes.iter().any(|declared| declared == purpose)
        || !state.modules.retains_signing_receipt(purpose)
    {
        return Err(forbidden());
    }
    Ok(())
}

fn forbidden() -> Response {
    api_error(
        StatusCode::FORBIDDEN,
        1003,
        "当前机构或岗位无权办理此项业务",
    )
}
fn require_current_governance_actor(state: &AppState, ctx: &AdminAuthContext) -> Result<(), Response> {
    if crate::authentication::login::historical_admin().is_some() {
        return Err(forbidden());
    }
    scope(state, ctx).map(|_| ())
}

fn invalid(message: &str) -> Response {
    api_error(StatusCode::BAD_REQUEST, 1001, message)
}
fn unavailable(message: &str) -> Response {
    tracing::warn!(error = message, "governance node operation unavailable");
    api_error(StatusCode::BAD_GATEWAY, 5002, message)
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Transfer,
    SafetyFund,
    ReconciliationFund,
    PaymentSign,
    Destroy,
    Issuance,
    Upgrade,
    Vote,
    Grandpa,
}

impl Kind {
    fn permission(self) -> Option<(&'static [u8], u32)> {
        use entitybase::business_action::*;
        match self {
            Self::Destroy => Some((MODULE_RESOLUTION_DESTROY, ACTION_RESOLUTION_DESTROY)),
            Self::Issuance => Some((MODULE_RESOLUTION_ISSUANCE, ACTION_RESOLUTION_ISSUANCE)),
            Self::Upgrade => Some((MODULE_RUNTIME_UPGRADE, ACTION_RUNTIME_UPGRADE)),
            _ => None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prepare {
    pub kind: Kind,
    pub role: String,
    #[serde(default)]
    pub input: Value,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Actor {
    cid: String,
    account: String,
    person: String,
}
impl From<&AdminAuthContext> for Actor {
    fn from(ctx: &AdminAuthContext) -> Self {
        Self {
            cid: ctx.institution_cid_number.clone(),
            account: ctx.account_id.clone(),
            person: ctx.person_cid.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum NodeRequest {
    List { start: Option<String> },
    PublicDetail { id: String },
    PublicRoster,
    RoleActivation { action: RoleActivation },
    Options { kind: Kind },
    CheckUpgrade { pow: Value },
    Build { request: Prepare },
    Restore { record: Value },
    Ballot { ballot: HistoricalBallot },
    Key { input: KeyOperation },
    KeyFinalized { call: String, hash: String },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum KeyOperation {
    Status,
    Begin {
        role: String,
        password: String,
        emergency: bool,
        all_administrators: bool,
    },
    Approval {
        draft: String,
        role: String,
        person: String,
    },
    Collect {
        draft: String,
        approval: String,
        response: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum RoleActivation {
    Begin { person: String },
    Verify { person: String, request_id: String, response: String },
}

/// 公开入口仅可发出或验证本机构任职钱包挑战，不能取得登录会话或提交交易。
pub async fn activate_role(module: &str, cid: String, action: RoleActivation) -> Result<Value, Response> {
    let code = reserve_code(module).ok_or_else(forbidden)?;
    if entitybase::institution::fixed_institution_by_identity(code, cid.as_bytes()).is_none() {
        return Err(forbidden());
    }
    node_call(Actor { cid, person: String::new(), account: String::new() }, NodeRequest::RoleActivation { action }).await
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    actor: Actor,
    request: NodeRequest,
}

const ADDRESS: &str = "ONSTATE_GOVERNANCE_NODE_ADDRESS";
const TOKEN: &str = "ONSTATE_GOVERNANCE_NODE_TOKEN";

async fn node_call(actor: Actor, request: NodeRequest) -> Result<Value, Response> {
    let address = std::env::var(ADDRESS)
        .ok()
        .and_then(|value| value.parse::<std::net::SocketAddrV4>().ok())
        .filter(|value| value.ip().is_loopback() && value.port() > 0)
        .ok_or_else(|| unavailable("当前工作台未连到节点治理服务"))?;
    let token = std::env::var(TOKEN).map_err(|_| unavailable("当前工作台未连到节点治理服务"))?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .map_err(|_| unavailable("无法建立节点治理连接"))?;
    let response = client
        .post(format!("http://{address}/governance"))
        .bearer_auth(token)
        .json(&Envelope { actor, request })
        .send()
        .await
        .map_err(|_| unavailable("节点治理服务暂不可用"))?;
    if response.status() == StatusCode::BAD_REQUEST {
        let error: Value = response.json().await.unwrap_or_default();
        return Err(invalid(
            error["error"].as_str().unwrap_or("节点拒绝治理操作"),
        ));
    }
    if !response.status().is_success() {
        return Err(unavailable("节点治理服务拒绝了当前工作台"));
    }
    response
        .json::<Value>()
        .await
        .map_err(|_| unavailable("节点治理回执无效"))
}

#[derive(Deserialize)]
#[serde(tag = "view", rename_all = "snake_case", deny_unknown_fields)]
pub enum PublicQuery {
    Institutions,
    Institution { cid: String },
    Roster { cid: String },
    Proposals { cid: String, start: Option<String> },
    Proposal { cid: String, id: String },
    Options { cid: String, kind: Kind },
}

/// 访客读取限定在当前模块的创世机构。回环只调用只读分支。
pub async fn read_public(module: &str, input: PublicQuery) -> Result<Value, Response> {
    let code = reserve_code(module).ok_or_else(forbidden)?;
    let cid = match &input {
        PublicQuery::Institutions => {
            let items: Vec<_> = entitybase::institution::fixed_institutions().into_iter()
                .filter(|item| item.code == code)
                .map(|item| {
                    let province = genesis::cid::number::cid_scope_codes(item.cid_number.as_bytes())
                        .ok().and_then(|(province, _)| String::from_utf8(province.to_vec()).ok())
                        .map(|province| crate::cid::china::area_display_names(&province, None, None).0);
                    json!({ "cid": item.cid_number, "province": province })
                }).collect();
            return Ok(json!(items));
        }
        PublicQuery::Institution { cid } | PublicQuery::Roster { cid } | PublicQuery::Proposals { cid, .. }
        | PublicQuery::Proposal { cid, .. } | PublicQuery::Options { cid, .. } => cid,
    };
    if entitybase::institution::fixed_institution_by_identity(code, cid.as_bytes()).is_none() {
        return Err(forbidden());
    }
    let actor = Actor { cid: cid.clone(), person: String::new(), account: String::new() };
    match input {
        PublicQuery::Institution { cid } => {
            let view = crate::chain_runtime::FinalizedChainView::connect().await
                .map_err(|error| unavailable(&error))?;
            let detail = crate::institutions::read_chain_institution_detail_at(&cid, &view).await
                .map_err(|error| unavailable(&error))?;
            serde_json::to_value(detail).map_err(|error| unavailable(&error.to_string()))
        }
        PublicQuery::Roster { .. } => node_call(actor, NodeRequest::PublicRoster).await,
        PublicQuery::Proposals { start, .. } => node_call(actor, NodeRequest::List { start }).await,
        PublicQuery::Proposal { id, .. } => node_call(actor, NodeRequest::PublicDetail { id }).await,
        PublicQuery::Options { kind: kind @ (Kind::Issuance | Kind::Upgrade), .. }
            if module != "prb" => node_call(actor, NodeRequest::Options { kind }).await,
        PublicQuery::Options { .. } => Err(forbidden()),
        PublicQuery::Institutions => unreachable!("handled by the directory branch"),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    pub start: Option<String>,
    pub payment_cursor: Option<String>,
}

/// 按已核验的当前机构查询提案及付款，提案详情与分页沿用原响应。
pub async fn read_proposals(
    state: &AppState, ctx: &AdminAuthContext, input: ListQuery,
) -> Result<Value, Response> {
    require_current_governance_actor(state, ctx)?;
    let view = crate::chain_runtime::FinalizedChainView::connect()
        .await
        .map_err(|e| unavailable(&e))?;
    let payments = crate::institutions::reserve_payment_page(
        &view,
        ctx,
        input.payment_cursor.as_deref(),
    )
    .await
    .map_err(|e| unavailable(&e))?;
    let proposals =
        node_call(ctx.into(), NodeRequest::List { start: input.start }).await?;
    Ok(json!({ "proposals": proposals, "payments": payments }))
}

#[derive(Deserialize)]
pub struct OptionsQuery {
    pub kind: Kind,
}

/// 读取节点当前的发行收款方或升级参数。
pub async fn read_options(
    state: &AppState, ctx: &AdminAuthContext, input: OptionsQuery,
) -> Result<Value, Response> {
    require_current_governance_actor(state, ctx)?;
    if !matches!(input.kind, Kind::Issuance | Kind::Upgrade) {
        return Err(forbidden());
    }
    node_call(ctx.into(), NodeRequest::Options { kind: input.kind }).await
}

// 模块决定操作是否开放，节点复核该链上调用本身的签署资格。
async fn check_signer_role(
    state: &AppState,
    ctx: &AdminAuthContext,
    kind: Kind,
    role: &str,
) -> Result<(), Response> {
    if role.is_empty() || role.len() > 64 {
        return Err(forbidden());
    }
    if let Some((module, action)) = kind.permission() {
        select_permission_role(state, ctx, Some(module), Some(action), Some(role)).await?;
    } else {
        match kind {
            Kind::Vote => { /* 原冻结席位由提案包按链状态检查。 */ }
            Kind::Grandpa
                if matches!(role, "LR" | "SYSTEM_ADINISTRATOR") && ctx.for_role(role).is_some() => {
            }
            Kind::Transfer | Kind::SafetyFund | Kind::ReconciliationFund | Kind::PaymentSign
                if role == ACCOUNT_ADMIN && ctx.for_role(role).is_some() => {}
            _ => return Err(forbidden()),
        }
    }
    Ok(())
}

/// 按原权限和 Passkey 准备冷签。钱包只签由 Node 构造的调用。
pub async fn prepare_governance(
    state: &AppState, ctx: &AdminAuthContext, headers: &HeaderMap, purpose: &'static str, input: Prepare,
) -> Result<Value, Response> {
    require_signing_purpose(state, ctx, purpose)?;
    let historical = crate::authentication::login::historical_admin();
    if let Some(ballot) = &historical {
        if !ballot.owns_purpose(&state.modules, purpose)
            || !ballot.allows_vote(input.kind, &input.role, input.input["id"].as_str(), input.input["approve"].as_bool())
        {
            return Err(forbidden());
        }
        check_historical_ballot(&state.modules, ballot, &ctx.person_cid, &ctx.account_id).await?;
    }
    check_signer_role(state, ctx, input.kind, &input.role).await?;
    let proof = crate::authentication::passkey::require_passkey_assertion(state, headers, &ctx.account_id)?;
    let kind = input.kind;
    if kind == Kind::PaymentSign {
        payment_eligible(ctx, input.input["id"].as_str().unwrap_or_default()).await?;
    }
    // 会话只保存重校验所需字段。WASM 和联署材料已经包含在原调用内。
    let reference = match kind {
        Kind::Vote => json!({"id":input.input["id"],"approve":input.input["approve"]}),
        Kind::PaymentSign => json!({"id":input.input["id"]}),
        Kind::Grandpa => json!({"draft":input.input["draft"]}),
        Kind::Upgrade => json!({"pow":input.input["pow"]}),
        _ => Value::Null,
    };
    let role = input.role.clone();
    let result = node_call(ctx.into(), NodeRequest::Build { request: input }).await?;
    let call = result["call"].as_str().and_then(|value| hex::decode(value).ok())
        .filter(|bytes| bytes.len() >= 2).ok_or_else(|| unavailable("节点构造的调用无效"))?;
    let action = u16::from_be_bytes([call[0], call[1]]);
    let mut context = json!({"cid_number":ctx.institution_cid_number,"kind":kind,"role":role,"related":reference});
    if let Some(ballot) = historical {
        context["historical_ballot"] = json!(ballot);
    }
    if kind != Kind::Vote {
        context["actor_role_code"] = json!(role);
    }
    let output = build_chain_sign_output(state, InstitutionChainSignRequest {
        account_id: &ctx.account_id, cid_number: &ctx.institution_cid_number, purpose,
        call_data: call, chain_action: action, context,
    }, &proof).await?;
    Ok(json!({"requestId":output.request_id,"signRequest":output.sign_request}))
}

/// 通过原本机绑定及 Passkey 门接入 GRANDPA 联署和候选记录。
pub async fn operate_grandpa(
    state: &AppState, ctx: &AdminAuthContext, headers: &HeaderMap, input: KeyOperation,
) -> Result<Value, Response> {
    require_current_governance_actor(state, ctx)?;
    if let KeyOperation::Begin { role, .. } = &input {
        check_signer_role(state, ctx, Kind::Grandpa, role).await?;
        let binding = crate::authentication::repo::active_node_binding(&state.db)
            .map_err(|error| unavailable(&error))?
            .ok_or_else(forbidden)?;
        if binding.institution_cid_number != ctx.institution_cid_number {
            return Err(forbidden());
        }
        crate::authentication::passkey::require_passkey_assertion(
            state,
            headers,
            &ctx.account_id,
        )?;
    }
    node_call(ctx.into(), NodeRequest::Key { input }).await
}

/// 核对旧票与原请求，只有可安全恢复的签名才更新签名会话。
pub async fn recover_vote(
    state: &AppState, ctx: &AdminAuthContext, headers: &HeaderMap, purpose: &str, record: Value,
) -> Result<Value, Response> {
    require_signing_purpose(state, ctx, purpose)?;
    let historical = crate::authentication::login::historical_admin();
    if let Some(ballot) = &historical {
        let binding = &record["binding"];
        if !ballot.owns_purpose(&state.modules, purpose)
            || binding["genesisHash"] != ballot.genesis_hash || binding["cidNumber"] != ballot.institution_cid
            || !ballot.allows_vote(Kind::Vote, binding["roleCode"].as_str().unwrap_or_default(),
                binding["proposalId"].as_str(), record["approve"].as_bool()) {
            return Err(forbidden());
        }
    }
    let query = record.clone();
    let result = node_call(ctx.into(), NodeRequest::Restore { record }).await?;
    if result["status"] == "unverified" {
        let original_id = query["request"]["requestId"].as_str().ok_or_else(forbidden)?;
        let hash = result["tx_hash"].as_str().ok_or_else(forbidden)?;
        let original = state.db.find_chain_sign_session(original_id).map_err(|e| unavailable(&e))?;
        if let Some(session) = original.filter(|session|
            owns_receipt(session, purpose, ctx, &ctx.account_id)
            && session.context["kind"] == json!(Kind::Vote)
            && session.context["related"]["id"] == query["binding"]["proposalId"]
            && session.context["related"]["approve"] == query["approve"]
            && session.context["role"] == query["binding"]["roleCode"]) {
            if let Some(receipt) = crate::transactions::handler::recover_legacy_vote_receipt(&session, hash)
                .await.map_err(|e| unavailable(&e))? {
                return Ok(receipt);
            }
        }
    }
    if result["status"] != "ready" { return Ok(result); }
    let proof = crate::authentication::passkey::require_passkey_assertion(state, headers, &ctx.account_id)?;
    let field = |name: &str| result[name].as_str().ok_or_else(|| unavailable("原投票回执损坏"));
    let request_id = field("id")?;
    let expiry = result["expires_at"].as_i64().and_then(|value| chrono::DateTime::from_timestamp(value, 0))
        .ok_or_else(|| invalid("原投票截止时间无效"))?;
    let call_data = hex::decode(field("call_hex")?).map_err(|_| invalid("原投票调用无效"))?;
    let nonce = result["nonce"].as_u64().and_then(|value| value.try_into().ok()).ok_or_else(|| invalid("原投票 nonce 无效"))?;
    let mut session = ChainSignSession {
        request_id: request_id.into(), purpose: purpose.into(), account_id: ctx.account_id.clone(),
        call_data, nonce, signing_hash: field("signing_hash")?.into(), expires_at: expiry, consumed_at: None,
        context: json!({"cid_number":ctx.institution_cid_number,"kind":Kind::Vote,"role":field("role")?,
            "related":{"id":field("proposal_id")?,"approve":result["approve"]}}),
    };
    session.context["governance_genesis_hash"] = query["binding"]["genesisHash"].clone();
    if let Some(ballot) = &historical {
        session.context["historical_ballot"] = json!(ballot);
    }
    if let Some(existing) = state.db.find_chain_sign_session(request_id).map_err(|_| unavailable("原投票会话读取失败"))? {
        if existing.account_id != session.account_id || existing.purpose != session.purpose
            || historical.as_ref().is_some_and(|ballot| !ballot.owns_session(&state.modules, &existing))
            || existing.call_data != session.call_data || existing.signing_hash != session.signing_hash
            || existing.context["origin_person_cid"] != ctx.person_cid
            || existing.context["origin_institution_cid"] != ctx.institution_cid_number
        { return Err(forbidden()); }
    } else {
        state.db.insert_chain_sign_session(&session, &proof, &ctx.institution_cid_number)
            .map_err(|_| unavailable("原投票会话保存失败"))?;
    }
    Ok(json!({"status":"ready","requestId":request_id,"signature":field("signature")?}))
}

async fn payment_eligible(ctx: &AdminAuthContext, id: &str) -> Result<(), Response> {
    let id = id.parse::<u128>().ok().filter(|value| value.to_string() == id)
        .ok_or_else(|| invalid("付款编号无效"))?;
    let account = crate::parse_account_id_bytes(&ctx.account_id).ok_or_else(forbidden)?;
    let view = crate::chain_runtime::FinalizedChainView::connect()
        .await
        .map_err(|e| unavailable(&e))?;
    if !crate::chain_runtime::can_sign_reserve_payment(
        &view,
        &ctx.institution_cid_number,
        id,
        account,
        &ctx.person_cid,
    )
    .await
    .map_err(|e| unavailable(&e))?
    {
        return Err(forbidden());
    }
    Ok(())
}

/// 复用统一提交管道，并在首次提交前再次核对资格和原调用。
pub async fn recheck(
    state: &AppState,
    ctx: &AdminAuthContext,
    session: &ChainSignSession,
) -> Result<(), Response> {
    require_signing_purpose(state, ctx, &session.purpose)?;
    if session.context["cid_number"] != ctx.institution_cid_number {
        return Err(forbidden());
    }
    let kind: Kind = serde_json::from_value(session.context["kind"].clone())
        .map_err(|_| invalid("未知治理用途"))?;
    let role = session.context["role"].as_str().ok_or_else(forbidden)?;
    check_signer_role(state, ctx, kind, role).await?;
    match kind {
        Kind::Vote | Kind::Grandpa | Kind::PaymentSign => {
            if kind == Kind::PaymentSign {
                payment_eligible(
                    ctx,
                    session.context["related"]["id"]
                        .as_str()
                        .unwrap_or_default(),
                )
                .await?;
            }
            let fresh = node_call(
                ctx.into(),
                NodeRequest::Build {
                    request: Prepare {
                        kind,
                        role: role.into(),
                        input: session.context["related"].clone(),
                    },
                },
            )
            .await?;
            if fresh["call"]
                .as_str()
                .and_then(|value| hex::decode(value).ok())
                .as_deref()
                != Some(session.call_data.as_slice())
            {
                return Err(invalid("原提案席位、付款或换钥草稿已变更"));
            }
        }
        Kind::Upgrade => {
            use codec::DecodeAll;
            let decoded = runtime::RuntimeCall::decode_all(&mut session.call_data.as_slice())
                .map_err(|_| invalid("升级调用无效"))?;
            if !matches!(decoded, runtime::RuntimeCall::Upgrade(_)) {
                return Err(invalid("原升级调用无效"));
            }
            node_call(
                ctx.into(),
                NodeRequest::CheckUpgrade {
                    pow: session.context["related"]["pow"].clone(),
                },
            )
            .await?;
        }
        _ => {}
    }
    Ok(())
}

/// 只消费统一管道已验证的终局回执。
pub async fn finalized(
    db: &crate::Db,
    session: &ChainSignSession,
    lease: &crate::transactions::session::SessionLease,
    result: &crate::chain_submit::FinalizedChainSubmit,
) -> Result<Option<Value>, Response> {
    if session.context["kind"] == "grandpa" {
        let actor = Actor {
            cid: session.context["origin_institution_cid"]
                .as_str()
                .ok_or_else(forbidden)?
                .into(),
            account: session.account_id.clone(),
            person: session.context["origin_person_cid"]
                .as_str()
                .ok_or_else(forbidden)?
                .into(),
        };
        node_call(
            actor,
            NodeRequest::KeyFinalized {
                call: hex::encode(&session.call_data),
                hash: result.tx_hash.clone(),
            },
        )
        .await?;
    }
    crate::transactions::handler::commit_projection(db, session, lease, &result.tx_hash, |_| {
        Ok(None)
    })
    .map_err(|_| unavailable("链上已确认，治理回执待恢复"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReceiptQuery {
    pub request_id: String,
    pub account_id: String,
}

/// 查询原机构、人员、账户及链上的回执。本入口不提交交易。
pub async fn read_receipt(
    state: &AppState, ctx: &AdminAuthContext, purpose: &str, input: ReceiptQuery,
) -> Result<Value, Response> {
    require_signing_purpose(state, ctx, purpose)?;
    if input.request_id.is_empty() || input.request_id.len() > 128
        || crate::parse_account_id_bytes(&input.account_id).is_none() {
        return Err(invalid("原请求编号无效"));
    }
    let session = state.db.find_chain_sign_session(&input.request_id).map_err(|e| unavailable(&e))?;
    if let Some(session) = &session {
        if !owns_receipt(session, purpose, ctx, &input.account_id)
            || crate::authentication::login::historical_admin().is_some_and(|ballot| !ballot.owns_session(&state.modules, session))
        {
            return Err(forbidden());
        }
        if let Some(original) = session.context.get("governance_genesis_hash") {
            let current = crate::transactions::chain_submit::fetch_genesis_hash()
                .await.map_err(|error| unavailable(&error))?;
            if !receipt_chain_matches(original, &current) {
                return Err(forbidden());
            }
        }
    }
    Ok(crate::transactions::handler::governance_receipt(session.as_ref()))
}

fn receipt_chain_matches(original: &Value, current: &[u8; 32]) -> bool {
    original.as_str() == Some(format!("0x{}", hex::encode(current)).as_str())
}

fn owns_receipt(session: &ChainSignSession, purpose: &str, ctx: &AdminAuthContext, account: &str) -> bool {
    session.purpose == purpose
        && crate::crypto::pubkey::same_account_id(&session.account_id, account)
        && session.context["origin_person_cid"] == ctx.person_cid
        && session.context["origin_institution_cid"] == ctx.institution_cid_number
}

#[cfg(feature = "desktop-host")]
pub(crate) mod desktop {
    //! 节点仅向受管链上中国进程发放回环访问凭据。调用仍由原 Node 包执行。

    use super::*;
    use axum::{extract::{DefaultBodyLimit, State}, response::IntoResponse, routing::post, Json};
    use base64::Engine;
    use tauri::AppHandle;

    #[derive(Clone)]
    struct StateData {
        token: std::sync::Arc<zeroize::Zeroizing<String>>,
        app: AppHandle,
        epoch: u64,
    }

    pub(crate) struct Bridge(Option<tokio::sync::oneshot::Sender<()>>);
    impl Drop for Bridge {
        fn drop(&mut self) {
            if let Some(stop) = self.0.take() {
                let _ = stop.send(());
            }
        }
    }

    pub(crate) fn start(
        app: &AppHandle,
        epoch: u64,
        command: &mut std::process::Command,
    ) -> Result<Bridge, String> {
        let bind = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .map_err(|error| error.to_string())?;
        bind.set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let address = bind.local_addr().map_err(|error| error.to_string())?;
        let token = zeroize::Zeroizing::new(format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        ));
        command
            .env(ADDRESS, address.to_string())
            .env(TOKEN, token.as_str());
        let data = StateData {
            token: std::sync::Arc::new(token),
            app: app.clone(),
            epoch,
        };
        let (send, stop) = tokio::sync::oneshot::channel();
        tauri::async_runtime::spawn(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(bind) else {
                return;
            };
            let router = axum::Router::new()
                .route("/governance", post(dispatch))
                .layer(DefaultBodyLimit::max(crate::MAX_REQUEST_BYTES))
                .with_state(data);
            if let Err(err) = axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = stop.await;
                })
                .await
            {
                tracing::warn!(error = %err, "governance node bridge closed");
            }
        });
        Ok(Bridge(Some(send)))
    }

    pub(super) fn credential_matches(provided: &[u8], expected: &[u8]) -> bool {
        provided.len() == expected.len()
            && provided
                .iter()
                .zip(expected)
                .fold(0, |diff, (a, b)| diff | (a ^ b))
                == 0
    }

    async fn dispatch(
        State(data): State<StateData>,
        headers: HeaderMap,
        request: axum::extract::Request,
    ) -> Response {
        let provided = headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "));
        if !provided
            .is_some_and(|value| credential_matches(value.as_bytes(), data.token.as_bytes()))
            || !crate::on::current(data.epoch)
        {
            return StatusCode::FORBIDDEN.into_response();
        }
        let Ok(Json(envelope)) =
            <Json<Envelope> as axum::extract::FromRequest<()>>::from_request(request, &()).await
        else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let app = data.app;
        match tokio::task::spawn_blocking(move || run(&app, envelope)).await {
            Ok(Ok(value)) => Json(value).into_response(),
            Ok(Err(error)) => {
                (StatusCode::BAD_REQUEST, Json(json!({"error":error}))).into_response()
            }
            Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    }

    fn text<'a>(input: &'a Value, name: &str) -> Result<&'a str, String> {
        input[name]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("缺少或无效的字段 {name}"))
    }
    fn amount(input: &Value, name: &str) -> Result<u128, String> {
        let text = text(input, name)?;
        text.parse::<u128>()
            .ok()
            .filter(|value| *value > 0 && value.to_string() == text)
            .ok_or_else(|| format!("{name} 必须是正整数"))
    }
    fn encoded(result: impl Serialize) -> Result<Value, String> {
        serde_json::to_value(result).map_err(|error| error.to_string())
    }

    /// 只投影本机构的委员或董事；名单和所有展示余额使用同一最终区块。
    fn roster_role(code: genesis::cid::code::InstitutionCode) -> &'static str {
        if code == genesis::cid::code::PRB { "DIRECTOR" } else { "COMMITTEE_MEMBER" }
    }

    fn public_roster(app: &AppHandle, cid: &str, code: genesis::cid::code::InstitutionCode) -> Result<Value, String> {
        let at = nodeclient::query::fetch_finalized_head()?;
        let state = nodeinstitution::storage::display_roles(cid, &at)?.ok_or("机构任职名单不可用")?;
        if state.cid_number != cid || state.institution_code != code {
            return Err("任职名单与请求机构不一致".into());
        }
        let role_code = roster_role(code);
        let role = state.roles.iter().find(|role| role.role_code == role_code)
            .ok_or("委员或董事席位未登记")?;
        let mut balances = std::collections::BTreeMap::new();
        let mut balance_unavailable = false;
        let access = nodeinstitution::activation::active_role_access(app, &state);
        let assignments: Vec<_> = role.assignments.iter().map(|person| {
            let balance = person.account_id.as_ref().and_then(|account| {
                let current = balances.entry(account.clone()).or_insert_with(|| {
                    match nodeinstitution::balance::fetch_balance_at(account, Some(&at)) {
                        Ok(value) => value.map(|fen| fen.to_string()),
                        Err(_) => {
                            balance_unavailable = true;
                            None
                        }
                    }
                });
                current.clone()
            });
            json!({
                "personCid": person.person_cid,
                "familyName": person.family_name,
                "givenName": person.given_name,
                "accountId": person.account_id,
                "balanceFen": balance,
                "assignmentSourceLabel": person.assignment_source_label,
                "termStart": person.term_start,
                "termEnd": person.term_end,
                "effective": person.active && person.effective,
                "activated": access.as_ref().ok().map(|records| records.iter()
                    .any(|entry| entry.role_code == role_code && entry.person_cid == person.person_cid)),
            })
        }).collect();
        Ok(json!({
            "cid": cid, "roleCode": role_code, "roleActive": role.active, "seats": role.seats, "termRequired": role.term_required,
            "assignments": assignments, "balanceUnavailable": balance_unavailable,
        }))
    }

    fn run(app: &AppHandle, envelope: Envelope) -> Result<Value, String> {
        use genesis::cid::code::{NRC, PRB, PRC};
        let actor = envelope.actor;
        let cid = actor.cid.as_str();
        let code = genesis::cid::code::institution_code_from_cid_number(cid)
            .filter(|code| matches!(*code, NRC | PRC | PRB))
            .ok_or("储备机构 CID 无效")?;
        let fixed = entitybase::institution::fixed_institution_by_identity(code, cid.as_bytes())
            .ok_or("储备机构不存在")?;
        let module = match code {
            NRC => "nrc",
            PRC => "prc",
            _ => "prb",
        };
        match envelope.request {
            NodeRequest::PublicRoster => public_roster(app, cid, code),
            NodeRequest::RoleActivation { action } => {
                use nodeinstitution::activation::{begin_role_access, verify_bound_role_access};
                let role = roster_role(code);
                match action {
                    RoleActivation::Begin { person } => {
                        let code_text = genesis::cid::code::institution_code_text(&code).ok_or("无法识别机构类型")?;
                        let result = begin_role_access(app, None, cid, &person, role, Some(code_text))?;
                        Ok(json!({"requestId": result.request_id, "requestJson": result.request_json}))
                    }
                    RoleActivation::Verify { person, request_id, response } => {
                        verify_bound_role_access(app, cid, &person, role, &request_id, &response)?;
                        Ok(json!({"activated": true}))
                    }
                }
            }
            NodeRequest::List { start } => {
                let start = start
                    .map(|value| value.parse().map_err(|_| "提案游标无效"))
                    .transpose()?
                    .unwrap_or(u128::MAX);
                encoded(nodeproposal::query::fetch_institution_proposal_page(
                    cid, start, 20,
                )?)
            }
            NodeRequest::PublicDetail { id } => {
                let detail = nodeproposal::query::institution_proposal(
                    cid, id.parse().map_err(|_| "提案编号无效")?,
                )?;
                // 可表决岗位与卡片均取原票据；人员资料只用于同机构、同岗位、同钱包的展示。
                let vote_roles: Vec<_> = detail.frozen_vote_view.as_ref().into_iter()
                    .filter(|view| view.status == 0 && view.scope_error.is_none()
                        && view.block_number.parse::<u64>().ok().zip(view.end_block.parse::<u64>().ok())
                            .is_some_and(|(height, end)| height <= end)
                        && matches!((view.kind, view.stage), (0, 0) | (1, 1)))
                    .flat_map(|view| &view.roles)
                    .filter(|role| role.cid_number == cid && role.error.is_none())
                    .map(|role| &role.role_code).collect();
                let frozen_vote_view = detail.frozen_vote_view.as_ref().map(|view| {
                    let roles: Vec<_> = view.roles.iter().filter(|role| role.cid_number == cid).collect();
                    let mut errors = Vec::new();
                    let state = if roles.iter().any(|role| !role.historical_wallets && !role.voters.is_empty()) {
                        match nodeinstitution::storage::display_roles(cid, &view.block_hash) {
                            Ok(Some(state)) if state.cid_number == cid => Some(state),
                            Ok(Some(_)) => { errors.push("人员资料机构不一致"); None }
                            Ok(None) => None,
                            Err(_) => { errors.push("人员资料读取失败"); None }
                        }
                    } else { None };
                    let mut balances = std::collections::BTreeMap::new();
                    let mut balance_error = false;
                    let roles: Vec<_> = roles.into_iter().map(|role| {
                        let current = (!role.historical_wallets).then(|| state.as_ref().and_then(|state|
                            state.roles.iter().find(|current| current.role_code == role.role_code))).flatten();
                        let voters: Vec<_> = role.voters.iter().map(|voter| {
                            let person = voter.person_cid.as_ref().and_then(|person| current.and_then(|current|
                                current.assignments.iter().find(|row| row.person_cid == *person && row.account_id == voter.account_id)));
                            let balance = voter.account_id.as_ref().filter(|_| !role.historical_wallets).and_then(|account|
                                balances.entry(account.clone()).or_insert_with(|| {
                                    match nodeinstitution::balance::fetch_balance_at(account, Some(&view.block_hash)) {
                                        Ok(value) => value.map(|amount| amount.to_string()),
                                        Err(_) => { balance_error = true; None }
                                    }
                                }).clone());
                            let profile = person.zip(current).map(|(person, current)| json!({
                                "familyName": person.family_name, "givenName": person.given_name,
                                "source": person.assignment_source_label, "termRequired": current.term_required,
                                "termStart": person.term_start, "termEnd": person.term_end,
                            }));
                            json!({"personCid": voter.person_cid, "accountId": voter.account_id,
                                "vote": voter.vote, "voteError": voter.vote_error, "balanceFen": balance, "profile": profile})
                        }).collect();
                        json!({"cidNumber": role.cid_number, "roleCode": role.role_code,
                            "roleName": current.map(|current| &current.role_name), "historicalWallets": role.historical_wallets,
                            "error": role.error, "voters": voters})
                    }).collect();
                    if balance_error { errors.push("账户余额读取失败"); }
                    json!({"scopeError": view.scope_error, "profileError": (!errors.is_empty()).then(|| errors.join("；")),
                        "roles": roles})
                });
                Ok(json!({
                    "meta": detail.meta, "fullName": detail.full_name, "voteRoles": vote_roles,
                    "frozenVoteView": frozen_vote_view,
                    "announcementEnd": detail.announcement_end,
                    "transferDetail": detail.business_details.transfer_detail,
                    "safetyFundDetail": detail.business_details.safety_fund_detail,
                    "internalTally": detail.internal_tally, "jointTally": detail.joint_tally,
                    "referendumTally": detail.referendum_tally,
                    "runtimeUpgradeDetail": detail.runtime_upgrade_detail,
                    "resolutionDestroyDetail": detail.resolution_destroy_detail,
                    "resolutionIssuanceDetail": detail.resolution_issuance_detail,
                    "feeRateDetail": detail.fee_rate_detail,
                }))
            }
            NodeRequest::Options {
                kind: Kind::Issuance,
            } if code != PRB => {
                let recipients = nodeissuance::proposal::recipient_details()?;
                Ok(json!({"recipients":recipients}))
            }
            NodeRequest::Options {
                kind: Kind::Upgrade,
            } if code != PRB => Ok(json!({"pow":nodeupgrade::call::governance_pow()?})),
            NodeRequest::Options { .. } => Err("当前机构没有发起权限".into()),
            NodeRequest::CheckUpgrade { pow } if code != PRB => {
                nodeupgrade::call::preflight_pow_params(
                    serde_json::from_value(pow).map_err(|_| "PoW 参数无效")?,
                )?;
                Ok(Value::Null)
            }
            NodeRequest::CheckUpgrade { .. } => Err("当前机构没有发起权限".into()),
            NodeRequest::Build { request } => {
                // 回环服务也约束发行、升级和换钥调用，不能为储行构造这些发起交易。
                if code == PRB && matches!(request.kind, Kind::Issuance | Kind::Upgrade | Kind::Grandpa) {
                    return Err("该机构没有此操作权限".into());
                }
                let input = &request.input;
                let role = request.role.as_str();
                let call = match request.kind {
                    Kind::Transfer | Kind::SafetyFund | Kind::ReconciliationFund => {
                        nodemultisig::signing::governance_transfer(
                            cid,
                            role,
                            match request.kind {
                                Kind::SafetyFund => "safety_fund",
                                Kind::ReconciliationFund => "reconciliation_fund",
                                _ => "transfer",
                            },
                            text(input, "recipient")?,
                            amount(input, "amount")?,
                            input["remark"].as_str().unwrap_or(""),
                        )?
                    }
                    Kind::PaymentSign if role == ACCOUNT_ADMIN => {
                        nodemultisig::signing::governance_confirmation(cid, text(input, "id")?)?
                    }
                    Kind::PaymentSign => return Err("只有账户管理员可以确认付款".into()),
                    Kind::Destroy => {
                        nodedestroy::proposal::prepare(cid, role, amount(input, "amount")?)?
                    }
                    Kind::Issuance => {
                        let mut allocations = std::collections::BTreeMap::new();
                        for row in input["allocations"].as_array().ok_or("发行分配缺失")? {
                            let account = crate::parse_account_id_bytes(text(row, "account")?)
                                .ok_or("发行收款账户无效")?;
                            if allocations
                                .insert(account, amount(row, "amount")?)
                                .is_some()
                            {
                                return Err("发行收款账户重复".into());
                            }
                        }
                        nodeissuance::proposal::prepare(
                            cid,
                            role,
                            text(input, "reason")?,
                            allocations,
                        )?
                    }
                    Kind::Upgrade => {
                        if role != "COMMITTEE_MEMBER" {
                            return Err("只有储委会委员可以发起协议升级".into());
                        }
                        let wasm = base64::engine::general_purpose::STANDARD
                            .decode(text(input, "wasm")?)
                            .map_err(|_| "WASM 编码无效")?;
                        let pow = serde_json::from_value(input["pow"].clone())
                            .map_err(|_| "PoW 参数无效")?;
                        nodeupgrade::call::governance_upgrade(
                            cid,
                            &wasm,
                            text(input, "reason")?,
                            pow,
                        )?
                    }
                    Kind::Vote => {
                        let id = text(input, "id")?.parse().map_err(|_| "投票提案编号无效")?;
                        let approve = input["approve"].as_bool().ok_or("必须填写投票选择")?;
                        nodeproposal::vote::governance_vote(
                            id,
                            cid,
                            &actor.person,
                            &actor.account,
                            role,
                            approve,
                        )?
                        .1
                    }
                    Kind::Grandpa => {
                        let draft = text(input, "draft")?;
                        sc_consensus_grandpa::key::request::check_governance_owner(
                            draft,
                            cid,
                            &actor.account,
                            Some(role),
                        )?;
                        sc_consensus_grandpa::key::request::governance_call(draft)?.0
                    }
                };
                use codec::DecodeAll;
                runtime::RuntimeCall::decode_all(&mut call.as_slice())
                    .map_err(|_| "治理调用与 Runtime 编码不匹配")?;
                Ok(json!({"call":hex::encode(call)}))
            }
            NodeRequest::Ballot { ballot } => {
                if ballot.module != module || ballot.institution_cid != cid {
                    return Err("历史票据不属于当前机构".into());
                }
                let id = ballot.proposal_id.parse().map_err(|_| "提案编号无效")?;
                nodeproposal::vote::validate_historical_vote(id, &nodeproposal::types::FrozenVoteBinding {
                    genesis_hash: ballot.genesis_hash, proposal_id: ballot.proposal_id,
                    cid_number: ballot.institution_cid, role_code: ballot.role,
                    account_id: actor.account.clone(), person_cid: actor.person.clone(),
                })?;
                Ok(Value::Null)
            }
            NodeRequest::Restore { record } => {
                let record = serde_json::from_value(record).map_err(|_| "原投票文件格式无效")?;
                encoded(nodeproposal::legacy_vote::recover(
                    cid,
                    &actor.person,
                    &actor.account,
                    record,
                )?)
            }
            NodeRequest::Key { input } if code != PRB => {
                use sc_consensus_grandpa::key::{request, storage};
                match input {
                    KeyOperation::Status => {
                        let status = storage::governance_status(app)?;
                        if status
                            .actor_cid_number
                            .as_deref()
                            .is_some_and(|pending| pending != cid)
                        {
                            return Err("本机换钥属于另一机构".into());
                        }
                        let draft = if status.pending && status.tx_hash.is_none() {
                            request::resume_governance_draft(cid, &actor.account)?
                        } else {
                            None
                        };
                        let mut output = encoded(status)?;
                        output["draft"] = draft.unwrap_or(Value::Null);
                        Ok(output)
                    }
                    KeyOperation::Begin {
                        role,
                        password,
                        emergency,
                        all_administrators,
                    } => {
                        let password = zeroize::Zeroizing::new(password);
                        encoded(request::governance_begin(
                            app,
                            cid,
                            &actor.account,
                            &role,
                            emergency,
                            all_administrators,
                            &password,
                        )?)
                    }
                    KeyOperation::Approval {
                        draft,
                        role,
                        person,
                    } => {
                        request::check_governance_owner(&draft, cid, &actor.account, None)?;
                        encoded(request::approval_request(&draft, role, person)?)
                    }
                    KeyOperation::Collect {
                        draft,
                        approval,
                        response,
                    } => {
                        request::check_governance_owner(&draft, cid, &actor.account, None)?;
                        Ok(json!({"ready":request::accept_approval(&draft, &approval, &response)?}))
                    }
                }
            }
            NodeRequest::KeyFinalized { call, hash } if code != PRB => {
                let call = hex::decode(call).map_err(|_| "换钥回执调用无效")?;
                sc_consensus_grandpa::key::request::governance_finalized(
                    app,
                    fixed.cid_number,
                    &call,
                    &hash,
                )?;
                Ok(Value::Null)
            }
            _ => Err("该机构无权办理验证密钥".into()),
        }
    }
}
#[cfg(test)]
#[path = "../tests/governance.rs"]
mod tests;
