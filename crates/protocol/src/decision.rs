//! 定义正常或拒绝的签名判定及公开审阅数据。 / Define signing approval or rejection and the public review data.

use serde::{Deserialize, Serialize};

/// 统一扫码签名判定结果。 / The result of unified scanning and signing.
///
/// 全仓只允许正常和拒绝两种终态；任何“未知但继续签名”“警告但允许签名” / Only two final states are allowed in the whole warehouse: normal and reject; any "unknown but continue to sign" and "warning but allowed to sign"
/// 都必须先收敛成 Reject，避免移动端出现第三状态。 / They must first converge into Reject to avoid the third state on the mobile terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum SignDecision {
    Normal(SignNormal),
    Reject(SignReject),
}

/// 绿色正常态：payload 已解码，动作和字段已完整中文翻译，允许签名。 / Green approval state: the payload has been decoded and every action and field has a complete Chinese translation; signing is permitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignNormal {
    pub action_key: String,
    pub action_label_zh: String,
    pub fields: Vec<SignDisplayField>,
}

/// 红色拒绝态：任一协议、解码、权限或中文翻译失败，禁止签名。 / Red rejection state: any protocol, decoding, permission, or Chinese-translation failure prohibits signing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignReject {
    pub reject_reason_key: String,
    pub reject_reason_zh: String,
}

/// 已经通过中文字段表翻译后的展示字段。 / Display fields that have been translated through the Chinese field table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignDisplayField {
    pub field_key: String,
    pub field_label_zh: String,
    pub field_value_zh: String,
}
