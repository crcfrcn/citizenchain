// Public Citizen App routes.

#[cfg(test)]
include!("tests/client.rs");

// 组织公民App匿名只读接口的薄处理层。 / Organize the thin processing layer of the anonymous read-only interface of CitizenApp.

pub(crate) mod public_institution {
    //! 从本地链投影查询公权机构目录并返回公开字段。 / Query the directory of public authority institutions from the local chain projection and return to the public field.

    use std::collections::HashMap;

    use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
    use chrono::{DateTime, Utc};
    use serde::Serialize;

    use crate::codes::china::{city_code_by_name, province_code_by_name};
    use crate::codes::InstitutionCategory;
    use crate::indexer::db::government::{
        current_chain_projection_snapshot, current_chain_projection_version,
    };
    use crate::response::{ApiResponse, PageResult};
    use crate::*;

    /// 公民端完整公权目录过滤。 / Citizen terminal complete public power catalog filtering.
    /// CitizenApp 公民端“公权机构”必须显示: / CitizenApp citizen-side "public authority" must display:
    /// ① 链上 PublicEntity 投影出的公权机构; / 1 The public authority projected by PublicEntity on the chain;
    /// ② 上级为链上公法人的非法人。 / 2 The superior is a non-legal person who is a public legal person on the chain.
    /// 参数 $1=province_code、$2=city_code。 / Parameters $1=province_code, $2=city_code.
    const GOV_FROM_WHERE: &str = "
    FROM subject s
    LEFT JOIN government g ON g.province_code = s.province_code AND g.cid_number = s.cid_number
    LEFT JOIN subject par ON par.cid_number = s.parent_cid
    LEFT JOIN government pg ON pg.province_code = par.province_code AND pg.cid_number = par.cid_number
    WHERE s.record_kind IN ('PUBLIC', 'PRIVATE')
      AND (
            (s.record_kind = 'PUBLIC'
             AND g.source_kind = 'CHAIN'
             AND s.subject_kind = 'GOV_INSTITUTION')
            OR (s.institution_code IN ('SFGT', 'SFGP', 'UNIN')
                AND par.record_kind = 'PUBLIC'
                AND par.subject_kind = 'GOV_INSTITUTION'
                AND pg.source_kind = 'CHAIN')
          )
      AND s.province_code = $1
      AND ($2::text IS NULL OR s.city_code = $2)
";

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

    /// GET /api/app/public-institutions —— 匿名公权机构目录(keyset 翻页 + 可选增量)。 / GET /api/app/public-institutions - Directory of anonymous public institutions (keyset page turning + optional increment).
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

    /// GET /api/app/public-institutions/version —— 某省/市目录版本(增量比对用)。 / GET /api/app/public-institutions/version - a province/city catalog version (incremental comparison).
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
        let sql = format!(
            "SELECT s.cid_number,
                s.full_name, s.short_name, s.full_name_zh, s.short_name_zh, s.full_name_en, s.short_name_en, s.subject_kind,
                s.profit_kind,
                s.province_code AS province_code, s.city_code AS city_code,
                COALESCE(s.town_code, '') AS town_code,
                s.institution_code, s.parent_cid, s.legal_personality,
                (SELECT COUNT(*) FROM account a
                   WHERE a.province_code = s.province_code AND a.cid_number = s.cid_number) AS account_count,
	                s.created_at, s.family_name, s.given_name,
	                s.representative_cid, s.representative_account
	         {GOV_FROM_WHERE}
	           AND ($3::text IS NULL OR s.cid_number > $3)
	         ORDER BY s.cid_number ASC
	         LIMIT $4"
        );
        state.db.with_client(move |conn| {
            let rows = conn
                .query(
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
        let sql = format!("SELECT COUNT(*) {GOV_FROM_WHERE}");
        state.db.with_client(move |conn| {
            let row = conn
                .query_one(sql.as_str(), &[&province_code, &city_code])
                .map_err(|e| format!("public institution version query failed: {e}"))?;
            let count: i64 = row.get(0);
            Ok((projection_version, count))
        })
    }

    /// 批量查机构自定义账户名(op_tag=0x07,即非 6 保留名)。空列表短路。 / Batch check the institution's custom account name (op_tag=0x07, that is, non-6 reserved name). Empty list short circuit.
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
        let reserved: Vec<String> = crate::institutions::reserved_account_names().to_vec();
        state.db.with_client(move |conn| {
            let rows = conn
                .query(
                    "SELECT cid_number, account_name
                 FROM account
                 WHERE province_code = $1
                   AND cid_number = ANY($2)
                   AND account_name <> ALL($3)
                 ORDER BY cid_number ASC, account_name ASC",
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
        pub(crate) category: crate::codes::InstitutionCategory,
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
        pub(crate) category: crate::codes::InstitutionCategory,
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

    fn parse_category(value: &str) -> crate::codes::InstitutionCategory {
        match value {
            "GOV_INSTITUTION" => crate::codes::InstitutionCategory::GovInstitution,
            _ => crate::codes::InstitutionCategory::PrivateInstitution,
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
                .query(
                    // 行政区名字按 code 现场从 china.sqlite 派生,DTO 仍带省/市名字; / The name of the administrative district is derived from china.sqlite according to code workspace, and DTO still has the name of the province/city;
                    // 库里只存 province_code/city_code,排序也按 code(同省/市稳定有序)。 / Only province_code/city_code is stored in the library, and the sorting is also by code (stable and orderly in the same province/city).
                    "SELECT cid_number, full_name, short_name, subject_kind, province_code, city_code, full_name_zh, short_name_zh, full_name_en, short_name_en
                 FROM subject
                 WHERE record_kind IN ('PUBLIC', 'PRIVATE')
                   AND state_code = 'ACTIVE'
                   AND (
                        $1::text IS NULL
                        OR cid_number ILIKE '%' || $1 || '%'
                        OR COALESCE(full_name, '') ILIKE '%' || $1 || '%'
                        OR COALESCE(short_name, '') ILIKE '%' || $1 || '%'
                   )
                 ORDER BY province_code ASC, city_code ASC, COALESCE(short_name, '') ASC,
                          COALESCE(full_name, '') ASC, cid_number ASC
                 LIMIT $2",
                    &[&q, &limit],
                )
                .map_err(|e| format!("search institutions failed: {e}"))?;
            Ok(rows
                .iter()
                .map(|row| {
                    let province_code: String = row.get(4);
                    let city_code: Option<String> = row.get(5);
                    let (province_name, city_name, _town_name) =
                        crate::codes::china::area_display_names(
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
                    institution_account_kind_label(&cid_number, &account_name, &account.account_id).unwrap_or("named");
        let account_name = if kind == "pay" { primitives::account_derive::RESERVED_NAME_PAY_STR.to_owned() } else { account_name };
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
