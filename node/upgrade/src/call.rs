//! 校验升级原因、PoW参数及WASM输入，构造运行时升级提案。 / Check the reason for the upgrade, PoW parameters and WASM input, and construct a runtime upgrade proposal.

use codec::{Decode, DecodeAll, Encode};
use nodeclient::signing::encode_compact_u32;
use sp_crypto_hashing::twox_128;

const RUNTIME_UPGRADE_PALLET_INDEX: u8 = 12;

const PROPOSE_RUNTIME_UPGRADE_CALL_INDEX: u8 = 0;

const MAX_WASM_BYTES: usize = 5 * 1_048_576;
const MAX_REASON_BYTES: usize = 1024;

const COMMITTEE_ROLE_CODE: &[u8] = b"COMMITTEE_MEMBER";

/// 与页面构建、提交使用相同的规范化；字节上限保持当前链上规则。 / Use the same normalization as page construction and submission; the byte limit maintains the current on-chain rules.
pub(crate) fn normalize_reason(reason: &str) -> Result<&str, String> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err("升级理由不能为空".to_string());
    }
    if reason.len() > MAX_REASON_BYTES {
        return Err(format!(
            "升级理由不能超过 {MAX_REASON_BYTES} 字节，当前 {} 字节",
            reason.len()
        ));
    }
    Ok(reason)
}

/// 提前提示 difficulty::stage_params 的既有拒绝条件；链上校验仍是最终依据。 / Prompt in advance the existing rejection conditions of difficulty::stage_params; on-chain verification is still the final basis.
pub(crate) fn validate_pow_params(
    proposed: difficulty::PowDifficultyParams,
    active: difficulty::PowDifficultyParams,
    has_pending: bool,
) -> Result<(), String> {
    proposed.validate().map_err(str::to_string)?;
    if proposed.algorithm_version != genesis::pow_const::POW_ALGORITHM_VERSION {
        return Err("当前 Runtime 不支持该 PoW 算法版本".to_string());
    }
    if has_pending {
        return Err("已有待生效 PoW 参数，请生效后重新读取参数并生成签名".to_string());
    }
    let mut values = proposed;
    values.params_version = active.params_version;
    if values == active {
        if proposed.params_version != active.params_version {
            return Err("PoW 参数未变时，参数版本必须保持不变".to_string());
        }
    } else if proposed.params_version != active.params_version.saturating_add(1) {
        return Err("修改 PoW 参数时，参数版本必须在链上当前版本基础上精确加一".to_string());
    }
    Ok(())
}
pub(crate) fn validate_wasm(wasm_code: &[u8]) -> Result<(), String> {
    if wasm_code.is_empty() {
        return Err("WASM 文件为空".into());
    }
    if wasm_code.len() > MAX_WASM_BYTES {
        return Err("WASM 文件超过 5MB 上限".into());
    }
    Ok(())
}

/// 构建运行期协议升级提案 call_data: Upgrade.propose_runtime_upgrade(...)。 / Build a runtime protocol upgrade proposal call_data: Upgrade.propose_runtime_upgrade(...).
pub(crate) fn propose_runtime_upgrade(
    actor_cid_number: &str,
    wasm_code: &[u8],
    reason: &str,
    pow_params: difficulty::PowDifficultyParams,
) -> Result<Vec<u8>, String> {
    if actor_cid_number.is_empty()
        || actor_cid_number.len() > genesis::core_const::CID_NUMBER_MAX_BYTES as usize
    {
        return Err("actor_cid_number 超出链上协议范围".to_string());
    }
    let reason_bytes = normalize_reason(reason)?.as_bytes();

    let reason_compact = encode_compact_u32(reason_bytes.len() as u32);
    let wasm_compact = encode_compact_u32(wasm_code.len() as u32);

    let mut call_data = Vec::with_capacity(
        2 + reason_compact.len() + reason_bytes.len() + wasm_compact.len() + wasm_code.len(),
    );
    call_data.push(RUNTIME_UPGRADE_PALLET_INDEX);
    call_data.push(PROPOSE_RUNTIME_UPGRADE_CALL_INDEX);
    call_data.extend_from_slice(&encode_compact_u32(actor_cid_number.len() as u32));
    call_data.extend_from_slice(actor_cid_number.as_bytes());
    call_data.extend_from_slice(&encode_compact_u32(COMMITTEE_ROLE_CODE.len() as u32));
    call_data.extend_from_slice(COMMITTEE_ROLE_CODE);
    call_data.extend_from_slice(&reason_compact);
    call_data.extend_from_slice(reason_bytes);
    call_data.extend_from_slice(&wasm_compact);
    call_data.extend_from_slice(wasm_code);
    call_data.extend_from_slice(&pow_params.encode());
    Ok(call_data)
}


fn pow_storage_key(name: &[u8]) -> String {
    let key = [
        twox_128(b"Difficulty").as_slice(),
        twox_128(name).as_slice(),
    ]
    .concat();
    format!("0x{}", hex::encode(key))
}

fn decode_pow_storage<T: Decode>(raw: &str, name: &str) -> Result<T, String> {
    let bytes = hex::decode(raw.trim_start_matches("0x"))
        .map_err(|e| format!("{name} 十六进制解码失败: {e}"))?;
    T::decode_all(&mut bytes.as_slice()).map_err(|_| format!("{name} SCALE 编码非规范或无效"))
}

/// 两项状态固定在同一个 finalized 哈希，不混读不同区块或把未知状态当作无待生效参数。 / The two states are fixed in the same finalized hash, and do not read different blocks or treat the unknown state as a pending parameter.
pub(crate) fn read_pow_snapshot_at<F>(
    finalized_hash: &str,
    mut read: F,
) -> Result<
    (
        difficulty::PowDifficultyParams,
        Option<difficulty::PendingPowDifficultyParams>,
    ),
    String,
>
where
    F: FnMut(&str, &str) -> Result<Option<String>, String>,
{
    let raw = read(&pow_storage_key(b"ActiveParams"), finalized_hash)?
        .ok_or("链上缺少 Difficulty::ActiveParams")?;
    let active: difficulty::PowDifficultyParams = decode_pow_storage(&raw, "PoW 生效参数")?;
    active.validate().map_err(str::to_string)?;
    let pending = read(&pow_storage_key(b"PendingParams"), finalized_hash)?
        .map(|raw| decode_pow_storage(&raw, "PoW 待生效参数"))
        .transpose()?;
    Ok((active, pending))
}

fn fetch_pow_snapshot() -> Result<
    (
        difficulty::PowDifficultyParams,
        Option<difficulty::PendingPowDifficultyParams>,
    ),
    String,
> {
    let hash = nodeclient::query::fetch_finalized_head()?;
    read_pow_snapshot_at(&hash, nodeclient::query::fetch_storage_at)
}

pub fn preflight_pow_params(params: difficulty::PowDifficultyParams) -> Result<(), String> {
    let (active, pending) = fetch_pow_snapshot()?;
    validate_pow_params(params, active, pending.is_some())
}

/// 工作台沿用节点当前 PoW 快照和升级调用编码。WASM 由操作员选择并在内存校验。
pub fn governance_upgrade(cid: &str, wasm: &[u8], reason: &str, params: difficulty::PowDifficultyParams) -> Result<Vec<u8>, String> {
    validate_wasm(wasm)?;
    preflight_pow_params(params)?;
    propose_runtime_upgrade(cid, wasm, reason, params)
}

/// 返回用于填写升级表单的当前链上参数。
pub fn governance_pow() -> Result<difficulty::PowDifficultyParams, String> {
    fetch_pow_snapshot().map(|(active, _)| active)
}

#[cfg(test)]
#[path = "../tests/integration.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit.rs"]
mod unit_tests;
