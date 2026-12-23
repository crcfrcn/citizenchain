//! 私权机构工作台的本地路由。机构权限以已核验会话与当前机构为准。

mod orgs;
pub use orgs::allows;

use axum::{Router, middleware};
use nodeon::{AppState, ApplicationAudience};

pub const ID: &str = "private";
pub const WORKBENCH: &str = "/workbench";

pub fn router(state: AppState) -> Router {
    let audience = ApplicationAudience::Private;
    let business = nodeon::institution_routes(orgs::routes(), state.clone());
    let routes = nodeon::application_auth(audience)
        .route("/api/public/cid/labels", nodeon::institution_labels())
        .merge(business);
    nodeon::application_routes(routes, state.clone(), audience)
        .layer(middleware::from_fn_with_state(state, orgs::own_institution))
}

#[cfg(test)]
#[path = "../tests/workspace.rs"]
mod tests;
