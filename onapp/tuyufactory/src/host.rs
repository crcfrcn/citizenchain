//! 厂家员工配对表单的标签。

use serde_json::{Value, json};

pub fn labels() -> Value {
    json!({"account":"员工账号","basic":"按岗位授权"})
}
