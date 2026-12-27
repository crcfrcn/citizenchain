//! 链上中国国家储委会独立模块，声明本机构的治理路由及授权。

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
    module_id: "nrc",
    institution_code: "NRC",
    purpose: "NRC_WORKSPACE_GOVERNANCE",
    operations: &[
        Kind::Transfer, Kind::SafetyFund, Kind::ReconciliationFund, Kind::PaymentSign,
        Kind::Destroy, Kind::Issuance, Kind::Upgrade, Kind::Vote, Kind::Grandpa,
    ],
};

struct Module;

#[async_trait::async_trait]
impl ModuleBusiness for Module {
    fn describe(&self) -> ModuleDescription {
        let mut description = modules::describe_module(
            GOVERNANCE.module_id,
            env!("CARGO_PKG_VERSION"),
            "frontend/nrc_NrcWorkspace.tsx",
            &["NrcWorkspace", "NrcPublicWorkspace"],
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
        description.frontend_workspace = Some("NrcWorkspace".into());
        description.signing = Some(GOVERNANCE.signing_declaration());
        description
    }

    fn routes(&self) -> Vec<ModuleRoute> {
        vec![
            ModuleRoute::new("public", "/api/onstate/nrc/governance/public", &["GET"],
                get(governance::public).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("public", "/api/onstate/nrc/governance/activation", &["POST"],
                post(governance::activate_role).layer(Extension(GOVERNANCE))).body_limit(16 * 1024),
            ModuleRoute::new("institution", "/api/onstate/nrc/governance/proposals", &["GET"],
                get(governance::list).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/nrc/governance/options", &["GET"],
                get(governance::options).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/nrc/governance/prepare", &["POST"],
                post(governance::prepare)
                    .layer::<_, std::convert::Infallible>(Extension(GOVERNANCE))
                    .layer(nodeon::upload_body_limit())).body_limit(nodeon::MAX_REQUEST_BYTES),
            ModuleRoute::new("institution", "/api/onstate/nrc/governance/recover", &["POST"],
                post(governance::restore).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/nrc/governance/grandpa", &["POST"],
                post(governance::key).layer(Extension(GOVERNANCE))),
            ModuleRoute::new("institution", "/api/onstate/nrc/governance/receipt", &["GET"],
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

        assert!(GOVERNANCE.allows_subject(GOVERNANCE.institution_code, "LN001-NRC0G-944805165-2026", false));
        assert!(!GOVERNANCE.allows_subject(GOVERNANCE.institution_code, "ZS001-PRC0E-016974075-2026", false));
        assert!(!GOVERNANCE.allows_subject(GOVERNANCE.institution_code, "LN001-NRC0G-944805165-2026", true));
        assert_eq!(serde_json::to_value(GOVERNANCE.operations).unwrap(),
            serde_json::json!(["transfer", "safety_fund", "reconciliation_fund", "payment_sign", "destroy", "issuance", "upgrade", "vote", "grandpa"]));
    }
}
