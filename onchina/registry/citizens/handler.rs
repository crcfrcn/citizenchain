//! 提供公民列表、公开身份及法定代表人查询并核对范围。 / Provide the list of citizens, public identity and legal representatives to inquire and check the scope.

#![allow(clippy::result_large_err)]

use crate::citizens::admin_entry::CitizenWrites;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};

use crate::*;

pub(crate) async fn admin_list_citizens(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CitizensQuery>,
) -> impl IntoResponse {
    let auth_ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let (province, city, town) = match citizen_query_scope(&auth_ctx) {
        Ok(scope) => scope,
        Err(response) => return response,
    };
    let cid = query.cid_number.as_deref().unwrap_or_default().trim();
    if !cid.is_empty()
        && (onchina::codes::validate_cid_number_format(cid).is_err()
            || !matches!(cid.split('-').nth(1).and_then(|part| part.get(..4)), Some("CTZN" | "NATP")))
    {
        return api_error(StatusCode::BAD_REQUEST, 1001, "请输入完整的身份CID号");
    }
    let size = query.page_size.or(query.limit).unwrap_or(50).clamp(1, 100);
    if query.offset.unwrap_or(0) > 0 || (!cid.is_empty() && query.cursor.is_some()) {
        return api_error(StatusCode::BAD_REQUEST, 1001, "invalid pagination");
    }

    let db = state.db.clone();
    let local_cid = cid.to_owned();
    let local = tokio::task::spawn_blocking(move || {
        db.list_citizens_page(
            &local_cid,
            province,
            city,
            town,
            query.cursor.as_deref(),
            if local_cid.is_empty() { size } else { 1 },
        )
    });
    let chain = async {
        if cid.is_empty() {
            return None;
        }
        Some(onchina::chain_identity::read_finalized_citizen_identity(cid).await)
    };
    let (chain, page) = tokio::join!(chain, local);
    let page = match page.map_err(|error| error.to_string()).and_then(|result| result) {
        Ok(page) => page,
        Err(error) if error == "invalid page cursor" => {
            return api_error(StatusCode::BAD_REQUEST, 1001, "invalid page cursor");
        }
        Err(error) => {
            tracing::warn!(%error, "admin_list_citizens failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "citizen query failed");
        }
    };

    let mut lookup = None;
    let mut chain_unavailable = false;
    let mut registrars = std::collections::HashMap::new();
    match chain {
        Some(Ok(snapshot)) => {
            let registrar = match snapshot.registrar_cid_number.as_deref() {
                Some(bytes) if !bytes.is_empty() && bytes != b"SELF" => {
                    let registrar = String::from_utf8_lossy(bytes);
                    let name = match onchina::chain_identity::finalized_registrar_name(
                        &registrar, snapshot.finalized_block_hash,
                    ).await {
                        Ok(name) => name,
                        Err(error) => {
                            tracing::warn!(%error, "resolve citizen registrar name failed");
                            registrar.into_owned()
                        }
                    };
                    Some(name)
                }
                _ => None,
            };
            registrars.insert(cid.to_owned(), registrar);
            lookup = Some(serde_json::json!({
                "cidNumber": cid,
                "status": snapshot.cid_status.as_str(),
                "identityLevel": if snapshot.cid_status != onchina::chain_identity::FinalizedCidStatus::Active {
                    None
                } else if snapshot.candidate.is_some() {
                    Some("CANDIDATE")
                } else if snapshot.voting.is_some() {
                    Some("VOTING")
                } else {
                    None
                }
            }));
        }
        Some(Err(error)) => {
            tracing::warn!(%error, "read citizen CID failed");
            chain_unavailable = true;
        }
        None if !page.items.is_empty() => {
            let cids = page.items.iter().map(|row| row.cid_number.as_str()).collect::<Vec<_>>();
            match onchina::chain_identity::read_finalized_cid_registrars(&cids).await {
                Ok(names) => registrars = names,
                Err(error) => {
                    tracing::warn!(%error, "read citizen registrars failed");
                    chain_unavailable = true;
                }
            }
        }
        None => {}
    }

    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: serde_json::json!({
            "items": page.items,
            "pageSize": page.page_size,
            "nextCursor": page.next_cursor,
            "hasMore": page.has_more,
            "registrars": registrars,
            "chainLookup": lookup,
            "chainUnavailable": chain_unavailable,
        }),
    }).into_response()
}

type CitizenQueryScope = (Option<&'static str>, Option<&'static str>, Option<&'static str>);

fn citizen_query_scope(
    ctx: &onchina::authentication::login::AdminAuthContext,
) -> Result<CitizenQueryScope, axum::response::Response> {
    onchina::authorization::rules::ensure_registry_admin(ctx)?;
    let scope = onchina::authorization::get_visible_scope(ctx);
    if !scope.can_write {
        return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前登录无公民办理权限"));
    }
    if scope.nationwide {
        return Ok((None, None, None));
    }
    let invalid_scope = || api_error(StatusCode::FORBIDDEN, 1003, "当前岗位辖区无效");
    let province = scope.locked_province_name.as_deref().ok_or_else(invalid_scope)?;
    let province_code = onchina::codes::china::province_code_by_name(province)
        .ok_or_else(invalid_scope)?;
    let Some(city) = scope.locked_city_name.as_deref() else {
        return Ok((Some(province_code), None, None));
    };
    let city_code = onchina::codes::china::city_code_by_name(province, city)
        .ok_or_else(invalid_scope)?;
    let town_code = scope.locked_town_name.as_deref()
        .map(|town| onchina::codes::china::town_code_by_name(province, city, town)
            .ok_or_else(invalid_scope))
        .transpose()?;
    Ok((Some(province_code), Some(city_code), town_code))
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LegalRepresentativeCitizenQuery {
    pub q: Option<String>,
    pub page_size: Option<usize>,
    pub target_cid_number: Option<String>,
    pub province_name: Option<String>,
    pub city_name: Option<String>,
    pub institution: Option<String>,
    pub education_type: Option<String>,
    pub parent_cid_number: Option<String>,
}

fn legal_representative_scope_from_existing_target(
    state: &AppState,
    auth_ctx: &onchina::authentication::login::AdminAuthContext,
    target_cid_number: &str,
) -> Result<onchina::institutions::LegalRepresentativeCitizenScope, axum::response::Response> {
    let Some((target, _)) = (match state.db.get_institution_with_accounts(target_cid_number) {
        Ok(v) => v,
        Err(err) => {
            let message = format!("query institution failed: {err}");
            return Err(api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                5001,
                message.as_str(),
            ));
        }
    }) else {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            1004,
            "institution not found",
        ));
    };
    onchina::institutions::ensure_institution_visible_to_admin(&target, auth_ctx)?;

    let parent = match target.parent_cid_number.as_deref() {
        Some(parent_cid) if !parent_cid.trim().is_empty() => {
            match state.db.get_institution_with_accounts(parent_cid) {
                Ok(v) => v.map(|(parent, _)| parent),
                Err(err) => {
                    let message = format!("query parent institution failed: {err}");
                    return Err(api_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        5001,
                        message.as_str(),
                    ));
                }
            }
        }
        _ => None,
    };
    Ok(
        onchina::institutions::resolve_legal_representative_scope_for_institution(
            &target,
            parent.as_ref(),
        ),
    )
}

fn legal_representative_scope_from_create_context(
    state: &AppState,
    auth_ctx: &onchina::authentication::login::AdminAuthContext,
    query: &LegalRepresentativeCitizenQuery,
) -> Result<onchina::institutions::LegalRepresentativeCitizenScope, axum::response::Response> {
    let province_name = query
        .province_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "province_name is required"))?;
    let city_name = query
        .city_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "city_name is required"))?;
    let scope = onchina::authorization::get_visible_scope(auth_ctx);
    if !scope.includes_province(province_name) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "province_name out of current admin scope",
        ));
    }
    if !scope.includes_city(city_name) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "city_name out of current admin scope",
        ));
    }
    let institution = query
        .institution
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "institution is required"))?;
    let Some(province_code) = onchina::codes::china::province_code_by_name(province_name) else {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "unknown province_name",
        ));
    };
    let Some(city_code) = onchina::codes::china::city_code_by_name(province_name, city_name) else {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "unknown city_name",
        ));
    };

    let parent = match query.parent_cid_number.as_deref().map(str::trim) {
        Some(parent_cid) if !parent_cid.is_empty() => {
            let Some((parent, _)) = (match state.db.get_institution_with_accounts(parent_cid) {
                Ok(v) => v,
                Err(err) => {
                    let message = format!("query parent institution failed: {err}");
                    return Err(api_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        5001,
                        message.as_str(),
                    ));
                }
            }) else {
                return Err(api_error(StatusCode::NOT_FOUND, 1004, "所属法人机构不存在"));
            };
            if !onchina::institutions::can_attach_to_parent(parent.institution_code.as_str()) {
                return Err(api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    onchina::institutions::parent_subject_requirement_message(),
                ));
            }
            Some(parent)
        }
        _ if onchina::institutions::requires_parent(institution) => {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "请先选择所属法人"));
        }
        _ => None,
    };

    Ok(
        onchina::institutions::resolve_legal_representative_scope_for_codes(
            institution,
            query.education_type.as_deref().map(str::trim),
            province_code,
            city_code,
            parent.as_ref(),
        ),
    )
}

pub(crate) async fn admin_search_legal_representative_citizens(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LegalRepresentativeCitizenQuery>,
) -> impl IntoResponse {
    let auth_ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Err(resp) = onchina::authorization::rules::ensure_registry_admin(&auth_ctx) {
        return resp;
    }
    let q = query.q.as_deref().map(str::trim).unwrap_or("").to_string();
    if q.is_empty() {
        return Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: Vec::<String>::new(),
        })
        .into_response();
    }
    let legal_representative_scope = match query
        .target_cid_number
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(target_cid_number) => {
            match legal_representative_scope_from_existing_target(
                &state,
                &auth_ctx,
                target_cid_number,
            ) {
                Ok(v) => v,
                Err(resp) => return resp,
            }
        }
        None => match legal_representative_scope_from_create_context(&state, &auth_ctx, &query) {
            Ok(v) => v,
            Err(resp) => return resp,
        },
    };
    let page_size = query.page_size.unwrap_or(20).clamp(1, 50);
    let rows = match state.db.search_legal_representative_citizens_in_scope(
        &q,
        page_size,
        &legal_representative_scope,
    ) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "legal representative citizen search failed");
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "citizen query failed",
            );
        }
    };
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: rows,
    })
    .into_response()
}

pub(crate) async fn public_identity_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PublicIdentitySearchQuery>,
) -> impl IntoResponse {
    // 查询结果仅含公开信息（CID 码等），无需 token 认证。 / The query results only contain public information (CID code, etc.) and do not require token authentication.
    // 全局 rate limiter 已防滥用。 / Global rate limiter has prevented abuse.
    // 公开查询只返回公民档案已登记后的公开字段。 / Public query only returns the public field after the citizen file has been registered.
    let identity_code = query.identity_code.as_deref().map(str::trim).unwrap_or("");
    let account_id = query.account_id.as_deref().map(str::trim).unwrap_or("");
    if identity_code.is_empty() && account_id.is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "identity_code or account_id is required",
        );
    }
    if !account_id.is_empty() && onchina::crypto::pubkey::normalize_account_id(account_id).is_none()
    {
        return api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "account_id must be lowercase 0x plus 64 hexadecimal characters",
        );
    }

    let actor_ip = actor_ip_from_headers(&headers);
    let request_id = request_id_from_headers(&headers);
    let found = match state.db.with_client({
        let identity_code = identity_code.to_string();
        let account_id = account_id.to_string();
        move |conn| {
            let row = conn
                .query_opt(
                    "SELECT cid_number, account_id
                     FROM citizen
                     WHERE (
                            ($1::text <> '' AND cid_number = $1)
                            OR ($2::text <> '' AND account_id = $2)
                       )
                     ORDER BY created_at DESC
                     LIMIT 1",
                    &[&identity_code, &account_id],
                )
                .map_err(|e| format!("public citizen lookup failed: {e}"))?;
            Ok(row.map(|row| (row.get::<_, String>(0), row.get::<_, Option<String>>(1))))
        }
    }) {
        Ok(v) => v,
        Err(err) => {
            tracing::warn!(error = %err, "public_identity_search failed");
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "identity query failed",
            );
        }
    };
    let output = PublicIdentitySearchOutput {
        found: found.is_some(),
        identity_code: found.as_ref().map(|r| r.0.clone()),
        account_id: found.as_ref().and_then(|r| r.1.clone()),
    };
    onchina::audit_runtime::append_audit_log(
        &state,
        "PUBLIC_IDENTITY_SEARCH",
        "public",
        output.account_id.clone(),
        serde_json::json!({
            "found": output.found,
            "requestId": request_id.clone(),
            "actorIp": actor_ip.clone(),
        }),
    );
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: output,
    })
    .into_response()
}
