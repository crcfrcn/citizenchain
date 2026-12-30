//! 分机只执行已声明的 ERPNext 列表查询和草稿创建，单据权限由原版岗位检查。
use axum::http::StatusCode;
pub use frappehost::session::{Call, valid_employee};
use frappehost::{
    host::{Http, fail},
    session::{Reply, Session},
};
use reqwest::{Client, Method, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SALES: &str = "/api/resource/Sales Order";
const STOCK: &str = "/api/resource/Stock Entry";
const PAGE: u32 = 30;

pub fn labels() -> Value {
    json!({"account":"ERPNext 员工账号","basic":"按 ERPNext 岗位授权"})
}

fn invalid() -> frappehost::host::HttpError {
    fail(StatusCode::BAD_REQUEST, "厂家业务请求参数无效")
}

fn key(value: &str) -> bool {
    !value.trim().is_empty() && value.chars().count() <= 140 && !value.chars().any(char::is_control)
}

fn quantity(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    company: String,
    customer: String,
    delivery_date: String,
    item_code: String,
    warehouse: Option<String>,
    qty: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stock {
    company: String,
    item_code: String,
    t_warehouse: String,
    qty: f64,
}

fn draft(input: &Call) -> Http<Value> {
    if !input.query.is_empty() {
        return Err(invalid());
    }
    let value = input.body.as_ref().ok_or_else(invalid)?;
    if input.path == SALES {
        let order = Order::deserialize(value).map_err(|_| invalid())?;
        let date = order.delivery_date.as_bytes();
        if ![&order.company, &order.customer, &order.item_code]
            .into_iter()
            .all(|value| key(value))
            || order.warehouse.as_deref().is_some_and(|warehouse| !key(warehouse))
            || !quantity(order.qty)
            || date.len() != 10
            || !date.iter().enumerate().all(|(i, byte)| {
                if [4, 7].contains(&i) {
                    *byte == b'-'
                } else {
                    byte.is_ascii_digit()
                }
            })
        {
            return Err(invalid());
        }
        let mut item = json!({"item_code":order.item_code,"qty":order.qty,"delivery_date":order.delivery_date});
        if let Some(warehouse) = order.warehouse {
            item["warehouse"] = json!(warehouse);
        }
        return Ok(json!({
            "company":order.company, "customer":order.customer, "delivery_date":order.delivery_date,
            "items":[item],
        }));
    }
    let stock = Stock::deserialize(value).map_err(|_| invalid())?;
    if ![&stock.company, &stock.item_code, &stock.t_warehouse]
        .into_iter()
        .all(|value| key(value))
        || !quantity(stock.qty)
    {
        return Err(invalid());
    }
    Ok(json!({
        "company":stock.company, "stock_entry_type":"Material Receipt", "purpose":"Material Receipt",
        "items":[{"item_code":stock.item_code,"qty":stock.qty,"t_warehouse":stock.t_warehouse}],
    }))
}

fn resource(path: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match path {
        "/api/resource/Item" => (
            "item_code",
            &["name", "item_code", "item_name", "stock_uom"],
        ),
        "/api/resource/Bin" => (
            "item_code",
            &["name", "item_code", "warehouse", "actual_qty", "stock_uom"],
        ),
        SALES => (
            "name",
            &[
                "name",
                "customer",
                "status",
                "currency",
                "grand_total",
                "delivery_date",
            ],
        ),
        STOCK => (
            "name",
            &["name", "stock_entry_type", "posting_date", "docstatus"],
        ),
        "/api/resource/Company" => ("name", &["name"]),
        "/api/resource/Customer" => ("customer_name", &["name", "customer_name"]),
        "/api/resource/Warehouse" => ("name", &["name", "warehouse_name", "company", "is_group"]),
        _ => return None,
    })
}

fn list(input: &Call) -> Http<BTreeMap<String, String>> {
    let (field, fields) =
        resource(&input.path).ok_or_else(|| fail(StatusCode::FORBIDDEN, "员工端没有该厂家接口"))?;
    if input.body.is_some()
        || input
            .query
            .keys()
            .any(|key| !matches!(key.as_str(), "start" | "search"))
    {
        return Err(invalid());
    }
    let start = input
        .query
        .get("start")
        .map_or(Ok(0), |start| start.parse::<u32>())
        .map_err(|_| invalid())?;
    let mut query = BTreeMap::from([
        ("fields".into(), json!(fields).to_string()),
        ("limit_start".into(), start.to_string()),
        ("limit_page_length".into(), PAGE.to_string()),
        ("order_by".into(), "name asc".into()),
    ]);
    let mut filters = Vec::new();
    if let Some(term) = input.query.get("search") {
        if !key(term) {
            return Err(invalid());
        }
        filters.push(json!([field, "like", format!("%{}%", term.trim())]));
    }
    if input.path == "/api/resource/Warehouse" {
        filters.push(json!(["is_group", "=", 0]));
    }
    if !filters.is_empty() {
        query.insert("filters".into(), json!(filters).to_string());
    }
    Ok(query)
}

fn post(input: &Call) -> bool {
    input.method == "POST" && matches!(input.path.as_str(), SALES | STOCK)
}

pub fn authorize(value: &Value) -> Http<bool> {
    let input = Call::deserialize(value).map_err(|_| invalid())?;
    if post(&input) {
        draft(&input).map(|_| true)
    } else if input.method == "GET" {
        list(&input).map(|_| false)
    } else {
        Err(fail(StatusCode::FORBIDDEN, "员工端没有该厂家接口"))
    }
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
        Session::login(client, origin, public, name, password)
            .await
            .map(Self)
            .map_err(|error| fail(StatusCode::UNAUTHORIZED, error))
    }

    pub async fn perform(&self, input: Call) -> Http<Reply> {
        let (method, query, body) = if post(&input) {
            (Method::POST, BTreeMap::new(), Some(draft(&input)?))
        } else if input.method == "GET" {
            (Method::GET, list(&input)?, None)
        } else {
            return Err(fail(StatusCode::FORBIDDEN, "员工端没有该厂家接口"));
        };
        self.0
            .send(method, &input.path, &query, body.as_ref())
            .await
            .map_err(|error| fail(StatusCode::BAD_GATEWAY, error))
    }
}
