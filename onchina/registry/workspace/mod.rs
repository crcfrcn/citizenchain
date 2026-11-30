//! 按机构能力生成注册局工作台分区。 / Generate the workbench subdivision of the registry bureau according to the capacity of the institution.

use onchina::modules::capability::CapabilitySet;
use onchina::workspace::manifest::{action, section};
use onchina::workspace::model::{WorkspaceSection, WorkspaceSectionKind};
#[path = "operations.rs"]
mod operations;
pub(crate) fn registry_sections(capabilities: CapabilitySet) -> Vec<WorkspaceSection> {
    vec![
        section(
            WorkspaceSectionKind::Operations,
            "操作",
            operations::operations(capabilities),
        ),
        section(
            WorkspaceSectionKind::Display,
            "显示",
            vec![action(
                "view_institution_profile".to_string(),
                "本机构信息",
                true,
            )],
        ),
        section(
            WorkspaceSectionKind::Records,
            "记录",
            vec![action(
                "view_operation_records".to_string(),
                "操作记录",
                capabilities.can_manage_institutions,
            )],
        ),
    ]
}

#[path = "actions.rs"]
pub(crate) mod actions;
