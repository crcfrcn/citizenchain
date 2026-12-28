//! 模块说明由实际入口提供，平台只装载、转发和管理进程。 / The module description is provided by the actual entrance, and the platform only loads, forwards and manages the process.

#[cfg(test)]
include!("../tests/modules.rs");
pub use crate::workspace::capability;
pub mod model {
    //! Module routing, declaration, and extension contract.

    use serde::{Deserialize, Serialize};

    pub use crate::workspace::{InstitutionWorkspace, WorkspaceActionItem, WorkspaceKind, WorkspaceModule, WorkspaceSection, WorkspaceSectionKind};
    pub(crate) use crate::workspace::WorkspaceAction;

    /// 软件装载接口版本，只约束宿主与模块，不涉及链上Runtime版本。 / The software loads the interface version, which only constrains the host and module, and does not involve the on-chain Runtime version.
    // 公信证书共享替代旧私有CA；拒绝旧模块启动后覆盖当前证书。 / Public trust certificate sharing replaces the old private CA; rejects the old module to overwrite the current certificate after starting.
    pub const MODULE_INTERFACE_VERSION: u32 = 3;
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
    /// 模块可以为自己的签名用途保留终态，并为历史单票声明精确入口。
    #[derive(Debug, Clone, Default, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    pub struct SigningDeclaration {
        #[serde(default)]
        pub receipt_purposes: Vec<String>,
        #[serde(default)]
        pub historical_ballot: Option<HistoricalBallotDeclaration>,
    }

    #[derive(Debug, Clone, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    pub struct HistoricalBallotDeclaration {
        pub purpose: String,
        pub routes: Vec<HistoricalBallotRoute>,
    }

    #[derive(Debug, Clone, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    pub struct HistoricalBallotRoute {
        pub method: String,
        pub path: String,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub signing: Option<SigningDeclaration>,
        pub actions: Vec<String>,
        pub capabilities: std::collections::BTreeMap<String, super::capability::CapabilitySet>,
        pub workspaces: std::collections::BTreeMap<String, WorkspaceDeclaration>,
    }

    /// 每个二进制只提供自己的业务实现；共用流程在公开回调处交接。 / Each binary only provides its own business implementation; the shared process is handed over at the public callback.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SubmitFailure {
        PoolRejected,
        Finalized,
    }

    #[async_trait::async_trait]
    pub trait ModuleBusiness: Send + Sync {
        fn describe(&self) -> ModuleDescription;
        fn routes(&self) -> Vec<ModuleRoute>;
        fn audit_catalog(&self) -> Result<(), String> {
            Err("module does not own catalog audit".into())
        }
        /// 模块进程只启动一次的任务，不持有主体数据库连接。
        fn start_service(&self) {}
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
        /// 返回 true 表示业务已保存确定失败，可结束该签名会话。
        async fn record_submit_failure(
            &self,
            _db: &crate::Db,
            _session: &crate::transactions::session::ChainSignSession,
            _failure: SubmitFailure,
        ) -> Result<bool, String> {
            Ok(false)
        }
        /// 仅允许在固定主体库核对原提交的终局结果。
        async fn may_check_submission_after_binding_change(
            &self,
            _db: &crate::Db,
            _session: &crate::transactions::session::ChainSignSession,
        ) -> Result<bool, String> {
            Ok(false)
        }
        async fn record_finalized_submit_failure(
            &self,
            db: &crate::Db,
            session: &crate::transactions::session::ChainSignSession,
            _lease: &crate::transactions::session::SessionLease,
            _tx_hash: &str,
        ) -> Result<bool, String> {
            self.record_submit_failure(db, session, SubmitFailure::Finalized).await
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
            crate::authentication::actions::preview_action_conn(conn, &crate::authorization::rules::VisibleScope::own(&ctx.institution_cid_number), action, payload)
        }
        fn preview_admin_transaction(
            &self,
            conn: &mut postgres::Transaction<'_>,
            ctx: &crate::authentication::login::AdminAuthContext,
            action: &crate::authentication::operation_auth::AdminActionType,
            payload: &serde_json::Value,
        ) -> Result<crate::authentication::actions::ActionPreview, String> {
            crate::authentication::actions::preview_action_conn(conn, &crate::authorization::rules::VisibleScope::own(&ctx.institution_cid_number), action, payload)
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
}
use crate::{api_error, AppState};
use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use model::{
    ModuleBusiness, ModuleDescription, ModuleRoute, RouteDescription, WorkspaceDeclaration,
    WorkspaceKind, WorkspaceSection,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Child,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// 版本及业务声明来自模块入口；不按模块名硬编码业务分支。 / Versions and business statements come from the module entrance; business branches are not hard-coded according to the module name.
pub fn describe_module(
    id: &str,
    version: &str,
    frontend_source: &str,
    exports: &[&str],
    routes: Vec<ModuleRoute>,
    purposes: Vec<String>,
    actions: Vec<String>,
    declaration: fn(
        &str,
    ) -> Option<(
        capability::CapabilitySet,
        WorkspaceKind,
        Vec<WorkspaceSection>,
    )>,
) -> ModuleDescription {
    let mut capabilities = BTreeMap::new();
    let mut workspaces = BTreeMap::new();
    for info in genesis::cid::code::INSTITUTION_CODE_INFOS {
        let code = info.institution_code_text;
        if let Some((caps, kind, sections)) = declaration(code) {
            capabilities.insert(code.into(), caps);
            workspaces.insert(code.into(), WorkspaceDeclaration { kind, sections });
        }
    }
    // The build stamps only versions proven to belong to its modules.
    let version = option_env!("CITIZENCHAIN_MODULE_VERSION_MAP")
        .and_then(|map| serde_json::from_str::<std::collections::BTreeMap<String, String>>(map).ok())
        .and_then(|versions| versions.get(id).cloned())
        .unwrap_or_else(|| version.to_owned());
    ModuleDescription {
        id: id.into(),
        version,
        interface_version: model::MODULE_INTERFACE_VERSION,
        frontend_source: frontend_source.into(),
        frontend_exports: exports.iter().map(|v| (*v).into()).collect(),
        frontend_workspace: None,
        instance_workspace: false,
        routes: routes.into_iter().map(|v| v.description).collect(),
        purposes,
        signing: None,
        actions,
        capabilities,
        workspaces,
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleAsset {
    pub id: String,
    pub version: String,
    pub interface_version: u32,
    pub script: String,
    pub stylesheet: String,
    pub exports: Vec<String>,
    pub institution_codes: Vec<String>,
    pub workspace: Option<String>,
}
// 启动中或异步任务取消时仍持有进程所有权，不能让尚未登记的模块成为孤儿。 / The ownership of the process is still held when the startup or the asynchronous task is canceled, and the unregistered modules cannot be orphaned.
pub struct ModuleProcess(pub Child);
impl std::ops::Deref for ModuleProcess {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}
impl std::ops::DerefMut for ModuleProcess {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}
impl Drop for ModuleProcess {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            if self.0.kill().is_ok() {
                let _ = self.0.wait();
            }
        }
    }
}
#[derive(Clone)]
pub struct Frontend {
    pub directory: PathBuf,
    pub script_hash: String,
    pub stylesheet_hash: String,
}

pub fn module_asset(
    description: &ModuleDescription,
    script_revision: &str,
    stylesheet_revision: &str,
) -> ModuleAsset {
    ModuleAsset {
        script: format!("/modules/{}/module.js?v={script_revision}", description.id),
        stylesheet: format!(
            "/modules/{}/module.css?v={stylesheet_revision}",
            description.id
        ),
        institution_codes: description.workspaces.keys().cloned().collect(),
        workspace: description.frontend_workspace.clone(),
        id: description.id.clone(),
        version: description.version.clone(),
        interface_version: description.interface_version,
        exports: description.frontend_exports.clone(),
    }
}

const MODULE_CONCURRENCY: usize = 4;
const WORKSPACE_TIMEOUT: Duration = Duration::from_secs(5);
pub struct RemoteModule {
    pub description: ModuleDescription,
    pub client: reqwest::Client,
    pub endpoint: String,
    pub frontend: Frontend,
    pub child: Mutex<ModuleProcess>,
}
impl RemoteModule {
    fn available(&self) -> bool {
        self.child
            .lock()
            .ok()
            .is_some_and(|mut child| matches!(child.try_wait(), Ok(None)))
    }
}
pub type AdminPolicyFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;
type AdminContext = crate::authentication::login::AdminAuthContext;
type AdminPolicyResult = Result<AdminContext, axum::response::Response>;

/// 产品提供模块相关的请求授权及会话资料，公共认证层只负责调用。
pub struct AdminPolicy {
    pub specialized_roles: Option<&'static crate::institutions::SpecializedRolePolicy>,
    pub appointment_policy: fn(&[u8], &[u8]) -> Option<&'static crate::institutions::AppointmentPolicy>,
    pub allows_application_route: fn(crate::ApplicationAudience, &str, &str) -> bool,
    pub external_configuration: Option<&'static crate::institutions::ExternalConfiguration>,
    pub can_review_external_governance: fn(&AdminContext, &crate::institutions::Institution) -> bool,
    pub can_update_registered_names: fn(&AdminContext, &crate::institutions::Institution) -> bool,
    pub visible_scope: fn(&AdminContext) -> crate::authorization::rules::VisibleScope,
    pub authorize_registrar: fn(&AdminContext) -> Result<(), axum::response::Response>,
    pub authorize_request: for<'a> fn(&'a AppState, AdminContext, &'a Method, &'a str) -> AdminPolicyFuture<'a, AdminPolicyResult>,
    pub profile_roles: for<'a> fn(&'a AppState, &'a AdminContext) -> AdminPolicyFuture<'a, Vec<crate::authentication::login::AdminRole>>,
}

/// 一次启动对应一个目录；故障或缺失模块不会删除其会话及业务数据。 / One startup corresponds to a directory; faulty or missing modules will not delete their sessions and business data.
pub struct ModuleCatalog {
    admin_policy: Option<AdminPolicy>,
    pub local: Option<Arc<dyn ModuleBusiness>>,
    remotes: Mutex<Vec<Arc<RemoteModule>>>,
    installed: std::sync::OnceLock<BTreeMap<String, ModuleDescription>>,
    local_description: Option<ModuleDescription>,
}
impl ModuleCatalog {
    pub fn new(local: Option<Arc<dyn ModuleBusiness>>) -> Self {
        let local_description = local.as_ref().map(|module| module.describe());
        Self {
            admin_policy: None,
            local,
            local_description,
            remotes: Mutex::new(Vec::new()),
            installed: std::sync::OnceLock::new(),
        }
    }
    pub fn with_admin_policy(mut self, policy: AdminPolicy) -> Self {
        self.admin_policy = Some(policy);
        self
    }

    pub(crate) fn allows_application_route(&self, audience: crate::ApplicationAudience, method: &str, path: &str) -> bool {
        self.admin_policy.as_ref().is_some_and(|policy| (policy.allows_application_route)(audience, method, path))
    }

    pub fn specialized_roles(&self) -> Option<&'static crate::institutions::SpecializedRolePolicy> {
        self.admin_policy.as_ref()?.specialized_roles
    }

    pub(crate) fn appointment_policy(&self, actor: &[u8], target: &[u8]) -> Option<&'static crate::institutions::AppointmentPolicy> {
        (self.admin_policy.as_ref()?.appointment_policy)(actor, target)
    }

    pub(crate) fn external_configuration(&self) -> Option<&'static crate::institutions::ExternalConfiguration> {
        self.admin_policy.as_ref()?.external_configuration
    }

    pub(crate) fn can_review_external_governance(&self, context: &AdminContext, institution: &crate::institutions::Institution) -> bool {
        self.admin_policy.as_ref().is_some_and(|policy| (policy.can_review_external_governance)(context, institution))
    }

    pub(crate) fn can_update_registered_names(&self, context: &AdminContext, institution: &crate::institutions::Institution) -> bool {
        self.admin_policy.as_ref().is_some_and(|policy| (policy.can_update_registered_names)(context, institution))
    }

    pub fn visible_scope(&self, context: &AdminContext) -> crate::authorization::rules::VisibleScope {
        match &self.admin_policy {
            Some(policy) => (policy.visible_scope)(context),
            None => crate::authorization::rules::VisibleScope::own(&context.institution_cid_number),
        }
    }

    pub(crate) fn authorize_registrar(&self, context: &AdminContext) -> Result<(), axum::response::Response> {
        match &self.admin_policy {
            Some(policy) => (policy.authorize_registrar)(context),
            None => Err(crate::api_error(axum::http::StatusCode::FORBIDDEN, 1003, "当前人员没有有效的注册局业务任职")),
        }
    }

    pub(crate) async fn authorize_admin_request(
        &self, state: &AppState, context: AdminContext, method: &Method, path: &str,
    ) -> AdminPolicyResult {
        match &self.admin_policy {
            Some(policy) => (policy.authorize_request)(state, context, method, path).await,
            None => Ok(context),
        }
    }

    pub(crate) async fn admin_profile_roles(
        &self, state: &AppState, context: &AdminContext,
    ) -> Vec<crate::authentication::login::AdminRole> {
        match &self.admin_policy {
            Some(policy) => (policy.profile_roles)(state, context).await,
            None => Vec::new(),
        }
    }

    fn descriptions(&self) -> Vec<ModuleDescription> {
        if let Some(description) = &self.local_description {
            return vec![description.clone()];
        }
        self.remotes
            .lock()
            .map(|remotes| {
                remotes
                    .iter()
                    .filter(|m| m.available())
                    .map(|m| m.description.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn capabilities(&self, code: &str) -> Option<capability::CapabilitySet> {
        // 这里只合并页面可见能力；实际写入和链权仍由原业务接口独立核验。 / Only the page visibility capability is combined here; the actual writing and chain rights are still independently verified by the original business interface.
        let descriptions = self.descriptions();
        let mut values = descriptions.iter().filter_map(|m| m.capabilities.get(code));
        let mut merged = serde_json::to_value(values.next()?).ok()?;
        for value in values {
            for (key, enabled) in serde_json::to_value(value).ok()?.as_object()? {
                if enabled.as_bool() == Some(true) {
                    merged[key] = serde_json::Value::Bool(true);
                }
            }
        }
        serde_json::from_value(merged).ok()
    }
    /// 默认工作台只决定首屏；同一机构还可以具有其它模块入口。 / The default workbench only determines the first screen; the same institution can also have other module entrances.
    pub fn workspace(&self, code: &str) -> Option<WorkspaceDeclaration> {
        self.descriptions()
            .iter()
            .find_map(|m| m.workspaces.get(code).cloned())
    }
    /// 类型声明提供适用入口，不替代准确机构、岗位及业务权限校验。 / The type statement provides an applicable entrance and does not replace the verification of accurate institutions, positions and business permissions.
    pub fn workspace_ids(&self, code: &str) -> Vec<String> {
        self.descriptions()
            .into_iter()
            .filter(|m| m.workspaces.contains_key(code))
            .map(|m| m.id)
            .collect()
    }
    pub(crate) fn owner_of_purpose(&self, purpose: &str) -> Option<String> {
        self.descriptions()
            .iter()
            .find(|m| m.purposes.iter().any(|p| p == purpose))
            .map(|m| m.id.clone())
    }
    pub(crate) fn retains_signing_receipt(&self, purpose: &str) -> bool {
        self.descriptions().into_iter()
            .find(|module| module.purposes.iter().any(|owned| owned == purpose))
            .and_then(|module| {
                let legacy = || crate::governance::legacy_signing_declaration(&module);
                module.signing.as_ref().cloned().or_else(legacy)
            })
            .is_some_and(|signing| signing.receipt_purposes.iter().any(|declared| declared == purpose))
    }

    pub(crate) fn historical_ballot(
        &self, id: &str, institution_code: &str,
    ) -> Option<model::HistoricalBallotDeclaration> {
        let module = self.descriptions().into_iter().find(|module| module.id == id)?;
        let workspace = module.workspaces.get(institution_code)?;
        if workspace.kind != WorkspaceKind::Public {
            return None;
        }
        let signing = module.signing.as_ref().cloned()
            .or_else(|| crate::governance::legacy_signing_declaration(&module))?;
        signing.historical_ballot.filter(|ballot|
            module.purposes.contains(&ballot.purpose) && signing.receipt_purposes.contains(&ballot.purpose))
    }

    pub(crate) fn owner_of_action(&self, action: &str) -> Option<String> {
        self.descriptions()
            .iter()
            .find(|m| m.actions.iter().any(|p| p == action))
            .map(|m| m.id.clone())
    }
    pub fn local_description(&self) -> Option<&ModuleDescription> {
        self.local_description.as_ref()
    }
    pub(crate) fn local_owns(&self, owner: &str) -> bool {
        self.local_description
            .as_ref()
            .is_some_and(|m| m.id == owner)
    }
    pub(crate) fn local_purposes(&self) -> Vec<String> {
        self.local_description
            .as_ref()
            .map(|m| m.purposes.clone())
            .unwrap_or_default()
    }
    pub(crate) fn assets(&self) -> Vec<ModuleAsset> {
        // A local module's health endpoint describes itself; only the host serves assets.
        if let Some(description) = &self.local_description {
            return vec![module_asset(
                description,
                &description.version,
                &description.version,
            )];
        }
        self.remotes
            .lock()
            .map(|remotes| {
                remotes
                    .iter()
                    .filter(|module| module.available())
                    .map(|module| {
                        module_asset(
                            &module.description,
                            &module.frontend.script_hash,
                            &module.frontend.stylesheet_hash,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn routes(&self) -> Vec<(String, RouteDescription)> {
        let descriptions = self.installed.get().map_or_else(
            || self.descriptions(),
            |modules| modules.values().cloned().collect(),
        );
        descriptions.into_iter().flat_map(|module| {
            let id = module.id;
            module.routes.into_iter().map(move |route| (id.clone(), route))
        }).collect()
    }
    pub(crate) fn frontend_ids(&self) -> Vec<String> {
        self.installed.get().map_or_else(
            || self.descriptions().into_iter().map(|module| module.id).collect(),
            |modules| modules.keys().cloned().collect(),
        )
    }
    pub(crate) fn frontend_directory(&self, id: &str) -> Option<PathBuf> {
        self.remote(id).map(|module| module.frontend.directory.clone())
    }
    pub fn available(&self, id: &str) -> bool {
        self.remote(id).is_some()
    }
    pub fn remote(&self, id: &str) -> Option<Arc<RemoteModule>> {
        self.remotes
            .lock()
            .ok()?
            .iter()
            .find(|m| m.description.id == id && m.available())
            .cloned()
    }
    pub(crate) async fn workspace_modules(&self, cid: &str, headers: &HeaderMap) -> Vec<String> {
        if let Some(local) = &self.local {
            return local.workspace_modules(cid).await;
        }
        let mut pending = tokio::task::JoinSet::new();
        let permits = Arc::new(tokio::sync::Semaphore::new(MODULE_CONCURRENCY));
        for (index, description) in self
            .descriptions()
            .into_iter()
            .filter(|m| m.instance_workspace)
            .enumerate()
        {
            let Some(remote) = self.remote(&description.id) else {
                continue;
            };
            let headers = headers.clone();
            let permits = permits.clone();
            pending.spawn(async move {
                let _permit = permits.acquire_owned().await.map_err(|e| e.to_string())?;
                // 只限制内部只读查询；正式交易转发仍保留原有等待语义。 / Only internal read-only queries are restricted; formal transaction forwarding still retains the original waiting semantics.
                let response = remote
                    .client
                    .get(format!("{}/api/node/modules/workspace", remote.endpoint))
                    .headers(headers)
                    .timeout(WORKSPACE_TIMEOUT)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                if !response.status().is_success() {
                    return Err("module workspace unavailable".to_string());
                }
                let value: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
                let items = value
                    .get("data")
                    .and_then(|v| v.as_array())
                    .ok_or("invalid module workspace")?
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>();
                Ok::<_, String>((index, items))
            });
        }
        let mut ordered = BTreeMap::new();
        while let Some(result) = pending.join_next().await {
            match result {
                Ok(Ok((index, items))) => {
                    ordered.insert(index, items);
                }
                Ok(Err(error)) => tracing::warn!(%error, "module workspace unavailable"),
                Err(error) => tracing::warn!(%error, "module workspace task failed"),
            }
        }
        ordered.into_values().flatten().collect()
    }
    pub fn install_descriptions(&self, catalog: BTreeMap<String, ModuleDescription>) -> Result<(), String> {
        self.installed.set(catalog).map_err(|_| "module catalog already initialized".to_string())
    }

    pub fn publish_remote(&self, remote: RemoteModule) -> Result<(), String> {
        let mut remotes = self.remotes.lock().map_err(|_| "module catalog lock poisoned")?;
        remotes.retain(|other| other.description.id != remote.description.id);
        remotes.push(Arc::new(remote));
        remotes.sort_by(|a, b| a.description.id.cmp(&b.description.id));
        Ok(())
    }

    pub fn stop_all(&self) -> Result<(), String> {
        let remotes = self
            .remotes
            .lock()
            .map_err(|_| "module catalog lock poisoned")?;
        for remote in remotes.iter() {
            let mut child = remote
                .child
                .lock()
                .map_err(|_| "module process lock poisoned")?;
            drop(child.stdin.take());
        }
        let start = Instant::now();
        for remote in remotes.iter() {
            let mut child = remote
                .child
                .lock()
                .map_err(|_| "module process lock poisoned")?;
            while child.try_wait().map_err(|e| e.to_string())?.is_none()
                && start.elapsed() < Duration::from_secs(12)
            {
                std::thread::sleep(Duration::from_millis(25));
            }
            if child.try_wait().map_err(|e| e.to_string())?.is_none() {
                child.kill().map_err(|e| e.to_string())?;
            }
            child.wait().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'_')
        && id.as_bytes()[0].is_ascii_lowercase()
}
fn valid_version(value: &str) -> bool {
    let parts = value.split('.').collect::<Vec<_>>();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|v| v.is_ascii_digit()))
}
/// Compare formal module versions. Installation selection identifiers are not versions.
pub fn compare_package_versions(left: &str, right: &str) -> Result<std::cmp::Ordering, String> {
    fn parts(version: &str) -> Result<[u64; 3], String> {
        let mut fields = version.split('.');
        let mut numbers = [0; 3];
        for number in &mut numbers {
            let field = fields.next().ok_or("模块版本必须包含三个数字分量")?;
            if field.is_empty() || !field.bytes().all(|byte| byte.is_ascii_digit())
                || (field.len() > 1 && field.starts_with('0'))
            {
                return Err("模块版本分量无效".into());
            }
            *number = field.parse().map_err(|_| "模块版本分量超出范围")?;
        }
        if fields.next().is_some() {
            return Err("模块版本必须包含三个数字分量".into());
        }
        Ok(numbers)
    }
    Ok(parts(left)?.cmp(&parts(right)?))
}

pub fn validate_description(value: &ModuleDescription) -> Result<(), String> {
    if !valid_id(&value.id)
        || value.interface_version != model::MODULE_INTERFACE_VERSION
        || !valid_version(&value.version)
    {
        return Err("unsupported module identity/version/interface".into());
    }
    let source = Path::new(&value.frontend_source);
    if source.is_absolute()
        || source
            .components()
            .any(|v| !matches!(v, std::path::Component::Normal(_)))
        || !value.frontend_source.starts_with("frontend/")
    {
        return Err("frontend source must stay inside its module".into());
    }
    if value.frontend_exports.is_empty()
        || value
            .frontend_exports
            .iter()
            .any(|v| v.is_empty() || !v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    {
        return Err("invalid frontend exports".into());
    }
    if value.frontend_exports.iter().collect::<BTreeSet<_>>().len() != value.frontend_exports.len()
        || value
            .frontend_workspace
            .as_ref()
            .is_some_and(|name| !value.frontend_exports.contains(name))
    {
        return Err("invalid frontend workspace or duplicate exports".into());
    }
    if value
        .capabilities
        .keys()
        .chain(value.workspaces.keys())
        .any(|code| genesis::cid::code::institution_code_from_str(code).is_none())
    {
        return Err("unknown institution capability code".into());
    }
    if !value.capabilities.keys().eq(value.workspaces.keys()) {
        return Err("module capability and workspace ownership mismatch".into());
    }
    for action in &value.actions {
        let action = crate::authentication::operation_auth::parse_action_type(action)
            .map_err(|_| "invalid module action")?;
        if !action.requires_module() {
            return Err("module cannot replace a platform action".into());
        }
    }
    route_keys(&value.routes)?;
    for values in [&value.purposes, &value.actions] {
        if values.iter().collect::<BTreeSet<_>>().len() != values.len()
            || values.iter().any(|v| v.is_empty())
        {
            return Err("duplicate module ownership".into());
        }
    }
    if let Some(signing) = &value.signing {
        validate_signing_declaration(value, signing)?;
    }
    Ok(())
}

fn validate_signing_declaration(
    module: &ModuleDescription, signing: &model::SigningDeclaration,
) -> Result<(), String> {
    let receipts = &signing.receipt_purposes;
    if receipts.iter().collect::<BTreeSet<_>>().len() != receipts.len()
        || receipts.iter().any(|purpose| !module.purposes.contains(purpose))
    {
        return Err("receipt purpose must be owned by the module".into());
    }
    let Some(ballot) = &signing.historical_ballot else { return Ok(()); };
    if !receipts.contains(&ballot.purpose) || ballot.routes.is_empty() {
        return Err("historical ballot must declare a retained receipt purpose and routes".into());
    }
    let mut seen = BTreeSet::new();
    for route in &ballot.routes {
        if !seen.insert((&route.method, &route.path))
            || !crate::governance::valid_historical_route(&module.id, &route.method, &route.path)
            || !module.routes.iter().any(|owned| owned.group == "institution"
                && owned.path == route.path && owned.methods.contains(&route.method))
        {
            return Err("historical ballot route must be an allowed institution route owned by the module".into());
        }
    }
    Ok(())
}
pub fn route_keys(routes: &[RouteDescription]) -> Result<BTreeSet<(String, String)>, String> {
    let mut keys = BTreeSet::new();
    for route in routes {
        let mut segments = route.path.strip_prefix("/api/").unwrap_or_default().split('/');
        let namespace = |part: Option<&str>| part.is_some_and(|part| {
            !part.is_empty() && part != "admin" && part.bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        });
        if !matches!(route.group.as_str(), "auth" | "institution" | "public" | "app" | "recipient")
            || !namespace(segments.next())
            || !namespace(segments.next())
            || !segments.next().is_some_and(|segment| !segment.is_empty())
            || route.path.split('/').skip(1).any(|segment| segment.is_empty() || matches!(segment, "admin" | "." | ".."))
            || route.methods.is_empty()
            || route.body_limit == 0
            || route.body_limit > crate::MAX_REQUEST_BYTES
        {
            return Err("invalid module route declaration".into());
        }
        let mut pattern = Vec::new();
        for part in route.path.split('/') {
            if part.starts_with('{')
                && part.ends_with('}')
                && part.len() > 2
                && part[1..part.len() - 1]
                    .bytes()
                    .all(|v| v.is_ascii_alphanumeric() || v == b'_')
            {
                pattern.push("{}");
            } else if part
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_' | b'.'))
            {
                pattern.push(part);
            } else {
                return Err("unsupported module route pattern".into());
            }
        }
        let pattern = pattern.join("/");
        let mut methods = BTreeSet::new();
        for method in &route.methods {
            if !matches!(
                method.as_str(),
                "GET" | "POST" | "PATCH" | "PUT" | "DELETE" | "HEAD" | "OPTIONS"
            ) || !methods.insert(method.as_str())
            {
                return Err("duplicate or unsupported route method".into());
            }
        }
        if methods.contains("GET") {
            methods.insert("HEAD");
        }
        for method in methods {
            if !keys.insert((method.into(), pattern.clone())) {
                return Err("module route conflict".into());
            }
        }
    }
    Ok(keys)
}

const REGISTRY_TRACE: &str = "x-registry-trace";

pub(crate) struct RegistryRead {
    route: &'static str,
    id: uuid::Uuid,
    layer: &'static str,
    timings: Mutex<Vec<(&'static str, Duration)>>,
}

impl RegistryRead {
    pub(crate) const TIMEOUT: Duration = Duration::from_secs(12);

    pub(crate) fn start(request: &mut Request, module: bool) -> Option<Self> {
        let route = Self::route(request.method(), request.uri().path())?;
        let forwarded = if module { Self::from_headers(request.headers()) } else { None };
        let id = forwarded.unwrap_or_else(uuid::Uuid::new_v4);
        request.headers_mut().insert(REGISTRY_TRACE, axum::http::HeaderValue::from_str(&id.to_string()).expect("UUID header"));
        Some(Self::new(route, id, if module { "registry" } else { "host" }))
    }

    fn new(route: &'static str, id: uuid::Uuid, layer: &'static str) -> Self {
        Self { route, id, layer, timings: Mutex::new(Vec::new()) }
    }

    fn route(method: &axum::http::Method, path: &str) -> Option<&'static str> {
        if method != axum::http::Method::GET {
            return None;
        }
        if path == "/api/onstate/registry/cid/china/cities" {
            return Some("cities");
        }
        let (cid, end) = path.strip_prefix("/api/onstate/registry/citizens/")?.split_once('/')?;
        (!cid.is_empty() && end == "binding").then_some("binding")
    }

    fn from_headers(headers: &HeaderMap) -> Option<uuid::Uuid> {
        uuid::Uuid::parse_str(headers.get(REGISTRY_TRACE)?.to_str().ok()?).ok()
    }

    pub(crate) fn phase(&self, stage: &'static str, elapsed: Option<Duration>, result: &'static str) {
        if let Some(elapsed) = elapsed {
            if let Ok(mut timings) = self.timings.lock() {
                timings.push((stage, elapsed));
            }
        }
        tracing::info!(trace_id = %self.id, route = self.route, layer = self.layer, stage, ms = elapsed.map(|time| time.as_millis() as u64), result, "registry read");
    }

    pub(crate) fn response(&self, mut response: Response) -> Response {
        response.headers_mut().insert(REGISTRY_TRACE, axum::http::HeaderValue::from_str(&self.id.to_string()).expect("UUID header"));
        if let Ok(timings) = self.timings.lock() {
            for (stage, elapsed) in timings.iter() {
                let value = format!("{}-{stage};dur={}", self.layer, elapsed.as_millis());
                if let Ok(value) = axum::http::HeaderValue::from_str(&value) {
                    response.headers_mut().append("server-timing", value);
                }
            }
        }
        response
    }

    pub(crate) fn timeout(&self) -> Response {
        self.response((StatusCode::GATEWAY_TIMEOUT, axum::Json(serde_json::json!({
            "code": 1502, "errorCode": "ONSTATE_REGISTRY_READ_TIMEOUT",
            "message": "查询超时，请重试", "traceId": self.id.to_string()
        }))).into_response())
    }
}

pub(crate) async fn forward_request(
    state: &AppState,
    owner: &str,
    request: Request,
    limit: usize,
) -> Response {
    let Some(remote) = state.modules.remote(owner) else {
        return api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "module unavailable");
    };
    let (parts, body) = request.into_parts();
    let read = RegistryRead::route(&parts.method, parts.uri.path())
        .zip(RegistryRead::from_headers(&parts.headers))
        .map(|(route, id)| RegistryRead::new(route, id, "forward"));
    let bytes = match axum::body::to_bytes(body, limit).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return api_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                1001,
                "request body too large",
            )
        }
    };
    let target = format!(
        "{}{}",
        remote.endpoint,
        parts
            .uri
            .path_and_query()
            .map(|v| v.as_str())
            .unwrap_or("/")
    );
    let mut headers = parts.headers;
    for name in [
        "host",
        "connection",
        "transfer-encoding",
        "content-length",
        "upgrade",
        "proxy-authorization",
        "proxy-authenticate",
        "te",
        "trailer",
    ] {
        headers.remove(name);
    }
    let outgoing = remote
        .client
        .request(parts.method, target)
        .headers(headers)
        .body(bytes);
    let started = Instant::now();
    let outgoing = if let Some(read) = &read {
        read.phase("forward", None, "started");
        outgoing.timeout(RegistryRead::TIMEOUT)
    } else {
        outgoing
    };
    match outgoing.send().await {
        Ok(response) => {
            if let Some(read) = &read {
                read.phase("module_headers", Some(started.elapsed()), "received");
            }
            let status = response.status();
            let mut headers = response.headers().clone();
            for name in [
                "connection",
                "transfer-encoding",
                "upgrade",
                "te",
                "trailer",
            ] {
                headers.remove(name);
            }
            match response.bytes().await {
                Ok(bytes) => {
                    let response = (status, headers, Body::from(bytes)).into_response();
                    if let Some(read) = &read {
                        read.phase("module_body", Some(started.elapsed()), if status.is_success() { "ok" } else { "error" });
                        return read.response(response);
                    }
                    response
                }
                Err(error) => {
                    if let Some(read) = &read {
                        read.phase("module_body", Some(started.elapsed()), if error.is_timeout() { "timeout" } else { "error" });
                        if error.is_timeout() {
                            return read.timeout();
                        }
                    } else {
                        tracing::warn!(module = %owner, error = %error, "module response failed");
                    }
                    api_error(StatusCode::BAD_GATEWAY, 1502, "module response unavailable")
                }
            }
        }
        Err(error) => {
            if let Some(read) = &read {
                read.phase("forward", Some(started.elapsed()), if error.is_timeout() { "timeout" } else { "error" });
                if error.is_timeout() {
                    return read.timeout();
                }
            } else {
                tracing::warn!(module = %owner, error = %error, "module request failed");
            }
            api_error(StatusCode::BAD_GATEWAY, 1502, "module unavailable")
        }
    }
}
pub(crate) async fn forward_json(
    state: &AppState,
    owner: &str,
    path: &str,
    headers: &HeaderMap,
    value: &impl Serialize,
) -> Response {
    let bytes = match serde_json::to_vec(value) {
        Ok(bytes) => bytes,
        Err(_) => return api_error(StatusCode::BAD_REQUEST, 1001, "invalid request"),
    };
    let mut request = Request::new(Body::from(bytes));
    *request.method_mut() = Method::POST;
    let Ok(uri) = path.parse() else {
        return api_error(StatusCode::BAD_REQUEST, 1001, "invalid route");
    };
    *request.uri_mut() = uri;
    *request.headers_mut() = headers.clone();
    request.headers_mut().insert(
        "content-type",
        axum::http::HeaderValue::from_static("application/json"),
    );
    forward_request(state, owner, request, 2 * 1024 * 1024).await
}
pub(crate) async fn internal_workspace(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let ctx = match crate::authentication::login::require_admin_session(&state, &headers) {
        Ok(ctx) => ctx,
        Err(response) => return response,
    };
    let cid = ctx.institution_cid_number.clone();
    match state.db.institution(&cid, async {
        if let Err(response) =
            crate::authentication::login::validate_current_assignment(&state, &ctx).await
        {
            return response;
        }
        let Some(local) = &state.modules.local else {
            return api_error(StatusCode::NOT_FOUND, 1004, "module endpoint unavailable");
        };
        Json(crate::ApiResponse {
            code: 0,
            message: "ok".into(),
            data: local.workspace_modules(&ctx.institution_cid_number).await,
        })
        .into_response()
    }).await {
        Ok(response) => response,
        Err(error) => api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, &error),
    }
}

/// 内部只读调用复用刚签发的原会话，不增加登录或扫码步骤。 / Internal read-only calls reuse the original session just issued, and do not add login or scanning steps.
pub(crate) fn session_headers(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let value = axum::http::HeaderValue::from_str(&format!("Bearer {token}"))
        .unwrap_or_else(|_| panic!("invalid internal session header"));
    headers.insert("authorization", value);
    headers
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    module_process_tests!(cases);
}

/// 测试金标只用于输入夹具；各二进制另核验真实模块输出，不能把夹具当生产声明。 / The test golden fixtures is only used to input fixtures; each binary vericates the real module output separately, and fixtures cannot be regarded as a production declaration.
#[cfg(any(test, feature = "test-support"))]
#[allow(clippy::expect_used, clippy::unwrap_used)]
pub mod test_support {
    use std::{net::{Ipv4Addr, TcpListener}, process::{Command, Stdio}};
    module_fixtures!(shared);
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod composition_tests {
    module_process_tests!(composition);
}

/// 模块发布清单声明浏览器应用可访问的精确方法和路径。
#[derive(serde::Deserialize)]
pub struct ApplicationRoutes {
    shared: Vec<String>,
    personal: Vec<String>,
    private: Vec<String>,
}

impl ApplicationRoutes {
    pub fn from_manifest(manifest: &str) -> Result<Self, String> {
        let manifest: toml::Value =
            toml::from_str(manifest).map_err(|error| error.to_string())?;
        manifest
            .get("package")
            .and_then(|package| package.get("metadata"))
            .and_then(|metadata| metadata.get("application-routes"))
            .ok_or_else(|| "模块未声明应用路由".to_owned())?
            .clone()
            .try_into()
            .map_err(|error: toml::de::Error| error.to_string())
    }

    pub fn allows(&self, audience: crate::ApplicationAudience, method: &str, path: &str) -> bool {
        let audience_routes = match audience {
            crate::ApplicationAudience::Personal => &self.personal,
            crate::ApplicationAudience::Private => &self.private,
        };
        self.shared.iter().chain(audience_routes).any(|route| {
            route.split_once(' ') == Some((method, path))
        })
    }
}
