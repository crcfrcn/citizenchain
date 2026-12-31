//! 酒店员工配对表单的标签。

use serde_json::{Value, json};

pub fn labels() -> Value {
    json!({
        "account": "员工账号",
        "charge": "允许记录酒店收款",
        "charging": "可记录收款",
        "basic": "酒店前台",
    })
}
