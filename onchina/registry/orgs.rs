//! 注册局机构登记与办理。私权机构登记和私权机构自身治理分别归属不同模块。 / Registration and processing of the registration bureau. The registration of private rights institutions and the self-governance of private rights institutions belong to different modules respectively.

#[cfg(test)]
#[macro_use]
#[path = "tests/orgs.rs"]
mod test_sources;
pub(crate) mod government {
    //! 组织链上公权机构投影、目录查询及显式链目录核验。 / Projection of public authorities on the organization chain, catalog query and explicit chain catalog verification.

    pub(crate) mod chain_audit {
        //! 注册局显式全量目录验收，启动抽样由平台负责。 / The registration bureau explicitly accepts the full catalog, and the platform is responsible for the start-up sampling.
        use onchina::audit_runtime::catalog::{audit_one, constant_institutions, names_match, AuditError};
        use onchina::chain_runtime;
        use std::collections::BTreeMap;
        pub(crate) fn full_audit_blocking() -> Result<(), String> {
            let rt = tokio::runtime::Runtime::new().map_err(|e| format!("audit runtime: {e}"))?;
            rt.block_on(async {
                let foundation = primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
                audit_one(
                    foundation.cid_number,
                    &primitives::cid::official_derive::builtin_institution_name(foundation.cid_number.as_bytes()).expect("foundation names"),
                )
                .await
                .map_err(|error| match error {
                    AuditError::Mismatch(message) | AuditError::Unreachable(message) => message,
                })?;
                let mut local: BTreeMap<Vec<u8>, primitives::cid::official_template::InstitutionName> = constant_institutions()
                    .into_iter()
                    .map(|(cid, names)| (cid.into_bytes(), names))
                    .collect();
                primitives::cid::official_derive::for_each_public_institution(|item| {
                    let cid = item.cid_number;
                    local.insert(
                        cid.as_bytes().to_vec(),
                        primitives::cid::official_derive::builtin_institution_name(cid.as_bytes()).expect("derived institution names"),
                    );
                });
                let local_total = local.len();

                let mut mismatched = 0usize;
                let mut extra_on_chain = 0usize;
                let chain_total = chain_runtime::for_each_chain_institution(|cid, info| {
                    match local.remove(&cid) {
                        Some(names) => {
                            if !names_match(&info, &names)
                            {
                                mismatched += 1;
                                tracing::error!(
                                    cid = %String::from_utf8_lossy(&cid),
                                    "链上机构与本地派生不一致"
                                );
                            }
                        }
                        None => {
                            extra_on_chain += 1;
                            tracing::error!(
                                cid = %String::from_utf8_lossy(&cid),
                                "链上存在本地派生之外的创世机构"
                            );
                        }
                    }
                })
                .await?;

                let missing_on_chain = local.len();
                for cid in local.keys().take(10) {
                    tracing::error!(cid = %String::from_utf8_lossy(cid), "本地派生机构在链上缺失");
                }
                println!(
                    "audit-chain-catalog: 本地 {local_total} / 链上 {chain_total} / 不一致 {mismatched} / 链上多出 {extra_on_chain} / 链上缺失 {missing_on_chain}"
                );
                if mismatched == 0 && extra_on_chain == 0 && missing_on_chain == 0 {
                    println!("audit-chain-catalog: 全量双向比对通过 ✓");
                    Ok(())
                } else {
                    Err("链上机构目录与本地派生不一致,见日志".to_string())
                }
            })
        }
    }
    pub(crate) mod handler {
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
            if let Some(requested) = &query.province_name {
                if !scope.includes_province(requested) {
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
            let province = scope.select_province(query.province_name.as_deref());
            let province_names: Vec<_> = match province {
                Some(name) => vec![name],
                None => scope.provinces.iter().map(String::as_str).collect(),
            };
            let Some(province_codes) = province_names.iter().map(|name| province_code_by_name(name))
                .collect::<Option<Vec<_>>>().filter(|codes| !codes.is_empty())
            else {
                return api_error(StatusCode::FORBIDDEN, 1003, "province scope required");
            };
            let city = scope.locked_city_name.as_deref().or(query.city_name.as_deref());
            let town = scope.locked_town_name.as_deref().or(query.town_name.as_deref());
            let city_code = match city {
                Some(city) => match province.and_then(|name| city_code_by_name(name, city)) {
                    Some(code) => Some(code),
                    None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city"),
                },
                None => None,
            };
            let town_code = match (province, city, town) {
                (Some(province), Some(city), Some(town)) => match town_code_by_name(province, city, town) {
                    Some(code) => Some(code),
                    None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown town"),
                },
                (_, _, Some(_)) => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown town"),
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
                &province_codes,
                city_code,
                town_code,
                offset,
                page_size,
            ).into_response()
        }
    }
    pub(crate) mod service {
        //! 注册局辖区内公权机构列表查询；公共投影由平台提供。 / Query the list of public authorities within the jurisdiction of the Registry Bureau; public projection is provided by the platform.
        use crate::*;
        use axum::response::{IntoResponse, Response};
        use onchina::indexer::db::government::{chain_projection_ready, current_chain_projection_version};
        pub(crate) fn list_official(
            state: &AppState,
            query: &super::handler::ListOfficialInstitutionQuery,
            province_codes: &[&str],
            city_code: Option<&str>,
            town_code: Option<&str>,
            offset: usize,
            page_size: usize,
        ) -> Response {
            let keyword = query.q.as_deref().map(str::trim).unwrap_or("");
            let institution_code_filter = query
                .institution_code
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty());
            let mut page = match state.db.list_official_institutions_scope(
                province_codes,
                city_code,
                town_code,
                keyword,
                institution_code_filter,
                offset,
                page_size,
            ) {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(error = %e, "official institution list failed");
                    return api_error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        1004,
                        "official institution query failed",
                    );
                }
            };
            page.manifest_version = current_chain_projection_version(&state.db);
            page.catalog_status = Some("OK".to_string());
            if page.items.is_empty() {
                match chain_projection_ready(&state.db) {
                    Ok(false) => {
                        return api_error(
                            StatusCode::CONFLICT,
                            1005,
                            "chain public institution projection is not initialized",
                        );
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "official chain projection check failed");
                    }
                    Ok(true) => {}
                }
            }
            Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: page,
            })
            .into_response()
        }
    }
}
pub(crate) mod private {
    //! 组织六类私权机构的注册规则和登记接口。 / Organize the registration rules and registration interfaces of six types of private rights institutions.

    pub(crate) mod association {
        //! 定义注册协会资料和参与角色，处理登记与列表并保留实例营利属性。 / Define the registration association information and participation roles, handle registration and list, and retain the profit attributes of the instance.

        use axum::{
            extract::{Query, State},
            http::HeaderMap,
            response::Response,
            Json,
        };
        use serde::Serialize;

        use crate::institutions::private::common::{
            assert_module_spec, fixed_rule, lock_input_to_rule, PrivateModuleSpec, PrivateType,
        };
        use crate::institutions::private::participants::{ParticipantRole, ASSOCIATION_ROLES};
        use crate::institutions::registration::{self, ListInstitutionQuery};
        use onchina::institutions::CreateInstitutionInput;
        use onchina::AppState;

        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AssociationProfile {
            pub(crate) identity_code: &'static str,
            pub(crate) has_legal_personality: bool,
            pub(crate) member_role: ParticipantRole,
        }

        pub(crate) const PROFILE: AssociationProfile = AssociationProfile {
            identity_code: "SFAS",
            has_legal_personality: true,
            member_role: ParticipantRole::Member,
        };

        pub(crate) const SPEC: PrivateModuleSpec = PrivateModuleSpec {
            route_segment: "association",
            private_type: PrivateType::Association,
            title: "注册协会",
            description: "具有法人资格的协会类组织,管理会员、理事和协会宗旨。",
            allowed_participant_roles: ASSOCIATION_ROLES,
        };

        fn lock_input(input: &mut CreateInstitutionInput) -> Result<(), &'static str> {
            assert_module_spec(&SPEC);
            debug_assert_eq!(PROFILE.identity_code, "SFAS");
            const { assert!(PROFILE.has_legal_personality) };
            debug_assert_eq!(PROFILE.member_role, ParticipantRole::Member);
            let rule = fixed_rule(SPEC.private_type)?;
            lock_input_to_rule(input, rule);
            Ok(())
        }

        pub(crate) async fn create(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(mut input): Json<CreateInstitutionInput>,
        ) -> Response {
            if let Err(msg) = lock_input(&mut input) {
                return onchina::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
            }
            registration::create_private_institution(state, headers, input).await
        }

        pub(crate) async fn list(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(mut query): Query<ListInstitutionQuery>,
        ) -> Response {
            query.category = Some("PRIVATE_INSTITUTION".to_string());
            query.private_type = Some(SPEC.private_type.as_code().to_string());
            registration::list_private_institutions(state, headers, query).await
        }
    }
    pub(crate) mod common {
        //! 定义私权机构分类及其固定或实例指定的输入规则。 / Define the classification of private rights institutions and their fixed or instance-specified input rules.

        use serde::{Deserialize, Serialize};

        use crate::institutions::private::participants::ParticipantRole;
        use onchina::institutions::CreateInstitutionInput;

        /// 私权机构业务类型。 / Business type of private rights institutions.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        pub(crate) enum PrivateType {
            Sole,
            Partnership,
            Company,
            Corporation,
            Welfare,
            Association,
        }

        impl PrivateType {
            pub(crate) fn from_str(value: &str) -> Option<Self> {
                match value.trim() {
                    onchina::institutions::PRIVATE_TYPE_SOLE => Some(Self::Sole),
                    onchina::institutions::PRIVATE_TYPE_PARTNERSHIP => Some(Self::Partnership),
                    onchina::institutions::PRIVATE_TYPE_COMPANY => Some(Self::Company),
                    onchina::institutions::PRIVATE_TYPE_CORPORATION => Some(Self::Corporation),
                    onchina::institutions::PRIVATE_TYPE_WELFARE => Some(Self::Welfare),
                    onchina::institutions::PRIVATE_TYPE_ASSOCIATION => Some(Self::Association),
                    _ => None,
                }
            }

            pub(crate) fn as_code(self) -> &'static str {
                match self {
                    Self::Sole => onchina::institutions::PRIVATE_TYPE_SOLE,
                    Self::Partnership => onchina::institutions::PRIVATE_TYPE_PARTNERSHIP,
                    Self::Company => onchina::institutions::PRIVATE_TYPE_COMPANY,
                    Self::Corporation => onchina::institutions::PRIVATE_TYPE_CORPORATION,
                    Self::Welfare => onchina::institutions::PRIVATE_TYPE_WELFARE,
                    Self::Association => onchina::institutions::PRIVATE_TYPE_ASSOCIATION,
                }
            }

            pub(crate) fn label(self) -> &'static str {
                match self {
                    Self::Sole => "个体经营",
                    Self::Partnership => "合伙企业",
                    Self::Company => "股权公司",
                    Self::Corporation => "股份公司",
                    Self::Welfare => "公益组织",
                    Self::Association => "注册协会",
                }
            }
        }

        /// 合伙企业内部形态。 / The internal form of the partnership.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        pub(crate) enum PartnershipKind {
            General,
            Limited,
        }

        impl PartnershipKind {
            pub(crate) fn from_str(value: &str) -> Option<Self> {
                match value.trim() {
                    "GENERAL" => Some(Self::General),
                    "LIMITED" => Some(Self::Limited),
                    _ => None,
                }
            }

            pub(crate) fn as_code(self) -> &'static str {
                match self {
                    Self::General => "GENERAL",
                    Self::Limited => "LIMITED",
                }
            }
        }

        /// 创建私权机构时由类型规则锁定的身份字段。 / The identity field pinned by the type rule when creating a private authority.
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct PrivateTypeRule {
            pub(crate) private_type: PrivateType,
            pub(crate) partnership_kind: Option<PartnershipKind>,
            pub(crate) institution_code: &'static str,
            /// `Some` 表示由类型规则固定；`None` 表示必须由本次机构实例显式提交。 / `Some` means that it is fixed by the type rule; `None` means that it must be explicitly submitted by this institutional instance.
            pub(crate) p1: Option<&'static str>,
        }

        /// 私权机构真实子模块的静态边界描述。 / The static boundary description of the real sub-module of the private rights institution.
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct PrivateModuleSpec {
            pub(crate) route_segment: &'static str,
            pub(crate) private_type: PrivateType,
            pub(crate) title: &'static str,
            pub(crate) description: &'static str,
            pub(crate) allowed_participant_roles: &'static [ParticipantRole],
        }

        /// 把请求强制锁定为某个私权类型。调用方只传业务类型,不信任前端的主体属性和机构码。 / Force the request to pinned to a private right type. The caller only transmits the business type and does not trust the main attributes and institutional codes of the front-end.
        pub(crate) fn lock_input_to_rule(input: &mut CreateInstitutionInput, rule: PrivateTypeRule) {
            input.private_type = Some(rule.private_type.as_code().to_string());
            input.partnership_kind = rule.partnership_kind.map(|kind| kind.as_code().to_string());
            input.institution = rule.institution_code.to_string();
            // 注册协会 SFAS 的盈利属性由本次实例显式选择；其它私权类型继续由类型规则锁定。 / The profit attribute of the registered association SFAS is explicitly selected by this instance; other types of private rights continue to be pinned by the type rule.
            if let Some(p1) = rule.p1 {
                input.p1 = Some(p1.to_string());
            }
            // 六类目标私权机构都是独立主体;非法人个体经营/无限合伙也不挂靠所属法人。 / The six types of target private rights institutions are all independent subjects; unincorporated self-employment/unlimited partnership does not depend on the legal person to which they belong.
            input.parent_cid_number = None;
        }

        /// 通用非合伙私权类型的规则解析。合伙企业必须显式走 partnership 模块校验。 / Analysis of the rules of general non-partnership private rights types. The partnership must explicitly go through the partnership module verification.
        pub(crate) fn fixed_rule(private_type: PrivateType) -> Result<PrivateTypeRule, &'static str> {
            resolve_private_type_rule(private_type.as_code(), None)
        }

        /// 模块边界运行期自检。开发期用 debug_assert 暴露空配置,生产期无额外返回成本。 / Self-test during the module boundary operation period. Use debug_assert to expose empty configuration during the development period, and there is no additional return cost during the production period.
        pub(crate) fn assert_module_spec(spec: &PrivateModuleSpec) {
            debug_assert!(!spec.route_segment.is_empty());
            debug_assert_eq!(spec.private_type.label(), spec.title);
            debug_assert!(!spec.description.is_empty());
            debug_assert!(!spec.allowed_participant_roles.is_empty());
            for participant_role in spec.allowed_participant_roles {
                debug_assert!(!participant_role.label().is_empty());
            }
        }

        /// 按私权类型解析身份字段。调用方不得让前端自带 institution_code 覆盖本规则。 / Analyze identity fields according to the type of private rights. The caller shall not allow the front-end to cover this rule with its own institution_code.
        pub(crate) fn resolve_private_type_rule(
            private_type: &str,
            partnership_kind: Option<&str>,
        ) -> Result<PrivateTypeRule, &'static str> {
            let private_type =
                PrivateType::from_str(private_type).ok_or("private_type must be a valid private type")?;
            let rule = match private_type {
                PrivateType::Sole => PrivateTypeRule {
                    private_type,
                    partnership_kind: None,
                    institution_code: "SFGT",
                    p1: Some("1"),
                },
                PrivateType::Partnership => match partnership_kind
                    .and_then(PartnershipKind::from_str)
                    .ok_or("partnership_kind must be GENERAL or LIMITED")?
                {
                    PartnershipKind::General => PrivateTypeRule {
                        private_type,
                        partnership_kind: Some(PartnershipKind::General),
                        institution_code: "SFGP",
                        p1: Some("1"),
                    },
                    PartnershipKind::Limited => PrivateTypeRule {
                        private_type,
                        partnership_kind: Some(PartnershipKind::Limited),
                        institution_code: "SFLP",
                        p1: Some("1"),
                    },
                },
                PrivateType::Company => PrivateTypeRule {
                    private_type,
                    partnership_kind: None,
                    institution_code: "SFGQ",
                    p1: Some("1"),
                },
                PrivateType::Corporation => PrivateTypeRule {
                    private_type,
                    partnership_kind: None,
                    institution_code: "SFGF",
                    p1: Some("1"),
                },
                PrivateType::Welfare => PrivateTypeRule {
                    private_type,
                    partnership_kind: None,
                    institution_code: "SFGY",
                    p1: Some("0"),
                },
                PrivateType::Association => PrivateTypeRule {
                    private_type,
                    partnership_kind: None,
                    // 注册协会(SFAS)的 p1 由实例输入；类型规则不提供默认值。 / The p1 of the registration association (SFAS) is entered by the instance; the type rule does not provide the default value.
                    institution_code: "SFAS",
                    p1: None,
                },
            };
            Ok(rule)
        }

        #[cfg(test)]
        #[allow(clippy::expect_used, clippy::unwrap_used)]
        mod tests {
            registry_orgs_tests!(institutions_private_common);
        }
    }
    pub(crate) mod company {
        //! 定义股权公司资料、出资参与关系及登记和列表入口。 / Define equity company information, investment participation relationship and registration and list entrance.

        use axum::{
            extract::{Query, State},
            http::HeaderMap,
            response::Response,
            Json,
        };
        use serde::Serialize;

        use crate::institutions::private::common::{
            assert_module_spec, fixed_rule, lock_input_to_rule, PrivateModuleSpec, PrivateType,
        };
        use crate::institutions::private::participants::{ParticipantRole, COMPANY_ROLES};
        use crate::institutions::registration::{self, ListInstitutionQuery};
        use onchina::institutions::CreateInstitutionInput;
        use onchina::AppState;

        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct CompanyProfile {
            pub(crate) identity_code: &'static str,
            pub(crate) has_legal_personality: bool,
            pub(crate) shareholder_role: ParticipantRole,
        }

        pub(crate) const PROFILE: CompanyProfile = CompanyProfile {
            identity_code: "SFGQ",
            has_legal_personality: true,
            shareholder_role: ParticipantRole::EquityShareholder,
        };

        pub(crate) const SPEC: PrivateModuleSpec = PrivateModuleSpec {
            route_segment: "company",
            private_type: PrivateType::Company,
            title: "股权公司",
            description: "有限责任/股权有限公司,管理股东类型和出资关系。",
            allowed_participant_roles: COMPANY_ROLES,
        };

        fn lock_input(input: &mut CreateInstitutionInput) -> Result<(), &'static str> {
            assert_module_spec(&SPEC);
            debug_assert_eq!(PROFILE.identity_code, "SFGQ");
            const { assert!(PROFILE.has_legal_personality) };
            debug_assert_eq!(PROFILE.shareholder_role, ParticipantRole::EquityShareholder);
            let rule = fixed_rule(SPEC.private_type)?;
            lock_input_to_rule(input, rule);
            Ok(())
        }

        pub(crate) async fn create(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(mut input): Json<CreateInstitutionInput>,
        ) -> Response {
            if let Err(msg) = lock_input(&mut input) {
                return onchina::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
            }
            registration::create_private_institution(state, headers, input).await
        }

        pub(crate) async fn list(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(mut query): Query<ListInstitutionQuery>,
        ) -> Response {
            query.category = Some("PRIVATE_INSTITUTION".to_string());
            query.private_type = Some(SPEC.private_type.as_code().to_string());
            registration::list_private_institutions(state, headers, query).await
        }
    }
    pub(crate) mod corporation {
        //! 定义股份公司资料、股份参与关系及登记和列表入口。 / Define joint stock company information, share participation relationship and registration and list entrance.

        use axum::{
            extract::{Query, State},
            http::HeaderMap,
            response::Response,
            Json,
        };
        use serde::Serialize;

        use crate::institutions::private::common::{
            assert_module_spec, fixed_rule, lock_input_to_rule, PrivateModuleSpec, PrivateType,
        };
        use crate::institutions::private::participants::{ParticipantRole, CORPORATION_ROLES};
        use crate::institutions::registration::{self, ListInstitutionQuery};
        use onchina::institutions::CreateInstitutionInput;
        use onchina::AppState;

        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct CorporationProfile {
            pub(crate) identity_code: &'static str,
            pub(crate) has_legal_personality: bool,
            pub(crate) equity_unit_label: &'static str,
            pub(crate) shareholder_role: ParticipantRole,
        }

        pub(crate) const PROFILE: CorporationProfile = CorporationProfile {
            identity_code: "SFGF",
            has_legal_personality: true,
            equity_unit_label: "股份",
            shareholder_role: ParticipantRole::Shareholder,
        };

        pub(crate) const SPEC: PrivateModuleSpec = PrivateModuleSpec {
            route_segment: "corporation",
            private_type: PrivateType::Corporation,
            title: "股份公司",
            description: "股份有限公司,管理股份类别、发起人和股东关系。",
            allowed_participant_roles: CORPORATION_ROLES,
        };

        fn lock_input(input: &mut CreateInstitutionInput) -> Result<(), &'static str> {
            assert_module_spec(&SPEC);
            debug_assert_eq!(PROFILE.identity_code, "SFGF");
            debug_assert_eq!(PROFILE.equity_unit_label, "股份");
            debug_assert_eq!(PROFILE.shareholder_role, ParticipantRole::Shareholder);
            let rule = fixed_rule(SPEC.private_type)?;
            lock_input_to_rule(input, rule);
            Ok(())
        }

        pub(crate) async fn create(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(mut input): Json<CreateInstitutionInput>,
        ) -> Response {
            if let Err(msg) = lock_input(&mut input) {
                return onchina::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
            }
            registration::create_private_institution(state, headers, input).await
        }

        pub(crate) async fn list(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(mut query): Query<ListInstitutionQuery>,
        ) -> Response {
            query.category = Some("PRIVATE_INSTITUTION".to_string());
            query.private_type = Some(SPEC.private_type.as_code().to_string());
            registration::list_private_institutions(state, headers, query).await
        }
    }
    pub(crate) mod participants {
        //! 定义各类私权机构可引用的参与人角色。 / Define the role of participants that can be cited by various private rights institutions.

        use serde::{Deserialize, Serialize};

        /// 私权机构参与人角色。 / The role of participants in private rights institutions.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        pub(crate) enum ParticipantRole {
            ResponsiblePerson,
            GeneralPartner,
            LimitedPartner,
            EquityShareholder,
            Shareholder,
            Promoter,
            Member,
            Director,
            Supervisor,
        }

        impl ParticipantRole {
            pub(crate) fn label(self) -> &'static str {
                match self {
                    Self::ResponsiblePerson => "负责人",
                    Self::GeneralPartner => "普通合伙人",
                    Self::LimitedPartner => "有限合伙人",
                    Self::EquityShareholder => "股东",
                    Self::Shareholder => "股份股东",
                    Self::Promoter => "发起人",
                    Self::Member => "成员",
                    Self::Director => "理事",
                    Self::Supervisor => "监事",
                }
            }
        }

        pub(crate) const SOLE_ROLES: &[ParticipantRole] = &[ParticipantRole::ResponsiblePerson];

        pub(crate) const PARTNERSHIP_ROLES: &[ParticipantRole] = &[
            ParticipantRole::GeneralPartner,
            ParticipantRole::LimitedPartner,
        ];

        pub(crate) const COMPANY_ROLES: &[ParticipantRole] = &[
            ParticipantRole::EquityShareholder,
            ParticipantRole::Director,
            ParticipantRole::Supervisor,
        ];

        pub(crate) const CORPORATION_ROLES: &[ParticipantRole] = &[
            ParticipantRole::Promoter,
            ParticipantRole::Shareholder,
            ParticipantRole::Director,
            ParticipantRole::Supervisor,
        ];

        pub(crate) const WELFARE_ROLES: &[ParticipantRole] = &[
            ParticipantRole::Member,
            ParticipantRole::Director,
            ParticipantRole::Supervisor,
        ];

        pub(crate) const ASSOCIATION_ROLES: &[ParticipantRole] = &[
            ParticipantRole::Member,
            ParticipantRole::Director,
            ParticipantRole::Supervisor,
        ];
    }
    pub(crate) mod partnership {
        //! 统一处理有限和无限合伙资料、合伙人及登记和列表。 / Unified handling of limited and unlimited partnership information, partners, registration and list.

        use axum::{
            extract::{Query, State},
            http::{HeaderMap, StatusCode},
            response::Response,
            Json,
        };
        use serde::Serialize;

        use crate::institutions::private::common::{
            assert_module_spec, lock_input_to_rule, resolve_private_type_rule, PartnershipKind,
            PrivateModuleSpec, PrivateType,
        };
        use crate::institutions::private::participants::{ParticipantRole, PARTNERSHIP_ROLES};
        use crate::institutions::registration::{self, ListInstitutionQuery};
        use onchina::institutions::CreateInstitutionInput;
        use onchina::AppState;

        /// 合伙企业特有资料边界。 / The unique information boundary of the partnership.
        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct PartnershipProfile {
            pub(crate) kind: PartnershipKind,
            pub(crate) required_roles: &'static [ParticipantRole],
            pub(crate) identity_code: &'static str,
        }

        pub(crate) const GENERAL_PROFILE: PartnershipProfile = PartnershipProfile {
            kind: PartnershipKind::General,
            required_roles: &[ParticipantRole::GeneralPartner],
            identity_code: "SFGP",
        };

        pub(crate) const LIMITED_PROFILE: PartnershipProfile = PartnershipProfile {
            kind: PartnershipKind::Limited,
            required_roles: &[
                ParticipantRole::GeneralPartner,
                ParticipantRole::LimitedPartner,
            ],
            identity_code: "SFLP",
        };

        pub(crate) const SPEC: PrivateModuleSpec = PrivateModuleSpec {
            route_segment: "partnership",
            private_type: PrivateType::Partnership,
            title: "合伙企业",
            description: "合伙企业分无限合伙和有限合伙,由合伙人关系共同构成。",
            allowed_participant_roles: PARTNERSHIP_ROLES,
        };

        fn lock_input(input: &mut CreateInstitutionInput) -> Result<(), &'static str> {
            assert_module_spec(&SPEC);
            let partnership_kind = input
                .partnership_kind
                .as_deref()
                .ok_or("合伙企业必须选择 GENERAL 或 LIMITED")?;
            let rule = resolve_private_type_rule(SPEC.private_type.as_code(), Some(partnership_kind))?;
            let profile = match rule.partnership_kind {
                Some(PartnershipKind::General) => &GENERAL_PROFILE,
                Some(PartnershipKind::Limited) => &LIMITED_PROFILE,
                None => return Err("合伙企业必须选择 GENERAL 或 LIMITED"),
            };
            debug_assert_eq!(profile.identity_code, rule.institution_code);
            debug_assert!(!profile.required_roles.is_empty());
            lock_input_to_rule(input, rule);
            Ok(())
        }

        pub(crate) async fn create(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(mut input): Json<CreateInstitutionInput>,
        ) -> Response {
            if let Err(msg) = lock_input(&mut input) {
                return onchina::api_error(StatusCode::BAD_REQUEST, 1001, msg);
            }
            registration::create_private_institution(state, headers, input).await
        }

        pub(crate) async fn list(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(mut query): Query<ListInstitutionQuery>,
        ) -> Response {
            query.category = Some("PRIVATE_INSTITUTION".to_string());
            query.private_type = Some(SPEC.private_type.as_code().to_string());
            registration::list_private_institutions(state, headers, query).await
        }
    }
    pub(crate) mod sole {
        //! 定义个体经营资料和负责人规则，提供登记和列表入口。 / Define the self-employment information and the rules of the person in charge, and provide registration and list access.

        use axum::{
            extract::{Query, State},
            http::HeaderMap,
            response::Response,
            Json,
        };
        use serde::Serialize;

        use crate::institutions::private::common::{
            assert_module_spec, fixed_rule, lock_input_to_rule, PrivateModuleSpec, PrivateType,
        };
        use crate::institutions::private::participants::{ParticipantRole, SOLE_ROLES};
        use crate::institutions::registration::{self, ListInstitutionQuery};
        use onchina::institutions::CreateInstitutionInput;
        use onchina::AppState;

        /// 个体经营特有资料边界。 / Self-employed people have unique information boundaries.
        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct SoleProfile {
            pub(crate) responsible_role: ParticipantRole,
            pub(crate) has_legal_personality: bool,
            pub(crate) liability_description: &'static str,
        }

        pub(crate) const PROFILE: SoleProfile = SoleProfile {
            responsible_role: ParticipantRole::ResponsiblePerson,
            has_legal_personality: false,
            liability_description: "经营者完全负责",
        };

        pub(crate) const SPEC: PrivateModuleSpec = PrivateModuleSpec {
            route_segment: "sole",
            private_type: PrivateType::Sole,
            title: "个体经营",
            description: "个人经营的商户,无法人资格,由负责人完全负责。",
            allowed_participant_roles: SOLE_ROLES,
        };

        fn lock_input(input: &mut CreateInstitutionInput) -> Result<(), &'static str> {
            assert_module_spec(&SPEC);
            debug_assert_eq!(PROFILE.identity_code(), "SFGT");
            debug_assert_eq!(PROFILE.responsible_role, ParticipantRole::ResponsiblePerson);
            const { assert!(!PROFILE.has_legal_personality) };
            debug_assert!(!PROFILE.liability_description.is_empty());
            let rule = fixed_rule(SPEC.private_type)?;
            lock_input_to_rule(input, rule);
            Ok(())
        }

        impl SoleProfile {
            fn identity_code(&self) -> &'static str {
                "SFGT"
            }
        }

        pub(crate) async fn create(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(mut input): Json<CreateInstitutionInput>,
        ) -> Response {
            if let Err(msg) = lock_input(&mut input) {
                return onchina::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
            }
            registration::create_private_institution(state, headers, input).await
        }

        pub(crate) async fn list(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(mut query): Query<ListInstitutionQuery>,
        ) -> Response {
            query.category = Some("PRIVATE_INSTITUTION".to_string());
            query.private_type = Some(SPEC.private_type.as_code().to_string());
            registration::list_private_institutions(state, headers, query).await
        }
    }
    pub(crate) mod welfare {
        //! 定义非营利公益组织资料、成员角色及登记和列表入口。 / Define the information, member roles and registration and list entrances of non-profit public welfare organizations.

        use axum::{
            extract::{Query, State},
            http::HeaderMap,
            response::Response,
            Json,
        };
        use serde::Serialize;

        use crate::institutions::private::common::{
            assert_module_spec, fixed_rule, lock_input_to_rule, PrivateModuleSpec, PrivateType,
        };
        use crate::institutions::private::participants::WELFARE_ROLES;
        use crate::institutions::registration::{self, ListInstitutionQuery};
        use onchina::institutions::CreateInstitutionInput;
        use onchina::AppState;

        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct WelfareProfile {
            pub(crate) identity_code: &'static str,
            pub(crate) p1: &'static str,
            pub(crate) has_legal_personality: bool,
            pub(crate) purpose_label: &'static str,
        }

        pub(crate) const PROFILE: WelfareProfile = WelfareProfile {
            identity_code: "SFGY",
            p1: "0",
            has_legal_personality: true,
            purpose_label: "公益目的",
        };

        pub(crate) const SPEC: PrivateModuleSpec = PrivateModuleSpec {
            route_segment: "welfare",
            private_type: PrivateType::Welfare,
            title: "公益组织",
            description: "具有法人资格的非营利组织,管理公益属性和成员关系。",
            allowed_participant_roles: WELFARE_ROLES,
        };

        fn lock_input(input: &mut CreateInstitutionInput) -> Result<(), &'static str> {
            assert_module_spec(&SPEC);
            debug_assert_eq!(PROFILE.identity_code, "SFGY");
            debug_assert_eq!(PROFILE.p1, "0");
            const { assert!(PROFILE.has_legal_personality) };
            debug_assert_eq!(PROFILE.purpose_label, "公益目的");
            let rule = fixed_rule(SPEC.private_type)?;
            lock_input_to_rule(input, rule);
            Ok(())
        }

        pub(crate) async fn create(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(mut input): Json<CreateInstitutionInput>,
        ) -> Response {
            if let Err(msg) = lock_input(&mut input) {
                return onchina::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
            }
            registration::create_private_institution(state, headers, input).await
        }

        pub(crate) async fn list(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(mut query): Query<ListInstitutionQuery>,
        ) -> Response {
            query.category = Some("PRIVATE_INSTITUTION".to_string());
            query.private_type = Some(SPEC.private_type.as_code().to_string());
            registration::list_private_institutions(state, headers, query).await
        }
    }
}

pub(crate) mod registration {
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

    async fn registration_actor(
        state: &AppState,
        ctx: &AdminAuthContext,
        target: &str,
        institution: code::InstitutionCode,
    ) -> Result<AdminAuthContext, Response> {
        use entitybase::business_action::{
            ACTION_REGISTER_INSTITUTION, MODULE_INSTITUTION_REGISTRATION,
        };
        let roles: Vec<_> = ctx.roles.iter().filter(|role| {
            primitives::institution_constraints::registry_role_in_scope(
                ctx.institution_cid_number.as_bytes(), role.code.as_bytes(), target.as_bytes(), institution,
            )
        }).cloned().collect();
        if roles.is_empty() {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前岗位不能登记该机构"));
        }
        let candidates = ctx.clone().with_roles(roles);
        onchina::authentication::login::select_permission_role(
            state, &candidates, Some(MODULE_INSTITUTION_REGISTRATION),
            Some(ACTION_REGISTER_INSTITUTION), None,
        ).await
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
            registration_actor(&state, &ctx, &target, code).await?;
            if parent.is_some_and(|cid| {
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
        province_name: Option<String>,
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
                    let province = visible.select_province(query.province_name.as_deref())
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
        let province = scope.select_province(input.province_name.as_deref())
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
        let ctx = registration_actor(state, &ctx, &cid, code).await?;
        let role = ctx.role().ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "岗位已失效"))?;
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
                role.code.as_bytes(),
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
        if let Some(requested) = &query.province_name {
            if !scope.includes_province(requested) {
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
        let province = scope.select_province(query.province_name.as_deref());
        let province_names: Vec<_> = match province {
            Some(name) => vec![name],
            None => scope.provinces.iter().map(String::as_str).collect(),
        };
        let Some(province_codes) = province_names.iter().map(|name| province_code_by_name(name))
            .collect::<Option<Vec<_>>>().filter(|codes| !codes.is_empty())
        else {
            return api_error(StatusCode::FORBIDDEN, 1003, "province scope required");
        };
        let city = scope.locked_city_name.as_deref().or(query.city_name.as_deref());
        let city_code = match city {
            Some(city_name) => match province.and_then(|name| city_code_by_name(name, city_name)) {
                Some(code) => Some(code),
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city"),
            },
            None => None,
        };
        let page = match state.db.list_institutions_exact(
            filter,
            query.private_type.as_deref(),
            &province_codes,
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
        let province = payload.get("provinceName").and_then(|v| v.as_str());
        if scope.select_province(province).is_none() {
            return Err("http:forbidden:institution out of current admin scope".into());
        }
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
    mod naming_tests {
        registry_orgs_tests!(institutions_registration_naming_tests);
    }
}

pub(crate) mod roles {
    //! 注册局正常岗位登记；业务权限、当前人员任职和辖区均在同一最终块复核。 / The registration of the normal position of the registry; the business authority, current personnel position and jurisdiction are all reviewed in the same final block.
    use crate::*;
    use axum::{
        extract::State,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use codec::DecodeAll;
    use onchina::{
        authentication::login::AdminAuthContext,
        institutions::{
            build_chain_sign_output, encode_register_institution_roles, fetch_registration_roles_at,
            fetch_registration_snapshot, parse_role_action, select_registration_role,
            validate_action_people, InstitutionAssignmentChangeInput, InstitutionChainSignRequest,
            InstitutionRoleMutationInput, RegisterInstitutionRolesArgs,
        },
    };
    use serde::{Deserialize, Serialize};
    pub(crate) const PURPOSE_INSTITUTION_REGISTER_ROLES: &str = "INSTITUTION_REGISTER_ROLES";
    #[derive(Debug, Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct PrepareRegisterInstitutionRolesInput {
        pub cid_number: String,
        #[serde(default)]
        pub actor_role_code: String,
        pub expected_state_hash: String,
        pub initial_threshold: Option<u32>,
        #[serde(default)]
        pub role_mutations: Vec<InstitutionRoleMutationInput>,
        #[serde(default)]
        pub assignment_changes: Vec<InstitutionAssignmentChangeInput>,
    }
    fn input_error(error: String) -> axum::response::Response {
        api_error(StatusCode::BAD_REQUEST, 1001, &error)
    }
    fn read_error(error: String) -> axum::response::Response {
        tracing::warn!(%error,"read registrar roles failed");
        api_error(StatusCode::BAD_GATEWAY, 5002, "岗位链状态读取失败")
    }
    pub(crate) async fn prepare_register_institution_roles(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<PrepareRegisterInstitutionRolesInput>,
    ) -> axum::response::Response {
        let result=async {
            let ctx=require_admin_any(&state,&headers)?;authorization::rules::ensure_registry_admin(&ctx)?;
            let snapshot=fetch_registration_snapshot(&input.cid_number).await.map_err(read_error)?;
            super::directory::require_registrar(&ctx, &input.cid_number, Some(snapshot.block_hash)).await?;
            let hash=hex::decode(input.expected_state_hash.strip_prefix("0x").ok_or_else(||input_error("登记状态哈希无效".into()))?).map_err(|_|input_error("登记状态哈希无效".into()))?;
            if hash.as_slice()!=snapshot.state_hash() {return Err(api_error(StatusCode::CONFLICT,1007,"岗位登记状态已变化，请重新审阅"));}
            let actor=chain_runtime::identity_from_binding_parts(&ctx.institution_code,Some(&ctx.institution_cid_number)).map_err(read_error)?;
            let roles=fetch_registration_roles_at(&actor,&ctx.account_id,&input.cid_number,snapshot.block_hash).await.map_err(read_error)?;
            let choices: Vec<_> = roles.into_iter()
                .filter(|choice| ctx.roles.iter().any(|role| role.code == choice.role_code)).collect();
            let requested = input.actor_role_code.trim();
            let role = select_registration_role(&choices, (!requested.is_empty()).then_some(requested))
                .map_err(|e|api_error(StatusCode::FORBIDDEN,1003,e))?;
            let (role_mutations,assignment_changes)=parse_role_action(&snapshot,&input.role_mutations,&input.assignment_changes,true).map_err(input_error)?;
            if role_mutations.is_empty()&&assignment_changes.is_empty(){return Err(input_error("岗位登记内容不能为空".into()));}
            validate_action_people(&snapshot,&role_mutations,&assignment_changes).await.map_err(input_error)?;
            let call=encode_register_institution_roles(&RegisterInstitutionRolesArgs {is_private:snapshot.module_tag()==b"pri-mgmt",cid_number:input.cid_number.as_bytes().to_vec(),action:entitybase::InstitutionRoleRegistration{role_mutations,assignment_changes},institution_code:snapshot.institution.institution_code,actor_cid_number:ctx.institution_cid_number.as_bytes().to_vec(),actor_role_code:role.as_bytes().to_vec(),expected_state_hash:snapshot.state_hash(),initial_threshold:input.initial_threshold});
            let proof=authentication::passkey::require_passkey_assertion(&state,&headers,&ctx.account_id)?;
            build_chain_sign_output(&state,InstitutionChainSignRequest{account_id:&ctx.account_id,cid_number:&input.cid_number,purpose:PURPOSE_INSTITUTION_REGISTER_ROLES,call_data:call.call_data,chain_action:call.action,context:serde_json::json!({"cid_number":input.cid_number,"actor_cid_number":ctx.institution_cid_number,"actor_role_code":role,"op":"register_roles"})},&proof).await
        }.await;
        match result {
            Ok(data) => Json(ApiResponse {
                code: 0,
                message: "ok".into(),
                data,
            })
            .into_response(),
            Err(error) => error,
        }
    }
    pub(crate) async fn recheck_registration(
        _state: &AppState,
        ctx: &AdminAuthContext,
        session: &transactions::session::ChainSignSession,
    ) -> Result<(), axum::response::Response> {
        if !matches!(session.call_data.first(), Some(30) | Some(31))
            || session.call_data.get(1) != Some(&9)
        {
            return Err(input_error("会话用途与岗位登记调用不一致".into()));
        }
        let (target, action, actor, role, expected, _): (
            Vec<u8>,
            entitybase::InstitutionRoleRegistration,
            Vec<u8>,
            Vec<u8>,
            [u8; 32],
            Option<u32>,
        ) = DecodeAll::decode_all(&mut &session.call_data[2..])
            .map_err(|_| input_error("岗位登记调用损坏".into()))?;
        if actor != ctx.institution_cid_number.as_bytes()
            || ctx.role().is_none_or(|assignment| role != assignment.code.as_bytes())
        {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "原办理机构或岗位已变化",
            ));
        }
        let cid = session.context["cid_number"]
            .as_str()
            .ok_or_else(|| input_error("岗位登记上下文缺失".into()))?;
        if target != cid.as_bytes() {
            return Err(input_error("原调用目标与登记上下文不一致".into()));
        }
        let snapshot = fetch_registration_snapshot(cid).await.map_err(read_error)?;
        if session.call_data[0]
            != (if snapshot.module_tag() == b"pri-mgmt" {
                31
            } else {
                30
            })
        {
            return Err(input_error("原调用命名空间不一致".into()));
        }
        if snapshot.state_hash() != expected {
            return Err(api_error(StatusCode::CONFLICT, 1007, "岗位登记状态已变化"));
        }
        let identity = chain_runtime::identity_from_binding_parts(
            &ctx.institution_code,
            Some(&ctx.institution_cid_number),
        )
        .map_err(read_error)?;
        let choices = fetch_registration_roles_at(&identity, &ctx.account_id, cid, snapshot.block_hash)
            .await
            .map_err(read_error)?;
        select_registration_role(&choices, ctx.role().map(|role| role.code.as_str()))
            .map_err(|e| api_error(StatusCode::FORBIDDEN, 1003, e))?;
        validate_action_people(
            &snapshot,
            &action.role_mutations,
            &action.assignment_changes,
        )
        .await
        .map_err(input_error)
    }
}

pub(crate) mod directory {
    //! 全国最终确认公开机构目录。机构档案始终由本节点数据库单独管理。

    use entitybase::institution_name::{Field, Scope};
    use onchina::chain_runtime::InstitutionDirectoryEntry;
    use std::collections::{BTreeSet, HashMap};
    use std::sync::{LazyLock, RwLock};
    use std::time::Duration;

    #[derive(Default)]
    struct Directory {
        entries: HashMap<String, InstitutionDirectoryEntry>,
        names: HashMap<String, BTreeSet<String>>,
    }

    impl Directory {
        fn new(entries: Vec<InstitutionDirectoryEntry>) -> Self {
            let mut result = Self::default();
            for entry in entries {
                for name in entry.names.iter().filter(|name| !name.is_empty()) {
                    result
                        .names
                        .entry(name.to_lowercase())
                        .or_default()
                        .insert(entry.cid.clone());
                }
                result.entries.insert(entry.cid.clone(), entry);
            }
            result
        }
        fn lookup(&self, query: &str) -> Vec<InstitutionDirectoryEntry> {
            let mut cids = self
                .names
                .get(&query.to_lowercase())
                .cloned()
                .unwrap_or_default();
            if self.entries.contains_key(query) {
                cids.insert(query.to_owned());
            }
            cids.iter()
                .filter_map(|cid| self.entries.get(cid).cloned())
                .collect()
        }
    }

    #[derive(Default)]
    struct Snapshot {
        directory: Directory,
        available: bool,
    }

    static SNAPSHOT: LazyLock<RwLock<Snapshot>> = LazyLock::new(RwLock::default);

    pub(crate) async fn sync() {
        loop {
            match tokio::time::timeout(
                Duration::from_secs(60),
                onchina::chain_runtime::read_institution_directory(),
            )
            .await
            {
                Ok(Ok(entries)) => {
                    let directory = Directory::new(entries);
                    if let Ok(mut snapshot) = SNAPSHOT.write() {
                        *snapshot = Snapshot {
                            directory,
                            available: true,
                        };
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "public institution directory synchronization timed out");
                    if let Ok(mut snapshot) = SNAPSHOT.write() {
                        snapshot.available = false;
                    }
                }
                Ok(Err(error)) => {
                    tracing::warn!(%error, "public institution directory synchronization failed");
                    if let Ok(mut snapshot) = SNAPSHOT.write() {
                        snapshot.available = false;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(90)).await;
        }
    }

    pub(crate) fn lookup(query: &str) -> (Vec<InstitutionDirectoryEntry>, bool) {
        let Ok(snapshot) = SNAPSHOT.read() else {
            return (Vec::new(), false);
        };
        (snapshot.directory.lookup(query), snapshot.available)
    }

    pub(crate) fn name_exists<'a>(
        entries: impl IntoIterator<Item = &'a InstitutionDirectoryEntry>,
        field: Field,
        name: &str,
        scope: Scope,
    ) -> bool {
        let name = field.normalize(name);
        entries.into_iter().any(|entry| {
            field.normalize(&entry.names[field.index()]) == name
                && Scope::for_cid(entry.cid.as_bytes()).is_ok_and(|other| scope.conflicts_with(other))
        })
    }

    pub(crate) fn enrich(row: &mut serde_json::Value, entry: &InstitutionDirectoryEntry) {
        for (field, name) in [
            "fullName",
            "shortName",
            "fullNameZh",
            "shortNameZh",
            "fullNameEn",
            "shortNameEn",
        ]
        .into_iter()
        .zip(&entry.names)
        {
            row[field] = serde_json::json!(name);
        }
        row["registrarCidNumber"] = serde_json::json!(entry.registrar);
        row["registrarName"] = serde_json::json!(entry.registrar.as_deref().map(registrar_name));
    }

    pub(crate) fn registrar_name(cid: &str) -> String {
        if let Ok(snapshot) = SNAPSHOT.read() {
            if let Some(entry) = snapshot.directory.entries.get(cid) {
                if onchina::chain_runtime::is_tier1_registry(&entry.code) {
                    return "联邦注册局".to_owned();
                }
                for name in [&entry.names[2], &entry.names[0]] {
                    if !name.is_empty() {
                        return name.clone();
                    }
                }
            }
        }
        cid.to_owned()
    }

    pub(crate) fn entry(cid: &str) -> Option<InstitutionDirectoryEntry> {
        SNAPSHOT.read().ok()?.directory.entries.get(cid).cloned()
    }

    pub(crate) fn available() -> bool {
        SNAPSHOT.read().is_ok_and(|snapshot| snapshot.available)
    }

    pub(crate) async fn require_registrar(
        ctx: &onchina::authentication::login::AdminAuthContext,
        cid: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<(), axum::response::Response> {
        onchina::chain_runtime::require_institution_registrar(ctx, cid, block_hash).await
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn index_matches_all_names_exactly_without_repeating_an_institution() {
            let names = [
                "测试机构甲",
                "同名简称",
                "测试机构甲",
                "同名简称",
                "Example A",
                "EXA",
            ]
            .map(str::to_owned);
            let other_names = [
                "测试机构乙",
                "同名简称",
                "测试机构乙",
                "同名简称",
                "Example B",
                "EXB",
            ]
            .map(str::to_owned);
            let directory = Directory::new(vec![
                InstitutionDirectoryEntry {
                    cid: "CID-A".into(),
                    code: "CGOV".into(),
                    names,
                    is_private: false,
                    registrar: Some("REGISTRY".into()),
                },
                InstitutionDirectoryEntry {
                    cid: "CID-B".into(),
                    code: "CGOV".into(),
                    names: other_names,
                    is_private: false,
                    registrar: None,
                },
            ]);
            assert_eq!(directory.lookup("同名简称").len(), 2);
            assert_eq!(directory.lookup("EXample a")[0].cid, "CID-A");
            assert_eq!(
                directory.lookup("CID-A")[0].registrar.as_deref(),
                Some("REGISTRY")
            );
            assert!(directory.lookup("测试机构").is_empty());
        }

        #[test]
        fn registration_names_match_only_the_selected_field_and_scope() {
            let cid = primitives::cid::generator::generate_cid_number(
                primitives::cid::generator::GenerateCidNumberInput {
                    public_key: "registration-name-test",
                    p1: "0",
                    province_code: "GD",
                    province_name: "广东省",
                    city_code: "001",
                    city_name: "测试市",
                    year: 2026,
                    institution: "CGOV",
                },
            )
            .unwrap();
            let scope = Scope::for_cid(cid.as_bytes()).unwrap();
            let entry = InstitutionDirectoryEntry {
                cid,
                code: "CGOV".into(),
                is_private: false,
                registrar: None,
                names: [
                    "机构全称",
                    "简称",
                    "中文全称",
                    "中简",
                    "Example Full",
                    "Example",
                ]
                .map(str::to_owned),
            };
            let entries = [&entry];
            assert!(name_exists(entries, Field::English, "eXamPle FULL", scope));
            assert!(!name_exists(entries, Field::Chinese, "机构全称", scope));
            assert!(!name_exists(entries, Field::English, "Example", scope));
            assert!(name_exists(
                entries,
                Field::Chinese,
                "中文全称",
                Scope::Nationwide
            ));
            assert!(!name_exists(
                entries,
                Field::Chinese,
                "中文全称",
                Scope::City(*b"XX", *b"001")
            ));
        }
    }
}
