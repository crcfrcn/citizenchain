//! 组织镇下地址查询及链上变更准备，复用随包行政地址真源。 / Organize the address inquiry under the town and the preparation for on-chain change, and reuse the real source of the package administrative address.

pub(crate) mod chain_call {
    //! 编码镇下地址变更的裸SCALE调用及二维码动作。 / CODE THE BARE SCALE CALL AND QR CODE ACTION OF THE ADDRESS CHANGE UNDER THE TOWN.

    use codec::{Compact, Encode};

    use onchina::codes::china::china_sqlite_hash;

    use super::{
        model::{AddressChainAction, AddressChainCallInput, AddressChainCallOutput},
        version::ADDRESS_CATALOG_VERSION,
    };

    /// Address pallet 在 runtime 中的索引。 / Address pallet index in runtime.
    pub(crate) const ADDRESS_REGISTRY_PALLET_INDEX: u8 = 33;
    pub(crate) const CALL_SET_CATALOG_VERSION: u8 = 0;
    pub(crate) const CALL_SET_ADDRESS_NAME: u8 = 1;
    pub(crate) const CALL_REMOVE_ADDRESS_NAME: u8 = 2;
    pub(crate) const CALL_SET_ADDRESS: u8 = 3;
    pub(crate) const CALL_REMOVE_ADDRESS: u8 = 4;

    fn push_vec(out: &mut Vec<u8>, value: &[u8]) {
        out.extend(Compact(value.len() as u32).encode());
        out.extend_from_slice(value);
    }

    fn required_text(value: &Option<String>, field: &str) -> Result<String, String> {
        value
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToOwned::to_owned)
            .ok_or_else(|| format!("{field} is required"))
    }

    fn parse_h256(raw: &str) -> Result<[u8; 32], String> {
        let normalized = raw.trim().strip_prefix("0x").unwrap_or(raw.trim());
        let bytes = hex::decode(normalized).map_err(|e| format!("catalog_hash hex invalid: {e}"))?;
        if bytes.len() != 32 {
            return Err("catalog_hash must be 32 bytes hex".to_string());
        }
        let mut out = [0_u8; 32];
        out.copy_from_slice(&bytes);
        Ok(out)
    }

    fn action_code(call_index: u8) -> u16 {
        onchina::institutions::chain_action_code(ADDRESS_REGISTRY_PALLET_INDEX, call_index)
    }

    fn output(
        call_index: u8,
        call_data: Vec<u8>,
        review_title: &'static str,
    ) -> AddressChainCallOutput {
        AddressChainCallOutput {
            action: action_code(call_index),
            pallet_index: ADDRESS_REGISTRY_PALLET_INDEX,
            call_index,
            call_data_hex: format!("0x{}", hex::encode(call_data)),
            review_title,
        }
    }

    pub(crate) fn build_address_chain_call(
        actor_cid_number: &str,
        input: &AddressChainCallInput,
    ) -> Result<AddressChainCallOutput, String> {
        if actor_cid_number.is_empty()
            || actor_cid_number.len() > primitives::core_const::CID_NUMBER_MAX_BYTES as usize
        {
            return Err("actor_cid_number is invalid".to_string());
        }
        let actor_role_code = input.actor_role_code.trim();
        if actor_role_code.is_empty() || actor_role_code.len() > 64 {
            return Err("actor_role_code is invalid".to_string());
        }
        let mut out = Vec::new();
        out.push(ADDRESS_REGISTRY_PALLET_INDEX);
        let call_index = match input.action {
            AddressChainAction::SetCatalogVersion => CALL_SET_CATALOG_VERSION,
            AddressChainAction::SetAddressName => CALL_SET_ADDRESS_NAME,
            AddressChainAction::RemoveAddressName => CALL_REMOVE_ADDRESS_NAME,
            AddressChainAction::SetAddress => CALL_SET_ADDRESS,
            AddressChainAction::RemoveAddress => CALL_REMOVE_ADDRESS,
        };
        out.push(call_index);
        push_vec(&mut out, actor_cid_number.as_bytes());
        push_vec(&mut out, actor_role_code.as_bytes());

        match input.action {
            AddressChainAction::SetCatalogVersion => {
                let catalog_version = input
                    .catalog_version
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .unwrap_or(ADDRESS_CATALOG_VERSION);
                let catalog_hash = match input.catalog_hash.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => parse_h256(raw)?,
                    _ => parse_h256(china_sqlite_hash()?.as_str())?,
                };
                push_vec(&mut out, catalog_version.as_bytes());
                out.extend_from_slice(&catalog_hash);
                Ok(output(call_index, out, "设置地址库版本"))
            }
            AddressChainAction::SetAddressName => {
                let province_code = required_text(&input.province_code, "province_code")?;
                let city_code = required_text(&input.city_code, "city_code")?;
                let town_code = required_text(&input.town_code, "town_code")?;
                let address_name_code = required_text(&input.address_name_code, "address_name_code")?;
                let address_name = required_text(&input.address_name, "address_name")?;
                push_vec(&mut out, province_code.as_bytes());
                push_vec(&mut out, city_code.as_bytes());
                push_vec(&mut out, town_code.as_bytes());
                push_vec(&mut out, address_name_code.as_bytes());
                push_vec(&mut out, address_name.as_bytes());
                Ok(output(call_index, out, "设置镇下地址名称"))
            }
            AddressChainAction::RemoveAddressName => {
                let province_code = required_text(&input.province_code, "province_code")?;
                let city_code = required_text(&input.city_code, "city_code")?;
                let town_code = required_text(&input.town_code, "town_code")?;
                let address_name_code = required_text(&input.address_name_code, "address_name_code")?;
                push_vec(&mut out, province_code.as_bytes());
                push_vec(&mut out, city_code.as_bytes());
                push_vec(&mut out, town_code.as_bytes());
                push_vec(&mut out, address_name_code.as_bytes());
                Ok(output(call_index, out, "删除镇下地址名称"))
            }
            AddressChainAction::SetAddress => {
                let province_code = required_text(&input.province_code, "province_code")?;
                let city_code = required_text(&input.city_code, "city_code")?;
                let town_code = required_text(&input.town_code, "town_code")?;
                let address_name_code = required_text(&input.address_name_code, "address_name_code")?;
                let address_local_no = input
                    .address_local_no
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("");
                let address_detail = input.address_detail.as_deref().map(str::trim).unwrap_or("");
                push_vec(&mut out, province_code.as_bytes());
                push_vec(&mut out, city_code.as_bytes());
                push_vec(&mut out, town_code.as_bytes());
                push_vec(&mut out, address_name_code.as_bytes());
                push_vec(&mut out, address_local_no.as_bytes());
                push_vec(&mut out, address_detail.as_bytes());
                Ok(output(call_index, out, "设置完整地址"))
            }
            AddressChainAction::RemoveAddress => {
                let province_code = required_text(&input.province_code, "province_code")?;
                let city_code = required_text(&input.city_code, "city_code")?;
                let town_code = required_text(&input.town_code, "town_code")?;
                let address_name_code = required_text(&input.address_name_code, "address_name_code")?;
                let address_local_no = input
                    .address_local_no
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("");
                let address_detail = input.address_detail.as_deref().map(str::trim).unwrap_or("");
                push_vec(&mut out, province_code.as_bytes());
                push_vec(&mut out, city_code.as_bytes());
                push_vec(&mut out, town_code.as_bytes());
                push_vec(&mut out, address_name_code.as_bytes());
                push_vec(&mut out, address_local_no.as_bytes());
                push_vec(&mut out, address_detail.as_bytes());
                Ok(output(call_index, out, "删除完整地址"))
            }
        }
    }
}
pub(crate) mod handler {
    //! 校验管理员地址范围并处理地址列表和变更签名准备。 / Check the address range of the administrator and process the address list and change the signature preparation.

    #![allow(clippy::result_large_err)]

    use axum::{
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };

    use crate::{api_error, authentication::login::AdminAuthContext, require_admin_any, AppState};
    use onchina::codes::china::{city_code_by_name, province_code_by_name, town_exists};
    use onchina::response::ApiResponse;

    use super::{
        chain_call::build_address_chain_call,
        model::{AddressChainCallInput, AddressScopeQuery},
        repo,
    };

    fn ok<T: serde::Serialize>(data: T) -> axum::response::Response {
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data,
        })
        .into_response()
    }

    fn ensure_code_scope(
        ctx: &AdminAuthContext,
        province_code: &str,
        city_code: &str,
    ) -> Result<(), axum::response::Response> {
        let scope = onchina::authorization::get_visible_scope(ctx);
        let Some(scope_province_name) = scope.provinces.iter().find(|name| {
            province_code_by_name(name).is_some_and(|code| code.eq_ignore_ascii_case(province_code))
        }) else {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "province out of current admin scope"));
        };
        if let Some(scope_city_name) = ctx.scope_city_name.as_deref() {
            let Some(scope_city_code) = city_code_by_name(scope_province_name, scope_city_name) else {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    1003,
                    "admin city scope invalid",
                ));
            };
            if !scope_city_code.eq_ignore_ascii_case(city_code) {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    1003,
                    "city out of current admin scope",
                ));
            }
        }
        Ok(())
    }

    fn checked_scope(
        ctx: &AdminAuthContext,
        query: &AddressScopeQuery,
    ) -> Result<(String, String, String), axum::response::Response> {
        let province_code = query.province_code.trim().to_string();
        let city_code = query.city_code.trim().to_string();
        let town_code = query.town_code.trim().to_string();
        if province_code.is_empty() || city_code.is_empty() || town_code.is_empty() {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "province_code, city_code and town_code are required",
            ));
        }
        ensure_code_scope(ctx, &province_code, &city_code)?;
        if !town_exists(&province_code, &city_code, &town_code) {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "town not found"));
        }
        Ok((province_code, city_code, town_code))
    }

    pub(crate) async fn list_address_names(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<AddressScopeQuery>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = onchina::authorization::rules::ensure_registry_admin(&ctx) {
            return resp;
        }
        let (province_code, city_code, town_code) = match checked_scope(&ctx, &query) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        match repo::list_address_names(
            &province_code,
            &city_code,
            &town_code,
            query.page_size,
            query.cursor,
            query.q.as_deref().unwrap_or("").trim(),
        ) {
            Ok(page) => ok(page),
            Err(err) => {
                tracing::warn!(error = %err, "address name query failed");
                api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    "address name query failed",
                )
            }
        }
    }

    pub(crate) async fn list_addresses(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<AddressScopeQuery>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = onchina::authorization::rules::ensure_registry_admin(&ctx) {
            return resp;
        }
        let (province_code, city_code, town_code) = match checked_scope(&ctx, &query) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some(address_name_code) = query
            .address_name_code
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "address_name_code is required",
            );
        };
        match repo::list_addresses(
            &province_code,
            &city_code,
            &town_code,
            address_name_code,
            query.page_size,
            query.cursor,
            query.q.as_deref().unwrap_or("").trim(),
        ) {
            Ok(page) => ok(page),
            Err(err) => {
                tracing::warn!(error = %err, "address query failed");
                api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    "address query failed",
                )
            }
        }
    }

    pub(crate) async fn prepare_chain_call(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<AddressChainCallInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = onchina::authorization::rules::ensure_registry_admin(&ctx) {
            return resp;
        }
        // 链上写(PasskeyColdSign 档):本入口产出待冷签的地址上链 call, / On-chain writing (PasskeyColdSign file): this input output to be cold signed address on the chain call,
        // 不经冷签会话表,拿不到 PasskeyProof 的类型约束,故在此显式断言。 / Without the cold signature session table, the type constraint of PasskeyProof cannot be get, so assertions are explicitly asserted here.
        if let Err(resp) = onchina::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            ctx.account_id.as_str(),
        ) {
            return resp;
        }
        if let (Some(province_code), Some(city_code)) = (&input.province_code, &input.city_code) {
            if let Err(resp) = ensure_code_scope(&ctx, province_code.trim(), city_code.trim()) {
                return resp;
            }
        }
        let actor_cid_number = match crate::citizens::chain_identity::active_registry_cid_number(&state)
        {
            Ok(cid_number) => cid_number,
            Err(resp) => return resp,
        };
        match build_address_chain_call(&actor_cid_number, &input) {
            Ok(output) => ok(output),
            Err(err) => api_error(StatusCode::BAD_REQUEST, 1001, err.as_str()),
        }
    }
}
pub(crate) mod model {
    //! 定义地址范围查询、名称列表和地址变更接口模型。 / Define the address range query, name list and address change interface model.

    use serde::{Deserialize, Serialize};

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AddressScopeQuery {
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) town_code: String,
        pub(crate) address_name_code: Option<String>,
        pub(crate) cursor: Option<usize>,
        pub(crate) page_size: Option<usize>,
        pub(crate) q: Option<String>,
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AddressNameRow {
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) town_code: String,
        pub(crate) address_name_code: String,
        pub(crate) address_name: String,
        pub(crate) address_count: i64,
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AddressRow {
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) town_code: String,
        pub(crate) address_name_code: String,
        pub(crate) address_name: String,
        pub(crate) address_local_no: String,
        pub(crate) address_detail: String,
        pub(crate) sort_order: i64,
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AddressPage<T: Serialize> {
        pub(crate) items: Vec<T>,
        pub(crate) page_size: usize,
        pub(crate) next_cursor: Option<usize>,
        pub(crate) has_more: bool,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum AddressChainAction {
        SetCatalogVersion,
        SetAddressName,
        RemoveAddressName,
        SetAddress,
        RemoveAddress,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AddressChainCallInput {
        pub(crate) actor_role_code: String,
        pub(crate) action: AddressChainAction,
        #[serde(default)]
        pub(crate) catalog_version: Option<String>,
        #[serde(default)]
        pub(crate) catalog_hash: Option<String>,
        #[serde(default)]
        pub(crate) province_code: Option<String>,
        #[serde(default)]
        pub(crate) city_code: Option<String>,
        #[serde(default)]
        pub(crate) town_code: Option<String>,
        #[serde(default)]
        pub(crate) address_name_code: Option<String>,
        #[serde(default)]
        pub(crate) address_name: Option<String>,
        #[serde(default)]
        pub(crate) address_local_no: Option<String>,
        #[serde(default)]
        pub(crate) address_detail: Option<String>,
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AddressChainCallOutput {
        pub(crate) action: u16,
        pub(crate) pallet_index: u8,
        pub(crate) call_index: u8,
        pub(crate) call_data_hex: String,
        pub(crate) review_title: &'static str,
    }
}
pub(crate) mod repo {
    //! 从随包行政区划库分页查询镇下地址和名称。 / Query the address and name of the town from the paging of the package administrative division library.

    use rusqlite::params;

    use onchina::codes::china;

    use super::model::{AddressNameRow, AddressPage, AddressRow};

    fn checked_page(page_size: Option<usize>, cursor: Option<usize>) -> (usize, usize) {
        (page_size.unwrap_or(100).clamp(1, 300), cursor.unwrap_or(0))
    }

    pub(crate) fn list_address_names(
        province_code: &str,
        city_code: &str,
        town_code: &str,
        page_size: Option<usize>,
        cursor: Option<usize>,
        keyword: &str,
    ) -> Result<AddressPage<AddressNameRow>, String> {
        let (page_size, offset) = checked_page(page_size, cursor);
        china::with_china_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT
                    province_code,
                    city_code,
                    town_code,
                    address_name_code,
                    address_name,
                    COUNT(*) AS address_count
                 FROM addresses
                 WHERE province_code = ?1 AND city_code = ?2 AND town_code = ?3
                   AND (?6 = '' OR instr(lower(address_name), lower(?6)) > 0
                        OR instr(lower(address_name_code), lower(?6)) > 0)
                 GROUP BY province_code, city_code, town_code, address_name_code, address_name
                 ORDER BY address_name_code
                 LIMIT ?4 OFFSET ?5",
                )
                .map_err(|e| format!("prepare address name query failed: {e}"))?;
            let rows = stmt
                .query_map(
                    params![
                        province_code,
                        city_code,
                        town_code,
                        (page_size + 1) as i64,
                        offset as i64,
                        keyword
                    ],
                    |row| {
                        Ok(AddressNameRow {
                            province_code: row.get(0)?,
                            city_code: row.get(1)?,
                            town_code: row.get(2)?,
                            address_name_code: row.get(3)?,
                            address_name: row.get(4)?,
                            address_count: row.get(5)?,
                        })
                    },
                )
                .map_err(|e| format!("query address names failed: {e}"))?;
            let mut items = Vec::new();
            for row in rows {
                items.push(row.map_err(|e| format!("read address name row failed: {e}"))?);
            }
            let has_more = items.len() > page_size;
            if has_more {
                items.truncate(page_size);
            }
            Ok(AddressPage {
                items,
                page_size,
                next_cursor: has_more.then_some(offset + page_size),
                has_more,
            })
        })
    }

    pub(crate) fn list_addresses(
        province_code: &str,
        city_code: &str,
        town_code: &str,
        address_name_code: &str,
        page_size: Option<usize>,
        cursor: Option<usize>,
        keyword: &str,
    ) -> Result<AddressPage<AddressRow>, String> {
        let (page_size, offset) = checked_page(page_size, cursor);
        china::with_china_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT
                    province_code,
                    city_code,
                    town_code,
                    address_name_code,
                    address_name,
                    address_local_no,
                    address_detail,
                    sort_order
                 FROM addresses
                 WHERE province_code = ?1 AND city_code = ?2 AND town_code = ?3
                   AND address_name_code = ?4
                   AND (?7 = '' OR instr(lower(address_detail), lower(?7)) > 0
                        OR instr(lower(address_local_no), lower(?7)) > 0)
                 ORDER BY address_local_no, address_detail
                 LIMIT ?5 OFFSET ?6",
                )
                .map_err(|e| format!("prepare address query failed: {e}"))?;
            let rows = stmt
                .query_map(
                    params![
                        province_code,
                        city_code,
                        town_code,
                        address_name_code,
                        (page_size + 1) as i64,
                        offset as i64,
                        keyword
                    ],
                    |row| {
                        Ok(AddressRow {
                            province_code: row.get(0)?,
                            city_code: row.get(1)?,
                            town_code: row.get(2)?,
                            address_name_code: row.get(3)?,
                            address_name: row.get(4)?,
                            address_local_no: row.get(5)?,
                            address_detail: row.get(6)?,
                            sort_order: row.get(7)?,
                        })
                    },
                )
                .map_err(|e| format!("query addresses failed: {e}"))?;
            let mut items = Vec::new();
            for row in rows {
                items.push(row.map_err(|e| format!("read address row failed: {e}"))?);
            }
            let has_more = items.len() > page_size;
            if has_more {
                items.truncate(page_size);
            }
            Ok(AddressPage {
                items,
                page_size,
                next_cursor: has_more.then_some(offset + page_size),
                has_more,
            })
        })
    }
}
pub(crate) mod version {
    //! 声明随包地址目录与链上目录使用的版本标识。 / Declare the version identification used by the package address directory and the on-chain directory.

    pub(crate) const ADDRESS_CATALOG_VERSION: &str = "v1.0.0";
}
