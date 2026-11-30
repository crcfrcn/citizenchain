//! 定义决议销毁详情的公开响应模型。 / Define the public response model of the details of the resolution destruction.

use serde::Serialize;

/// 决议销毁提案详情。 / The resolution destroys the details of the proposal.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionDestroyDetail {
    #[serde(serialize_with = "nodeclient::codec::serialize_decimal")]
    pub proposal_id: u128,
    pub actor_cid_number: String,

    pub institution_account_id: String,
    pub amount_fen: String,
}
