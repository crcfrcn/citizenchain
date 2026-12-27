//! 定义升级提案详情和准备结果的公开模型。 / Define the public model of the details of the escalation proposal and the preparation results.

use serde::Serialize;

/// 协议升级提案详情（从 VoteEngine::ProposalData 解码）。 / Details of the protocol upgrade proposal (decoded from VoteEngine::ProposalData).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUpgradeDetail {
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,

    pub proposer_account_id: String,
    pub reason: String,
    pub code_hash_hex: String,
    pub expected_pow_hash: String,
    pub pow_params: difficulty::PowDifficultyParams,
}
