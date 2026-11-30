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
            "g": 0,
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

/// 构造「域签名」QR(注册局首次绑定/换绑):签名账户在段1**未知**， / Construct "domain signature" QR (registrary binding/rebinding for the first time): the signature account is in section 1**unknown**,
/// 生成端把完整授权 SCALE 中的 account_id 槽写成 32 字节零，钱包扫码后严格解析并替换。 / The generation end writes the account_id slot in the complete authorization SCALE as a 32-byte coin, and the wallet scans the code and strictly parses and replaces it.
///
/// 与 [`build_sign_request_bytes`] 的两处差异: / Two differences with [`build_sign_request_bytes`]:
/// - `u`(签名账户)**留空** —— 钱包据 `action ∈ {citizen_occupy, citizen_rebind}` 自填本机账户, / - `u`(signature account)**leank** — The wallet according to `action ∈ {citizen_occupy, citizen_rebind}` self-fill in the local account,
///   故不走 `public_key_hex_to_b64`(它对空/非法账户会 1001 拒); / Therefore, don't go to `public_key_hex_to_b64` (it will reject 1001 for empty/illegal accounts);
/// - `d` = 带零账户槽的完整授权模板，已包含创世哈希、CID、revision 和过期时间。 / - `d` = A complete authorization template with zero account slot, which includes Genesis hash, CID, revision and expiration time.
///
/// occupy/rebind 的字段顺序不同，钱包不得再把账户简单追加到 `d` 末尾。 / The field order of occupy/rebind is different, and the wallet may not simply add the account to the end of `d`.
pub fn build_domain_sign_request_bytes(
    request_id: &str,
    expires_at: i64,
    authorization_template: &[u8],
    action: u16,
) -> Result<String, axum::response::Response> {
    let sign_request = serde_json::json!({
        "p": QR_V1,
        "k": 1,
        "i": request_id,
        "e": expires_at,
        "b": {
            "a": action,
            "g": 0,
            "u": "",
            "d": bytes_to_b64(authorization_template),
        }
    });
    serde_json::to_string(&sign_request).map_err(|_| {
        api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            1503,
            "encode domain sign request failed",
        )
    })
}
