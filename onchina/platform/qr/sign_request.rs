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
