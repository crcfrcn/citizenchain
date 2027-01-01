//! 餐饮主机使用锁定的 URY 和 ERPNext 业务入口。

use serde_json::{Value, json};

pub const ID: &str = "tuyufood";
pub const ORIGIN: &str = "https://food.tuyulove.com";
pub const ENTRY: &str = "/ury/dashboard";

pub fn labels() -> Value {
    json!({"account":"员工账号","charge":"允许收银","charging":"可收银","basic":"点单与查询"})
}
