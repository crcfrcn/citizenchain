//! 按管理员查询条件返回公权机构目录。 / Return to the directory of public authorities according to the administrator's query conditions.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};

use crate::*;
use onchina::authentication::login::require_admin_any;
use onchina::authorization::get_visible_scope;
use onchina::codes::china::{city_code_by_name, province_code_by_name, town_code_by_name};
use onchina::institutions::InstitutionListRow;
use onchina::response::ApiResponse;

// 注册局原辖区查询参数。 / Query parameters of the original jurisdiction of the registry.

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ListOfficialInstitutionQuery {
    pub province_name: Option<String>,
    pub city_name: Option<String>,
    pub town_name: Option<String>,
    pub q: Option<String>,
    /// 机构码精确过滤(单源,如市注册局=CREG);空=不过滤。 / Accurate filtering of institutional code (single source, such as city registry = CREG); empty = no filtering.
    pub institution_code: Option<String>,
    pub cursor: Option<String>,
    pub page_size: Option<usize>,
}

/// GET /api/institutions/gov
///
/// 公权机构列表来自链上投影缓存,进入市详情时直接展示。 / The list of public authorities comes from the on-chain projection cache and is displayed directly when entering the market details.
/// `q` 只作为已展示列表的过滤条件,不能再作为是否返回数据的前提。 / `q` is only used as a filter for the displayed list, and can no longer be used as a prerequisite for whether to return the data.
pub(crate) async fn list_official_institutions(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<ListOfficialInstitutionQuery>,
) -> impl IntoResponse {
    if query.institution_code.is_none() && query.town_name.is_none() {
        return super::super::registration::list_institutions_inner(
            state,
            headers,
            super::super::registration::ListInstitutionQuery {
                category: Some("GOV_INSTITUTION".into()),
                private_type: None,
                province_name: query.province_name,
                city_name: query.city_name,
                q: query.q,
                cursor: query.cursor,
                page_size: query.page_size,
            },
            false,
        ).await.into_response();
    }
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Err(resp) = onchina::authorization::rules::ensure_registry_admin(&ctx) {
        return resp;
    }
    let scope = get_visible_scope(&ctx);
    let empty_page = || PageResult::<InstitutionListRow> {
        items: Vec::new(),
        page_size: query.page_size.unwrap_or(300).clamp(1, 300),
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
    if let (Some(locked), Some(requested)) = (&scope.locked_town_name, &query.town_name) {
        if locked != requested {
            return Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: empty_page(),
            })
            .into_response();
        }
    }
    let Some(province) = scope
        .locked_province_name
        .clone()
        .or_else(|| query.province_name.clone())
    else {
        return api_error(StatusCode::FORBIDDEN, 1003, "province scope required");
    };
    let city = scope
        .locked_city_name
        .clone()
        .or_else(|| query.city_name.clone());
    let town = scope
        .locked_town_name
        .clone()
        .or_else(|| query.town_name.clone());
    let Some(province_code) = province_code_by_name(&province) else {
        return api_error(StatusCode::BAD_REQUEST, 1001, "unknown province");
    };
    let city_code = match city.as_deref() {
        Some(city_name) => match city_code_by_name(&province, city_name) {
            Some(code) => Some(code),
            None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city"),
        },
        None => None,
    };
    // 镇级管理员只见本镇公权机构;镇维度要求省+市齐备(china.sqlite 真源校验)。 / The township-level administrator only sees the public authority of the town; the town dimension requires the province + city to be complete (china.sqlite true source verification).
    let town_code = match (city.as_deref(), town.as_deref()) {
        (Some(city_name), Some(town_name)) => {
            match town_code_by_name(&province, city_name, town_name) {
                Some(code) => Some(code),
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown town"),
            }
        }
        _ => None,
    };
    let page_size = query.page_size.unwrap_or(300).clamp(1, 300);
    let offset = match query
        .cursor
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(raw) => match raw.parse::<usize>() {
            Ok(v) => v,
            Err(_) => return api_error(StatusCode::BAD_REQUEST, 1001, "invalid page cursor"),
        },
        None => 0,
    };

    super::service::list_official(
        &state,
        &query,
        province_code,
        city_code,
        town_code,
        offset,
        page_size,
    ).into_response()
}
