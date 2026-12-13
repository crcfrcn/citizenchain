//! 启动独立注册局服务并连接平台公共接口。 / Start the independent registry service and connect to the platform public interface.

#[cfg(test)]
#[macro_use]
#[path = "tests/workspace.rs"]
mod test_sources;

use axum::{
    http::StatusCode,
    routing::{delete, get, post},
    Json,
};
use chrono::DateTime;
use onchina::*;
use onchina::{authentication, authorization, modules, transactions};
use std::sync::Arc;

pub(crate) use citizens::model::*;
pub(crate) use documents::model::*;

pub(crate) mod address;

pub(crate) mod citizens;

#[path = "docs.rs"]
pub(crate) mod documents;

#[path = "orgs.rs"]
pub(crate) mod institutions;

pub(crate) mod projection;

pub(crate) mod workspace {
    //! 按机构能力生成注册局工作台分区。 / Generate the workbench subdivision of the registry bureau according to the capacity of the institution.

    use onchina::modules::capability::CapabilitySet;
    use onchina::workspace::manifest::{action, section};
    use onchina::workspace::model::{WorkspaceSection, WorkspaceSectionKind};
    mod operations {
        //! 按管理员权限生成注册局办理操作清单。 / Generate the operation list of the registry according to the administrator's authority.

        use onchina::modules::capability::CapabilitySet;
        use onchina::workspace::manifest::action;
        use onchina::workspace::model::WorkspaceActionItem;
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
        use onchina::authentication::login::AdminAuthContext;
        // 原安全动作业务分支归所属模块，共用哈希和挑战协议仍在平台。 / The original security action business branch belongs to the module, and the shared hash and challenge protocol are still on the platform.
        use crate::institutions::registration::precheck_institution_create_scope;
        use onchina::authentication::actions::{
            apply_node_binding_unbind_conn, precheck_institution_target_scope_conn,
            preview_node_binding_unbind_conn, preview_security_action, ActionPreview,
        };
        use onchina::authentication::operation_auth::{parse_action_type, AdminActionType};
        use onchina::authentication::security_model::AdminActionChallenge;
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
                | AdminActionType::InstitutionDeleteAccount
                | AdminActionType::InstitutionDeleteDocument => {
                    precheck_institution_target_scope_conn(conn, ctx, payload)?;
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

mod module {
    //! 声明注册局业务能力、工作台、HTTP路由和提交回调。 / Declare the business capability of the registry, workbench, HTTP routing and submission callback.

    use crate::*;
    use onchina::modules::model::{ModuleBusiness, ModuleDescription, ModuleRoute};
    #[derive(Default)]
    pub(crate) struct Module;
    use onchina::modules::capability::{CapabilitySet, EMPTY};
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
        view_federal_registry: true,
        ..EMPTY
    };

    fn declaration(
        code: &str,
    ) -> Option<(
        CapabilitySet,
        onchina::workspace::model::WorkspaceKind,
        Vec<onchina::workspace::model::WorkspaceSection>,
    )> {
        let caps = if onchina::chain_runtime::is_tier1_registry(code) {
            TIER1_REGISTRY
        } else if onchina::chain_runtime::is_subordinate_registry(code) {
            SUBORDINATE_REGISTRY
        } else {
            return None;
        };
        Some((
            caps,
            onchina::workspace::model::WorkspaceKind::Registry,
            crate::workspace::registry_sections(caps),
        ))
    }
    fn purposes() -> Vec<String> {
        vec![
            citizens::occupy::PURPOSE_CITIZEN_OCCUPY.into(),
            citizens::occupy::PURPOSE_CITIZEN_ADMIN_REBIND.into(),
            citizens::occupy::PURPOSE_CITIZEN_REVOKE.into(),
            citizens::occupy::PURPOSE_CITIZEN_IDENTITY_PUSH.into(),
            institutions::roles::PURPOSE_INSTITUTION_REGISTER_ROLES.into(),
            institutions::registration::PURPOSE.into(),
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
                    "admin",
                    "/api/admin/registry/drill-in-project",
                    &["POST"],
                    post(crate::projection::drill_in_project_city),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/institution/roles/register/prepare",
                    &["POST"],
                    post(crate::institutions::roles::prepare_register_institution_roles),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/institutions/check-cid-full-name",
                    &["GET"],
                    get(crate::institutions::registration::check_registration_name),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/institutions/registration/person",
                    &["GET"],
                    get(crate::institutions::registration::registration_person),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/institutions/search-parents",
                    &["GET"],
                    get(onchina::institutions::search_parent_institutions),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/institutions/legal-representative/photo",
                    &["POST"],
                    post(onchina::institutions::upload_legal_representative_photo).layer(
                        axum::extract::DefaultBodyLimit::max(5 * 1024 * 1024 + 64 * 1024),
                    ),
                )
                .body_limit(5 * 1024 * 1024 + 64 * 1024),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/institutions/create",
                    &["POST"],
                    post(crate::institutions::registration::create_institution),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/private/sole",
                    &["GET", "POST"],
                    get(crate::institutions::private::sole::list)
                        .post(crate::institutions::private::sole::create),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/private/partnership",
                    &["GET", "POST"],
                    get(crate::institutions::private::partnership::list)
                        .post(crate::institutions::private::partnership::create),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/private/company",
                    &["GET", "POST"],
                    get(crate::institutions::private::company::list)
                        .post(crate::institutions::private::company::create),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/private/corporation",
                    &["GET", "POST"],
                    get(crate::institutions::private::corporation::list)
                        .post(crate::institutions::private::corporation::create),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/private/welfare",
                    &["GET", "POST"],
                    get(crate::institutions::private::welfare::list)
                        .post(crate::institutions::private::welfare::create),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/private/association",
                    &["GET", "POST"],
                    get(crate::institutions::private::association::list)
                        .post(crate::institutions::private::association::create),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/institutions/list",
                    &["GET"],
                    get(crate::institutions::registration::list_institutions),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/institutions/gov",
                    &["GET"],
                    get(crate::institutions::government::handler::list_official_institutions),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/institutions/federal-registry",
                    &["GET"],
                    get(onchina::institutions::get_federal_registry),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/audit-logs",
                    &["GET"],
                    get(onchina::audit::admin_list_audit_logs),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens",
                    &["GET", "POST"],
                    get(crate::citizens::handler::admin_list_citizens)
                        .post(crate::citizens::occupy::prepare_citizen_occupy),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/occupy/submit",
                    &["POST"],
                    post(crate::citizens::occupy::submit_citizen_occupy),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/rebind/prepare",
                    &["POST"],
                    post(crate::citizens::occupy::prepare_citizen_rebind),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/rebind/submit",
                    &["POST"],
                    post(crate::citizens::occupy::submit_citizen_rebind),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/binding",
                    &["GET"],
                    get(crate::citizens::chain_identity::finalized_citizen_binding),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/real-name/draft",
                    &["POST"],
                    post(crate::citizens::admin_entry::admin_start_real_name),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/edit",
                    &["POST"],
                    post(crate::citizens::admin_entry::admin_update_citizen),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/onchain/revoke/prepare",
                    &["POST"],
                    post(crate::citizens::occupy::prepare_citizen_revoke),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/legal-representatives",
                    &["GET"],
                    get(crate::citizens::handler::admin_search_legal_representative_citizens),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/documents",
                    &["GET", "POST"],
                    get(crate::documents::handler::list_citizen_documents)
                        .post(crate::documents::handler::upload_citizen_document)
                        .layer(onchina::documents::upload_body_limit()),
                )
                .body_limit(onchina::documents::MAX_REQUEST_BYTES),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/documents/{doc_id}/download",
                    &["GET"],
                    get(crate::documents::handler::download_citizen_document),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/documents/{doc_id}",
                    &["DELETE"],
                    delete(crate::documents::handler::delete_citizen_document),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/onchain/prepare",
                    &["POST"],
                    post(crate::citizens::chain_identity::prepare_citizen_onchain_signature),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/citizens/{cid_number}/onchain/complete",
                    &["POST"],
                    post(crate::citizens::chain_identity::complete_citizen_onchain_signature),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/address/names",
                    &["GET"],
                    get(crate::address::handler::list_address_names),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/address/items",
                    &["GET"],
                    get(crate::address::handler::list_addresses),
                ),
                modules::model::ModuleRoute::new(
                    "admin",
                    "/api/admin/address/chain-call",
                    &["POST"],
                    post(crate::address::handler::prepare_chain_call),
                ),
                modules::model::ModuleRoute::new(
                    "public",
                    "/api/public/identity/search",
                    &["GET"],
                    get(crate::citizens::handler::public_identity_search),
                ),
                modules::model::ModuleRoute::new(
                    "app",
                    "/api/app/voters/count",
                    &["GET"],
                    get(crate::citizens::chain_joint_vote::app_voters_count),
                ),
                modules::model::ModuleRoute::new(
                    "app",
                    "/api/app/vote/eligibility",
                    &["POST"],
                    post(crate::citizens::chain_vote::app_vote_eligibility),
                ),
            ]
        }
        fn spawn_workers(&self, state: &AppState) {
            tokio::spawn(crate::projection::real_name_worker(state.db.clone()));
            tokio::spawn(institutions::directory::sync());
            tokio::spawn(crate::projection::entity_projection_worker(
                state.db.clone(),
            ));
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
            authorization::rules::ensure_registry_admin(ctx)?;
            if session.purpose == crate::institutions::roles::PURPOSE_INSTITUTION_REGISTER_ROLES {
                return crate::institutions::roles::recheck_registration(state, ctx, session).await;
            }
            if session.purpose == institutions::registration::PURPOSE {
                return authentication::login::registry_commissioner_context(
                    state, ctx, ctx.role().map(|role| role.code.as_str()),
                ).await.map(|_| ());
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
            citizens::occupy::safe_module_resubmit(session).await
        }
        async fn verify_finalized_binding(
            &self,
            session: &transactions::session::ChainSignSession,
            finalized: &onchina::chain_submit::FinalizedChainSubmit,
        ) -> Result<Option<onchina::chain_identity::FinalizedCitizenIdentity>, axum::response::Response>
        {
            citizens::occupy::verify_module_finalized_binding(session, finalized).await
        }
        async fn commit_projection(
            &self,
            db: &Db,
            session: &transactions::session::ChainSignSession,
            lease: &transactions::session::SessionLease,
            finalized: &onchina::chain_submit::FinalizedChainSubmit,
            snapshot: Option<&onchina::chain_identity::FinalizedCitizenIdentity>,
        ) -> Result<Option<serde_json::Value>, axum::response::Response> {
            if session.purpose == institutions::registration::PURPOSE {
                return institutions::registration::commit_registration(db, session, lease, finalized).await;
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

    #[cfg(test)]
    mod tests {
        registry_workspace_tests!(module);
    }
}
fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onchina::run_backend(local_module());
}

// 注册局专属数据库操作只由本包扩展trait提供。 / The exclusive database operation of the registry is only provided by this package extension trait.

use tracing::{info, warn};
