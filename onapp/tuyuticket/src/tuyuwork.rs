//! 用员工原版账号核验活动及验票名单，仅代理该名单允许的验票操作。
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
pub use frappehost::session::Call;
use frappehost::{
    host::{Http, HttpError, fail},
    session::Reply,
};
use serde_json::{Value, json};
use std::sync::Arc;

use crate::runtime::{ADMIN, Site};

pub fn valid_employee(name: &str) -> bool {
    frappehost::session::valid_employee(name) && !name.eq_ignore_ascii_case(ADMIN)
}

pub struct Employee {
    site: Arc<Site>,
    token: String,
}

pub fn authorize(input: &Value, _can_charge: bool) -> Http<bool> {
    let call: Call = serde_json::from_value(input.clone()).map_err(|_| invalid())?;
    Ok(matches!(route(&call)?, Route::Change(_, _, _, _)))
}

enum Route<'a> {
    Events,
    Lists,
    Attendees(&'a str, &'a str),
    Attendee(&'a str, &'a str, &'a str),
    Change(&'a str, &'a str, &'a str, bool),
}

fn number(value: &str) -> bool {
    value.parse::<u64>().is_ok_and(|number| number > 0)
        && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn code(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 140
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn route(call: &Call) -> Http<Route<'_>> {
    let path = call.path.split('/').collect::<Vec<_>>();
    if call.method == "GET" && call.body.is_none() {
        if !call.query.iter().all(|(key, value)| match key.as_str() {
            "page" => number(value),
            "per_page" => value
                .parse::<u32>()
                .is_ok_and(|size| size > 0 && size <= 100),
            "query" => value.len() <= 150 && !value.chars().any(char::is_control),
            _ => false,
        }) {
            return Err(invalid());
        }
        return match path.as_slice() {
            ["", "api", "events"] => Ok(Route::Events),
            ["", "api", "events", event, "check-in-lists"] if number(event) => Ok(Route::Lists),
            [
                "",
                "api",
                "events",
                event,
                "check-in-lists",
                list,
                "attendees",
            ] if number(event) && number(list) => Ok(Route::Attendees(event, list)),
            [
                "",
                "api",
                "events",
                event,
                "check-in-lists",
                list,
                "attendees",
                attendee,
            ] if number(event) && number(list) && code(attendee) && call.query.is_empty() => {
                Ok(Route::Attendee(event, list, attendee))
            }
            _ => Err(denied()),
        };
    }
    match path.as_slice() {
        [
            "",
            "api",
            "events",
            event,
            "check-in-lists",
            list,
            "attendees",
            attendee,
            "check-in",
        ] if call.method == "POST"
            && call.query.is_empty()
            && number(event)
            && number(list)
            && code(attendee) =>
        {
            let body = call
                .body
                .as_ref()
                .and_then(Value::as_object)
                .filter(|body| body.len() == 1)
                .ok_or_else(invalid)?;
            match body.get("action").and_then(Value::as_str) {
                Some("check-in") => Ok(Route::Change(event, list, attendee, true)),
                Some("check-out") => Ok(Route::Change(event, list, attendee, false)),
                _ => Err(invalid()),
            }
        }
        _ => Err(denied()),
    }
}

impl Employee {
    pub(crate) async fn login(site: Arc<Site>, name: &str, password: &str) -> Http<Self> {
        let token = site.login(name, password).await?;
        let employee = Self { site, token };
        let profile = employee.send(Method::GET, "/api/users/me", None).await?;
        if profile.status != 200
            || !profile.value["data"]["email"]
                .as_str()
                .is_some_and(|email| email.eq_ignore_ascii_case(name))
        {
            return Err(fail(StatusCode::UNAUTHORIZED, "账号与配对授权不符"));
        }
        Ok(employee)
    }

    pub async fn perform(&self, call: Call) -> Http<Reply> {
        // 只将所属活动和已授权名单的数据交给分机，名单短码留在进程内。
        let result = match route(&call)? {
            Route::Events | Route::Lists => {
                let path = call.path;
                let mut url =
                    reqwest::Url::parse("https://ticket.invalid").map_err(|_| invalid())?;
                url.set_path(&path);
                if !call.query.is_empty() {
                    url.query_pairs_mut().extend_pairs(&call.query);
                }
                let mut response = self.send(Method::GET, &target(&url), None).await?;
                if path.ends_with("/check-in-lists") {
                    if let Some(rows) = response.value["data"].as_array_mut() {
                        for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                            row.remove("short_id");
                        }
                    }
                }
                response
            }
            Route::Attendees(event, list)
            | Route::Attendee(event, list, _)
            | Route::Change(event, list, _, _) => {
                let details = self
                    .send(
                        Method::GET,
                        &format!("/api/events/{event}/check-in-lists/{list}"),
                        None,
                    )
                    .await?;
                if details.status != 200 {
                    return Ok(details.reply());
                }
                let secret = details.value["data"]["short_id"]
                    .as_str()
                    .filter(|value| code(value))
                    .ok_or_else(unavailable)?;
                let base = format!("/api/public/check-in-lists/{secret}");
                match route(&call)? {
                    Route::Attendees(..) => {
                        let mut url =
                            reqwest::Url::parse("https://ticket.invalid").map_err(|_| invalid())?;
                        url.set_path(&format!("{base}/attendees"));
                        if !call.query.is_empty() {
                            url.query_pairs_mut().extend_pairs(&call.query);
                        }
                        self.send(Method::GET, &target(&url), None).await?
                    }
                    Route::Attendee(_, _, attendee) => self.attendee(&base, attendee).await?,
                    Route::Change(_, _, attendee, check_in) => {
                        self.change(&base, attendee, check_in).await?
                    }
                    _ => return Err(denied()),
                }
            }
        };
        Ok(result.reply())
    }

    async fn attendee(&self, base: &str, attendee: &str) -> Http<ReplyBody> {
        // 单票接口只返回人员资料。名单查询同时带该名单的当前验票记录。
        let mut url = reqwest::Url::parse("https://ticket.invalid").map_err(|_| invalid())?;
        url.set_path(&format!("{base}/attendees"));
        url.query_pairs_mut()
            .append_pair("query", attendee)
            .append_pair("per_page", "100");
        let result = self.send(Method::GET, &target(&url), None).await?;
        if result.status != 200 {
            return Ok(result);
        }
        let matched = result.value["data"]
            .as_array()
            .ok_or_else(unavailable)?
            .iter()
            .find(|row| row["public_id"] == attendee);
        Ok(match matched {
            Some(row) => ReplyBody { status: 200, value: json!({"data":row}) },
            None => ReplyBody { status: 404, value: json!({"message":"该票不在当前验票名单"}) },
        })
    }

    async fn change(&self, base: &str, attendee: &str, check_in: bool) -> Http<ReplyBody> {
        let current = self.attendee(base, attendee).await?;
        if current.status != 200 || current.value["data"]["public_id"] != attendee {
            return Ok(current);
        }
        let reply = if check_in {
            self.send(
                Method::POST,
                &format!("{base}/check-ins"),
                Some(json!({"attendees":[{"public_id":attendee,"action":"check-in"}]})),
            )
            .await?
        } else {
            let Some(code) = current.value["data"]["check_in"]["short_id"]
                .as_str()
                .filter(|value| code(value))
            else {
                return Ok(ReplyBody {
                    status: 409,
                    value: json!({"message":"该票当前没有验票记录"}),
                });
            };
            self.send(Method::DELETE, &format!("{base}/check-ins/{code}"), None)
                .await?
        };
        if !(200..300).contains(&reply.status) {
            return Ok(reply);
        }
        if reply.value["errors"]
            .as_object()
            .is_some_and(|errors| !errors.is_empty())
        {
            return Ok(ReplyBody {
                status: 409,
                value: json!({"message":"原版验票拒绝了该票"}),
            });
        }
        self.attendee(base, attendee).await
    }

    async fn send(&self, method: Method, path: &str, body: Option<Value>) -> Http<ReplyBody> {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .map_err(|_| invalid())?;
        let response = self.site.api(request, Some(&self.token)).await?;
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .map_err(|_| unavailable())?;
        let value = if status == 204 {
            Value::Null
        } else if (200..300).contains(&status) {
            serde_json::from_slice(&bytes).map_err(|_| unavailable())?
        } else {
            json!({"message":"原版票务无法完成该操作"})
        };
        Ok(ReplyBody { status, value })
    }
}

fn target(url: &reqwest::Url) -> String {
    match url.query() {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().to_owned(),
    }
}

struct ReplyBody {
    status: u16,
    value: Value,
}
impl ReplyBody {
    fn reply(self) -> Reply {
        Reply {
            status: self.status,
            body: self.value.to_string(),
        }
    }
}

fn denied() -> HttpError {
    fail(StatusCode::FORBIDDEN, "员工端没有该票务接口")
}

fn invalid() -> HttpError {
    fail(StatusCode::BAD_REQUEST, "票务请求参数无效")
}

fn unavailable() -> HttpError {
    fail(StatusCode::BAD_GATEWAY, "原版票务回执无效")
}
