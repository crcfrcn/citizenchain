//! 定义清算行链端点、连通性检查及公开命令响应模型。 / Define the clearing line chain endpoint, connection check and public command response model.

use serde::Serialize;

/// 链上 `ClearingBankNodes[cid_number]` 解码后的对前端形态。 / The front-end form after decoding `ClearingBankNodes[cid_number]` on the chain.
///
/// 字段为字符串/u32 友好类型,前端无需做 Bytes/CC58 自行处理。 / The field is a string/u32 friendly type, and the front-end does not need to handle Bytes/CC58 by itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearingBankNodeOnChainInfo {
    pub cid_number: String,
    /// libp2p PeerId 字符串("12D3KooW..." 形式)。 / Libp2p PeerId string ("12D3KooW..." Form).
    pub peer_id: String,
    pub rpc_domain: String,
    pub rpc_port: u16,
    /// 链上注册区块高度。 / Register the block height on the chain.
    pub registered_at: u64,
    /// 登记签名账户 ID（小写 `0x` + 64 位十六进制）。 / Register a signed account ID (case `0x` + 64-digit hexadecimal).
    pub registrar_account_id: String,
}

/// 连通性自测的逐项结果。每项要么 ok=true,要么带 detail 解释失败原因。 / The results of the connection self-test. Each item is either ok=true, or with detail to explain the reason for failure.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityCheck {
    pub label: &'static str,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// 4 重自测汇总报告。`all_ok` 任一项失败即 false,前端据此置灰提交按钮。 / 4 Re-self-test summary report. `all_ok` If any failure is false, the front-end will gray up the submission button accordingly.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityTestReport {
    pub all_ok: bool,
    pub checks: Vec<ConnectivityCheck>,
}

/// 当前内存中已解密(可用于自动签 batch)的清算行签名账户条目。 / The clearing line signature account entry that has been decrypted (which can be used to automatically sign batch) in the current memory.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearingDecryptInfo {
    /// 签名账户ID（小写 `0x` + 64 位十六进制）。 / Signed account ID (in lowercase `0x` + 64-digit hexadecimal).
    pub signer_public_key: String,
    pub cid_number: String,
    /// 解密时间(毫秒时间戳)。 / Decryption time (millisecond timestamp).
    pub decrypted_at_ms: u64,
}

/// 清算行解密授权的 QR_V1 请求构建结果。 / The QR_V1 request construction result of the decryption authorization of the clearing bank.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearingDecryptRequest {
    pub request_json: String,
    pub request_id: String,
    pub expected_payload_hash: String,
    /// challenge payload hex(用于验证原始消息签名)。 / Challenge payload hex (used to verify the original message signature).
    pub payload_hex: String,
}
