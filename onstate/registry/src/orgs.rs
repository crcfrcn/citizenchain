//! 注册局机构业务。公权与私权分类、登记申请、机构资料和全国公开目录各自维护。

#[cfg(test)]
#[macro_use]
#[path = "../tests/orgs.rs"]
mod test_sources;
pub(crate) mod government {
    //! 组织链上公权机构投影、目录查询及显式链目录核验。 / Projection of public authorities on the organization chain, catalog query and explicit chain catalog verification.

    pub(crate) mod chain_audit {
        //! 注册局显式全量目录验收，启动抽样由平台负责。 / The registration bureau explicitly accepts the full catalog, and the platform is responsible for the start-up sampling.
        use onstate::client::catalog::{audit_one, constant_institutions, names_match, AuditError};
        use nodeon::chain_runtime;
        use std::collections::BTreeMap;
        pub(crate) fn full_audit_blocking() -> Result<(), String> {
            let rt = tokio::runtime::Runtime::new().map_err(|e| format!("audit runtime: {e}"))?;
            rt.block_on(async {
                let foundation = genesis::genesis::CITIZENCHAIN_FOUNDATION;
                audit_one(
                    foundation.cid_number,
                    &genesis::cid::official_derive::builtin_institution_name(foundation.cid_number.as_bytes()).expect("foundation names"),
                )
                .await
                .map_err(|error| match error {
                    AuditError::Mismatch(message) | AuditError::Unreachable(message) => message,
                })?;
                let mut local: BTreeMap<Vec<u8>, genesis::cid::official_template::InstitutionName> = constant_institutions()
                    .into_iter()
                    .map(|(cid, names)| (cid.into_bytes(), names))
                    .collect();
                genesis::cid::official_derive::for_each_public_institution(|item| {
                    let cid = item.cid_number;
                    local.insert(
                        cid.as_bytes().to_vec(),
                        genesis::cid::official_derive::builtin_institution_name(cid.as_bytes()).expect("derived institution names"),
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
        use nodeon::authentication::login::require_admin_any;
        use onstate::access::registry_business_scope;
        use nodeon::cid::china::{city_code_by_name, province_code_by_name, town_code_by_name};
        use nodeon::institutions::InstitutionListRow;
        use nodeon::response::ApiResponse;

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

        /// GET /api/onstate/registry/institutions/gov
        ///
        /// 公权机构列表来自链上投影缓存,进入市详情时直接展示。 / The list of public authorities comes from the on-chain projection cache and is displayed directly when entering the market details.
        /// `q` 只作为已展示列表的过滤条件,不能再作为是否返回数据的前提。 / `q` is only used as a filter for the displayed list, and can no longer be used as a prerequisite for whether to return the data.
        pub(crate) async fn list_official_institutions(
            State(state): State<AppState>,
            headers: HeaderMap,
            axum::extract::Query(query): axum::extract::Query<ListOfficialInstitutionQuery>,
        ) -> impl IntoResponse {
            if query.town_name.is_none() && matches!(query.institution_code.as_deref(), None | Some("CREG")) {
                return super::super::registration::list_institutions_inner(
                    state,
                    headers,
                    super::super::registration::ListInstitutionQuery {
                        category: Some("GOV_INSTITUTION".into()),
                        detail_cid: None,
                        city_registries: query.institution_code.is_some(),
                        private_type: None,
                        province_name: query.province_name,
                        city_name: query.city_name,
                        q: query.q,
                        cursor: query.cursor,
                        page_size: query.page_size,
                        min_finalized_block: None,
                    },
                    false,
                ).await.into_response();
            }
            let ctx = match require_admin_any(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            if let Err(resp) = onstate::access::ensure_registry_business(&ctx) {
                return resp;
            }
            let scope = registry_business_scope(&ctx);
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
                None if scope.nationwide => nodeon::cid::china::provinces().iter().map(|province| province.province_name).collect(),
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
                &ctx.institution_cid_number,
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
        use onstate::client::indexer::db::government::{chain_projection_ready, current_chain_projection_version};
        pub(crate) fn list_official(
            state: &AppState,
            registrar: &str,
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
            // 公开目录在联邦索引内按已核验的辖区过滤，市级登记和写入仍使用当前注册局。
            let index = match onstate::client::catalog::public_index(&state.db) {
                Ok(index) => index,
                Err(_) => return api_error(StatusCode::SERVICE_UNAVAILABLE, 1004, "公开机构目录暂不可用"),
            };
            let mut page = match index.list_official_institutions_scope(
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
            for item in &mut page.items {
                if let Some(entry) = super::super::directory::entry(&item.cid_number) {
                    item.registrar_cid_number = entry.registrar;
                }
                item.can_manage_registration = Some(item.registrar_cid_number.as_deref() == Some(registrar));
            }
            page.manifest_version = current_chain_projection_version(&index);
            page.catalog_status = Some("OK".to_string());
            if page.items.is_empty() {
                match chain_projection_ready(&index) {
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
        use crate::institutions::registration::records::CreateInstitutionInput;
        use nodeon::AppState;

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
                return nodeon::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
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
        use crate::institutions::registration::records::CreateInstitutionInput;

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
                    nodeon::institutions::PRIVATE_TYPE_SOLE => Some(Self::Sole),
                    nodeon::institutions::PRIVATE_TYPE_PARTNERSHIP => Some(Self::Partnership),
                    nodeon::institutions::PRIVATE_TYPE_COMPANY => Some(Self::Company),
                    nodeon::institutions::PRIVATE_TYPE_CORPORATION => Some(Self::Corporation),
                    nodeon::institutions::PRIVATE_TYPE_WELFARE => Some(Self::Welfare),
                    nodeon::institutions::PRIVATE_TYPE_ASSOCIATION => Some(Self::Association),
                    _ => None,
                }
            }

            pub(crate) fn as_code(self) -> &'static str {
                match self {
                    Self::Sole => nodeon::institutions::PRIVATE_TYPE_SOLE,
                    Self::Partnership => nodeon::institutions::PRIVATE_TYPE_PARTNERSHIP,
                    Self::Company => nodeon::institutions::PRIVATE_TYPE_COMPANY,
                    Self::Corporation => nodeon::institutions::PRIVATE_TYPE_CORPORATION,
                    Self::Welfare => nodeon::institutions::PRIVATE_TYPE_WELFARE,
                    Self::Association => nodeon::institutions::PRIVATE_TYPE_ASSOCIATION,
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
        use crate::institutions::registration::records::CreateInstitutionInput;
        use nodeon::AppState;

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
                return nodeon::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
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
        use crate::institutions::registration::records::CreateInstitutionInput;
        use nodeon::AppState;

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
                return nodeon::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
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
        use crate::institutions::registration::records::CreateInstitutionInput;
        use nodeon::AppState;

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
                return nodeon::api_error(StatusCode::BAD_REQUEST, 1001, msg);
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
        use crate::institutions::registration::records::CreateInstitutionInput;
        use nodeon::AppState;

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
                return nodeon::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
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
        use crate::institutions::registration::records::CreateInstitutionInput;
        use nodeon::AppState;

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
                return nodeon::api_error(axum::http::StatusCode::BAD_REQUEST, 1001, msg);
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
    //! 机构初次登记、首任岗位、登记列表和登记后资料。

    use axum::{
        Json,
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
    };

    use crate::*;
    use entitybase::institution_name::{Field as NameField, Scope as NameScope};
    use nodeon::authentication::login::{AdminAuthContext, require_admin_any};
    use onstate::access::registry_business_scope;
    use nodeon::chain_runtime::{InstitutionNameConflicts, institution_name_conflicts_at};
    use nodeon::cid::china::{city_code_by_name, province_code_by_name};
    use nodeon::institutions::InstitutionListRow;
    use self::records::{CreateInstitutionInput, InstitutionListFilter, initial_institution_roles, list_institutions_exact};
    use genesis::cid::{code, number};

    pub(in crate::institutions) mod records {
        //! 登记请求字段、首任岗位及本局登记列表。

        use nodeon::{Db, PageResult};
        use nodeon::cid::canonical_search_cid;
        use nodeon::institutions::{InstitutionListRow, InstitutionRoleMutationInput, institution_row_from_pg_row, permission};
        use onpsql::db::SqlConnection;
        use serde::Deserialize;

        // ─── 请求/响应 DTO ────────────────────────────────────────────── / ─── Request/Response DTO ──────────────────────────────────────────

        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub struct CreateInstitutionInput {
            /// 机构主体属性，按登记类型及所属法人核验。 / Institution subject property, validated against the kind and parent.
            pub subject_property: String,
            pub p1: Option<String>,
            pub province_name: Option<String>,
            pub city_name: String,
            /// 镇级公权机构运行期注册时必填;非镇级机构必须为空。 / It is required to fill in the registration of the operation period of the township-level public authority; non-township-level institutions must be blank.
            #[serde(default)]
            pub town_name: Option<String>,
            pub institution: String,
            /// 教育机构业务分类。仅 `institution=JY` 的教育入口使用,不参与 CID 号生成。 / Business classification of educational institutions. Only the educational entrance of `institution=JY` is used, and does not participate in the generation of CID number.
            #[serde(default)]
            pub education_type: Option<String>,
            /// 机构全称。私权、公权和教育新增都应在创建阶段写入 full_name。 / The full name of the institution. Private rights, public rights and education additions should be written into full_name at the creation stage.
            pub full_name: Option<String>,
            /// 所属法人身份ID。仅需要挂靠的非法人(F)使用;个体经营和无限合伙是独立非法人, / The identity ID of the legal person to which it belongs. Only non-incorporated persons (F) need to be used; self-employment and unlimited partnerships are independent and illegal persons.
            /// 不接受所属法人。 / The affiliated legal person is not accepted.
            #[serde(default)]
            pub parent_cid_number: Option<String>,
            pub short_name: Option<String>,
            pub full_name_zh: Option<String>,
            pub short_name_zh: Option<String>,
            pub full_name_en: Option<String>,
            pub short_name_en: Option<String>,
            /// 私权机构类型。私权入口创建时必传,由后端锁定主体属性和机构码。 / Types of private rights institutions. When the private right entrance is created, it must be passed on, and the main attribute and institutional code are pinned by the back-end.
            #[serde(default)]
            pub private_type: Option<String>,
            /// 合伙类型。private_type=PARTNERSHIP 时必传,其它类型不接收。 / Partnership type. private_type=PARTNERSHIP must be transmitted, and other types will not be accepted.
            #[serde(default)]
            pub partnership_kind: Option<String>,
            #[serde(default)]
            pub representative_person_cid: String,
            #[serde(default)]
            pub initial_system_administrators: Vec<String>,
            #[serde(default)]
            pub initial_account_administrators: Vec<String>,
            #[serde(default)]
            pub representative_wallet: String,
            #[serde(default)]
            pub administrator_wallets: Vec<String>,
            #[serde(default)]
            pub approval_expires_at: Option<i64>,
            #[serde(default)]
            pub approval_responses: Vec<String>,
            pub approval_index: Option<usize>,
            pub approval_response: Option<String>,
            #[serde(default)]
            pub approve_representative: bool,
            pub representative_approval_response: Option<String>,
            pub trade_name: Option<String>,
            pub trade_area: Option<String>,
            pub trade_mode: Option<String>,
            pub trade_proof_id: Option<String>,
        }

        /// 注册局机构列表的筛选项，与数据库机构分类分别处理。
        ///
        /// JY 教育机构统一归教育 tab,私权目标类型归 private tab,公权目录仍承接公权本体 / JY educational institutions are unified in the education tab, the target type of private rights belongs to private tab, and the public power catalog still undertakes the ontology of public rights.
        /// 和公权下属非法人: / And unincorporated persons under public power:
        /// - `Private`:私权 tab = 目标私权类型,可用 private_type 继续过滤; / - `Private`: Privacy tab = target privacy type, which can be used to continue filtering with private_type;
        /// - `Gov`:公权 tab = 非 JY 公权机构 + 父级为公法人的非 JY 非法人; / - `Gov`: Public authority tab = non-JY public authority agency + non-JY non-JY legal person who is a public legal person at the parent level;
        /// - `Education`:教育 tab = 确定性国家/市公民教育委员会 + 法人学校 + F+JY 分支机构。 / - `Education`: Education tab = Determine National/City Civic Education Committee + Legal School + F+JY Branch.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum InstitutionListFilter {
            Private,
            Gov,
            Education,
            CityRegistries,
        }

        impl InstitutionListFilter {
            /// 拼进列表 SQL 的静态过滤子句(三分支均为静态字面量,无注入面)。 / Static filter clauses of the stitching list SQL (all three branches are static literal quantities, no injection surface).
            pub fn sql_clause(&self) -> &'static str {
                match self {
                    Self::Private => {
                        "AND s.subject_kind = 'PRIVATE_INSTITUTION' AND s.private_type IS NOT NULL"
                    }
                    Self::Gov => {
                        "AND ((s.subject_kind = 'GOV_INSTITUTION'
                           AND s.institution_code <> 'CREG'
                           AND s.education_type IS NULL
                           AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH'))
                          OR (s.institution_code IN ('SFGT', 'SFGP', 'UNIN')
                              AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH')
                              AND par.subject_kind = 'GOV_INSTITUTION'))"
                    }
                    Self::CityRegistries => "AND s.record_kind = 'PUBLIC' AND s.institution_code = 'CREG'",
                    Self::Education => {
                        "AND (s.institution_code IN ('NED', 'CEDU', 'GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH')
                           OR s.education_type IS NOT NULL)"
                    }
                }
            }
        }

        pub fn initial_institution_roles(
            system: Vec<String>,
            accounts: Vec<String>,
            roles: Vec<InstitutionRoleMutationInput>,
        ) -> Result<entitybase::registration::InitialInstitutionRoles, String> {
            use entitybase::{InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionRoleMutation};
            let system = system.iter()
                .map(|cid| nodeon::cid::canonical_person_search_cid(cid).ok_or("首任系统管理员人员 CID 无效"))
                .collect::<Result<Vec<_>, _>>()?;
            let accounts = accounts.iter()
                .map(|cid| nodeon::cid::canonical_person_search_cid(cid).ok_or("首任账户管理员人员 CID 无效"))
                .collect::<Result<Vec<_>, _>>()?;
            if system.len() < entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS
                || system.iter().collect::<std::collections::BTreeSet<_>>().len() != system.len()
            {
                return Err("首任系统管理员须至少两名不同人员".into());
            }
            // 法定代表人、管理员确认和最终登记签名共用首任名册校验。
            let system_limit = entitybase::seats::SYSTEM_LIMIT;
            if system.len() > system_limit as usize {
                return Err(format!("首任系统管理员最多{system_limit}名"));
            }
            if accounts.len() < entitybase::roles::ACCOUNT_ADMINISTRATOR.seats.min as usize
                || accounts.iter().collect::<std::collections::BTreeSet<_>>().len() != accounts.len() {
                return Err("首任账户管理员须至少三名不同人员".into());
            }
            let account_limit = entitybase::seats::ACCOUNT_LIMIT;
            if accounts.len() > account_limit as usize {
                return Err(format!("首任账户管理员最多{account_limit}名"));
            }
            let roles = roles.into_iter().map(|role| {
                if role.mutation != onpsql::db::sql::institutions::PARSE_GOVERNANCE_CHANGES_CREATE || role.role_code.is_some() || role.active.is_some() {
                    return Err("首次登记仅接受新建自定义岗位".into());
                }
                let role_name = role.role_name.filter(|name| !name.trim().is_empty()).ok_or("岗位名称无效")?;
                let seats = role.seats.filter(|seats| *seats > 0).ok_or("岗位席位无效")?;
                let permissions = role.permissions.iter().map(permission).collect::<Result<Vec<_>, _>>()?;
                let assignments = role.assignments.into_iter().map(|entry| entitybase::InstitutionAssignmentTarget {
                    person_cid: entry.person_cid.into_bytes(), term_start: entry.term_start, term_end: entry.term_end,
                    assignment_source: InstitutionAssignmentSource::Registry, assignment_source_ref: Vec::new(),
                    assignment_status: InstitutionAssignmentStatus::Active,
                }).collect();
                Ok(InstitutionRoleMutation::Create {
                    role_name: role_name.trim().as_bytes().to_vec(), term_required: role.term_required, seats, permissions, assignments,
                })
            }).collect::<Result<_, String>>()?;
            Ok(entitybase::registration::InitialInstitutionRoles {
                system_administrators: system.into_iter().map(String::into_bytes).collect(),
                account_administrators: accounts.into_iter().map(String::into_bytes).collect(),
                roles,
            })
        }

        // 参数逐项对应稳定 SQL 过滤维度，封装结构会掩盖调用点的查询范围，故保持显式参数。 / The parameters correspond to the stable SQL filtering dimension one by one, and the encapsulation structure will cover the query range of the call point, so the explicit parameters are maintained.
        #[allow(clippy::too_many_arguments)]
        pub fn list_institutions_exact(
            db: &Db,
            filter: InstitutionListFilter,
            private_type: Option<&str>,
            province_codes: &[&str],
            city_code: Option<&str>,
            keyword: &str,
            registrar: &str,
            chain_cids: &[String],
            cursor: Option<&str>,
            page_size: usize,
        ) -> Result<PageResult<InstitutionListRow>, String> {
            let keyword = keyword.trim();
            if let Some(cid) = cursor {
                nodeon::cid::validate_cid_number_format(cid).map_err(|_| "invalid page cursor")?;
            }
            let private_type = private_type
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string);
            let province_codes: Vec<_> = province_codes.iter().map(|code| (*code).to_owned()).collect();
            let city_code = city_code.map(str::to_string);
            let cid = canonical_search_cid(keyword);
            let keyword = keyword.to_owned();
            db.with_client(move |conn| {
                let fetch_limit = i64::try_from(page_size.saturating_add(1))
                    .map_err(|_| "page_size too large".to_string())?;
                // 过滤子句来自 InstitutionListFilter 的静态字面量(教育=手动 JY 行, / The filter clause comes from the static literal of InstitutionListFilter (education = manual JY line,
                // 非法人按父级属性分流到公权/私权),无注入面;par 是子句依赖的父级别名, / Incorporated persons are diverted to public/private rights according to parent-level attributes), no injection surface; par is the parent-level name dependent on the clause,
                // 父级允许跨省(私法人全国),故只按 cid_number 关联不限定 province_code。 / The parent level allows cross-provincial (private legal person nationwide), so it is only linked by cid_number and does not limit province_code.
                let sql = onpsql::db::sql::institutions::list(filter.sql_clause());
                let rows = conn
                    .read_rows(
                        sql.as_str(),
                        &[
                            &province_codes,
                            &city_code,
                            &keyword,
                            &fetch_limit,
                            &private_type,
                            &cursor,
                            &cid,
                            &registrar,
                            &chain_cids,
                        ],
                    )
                    .map_err(|e| format!("query subjects failed: {e}"))?;
                let has_more = rows.len() > page_size;
                let items = rows.iter().take(page_size)
                    .map(institution_row_from_pg_row)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| format!("decode institution list failed: {error}"))?;
                let next_cursor = has_more.then(|| items.last()).flatten()
                    .map(|item| item.cid_number.clone());
                Ok(PageResult {
                    items, page_size, next_cursor, has_more,
                    manifest_version: None, catalog_status: None,
                })
            })
        }

        #[cfg(test)]
        #[allow(clippy::expect_used, clippy::unwrap_used)]
        mod tests {
            registry_orgs_tests!(institution_registration_records);
        }
    }

    pub(crate) mod information {
        //! 机构资料修订、所属法人搜索、法定代表人照片与名称冷签。

        use axum::{extract::{Multipart, Path, State}, http::{HeaderMap, StatusCode}, response::IntoResponse, Json};
        use nodeon::{api_error, ApiResponse, AppState, Db};
        use nodeon::authentication::login::require_admin_any;
        use onstate::access::registry_business_scope;
        use nodeon::cid::InstitutionCategory;
        use nodeon::institutions::{LegalRepresentativePhoto, MAX_LEGAL_REP_PHOTO_BYTES};
        use onpsql::db::SqlConnection;
        use serde::{Deserialize, Serialize};
        use chrono::Utc;
        use nodeon::authentication::{actions::require_admin_security_grant, operation_auth::AdminActionType};
        use nodeon::institutions::{
            build_chain_sign_output, chain_action_code, InstitutionChainSignRequest,
        };

        /// 所属法人选择器使用的机构信息。
        #[derive(Debug, Serialize)]
        #[serde(rename_all = "camelCase")]
        struct ParentInstitutionRow {
            pub cid_number: String,
            pub full_name: String,
            /// 私权机构类型。前端只用于展示父级机构事实,不派生链上业务角色。 / Types of private rights institutions. The front-end is only used to show the facts of the parent institution, and does not derive the business role on the chain.
            #[serde(skip_serializing_if = "Option::is_none")]
            pub private_type: Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub partnership_kind: Option<String>,
            pub category: InstitutionCategory,
            /// 盈利属性。非法人创建时前端按"盈利属性附属于所属法人"用它推导 F 的 p1 / Profitable attributes. When an unincorporated person is created, the front-end uses it to derive F's p1 according to "profit attribute attached to the legal person"
            /// (公法人父级恒 0;私法人父级继承该值),后端 `parentage::inherited_p1` 复核。 / (Public legal person parent level constant 0; private legal person parent level inherits the value), back-end `parentage::inherited_p1` review.
            pub p1: String,
            pub province_name: String,
            pub city_name: String,
            #[serde(default)]
            pub town_name: String,
        }

        #[derive(Debug, serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub struct SearchParentsQuery {
            pub q: Option<String>,
            /// 非法人落位省、市，用于按所属法人规则预过滤。
            pub province_name: Option<String>,
            pub city_name: Option<String>,
            /// 限定父级属性:S=仅私法人(私权入口) / G=仅公法人(公权入口);不传=两者(详情页改挂)。 / Limited parent attributes: S = private legal person only (private rights entrance) / G = public legal person only (public rights entrance); no transmission = both (details page change).
            pub parent_property: Option<String>,
        }

        /// 所属法人搜索。SQL 预过滤与 `onstate/registry/src/orgs.rs 的所属法人规则` 规则同源(注释互引): / Search for affiliated legal persons. SQL pre-filter is the same source as the `onstate/registry/src/orgs.rs 的所属法人规则` rule (comment reciprocal):
        /// - f_institution=JY → 仅本市法人教育机构(手动 JY 行,G/S); / - f_institution=JY → Only legal educational institutions in the city (manual JY line, G/S);
        /// - 其它 → 私法人 S(非学校,全国) ∪ 公法人 G(非学校;手动行/市镇级同市、省级同省、国家级不限); / - Other → Private legal person S (non-school, national) ∪ Public legal person G (non-school; manual line/municipal level and city, provincial level and province, national level unlimited);
        /// - parent_property 进一步收窄到单边。 / - parent_property further narrows to one side.
        pub async fn search_parent_institutions(
            State(state): State<AppState>,
            headers: HeaderMap,
            axum::extract::Query(query): axum::extract::Query<SearchParentsQuery>,
        ) -> impl IntoResponse {
            let ctx = match require_admin_any(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let q = query.q.as_deref().unwrap_or("").trim().to_lowercase();
            if q.is_empty() {
                return Json(ApiResponse {
                    code: 0,
                    message: "ok".to_string(),
                    data: Vec::<ParentInstitutionRow>::new(),
                })
                .into_response();
            }
            let province = query
                .province_name
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let city = query
                .city_name
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if province.is_empty() || city.is_empty() {
                // 地域预过滤依赖非法人落位省市;缺参直接拒绝,不退化成全国搜索 / Geographical pre-filtering relies on unincorporated people to place provinces and cities; lack of reference is directly rejected, and does not degrade into a national search.
                return api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "province_name/city_name are required",
                );
            }
            // 管辖校验:父机构候选搜索必须落在当前管理员可见域内,绝不允许跨省/市探查他辖区机构。 / Jurisdiction verification: The candidate search of the parent institution must be within the visible domain of the current administrator, and it is never allowed to explore institutions under other jurisdictions across provinces/cities.
            // 不校验镇:SearchParentsQuery 无镇维度,父机构粒度到市;镇级管理员已被 includes_city 限定本市。 / Do not check the town: SearchParentsQuery has no town dimension, and the parent institution is granular to the city; the town-level administrator has been limited to the city by includes_city.
            let scope = registry_business_scope(&ctx);
            if !scope.includes_province(&province) || !scope.includes_city(&city) {
                return api_error(StatusCode::FORBIDDEN, 1003, "out of admin scope");
            }
            // subjects 已不存行政区名字,地域预过滤改按 china.sqlite 派生的 code 走单源。 / Subjects no longer have the name of the administrative district, and the geographical pre-filtering is changed to the code derived from china.sqlite to the single source.
            let Some(province_code) = nodeon::cid::china::province_code_by_name(&province) else {
                return api_error(StatusCode::BAD_REQUEST, 1001, "unknown province");
            };
            let Some(city_code) = nodeon::cid::china::city_code_by_name(&province, &city) else {
                return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city");
            };
            let province_code = province_code.to_string();
            let city_code = city_code.to_string();
            let parent_property = match query.parent_property.as_deref().map(str::trim) {
                None | Some("") => None,
                Some("S") => Some("S".to_string()),
                Some("G") => Some("G".to_string()),
                Some(_) => return api_error(StatusCode::BAD_REQUEST, 1001, "parent_property 仅 S/G"),
            };
            let result = state.db.with_client(move |conn| {
                // 候选父级按非法人规则预过滤(与 unincorporated_org::parent_locality_rule 同源)。 / The candidate parent is pre-filtered according to the unincorporated rule (same source as unincorporated_org::parent_locality_rule).
                // UNIN 是通用从属,可挂任意法人父级(私法人 S / 公法人 G)。地域规则:学校/大学父级 → 同市, / UNIN is a general subordinate, which can be hung at the parent level of any legal person (private legal person S / public legal person G). Geographical rules: school/university parent level → the same city,
                // 非学校私法人 → 全国,非学校公法人 → 按机构码行政层级。$4 = parent_property 过滤(S/G)。 / Non-school private legal person → national, non-school public legal person → administrative hierarchy according to the institution code. $4 = parent_property filter (S/G).
                // 私法人由机构码集合判定,公法人由 category 判定,层级由 institution_code 集合判定。 / Private legal persons are determined by the institution code collection, public legal persons are determined by category, and the hierarchy is determined by institution_code collection.

                let sql = onpsql::db::sql::institutions::parent_candidates();
                let rows = conn
                    .read_rows(
                        sql.as_str(),
                        &[&q, &province_code, &city_code, &parent_property],
                    )
                    .map_err(|e| format!("query parent institutions failed: {e}"))?;
                let mut output = Vec::with_capacity(rows.len());
                for row in rows {
                    let category_text: String = row.get(4);
                    let Some(category) = nodeon::institutions::institution_category_from_text(category_text.as_str())
                    else {
                        continue;
                    };
                    // 省/市/镇名字按 code 现场从 china.sqlite 派生,DTO 仍带名字。 / The name of the province/city/town is derived from china.sqlite according to the code workspace, and DTO still has the name.
                    let row_province_code: String = row.get(6);
                    let row_city_code: Option<String> = row.get(7);
                    let row_town_code: String = row.get(8);
                    let (province_name, city_name, town_name) = nodeon::cid::china::area_display_names(
                        row_province_code.as_str(),
                        row_city_code.as_deref(),
                        Some(row_town_code.as_str()),
                    );
                    output.push(ParentInstitutionRow {
                        cid_number: row.get(0),
                        full_name: row.get(1),
                        private_type: row.get(2),
                        partnership_kind: row.get(3),
                        category,
                        p1: row.get(5),
                        province_name,
                        city_name,
                        town_name,
                    });
                }
                Ok(output)
            });
            let hits = match result {
                Ok(v) => v,
                Err(err) => {
                    let message = format!("query parent institutions failed: {err}");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                }
            };
            Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: hits,
            })
            .into_response()
        }

        pub async fn upload_legal_representative_photo(
            State(state): State<AppState>,
            headers: HeaderMap,
            mut multipart: Multipart,
        ) -> impl IntoResponse {
            let ctx = match require_admin_any(&state, &headers) {
                Ok(ctx) => ctx,
                Err(resp) => return resp,
            };
            let mut upload = None;
            loop {
                let field = match multipart.next_field().await {
                    Ok(Some(field)) => field,
                    Ok(None) => break,
                    Err(err) => return api_error(err.status(), 1001, "读取证件照失败"),
                };
                if field.name().unwrap_or("") != "file" {
                    continue;
                }
                if upload.is_some() {
                    return api_error(StatusCode::BAD_REQUEST, 1001, "一次只能上传一张证件照");
                }
                let name = field.file_name().unwrap_or("").trim().to_string();
                let mime = field.content_type().unwrap_or("").to_string();
                if name.is_empty() {
                    return api_error(StatusCode::BAD_REQUEST, 1001, "file name is required");
                }
                if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
                    return api_error(StatusCode::BAD_REQUEST, 1001, "证件照只支持 JPEG/PNG/WebP");
                }
                let bytes = match field.bytes().await {
                    Ok(bytes) => bytes,
                    Err(err) => return api_error(err.status(), 1001, "读取证件照失败"),
                };
                if bytes.is_empty() {
                    return api_error(StatusCode::BAD_REQUEST, 1001, "file is empty");
                }
                if bytes.len() > MAX_LEGAL_REP_PHOTO_BYTES as usize {
                    return api_error(StatusCode::PAYLOAD_TOO_LARGE, 1001, "证件照不能超过 5MB");
                }
                upload = Some((name, mime, bytes.to_vec()));
            }
            let Some((name, mime, bytes)) = upload else {
                return api_error(StatusCode::BAD_REQUEST, 1001, "file is required");
            };
            if let Err(resp) = onstate::access::ensure_registry_business(&ctx) {
                return resp;
            }
            if let Err(resp) =
                nodeon::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)
            {
                return resp;
            }
            match insert_legal_representative_photo(&state.db, name, mime, bytes, ctx.account_id.clone()) {
                Ok(photo) => Json(ApiResponse {
                    code: 0,
                    message: "ok".into(),
                    data: photo,
                })
                .into_response(),
                Err(err) => {
                    tracing::error!(error = %err, "save legal representative photo failed");
                    api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "证件照保存失败")
                }
            }
        }


        /// 机构档案所属法人修改。 / Registrar-owned parent information.
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        pub struct UpdateInstitutionInput {
            pub parent_cid_number: Option<String>,
            #[serde(default)]
            pub clear_parent: bool,
        }

        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct InstitutionNamesInput {
            pub names: [String; 6],
        }

        pub(crate) const PURPOSE_INSTITUTION_NAMES: &str = "institution_names";
        pub(crate) const PURPOSE_DETAILS: &str = "registry_details";
        const PURPOSE_DETAILS_PENDING: &str = "registry_details_pending";

        #[derive(Clone, Debug, Deserialize, Serialize)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        pub(crate) struct DetailsDraft {
            signer: String,
            area: String,
            town: Option<String>,
            /// 市局由目标辖区派生，避免提交自然语言名称或旧 CID 地域。
            federal: bool,
            names: Option<[String; 6]>,
            trade_name: Option<String>,
        }

        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        pub(crate) struct DetailsReply {
            sign_response: String,
        }

        #[derive(Deserialize)]
        #[serde(untagged)]
        pub(crate) enum InstitutionSave {
            Names(InstitutionNamesInput),
            Details(DetailsDraft),
            Reply(DetailsReply),
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct DetailsQr {
            request_id: String,
            sign_request: String,
            account_id: String,
            expires_at: i64,
            registrar_cid_number: String,
        }

        type PrivateChange = privateentity::RegistrationChange<
            identity::CidNumberBound,
            Vec<u8>,
            sp_core::crypto::AccountId32,
        >;

        enum DetailsChange {
            Person(identity::ResidenceChange<sp_core::crypto::AccountId32>),
            Institution(PrivateChange),
        }

        impl DetailsChange {
            fn registrar(&self) -> String {
                let cid = match self {
                    Self::Person(change) => &change.registrar,
                    Self::Institution(change) => &change.registrar,
                };
                String::from_utf8_lossy(cid).into_owned()
            }

            fn approval(&self, chain: &[u8; 32], cid: &identity::CidNumberBound,
                source: &identity::CidNumberBound) -> (u16, Vec<u8>, [u8; 32]) {
                use codec::Encode;
                match self {
                    Self::Person(change) => {
                        let raw = change.authorization(chain, source);
                        let digest = genesis::sign::signing_message(genesis::sign::OP_SIGN_CITIZEN_IDENTITY, &raw);
                        (nodeon::qr::registry_action_code("residence_approval"), raw, digest)
                    }
                    Self::Institution(change) => {
                        let raw = (b"PRIVATE_REGISTRATION_V1", chain, cid, source, change).encode();
                        (nodeon::qr::registry_action_code("registration_approval"), raw, change.authorization(chain, cid, source))
                    }
                }
            }

            fn call(&self, cid: &identity::CidNumberBound, source: &identity::CidNumberBound,
                role: &identity::RoleCodeBound, signature: &[u8]) -> (u16, Vec<u8>) {
                use codec::Encode;
                match self {
                    Self::Person(change) => (0x0a0d, (10u8, 13u8, source, role, change, signature).encode()),
                    Self::Institution(change) => (0x1f01, (31u8, 1u8, cid, source, role, change, signature).encode()),
                }
            }
        }

        fn details_error(message: &str) -> axum::response::Response {
            api_error(StatusCode::CONFLICT, 1005, message)
        }

        fn normalized_wallet(raw: &str) -> Result<[u8; 32], axum::response::Response> {
            nodeon::authentication::login::parse_account_id_bytes(raw)
                .ok_or_else(|| details_error("签名钱包地址无效"))
        }

        pub(crate) async fn private_registration_at(
            view: &nodeon::chain_runtime::FinalizedChainView, cid: &str,
        ) -> Result<Option<(privateentity::InstitutionAreaStatus, Vec<u8>, Option<[u8; 32]>)>, String> {
            use codec::{DecodeAll, Encode};
            let data = view.runtime_call("InstitutionApi_private_registration", &cid.as_bytes().encode()).await?;
            Option::decode_all(&mut data.as_slice()).map_err(|e| e.to_string())
        }

        async fn build_details_change(
            view: &nodeon::chain_runtime::FinalizedChainView,
            ctx: &nodeon::authentication::login::AdminAuthContext,
            cid: &str, institution: bool, draft: &DetailsDraft, expires_at: u64,
        ) -> Result<DetailsChange, axum::response::Response> {
            use codec::{DecodeAll, Encode};
            use nodeon::chain_runtime;
            use genesis::cid::{country::{area, country_zf::FEDERAL_REGISTRY_CID}, official::city_registry_cid};
            let unavailable = |_| details_error("当前链上无法办理资料变更");
            let invalid = || details_error("登记地或居住地无效");
            let area: [u8; 5] = draft.area.as_bytes().try_into().map_err(|_| invalid())?;
            area::city_area(&area).ok_or_else(invalid)?;
            let town: Option<[u8; 3]> = draft.town.as_deref().map(|town| {
                let town = <[u8; 3]>::try_from(town.as_bytes()).map_err(|_| invalid())?;
                area::town_belongs_to_city(&area, &town).then_some(town).ok_or_else(invalid)
            }).transpose()?;
            let destination = if draft.federal { FEDERAL_REGISTRY_CID.to_owned() }
                else { city_registry_cid(&area).ok_or_else(invalid)? };
            chain_runtime::read_institution_directory_entry_at(&destination, view).await
                .map_err(unavailable)?
                .filter(|entry| !entry.is_private && matches!(entry.code.as_str(), "FRG" | "CREG"))
                .ok_or_else(|| details_error("目标注册局尚未登记"))?;
            let registrar = identity::CidNumberBound::try_from(destination.into_bytes()).map_err(|_| invalid())?;
            let wallet = normalized_wallet(&draft.signer)?;
            let signer = sp_core::crypto::AccountId32::new(wallet);
            let owner = ctx.institution_cid_number.as_bytes();
            let cid_bytes = cid.as_bytes().to_vec();
            if !institution {
                let snapshot = nodeon::chain_identity::read_citizen_identity_in_view(cid, view).await
                    .map_err(unavailable)?;
                if snapshot.registrar_cid_number.as_deref() != Some(owner) {
                    return Err(details_error("只能由当前归属注册局提交"));
                }
                if !(0..3).any(|slot| snapshot.account_at_slot(slot) == Some(wallet)) {
                    return Err(details_error("签名钱包不属于该人员"));
                }
                if snapshot.voting.is_some() != town.is_some() || (snapshot.real_name.is_none() && snapshot.voting.is_none()) {
                    return Err(details_error("当前身份与居住地字段不符"));
                }
                let data = view.runtime_call("InstitutionApi_residence_state", &cid_bytes.encode()).await.map_err(unavailable)?;
                let expected = Option::<[u8; 32]>::decode_all(&mut data.as_slice()).map_err(|e| unavailable(e.to_string()))?
                    .ok_or_else(|| details_error("当前身份暂不能迁居"))?;
                return Ok(DetailsChange::Person(identity::ResidenceChange {
                    cid: cid_bytes.try_into().map_err(|_| invalid())?, signer, registrar, area, town, expected, expires_at,
                }));
            }

            let (_, source, expected) = private_registration_at(view, cid).await.map_err(unavailable)?
                .ok_or_else(|| details_error("私权机构登记资料不存在"))?;
            if source != owner { return Err(details_error("只能由当前归属注册局提交")); }
            let expected = expected.ok_or_else(|| details_error("机构注册地正在回填，请稍后重试"))?;
            let target = chain_runtime::read_institution_directory_entry_at(cid, view).await.map_err(unavailable)?
                .filter(|entry| entry.is_private).ok_or_else(|| details_error("私权机构不存在"))?;
            let node = chain_runtime::identity_from_binding_parts(&target.code, Some(cid)).map_err(unavailable)?;
            let assignments = nodeon::institutions::fetch_active_assignments_at(&node, view, Some(&draft.signer))
                .await.map_err(unavailable)?;
            let role = aliases_role(&assignments).ok_or_else(|| details_error("签名钱包须属于在任法定代表人或系统管理员"))?;
            let binding = view.runtime_call("InstitutionApi_wallet_binding_state", &signer.encode()).await.map_err(unavailable)?;
            let signer_binding = Option::<[u8; 32]>::decode_all(&mut binding.as_slice())
                .map_err(|e| unavailable(e.to_string()))?.ok_or_else(|| details_error("签名钱包绑定已失效"))?;
            use entitybase::institution_name::{TradeArea, TradeName, trade_full_name_at};
            let old_trade = chain_runtime::institution_trade_name(view, cid).await.map_err(unavailable)?;
            let trade = draft.trade_name.as_ref().filter(|name| !name.trim().is_empty()).map(|name| {
                let mut trade = TradeName::unregistered(old_trade.as_ref().map_or(TradeArea::City, |trade| trade.area),
                    name.trim().as_bytes()).map_err(|_| details_error("商号无效"))?;
                // 已注册商号沿用原证明，由 Runtime 核对名称和证明的对应关系。
                trade.proof = old_trade.as_ref().and_then(|old| old.proof.clone());
                Ok::<_, axum::response::Response>(trade)
            }).transpose()?.filter(|trade| old_trade.as_ref().is_none_or(|old| old.name != trade.name));
            let mut names = draft.names.clone().unwrap_or(target.names).map(|name| name.trim().as_bytes().to_vec());
            if let Some(effective) = trade.as_ref().or(old_trade.as_ref()) {
                let code = genesis::cid::code::institution_code_from_str(&target.code).ok_or_else(invalid)?;
                let full = trade_full_name_at(&area, &code, effective).map_err(|_| invalid())?.into_bytes();
                for i in [0, 2, 4] { names[i] = full.clone(); }
            }
            if !valid_institution_names(&names) { return Err(details_error("机构名称无效")); }
            // 六个名称由登记变更类型统一编码，完整显示在钱包审阅中。
            Ok(DetailsChange::Institution(privateentity::RegistrationChange {
                registrar, area, names: Some(names), trade, signer, signer_binding, role, expected, expires_at,
            }))
        }

        fn aliases_role(assignments: &[nodeon::institutions::InstitutionAssignmentView]) -> Option<identity::RoleCodeBound> {
            use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
            assignments.iter().find_map(|row| {
                let code = row.role_code.as_bytes();
                matches!(code, ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_SYSTEM_ADMINISTRATOR)
                    .then(|| code.to_vec().try_into().ok()).flatten()
            })
        }

        pub(crate) async fn prepare_details(
            state: AppState, headers: HeaderMap, cid: String, institution: bool, draft: DetailsDraft,
        ) -> Result<Json<ApiResponse<DetailsQr>>, axum::response::Response> {
            let ctx = require_admin_any(&state, &headers)?;
            let ctx = onstate::access::registry_business_context(&state, &ctx, None).await?;
            let role = ctx.roles.first().ok_or_else(|| details_error("请选择登记业务岗位"))?;
            let source = identity::CidNumberBound::try_from(ctx.institution_cid_number.as_bytes().to_vec())
                .map_err(|_| details_error("经办注册局无效"))?;
            let subject = identity::CidNumberBound::try_from(cid.as_bytes().to_vec())
                .map_err(|_| details_error("主体 CID 无效"))?;
            let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(|_| details_error("最终块读取失败"))?;
            let (pallet, call, fields): (u8, u8, &[&str]) = if institution {
                (31, 1, &["cid_number", "source", "role", "change", "signature"])
            } else {
                (10, 13, &["source", "role", "change", "signature"])
            };
            let metadata = view.metadata();
            let call = metadata.pallet_by_index(pallet).and_then(|pallet| pallet.call_variant_by_index(call));
            if !call.is_some_and(|call| call.fields.iter().map(|field| field.name.as_deref()).eq(fields.iter().copied().map(Some))) {
                return Err(details_error("当前 Runtime 未启用资料变更"));
            }
            let issued = Utc::now();
            let expires = issued + chrono::Duration::seconds(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64);
            let change = build_details_change(&view, &ctx, &cid, institution, &draft, expires.timestamp() as u64).await?;
            let (action, bytes, _) = change.approval(&view.genesis(), &subject, &source);
            let signer = format!("0x{}", hex::encode(normalized_wallet(&draft.signer)?));
            let id = format!("registry-details-{}", uuid::Uuid::new_v4());
            let sign_request = nodeon::qr::build_sign_request_bytes(
                &id, issued.timestamp(), expires.timestamp(), &signer, &bytes, action,
            )?;
            let passkey = nodeon::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
            let session = nodeon::transactions::session::ChainSignSession {
                request_id: id.clone(), purpose: PURPOSE_DETAILS_PENDING.into(), account_id: ctx.account_id.clone(),
                call_data: Vec::new(), nonce: 0, signing_hash: String::new(),
                context: serde_json::json!({ "cid_number": cid, "institution": institution, "draft": draft,
                    "actor_role_code": role.code, "approval": hex::encode(bytes), "source": ctx.institution_cid_number }),
                expires_at: expires, consumed_at: None,
            };
            state.db.insert_chain_sign_session(&session, &passkey, &ctx.institution_cid_number)
                .map_err(|_| details_error("保存会话创建失败"))?;
            Ok(Json(ApiResponse { code: 0, message: "ok".into(), data: DetailsQr {
                request_id: id, sign_request, account_id: signer, expires_at: expires.timestamp(),
                registrar_cid_number: change.registrar(),
            } }))
        }

        pub(crate) async fn complete_details(
            state: AppState, headers: HeaderMap, cid: String, institution: bool, reply: DetailsReply,
        ) -> Result<Json<ApiResponse<DetailsQr>>, axum::response::Response> {
            let ctx = require_admin_any(&state, &headers)?;
            let response = nodeon::qr::parse_sign_response(&reply.sign_response).map_err(|_| details_error("签名回执无效"))?;
            let id = response.id.as_deref().ok_or_else(|| details_error("签名回执缺少会话编号"))?;
            let _lease = nodeon::transactions::session::SessionLease::acquire(&state.db, id)
                .map_err(|_| details_error("保存会话读取失败"))?.ok_or_else(|| details_error("保存会话正在处理"))?;
            let session = state.db.find_chain_sign_session(id).map_err(|_| details_error("保存会话读取失败"))?
                .filter(|session| session.purpose == PURPOSE_DETAILS_PENDING && session.consumed_at.is_none())
                .ok_or_else(|| details_error("保存会话已失效"))?;
            if session.context["cid_number"].as_str() != Some(&cid) || session.context["institution"].as_bool() != Some(institution)
                || response.expires_at != Some(session.expires_at.timestamp()) {
                return Err(details_error("签名回执与保存资料不符"));
            }
            let (change, source, subject, actor_role, digest) = recheck_details(&state, &ctx, &session).await?;
            let draft: DetailsDraft = serde_json::from_value(session.context["draft"].clone())
                .map_err(|_| details_error("保存会话资料无效"))?;
            let signer = format!("0x{}", hex::encode(normalized_wallet(&draft.signer)?));
            if !nodeon::crypto::pubkey::same_account_id(&response.body.account_id, &signer)
                || !nodeon::authentication::login::verify_admin_signature_bytes(&signer, &digest, &response.body.signature) {
                return Err(details_error("用户钱包签名校验失败"));
            }
            let signature = hex::decode(response.body.signature.trim_start_matches("0x")).map_err(|_| details_error("签名格式错误"))?;
            let (action, call) = change.call(&subject, &source, &actor_role, &signature);
            let prepared = nodeon::chain_submit::prepare_signing(&call, &ctx.account_id).await
                .map_err(|_| details_error("链交易准备失败"))?;
            let sign_request = nodeon::qr::build_sign_request_bytes(
                id, Utc::now().timestamp(), session.expires_at.timestamp(), &ctx.account_id, &prepared.payload, action,
            )?;
            let affected = state.db.promote_chain_sign_session(id, PURPOSE_DETAILS, &call, prepared.nonce,
                &prepared.signing_hash_hex, &session.context).map_err(|_| details_error("保存会话提交失败"))?;
            if affected != 1 { return Err(details_error("保存会话已失效")); }
            Ok(Json(ApiResponse { code: 0, message: "ok".into(), data: DetailsQr {
                request_id: id.into(), sign_request, account_id: ctx.account_id, expires_at: session.expires_at.timestamp(),
                registrar_cid_number: change.registrar(),
            } }))
        }

        async fn recheck_details(
            state: &AppState, ctx: &nodeon::authentication::login::AdminAuthContext,
            session: &nodeon::transactions::session::ChainSignSession,
        ) -> Result<(DetailsChange, identity::CidNumberBound, identity::CidNumberBound, identity::RoleCodeBound, [u8; 32]), axum::response::Response> {
            let invalid = || details_error("保存会话资料无效");
            if !nodeon::crypto::pubkey::same_account_id(&session.account_id, &ctx.account_id)
                || session.context["source"].as_str() != Some(&ctx.institution_cid_number)
                || session.expires_at <= Utc::now() {
                return Err(details_error("保存会话已失效或经办人已变化"));
            }
            let role = session.context["actor_role_code"].as_str().ok_or_else(invalid)?;
            let current = onstate::access::registry_business_context(state, ctx, Some(role)).await?;
            let cid = session.context["cid_number"].as_str().ok_or_else(invalid)?;
            let institution = session.context["institution"].as_bool().ok_or_else(invalid)?;
            let draft = serde_json::from_value(session.context["draft"].clone()).map_err(|_| invalid())?;
            let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(|_| details_error("最终块读取失败"))?;
            let source = current.institution_cid_number.as_bytes().to_vec().try_into().map_err(|_| invalid())?;
            let subject = cid.as_bytes().to_vec().try_into().map_err(|_| invalid())?;
            let actor_role = role.as_bytes().to_vec().try_into().map_err(|_| invalid())?;
            let change = build_details_change(&view, &current, cid, institution, &draft, session.expires_at.timestamp() as u64).await?;
            let (_, bytes, digest) = change.approval(&view.genesis(), &subject, &source);
            if session.context["approval"].as_str() != Some(&hex::encode(bytes)) {
                return Err(details_error("链上资料、任职或钱包已变化，请重新保存"));
            }
            Ok((change, source, subject, actor_role, digest))
        }

        pub(crate) async fn recheck_details_submit(
            state: &AppState, ctx: &nodeon::authentication::login::AdminAuthContext,
            session: &nodeon::transactions::session::ChainSignSession,
        ) -> Result<(), axum::response::Response> {
            recheck_details(state, ctx, session).await.map(|_| ())
        }

        pub(crate) async fn commit_details(
            db: &Db,
            session: &nodeon::transactions::session::ChainSignSession,
            lease: &nodeon::transactions::session::SessionLease,
            finalized: &nodeon::chain_submit::FinalizedChainSubmit,
        ) -> Result<Option<serde_json::Value>, axum::response::Response> {
            use nodeon::{chain_runtime::FinalizedChainView, transactions};
            let invalid = || details_error("链上变更结果与保存资料不符");
            let cid = session.context["cid_number"].as_str().ok_or_else(invalid)?;
            let draft: DetailsDraft = serde_json::from_value(session.context["draft"].clone()).map_err(|_| invalid())?;
            let area: [u8; 5] = draft.area.as_bytes().try_into().map_err(|_| invalid())?;
            let registrar = if draft.federal {
                genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.to_owned()
            } else {
                genesis::cid::official::city_registry_cid(&area).ok_or_else(invalid)?
            };
            let view = FinalizedChainView::connect_at(Some(finalized.block_hash)).await.map_err(|_| invalid())?;
            if session.context["institution"].as_bool() == Some(true) {
                let (registration, owner, _) = private_registration_at(&view, cid).await.map_err(|_| invalid())?
                    .ok_or_else(invalid)?;
                if registration != privateentity::InstitutionAreaStatus::Ready(area) || owner != registrar.as_bytes() {
                    return Err(invalid());
                }
            } else {
                let person = nodeon::chain_identity::read_citizen_identity_in_view(cid, &view).await.map_err(|_| invalid())?;
                let (province, city, town) = match &person.voting {
                    Some(vote) => (vote.residence_province_code.as_slice(), vote.residence_city_code.as_slice(), Some(vote.residence_town_code.as_slice())),
                    None => (person.residence_province_code.as_slice(), person.residence_city_code.as_slice(), None),
                };
                if person.registrar_cid_number.as_deref() != Some(registrar.as_bytes())
                    || province != &area[..2] || city != &area[2..]
                    || town != draft.town.as_deref().map(str::as_bytes) {
                    return Err(invalid());
                }
            }
            transactions::handler::commit_projection(db, session, lease, &finalized.tx_hash, |_| Ok(None))
                .map_err(|_| details_error("链上交易已完成，保存回执尚未记录"))
        }

        fn valid_institution_names(names: &[Vec<u8>; 6]) -> bool {
            use entitybase::registration::{valid_names, INSTITUTION_NAME_MAX_BYTES};
            names.iter().all(|name| name.len() <= INSTITUTION_NAME_MAX_BYTES as usize)
                && valid_names(names.each_ref().map(Vec::as_slice))
        }

        #[cfg(test)]
        registry_org_scope_tests!(names);

        async fn require_names_authority(
            ctx: &nodeon::authentication::login::AdminAuthContext,
            cid: &str,
            role: &str,
        ) -> Result<(), axum::response::Response> {
            let target = genesis::cid::number::parse_cid_number_parts(cid)
                .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "机构 CID 无效"))?;
            if !entitybase::roles::registry_role_in_scope(
                ctx.institution_cid_number.as_bytes(), role.as_bytes(), cid.as_bytes(),
                target.institution,
            ) {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "机构名称或办理岗位无效"));
            }
            super::require_institution_registrar(ctx, cid, None).await
        }

        pub(crate) async fn recheck_names_update(
            state: &AppState,
            ctx: &nodeon::authentication::login::AdminAuthContext,
            session: &nodeon::transactions::session::ChainSignSession,
        ) -> Result<(), axum::response::Response> {
            use codec::DecodeAll;
            let call = &session.call_data;
            if !matches!(call.get(..2), Some([30, 1])) {
                return Err(api_error(StatusCode::BAD_REQUEST, 1001, "机构名称调用无效"));
            }
            let (cid, names, actor, role) = <(Vec<u8>, [Vec<u8>; 6], Vec<u8>, Vec<u8>)>::decode_all(&mut &call[2..])
                .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "机构名称交易无效"))?;
            let cid = core::str::from_utf8(&cid).map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "机构 CID 无效"))?;
            let role = core::str::from_utf8(&role).map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "办理岗位无效"))?;
            if actor != ctx.institution_cid_number.as_bytes()
                || session.context["cid_number"].as_str() != Some(cid)
                || !valid_institution_names(&names)
            {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "机构名称或办理岗位无效"));
            }
            let current = onstate::access::registry_business_context(state, ctx, Some(role)).await?;
            require_names_authority(&current, cid, role).await
        }

        pub(crate) async fn prepare_institution_names(
            State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>,
            Json(input): Json<InstitutionSave>,
        ) -> Result<axum::response::Response, axum::response::Response> {
            use codec::Encode;
            let input = match input {
                InstitutionSave::Details(draft) => return Ok(prepare_details(state, headers, cid, true, draft).await?.into_response()),
                InstitutionSave::Reply(reply) => return Ok(complete_details(state, headers, cid, true, reply).await?.into_response()),
                InstitutionSave::Names(input) => input,
            };
            let ctx = require_admin_any(&state, &headers)?;
            let ctx = onstate::access::registry_business_context(&state, &ctx, None).await?;
            let role = ctx.roles.first()
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "机构名称由登记局有效业务岗位维护"))?;
            let role = role.code.as_str();
            require_names_authority(&ctx, &cid, role).await?;
            let target = nodeon::chain_runtime::read_institution_directory_entry(&cid).await
                .map_err(|_| api_error(StatusCode::BAD_GATEWAY, 5002, "链上机构资料查询失败"))?
                .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "机构不存在"))?;
            let names = input.names.map(|name| name.trim().as_bytes().to_vec());
            if target.is_private {
                return Err(details_error("请从机构详情保存"));
            }
            let pallet = 30;
            if !valid_institution_names(&names) {
                return Err(api_error(StatusCode::BAD_REQUEST, 1001, "机构名称六项均须填写有效值"));
            }
            let mut call_data = vec![pallet, 1];
            call_data.extend((cid.as_bytes(), names, ctx.institution_cid_number.as_bytes(), role.as_bytes()).encode());
            let passkey = nodeon::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
            let output = build_chain_sign_output(&state, InstitutionChainSignRequest {
                account_id: &ctx.account_id, cid_number: &cid, purpose: PURPOSE_INSTITUTION_NAMES,
                call_data, chain_action: chain_action_code(pallet, 1),
                context: serde_json::json!({"cid_number": cid, "actor_cid_number": ctx.institution_cid_number, "actor_role_code": role}),
            }, &passkey).await?;
            Ok(Json(ApiResponse { code: 0, message: "ok".into(), data: output }).into_response())
        }

        pub(crate) async fn update_institution(
            State(state): State<AppState>,
            headers: HeaderMap,
            Path(cid_number): Path<String>,
            Json(input): Json<UpdateInstitutionInput>,
        ) -> impl IntoResponse {
            let ctx = match require_admin_any(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            if let Err(resp) = super::require_institution_registrar(&ctx, &cid_number, None).await {
                return resp;
            }
            if let Err(resp) = require_admin_security_grant(
                &state,
                &headers,
                &ctx,
                AdminActionType::InstitutionUpdate,
                cid_number.as_str(),
                None,
            ) {
                return resp;
            }
            let Some((existing, _accounts)) = (match state.db.get_institution_with_accounts(&cid_number)
            {
                Ok(v) => v,
                Err(err) => {
                    let message = format!("query institution failed: {err}");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                }
            }) else {
                return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
            };
            let old_full_name = existing.full_name.clone().unwrap_or_default();
            let old_parent_cid_number = existing.parent_cid_number.clone().unwrap_or_default();
            let scope = registry_business_scope(&ctx);
            if !scope.includes_institution(
                &existing.cid_number,
                &existing.province_name,
                &existing.city_name,
                &existing.town_name,
            ) {
                return api_error(StatusCode::FORBIDDEN, 1003, "out of admin scope");
            }

            if input.clear_parent && (input.parent_cid_number.is_some()
                || crate::institutions::parentage::requires_parent(existing.institution_code.as_str())) {
                return api_error(StatusCode::BAD_REQUEST, 1001, "必填所属法人不能清除，修改与清除不能同时提交");
            }
            let mut parent_cid_number = None;
            if input.parent_cid_number.is_some() {
                let raw = input
                    .parent_cid_number
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !crate::institutions::parentage::requires_parent(existing.institution_code.as_str()) {
                    return api_error(StatusCode::BAD_REQUEST, 1001, "该主体类型不接受所属法人");
                }
                if raw.is_empty() {
                    return api_error(StatusCode::BAD_REQUEST, 1001, "所属法人不能为空");
                }
                let Some((target, _)) = (match state.db.get_institution_with_accounts(&raw) {
                    Ok(v) => v,
                    Err(err) => {
                        let message = format!("query parent institution failed: {err}");
                        return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                    }
                }) else {
                    return api_error(StatusCode::NOT_FOUND, 1004, "所属法人机构不存在");
                };
                if !crate::institutions::parentage::can_attach_to_parent(target.institution_code.as_str()) {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        crate::institutions::parentage::parent_subject_requirement_message(),
                    );
                }
                // 改挂与创建同源校验(所属法人规则): / Change and create same-source verification (onstate/registry/src/orgs.rs 的所属法人规则 single authoritative source):
                // 代码一致性(分校⇔学校本部) + 地域规则 + 盈利属性继承,缺一处就有绕过口。 / Code consistency (branch school ⇔ school headquarters) + geographical rules + profit attribute inheritance, there is a bypass without one place.
                if let Some(msg) = crate::institutions::parentage::code_consistency_violation(
                    existing.institution_code.as_str(),
                    target.institution_code.as_str(),
                ) {
                    return api_error(StatusCode::BAD_REQUEST, 1001, msg);
                }
                let rule = crate::institutions::parentage::parent_locality_rule(target.institution_code.as_str());
                if let Some(msg) = crate::institutions::parentage::locality_violation(
                    rule,
                    &target.province_name,
                    &target.city_name,
                    &existing.province_name,
                    &existing.city_name,
                ) {
                    return api_error(StatusCode::BAD_REQUEST, 1001, msg);
                }
                let expected_p1 =
                    crate::institutions::parentage::inherited_p1(target.institution_code.as_str(), &target.p1);
                if existing.p1 != expected_p1 {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        "非法人盈利属性必须继承所属法人,该机构盈利属性与新所属法人不一致",
                    );
                }
                parent_cid_number = Some(raw);
            }
            let existing = match update_institution_parent(&state.db, &existing, if input.clear_parent { Some(None) } else { parent_cid_number.as_deref().map(Some) }) {
                Ok(Some(inst)) => inst,
                Ok(None) => return api_error(StatusCode::CONFLICT, 1005, "机构资料已变化，请重新读取后再保存"),
                Err(err) => {
                    tracing::error!(error = %err, "save institution information failed");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "机构资料保存失败");
                }
            };
            nodeon::audit_runtime::append_audit_log(
                &state,
                "INSTITUTION_UPDATE",
                &ctx.account_id,
                Some(cid_number.clone()),
                serde_json::json!({
                    "cidNumber": cid_number.clone(),
                    "oldFullName": old_full_name,
                    "newFullName": existing.full_name.clone().unwrap_or_default(),
                    "oldParentCidNumber": old_parent_cid_number,
                    "parentCidNumber": existing.parent_cid_number.clone().unwrap_or_default(),
                }),
            );
            Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: existing,
            })
            .into_response()
        }

        /// 联邦注册局工作台详情仅向绑定该局的会话开放。
        pub async fn get_federal_registry(
            State(state): State<AppState>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            let ctx = match require_admin_any(&state, &headers) {
                Ok(ctx) => ctx,
                Err(resp) => return resp,
            };
            federal_registry_detail(&state, &ctx).await
        }

        async fn federal_registry_detail(
            state: &AppState,
            ctx: &nodeon::authentication::login::AdminAuthContext,
        ) -> axum::response::Response {
            if ctx.institution_code != "FRG"
                || ctx.institution_cid_number != genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID
            {
                return api_error(StatusCode::FORBIDDEN, 1003, "仅联邦注册局会话可访问本入口");
            }
            // 联邦注册局 CID 也来自链上公权机构投影,按机构码查唯一 CID 后绕过 scope 展示。 / The Federal Registry CID also comes from the projection of the public authority on the chain. After checking the unique CID by the institution code, it bypasses the scope display.
            let cid_number = match state.db.chain_public_institution_cid_by_code("FRG") {
                Ok(Some(cid_number)) => cid_number,
                Ok(None) => {
                    return api_error(
                        StatusCode::NOT_FOUND,
                        1004,
                        "federal registry not configured",
                    );
                }
                Err(err) => {
                    let message = format!("query federal registry code failed: {err}");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                }
            };
            let Some((inst, _accounts)) = (match state.db.get_institution_with_accounts(&cid_number) {
                Ok(v) => v,
                Err(err) => {
                    let message = format!("query federal registry failed: {err}");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                }
            }) else {
                return api_error(StatusCode::NOT_FOUND, 1004, "federal registry not found");
            };
            nodeon::institutions::institution_detail_response(state, ctx, inst).await
        }


        pub(super) fn insert_legal_representative_photo(
            db: &Db,
            file_name: String,
            mime_type: String,
            content: Vec<u8>,
            uploader_account_id: String,
        ) -> Result<LegalRepresentativePhoto, String> {
            let file_path = format!("/api/node/institutions/legal-representative/photo/{}", uuid::Uuid::new_v4());
            db.with_client(move |conn| {
                let mut tx = conn.begin().map_err(|e| e.to_string())?;
                tx.write_rows(
                    onpsql::db::sql::institutions::INSERT_LEGAL_REPRESENTATIVE_PHOTO_DELETE,
                    &[],
                ).map_err(|e| format!("clean expired photos failed: {e}"))?;
                tx.write_rows(
                    onpsql::db::sql::institutions::INSERT_LEGAL_REPRESENTATIVE_PHOTO_INSERT,
                    &[&file_path, &file_name, &mime_type, &content, &uploader_account_id],
                ).map_err(|e| format!("store legal representative photo failed: {e}"))?;
                tx.commit().map_err(|e| format!("commit photo upload failed: {e}"))?;
                Ok(LegalRepresentativePhoto {
                    file_path,
                    file_name,
                    mime_type,
                    file_size: content.len() as u64,
                })
            })
        }

        /// 机构信息只更新所属法人；不回写旧快照中的名称、法代或照片。 / Update only the parent without writing back names, representatives or photos from a stale snapshot.
        pub(super) fn update_institution_parent(
            db: &Db,
            expected: &nodeon::institutions::Institution,
            parent_cid_number: Option<Option<&str>>,
        ) -> Result<Option<nodeon::institutions::Institution>, String> {
            let expected = expected.clone();
            let parent = parent_cid_number.map(|parent| parent.map(str::to_string));
            db.with_client(move |conn| {
                let mut tx = conn.begin().map_err(|e| e.to_string())?;
                nodeon::authentication::repo::lock_node_binding_conn(&mut tx)?;
                // 保存期间锁定目标，只比较所属法人校验依赖的身份、地域、属性和原父级。 / Lock the target and retain the identity, locality, profit and parent used by validation.
                let row = tx.read_optional(
                    onpsql::db::sql::institutions::UPDATE_INSTITUTION_PARENT_SELECT,
                    &[&expected.province_code, &expected.cid_number, &expected.institution_code,
                      &expected.p1, &expected.city_code, &expected.town_code,
                      &expected.parent_cid_number, &expected.status],
                ).map_err(|e| format!("lock institution information failed: {e}"))?;
                if row.is_none() { return Ok(None); }
                if let Some(parent) = parent {
                    tx.write_rows(
                        onpsql::db::sql::institutions::UPDATE_INSTITUTION_PARENT_UPDATE,
                        &[&parent, &expected.province_code, &expected.cid_number],
                    ).map_err(|e| format!("update institution parent failed: {e}"))?;
                }
                let stored = Db::get_institution_with_accounts_conn(&mut tx, &expected.cid_number)?
                    .map(|(institution, _)| institution);
                tx.commit().map_err(|e| format!("commit institution information failed: {e}"))?;
                Ok(stored)
            })
        }

        #[cfg(test)]
        #[allow(clippy::expect_used, clippy::unwrap_used)]
        mod tests {
            registry_orgs_tests!(institution_registration_information);
        }
    }

    mod finalized {
        //! 读取登记所需的最终块能力和账户。

        use nodeon::chain_runtime::{FinalizedChainView, OnChainInstitutionAccount, institution_accounts_lookup_at};

        pub(super) async fn institution_registration_available(index: u8) -> Result<bool, String> {
            let view = FinalizedChainView::connect().await?;
            let metadata = view.metadata();
            let pallet = metadata.pallet_by_index(index).ok_or("institution pallet missing")?;
            Ok(metadata.runtime_api_trait_by_name("InstitutionApi").is_some()
                && pallet.call_variant_by_index(0).is_some_and(|call| call.name == "register_institution"))
        }

        pub(super) async fn read_finalized_registration_accounts(
            cid: &str, code: &[u8; 4], block_hash: [u8; 32],
        ) -> Result<Vec<OnChainInstitutionAccount>, String> {
            let view = FinalizedChainView::connect_at(Some(block_hash)).await?;
            institution_accounts_lookup_at(code, cid, &view).await
        }
    }

    use nodeon::chain_runtime::{FinalizedChainView, institution_registrar_in_view, is_tier1_registry};

    /// Verify the active registrar role, city scope and finalized registration owner.
    pub(crate) async fn require_institution_registrar(
        ctx: &nodeon::authentication::login::AdminAuthContext,
        cid: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<(), axum::response::Response> {
        onstate::access::ensure_registry_business(ctx)?;
        if !is_tier1_registry(&ctx.institution_code) {
            let scope =
                genesis::cid::number::cid_scope_codes(ctx.institution_cid_number.as_bytes()).ok();
            if scope.is_none() || scope != genesis::cid::number::cid_scope_codes(cid.as_bytes()).ok() {
                return Err(nodeon::api_error(
                    axum::http::StatusCode::FORBIDDEN,
                    1003,
                    "机构不在本市",
                ));
            }
        }
        let unavailable = |error: String| {
            tracing::warn!(%error, "institution registrar lookup failed");
            nodeon::api_error(
                axum::http::StatusCode::BAD_GATEWAY,
                5002,
                "登记注册局链上查询失败",
            )
        };
        let view = FinalizedChainView::connect_at(block_hash)
            .await
            .map_err(unavailable)?;
        let actor = &ctx.institution_cid_number;
        if !is_tier1_registry(&ctx.institution_code)
            && institution_registrar_in_view(actor, &view)
                .await
                .map_err(unavailable)?
                .as_deref()
                != Some(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID)
        {
            return Err(nodeon::api_error(
                axum::http::StatusCode::FORBIDDEN,
                1003,
                "市注册局登记归属无效",
            ));
        }
        let registrar = institution_registrar_in_view(cid, &view)
            .await
            .map_err(unavailable)?;
        if registrar.as_deref() != Some(actor.as_str()) {
            return Err(nodeon::api_error(
                axum::http::StatusCode::FORBIDDEN,
                1003,
                "只有登记注册局可以办理该机构",
            ));
        }
        Ok(())
    }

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
    const REGISTER_CALL: u8 = 0;

    #[derive(Clone, Copy)]
    enum RegistrationApprovalSeat {
        Representative,
        Administrator(usize),
    }

    async fn create_institution_inner(
        state: AppState,
        headers: HeaderMap,
        mut input: CreateInstitutionInput,
        allow_private: bool,
    ) -> Response {
        let response = input.approval_response.take();
        let seat = match (input.approve_representative, input.approval_index.take()) {
            (true, None) => Some(RegistrationApprovalSeat::Representative),
            (false, Some(index)) => Some(RegistrationApprovalSeat::Administrator(index)),
            (false, None) => None,
            (true, Some(_)) => return registration_error("请指定一个登记签名角色"),
        };
        let approval = seat.map(|seat| (seat, response.as_deref()));
        if approval.is_none() && response.is_some() {
            return registration_error("管理员席位无效");
        }
        match prepare_registration(&state, &headers, input, allow_private, approval).await {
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

    pub(crate) async fn require_registration_permission(
        state: &AppState,
        headers: &HeaderMap,
    ) -> Result<AdminAuthContext, Response> {
        let ctx = require_admin_any(state, headers)?;
        onstate::access::registry_business_context(state, &ctx, None).await
    }

    fn registration_role_in_scope(
        ctx: &AdminAuthContext,
        role: &str,
        target: &[u8],
        institution: code::InstitutionCode,
    ) -> bool {
        (!entitybase::roles::requires_municipal_registrar(institution) || ctx.institution_code == "CREG")
            && entitybase::roles::registry_role_in_scope(
                ctx.institution_cid_number.as_bytes(), role.as_bytes(), target, institution,
            )
    }

    async fn registration_actor(
        state: &AppState,
        ctx: &AdminAuthContext,
        target: &str,
        institution: code::InstitutionCode,
    ) -> Result<AdminAuthContext, Response> {
        let candidates = onstate::access::registry_business_context(state, ctx, None).await?;
        candidates.roles.iter().find_map(|role| {
            registration_role_in_scope(&candidates, &role.code, target.as_bytes(), institution)
                .then(|| candidates.for_role(&role.code)).flatten()
        }).ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前岗位不能登记该机构"))
    }

    pub(crate) async fn recheck_registration(
        state: &AppState,
        ctx: &AdminAuthContext,
        session: &nodeon::transactions::session::ChainSignSession,
    ) -> Result<(), Response> {
        use codec::DecodeAll;
        use entitybase::institution_governance::NewInstitutionRegistration;

        let call = &session.call_data;
        if !matches!(call.get(..2), Some([30 | 31, REGISTER_CALL])) {
            return Err(registration_error("机构登记调用无效"));
        }
        let (target, registration, actor, role) = <(Vec<u8>, NewInstitutionRegistration, Vec<u8>, Vec<u8>)>
            ::decode_all(&mut &call[2..]).map_err(|_| registration_error("机构登记交易无效"))?;
        let institution = number::parse_cid_number_parts_bytes(&target)
            .map_err(|_| registration_error("机构 CID 无效"))?.institution;
        let role = core::str::from_utf8(&role).map_err(|_| registration_error("办理岗位无效"))?;
        if actor != ctx.institution_cid_number.as_bytes()
            || session.context["cid_number"].as_str().map(str::as_bytes) != Some(target.as_slice())
            || !registration_role_in_scope(ctx, role, &target, institution)
        {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "原登记岗位或辖区无效"));
        }
        let current = onstate::access::registry_business_context(state, ctx, Some(role)).await?;
        if current.institution_code == "CREG" {
            let registrar = nodeon::chain_runtime::institution_registrar_at(&current.institution_cid_number, None)
                .await.map_err(chain_read_error)?;
            if registrar.as_deref() != Some(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID) {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "市注册局登记归属无效"));
            }
        }
        let wallet = session.context["representative_signed_wallet"].as_str()
            .ok_or_else(|| registration_error("请重新登记并完成法定代表人签名"))?;
        let expires = session.context["representative_signature_expires_at"].as_i64()
            .ok_or_else(|| registration_error("请重新登记并完成法定代表人签名"))?;
        if expires <= chrono::Utc::now().timestamp() {
            return Err(registration_error("法定代表人签名已过期，请重新扫码签名"));
        }
        let cid = core::str::from_utf8(&registration.representative.person_cid)
            .map_err(|_| registration_error("法定代表人身份CID号无效"))?;
        let view = FinalizedChainView::connect_at(None).await.map_err(chain_read_error)?;
        read_registration_person(cid, call[0] == 31, true, registration_wallet(wallet)?, view.hash()).await?;
        Ok(())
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
        wallet: String,
        administrator: Option<bool>,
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
        payment: Option<RegistrationQuote>,
    }

    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct RegistrationQuote {
        registry_cid: String,
        recipient: String,
        principal: u128,
        fee: u128,
    }

    async fn registration_recipient(
        actor: &str, view: &FinalizedChainView,
    ) -> Result<[u8; 32], Response> {
        let code = number::parse_cid_number_parts(actor)
            .map_err(|_| registration_error("办理局身份CID号无效"))?.institution;
        nodeon::chain_runtime::institution_accounts_lookup_at(&code, actor, view).await
            .map_err(chain_read_error)?.into_iter()
            .find(|account| account.account_name == genesis::accounts::RESERVED_NAME_PAY)
            .map(|account| account.account_id)
            .ok_or_else(|| registration_error("办理局公民付账户不可用"))
    }

    fn chain_read_error(error: String) -> Response {
        tracing::warn!(%error, "institution registration chain read failed");
        api_error(StatusCode::BAD_GATEWAY, 5002, "暂时无法核对链上登记资料")
    }

    fn name_from_bytes(bytes: &[u8], trim: bool) -> Option<String> {
        core::str::from_utf8(bytes)
            .ok()
            .map(|name| if trim { name.trim() } else { name })
            .filter(|name| entitybase::valid_legal_representative_name(name.as_bytes()))
            .map(str::to_owned)
    }

    fn registration_names(family: &[u8], given: &[u8], is_private: bool) -> (Option<String>, Option<String>) {
        let family = name_from_bytes(family, !is_private);
        let given = name_from_bytes(given, !is_private);
        if is_private && (family.is_none() || given.is_none()) {
            return (None, None);
        }
        (family, given)
    }

    async fn read_registration_person(
        cid: &str,
        is_private: bool,
        representative: bool,
        wallet: [u8; 32],
        block_hash: [u8; 32],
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
        let identity = nodeon::chain_identity::read_citizen_identity_at(cid, Some(block_hash))
            .await
            .map_err(chain_read_error)?;
        if identity.active_binding().is_none()
            || !identity.wallet_accounts().into_iter().flatten().any(|account| account == wallet)
        {
            return Err(registration_error("钱包不是该人员当前有效的绑定钱包"));
        }
        let (family_name, given_name) =
            identity
                .candidate
                .as_ref()
                .map_or((None, None), |candidate| {
                    registration_names(&candidate.family_name, &candidate.given_name, is_private)
                });
        if representative && !is_private && (identity.candidate.is_none()
            || !identity.voting.as_ref().is_some_and(|v| v.citizen_status == 0)) {
            return Err(registration_error("该CID尚未登记有效的链上竞选身份"));
        }
        if representative && !is_private && (family_name.is_none() || given_name.is_none()) {
            return Err(registration_error("法定代表人需要完整的链上姓名"));
        }
        Ok(RegistrationPerson {
            cid_number: cid.to_owned(),
            family_name,
            given_name,
            payment: None,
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
            let target = nodeon::cid::generator::generate_cid_number(
                nodeon::cid::generator::GenerateCidInput {
                    seed: "registration-person-lookup",
                    p1: if is_private { "1" } else { "0" },
                    province_name: province,
                    city_name: city,
                    institution: code_text,
                },
            )
            .map_err(registration_error)?;
            let actor = registration_actor(&state, &ctx, &target, code).await?;
            if parent.is_some_and(|cid| {
                !entitybase::institution::institution_parent_covers(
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
            let wallet = registration_wallet(&query.wallet)?;
            let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(chain_read_error)?;
            let (cid, _) = nodeon::chain_identity::read_personal_wallet_at(&view.storage(), wallet)
                .await.map_err(chain_read_error)?
                .ok_or_else(|| registration_error("钱包未绑定有效公民或居民身份"))?;
            let representative = !query.administrator.unwrap_or(false);
            let mut person = read_registration_person(&cid, is_private, representative, wallet, view.hash()).await?;
            if representative && nodeon::chain_runtime::registration_payment_supported(&view) {
                let recipient = registration_recipient(&actor.institution_cid_number, &view).await?;
                let (principal, fee) = genesis::core_const::institution_registration_quote(is_private);
                person.payment = Some(RegistrationQuote {
                    registry_cid: actor.institution_cid_number,
                    recipient: format!("0x{}", hex::encode(recipient)), principal, fee,
                });
            }
            if !is_private && !entitybase::institution_name::public_school(&code) {
                let town = query.town_name.as_deref()
                    .and_then(|name| nodeon::cid::china::town_code_by_name(province, city, name)).unwrap_or_default();
                let keys = entitybase::institution_name::public_registration_keys(
                    target.as_bytes(), town.as_bytes(), [b""; 3],
                ).map_err(registration_error)?;
                if nodeon::chain_runtime::public_registration_taken(&view, &keys).await.map_err(chain_read_error)? {
                    return Err(api_error(StatusCode::CONFLICT, 1007, "本辖区已有该类型公权机构，请按非法人分支登记并选择上级法人"));
                }
            }
            Ok(person)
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
        institution: Option<String>,
        town_name: Option<String>,
        #[serde(default)]
        check_slot: bool,
        #[serde(default)]
        check_trade_name: bool,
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
            if query.check_trade_name {
                entitybase::institution_name::normalize_trade_name(query.full_name.as_bytes()).map_err(registration_error)?;
                let lookup_error = |error: String| {
                    tracing::warn!(%error, "registry trade name lookup failed");
                    let message = if error == "当前链上版本尚不支持商号查询" {
                        error.as_str()
                    } else {
                        "商号查询失败，请稍后重试"
                    };
                    api_error(StatusCode::BAD_GATEWAY, 5002, message)
                };
                let view = FinalizedChainView::connect().await.map_err(lookup_error)?;
                let proof = nodeon::chain_runtime::registered_trade_name(&view, query.full_name.as_bytes())
                    .await.map_err(lookup_error)?;
                let root = proof.as_ref().map(|proof| std::str::from_utf8(&proof.root))
                    .transpose().map_err(|error| chain_read_error(error.to_string()))?;
                return Ok((root.is_some(), root.map(str::to_owned)));
            }
            if query.check_slot {
                let visible = registry_business_scope(&ctx);
                let province = visible.select_province(query.province_name.as_deref())
                    .ok_or_else(|| registration_error("缺少登记省份"))?;
                let city = query.city_name.as_deref().ok_or_else(|| registration_error("请先选择所在市"))?;
                let institution = query.institution.as_deref().ok_or_else(|| registration_error("请选择机构类型"))?;
                let (code, is_private) = registration_kind(institution, None)?;
                if is_private || entitybase::institution_name::public_school(&code) {
                    return Err(registration_error("该机构类型不使用公权机构名额"));
                }
                let target = nodeon::cid::generator::generate_cid_number(nodeon::cid::generator::GenerateCidInput {
                    seed: "public-registration-slot", p1: "0", province_name: province, city_name: city, institution,
                }).map_err(registration_error)?;
                registration_actor(&state, &ctx, &target, code).await?;
                let town = query.town_name.as_deref()
                    .and_then(|value| nodeon::cid::china::town_code_by_name(province, city, value)).unwrap_or_default();
                let keys = entitybase::institution_name::public_registration_keys(
                    target.as_bytes(), town.as_bytes(), [b""; 3],
                ).map_err(registration_error)?;
                let view = FinalizedChainView::connect().await.map_err(chain_read_error)?;
                return nodeon::chain_runtime::public_registration_taken(&view, &keys).await
                    .map(|exists| (exists, None)).map_err(chain_read_error);
            }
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
                    let visible = registry_business_scope(&ctx);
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
                    let province_code = nodeon::cid::china::province_code_by_name(province)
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
            if let (NameScope::City(province, city), Some(school)) = (
                scope, query.institution.as_deref().and_then(code::institution_code_from_str)
                    .filter(entitybase::institution_name::public_school),
            ) {
                let key = entitybase::institution_name::public_school_key(province, city, school, field, name);
                let view = FinalizedChainView::connect().await.map_err(chain_read_error)?;
                return nodeon::chain_runtime::public_registration_taken(&view, &[key])
                    .await.map(|exists| (exists, None)).map_err(chain_read_error);
            }
            let (entries, available) = super::directory::lookup(name);
            let conflicts =
                institution_name_conflicts_at(&[(field, name)], scope, None)
                    .await
                    .map_err(chain_read_error)?;
            if let InstitutionNameConflicts::Checked(fields) = conflicts {
                return Ok((fields.contains(&field), None));
            }
            let entries = if available {
                entries
            } else {
                crate::institutions::directory::finalized::read_institution_directory()
                    .await
                    .map_err(chain_read_error)?
            };
            Ok((super::directory::name_exists(&entries, field, name, scope), None))
        }
        .await;
        match result {
            Ok((exists, root)) => Json(ApiResponse {
                code: 0,
                message: "ok".into(),
                data: if let Some(root) = root { serde_json::json!({ "exists": exists, "root": root }) }
                       else { serde_json::json!({ "exists": exists }) },
            })
            .into_response(),
            Err(response) => response,
        }
    }

    fn registration_wallet(value: &str) -> Result<[u8; 32], Response> {
        use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
        let value = value.trim();
        if let Some(wallet) = nodeon::parse_account_id_bytes(value) {
            return Ok(wallet);
        }
        let (wallet, format) = sp_core::sr25519::Public::from_cc58check_with_version(value)
            .map_err(|_| registration_error("请输入有效的公民链钱包地址"))?;
        if format != Cc58AddressFormat::custom(genesis::core_const::CC58_FORMAT) {
            return Err(registration_error("钱包地址不是当前公民链格式"));
        }
        Ok(wallet.0)
    }

    #[derive(serde::Serialize)]
    struct RegistrationApprovalText<'a> {
        domain: &'static str,
        qr_proto: &'static str,
        action_type: String,
        actor_cid_number: &'a str,
        actor_province_name: &'a str,
        account_id: &'a str,
        target: String,
        before_hash: &'static str,
        after_hash: &'a str,
        action_id: &'a str,
        request_hash: &'a str,
        expires_at: i64,
    }

    fn verify_registration_reply(
        id: &str, signer: &str, expires: i64, payload: &[u8], raw: &str,
    ) -> Result<(), Response> {
        let response = nodeon::qr::parse_sign_response(raw)
            .map_err(|_| registration_error("管理员签名回执无效"))?;
        let message = genesis::sign::signing_message(genesis::sign::OP_SIGN_ONSTATE_CONFIRM, payload);
        if response.id.as_deref() != Some(id) || response.body.account_id != signer
            || response.expires_at != Some(expires)
            || !nodeon::authentication::login::verify_admin_signature_bytes(signer, &message, &response.body.signature)
        {
            return Err(registration_error("管理员签名与本次机构登记不符"));
        }
        Ok(())
    }

    fn require_representative_approval(
        id: &str, signer: &str, expires: i64, payload: &[u8], response: Option<&str>,
    ) -> Result<(), Response> {
        let response = response.filter(|value| !value.trim().is_empty())
            .ok_or_else(|| registration_error("请先完成法定代表人本人扫码签名"))?;
        verify_registration_reply(id, signer, expires, payload, response)
            .map_err(|_| registration_error("法定代表人签名与本次机构登记不符"))
    }

    async fn prepare_registration(
        state: &AppState,
        headers: &HeaderMap,
        mut input: CreateInstitutionInput,
        allow_private: bool,
        approval: Option<(RegistrationApprovalSeat, Option<&str>)>,
    ) -> Result<serde_json::Value, Response> {
        use codec::Encode;
        use nodeon::authentication::passkey;
        use nodeon::cid::generator::{GenerateCidInput, generate_cid_number};
        use nodeon::institutions::{
            InstitutionChainSignRequest, build_chain_sign_output, chain_action_code,
        };
        let ctx = require_registration_permission(state, headers).await?;
        let scope = registry_business_scope(&ctx);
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
        let subject_property = nodeon::institutions::Institution::subject_property_for_code(code_text)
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

        use entitybase::institution_name::{TradeArea, TradeName, TradeProof, normalize_trade_name, trade_full_name_at};
        let mut trade = if is_private {
            let name = input.trade_name.as_deref().ok_or_else(|| registration_error("请输入商号"))?.trim();
            normalize_trade_name(name.as_bytes()).map_err(registration_error)?;
            let area = TradeArea::parse(input.trade_area.as_deref().unwrap_or_default()).map_err(registration_error)?;
            let descriptor = TradeName { area, name: name.as_bytes().to_vec().try_into()
                .map_err(|_| registration_error("商号过长"))?, proof: None };
            let province_code = nodeon::cid::china::province_code_by_name(province)
                .ok_or_else(|| registration_error("登记省份无效"))?;
            let city_code = city_code_by_name(province, city).ok_or_else(|| registration_error("登记城市无效"))?;
            let full = trade_full_name_at(format!("{province_code}{city_code}").as_bytes(), &code, &descriptor)
                .map_err(registration_error)?;
            let name = name.to_owned();
            input.full_name = Some(full.clone());
            input.full_name_zh = Some(full.clone());
            input.full_name_en = Some(full);
            input.short_name = Some(name.clone());
            input.short_name_zh = Some(name.clone());
            input.short_name_en = Some(name);
            Some(descriptor)
        } else {
            if input.trade_name.is_some() || input.trade_mode.is_some() || input.trade_proof_id.is_some() || input.trade_area.is_some() {
                return Err(registration_error("该登记不使用私权商号"));
            }
            None
        };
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
            !entitybase::institution::institution_parent_covers(
                parent.as_bytes(),
                cid.as_bytes(),
            )
        }) {
            return Err(registration_error("机构所在地不符合所属法人的地域范围"));
        }
        if entitybase::roles::requires_municipal_registrar(code)
            && ctx.institution_code != "CREG" {
            return Err(registration_error("市镇公权机构须由属地市注册局登记"));
        }
        let ctx = registration_actor(state, &ctx, &cid, code).await?;
        let role = ctx.role().ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "岗位已失效"))?;
        let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(chain_read_error)?;
        if !nodeon::chain_runtime::registration_payment_supported(&view) {
            return Err(registration_error("当前链上版本尚未启用登记收费"));
        }
        if !nodeon::chain_runtime::trade_registration_supported(&view) {
            return Err(registration_error("当前链上版本尚未启用新版机构登记"));
        }
        let block_hash = view.hash();
        if let Some(trade) = &mut trade {
            if !nodeon::chain_runtime::trade_area_supported(&view, trade.area)
                .await.map_err(chain_read_error)?
            {
                return Err(registration_error(nodeon::chain_runtime::TRADE_AREA_UNSUPPORTED));
            }
            let normalized = normalize_trade_name(&trade.name).map_err(registration_error)?;
            let protected = nodeon::chain_runtime::registered_trade_name(&view, &trade.name)
                .await.map_err(chain_read_error)?;
            match input.trade_mode.as_deref() {
                Some("unregistered") if input.trade_proof_id.is_none() => {
                    if protected.is_some() {
                        return Err(registration_error("该商号受注册商号保护，请按注册商号办理"));
                    }
                }
                Some("registered") => {
                    let id = input.trade_proof_id.as_deref().ok_or_else(|| registration_error("请上传商标证书"))?;
                    let evidence = state.db.with_client(|conn| {
                        onpsql::institution::trade_proof::trade_name_evidence(
                            conn, id, &ctx.institution_cid_number, &ctx.account_id, &normalized,
                        )
                    }).map_err(|_| registration_error("无法读取本局商标档案"))?
                        .ok_or_else(|| registration_error("商标证书与当前商号或办理局不符，请重新上传"))?;
                    trade.proof = Some(match protected {
                        Some(known) if known.certificate == evidence => TradeProof { evidence, ..known },
                        Some(_) => return Err(registration_error("证书与受保护商号不符，请上传原证书文件")),
                        None => TradeProof {
                            root: normalized.into_bytes().try_into().map_err(|_| registration_error("商号过长"))?,
                            holder: evidence, certificate: evidence, evidence,
                        },
                    });
                }
                _ => return Err(registration_error("请选择有效商号模式")),
            }
        }
        let representative_wallet = registration_wallet(&input.representative_wallet)?;
        let person = read_registration_person(
            person_cid, is_private, true, representative_wallet, view.hash(),
        ).await?;
        let (family_name, given_name) = person.family_name.zip(person.given_name)
            .map(|(family, given)| (family.into_bytes(), given.into_bytes()))
            .unwrap_or_default();
        if !entitybase::registration::valid_representative_names(&family_name, &given_name, is_private)
        {
            return Err(registration_error("法定代表人的姓和名必须完整"));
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
        let conflict = if entitybase::institution_name::public_school(&code) {
            None
        } else {
            match institution_name_conflicts_at(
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
                    let directory = crate::institutions::directory::finalized::read_institution_names_at(block_hash)
                        .await
                        .map_err(chain_read_error)?;
                    full_names
                        .into_iter()
                        .find(|(field, name)| {
                            super::directory::name_exists(&directory, *field, name, scope)
                        })
                        .map(|(field, _)| field)
                }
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
                nodeon::cid::china::town_code_by_name(province, city, name)
                    .ok_or_else(|| registration_error("所在镇无效"))
            })
            .transpose()?
            .unwrap_or_default();
        if (code::admin_level(&code) == Some(code::AdminLevel::Town)) == town.is_empty() {
            return Err(registration_error(
                "镇级机构必须选择所在镇，其他机构无需填写镇",
            ));
        }
        if !is_private {
            let keys = entitybase::institution_name::public_registration_keys(
                cid.as_bytes(), town.as_bytes(), [&names[0], &names[2], &names[4]],
            ).map_err(registration_error)?;
            if nodeon::chain_runtime::public_registration_taken(&view, &keys).await.map_err(chain_read_error)? {
                return Err(api_error(StatusCode::CONFLICT, 1007, if entitybase::institution_name::public_school(&code) {
                    "本市已有同类型同名公办学校"
                } else { "本辖区已有该类型公权机构，请按非法人分支登记并选择上级法人" }));
            }
        }
        let mut registration = entitybase::institution_governance::NewInstitutionRegistration {
            payment: None,
            trade_name: trade,
            initial: initial_institution_roles(
                input.initial_system_administrators,
                input.initial_account_administrators,
                Vec::new(),
            ).map_err(|error| registration_error(&error))?,
            names,
            town_code: town.as_bytes().to_vec(),
            parent_cid: parent.map(|value| value.as_bytes().to_vec()),
            representative: entitybase::LegalRepresentative {
                family_name,
                given_name,
                person_cid: person_cid.as_bytes().to_vec(),
            },
        };
        let pallet = if is_private { 31 } else { 30 };
        let available = finalized::institution_registration_available(pallet)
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
                registration.draft(),
                ctx.institution_cid_number.as_bytes(),
                role.code.as_bytes(),
            )
                .encode(),
        );
        let roster: Vec<_> = registration.initial.system_administrators.iter()
            .map(|person| ("系统管理员", person))
            .chain(registration.initial.account_administrators.iter().map(|person| ("账户管理员", person)))
            .collect();
        if input.administrator_wallets.len() != roster.len() {
            return Err(registration_error("请核验全部管理员的签名钱包"));
        }
        let wallets = input.administrator_wallets.iter()
            .map(|wallet| registration_wallet(wallet))
            .collect::<Result<Vec<_>, _>>()?;
        let digest = hex::encode(sp_crypto_hashing::blake2_256(
            &(view.genesis(), &ctx.account_id, &call_data, representative_wallet, &wallets).encode(),
        ));
        let now = chrono::Utc::now().timestamp();
        let expiry_limit = now + genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;
        let expires = match input.approval_expires_at {
            Some(value) if value > now && value <= expiry_limit => value,
            None if approval.is_some_and(|(_, response)| response.is_none()) => expiry_limit,
            _ => return Err(registration_error("登记确认已过期，请重新生成签名请求")),
        };
        let recipient = registration_recipient(&ctx.institution_cid_number, &view).await?;
        let registrar_wallet = registration_wallet(&ctx.account_id)?;
        let genesis_hash = view.genesis();
        let payment_intent = entitybase::registration::RegistrationPaymentIntent {
            genesis: genesis_hash.as_ref(), registrar_wallet: &registrar_wallet, cid: &cid,
            registrar: &ctx.institution_cid_number, role: role.code.as_bytes(), registration: &registration,
            wallet: &representative_wallet, recipient: &recipient, private: is_private, expires_at: expires as u64,
        };
        let (representative_id, representative_payload) = payment_intent.payload().map_err(registration_error)?;
        let representative_signer = format!("0x{}", hex::encode(representative_wallet));
        let read_approval = async |seat: RegistrationApprovalSeat| {
            let (position, cid, wallet, id) = match seat {
                RegistrationApprovalSeat::Representative => return Ok((
                    representative_id.clone(), representative_signer.clone(), representative_payload.clone(),
                )),
                RegistrationApprovalSeat::Administrator(index) => {
                    let (position, person) = roster.get(index).ok_or_else(|| registration_error("管理员席位无效"))?;
                    let cid = core::str::from_utf8(person).map_err(|_| registration_error("管理员 CID 无效"))?;
                    let wallet = wallets[index];
                    read_registration_person(cid, is_private, false, wallet, view.hash()).await?;
                    let id = hex::encode(sp_crypto_hashing::blake2_256(&(&digest, index as u32, expires).encode()));
                    (*position, cid, wallet, id)
                }
            };
            let signer = format!("0x{}", hex::encode(wallet));
            let payload = serde_json::to_vec(&RegistrationApprovalText {
                domain: "onstate_admin_governance",
                qr_proto: "QR_V1",
                action_type: format!("确认担任{position}"),
                actor_cid_number: &ctx.institution_cid_number,
                actor_province_name: province,
                account_id: &signer,
                target: format!("{full_name} · {province}/{city} · {cid}"),
                before_hash: "",
                after_hash: &digest,
                action_id: &id,
                request_hash: &digest,
                expires_at: expires,
            }).map_err(|_| registration_error("登记确认编码失败"))?;
            Ok::<_, Response>((id, signer, payload))
        };
        if let Some((seat, response)) = approval {
            let (id, signer, payload) = read_approval(seat).await?;
            if let Some(response) = response {
                verify_registration_reply(&id, &signer, expires, &payload, response)
                    .map_err(|error| match seat {
                        RegistrationApprovalSeat::Representative => registration_error("法定代表人签名与本次机构登记不符"),
                        RegistrationApprovalSeat::Administrator(_) => error,
                    })?;
                return Ok(serde_json::json!({ "state": "signed" }));
            }
            let wire = nodeon::qr::build_sign_request_bytes(
                &id, now, expires, &signer, &payload, genesis::sign::QR_ACTION_ONSTATE_CONFIRM,
            ).map_err(|_| registration_error("无法生成登记签名请求"))?;
            return Ok(serde_json::json!({ "state": "ready", "signRequest": wire, "expiresAt": expires }));
        }
        let (id, representative_signer, payload) = read_approval(RegistrationApprovalSeat::Representative).await?;
        require_representative_approval(
            &id, &representative_signer, expires, &payload, input.representative_approval_response.as_deref(),
        )?;
        if input.approval_responses.len() != roster.len() {
            return Err(registration_error("请先完成全部系统管理员和账户管理员签名"));
        }
        for (index, response) in input.approval_responses.iter().enumerate() {
            let (id, signer, payload) = read_approval(RegistrationApprovalSeat::Administrator(index)).await?;
            verify_registration_reply(&id, &signer, expires, &payload, response)?;
        }
        let response = input.representative_approval_response.as_deref()
            .ok_or_else(|| registration_error("缺少法定代表人付款授权"))?;
        let signed_payment = nodeon::qr::parse_sign_response(response)
            .map_err(|_| registration_error("法定代表人付款回执无效"))?;
        let signature = hex::decode(signed_payment.body.signature.trim_start_matches("0x"))
            .map_err(|_| registration_error("付款签名编码无效"))?
            .try_into().map_err(|_| registration_error("付款签名长度无效"))?;
        registration.payment = Some(entitybase::registration::RegistrationPayment {
            wallet: representative_wallet, recipient, expires_at: expires as u64, signature,
        });
        let mut call_data = vec![pallet, REGISTER_CALL];
        call_data.extend((cid.as_bytes(), &registration, ctx.institution_cid_number.as_bytes(), role.code.as_bytes()).encode());
        let passkey = passkey::require_passkey_assertion(state, headers, &ctx.account_id)?;
        if let (Some(id), Some(proof)) = (
            input.trade_proof_id.as_deref(), registration.trade_name.as_ref().and_then(|trade| trade.proof.as_ref()),
        ) {
            state.db.with_client(|conn| {
                onpsql::institution::trade_proof::bind_trade_name_proof(
                    conn, id, &ctx.institution_cid_number, &ctx.account_id, &cid, proof.evidence,
                )
            }).map_err(|_| registration_error("商标证书无法用于本次登记，请重新上传"))?;
        }
        let context = serde_json::json!({
            "cid_number": cid, "private_type": input.private_type,
            "actor_cid_number": ctx.institution_cid_number,
            "education_type": input.education_type, "partnership_kind": input.partnership_kind,
            "parent_cid": parent,
            "representative_signed_wallet": representative_signer,
            "representative_signature_expires_at": expires,
            "trade_proof_id": input.trade_proof_id,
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
        session: &nodeon::transactions::session::ChainSignSession,
        lease: &nodeon::transactions::session::SessionLease,
        finalized: &nodeon::chain_submit::FinalizedChainSubmit,
    ) -> Result<Option<serde_json::Value>, Response> {
        async fn resolve(
            session: &nodeon::transactions::session::ChainSignSession,
            hash: [u8; 32],
        ) -> Result<
            (
                nodeon::institutions::Institution,
                String,
                Vec<nodeon::chain_runtime::OnChainInstitutionAccount>,
            ),
            String,
        > {
            let cid = session.context["cid_number"]
                .as_str()
                .ok_or("registration CID missing")?;
            let actor = session.context["origin_institution_cid"]
                .as_str()
                .ok_or("registration actor missing")?;
            let actual = nodeon::chain_runtime::institution_registrar_at(cid, Some(hash)).await?;
            if actual.as_deref() != Some(actor) {
                return Err("finalized institution registrar mismatch".into());
            }
            let info = nodeon::chain_runtime::institution_lookup_at(cid, Some(hash))
                .await?
                .ok_or("finalized institution record missing")?;
            let accounts = finalized::read_finalized_registration_accounts(
                cid,
                &info.institution_code,
                hash,
            )
            .await?;
            let mut chain = nodeon::institutions::chain_institution_from_lookup(cid, info)?;
            chain.is_private = session.call_data.first() == Some(&31);
            let scope = nodeon::institutions::NodeScope {
                province_code: chain.province_code.clone(),
                city_code: chain.city_code.clone(),
            };
            let mut row = nodeon::institutions::merge_institution_record(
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
            if let Some(expected_parent) = session.context["parent_cid"].as_str() {
                let view = FinalizedChainView::connect_at(Some(hash)).await?;
                row.parent_cid_number = nodeon::chain_runtime::registered_parent_at(&view, cid, chain.is_private).await?;
                if row.parent_cid_number.as_deref() != Some(expected_parent) {
                    return Err("finalized institution parent mismatch".into());
                }
            }
            row.creator_account_id = Some(session.account_id.clone());
            Ok((row, actor.to_owned(), accounts))
        }
        let result = async {
            let (row, registrar, accounts) = resolve(session, finalized.block_hash).await?;
            let proof = session.context["trade_proof_id"].as_str().map(str::to_owned);
            let actor = session.account_id.clone();
            nodeon::transactions::handler::commit_projection(
                db,
                session,
                lease,
                &finalized.tx_hash,
                move |tx| {
                    nodeon::Db::persist_registered_institution(
                        tx, &row, &registrar, &accounts,
                    )?;
                    if let Some(proof) = proof {
                        onpsql::institution::trade_proof::archive_trade_name_proof(
                            tx, &proof, &registrar, &actor, &row.cid_number, &row.province_code, &row.city_code,
                        )?;
                    }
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
        pub detail_cid: Option<String>,
        #[serde(skip)]
        pub city_registries: bool,
        pub private_type: Option<String>,
        pub province_name: Option<String>,
        pub city_name: Option<String>,
        pub q: Option<String>,
        pub cursor: Option<String>,
        pub page_size: Option<usize>,
        pub min_finalized_block: Option<u32>,
    }

    pub(crate) async fn list_institutions(
        State(state): State<AppState>,
        headers: HeaderMap,
        axum::extract::Query(query): axum::extract::Query<ListInstitutionQuery>,
    ) -> Response {
        if let Some(cid) = query.detail_cid {
            return match get_registry_institution(state, headers, cid).await {
                Ok(response) | Err(response) => response,
            };
        }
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
        if let Err(resp) = onstate::access::ensure_registry_business(&ctx) {
            return resp;
        }
        let scope = registry_business_scope(&ctx);
        let filter = match query.category.as_deref() {
            Some("PRIVATE_INSTITUTION") => {
                if !allow_private {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        "私权机构必须使用 /api/onstate/registry/private/<type> 查询",
                    );
                }
                InstitutionListFilter::Private
            }
            Some("GOV_INSTITUTION") if query.city_registries => InstitutionListFilter::CityRegistries,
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
            None if scope.nationwide => nodeon::cid::china::provinces().iter().map(|province| province.province_name).collect(),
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
        let cursor = query.cursor.as_deref();
        if cursor.is_some_and(|cid| nodeon::cid::validate_cid_number_format(cid).is_err()) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "invalid page cursor");
        }
        let keyword = query.q.as_deref().unwrap_or_default().trim();
        let require_current = matches!(filter, InstitutionListFilter::Private | InstitutionListFilter::Education);
        let (snapshot, mut chain_available) = if require_current {
            match super::directory::current(query.min_finalized_block).await {
                Ok(directory) => (directory, true),
                Err(error) => {
                    tracing::warn!(%error, "registry finalized institution directory unavailable");
                    return api_error(StatusCode::SERVICE_UNAVAILABLE, 5002, "链上机构目录暂不可读取");
                }
            }
        } else {
            super::directory::snapshot()
        };
        let exact = if !require_current && !keyword.is_empty() && nodeon::cid::validate_cid_number_format(keyword).is_ok() {
            match super::directory::finalized::read_registration_entry(keyword).await {
                Ok(entry) => {
                    chain_available = true;
                    Some(entry)
                }
                Err(error) => {
                    tracing::warn!(%error, "exact institution CID lookup failed");
                    chain_available = false;
                    None
                }
            }
        } else {
            None
        };

        let registrar = ctx.institution_cid_number.as_str();
        let entries: Box<dyn Iterator<Item = &nodeon::chain_runtime::InstitutionDirectoryEntry>> =
            match &exact {
                Some(entry) => Box::new(entry.iter()),
                None => snapshot.listing(keyword),
            };
        let mut items = chain_list_page(
            entries, registrar, filter, query.private_type.as_deref(), &province_codes,
            city_code, cursor, page_size,
        );
        let chain_cids: Vec<_> = items.keys().cloned().collect();
        let registrar_name = super::directory::registrar_name(registrar);
        let mut local_cursor = query.cursor.clone();
        let mut local_count = 0;
        loop {
            let page = match list_institutions_exact(
                &state.db, filter, query.private_type.as_deref(), &province_codes, city_code,
                keyword, registrar, &chain_cids, local_cursor.as_deref(), page_size + 1,
            ) {
                Ok(page) => page,
                Err(err) => {
                    tracing::warn!(%err, "institution query failed");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "institution query failed");
                }
            };
            for item in page.items {
                let cid = item.cid_number.as_str();
                if matches!(filter, InstitutionListFilter::Private) && !items.contains_key(cid) {
                    continue;
                }
                let entry = match &exact {
                    Some(entry) if cid == keyword => entry.as_ref(),
                    _ => snapshot.entry(cid),
                };
                let registered_to = entry.and_then(|entry| entry.registrar.as_deref());
                if entry.is_some_and(|entry| entry.is_private) {
                    // 同步后的链上目录已经按现行注册地和归属筛过一遍，旧档案只补充已匹配的行。
                    if !items.contains_key(cid) { continue; }
                } else if (require_current && item.category == nodeon::cid::InstitutionCategory::PrivateInstitution)
                    || !local_listing_owner(item.registrar_cid_number.as_deref(), registered_to, registrar) {
                    continue;
                }
                let Ok(mut value) = serde_json::to_value(&item) else {
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "机构列表编码失败");
                };
                if let Some(entry) = entry {
                    super::directory::enrich(&mut value, entry);
                }
                // 办理入口仍由已核验的登记归属决定。
                value["canManageRegistration"] = (value["registrarCidNumber"].as_str() == Some(registrar)).into();
                value["registrarName"] = serde_json::json!(registrar_name);
                value["hasLocalRecord"] = true.into();
                items.insert(item.cid_number, value);
                local_count += 1;
                if local_count > page_size { break; }
            }
            if local_count > page_size || page.next_cursor.is_none() { break; }
            local_cursor = page.next_cursor;
        }
        let (items, has_more, next_cursor) = combined_list_page(items, page_size);
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: serde_json::json!({
                "items": items,
                "page_size": page_size,
                "next_cursor": next_cursor,
                "has_more": has_more,
                "chain_unavailable": !chain_available,
            }),
        })
        .into_response()
    }

    fn local_listing_owner(local: Option<&str>, finalized: Option<&str>, registrar: &str) -> bool {
        if local.is_some_and(|owner| owner != registrar) {
            return false;
        }
        finalized.or(local) == Some(registrar)
    }

    #[allow(clippy::too_many_arguments)]
    fn chain_list_page<'a>(
        entries: impl Iterator<Item = &'a nodeon::chain_runtime::InstitutionDirectoryEntry>,
        registrar: &str,
        filter: InstitutionListFilter,
        private_type: Option<&str>,
        province_codes: &[&str],
        city_code: Option<&str>,
        cursor: Option<&str>,
        page_size: usize,
    ) -> std::collections::BTreeMap<String, serde_json::Value> {
        entries.filter(|entry| {
            if entry.registrar.as_deref() != Some(registrar)
                || cursor.is_some_and(|last| entry.cid.as_str() <= last) {
                return false;
            }
            let Some((province, city)) = registration_codes(entry) else {
                return false;
            };
            province_codes.iter().any(|code| code.as_bytes() == province)
                && city_code.is_none_or(|code| code.as_bytes() == city)
        }).filter_map(|entry| {
            public_search_row(entry, filter, private_type).map(|row| (entry.cid.clone(), row))
        }).take(page_size + 1).collect()
    }

    fn combined_list_page(
        items: std::collections::BTreeMap<String, serde_json::Value>,
        page_size: usize,
    ) -> (Vec<serde_json::Value>, bool, Option<String>) {
        let has_more = items.len() > page_size;
        let items: Vec<_> = items.into_values().take(page_size).collect();
        let cursor = if has_more {
            items.last().and_then(|row| row["cidNumber"].as_str()).map(str::to_owned)
        } else {
            None
        };
        (items, has_more, cursor)
    }

    #[cfg(test)]
    mod listing_tests {
        registry_org_scope_tests!(listing);
    }

    fn public_search_row(
        entry: &nodeon::chain_runtime::InstitutionDirectoryEntry,
        filter: InstitutionListFilter,
        private_type: Option<&str>,
    ) -> Option<serde_json::Value> {
        let code = genesis::cid::code::institution_code_from_str(&entry.code)?;
        let education = genesis::cid::code::is_education_institution_code(&code)
            || matches!(entry.code.as_str(), "NED" | "CEDU");
        let subtype = nodeon::institutions::private_type_code_from_institution_code(&entry.code);
        let category = match filter {
            InstitutionListFilter::Education if education => "EDUCATION_FORM",
            InstitutionListFilter::Gov if !entry.is_private && !education && entry.code != "CREG" => {
                "GOV_INSTITUTION"
            }
            InstitutionListFilter::CityRegistries if !entry.is_private && entry.code == "CREG" => "GOV_INSTITUTION",
            InstitutionListFilter::Private
                if entry.is_private && !education && private_type == subtype =>
            {
                "PRIVATE_INSTITUTION"
            }
            _ => return None,
        };
        let mut item = public_institution(entry)?;
        item["category"] = category.into();
        if entry.is_private {
            // 归属、现行注册地均已由链上列表的筛选条件验证。
            item["canManageRegistration"] = true.into();
        }
        Some(item)
    }

    fn registration_codes(entry: &nodeon::chain_runtime::InstitutionDirectoryEntry) -> Option<([u8; 2], [u8; 3])> {
        if entry.is_private {
            let area = entry.registration_area?;
            return Some(([area[0], area[1]], [area[2], area[3], area[4]]));
        }
        number::cid_scope_codes(entry.cid.as_bytes()).ok()
    }

    fn public_institution(entry: &nodeon::chain_runtime::InstitutionDirectoryEntry) -> Option<serde_json::Value> {
        let parts = number::parse_cid_number_parts(&entry.cid).ok()?;
        let (province_name, city_name, _) = registration_codes(entry)
            .map(|(province, city)| nodeon::cid::china::area_display_names(
                &String::from_utf8_lossy(&province), Some(&String::from_utf8_lossy(&city)), None,
            ))
            .unwrap_or_default();
        let subject = nodeon::institutions::Institution::subject_property_for_code(&entry.code).ok()?;
        let mut item = serde_json::json!({
            "cidNumber": entry.cid,
            "institutionCode": entry.code,
            "category": if entry.is_private { "PRIVATE_INSTITUTION" } else { "GOV_INSTITUTION" },
            "status": "ACTIVE",
            "subjectProperty": subject,
            "p1": if parts.profit { "1" } else { "0" },
            "provinceName": province_name,
            "cityName": city_name,
            "privateType": nodeon::institutions::private_type_code_from_institution_code(&entry.code),
            "hasLegalPersonality": matches!(subject.as_str(), "G" | "S"),
            "hasLocalRecord": false,
            "canManageRegistration": false,
        });
        super::directory::enrich(&mut item, entry);
        Some(item)
    }

    fn scoped_chain_summary(
        registrar: &str,
        local_owner: Option<&str>,
        entry: &nodeon::chain_runtime::InstitutionDirectoryEntry,
        scope: &nodeon::authorization::rules::VisibleScope,
    ) -> Result<serde_json::Value, Response> {
        let out_of_scope = || api_error(StatusCode::FORBIDDEN, 1003, "机构不属于本局查询范围");
        if entry.registrar.as_deref().or(local_owner) != Some(registrar) {
            return Err(out_of_scope());
        }
        let item = public_institution(entry)
            .ok_or_else(|| api_error(StatusCode::BAD_GATEWAY, 5002, "链上机构资料无效"))?;
        if !(entry.is_private && entry.registration_area.is_none()) && !scope.includes_institution(
            &entry.cid, item["provinceName"].as_str().unwrap_or_default(),
            item["cityName"].as_str().unwrap_or_default(), "",
        ) {
            return Err(out_of_scope());
        }
        Ok(item)
    }

    async fn get_registry_institution(
        state: AppState,
        headers: HeaderMap,
        cid: String,
    ) -> Result<Response, Response> {
        let ctx = require_admin_any(&state, &headers)?;
        nodeon::cid::validate_cid_number_format(&cid)
            .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "机构 CID 无效"))?;
        let (local, local_registrar) = state.db.with_client(|conn| {
            use onpsql::db::SqlConnection;
            let Some((inst, _)) = Db::get_institution_with_accounts_conn(conn, &cid)? else {
                return Ok((None, None));
            };
            let owner = conn.read_optional(
                "SELECT registrar_cid FROM subject WHERE province_code = $1 AND cid_number = $2",
                &[&inst.province_code, &cid],
            ).map_err(|error| error.to_string())?
                .and_then(|row| row.get::<_, Option<String>>(0));
            Ok((Some(inst), owner))
        }).map_err(|error| {
            tracing::warn!(%error, "registry institution detail query failed");
            api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "机构详情读取失败")
        })?;
        // 公权详情仍走原档案路径，私权详情先核验当前链上归属和注册地。
        if let Some(inst) = &local {
            if inst.category != nodeon::cid::InstitutionCategory::PrivateInstitution {
                if let Some(detail) = nodeon::institutions::institution_detail_if_visible(&state, &ctx, inst.clone()).await {
                    return Ok(detail);
                }
            }
        }

        onstate::access::ensure_registry_business(&ctx)?;
        let registrar = ctx.institution_cid_number.as_str();
        let local_owner = local_registrar.as_deref();
        let scope = registry_business_scope(&ctx);
        let chain_error = |error| {
            tracing::warn!(%error, "registry public institution detail unavailable");
            api_error(StatusCode::BAD_GATEWAY, 5002, "链上机构资料查询失败")
        };
        let view = nodeon::chain_runtime::FinalizedChainView::connect().await.map_err(chain_error)?;
        let entry = super::directory::finalized::registration_entry_at(&cid, &view)
            .await.map_err(chain_error)?;
        let out_of_scope = || api_error(StatusCode::FORBIDDEN, 1003, "机构不属于本局查询范围");
        let mut chain_detail = None;
        let mut chain_registration = None;
        let summary = if let Some(entry) = &entry {
            let item = scoped_chain_summary(registrar, local_owner, entry, &scope)?;
            let (province_code, city_code) = registration_codes(entry)
                .map(|(province, city)| (String::from_utf8_lossy(&province).into_owned(), String::from_utf8_lossy(&city).into_owned()))
                .unwrap_or_default();
            if let Some(mut inst) = local.clone().filter(|_| entry.is_private) {
                inst.province_code = province_code;
                inst.city_code = city_code;
                inst.province_name = item["provinceName"].as_str().unwrap_or_default().to_owned();
                inst.city_name = item["cityName"].as_str().unwrap_or_default().to_owned();
                inst.chain_status = Some("ACTIVE_ON_CHAIN".into());
                return Ok(nodeon::institutions::institution_detail_response(&state, &ctx, inst).await);
            }
            if local.is_none() {
                // 跨局后新归属局即使尚无本地档案，也可复用详情编辑链上登记资料。
                if entry.is_private {
                    let trade = nodeon::chain_runtime::institution_trade_name(&view, &cid).await.map_err(chain_error)?;
                    chain_registration = Some(serde_json::json!({
                        "provinceCode": province_code,
                        "cityCode": city_code,
                        "structuredTradeName": trade.is_some(),
                    }));
                }
                chain_detail = Some(nodeon::institutions::read_chain_institution_detail_at(&cid, &view)
                    .await.map_err(chain_error)?);
            }
            item
        } else if let Some(inst) = &local {
            if local_owner != Some(registrar)
                || !scope.includes_institution(&cid, &inst.province_name, &inst.city_name, &inst.town_name) {
                return Err(out_of_scope());
            }
            serde_json::json!({
                "cidNumber": inst.cid_number, "status": inst.status,
                "fullName": inst.full_name, "shortName": inst.short_name,
                "fullNameZh": inst.full_name_zh, "shortNameZh": inst.short_name_zh,
                "fullNameEn": inst.full_name_en, "shortNameEn": inst.short_name_en,
                "institutionCode": inst.institution_code, "category": inst.category,
                "subjectProperty": inst.subject_property, "p1": inst.p1,
                "provinceName": inst.province_name, "cityName": inst.city_name, "townName": inst.town_name,
                "educationType": inst.education_type, "privateType": inst.private_type,
                "hasLegalPersonality": inst.has_legal_personality,
            })
        } else {
            return Err(api_error(StatusCode::NOT_FOUND, 1004, "机构不存在"));
        };

        let data = match (chain_detail, chain_registration) {
            (Some(detail), Some(registration)) => serde_json::json!({
                "publicInstitution": summary, "chainDetail": detail, "chainRegistration": registration,
            }),
            (Some(detail), None) => serde_json::json!({"publicInstitution": summary, "chainDetail": detail}),
            (None, _) => serde_json::json!({"publicInstitution": summary}),
        };
        Ok(Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data,
        }).into_response())
    }

    /// 注册局既有创建范围预检；保留原有字段校验与错误返回。 / The registry has pre-checking the existing creation scope; retain the original field verification and error return.
    pub(crate) fn precheck_institution_create_scope(
        ctx: &AdminAuthContext,
        payload: &serde_json::Value,
    ) -> Result<(), String> {
        let scope = onstate::access::registry_business_scope(ctx);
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
    mod approval_tests {
        registry_orgs_tests!(registration_approval);
    }

    #[cfg(test)]
    mod naming_tests {
        registry_orgs_tests!(institutions_registration_naming_tests);
    }
}

pub(crate) mod directory {
    //! 全国最终确认公开机构目录。机构档案始终由本节点数据库单独管理。

    pub(super) mod finalized {
        //! 从最终块读取公开目录与名称索引。

        use codec::DecodeAll;
        use nodeon::chain_runtime::{FinalizedChainView, InstitutionDirectoryEntry, decode_institution_directory_entry};
        use subxt::dynamic;

        const INSTITUTION_REGISTRAR_STORAGE: &str = "InstitutionRegistrarByCid";
        const INSTITUTION_AREA_STORAGE: &str = "InstitutionAreas";

        pub(in crate::institutions) async fn read_registration_entry(cid: &str) -> Result<Option<InstitutionDirectoryEntry>, String> {
            registration_entry_at(cid, &FinalizedChainView::connect().await?).await
        }

        pub(in crate::institutions) async fn registration_entry_at(
            cid: &str, view: &FinalizedChainView,
        ) -> Result<Option<InstitutionDirectoryEntry>, String> {
            let mut entry = nodeon::chain_runtime::read_institution_directory_entry_at(cid, view).await?;
            let metadata = view.metadata();
            let has_area = metadata.pallet_by_index(31).and_then(|pallet| pallet.storage())
                .and_then(|storage| storage.entry_by_name(INSTITUTION_AREA_STORAGE)).is_some();
            if let Some(entry) = entry.as_mut().filter(|entry| entry.is_private && has_area) {
                let query = dynamic::storage(view.storage().pallet_name(31)?, INSTITUTION_AREA_STORAGE,
                    vec![dynamic::Value::from_bytes(cid.as_bytes())]);
                if let Some(value) = view.storage().fetch(&query).await.map_err(|error| error.to_string())? {
                    entry.registration_area = privateentity::InstitutionArea::decode_all(&mut value.encoded())
                        .map_err(|error| error.to_string())?.area;
                }
            }
            Ok(entry)
        }

        fn directory_cid_key(key: &[u8]) -> Result<String, String> {
            let mut suffix = key.get(48..).ok_or("institution directory key too short")?;
            let bytes = Vec::<u8>::decode_all(&mut suffix).map_err(|error| error.to_string())?;
            String::from_utf8(bytes).map_err(|error| error.to_string())
        }

        pub(in crate::institutions) async fn read_institution_directory() -> Result<Vec<InstitutionDirectoryEntry>, String> {
            read_institution_directory_at(&FinalizedChainView::connect().await?, true).await
        }

        pub(in crate::institutions) async fn read_institution_names_at(
            block_hash: [u8; 32],
        ) -> Result<Vec<InstitutionDirectoryEntry>, String> {
            read_institution_directory_at(
                &FinalizedChainView::connect_at(Some(block_hash)).await?,
                false,
            )
            .await
        }

        pub(super) async fn read_institution_directory_at(
            view: &FinalizedChainView,
            include_registrar: bool,
        ) -> Result<Vec<InstitutionDirectoryEntry>, String> {
            let storage = view.storage();
            let mut directory = Vec::new();
            for index in [30, 31] {
                let metadata = view.metadata();
                let pallet = metadata.pallet_by_index(index).ok_or("institution pallet missing")?;
                let mut registrars = std::collections::HashMap::new();
                if include_registrar
                    && pallet
                        .storage()
                        .and_then(|storage| storage.entry_by_name(INSTITUTION_REGISTRAR_STORAGE))
                        .is_some()
                {
                    let query = dynamic::storage(
                        pallet.name(),
                        INSTITUTION_REGISTRAR_STORAGE,
                        Vec::<dynamic::Value>::new(),
                    );
                    let mut entries = storage
                        .iter(query)
                        .await
                        .map_err(|error| error.to_string())?;
                    while let Some(entry) = entries.next().await {
                        let entry = entry.map_err(|error| error.to_string())?;
                        let cid = directory_cid_key(&entry.key_bytes)?;
                        let registrar = Vec::<u8>::decode_all(&mut entry.value.encoded())
                            .map_err(|error| error.to_string())?;
                        registrars.insert(cid, String::from_utf8(registrar).map_err(|error| error.to_string())?);
                    }
                }
                let mut areas = std::collections::HashMap::new();
                if include_registrar && index == 31 && pallet.storage()
                    .and_then(|storage| storage.entry_by_name(INSTITUTION_AREA_STORAGE)).is_some()
                {
                    let query = dynamic::storage(pallet.name(), INSTITUTION_AREA_STORAGE, Vec::<dynamic::Value>::new());
                    let mut entries = storage.iter(query).await.map_err(|error| error.to_string())?;
                    while let Some(entry) = entries.next().await {
                        let entry = entry.map_err(|error| error.to_string())?;
                        let cid = directory_cid_key(&entry.key_bytes)?;
                        let row = privateentity::InstitutionArea::decode_all(&mut entry.value.encoded())
                            .map_err(|error| error.to_string())?;
                        if let Some(area) = row.area { areas.insert(cid, area); }
                    }
                }
                let query = dynamic::storage(pallet.name(), "Institutions", Vec::<dynamic::Value>::new());
                let mut entries = storage.iter(query).await.map_err(|error| error.to_string())?;
                while let Some(entry) = entries.next().await {
                    let entry = entry.map_err(|error| error.to_string())?;
                    let cid = directory_cid_key(&entry.key_bytes)?;
                    let registrar = registrars.remove(&cid);
                    let area = areas.remove(&cid);
                    let mut item = decode_institution_directory_entry(cid, index == 31, &entry.value.encoded(), registrar)?;
                    item.registration_area = area;
                    directory.push(item);
                }
            }
            Ok(directory)
        }


    }

    use crate::projection::{DirectoryHead, directory_changes};
    use entitybase::institution_name::{Field, Scope};
    use nodeon::chain_runtime::FinalizedChainView;
    use nodeon::chain_runtime::InstitutionDirectoryEntry;
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::sync::{Arc, LazyLock, RwLock};
    use std::time::Duration;

    #[derive(Clone, Default)]
    pub(crate) struct Directory {
        entries: BTreeMap<String, InstitutionDirectoryEntry>,
        names: HashMap<String, BTreeSet<String>>,
    }

    impl Directory {
        fn new(entries: Vec<InstitutionDirectoryEntry>) -> Self {
            let mut result = Self::default();
            for entry in entries {
                let cid = entry.cid.clone();
                result.replace(&cid, Some(entry));
            }
            result
        }

        fn replace(&mut self, cid: &str, entry: Option<InstitutionDirectoryEntry>) {
            if let Some(previous) = self.entries.remove(cid) {
                for name in previous.names.iter().map(|name| name.to_lowercase()) {
                    if let Some(cids) = self.names.get_mut(&name) {
                        cids.remove(cid);
                        if cids.is_empty() { self.names.remove(&name); }
                    }
                }
            }
            if let Some(entry) = entry {
                for name in entry.names.iter().filter(|name| !name.is_empty()) {
                    self.names.entry(name.to_lowercase()).or_default().insert(entry.cid.clone());
                }
                self.entries.insert(entry.cid.clone(), entry);
            }
        }

        pub(crate) fn entry(&self, cid: &str) -> Option<&InstitutionDirectoryEntry> {
            self.entries.get(cid)
        }

        pub(crate) fn listing<'a>(&'a self, query: &str) -> Box<dyn Iterator<Item = &'a InstitutionDirectoryEntry> + 'a> {
            if query.is_empty() {
                return Box::new(self.entries.values());
            }
            let mut cids = self.names.get(&query.to_lowercase()).cloned().unwrap_or_default();
            if self.entries.contains_key(query) {
                cids.insert(query.to_owned());
            }
            Box::new(cids.into_iter().filter_map(|cid| self.entries.get(&cid)))
        }

        fn lookup(&self, query: &str) -> Vec<InstitutionDirectoryEntry> {
            self.listing(query).cloned().collect()
        }
    }

    #[derive(Clone, Default)]
    struct Snapshot {
        directory: Arc<Directory>,
        head: Option<DirectoryHead>,
    }

    impl Snapshot {
        fn publish_warm(&mut self, head: DirectoryHead, directory: Arc<Directory>) {
            if self.head.is_some_and(|current| current.genesis != head.genesis || head.check_after(current).is_err()) {
                return;
            }
            *self = Self { directory, head: Some(head) };
        }
    }

    static SNAPSHOT: LazyLock<RwLock<Snapshot>> = LazyLock::new(RwLock::default);
    static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    pub(super) async fn current(min_block: Option<u32>) -> Result<Arc<Directory>, String> {
        // 锁内选取最终块。后台预热与前台查询共用快照并按块推进。
        let _refresh = REFRESH.lock().await;
        let view = FinalizedChainView::connect().await?;
        let target = DirectoryHead::at(&view);
        if min_block.is_some_and(|block| target.height < block) {
            return Err("机构目录尚未达到交易确认块".into());
        }
        let previous = SNAPSHOT.read().map_err(|error| error.to_string())?.clone();
        let changes = if let Some(head) = previous.head {
            target.check_after(head)?;
            if head == target {
                return Ok(previous.directory);
            }
            directory_changes(head, target).await?
        } else {
            None
        };
        let directory = if let Some((_, changes)) = changes {
            if changes.is_empty() {
                previous.directory
            } else {
                let mut directory = previous.directory.as_ref().clone();
                for cid in changes {
                    let entry = finalized::registration_entry_at(&cid, &view).await?;
                    directory.replace(&cid, entry);
                }
                Arc::new(directory)
            }
        } else {
            Arc::new(Directory::new(finalized::read_institution_directory_at(&view, true).await?))
        };
        *SNAPSHOT.write().map_err(|error| error.to_string())? = Snapshot {
            directory: directory.clone(), head: Some(target),
        };
        Ok(directory)
    }

    async fn warm() -> Result<(), String> {
        let view = FinalizedChainView::connect().await?;
        let head = DirectoryHead::at(&view);
        let directory = Arc::new(Directory::new(finalized::read_institution_directory_at(&view, true).await?));
        // 全量预热可与前台并行完成，但较旧读取不能覆盖前台已经推进的目录。
        let _refresh = REFRESH.lock().await;
        let mut snapshot = SNAPSHOT.write().map_err(|error| error.to_string())?;
        snapshot.publish_warm(head, directory);
        Ok(())
    }

    pub(crate) async fn sync() {
        loop {
            match tokio::time::timeout(Duration::from_secs(60), warm()).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::warn!(%error, "public institution directory synchronization failed"),
                Err(_) => tracing::warn!("public institution directory synchronization timed out"),
            }
            tokio::time::sleep(Duration::from_secs(90)).await;
        }
    }

    pub(crate) fn lookup(query: &str) -> (Vec<InstitutionDirectoryEntry>, bool) {
        let Ok(snapshot) = SNAPSHOT.read() else {
            return (Vec::new(), false);
        };
        (snapshot.directory.lookup(query), snapshot.head.is_some())
    }

    pub(crate) fn snapshot() -> (Arc<Directory>, bool) {
        SNAPSHOT.read().map_or_else(|_| (Arc::default(), false), |snapshot| {
            (snapshot.directory.clone(), snapshot.head.is_some())
        })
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
        if let Some(area) = entry.registration_area {
            let province = String::from_utf8_lossy(&area[..2]);
            let city = String::from_utf8_lossy(&area[2..]);
            let (province_name, city_name, _) = nodeon::cid::china::area_display_names(&province, Some(&city), None);
            row["provinceName"] = province_name.into();
            row["cityName"] = city_name.into();
        }
        row["registrarCidNumber"] = serde_json::json!(entry.registrar);
        row["registrarName"] = serde_json::json!(entry.registrar.as_deref().and_then(registrar_name));
    }

    pub(crate) fn registrar_name(cid: &str) -> Option<String> {
        let (snapshot, _) = snapshot();
        let entry = snapshot.entry(cid)?;
        let short_name = if entry.names[3].trim().is_empty() {
            &entry.names[1]
        } else {
            &entry.names[3]
        };
        (!short_name.trim().is_empty()).then(|| short_name.clone())
    }

    pub(crate) fn entry(cid: &str) -> Option<InstitutionDirectoryEntry> {
        SNAPSHOT.read().ok()?.directory.entries.get(cid).cloned()
    }

    #[cfg(test)]
    mod tests {
        registry_org_scope_tests!(directory);
    }
}

pub(crate) mod parentage {
    //! 非法人挂靠资格、所属法人经营性质及地域规则。

    use nodeon::cid::{code, AdminLevel};

    pub fn requires_parent(institution_code: &str) -> bool {
        // 个体经营(SFGT)/无限合伙(SFGP)是独立非法人;只有非法人组织(UNIN)必须挂靠法人父级。 / Self-employment (SFGT)/Infinite Partnership (SFGP) is an independent unincorporated person; only an unincorporated organization (UNIN) must rely on the legal person's parent level.
        institution_code == "UNIN"
    }

    pub fn can_attach_to_parent(parent_institution_code: &str) -> bool {
        // 父级是公法人或私法人才可作所属法人。 / Only a public legal person or a private legal person can be a legal person.
        code::institution_code_from_str(parent_institution_code)
            .is_some_and(|c| code::is_public_legal_code(&c) || code::is_private_legal_code(&c))
    }

    pub fn parent_subject_requirement_message() -> &'static str {
        "所属法人必须是私法人(S)或公法人(G)"
    }

    /// 非法人落位地域规则(由所属法人的行政层级决定)。 / Geographical rules for the location of illegal persons (determined by the administrative level of the legal person to which they belong).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ParentLocalityRule {
        /// 全国不限(私法人父级、国家级公权机构父级) / Nationwide is not limited (parent level of private legal persons, parent level of national public authority institutions)
        Nationwide,
        /// 同省(省级公权机构父级) / The same province (provincial public authority parent level)
        SameProvince,
        /// 同市(市/镇级公权机构、手动公权机构、法人教育机构父级) / The same city (municipal/town-level public authority institutions, manual public authority institutions, parent-level legal person educational institutions)
        SameCity,
    }

    /// 判定父级是否学校/大学(公立 GUN/私立 SUN/教会 JUN 大学 + 公立 GSCH/私立 SFSC/教会 JSCH 学校)。 / Determine whether the parent level is a school/university (public GUN/private SUN/church JUN University + public GSCH/private SFSC/church JSCH school).
    /// 教育委员会(NED/CEDU)是公权委员会,不是学校,不算分校所属法人。 / The Education Board (NED/CEDU) is a public authority committee, not a school, and it is not a legal person belonging to a branch.
    pub(crate) fn parent_is_education_school(parent_institution_code: &str) -> bool {
        matches!(
            parent_institution_code,
            "GUN" | "SUN" | "JUN" | "GSCH" | "SFSC" | "JSCH"
        )
    }

    /// 所属法人的地域规则: / The geographical rules of the legal person to which it belongs:
    /// - 私法人(S)父级 → 全国不限(唯一允许跨省市;S+JY 学校例外,分校与本部同市); / - Private legal person (S) parent level → unlimited nationwide (the only one allowed to cross-provincial and city; S+JY school except, the branch school is in the same city as the department);
    /// - 法人教育机构父级 → 同市; / - The parent level of the legal person education institution → the same city;
    /// - 公法人(G)父级按机构码行政层级:市级/镇级/无层级(含手动公权机构)→ 同市, / - The parent level of the public legal person (G) according to the institutional code administrative level: municipal level/town level/no level (including manual public authority institutions) → the same city,
    ///   省级 → 同省,国家级 → 全国。 / Provincial → the same province, national → national.
    pub fn parent_locality_rule(parent_institution_code: &str) -> ParentLocalityRule {
        if parent_is_education_school(parent_institution_code) {
            return ParentLocalityRule::SameCity;
        }
        if code::institution_code_from_str(parent_institution_code)
            .is_some_and(|c| code::is_private_legal_code(&c))
        {
            return ParentLocalityRule::Nationwide;
        }
        // 公法人(G)按机构码行政层级判级 / Public and legal persons (G) are graded according to the administrative hierarchy of the institution code
        match code::institution_code_from_str(parent_institution_code)
            .and_then(|c| code::admin_level(&c))
        {
            Some(AdminLevel::National) => ParentLocalityRule::Nationwide,
            Some(AdminLevel::Province) => ParentLocalityRule::SameProvince,
            // 市级、镇级及一切无层级公权机构 → 同市 / Municipal, town and all non-level public authority institutions → the same city
            Some(AdminLevel::City) | Some(AdminLevel::Town) | None => ParentLocalityRule::SameCity,
        }
    }

    /// 校验非法人落位省市是否符合所属法人的地域规则,违规时返回提示文案。 / Check whether the province and city where the unincorporated person is located meet the geographical rules of the legal person to which it belongs, and return the prompt copy in case of violation.
    pub fn locality_violation(
        rule: ParentLocalityRule,
        parent_province: &str,
        parent_city: &str,
        f_province: &str,
        f_city: &str,
    ) -> Option<&'static str> {
        match rule {
            ParentLocalityRule::Nationwide => None,
            ParentLocalityRule::SameProvince => {
                if parent_province == f_province {
                    None
                } else {
                    Some("省级公权机构所属的非法人只能落位本省")
                }
            }
            ParentLocalityRule::SameCity => {
                if parent_province == f_province && parent_city == f_city {
                    None
                } else {
                    Some("该所属法人的非法人只能落位同一市")
                }
            }
        }
    }

    /// 非法人(UNIN)是通用从属机构,可挂任意法人父级(S/G):挂学校即分校、挂政府即下属、 / Unincorporated persons (UNIN) are general subordinate institutions, which can hang any legal person at the parent level (S/G): hanging school is a branch school, hanging government is subordinates,
    /// 挂公司即分支。父级合法性由 [`can_attach_to_parent`] 校验,机构码不做交叉约束。 / Hanging the company is a branch. The legality of the parent level is verified by [`can_attach_to_parent`], and the institutional code is not cross-constrained.
    pub fn code_consistency_violation(
        _f_institution_code: &str,
        _parent_institution_code: &str,
    ) -> Option<&'static str> {
        None
    }

    /// 非法人盈利属性附属于所属法人:公法人父级恒非盈利(0),私法人父级继承其 p1。 / The profit attribute of the incorporated person is attached to the affiliated legal person: the parent level of the public legal person is always non-profit (0), and the parent level of the private legal person inherits its p1.
    pub fn inherited_p1(parent_institution_code: &str, parent_p1: &str) -> String {
        if code::institution_code_from_str(parent_institution_code)
            .is_some_and(|c| code::is_public_legal_code(&c))
        {
            "0".to_string()
        } else {
            parent_p1.to_string()
        }
    }

    #[cfg(test)]
    mod tests {
        registry_org_scope_tests!(parentage);
    }
}
