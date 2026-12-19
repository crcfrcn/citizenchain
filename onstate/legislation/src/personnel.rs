//! 导出人事任免案预留数据模型。 / Export the reserved data model of the personnel appointment and dismissal case.

#[cfg(test)]
#[macro_use]
#[path = "../tests/personnel.rs"]
mod test_sources;

pub(crate) mod model {
    //! 定义人事任免决定、职位和提案请求的数据结构。 / Define the data structure of personnel appointment and dismissal decisions, positions and proposal requests.

    #![allow(dead_code)] // Phase 4 预留:整模块为任免案数据形占位,尚无生产消费方。 / Phase 4 Reserve: The whole module is occupied by the data of the appointment and dismissal case, and there is no production and consumption side yet.

    use serde::{Deserialize, Serialize};

    use crate::model::ProposalCategory;

    /// 任免动作(任命 / 免职 / 替任=免旧+任新一体)。 / Appointment and dismissal action (appointment / dismissal / replacement = dismissal of the old + appointment of the new one).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum PersonnelAction {
        /// 任命(下发任职书)。 / Appointment (Issuing a letter of office).
        Appoint,
        /// 免职(下发免职书)。 / Dismissal (Issuing a letter of dismissal).
        Dismiss,
        /// 替任(免现任 + 任新人,一体决定)。 / Substitute (exemption from the current one + appoint a new person, one decision).
        Replace,
    }

    /// 任免职书正文(单一职位的任免决定)。 / The text of the appointment and dismissal letter (the appointment and dismissal decision of a single position).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct PersonnelDecision {
        /// 任免动作。 / Appointment and dismissal action.
        pub action: PersonnelAction,
        /// 职位所在机构码(如 NRP 国家部 / PGV 省政府;职位码表未定前 = 机构码 + 职务名)。 / The institutional code of the position (such as NRP Ministry of State / PGV Provincial Government; before the position code table is not determined = institution code + job name).
        pub office_institution_code: String,
        /// 职务名(部长/副部长/省长/市长…;职位码表未定前为自由文本)。 / Job title (minister/vice minister/governor/mayor...; free text before the position code table is determined).
        pub office_title: String,
        /// 职位序号(同职多席时,如副部长 ≤3 席;单席为 1)。 / Position serial number (when there are more than one seat in the same position, such as vice minister ≤3 seats; single seat is 1).
        pub office_seat: u32,
        /// 被任免人 CID 号(实名锚)。 / CID number of the appointed and dismissed person (real-name anchor).
        pub nominee_cid_number: String,
        /// 被任免人姓名(展示)。 / The name of the appointed or dismissed person (display).
        pub nominee_name: String,
        /// 第几届(宪法各条「任职不得超过 2 届」)。 / Term number, subject to the constitutional limit of two terms of office.
        pub term_index: u32,
        /// 任期年限(宪法各条,多为 5 年)。 / Term of office (all articles of the Constitution, mostly 5 years).
        pub term_years: u32,
        /// 任免理由 / 依据说明。 / Reasons for appointment and dismissal / based on instructions.
        pub reason: String,
    }

    /// 发起任免案请求体。 / Initiate the request for appointment and dismissal.
    ///
    /// 表决院(houses)由后端按层级与原机构 CID 解析(参议会/市立法会单院), / The voting house (houses) is analyzed by the back-end according to the hierarchy and the original institution CID (single house of the Senate/City Legislative Council),
    /// 不收前端；地域由后端原机构 CID 派生。 / The front-end is not collected; the region is derived from the back-end original organization CID.
    #[derive(Debug, Clone, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct ProposePersonnelInput {
        /// 层级(1 国家 / 2 省 / 3 市)。 / Level (1 country / 2 provinces / 3 cities).
        pub tier: u8,
        /// 表决类型(默认常规案 0;升级重要案 2 随链路上线)。 / Type of voting (default regular case 0; upgrade important case 2 online with the link).
        pub vote_type: u8,
        /// 任免职书正文。 / The text of the appointment and dismissal letter.
        pub decision: PersonnelDecision,
    }

    impl ProposePersonnelInput {
        /// 提案类型判别(单源 `ProposalCategory::Personnel`)。 / Proposal type discrimination (single source `ProposalCategory::Personnel`).
        pub fn category() -> ProposalCategory {
            ProposalCategory::Personnel
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_personnel_tests!(personnel_model);
    }
}
