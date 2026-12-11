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
#[path = "../tests/module.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/workspace.rs"]
mod workspace_tests;
