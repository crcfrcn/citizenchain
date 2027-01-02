//! 定义平台QR_V1信封及签名请求模型，引用共享码型和动作注册表。 / Define the platform QR_V1 envelope and signature request model, and refer to the shared code type and action registration form.

#[rustfmt::skip]
mod generated {
// BEGIN GENERATED QR BODIES
// 从统一注册表生成QR_V1码型和信封字段校验器，禁止手改。

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrKind {
    SignRequest = 1,
    SignResponse = 2,
    UserContact = 3,
    UserTransfer = 4,
    AccountIdCode = 5,
    PayAccount = 8,
}

impl QrKind {
    pub fn code(self) -> u8 {
        self as u8
    }
}

pub(super) fn validate(
    value: &serde_json::Value,
) -> Result<qr_protocol::QrKindEntry, super::QrParseError> {
    qr_protocol::validate_qr_value(value)
        .map_err(|error| super::QrParseError::BadField(error.to_string()))
}
// END GENERATED QR BODIES
}
mod sign_request {
    //! 把确定的签名原文包装为QR_V1请求及对应二维码载荷。 / Package the original signed text of the determined as the QR_V1 request and the corresponding QR code load.

    #![allow(clippy::result_large_err)]

    use crate::{
        api_error,
        qr::{bytes_to_b64, public_key_hex_to_b64, QR_V1},
    };
    use axum::http::StatusCode;

    pub(crate) fn build_sign_request(
        request_id: &str,
        issued_at: i64,
        expires_at: i64,
        account_id: &str,
        payload_text: &str,
        action: u16,
    ) -> Result<String, axum::response::Response> {
        build_sign_request_bytes(
            request_id,
            issued_at,
            expires_at,
            account_id,
            payload_text.as_bytes(),
            action,
        )
    }

    /// 把已确定的待签 payload **裸字节**包装成 QR_V1/k=1 envelope。 / Package the determined pending payload **bare byte** into QR_V1/k=1 envelope.
    ///
    /// 普通链交易传入值必须是完整 `review_payload`，钱包依赖它完整解码和中文展示； / The incompt value of ordinary chain transactions must be complete `review_payload`, and the wallet depends on its complete decoding and Chinese display;
    /// 32 字节 `signing_bytes` 只允许 Runtime 升级 hash-only 专用入口使用。 / 32-byte `signing_bytes` is only allowed to be used by Runtime upgrade hash-only dedicated entrance.
    pub fn build_sign_request_bytes(
        request_id: &str,
        _issued_at: i64,
        expires_at: i64,
        account_id: &str,
        payload_bytes: &[u8],
        action: u16,
    ) -> Result<String, axum::response::Response> {
        let Some(public_key_b64) = public_key_hex_to_b64(account_id) else {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "account_id must be lowercase 0x plus 64 hexadecimal characters",
            ));
        };
        let sign_request = serde_json::json!({
            "p": QR_V1,
            "k": 1,
            "i": request_id,
            "e": expires_at,
            "b": {
                "a": action,
                "g": u8::from(action == 0x0c00 && payload_bytes.len() == 32),
                "u": public_key_b64,
                "d": bytes_to_b64(payload_bytes),
            }
        });
        serde_json::to_string(&sign_request).map_err(|_| {
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1503,
                "encode sign request failed",
            )
        })
    }
}

pub use generated::QrKind;
pub(crate) use sign_request::build_sign_request;
pub use sign_request::build_sign_request_bytes;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub const QR_V1: &str = "QR_V1";

pub fn registry_action_code(action_key: &str) -> u16 {
    qr_protocol::action_by_key(action_key)
        .unwrap_or_else(|error| panic!("QR action registry 缺少 {action_key}: {error}"))
        .action_code
}

pub fn action_label_zh(action_key: &str) -> String {
    qr_protocol::action_by_key(action_key)
        .unwrap_or_else(|error| panic!("QR action registry 缺少 {action_key}: {error}"))
        .action_label_zh
}

static ACTION_LOGIN_CODE: LazyLock<u16> = LazyLock::new(|| registry_action_code("login"));
static ACTION_CITIZEN_IDENTITY_CODE: LazyLock<u16> =
    LazyLock::new(|| registry_action_code("citizen_identity"));
static ACTION_ONSTATE_CONFIRM_CODE: LazyLock<u16> =
    LazyLock::new(|| registry_action_code("onstate_confirm"));
static ACTION_CITIZEN_OCCUPY_CODE: LazyLock<u16> =
    LazyLock::new(|| registry_action_code("citizen_occupy"));
static ACTION_CITIZEN_REBIND_CODE: LazyLock<u16> =
    LazyLock::new(|| registry_action_code("citizen_rebind"));

pub(crate) fn action_login() -> u16 {
    *ACTION_LOGIN_CODE
}

/// 公民链上身份 payload 确认(非链交易,b.d=VotingIdentityPayload SCALE bytes), / Identity payload confirmation on CitizenChain (non-chain transaction, b.d=VotingIdentityPayload SCALE bytes),
/// 公民钱包对 `signing_message(OP_SIGN_CITIZEN_IDENTITY, b.d)` 签名。 / CitizenWallet signs `signing_message(OP_SIGN_CITIZEN_IDENTITY, b.d)`.
pub fn action_citizen_identity() -> u16 {
    *ACTION_CITIZEN_IDENTITY_CODE
}

pub fn action_citizen_real_name() -> u16 {
    static ACTION: LazyLock<u16> = LazyLock::new(|| registry_action_code("citizen_real_name"));
    *ACTION
}

/// 链上中国操作文本确认(非链动作,b.d=onstate_admin_governance canonical JSON), / On-chain Chinese operation text confirmation (non-chain action, b.d=onstate_admin_governance canonical JSON),
/// 对应 qr-action-registry.md 非链动作码 a=3。 / Corresponding to qr-action-registry.md non-chain action code a=3.
pub(crate) fn action_onstate_confirm() -> u16 {
    *ACTION_ONSTATE_CONFIRM_CODE
}

/// 注册局首次绑定的完整三账户授权。 / Full three-account authorization for registrar registration.
pub fn action_occupy() -> u16 {
    *ACTION_CITIZEN_OCCUPY_CODE
}

/// 注册局换绑的新账户授权签名。 / Authorization signed by the new account in a registrar rebind.
pub fn action_rebind() -> u16 {
    *ACTION_CITIZEN_REBIND_CODE
}
// 链交易动作码不另设扁平常量： / There is no flat constant for the chain transaction action code:
// 统一用 `crate::institutions::chain_action_code(pallet,call)` 派生(b.a 与 b.d 同源), / Uniformly use `crate::institutions::chain_action_code(pallet,call)` derived (b.a and b.d are the same source),
// 正常岗位任免由实体治理入口执行，不存在独立机构管理员集合动作。 / The appointment and dismissal of normal positions is carried out by the entrance of entity governance, and there is no collective action of independent institutional administrators.
// 详见 qr-action-registry.md「链交易动作码」。 / For details, please refer to qr-action-registry.md "Chain Transaction Action Code".

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignRequestBody {
    /// a:动作码。登录=1,公民绑定=2,链上中国操作确认=3。 / A: Action code. Login = 1, citizen binding = 2, Chinese operation confirmation on the chain = 3.
    #[serde(rename = "a")]
    pub action: u16,
    /// g:算法提示。0 按账户选择，1 为 sr25519，2 为 ML-DSA-65。 / G: algorithm prompt. 0 Select by account, 1 is sr25519, 2 is ML-DSA-65.
    #[serde(rename = "g")]
    pub sig_alg: u8,
    /// u:目标或实际签名账户的 AccountId，32 字节 base64url 无填充编码。 / U: AccountId of the target or actual signature account, 32-byte base64url without filling code.
    #[serde(rename = "u")]
    pub account_id: String,
    /// d:待签 payload bytes 的 base64url(no padding)。 / D: base64url(no padding) of payload bytes to be signed.
    #[serde(rename = "d")]
    pub payload: String,
}

#[derive(Debug, Clone)]
pub struct SignResponseBody {
    /// 32 字节 AccountId 的规范十六进制，由 b.u 解码得到。 / The standard hexadecimal system of 32-byte AccountId is obtained by decoding b.u.
    pub account_id: String,
    /// 规范十六进制签名信封：sr 为 64 字节，PQ 为公钥与签名共 5261 字节。 / Standard hexadecimal signature envelope: sr is 64 bytes, PQ is public key and a total of 5261 bytes with signature.
    pub signature: String,
    /// 换绑数据交接的当前账户签名；注册局授权换绑本身不依赖这两个可选字段。 / The current account signature of the handover of the binding data; the registry authorization of the binding itself does not depend on these two optional fields.
    #[allow(dead_code)]
    pub current_account_id: Option<String>,
    #[allow(dead_code)]
    pub current_account_signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrEnvelope<B> {
    /// p:协议版本,固定 QR_V1。 / P: Protocol version, fixed QR_V1.
    #[serde(rename = "p")]
    pub proto: String,
    /// k:二维码场景数字码。 / K: QR code scene digital code.
    #[serde(rename = "k")]
    pub kind: u8,
    /// i:临时二维码一次性 id。 / I: Temporary QR code disposable id.
    #[serde(rename = "i", skip_serializing_if = "Option::is_none", default)]
    pub id: Option<String>,
    /// e:过期秒级时间戳。 / E: Expired second-level timestamp.
    #[serde(rename = "e", skip_serializing_if = "Option::is_none", default)]
    pub expires_at: Option<i64>,
    /// b:场景 body。 / B: Scene body.
    #[serde(rename = "b")]
    pub body: B,
}

pub type SignRequestEnvelope = QrEnvelope<SignRequestBody>;
pub type SignResponseEnvelope = QrEnvelope<SignResponseBody>;

impl SignRequestEnvelope {
    pub fn new(id: String, _issued_at: i64, expires_at: i64, body: SignRequestBody) -> Self {
        Self {
            proto: QR_V1.to_string(),
            kind: QrKind::SignRequest.code(),
            id: Some(id),
            expires_at: Some(expires_at),
            body,
        }
    }
}

/// 登录签名请求 payload 固定为 `system` 的 UTF-8 字节。 / The payload of the login signature request is fixed to the UTF-8 byte of `system`.
///
/// `u` 必须是钱包码预先确定的目标账户公钥；登录请求不允许存在空目标或任意钱包签名。 / `u` must be the public key of the target account pre-determined by the wallet code; the login request does not allow empty targets or arbitrary wallet signatures.
pub fn login_request_body(
    system: &str,
    target_account_id: &str,
) -> Result<SignRequestBody, QrParseError> {
    let account_id = public_key_hex_to_b64(target_account_id)
        .ok_or_else(|| QrParseError::BadField("目标 account_id 必须为 32 字节规范账户".into()))?;
    Ok(SignRequestBody {
        action: action_login(),
        sig_alg: 0,
        account_id,
        payload: bytes_to_b64(system.as_bytes()),
    })
}

/// 唯一的签名原文拼接函数。 / The unique signature original text splicing function.
///
/// 格式(与 Dart/TS 逐字节一致): / Format (consistent with Dart/TS by byte):
/// ```text
/// QR_V1|<k>|<id>|<system 或空>|<expires_at 或 0>|<principal>
/// ```
/// The signature preimage format is QR_V1|<k>|<id>|<system-or-empty>|<expires_at-or-0>|<principal>.
/// `principal` 去掉 `0x` 前缀,小写。 / Remove the prefix `0x` from `principal`, lowercase.
pub fn build_signature_message(
    kind: QrKind,
    id: &str,
    system: Option<&str>,
    expires_at: Option<i64>,
    principal: &str,
) -> String {
    let sys = system.unwrap_or("");
    let exp = expires_at.unwrap_or(0);
    let pp = normalize_hex_no_prefix(principal);
    format!("{}|{}|{}|{}|{}|{}", QR_V1, kind.code(), id, sys, exp, pp)
}

#[derive(Debug)]
// 四个错误名与对外诊断文案逐项对应，统一前缀用于明确它们都是拒绝原因而非可恢复状态。 / The four error names correspond to the external diagnosis copy one by one, and the unified prefix is used to clarify that they are the reason for rejection rather than the status of recovery.
#[allow(clippy::enum_variant_names)]
pub enum QrParseError {
    BadJson(String),
    BadProto(String),
    BadKind(String),
    BadField(String),
}

impl std::fmt::Display for QrParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadJson(m) => write!(f, "QR JSON 非法: {}", m),
            Self::BadProto(m) => write!(f, "p 必须为 QR_V1,实际: {}", m),
            Self::BadKind(m) => write!(f, "未知 k: {}", m),
            Self::BadField(m) => write!(f, "字段错误: {}", m),
        }
    }
}

impl std::error::Error for QrParseError {}

// 未知字段一律拒绝:与同文件 AccountIdCodeBody 同口径。k=2 是权限最高的码型之一, / All unknown fields are rejected: the same caliber as the same file AccountIdCodeBody. K=2 is one of the code types with the highest authority,
// 此前是本文件唯一没有这道闸的 body,已废止字段能从这里悄悄混进来。 / Previously, it was the only body in this document without this gate, and the abolished field can be sneaked in from here.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompactResponseBody {
    u: String,
    s: String,
    q: Option<String>,
    o: Option<String>,
    r: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountIdCodeEnvelope {
    #[serde(rename = "p")]
    proto: String,
    #[serde(rename = "k")]
    kind: u8,
    #[serde(rename = "b")]
    body: AccountIdCodeBody,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountIdCodeBody {
    /// 单字母键 `n` = `account_id`，全码型统一规则见共享 QR registry。 / Single-letter key `n` = `account_id`, see the shared QR registry for the full-code unified rules.
    #[serde(rename = "n")]
    account_id: String,
}

/// 严格解析 QR_V1/k=5 账户码，返回规范 `account_id`。 / Strictly parse the QR_V1/k=5 account code and return the specification `account_id`.
///
/// **钱包没有码,账户才有码** —— 一个钱包由多个账户组成,码描述的始终是某一个账户。 / **The wallet has no code, but the account has the code** - A wallet consists of multiple accounts, and the code always describes a certain account.
///
/// 只接受 `p/k/b.n`；裸 CC58、裸公钥、字段别名、临时码字段（`i`/`e`）和 / Only `p/k/b.n` is accepted; naked CC58, naked public key, field alias, temporary code field (`i`/`e`) and
/// 未知字段全部拒绝。已废止的旧 `k=5 chat_node_pairing` 载荷会因 body 字段集不匹配 / All unknown fields are rejected. The old `k=5 chat_node_pairing` load that has been abolished will be mismatched due to the body field set.
/// 被 `deny_unknown_fields` 拒掉，不需要专门的拒绝分支。 / Rejected by `deny_unknown_fields`, no special rejection branch is required.
///
/// 账户码只表达钱包账户；后端在同一finalized块解析identity绑定、人员CID及有效岗位。 / The account code only expresses the wallet account; the back-end analyzes identity binding, personnel CID and valid positions in the same finalized block.
/// 账户码和二维码均不提供独立机构名单，私钥保留在离线钱包。 / The account code and QR code do not provide a list of independent institutions, and the private key is kept in the offline wallet.
pub fn parse_account_id_code(raw: &str) -> Result<String, QrParseError> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|error| QrParseError::BadJson(error.to_string()))?;
    let kind = generated::validate(&value)?;
    if kind.kind_code != QrKind::AccountIdCode.code() {
        return Err(QrParseError::BadKind(kind.kind_code.to_string()));
    }
    let envelope: AccountIdCodeEnvelope =
        serde_json::from_value(value).map_err(|error| QrParseError::BadJson(error.to_string()))?;
    if envelope.proto != QR_V1 {
        return Err(QrParseError::BadProto(envelope.proto));
    }
    if envelope.kind != QrKind::AccountIdCode.code() {
        return Err(QrParseError::BadKind(envelope.kind.to_string()));
    }
    let account_id = envelope.body.account_id.as_str();
    let normalized = crate::crypto::pubkey::normalize_account_id(account_id)
        .ok_or_else(|| QrParseError::BadField("b.n 必须为小写 0x 加 64 位十六进制".into()))?;
    if normalized != account_id {
        return Err(QrParseError::BadField(
            "b.n 必须为小写 0x 加 64 位十六进制".into(),
        ));
    }
    Ok(normalized)
}

/// 解析 QR_V1/k=2 签名响应。后端收到签名方响应后使用。 / Analyze QR_V1/k=2 signature response. The back-end uses it after receiving the response of the signatory.
pub fn parse_sign_response(raw: &str) -> Result<SignResponseEnvelope, QrParseError> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| QrParseError::BadJson(e.to_string()))?;
    let kind = generated::validate(&value)?;
    if kind.kind_code != QrKind::SignResponse.code() {
        return Err(QrParseError::BadKind(kind.kind_code.to_string()));
    }
    let obj = value
        .as_object()
        .ok_or_else(|| QrParseError::BadJson("不是对象".into()))?;

    match obj.get("p").and_then(|v| v.as_str()) {
        Some(QR_V1) => {}
        other => return Err(QrParseError::BadProto(format!("{:?}", other))),
    }
    match obj.get("k").and_then(|v| v.as_u64()) {
        Some(2) => {}
        other => return Err(QrParseError::BadKind(format!("{:?}", other))),
    }

    let id = obj
        .get("i")
        .and_then(|v| v.as_str())
        .ok_or_else(|| QrParseError::BadField("i 必填".into()))?
        .to_string();
    let expires_at = obj
        .get("e")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| QrParseError::BadField("e 必填整数".into()))?;
    let body_val = obj
        .get("b")
        .ok_or_else(|| QrParseError::BadField("b 必填".into()))?;
    let body: CompactResponseBody = serde_json::from_value(body_val.clone())
        .map_err(|e| QrParseError::BadField(format!("b: {}", e)))?;
    let account_id = b64_to_prefixed_hex(&body.u, 32, "b.u")?;
    let decode = |value: &str| {
        URL_SAFE_NO_PAD
            .decode(value)
            .map_err(|error| QrParseError::BadField(format!("签名字段 base64url 无效: {error}")))
    };
    let public = body.q.as_deref().map(decode).transpose()?;
    let raw_signature = decode(&body.s)?;
    let signature = runtime::extrinsic::join_signature_parts(public.as_deref(), &raw_signature)
        .map_err(|error| QrParseError::BadField(error.into()))?;
    let signature = format!("0x{}", hex::encode(signature));
    if body.o.is_some() != body.r.is_some() {
        return Err(QrParseError::BadField(
            "b.o / b.r 必须同时出现或同时省略".into(),
        ));
    }
    let current_account_id = body
        .o
        .as_deref()
        .map(|value| b64_to_prefixed_hex(value, 32, "b.o"))
        .transpose()?;
    let current_account_signature = body
        .r
        .as_deref()
        .map(|value| b64_to_prefixed_hex(value, 64, "b.r"))
        .transpose()?;

    Ok(SignResponseEnvelope {
        proto: QR_V1.to_string(),
        kind: QrKind::SignResponse.code(),
        id: Some(id),
        expires_at: Some(expires_at),
        body: SignResponseBody {
            account_id,
            signature,
            current_account_id,
            current_account_signature,
        },
    })
}

pub(crate) fn public_key_hex_to_b64(value: &str) -> Option<String> {
    let cleaned = normalize_hex_no_prefix(value);
    let bytes = hex::decode(cleaned).ok()?;
    qr_protocol::public_key_b64(&bytes, "b.u").ok()
}

pub(crate) fn bytes_to_b64(bytes: &[u8]) -> String {
    qr_protocol::bytes_to_b64(bytes)
}

/// QR body 定长字段解码。实现在 qr-protocol 单源,这里只把错误映射成本模块错误类型; / QR body fixed-length field decoding. Realize in the qr-protocol single source, here only the error is mapped to the cost module error type;
/// 不得在此重写解码逻辑(与 node 端分裂会导致同一二维码一端过一端拒)。 / The decoding logic must not be rewritten here (splitting with the node end will cause the same QR code to be rejected at one end).
fn b64_to_prefixed_hex(value: &str, len: usize, field: &str) -> Result<String, QrParseError> {
    qr_protocol::b64_to_prefixed_hex(value, len, field)
        .map_err(|error| QrParseError::BadField(error.to_string()))
}

fn normalize_hex_no_prefix(value: &str) -> String {
    value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value)
        .to_lowercase()
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/qr.rs"]
mod tests;

/// 固定收款码仅标识链、收款主体及公民付账户。
pub fn pay_account_code(genesis: &str, cid: &str, account: &str, personal: bool) -> String {
    serde_json::json!({
        "p": QR_V1, "k": generated::QrKind::PayAccount.code(),
        "b": {"g": genesis, "c": cid, "n": account, "s": u8::from(personal)},
    }).to_string()
}
