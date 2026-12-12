use axum::{
    extract::Extension,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use onchina::{api_error, authentication::personal::RecipientSession, ApiResponse};

pub async fn get(Extension(session): Extension<RecipientSession>) -> Response {
    match session {
        RecipientSession::Personal(data) => Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data,
        })
        .into_response(),
        RecipientSession::Institution(_) => {
            api_error(StatusCode::FORBIDDEN, 1003, "请从个人工作台查看本人资料")
        }
    }
}

#[cfg(test)]
#[path = "tests/profile.rs"]
mod tests;
