//! 转账入口只接收转账字段。 / Transfer entry points accept transfer fields only.
use crate::{chain::Endpoint, transaction::Prepared};
use sp_core::H256;

pub fn prepare(
    url: &str,
    account: H256,
    destination: H256,
    issuer: H256,
    recipient: H256,
    amount: u128,
    expires_at: u64,
) -> Result<Prepared, String> {
    let local = Endpoint::new(url)?.genesis;
    super::prepare(
        url,
        account,
        (destination != local).then_some(destination),
        Some(issuer),
        recipient,
        amount,
        (destination != local).then_some(expires_at),
    )
}

pub(crate) fn completed() -> crate::transaction::Outcome {
    crate::transaction::Outcome {
        success: true,
        refunded: false,
        message: String::new(),
    }
}
