//! 定义普通转账、安全基金及归集提案详情的公开模型。 / Define the public model of ordinary transfer, safety fund and collection of proposal details.

use serde::Serialize;

/// 普通多签转账提案详情（从 `VotingEngine::ProposalData` 解码）。 / Details of ordinary multi-sign transfer proposals (decoded from `VotingEngine::ProposalData`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProposalDetail {
    /// 提案主键 ID。 / Proposal primary key ID.
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    /// 发起机构唯一 CID；个人多签转账为空。 / The only CID of the initiating institution; the personal multi-sign transfer is empty.
    pub actor_cid_number: Option<String>,
    /// 实际转出资金的机构账户或个人多签账户。 / The institutional account or the individual multi-signed account that actually transferred the funds.
    pub funding_account_id: String,
    /// 收款账户 ID。 / Collection account ID.
    pub beneficiary_account_id: String,
    /// 金额（分）。 / Amount (points).
    pub amount_fen: String,
    /// 转账备注。 / Remarks on transfer.
    pub remark: String,
    /// 提案人账户 ID。 / The account ID of the proposer.
    pub proposer_account_id: String,
}

/// 安全基金转账提案详情。 / Details of the safety fund transfer proposal.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyFundProposalDetail {
    /// 提案主键 ID。 / Proposal primary key ID.
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    /// 国家储委会唯一 CID。 / The only CID of the National Reserve Committee.
    pub actor_cid_number: String,
    /// 实际转出的安全基金账户。 / The actual transferred safety fund account.
    pub institution_account_id: String,
    /// 收款账户 ID。 / Collection account ID.
    pub beneficiary_account_id: String,
    /// 金额（分）。 / Amount (points).
    pub amount_fen: String,
    /// 转账备注。 / Remarks on transfer.
    pub remark: String,
}

/// 手续费划转提案详情。 / Details of the transfer of handling fee proposal.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SweepProposalDetail {
    /// 提案主键 ID。 / Proposal primary key ID.
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    /// 发起机构唯一 CID。 / The only CID of the initiating institution.
    pub actor_cid_number: String,
    /// 实际转出的机构费用账户。 / The actual transfer of the institution fee account.
    pub institution_account_id: String,
    /// 金额（分）。 / Amount (points).
    pub amount_fen: String,
}

/// node 提案详情接口中由 multisig-transfer 模块导出的字段集合。 / A collection of fields exported by the multisig-transfer module in the node proposal details interface.
///
/// 使用 `flatten` 挂到治理聚合返回值上，保持前端当前 JSON 字段， / Use `flatten` to hang on the governance aggregate return value to maintain the current JSON field of the front-end,
/// 同时避免 governance/proposal 继续定义多签转账详情结构。 / At the same time, avoid governance/proposal and continue to define the detailed structure of multi-signed transfer.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalDetails {
    /// 普通多签转账详情。 / Details of ordinary multi-sign transfer.
    pub transfer_detail: Option<TransferProposalDetail>,
    /// 安全基金转账详情。 / Safety fund transfer details.
    pub safety_fund_detail: Option<SafetyFundProposalDetail>,
    /// 手续费划转详情。 / Details of handling fee transfer.
    pub sweep_detail: Option<SweepProposalDetail>,
}

/// multisig-transfer 业务动作解码结果。 / Multisig-transfer business action decoding results.
#[derive(Debug, Clone)]
pub enum ProposalAction {
    /// 普通多签转账。 / Ordinary multi-sign transfer.
    Transfer(Box<TransferProposalDetail>),
    /// 安全基金转账。 / Safety fund transfer.
    SafetyFund(Box<SafetyFundProposalDetail>),
    /// 手续费划转。 / Transfer of handling fee.
    Sweep(Box<SweepProposalDetail>),
}

impl ProposalAction {
    /// 转为提案详情接口字段集合。 / Convert to the collection of proposal details interface fields.
    pub fn into_details(self) -> ProposalDetails {
        match self {
            crate::types::ProposalAction::Transfer(detail) => ProposalDetails {
                transfer_detail: Some(*detail),
                ..crate::types::ProposalDetails::default()
            },
            crate::types::ProposalAction::SafetyFund(detail) => ProposalDetails {
                safety_fund_detail: Some(*detail),
                ..crate::types::ProposalDetails::default()
            },
            crate::types::ProposalAction::Sweep(detail) => ProposalDetails {
                sweep_detail: Some(*detail),
                ..crate::types::ProposalDetails::default()
            },
        }
    }
}
