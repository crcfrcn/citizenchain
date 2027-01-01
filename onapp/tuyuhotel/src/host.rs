//! 酒店主机使用锁定的 Kamra 业务入口。

use serde_json::{Value, json};

pub const ID: &str = "tuyuhotel";
pub const ORIGIN: &str = "https://hotel.tuyulove.com";
pub const ENTRY: &str = "/kamra";

pub fn labels() -> Value {
    json!({
        "account": "员工账号",
        "charge": "允许记录酒店收款",
        "charging": "可记录收款",
        "basic": "酒店前台",
    })
}
