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
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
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
    ModuleDescription {
        id: id.into(),
        version: version.into(),
        interface_version: model::MODULE_INTERFACE_VERSION,
        frontend_source: frontend_source.into(),
        frontend_exports: exports.iter().map(|v| (*v).into()).collect(),
        frontend_workspace: None,
        instance_workspace: false,
        routes: routes.into_iter().map(|v| v.description).collect(),
        purposes,
        actions,
        capabilities,
        workspaces,
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModuleAsset {
    pub(crate) id: String,
    pub(crate) version: String,
    pub(crate) interface_version: u32,
    pub(crate) script: String,
    pub(crate) stylesheet: String,
    pub(crate) exports: Vec<String>,
    pub(crate) institution_codes: Vec<String>,
    pub(crate) workspace: Option<String>,
}
// 启动中或异步任务取消时仍持有进程所有权，不能让尚未登记的模块成为孤儿。 / The ownership of the process is still held when the startup or the asynchronous task is canceled, and the unregistered modules cannot be orphaned.
struct ModuleProcess(Child);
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
struct Frontend {
    directory: PathBuf,
    script_hash: String,
    stylesheet_hash: String,
}

fn module_asset(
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

struct PreparedModule {
    start: tokio::sync::Mutex<()>,
    description: ModuleDescription,
    executable: PathBuf,
    frontend: Frontend,
}
const MODULE_CONCURRENCY: usize = 4;
const WORKSPACE_TIMEOUT: Duration = Duration::from_secs(5);
struct RemoteModule {
    description: ModuleDescription,
    client: reqwest::Client,
    endpoint: String,
    frontend: Frontend,
    child: Mutex<ModuleProcess>,
}
impl RemoteModule {
    fn available(&self) -> bool {
        self.child
            .lock()
            .ok()
            .is_some_and(|mut child| matches!(child.try_wait(), Ok(None)))
    }
}
#[derive(Debug)]
pub(crate) struct StartError {
    pub(crate) stage: &'static str,
    pub(crate) reason: String,
}

impl StartError {
    fn new(stage: &'static str, reason: impl Into<String>) -> Self {
        Self { stage, reason: reason.into() }
    }
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.stage, self.reason)
    }
}

/// 一次启动对应一个目录；故障或缺失模块不会删除其会话及业务数据。 / One startup corresponds to a directory; faulty or missing modules will not delete their sessions and business data.
pub struct ModuleCatalog {
    pub local: Option<Arc<dyn ModuleBusiness>>,
    remotes: Mutex<Vec<Arc<RemoteModule>>>,
    installed: std::sync::OnceLock<BTreeMap<String, PreparedModule>>,
    starts: tokio::sync::Semaphore,
    selected: Mutex<BTreeMap<String, Arc<PreparedModule>>>,
    local_description: Option<ModuleDescription>,
}
impl ModuleCatalog {
    pub fn new(local: Option<Arc<dyn ModuleBusiness>>) -> Self {
        let local_description = local.as_ref().map(|module| module.describe());
        Self {
            local,
            local_description,
            remotes: Mutex::new(Vec::new()),
            installed: std::sync::OnceLock::new(),
            selected: Mutex::new(BTreeMap::new()),
            starts: tokio::sync::Semaphore::new(MODULE_CONCURRENCY),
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
    pub(crate) fn owner_of_action(&self, action: &str) -> Option<String> {
        self.descriptions()
            .iter()
            .find(|m| m.actions.iter().any(|p| p == action))
            .map(|m| m.id.clone())
    }
    pub(crate) fn local_description(&self) -> Option<&ModuleDescription> {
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
            |modules| modules.values().map(|module| module.description.clone()).collect(),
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
    pub(crate) fn available(&self, id: &str) -> bool {
        self.remote(id).is_some()
    }
    fn remote(&self, id: &str) -> Option<Arc<RemoteModule>> {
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
                    .get(format!("{}/internal/workspace", remote.endpoint))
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
    /// 验证已安装模块的路由声明，服务进程只在收到独立请求时启动。
    pub(crate) async fn discover(&self, reserved: &[RouteDescription]) -> Result<(), String> {
        let directory = module_directory()?;
        let bundle = std::env::var_os("ONSTATE_BUNDLE_DIR").map(PathBuf::from);
        initialize_modules(&directory, bundle.as_deref())?;
        if !directory.exists() {
            return Ok(());
        }
        let mut occupied = route_keys(reserved)?;
        let mut purposes: BTreeSet<String> = crate::transactions::handler::builtin_purposes()
            .into_iter()
            .map(str::to_string)
            .collect();
        let mut actions = BTreeSet::from([
            crate::authentication::operation_auth::AdminActionType::NodeBindingUnbind
                .as_str()
                .to_string(),
        ]);
        let mut descriptions = tokio::task::JoinSet::new();
        let permits = Arc::new(tokio::sync::Semaphore::new(MODULE_CONCURRENCY));
        for (id, sources) in module_sources(&directory, bundle.as_deref())? {
            // 只识别本产品可安装的模块，避免从其他产品或未知目录启动程序。
            if !matches!(id.to_str(), Some("registry" | "legislation" | "judicial" | "citizenpay" | "courtyard")) {
                continue;
            }
            let permits = permits.clone();
            descriptions.spawn(async move {
                let permit = permits.acquire_owned().await.map_err(|e| e.to_string())?;
                // Keep synchronous module inspection off the HTTPS executor.
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    (id, sources.prepare())
                })
                .await
                .map_err(|e| e.to_string())
            });
        }
        let mut ordered = BTreeMap::new();
        while let Some(result) = descriptions.join_next().await {
            match result {
                Ok(Ok((id, Some(prepared)))) => {
                    ordered.insert(id, prepared);
                }
                Ok(Ok((_, None))) => {}
                Ok(Err(error)) => tracing::error!(%error, "module description task failed"),
                Err(error) => tracing::error!(%error, "module description task failed"),
            }
        }
        // 按模块 ID 稳定校验路由和操作归属，通过校验后保留声明供按需启动。
        let mut catalog = BTreeMap::new();
        for prepared in ordered.into_values() {
            let keys = route_keys(&prepared.description.routes)?;
            if !occupied.is_disjoint(&keys)
                || prepared
                    .description
                    .purposes
                    .iter()
                    .any(|v| purposes.contains(v))
                || prepared
                    .description
                    .actions
                    .iter()
                    .any(|v| actions.contains(v))
            {
                tracing::error!(module = %prepared.executable.display(), "module route or ownership conflict");
                continue;
            }
            occupied.extend(keys);
            purposes.extend(prepared.description.purposes.iter().cloned());
            actions.extend(prepared.description.actions.iter().cloned());
            catalog.insert(prepared.description.id.clone(), prepared);
        }
        self.installed
            .set(catalog)
            .map_err(|_| "module catalog already initialized".to_string())
    }

    pub(crate) async fn start(&self, id: &str, database_url: &str) -> Result<(), StartError> {
        let module = self.installed.get().and_then(|installed| installed.get(id))
            .ok_or_else(|| StartError::new("load", "module was not accepted into the installed catalog"))?;
        let _starting = module.start.lock().await;
        if self.available(id) {
            return Ok(());
        }
        let _permit = self.starts.acquire().await.map_err(|_| StartError::new("load", "startup queue closed"))?;
        let selected = self.selected.lock().map_err(|_| StartError::new("load", "module selection unavailable"))?.get(id).cloned();
        let selected = selected.or_else(|| configured_module(module).ok().flatten());
        let remote = Self::start_one(selected.as_deref().unwrap_or(module), database_url).await?;
        self.publish_remote(remote).map_err(|reason| StartError::new("publish", reason))?;
        if let Some(selected) = selected {
            self.selected.lock().map_err(|_| StartError::new("load", "module selection unavailable"))?.insert(id.into(), selected);
        }
        Ok(())
    }

    fn publish_remote(&self, remote: RemoteModule) -> Result<(), String> {
        let mut remotes = self.remotes.lock().map_err(|_| "module catalog lock poisoned")?;
        remotes.retain(|other| other.description.id != remote.description.id);
        remotes.push(Arc::new(remote));
        remotes.sort_by(|a, b| a.description.id.cmp(&b.description.id));
        Ok(())
    }

    pub(crate) async fn replace(&self, id: &str, version: &str, database_url: &str) -> Result<(), String> {
        let module = self.installed.get().and_then(|installed| installed.get(id))
            .ok_or_else(|| format!("module {id} is not installed"))?;
        let _starting = module.start.lock().await;
        let directory = public_packages(id)?;
        let path = package_path(&directory, id, version)?;
        let module_id = id.to_owned();
        let candidate = tokio::task::spawn_blocking(move || prepare_package(&path, &module_id))
            .await.map_err(|e| e.to_string())??;
        validate_update(&module.description, &candidate.description)?;
        let selected = self.selected.lock().map_err(|_| "module selection lock poisoned")?.get(id).cloned();
        let previous = selected.or_else(|| configured_module(module).ok().flatten());
        let running = self.remote(id);
        if let Some(remote) = &running {
            stop_remote(remote).await?;
        }
        let result = async {
            let candidate_remote = Self::start_one(&candidate, database_url).await.map_err(|error| error.to_string())?;
            if let Err(error) = private::write_secret_bytes_atomic(&directory.join("current"), version.as_bytes()) {
                stop_remote(&candidate_remote).await?;
                return Err(format!("保存模块版本失败: {error}"));
            }
            self.publish_remote(candidate_remote)?;
            self.selected.lock().map_err(|_| "module selection lock poisoned")?
                .insert(id.into(), Arc::new(candidate));
            Ok(())
        }.await;
        if let Err(error) = result {
            if running.is_some() {
                let old = Self::start_one(previous.as_deref().unwrap_or(module), database_url)
                    .await.map_err(|restore| format!("模块更新失败: {error}; 原版本恢复失败: {restore}"))?;
                self.publish_remote(old)?;
            }
            return Err(error);
        }
        Ok(())
    }

    // 独立启动链上中国宿主的部署继续沿用安装目录中的模块。
    pub(crate) async fn start_installed(self: &Arc<Self>, database_url: &str) {
        let mut starts = tokio::task::JoinSet::new();
        for id in self.installed.get().into_iter().flat_map(|modules| modules.keys()) {
            let (catalog, id, database_url) = (self.clone(), id.clone(), database_url.to_owned());
            starts.spawn(async move { catalog.start(&id, &database_url).await });
        }
        while let Some(result) = starts.join_next().await {
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::error!(%error, "module not loaded"),
                Err(error) => tracing::error!(%error, "module startup task failed"),
            }
        }
    }

    fn prepare_one(directory: &Path) -> Result<PreparedModule, String> {
        let metadata = std::fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err("module must be an actual directory".into());
        }
        let id = directory
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("invalid module directory")?;
        if !valid_id(id) {
            return Err("invalid module id".into());
        }
        prepare_files(id, directory.join(format!("onstate-{id}{}", std::env::consts::EXE_SUFFIX)),
            directory.join("frontend"))
    }

    async fn start_one(
        prepared: &PreparedModule,
        database_url: &str,
    ) -> Result<RemoteModule, StartError> {
        let PreparedModule { description, executable, frontend, .. } = prepared;
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|error| StartError::new("bind", error.kind().to_string()))?;
        let address = socket.local_addr().map_err(|error| StartError::new("bind", error.kind().to_string()))?;
        drop(socket);
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .resolve(crate::PLATFORM_HOST, address)
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| StartError::new("health", "unable to create HTTPS client"))?;
        let mut child = ModuleProcess(
            Command::new(executable)
                .env("DATABASE_URL", database_url)
                .env("ONSTATE_MODULE_BIND", address.to_string())
                .env("ONSTATE_TLS_DIR", crate::tls::tls_dir().map_err(|_| StartError::new("spawn", "TLS directory unavailable"))?)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .map_err(|error| StartError::new("spawn", error.kind().to_string()))?,
        );
        let endpoint = format!("https://{}:{}", crate::PLATFORM_HOST, address.port());
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()
                .map_err(|error| StartError::new("exit", error.kind().to_string()))?
            {
                return Err(StartError::new("exit", status.to_string()));
            }
            if start.elapsed() > Duration::from_secs(120) {
                return Err(StartError::new("health", "module did not answer with the expected HTTPS health status and version"));
            }
            if let Ok(response) = client
                .get(format!("{endpoint}/api/health"))
                .timeout(Duration::from_secs(2))
                .send()
                .await
            {
                if let Ok(value) = response.json::<serde_json::Value>().await {
                    if value.pointer("/data/status").and_then(|v| v.as_str()) == Some("UP")
                        && value.pointer("/data/module_id").and_then(|v| v.as_str())
                            == Some(description.id.as_str())
                        && value
                            .pointer("/data/module_version")
                            .and_then(|v| v.as_str())
                            == Some(description.version.as_str())
                    {
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Ok(RemoteModule {
            description: description.clone(),
            client,
            endpoint,
            frontend: frontend.clone(),
            child: Mutex::new(child),
        })
    }
    pub(crate) fn stop_all(&self) -> Result<(), String> {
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

fn prepare_files(id: &str, executable: PathBuf, directory: PathBuf) -> Result<PreparedModule, String> {
    let metadata = std::fs::symlink_metadata(&executable).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("module executable must be a regular file".into());
    }
    let description = read_description(&executable)?;
    validate_description(&description)?;
    if description.id != id {
        return Err("module directory and description mismatch".into());
    }
    let frontend = verify_frontend(&directory, &description)?;
    Ok(PreparedModule { start: tokio::sync::Mutex::new(()), description, executable, frontend })
}

fn public_packages(id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) { return Err("模块标识无效".into()); }
    let root = std::env::var_os("ONSTATE_PACKAGE_DIR").map(PathBuf::from)
        .filter(|path| path.is_absolute()).ok_or("未提供链上中国模块安装目录")?;
    Ok(root.join(id))
}

fn valid_package_version(version: &str) -> bool {
    let Some((number, serial)) = version.split_once('-') else { return false; };
    let fields = number.split('.').collect::<Vec<_>>();
    version.len() <= 80 && serial.len() == 32 && serial.bytes().all(|byte| byte.is_ascii_hexdigit())
        && fields.len() == 3
        && fields.iter().all(|field| !field.is_empty() && field.bytes().all(|byte| byte.is_ascii_digit()))
}

fn package_path(directory: &Path, id: &str, version: &str) -> Result<PathBuf, String> {
    if !valid_package_version(version) { return Err("模块版本标识无效".into()); }
    let name = if cfg!(target_os = "macos") { format!("{id}.app") } else { id.to_owned() };
    Ok(directory.join("versions").join(version).join(name))
}

fn prepare_package(path: &Path, id: &str) -> Result<PreparedModule, String> {
    let root = path.join("Contents");
    private::Directory::open(&root.join("Resources"), false)?;
    #[cfg(target_os = "macos")]
    {
        let requirement = format!(r#"-R=identifier "macOS.citizenchain.{id}" and anchor apple generic and certificate leaf[subject.OU] = "MHYMVRN6FC""#);
        let status = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict", "--all-architectures", &requirement])
            .arg(path).status().map_err(|error| error.to_string())?;
        if !status.success() { return Err("链上中国模块签名无效".into()); }
    }
    let bin = if cfg!(target_os = "macos") { "MacOS" } else { "bin" };
    let executable = format!("onstate-{id}{}", std::env::consts::EXE_SUFFIX);
    prepare_files(id, root.join(bin).join(executable), root.join("Resources/frontend"))
}

fn validate_update(current: &ModuleDescription, candidate: &ModuleDescription) -> Result<(), String> {
    let mut old = current.clone();
    old.version = candidate.version.clone();
    if serde_json::to_value(&old).map_err(|error| error.to_string())?
        != serde_json::to_value(candidate).map_err(|error| error.to_string())?
    {
        return Err("独立模块与宿主的路由或权限合同不兼容".into());
    }
    Ok(())
}

#[cfg(test)]
mod update_tests {
    use super::*;

    #[test]
    fn independent_update_can_change_software_version_without_expanding_permissions() {
        let base = super::test_support::fixture_description();
        let mut candidate = base.clone();
        candidate.version = "1.0.1".into();
        assert!(validate_update(&base, &candidate).is_ok());
        candidate.actions.push("unexpected_action".into());
        assert!(validate_update(&base, &candidate).is_err());
        assert!(!valid_package_version("../current"));
        assert!(!valid_package_version("1.0.1-not-a-release"));
        assert!(valid_package_version("1.0.1-1234567890abcdef1234567890abcdef"));
    }
}

fn configured_module(base: &PreparedModule) -> Result<Option<Arc<PreparedModule>>, String> {
    let directory = public_packages(&base.description.id)?;
    if !directory.exists() { return Ok(None); }
    let directory_handle = private::Directory::open(&directory, false)?;
    let Some(file) = directory_handle.open_file("current")? else { return Ok(None); };
    let mut version = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(file, 81), &mut version).map_err(|error| error.to_string())?;
    let path = package_path(&directory, &base.description.id, version.trim())?;
    let module = prepare_package(&path, &base.description.id)?;
    validate_update(&base.description, &module.description)?;
    Ok(Some(Arc::new(module)))
}

async fn stop_remote(remote: &RemoteModule) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(12);
    drop(remote.child.lock().map_err(|_| "module process lock poisoned")?.stdin.take());
    loop {
        {
            let mut child = remote.child.lock().map_err(|_| "module process lock poisoned")?;
            if child.try_wait().map_err(|error| error.to_string())?.is_some() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                child.kill().map_err(|error| error.to_string())?;
                child.wait().map_err(|error| error.to_string())?;
                return Ok(());
            }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[derive(Default)]
struct ModuleSources {
    installed: Option<PathBuf>,
    bundled: Option<PathBuf>,
}

impl ModuleSources {
    fn prepare(self) -> Option<PreparedModule> {
        let prepare = |path: PathBuf| match ModuleCatalog::prepare_one(&path) {
            Ok(module) => Some(module),
            Err(error) => {
                tracing::error!(module = %path.display(), %error, "module candidate rejected");
                None
            }
        };
        let installed = self.installed.and_then(prepare);
        let bundled = self.bundled.and_then(prepare);
        match (installed, bundled) {
            (Some(installed), Some(bundled)) => {
                if compare_module_versions(
                    &installed.description.version,
                    &bundled.description.version,
                )
                .is_gt()
                {
                    Some(installed)
                } else {
                    Some(bundled)
                }
            }
            (installed, bundled) => installed.or(bundled),
        }
    }
}

fn compare_module_versions(left: &str, right: &str) -> std::cmp::Ordering {
    // Descriptions allow decimal components of any length. Compare numerically
    // without overflowing or letting leading zeroes influence the result.
    fn components(version: &str) -> impl Iterator<Item = (usize, &str)> {
        version.split('.').map(|part| {
            let digits = part.trim_start_matches('0');
            (digits.len(), digits)
        })
    }
    components(left).cmp(components(right))
}

fn module_sources(
    directory: &Path,
    bundle: Option<&Path>,
) -> Result<BTreeMap<std::ffi::OsString, ModuleSources>, String> {
    let mut sources = BTreeMap::<_, ModuleSources>::new();
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        sources.entry(entry.file_name()).or_default().installed = Some(entry.path());
    }
    if let Some(bundle) = bundle {
        let bundle = separate_module_bundle(directory, bundle)?;
        for entry in std::fs::read_dir(bundle).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            sources.entry(entry.file_name()).or_default().bundled = Some(entry.path());
        }
    }
    Ok(sources)
}

fn separate_module_bundle(directory: &Path, bundle: &Path) -> Result<PathBuf, String> {
    let metadata = std::fs::symlink_metadata(bundle).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("bundle must be a separate actual directory".into());
    }
    let actual_directory = if directory.exists() {
        directory.canonicalize().map_err(|e| e.to_string())?
    } else {
        let parent = directory.parent().ok_or("module parent missing")?;
        parent
            .canonicalize()
            .map_err(|e| e.to_string())?
            .join(directory.file_name().ok_or("module root name missing")?)
    };
    let bundle = bundle.canonicalize().map_err(|e| e.to_string())?;
    if actual_directory.starts_with(&bundle) || bundle.starts_with(&actual_directory) {
        return Err("bundle and activity roots overlap through their actual parents".into());
    }
    Ok(bundle)
}

/// Seed the independent module directory on first start without overwriting it.
fn initialize_modules(directory: &Path, bundle: Option<&Path>) -> Result<(), String> {
    // 检查实际模块目录及祖先，不能只检查国家根目录。 / Check the actual module directory and ancestors, not just its national root.
    let _activity = if directory.exists() {
        Some(private::Directory::open(directory, false)?)
    } else {
        let parent = directory.parent().ok_or("module parent missing")?;
        Some(private::Directory::open(parent, true)?)
    };
    if !directory.is_absolute() || bundle.is_some_and(|path| !path.is_absolute()) {
        return Err("module directories must be absolute".into());
    }
    if let Ok(metadata) = std::fs::symlink_metadata(directory) {
        return if metadata.is_dir() && !metadata.file_type().is_symlink() {
            Ok(())
        } else {
            Err("module root must be an actual directory".into())
        };
    }
    let Some(bundle) = bundle else {
        return Ok(());
    };
    let bundle = separate_module_bundle(directory, bundle)?;
    let parent = directory.parent().ok_or("module parent missing")?;
    let parent = parent.canonicalize().map_err(|e| e.to_string())?;
    let actual_target = parent.join(directory.file_name().ok_or("module root name missing")?);
    let lock = parent.join(format!(
        ".{}-initializing",
        directory
            .file_name()
            .ok_or("module root name missing")?
            .to_string_lossy()
    ));
    std::fs::create_dir(&lock)
        .map_err(|e| format!("module initialization already owned or unavailable: {e}"))?;
    // 独立临时根与活动根同盘；完整校验后一次rename，失败只清理本次临时根。 / The independent temporary root is in the same disk as the active root; after a complete verification, one rename, and only this temporary root will be cleaned up if it fails.
    let staging = parent.join(format!(".onstate-modules-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        std::fs::create_dir(&staging).map_err(|e| e.to_string())?;
        copy_module_files(&bundle, &staging)?;
        let entries = std::fs::read_dir(&staging)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if entries.is_empty() {
            return Err("module bundle is empty".into());
        }
        for entry in entries {
            ModuleCatalog::prepare_one(&entry.path())?;
        }
        // 其他初始化者已提交时拒绝覆盖，不能替换已有活动模块。 / When other initializers have been submitted, they refuse to overwrite and cannot replace existing active modules.
        if actual_target.try_exists().map_err(|e| e.to_string())? {
            return Err("module root appeared during initialization".into());
        }
        std::fs::rename(&staging, &actual_target).map_err(|e| e.to_string())
    })();
    let cleanup = if result.is_err() && staging.exists() {
        std::fs::remove_dir_all(&staging)
            .map_err(|e| format!("module initialization cleanup failed: {e}"))
    } else {
        Ok(())
    };
    std::fs::remove_dir(&lock)
        .map_err(|e| format!("module initialization lock cleanup failed: {e}"))?;
    cleanup?;
    result
}

/// 仅复制普通文件及真实目录，禁止通过链接逃逸随包来源。 / Only copy ordinary files and real directories, and it is forbidden to escape from the source of the package through the link.
fn copy_module_files(source: &Path, target: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let destination = target.join(entry.file_name());
        if kind.is_dir() {
            std::fs::create_dir(&destination).map_err(|e| e.to_string())?;
            copy_module_files(&entry.path(), &destination)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), destination).map_err(|e| e.to_string())?;
        } else {
            return Err("module bundle contains a link or special file".into());
        }
    }
    Ok(())
}

pub(crate) fn module_directory() -> Result<PathBuf, String> {
    if let Some(value) = std::env::var_os("ONSTATE_MODULE_DIR") {
        let path = PathBuf::from(value);
        if !path.is_absolute() {
            return Err("ONSTATE_MODULE_DIR must be absolute".into());
        }
        return Ok(path);
    }
    Ok(private::national_data_dir(genesis::core_const::CHAIN_ID)?.join("modules"))
}
pub(crate) fn valid_id(id: &str) -> bool {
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
pub(crate) fn validate_description(value: &ModuleDescription) -> Result<(), String> {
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
    Ok(())
}
fn route_keys(routes: &[RouteDescription]) -> Result<BTreeSet<(String, String)>, String> {
    let mut keys = BTreeSet::new();
    for route in routes {
        if !matches!(route.group.as_str(), "auth" | "admin" | "public" | "app" | "recipient")
            || !route.path.starts_with("/api/")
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

fn read_description(path: &Path) -> Result<ModuleDescription, String> {
    let mut child = ModuleProcess(
        Command::new(path)
            .arg("--describe")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?,
    );
    let stdout = child
        .stdout
        .take()
        .ok_or("module description pipe missing")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .take(1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
            .map_err(|e| e.to_string())
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err("module description timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let bytes = reader
        .join()
        .map_err(|_| "module description reader failed")??;
    if !status.success() || bytes.len() > 1024 * 1024 {
        return Err("module description failed or exceeded limit".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("invalid module description: {e}"))
}
fn verify_frontend(directory: &Path, module: &ModuleDescription) -> Result<Frontend, String> {
    let metadata = std::fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("module frontend must be an actual directory".into());
    }
    let verify_asset = |name: &str| -> Result<String, String> {
        let script = directory.join(name);
        let metadata = std::fs::symlink_metadata(&script).map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err("module frontend must be a regular file".into());
        }
        let text = std::fs::read_to_string(script).map_err(|e| e.to_string())?;
        let line = text
            .lines()
            .next()
            .ok_or("module frontend header missing")?;
        let json = line
            .strip_prefix("/*onstate:")
            .and_then(|v| v.strip_suffix("*/"))
            .ok_or("module frontend header invalid")?;
        let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if value["id"] != module.id
            || value["version"] != module.version
            || value
                .get("interface_version")
                .or_else(|| value.get("interfaceVersion"))
                != Some(&serde_json::Value::from(module.interface_version))
        {
            return Err("module backend/frontend versions mismatch".into());
        }
        Ok(hex::encode(Sha256::digest(text.as_bytes())))
    };
    Ok(Frontend {
        directory: directory.to_owned(),
        script_hash: verify_asset("module.js")?,
        stylesheet_hash: verify_asset("module.css")?,
    })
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
    match remote
        .client
        .request(parts.method, target)
        .headers(headers)
        .body(bytes)
        .send()
        .await
    {
        Ok(response) => {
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
                Ok(bytes) => (status, headers, Body::from(bytes)).into_response(),
                Err(error) => {
                    tracing::warn!(module = %owner, error = %error, "module response failed");
                    api_error(StatusCode::BAD_GATEWAY, 1502, "module response unavailable")
                }
            }
        }
        Err(error) => {
            tracing::warn!(module = %owner, error = %error, "module request failed");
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

/// 旧显式维护入口由所属模块执行；启动宿主不调用这些维护命令。 / The old explicit maintenance entrance is executed by the affiliated module; the startup host does not call these maintenance commands.
pub(crate) fn run_module_command(
    id: &str,
    command: &str,
    database_url: &str,
) -> Result<(), String> {
    if !valid_id(id) {
        return Err("invalid module id".into());
    }
    let executable = module_directory()?
        .join(id)
        .join(format!("onstate-{id}{}", std::env::consts::EXE_SUFFIX));
    let description = read_description(&executable)?;
    validate_description(&description)?;
    if description.id != id {
        return Err("module identity mismatch".into());
    }
    let status = Command::new(executable)
        .arg(command)
        .env("DATABASE_URL", database_url)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("module maintenance failed".into())
    }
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
    module_fixtures!(shared);
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod composition_tests {
    use super::*;

    /// 两个真实HTTPS实例共享机构类型时，页面能力和入口同时保留。 / When two real HTTPS instances share the institutional type, the page capacity and entrance are retained at the same time.
    #[tokio::test]
    async fn same_institution_keeps_multiple_modules_and_instance_features() {
        let first = test_support::https_fixture("first").await;
        let second = test_support::https_fixture("second").await;
        let catalog = ModuleCatalog::new(None);
        for (fixture, caps) in [
            (
                &first,
                capability::CapabilitySet {
                    can_view_citizens: true,
                    ..capability::EMPTY
                },
            ),
            (
                &second,
                capability::CapabilitySet {
                    can_view_education: true,
                    ..capability::EMPTY
                },
            ),
        ] {
            let mut remotes = fixture.catalog.remotes.lock().unwrap();
            let remote = Arc::get_mut(&mut remotes[0]).unwrap();
            remote.description.capabilities.insert("FRG".into(), caps);
            remote.description.workspaces.insert(
                "FRG".into(),
                WorkspaceDeclaration {
                    kind: WorkspaceKind::Registry,
                    sections: Vec::new(),
                },
            );
            catalog.remotes.lock().unwrap().push(remotes[0].clone());
        }
        let caps = catalog.capabilities("FRG").unwrap();
        assert!(caps.can_view_citizens && caps.can_view_education);
        assert!(!caps.can_register_institutions && !caps.can_propose_legislation);
        assert!(catalog.capabilities("NJD").is_none());
        assert_eq!(catalog.workspace_ids("FRG"), vec!["first", "second"]);
        let membership = crate::chain_runtime::ActiveMembership {
            owner: crate::chain_runtime::EntityPallet::Public,
            institution_code: *b"FRG\0", cid_number: "fixture".into(), short_name: "测试注册局".into(),
            person_cid: crate::testing::person_cid(), role_code: "REGISTRAR".into(),
            role_name: "登记员".into(), town_code: vec![],
        };
        assert!(membership.permits_module(&catalog, Some("first")));
        assert!(membership.permits_module(&catalog, Some("second")));
        assert!(!membership.permits_module(&catalog, Some("judicial")));
        assert!(catalog.workspace_ids("NJD").is_empty());
        let workspace = crate::workspace::build_institution_workspace(
            &catalog,
            "FRG",
            Some("测试机构"),
            caps,
            vec!["first".into(), "instance_feature".into()],
        );
        assert_eq!(
            workspace.workspace_modules,
            vec!["first", "instance_feature", "second"]
        );
        assert_eq!(workspace.workspace_kind, WorkspaceKind::Registry);
        catalog.stop_all().unwrap();
    }
}
