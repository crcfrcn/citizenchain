//! 个人工作台及其共用公民付入口。

use std::sync::Arc;

use axum::routing::get;
use onchina::modules::{
    self,
    model::{ModuleBusiness, ModuleDescription, ModuleRoute},
};

mod profile;

struct Personal;

#[async_trait::async_trait]
impl ModuleBusiness for Personal {
    fn describe(&self) -> ModuleDescription {
        let mut description = modules::describe_module(
            "personal",
            env!("CARGO_PKG_VERSION"),
            "frontend/workspace.tsx",
            &["PersonalWorkspace"],
            self.routes(),
            vec![],
            vec![],
            |_| None,
        );
        description.frontend_workspace = Some("PersonalWorkspace".into());
        description
    }

    fn routes(&self) -> Vec<ModuleRoute> {
        vec![ModuleRoute::new(
            "recipient",
            "/api/personal/profile",
            &["GET"],
            get(profile::get),
        )]
    }
}

fn main() {
    onchina::run_backend(Some(Arc::new(Personal)));
}

#[cfg(test)]
#[path = "tests/module.rs"]
mod tests;
