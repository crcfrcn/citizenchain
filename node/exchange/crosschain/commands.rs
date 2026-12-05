//! 兑换入口始终使用当前持有链，无收款人或目标网络参数。 / Swaps execute on the holding chain without recipient or destination-network fields.
use crate::transaction::Prepared;
use sp_core::H256;

pub fn prepare(
    url: &str,
    account: H256,
    input: Option<u32>,
    output: Option<u32>,
    amount: u128,
    limit: u128,
    exact_output: bool,
) -> Result<Prepared, String> {
    super::prepare(url, account, input, output, amount, limit, exact_output)
}

pub(crate) fn completed() -> crate::transaction::Outcome {
    crate::transaction::Outcome {
        success: true,
        refunded: false,
        message: String::new(),
    }
}
