//! 持久化并清理待生效的GRANDPA密钥更换记录。 / PERSISTENT AND CLEAN UP THE EFFECTIVE GRANDPA KEY REPLACEMENT RECORD.

use crate::key::types::{GrandpaKeyChangeStatus, PendingKeyChange};

use std::fs;
use std::io::ErrorKind;

use tauri::AppHandle;

const PENDING_STATE_FILE: &str = "grandpa-key-change.json";

fn pending_state_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(nodedesktop::security::national_data_dir(app)?.join(PENDING_STATE_FILE))
}

/// 读取原待生效换钥状态，缺少记录时返回空状态。 / Read the original key change status to be effective, and return to the empty state when the record is missing.
pub fn load_pending(app: &AppHandle) -> Result<Option<PendingKeyChange>, String> {
    let path = pending_state_path(app)?;
    let Some(raw) = nodedesktop::security::read_text(&path)? else { return Ok(None) };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|error| format!("解析 GRANDPA 换钥状态失败: {error}"))
}

pub(crate) fn save_pending(app: &AppHandle, pending: &PendingKeyChange) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(pending)
        .map_err(|error| format!("编码 GRANDPA 换钥状态失败: {error}"))?;
    nodedesktop::security::write_text_atomic(&pending_state_path(app)?, &format!("{raw}\n"))
        .map_err(|error| format!("保存 GRANDPA 换钥状态失败: {error}"))
}

/// 按原幂等规则清理待生效换钥状态记录。 / Clear the pending key-rotation state using the existing idempotent rules.
pub fn clear_pending(app: &AppHandle) -> Result<(), String> {
    match fs::remove_file(pending_state_path(app)?) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("删除 GRANDPA 换钥状态失败: {error}")),
    }
}

/// 提供工作台可见的本机待生效换钥状态。
pub fn governance_status(app: &AppHandle) -> Result<GrandpaKeyChangeStatus, String> {
    let Some(pending) = load_pending(app)? else {
        return Ok(GrandpaKeyChangeStatus {
            pending: false,
            actor_cid_number: None,
            old_public_key: None,
            new_public_key: None,
            change_kind: None,
            tx_hash: None,
        });
    };
    Ok(GrandpaKeyChangeStatus {
        pending: true,
        actor_cid_number: Some(pending.actor_cid_number),
        old_public_key: Some(pending.old_public_key),
        new_public_key: Some(pending.new_public_key),
        change_kind: Some(
            match pending.change_kind {
                crate::key::types::LocalChangeKind::RoutineRotation => "routine_rotation",
                crate::key::types::LocalChangeKind::EmergencyRecovery => "emergency_recovery",
            }
            .to_string(),
        ),
        tx_hash: pending.tx_hash,
    })
}
