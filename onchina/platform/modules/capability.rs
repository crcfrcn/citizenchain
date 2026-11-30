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
#[path = "../tests/modules_capability.rs"]
mod tests;
