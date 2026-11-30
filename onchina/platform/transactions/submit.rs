//! 组装冷签交易，核验签名材料后提交并读取准确最终执行结果。 / Assemble the cold signature transaction, check the signature verification materials, submit and read the accurate final execution result.

use codec::Encode;
use serde_json::{json, Value};
use sp_core::crypto::Cc58Codec;
use subxt::tx::SubmittableTransaction;

use super::chain_url::{chain_http_url, chain_ws_url, online_client};

const RPC_TIMEOUT_SECS: u64 = 10;
/// 客户端等待确认的观察窗口，不是 PoW 最晚出块期限；窗口结束后交易仍可能继续等待进块。 / The observation window where the client is waiting for confirmation is not the latest block period of PoW; after the end of the window, the transaction may continue to wait for the block.
const WAIT_CONFIRMATION_OBSERVATION_SECS: u64 = 20 * 60;
/// 单次请求最多扫描的 finalized 块数，防止长期会话把一次 HTTP 请求放大成无界 O(N)。 / The maximum number of finalized blocks scanned in a single request prevents a long-term session from enlarging an HTTP request into an boundless O(N).
const FINALIZED_RECOVERY_BATCH_BLOCKS: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub struct FinalizedChainSubmit {
    pub tx_hash: String,
    pub block_number: u64,
    pub block_hash: [u8; 32],
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SubmissionAttempt {
    pub(crate) tx_hash: String,
    pub(crate) from_block_number: u64,
    pub(crate) from_block_hash: [u8; 32],
    pub(crate) recovery_block_number: Option<u64>,
    pub(crate) recovery_block_hash: Option<[u8; 32]>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FinalizedRecoveryScan {
    Found(FinalizedChainSubmit),
    /// 本批尚未抵达提交前锚点；游标指向下一批第一个尚未扫描的块。 / This batch has not yet reached the anchor point before submission; the cursor points to the next batch of the first block that has not been scanned.
    Continue {
        cursor_block_number: u64,
        cursor_block_hash: [u8; 32],
    },
    /// 已完整扫描到提交前 finalized 锚点，目标交易不在该区间内。 / It has been completely scanned to the finalized anchor point before submission, and the target transaction is not in this interval.
    Exhausted,
}

#[derive(Debug)]
pub(crate) struct ChainSubmitError {
    message: String,
    submitted_tx_hash: Option<String>,
}

impl ChainSubmitError {
    fn submitted_unconfirmed(tx_hash: String, message: String) -> Self {
        Self {
            message,
            submitted_tx_hash: Some(tx_hash),
        }
    }

    pub(crate) fn submitted_tx_hash(&self) -> Option<&str> {
        self.submitted_tx_hash.as_deref()
    }
}

impl std::fmt::Display for ChainSubmitError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl From<String> for ChainSubmitError {
    fn from(message: String) -> Self {
        Self {
            message,
            submitted_tx_hash: None,
        }
    }
}

/// prepare 阶段产物:随会话持久化,submit 阶段重建校验。 / Prepare stage artifacts: with session persistence, rebuild verification in the submit stage.
pub struct PreparedChainSign {
    pub nonce: u32,
    /// 给 QR `b.d` 的完整审阅载荷字节；不得用 32 字节签名哈希替代。 / Give QR `b.d` a full review load bytes; do not replace it with a 32-byte signature hash.
    pub payload: Vec<u8>,
    /// sha256(签名输入) hex,submit 阶段重建校验防 runtime 漂移。 / Sha256 (signature input) hex, submit stage reconstruction verification to prevent runtime drift.
    pub signing_hash_hex: String,
}

async fn rpc_post(method: &str, params: Value) -> Result<Value, String> {
    let url = chain_http_url()?;
    // 与链读入口共用桌面证书信任，超时仍按每次 RPC 请求单独限制。 / Share desktop certificate trust with the chain read portal, and the timeout is still limited separately for each RPC request.
    let client = super::chain_url::rpc_http_client()?;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let resp: Value = client
        .post(url)
        .timeout(std::time::Duration::from_secs(RPC_TIMEOUT_SECS))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("rpc {method} request failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("rpc {method} response decode failed: {e}"))?;
    if let Some(err) = resp.get("error") {
        return Err(format!("rpc {method} error: {err}"));
    }
    resp.get("result")
        .cloned()
        .ok_or_else(|| format!("rpc {method} missing result"))
}

pub(crate) async fn fetch_runtime_version() -> Result<(u32, u32), String> {
    let result = rpc_post("state_getRuntimeVersion", Value::Array(vec![])).await?;
    let spec = result
        .get("specVersion")
        .and_then(|v| v.as_u64())
        .ok_or("runtime version missing specVersion")?;
    let tx = result
        .get("transactionVersion")
        .and_then(|v| v.as_u64())
        .ok_or("runtime version missing transactionVersion")?;
    Ok((spec as u32, tx as u32))
}

pub(crate) async fn fetch_genesis_hash() -> Result<[u8; 32], String> {
    let result = rpc_post("chain_getBlockHash", Value::Array(vec![Value::from(0)])).await?;
    let text = result.as_str().ok_or("genesis hash malformed")?;
    let bytes = hex::decode(text.strip_prefix("0x").unwrap_or(text))
        .map_err(|e| format!("genesis hash decode failed: {e}"))?;
    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| "genesis hash must be 32 bytes".to_string())
}

fn public_key_to_cc58(account_id: &str) -> Result<String, String> {
    let public = chain_signing::parse_sr25519_public_key(account_id)?;
    Ok(public.to_cc58check_with_version(sp_core::crypto::Cc58AddressFormat::custom(2027)))
}

/// 实时读链上 nonce(死规则 P-SIGN-001:nonce 只来自链,不缓存不自增)。 / Real-time reading on the chain nonce (dead rule P-SIGN-001:nonce only comes from the chain, no cache and no self-increment).
pub(crate) async fn fetch_nonce(account_id: &str) -> Result<u32, String> {
    let cc58 = public_key_to_cc58(account_id)?;
    let result = rpc_post(
        "system_accountNextIndex",
        Value::Array(vec![Value::from(cc58)]),
    )
    .await?;
    result
        .as_u64()
        .map(|v| v as u32)
        .ok_or_else(|| "accountNextIndex malformed".to_string())
}

/// prepare:实时取 nonce/版本/创世哈希,构建 QR 审阅载荷与签名校验哈希。 / Prepare: take nonce/version/creation hash in real time, build QR review load and signature verification hash.
pub async fn prepare_signing(
    call_data: &[u8],
    account_id: &str,
) -> Result<PreparedChainSign, String> {
    let nonce = fetch_nonce(account_id).await?;
    let (spec_version, tx_version) = fetch_runtime_version().await?;
    let genesis_hash = fetch_genesis_hash().await?;
    let material = chain_signing::build_signing_material(
        call_data,
        &genesis_hash,
        nonce,
        spec_version,
        tx_version,
    )?;
    Ok(PreparedChainSign {
        nonce,
        signing_hash_hex: chain_signing::sha256_hex(
            &material.signing_message(&chain_signing::parse_sr25519_public_key(account_id)?.0),
        ),
        payload: material.payload,
    })
}

/// submit:重建材料校验哈希 → 本地验签 → dry-run → 提交,返回交易哈希。 / Submit: Rebuild material verification hash → local signature verification → dry-run → submit, return to the transaction hash.
pub(crate) async fn assemble_and_submit<F>(
    call_data: &[u8],
    account_id: &str,
    signature_hex: &str,
    nonce: u32,
    expected_signing_hash: &str,
    before_submit: F,
) -> Result<FinalizedChainSubmit, ChainSubmitError>
where
    F: FnOnce(&SubmissionAttempt) -> Result<(), String>,
{
    let (spec_version, tx_version) = fetch_runtime_version().await?;
    let genesis_hash = fetch_genesis_hash().await?;
    let material = chain_signing::build_signing_material(
        call_data,
        &genesis_hash,
        nonce,
        spec_version,
        tx_version,
    )?;
    // 会话期间 runtime 版本/创世哈希不得漂移,否则签名对不上载荷。 / During the session, the runtime version/Genesis hash must not drift, otherwise the signature will not match the load.
    if chain_signing::sha256_hex(
        &material.signing_message(&chain_signing::parse_sr25519_public_key(account_id)?.0),
    ) != expected_signing_hash
    {
        return Err(
            "签名载荷与会话不一致(runtime 版本或创世哈希已变化),请重新发起"
                .to_string()
                .into(),
        );
    }

    let account = chain_signing::parse_sr25519_public_key(account_id)?.0;
    let signature = hex::decode(signature_hex.strip_prefix("0x").unwrap_or(signature_hex))
        .map_err(|e| e.to_string())?;
    let registered = if chain_signing::mldsa::signature_parts(&signature).map_err(str::to_string)?
        .0
        .is_some()
    {
        let key = chain_signing::mldsa::PqPublicKey::<runtime::Runtime>::hashed_key_for(
            runtime::AccountId::new(account),
        );
        let head = rpc_post("chain_getFinalizedHead", Value::Array(vec![])).await?;
        !rpc_post(
            "state_getStorage",
            serde_json::json!([format!("0x{}", hex::encode(key)), head]),
        )
        .await?
        .is_null()
    } else {
        false
    };
    let extrinsic = chain_signing::assemble_account_signed_extrinsic(
        material, account, &signature, registered,
    )?;
    let extrinsic_hex = chain_signing::signed_extrinsic_hex(&extrinsic);
    let extrinsic_bytes = extrinsic.encode();

    // dry-run 是提交前硬预检。任何 RuntimeApi trap、交易无效或 RPC 不可用都必须 / Dry-run is a pre-submission pre-inspection. Any RuntimeApi trap, transaction invalid or RPC unavailable must
    // 停止提交，禁止跳过预检后把 wasm panic 原样推给浏览器。 / Stop submitting, do not skip the pre-check and push the wasm panic to the browser as it is.
    match rpc_post(
        "system_dryRun",
        Value::Array(vec![Value::from(extrinsic_hex.clone())]),
    )
    .await
    {
        Ok(v) => {
            let s = v.as_str().unwrap_or("");
            let raw = s.strip_prefix("0x").unwrap_or(s);
            let bytes = hex::decode(raw)
                .map_err(|e| format!("dry-run 结果异常,拒绝提交: {e} (raw: {s})"))?;
            if bytes.is_empty() {
                return Err("dry-run 返回空结果,拒绝提交".to_string().into());
            }
            if bytes[0] != 0x00 {
                return Err(chain_signing::dry_run_reject_message(&bytes, raw).into());
            }
            if bytes.len() > 1 && bytes[1] != 0x00 {
                return Err(format!("交易执行会失败: DispatchError (hex: {s})").into());
            }
        }
        Err(e) => {
            return Err(chain_signing::preflight_reject_message(&e).into());
        }
    }

    let ws_url = chain_ws_url()?;
    let client = online_client(ws_url.as_str())
        .await
        .map_err(|e| format!("connect chain ws for finalized submit failed: {e}"))?;
    let transaction = SubmittableTransaction::from_bytes(client.clone(), extrinsic_bytes);
    let tx_hash = format!("{:#x}", transaction.hash());
    let from_block = client
        .blocks()
        .at_latest()
        .await
        .map_err(|e| format!("read pre-submit finalized block failed: {e}"))?;
    let attempt = SubmissionAttempt {
        tx_hash: tx_hash.clone(),
        from_block_number: u64::from(from_block.number()),
        from_block_hash: from_block.hash().0,
        recovery_block_number: None,
        recovery_block_hash: None,
    };
    // 在任何网络提交前先持久化 tx_hash 与 finalized 扫描锚点；DB 失败时绝不提交。 / Persistent tx_hash and finalized scanning anchor points before submitting any network; never submit when DB fails.
    before_submit(&attempt)?;
    // submit-and-watch 精确绑定本次 extrinsic；只有进入 finalized block 且出现 / Submit-and-watch accurately binds this extrinsic; only enter the finalized block and appear
    // System.ExtrinsicSuccess 才返回，Dropped/Invalid/ExtrinsicFailed/超时全部失败。 / System.ExtrinsicSuccess just returned, Dropped/Invalid/ExtrinsicFailed/Timeout all failed.
    let finalized_result = tokio::time::timeout(
        std::time::Duration::from_secs(WAIT_CONFIRMATION_OBSERVATION_SECS),
        async {
            let progress = transaction
                .submit_and_watch()
                .await
                .map_err(|e| format!("submit and watch extrinsic failed: {e}"))?;
            let finalized = progress
                .wait_for_finalized()
                .await
                .map_err(|e| format!("wait extrinsic finalized failed: {e}"))?;
            let block_hash = finalized.block_hash();
            finalized
                .wait_for_success()
                .await
                .map_err(|e| format!("finalized extrinsic execution failed: {e}"))?;
            let block = client
                .blocks()
                .at(block_hash)
                .await
                .map_err(|e| format!("read finalized extrinsic block failed: {e}"))?;
            Ok::<(u64, [u8; 32]), String>((u64::from(block.number()), block_hash.0))
        },
    )
    .await;
    let (block_number, block_hash) = match finalized_result {
        Ok(Ok(finalized)) => finalized,
        Ok(Err(message)) => {
            return Err(ChainSubmitError::submitted_unconfirmed(tx_hash, message));
        }
        Err(_) => {
            return Err(ChainSubmitError::submitted_unconfirmed(
                tx_hash,
                format!(
                    "交易 finalized 观察窗口已结束({WAIT_CONFIRMATION_OBSERVATION_SECS} 秒)，结果未知"
                ),
            ));
        }
    };

    Ok(FinalizedChainSubmit {
        tx_hash,
        block_number,
        block_hash,
    })
}

/// 恢复 submit-and-watch 断线/超时后的结果：从 finalized head（或持久化游标） / Restore the result after submit-and-watch disconnection/timeout: from finalized head (or persistent cursor)
/// 分批向提交前锚点回扫，并要求目标 extrinsic 自身存在 System.ExtrinsicSuccess。 / Scan back to the anchor points before submission in batches, and require the target extrinsic itself to exist System.ExtrinsicSuccess.
/// 只有确实扫描到锚点才返回 Exhausted；中途必须返回并持久化下一批游标。 / Only when it is really scanned to the anchor point will it return Exhausted; it must return halfway and persist the next batch of cursors.
pub(crate) async fn find_finalized_success(
    tx_hash_hex: &str,
    from_block_number: u64,
    from_block_hash: [u8; 32],
    recovery_block_number: Option<u64>,
    recovery_block_hash: Option<[u8; 32]>,
) -> Result<FinalizedRecoveryScan, String> {
    if recovery_block_number.is_some() != recovery_block_hash.is_some() {
        return Err("finalized recovery cursor is incomplete".to_string());
    }
    let raw = hex::decode(tx_hash_hex.strip_prefix("0x").unwrap_or(tx_hash_hex))
        .map_err(|e| format!("submitted tx hash decode failed: {e}"))?;
    let target_hash = subxt::utils::H256(
        <[u8; 32]>::try_from(raw.as_slice())
            .map_err(|_| "submitted tx hash must be 32 bytes".to_string())?,
    );
    let ws_url = chain_ws_url()?;
    let client = online_client(ws_url.as_str())
        .await
        .map_err(|e| format!("connect chain ws for finalized recovery failed: {e}"))?;
    let mut block = match (recovery_block_number, recovery_block_hash) {
        (Some(cursor_number), Some(cursor_hash)) => {
            let block = client
                .blocks()
                .at(subxt::utils::H256(cursor_hash))
                .await
                .map_err(|e| format!("read finalized recovery cursor block failed: {e}"))?;
            if u64::from(block.number()) != cursor_number {
                return Err("finalized recovery cursor number/hash mismatch".to_string());
            }
            block
        }
        (None, None) => client
            .blocks()
            .at_latest()
            .await
            .map_err(|e| format!("read latest finalized block failed: {e}"))?,
        _ => unreachable!("cursor completeness checked above"),
    };

    for _ in 0..FINALIZED_RECOVERY_BATCH_BLOCKS {
        let block_hash = block.hash();
        let block_number = u64::from(block.number());
        if block_number < from_block_number {
            return Err("finalized recovery cursor moved below submission anchor".to_string());
        }
        if block_has_successful_extrinsic(&block, &target_hash).await? {
            return Ok(FinalizedRecoveryScan::Found(FinalizedChainSubmit {
                tx_hash: tx_hash_hex.to_string(),
                block_number,
                block_hash: block_hash.0,
            }));
        }
        if block_number == from_block_number {
            if block_hash.0 != from_block_hash {
                return Err("finalized recovery anchor hash mismatch".to_string());
            }
            return Ok(FinalizedRecoveryScan::Exhausted);
        }
        let parent_hash = block.header().parent_hash;
        block = client
            .blocks()
            .at(parent_hash)
            .await
            .map_err(|e| format!("read parent finalized block failed: {e}"))?;
    }
    Ok(FinalizedRecoveryScan::Continue {
        cursor_block_number: u64::from(block.number()),
        cursor_block_hash: block.hash().0,
    })
}

/// 只核对已持久化的最终结果，不提交交易；拒绝非 canonical/finalized 区块和失败 extrinsic。 / Only check the persistent final results and do not submit transactions; reject non-canonical/finalized blocks and failure extrinsic.
pub(crate) async fn verify_finalized_submit(
    finalized: &FinalizedChainSubmit,
) -> Result<(), String> {
    let view = crate::chain_runtime::FinalizedChainView::connect().await?;
    if finalized.block_number > u64::from(view.block_number) {
        return Err("stored result is not finalized".into());
    }
    let rpc_url = chain_ws_url()?;
    let rpc = subxt::backend::legacy::LegacyRpcMethods::<subxt::PolkadotConfig>::new(
        super::chain_url::rpc_client(&rpc_url).await?,
    );
    let number = u32::try_from(finalized.block_number)
        .map_err(|_| "finalized block number exceeds runtime capacity")?;
    let hash = rpc
        .chain_get_block_hash(Some(number.into()))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("finalized block missing")?;
    if hash.0 != finalized.block_hash {
        return Err("stored result has noncanonical block hash".into());
    }
    let block = view
        .client
        .blocks()
        .at(hash)
        .await
        .map_err(|e| e.to_string())?;
    let raw = hex::decode(
        finalized
            .tx_hash
            .strip_prefix("0x")
            .ok_or("invalid finalized transaction hash")?,
    )
    .map_err(|e| e.to_string())?;
    let target = subxt::utils::H256(
        <[u8; 32]>::try_from(raw.as_slice())
            .map_err(|_| "invalid finalized transaction hash length")?,
    );
    if !block_has_successful_extrinsic(&block, &target).await? {
        return Err("stored finalized transaction missing".into());
    }
    Ok(())
}

async fn block_has_successful_extrinsic(
    block: &subxt::blocks::Block<subxt::PolkadotConfig, subxt::OnlineClient<subxt::PolkadotConfig>>,
    target_hash: &subxt::utils::H256,
) -> Result<bool, String> {
    let extrinsics = block
        .extrinsics()
        .await
        .map_err(|e| format!("read finalized block extrinsics failed: {e}"))?;
    for extrinsic in extrinsics.iter() {
        if extrinsic.hash() != *target_hash {
            continue;
        }
        let events = extrinsic
            .events()
            .await
            .map_err(|e| format!("read finalized extrinsic events failed: {e}"))?;
        let mut success = false;
        for event in events.iter() {
            let event =
                event.map_err(|e| format!("decode finalized extrinsic event failed: {e}"))?;
            if event.pallet_name() == "System" && event.variant_name() == "ExtrinsicFailed" {
                return Err("submitted extrinsic finalized with ExtrinsicFailed".to_string());
            }
            if event.pallet_name() == "System" && event.variant_name() == "ExtrinsicSuccess" {
                success = true;
            }
        }
        if !success {
            return Err(
                "submitted extrinsic finalized without System.ExtrinsicSuccess".to_string(),
            );
        }
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
// 交易编码夹具失败即代表链调用契约回归，断言式解包仅限测试。 / The failure of transaction coding fixtures represents the chain call contract regression testing, and assertions unpacking is only for testing.
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/transactions_submit.rs"]
mod tests;

/// 交易哈希固定32字节解析，沿用原实现。 / The transaction hash is fixed and parsed by 32 bytes, and the original implementation is used.
pub fn parse_hex32(value: &str) -> Option<[u8; 32]> {
    let raw = hex::decode(value.strip_prefix("0x")?).ok()?;
    raw.try_into().ok()
}
