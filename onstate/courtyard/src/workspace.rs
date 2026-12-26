//! 总统府工作台由链上中国宿主按模块请求独立启动。

mod appointments;
use nodeon::modules::{self, model::{ModuleBusiness, ModuleDescription, ModuleRoute}};

struct Courtyard;

#[async_trait::async_trait]
impl ModuleBusiness for Courtyard {
    fn describe(&self) -> ModuleDescription {
        let mut description = modules::describe_module(
            "courtyard", env!("CARGO_PKG_VERSION"), "frontend/courtyard_CourtyardWorkspace.tsx",
            &["CourtyardWorkspace"], self.routes(), vec![appointments::PURPOSE.into(), appointments::configuration::PURPOSE.into()], vec![], appointments::workspace,
        );
        description.frontend_workspace = Some("CourtyardWorkspace".into());
        description
    }

    fn routes(&self) -> Vec<ModuleRoute> {
        appointments::routes()
    }

    async fn recheck_submit(
        &self, state: &nodeon::AppState, ctx: &nodeon::authentication::login::AdminAuthContext,
        session: &nodeon::transactions::session::ChainSignSession,
    ) -> Result<(), axum::response::Response> {
        if session.purpose == appointments::configuration::PURPOSE {
            return appointments::configuration::recheck(ctx, &session.call_data).await;
        }
        appointments::recheck_submit(state, ctx, session).await
    }

    async fn safe_to_resubmit(&self, session: &nodeon::transactions::session::ChainSignSession) -> bool {
        session.purpose == appointments::configuration::PURPOSE
    }

    async fn record_submit_failure(
        &self, db: &nodeon::Db, session: &nodeon::transactions::session::ChainSignSession,
        failure: modules::model::SubmitFailure,
    ) -> Result<bool, String> {
        if session.purpose == appointments::configuration::PURPOSE {
            return Ok(false);
        }
        appointments::record_failure(db, session, failure)
    }

    async fn commit_projection(
        &self, db: &nodeon::Db, session: &nodeon::transactions::session::ChainSignSession,
        lease: &nodeon::transactions::session::SessionLease, finalized: &nodeon::chain_submit::FinalizedChainSubmit,
        _: Option<&nodeon::chain_identity::FinalizedCitizenIdentity>,
    ) -> Result<Option<serde_json::Value>, axum::response::Response> {
        if session.purpose == appointments::configuration::PURPOSE {
            return nodeon::transactions::handler::commit_projection(db, session, lease, &finalized.tx_hash, |_| Ok(None))
                .map_err(|error| {
                    tracing::error!(%error, "finalized business projection retained for recovery");
                    nodeon::api_error(axum::http::StatusCode::INTERNAL_SERVER_ERROR, 1004, "链上交易已完成，本地投影尚未完成，会话已保留")
                });
        }
        appointments::commit_receipt(db, session, lease, finalized)
    }
}

fn main() {
    onstate::serve_modules(Some(std::sync::Arc::new(Courtyard)), Vec::new);
}

#[cfg(test)]
#[path = "../tests/appointments.rs"]
mod tests;
