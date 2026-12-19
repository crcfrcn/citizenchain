//! 个人及机构共用的公民付收款后台。

use axum::{
    response::Response,
    routing::{get, post},
};
use onstate::modules::{
    self,
    model::{ModuleBusiness, ModuleDescription, ModuleRoute},
};
use onstate::{
    authentication::login::AdminAuthContext, transactions::session::ChainSignSession, AppState,
};
use std::sync::Arc;

mod access;
mod agreements;
mod chain;
mod projects;
mod receipts;

struct CitizenPay;

#[async_trait::async_trait]
impl ModuleBusiness for CitizenPay {
    fn describe(&self) -> ModuleDescription {
        modules::describe_module(
            "citizenpay",
            env!("CARGO_PKG_VERSION"),
            "frontend/panel.tsx",
            &["CitizenPayPanel"],
            self.routes(),
            vec![agreements::TERMINATE.into()],
            vec![],
            |_| None,
        )
    }

    fn routes(&self) -> Vec<ModuleRoute> {
        vec![
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/payout/quote",
                &["POST"],
                post(chain::payout_quote),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/payout/review",
                &["POST"],
                post(chain::payout_review),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/payout/prepare",
                &["POST"],
                post(chain::payout_prepare),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/payout/pack",
                &["POST"],
                post(chain::payout_pack),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/payout/submit",
                &["POST"],
                post(chain::payout_submit),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/payout/status",
                &["POST"],
                post(chain::payout_status),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/orgout/prepare",
                &["POST"],
                post(chain::orgout_prepare),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/orgout/pack",
                &["POST"],
                post(chain::orgout_pack),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/orgout/submit",
                &["POST"],
                post(chain::orgout_submit),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/orgout/status",
                &["POST"],
                post(chain::orgout_status),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/orgout/proposal",
                &["POST"],
                post(chain::orgout_proposal),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/context",
                &["GET"],
                get(projects::context),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/projects",
                &["GET", "POST"],
                get(projects::list).post(projects::save),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/projects/{id}/request",
                &["POST"],
                post(projects::request),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/receipts",
                &["GET"],
                get(receipts::list),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/agreements",
                &["GET"],
                get(agreements::list),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/agreements/{id}",
                &["GET"],
                get(agreements::detail),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/citizenpay/agreements/{id}/terminate",
                &["POST"],
                post(agreements::terminate),
            ),
        ]
    }

    fn spawn_workers(&self, state: &AppState) {
        receipts::start(state.clone());
    }

    fn validate_submit_context(&self, session: &ChainSignSession) -> Result<(), String> {
        agreements::validate_session(session)
    }

    async fn recheck_submit(
        &self,
        state: &AppState,
        ctx: &AdminAuthContext,
        session: &ChainSignSession,
    ) -> Result<(), Response> {
        agreements::recheck(state, ctx, session).await
    }

    async fn safe_to_resubmit(&self, session: &ChainSignSession) -> bool {
        agreements::target_pending(session).await
    }
}

fn main() {
    onstate::run_backend(Some(Arc::new(CitizenPay)));
}

#[cfg(test)]
#[path = "../tests/module.rs"]
mod tests;
