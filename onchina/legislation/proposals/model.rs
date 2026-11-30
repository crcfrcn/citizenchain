//! 定义立法提案分类和共用枚举。 / Define the classification and common enumeration of legislative proposals.

use serde::{Deserialize, Serialize};

/// 提案类型(可扩展维度)。 / Proposal type (extensible dimension).
///
/// onchina 侧的提案分类维度,决定走哪条提案数据模板与提交链路。 / Onchina's proposal classification dimension, decide which proposal data template and submission link to follow.
/// - `Law` 映射链端 `engingcore::PROPOSAL_KIND_LEGISLATION`(本轮实现); / - `Law` mapping chain end `engingcore::PROPOSAL_KIND_LEGISLATION` (this round of implementation);
/// - `Personnel` / `Budget` 为未来链端新增提案种类预留,本轮只定义结构、不接链。 / - `Personnel` / `Budget` is reserved for the new proposal type of the future chain. This round only defines the structure and does not connect the chain.
// Phase 0 落地并单测;Phase 1 起由 `category::proposable_candidates` 与 `onchina/legislation/laws/propose.rs` 消费。 / Phase 0 landing and single test; from Phase 1, it is consumed by `category::proposable_candidates` and `onchina/legislation/laws/propose.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProposalCategory {
    /// 法律案:章>节>条>款;5 种表决;立法机关发起(本轮实现)。 / Legal case: chapter>section>article>section; 5 kinds of voting; initiated by the legislature (this round is realized).
    Law,
    /// 任免案:任免职书;常规案(默认)/重要案(升级);政府发起(预留)。 / Appointment and dismissal case: appointment and dismissal letter; regular case (default)/important case (escalation); government initiated (retended).
    Personnel,
    /// 预算案:类>款>项>目;常规案;政府发起(预留)。 / Budget: Category>Item>Item>Item; Regular Plan; Government Initiation (Reseration).
    Budget,
}

#[allow(dead_code)] // as_u8 预留:Phase 1+ 提交层映射链端 PROPOSAL_KIND_* 时消费。 / as_u8 Reserve: Phase 1+ Submission Layer Mapping Chain PROPOSAL_KIND_* Consumption.
impl ProposalCategory {
    /// onchina 侧提案类型序号(0 法律 / 1 任免 / 2 预算)。 / Onchina-side proposal type serial number (0 law / 1 appointment and dismissal / 2 budget).
    ///
    /// 这是 onchina 维度序号,**非**链端 `PROPOSAL_KIND_*`;链端提案种类的映射 / This is the onchina dimension serial number, **non-** chain end `PROPOSAL_KIND_*`; mapping of chain end proposal types
    /// 在提交层(Phase 1+)处理,法律案对应 `PROPOSAL_KIND_LEGISLATION`。 / Handled at the submission layer (Phase 1+), the legal case corresponds to `PROPOSAL_KIND_LEGISLATION`.
    pub(crate) fn as_u8(&self) -> u8 {
        match self {
            ProposalCategory::Law => 0,
            ProposalCategory::Personnel => 1,
            ProposalCategory::Budget => 2,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/proposals.rs"]
mod tests;
