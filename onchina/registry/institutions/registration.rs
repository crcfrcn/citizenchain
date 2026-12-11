//! 注册局直接登记和机构目录查询。 / Direct institution registration and directory queries.

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};

use crate::citizens::chain_identity::{IdentityOperations, ensure_record_in_admin_scope};
use crate::*;
use entitybase::institution_name::{Field as NameField, Scope as NameScope};
use onchina::authentication::login::{AdminAuthContext, require_admin_any};
use onchina::authorization::get_visible_scope;
use onchina::chain_runtime::InstitutionNameConflicts;
use onchina::codes::china::{city_code_by_name, province_code_by_name};
use onchina::institutions::{CreateInstitutionInput, InstitutionListFilter, InstitutionListRow};
use primitives::cid::{code, number};

pub(crate) async fn create_institution(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateInstitutionInput>,
) -> impl IntoResponse {
    create_institution_inner(state, headers, input, false).await
}

pub(crate) async fn create_private_institution(
    state: AppState,
    headers: HeaderMap,
    input: CreateInstitutionInput,
) -> Response {
    create_institution_inner(state, headers, input, true).await
}

pub(crate) const PURPOSE: &str = "registry_create_institution";
const REGISTER_CALL: u8 = 12;

async fn create_institution_inner(
    state: AppState,
    headers: HeaderMap,
    input: CreateInstitutionInput,
    allow_private: bool,
) -> Response {
    match prepare_registration(&state, &headers, input, allow_private).await {
        Ok(data) => Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data,
        })
        .into_response(),
        Err(response) => response,
    }
}

fn registration_error(message: &str) -> Response {
    api_error(StatusCode::BAD_REQUEST, 1001, message)
}

async fn require_registration_permission(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<AdminAuthContext, Response> {
    use entitybase::business_action::{
        ACTION_REGISTER_INSTITUTION, MODULE_INSTITUTION_REGISTRATION,
    };
    let ctx = require_admin_any(state, headers)?;
    onchina::authorization::rules::ensure_registry_admin(&ctx)?;
    onchina::authentication::login::validate_selected_permission(
        state,
        &ctx,
        Some(MODULE_INSTITUTION_REGISTRATION),
        Some(ACTION_REGISTER_INSTITUTION),
    )
    .await?;
    Ok(ctx)
}

fn registration_kind(
    institution: &str,
    parent: Option<&str>,
) -> Result<(code::InstitutionCode, bool), Response> {
    let institution = code::institution_code_from_str(institution.trim())
        .filter(code::is_institution_code)
        .ok_or_else(|| registration_error("机构类型无效"))?;
    let is_private = if let Some(parent) = parent {
        if institution != code::UNIN {
            return Err(registration_error("该机构类型不接受所属法人"));
        }
        let parent_code = number::parse_cid_number_parts(parent)
            .map_err(|_| registration_error("所属法人 CID 无效"))?
            .institution;
        let private = code::is_private_legal_code(&parent_code);
        if !private && !code::is_public_legal_code(&parent_code) {
            return Err(registration_error("所属法人类型无效"));
        }
        private
    } else {
        if institution == code::UNIN {
            return Err(registration_error("请选择所属法人"));
        }
        code::is_private_legal_code(&institution) || matches!(&institution, b"SFGT" | b"SFGP")
    };
    Ok((institution, is_private))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RegistrationPersonQuery {
    cid_number: String,
    institution: String,
    province_name: String,
    city_name: String,
    town_name: Option<String>,
    parent_cid_number: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationPerson {
    cid_number: String,
    family_name: Option<String>,
    given_name: Option<String>,
}

fn chain_read_error(error: String) -> Response {
    tracing::warn!(%error, "institution registration chain read failed");
    api_error(StatusCode::BAD_GATEWAY, 5002, "暂时无法核对链上登记资料")
}

fn name_from_bytes(bytes: &[u8]) -> Option<String> {
    core::str::from_utf8(bytes)
        .ok()
        .map(str::trim)
        .filter(|name| entitybase::valid_legal_representative_name(name.as_bytes()))
        .map(str::to_owned)
}

async fn read_registration_person(
    state: &AppState,
    ctx: &AdminAuthContext,
    cid: &str,
    is_private: bool,
    block_hash: Option<[u8; 32]>,
) -> Result<RegistrationPerson, Response> {
    let parts = number::parse_cid_number_parts(cid)
        .map_err(|_| registration_error("请输入完整的人员身份CID号"))?;
    if parts.institution != *b"CTZN" && !(is_private && parts.institution == *b"NATP") {
        return Err(registration_error(if is_private {
            "请输入公民或居民身份CID号"
        } else {
            "公权任职必须使用公民身份CID号"
        }));
    }
    let identity = onchina::chain_identity::read_citizen_identity_at(cid, block_hash)
        .await
        .map_err(chain_read_error)?;
    if identity.active_binding().is_none() {
        return Err(registration_error("该CID不存在、已失效或未绑定钱包"));
    }
    let (mut family_name, mut given_name) =
        identity
            .candidate
            .as_ref()
            .map_or((None, None), |candidate| {
                (
                    name_from_bytes(&candidate.family_name),
                    name_from_bytes(&candidate.given_name),
                )
            });
    if !is_private {
        if identity.candidate.is_none()
            || !identity
                .voting
                .as_ref()
                .is_some_and(|v| v.citizen_status == 0)
        {
            return Err(registration_error("该CID尚未登记有效的链上竞选身份"));
        }
        if family_name.is_none() || given_name.is_none() {
            return Err(registration_error("该CID的链上竞选身份姓名不完整"));
        }
    } else if family_name.is_none() || given_name.is_none() {
        let local = state.db.find_citizen_by_cid(cid).map_err(|error| {
            tracing::warn!(%error, "registration person name lookup failed");
            api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "人员档案查询失败")
        })?;
        if let Some(local) = local.filter(|record| {
            record.citizen_status == CitizenStatus::Normal
                && ensure_record_in_admin_scope(ctx, record).is_ok()
        })
        {
            family_name = family_name.or_else(|| name_from_bytes(local.family_name.as_bytes()));
            given_name = given_name.or_else(|| name_from_bytes(local.given_name.as_bytes()));
        }
    }
    Ok(RegistrationPerson {
        cid_number: cid.to_owned(),
        family_name,
        given_name,
    })
}

pub(crate) async fn registration_person(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<RegistrationPersonQuery>,
) -> Response {
    let result = async {
        let ctx = require_registration_permission(&state, &headers).await?;
        let province = query.province_name.trim();
        let city = query.city_name.trim();
        precheck_institution_create_scope(
            &ctx,
            &serde_json::json!({
                "provinceName": province, "cityName": city, "townName": query.town_name,
            }),
        )
        .map_err(|_| api_error(StatusCode::FORBIDDEN, 1003, "机构所在地不在当前岗位辖区"))?;
        city_code_by_name(province, city).ok_or_else(|| registration_error("所在市无效"))?;
        let parent = query
            .parent_cid_number
            .as_deref()
            .map(str::trim)
            .filter(|cid| !cid.is_empty());
        let (code, is_private) = registration_kind(&query.institution, parent)?;
        let code_text =
            code::institution_code_text(&code).ok_or_else(|| registration_error("机构类型无效"))?;
        let target = onchina::codes::generator::generate_cid_number(
            onchina::codes::generator::GenerateCidInput {
                seed: "registration-person-lookup",
                p1: if is_private { "1" } else { "0" },
                province_name: province,
                city_name: city,
                institution: code_text,
            },
        )
        .map_err(registration_error)?;
        if !primitives::institution_constraints::registry_role_in_scope(
            ctx.institution_cid_number.as_bytes(),
            ctx.role_code.as_bytes(),
            target.as_bytes(),
            code,
        ) || parent.is_some_and(|cid| {
            !primitives::institution_constraints::institution_parent_covers(
                cid.as_bytes(),
                target.as_bytes(),
            )
        }) {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "当前岗位不能登记该机构",
            ));
        }
        read_registration_person(&state, &ctx, query.cid_number.trim(), is_private, None).await
    }
    .await;
    match result {
        Ok(data) => Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data,
        })
        .into_response(),
        Err(response) => response,
    }
}

#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum CheckNameField {
    #[default]
    FullName,
    FullNameZh,
    FullNameEn,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RegistrationNameQuery {
    full_name: String,
    subject_property: Option<String>,
    city_name: Option<String>,
    #[serde(default)]
    field: CheckNameField,
}

fn name_label(field: NameField) -> &'static str {
    match field {
        NameField::Full => "机构全称",
        NameField::Chinese => "中文全称",
        NameField::English => "英文全称",
    }
}

pub(crate) async fn check_registration_name(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<RegistrationNameQuery>,
) -> Response {
    let result = async {
        let ctx = require_registration_permission(&state, &headers).await?;
        let name = query.full_name.trim();
        let field = match query.field {
            CheckNameField::FullName => NameField::Full,
            CheckNameField::FullNameZh => NameField::Chinese,
            CheckNameField::FullNameEn => NameField::English,
        };
        if !entitybase::valid_legal_representative_name(name.as_bytes()) {
            return Err(registration_error("请输入有效的机构名称"));
        }
        let scope = match query.subject_property.as_deref().map(str::trim) {
            Some("G") => {
                let visible = get_visible_scope(&ctx);
                let province = visible
                    .locked_province_name
                    .as_deref()
                    .ok_or_else(|| registration_error("缺少登记省份"))?;
                let city = query
                    .city_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| registration_error("请先选择所在市"))?;
                if !visible.includes_city(city) {
                    return Err(api_error(
                        StatusCode::FORBIDDEN,
                        1003,
                        "机构所在地不在当前岗位辖区",
                    ));
                }
                let province_code = onchina::codes::china::province_code_by_name(province)
                    .and_then(|value| value.as_bytes().try_into().ok())
                    .ok_or_else(|| registration_error("所在省无效"))?;
                let city_code = city_code_by_name(province, city)
                    .and_then(|value| value.as_bytes().try_into().ok())
                    .ok_or_else(|| registration_error("所在市无效"))?;
                NameScope::City(province_code, city_code)
            }
            Some("S" | "F") | None => NameScope::Nationwide,
            _ => return Err(registration_error("机构主体属性无效")),
        };
        let (entries, available) = super::directory::lookup(name);
        let conflicts =
            onchina::chain_runtime::institution_name_conflicts_at(&[(field, name)], scope, None)
                .await
                .map_err(chain_read_error)?;
        if let InstitutionNameConflicts::Checked(fields) = conflicts {
            return Ok(fields.contains(&field));
        }
        let entries = if available {
            entries
        } else {
            onchina::chain_runtime::read_institution_directory()
                .await
                .map_err(chain_read_error)?
        };
        Ok(super::directory::name_exists(&entries, field, name, scope))
    }
    .await;
    match result {
        Ok(exists) => Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data: serde_json::json!({ "exists": exists }),
        })
        .into_response(),
        Err(response) => response,
    }
}

async fn prepare_registration(
    state: &AppState,
    headers: &HeaderMap,
    input: CreateInstitutionInput,
    allow_private: bool,
) -> Result<serde_json::Value, Response> {
    use codec::Encode;
    use onchina::authentication::passkey;
    use onchina::codes::generator::{GenerateCidInput, generate_cid_number};
    use onchina::institutions::{
        InstitutionChainSignRequest, build_chain_sign_output, chain_action_code,
    };
    let ctx = require_registration_permission(state, headers).await?;
    let scope = get_visible_scope(&ctx);
    let province = scope
        .locked_province_name
        .as_deref()
        .ok_or_else(|| registration_error("缺少登记省份"))?;
    let city = input.city_name.trim();
    precheck_institution_create_scope(
        &ctx,
        &serde_json::json!({
            "provinceName": input.province_name,
            "cityName": city,
            "townName": input.town_name,
        }),
    )
    .map_err(|_| api_error(StatusCode::FORBIDDEN, 1003, "机构所在地不在当前岗位辖区"))?;
    city_code_by_name(province, city).ok_or_else(|| registration_error("所在市无效"))?;

    let parent = input
        .parent_cid_number
        .as_deref()
        .map(str::trim)
        .filter(|cid| !cid.is_empty());
    let (code, is_private) = registration_kind(&input.institution, parent)?;
    let code_text =
        code::institution_code_text(&code).ok_or_else(|| registration_error("机构类型无效"))?;
    let subject_property = onchina::institutions::Institution::subject_property_for_code(code_text)
        .map_err(|_| registration_error("机构主体属性无效"))?;
    if input.subject_property.trim() != subject_property {
        return Err(registration_error("机构主体属性与机构类型不一致"));
    }
    if allow_private != input.private_type.is_some()
        || (allow_private && !is_private)
        || (!allow_private
            && is_private
            && !code::is_education_institution_code(&code)
            && code != code::UNIN)
    {
        return Err(registration_error("机构类型与登记入口不一致"));
    }

    let names = [
        input.full_name.as_deref(),
        input.short_name.as_deref(),
        input.full_name_zh.as_deref(),
        input.short_name_zh.as_deref(),
        input.full_name_en.as_deref(),
        input.short_name_en.as_deref(),
    ]
    .map(|name| name.unwrap_or_default().trim().as_bytes().to_vec());
    let person_cid = input.representative_person_cid.trim();
    if names
        .iter()
        .any(|name| !entitybase::valid_legal_representative_name(name))
    {
        return Err(registration_error("请填写完整的机构全称、简称和中英文名称"));
    }
    let full_name = input.full_name.as_deref().unwrap_or_default().trim();
    let seed = format!("{province}/{city}/{code_text}/{full_name}");
    let inherited_profit = parent
        .and_then(|parent| number::parse_cid_number_parts(parent).ok())
        .map(|parts| if parts.profit { "1" } else { "0" });
    let cid = generate_cid_number(GenerateCidInput {
        seed: &seed,
        p1: inherited_profit.or(input.p1.as_deref()).unwrap_or("0"),
        province_name: province,
        city_name: city,
        institution: code_text,
    })
    .map_err(registration_error)?;
    if parent.is_some_and(|parent| {
        !primitives::institution_constraints::institution_parent_covers(
            parent.as_bytes(),
            cid.as_bytes(),
        )
    }) {
        return Err(registration_error("机构所在地不符合所属法人的地域范围"));
    }
    if !primitives::institution_constraints::registry_role_in_scope(
        ctx.institution_cid_number.as_bytes(),
        ctx.role_code.as_bytes(),
        cid.as_bytes(),
        code,
    ) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "当前岗位不能登记该机构",
        ));
    }
    let ordinary = entitybase::business_action::is_ordinary_institution(code, cid.as_bytes());
    let members = input
        .governance_members
        .iter()
        .map(|value| value.trim())
        .collect::<Vec<_>>();
    if ordinary
        && (members.len() != 2
            || members[0] == members[1]
            || members
                .iter()
                .any(|member| number::parse_cid_number_parts(member).is_err()))
    {
        return Err(registration_error("请填写两名不同的初始治理人员身份CID号"));
    }
    let passkey = passkey::require_passkey_assertion(state, headers, &ctx.account_id)?;
    let block_hash = onchina::chain_runtime::finalized_block_hash()
        .await
        .map_err(chain_read_error)?;
    let person =
        read_registration_person(state, &ctx, person_cid, is_private, Some(block_hash)).await?;
    let family_name = person
        .family_name
        .or_else(|| is_private.then(|| input.representative_family_name.trim().to_owned()))
        .unwrap_or_default()
        .into_bytes();
    let given_name = person
        .given_name
        .or_else(|| is_private.then(|| input.representative_given_name.trim().to_owned()))
        .unwrap_or_default()
        .into_bytes();
    if !entitybase::valid_legal_representative_name(&family_name)
        || !entitybase::valid_legal_representative_name(&given_name)
    {
        return Err(registration_error("法定代表人的姓和名必须完整"));
    }
    if ordinary {
        tokio::try_join!(
            read_registration_person(state, &ctx, members[0], is_private, Some(block_hash)),
            read_registration_person(state, &ctx, members[1], is_private, Some(block_hash)),
        )?;
    }
    let scope = NameScope::for_cid(cid.as_bytes()).map_err(registration_error)?;
    let full_names = [
        (NameField::Full, full_name),
        (
            NameField::Chinese,
            input.full_name_zh.as_deref().unwrap_or_default().trim(),
        ),
        (
            NameField::English,
            input.full_name_en.as_deref().unwrap_or_default().trim(),
        ),
    ];
    let conflict = match onchina::chain_runtime::institution_name_conflicts_at(
        &full_names,
        scope,
        Some(block_hash),
    )
    .await
    .map_err(chain_read_error)?
    {
        InstitutionNameConflicts::Checked(fields) => fields.first().copied(),
        InstitutionNameConflicts::Building => {
            return Err(api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                1004,
                "链上机构名称索引正在初始化，请稍后登记",
            ));
        }
        InstitutionNameConflicts::Legacy => {
            let directory = onchina::chain_runtime::read_institution_names_at(block_hash)
                .await
                .map_err(chain_read_error)?;
            full_names
                .into_iter()
                .find(|(field, name)| {
                    super::directory::name_exists(&directory, *field, name, scope)
                })
                .map(|(field, _)| field)
        }
    };
    if let Some(field) = conflict {
        return Err(api_error(
            StatusCode::CONFLICT,
            1007,
            &format!("{}已被使用", name_label(field)),
        ));
    }
    let town = input
        .town_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| {
            onchina::codes::china::town_code_by_name(province, city, name)
                .ok_or_else(|| registration_error("所在镇无效"))
        })
        .transpose()?
        .unwrap_or_default();
    if (code::admin_level(&code) == Some(code::AdminLevel::Town)) == town.is_empty() {
        return Err(registration_error(
            "镇级机构必须选择所在镇，其他机构无需填写镇",
        ));
    }
    let registration = entitybase::institution_governance::NewInstitutionRegistration {
        names,
        town_code: town.as_bytes().to_vec(),
        parent_cid: parent.map(|value| value.as_bytes().to_vec()),
        representative: entitybase::LegalRepresentative {
            family_name,
            given_name,
            person_cid: person_cid.as_bytes().to_vec(),
        },
        governance_members: if ordinary {
            members
                .iter()
                .map(|member| member.as_bytes().to_vec())
                .collect()
        } else {
            Vec::new()
        },
    };
    let pallet = if is_private { 31 } else { 30 };
    let available = onchina::chain_runtime::institution_registration_available(pallet)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "registration runtime metadata unavailable");
            api_error(StatusCode::BAD_GATEWAY, 5002, "链上登记能力查询失败")
        })?;
    if !available {
        return Err(api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            1004,
            "当前链上版本尚未启用机构登记",
        ));
    }
    let mut call_data = vec![pallet, REGISTER_CALL];
    call_data.extend(
        (
            cid.as_bytes(),
            &registration,
            ctx.institution_cid_number.as_bytes(),
            ctx.role_code.as_bytes(),
        )
            .encode(),
    );
    let context = serde_json::json!({
        "cid_number": cid, "private_type": input.private_type,
        "actor_cid_number": ctx.institution_cid_number,
        "education_type": input.education_type, "partnership_kind": input.partnership_kind,
        "parent_cid": parent,
    });
    let signed = build_chain_sign_output(
        state,
        InstitutionChainSignRequest {
            account_id: &ctx.account_id,
            cid_number: &cid,
            purpose: PURPOSE,
            call_data,
            chain_action: chain_action_code(pallet, REGISTER_CALL),
            context,
        },
        &passkey,
    )
    .await?;
    Ok(serde_json::json!({
        "requestId": signed.request_id, "cidNumber": cid, "fullName": full_name,
        "institutionCreateSignRequest": signed.sign_request,
        "category": if is_private { "PRIVATE_INSTITUTION" } else { "GOV_INSTITUTION" },
    }))
}

pub(crate) async fn commit_registration(
    db: &Db,
    session: &onchina::transactions::session::ChainSignSession,
    lease: &onchina::transactions::session::SessionLease,
    finalized: &onchina::chain_submit::FinalizedChainSubmit,
) -> Result<Option<serde_json::Value>, Response> {
    async fn resolve(
        session: &onchina::transactions::session::ChainSignSession,
        hash: [u8; 32],
    ) -> Result<
        (
            onchina::institutions::Institution,
            String,
            Vec<onchina::chain_runtime::OnChainInstitutionAccount>,
        ),
        String,
    > {
        let cid = session.context["cid_number"]
            .as_str()
            .ok_or("registration CID missing")?;
        let actor = session.context["origin_institution_cid"]
            .as_str()
            .ok_or("registration actor missing")?;
        let actual = onchina::chain_runtime::institution_registrar_at(cid, Some(hash)).await?;
        if actual.as_deref() != Some(actor) {
            return Err("finalized institution registrar mismatch".into());
        }
        let info = onchina::chain_runtime::institution_lookup_at(cid, Some(hash))
            .await?
            .ok_or("finalized institution record missing")?;
        let accounts = onchina::chain_runtime::read_finalized_registration_accounts(
            cid,
            &info.institution_code,
            hash,
        )
        .await?;
        let mut chain = onchina::institutions::chain_institution_from_lookup(cid, info)?;
        chain.is_private = session.call_data.first() == Some(&31);
        let scope = onchina::institutions::NodeScope {
            province_code: chain.province_code.clone(),
            city_code: chain.city_code.clone(),
        };
        let mut row = onchina::institutions::merge_institution_record(
            &chain,
            None,
            &scope,
            chrono::Utc::now(),
        )
        .ok_or("finalized institution projection invalid")?;
        row.education_type = session.context["education_type"]
            .as_str()
            .map(str::to_owned);
        row.private_type = session.context["private_type"]
            .as_str()
            .map(str::to_owned)
            .or(row.private_type);
        row.partnership_kind = session.context["partnership_kind"]
            .as_str()
            .map(str::to_owned);
        row.parent_cid_number = session.context["parent_cid"].as_str().map(str::to_owned);
        row.creator_account_id = Some(session.account_id.clone());
        Ok((row, actor.to_owned(), accounts))
    }
    let result = async {
        let (row, registrar, accounts) = resolve(session, finalized.block_hash).await?;
        onchina::transactions::handler::commit_projection(
            db,
            session,
            lease,
            &finalized.tx_hash,
            move |tx| {
                onchina::database::Db::persist_registered_institution(
                    tx, &row, &registrar, &accounts,
                )?;
                Ok(None)
            },
        )
    }
    .await;
    result.map_err(|error| {
        tracing::warn!(%error, "finalized institution registration projection failed");
        api_error(
            StatusCode::BAD_GATEWAY,
            5002,
            "已确认的机构档案暂未写入，可恢复写入",
        )
    })
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ListInstitutionQuery {
    pub category: Option<String>,
    pub private_type: Option<String>,
    pub province_name: Option<String>,
    pub city_name: Option<String>,
    pub q: Option<String>,
    pub cursor: Option<String>,
    pub page_size: Option<usize>,
}

pub(crate) async fn list_institutions(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<ListInstitutionQuery>,
) -> impl IntoResponse {
    list_institutions_inner(state, headers, query, false).await
}

pub(crate) async fn list_private_institutions(
    state: AppState,
    headers: HeaderMap,
    query: ListInstitutionQuery,
) -> Response {
    list_institutions_inner(state, headers, query, true).await
}

pub(crate) async fn list_institutions_inner(
    state: AppState,
    headers: HeaderMap,
    query: ListInstitutionQuery,
    allow_private: bool,
) -> Response {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Err(resp) = onchina::authorization::rules::ensure_registry_admin(&ctx) {
        return resp;
    }
    let scope = get_visible_scope(&ctx);
    let filter = match query.category.as_deref() {
        Some("PRIVATE_INSTITUTION") => {
            if !allow_private {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "私权机构必须使用 /api/private/<type> 查询",
                );
            }
            InstitutionListFilter::Private
        }
        Some("GOV_INSTITUTION") => InstitutionListFilter::Gov,
        Some("EDUCATION_FORM") => InstitutionListFilter::Education,
        _ => {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "institution category is required",
            );
        }
    };
    let page_size = query.page_size.unwrap_or(50).clamp(1, 100);
    let empty_page = || PageResult::<InstitutionListRow> {
        items: Vec::new(),
        page_size,
        next_cursor: None,
        has_more: false,
        manifest_version: None,
        catalog_status: None,
    };
    if let (Some(locked), Some(requested)) = (&scope.locked_province_name, &query.province_name) {
        if locked != requested {
            return Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: empty_page(),
            })
            .into_response();
        }
    }
    if let (Some(locked), Some(requested)) = (&scope.locked_city_name, &query.city_name) {
        if locked != requested {
            return Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: empty_page(),
            })
            .into_response();
        }
    }
    let Some(province_name) = scope
        .locked_province_name
        .as_deref()
        .or(query.province_name.as_deref())
    else {
        return api_error(StatusCode::FORBIDDEN, 1003, "province scope required");
    };
    let Some(province_code) = province_code_by_name(province_name) else {
        return api_error(StatusCode::BAD_REQUEST, 1001, "unknown province");
    };
    let city_code = match scope
        .locked_city_name
        .as_deref()
        .or(query.city_name.as_deref())
    {
        Some(city_name) => match city_code_by_name(province_name, city_name) {
            Some(code) => Some(code),
            None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city"),
        },
        None => None,
    };
    let page = match state.db.list_institutions_exact(
        filter,
        query.private_type.as_deref(),
        province_code,
        city_code,
        query.q.as_deref().unwrap_or(""),
        query.cursor.as_deref(),
        page_size,
    ) {
        Ok(v) => v,
        Err(e) if e == "invalid page cursor" => {
            return api_error(StatusCode::BAD_REQUEST, 1001, "invalid page cursor");
        }
        Err(err) => {
            let message = format!("institution query failed: {err}");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
        }
    };
    let keyword = query.q.as_deref().unwrap_or_default().trim();
    let mut items = Vec::with_capacity(page.items.len());
    for item in &page.items {
        let Ok(mut value) = serde_json::to_value(item) else {
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "机构列表编码失败");
        };
        if item
            .registrar_cid_number
            .as_deref()
            .is_some_and(|registrar| registrar != ctx.institution_cid_number)
        {
            continue;
        }
        value["registrarName"] = serde_json::json!(
            item.registrar_cid_number
                .as_deref()
                .map(super::directory::registrar_name)
        );
        if let Some(entry) = super::directory::entry(&item.cid_number) {
            if entry
                .registrar
                .as_deref()
                .is_some_and(|registrar| registrar != ctx.institution_cid_number)
            {
                continue;
            }
            super::directory::enrich(&mut value, &entry);
        }
        value["hasLocalRecord"] = true.into();
        value["canManageRegistration"] = (value["registrarCidNumber"].as_str()
            == Some(ctx.institution_cid_number.as_str()))
        .into();
        items.push(value);
    }
    let mut chain_available = super::directory::available();
    if !keyword.is_empty() {
        let (matches, available) = if onchina::codes::validate_cid_number_format(keyword).is_ok() {
            match onchina::chain_runtime::read_institution_directory_entry(keyword).await {
                Ok(entry) => (entry.into_iter().collect(), true),
                Err(error) => {
                    tracing::warn!(%error, "exact institution CID lookup failed");
                    (super::directory::lookup(keyword).0, false)
                }
            }
        } else {
            super::directory::lookup(keyword)
        };
        chain_available = available;
        for entry in matches.into_iter().filter(|entry| {
            query
                .cursor
                .as_deref()
                .is_none_or(|cursor| entry.cid.as_str() > cursor)
        }) {
            if let Some(item) = items
                .iter_mut()
                .find(|item| item["cidNumber"].as_str() == Some(&entry.cid))
            {
                if entry
                    .registrar
                    .as_deref()
                    .is_some_and(|registrar| registrar != ctx.institution_cid_number)
                {
                    if let Some(public) =
                        public_search_row(&entry, filter, query.private_type.as_deref())
                    {
                        *item = public;
                    }
                } else {
                    super::directory::enrich(item, &entry);
                    item["canManageRegistration"] = (entry.registrar.as_deref()
                        == Some(ctx.institution_cid_number.as_str()))
                    .into();
                }
            } else if let Some(item) =
                public_search_row(&entry, filter, query.private_type.as_deref())
            {
                items.push(item);
            }
        }
    }
    let (has_more, next_cursor) = if keyword.is_empty() {
        (page.has_more, page.next_cursor)
    } else {
        items.sort_by(|left, right| left["cidNumber"].as_str().cmp(&right["cidNumber"].as_str()));
        let has_more = page.has_more || items.len() > page_size;
        items.truncate(page_size);
        let next_cursor = if has_more {
            items
                .last()
                .and_then(|row| row["cidNumber"].as_str())
                .map(str::to_owned)
        } else {
            None
        };
        (has_more, next_cursor)
    };
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: serde_json::json!({
            "items": items,
            "page_size": page.page_size,
            "next_cursor": next_cursor,
            "has_more": has_more,
            "chain_unavailable": !chain_available,
        }),
    })
    .into_response()
}

fn public_search_row(
    entry: &onchina::chain_runtime::InstitutionDirectoryEntry,
    filter: InstitutionListFilter,
    private_type: Option<&str>,
) -> Option<serde_json::Value> {
    let code = primitives::cid::code::institution_code_from_str(&entry.code)?;
    let education = primitives::cid::code::is_education_institution_code(&code)
        || matches!(entry.code.as_str(), "NED" | "CEDU");
    let subtype = onchina::institutions::private_type_code_from_institution_code(&entry.code);
    let category = match filter {
        InstitutionListFilter::Education if education => "EDUCATION_FORM",
        InstitutionListFilter::Gov if !entry.is_private && !education && entry.code != "CREG" => {
            "GOV_INSTITUTION"
        }
        InstitutionListFilter::Private
            if entry.is_private && !education && private_type == subtype =>
        {
            "PRIVATE_INSTITUTION"
        }
        _ => return None,
    };
    let (province, city) = primitives::cid::number::cid_scope_codes(entry.cid.as_bytes()).ok()?;
    let (province_name, city_name, _) = onchina::codes::china::area_display_names(
        std::str::from_utf8(&province).ok()?,
        Some(std::str::from_utf8(&city).ok()?),
        None,
    );
    let mut item = serde_json::json!({
        "cidNumber": entry.cid,
        "institutionCode": entry.code,
        "category": category,
        "status": "ACTIVE",
        "subjectProperty": onchina::institutions::Institution::subject_property_for_code(&entry.code).ok()?,
        "provinceName": province_name,
        "cityName": city_name,
        "privateType": subtype,
        "hasLocalRecord": false,
    });
    super::directory::enrich(&mut item, entry);
    Some(item)
}

/// 注册局既有创建范围预检；保留原有字段校验与错误返回。 / The registry has pre-checking the existing creation scope; retain the original field verification and error return.
pub(crate) fn precheck_institution_create_scope(
    ctx: &AdminAuthContext,
    payload: &serde_json::Value,
) -> Result<(), String> {
    let scope = onchina::authorization::rules::get_visible_scope(ctx);
    check_locked_field(
        scope.locked_province_name.as_deref(),
        payload.get("provinceName").and_then(|v| v.as_str()),
        "province",
    )?;
    check_locked_field(
        scope.locked_city_name.as_deref(),
        payload.get("cityName").and_then(|v| v.as_str()),
        "city",
    )?;
    check_locked_field(
        scope.locked_town_name.as_deref(),
        payload.get("townName").and_then(|v| v.as_str()),
        "town",
    )?;
    if payload.get("admins").is_some() {
        return Err("http:bad_request:机构创建不接收管理员钱包名单".into());
    }
    Ok(())
}

fn check_locked_field(
    locked: Option<&str>,
    requested: Option<&str>,
    field: &str,
) -> Result<(), String> {
    if let (Some(locked), Some(requested)) =
        (locked, requested.map(str::trim).filter(|v| !v.is_empty()))
    {
        if requested != locked {
            return Err(format!("http:forbidden:{field} out of current admin scope"));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/institutions_registration_naming_tests.rs"]
mod naming_tests;
