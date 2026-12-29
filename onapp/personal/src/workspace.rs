//! 个人应用的本地后端入口。

#[path = "session.rs"]
mod session;

use axum::{routing::{get, post}, Router};
use nodeon::{ApplicationAudience, AppState};

pub(crate) const ID: &str = "personal";

pub(crate) fn registration_routes(router: Router<crate::web::App>) -> Router<crate::web::App> {
    router
        .route("/api/onapp/personal/registration/prepare", post(session::prepare))
        .route("/api/onapp/personal/registration/approve", post(session::approve))
        .route("/api/onapp/personal/registration/main", post(session::main_sign))
        .route("/api/onapp/personal/registration/review", post(session::review))
        .route("/api/onapp/personal/registration/submit", post(session::submit))
        .route("/api/onapp/personal/registration/status/{id}", get(session::status))
}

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
