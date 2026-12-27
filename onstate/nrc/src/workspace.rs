//! 声明链上中国国家储委会工作台，由宿主独立启动。

use nodeon::modules::{
    self,
    model::{ModuleBusiness, ModuleDescription, ModuleRoute},
};
use nodeon::workspace::{manifest::own_institution_sections, WorkspaceKind};
use std::sync::Arc;

struct Module;

#[async_trait::async_trait]
impl ModuleBusiness for Module {
    fn describe(&self) -> ModuleDescription {
        let mut description = modules::describe_module(
            "nrc",
            env!("CARGO_PKG_VERSION"),
            "frontend/nrc_NrcWorkspace.tsx",
            &["NrcWorkspace"],
            self.routes(),
            vec![nodeon::governance::purpose("nrc").into()],
            Vec::new(),
            |code| {
                // 宿主负责按链上任职与准确机构 CID 核验模块登录。
                (code == "NRC").then(|| {
                    let capabilities = modules::capability::base_capabilities(code);
                    (capabilities, WorkspaceKind::Public, own_institution_sections(capabilities))
                })
            },
        );
        description.frontend_workspace = Some("NrcWorkspace".into());
        description
    }

    fn routes(&self) -> Vec<ModuleRoute> {
        nodeon::governance::routes("nrc")
    }

    async fn recheck_submit(
        &self, state: &nodeon::AppState, ctx: &nodeon::authentication::login::AdminAuthContext,
        session: &nodeon::transactions::session::ChainSignSession,
    ) -> Result<(), axum::response::Response> {
        nodeon::governance::recheck(state, ctx, session).await
    }

    async fn commit_projection(
        &self, db: &nodeon::Db, session: &nodeon::transactions::session::ChainSignSession,
        lease: &nodeon::transactions::session::SessionLease, result: &nodeon::chain_submit::FinalizedChainSubmit,
        _: Option<&nodeon::chain_identity::FinalizedCitizenIdentity>,
    ) -> Result<Option<serde_json::Value>, axum::response::Response> {
        nodeon::governance::finalized(db, session, lease, result).await
    }
}

fn main() {
    onstate::serve_modules(Some(Arc::new(Module)), Vec::new);
}
