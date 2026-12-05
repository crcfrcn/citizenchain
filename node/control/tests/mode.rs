//! 验证SDK模式选择、持久化和真实运行状态。 / Verify SDK mode selection, persistence and effective mode.

use crate::mode::{build_node_mode_state, NodeMode, NodeModeStatus, read_selected_mode, write_selected_mode};

#[test]
fn canon_and_pruned_are_enabled_with_sdk_arguments() {
    let state = build_node_mode_state(NodeMode::Canon, None);
    assert_eq!(state.options.len(), 2);
    assert!(state.options.iter().all(|item| item.enabled && item.implementation_status == NodeModeStatus::Active));
    assert_eq!(state.options[0].label, "归档全节点");
    assert_eq!(state.options[1].label, "剪裁全节点");
    assert_eq!(NodeMode::Canon.pruning_arg(), "archive-canonical");
    assert_eq!(NodeMode::Pruned.pruning_arg(), "512");
    assert_eq!(NodeMode::Canon.directory(), "canon");
    assert_eq!(NodeMode::Pruned.directory(), "pruned");
}

#[test]
fn selected_mode_does_not_pretend_to_change_running_configuration() {
    let state = build_node_mode_state(NodeMode::Pruned, Some(NodeMode::Canon));
    assert_eq!(state.selected_mode, NodeMode::Pruned);
    assert_eq!(state.effective_mode, Some(NodeMode::Canon));
    assert_eq!(build_node_mode_state(NodeMode::Canon, None).effective_mode, None);
}

#[test]
fn mode_selection_defaults_to_canon_and_persists_until_changed() {
    let root = std::path::PathBuf::from(std::env::var_os("CITIZENCHAIN_WORK_DIR").unwrap_or_else(|| std::env::temp_dir().into_os_string()))
        .join(format!("mode-selection-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap(); }
    let path = root.join("node-mode.json");
    assert_eq!(read_selected_mode(&path).unwrap(), NodeMode::Canon);
    write_selected_mode(&path, NodeMode::Pruned).unwrap();
    for _ in 0..2 { assert_eq!(read_selected_mode(&path).unwrap(), NodeMode::Pruned); }
    write_selected_mode(&path, NodeMode::Canon).unwrap();
    assert_eq!(read_selected_mode(&path).unwrap(), NodeMode::Canon);
    std::fs::write(&path, "invalid json").unwrap();
    assert!(read_selected_mode(&path).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn old_and_unknown_mode_values_are_not_compatibility_aliases() {
    for mode in ["archive", "normal", "communication", "light", ""] {
        assert!(NodeMode::from_wire_value(mode).is_err(), "{mode}");
    }
    assert_eq!(NodeMode::from_wire_value("canon").unwrap(), NodeMode::Canon);
    assert_eq!(NodeMode::from_wire_value("pruned").unwrap(), NodeMode::Pruned);
}

#[test]
fn descriptions_distinguish_canonical_history_from_512_block_window() {
    let state = build_node_mode_state(NodeMode::Canon, Some(NodeMode::Canon));
    assert_eq!(state.options[0].description, "保留全部主链历史，清理淘汰分叉。");
    assert_eq!(state.options[1].description, "保留最近512个最终块的数据，减少存储占用。");
}
