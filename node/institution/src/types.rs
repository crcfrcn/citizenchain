//! 定义机构概览、清算行候选和带余额账户的公开模型。 / Define the institutional overview, clearing bank candidates and public models of accounts with balances.

use primitives::cid::code::InstitutionCode;
use serde::Serialize;

/// 节点桌面"添加清算行"页用的候选机构记录(序列化给 Tauri 前端)。 / Candidate institution records for the "Add Clearing Line" page on the node desktop (serialized to the Tauri front-end).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EligibleClearingBankCandidate {
    pub cid_number: String,
    /// 机构中文名;两步式未命名时为空串。 / The Chinese name of the institution; the two-step type is empty when it is not named.
    pub full_name: String,
    pub ref_property: String,
    pub sub_type: Option<String>,
    pub parent_cid_number: Option<String>,
    pub parent_full_name: Option<String>,
    pub parent_ref_property: Option<String>,
    pub province_name: String,
    pub city_name: String,

    pub main_account_id: Option<String>,

    pub pay_account_id: Option<String>,
}

/// 单账户的链上展示形态。 / The on-chain display form of a single account.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountWithBalance {
    pub account_name: String,
    /// 唯一账户 ID，固定为小写 `0x` + 64 位十六进制。 / The unique account ID is fixed as lowercase `0x` + 64-digit hexadecimal.
    pub account_id: String,
    /// `System::Account[address].data.free + reserved` 总余额，最小单位"分"。 / `System::Account[address].data.free + reserved` total balance, the minimum unit is "points".
    pub balance_fen: String,
    /// 协议账户类别：main/fee/stake/safety_fund/he/named。 / Agreement account category: main/fee/stake/safety_fund/he/named.
    pub account_kind: String,
    /// 只有 named 自定义账户允许关闭。 / Only named custom accounts are allowed to be closed.
    pub can_close: bool,
}

/// 机构详情以实体资料、岗位任职、账户与独立治理阈值组成。 / The details of the institution are composed of physical information, position, account and independent governance threshold.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionDetail {
    pub cid_number: String,
    pub full_name: String,
    /// 机构码（CID institution_code，[u8;4]）。清算行属于私权法人机构码。 / Organization code (CID institution_code, [u8;4]). The clearing bank belongs to the code of a private legal person.
    pub institution_code: InstitutionCode,

    pub main_account_info: AccountWithBalance,

    pub pay_account_info: AccountWithBalance,
    /// 主账户/公民付账户之外的全部账户(自定义初始账户)。 / All accounts other than the main account / Citizen Pay account (custom initial account).
    pub other_accounts: Vec<AccountWithBalance>,
    pub threshold: u32,
    pub roles: Vec<crate::roles::InstitutionRoleInfo>,
    pub created_at: u64,
    pub account_count: u32,
}

/// 机构提案列表分页结果。 / The results of the page of the list of institutional proposals.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionProposalPage {
    pub items: Vec<InstitutionProposalItem>,
    pub has_more: bool,
}

/// 提案列表条目。提案完整字段由 governance 模块掌握,这里只透传必需展示项。 / Proposal list items. The complete field of the proposal is controlled by the governance module, and only the necessary display items are transmitted here.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionProposalItem {
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    pub kind_label: String,
    pub status_label: String,
    pub summary: String,
}
