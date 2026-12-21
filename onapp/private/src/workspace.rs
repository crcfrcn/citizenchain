//! 私权机构工作台的本地路由。机构权限以已核验会话与当前机构为准。

mod orgs;
pub use orgs::allows;

use axum::{Router, middleware};
use onstate::{AppState, ApplicationAudience};

pub const ID: &str = "private";
pub const WORKBENCH: &str = "/workbench";

pub fn router(state: AppState) -> Router {
    let audience = ApplicationAudience::Private;
    let business = onstate::institution_routes(orgs::routes(), state.clone());
    let routes = onstate::application_auth(audience, state.clone())
        .route("/api/public/cid/labels", onstate::institution_labels())
        .merge(business);
    onstate::application_routes(routes, state.clone(), audience)
        .layer(middleware::from_fn_with_state(state, orgs::own_institution))
}

#[cfg(test)]
#[path = "../tests/workspace.rs"]
mod tests;
