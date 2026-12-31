//! 员工使用自己的 URY 会话。网关只开放分机所需的餐饮操作。

use crate::support::session::Session;
pub use crate::support::session::{Call, Reply, valid_employee};
use reqwest::{Client, Method, Url};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PROFILE: &str = "ury.ury_pos.api.getPosProfile";
const MENU: &str = "ury.ury_pos.api.getRestaurantMenu";
const ORDER: &str = "ury.ury.doctype.ury_order.ury_order.sync_order";
const PAYMENT: &str = "ury.ury.doctype.ury_order.ury_order.make_invoice";
const ROOMS: &str = "ury.ury_pos.api.getRoom";
const ORDER_TYPES: &str = "ury.ury_pos.api.get_select_field_options";

fn enabled_order_types(options: &Value) -> Vec<&str> {
    options
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["name"].as_str())
        .filter(|value| matches!(*value, "Dine In" | "Take Away" | "Delivery"))
        .collect()
}

#[derive(Clone)]
pub struct Employee {
    session: Session,
    profile: Value,
    customer: String,
    payment_mode: String,
}

impl Employee {
    pub async fn login(
        client: Client,
        origin: Url,
        public_origin: String,
        name: &str,
        password: &str,
    ) -> Result<Self, &'static str> {
        let session = Session::login(client, origin, public_origin, name, password)
            .await
            .map_err(|_| "餐饮员工账号、密码或站点不可用")?;
        let mut employee = Self {
            session,
            profile: Value::Null,
            customer: String::new(),
            payment_mode: String::new(),
        };
        employee.profile = employee.get(PROFILE, &BTreeMap::new()).await?;
        let profile = employee.profile["pos_profile"]
            .as_str()
            .ok_or("员工未分配餐饮收银配置")?;
        let response = employee
            .send(
                Method::GET,
                &format!("/api/resource/POS Profile/{profile}"),
                &BTreeMap::new(),
                None,
            )
            .await?;
        let settings: Value =
            serde_json::from_str(&response.body).map_err(|_| "收银配置回执无效")?;
        employee.customer = settings["data"]["customer"]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or("收银配置缺少默认顾客")?
            .to_owned();
        let modes = settings["data"]["payments"]
            .as_array()
            .ok_or("收银配置缺少付款方式")?;
        employee.payment_mode = modes
            .iter()
            .find(|row| row["default"] == 1 || row["default"] == true)
            .or_else(|| modes.first())
            .and_then(|row| row["mode_of_payment"].as_str())
            .filter(|mode| !mode.is_empty())
            .ok_or("收银配置缺少默认付款方式")?
            .to_owned();
        Ok(employee)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: &BTreeMap<String, String>,
        body: Option<&Value>,
    ) -> Result<Reply, &'static str> {
        self.session.send(method, path, query, body).await
    }

    async fn get(
        &self,
        name: &str,
        query: &BTreeMap<String, String>,
    ) -> Result<Value, &'static str> {
        let reply = self
            .send(Method::GET, &format!("/api/method/{name}"), query, None)
            .await?;
        let value: Value = serde_json::from_str(&reply.body).map_err(|_| "餐饮回执无效")?;
        if reply.status != 200 {
            return Err("员工无权读取该餐饮资料");
        }
        Ok(value.get("message").cloned().unwrap_or(Value::Null))
    }

    pub async fn perform(&self, call: Call) -> Result<Reply, &'static str> {
        let class = classify(&call).ok_or("员工端没有该餐饮接口")?;
        let profile = self.profile["pos_profile"]
            .as_str()
            .ok_or("员工有权使用的收银配置缺失")?;
        let branch = self.profile["branch"]
            .as_str()
            .ok_or("员工有权使用的分店缺失")?;
        let mut query = call.query;
        let mut body = call.body;
        if matches!(class, Action::Menu | Action::Order) {
            let order_type = match class {
                Action::Menu => query.get("order_type").map(String::as_str),
                _ => body.as_ref().and_then(|value| value["order_type"].as_str()),
            };
            if let Some(order_type) = order_type {
                let choices = self.get(ORDER_TYPES, &BTreeMap::new()).await?;
                if !enabled_order_types(&choices).contains(&order_type) {
                    return Err("门店未启用这个订单类型");
                }
            }
        }
        match class {
            Action::Profile => {
                if call.path != format!("/api/resource/POS Profile/{profile}") {
                    return Err("收银配置不属于当前员工");
                }
            }
            Action::Menu => {
                query.insert("pos_profile".into(), profile.into());
                if let Some(room) = query.get("room") {
                    self.check_room(room).await?;
                }
            }
            Action::List => {
                let payload = body.as_mut().ok_or("缺少桌台筛选条件")?;
                let filters = payload["filters"].as_array().ok_or("桌台筛选条件无效")?;
                let filter = filters
                    .first()
                    .and_then(Value::as_array)
                    .ok_or("桌台筛选条件无效")?;
                if filters.len() != 1 || filter.len() != 3 || filter[1] != "=" {
                    return Err("桌台筛选条件无效");
                }
                match payload["doctype"].as_str() {
                    Some("URY Room") if filter[0] == "branch" && filter[2] == branch => {
                        let rooms = self.get(ROOMS, &BTreeMap::new()).await?;
                        if rooms
                            .as_array()
                            .is_some_and(|rows| rows.iter().any(|row| row["name"].is_null()))
                        {
                            *payload = json!({"doctype":"URY Room","fields":["name","branch"],"filters":[["branch","=",branch]],"limit_page_length":1000});
                        } else {
                            return Ok(Reply {
                                status: 200,
                                body: json!({"message":rooms}).to_string(),
                            });
                        }
                    }
                    Some("URY Table") if filter[0] == "restaurant_room" => {
                        let room = filter[2].as_str().ok_or("餐厅房间无效")?.to_owned();
                        self.check_room(&room).await?;
                        *payload = json!({"doctype":"URY Table","fields":["name","restaurant_room","occupied","no_of_seats"],
                            "filters":[["restaurant_room","=",room],["branch","=",branch]],"limit_page_length":1000});
                    }
                    _ => return Err("桌台查询超出当前分店"),
                }
            }
            Action::Order | Action::Payment => {
                let data = body
                    .as_mut()
                    .and_then(Value::as_object_mut)
                    .ok_or("订单参数无效")?;
                data.insert("pos_profile".into(), json!(profile));
                data.insert("cashier".into(), self.profile["cashier"].clone());
                data.insert("owner".into(), self.profile["owner"].clone());
                if class == Action::Order {
                    data.insert("waiter".into(), self.profile["waiter"].clone());
                    data.insert("customer".into(), json!(self.customer));
                    // URY 保存草稿会建立占位收款行，使用 POS 配置的付款方式。
                    data.insert("mode_of_payment".into(), json!(self.payment_mode));
                    if data.get("last_invoice") != data.get("invoice") {
                        return Err("订单修改必须指向同一张原单");
                    }
                    let mut menu_query =
                        BTreeMap::from([("pos_profile".to_owned(), profile.to_owned())]);
                    for name in ["room", "order_type"] {
                        if let Some(value) = data.get(name).and_then(Value::as_str) {
                            menu_query.insert(name.into(), value.into());
                        }
                    }
                    if let Some(room) = menu_query.get("room") {
                        self.check_room(room).await?;
                    }
                    let menu = self.get(MENU, &menu_query).await?;
                    let prices = menu["items"].as_array().ok_or("餐饮菜单不可用")?;
                    for item in data
                        .get_mut("items")
                        .and_then(Value::as_array_mut)
                        .ok_or("订单缺少产品")?
                    {
                        if !item["qty"]
                            .as_f64()
                            .is_some_and(|qty| qty.is_finite() && qty > 0.0)
                        {
                            return Err("产品数量无效");
                        }
                        let price = prices
                            .iter()
                            .find(|entry| entry["item"] == item["item"])
                            .ok_or("订单含有当前菜单之外的产品")?;
                        item["rate"] = price["rate"].clone();
                        item["item_name"] = price["item_name"].clone();
                    }
                } else {
                    let id = data
                        .get("invoice")
                        .and_then(Value::as_str)
                        .filter(|id| resource_name(id))
                        .ok_or("收银必须指向一张已有订单")?;
                    let invoice = self
                        .send(
                            Method::GET,
                            &format!("/api/resource/POS Invoice/{id}"),
                            &BTreeMap::new(),
                            None,
                        )
                        .await?;
                    let saved: Value =
                        serde_json::from_str(&invoice.body).map_err(|_| "无法核对原订单")?;
                    let saved = &saved["data"];
                    if invoice.status != 200 || saved["branch"] != branch {
                        return Err("订单不属于当前收银分店");
                    }
                    data.insert("customer".into(), saved["customer"].clone());
                    data.insert("table".into(), saved["restaurant_table"].clone());
                    data.remove("additionalDiscount");
                }
            }
            _ => {}
        }
        let method = if call.method == "GET" {
            Method::GET
        } else {
            Method::POST
        };
        self.send(method, &call.path, &query, body.as_ref()).await
    }

    async fn check_room(&self, room: &str) -> Result<(), &'static str> {
        let rooms = self.get(ROOMS, &BTreeMap::new()).await?;
        if rooms.as_array().is_some_and(|rows| {
            rows.iter()
                .any(|row| row["name"].is_null() || row["name"] == room)
        }) {
            Ok(())
        } else {
            Err("房间不属于当前员工")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Profile,
    Menu,
    List,
    Order,
    Payment,
    Read,
}

fn resource_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 140
        && value != "."
        && value != ".."
        && !value
            .chars()
            .any(|ch| ch.is_control() || "/\\%?#".contains(ch))
}

pub fn classify(call: &Call) -> Option<Action> {
    let method = call.method.as_str();
    let path = call.path.as_str();
    if method == "GET" && call.body.is_some() || method == "POST" && !call.query.is_empty() {
        return None;
    }
    if let Some(name) = path.strip_prefix("/api/method/") {
        let (action, keys): (Action, &[&str]) = match (method, name) {
            (
                "GET",
                PROFILE
                | ORDER_TYPES
                | "ury.ury_pos.api.getMenuCourses"
                | "erpnext.selling.page.point_of_sale.point_of_sale.check_opening_entry",
            ) => (Action::Read, &[]),
            ("GET", MENU) => (Action::Menu, &["pos_profile", "room", "order_type"]),
            ("GET", "ury.ury_pos.api.getPosInvoice") => {
                (Action::Read, &["status", "limit", "limit_start"])
            }
            ("GET", "ury.ury_pos.api.getPosInvoiceItems") => (Action::Read, &["invoice"]),
            ("GET", "ury.ury.doctype.ury_order.ury_order.get_order_invoice") => {
                (Action::Read, &["table"])
            }
            ("POST", "frappe.client.get_list") => (Action::List, &[]),
            ("POST", ORDER) => (
                Action::Order,
                &[
                    "items",
                    "cashier",
                    "owner",
                    "mode_of_payment",
                    "customer",
                    "no_of_pax",
                    "last_invoice",
                    "waiter",
                    "pos_profile",
                    "invoice",
                    "last_modified_time",
                    "order_type",
                    "room",
                    "table",
                    "comments",
                ],
            ),
            ("POST", PAYMENT) => (
                Action::Payment,
                &[
                    "additionalDiscount",
                    "cashier",
                    "customer",
                    "invoice",
                    "owner",
                    "payments",
                    "pos_profile",
                    "table",
                ],
            ),
            _ => return None,
        };
        let valid = if method == "GET" {
            call.query.keys().all(|key| keys.contains(&key.as_str()))
        } else {
            call.body
                .as_ref()
                .and_then(Value::as_object)
                .is_some_and(|body| {
                    action == Action::List || body.keys().all(|key| keys.contains(&key.as_str()))
                })
        };
        if name == "ury.ury_pos.api.getPosInvoice"
            && !call
                .query
                .get("limit")
                .and_then(|limit| limit.parse::<u32>().ok())
                .is_some_and(|limit| (1..=100).contains(&limit))
        {
            return None;
        }
        return valid.then_some(action);
    }
    if method != "GET" || !call.query.is_empty() {
        return None;
    }
    if path
        .strip_prefix("/api/resource/POS Profile/")
        .is_some_and(resource_name)
    {
        return Some(Action::Profile);
    }
    path.strip_prefix("/api/resource/Item/")
        .filter(|value| resource_name(value))
        .map(|_| Action::Read)
}

pub fn labels() -> Value {
    json!({"account":"餐饮员工账号","charge":"允许收银","charging":"可收银","basic":"点单与查询"})
}

pub fn authorize(value: &Value, can_charge: bool) -> crate::host::Http<bool> {
    use crate::host::fail;
    use axum::http::StatusCode;
    let input = serde_json::from_value(value.clone())
        .map_err(|_| fail(StatusCode::BAD_REQUEST, "餐饮请求参数无效"))?;
    let action =
        classify(&input).ok_or_else(|| fail(StatusCode::FORBIDDEN, "员工端没有该餐饮接口"))?;
    if action == Action::Payment && !can_charge {
        return Err(fail(StatusCode::FORBIDDEN, "当前员工没有收银权限"));
    }
    Ok(matches!(action, Action::Order | Action::Payment))
}
