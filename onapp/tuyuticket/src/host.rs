//! 票务员工配对表单的标签。

use serde_json::{Value, json};

pub fn labels() -> Value {
    json!({"account":"员工账号","basic":"验票"})
}
