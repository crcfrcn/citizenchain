//! 解析账户公钥、验证岗位人员登录签名并清理过期挑战。 / Parse account public keys, verify login signatures by role holders, and clear expired challenges.

use hex::FromHex;
use schnorrkel::{signing_context, PublicKey as Sr25519PublicKey, Signature as Sr25519Signature};

/// 校验签名钱包对**规范文本**的 sr25519 / ML-DSA 签名。 / Verify the signing wallet's sr25519 or ML-DSA signature over the canonical text.
///
/// 只接受一种编码。此前还额外接受 `<Bytes>{message}</Bytes>` 包裹形式, / Only one code is accepted. Previously, the package form of `<Bytes>{message}</Bytes>` was also accepted additionally,
/// 即同一条逻辑消息有两种合法字节 —— 而全仓**没有任何一端产生**这种包裹 / That is, the same logical message has two legal bytes - and the whole warehouse ** does not produce any end ** such a package.
/// (那是 polkadot.js 签任意文本的约定,本项目冷端签的是裸字节)。 / (That's the agreement for polkadot.js to sign arbitrary text, and the cold end of this project is to sign naked bytes).
/// 纯粹是白白扩大的攻击面,已删除。 / It is purely an expanded attack surface in vain, which has been deleted.
pub(crate) fn verify_admin_signature(
    account_id: &str,
    message: &str,
    signature_text: &str,
) -> bool {
    verify_admin_signature_bytes(account_id, message.as_bytes(), signature_text)
}

/// 校验岗位人员使用的签名钱包对原始字节的 sr25519 / ML-DSA 签名。 / Verify the role holder's signing wallet's sr25519 or ML-DSA signature over the raw bytes.
///
/// 登录、机构接收证明和既有治理动作共用底层验签，消息域由调用方固定。 / Login, institution acceptance proofs, and existing governance actions share low-level signature verification; callers fix the message domain.
/// - 扫码登录:`verify_admin_signature` 传管道分隔的登录原文 / - Scan the code to log in: `verify_admin_signature` transmit the original login text separated by the pipeline
///   (`QR_V1|k|id|system|expires|principal`,与冷端 `signature_message.dart` 同源); / (`QR_V1|k|id|system|expires|principal`, same source as the cold end `signature_message.dart`);
/// - 治理动作:`action_sign::verify_account_signature` 传 / - Governance action: `action_sign::verify_account_signature` transmission
///   `signing_message(OP_SIGN_ONCHINA_CONFIRM, payload)` 的 32 字节摘要。 / The 32-byte summary of `signing_message(OP_SIGN_ONCHINA_CONFIRM, payload)`.
pub(crate) fn verify_admin_signature_bytes(
    account_id: &str,
    message: &[u8],
    signature_text: &str,
) -> bool {
    // 当前绑定钱包首次登录也可携带ML-DSA公钥信封；签名原文不变。 / The currently bound wallet may include an ML-DSA public-key envelope on its first login; the signed text remains unchanged.
    if let Ok(wire) = hex::decode(signature_text.trim_start_matches("0x")) {
        if let Ok((public, signature)) = chain_signing::mldsa::decode_pq_signature(&wire) {
            if let Some(account) = parse_account_id_bytes(account_id) {
                return chain_signing::mldsa::verify_account_signature(
                    &account, &public, message, &signature,
                );
            }
            return false;
        }
    }
    let Some(public_key_bytes) = parse_sr25519_public_key_bytes(account_id) else {
        return false;
    };
    let normalized_sig = strip_0x_prefix(signature_text);
    let sig_bytes = match Vec::from_hex(normalized_sig) {
        Ok(v) if v.len() == 64 => v,
        _ => return false,
    };
    let sig_arr: [u8; 64] = match sig_bytes.as_slice().try_into() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let public_key = match Sr25519PublicKey::from_bytes(&public_key_bytes) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let signature = match Sr25519Signature::from_bytes(&sig_arr) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let ctx = signing_context(b"substrate");
    public_key.verify(ctx.bytes(message), &signature).is_ok()
}

/// 解析 sr25519 签名公钥，返回小写 `0x` 加 64 位十六进制。 / Parse an sr25519 signing public key and return lowercase 0x followed by 64 hexadecimal digits.
pub(crate) fn parse_sr25519_public_key(public_key: &str) -> Option<String> {
    let public_key = public_key.trim();
    if public_key.len() != 66 || !public_key.starts_with("0x") {
        return None;
    }
    let raw = &public_key[2..];
    if raw
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Some(public_key.to_string());
    }
    None
}

pub(crate) fn parse_sr25519_public_key_bytes(public_key: &str) -> Option<[u8; 32]> {
    let public_key = parse_sr25519_public_key(public_key)?;
    let bytes = Vec::from_hex(strip_0x_prefix(&public_key)).ok()?;
    bytes.as_slice().try_into().ok()
}

/// 把规范账户 ID 解码为当前 runtime 使用的 32 字节账户值。 / Decode the standard account ID into the 32-byte account value used by the current runtime.
pub fn parse_account_id_bytes(account_id: &str) -> Option<[u8; 32]> {
    let account_id = crate::crypto::pubkey::normalize_account_id(account_id)?;
    let bytes = Vec::from_hex(&account_id[2..]).ok()?;
    bytes.as_slice().try_into().ok()
}

/// 去掉 0x/0X 前缀，仅用于 hex::decode 前的临时处理，不用于存储。 / Remove the 0x/0X prefix, which is only used for temporary processing before hex::decode, not for storage.
fn strip_0x_prefix(value: &str) -> &str {
    value
        .trim()
        .strip_prefix("0x")
        .or_else(|| value.trim().strip_prefix("0X"))
        .unwrap_or(value.trim())
}

pub(super) fn extract_domain_from_origin(origin: &str) -> Option<String> {
    let url = reqwest::Url::parse(origin.trim()).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return None;
    }
    Some(url.host_str()?.to_string())
}
