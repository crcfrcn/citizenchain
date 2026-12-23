//! QR_V1 校验、编解码和审阅结果。 / QR_V1 validation, codecs, and review results.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::registry::{action_by_key, kind_by_code, QrFieldConstraint, QrKindEntry};

/// 二维码协议标识。 / QR protocol identifier.
pub const QR_V1: &str = "QR_V1";

/// 字段解码或信封校验错误。 / Field decoding or envelope validation error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CodecError {
    /// 无效的无填充 base64url。 / Invalid unpadded base64url.
    #[error("{field} 必须为 base64url(no padding)")]
    NotBase64Url { field: String },
    /// 解码后长度不匹配。 / Decoded length mismatch.
    #[error("{field} 长度无效:期望 {expected} 字节,实际 {actual} 字节")]
    BadLength {
        field: String,
        expected: usize,
        actual: usize,
    },
    /// 信封或载荷违反协议约束。 / Envelope or payload constraint violation.
    #[error("{0}")]
    Schema(String),
}

/// 按码型注册表校验 JSON 结构。业务入口决定是否接收该码型。 / Validate JSON against the kind registry. The caller decides which kinds to accept.
pub fn validate_qr_value(value: &Value) -> Result<QrKindEntry, CodecError> {
    let envelope = value
        .as_object()
        .ok_or_else(|| schema_error("QR 内容不是 JSON 对象"))?;
    if envelope.get("p").and_then(Value::as_str) != Some(QR_V1) {
        return Err(schema_error("p 必须为 QR_V1"));
    }
    let kind_code = envelope
        .get("k")
        .and_then(Value::as_u64)
        .and_then(|code| u8::try_from(code).ok())
        .ok_or_else(|| schema_error("k 必须为 u8 整数"))?;
    let kind = kind_by_code(kind_code).map_err(|error| schema_error(error.to_string()))?;

    let expected_envelope_keys: &[&str] = if kind.temporary {
        &["p", "k", "i", "e", "b"]
    } else {
        &["p", "k", "b"]
    };
    require_exact_keys(envelope, expected_envelope_keys, "QR envelope")?;
    if kind.temporary {
        let id = envelope
            .get("i")
            .and_then(Value::as_str)
            .ok_or_else(|| schema_error("临时码 i 必须为非空字符串"))?;
        if id.is_empty() {
            return Err(schema_error("临时码 i 必须为非空字符串"));
        }
        let expires_at = envelope
            .get("e")
            .and_then(Value::as_i64)
            .ok_or_else(|| schema_error("临时码 e 必须为正整数"))?;
        if expires_at <= 0 {
            return Err(schema_error("临时码 e 必须为正整数"));
        }
    }

    let body = envelope
        .get("b")
        .and_then(Value::as_object)
        .ok_or_else(|| schema_error("b 必须为 JSON 对象"))?;
    validate_body(&kind, body)?;
    if kind_code == 1 && body["a"] == 1 {
        let raw = URL_SAFE_NO_PAD.decode(body["d"].as_str().unwrap_or_default())
            .map_err(|_| schema_error("登录对象编码无效"))?;
        let system = core::str::from_utf8(&raw).map_err(|_| schema_error("登录对象无效"))?;
        if system.starts_with("offbank/") && (crate::sign::offbank_login_parts(system).is_none()
            || !crate::sign::valid_login_hex(envelope["i"].as_str().unwrap_or_default())
            || envelope["e"].as_u64().unwrap_or_default() > 253_402_300_799) {
            return Err(schema_error("银行登录对象或挑战无效"));
        }
    }
    Ok(kind)
}

fn validate_body(kind: &QrKindEntry, body: &Map<String, Value>) -> Result<(), CodecError> {
    let allowed = kind
        .fields
        .iter()
        .map(|field| field.wire_key.as_str())
        .collect::<Vec<_>>();
    for key in body.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(schema_error(format!(
                "{}.b 包含未知字段 {key}",
                kind.kind_key
            )));
        }
    }
    for field in kind.fields.iter().filter(|field| field.required) {
        if !body.contains_key(field.wire_key.as_str()) {
            return Err(schema_error(format!(
                "{}.b 缺少字段 {}",
                kind.kind_key, field.wire_key
            )));
        }
    }
    for [left, right] in &kind.optional_pairs {
        if body.contains_key(left) != body.contains_key(right) {
            return Err(schema_error(format!(
                "{}.b 的 {left}/{right} 必须同时出现或同时省略",
                kind.kind_key
            )));
        }
    }

    for field in &kind.fields {
        let Some(value) = body.get(field.wire_key.as_str()) else {
            continue;
        };
        let field_path = format!("{}.b.{}", kind.kind_key, field.wire_key);
        match field.constraint {
            QrFieldConstraint::PositiveInt => {
                if value.as_i64().is_none_or(|number| number <= 0) {
                    return Err(schema_error(format!("{field_path} 必须为正整数")));
                }
            }
            QrFieldConstraint::EnumInt => {
                let number = value
                    .as_i64()
                    .ok_or_else(|| schema_error(format!("{field_path} 必须为整数")))?;
                if !field.allowed_ints.contains(&number) {
                    return Err(schema_error(format!("{field_path} 不在允许枚举中")));
                }
            }
            QrFieldConstraint::SignerPublicKey => {
                let text = value
                    .as_str()
                    .ok_or_else(|| schema_error(format!("{field_path} 必须为字符串")))?;
                let action = body
                    .get("a")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| schema_error("sign_request.b.a 必须为整数"))?;
                let empty_action_codes = field
                    .empty_for_actions
                    .iter()
                    .map(|action_key| {
                        action_by_key(action_key)
                            .map(|entry| i64::from(entry.action_code))
                            .map_err(|error| schema_error(error.to_string()))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if empty_action_codes.contains(&action) {
                    if !text.is_empty() {
                        return Err(schema_error(format!(
                            "{field_path} 在自填账户动作中必须留空"
                        )));
                    }
                } else {
                    validate_b64u(text, Some(PUBLIC_KEY_BYTES), None, &field_path)?;
                }
            }
            QrFieldConstraint::B64uBytes => {
                let text = value
                    .as_str()
                    .ok_or_else(|| schema_error(format!("{field_path} 必须为字符串")))?;
                validate_b64u(text, field.exact_bytes, field.min_bytes, &field_path)?;
            }
            QrFieldConstraint::CidNumber => {
                let text = value
                    .as_str()
                    .ok_or_else(|| schema_error(format!("{field_path} 必须为字符串")))?;
                if !is_cid_number(text) {
                    return Err(schema_error(format!(
                        "{field_path} 必须为 1 到 32 位 ASCII 字母数字与连字符"
                    )));
                }
            }
            QrFieldConstraint::ChainId => {
                if value.as_str().is_none_or(|text| {
                    text.is_empty() || text.len() > 128 || !text.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
                    })
                }) {
                    return Err(schema_error(format!("{field_path} 链 ID 格式无效")));
                }
            }
            QrFieldConstraint::Hash32 | QrFieldConstraint::AccountId => {
                let text = value
                    .as_str()
                    .ok_or_else(|| schema_error(format!("{field_path} 必须为字符串")))?;
                if !is_hex32(text) {
                    return Err(schema_error(format!(
                        "{field_path} 必须为小写 0x 加 64 位十六进制"
                    )));
                }
            }
            QrFieldConstraint::TextNonempty => {
                if value.as_str().is_none_or(str::is_empty) {
                    return Err(schema_error(format!("{field_path} 必须为非空字符串")));
                }
            }
            QrFieldConstraint::Text => {
                if !value.is_string() {
                    return Err(schema_error(format!("{field_path} 必须为字符串")));
                }
            }
        }
    }
    if kind.kind_code == 2 {
        let signature = body.get("s").and_then(Value::as_str).ok_or_else(|| schema_error("signature is required"))?;
        validate_b64u(signature, Some(if body.contains_key("q") { 3309 } else { 64 }), None, "sign_response.b.s")?;
    }
    Ok(())
}

fn require_exact_keys(
    object: &Map<String, Value>,
    expected: &[&str],
    context: &str,
) -> Result<(), CodecError> {
    if object.len() != expected.len() || object.keys().any(|key| !expected.contains(&key.as_str()))
    {
        return Err(schema_error(format!("{context} 字段集合不符合 QR_V1")));
    }
    Ok(())
}

fn validate_b64u(
    value: &str,
    exact_bytes: Option<usize>,
    min_bytes: Option<usize>,
    field: &str,
) -> Result<(), CodecError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(value)
        .map_err(|_| schema_error(format!("{field} 必须为规范无填充 base64url")))?;
    if URL_SAFE_NO_PAD.encode(&bytes) != value {
        return Err(schema_error(format!("{field} 必须为规范无填充 base64url")));
    }
    if exact_bytes.is_some_and(|expected| bytes.len() != expected) {
        return Err(schema_error(format!(
            "{field} 必须解码为 {} 字节",
            exact_bytes.unwrap_or_default()
        )));
    }
    if min_bytes.is_some_and(|minimum| bytes.len() < minimum) {
        return Err(schema_error(format!(
            "{field} 解码后不得少于 {} 字节",
            min_bytes.unwrap_or_default()
        )));
    }
    Ok(())
}

fn is_hex32(value: &str) -> bool {
    value.len() == 66
        && value.starts_with("0x")
        && value[2..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_cid_number(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn schema_error(message: impl Into<String>) -> CodecError {
    CodecError::Schema(message.into())
}

/// 解码定长 base64url 为小写 0x 十六进制。field 标记失败字段。 / Decode fixed-length base64url to lowercase 0x hex. The field names the error location.
pub fn b64_to_prefixed_hex(
    value: &str,
    expected_len: usize,
    field: &str,
) -> Result<String, CodecError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(value)
        .map_err(|_| CodecError::NotBase64Url {
            field: field.to_string(),
        })?;
    if bytes.len() != expected_len {
        return Err(CodecError::BadLength {
            field: field.to_string(),
            expected: expected_len,
            actual: bytes.len(),
        });
    }
    Ok(format!("0x{}", hex::encode(bytes)))
}

/// 编码为无填充 base64url。 / Encode unpadded base64url.
pub fn bytes_to_b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// 校验并编码 32 字节公钥。 / Validate and encode a 32-byte public key.
pub fn public_key_b64(public_key_bytes: &[u8], field: &str) -> Result<String, CodecError> {
    if public_key_bytes.len() != PUBLIC_KEY_BYTES {
        return Err(CodecError::BadLength {
            field: field.to_string(),
            expected: PUBLIC_KEY_BYTES,
            actual: public_key_bytes.len(),
        });
    }
    Ok(bytes_to_b64(public_key_bytes))
}

/// sr25519 和 ed25519 公钥长度。 / Public key size for sr25519 and ed25519.
pub const PUBLIC_KEY_BYTES: usize = 32;
/// sr25519 和 ed25519 签名长度。 / Signature size for sr25519 and ed25519.
pub const SIGNATURE_BYTES: usize = 64;

/// 扫码判定只有允许和拒绝。 / Scan review returns approval or rejection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum SignDecision {
    Normal(SignNormal),
    Reject(SignReject),
}

/// 允许签名，载荷与审阅字段已核验。 / Approval after payload and review-field validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignNormal {
    pub action_key: String,
    pub action_label_zh: String,
    pub fields: Vec<SignDisplayField>,
}

/// 拒签及原因。 / Rejection and its reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignReject {
    pub reject_reason_key: String,
    pub reject_reason_zh: String,
}

/// 已本地化的审阅字段。 / Localized review field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignDisplayField {
    pub field_key: String,
    pub field_label_zh: String,
    pub field_value_zh: String,
}
