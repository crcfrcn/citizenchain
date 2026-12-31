//! 餐饮员工配对表单的标签。

use serde_json::{Value, json};

pub fn labels() -> Value {
    json!({"account":"员工账号","charge":"允许收银","charging":"可收银","basic":"点单与查询"})
}
