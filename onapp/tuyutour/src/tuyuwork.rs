//! 只公开旅行团员工工作台需要的原版查询及订单动作。
use crate::runtime::{OPERATOR, Site};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
pub use frappehost::session::Call;
use frappehost::{
    host::{Http, HttpError, fail, forward},
    session::Reply,
};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn valid_employee(name: &str) -> bool {
    frappehost::session::valid_employee(name)
        && !name.eq_ignore_ascii_case(OPERATOR)
        && !name.eq_ignore_ascii_case("tuyu-system-administrator@localhost")
}

pub fn authorize(input: &Value, _can_charge: bool) -> Http<bool> {
    let input: Call = serde_json::from_value(input.clone()).map_err(|_| invalid())?;
    allowed(&input)
}

fn id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn allowed(input: &Call) -> Http<bool> {
    let path = input.path.split('/').collect::<Vec<_>>();
    let query: &[&str] = match path.as_slice() {
        ["", "api", "v1", "admin", "products"] => &["offset", "limit"],
        ["", "api", "v1", "availability", "slots"] => &["productId", "limit"],
        ["", "api", "v1", "admin", "bookings"] => &[
            "search",
            "status",
            "productId",
            "dateFrom",
            "dateTo",
            "offset",
            "limit",
        ],
        ["", "api", "v1", "bookings", booking]
        | ["", "api", "v1", "bookings", booking, "items" | "travelers"]
            if id(booking) =>
        {
            &[]
        }
        [
            "",
            "api",
            "v1",
            "admin",
            "bookings",
            booking,
            "confirm" | "cancel",
        ] if id(booking) => {
            if input.method != "POST" || !input.query.is_empty() {
                return Err(invalid());
            }
            let body = input
                .body
                .as_ref()
                .and_then(Value::as_object)
                .ok_or_else(invalid)?;
            if !body.iter().all(|(key, value)| {
                key == "note"
                    && (value.is_null()
                        || value
                            .as_str()
                            .is_some_and(|note| note.len() <= 2000 && !note.contains('\0')))
            }) {
                return Err(invalid());
            }
            return Ok(true);
        }
        _ => return Err(fail(StatusCode::FORBIDDEN, "员工端没有该旅行团接口")),
    };
    if input.method != "GET"
        || input.body.is_some()
        || !input.query.iter().all(|(key, value)| {
            query.contains(&key.as_str())
                && value.len() <= 200
                && !value.chars().any(char::is_control)
                && match key.as_str() {
                    "offset" => value.parse::<u32>().is_ok(),
                    "limit" => value.parse::<u32>().is_ok_and(|n| n > 0 && n <= 100),
                    "productId" => id(value),
                    _ => true,
                }
        })
    {
        return Err(invalid());
    }
    Ok(false)
}

pub struct Employee {
    site: Arc<Site>,
    cookie: String,
}

impl Employee {
    pub(crate) fn new(site: Arc<Site>, cookie: String) -> Self {
        Self { site, cookie }
    }

    pub async fn perform(&self, input: Call) -> Http<Reply> {
        allowed(&input)?;
        let mut url = self.site.public.clone();
        url.set_path(&input.path);
        if !input.query.is_empty() {
            url.query_pairs_mut().extend_pairs(&input.query);
        }
        let mut path = url.path().to_owned();
        if let Some(query) = url.query() {
            path.push('?');
            path.push_str(query);
        }
        let request = Request::builder()
            .method(input.method.as_str())
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(
                input
                    .body
                    .map_or_else(Body::empty, |value| Body::from(value.to_string())),
            )
            .map_err(|_| invalid())?;
        let response = forward(
            &self.site.client,
            &self.site.origin,
            &self.site.public,
            Some(&self.cookie),
            request,
        )
        .await?;
        let status = response.status();
        if !status.is_success() {
            return Ok(Reply {
                status: status.as_u16(),
                body: json!({"message":"Voyant 无法完成该旅行团操作"}).to_string(),
            });
        }
        let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "Voyant 员工回执过大"))?;
        let body = String::from_utf8(bytes.to_vec())
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "Voyant 员工回执无效"))?;
        Ok(Reply {
            status: status.as_u16(),
            body,
        })
    }
}

fn invalid() -> HttpError {
    fail(StatusCode::BAD_REQUEST, "旅行团请求参数无效")
}
