//! 构造岗位人员敏感操作的冷签原文和摘要，并验证账户签名。 / Build the cold-signing text and digest for sensitive operations by role holders, then verify the account signature.

#![allow(clippy::result_large_err)]

use axum::http::StatusCode;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::crypto::pubkey::same_account_id;
use crate::*;

/// 敏感动作挑战有效期(秒)。 / Sensitive action challenge validity period (seconds).
pub(crate) const OPERATION_TTL_SECONDS: i64 = 300;

/// 冷钱包扫码签名的结构化 payload(序列化为 JSON 文本后冷签)。 / The structured payload for cold-wallet QR signing, serialized as JSON text before cold signing.
#[derive(Serialize)]
// QR_V1 固定签名字节保持原 snake_case 与声明顺序；不属于 HTTP DTO。 / The fixed QR_V1 signing bytes retain their original snake_case names and declaration order; they are not an HTTP DTO.
pub(crate) struct OperationPayload<'a> {
    pub(crate) domain: &'static str,
    pub(crate) qr_proto: &'static str,
    pub(crate) action_id: &'a str,
    pub(crate) action_type: &'a str,
    pub(crate) account_id: &'a str,
    pub(crate) actor_cid_number: &'a str,
    pub(crate) actor_province_name: &'a str,
    pub(crate) target: &'a str,
    pub(crate) request_hash: &'a str,
    pub(crate) before_hash: &'a str,
    pub(crate) after_hash: &'a str,
    pub(crate) expires_at: i64,
}

pub(crate) fn signed_payload_text(payload: OperationPayload<'_>) -> String {
    serde_json::to_string(&payload).unwrap_or_default()
}

pub(crate) fn payload_hash_for_text(text: &str) -> String {
    format!("0x{}", hex::encode(Sha256::digest(text.as_bytes())))
}

pub fn hash_json(value: &serde_json::Value) -> String {
    let encoded = serde_json::to_vec(value).unwrap_or_default();
    format!("0x{}", hex::encode(Sha256::digest(&encoded)))
}

/// 校验签名钱包对动作 payload 的扫码签名。 / Verify the signing wallet's QR signature over the action payload.
///
/// ① signer 必须等于动作发起人;② 提交摘要与服务端预期摘要一致; / 1 The signer must be equal to the action initiator; 2 The submitted summary is consistent with the expected summary of the server;
/// ③ sr25519 验签通过。调用方(actions::commit)还会额外校验 signer ∈ 本机构链上 Active 集合。 / Third, sr25519 verification succeeds. The caller, actions::commit, also verifies that the signer belongs to this institution's on-chain Active set.
pub(crate) fn verify_account_signature(
    expected_actor_account: &str,
    account_id: &str,
    signature: &str,
    submitted_payload_hash: &str,
    expected_payload_hash: &str,
    payload_text: &str,
) -> Result<(), axum::response::Response> {
    if !same_account_id(expected_actor_account, account_id) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "account_id does not match actor_account_id",
        ));
    }
    if submitted_payload_hash.trim().to_lowercase() != expected_payload_hash {
        return Err(api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            2004,
            "payload hash mismatch",
        ));
    }
    // 治理动作走统一哈希域:signing_message(OP_SIGN_ONCHINA_CONFIRM, payload) / Governance action to unify hash domain: signing_message(OP_SIGN_ONCHINA_CONFIRM, payload)
    // = blake2_256(GMB || 0x20 || payload)。此前对裸 JSON 文本直签,无 GMB 前缀、 / = blake2_256(GMB || 0x20 || payload). Previously, the naked JSON text was signed directly, without GMB prefix,
    // 无 op_tag、不进 SIGN_OP_TAGS,域分离只靠 JSON 里一个 domain 字符串字段。 / No op_tag, no SIGN_OP_TAGS, domain separation only depends on a domain string field in JSON.
    let signing_bytes = primitives::sign::signing_message(
        primitives::sign::OP_SIGN_ONCHINA_CONFIRM,
        payload_text.as_bytes(),
    );
    if !crate::authentication::login::verify_admin_signature_bytes(
        account_id,
        &signing_bytes,
        signature,
    ) {
        return Err(api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            2004,
            "signature verify failed",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/authentication_action_sign.rs"]
mod tests;
