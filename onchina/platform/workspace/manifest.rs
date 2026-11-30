//! 将登录态业务能力整理成操作、显示和记录页面清单。 / Organize the login business capabilities into a list of operation, display and recording pages.

use crate::modules::capability::CapabilitySet;

use super::kind::workspace_kind_for;
use super::model::{
    InstitutionWorkspace, WorkspaceAction, WorkspaceActionItem, WorkspaceKind, WorkspaceModule,
    WorkspaceSection, WorkspaceSectionKind,
};

pub fn action(action: WorkspaceAction, title: &str, enabled: bool) -> WorkspaceActionItem {
    WorkspaceActionItem {
        action,
        title: title.to_string(),
        enabled,
    }
}

pub fn section(
    workspace_section: WorkspaceSectionKind,
    workspace_section_title: &str,
    workspace_actions: Vec<WorkspaceActionItem>,
) -> WorkspaceSection {
    WorkspaceSection {
        workspace_section,
        workspace_section_title: workspace_section_title.to_string(),
        workspace_actions,
    }
}

fn workspace_title(
    workspace_kind: WorkspaceKind,
    cid_short_name: Option<&str>,
    institution_code: &str,
) -> String {
    let fallback = match workspace_kind {
        WorkspaceKind::Registry => "注册局工作台",
        WorkspaceKind::Private => "私权机构工作台",
        WorkspaceKind::Judicial => "司法院工作台",
        WorkspaceKind::Legislation => "立法机构工作台",
        WorkspaceKind::Public => "公权机构工作台",
        WorkspaceKind::Unincorporated => "非法人机构工作台",
    };
    cid_short_name
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!("{v}工作台"))
        .unwrap_or_else(|| format!("{institution_code}{fallback}"))
}

pub fn own_institution_sections(_capabilities: CapabilitySet) -> Vec<WorkspaceSection> {
    vec![
        section(WorkspaceSectionKind::Operations, "操作", Vec::new()),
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
                false,
            )],
        ),
    ]
}

/// 构建当前登录机构的工作台清单。 / Build a workbench list of the current registered institution.
pub fn build_institution_workspace(
    catalog: &crate::modules::ModuleCatalog,
    institution_code: &str,
    cid_short_name: Option<&str>,
    capabilities: CapabilitySet,
    mut workspace_modules: Vec<WorkspaceModule>,
) -> InstitutionWorkspace {
    let workspace_kind = workspace_kind_for(catalog, institution_code);
    let workspace_sections = catalog
        .workspace(institution_code)
        .map(|w| w.sections)
        .unwrap_or_else(|| own_institution_sections(capabilities));
    // 宿主汇总已装载入口；业务进程的local实现不是宿主安装目录。 / The host summary has loaded the entrance; the local implementation of the business process is not the host installation directory.
    // 实例级业务标识保留原职责，默认工作台不再独占宿主模块清单。 / The instance-level business identification retains its original responsibilities, and the default workbench no longer monopolizes the host module list.
    if catalog.local.is_none() {
        for id in catalog.workspace_ids(institution_code) {
            if !workspace_modules.contains(&id) {
                workspace_modules.push(id);
            }
        }
    }
    InstitutionWorkspace {
        workspace_kind,
        workspace_title: workspace_title(workspace_kind, cid_short_name, institution_code),
        workspace_sections,
        workspace_modules,
    }
}
