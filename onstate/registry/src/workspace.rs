//! 注册局进程入口，负责路由、工作台能力、链上回调和本局审计查询。

#[cfg(test)]
#[macro_use]
#[path = "../tests/workspace.rs"]
mod test_sources;

use axum::{
    http::StatusCode,
    routing::{delete, get, patch, post},
    Json,
};
use nodeon::*;
use nodeon::{authentication, modules, transactions};
use std::sync::Arc;

pub(crate) use citizens::model::*;
pub(crate) use documents::model::*;

#[path = "../address/mod.rs"]
pub(crate) mod address;

pub(crate) mod citizens;

mod appointments;

#[path = "docs.rs"]
pub(crate) mod documents;

#[path = "orgs.rs"]
pub(crate) mod institutions;

pub(crate) mod projection;

pub(crate) fn ensure_registry_admin(
    ctx: &nodeon::authentication::login::AdminAuthContext,
) -> Result<(), axum::response::Response> {
    if onstate::access::has_commissioner_role(ctx) {
        Ok(())
    } else {
        Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "只有注册局专员可以办理该业务",
        ))
    }
}

#[cfg(test)]
mod registry_scope_tests {
    registry_scope_tests!();
}

pub(crate) mod workspace {
    //! 按机构能力生成注册局工作台分区。 / Generate the workbench subdivision of the registry bureau according to the capacity of the institution.

    use nodeon::modules::capability::CapabilitySet;
    use nodeon::workspace::manifest::{action, section};
    use nodeon::workspace::model::{WorkspaceSection, WorkspaceSectionKind};
    mod operations {
        //! 按管理员权限生成注册局办理操作清单。 / Generate the operation list of the registry according to the administrator's authority.

        use nodeon::modules::capability::CapabilitySet;
        use nodeon::workspace::manifest::action;
        use nodeon::workspace::model::WorkspaceActionItem;
        pub(super) fn operations(capabilities: CapabilitySet) -> Vec<WorkspaceActionItem> {
            vec![
                action(
                    "register_citizen".to_string(),
                    "公民登记",
                    capabilities.can_view_citizens && capabilities.can_business_write,
                ),
                action(
                    "register_institution".to_string(),
                    "公权机构登记",
                    capabilities.can_manage_institutions && capabilities.can_register_institutions,
                ),
                action(
                    "register_private".to_string(),
                    "私权机构登记",
                    capabilities.can_view_private && capabilities.can_business_write,
                ),
                action(
                    "register_education".to_string(),
                    "教育机构登记",
                    capabilities.can_view_education && capabilities.can_business_write,
                ),
            ]
        }
    }
    pub(crate) fn registry_sections(capabilities: CapabilitySet) -> Vec<WorkspaceSection> {
        vec![
            section(
                WorkspaceSectionKind::Operations,
                "操作",
                operations::operations(capabilities),
            ),
            section(
                WorkspaceSectionKind::Display,
                "显示",
                vec![action(
                    "view_institution_profile".to_string(),
                    "本机构信息",
                    true,
                )],
            ),
            section(
                WorkspaceSectionKind::Records,
                "记录",
                vec![action(
                    "view_operation_records".to_string(),
                    "操作记录",
                    capabilities.can_manage_institutions,
                )],
            ),
        ]
    }

    pub(crate) mod actions {
        //! 本地安全动作调度；仅调度实际业务与节点解绑，不实现机构管理员动作。 / Local security action scheduling; only dispatch the actual business and node untie, and do not realize the action of the institution administrator.
        use nodeon::authentication::login::AdminAuthContext;
        // 原安全动作业务分支归所属模块，共用哈希和挑战协议仍在平台。 / The original security action business branch belongs to the module, and the shared hash and challenge protocol are still on the platform.
        use crate::institutions::registration::precheck_institution_create_scope;
        use nodeon::authentication::actions::{
            apply_node_binding_unbind_conn, precheck_institution_target_scope_conn,
            preview_node_binding_unbind_conn, preview_security_action, ActionPreview,
        };
        use nodeon::authentication::operation_auth::{parse_action_type, AdminActionType};
        use nodeon::authentication::security_model::AdminActionChallenge;
        pub(crate) fn preview_action_conn(
            conn: &mut impl postgres::GenericClient,
            ctx: &AdminAuthContext,
            action_type: &AdminActionType,
            payload: &serde_json::Value,
        ) -> Result<ActionPreview, String> {
            match action_type {
                AdminActionType::NodeBindingUnbind => preview_node_binding_unbind_conn(conn, action_type),
                AdminActionType::InstitutionCreate => {
                    precheck_institution_create_scope(ctx, payload)?;
                    preview_security_action(action_type, payload)
                }
                AdminActionType::InstitutionCreateAccount
                | AdminActionType::InstitutionDeleteAccount => {
                    precheck_institution_target_scope_conn(conn, &onstate::access::get_visible_scope(ctx), payload)?;
                    preview_security_action(action_type, payload)
                }
                AdminActionType::InstitutionDeleteDocument => {
                    precheck_institution_target_scope_conn(conn, &onstate::access::registry_business_scope(ctx), payload)?;
                    preview_security_action(action_type, payload)
                }
                _ => preview_security_action(action_type, payload),
            }
        }
        pub(crate) fn apply_action_conn(
            conn: &mut impl postgres::GenericClient,
            _ctx: &AdminAuthContext,
            challenge: &AdminActionChallenge,
        ) -> Result<serde_json::Value, String> {
            let action_type = parse_action_type(challenge.action_type.as_str())
                .map_err(|_| "http:bad_request:unknown action_type".to_string())?;
            match action_type {
                AdminActionType::NodeBindingUnbind => apply_node_binding_unbind_conn(conn),
                _ => Err(
                    "http:bad_request:business action cannot be applied by admin governance endpoint"
                        .to_string(),
                ),
            }
        }
    }
}

mod audit_log {
    //! 注册局专员的只读日志，按可见辖区筛选。

    use onpsql::db::SqlConnection;
    use axum::{
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Serialize};

    use nodeon::*;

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
        /// 审计事实保留原始键和值，前端负责显示。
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

    /// 联邦注册局专员 / 市注册局专员 均可访问审计日志(只读)。 / Federal and Municipal Registry Commissioners can access audit logs (read-only).
    pub async fn admin_list_audit_logs(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<AuditLogsQuery>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = crate::ensure_registry_admin(&ctx) {
            return resp;
        }

        let limit = query.limit.unwrap_or(50).clamp(1, 200);
        let action = query.action.unwrap_or_default().trim().to_uppercase();
        let actor = query
            .actor_account_id
            .unwrap_or_default()
            .trim()
            .to_string();
        if !actor.is_empty() && nodeon::crypto::pubkey::normalize_account_id(&actor).is_none() {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "actor_account_id must be lowercase 0x plus 64 hexadecimal characters",
            );
        }
        let target_cid = query.target_cid.unwrap_or_default().trim().to_string();
        let keyword = query.keyword.unwrap_or_default().trim().to_lowercase();
        let scope = onstate::access::get_visible_scope(&ctx);
        let province_codes = scope.provinces.iter()
            .map(|name| nodeon::cid::china::province_code_by_name(name))
            .collect::<Option<Vec<_>>>();
        let Some(province_codes) = province_codes.filter(|codes| scope.nationwide || !codes.is_empty()) else {
            return api_error(StatusCode::FORBIDDEN, 1003, "audit scope unavailable");
        };
        let city_code = match (
            ctx.scope_province_name.as_deref(),
            ctx.scope_city_name.as_deref(),
        ) {
            (Some(province), Some(city)) => nodeon::cid::china::city_code_by_name(province, city),
            _ => None,
        };
        let result = state.db.with_client(move |conn| {
            let limit_i64 = i64::try_from(limit).map_err(|_| "limit too large".to_string())?;
            let rows = conn
                .read_rows(
                    onpsql::db::sql::audit::ADMIN_LIST_AUDIT_LOGS_SELECT,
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
}

mod module {
    //! 声明注册局业务能力、工作台、HTTP路由和提交回调。 / Declare the business capability of the registry, workbench, HTTP routing and submission callback.

    use onpsql::{db::SqlConnection, institution::trade_proof};
    use crate::*;
    use nodeon::modules::model::{ModuleBusiness, ModuleDescription, ModuleRoute};
    #[derive(Default)]
    pub(crate) struct Module;
    use nodeon::modules::capability::{CapabilitySet, EMPTY};
    // 联邦注册局的可见业务能力覆盖市注册局；具体写入由岗位与目标辖区核验。 / The visible business capacity of the Federal Registry covers the municipal registry; the specific entry is verified by the position and target jurisdiction.
    const TIER1_REGISTRY: CapabilitySet = CapabilitySet {
        can_view_citizens: true,
        can_view_institutions: true,
        can_view_private: true,
        can_view_education: true,
        can_manage_institutions: true,
        can_register_institutions: true,
        can_business_write: true,
        view_city_registry: true,
        view_federal_registry: true,
        ..EMPTY
    };

    // Tier2 下级注册局(CREG):录入公民/私权/教育/公权机构 + 看本市市注册局; / Tier2 Sub-Registrary Bureau (CREG): Enter citizens/private rights/educational/public authority institutions + see the city registration bureau;
    // 机构浏览和具体业务写入分别按后端辖区与岗位授权核验。 / Institutional browsing and specific business entry are verified according to the back-end jurisdiction and post authorization respectively.
    const SUBORDINATE_REGISTRY: CapabilitySet = CapabilitySet {
        can_view_citizens: true,
        can_view_institutions: true,
        can_view_private: true,
        can_view_education: true,
        can_manage_institutions: true,
        can_register_institutions: true,
        can_business_write: true,
        view_city_registry: true,
        ..EMPTY
    };

    fn declaration(
        code: &str,
    ) -> Option<(
        CapabilitySet,
        nodeon::workspace::model::WorkspaceKind,
        Vec<nodeon::workspace::model::WorkspaceSection>,
    )> {
        let caps = if nodeon::chain_runtime::is_tier1_registry(code) {
            TIER1_REGISTRY
        } else if nodeon::chain_runtime::is_subordinate_registry(code) {
            SUBORDINATE_REGISTRY
        } else {
            return None;
        };
        Some((
            caps,
            nodeon::workspace::model::WorkspaceKind::Registry,
            crate::workspace::registry_sections(caps),
        ))
    }
    fn purposes() -> Vec<String> {
        vec![
            citizens::occupy::PURPOSE_CITIZEN_OCCUPY.into(),
            citizens::occupy::PURPOSE_CITIZEN_ADMIN_REBIND.into(),
            citizens::occupy::PURPOSE_CITIZEN_REVOKE.into(),
            citizens::occupy::PURPOSE_CITIZEN_IDENTITY_PUSH.into(),
            institutions::registration::PURPOSE.into(),
            institutions::registration::information::PURPOSE_INSTITUTION_NAMES.into(),
            institutions::registration::information::PURPOSE_DETAILS.into(),
            appointments::PURPOSE.into(),
        ]
    }
    fn actions() -> Vec<String> {
        vec!["INSTITUTION_CREATE".into()]
    }

    #[async_trait::async_trait]
    impl ModuleBusiness for Module {
        fn describe(&self) -> ModuleDescription {
            let mut description = modules::describe_module(
                "registry",
                env!("CARGO_PKG_VERSION"),
                "frontend/Workspace.tsx",
                &["RegistryWorkspace", "RegistryView"],
                self.routes(),
                purposes(),
                actions(),
                declaration,
            );
            description.frontend_workspace = Some("RegistryWorkspace".into());
            description
        }
        fn routes(&self) -> Vec<ModuleRoute> {
            vec![
                modules::model::ModuleRoute::new(
                    "institution", "/api/onstate/registry/institutions/{cid_number}/appointments",
                    &["GET"], get(appointments::list),
                ),
                modules::model::ModuleRoute::new(
                    "institution", "/api/onstate/registry/institutions/{cid_number}/appointments/options",
                    &["GET"], get(appointments::options),
                ),
                modules::model::ModuleRoute::new(
                    "institution", "/api/onstate/registry/institutions/{cid_number}/appointments/person",
                    &["GET"], get(appointments::person),
                ),
                modules::model::ModuleRoute::new(
                    "institution", "/api/onstate/registry/institutions/{cid_number}/appointments/sign",
                    &["POST"], post(appointments::sign),
                ),
                modules::model::ModuleRoute::new(
                    "institution", "/api/onstate/registry/institutions/{cid_number}/appointments/{id}",
                    &["GET"], get(appointments::detail),
                ),
                modules::model::ModuleRoute::new(
                    "institution", "/api/onstate/registry/institutions/{cid_number}/appointments/{id}/submit",
                    &["POST"], post(appointments::submit),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/cid/meta",
                    &["GET"],
                    get(crate::address::registration_options::admin_cid_meta),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/cid/china/cities",
                    &["GET"],
                    get(crate::address::registration_options::admin_china_cities),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/cid/china/towns",
                    &["GET"],
                    get(crate::address::registration_options::admin_china_towns),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    &onstate::access::registry_write_routes().institution,
                    &["PATCH"],
                    patch(institutions::registration::information::update_institution),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/{cid_number}/names/prepare",
                    &["POST"],
                    post(institutions::registration::information::prepare_institution_names),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    &onstate::access::registry_write_routes().documents,
                    &["GET", "POST"],
                    get(documents::institution::list_documents)
                        .post(documents::institution::upload_document)
                        .layer(nodeon::upload_body_limit()),
                )
                .body_limit(nodeon::MAX_REQUEST_BYTES),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/{cid_number}/docs/{doc_id}/download",
                    &["GET"],
                    get(documents::institution::download_document),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    &onstate::access::registry_write_routes().document,
                    &["DELETE"],
                    delete(documents::institution::delete_document),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/drill-in-project",
                    &["POST"],
                    post(crate::projection::drill_in_project_city),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/check-cid-full-name",
                    &["GET"],
                    get(crate::institutions::registration::check_registration_name),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/registration/person",
                    &["GET"],
                    get(crate::institutions::registration::registration_person),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/search-parents",
                    &["GET"],
                    get(institutions::registration::information::search_parent_institutions),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    &onstate::access::registry_write_routes().photo,
                    &["POST"],
                    post(institutions::registration::information::upload_legal_representative_photo).layer(
                        axum::extract::DefaultBodyLimit::max(5 * 1024 * 1024 + 64 * 1024),
                    ),
                )
                .body_limit(5 * 1024 * 1024 + 64 * 1024),
                modules::model::ModuleRoute::new(
                    "institution",
                    &onstate::access::registry_write_routes().trade_name_proof,
                    &["POST"],
                    post(documents::institution::upload_trade_name_proof)
                        .layer(axum::extract::DefaultBodyLimit::max(5 * 1024 * 1024 + 64 * 1024)),
                )
                .body_limit(5 * 1024 * 1024 + 64 * 1024),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/create",
                    &["POST"],
                    post(crate::institutions::registration::create_institution),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/private/sole",
                    &["GET", "POST"],
                    get(crate::institutions::private::sole::list)
                        .post(crate::institutions::private::sole::create),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/private/partnership",
                    &["GET", "POST"],
                    get(crate::institutions::private::partnership::list)
                        .post(crate::institutions::private::partnership::create),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/private/company",
                    &["GET", "POST"],
                    get(crate::institutions::private::company::list)
                        .post(crate::institutions::private::company::create),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/private/corporation",
                    &["GET", "POST"],
                    get(crate::institutions::private::corporation::list)
                        .post(crate::institutions::private::corporation::create),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/private/welfare",
                    &["GET", "POST"],
                    get(crate::institutions::private::welfare::list)
                        .post(crate::institutions::private::welfare::create),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/private/association",
                    &["GET", "POST"],
                    get(crate::institutions::private::association::list)
                        .post(crate::institutions::private::association::create),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/list",
                    &["GET"],
                    get(crate::institutions::registration::list_institutions),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/gov",
                    &["GET"],
                    get(crate::institutions::government::handler::list_official_institutions),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/institutions/federal-registry",
                    &["GET"],
                    get(institutions::registration::information::get_federal_registry),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/audit-logs",
                    &["GET"],
                    get(crate::audit_log::admin_list_audit_logs),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens",
                    &["GET", "POST"],
                    get(crate::citizens::handler::admin_list_citizens)
                        .post(crate::citizens::occupy::prepare_citizen_occupy),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/occupy/submit",
                    &["POST"],
                    post(crate::citizens::occupy::submit_citizen_occupy),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/rebind/prepare",
                    &["POST"],
                    post(crate::citizens::occupy::prepare_citizen_rebind),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/rebind/submit",
                    &["POST"],
                    post(crate::citizens::occupy::submit_citizen_rebind),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/binding",
                    &["GET"],
                    get(crate::citizens::chain_identity::finalized_citizen_binding),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/edit",
                    &["POST"],
                    post(crate::citizens::admin_entry::admin_update_citizen),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/onchain/revoke/prepare",
                    &["POST"],
                    post(crate::citizens::occupy::prepare_citizen_revoke),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/legal-representatives",
                    &["GET"],
                    get(crate::citizens::handler::admin_search_legal_representative_citizens),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/documents",
                    &["GET", "POST"],
                    get(crate::documents::handler::list_citizen_documents)
                        .post(crate::documents::handler::upload_citizen_document)
                        .layer(nodeon::upload_body_limit()),
                )
                .body_limit(nodeon::MAX_REQUEST_BYTES),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/documents/{doc_id}/download",
                    &["GET"],
                    get(crate::documents::handler::download_citizen_document),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/documents/{doc_id}",
                    &["DELETE"],
                    delete(crate::documents::handler::delete_citizen_document),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/onchain/prepare",
                    &["POST"],
                    post(crate::citizens::chain_identity::prepare_citizen_onchain_signature),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/registry/citizens/{cid_number}/onchain/complete",
                    &["POST"],
                    post(crate::citizens::chain_identity::complete_citizen_onchain_signature),
                ),
                modules::model::ModuleRoute::new("institution", "/api/onstate/registry/address/items", &["GET"], get(crate::address::handler::list)),
                modules::model::ModuleRoute::new("institution", "/api/onstate/registry/address/sync", &["POST"], post(crate::address::handler::synchronize)),
                modules::model::ModuleRoute::new("institution", "/api/onstate/registry/address/edit", &["POST"], post(crate::address::handler::edit)),
                modules::model::ModuleRoute::new("public", "/api/onstate/registry/address/changes", &["GET"], get(crate::address::handler::changes)),
                modules::model::ModuleRoute::new("public", "/api/onstate/registry/address/snapshot", &["GET"], get(crate::address::handler::city_snapshot)),
                modules::model::ModuleRoute::new("public", "/api/onstate/registry/address/replicas/edit", &["POST"], post(crate::address::handler::peer_edit)),
                modules::model::ModuleRoute::new(
                    "public",
                    "/api/onstate/registry/identity/search",
                    &["GET"],
                    get(crate::citizens::handler::public_identity_search),
                ),
                modules::model::ModuleRoute::new(
                    "app",
                    "/api/onstate/registry/voters/count",
                    &["GET"],
                    get(crate::citizens::chain_joint_vote::app_voters_count),
                ),
                modules::model::ModuleRoute::new(
                    "app",
                    "/api/onstate/registry/vote/eligibility",
                    &["POST"],
                    post(crate::citizens::chain_vote::app_vote_eligibility),
                ),
            ]
        }
        fn spawn_workers(&self, state: &AppState) {
            tokio::spawn(crate::projection::real_name_worker(state.db.clone()));
            tokio::spawn(crate::documents::cleanup_worker(state.db.clone()));
            tokio::spawn(institutions::directory::sync());
            tokio::spawn(documents::institution::trade_name_proof_worker(state.db.clone()));
            tokio::spawn(crate::projection::entity_projection_worker(
                state.db.clone(),
            ));
        }
        fn start_service(&self) {
            crate::address::start_sync();
        }
        fn startup(&self, state: &AppState) -> Result<(), String> {
            match crate::projection::genesis::seed_genesis_citizen_blocking(&state.db) {
                Ok(true) => info!("创世公民(法定代表人)已播种进联邦注册局本地库"),
                Ok(false) => {}
                Err(error) => warn!(error = %error, "创世公民播种跳过"),
            }
            match crate::projection::genesis::backfill_genesis_private_blocking(&state.db) {
                Ok(true) => info!("创世私权机构(基金会)已回填进属主市注册局本地库"),
                Ok(false) => {}
                Err(error) => warn!(error = %error, "创世私权机构回填跳过"),
            }
            Ok(())
        }
        fn audit_catalog(&self) -> Result<(), String> {
            institutions::government::chain_audit::full_audit_blocking()
        }
        async fn recheck_submit(
            &self,
            state: &AppState,
            ctx: &authentication::login::AdminAuthContext,
            session: &transactions::session::ChainSignSession,
        ) -> Result<(), axum::response::Response> {
            if session.purpose == appointments::PURPOSE {
                return appointments::recheck(state, ctx, session).await;
            }
            if session.purpose == institutions::registration::information::PURPOSE_DETAILS {
                return institutions::registration::information::recheck_details_submit(state, ctx, session).await;
            }
            if session.purpose == institutions::registration::information::PURPOSE_INSTITUTION_NAMES {
                return institutions::registration::information::recheck_names_update(state, ctx, session).await;
            }
            if session.purpose == institutions::registration::PURPOSE {
                return institutions::registration::recheck_registration(state, ctx, session).await;
            }
            citizens::authorization::recheck_submit(state, ctx, session).await
        }
        fn validate_submit_context(
            &self,
            session: &transactions::session::ChainSignSession,
        ) -> Result<(), String> {
            citizens::occupy::finalized_binding_expectation(session).map(|_| ())
        }
        async fn safe_to_resubmit(&self, session: &transactions::session::ChainSignSession) -> bool {
            session.purpose != appointments::PURPOSE
                && session.purpose != institutions::registration::information::PURPOSE_DETAILS
                && citizens::occupy::safe_module_resubmit(session).await
        }
        async fn record_submit_failure(
            &self, db: &Db, session: &transactions::session::ChainSignSession, failure: modules::model::SubmitFailure,
        ) -> Result<bool, String> {
            if session.purpose == appointments::PURPOSE {
                return appointments::failure(db, session, failure);
            }
            Ok(false)
        }
        async fn verify_finalized_binding(
            &self,
            session: &transactions::session::ChainSignSession,
            finalized: &nodeon::chain_submit::FinalizedChainSubmit,
        ) -> Result<Option<nodeon::chain_identity::FinalizedCitizenIdentity>, axum::response::Response>
        {
            citizens::occupy::verify_module_finalized_binding(session, finalized).await
        }
        async fn may_check_submission_after_binding_change(
            &self,
            db: &Db,
            session: &transactions::session::ChainSignSession,
        ) -> Result<bool, String> {
            let Some((id, registry, cid)) = registration_proof_context(session) else {
                return Ok(false);
            };
            if db.worker_subject() != Some(registry) {
                return Ok(false);
            }
            db.with_client(|conn| {
                trade_proof::recoverable_trade_proof(conn, id, registry, &session.account_id, cid)
                    .map_err(|error| error.to_string())
            })
        }

        async fn record_finalized_submit_failure(
            &self,
            db: &Db,
            session: &transactions::session::ChainSignSession,
            lease: &transactions::session::SessionLease,
            tx_hash: &str,
        ) -> Result<bool, String> {
            if session.purpose == appointments::PURPOSE {
                return appointments::failure(db, session, modules::model::SubmitFailure::Finalized);
            }
            let Some((id, registry, cid)) = registration_proof_context(session) else {
                return Ok(false);
            };
            if db.worker_subject().is_some_and(|subject| subject != registry) {
                return Ok(false);
            }
            db.with_client(|conn| {
                let mut tx = conn.begin().map_err(|error| error.to_string())?;
                lease.verify_conn(&mut tx)?;
                if !trade_proof::recoverable_trade_proof(&mut tx, id, registry, &session.account_id, cid)
                    .map_err(|error| error.to_string())?
                {
                    return Ok(false);
                }
                let completed = trade_proof::finish_failed_trade_registration(
                    &mut tx, &session.request_id, id, tx_hash,
                ).map_err(|error| error.to_string())?;
                tx.commit().map_err(|error| error.to_string())?;
                Ok(completed)
            })
        }

        async fn commit_projection(
            &self,
            db: &Db,
            session: &transactions::session::ChainSignSession,
            lease: &transactions::session::SessionLease,
            finalized: &nodeon::chain_submit::FinalizedChainSubmit,
            snapshot: Option<&nodeon::chain_identity::FinalizedCitizenIdentity>,
        ) -> Result<Option<serde_json::Value>, axum::response::Response> {
            if session.purpose == appointments::PURPOSE {
                return appointments::complete(db, session, lease, finalized);
            }
            if session.purpose == institutions::registration::information::PURPOSE_DETAILS {
                return institutions::registration::information::commit_details(db, session, lease, finalized).await;
            }
            if session.purpose == institutions::registration::PURPOSE {
                return institutions::registration::commit_registration(db, session, lease, finalized).await;
            }
            if session.purpose == institutions::registration::information::PURPOSE_INSTITUTION_NAMES {
                return transactions::handler::commit_projection(db, session, lease, &finalized.tx_hash, |_| Ok(None))
                    .map_err(|error| {
                        tracing::error!(%error, "finalized business projection retained for recovery");
                        api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "链上交易已完成，本地投影尚未完成，会话已保留")
                    });
            }
            citizens::admin_entry::commit_module_projection(db, session, lease, finalized, snapshot)
                .await
        }
        fn preview_admin(
            &self,
            conn: &mut postgres::Client,
            ctx: &authentication::login::AdminAuthContext,
            action: &authentication::operation_auth::AdminActionType,
            payload: &serde_json::Value,
        ) -> Result<authentication::actions::ActionPreview, String> {
            workspace::actions::preview_action_conn(conn, ctx, action, payload)
        }
        fn preview_admin_transaction(
            &self,
            conn: &mut postgres::Transaction<'_>,
            ctx: &authentication::login::AdminAuthContext,
            action: &authentication::operation_auth::AdminActionType,
            payload: &serde_json::Value,
        ) -> Result<authentication::actions::ActionPreview, String> {
            workspace::actions::preview_action_conn(conn, ctx, action, payload)
        }
        fn apply_admin_transaction(
            &self,
            conn: &mut postgres::Transaction<'_>,
            ctx: &authentication::login::AdminAuthContext,
            challenge: &authentication::security_model::AdminActionChallenge,
        ) -> Result<serde_json::Value, String> {
            workspace::actions::apply_action_conn(conn, ctx, challenge)
        }
    }

    fn registration_proof_context(
        session: &transactions::session::ChainSignSession,
    ) -> Option<(&str, &str, &str)> {
        if session.purpose != institutions::registration::PURPOSE {
            return None;
        }
        Some((
            session.context["trade_proof_id"].as_str()?,
            session.context["origin_institution_cid"].as_str()?,
            session.context["cid_number"].as_str()?,
        ))
    }

    #[cfg(test)]
    mod tests {
        registry_workspace_tests!(module);
    }
}
fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onstate::serve_modules(local_module(), Vec::new);
}

// 注册局专属数据库操作只由本包扩展trait提供。 / The exclusive database operation of the registry is only provided by this package extension trait.

use tracing::{info, warn};
