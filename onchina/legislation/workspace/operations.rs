//! 按机构权限生成立法业务操作入口。 / Generate legislative business operation entrances according to institutional authority.

use onchina::modules::capability::CapabilitySet;
use onchina::workspace::manifest::action;
use onchina::workspace::model::WorkspaceActionItem;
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
