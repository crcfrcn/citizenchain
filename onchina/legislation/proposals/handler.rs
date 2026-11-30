//! 处理法律和提案查询，校验机构范围并准备发起和表决签名。 / Handle law and proposal queries, validate institution scope, and prepare initiation and voting signatures.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::Deserialize;

use super::category::{legislation_role, proposable_candidates, LegislationRole};
use super::chain_read_proposal;
use super::law::model::{institution_code_text, LawActionInput, LawView, ProposeLawInput};
use super::law::{action, chain_read, service};
use super::model::ProposalCategory;
use crate::{api_error, AppState};
use onchina::authentication::login::{require_admin_any, AdminAuthContext};
use onchina::codes::china::{city_code_by_name, province_code_by_name};
use onchina::response::ApiResponse;
use primitives::cid::code::institution_code_from_str;

/// 法律列表查询参数；地域由已验证会话派生。 / Legal list query parameters; the region is derived from the verified session.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LawListQuery {
    pub tier: u8,
}

/// 代表机构表决请求体。 / The representative body's voting request body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CastRepresentativeVoteInput {
    #[serde(serialize_with = "onchina::response::serialize_decimal", deserialize_with = "onchina::response::deserialize_decimal")]
    pub proposal_id: u128,
    pub voter_role_code: String,
    pub approve: bool,
}

/// 管理员层级 → 立法层级(1 国家 / 2 省 / 3 市);非立法层级返回 None。 / Administrator level → Legislative level (1 country / 2 provinces / 3 cities); non-legislative level returns None.
fn admin_tier(ctx: &AdminAuthContext) -> Option<u8> {
    match ctx.admin_level.as_deref() {
        Some("NATIONAL") => Some(1),
        Some("PROVINCE") => Some(2),
        Some("CITY") => Some(3),
        _ => None,
    }
}

/// 已验证会话的省、市名称按现行字典还原原码；法律侧继续按机构 CID 匹配。 / The name of the province and city of the verified session is restored to the original code according to the current dictionary; the legal side continues to match according to the institutional CID.
fn law_scope(ctx: &AdminAuthContext, tier: u8) -> Result<chain_read::LawScope, String> {
    let own = admin_tier(ctx).ok_or("admin level missing")?;
    if !(own == tier || (own == 1 && tier == 0)) {
        return Err("law tier outside admin scope".into());
    }
    let province_code = if tier >= 2 {
        ctx.scope_province_name
            .as_deref()
            .and_then(province_code_by_name)
            .ok_or("admin province scope missing")?
            .to_string()
    } else {
        String::new()
    };
    let city_code = if tier == 3 {
        ctx.scope_province_name
            .as_deref()
            .zip(ctx.scope_city_name.as_deref())
            .and_then(|(province, city)| city_code_by_name(province, city))
            .ok_or("admin city scope missing")?
            .to_string()
    } else {
        String::new()
    };
    Ok(chain_read::LawScope {
        tier,
        province_code,
        city_code,
    })
}

/// 新法地域由原机构 CID 派生并核对会话；修法、废法继续核对目标法律。 / The new law region is derived from the original institution CID and check the conversation; the revision and abolition of the law continue to check the target law.
fn proposal_scope(
    ctx: &AdminAuthContext,
    input: &ProposeLawInput,
    target_law: Option<&chain_read::OnChainLaw>,
) -> Result<chain_read::LawScope, String> {
    let scope = law_scope(ctx, input.tier)?;
    match input.law_action {
        LawActionInput::Enact => {
            let region = primitives::genesis::LawRegion::from_cid(
                input.tier,
                ctx.institution_cid_number.as_bytes(),
            )?;
            let expected = primitives::genesis::LawRegion::from_codes(
                input.tier,
                scope.province_code.as_bytes(),
                scope.city_code.as_bytes(),
            )?;
            if region != expected {
                return Err("law outside admin scope".into());
            }
        }
        LawActionInput::Amend | LawActionInput::Repeal => {
            let law_id = input
                .law_id
                .ok_or(service::LegislationError::MissingLawId.code())?;
            target_law
                .filter(|law| law.law_id == law_id && chain_read::law_matches_scope(law, &scope))
                .ok_or("law outside admin scope")?;
        }
    }
    Ok(scope)
}

/// GET /api/legislation/laws?tier= —— 本级已生效/在册法律列表。 / GET /api/legislation/laws? Tier= —— This level has taken effect/a list of registered laws.
pub(crate) async fn list_laws(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LawListQuery>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(ctx) => ctx,
        Err(response) => return response,
    };
    let scope = match law_scope(&ctx, query.tier) {
        Ok(scope) => scope,
        Err(error) => return api_error(StatusCode::FORBIDDEN, 1003, &error),
    };
    let laws = match chain_read::list_laws_by_scope(&scope).await {
        Ok(v) => v,
        Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
    };
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: build_law_views(laws).await,
    })
    .into_response()
}

/// 一条可发起候选(前端发起菜单渲染用)。 / A candidate that can be initiated (for front-end initiation menu rendering).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ProposableCandidateDto {
    category: ProposalCategory,
    tier: u8,
    vote_types: Vec<u8>,
}

/// GET /api/legislation/proposable —— 本机构可发起的提案候选(category×tier×voteTypes)。 / GET /api/legislation/proposable - Proposal candidates (category×tier×voteTypes) that can be launched by this institution.
///
/// 发起菜单单源自后端 `category::proposable_candidates`(参议会/非立法机构返回空); / The initiation menu comes from the back-end `category::proposable_candidates` (senator/non-legislative body returns empty);
/// 前端据此渲染可选立法动作与表决类型,不复刻分类逻辑。 / The front-end renders optional legislative actions and voting types according to this, and does not reproduce the classification logic.
pub(crate) async fn list_proposable(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let candidates: Vec<ProposableCandidateDto> = proposable_candidates(&ctx.institution_code)
        .into_iter()
        .map(|c| ProposableCandidateDto {
            category: c.category,
            tier: c.tier,
            vote_types: c.vote_types,
        })
        .collect();
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: candidates,
    })
    .into_response()
}

/// GET /api/legislation/laws/mine —— 本节点绑定机构层级/辖区的全部法律(会话派生 scope,前端不传码)。 / GET /api/legislation/laws/mine - This node binds all the laws of the institutional hierarchy/jurisdiction (session derivation scope, front-end does not transmit code).
///
/// 国家级并入宪法与国家法律；省/市用原省代码和省内市编号匹配机构 CID。 / The national level is merged into the constitution and the national law; the provincial/city uses the original provincial code and the provincial city number to match the agency CID.
/// 范围始终取会话与机构 CID，不接受前端地域占位值。 / The scope always takes the session and institution CID, and does not accept the front-end geographical occupying value.
pub(crate) async fn list_my_laws(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(admin_tier) = admin_tier(&ctx) else {
        return api_error(StatusCode::FORBIDDEN, 1003, "admin level missing");
    };
    let tiers: &[u8] = match admin_tier {
        1 => &[0, 1], // 宪法 + 国家法律 / Constitution + National Law
        2 => &[2],
        3 => &[3],
        _ => &[],
    };
    let mut laws: Vec<chain_read::OnChainLaw> = Vec::new();
    for &tier in tiers {
        let scope = match law_scope(&ctx, tier) {
            Ok(scope) => scope,
            Err(error) => return api_error(StatusCode::FORBIDDEN, 1003, &error),
        };
        match chain_read::list_laws_by_scope(&scope).await {
            Ok(v) => laws.extend(v),
            Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
        }
    }
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: build_law_views(laws).await,
    })
    .into_response()
}

/// 逐部法律取办理端展示版本 → `LawView` 列表(`list_laws` / `list_my_laws` 共用)。 / One by one, take the processing terminal display version → `LawView` list (`list_laws` / `list_my_laws` shared).
async fn build_law_views(laws: Vec<chain_read::OnChainLaw>) -> Vec<LawView> {
    let mut views = Vec::with_capacity(laws.len());
    let immutable_article_numbers = if laws.iter().any(|law| law.tier == 0) {
        chain_read::fetch_immutable_article_numbers()
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    for law in laws {
        let Some(version_id) = chain_read::operator_display_version(&law) else {
            continue;
        };
        if let Ok(Some(version)) = chain_read::fetch_law_version(law.law_id, version_id).await {
            let version_label = chain_read::fetch_law_version_label(law.law_id, version_id)
                .await
                .unwrap_or_default();
            views.push(chain_read::build_law_view(
                &law,
                &version,
                version_label.as_ref(),
                &immutable_article_numbers,
            ));
        }
    }
    views
}

/// GET /api/legislation/laws/{law_id} —— 单部法律办理端展示版本全文。 / GET /api/legislation/laws/{law_id} - The full text of the single legal processing terminal display version.
pub(crate) async fn law(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(law_id): Path<u64>,
) -> impl IntoResponse {
    if let Err(resp) = require_admin_any(&state, &headers) {
        return resp;
    }
    let law = match chain_read::fetch_law(law_id).await {
        Ok(Some(v)) => v,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "law not found"),
        Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
    };
    let Some(version_id) = chain_read::operator_display_version(&law) else {
        return api_error(StatusCode::NOT_FOUND, 1004, "law version not found");
    };
    let version = match chain_read::fetch_law_version(law.law_id, version_id).await {
        Ok(Some(v)) => v,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "law version not found"),
        Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
    };
    let version_label = match chain_read::fetch_law_version_label(law.law_id, version_id).await {
        Ok(v) => v,
        Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
    };
    let immutable_article_numbers = if law.tier == 0 {
        match chain_read::fetch_immutable_article_numbers().await {
            Ok(v) => v,
            Err(err) => return api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
        }
    } else {
        Vec::new()
    };
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: chain_read::build_law_view(
            &law,
            &version,
            version_label.as_ref(),
            &immutable_article_numbers,
        ),
    })
    .into_response()
}

/// GET /api/legislation/proposals/{proposal_id} —— 提案进度只读投影。 / GET /api/legislation/proposals/{proposal_id} - Proposal progress read-only projection.
pub(crate) async fn get_proposal_state(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(proposal_id): Path<u128>,
) -> impl IntoResponse {
    if let Err(resp) = require_admin_any(&state, &headers) {
        return resp;
    }
    match chain_read_proposal::fetch_proposal_state(proposal_id).await {
        Ok(Some(state)) => Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: state,
        })
        .into_response(),
        Ok(None) => api_error(StatusCode::NOT_FOUND, 1004, "proposal not found"),
        Err(err) => api_error(StatusCode::BAD_GATEWAY, 5002, err.as_str()),
    }
}

/// POST /api/legislation/propose —— 发起法律案，返回统一链签名准备结果。 / POST /api/legislation/propose: initiate a legislative proposal and return the unified chain-signing preparation result.
pub(crate) async fn propose_legislation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ProposeLawInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(proposer_code) = institution_code_from_str(&ctx.institution_code) else {
        return api_error(StatusCode::FORBIDDEN, 1003, "unknown institution code");
    };
    if admin_tier(&ctx).is_none() {
        return api_error(StatusCode::FORBIDDEN, 1003, "admin level missing");
    }
    // ② 本机构能否发起该表决类型；层级及目标法律地域由 proposal_scope 校验， / 2 Whether the institution can initiate the voting type; the hierarchy and target legal region shall be verified by proposal_scope,
    //    故此处只判 vote_type 成员,放行国家级修宪(tier 0)。 / Therefore, only vote_type members are sentenced here, and the national constitutional amendment (tier 0) is released.
    let can_propose = proposable_candidates(&ctx.institution_code)
        .iter()
        .any(|c| c.vote_types.contains(&input.vote_type));
    if !can_propose {
        return api_error(
            StatusCode::FORBIDDEN,
            1003,
            "institution cannot propose this legislation",
        );
    }
    let target_law = match input.law_action {
        LawActionInput::Enact => None,
        LawActionInput::Amend | LawActionInput::Repeal => {
            let Some(law_id) = input.law_id else {
                return api_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    2001,
                    service::LegislationError::MissingLawId.code(),
                );
            };
            match chain_read::fetch_law(law_id).await {
                Ok(law) => law,
                Err(error) => return api_error(StatusCode::BAD_GATEWAY, 5002, &error),
            }
        }
    };
    let scope = match proposal_scope(&ctx, &input, target_law.as_ref()) {
        Ok(scope) => scope,
        Err(error) => return api_error(StatusCode::FORBIDDEN, 1003, &error),
    };
    let chain_read::LawScope {
        province_code,
        city_code,
        ..
    } = scope;
    // 发起 CID 直接使用登录绑定；其他路由机构继续按原路由和省、市字符串唯一查询。 / Initiate CID directly using login binding; other routing institutions continue to query according to the original route and provincial and municipal strings.
    let db_state = state.clone();
    let resolve_cid_number = move |code: &[u8; 4]| {
        chain_read::resolve_institution_cid_number(
            &db_state.db,
            &institution_code_text(code),
            &province_code,
            &city_code,
        )
    };
    // 链上写(PasskeyColdSign 档):会话 + passkey + 钱包冷签,三者缺一不可。 / On-chain writing (PasskeyColdSign file): session + passkey + wallet cold signature, one of the three is indispensable.
    // passkey 凭证向下传给冷签会话创建入口,由类型保证这一步不会被跳过。 / The passkey credentials are sent down to the cold signature session creation entrance, and the type ensures that this step will not be skipped.
    let passkey = match onchina::authentication::passkey::require_passkey_assertion(
        &state,
        &headers,
        ctx.account_id.as_str(),
    ) {
        Ok(proof) => proof,
        Err(resp) => return resp,
    };
    match action::prepare_propose_law_sign(
        &state,
        &input,
        proposer_code,
        ctx.account_id.as_str(),
        ctx.institution_cid_number.as_str(),
        resolve_cid_number,
        &passkey,
    )
    .await
    {
        Ok(output) => Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: output,
        })
        .into_response(),
        Err(resp) => resp,
    }
}

/// POST /api/legislation/representative-vote —— 当前代表机构表决。 / POST /api/legislation/representative-vote - The current vote of the representative body.
pub(crate) async fn cast_representative_vote(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CastRepresentativeVoteInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // 只有当前制度允许参加代表表决的机构可投；仅提案机构不可投。 / Only the institutions that participate in the representative vote in the current system can vote; only the proposing body cannot vote.
    let can_vote = matches!(
        legislation_role(&ctx.institution_code),
        Some(LegislationRole::ProposerHouse | LegislationRole::ReviewHouse)
    );
    if !can_vote {
        return api_error(
            StatusCode::FORBIDDEN,
            1003,
            "institution cannot cast representative vote",
        );
    }
    // 链上写(PasskeyColdSign 档):会话 + passkey + 钱包冷签,三者缺一不可。 / On-chain writing (PasskeyColdSign file): session + passkey + wallet cold signature, one of the three is indispensable.
    let passkey = match onchina::authentication::passkey::require_passkey_assertion(
        &state,
        &headers,
        ctx.account_id.as_str(),
    ) {
        Ok(proof) => proof,
        Err(resp) => return resp,
    };
    match action::prepare_representative_vote_sign(
        &state,
        input.proposal_id,
        input.voter_role_code.as_str(),
        input.approve,
        ctx.account_id.as_str(),
        ctx.institution_cid_number.as_str(),
        &passkey,
    )
    .await
    {
        Ok(output) => Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: output,
        })
        .into_response(),
        Err(resp) => resp,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "../tests/proposals_handler_scope_tests.rs"]
mod scope_tests;
