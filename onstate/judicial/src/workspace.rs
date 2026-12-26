//! 启动独立司法模块服务，连接平台公共库和本包业务。 / Launch the independent judicial module service to connect the platform public library and this package business.

use nodeon::modules;
use std::sync::Arc;

#[cfg(test)]
#[macro_use]
#[path = "../tests/workspace.rs"]
mod test_sources;

mod module {
    //! 声明司法模块的能力、工作台、业务路由和回调。 / Declare the capabilities, workbench, business routing and callback of the judicial module.

    use crate::*;
    use nodeon::modules::model::{ModuleBusiness, ModuleDescription, ModuleRoute};
    #[derive(Default)]
    pub(crate) struct Module;
    fn declaration(
        code: &str,
    ) -> Option<(
        modules::capability::CapabilitySet,
        nodeon::workspace::model::WorkspaceKind,
        Vec<nodeon::workspace::model::WorkspaceSection>,
    )> {
        if code != "NJD" {
            return None;
        }
        let caps = modules::capability::base_capabilities(code);
        Some((
            caps,
            nodeon::workspace::model::WorkspaceKind::Judicial,
            crate::workspace::judicial_sections(caps),
        ))
    }
    fn purposes() -> Vec<String> {
        Vec::new()
    }
    fn actions() -> Vec<String> {
        Vec::new()
    }

    #[async_trait::async_trait]
    impl ModuleBusiness for Module {
        fn describe(&self) -> ModuleDescription {
            let mut description = modules::describe_module(
                "judicial",
                env!("CARGO_PKG_VERSION"),
                "frontend/judicial_JudicialWorkspace.tsx",
                &["JudicialWorkspace"],
                self.routes(),
                purposes(),
                actions(),
                declaration,
            );
            description.frontend_workspace = Some("JudicialWorkspace".into());
            description
        }
        fn routes(&self) -> Vec<ModuleRoute> {
            vec![]
        }
    }

    #[cfg(test)]
    mod tests {
        judicial_tests!(module);
    }
}

pub(crate) mod workspace {
    //! 生成司法工作台分区及其能力条件。 / Generate judicial workbench subdivisions and their competency conditions.

    use nodeon::modules::capability::CapabilitySet;
    use nodeon::workspace::manifest::{action, section};
    use nodeon::workspace::model::{WorkspaceSection, WorkspaceSectionKind};
    mod operations {
        //! 生成司法操作入口并保留未开放动作的禁用条件。 / Generate a judicial operation entrance and keep the disabled conditions for unopened actions.

        use nodeon::modules::capability::CapabilitySet;
        use nodeon::workspace::manifest::action;
        use nodeon::workspace::model::WorkspaceActionItem;
        pub(super) fn judicial_operations(capabilities: CapabilitySet) -> Vec<WorkspaceActionItem> {
            vec![
                action(
                    "sign_legislation".to_string(),
                    "护宪终审",
                    capabilities.can_sign_legislation,
                ),
            ]
        }
    }

    pub(crate) fn judicial_sections(capabilities: CapabilitySet) -> Vec<WorkspaceSection> {
        vec![
            section(
                WorkspaceSectionKind::Operations,
                "操作",
                operations::judicial_operations(capabilities),
            ),
            section(
                WorkspaceSectionKind::Display,
                "显示",
                vec![
                    action("view_institution_profile".to_string(), "本机构信息", true),
                ],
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

    #[cfg(test)]
    mod tests {
        judicial_tests!(sections);
    }
}
fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onstate::serve_modules(local_module(), Vec::new);
}
