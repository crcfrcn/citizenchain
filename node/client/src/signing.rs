//! 构造链签名二维码及签名材料，提供账户和编码辅助。 / Construct chain signature QR code and signature materials to provide account and code assistance.

use crate::session::chain_sign_sessions;
use crate::session::remember_chain_sign_session;
use crate::session::ChainSignSession;
use codec::Encode;
use nodedesktop::constants::RPC_RESPONSE_LIMIT_SMALL;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use sha2::Digest;
use sha2::Sha256;

use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

pub const QR_V1: &str = "QR_V1";

pub const DEFAULT_TTL_SECS: u64 = primitives::sign::QR_SIGN_REQUEST_LIFETIME_SECS;

const RPC_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// 提交后给本地交易池更新 next-index 的短暂观察延迟，与 PoW 出块时间无关。 / The brief observation delay of updating the next-index to the local trading pool after submission has nothing to do with the PoW block time.
const POST_SUBMIT_AUDIT_DELAY: Duration = Duration::from_secs(10);

/// 地址前缀沿用本国手写协议常量。 / Use the national handwritten address prefix.
use primitives::core_const::CC58_FORMAT as CC58_PREFIX;
use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};

/// 冷签交易统一使用 immortal era，前端保留的 sign_block_number 固定回传 0。 / The cold signature transaction uses immortal era uniformly, and the sign_block_number reserved by the front-end is fixed back to 0.
pub const IMMORTAL_SIGN_BLOCK_NUMBER: u64 = 0;

pub const QR_KIND_SIGN_REQUEST: u8 = primitives::sign::QR_KIND_SIGN_REQUEST;

pub const QR_KIND_SIGN_RESPONSE: u8 = primitives::sign::QR_KIND_SIGN_RESPONSE;

pub fn chain_action_code(call_data: &[u8]) -> Result<u16, String> {
    if call_data.len() < 2 {
        return Err("call_data 至少需要 pallet/call 两字节".to_string());
    }
    Ok(((call_data[0] as u16) << 8) | call_data[1] as u16)
}

// QR body 定长字段的 base64url 编解码统一走 qr-protocol 单源, / The base64url coding and decoding of the QR body fixed-length field goes to the qr-protocol single source,
// 本文件不再自带第二份实现(与 onchina 分裂会导致同一二维码一端过一端拒)。 / This document no longer has its own second implementation (splitting with onchina will cause the same QR code to be rejected at one end).
pub fn public_key_b64(public_key_bytes: &[u8]) -> Result<String, String> {
    qr_protocol::public_key_b64(public_key_bytes, "b.u").map_err(|e| e.to_string())
}

pub fn payload_b64(payload: &[u8]) -> String {
    qr_protocol::bytes_to_b64(payload)
}

fn deserialize_b64_signer_public_key<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    qr_protocol::b64_to_prefixed_hex(&value, qr_protocol::PUBLIC_KEY_BYTES, "b.u")
        .map_err(serde::de::Error::custom)
}

fn deserialize_b64_signature<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    qr_protocol::b64_to_prefixed_hex(
        &value,
        if value.len() == 4412 {
            3309
        } else {
            qr_protocol::SIGNATURE_BYTES
        },
        "b.s",
    )
    .map_err(serde::de::Error::custom)
}

fn take_chain_sign_session(request_id: &str) -> Result<ChainSignSession, String> {
    let mut sessions = chain_sign_sessions()
        .lock()
        .map_err(|_| "链交易签名 session 状态异常".to_string())?;
    sessions
        .remove(request_id)
        .ok_or_else(|| "未找到本地签名 session，请重新生成二维码".to_string())
}

pub(crate) fn normalize_hash_hex(value: &str, field: &str) -> Result<String, String> {
    let clean = value
        .trim()
        .strip_prefix("0x")
        .unwrap_or(value.trim())
        .to_ascii_lowercase();
    if clean.len() != 64 || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{field} 必须是 32 字节 hex"));
    }
    Ok(clean)
}

/// 金额格式化：带千分位逗号，保留 2 位小数。 / Amount formatting: with a thousandth comma and keep 2 decimal places.
pub fn format_amount(yuan: f64) -> String {
    let fixed = format!("{:.2}", yuan);
    let parts: Vec<&str> = fixed.split('.').collect();
    let int_part = parts[0];
    let dec_part = parts.get(1).unwrap_or(&"00");
    let negative = int_part.starts_with('-');
    let digits: &str = if negative { &int_part[1..] } else { int_part };
    let mut result = String::new();
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(ch);
    }
    let formatted: String = result.chars().rev().collect();
    if negative {
        format!("-{}.{}", formatted, dec_part)
    } else {
        format!("{}.{}", formatted, dec_part)
    }
}

// ──── QR 协议数据结构 ──── / ──── QR protocol data structure ────

/// QR_V1/k=1 签名请求 body(节点桌面端 → 离线设备)。 / QR_V1/k=1 signature request body (node desktop → offline device).
#[derive(Debug, Serialize)]
pub struct SignRequestBody {
    /// a:链交易动作码,固定为 `(pallet_index << 8) | call_index`。 / A: Chain transaction action code, fixed as `(pallet_index << 8) | call_index`.
    #[serde(rename = "a")]
    pub action: u16,
    /// g:算法提示；原生交易两种算法统一使用 V5。 / G: Algorithm prompt; V5 is used uniformly for the two algorithms of native trading.
    #[serde(rename = "g")]
    pub sig_alg: u8,
    /// u:签名账户 32B 公钥,base64url(no padding)。 / U: Signature account 32B public key, base64url(no padding).
    #[serde(rename = "u")]
    pub signer_public_key: String,
    /// d:完整 review_payload bytes,base64url(no padding)。 / D: complete review_payload bytes,base64url(no padding).
    ///
    /// 普通链交易必须可被钱包完整解码和中文展示；32B signing bytes 仅 Runtime 升级 / Ordinary chain transactions must be completely decoded and displayed in Chinese by the wallet; 32B signing bytes only Runtime upgrade
    /// hash-only 请求允许进入 QR。 / Hash-only request to allow access to QR.
    #[serde(rename = "d")]
    pub payload: String,
}

/// QR_V1 中 k=1 的 sign_request 签名请求信封。 / QR_V1/k=1 sign_request envelope。
#[derive(Debug, Serialize)]
pub struct QrSignRequest {
    #[serde(rename = "p")]
    pub proto: String,
    #[serde(rename = "k")]
    pub kind: u8,
    #[serde(rename = "i")]
    pub id: String,
    #[serde(rename = "e")]
    pub expires_at: u64,
    #[serde(rename = "b")]
    pub body: SignRequestBody,
}

/// QR_V1/k=2 签名响应 body(离线设备 → 节点桌面端)。 / QR_V1/k=2 Signature response body (offline device → node desktop).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignResponseBody {
    #[serde(rename = "u", deserialize_with = "deserialize_b64_signer_public_key")]
    pub signer_public_key: String,
    #[serde(rename = "s", deserialize_with = "deserialize_b64_signature")]
    pub signature: String,
    #[serde(rename = "q", default)]
    pub pq_public_key: Option<String>,
}

/// QR_V1 中 k=2 的 sign_response 签名响应信封。 / QR_V1/k=2 sign_response envelope。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QrSignResponse {
    #[serde(rename = "p")]
    pub proto: String,
    #[serde(rename = "k")]
    pub kind: u8,
    #[serde(rename = "i")]
    pub id: String,
    #[serde(rename = "e")]
    pub expires_at: u64,
    #[serde(rename = "b")]
    pub body: SignResponseBody,
}

/// 构建投票签名请求的结果。 / Construct the result of the voting signature request.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteSignRequestResult {
    /// 完整的 QR 签名请求 JSON 字符串。 / Complete QR signature request JSON string.
    pub request_json: String,
    /// 后端构造的完整 call data hex（不含 0x）。 / The complete call data hex of the back-end construction (excluding 0x).
    pub call_data_hex: String,
    /// 请求 ID（用于后续验证匹配）。 / Request ID (for subsequent verification matching).
    pub request_id: String,
    /// QR 审阅 payload 的 SHA-256 哈希（用于验证响应）。 / QR reviews the SHA-256 hash of payload (used to verify the response).
    pub expected_payload_hash: String,
    /// 签名时使用的 nonce（提交时必须复用）。 / Nonce used when signing (must be reused when submitting).
    pub sign_nonce: u32,
    /// 冷签交易统一使用 immortal era；该字段保留给前端会话，固定为 0。 / The cold signature transaction uses immortal era uniformly; this field is reserved for the front-end session and fixed to 0.
    pub sign_block_number: u64,
}

/// 投票提交结果。 / Vote and submit the results.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteSubmitResult {
    pub tx_hash: String,
}

/// Compact<u32> 编码（公开版本，供节点多签调用）。 / Compact<u32> encoding, exposed for node multisig callers.
pub fn encode_compact_u32_pub(value: u32) -> Vec<u8> {
    encode_compact_u32(value)
}

/// 从 CC58 展示地址解码 32 字节账户 ID。 / Display address decoding 32-byte account ID from CC58.
pub fn account_id_from_cc58_address(cc58_address: &str) -> Result<[u8; 32], String> {
    let data = bs58::decode(cc58_address)
        .into_vec()
        .map_err(|_| "CC58 地址解码失败".to_string())?;
    let (prefix, prefix_len) = nodedesktop::address::decode_cc58_prefix(&data)?;
    if prefix != CC58_PREFIX {
        return Err(format!("CC58 地址前缀无效，期望 {CC58_PREFIX}，实际 {prefix}"));
    }
    if data.len() != prefix_len + 32 + 2 {
        return Err("CC58 地址长度无效".to_string());
    }
    let (without_checksum, checksum) = data.split_at(data.len() - 2);
    let hash = blake2b_simd::Params::new()
        .hash_length(64)
        .to_state()
        .update(&[0x53, 0x53, 0x35, 0x38, 0x50, 0x52, 0x45])
        .update(without_checksum)
        .finalize();
    if checksum != &hash.as_bytes()[..2] {
        return Err("CC58 地址校验和无效".to_string());
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&data[prefix_len..prefix_len + 32]);
    Ok(out)
}

/// 首页转账共用入口：Ethereum 地址按同一 finalized 状态映射到原生账户。 / Home page transfer shared entrance: Ethereum address is mapped to the native account according to the same finalized status.
pub fn resolve_recipient_account_id(address: &str) -> Result<[u8; 32], String> {
    resolve_recipient_account_id_with_rpc(address, |method, params| {
        nodedesktop::rpc::rpc_post(
            method,
            params,
            RPC_REQUEST_TIMEOUT,
            if method == "state_getMetadata" {
                nodedesktop::constants::RPC_RESPONSE_LIMIT_LARGE
            } else {
                RPC_RESPONSE_LIMIT_SMALL
            },
        )
    })
}

fn resolve_recipient_account_id_with_rpc(
    address: &str,
    mut rpc: impl FnMut(&str, Value) -> Result<Value, String>,
) -> Result<[u8; 32], String> {
    let address = address.trim();
    let Some(ethereum) = address.strip_prefix("0x") else {
        return account_id_from_cc58_address(address);
    };
    if ethereum.len() != 40 || !ethereum.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("以太坊地址必须为 0x 加 40 位十六进制字符".into());
    }
    // 混合大小写必须先验证 EIP-55，不能先转小写抹掉校验信息。 / Mixed case must first verify EIP-55, and cannot be converted to lowercase to erase the verification information first.
    let lower = ethereum.to_ascii_lowercase();
    if ethereum.bytes().any(|b| b.is_ascii_lowercase())
        && ethereum.bytes().any(|b| b.is_ascii_uppercase())
    {
        let hash = sp_crypto_hashing::keccak_256(lower.as_bytes());
        for (i, byte) in ethereum.bytes().enumerate() {
            let nibble = if i % 2 == 0 {
                hash[i / 2] >> 4
            } else {
                hash[i / 2] & 15
            };
            if byte.is_ascii_alphabetic() && byte.is_ascii_uppercase() != (nibble >= 8) {
                return Err("以太坊地址大小写校验和无效".into());
            }
        }
    }
    let ethereum = hex::decode(lower).map_err(|_| "以太坊地址解码失败".to_string())?;
    let head = rpc("chain_getFinalizedHead", serde_json::json!([]))?;
    let head = head.as_str().ok_or("最终确认区块哈希格式无效")?;
    let head = format!("0x{}", normalize_hash_hex(head, "最终确认区块哈希")?);
    // 缺少 Revive 的旧 Runtime 也会返回空 storage；先核验该块真实存储声明。 / The old Runtime without Revive will also return empty storage; first verify the real storage declaration of the block.
    let metadata = rpc("state_getMetadata", serde_json::json!([head]))?;
    let metadata = metadata.as_str().ok_or("Runtime 元数据响应格式无效")?;
    let metadata =
        crate::codec::decode_runtime_metadata(&crate::codec::decode_hex_storage(metadata)?)?;
    // V16 扩展了 storage 元数据结构；取出三版共有的映射声明即可。 / V16 expands the storage metadata structure; just take out the mapping declarations shared by the three versions.
    macro_rules! mapping {
        ($value:expr) => {
            $value
                .pallets
                .into_iter()
                .find(|p| p.name == "Revive")
                .and_then(|p| p.storage)
                .and_then(|storage| {
                    storage
                        .entries
                        .into_iter()
                        .find(|entry| entry.name == "OriginalAccount")
                        .map(|entry| (storage.prefix, entry.ty, entry.modifier))
                })
        };
    }
    let (prefix, mapping, modifier) = match metadata {
        frame_metadata::RuntimeMetadata::V14(value) => mapping!(value),
        frame_metadata::RuntimeMetadata::V15(value) => mapping!(value),
        frame_metadata::RuntimeMetadata::V16(value) => mapping!(value),
        _ => unreachable!("元数据版本已校验"),
    }
    .ok_or("当前最终确认 Runtime 不支持 Ethereum 账户映射")?;
    if modifier != frame_metadata::v14::StorageEntryModifier::Optional
        || !matches!(&mapping, frame_metadata::v14::StorageEntryType::Map { hashers, .. }
        if hashers.as_slice() == [frame_metadata::v14::StorageHasher::Identity])
    {
        return Err("Runtime Ethereum 账户映射存储格式不受支持".into());
    }
    let mut key = nodedesktop::storage::prefix(prefix.as_bytes(), b"OriginalAccount");
    key.extend_from_slice(&ethereum);
    let mapped = rpc(
        "state_getStorage",
        serde_json::json!([format!("0x{}", hex::encode(key)), head]),
    )?;
    match mapped {
        Value::Null => {
            // 从创世同步时，本地最终块可能仍处在历史回填期间，不能把尚未索引的原生账户解析成回退账户。
            // While syncing from genesis, a historical finalized block can still be in the backfill window.
            // A missing alias in that state cannot safely be resolved to the fallback account.
            let progress = rpc(
                "state_getStorage",
                serde_json::json!([
                    format!(
                        "0x{}",
                        hex::encode(b":citizenchain:evm-account-mapping:progress:v1")
                    ),
                    head
                ]),
            )?;
            if !progress.is_null() {
                return Err("以太坊地址映射正在更新，请稍后重试".into());
            }
            // 与锁定 SDK AccountId32Mapper 的无映射规则一致。 / Consistent with the no-mapping rule of pinned SDK AccountId32Mapper.
            let mut account = [0xEE; 32];
            account[..20].copy_from_slice(&ethereum);
            Ok(account)
        }
        Value::String(value) => crate::codec::decode_hex_storage(&value)?
            .try_into()
            .map_err(|_| "Ethereum 账户映射必须为 32 字节".into()),
        _ => Err("Ethereum 账户映射响应格式无效".into()),
    }
}

/// 验证签名响应并提交 extrinsic（通用，支持 vote_transfer 和 joint_vote）。 / Verify the signature response and submit extrinsic (common, support vote_transfer and joint_vote).
///
/// call_data 由调用方根据投票类型构建。 / call_data is constructed by the caller according to the voting type.
pub fn verify_and_submit(
    request_id: &str,
    expected_public_key: &str,
    expected_payload_hash: &str,
    call_data: &[u8],
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: &str,
) -> Result<VoteSubmitResult, String> {
    verify_and_submit_with_handoff(
        request_id, expected_public_key, expected_payload_hash, call_data,
        sign_nonce, sign_block_number, response_json, |_| Ok(()),
    )
}

/// 跨链调用在首次广播前接收已校验签名原文；旧入口保持原行为。 / Cross-chain callers durably accept verified bytes before broadcasting; the existing entry retains its behavior.
pub fn verify_and_submit_with_handoff(
    request_id: &str,
    expected_public_key: &str,
    expected_payload_hash: &str,
    call_data: &[u8],
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: &str,
    handoff: impl FnOnce(&str) -> Result<(), String>,
) -> Result<VoteSubmitResult, String> {
    // 解析响应 / Parse response
    let response: QrSignResponse =
        serde_json::from_str(response_json).map_err(|e| format!("解析签名响应失败: {e}"))?;

    // 验证协议版本 / Verify the version of the protocol
    if response.proto != QR_V1 {
        return Err(format!(
            "协议版本不匹配：期望 {QR_V1}，实际 {}",
            response.proto
        ));
    }
    if response.kind != QR_KIND_SIGN_RESPONSE {
        return Err(format!(
            "二维码类型不匹配：期望 k={QR_KIND_SIGN_RESPONSE}，实际 k={}",
            response.kind
        ));
    }
    // 验证请求 ID 匹配 / Verify the matching of the request ID
    if response.id != request_id {
        return Err("请求 ID 不匹配,可能扫描了其他交易的签名".to_string());
    }
    let session = take_chain_sign_session(request_id)?;
    let now = now_secs()?;
    if session.expires_at <= now {
        return Err("签名 session 已过期，请重新生成二维码".to_string());
    }
    if response.expires_at != session.expires_at {
        return Err("签名响应过期时间与本地 session 不匹配".to_string());
    }

    // 验证公钥匹配 / Verify public key matching
    let expected_public_key = nodedesktop::validation::normalize_public_key(expected_public_key)?;
    if session.expected_public_key != expected_public_key {
        return Err("提交参数公钥与本地签名 session 不匹配".to_string());
    }
    if response.body.signer_public_key != expected_public_key {
        return Err("公钥不匹配".to_string());
    }

    let expected_payload_hash_clean =
        normalize_hash_hex(expected_payload_hash, "expected_payload_hash")?;
    if expected_payload_hash_clean != session.payload_hash_hex
        && expected_payload_hash_clean != session.payload_hash
    {
        return Err("提交参数 payload hash 与本地签名 session 不匹配".to_string());
    }
    if session.nonce != sign_nonce {
        return Err("提交参数 nonce 与本地签名 session 不匹配".to_string());
    }
    let call_data_hex = hex::encode(call_data);
    if session.call_data_hex != call_data_hex {
        return Err("提交参数 call_data 与本地签名 session 不匹配".to_string());
    }

    let public = chain_signing::parse_sr25519_public_key(&expected_public_key)?;
    let pq_public_key = response
        .body
        .pq_public_key
        .as_ref()
        .map(|encoded| {
            let encoded = qr_protocol::b64_to_prefixed_hex(
                encoded,
                chain_signing::mldsa::PUBLIC_KEY_BYTES,
                "b.q",
            )
            .map_err(|error| error.to_string())?;
            hex::decode(encoded.trim_start_matches("0x")).map_err(|error| error.to_string())
        })
        .transpose()?;
    let signature = hex::decode(response.body.signature.trim_start_matches("0x"))
        .map_err(|error| error.to_string())?;
    let signature_wire =
        chain_signing::mldsa::join_signature_parts(pq_public_key.as_deref(), &signature)?;

    let (spec_version, tx_version) = fetch_runtime_version()?;
    let genesis_hash = fetch_genesis_hash()?;
    let material = chain_signing::build_signing_material(
        call_data,
        &genesis_hash,
        sign_nonce,
        spec_version,
        tx_version,
    )?;
    let payload_hash = hex::encode(sha256_hash(&material.payload));
    let signing_payload_hash = hex::encode(sha256_hash(&material.signing_message(&public.0)));
    if session.payload_hash_hex != payload_hash || session.payload_hash != signing_payload_hash {
        return Err(format!(
            "本地签名 session payload hash 不匹配：expected={}, runtime_payload={}, signing_payload={}",
            session.payload_hash_hex, payload_hash, signing_payload_hash
        ));
    }

    let registered = if chain_signing::mldsa::signature_parts(&signature_wire)?
        .0
        .is_some()
    {
        let key = chain_signing::mldsa::PqPublicKey::<runtime::Runtime>::hashed_key_for(
            runtime::AccountId::new(public.0),
        );
        crate::query::fetch_finalized_storage(&format!("0x{}", hex::encode(key)))?.is_some()
    } else {
        false
    };
    let _ = sign_block_number;
    let extrinsic = chain_signing::assemble_account_signed_extrinsic(
        material,
        public.0,
        &signature_wire,
        registered,
    )?;
    let full_extrinsic = extrinsic.encode();

    // 先 dry-run 验证，避免提交错误交易导致链卡住 / Dry-run verification first to avoid submitting wrong transactions causing the chain to get stuck.
    let extrinsic_hex = format!("0x{}", hex::encode(&full_extrinsic));
    eprintln!(
        "[签名提交] extrinsic hex ({} bytes): {}",
        full_extrinsic.len(),
        &extrinsic_hex[..extrinsic_hex.len().min(200)]
    );
    eprintln!("[签名提交] call_data hex: 0x{}", hex::encode(call_data));

    let dry_run_result = rpc_post(
        "system_dryRun",
        Value::Array(vec![Value::String(extrinsic_hex.clone())]),
    );
    match &dry_run_result {
        Ok(v) => {
            let s = v.as_str().unwrap_or("");
            eprintln!("[签名提交] dry-run 结果: {s}");
            // dry-run 返回 SCALE 编码的 ApplyExtrinsicResult: / Dry-run returns the SCALE-encoded ApplyExtrinsicResult:
            //   0x0000 = Ok(Ok(())) 成功 / 0x0000 = Ok(Ok(())) Success
            //   0x00 01 xx = Ok(Err(DispatchError)) 可调度错误 / 0x00 01 xx = Ok(Err(DispatchError)) Schedulable Error
            //   0x01 00 xx = Err(InvalidTransaction::xxx)
            //   0x01 01 xx = Err(UnknownTransaction::xxx)
            let result_hex = s.strip_prefix("0x").unwrap_or(s);
            // dry-run 已应答但结果无法解码/为空属于异常应答，此时放行 / Dry-run has been answered but the result cannot be decoded/empty is an abnormal response, and it is released at this time.
            // 提交等于放弃校验，必须拒绝；与下方"dry-run RPC 不可用"的可用性 / Submission is equivalent to abandoning verification and must be rejected; and the availability of "dry-run RPC unavailable" below
            // 兜底是两回事。 / This is distinct from the availability fallback described below.
            let result_bytes = hex::decode(result_hex)
                .map_err(|e| format!("dry-run 结果异常，拒绝提交: {e} (raw: {s})"))?;
            if result_bytes.is_empty() {
                return Err("dry-run 返回空结果，拒绝提交".to_string());
            }
            if result_bytes[0] != 0x00 {
                // 外层 Result = Err → TransactionValidityError。 / Outer Result = Err → TransactionValidityError.
                // Future/Stale 等交易提交后只会"看似成功永不上链" / After Future/Stale and other transactions are submitted, they will only "seem to be successful and never be on the chain"
                // （Future 进 future 队列且不向 peer 广播），一律拒绝并把 / (Future enters the future queue and does not broadcast to peer), refuses all and
                // 原因抛给前端，绝不再"继续尝试提交"。 / Leave the reason to the front-end, and never "continue to try to submit".
                let reason = classify_invalid_tx(&result_bytes);
                eprintln!("[签名提交] dry-run 拒绝: {reason} (hex: {s})");
                return Err(dry_run_reject_message(&result_bytes, s));
            }
            if result_bytes.len() > 1 && result_bytes[1] != 0x00 {
                // Ok(Err(DispatchError)) — 交易格式正确但执行会失败，阻止提交 / Ok(Err(DispatchError)) - The transaction format is correct, but the execution will fail and the submission is blocked.
                return Err(format!("交易执行会失败: DispatchError (hex: {s})"));
            }
            // 0x0000 = Ok(Ok(())) → 可以提交 / 0x0000 = Ok(Ok(())) → Can be submitted
        }
        Err(e) => {
            // dry-run RPC 本身不可用（节点未启用 system_dryRun 等） / Dry-run RPC itself is not available (the node does not enable system_dryRun, etc.)
            // 时保持可用性兜底继续提交，由交易池做最终校验。 / In that case, continue submission as an availability fallback and let the transaction pool perform final validation.
            eprintln!("[签名提交] dry-run RPC 失败: {e}");
            eprintln!("[签名提交] 跳过 dry-run 检查，继续提交");
        }
    }

    // 先将确切签名交易交付持久队列，再广播；回调失败时绝不提交。
    handoff(&extrinsic_hex)?;

    // dry-run 通过后再正式提交 / After the dry-run is passed, it will be formally submitted.
    let result = rpc_post(
        "author_submitExtrinsic",
        Value::Array(vec![Value::String(extrinsic_hex)]),
    )?;

    // 提交结果必须是交易哈希字符串；其它形态说明节点应答异常， / The submission result must be a transaction hash string; other forms indicate that the node response is abnormal,
    // 必须上抛而不是用占位值伪装成功。 / It must be thrown up instead of disguising success with placeonts.
    let tx_hash = result
        .as_str()
        .ok_or_else(|| format!("author_submitExtrinsic 返回非字符串: {result}"))?
        .to_string();

    // 被交易池接受 ≠ 已上链（nonce 错位时交易进 future 队列，永不 / Accepted by the trading pool ≠ has been on the chain (when nonce is misplaced, the transaction enters the future queue, never
    // 被打包且不广播）。后台延迟核对一次 nonce 是否被消费，只打日志不阻塞。 / Packed and not broadcasted). Delay in the background to check whether nonce is consumed, only log without blocking.
    let signer_account_id = signer_account_id_from_public_key(&expected_public_key)?;
    spawn_post_submit_audit(signer_account_id, sign_nonce, tx_hash.clone());

    Ok(VoteSubmitResult { tx_hash })
}

/// 把 dry-run 拒绝结果转成抛给前端的报错文案。 / Convert the dry-run rejection result into an error copy thrown to the front-end.
fn dry_run_reject_message(result_bytes: &[u8], raw_hex: &str) -> String {
    chain_signing::dry_run_reject_message(result_bytes, raw_hex)
}

/// 解析 dry-run 返回的 TransactionValidityError。 / Parse the TransactionValidityError returned by dry-run.
fn classify_invalid_tx(result_bytes: &[u8]) -> String {
    chain_signing::classify_invalid_tx(result_bytes)
}

/// 提交后的后台核对：短暂等待交易池更新后检查账户 nonce 是否前进。 / Background check after submission: wait for the trading pool to be updated for a while and check whether the account nonce is moving forward.
///
/// `system_accountNextIndex` 包含就绪队列中的交易——nonce 未前进 / `system_accountNextIndex` contains transactions in the readiness queue - nonce has not moved forward
/// 说明当前观察没有确认交易进入就绪队列或已上链，打告警日志供排查； / It shows that the current observation has not confirmed that the transaction has entered the readiness queue or has been on the chain, and the alarm log is called for troubleshooting;
/// 该核对纯观测，不影响提交结果，沿用"submit-only + 后台观察"的既定模式。 / The check is pure observation, which does not affect the submission results, and follows the established model of "submit-only + background observation".
fn spawn_post_submit_audit(signer_account_id: String, sign_nonce: u32, tx_hash: String) {
    std::thread::spawn(move || {
        std::thread::sleep(POST_SUBMIT_AUDIT_DELAY);
        match fetch_nonce(&signer_account_id) {
            Ok(next) if next > sign_nonce => {
                eprintln!(
                    "[签名提交][后台核对] {tx_hash} nonce 已消费(next={next})，交易已上链或在就绪队列"
                );
            }
            Ok(next) => {
                eprintln!(
                    "[签名提交][后台核对] ⚠ {tx_hash} 尚未在交易池或链上确认 nonce 消费(next={next}, 期望 >{sign_nonce})，请继续查询交易状态"
                );
            }
            Err(e) => {
                eprintln!("[签名提交][后台核对] {tx_hash} nonce 查询失败，无法核对: {e}");
            }
        }
    });
}

// ──── RPC 查询 ──── / ──── RPC query ────

// chain_query(最终确认块读取 finalized 收口)复用本封装,放宽到 pub(crate)。 / chain_query (final confirmation block reading finalized closure) reuse book encapsulation, relax to pub(crate).
pub fn rpc_post(method: &str, params: Value) -> Result<Value, String> {
    nodedesktop::rpc::rpc_post(
        method,
        params,
        RPC_REQUEST_TIMEOUT,
        RPC_RESPONSE_LIMIT_SMALL,
    )
}

pub fn fetch_runtime_version() -> Result<(u32, u32), String> {
    let result = rpc_post("state_getRuntimeVersion", Value::Array(vec![]))?;
    let spec = result
        .get("specVersion")
        .and_then(|v| v.as_u64())
        .ok_or("缺少 specVersion")?;
    let tx = result
        .get("transactionVersion")
        .and_then(|v| v.as_u64())
        .ok_or("缺少 transactionVersion")?;
    Ok((spec as u32, tx as u32))
}

/// 构建链交易冷签审阅 payload 与实际签名字节。 / Build chain transaction cold signature review payload and actual signature bytes.
pub fn build_signing_payloads(
    account: &[u8; 32],
    call_data: &[u8],
    genesis_hash: &[u8; 32],
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    chain_signing::build_signing_payloads(
        account,
        call_data,
        genesis_hash,
        nonce,
        spec_version,
        tx_version,
    )
}

pub fn fetch_genesis_hash() -> Result<[u8; 32], String> {
    let result = rpc_post(
        "chain_getBlockHash",
        Value::Array(vec![Value::Number(0.into())]),
    )?;
    let hash_str = result.as_str().ok_or("genesis hash 格式无效")?;
    decode_hash32(hash_str)
}

/// 从当前 sr25519 签名公钥按 runtime 账户识别规则得到唯一账户 ID 文本。 / From the current sr25519 signature public key, the unique account ID text is obtained according to the runtime account identification rules.
pub fn signer_account_id_from_public_key(signer_public_key: &str) -> Result<String, String> {
    let signer_public_key = nodedesktop::validation::normalize_public_key(signer_public_key)?;
    let public = chain_signing::parse_sr25519_public_key(&signer_public_key)?;
    let account_id = chain_signing::account_id_from_public(public);
    let account_id_bytes: [u8; 32] = account_id.into();
    Ok(format!("0x{}", hex::encode(account_id_bytes)))
}

pub fn fetch_nonce(account_id: &str) -> Result<u32, String> {
    let account_id = nodedesktop::validation::normalize_account_id(account_id)?;
    let cc58 = account_id_to_cc58(
        &hex::decode(account_id.trim_start_matches("0x"))
            .map_err(|e| format!("账户 ID 解码失败: {e}"))?,
    )?;
    let result = rpc_post(
        "system_accountNextIndex",
        Value::Array(vec![Value::String(cc58)]),
    )?;
    result
        .as_u64()
        .map(|v| v as u32)
        .ok_or_else(|| "nonce 格式无效".to_string())
}

// ──── 编码工具 ──── / ──── Coding tool ────

fn decode_hash32(hex_str: &str) -> Result<[u8; 32], String> {
    let clean = hex_str.strip_prefix("0x").unwrap_or(hex_str);
    let bytes = hex::decode(clean).map_err(|e| format!("哈希解码失败: {e}"))?;
    if bytes.len() != 32 {
        return Err(format!("哈希长度无效：期望 32 字节，实际 {}", bytes.len()));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

/// Compact<u32> 编码（SCALE）。 / Compact<u32> code (SCALE).
pub fn encode_compact_u32(value: u32) -> Vec<u8> {
    if value < 0x40 {
        vec![(value as u8) << 2]
    } else if value < 0x4000 {
        let v = ((value as u16) << 2) | 0x01;
        vec![v as u8, (v >> 8) as u8]
    } else if value < 0x4000_0000 {
        let v = (value << 2) | 0x02;
        v.to_le_bytes().to_vec()
    } else {
        let mut out = vec![0x03u8]; // 大整数模式。 / big-integer mode
        out.extend_from_slice(&value.to_le_bytes());
        out
    }
}

/// 按本国协议前缀编码32字节账户，支持标准单字节和双字节前缀。 / Encode a 32-byte account with the national prefix.
pub fn account_id_to_cc58(account_id: &[u8]) -> Result<String, String> {
    let bytes: [u8; 32] = account_id.try_into().map_err(|_| "账户 ID 长度必须为 32 字节".to_string())?;
    Ok(sp_core::crypto::AccountId32::new(bytes)
        .to_cc58check_with_version(Cc58AddressFormat::custom(CC58_PREFIX)))
}

pub fn sha256_hash(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let result = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    out
}

/// SHA-256 哈希（供 activation 模块调用）。 / SHA-256 hash (for activation module call).
pub fn sha256_hash_public(data: &[u8]) -> [u8; 32] {
    sha256_hash(data)
}

/// 当前 Unix 秒。 / Current Unix seconds.
///
/// 系统时钟早于 epoch 属于环境故障；静默返回 0 会让 QR 请求一出生 / The system clock is earlier than epoch, which is an environmental failure; silent return to 0 will cause the QR request to be born.
/// 就过期（issued_at=0），冷钱包只报"协议过期"而毫无线索，必须显式失败。 / As for the expiration (issued_at=0), the cold wallet only reports "the agreement has expired" without any clue, and it must fail explicitly.
pub fn now_secs() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|e| format!("系统时钟异常（早于 Unix epoch）: {e}"))
}

pub fn generate_request_id(prefix: &str) -> String {
    let random_bytes: [u8; 16] = rand::random();
    format!("{}-{}", prefix, hex::encode(random_bytes))
}

/// 生成请求 ID（供 activation 模块调用）。 / Generate the request ID (for activation module call).
pub fn generate_request_id_public(prefix: &str) -> String {
    generate_request_id(prefix)
}

/// 通用签名请求构建：给定 call_data,返回完整的 QR_V1/k=1 签名请求。 / General signature request construction: Given call_data, return the complete QR_V1/k=1 signature request.
///
/// 供 transaction 模块等外部调用方使用，避免重复获取链上参数和构建 review_payload。 / For external callers such as transaction modules to avoid repeated acquisition of on-chain parameters and construction of review_payload.
pub fn build_sign_request_from_call_data(
    signer_public_key: &str,
    public_key_bytes: &[u8],
    call_data: &[u8],
) -> Result<VoteSignRequestResult, String> {
    let signer_public_key = nodedesktop::validation::normalize_public_key(signer_public_key)?;
    let signer_account_id = signer_account_id_from_public_key(&signer_public_key)?;
    let (spec_version, tx_version) = fetch_runtime_version()?;
    let genesis_hash = fetch_genesis_hash()?;
    let nonce = fetch_nonce(&signer_account_id)?;

    let (payload, signing_bytes) = build_signing_payloads(
        &chain_signing::parse_sr25519_public_key(&signer_public_key)?.0,
        call_data,
        &genesis_hash,
        nonce,
        spec_version,
        tx_version,
    )?;
    let payload_hash = sha256_hash(&payload);
    let payload_hash_hex = hex::encode(payload_hash);
    let payload_hash = hex::encode(sha256_hash(&signing_bytes));
    let request_id = generate_request_id("chain");

    let now = now_secs()?;
    let expires_at = now + DEFAULT_TTL_SECS;
    let request = QrSignRequest {
        proto: QR_V1.to_string(),
        kind: QR_KIND_SIGN_REQUEST,
        id: request_id.clone(),
        expires_at,
        body: SignRequestBody {
            action: chain_action_code(call_data)?,
            sig_alg: 0,
            signer_public_key: public_key_b64(public_key_bytes)?,
            payload: payload_b64(&payload),
        },
    };

    let request_json =
        serde_json::to_string(&request).map_err(|e| format!("序列化签名请求失败: {e}"))?;
    remember_chain_sign_session(
        request_id.clone(),
        ChainSignSession {
            expected_public_key: signer_public_key,
            call_data_hex: hex::encode(call_data),
            payload_hash_hex: payload_hash_hex.clone(),
            payload_hash,
            nonce,
            expires_at,
        },
    )?;

    Ok(VoteSignRequestResult {
        request_json,
        call_data_hex: hex::encode(call_data),
        request_id,
        expected_payload_hash: format!("0x{}", payload_hash_hex),
        sign_nonce: nonce,
        sign_block_number: IMMORTAL_SIGN_BLOCK_NUMBER,
    })
}
#[cfg(test)]
#[path = "../tests/signing.rs"]
mod tests;

/// 只验证钱包对原始消息的持有证明；不读取密钥、不生成或提交链交易。 / Only verify the proof of the wallet's holding of the original message; do not read the key, do not generate or submit chain transactions.
/// 二维码s/q编解码和两种算法均委托现有所属库，账户必须与公钥派生值一致。 / The QR code s/q coding and decoding and the two algorithms are entrusted to the existing library, and the account must be consistent with the derived value of the public key.
pub fn verify_message_signature(
    account: &[u8; 32],
    message: &[u8],
    body: &SignResponseBody,
) -> Result<bool, String> {
    let signature = hex::decode(body.signature.strip_prefix("0x").ok_or("签名hex缺前缀")?)
        .map_err(|e| e.to_string())?;
    let pq = body
        .pq_public_key
        .as_deref()
        .map(|q| {
            qr_protocol::b64_to_prefixed_hex(q, chain_signing::mldsa::PUBLIC_KEY_BYTES, "b.q")
                .map_err(|e| e.to_string())
                .and_then(|s| hex::decode(s.trim_start_matches("0x")).map_err(|e| e.to_string()))
        })
        .transpose()?;
    if let Some(public) = pq {
        let wire = chain_signing::mldsa::join_signature_parts(Some(&public), &signature)?;
        let (public, signature) = chain_signing::mldsa::decode_pq_signature(&wire)?;
        return Ok(chain_signing::mldsa::verify_account_signature(
            account, &public, message, &signature,
        ));
    }
    use sp_core::Pair;
    let signature: [u8; 64] = signature
        .try_into()
        .map_err(|_| "sr25519签名长度无效，PQ响应须提供公钥")?;
    Ok(sp_core::sr25519::Pair::verify(
        &sp_core::sr25519::Signature::from_raw(signature),
        message,
        &sp_core::sr25519::Public::from_raw(*account),
    ))
}
