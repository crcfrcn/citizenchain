//! 定义正常轮换、紧急恢复及本机待更换记录。 / Define normal rotation, emergency recovery and local replacement records.

use manage::grandpakey::GrandpaKeyChangeKind;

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
    pub short_name: String,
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
/// 换钥联署名册。 / GRANDPA approval roster.
pub struct GrandpaApprovalSigner {
    /// 参与联署的岗位码。 / Role code of the signer.
    pub role: String,
    /// 当前岗位任职人的 CID。 / CID of the current role holder.
    pub person: String,
    /// 用于本次联署的当前绑定账户。 / Current bound wallet for this approval.
    pub account: String,
}

/// 已准备持钥证明的换钥会话。 / Key-change session with possession proofs ready.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrandpaKeyChangeRequest {
    /// 本机换钥会话标识。 / Local key-change session ID.
    pub draft_id: String,
    /// 当前 GRANDPA 公钥。 / Current GRANDPA public key.
    pub old_public_key: String,
    /// 待启用的 GRANDPA 公钥。 / Candidate GRANDPA public key.
    pub new_public_key: String,
    /// 机构下一份持钥证明的编号。 / Nonce of the institution's key proof.
    pub proof_nonce: u64,
    /// 持钥证明可接受的最后一个区块高度。 / Final block height at which the proof is accepted.
    pub proof_expires_at: u32,
    /// 正常更换或紧急恢复。 / Routine rotation or emergency recovery.
    pub change_kind: String,
    /// 选定共签方式下的岗位名册。 / Eligible signers under the chosen approval mode.
    pub signers: Vec<GrandpaApprovalSigner>,
}

/// 指定岗位签署人的联署请求。 / Approval request for a specific role holder.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrandpaApprovalRequest {
    /// 与签名响应匹配的请求标识。 / Request ID used to match the response.
    pub request_id: String,
    /// 扫码签名协议的请求正文。 / Request encoded for QR signing.
    pub request_json: String,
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
