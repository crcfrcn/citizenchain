//! 链上中国省储委会独立模块，声明本机构的治理路由及授权。

use axum::{Extension, routing::{get, post}};
use nodeon::governance::Kind;
use nodeon::modules::{
    self,
    model::{ModuleBusiness, ModuleDescription, ModuleRoute},
};
use nodeon::workspace::{manifest::own_institution_sections, WorkspaceKind};
use onstate::governance::{self, Workspace};
use std::sync::Arc;

const GOVERNANCE: Workspace = Workspace {
    module_id: "prc",
    institution_code: "PRC",
    purpose: "PRC_WORKSPACE_GOVERNANCE",
    operations: &[
        Kind::Transfer, Kind::PaymentSign, Kind::Destroy, Kind::Issuance,
        Kind::Upgrade, Kind::Vote, Kind::Grandpa,
    ],
};

struct Module;

#[async_trait::async_trait]
impl ModuleBusiness for Module {
    fn describe(&self) -> ModuleDescription {
        let mut description = modules::describe_module(
            GOVERNANCE.module_id,
            env!("CARGO_PKG_VERSION"),
            "frontend/prc_PrcWorkspace.tsx",
            &["PrcWorkspace", "PrcPublicWorkspace"],
            self.routes(),
            vec![GOVERNANCE.purpose.into()],
            Vec::new(),
            |code| {
                // 宿主负责按链上任职与准确机构 CID 核验模块登录。
                (code == GOVERNANCE.institution_code).then(|| {
                    let capabilities = modules::capability::base_capabilities(code);
                    (capabilities, WorkspaceKind::Public, own_institution_sections(capabilities))
                })
            },
        );
        description.frontend_workspace = Some("PrcWorkspace".into());
        description.signing = Some(GOVERNANCE.signing_declaration());
        description
    }

    fn routes(&self) -> Vec<ModuleRoute> {
        vec![
            ModuleRoute::new("public", "/api/onstate/prc/governance/public", &["GET"],
                get(governance::public).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("public", "/api/onstate/prc/governance/activation", &["POST"],
                post(governance::activate_role).layer(Extension(GOVERNANCE))).body_limit(16 * 1024),
            ModuleRoute::new("institution", "/api/onstate/prc/governance/proposals", &["GET"],
                get(governance::list).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/prc/governance/options", &["GET"],
                get(governance::options).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/prc/governance/prepare", &["POST"],
                post(governance::prepare)
                    .layer::<_, std::convert::Infallible>(Extension(GOVERNANCE))
                    .layer(nodeon::upload_body_limit())).body_limit(nodeon::MAX_REQUEST_BYTES),
            ModuleRoute::new("institution", "/api/onstate/prc/governance/recover", &["POST"],
                post(governance::restore).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/prc/governance/grandpa", &["POST"],
                post(governance::key).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/prc/governance/receipt", &["GET"],
                get(governance::receipt).layer(Extension(GOVERNANCE))),
        ]
    }

    async fn recheck_submit(
        &self, state: &nodeon::AppState, ctx: &nodeon::authentication::login::AdminAuthContext,
        session: &nodeon::transactions::session::ChainSignSession,
    ) -> Result<(), axum::response::Response> {
        GOVERNANCE.recheck(state, ctx, session).await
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn governance_contract_uses_the_module_scope() {
        let description = Module.describe();
        modules::validate_description(&description).unwrap();
        let signing = description.signing.unwrap();
        assert_eq!(signing.receipt_purposes, [GOVERNANCE.purpose]);
        assert_eq!(signing.historical_ballot.unwrap().routes.len(), 3);
        assert_eq!(description.routes.len(), 8);
        assert_eq!(description.routes.iter().filter(|route| route.group == "public").count(), 2);

        assert!(GOVERNANCE.allows_subject(GOVERNANCE.institution_code, "ZS001-PRC0E-016974075-2026", false));
        assert!(!GOVERNANCE.allows_subject(GOVERNANCE.institution_code, "ZS001-PRB08-233384677-2026", false));
        assert!(!GOVERNANCE.allows_subject(GOVERNANCE.institution_code, "ZS001-PRC0E-016974075-2026", true));
        assert_eq!(serde_json::to_value(GOVERNANCE.operations).unwrap(),
            serde_json::json!(["transfer", "payment_sign", "destroy", "issuance", "upgrade", "vote", "grandpa"]));
    }
}
