//! 定义业务模块装载、工作台清单和公开回调数据模型。 / Define business module loading, workbench inventory and public callback data model.

use serde::{Deserialize, Serialize};

/// 当前机构使用的工作台类型。 / The type of workbench currently used by the institution.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKind {
    Registry,
    Private,
    Judicial,
    Legislation,
    Public,
    Unincorporated,
}

/// 当前准确机构实例可挂载的专属业务模块。 / The exclusive business module that can be mounted in the current accurate institutional instance.
///
/// 类型能力只能决定工作台大类；公民链基金会等唯一机构必须按 CID 实例授权。 / Type capability can only determine the category of the workbench; the only institution such as the CitizenChain Foundation must be authorized according to the CID instance.
pub type WorkspaceModule = String;

/// 工作台顶层分区。 / The top floor of the workbench is partitioned.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceSectionKind {
    Operations,
    Display,
    Records,
}

/// 工作台可见动作或页面入口。 / The workbench can see the action or the page entrance.
pub(crate) type WorkspaceAction = String;

/// 单个工作台入口。`enabled=false` 表示链上/后端能力尚未开放。 / The entrance of a single workbench. `enabled=false` means that the on-chain/back-end capability has not been opened yet.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorkspaceActionItem {
    pub action: WorkspaceAction,
    pub title: String,
    pub enabled: bool,
}

/// 工作台分区及其入口清单。 / Workbench subdivision and its entrance list.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorkspaceSection {
    pub workspace_section: WorkspaceSectionKind,
    pub workspace_section_title: String,
    pub workspace_actions: Vec<WorkspaceActionItem>,
}

/// 当前登录机构的工作台清单。 / The list of workbenchs currently registered institutions.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InstitutionWorkspace {
    pub workspace_kind: WorkspaceKind,
    pub workspace_title: String,
    pub workspace_sections: Vec<WorkspaceSection>,
    pub workspace_modules: Vec<WorkspaceModule>,
}

/// 软件装载接口版本，只约束宿主与模块，不涉及链上Runtime版本。 / The software loads the interface version, which only constrains the host and module, and does not involve the on-chain Runtime version.
// 公信证书共享替代旧私有CA；拒绝旧模块启动后覆盖当前证书。 / Public trust certificate sharing replaces the old private CA; rejects the old module to overwrite the current certificate after starting.
pub(crate) const MODULE_INTERFACE_VERSION: u32 = 2;
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct RouteDescription {
    pub group: String,
    pub path: String,
    pub methods: Vec<String>,
    pub body_limit: usize,
}
pub struct ModuleRoute {
    pub description: RouteDescription,
    pub handler: axum::routing::MethodRouter<crate::AppState>,
}
impl ModuleRoute {
    pub fn new(
        group: &str,
        path: &str,
        methods: &[&str],
        handler: axum::routing::MethodRouter<crate::AppState>,
    ) -> Self {
        Self {
            description: RouteDescription {
                group: group.into(),
                path: path.into(),
                methods: methods.iter().map(|v| (*v).into()).collect(),
                body_limit: 2 * 1024 * 1024,
            },
            handler,
        }
    }
    pub fn body_limit(mut self, bytes: usize) -> Self {
        self.description.body_limit = bytes;
        self
    }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorkspaceDeclaration {
    pub kind: WorkspaceKind,
    pub sections: Vec<WorkspaceSection>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModuleDescription {
    pub id: String,
    pub version: String,
    pub interface_version: u32,
    pub frontend_source: String,
    pub frontend_exports: Vec<String>,
    pub frontend_workspace: Option<String>,
    pub instance_workspace: bool,
    pub routes: Vec<RouteDescription>,
    pub purposes: Vec<String>,
    pub actions: Vec<String>,
    pub capabilities: std::collections::BTreeMap<String, super::capability::CapabilitySet>,
    pub workspaces: std::collections::BTreeMap<String, WorkspaceDeclaration>,
}

/// 每个二进制只提供自己的业务实现；共用流程在公开回调处交接。 / Each binary only provides its own business implementation; the shared process is handed over at the public callback.
#[async_trait::async_trait]
pub trait ModuleBusiness: Send + Sync {
    fn describe(&self) -> ModuleDescription;
    fn routes(&self) -> Vec<ModuleRoute>;
    fn audit_catalog(&self) -> Result<(), String> {
        Err("module does not own catalog audit".into())
    }
    fn spawn_workers(&self, _state: &crate::AppState) {}
    fn startup(&self, _state: &crate::AppState) -> Result<(), String> {
        Ok(())
    }
    async fn workspace_modules(&self, _cid: &str) -> Vec<String> {
        Vec::new()
    }
    async fn recheck_submit(
        &self,
        _state: &crate::AppState,
        _ctx: &crate::authentication::login::AdminAuthContext,
        _session: &crate::transactions::session::ChainSignSession,
    ) -> Result<(), axum::response::Response> {
        Ok(())
    }
    fn validate_submit_context(
        &self,
        _session: &crate::transactions::session::ChainSignSession,
    ) -> Result<(), String> {
        Ok(())
    }
    async fn safe_to_resubmit(
        &self,
        _session: &crate::transactions::session::ChainSignSession,
    ) -> bool {
        true
    }
    async fn verify_finalized_binding(
        &self,
        _session: &crate::transactions::session::ChainSignSession,
        _finalized: &crate::chain_submit::FinalizedChainSubmit,
    ) -> Result<Option<crate::chain_identity::FinalizedCitizenIdentity>, axum::response::Response>
    {
        Ok(None)
    }
    async fn commit_projection(
        &self,
        db: &crate::Db,
        session: &crate::transactions::session::ChainSignSession,
        lease: &crate::transactions::session::SessionLease,
        finalized: &crate::chain_submit::FinalizedChainSubmit,
        _snapshot: Option<&crate::chain_identity::FinalizedCitizenIdentity>,
    ) -> Result<Option<serde_json::Value>, axum::response::Response> {
        crate::transactions::handler::commit_projection(
            db,
            session,
            lease,
            &finalized.tx_hash,
            |_| Ok(None),
        )
        .map_err(|error| {
            tracing::error!(error = %error, "finalized business projection retained for recovery");
            crate::api_error(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "链上交易已完成，本地投影尚未完成，会话已保留",
            )
        })
    }
    fn authorize_action(
        &self,
        _ctx: &crate::authentication::login::AdminAuthContext,
        action: &crate::authentication::operation_auth::AdminActionType,
    ) -> Result<(), axum::response::Response> {
        if matches!(
            action,
            crate::authentication::operation_auth::AdminActionType::Module(_)
        ) {
            return Err(crate::api_error(
                axum::http::StatusCode::FORBIDDEN,
                1003,
                "module action authorization missing",
            ));
        }
        Ok(())
    }
    fn preview_admin(
        &self,
        conn: &mut postgres::Client,
        ctx: &crate::authentication::login::AdminAuthContext,
        action: &crate::authentication::operation_auth::AdminActionType,
        payload: &serde_json::Value,
    ) -> Result<crate::authentication::actions::ActionPreview, String> {
        crate::authentication::actions::preview_action_conn(conn, ctx, action, payload)
    }
    fn preview_admin_transaction(
        &self,
        conn: &mut postgres::Transaction<'_>,
        ctx: &crate::authentication::login::AdminAuthContext,
        action: &crate::authentication::operation_auth::AdminActionType,
        payload: &serde_json::Value,
    ) -> Result<crate::authentication::actions::ActionPreview, String> {
        crate::authentication::actions::preview_action_conn(conn, ctx, action, payload)
    }
    fn apply_admin_transaction(
        &self,
        _conn: &mut postgres::Transaction<'_>,
        _ctx: &crate::authentication::login::AdminAuthContext,
        _challenge: &crate::authentication::security_model::AdminActionChallenge,
    ) -> Result<serde_json::Value, String> {
        Err(
            "http:bad_request:business action cannot be applied by admin governance endpoint"
                .into(),
        )
    }
}
