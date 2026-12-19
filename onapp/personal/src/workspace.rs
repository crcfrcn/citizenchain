//! 个人应用的本地后端入口。

#[path = "session.rs"]
mod session;

use axum::{routing::{get, post}, Router};
use onstate::{ApplicationAudience, AppState};

pub(crate) const ID: &str = "personal";

pub(crate) fn allows(method: &str, path: &str) -> bool {
    matches!((method, path),
        ("GET", "/api/admin/auth/qr/result" | "/api/personal/auth/check")
        | ("POST", "/api/admin/auth/qr/sign-request" | "/api/admin/auth/qr/complete" | "/api/personal/auth/logout"))
}

pub(crate) fn router(state: AppState) -> Router {
    let routes = Router::new()
        .route("/api/personal/auth/check", get(session::check))
        .route("/api/personal/auth/logout", post(session::logout))
        .merge(onstate::application_auth(ApplicationAudience::Personal));
    onstate::application_routes(routes, state, ApplicationAudience::Personal)
}
