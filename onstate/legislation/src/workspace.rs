//! 启动独立立法模块服务并连接平台公共接口。 / Start the independent legislative module service and connect to the platform's public interface.

#[cfg(test)]
#[macro_use]
#[path = "../tests/workspace.rs"]
mod test_sources;

use axum::routing::{get, post};
use nodeon::*;
use nodeon::{authentication, modules, transactions};
use std::sync::Arc;

/// 预算案（类>款>项>目）字段 schema；未来由预算业务模块接入代表机构表决。 / Budget (class> section>project>item) field schema; in the future, the budget business module will be connected to the representative body for voting.
pub(crate) mod budget;

pub(crate) mod proposals;
pub(crate) use proposals::{category, chain_read_proposal, handler, model};
/// 提案进度只读投影（Proposal + 代表/法律元数据 + tally）。 / Proposal progress read-only projection (Proposal + representative/legal metadata + tally).

/// 大屏只读看板(Phase 3)——本节点机构名册 × 活跃提案 × 逐席投票聚合,免登录只读。 / Large-screen read-only board (Phase 3) - this node institutional roster × active proposal × seat-by-seat voting aggregation, no login-only read-only.
pub(crate) mod display;
/// 立法与表决 HTTP handler(/api/onstate/legislation/* 发起/表决/读法律/读提案)。 / Legislation and voting HTTP handler (/api/onstate/legislation/* initiate/ vote/read the law/read the proposal).

/// 法律案——章节条款提案 + 院内/两院表决 + 签署的链交互编码器(Phase 1)。 / Legal case - chapter clause proposal + court/two court voting + signed chain interactive encoder (Phase 1).
#[path = "laws.rs"]
pub(crate) mod law;


/// 任免案（人事任免职书）字段 schema；未来由任免业务模块接入代表机构表决。 / The field schema of the appointment and dismissal case (personnel appointment and dismissal letter); in the future, the appointment and dismissal business module will be connected to the representative body for voting.
pub(crate) mod personnel;

mod module {
    //! 声明立法能力、工作台和真实HTTP路由及提交回调。 / Declare legislative capacity, workbench and real HTTP routing and submission callback.

    use crate::*;
    use nodeon::modules::model::{ModuleBusiness, ModuleDescription, ModuleRoute};
    #[derive(Default)]
    pub(crate) struct Module;
    use self::category::{legislation_role, LegislationRole};
    use nodeon::modules::capability::{CapabilitySet, EMPTY};
    fn legislation_capabilities(role: LegislationRole) -> CapabilitySet {
        let (can_propose_legislation, cast_representative_vote) = match role {
            LegislationRole::ProposerHouse => (true, true),
            LegislationRole::ReviewHouse => (false, true),
            LegislationRole::ProposerOnly => (true, false),
        };
        CapabilitySet {
            can_view_legislation: true,
            can_propose_legislation,
            cast_representative_vote,
            ..EMPTY
        }
    }
    fn declaration(
        code: &str,
    ) -> Option<(
        CapabilitySet,
        nodeon::workspace::model::WorkspaceKind,
        Vec<nodeon::workspace::model::WorkspaceSection>,
    )> {
        let caps = legislation_capabilities(legislation_role(code)?);
        Some((
            caps,
            nodeon::workspace::model::WorkspaceKind::Legislation,
            crate::workspace::legislation_sections(caps),
        ))
    }
    fn purposes() -> Vec<String> {
        vec![
            law::action::PURPOSE_LEGISLATION_PROPOSE.into(),
            law::action::PURPOSE_LEGISLATION_REPRESENTATIVE_VOTE.into(),
        ]
    }
    fn actions() -> Vec<String> {
        Vec::new()
    }

    #[async_trait::async_trait]
    impl ModuleBusiness for Module {
        fn describe(&self) -> ModuleDescription {
            let mut description = modules::describe_module(
                "legislation",
                env!("CARGO_PKG_VERSION"),
                "frontend/legislation_index.ts",
                &["LegislationView", "DisplayScreen", "LegislationWorkspace"],
                self.routes(),
                purposes(),
                actions(),
                declaration,
            );
            description.frontend_workspace = Some("LegislationWorkspace".into());
            description
        }
        fn routes(&self) -> Vec<ModuleRoute> {
            vec![
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/legislation/proposable",
                    &["GET"],
                    get(crate::handler::list_proposable),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/legislation/propose",
                    &["POST"],
                    post(crate::handler::propose_legislation),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/legislation/representative-vote",
                    &["POST"],
                    post(crate::handler::cast_representative_vote),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/legislation/laws",
                    &["GET"],
                    get(crate::handler::list_laws),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/legislation/laws/mine",
                    &["GET"],
                    get(crate::handler::list_my_laws),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/legislation/laws/{law_id}",
                    &["GET"],
                    get(crate::handler::law),
                ),
                modules::model::ModuleRoute::new(
                    "institution",
                    "/api/onstate/legislation/proposals/{proposal_id}",
                    &["GET"],
                    get(crate::handler::get_proposal_state),
                ),
                modules::model::ModuleRoute::new(
                    "public",
                    "/api/onstate/legislation/display/board",
                    &["GET"],
                    get(crate::display::handler::display_board),
                ),
            ]
        }
        async fn recheck_submit(
            &self,
            state: &AppState,
            ctx: &authentication::login::AdminAuthContext,
            session: &transactions::session::ChainSignSession,
        ) -> Result<(), axum::response::Response> {
            law::action::recheck_module_submit(state, ctx, session).await
        }
    }

    #[cfg(test)]
    mod tests {
        legislation_workspace_tests!(module);
    }
}
pub(crate) mod workspace {
    //! 生成立法工作台分区及其能力条件。 / Generate legislative workbench subdivisions and their ability conditions.

    use nodeon::modules::capability::CapabilitySet;
    use nodeon::workspace::manifest::{action, section};
    use nodeon::workspace::model::{WorkspaceSection, WorkspaceSectionKind};
    mod operations {
        //! 按机构权限生成立法业务操作入口。 / Generate legislative business operation entrances according to institutional authority.

        use nodeon::modules::capability::CapabilitySet;
        use nodeon::workspace::manifest::action;
        use nodeon::workspace::model::WorkspaceActionItem;
        pub(super) fn operations(capabilities: CapabilitySet) -> Vec<WorkspaceActionItem> {
            vec![
                action(
                    "propose_legislation".to_string(),
                    "发起法律案",
                    capabilities.can_propose_legislation,
                ),
                action(
                    "cast_representative_vote".to_string(),
                    "代表机构表决",
                    capabilities.cast_representative_vote,
                ),
            ]
        }
    }
    pub(crate) fn legislation_sections(capabilities: CapabilitySet) -> Vec<WorkspaceSection> {
        vec![
            section(
                WorkspaceSectionKind::Operations,
                "操作",
                operations::operations(capabilities),
            ),
            section(
                WorkspaceSectionKind::Display,
                "显示",
                vec![
                    action(
                        "view_legislation".to_string(),
                        "立法与表决",
                        capabilities.can_view_legislation,
                    ),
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
}
fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
    Some(Arc::new(module::Module::default()))
}
fn main() {
    onstate::serve_modules(local_module(), Vec::new);
}
