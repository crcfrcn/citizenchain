//! 组织当前机构工作台的类型和前端可渲染清单。 / Organize the type of workbench of the current institution and the front-end renderable list.

#[cfg(test)]
include!("../tests/modules.rs");

mod kind {
    //! 按机构码选择工作台类型，供界面组织使用。 / Select the workbench type according to the organization code for the use of the interface organization.

    use super::model::WorkspaceKind;

    /// 当前机构码对应的工作台类型。 / The type of workbench corresponding to the current institution code.
    pub(crate) fn workspace_kind_for(
        catalog: &crate::modules::ModuleCatalog,
        institution_code: &str,
    ) -> WorkspaceKind {
        if let Some(workspace) = catalog.workspace(institution_code) {
            return workspace.kind;
        }
        let Some(code) = genesis::cid::code::institution_code_from_str(institution_code) else {
            return WorkspaceKind::Public;
        };
        if genesis::cid::code::is_private_legal_code(&code) {
            return WorkspaceKind::Private;
        }
        if genesis::cid::code::is_unincorporated_code(&code) {
            return WorkspaceKind::Unincorporated;
        }
        WorkspaceKind::Public
    }
}
pub mod manifest {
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
        short_name: Option<&str>,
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
        short_name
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
        short_name: Option<&str>,
        capabilities: CapabilitySet,
        workspace_modules: Vec<WorkspaceModule>,
    ) -> InstitutionWorkspace {
        build_workspace(catalog, institution_code, short_name, capabilities, workspace_modules,
            workspace_kind_for(catalog, institution_code))
    }

    pub(crate) fn build_workspace(
        catalog: &crate::modules::ModuleCatalog,
        institution_code: &str,
        short_name: Option<&str>,
        capabilities: CapabilitySet,
        mut workspace_modules: Vec<WorkspaceModule>,
        workspace_kind: WorkspaceKind,
    ) -> InstitutionWorkspace {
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
            workspace_title: workspace_title(workspace_kind, short_name, institution_code),
            workspace_sections,
            workspace_modules,
        }
    }
}
pub use crate::modules::model;

pub use manifest::build_institution_workspace;

pub(crate) fn build_login_workspace(
    catalog: &crate::modules::ModuleCatalog,
    code: &str,
    short_name: Option<&str>,
    capabilities: crate::modules::capability::CapabilitySet,
    owner: crate::chain_runtime::EntityPallet,
) -> InstitutionWorkspace {
    if owner == crate::chain_runtime::EntityPallet::Private {
        return manifest::build_workspace(catalog, code, short_name, capabilities, Vec::new(), WorkspaceKind::Private);
    }
    build_institution_workspace(catalog, code, short_name, capabilities, Vec::new())
}

use serde::{Deserialize, Serialize};

/// 当前机构使用的工作台类型。 / The type of workbench currently used by the institution.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKind {
    Registry,
    Private,
    Judicial,
    Legislation,
    Public,
    Unincorporated,
}

/// 当前准确机构实例可挂载的专属业务模块。 / The exclusive business module that can be mounted in the current accurate institutional instance.
///
/// 类型能力只能决定工作台大类；公民链基金会等唯一机构必须按 CID 实例授权。 / Type capability can only determine the category of the workbench; the only institution such as the CitizenChain Foundation must be authorized according to the CID instance.
pub type WorkspaceModule = String;

/// 工作台顶层分区。 / The top floor of the workbench is partitioned.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceSectionKind {
    Operations,
    Display,
    Records,
}

/// 工作台可见动作或页面入口。 / The workbench can see the action or the page entrance.
pub(crate) type WorkspaceAction = String;

/// 单个工作台入口。`enabled=false` 表示链上/后端能力尚未开放。 / The entrance of a single workbench. `enabled=false` means that the on-chain/back-end capability has not been opened yet.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorkspaceActionItem {
    pub action: WorkspaceAction,
    pub title: String,
    pub enabled: bool,
}

/// 工作台分区及其入口清单。 / Workbench subdivision and its entrance list.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorkspaceSection {
    pub workspace_section: WorkspaceSectionKind,
    pub workspace_section_title: String,
    pub workspace_actions: Vec<WorkspaceActionItem>,
}

/// 当前登录机构的工作台清单。 / The list of workbenchs currently registered institutions.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InstitutionWorkspace {
    pub workspace_kind: WorkspaceKind,
    pub workspace_title: String,
    pub workspace_sections: Vec<WorkspaceSection>,
    pub workspace_modules: Vec<WorkspaceModule>,
}

pub mod capability {
    //! 从机构类型和实际业务声明汇总登录态可见能力。 / From the type of institution and the actual business statement, summarize the visibility of the login state.

    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Copy, Deserialize, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct CapabilitySet {
        pub can_view_citizens: bool,
        pub can_view_institutions: bool,
        pub can_view_private: bool,
        pub can_view_education: bool,
        pub can_manage_institutions: bool,
        pub can_register_institutions: bool,
        pub can_business_write: bool,
        #[serde(rename = "canViewCityRegistry")]
        pub view_city_registry: bool,
        #[serde(rename = "canViewFederalRegistry")]
        pub view_federal_registry: bool,
        /// 立法:查看立法/提案/大屏(立法机构通用只读位)。 / Legislation: View legislation/proposal/big screen (general read-only space of legislative bodies).
        pub can_view_legislation: bool,
        /// 立法:发起法律案(发起院 / 教委会 / 自治会;参议会无此位)。 / Legislation: Initiating legal cases (initiating the Academy/Eaching Committee/Moverning Council; the Senate is not here).
        pub can_propose_legislation: bool,
        /// 立法：当前代表机构表决（发起院 / 参议会 / 国家教委会）。 / Legislation: The current representative body votes (initiating house / Senate / National Education Council).
        #[serde(rename = "canCastRepresentativeVote")]
        pub cast_representative_vote: bool,
        /// 立法:行政签署 / 三人会签 / 护宪终审(行政签署人 / 大法官;另线程接入时置位,本轮恒 false)。 / Legislation: executive signature / three-person signature / constitutional protection final judgment (administrative signatory / justice; another thread is located when connected, this round is always false).
        pub can_sign_legislation: bool,
        /// 立法:发起任免案(政府;Phase 4 接入时置位,本轮恒 false)。 / Legislation: initiate the appointment and dismissal case (government; Phase 4 access time position, this round constant false).
        pub can_propose_personnel: bool,
        /// 立法:发起预算案(政府;Phase 4 接入时置位,本轮恒 false)。 / Legislation: Initiate the budget (government; Phase 4 access time position, this round constant false).
        pub can_propose_budget: bool,
    }

    pub const EMPTY: CapabilitySet = CapabilitySet {
        can_view_citizens: false,
        can_view_institutions: false,
        can_view_private: false,
        can_view_education: false,
        can_manage_institutions: false,
        can_register_institutions: false,
        can_business_write: false,
        view_city_registry: false,
        view_federal_registry: false,
        can_view_legislation: false,
        can_propose_legislation: false,
        cast_representative_vote: false,
        can_sign_legislation: false,
        can_propose_personnel: false,
        can_propose_budget: false,
    };

    // 普通机构的本机构资料由已认证工作台展示，不另设人员名单能力。 / The information of the general institution is displayed by the certified workbench, and there is no additional personnel list capacity.
    pub fn base_capabilities(_institution_code: &str) -> CapabilitySet {
        EMPTY
    }
    /// 业务能力由已装载模块提供，通用本机构读取仍按原规则。 / The business capability is provided by the loaded module, and the general reading of the agency is still according to the original rules.
    pub fn capabilities_for(
        catalog: &crate::modules::ModuleCatalog,
        institution_code: &str,
    ) -> CapabilitySet {
        catalog
            .capabilities(institution_code)
            .unwrap_or_else(|| base_capabilities(institution_code))
    }

    #[cfg(test)]
    mod tests {
        module_capability_tests!(cases);
    }
}
