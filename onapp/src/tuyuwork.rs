//! 途遇模块共用的配对校验和 Odoo HTTPS 转发。

use axum::{
    Json,
    body::to_bytes,
    extract::Request,
    http::{
        StatusCode,
        header::{self, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE},
    },
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

pub type HttpError = (StatusCode, Json<Value>);
pub type Http<T> = Result<T, HttpError>;
pub fn fail(code: StatusCode, message: impl Into<String>) -> HttpError {
    (code, Json(json!({"message": message.into()})))
}

pub async fn forward(
    client: &reqwest::Client,
    origin: &reqwest::Url,
    public: &reqwest::Url,
    sid: Option<&str>,
    request: Request,
) -> Http<Response> {
    let (parts, body) = request.into_parts();
    let mut target = origin.clone();
    target.set_path(parts.uri.path());
    target.set_query(parts.uri.query());
    let bytes = to_bytes(body, 16 * 1024 * 1024)
        .await
        .map_err(|_| fail(StatusCode::PAYLOAD_TOO_LARGE, "请求过大"))?;
    let mut headers = parts.headers;
    for name in [
        HOST,
        COOKIE,
        ORIGIN,
        header::CONNECTION,
        header::CONTENT_LENGTH,
        header::TRANSFER_ENCODING,
        header::AUTHORIZATION,
        header::UPGRADE,
        header::REFERER,
        header::ACCEPT_ENCODING,
    ] {
        headers.remove(name);
    }
    for field in [
        "x-forwarded-host",
        "x-forwarded-proto",
        "x-forwarded-for",
        "forwarded",
    ] {
        headers.remove(field);
    }
    let authority = public.authority();
    let mut call = client
        .request(parts.method, target)
        .headers(headers)
        .header("x-forwarded-host", authority)
        .header("x-forwarded-proto", "https")
        .header(ORIGIN, public.origin().ascii_serialization())
        .body(bytes);
    if let Some(sid) = sid {
        call = call.header(COOKIE, sid);
    }
    let upstream = call
        .send()
        .await
        .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用站点未响应"))?;
    let status = upstream.status();
    let mut headers = upstream.headers().clone();
    for name in [
        SET_COOKIE,
        header::CONNECTION,
        header::TRANSFER_ENCODING,
        header::UPGRADE,
    ] {
        headers.remove(name);
    }
    if let Some(mut redirect) = headers
        .get(LOCATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|location| reqwest::Url::parse(location).ok())
        .filter(|redirect| redirect.origin() == origin.origin())
    {
        redirect
            .set_host(public.host_str())
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用跳转地址无效"))?;
        redirect
            .set_port(public.port())
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用跳转端口无效"))?;
        headers.insert(
            LOCATION,
            redirect
                .as_str()
                .parse()
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用跳转地址无效"))?,
        );
    }
    let body = upstream
        .bytes()
        .await
        .map_err(|_| fail(StatusCode::BAD_GATEWAY, "应用响应读取失败"))?;
    Ok((status, headers, body).into_response())
}

pub fn valid_employee(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 140
        && !name.chars().any(char::is_control)
        && !["administrator", "guest"]
            .iter()
            .any(|user| name.eq_ignore_ascii_case(user))
}
