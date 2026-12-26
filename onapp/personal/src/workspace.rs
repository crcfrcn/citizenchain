//! 个人应用的本地后端入口。

#[path = "session.rs"]
mod session;

use axum::{routing::{get, post}, Router};
use nodeon::{ApplicationAudience, AppState};

pub(crate) const ID: &str = "personal";

pub(crate) fn allows(method: &str, path: &str) -> bool {
    nodeon::onauth::allows(method, path) || matches!((method, path),
        ("GET", "/api/onapp/personal/auth/check") | ("POST", "/api/onapp/personal/auth/logout"))
}

pub(crate) fn router(state: AppState) -> Router {
    let routes = Router::new()
        .route("/api/onapp/personal/auth/check", get(session::check))
        .route("/api/onapp/personal/auth/logout", post(session::logout))
        .merge(nodeon::onauth::qr_router());
    nodeon::application_routes(routes, state, ApplicationAudience::Personal)
}
