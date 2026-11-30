//! 按绑定机构确定立法角色及可发起提案候选。 / Determine the legislative role and can initiate proposal candidates according to the binding agency.

use super::model::ProposalCategory;

/// 立法角色（决定能否发起、能否参加代表机构表决）。 / Legislative role (decide whether to initiate and participate in the vote of the representative body).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LegislationRole {
    /// 发起机构：发起法律案并参加代表机构表决。 / Initiating agency: initiate legal cases and participate in the vote of the representative body.
    ProposerHouse,
    /// 复议/终审机构：只参加代表机构表决，无发起权。 / Reconsideration/final review body: only participate in the vote of the representative body, without the right to initiate.
    ReviewHouse,
    /// 仅提案不表决：向表决机构提案，自身不参加代表机构表决。 / Only the proposal does not vote: the proposal to the voting body does not participate in the vote of the representative body.
    ProposerOnly,
}

/// 机构码文本 → 立法角色;非立法机构返回 `None`。 / Institutional code text → legislative role; non-legislative body returns `None`.
///
/// 机构码为各省/市共用文本码(N* 国家 / P* 省 / C* 市),实例按行政区区分, / The institutional code is the text code shared by each province/city (N* country / P* province / C* city), and the example is divided by administrative region,
/// 与立法角色无关,故按文本码分类即可。 / It has nothing to do with the legislative role, so it can be classified by text code.
pub(crate) fn legislation_role(institution_code: &str) -> Option<LegislationRole> {
    match institution_code {
        "NRP" | "PRP" | "CLEG" | "NED" => Some(LegislationRole::ProposerHouse),
        "NSN" | "PSN" => Some(LegislationRole::ReviewHouse),
        "CEDU" | "CSLF" => Some(LegislationRole::ProposerOnly),
        _ => None,
    }
}

/// 一条可发起候选:提案类型 + 层级 + 该类型下本机构可选的表决类型集合。 / A candidate that can be initiated: proposal type + hierarchy + a collection of voting types that can be selected by the institution under this type.
///
/// 由发起菜单候选 API(`handler::list_proposable`)消费;当前 `category` 恒 `Law`。 / Consumed by the launch menu candidate API(`handler::list_proposable`); the current `category` constant `Law`.
/// 任免案/预算案 schema 已于 Phase 4 锁定（`personnel`/`budget` 子域），但候选发起必须等 / The appointment and dismissal case/budget case schema has been pinned in Phase 4 (`personnel`/`budget` subdomain), but the candidate initiation must wait
/// 对应业务模块和代表机构表决接线完成；无链上提交路径前不列候选，避免半桩入口。 / The corresponding business module and the representative agency vote to complete the wiring; no candidates are listed before the submission path on the chain, so as to avoid the half-pile entrance.
pub(crate) struct ProposableCandidate {
    /// 提案类型(本轮仅 `Law`)。 / Proposal type (only `Law`) in this round).
    pub(crate) category: ProposalCategory,
    /// 层级(对齐链 `Tier::as_u8`:1 国家 / 2 省 / 3 市)。 / Hierarchy (alignment chain `Tier::as_u8`:1 country / 2 provinces / 3 cities).
    pub(crate) tier: u8,
    /// 可选表决类型(对齐链 `VoteType::as_u8`:0 常规 / 1 常规教育 / 2 重要 / 3 重要教育 / 4 特别)。 / Optional voting types (aligning chain `VoteType::as_u8`:0 regular / 1 regular education / 2 important / 3 important education / 4 special).
    pub(crate) vote_types: Vec<u8>,
}

/// 本节点机构码 → 可发起候选清单。 / This node institution code → can launch a candidate list.
///
/// 参议会（NSN/PSN）无发起权返回空；政府任免/预算案候选待对应业务模块接入后增加， / The Senate (NSN/PSN) has no initiator right to return to the void; the government appointment and dismissal/budget candidates will be increased after the corresponding business module is connected.
/// schema 已于 Phase 4 锁定，但无提交路径前不列候选。 / The schema has been pinned in Phase 4, but it is not listed as a candidate before the submission path.
/// 最终合法性以链端 `ensure_routing` 为准。Phase 0 落地并单测;Phase 1 起由发起菜单候选 API 消费。 / The final legality shall be subject to the chain-end `ensure_routing`. Phase 0 lands and tests alone; Phase 1 starts from the launch menu candidate API consumption.
pub(crate) fn proposable_candidates(institution_code: &str) -> Vec<ProposableCandidate> {
    // 非教育表决类型:常规/重要/特别(众议会、市立法会、市自治会)。 / Non-educational voting type: regular/important/special (Parliament of the House of Representatives, Municipal Legislative Council, Municipal Council).
    const NON_EDUCATION: [u8; 3] = [0, 2, 4];
    // 教育表决类型:常规教育/重要教育(教委会专属)。 / Education voting type: regular education/important education (exclusive to the education committee).
    const EDUCATION: [u8; 2] = [1, 3];
    match institution_code {
        "NRP" => vec![law(1, &NON_EDUCATION)], // 国家众议会:国家级非教育法案 / National Assembly: National Non-Education Act
        "NED" => vec![law(1, &EDUCATION)],     // 国家教委会:国家级教育法案 / National Education Commission: National Education Act
        "PRP" => vec![law(2, &NON_EDUCATION)], // 省众议会:省级非教育法案 / Provincial House of Representatives: Provincial Non-Education Act
        "CLEG" | "CSLF" => vec![law(3, &NON_EDUCATION)], // 市立法会委员/市自治会委员:市级非教育 / Members of the Municipal Legislative Council/Members of the Municipal Autonomous Committee: Municipal Non-education
        "CEDU" => vec![law(3, &EDUCATION)],    // 市教委会:市级教育法案 / Municipal Education Commission: Municipal Education Bill
        _ => Vec::new(),
    }
}

/// 构造一条法律案候选。 / Construct a legal case candidate.
fn law(tier: u8, vote_types: &[u8]) -> ProposableCandidate {
    ProposableCandidate {
        category: ProposalCategory::Law,
        tier,
        vote_types: vote_types.to_vec(),
    }
}

#[cfg(test)]
#[path = "../tests/proposals_category.rs"]
mod tests;
