//! 从链原语生成机构码选项和管理员CID元信息。 / Generate institutional code options and administrator CID element information from the chain original language.

#![allow(clippy::expect_used)]

use axum::{extract::State, http::HeaderMap, response::IntoResponse, Json};

use crate::codes::china::provinces;
use crate::codes::code as institution_code;
use crate::*;

// 本文件保留 CID 编码元信息接口:管理端 meta(含行政区,需登录) + 公开机构码标签(免登录单源下发)。 / This document retains the CID coded metadata interface: management terminal meta (including administrative regions, need to log in) + public institution code label (free of login single source issuance).
// 城市列表由 crate::codes::china::admin 提供。 / The list of cities is provided by crate::codes::china::admin.

/// 机构码→中文标签全集(primitives code.rs 单源,ALL_CODES = 104 码)。 / Organization code → complete collection of Chinese labels (primitives code.rs single source, ALL_CODES = 104 codes).
/// admin_cid_meta 与 public_cid_labels 共用,保证前后端标签同源。 / admin_cid_meta is shared with public_cid_labels to ensure that the front-end and back-end labels are from the same source.
fn institution_code_items() -> Vec<CidInstitutionCodeItem> {
    institution_code::ALL_CODES
        .iter()
        .map(|c| CidInstitutionCodeItem {
            institution_code: institution_code::institution_code_text(c)
                .expect("known CID institution code"),
            institution_code_label: institution_code::institution_code_label(c)
                .expect("known CID institution code"),
        })
        .collect()
}

pub(crate) async fn admin_cid_meta(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let admin_ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let scoped = admin_ctx.scope_province_name.clone();
    let mut all_provinces: Vec<CidProvinceItem> = provinces()
        .iter()
        .map(|p| CidProvinceItem {
            province_name: p.province_name.to_string(),
            province_code: p.province_code.to_string(),
        })
        .collect();
    let mut provinces_rows: Vec<CidProvinceItem> = provinces()
        .iter()
        .filter(|p| {
            scoped
                .as_deref()
                .map(|v| v == p.province_name)
                .unwrap_or(true)
        })
        .map(|p| CidProvinceItem {
            province_name: p.province_name.to_string(),
            province_code: p.province_code.to_string(),
        })
        .collect();
    provinces_rows.sort_by(|a, b| a.province_code.cmp(&b.province_code));
    all_provinces.sort_by(|a, b| a.province_code.cmp(&b.province_code));
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: AdminCidMetaOutput {
            // 机构码选项由 primitives code.rs 单源派生(104 码,与 public_cid_labels 同源); / The agency code option is derived from a single source of primitives code.rs (104 codes, the same source as public_cid_labels);
            // 机构类别由机构码派生,不单列。 / The category of institution is derived from the institution code and is not listed alone.
            institution_options: institution_code_items(),
            provinces: provinces_rows,
            all_provinces,
            scoped_province_name: scoped,
        },
    })
    .into_response()
}

/// 公开机构码标签表(免登录):前端 `useInstitutionCodeLabels` 拉取,替代原硬编码 INSTITUTION_CODE_LABEL。 / Public institution code label table (login-free): front-end `useInstitutionCodeLabels` pull, replacing the original hard code INSTITUTION_CODE_LABEL.
/// 数据即 primitives code.rs 单源,内容与已编译前端旧硬编码等价(且更全),公开无敏感性。 / The data is primitives code.rs single source, the content is equivalent to the compiled front-end old hard code (and more complete), and the disclosure is not sensitive.
pub(crate) async fn public_cid_labels() -> impl IntoResponse {
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: CidLabelsOutput {
            institution_labels: institution_code_items(),
        },
    })
    .into_response()
}
