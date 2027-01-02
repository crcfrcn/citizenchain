//! 机构管理工作台的本地路由。机构权限以已核验会话与当前机构为准。

mod orgs;
pub mod staff;
pub use orgs::allows;

use axum::{Router, middleware};
use nodeon::{AppState, ApplicationAudience};

pub const ID: &str = "private";
pub const WORKBENCH: &str = "/workbench";

pub fn router(state: AppState, catalog: staff::Catalog) -> Router {
    let audience = ApplicationAudience::Private;
    let business = nodeon::institution_routes(orgs::routes().merge(staff::routes(catalog)), state.clone());
    let routes = nodeon::onauth::qr_router()
        .merge(nodeon::admin_session_routes())
        .merge(nodeon::authentication::passkey::router())
        .route("/api/node/cid/labels", nodeon::institution_labels())
        .merge(business);
    nodeon::application_routes(routes, state.clone(), audience)
        .layer(middleware::from_fn(orgs::own_institution))
}

#[cfg(test)]
#[path = "../tests/workspace.rs"]
mod tests;
