//! 启动独立私权机构服务并连接平台公共接口。 / Launch independent private institution services and connect to the public interface of the platform.

use std::sync::Arc;

#[cfg(test)]
#[macro_use]
#[path = "tests/workspace.rs"]
mod test_sources;

mod module {
    //! 私权机构的能力与工作台。

    use onchina::modules;
    use onchina::modules::model::{ModuleBusiness, ModuleDescription, ModuleRoute};
    #[derive(Default)]
    pub(crate) struct Module;
    fn declaration(
        code: &str,
    ) -> Option<(
        modules::capability::CapabilitySet,
        onchina::workspace::model::WorkspaceKind,
        Vec<onchina::workspace::model::WorkspaceSection>,
    )> {
        let bytes = primitives::cid::code::institution_code_from_str(code)?;
        if !primitives::cid::code::is_private_legal_code(&bytes) {
            return None;
        }
        let caps = modules::capability::base_capabilities(code);
        Some((
            caps,
            onchina::workspace::model::WorkspaceKind::Private,
            onchina::workspace::manifest::own_institution_sections(caps),
        ))
    }
    #[async_trait::async_trait]
    impl ModuleBusiness for Module {
        fn describe(&self) -> ModuleDescription {
            let mut description = modules::describe_module(
                "private",
                env!("CARGO_PKG_VERSION"),
                "frontend/Workspace.tsx",
                &["PrivateInstitutionWorkspace"],
                self.routes(),
                Vec::new(),
                Vec::new(),
                declaration,
            );
            description.instance_workspace = true;
            description.frontend_workspace = Some("PrivateInstitutionWorkspace".into());
            description
        }
        fn routes(&self) -> Vec<ModuleRoute> {
            Vec::new()
        }
    }

    #[cfg(test)]
    mod tests {
        private_workspace_tests!(module);
    }

    #[cfg(test)]
    mod workspace_tests {
        private_workspace_tests!(sections);
    }
}

fn local_module() -> Option<Arc<dyn onchina::modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onchina::run_backend(local_module());
}
