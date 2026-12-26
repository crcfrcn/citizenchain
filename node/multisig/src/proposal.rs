//! 旧投票引擎多签转账的只读业务载荷解码。

use crate::types::TransferProposalDetail;
use codec::DecodeAll;

#[derive(codec::Decode)]
struct LegacyTransfer {
    actor_cid_number: Option<Vec<u8>>,
    funding_account_id: [u8; 32],
    beneficiary_account_id: [u8; 32],
    amount_fen: u128,
    remark: Vec<u8>,
    proposer_account_id: [u8; 32],
}

pub fn decode_legacy_transfer(proposal_id: u128, payload: &[u8]) -> Option<TransferProposalDetail> {
    let wire = LegacyTransfer::decode_all(&mut payload.strip_prefix(b"multisig")?).ok()?;
    let actor_cid_number = String::from_utf8(wire.actor_cid_number?).ok()?;
    genesis::cid::number::cid_scope_codes(actor_cid_number.as_bytes()).ok()?;
    let account = |id: [u8; 32]| format!("0x{}", hex::encode(id));
    Some(TransferProposalDetail {
        proposal_id,
        actor_cid_number: Some(actor_cid_number),
        funding_account_id: account(wire.funding_account_id),
        beneficiary_account_id: account(wire.beneficiary_account_id),
        amount_fen: wire.amount_fen.to_string(),
        remark: String::from_utf8(wire.remark).ok()?,
        proposer_account_id: account(wire.proposer_account_id),
    })
}
