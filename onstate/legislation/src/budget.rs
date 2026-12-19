//! 导出预算案预留数据模型。 / Export the budget reservation data model.

#[cfg(test)]
#[macro_use]
#[path = "../tests/budget.rs"]
mod test_sources;

pub(crate) mod model {
    //! 定义四级收支科目和叶级金额的预算案数据结构。 / Define the data structure of the budget for the fourth-level income and expenditure accounts and the leaf-level amount.

    #![allow(dead_code)] // Phase 4 预留:整模块为预算案数据形占位,尚无生产消费方。 / Phase 4 Reserve: The whole module is occupied by the budget data, and there is no production and consumption side yet.

    use serde::{Deserialize, Serialize};

    use crate::model::ProposalCategory;

    /// `u128`(分)与 JSON 字符串互转的 serde 适配器。 / `u128`(point) is a serde adapter that converts JSON strings.
    ///
    /// 预算金额可超 2^53,JSON 数字在 JS 侧会丢精度,故金额一律以字符串出线/入线。 / The budget amount can exceed 2^53, and JSON numbers will lose accuracy on the JS side, so the amount will be wired/inlined in a string.
    mod fen_string {
        use serde::{Deserialize, Deserializer, Serializer};

        pub fn serialize<S: Serializer>(value: &u128, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_str(&value.to_string())
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u128, D::Error> {
            let raw = String::deserialize(deserializer)?;
            raw.parse::<u128>().map_err(serde::de::Error::custom)
        }
    }

    /// 目(收支科目最末层,唯一携金额的叶子)。 / Subject (the last layer of the income and expenditure account, the only leaf with the amount of money).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct BudgetSubitem {
        /// 科目码(编码规则待定,当前自由文本)。 / Subject code (coding rules to be determined, current free text).
        pub code: String,
        /// 科目名。 / Subject name.
        pub name: String,
        /// 收入(分,字符串承载 u128)。 / Income (points, string carrier u128).
        #[serde(with = "fen_string")]
        pub revenue: u128,
        /// 支出(分,字符串承载 u128)。 / Expenditure (points, string carries u128).
        #[serde(with = "fen_string")]
        pub expenditure: u128,
    }

    /// 项(目录 + 目列表;自身不携金额,金额 = 子目汇总)。 / Item (table of contents + list of items; own amount, amount = sub-item summary).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct BudgetItem {
        pub code: String,
        pub name: String,
        pub subitems: Vec<BudgetSubitem>,
    }

    /// 款(目录 + 项列表)。 / Item (catalogue + item list).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct BudgetSection {
        pub code: String,
        pub name: String,
        pub items: Vec<BudgetItem>,
    }

    /// 类(目录 + 款列表;收支科目顶层)。 / Class (Catalog + List Of Items; The Top Level Of Income And Expenditure Account).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct BudgetClass {
        pub code: String,
        pub name: String,
        pub sections: Vec<BudgetSection>,
    }

    /// 预算总案(某政府某会计年度的完整收支预算)。 / The general budget (the complete income and expenditure budget of a government for a certain accounting year).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct BudgetPlan {
        /// 预算主体机构码(提交预算的政府 CID 机构码)。 / The main institution code of the budget (the government CID institution code submitted to the budget).
        pub budget_entity_code: String,
        /// 会计年度(公历年,如 2027)。 / Accounting year (Gregorian calendar year, such as 2027).
        pub fiscal_year: u16,
        /// 类>款>项>目 收支科目。 / Class>Item>Item Income and expenditure account.
        pub categories: Vec<BudgetClass>,
        /// 收入合计(分,= 全部「目」revenue 之和)。 / Total income (point, = the sum of all "item" revenue).
        #[serde(with = "fen_string")]
        pub total_revenue: u128,
        /// 支出合计(分,= 全部「目」expenditure 之和)。 / Total expenditure (points, = the sum of all "item" expenditure).
        #[serde(with = "fen_string")]
        pub total_expenditure: u128,
    }

    /// 发起预算案请求体。 / Initiate the budget request body.
    ///
    /// 表决院(houses)由后端按层级与原机构 CID 解析(立法机关单院),不收前端; / The voting houses are analyzed by the back-end according to the hierarchy and the original institution CID (the legislative body is a single house), and the front-end is not collected;
    /// 地域由后端原机构 CID 派生，不接收前端数字占位值。 / The region is derived from the back-end original mechanism CID, and does not receive the front-end digital placenager.
    #[derive(Debug, Clone, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct ProposeBudgetInput {
        /// 层级(1 国家 / 2 省 / 3 市)。 / Level (1 country / 2 provinces / 3 cities).
        pub tier: u8,
        /// 表决类型(预算案为常规案 0)。 / Type of voting (the budget is the regular plan 0).
        pub vote_type: u8,
        /// 预算总案。 / The general budget.
        pub plan: BudgetPlan,
    }

    impl ProposeBudgetInput {
        /// 提案类型判别(单源 `ProposalCategory::Budget`)。 / Proposal type discrimination (single source `ProposalCategory::Budget`).
        pub fn category() -> ProposalCategory {
            ProposalCategory::Budget
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        legislation_budget_tests!(budget_model);
    }
}
