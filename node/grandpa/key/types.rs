//! 定义正常轮换、紧急恢复及本机待更换记录。 / Define normal rotation, emergency recovery and local replacement records.

use grandpakey::GrandpaKeyChangeKind;

use serde::Deserialize;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
/// 本机换钥流程的原有正常轮换和紧急恢复类型。 / The original normal rotation and emergency recovery types of the key replacement process of this machine.
pub enum LocalChangeKind {
    /// 正常密钥轮换。 / Normal key rotation.
    RoutineRotation,
    /// 紧急密钥恢复。 / Emergency key recovery.
    EmergencyRecovery,
}

impl From<LocalChangeKind> for GrandpaKeyChangeKind {
    fn from(value: LocalChangeKind) -> Self {
        match value {
            crate::key::types::LocalChangeKind::RoutineRotation => Self::RoutineRotation,
            crate::key::types::LocalChangeKind::EmergencyRecovery => Self::EmergencyRecovery,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
/// 持久化本机待生效换钥的公开状态，不含私钥。 / Persistent the public state of the key replacement to be effective, excluding the private key.
pub struct PendingKeyChange {
    /// 发起换钥的机构CID。 / CID, the institution that initiates the key change.
    pub actor_cid_number: String,
    /// 所属机构的规范简称。 / The abbreviation of the standard of the affiliated institution.
    pub cid_short_name: String,
    /// 原GRANDPA公开密钥。 / The original GRANDPA public key.
    pub old_public_key: String,
    /// 候选GRANDPA公开密钥。 / Candidate GRANDPA public key.
    pub new_public_key: String,
    /// 原正常轮换或紧急恢复类型。 / The original normal rotation or emergency recovery type.
    pub change_kind: LocalChangeKind,
    /// 链上持钥证明的一次性nonce。 / One-time nonce of the key certificate on the chain.
    pub proof_nonce: u64,
    /// 持钥证明的原区块高度期限。 / The height period of the original block of the key holding certificate.
    pub proof_expires_at: u32,
    /// 已提交换钥交易的哈希。 / The hash of the key exchange transaction has been submitted.
    pub tx_hash: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
/// 提供原桌面冷签请求及其准确签名上下文。 / Provide the original desktop cold sign request and its accurate signature context.
pub struct GrandpaKeyChangeRequest {
    /// 原QR_V1冷签请求文本。 / The original QR_V1 cold sign request text.
    pub request_json: String,
    /// 本次冷签请求标识。 / This cold signature request logo.
    pub request_id: String,
    /// 原待签载荷哈希。 / Originally waiting to be signed to load hash.
    pub expected_payload_hash: String,
    /// 原链交易nonce。 / Original chain transaction nonce.
    pub sign_nonce: u32,
    /// 原链交易签名上下文区块高度。 / The height of the original chain transaction signature context block.
    pub sign_block_number: u64,
    /// 原GRANDPA公开密钥。 / The original GRANDPA public key.
    pub old_public_key: String,
    /// 候选GRANDPA公开密钥。 / Candidate GRANDPA public key.
    pub new_public_key: String,
    /// 链上持钥证明的一次性nonce。 / One-time nonce of the key certificate on the chain.
    pub proof_nonce: u64,
    /// 持钥证明的原区块高度期限。 / The height period of the original block of the key holding certificate.
    pub proof_expires_at: u32,
    /// 原正常轮换或紧急恢复类型。 / The original normal rotation or emergency recovery type.
    pub change_kind: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
/// 提供原桌面待生效换钥状态。 / Provide the status of the original desktop key replacement to take effect.
pub struct GrandpaKeyChangeStatus {
    /// 是否存在待生效换钥。 / Is there a key replacement to be effective?
    pub pending: bool,
    /// 发起换钥的机构CID。 / CID, the institution that initiates the key change.
    pub actor_cid_number: Option<String>,
    /// 原GRANDPA公开密钥。 / The original GRANDPA public key.
    pub old_public_key: Option<String>,
    /// 候选GRANDPA公开密钥。 / Candidate GRANDPA public key.
    pub new_public_key: Option<String>,
    /// 原正常轮换或紧急恢复类型。 / The original normal rotation or emergency recovery type.
    pub change_kind: Option<String>,
    /// 已提交换钥交易的哈希。 / The hash of the key exchange transaction has been submitted.
    pub tx_hash: Option<String>,
}
