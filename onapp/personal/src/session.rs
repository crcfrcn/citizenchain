//! 个人应用会话入口，底层会话校验与撤销由节点认证提供。

use axum::{
    extract::State,
    http::{HeaderMap, header::CACHE_CONTROL},
    response::{IntoResponse, Response},
    Json,
};
use onstate::{AppState, authentication::personal};
use serde_json::json;

pub(super) async fn check(State(app): State<AppState>, headers: HeaderMap) -> Response {
    let (identity, family_name, given_name) = match personal::session_details(&app, &headers).await {
        Ok(result) => result,
        Err(response) => return response,
    };
    ([(CACHE_CONTROL, "no-store")], Json(json!({
        "code": 0, "message": "ok",
        "data": {
            "cid": identity.cid,
            "wallet": identity.wallet,
            "mainWallet": identity.main_wallet,
            "genesisHash": identity.genesis_hash,
            "familyName": family_name,
            "givenName": given_name
        }
    }))).into_response()
}

pub(super) async fn logout(State(app): State<AppState>, headers: HeaderMap) -> Response {
    match personal::logout(&app, &headers) {
        Ok(()) => ([(CACHE_CONTROL, "no-store")], Json(json!({
            "code": 0, "message": "ok", "data": null
        }))).into_response(),
        Err(response) => response,
    }
}
