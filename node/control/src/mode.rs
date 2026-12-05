//! 管理可选择节点模式、持久配置和运行能力。 / Management can select node mode, persistent configuration and operating capacity.

use serde::Deserialize;
use serde::Serialize;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::path::Path;
use tauri::AppHandle;

const NODE_MODE_FILE_NAME: &str = "node-mode.json";
pub const ARCHIVE_REQUIRED: &str = "引导节点和最终性节点只能使用归档全节点。";

/// 仅引导身份和最终性身份要求归档；普通P2P身份及最终性观察者不触发。 / Only boot and finality identities require archiving, not ordinary P2P identities or finality observers.
pub fn archive_required(bootnode: bool, finality: bool) -> bool {
    bootnode || finality
}

fn app_archive_required(app: &AppHandle) -> Result<bool, String> {
    let bootnode = crate::bootnodes::get_bootnode_key(app.clone())?.peer_id.is_some();
    let finality = sc_consensus_grandpa::key::local::get_grandpa_key(app.clone())?
        .short_name.is_some();
    Ok(archive_required(bootnode, finality))
}

fn required_node_mode(selected: NodeMode, required: bool) -> NodeMode {
    if required { NodeMode::Canon } else { selected }
}

fn validate_node_mode(selected: NodeMode, required: bool) -> Result<(), String> {
    if selected != required_node_mode(selected, required) {
        return Err(ARCHIVE_REQUIRED.into());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeMode {
    Canon,
    Pruned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeModeStatus {
    Active,
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeModeOption {
    pub mode: NodeMode,
    pub label: &'static str,
    pub implementation_status: NodeModeStatus,
    pub enabled: bool,
    pub description: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeModeState {
    pub selected_mode: NodeMode,
    pub effective_mode: Option<NodeMode>,
    pub options: Vec<NodeModeOption>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredNodeMode {
    selected_mode: String,
}

impl NodeMode {
    fn from_wire_value(value: &str) -> Result<Self, String> {
        match value.trim() {
            "canon" => Ok(Self::Canon),
            "pruned" => Ok(Self::Pruned),
            other => Err(format!("全节点模式无效：{other}。可选值为 canon、pruned")),
        }
    }

    /// SDK参数由所选模式唯一确定；不实现自己的裁剪算法。 / Map the selected mode to the SDK pruning argument.
    pub fn pruning_arg(self) -> &'static str {
        match self {
            Self::Canon => "archive-canonical",
            Self::Pruned => "512",
        }
    }

    pub fn directory(self) -> &'static str {
        self.wire_value()
    }
}

fn node_mode_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(nodedesktop::security::national_data_dir(app)?.join(NODE_MODE_FILE_NAME))
}

pub fn selected_node_mode(app: &AppHandle) -> Result<NodeMode, String> {
    read_selected_mode(&node_mode_path(app)?)
}

/// 在选择账本目录前持久化强制模式，不重命名、清理或转换原账本。 / Persist the required mode before selecting a ledger directory, without renaming, deleting or converting a ledger.
pub fn startup_node_mode(app: &AppHandle) -> Result<NodeMode, String> {
    read_startup_mode(&node_mode_path(app)?, app_archive_required(app)?)
}

fn read_startup_mode(path: &Path, required: bool) -> Result<NodeMode, String> {
    let stored = read_selected_mode(path)?;
    let selected = required_node_mode(stored, required);
    if selected != stored {
        write_selected_mode(path, selected)?;
    }
    Ok(selected)
}

fn read_selected_mode(path: &Path) -> Result<NodeMode, String> {
    let raw = match fs::read_to_string(path) {
        Ok(value) => value,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(NodeMode::Canon),
        Err(err) => return Err(format!("read node mode failed: {err}")),
    };
    let stored: StoredNodeMode =
        serde_json::from_str(&raw).map_err(|err| format!("parse node mode failed: {err}"))?;
    NodeMode::from_wire_value(&stored.selected_mode)
}

fn save_selected_node_mode(app: &AppHandle, selected_mode: NodeMode) -> Result<(), String> {
    write_selected_mode(&node_mode_path(app)?, selected_mode)
}

fn write_selected_mode(path: &Path, selected_mode: NodeMode) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(&StoredNodeMode {
        selected_mode: selected_mode.wire_value().to_string(),
    })
    .map_err(|err| format!("encode node mode failed: {err}"))?;
    nodedesktop::security::write_text_atomic(path, &format!("{raw}\n"))
        .map_err(|err| format!("write node mode failed: {err}"))
}

fn build_node_mode_state(selected_mode: NodeMode, effective_mode: Option<NodeMode>, required: bool) -> NodeModeState {
    NodeModeState {
        selected_mode: required_node_mode(selected_mode, required),
        // 全节点模式只描述链数据保存方式；聊天投递不再由区块链节点承载。 / The full-node mode only describes the chain data saving method; chat delivery is no longer carried by the blockchain node.
        effective_mode,
        options: node_mode_options(required),
    }
}

impl NodeMode {
    fn wire_value(self) -> &'static str {
        match self {
            Self::Canon => "canon",
            Self::Pruned => "pruned",
        }
    }
}

fn node_mode_options(required: bool) -> Vec<NodeModeOption> {
    vec![
        NodeModeOption {
            mode: NodeMode::Canon,
            label: "归档全节点",
            implementation_status: crate::mode::NodeModeStatus::Active,
            enabled: true,
            description: "保留全部主链历史，清理淘汰分叉。",
        },
        NodeModeOption {
            mode: NodeMode::Pruned,
            label: "剪裁全节点",
            implementation_status: NodeModeStatus::Active,
            enabled: !required,
            description: "保留最近512个最终块的数据，减少存储占用。",
        },
    ]
}

#[tauri::command]
pub fn get_node_mode(app: AppHandle) -> Result<NodeModeState, String> {
    use tauri::Manager;
    let selected_mode = selected_node_mode(&app)?;
    let required = app_archive_required(&app)?;
    let state = app.state::<crate::state::AppState>();
    let state = state.0.lock().map_err(|_| "节点状态锁异常")?;
    let effective_mode = state.node_handle.as_ref().filter(|handle| handle.is_alive())
        .and_then(|handle| handle.state_pruning.as_ref())
        .map(|pruning| if pruning.is_archive() { NodeMode::Canon } else { NodeMode::Pruned });
    Ok(build_node_mode_state(selected_mode, effective_mode, required))
}

#[tauri::command]
pub fn set_node_mode(app: AppHandle, mode: String) -> Result<NodeModeState, String> {
    if let Err(err) = nodedesktop::security::append_audit_log(&app, "set_node_mode", "attempt") {
        eprintln!("[审计] set_node_mode attempt 日志写入失败: {err}");
    }

    let selected_mode = NodeMode::from_wire_value(&mode)?;
    validate_node_mode(selected_mode, app_archive_required(&app)?)?;
    save_selected_node_mode(&app, selected_mode)?;

    if let Err(err) = nodedesktop::security::append_audit_log(&app, "set_node_mode", "success") {
        eprintln!("[审计] set_node_mode success 日志写入失败: {err}");
    }
    get_node_mode(app)
}
#[cfg(test)]
#[path = "../tests/mode.rs"]
mod tests;
