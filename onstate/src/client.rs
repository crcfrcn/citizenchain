//! 公民端公开查询、创世机构目录核对及最终块索引。


// 组织公民App匿名只读接口的薄处理层。 / Organize the thin processing layer of the anonymous read-only interface of CitizenApp.

pub(crate) mod public_institution {
    //! 从本地链投影查询公权机构目录并返回公开字段。 / Query the directory of public authority institutions from the local chain projection and return to the public field.

    use onpsql::db::SqlConnection;
    use std::collections::HashMap;

    use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
    use chrono::{DateTime, Utc};
    use serde::Serialize;

    use crate::cid::china::{city_code_by_name, province_code_by_name};
    use crate::cid::InstitutionCategory;
    use crate::client::indexer::db::government::{
        current_chain_projection_snapshot, current_chain_projection_version,
    };
    use crate::response::{ApiResponse, PageResult};
    use crate::*;

    /// 公民端完整公权目录过滤。 / Citizen terminal complete public power catalog filtering.
    /// CitizenApp 公民端“公权机构”必须显示: / CitizenApp citizen-side "public authority" must display:
    /// ① 链上 PublicEntity 投影出的公权机构; / 1 The public authority projected by PublicEntity on the chain;
    /// ② 上级为链上公法人的非法人。 / 2 The superior is a non-legal person who is a public legal person on the chain.
    /// 参数 $1=province_code、$2=city_code。 / Parameters $1=province_code, $2=city_code.


    fn parse_category(value: &str) -> InstitutionCategory {
        match value {
            "GOV_INSTITUTION" => InstitutionCategory::GovInstitution,
            _ => InstitutionCategory::PrivateInstitution,
        }
    }

    /// 公权机构目录公开行(白名单 DTO)。 / Public Directory of Public Power Institutions (White List DTO).
    ///
    /// 安全红线：显式不含创建管理员姓、名、角色，也不含 private_type / partnership_kind。 / Security red line: explicitly does not include the surname, first name and role of the created administrator, nor does it include private_type / partnership_kind.
    /// 新增字段前必须确认其可公开。 / Before adding a field, it must be confirmed that it can be made public.
    /// 已确认可公开:法定代表人的姓、名、CID 和账户 ID属于机构公开信息；无任免时不下发。 / It has been confirmed that it can be made public: the surname, first name, CID and account ID of the legal representative belong to the public information of the institution; it will not be issued when there is no appointment or dismissal.
    #[derive(Debug, Serialize)]
    pub(crate) struct PublicInstitutionRow {
        pub cid_number: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub full_name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub short_name: Option<String>,
        pub full_name_zh: Option<String>,
        pub short_name_zh: Option<String>,
        pub full_name_en: Option<String>,
        pub short_name_en: Option<String>,
        pub category: InstitutionCategory,
        pub p1: String,
        /// 行政区**唯一真源键**:省/市/镇 code(= subjects province_code/city_code/town_code)。 / Administrative region ** unique source key **: province/city/town code (= subjects province_code/city_code/town_code).
        /// 名字一律由客户端按 (province_code,city_code,town_code) 查行政区字典(china.sqlite 派生)得到, / The names are all obtained by the client (province_code, city_code, town_code) to look up the administrative dictionary (derived by china.sqlite),
        /// **本接口不下发任何行政区名字**(单一真源:名字别处零独立副本)。 / **This interface does not issue any administrative district name** (single true source: zero independent copies of the name anywhere else).
        pub province_code: String,
        pub city_code: String,
        #[serde(default)]
        pub town_code: String,
        pub institution_code: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub has_legal_personality: Option<bool>,
        /// 法定代表人公开身份；人的姓名只下发分离的姓、名。 / The legal representative discloses the identity; the name of the person is only issued with separate surnames and first names.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub legal_representative: Option<crate::institutions::LegalRepresentative>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub parent_cid_number: Option<String>,
        pub account_count: usize,
        /// 自定义账户名(op_tag=0x07)。主/费可本地派生不带;绝大多数机构为空。 / Custom account name (op_tag=0x07). The master/fee can be derived locally without it; the vast majority of institutions are empty.
        pub custom_account_names: Vec<String>,
        pub created_at: DateTime<Utc>,
    }

    impl PublicInstitutionRow {
        /// 从目录查询行映射公开行(只取白名单列;custom_account_names 后续批量补)。 / Map public rows from the directory query row (only take the white list column; custom_account_names follow-up batch supplement).
        /// **按列名取**(非裸位置索引):SELECT 增删列不会错位/panic。 / **Take by column name** (non-naked location index): SELECT adding or deleting columns will not be misaligned/panic.
        fn from_pg_row(row: &postgres::Row) -> Result<Self, String> {
            let account_count = row.get::<_, i64>("account_count").max(0) as usize;
            let legal_representative = match (
                row.get::<_, Option<String>>("family_name"),
                row.get::<_, Option<String>>("given_name"),
                row.get::<_, Option<String>>("representative_cid"),
                row.get::<_, Option<String>>("representative_account"),
            ) {
                (Some(family_name), Some(given_name), Some(cid_number), account_id) => {
                    Some(crate::institutions::LegalRepresentative {
                        family_name,
                        given_name,
                        cid_number,
                        account_id,
                    })
                }
                (None, None, None, None) => None,
                _ => return Err("incomplete public legal representative projection".to_string()),
            };
            Ok(Self {
                cid_number: row.get("cid_number"),
                full_name: row.get("full_name"),
                short_name: row.get("short_name"),
                full_name_zh: row.get("full_name_zh"),
                short_name_zh: row.get("short_name_zh"),
                full_name_en: row.get("full_name_en"),
                short_name_en: row.get("short_name_en"),
                category: parse_category(row.get::<_, String>("subject_kind").as_str()),
                p1: row.get("profit_kind"),
                province_code: row.get("province_code"),
                city_code: row.get("city_code"),
                town_code: row.get("town_code"),
                institution_code: row.get("institution_code"),
                parent_cid_number: row.get("parent_cid"),
                has_legal_personality: row.get("legal_personality"),
                legal_representative,
                account_count,
                custom_account_names: Vec::new(),
                created_at: row.get("created_at"),
            })
        }
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(crate) struct PublicInstitutionListQuery {
        pub province_name: Option<String>,
        pub city_name: Option<String>,
        /// 增量游标:客户端保存的链投影版本。当前实现收到旧版本时仍走 keyset 返回全量窗口。 / Incremental cursor: the chain projection version saved by the client. At present, when you receive the old version, you still go to the keyset to return to the full window.
        pub since_version: Option<String>,
        /// keyset 翻页游标:仅回 cid_number 严格大于此值的行。 / Keyset page-turning cursor: only return cid_number to the line strictly greater than this value.
        pub after_cid: Option<String>,
        pub page_size: Option<usize>,
    }

    /// GET /api/onstate/host/public-institutions —— 匿名公权机构目录(keyset 翻页 + 可选增量)。 / GET /api/onstate/host/public-institutions - Directory of anonymous public institutions (keyset page turning + optional increment).
    pub(crate) async fn list_public_institutions(
        State(state): State<AppState>,
        axum::extract::Query(query): axum::extract::Query<PublicInstitutionListQuery>,
    ) -> impl IntoResponse {
        let Some(province) = query
            .province_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "province required");
        };
        let Some(province_code) = province_code_by_name(province) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "unknown province");
        };
        let city = query
            .city_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let city_code = match city {
            Some(name) => match city_code_by_name(province, name) {
                Some(code) => Some(code),
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city"),
            },
            None => None,
        };
        let page_size = query.page_size.unwrap_or(300).clamp(1, 500);
        let after_cid = query
            .after_cid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let since_version = query
            .since_version
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let (mut items, has_more, next_cursor) = match query_public_institutions(
            &state,
            province_code,
            city_code,
            after_cid,
            since_version,
            page_size,
        ) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(error = %e, "public institution list failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "public institution query failed",
                );
            }
        };

        // custom_account_names 批量补(不动主查询)。 / custom_account_names batch replenishment (immovable master query).
        let cid_numbers: Vec<String> = items.iter().map(|r| r.cid_number.clone()).collect();
        let custom_map =
            custom_account_names_for(&state, province_code, &cid_numbers).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "custom account names query failed; default empty");
                HashMap::new()
            });
        for row in items.iter_mut() {
            if let Some(names) = custom_map.get(&row.cid_number) {
                row.custom_account_names = names.clone();
            }
        }

        let manifest_version = scope_version(&state, province_code, city_code);

        let data = PageResult::<PublicInstitutionRow> {
            items,
            page_size,
            next_cursor,
            has_more,
            manifest_version,
            catalog_status: Some("OK".to_string()),
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data,
        })
        .into_response()
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(crate) struct PublicInstitutionVersionQuery {
        pub province_name: Option<String>,
        pub city_name: Option<String>,
    }

    #[derive(Debug, Serialize)]
    struct PublicInstitutionVersion {
        province_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        city_name: Option<String>,
        /// 目录版本 = `chain_projection_state(public-gov)` 投影版本;无投影时 null。 / Catalog version = `chain_projection_state(public-gov)` projection version; null when there is no projection.
        #[serde(skip_serializing_if = "Option::is_none")]
        manifest_version: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        chain_genesis_hash: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        chain_block_hash: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        chain_block_number: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        synced_at: Option<String>,
        /// 机构总数(供客户端粗判增删,删除兜底)。 / Total institution count, used by clients to roughly detect additions and removals, including deletions otherwise missed.
        count: i64,
    }

    /// GET /api/onstate/host/public-institutions/version —— 某省/市目录版本(增量比对用)。 / GET /api/onstate/host/public-institutions/version - a province/city catalog version (incremental comparison).
    pub(crate) async fn public_institutions_version(
        State(state): State<AppState>,
        axum::extract::Query(query): axum::extract::Query<PublicInstitutionVersionQuery>,
    ) -> impl IntoResponse {
        let Some(province) = query
            .province_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "province required");
        };
        let Some(province_code) = province_code_by_name(province) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "unknown province");
        };
        let city = query
            .city_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let city_code = match city {
            Some(name) => match city_code_by_name(province, name) {
                Some(code) => Some(code),
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city"),
            },
            None => None,
        };
        let (version, count) = match scope_version_and_count(&state, province_code, city_code) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(error = %e, "public institutions version failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "public institutions version query failed",
                );
            }
        };
        let projection = current_chain_projection_snapshot(&state.db);
        let data = PublicInstitutionVersion {
            province_name: province.to_string(),
            city_name: city.map(str::to_string),
            manifest_version: version,
            chain_genesis_hash: projection.as_ref().map(|v| v.chain_genesis_hash.clone()),
            chain_block_hash: projection.as_ref().map(|v| v.chain_block_hash.clone()),
            chain_block_number: projection.as_ref().and_then(|v| v.chain_block_number),
            synced_at: projection.map(|v| v.synced_at),
            count,
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data,
        })
        .into_response()
    }

    /// keyset 翻页 + 可选 since 增量查询。返回 (rows, has_more, next_cursor)。 / Keyset page turning + optional since incremental query. Return (rows, has_more, next_cursor).
    fn query_public_institutions(
        state: &AppState,
        province_code: &str,
        city_code: Option<&str>,
        after_cid: Option<String>,
        since_version: Option<String>,
        page_size: usize,
    ) -> Result<(Vec<PublicInstitutionRow>, bool, Option<String>), String> {
        let province_code = province_code.to_string();
        let city_code = city_code.map(str::to_string);
        let limit = i64::try_from(page_size.saturating_add(1))
            .map_err(|_| "page_size too large".to_string())?;
        let current_version = current_chain_projection_version(&state.db)
            .ok_or_else(|| "chain public institution projection is not initialized".to_string())?;
        if since_version.as_deref() == Some(current_version.as_str()) {
            return Ok((Vec::new(), false, None));
        }
        // 全列显式 AS 别名,from_pg_row 按列名取;行政区只下发 code(province_code/city_code/town_code),不吐名字。 / Full column explicit AS alias, taken from_pg_row according to column name; administrative regions only issue code (province_code/city_code/town_code), do not spit out the name.
        let sql = onpsql::db::sql::client::public_institutions();
        state.db.with_client(move |conn| {
            let rows = conn
                .read_rows(
                    sql.as_str(),
                    &[&province_code, &city_code, &after_cid, &limit],
                )
                .map_err(|e| format!("public institution keyset query failed: {e}"))?;
            let mut items: Vec<PublicInstitutionRow> = rows
                .iter()
                .map(PublicInstitutionRow::from_pg_row)
                .collect::<Result<_, _>>()?;
            let has_more = items.len() > page_size;
            if has_more {
                items.truncate(page_size);
            }
            let next_cursor = if has_more {
                items.last().map(|r| r.cid_number.clone())
            } else {
                None
            };
            Ok((items, has_more, next_cursor))
        })
    }

    /// 目录版本 = 链上公权投影版本(单查,list 用)。 / Catalog version = on-chain public power projection version (single check, list use).
    fn scope_version(state: &AppState, province_code: &str, city_code: Option<&str>) -> Option<String> {
        scope_version_and_count(state, province_code, city_code)
            .ok()
            .and_then(|(v, _)| v)
    }

    /// 目录版本 + 机构总数:链投影版本 + 当前 scope COUNT。 / Catalog version + total number of institutions: chain projection version + current scope COUNT.
    fn scope_version_and_count(
        state: &AppState,
        province_code: &str,
        city_code: Option<&str>,
    ) -> Result<(Option<String>, i64), String> {
        let province_code = province_code.to_string();
        let city_code = city_code.map(str::to_string);
        let projection_version = current_chain_projection_version(&state.db);
        let sql = onpsql::db::sql::client::public_institution_count();
        state.db.with_client(move |conn| {
            let row = conn
                .read_one(sql.as_str(), &[&province_code, &city_code])
                .map_err(|e| format!("public institution version query failed: {e}"))?;
            let count: i64 = row.get(0);
            Ok((projection_version, count))
        })
    }

    /// 按协议保留名过滤机构自定义账户。 / Exclude protocol accounts from the custom account list.
    fn custom_account_names_for(
        state: &AppState,
        province_code: &str,
        cid_numbers: &[String],
    ) -> Result<HashMap<String, Vec<String>>, String> {
        if cid_numbers.is_empty() {
            return Ok(HashMap::new());
        }
        let province_code = province_code.to_string();
        let cids: Vec<String> = cid_numbers.to_vec();
        let reserved: Vec<_> = genesis::accounts::RESERVED_ACCOUNT_NAMES
            .iter()
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect();
        state.db.with_client(move |conn| {
            let rows = conn
                .read_rows(
                    onpsql::db::sql::client::CUSTOM_ACCOUNT_NAMES_FOR_SELECT,
                    &[&province_code, &cids, &reserved],
                )
                .map_err(|e| format!("custom account names query failed: {e}"))?;
            let mut map: HashMap<String, Vec<String>> = HashMap::new();
            for row in rows {
                let cid: String = row.get(0);
                let name: String = row.get(1);
                map.entry(cid).or_default().push(name);
            }
            Ok(map)
        })
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        client_tests!(client_public_institution);
    }
}

pub(crate) mod chain_multisig_info {
    //! 从主体和账户结构化表提供公民端机构搜索及详情查询。 / Provide citizen-end agency search and detailed inquiry from the main body and account structure table.

    use onpsql::db::SqlConnection;
    use crate::institutions::institution_account_kind_label;
    use crate::response::ApiResponse;
    use crate::*;
    use axum::{
        extract::{Path, State},
        http::StatusCode,
        response::IntoResponse,
        Json,
    };
    use serde::{Deserialize, Serialize};

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AppInstitutionDetail {
        pub(crate) cid_number: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(crate) full_name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(crate) short_name: Option<String>,
        pub(crate) full_name_zh: Option<String>,
        pub(crate) short_name_zh: Option<String>,
        pub(crate) full_name_en: Option<String>,
        pub(crate) short_name_en: Option<String>,
        pub(crate) category: crate::cid::InstitutionCategory,
        pub(crate) p1: String,
        pub(crate) province_name: String,
        pub(crate) city_name: String,
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) institution_code: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(crate) private_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(crate) partnership_kind: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(crate) has_legal_personality: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(crate) parent_cid_number: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub(crate) legal_representative: Option<crate::institutions::LegalRepresentative>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AppInstitutionSearchQuery {
        pub q: Option<String>,
        pub limit: Option<u32>,
    }

    #[derive(Serialize, Clone)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AppInstitutionSearchRow {
        pub(crate) cid_number: String,
        pub(crate) full_name: Option<String>,
        pub(crate) short_name: Option<String>,
        pub(crate) full_name_zh: Option<String>,
        pub(crate) short_name_zh: Option<String>,
        pub(crate) full_name_en: Option<String>,
        pub(crate) short_name_en: Option<String>,
        pub(crate) category: crate::cid::InstitutionCategory,
        pub(crate) province_name: String,
        pub(crate) city_name: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AppAccountEntry {
        pub(crate) account_name: String,
        pub(crate) account_id: Option<String>,
        pub(crate) account_kind: &'static str,
        pub(crate) can_close: bool,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AppInstitutionAccounts {
        pub(crate) cid_number: String,
        pub(crate) full_name: String,
        pub(crate) short_name: String,
        pub(crate) full_name_zh: String,
        pub(crate) short_name_zh: String,
        pub(crate) full_name_en: String,
        pub(crate) short_name_en: String,
        pub(crate) accounts: Vec<AppAccountEntry>,
    }

    fn parse_category(value: &str) -> crate::cid::InstitutionCategory {
        match value {
            "GOV_INSTITUTION" => crate::cid::InstitutionCategory::GovInstitution,
            _ => crate::cid::InstitutionCategory::PrivateInstitution,
        }
    }

    pub(crate) async fn app_search_institutions(
        State(state): State<AppState>,
        axum::extract::Query(query): axum::extract::Query<AppInstitutionSearchQuery>,
    ) -> impl IntoResponse {
        let limit = query.limit.unwrap_or(20).clamp(1, 50) as i64;
        let q = query
            .q
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .map(str::to_string);
        let rows = match state.db.with_client(move |conn| {
            let rows = conn
                .read_rows(
                    // 行政区名字按 code 现场从 china.sqlite 派生,DTO 仍带省/市名字; / The name of the administrative district is derived from china.sqlite according to code workspace, and DTO still has the name of the province/city;
                    // 库里只存 province_code/city_code,排序也按 code(同省/市稳定有序)。 / Only province_code/city_code is stored in the library, and the sorting is also by code (stable and orderly in the same province/city).
                    onpsql::db::sql::client::APP_SEARCH_INSTITUTIONS_SELECT,
                    &[&q, &limit],
                )
                .map_err(|e| format!("search institutions failed: {e}"))?;
            Ok(rows
                .iter()
                .map(|row| {
                    let province_code: String = row.get(4);
                    let city_code: Option<String> = row.get(5);
                    let (province_name, city_name, _town_name) =
                        crate::cid::china::area_display_names(
                            province_code.as_str(),
                            city_code.as_deref(),
                            None,
                        );
                    AppInstitutionSearchRow {
                        cid_number: row.get(0),
                        full_name: row.get(1),
                        short_name: row.get(2),
                        full_name_zh: row.get("full_name_zh"),
                        short_name_zh: row.get("short_name_zh"),
                        full_name_en: row.get("full_name_en"),
                        short_name_en: row.get("short_name_en"),
                        category: parse_category(row.get::<_, String>(3).as_str()),
                        province_name,
                        city_name,
                    }
                })
                .collect::<Vec<_>>())
        }) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "app search institutions failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "institution query failed",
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

    pub(crate) async fn app_get_institution(
        State(state): State<AppState>,
        Path(cid_number): Path<String>,
    ) -> impl IntoResponse {
        let Some((inst, _)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "query institution failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "institution query failed",
                );
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AppInstitutionDetail {
                cid_number: inst.cid_number,
                full_name: inst.full_name,
                short_name: inst.short_name,
                full_name_zh: inst.full_name_zh,
                short_name_zh: inst.short_name_zh,
                full_name_en: inst.full_name_en,
                short_name_en: inst.short_name_en,
                category: inst.category,
                p1: inst.p1,
                province_name: inst.province_name,
                city_name: inst.city_name,
                province_code: inst.province_code,
                city_code: inst.city_code,
                institution_code: inst.institution_code,
                private_type: inst.private_type,
                partnership_kind: inst.partnership_kind,
                has_legal_personality: inst.has_legal_personality,
                parent_cid_number: inst.parent_cid_number,
                legal_representative: inst.legal_representative,
            },
        })
        .into_response()
    }

    pub(crate) async fn app_list_accounts(
        State(state): State<AppState>,
        Path(cid_number): Path<String>,
    ) -> impl IntoResponse {
        let cid_number = cid_number.trim().to_string();
        if cid_number.is_empty() {
            return api_error(StatusCode::BAD_REQUEST, 1001, "cid_number is required");
        }
        // 机构展示名仍取本地 subjects 投影;账户明细从链上真源(InstitutionAccounts)读取。 / The display name of the institution is still projected by local subjects; the account details are read from the institutionAccounts on the chain.
        let Some((inst, _)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "query institution accounts failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "accounts query failed",
                );
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        let code = match crate::institutions::code_bytes(&inst.institution_code) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let chain_accounts =
            match crate::chain_runtime::institution_accounts_lookup(&code, &cid_number).await {
                Ok(v) => v,
                Err(err) => {
                    tracing::error!(error = %err, "read chain institution accounts failed");
                    return api_error(StatusCode::BAD_GATEWAY, 1004, "accounts query failed");
                }
            };
        let accounts = chain_accounts
            .iter()
            .map(|account| {
                let account_name = String::from_utf8_lossy(&account.account_name).into_owned();
                let kind =
                    institution_account_kind_label(&cid_number, &account_name, &account.account_id).expect("validated chain account kind");
        let account_name = if kind == "pay" { genesis::accounts::RESERVED_NAME_PAY_STR.to_owned() } else { account_name };
                AppAccountEntry {
                    account_id: Some(format!("0x{}", hex::encode(account.account_id))),
                    account_kind: kind,
                    can_close: kind == "named",
                    account_name,
                }
            })
            .collect::<Vec<_>>();
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AppInstitutionAccounts {
                cid_number,
                full_name: inst.full_name.unwrap_or_default(),
                short_name: inst.short_name.unwrap_or_default(),
                full_name_zh: inst.full_name_zh.unwrap_or_default(),
                short_name_zh: inst.short_name_zh.unwrap_or_default(),
                full_name_en: inst.full_name_en.unwrap_or_default(),
                short_name_en: inst.short_name_en.unwrap_or_default(),
                accounts,
            },
        })
        .into_response()
    }
}

pub mod catalog {
    //! 创世公权机构的目录核对及联邦注册局公开索引的数据入口。
    //!
    //! 目录核对从链上读取事实，本地公开数据由最终块投影生成。

    use std::collections::{BTreeMap, BTreeSet};

    use nodeon::chain_runtime;

    /// 启动抽样条数。 / Start sampling the number.
    pub(crate) const SAMPLE_SIZE: usize = 32;
    const STARTUP_RETRIES: usize = 6;
    const RETRY_INTERVAL_SECS: u64 = 10;

    /// 抽样不一致(数据错,不重试);其余为链暂不可达类错误(可重试)。 / Sampling inconsistency (data error, do not try again); the rest is the chain temporarily unreachable class error (can be retryed).
    pub enum AuditError {
        Mismatch(String),
        Unreachable(String),
    }

    /// 本国296个公权静态机构的六字段名称；不在此维护独立名称表。
    pub fn constant_institutions() -> BTreeMap<String, genesis::cid::official_template::InstitutionName> {
        use genesis::cid::country::{
            country_cb::COUNTRY_CB, country_ch::COUNTRY_CH, country_jc::COUNTRY_JC, country_jy::COUNTRY_JY,
            country_lf::COUNTRY_LF, country_sf::COUNTRY_SF, country_zf::COUNTRY_ZF,
        };
        let mut out = BTreeMap::new();
        let mut push = |cid: &str| {
            out.insert(cid.to_string(), genesis::cid::official_derive::builtin_institution_name(cid.as_bytes()).expect("static institution names"));
        };
        for n in COUNTRY_ZF.iter() {
            push(n.cid_number);
        }
        for n in COUNTRY_JC.iter() {
            push(n.cid_number);
        }
        for n in COUNTRY_CB.iter() {
            push(n.cid_number);
        }
        for n in COUNTRY_SF.iter() {
            push(n.cid_number);
        }
        for n in COUNTRY_LF.iter() {
            push(n.cid_number);
        }
        for n in COUNTRY_CH.iter() {
            push(n.cid_number);
        }
        for n in COUNTRY_JY.iter() {
            push(n.cid_number);
        }
        out
    }

    pub async fn audit_one(cid: &str, names: &genesis::cid::official_template::InstitutionName) -> Result<(), AuditError> {
        let on = chain_runtime::institution_lookup(cid)
            .await
            .map_err(AuditError::Unreachable)?
            .ok_or_else(|| AuditError::Mismatch(format!("链上缺创世机构 {cid}")))?;
        if !names_match(&on, names) {
            return Err(AuditError::Mismatch(format!("机构 {cid} 六字段名称与链上不一致")));
        }
        Ok(())
    }

    pub fn names_match(on: &chain_runtime::OnChainInstitution, names: &genesis::cid::official_template::InstitutionName) -> bool {
        on.full_name == names.full_name.as_bytes() && on.short_name == names.short_name.as_bytes()
            && on.full_name_zh == names.full_name_zh.as_bytes() && on.short_name_zh == names.short_name_zh.as_bytes()
            && on.full_name_en == names.full_name_en.as_bytes() && on.short_name_en == names.short_name_en.as_bytes()
    }

    /// 单轮抽样：覆盖公权派生全域，并固定核验私权创世公民链基金会。 / Single-round sampling: covers the whole area derived from public power and fixes the CitizenChain Foundation for the creation of private rights.
    async fn sample_audit_once() -> Result<usize, AuditError> {
        let total = genesis::cid::official_derive::public_institution_derived_count();
        let salt = (chrono::Utc::now().timestamp().unsigned_abs() as usize) % total;
        let step = (total / SAMPLE_SIZE).max(1);
        let picks: BTreeSet<usize> = (0..SAMPLE_SIZE)
            .map(|i| (salt + i * step) % total)
            .collect();

        let mut expected: Vec<(String, genesis::cid::official_template::InstitutionName)> = Vec::with_capacity(picks.len() + 1);
        let mut idx = 0usize;
        genesis::cid::official_derive::for_each_public_institution(|item| {
            if picks.contains(&idx) {
                expected.push((item.cid_number.to_string(), genesis::cid::official_derive::builtin_institution_name(item.cid_number.as_bytes()).expect("derived institution names")));
            }
            idx += 1;
        });
        if let Some((cid, names)) = constant_institutions().into_iter().next() {
            expected.push((cid, names));
        }
        let foundation = genesis::genesis::CITIZENCHAIN_FOUNDATION;
        expected.push((
            foundation.cid_number.to_string(),
            genesis::cid::official_derive::builtin_institution_name(foundation.cid_number.as_bytes()).expect("foundation names"),
        ));
        for (cid, names) in &expected {
            audit_one(cid, names).await?;
        }
        Ok(expected.len())
    }

    /// 启动 fail-closed 抽样对账:数据不一致立即失败;链暂不可达重试后失败。 / Start fail-closed sampling reconciliation: if the data is inconsistent, it will fail immediately; if the chain cannot be reached for the time being, it will fail after retry.
    pub(crate) fn startup_sample_audit_blocking() -> Result<(), String> {
        let rt = tokio::runtime::Runtime::new().map_err(|e| format!("audit runtime: {e}"))?;
        rt.block_on(async {
            let mut last = String::new();
            for attempt in 1..=STARTUP_RETRIES {
                match sample_audit_once().await {
                    Ok(sampled) => {
                        tracing::info!(sampled, "创世机构目录链上抽样对账通过");
                        return Ok(());
                    }
                    Err(AuditError::Mismatch(e)) => return Err(format!("链上目录对账不一致: {e}")),
                    Err(AuditError::Unreachable(e)) => {
                        last = e;
                        tracing::warn!(attempt, error = %last, "链上对账暂不可达,重试");
                        tokio::time::sleep(std::time::Duration::from_secs(RETRY_INTERVAL_SECS))
                            .await;
                    }
                }
            }
            Err(format!(
                "链上抽样对账在 {STARTUP_RETRIES} 次重试后仍不可达: {last}"
            ))
        })
    }

    pub(crate) async fn scope_public_index(
        axum::extract::State(state): axum::extract::State<nodeon::AppState>, request: axum::extract::Request, next: axum::middleware::Next,
    ) -> axum::response::Response {
        state.db.store().scope(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID,
            onpsql::institution::Application::Registry, next.run(request)).await
            .unwrap_or_else(|_| nodeon::api_error(axum::http::StatusCode::SERVICE_UNAVAILABLE, 5001, "公开索引暂不可用"))
    }

    pub fn public_index(db: &nodeon::Db) -> Result<nodeon::Db, String> {
        db.initialize_worker_database(
            genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID,
            onpsql::institution::Application::Registry,
        )
    }
}

pub mod indexer {
    //! 最终块公开索引归联邦注册局，机构自身投影按登记主体隔离。

    // 组织链交易后台索引、结构化记录及公民端查询接口。 / Organization chain transaction background index, structured record and citizen-side query interface.

    pub mod api {
        //! Indexer API 路由：按规范账户 ID 查询交易记录。 / Indexer API routing: query transaction records according to the standard account ID.

        use axum::{
            extract::{Path, Query, State},
            http::StatusCode,
            response::IntoResponse,
            Json,
        };
        use serde::{Deserialize, Serialize};

        use nodeon::{api_error, ApiResponse, AppState};

        use super::db;

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub struct TxQuery {
            pub limit: Option<i64>,
            pub before_id: Option<i64>,
            pub tx_type: Option<String>,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct TxRecordOutput {
            id: i64,
            block_number: i64,
            tx_type: String,
            direction: &'static str,
            sender_account_id: Option<String>,
            recipient_account_id: Option<String>,
            amount_yuan: f64,
            fee_yuan: Option<f64>,
            block_timestamp: Option<String>,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct TxListOutput {
            records: Vec<TxRecordOutput>,
            has_more: bool,
        }

        /// GET /api/onstate/host/accounts/{account_id}/transactions
        pub async fn account_transactions(
            State(state): State<AppState>,
            Path(account_id): Path<String>,
            Query(query): Query<TxQuery>,
        ) -> impl IntoResponse {
            let Some(account_id) = nodeon::crypto::pubkey::normalize_account_id(&account_id) else {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "account_id must be lowercase 0x plus 64 hexadecimal characters",
                );
            };

            let limit = query.limit.unwrap_or(20).clamp(1, 100);
            // 多查一条以判断 has_more / Check one more to judge has_more
            let fetch_limit = limit + 1;

            let Some(genesis) = nodeon::chain_runtime::cached_chain_genesis_hash_hex() else {
                return api_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    1500,
                    "wallet history is not ready",
                );
            };
            let result = state.db.with_client(|conn| {
                db::query_tx_records(
                    conn,
                    &genesis,
                    &account_id,
                    query.before_id,
                    query.tx_type.as_deref(),
                    fetch_limit,
                )
            });

            let rows = match result {
                Ok(r) => r,
                Err(err) => {
                    tracing::warn!(error = %err, "query tx_records failed");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1500, "query failed");
                }
            };

            let has_more = rows.len() as i64 > limit;
            let rows_to_return = if has_more {
                &rows[..limit as usize]
            } else {
                &rows
            };

            let records: Vec<TxRecordOutput> = rows_to_return
                .iter()
                .map(|r| {
                    let direction = determine_direction(
                        &account_id,
                        r.sender_account_id.as_deref(),
                        r.recipient_account_id.as_deref(),
                    );
                    TxRecordOutput {
                        id: r.id,
                        block_number: r.block_number,
                        tx_type: r.tx_type.clone(),
                        direction,
                        sender_account_id: r.sender_account_id.clone(),
                        recipient_account_id: r.recipient_account_id.clone(),
                        amount_yuan: r.amount_fen as f64 / 100.0,
                        fee_yuan: r.fee_fen.map(|f| f as f64 / 100.0),
                        block_timestamp: r.block_timestamp.map(|ts| ts.to_rfc3339()),
                    }
                })
                .collect();

            Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: TxListOutput { records, has_more },
            })
            .into_response()
        }

        /// 判断交易方向：out = 我是付款方，in = 我是收款方。 / Judge the transaction direction: out = I am the payer, in = I am the payee.
        fn determine_direction(my_account_id: &str, from: Option<&str>, to: Option<&str>) -> &'static str {
            if from.is_some_and(|f| f == my_account_id) {
                "out"
            } else if to.is_some_and(|t| t == my_account_id) {
                "in"
            } else {
                // 无 from/to 的系统事件（如 gov_issuance 汇总事件） / System events without from/to (such as gov_issue summary events)
                "info"
            }
        }
    }
    pub mod db {
        //! Indexer 数据库读写操作。 / Indexer database read and write operation.

        pub(crate) use onpsql::institution::wallet_index::{
            ensure_indexer_chain, insert_block_records, query_tx_records, read_last_indexed_block, TxRecordInsert,
        };

        #[cfg(test)]
        #[allow(clippy::unwrap_used)]
        mod tests {
            indexer_tests!(indexer_db);
        }

        /// 公共机构查询缓存；原投影实现整体迁移，CID及行政区接口不变。 / Public institutions query cache; the original projection realizes the overall migration, and the CID and administrative interface remain unchanged.
        pub mod government {
            //! 公权机构链上投影服务。 / On-chain projection service of public authorities.
            //!
            //! 公权机构唯一真源是链上 `PublicEntity::Institutions` 与 / The only true source of public authority institutions is `PublicEntity::Institutions` on the chain and
            //! `PublicEntity::InstitutionAccounts`。OnState PostgreSQL 只保存查询缓存: / `PublicEntity::InstitutionAccounts`. OnState PostgreSQL only saves the query cache:
            //! 启动或显式同步时全量读取链上 storage,只把链上存在的机构投影到本地。 / When starting or explicitly synchronizing, read the entire storage on the chain, and only project the mechanism on the chain to the local area.
            //! 行政区 `china.sqlite` 仅用于校验/补充省市镇索引,不得反向生成机构。 / The administrative district `china.sqlite` is only used to verify/supplement provincial and municipal indexes, and cannot be reverse-generated institutions.

            use std::collections::{BTreeMap, BTreeSet};

            use nodeon::cid::{code, parse_cid_number_parts};
            use nodeon::institutions::{
                EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE, EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE,
            };
            use nodeon::Db;
            use nodeon::chain_runtime;

            pub(crate) use onpsql::institution::government_projection::{
                ChainProjectionSnapshot, GovChainProjectionReport,
            };
            use onpsql::institution::government_projection::{
                self as storage, ChainAccountProjection, ChainInstitutionProjection,
            };

            /// 当前链上投影版本。HTTP 列表接口只把它作为缓存游标回传,不再表达本地生成目录版本。 / The current on-chain projection version. The HTTP list interface only transmits it back as a cache cursor and no longer expresses the locally generated directory version.
            pub fn current_chain_projection_version(db: &Db) -> Option<String> {
                current_chain_projection_snapshot(db).map(|snapshot| {
                    format!(
                        "{}:{}:{}:{}:{}",
                        snapshot.chain_genesis_hash,
                        snapshot.chain_block_hash,
                        snapshot
                            .chain_block_number
                            .map(|v| v.to_string())
                            .unwrap_or_default(),
                        snapshot.item_count,
                        snapshot.account_count
                    )
                })
            }

            /// 当前链上投影锚点。CitizenApp 只把它作为缓存版本/校验线索,不把 OnState 当真源。 / The current chain projected anchor point. CitizenApp only uses it as a cache version/check clue, and does not regard OnState as the real source.
            pub fn current_chain_projection_snapshot(db: &Db) -> Option<ChainProjectionSnapshot> {
                db.with_client(storage::snapshot).ok().flatten()
            }

            pub fn chain_projection_ready(db: &Db) -> Result<bool, String> {
                db.with_client(storage::ready)
            }

            /// 检查本地公权机构投影是否已经对应当前链 finalized head。 / Check whether the projection of the local public authority has corresponded to the current chain finalized head.
            ///
            /// 本地 PostgreSQL 只是链上 `PublicEntity` 的查询缓存。启动时先读取链锚点, / Local PostgreSQL is just a query cache of `PublicEntity` on the chain. Read the chain anchor point first when starting,
            /// 只有 genesis/finalized head/count 都匹配时才跳过全量同步;任一不匹配就重新读链。 / Skip the full synchronization only when genesis/finalized head/count match; re-read the chain if there is any mismatch.
            pub fn chain_projection_matches_current_head_blocking(db: &Db) -> Result<bool, String> {
                let chain_genesis_hash = chain_runtime::cached_chain_genesis_hash_hex()
                    .ok_or_else(|| "chain genesis hash not initialized".to_string())?;
                let rt = tokio::runtime::Runtime::new()
                    .map_err(|e| format!("build gov projection anchor runtime failed: {e}"))?;
                let anchor = rt.block_on(chain_runtime::fetch_finalized_anchor())?;
                db.with_client(|conn| {
                    storage::matches_anchor(conn, &chain_genesis_hash, &anchor.block_hash, anchor.block_number)
                })
            }

            /// 从链上唯一真源同步公权机构投影。 / Synchronous public power agency projection from the only true source on the chain.
            pub fn sync_gov_chain_projection_blocking(
                db: &Db,
            ) -> Result<GovChainProjectionReport, String> {
                let rt = tokio::runtime::Runtime::new()
                    .map_err(|e| format!("build gov projection sync runtime failed: {e}"))?;
                let (chain_genesis_hash, anchor, (institutions, accounts)) = rt.block_on(async {
                    let finalized = chain_runtime::FinalizedChainView::connect().await?;
                    let genesis = format!("0x{}", hex::encode(finalized.genesis()));
                    let anchor = chain_runtime::ChainFinalizedAnchor {
                        block_hash: format!("0x{}", hex::encode(finalized.hash())),
                        block_number: i64::from(finalized.block_height()),
                    };
                    let projection = read_chain_projection(&finalized).await?;
                    Ok::<_, String>((genesis, anchor, projection))
                })?;
                db.with_client(move |conn| storage::write_projection(
                    conn, chain_genesis_hash, anchor.block_hash, anchor.block_number, institutions, accounts,
                ))
            }

            async fn read_chain_projection(
                finalized: &chain_runtime::FinalizedChainView,
            ) -> Result<(Vec<ChainInstitutionProjection>, Vec<ChainAccountProjection>), String> {
                let mut institution_error: Option<String> = None;
                let mut institutions = Vec::new();
                chain_runtime::for_each_chain_institution_at(finalized, |cid, info| {
                    if institution_error.is_some() {
                        return;
                    }
                    match parse_chain_institution(cid, info) {
                        Ok(item) => institutions.push(item),
                        Err(err) => institution_error = Some(err),
                    }
                })
                .await?;
                if let Some(err) = institution_error {
                    return Err(err);
                }
                // 链上公权机构 CID 必须唯一;重复即投影数据被污染,拒绝写库。 / The CID of the on-chain authority must be unique; repetition means that the projection data is contaminated and the library is refused to be written.
                assert_no_duplicate_chain_cids(&institutions)?;

                let scope_by_cid = institutions
                    .iter()
                    .map(|item| {
                        (
                            item.cid_number.clone(),
                            (
                                item.province_code.clone(),
                                storage::normalized_city_code(item.city_code.as_str()),
                            ),
                        )
                    })
                    .collect::<BTreeMap<_, _>>();
                let mut account_error: Option<String> = None;
                let mut accounts = Vec::new();
                chain_runtime::for_each_chain_institution_account_at(finalized, |item| {
                    if account_error.is_some() {
                        return;
                    }
                    match parse_chain_account(item, &scope_by_cid) {
                        Ok(account) => accounts.push(account),
                        Err(err) => account_error = Some(err),
                    }
                })
                .await?;
                if let Some(err) = account_error {
                    return Err(err);
                }

                Ok((institutions, accounts))
            }

            fn parse_chain_institution(
                cid_bytes: Vec<u8>,
                info: chain_runtime::OnChainInstitution,
            ) -> Result<ChainInstitutionProjection, String> {
                let cid_number = String::from_utf8(cid_bytes)
                    .map_err(|_| "chain institution cid_number must be utf-8".to_string())?;
                let parts = parse_cid_number_parts(cid_number.as_str())
                    .map_err(|e| format!("chain institution cid_number {cid_number} invalid: {e}"))?;
                if !code::is_public_legal_code(&parts.institution) {
                    return Err(format!(
                        "chain institution cid_number {cid_number} is not public legal code"
                    ));
                }
                let code_from_storage =
                    trim_institution_code(info.institution_code.as_slice()).map_err(|e| {
                        format!(
                            "chain institution {cid_number} {e}, raw={:?}",
                            info.institution_code
                        )
                    })?;
                if code_from_storage != parts.institution_code_text {
                    return Err(format!(
                        "chain institution {cid_number} code mismatch: cid={} storage={}",
                        parts.institution_code_text, code_from_storage
                    ));
                }
                let province_code = parts
                    .r5
                    .get(0..2)
                    .ok_or_else(|| format!("chain institution {cid_number} missing province code"))?
                    .to_string();
                let city_code = parts
                    .r5
                    .get(2..5)
                    .ok_or_else(|| format!("chain institution {cid_number} missing city code"))?
                    .to_string();
                let town_code = String::from_utf8(info.town_code)
                    .map_err(|_| format!("chain institution {cid_number} town_code must be utf-8"))?;
                let is_town_institution = matches!(
                    code::admin_level(&parts.institution),
                    Some(code::AdminLevel::Town)
                );
                if is_town_institution && town_code.trim().is_empty() {
                    return Err(format!(
                        "chain town institution {cid_number} missing town_code"
                    ));
                }
                if !is_town_institution && !town_code.trim().is_empty() {
                    return Err(format!(
                        "chain non-town institution {cid_number} has town_code"
                    ));
                }
                let (family_name, given_name, representative_cid, representative_account) = match info
                    .legal_representative
                {
                    Some(value) => (
                        Some(String::from_utf8(value.family_name).map_err(|_| {
                            format!("chain institution {cid_number} family_name must be utf-8")
                        })?),
                        Some(String::from_utf8(value.given_name).map_err(|_| {
                            format!("chain institution {cid_number} given_name must be utf-8")
                        })?),
                        Some(String::from_utf8(value.cid_number).map_err(|_| {
                            format!("chain institution {cid_number} legal representative cid must be utf-8")
                        })?),
                        value
                            .account_id
                            .map(|account| format!("0x{}", hex::encode(account))),
                    ),
                    None => (None, None, None, None),
                };
                Ok(ChainInstitutionProjection {
                    full_name: String::from_utf8(info.full_name).map_err(|_| {
                        format!("chain institution {cid_number} full_name must be utf-8")
                    })?,
                    short_name: String::from_utf8(info.short_name).map_err(|_| {
                        format!("chain institution {cid_number} short_name must be utf-8")
                    })?,
                    full_name_zh: String::from_utf8(info.full_name_zh).map_err(|_| "institution name is not UTF-8")?,
                    short_name_zh: String::from_utf8(info.short_name_zh).map_err(|_| "institution name is not UTF-8")?,
                    full_name_en: String::from_utf8(info.full_name_en).map_err(|_| "institution name is not UTF-8")?,
                    short_name_en: String::from_utf8(info.short_name_en).map_err(|_| "institution name is not UTF-8")?,
                    category: "GOV_INSTITUTION",
                    p1: if parts.profit { "1" } else { "0" }.to_string(),
                    province_code,
                    city_code,
                    town_code,
                    institution_code: parts.institution_code_text,
                    education_type: education_type_for_code(&code_from_storage).map(str::to_string),
                    family_name,
                    given_name,
                    representative_cid,
                    representative_account,
                    cid_number,
                })
            }

            fn parse_chain_account(
                item: chain_runtime::OnChainInstitutionAccount,
                scope_by_cid: &BTreeMap<String, (String, Option<String>)>,
            ) -> Result<ChainAccountProjection, String> {
                let cid_number = String::from_utf8(item.cid_number)
                    .map_err(|_| "chain account cid_number must be utf-8".to_string())?;
                let account_name = String::from_utf8(item.account_name)
                    .map_err(|_| format!("chain account {cid_number} account_name must be utf-8"))?;
                let Some((province_code, city_code)) = scope_by_cid.get(cid_number.as_str()) else {
                    return Err(format!(
                        "chain account {cid_number}/{account_name} has no chain institution"
                    ));
                };
                Ok(ChainAccountProjection {
                    cid_number,
                    province_code: province_code.clone(),
                    city_code: city_code.clone(),
                    account_name,
                    account_id: format!("0x{}", hex::encode(item.account_id)),
                })
            }

            fn education_type_for_code(institution_code: &str) -> Option<&'static str> {
                match institution_code {
                    "NED" => Some(EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE),
                    "CEDU" => Some(EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE),
                    _ => None,
                }
            }



            fn trim_institution_code(raw: &[u8]) -> Result<String, String> {
                let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
                let code = std::str::from_utf8(&raw[..end])
                    .map_err(|_| "chain institution_code must be ascii".to_string())?
                    .trim()
                    .to_string();
                if code.is_empty() {
                    return Err("chain institution_code is empty".to_string());
                }
                Ok(code)
            }

            fn assert_no_duplicate_chain_cids(
                institutions: &[ChainInstitutionProjection],
            ) -> Result<(), String> {
                let mut seen = BTreeSet::new();
                for item in institutions {
                    if !seen.insert(item.cid_number.as_str()) {
                        return Err(format!(
                            "duplicate chain public institution {}",
                            item.cid_number
                        ));
                    }
                }
                Ok(())
            }
        }
    }
    pub mod event_parser {
        //! 动态解码链上余额变动事件，转换为可持久化交易记录。 / Dynamically decode the balance change events on the chain and convert them into persistent transaction records.

        use chrono::{DateTime, TimeZone, Utc};
        use codec::Decode;
        use subxt::events::{EventDetails, Phase};
        use subxt::ext::scale_value::{At, Composite, Value};
        use subxt::PolkadotConfig;

        use super::db::TxRecordInsert;

        /// 将链上 32 字节 AccountId 规范化为全仓唯一账户标识。 / Normalize the 32-byte AccountId on the chain as a unique account identification for the whole warehouse.
        fn account_id_text(bytes: &[u8; 32]) -> String {
            format!("0x{}", hex::encode(bytes))
        }

        /// 从 subxt scale_value::Value 提取 32 字节 AccountId。 / Extract 32-byte AccountId from subxt scale_value::Value.
        ///
        /// AccountId 在 scale-value 中通常表示为一个包含 32 个 u8 primitive 的 unnamed composite。 / AccountId is usually represented by an unnamed composite containing 32 u8 primitives in scale-value.
        fn extract_account_id<T>(val: &Value<T>) -> Option<[u8; 32]> {
            // 尝试从 composite 中提取 32 字节 / Try to extract 32 bytes from composite
            match &val.value {
                subxt::ext::scale_value::ValueDef::Composite(composite) => {
                    extract_bytes_from_composite(composite)
                }
                _ => None,
            }
        }

        /// 从 Composite 提取 32 字节。 / Extract 32 bytes from Composite.
        fn extract_bytes_from_composite<T>(composite: &Composite<T>) -> Option<[u8; 32]> {
            byte_sequence(composite)?.try_into().ok()
        }

        /// scale-value 保留 AccountId32/BoundedVec 单字段包装；只解包真实单字段 composite。 / Scale-value retains AccountId32/BoundedVec single-field packaging; only unpacks the real single-field composite.
        fn byte_sequence<T>(composite: &Composite<T>) -> Option<Vec<u8>> {
            let values: Vec<_> = composite.values().collect();
            if values.len() == 1 {
                if let subxt::ext::scale_value::ValueDef::Composite(inner) = &values[0].value {
                    return byte_sequence(inner);
                }
            }
            values
                .into_iter()
                .map(|value| u8::try_from(value.as_u128()?).ok())
                .collect()
        }

        /// 从 subxt Value 提取 u128 金额。 / Withdraw the amount of u128 from subxt Value.
        fn extract_balance<T>(val: &Value<T>) -> Option<u128> {
            val.as_u128()
        }

        /// 从事件字段(BoundedVec<u8> = u8 序列 Composite)提取 CID 号字符串。 / Extract the CID number string from the event field (BoundedVec<u8> = u8 sequence Composite).
        fn extract_cid_number<T>(val: &Value<T>) -> Option<String> {
            match &val.value {
                subxt::ext::scale_value::ValueDef::Composite(composite) => {
                    String::from_utf8(byte_sequence(composite)?).ok()
                }
                _ => None,
            }
        }

        use onpsql::institution::registry_projection::EntityKind;

        #[derive(Debug, Default, PartialEq, Eq)]
        pub struct EntityEvents {
            pub citizens: Vec<String>,
            pub institutions: Vec<String>,
            pub deregistered: Vec<(EntityKind, String)>,
        }

        /// 一次扫描收集常规投影及精确的注销目标，损坏事件必须阻止游标前移。
        pub fn collect_entity_projection_cids(
            events: &subxt::events::Events<PolkadotConfig>,
        ) -> Result<EntityEvents, String> {
            let mut batch = EntityEvents::default();
            let mut decoded = 0u32;
            let mut cursor = events.bytes();
            if !cursor.is_empty() {
                codec::Compact::<u32>::decode(&mut cursor)
                    .map_err(|e| format!("decode event count failed: {e}"))?;
            }
            let mut consumed = events.bytes().len() - cursor.len();
            for event_result in events.iter() {
                decoded += 1;
                let event = event_result.map_err(|e| format!("decode entity event failed: {e}"))?;
                consumed += event.bytes().len();
                let pallet = event.pallet_name();
                let kind = match (pallet, event.variant_name()) {
                    ("Identity", "CidDeregistered") => Some(EntityKind::Citizen),
                    ("PublicEntity", "InstitutionDeregistered") => Some(EntityKind::Public),
                    ("PrivateEntity", "InstitutionDeregistered") => Some(EntityKind::Private),
                    _ => None,
                };
                if kind.is_none() && !matches!(pallet, "Identity" | "PrivateEntity") {
                    continue;
                }
                let fields = event.field_values().map_err(|e| format!("decode entity fields failed: {e}"))?;
                let Some(value) = fields.at("cid_number") else {
                    if kind.is_some() {
                        return Err("missing deregistered CID event field".into());
                    }
                    continue;
                };
                let cid = extract_cid_number(value).ok_or("invalid entity CID event field")?;
                if let Some(kind) = kind {
                    use genesis::cid::{code, number::parse_cid_number_parts};
                    let parts = parse_cid_number_parts(&cid).map_err(str::to_owned)?;
                    if cid.trim() != cid || (kind == EntityKind::Citizen) != code::is_person_code(&parts.institution)
                        || code::is_personal_code(&parts.institution)
                    {
                        return Err("invalid deregistered CID kind".into());
                    }
                    batch.deregistered.push((kind, cid.clone()));
                }
                match pallet {
                    "Identity" => batch.citizens.push(cid),
                    "PrivateEntity" => batch.institutions.push(cid),
                    _ => {}
                }
            }
            if decoded != events.len() || consumed != events.bytes().len() {
                return Err("entity event count does not match encoded vector".into());
            }
            batch.citizens.sort_unstable();
            batch.citizens.dedup();
            batch.institutions.sort_unstable();
            batch.institutions.dedup();
            batch.deregistered.sort_unstable();
            batch.deregistered.dedup();
            Ok(batch)
        }

        /// 数据库金额必须可无损表示；越界视为解析错误，禁止截断金额后推进进度。 / The amount of the database must be represented without loss; crossing the boundary is considered as an analysis error, and it is forbidden to advance the progress after cutting off the amount.
        fn balance_to_i64(amount: u128) -> Option<i64> {
            i64::try_from(amount).ok()
        }

        /// 解析一个区块的所有事件，返回需要写入的交易记录。 / Parse all the events in a block and return the transaction records that need to be written.
        pub(crate) fn parse_block_events(
            events: &subxt::events::Events<PolkadotConfig>,
            block_number: i64,
            block_timestamp_ms: Option<u64>,
        ) -> Result<Vec<TxRecordInsert>, String> {
            let block_ts = block_timestamp_ms
                .map(|ms| {
                    let ms = i64::try_from(ms).map_err(|_| "block timestamp exceeds database capacity")?;
                    Utc.timestamp_millis_opt(ms)
                        .single()
                        .ok_or("invalid block timestamp")
                })
                .transpose()?;

            let mut records = Vec::new();

            let mut decoded = 0u32;
            // 从真实字节解码长度前缀；Subxt的零事件回退不能吞掉损坏前缀。 / Decode the length prefix from the real byte; the zero event return of Subxt cannot swallow the damaged prefix.
            let mut cursor = events.bytes();
            if !cursor.is_empty() {
                codec::Compact::<u32>::decode(&mut cursor)
                    .map_err(|e| format!("decode event count failed: {e}"))?;
            }
            let mut consumed = events.bytes().len() - cursor.len();
            for (event_index, event_result) in events.iter().enumerate() {
                decoded += 1;
                let event = event_result.map_err(|error| {
                    format!(
                        "decode indexed event failed at block {block_number} event {event_index}: {error}"
                    )
                })?;

                consumed += event.bytes().len();
                let pallet = event.pallet_name();
                let variant = event.variant_name();
                let ext_idx = match event.phase() {
                    Phase::ApplyExtrinsic(i) => {
                        Some(i16::try_from(i).map_err(|_| "extrinsic index exceeds database capacity")?)
                    }
                    _ => None,
                };

                if let Some(mut rec) =
                    match_event(pallet, variant, &event, block_number, ext_idx, block_ts)?
                {
                    rec.event_index =
                        i16::try_from(event_index).map_err(|_| "event index exceeds database capacity")?;
                    records.push(rec);
                }
            }

            if decoded != events.len() || consumed != events.bytes().len() {
                return Err("indexed event count does not match encoded vector".into());
            }
            Ok(records)
        }

        /// 匹配单个事件，返回 Some(TxRecordInsert) 如果是余额变动事件。 / Match a single event and return Some(TxRecordInsert) if it is a balance change event.
        fn match_event(
            pallet: &str,
            variant: &str,
            event: &EventDetails<PolkadotConfig>,
            block_number: i64,
            extrinsic_index: Option<i16>,
            block_ts: Option<DateTime<Utc>>,
        ) -> Result<Option<TxRecordInsert>, String> {
            // 无关事件无需解析字段；已登记事件的字段缺失、类型错误或越界必须失败。 / Unrelated events do not need to parse fields; registered events must fail if the fields are missing, type incorrect or cross-boundary.
            if !matches!(
                (pallet, variant),
                ("Balances", "Transfer" | "Withdraw" | "Deposit")
                    | ("FullnodeIssue", "FullnodeIssuanceIssued")
                    | ("PrbBankIssue", "ProvincialBankInterestMinted")
                    | ("ResolutionIssue", "ResolutionIssuanceExecuted")
                    | ("CitizenIssue", "CertificationRewardIssued")
                    | ("Multisig", "TransferExecuted")
                    | ("Personal", "PersonalCreated" | "PersonalClosed" | "TransferExecuted")
                    | ("Destroy", "DestroyExecuted")
            ) {
                return Ok(None);
            }
            let fields = event
                .field_values()
                .map_err(|error| format!("decode {pallet}::{variant} fields failed: {error}"))?;
            let record = (|| -> Option<TxRecordInsert> {
                match (pallet, variant) {
                    // pallet_balances 模块，索引为 2。 / ─── pallet_balances (index 2) ──────────────────────────────
                    ("Balances", "Transfer") => {
                        let from = fields.at("from").and_then(extract_account_id)?;
                        let to = fields.at("to").and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "transfer",
                            sender_account_id: Some(account_id_text(&from)),
                            recipient_account_id: Some(account_id_text(&to)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }
                    ("Balances", "Withdraw") => {
                        let who = fields.at("who").and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "fee_withdraw",
                            sender_account_id: Some(account_id_text(&who)),
                            recipient_account_id: None,
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }
                    ("Balances", "Deposit") => {
                        let who = fields.at("who").and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "fee_deposit",
                            sender_account_id: None,
                            recipient_account_id: Some(account_id_text(&who)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }

                    // fullnodeissue 模块，索引为 6。 / ─── fullnodeissue (index 6) ──────────────────────────
                    ("FullnodeIssue", "FullnodeIssuanceIssued") => {
                        let wallet = fields
                            .at("reward_account_id")
                            .and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "block_reward",
                            sender_account_id: None,
                            recipient_account_id: Some(account_id_text(&wallet)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }

                    // prbbankissue 模块，索引为 5。 / ─── prbbankissue (index 5) ─────────────────────
                    ("PrbBankIssue", "ProvincialBankInterestMinted") => {
                        let account = fields.at("account_id").and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "bank_interest",
                            sender_account_id: None,
                            recipient_account_id: Some(account_id_text(&account)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }

                    // resolutionissue 模块，索引为 8。 / ─── resolutionissue (index 8) ──────────────────────
                    ("ResolutionIssue", "ResolutionIssuanceExecuted") => {
                        let total = fields.at("total_amount").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "gov_issuance",
                            sender_account_id: None,
                            recipient_account_id: None,
                            amount_fen: balance_to_i64(total)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }

                    // citizenissue 模块，索引为 11。 / ─── citizenissue (index 11) ───────────────────
                    ("CitizenIssue", "CertificationRewardIssued") => {
                        let who = fields.at("account_id").and_then(extract_account_id)?;
                        let reward = fields.at("reward").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "lightnode_reward",
                            sender_account_id: None,
                            recipient_account_id: Some(account_id_text(&who)),
                            amount_fen: balance_to_i64(reward)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }

                    // multisig_transfer 模块，索引为 19。 / ─── multisig_transfer (index 19) ────────────────────────
                    ("Multisig", "TransferExecuted") => {
                        let beneficiary = fields
                            .at("beneficiary_account_id")
                            .and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        let fee = fields.at("fee").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "proposal_transfer",
                            sender_account_id: None,
                            recipient_account_id: Some(account_id_text(&beneficiary)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: Some(balance_to_i64(fee)?),
                            block_timestamp: block_ts,
                        })
                    }

                    ("Personal", "TransferExecuted") => {
                        let source = fields.at("funding_account_id").and_then(extract_account_id)?;
                        let beneficiary = fields.at("beneficiary_account_id").and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        let fee = fields.at("fee").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number, extrinsic_index, event_index: 0,
                            tx_type: "proposal_transfer",
                            sender_account_id: Some(account_id_text(&source)),
                            recipient_account_id: Some(account_id_text(&beneficiary)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: Some(balance_to_i64(fee)?),
                            block_timestamp: block_ts,
                        })
                    }

                    // personal 模块，索引为 7。 / ─── personal (index 7) ──────────────────────────
                    // 个人多签创建/关闭按 Runtime 的真实事件名读取; / Personal multi-sign creation/close reading by the real event name of Runtime;
                    // 机构多签的创建/关闭事件名为 InstitutionCreated/InstitutionClosed,本 indexer 不收录。 / The name of the creation/closure event of the institution's multi-sign is InstitutionCreated/InstitutionClosed, and this indexer is not included.
                    ("Personal", "PersonalCreated") => {
                        let multisig = fields.at("account_id").and_then(extract_account_id)?;
                        let creator = fields
                            .at("creator_account_id")
                            .and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        let fee = fields.at("fee").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "institution_multisig_create",
                            sender_account_id: Some(account_id_text(&creator)),
                            recipient_account_id: Some(account_id_text(&multisig)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: Some(balance_to_i64(fee)?),
                            block_timestamp: block_ts,
                        })
                    }
                    ("Personal", "PersonalClosed") => {
                        let multisig = fields.at("account_id").and_then(extract_account_id)?;
                        let beneficiary = fields
                            .at("beneficiary_account_id")
                            .and_then(extract_account_id)?;
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        let fee = fields.at("fee").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "institution_multisig_close",
                            sender_account_id: Some(account_id_text(&multisig)),
                            recipient_account_id: Some(account_id_text(&beneficiary)),
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: Some(balance_to_i64(fee)?),
                            block_timestamp: block_ts,
                        })
                    }

                    // destroy 模块，索引为 14。 / ─── destroy (index 14) ───────────────────────
                    ("Destroy", "DestroyExecuted") => {
                        let amount = fields.at("amount").and_then(extract_balance)?;
                        Some(TxRecordInsert {
                            block_number,
                            extrinsic_index,
                            event_index: 0,
                            tx_type: "fund_destroy",
                            sender_account_id: None,
                            recipient_account_id: None,
                            amount_fen: balance_to_i64(amount)?,
                            fee_fen: None,
                            block_timestamp: block_ts,
                        })
                    }

                    _ => None,
                }
            })();
            record.map(Some).ok_or_else(|| {
                format!("invalid required fields in {pallet}::{variant} at block {block_number}")
            })
        }

        #[cfg(test)]
        #[allow(clippy::unwrap_used)]
        mod tests {
            indexer_tests!(indexer_event_parser);
        }
    }
    pub mod worker {
        //! Indexer 后台 worker：持续订阅链上区块，解析事件，写入数据库。 / Indexer background worker: continuously subscribe to blocks on the chain, parse events, and write to the database.

        use std::time::Duration;

        use subxt::backend::legacy::LegacyRpcMethods;
        use subxt::ext::scale_value::At;
        use subxt::{OnlineClient, PolkadotConfig};
        use tracing::{error, info, warn};

        use nodeon::Db;

        use super::db;
        use super::event_parser;

        /// 联邦注册局拥有唯一的全链公开交易索引。
        pub async fn indexer_worker(db_pool: Db) {
            let ws_url = match nodeon::chain_url::chain_ws_url() {
                Ok(url) => url,
                Err(err) => {
                    warn!("indexer disabled: {err}");
                    return;
                }
            };

            info!(url = %ws_url, "indexer worker starting");

            // 带 backoff 的重连循环 / Reconnection cycle with backoff
            let mut backoff_secs = 2u64;
            loop {
                match run_indexer_loop(&ws_url, &db_pool).await {
                    Ok(()) => {
                        info!("indexer loop exited normally, restarting in {backoff_secs}s");
                    }
                    Err(err) => {
                        // 链节点未启动是允许的降级状态,只提示后台索引稍后重试。 / If the chain node is not started, it is a allowed downgrade state, and only prompts the background index to try again later.
                        if err.contains("connect rpc") {
                            warn!(
                                error = %err,
                                retry_in = backoff_secs,
                                "indexer chain rpc unavailable, will retry"
                            );
                        } else {
                            error!(
                                error = %err,
                                retry_in = backoff_secs,
                                "indexer loop failed, will retry"
                            );
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(60);
            }
        }

        /// 主索引循环：连接链，追赶历史区块，然后订阅新区块。 / Main index loop: connect the chain, catch up with the historical block, and then subscribe to the new block.
        async fn run_indexer_loop(ws_url: &str, db_pool: &Db) -> Result<(), String> {
            let rpc_client = nodeon::chain_url::rpc_client(ws_url)
                .await
                .map_err(|e| format!("connect rpc: {e}"))?;
            let rpc = LegacyRpcMethods::<PolkadotConfig>::new(rpc_client.clone());
            let client = OnlineClient::<PolkadotConfig>::from_rpc_client(rpc_client)
                .await
                .map_err(|e| format!("connect to chain: {e}"))?;

            info!("indexer connected to chain");

            let genesis = format!("{:#x}", client.genesis_hash());
            db_pool.with_client(|conn| db::ensure_indexer_chain(conn, &genesis))?;

            // 读取已核实的当前索引进度 / Read the verified current index progress
            let last_indexed = db_pool.with_client(db::read_last_indexed_block)?;
            info!(last_indexed_block = last_indexed, "indexer resuming");

            // 获取链上最新已最终化区块 / Get the latest finalized block on the chain
            let finalized_hash = rpc
                .chain_get_finalized_head()
                .await
                .map_err(|e| format!("fetch finalized head: {e}"))?;
            let finalized_header = rpc
                .chain_get_header(Some(finalized_hash))
                .await
                .map_err(|e| format!("fetch finalized header: {e}"))?
                .ok_or("finalized header not found")?;
            let latest_number = i64::from(finalized_header.number);
            if last_indexed > latest_number {
                return Err("wallet index progress is ahead of finalized chain".into());
            }
            info!(latest_finalized = latest_number, "chain tip");

            // 追赶历史区块 / Catch up with the historical block
            let mut next_block = last_indexed + 1;
            if next_block <= latest_number {
                info!(
                    from = next_block,
                    to = latest_number,
                    "catching up historical blocks"
                );
            }
            while next_block <= latest_number {
                let hash = rpc
                    .chain_get_block_hash(Some((next_block as u32).into()))
                    .await
                    .map_err(|e| format!("fetch block hash #{next_block}: {e}"))?
                    .ok_or_else(|| format!("block #{next_block} not found"))?;
                process_block_at_hash(&client, db_pool, next_block, hash, &genesis).await?;
                if next_block % 1000 == 0 {
                    info!(block = next_block, "indexer catch-up progress");
                }
                next_block += 1;
            }

            info!("indexer caught up, subscribing to new blocks");

            // 订阅已最终化的区块 / Subscribe to the finalized block
            let mut block_sub = client
                .blocks()
                .subscribe_finalized()
                .await
                .map_err(|e| format!("subscribe finalized blocks: {e}"))?;

            loop {
                let block = match block_sub.next().await {
                    Some(Ok(b)) => b,
                    Some(Err(e)) => return Err(format!("block subscription: {e}")),
                    None => return Err("block subscription ended unexpectedly".to_string()),
                };
                let block_num = block.number() as i64;

                // 跳过已索引的区块 / Skip the indexed blocks
                let current_last = db_pool.with_client(db::read_last_indexed_block)?;
                if block_num <= current_last {
                    continue;
                }

                // 按顺序处理缺失的区块 / Process the missing blocks in order
                let mut n = current_last + 1;
                while n < block_num {
                    let hash = rpc
                        .chain_get_block_hash(Some((n as u32).into()))
                        .await
                        .map_err(|e| format!("fetch block hash #{n}: {e}"))?
                        .ok_or_else(|| format!("block #{n} not found"))?;
                    process_block_at_hash(&client, db_pool, n, hash, &genesis).await?;
                    n += 1;
                }

                // 处理当前区块（已有 block 对象） / Handle the current block (already block object)
                let events = block
                    .events()
                    .await
                    .map_err(|e| format!("fetch events #{block_num}: {e}"))?;
                let block_ts = extract_block_timestamp_from_block(&block).await;
                let records = event_parser::parse_block_events(&events, block_num, block_ts)?;
                db_pool.with_client(|conn| {
                    db::insert_block_records(
                        conn,
                        block_num,
                        &genesis,
                        &format!("{:#x}", block.hash()),
                        &format!("{:#x}", block.header().parent_hash),
                        &records,
                    )
                })?;
            }
        }

        /// 通过 block hash 处理单个区块。 / Handle a single block through block hash.
        async fn process_block_at_hash(
            client: &OnlineClient<PolkadotConfig>,
            db_pool: &Db,
            block_number: i64,
            block_hash: subxt::utils::H256,
            genesis: &str,
        ) -> Result<(), String> {
            let block = client
                .blocks()
                .at(block_hash)
                .await
                .map_err(|e| format!("fetch block #{block_number}: {e}"))?;

            let events = block
                .events()
                .await
                .map_err(|e| format!("fetch events #{block_number}: {e}"))?;

            let block_ts = extract_block_timestamp_from_block(&block).await;
            let records = event_parser::parse_block_events(&events, block_number, block_ts)?;
            db_pool.with_client(|conn| {
                db::insert_block_records(
                    conn,
                    block_number,
                    genesis,
                    &format!("{block_hash:#x}"),
                    &format!("{:#x}", block.header().parent_hash),
                    &records,
                )
            })?;

            Ok(())
        }

        /// 绑定后无需等断链或新区块；独立投影循环每五秒重新确认当前绑定和持久游标。 / After binding, there is no need to wait for the broken chain or new block; the independent projection loop reconfirms the current binding and persistent cursor every five seconds.

        /// 从区块的 extrinsics 中提取 Timestamp::set 的值。 / Extract the value of Timestamp::set from the extrinsics of the block.
        async fn extract_block_timestamp_from_block(
            block: &subxt::blocks::Block<PolkadotConfig, OnlineClient<PolkadotConfig>>,
        ) -> Option<u64> {
            use subxt::ext::scale_value::Value;

            let extrinsics = block.extrinsics().await.ok()?;
            for ext in extrinsics.iter() {
                let pallet = ext.pallet_name().ok()?;
                let variant = ext.variant_name().ok()?;
                if pallet == "Timestamp" && variant == "set" {
                    if let Ok(fields) = ext.field_values() {
                        let now_val: Option<&Value<u32>> = fields.at("now");
                        return now_val.and_then(|v| v.as_u128()).map(|v| v as u64);
                    }
                }
            }
            None
        }

        /// 公共绑定机构每五秒刷新，与注册局模块是否装载无关。 / The public binding agency refreshes every five seconds, regardless of whether the registry module is loaded.
        pub async fn bound_institution_projection_worker(db: Db) {
            loop {
                if let Err(error) = nodeon::institutions::refresh_bound_institution(&db).await {
                    warn!(error = %error, "bound institution projection paused");
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }

    pub use worker::{bound_institution_projection_worker, indexer_worker};

    pub fn init_chain_genesis_hash_blocking() -> Result<(), String> {
        let rt = tokio::runtime::Runtime::new()
            .map_err(|e| format!("build chain genesis init runtime failed: {e}"))?;
        rt.block_on(nodeon::chain_runtime::init_genesis_hash_from_chain())
    }

    pub fn log_gov_projection_report(
        label: &'static str,
        report: &db::government::GovChainProjectionReport,
    ) {
        tracing::info!(
            chain_institutions = report.chain_institutions,
            chain_accounts = report.chain_accounts,
            local_institutions = report.local_institutions,
            local_accounts = report.local_accounts,
            institution_rows_changed = report.institution_rows_changed,
            account_rows_changed = report.account_rows_changed,
            obsolete_subjects_removed = report.obsolete_subjects_removed,
            obsolete_accounts_removed = report.obsolete_accounts_removed,
            chain_genesis_hash = %report.chain_genesis_hash,
            label,
            "cid gov chain projection synced"
        );
    }
}
