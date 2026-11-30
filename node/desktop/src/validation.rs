//! 校验CC58、规范账户、公钥及相关桌面输入。 / Check CC58, standard account, public key and related desktop input.

use crate::address::decode_cc58_prefix;
use crate::constants::CC58_PREFIX;

const CC58_PRE: &[u8] = &[0x53, 0x53, 0x35, 0x38, 0x50, 0x52, 0x45];

#[derive(Debug, thiserror::Error)]
pub(crate) enum ValidationError {
    #[error("CC58 地址解码失败")]
    Cc58DecodeFailed,
    #[error("CC58 地址前缀与本国网络不一致")]
    Cc58InvalidPrefix,
    #[error("CC58 地址长度无效")]
    Cc58InvalidLength,
    #[error("CC58 地址账户长度无效，必须是 32 字节账户地址")]
    Cc58InvalidAccountLength,
    #[error("CC58 地址校验和无效")]
    Cc58InvalidChecksum,
    #[error("{0}")]
    Cc58PrefixDecode(String),
    #[error("账户 ID 不能为空")]
    AccountIdEmpty,
    #[error("账户 ID 格式无效，应为小写 0x + 64 位十六进制")]
    AccountIdInvalidHex,
    #[error("公钥不能为空")]
    PublicKeyEmpty,
    #[error("公钥格式无效，应为小写 0x + 64 位十六进制")]
    PublicKeyInvalidHex,
    #[error("node-key 不能为空")]
    NodeKeyEmpty,
    #[error("node-key 必须是 64 位十六进制字符串")]
    NodeKeyInvalidHex,
    #[error("GRANDPA 私钥不能为空")]
    GrandpaKeyEmpty,
    #[error("GRANDPA 私钥必须是 64 位十六进制字符串")]
    GrandpaKeyInvalidHex,
}

impl From<ValidationError> for String {
    fn from(e: ValidationError) -> Self {
        e.to_string()
    }
}

fn validate_cc58_address(input: &str) -> Result<(), ValidationError> {
    let data = bs58::decode(input)
        .into_vec()
        .map_err(|_| crate::validation::ValidationError::Cc58DecodeFailed)?;

    let (prefix, prefix_len) =
        decode_cc58_prefix(&data).map_err(crate::validation::ValidationError::Cc58PrefixDecode)?;
    if prefix != CC58_PREFIX {
        return Err(crate::validation::ValidationError::Cc58InvalidPrefix);
    }

    if data.len() < prefix_len + 32 + 2 {
        return Err(crate::validation::ValidationError::Cc58InvalidLength);
    }
    let payload_len = data.len() - prefix_len - 2;
    if payload_len != 32 {
        return Err(crate::validation::ValidationError::Cc58InvalidAccountLength);
    }

    let (without_checksum, checksum) = data.split_at(data.len() - 2);
    let hash = blake2b_simd::Params::new()
        .hash_length(64)
        .to_state()
        .update(CC58_PRE)
        .update(without_checksum)
        .finalize();
    if checksum != &hash.as_bytes()[..2] {
        return Err(crate::validation::ValidationError::Cc58InvalidChecksum);
    }

    Ok(())
}

/// 将跨进程账户文本规范化为唯一格式：小写 `0x` + 64 位十六进制。 / Standardize the cross-process account text to a unique format: lowercase `0x` + 64-bit hexadecimal.
pub fn normalize_account_id(input: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(crate::validation::ValidationError::AccountIdEmpty.into());
    }

    let Some(raw) = value.strip_prefix("0x") else {
        return Err(crate::validation::ValidationError::AccountIdInvalidHex.into());
    };
    if raw.len() != 64
        || !raw
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(crate::validation::ValidationError::AccountIdInvalidHex.into());
    }
    Ok(value.to_string())
}

/// 将 32 字节公钥文本规范化为小写 `0x` + 64 位十六进制。 / Normalize the 32-byte public key text to lowercase `0x` + 64-bit hexadecimal.
pub fn normalize_public_key(input: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(crate::validation::ValidationError::PublicKeyEmpty.into());
    }
    let Some(raw) = value.strip_prefix("0x") else {
        return Err(crate::validation::ValidationError::PublicKeyInvalidHex.into());
    };
    if raw.len() != 64
        || !raw
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(crate::validation::ValidationError::PublicKeyInvalidHex.into());
    }
    Ok(value.to_string())
}

/// 校验仅用于展示或输入的 CC58 地址，并保留原始 Base58 文本。 / The verification is only used to display or enter the CC58 address, and keep the original Base58 text.
pub fn normalize_cc58_address(input: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(crate::validation::ValidationError::Cc58DecodeFailed.into());
    }
    validate_cc58_address(value)?;
    Ok(value.to_string())
}

pub fn normalize_node_key(input: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(crate::validation::ValidationError::NodeKeyEmpty.into());
    }

    let raw = value.strip_prefix("0x").unwrap_or(value);
    if raw.len() != 64 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(crate::validation::ValidationError::NodeKeyInvalidHex.into());
    }

    Ok(raw.to_ascii_lowercase())
}

pub fn normalize_grandpa_key(input: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(crate::validation::ValidationError::GrandpaKeyEmpty.into());
    }

    let raw = value.strip_prefix("0x").unwrap_or(value);
    if raw.len() != 64 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(crate::validation::ValidationError::GrandpaKeyInvalidHex.into());
    }

    Ok(raw.to_ascii_lowercase())
}
#[cfg(test)]
#[path = "../tests/security.rs"]
mod tests;
