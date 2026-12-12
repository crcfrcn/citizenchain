//! 提供注册局管理员只读审计日志列表，按可见辖区过滤查询。 / Provide a list of read-only audit logs for the administrator of the registry, and filter the query by visible jurisdiction.

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub seq: u64,
    pub action: String,
    pub actor_account_id: Option<String>,
    pub target_cid: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub actor_ip: Option<String>,
    pub result: String,
    /// 结构化事实字段(JSON 对象,键小写蛇形,值为系统原值);人话翻译归前端渲染器。 / Structured fact field (JSON object, key lowercase snake shape, value is the original value of the system); human language translation belongs to the front-end renderer.
    pub detail: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogsQuery {
    pub action: Option<String>,
    pub actor_account_id: Option<String>,
    pub target_cid: Option<String>,
    pub keyword: Option<String>,
    pub limit: Option<usize>,
}

/// 联邦注册局管理员 / 市注册局管理员 均可访问审计日志(只读)。 / Federal Registry Administrators / Municipal Registry Administrators can access audit logs (read-only).
pub async fn admin_list_audit_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AuditLogsQuery>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Err(resp) = crate::authorization::rules::ensure_registry_admin(&ctx) {
        return resp;
    }

    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let action = query.action.unwrap_or_default().trim().to_uppercase();
    let actor = query
        .actor_account_id
        .unwrap_or_default()
        .trim()
        .to_string();
    if !actor.is_empty() && crate::crypto::pubkey::normalize_account_id(&actor).is_none() {
        return api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "actor_account_id must be lowercase 0x plus 64 hexadecimal characters",
        );
    }
    let target_cid = query.target_cid.unwrap_or_default().trim().to_string();
    let keyword = query.keyword.unwrap_or_default().trim().to_lowercase();
    let scope = crate::authorization::get_visible_scope(&ctx);
    let province_codes = scope.provinces.iter()
        .map(|name| crate::codes::china::province_code_by_name(name))
        .collect::<Option<Vec<_>>>();
    let Some(province_codes) = province_codes.filter(|codes| scope.nationwide || !codes.is_empty()) else {
        return api_error(StatusCode::FORBIDDEN, 1003, "audit scope unavailable");
    };
    let city_code = match (
        ctx.scope_province_name.as_deref(),
        ctx.scope_city_name.as_deref(),
    ) {
        (Some(province), Some(city)) => crate::codes::china::city_code_by_name(province, city),
        _ => None,
    };
    let result = state.db.with_client(move |conn| {
        let limit_i64 = i64::try_from(limit).map_err(|_| "limit too large".to_string())?;
        let rows = conn
            .query(
                "SELECT row_id, action_kind, actor_account, target_cid, detail_json, created_at
                 FROM audit
                 WHERE ($8::boolean OR province_code = ANY($1::text[]))
                   AND ($2::text IS NULL OR city_code = $2)
                   AND ($3::text = '' OR action_kind = $3)
                   AND ($4::text = '' OR actor_account = $4)
                   AND ($5::text = '' OR target_cid = $5)
                   AND (
                        $6::text = ''
                        OR lower(detail_json::text) LIKE '%' || $6 || '%'
                        OR lower(action_kind) LIKE '%' || $6 || '%'
                        OR lower(COALESCE(actor_account, '')) LIKE '%' || $6 || '%'
                        OR lower(COALESCE(target_cid, '')) LIKE '%' || $6 || '%'
                   )
                 ORDER BY created_at DESC, row_id DESC
                 LIMIT $7",
                &[
                    &province_codes,
                    &city_code,
                    &action,
                    &actor,
                    &target_cid,
                    &keyword,
                    &limit_i64,
                    &scope.nationwide,
                ],
            )
            .map_err(|e| format!("query audit logs failed: {e}"))?;
        let mut output = Vec::with_capacity(rows.len());
        for row in rows {
            let seq: i64 = row.get(0);
            output.push(AuditLogEntry {
                seq: u64::try_from(seq).unwrap_or(0),
                action: row.get(1),
                actor_account_id: row.get(2),
                target_cid: row.get(3),
                request_id: None,
                actor_ip: None,
                result: "SUCCESS".to_string(),
                detail: row.get(4),
                created_at: row.get(5),
            });
        }
        Ok(output)
    });
    let rows = match result {
        Ok(v) => v,
        Err(err) => {
            let message = format!("query audit logs failed: {err}");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
        }
    };

    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: rows,
    })
    .into_response()
}

pub mod audit_runtime {
    //! 提供运行期审计记录追加及显式维护辅助。 / Provide additional audit records and explicit maintenance assistance during the operation period.

    use crate::AppState;

    /// 审计日志只存"事实"——detail 是结构化 JSON(键小写蛇形,值存系统原值: / The audit log only saves "facts" - detail is structured JSON (key lowercase snake, value storage system original value:
    /// 代码/布尔/原始字段),不得写展示文案;人话翻译统一归前端操作记录渲染器 / Code/Boolean/original field), do not write display copy; human language translation is unified to the front-end operation record renderer
    /// (OperationRecords 的键名/值映射),文案改版零后端改动且历史行同样适用。 / (Key name/value mapping of OperationRecords), zero back-end changes for copywriting revision and history lines are also applicable.
    #[allow(clippy::too_many_arguments)]
    pub fn append_audit_log(
        state: &AppState,
        action: &'static str,
        actor_account_id: &str,
        target_cid: Option<String>,
        detail: serde_json::Value,
    ) {
        let actor_account_id = crate::crypto::pubkey::normalize_account_id(actor_account_id);
        let action = action.to_string();
        let log_action = action.clone();
        // 审计归属「办理该动作的注册局」= 本节点自身作用域(省/市),与目标 CID 无关。 / The audit belongs to the "registrar that handles the action" = the scope of this node itself (provincial/city), which has nothing to do with the target CID.
        // 目标 CID 只作关联列 target_cid:人主体目标 R5 去地域化不载省市,机构目标省市也不代表办理局。 / The target CID is only an associated column target_cid: human subject target R5 de-regionalization does not contain provinces and cities, and the institutional target provinces and cities do not represent the processing bureau.
        // 单一真源 resolve_node_scope(与审计读侧管理员作用域同源);节点未绑定机构 = 非法调用, / Single true source resolve_node_scope (same source as the scope of the audit read-side administrator); the node is not bound to the institution = illegal call,
        // 丢弃不写(禁止兜底/退化,绝不落到错误分区)。 / Discard without writing: no fallback or degradation is allowed, and data must never enter the wrong partition.
        let (province_code, city_code) = match crate::institutions::resolve_node_scope(&state.db) {
            Ok(Some((_is_federal, scope))) => {
                let city = (scope.city_code != "000").then_some(scope.city_code);
                (scope.province_code, city)
            }
            Ok(None) => {
                tracing::warn!(action = %log_action, "append audit dropped: node unbound, no registrar scope");
                return;
            }
            Err(err) => {
                tracing::warn!(action = %log_action, error = %err, "append audit dropped: resolve node scope failed");
                return;
            }
        };
        if let Err(err) = state.db.with_client(move |conn| {
            conn.execute(
                "INSERT INTO audit(
                province_code, city_code, actor_account, action_kind, target_cid, detail_json
             )
             VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &province_code,
                    &city_code,
                    &actor_account_id,
                    &action,
                    &target_cid,
                    &detail,
                ],
            )
            .map_err(|e| format!("insert audit failed: {e}"))?;
            Ok(())
        }) {
            tracing::warn!(action = %log_action, error = %err, "append audit failed");
        }
    }

    /// 启动公共机构对账，使用原CID真源与原检查条件。 / Start the reconciliation of public institutions and use the original CID source and the original inspection conditions.
    pub mod catalog {
        //! 创世公权机构目录链上验收(注册与创世目录)。 / Acceptance on the catalog chain of Genesis public power institutions (registration and creation catalog).
        //!
        //! 本文件只做部署/启动验收:用创世派生规则抽样或全量比对链上 / This document is only for deployment/start-up acceptance: use Genesis derived rules to sample or compare the full amount on the chain.
        //! `PublicEntity::Institutions`,确认 runtime/onchina 版本未漂移。 / `PublicEntity::Institutions`, confirm that the runtime/onchina version has not drifted.
        //! OnChina 本地公权机构数据不得由这里生成,只能由平台 indexer::db::government 从链上投影。 / Do not generate OnChina's local public-institution data here; only the platform's indexer::db::government may project it from the chain.

        use std::collections::{BTreeMap, BTreeSet};

        use crate::chain_runtime;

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
        pub fn constant_institutions() -> BTreeMap<String, primitives::cid::official_template::InstitutionName> {
            use primitives::cid::country::{
                country_cb::COUNTRY_CB, country_ch::COUNTRY_CH, country_jc::COUNTRY_JC, country_jy::COUNTRY_JY,
                country_lf::COUNTRY_LF, country_sf::COUNTRY_SF, country_zf::COUNTRY_ZF,
            };
            let mut out = BTreeMap::new();
            let mut push = |cid: &str| {
                out.insert(cid.to_string(), primitives::cid::official_derive::builtin_institution_name(cid.as_bytes()).expect("static institution names"));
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

        pub async fn audit_one(cid: &str, names: &primitives::cid::official_template::InstitutionName) -> Result<(), AuditError> {
            let on = chain_runtime::institution_lookup(cid)
                .await
                .map_err(AuditError::Unreachable)?
                .ok_or_else(|| AuditError::Mismatch(format!("链上缺创世机构 {cid}")))?;
            if !names_match(&on, names) {
                return Err(AuditError::Mismatch(format!("机构 {cid} 六字段名称与链上不一致")));
            }
            Ok(())
        }

        pub fn names_match(on: &chain_runtime::OnChainInstitution, names: &primitives::cid::official_template::InstitutionName) -> bool {
            on.full_name == names.full_name.as_bytes() && on.short_name == names.short_name.as_bytes()
                && on.full_name_zh == names.full_name_zh.as_bytes() && on.short_name_zh == names.short_name_zh.as_bytes()
                && on.full_name_en == names.full_name_en.as_bytes() && on.short_name_en == names.short_name_en.as_bytes()
        }

        /// 单轮抽样：覆盖公权派生全域，并固定核验私权创世公民链基金会。 / Single-round sampling: covers the whole area derived from public power and fixes the CitizenChain Foundation for the creation of private rights.
        async fn sample_audit_once() -> Result<usize, AuditError> {
            let total = primitives::cid::official_derive::public_institution_derived_count();
            let salt = (chrono::Utc::now().timestamp().unsigned_abs() as usize) % total;
            let step = (total / SAMPLE_SIZE).max(1);
            let picks: BTreeSet<usize> = (0..SAMPLE_SIZE)
                .map(|i| (salt + i * step) % total)
                .collect();

            let mut expected: Vec<(String, primitives::cid::official_template::InstitutionName)> = Vec::with_capacity(picks.len() + 1);
            let mut idx = 0usize;
            primitives::cid::official_derive::for_each_public_institution(|item| {
                if picks.contains(&idx) {
                    expected.push((item.cid_number.to_string(), primitives::cid::official_derive::builtin_institution_name(item.cid_number.as_bytes()).expect("derived institution names")));
                }
                idx += 1;
            });
            if let Some((cid, names)) = constant_institutions().into_iter().next() {
                expected.push((cid, names));
            }
            let foundation = primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
            expected.push((
                foundation.cid_number.to_string(),
                primitives::cid::official_derive::builtin_institution_name(foundation.cid_number.as_bytes()).expect("foundation names"),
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
    }
}
