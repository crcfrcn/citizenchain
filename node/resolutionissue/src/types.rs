//! 定义决议发行详情及精确分配金额的公开模型。 / Define the disclosure model of the details of the resolution and the precise allocation of the amount.

use serde::Serialize;

/// 决议发行提案详情。 / Details of the resolution and proposal.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionIssuanceDetail {
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    pub actor_cid_number: String,
    pub proposer_role_code: String,

    pub proposer_account_id: String,
    pub reason: String,
    pub total_amount_fen: String,
    pub allocations: Vec<IssuanceAllocationItem>,
}

/// 决议发行分配项。 / The resolution is to issue the allocation items.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssuanceAllocationItem {
    pub recipient_account_id: String,
    pub amount_fen: String,
}
