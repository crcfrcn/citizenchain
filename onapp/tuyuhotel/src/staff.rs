//! 仅放行前台分机使用的原版 Kamra 接口。具体房态、定价、入住和账务由 Kamra 处理。
use axum::http::StatusCode;
pub use frappehost::session::{Call, valid_employee};
use frappehost::{
    host::{Http, fail},
    session::{Reply, Session},
};
use reqwest::{Client, Method, Url};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PROPERTY: &str = "/api/method/kamra.api.my_properties";
const VALUE: &str = "/api/method/frappe.client.get_value";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scope {
    Institution,
    Property,
    Reservation,
    Room,
    Folio,
}

fn policy(input: &Call) -> Http<(Method, Scope)> {
    use Scope::*;
    let route = input.path.strip_prefix("/api/method/kamra.api.");
    let (method, scope) = match route {
        Some("my_properties" | "guest_search") => (Method::GET, Institution),
        Some("front_desk_snapshot" | "availability_calendar" | "booking_options") => {
            (Method::GET, Property)
        }
        Some("reservation_detail" | "get_folio") => (Method::GET, Reservation),
        Some("create_booking") => (Method::POST, Property),
        Some("check_in" | "check_out") => (Method::POST, Reservation),
        Some("set_housekeeping_status") => (Method::POST, Room),
        Some("add_folio_payment") => (Method::POST, Folio),
        _ => return Err(fail(StatusCode::FORBIDDEN, "员工端没有该酒店接口")),
    };
    // Frappe 表单参数允许指定 cmd，分机只接受本接口声明的业务路径。
    let unsafe_key = |key: &str| matches!(key, "cmd" | "sid" | "csrf_token");
    let valid = if method == Method::GET {
        input.body.is_none() && input.query.keys().all(|key| !unsafe_key(key))
    } else {
        input.query.is_empty()
            && input
                .body
                .as_ref()
                .and_then(Value::as_object)
                .is_some_and(|body| body.keys().all(|key| !unsafe_key(key)))
    };
    if input.method != method.as_str() || !valid {
        return Err(fail(StatusCode::BAD_REQUEST, "酒店请求参数或方法无效"));
    }
    Ok((method, scope))
}

pub fn authorize(input: &Value, can_charge: bool) -> Http<bool> {
    let input = serde_json::from_value(input.clone())
        .map_err(|_| fail(StatusCode::BAD_REQUEST, "酒店请求参数无效"))?;
    let (method, scope) = policy(&input)?;
    if scope == Scope::Folio && !can_charge {
        return Err(fail(StatusCode::FORBIDDEN, "当前员工没有收款权限"));
    }
    Ok(method == Method::POST)
}

pub struct Employee(Session);

impl Employee {
    pub async fn login(
        client: Client,
        origin: Url,
        public: String,
        name: &str,
        password: &str,
    ) -> Http<Self> {
        let session = Session::login(client, origin, public, name, password)
            .await
            .map_err(|error| fail(StatusCode::UNAUTHORIZED, error))?;
        Ok(Self(session))
    }

    pub async fn perform(&self, input: Call) -> Http<Reply> {
        let (method, scope) = policy(&input)?;
        if let Err((status, body)) = self.verify_scope(&input, scope).await {
            return Ok(Reply {
                status: status.as_u16(),
                body: body.0.to_string(),
            });
        }
        self.0
            .send(method, &input.path, &input.query, input.body.as_ref())
            .await
            .map_err(upstream)
    }

    async fn verify_scope(&self, input: &Call, scope: Scope) -> Http<()> {
        let field = |name: &str| -> Http<&str> {
            input
                .query
                .get(name)
                .map(String::as_str)
                .or_else(|| input.body.as_ref()?.get(name)?.as_str())
                .filter(|value| !value.is_empty() && value.len() <= 140)
                .ok_or_else(|| fail(StatusCode::BAD_REQUEST, "缺少酒店业务范围"))
        };
        let property = match scope {
            Scope::Institution => return Ok(()),
            Scope::Property => field("property")?.to_owned(),
            Scope::Reservation => {
                self.value("Reservation", field("reservation")?, "property")
                    .await?
            }
            Scope::Room => self.value("Room", field("room")?, "property").await?,
            Scope::Folio => {
                let reservation = self.value("Folio", field("folio")?, "reservation").await?;
                self.value("Reservation", &reservation, "property").await?
            }
        };
        let permitted = self
            .0
            .send(Method::GET, PROPERTY, &BTreeMap::new(), None)
            .await
            .map_err(upstream)?;
        if permitted.status != 200 {
            return Err(denied());
        }
        let result: Value =
            serde_json::from_str(&permitted.body).map_err(|_| upstream("门店回执格式无效"))?;
        if !result["message"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == property))
        {
            return Err(denied());
        }
        if let Ok(room) = field("room") {
            if scope != Scope::Room && self.value("Room", room, "property").await? != property {
                return Err(denied());
            }
        }
        if let Ok(room_type) = field("room_type") {
            if self.value("Room Type", room_type, "property").await? != property {
                return Err(denied());
            }
        }
        Ok(())
    }

    async fn value(&self, doctype: &str, name: &str, field: &str) -> Http<String> {
        let query = BTreeMap::from([
            ("doctype".into(), doctype.into()),
            ("fieldname".into(), field.into()),
            ("filters".into(), json!({"name":name}).to_string()),
        ]);
        let reply = self
            .0
            .send(Method::GET, VALUE, &query, None)
            .await
            .map_err(upstream)?;
        if reply.status != 200 {
            return Err(denied());
        }
        let value: Value =
            serde_json::from_str(&reply.body).map_err(|_| upstream("业务归属回执格式无效"))?;
        value["message"][field]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .ok_or_else(denied)
    }
}

fn denied() -> frappehost::host::HttpError {
    fail(StatusCode::FORBIDDEN, "账号无权操作该酒店记录")
}

fn upstream(error: &str) -> frappehost::host::HttpError {
    fail(StatusCode::BAD_GATEWAY, error)
}
