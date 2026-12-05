//! 当前持有链的上游资金池报价，不提交跨链转账。 / Query pools on the holding chain without cross-chain transfers.
use crate::chain::*;
use codec::{DecodeAll, Encode};
use runtime::configs::ExchangeAsset;
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub amount_in: String,
    pub amount_out: String,
    pub lp_fee_parts: u32,
}

pub fn quote(
    url: &str,
    input: Option<u32>,
    output: Option<u32>,
    amount: u128,
    exact_output: bool,
) -> Result<Quote, String> {
    Endpoint::new(url)?;
    let at = finalized(url)?;
    let a = input.map_or(ExchangeAsset::Native, ExchangeAsset::WithId);
    let b = output.map_or(ExchangeAsset::Native, ExchangeAsset::WithId);
    let method = if exact_output {
        "AssetConversionApi_quote_price_tokens_for_exact_tokens"
    } else {
        "AssetConversionApi_quote_price_exact_tokens_for_tokens"
    };
    let bytes = unhex(&rpc(
        url,
        "state_call",
        json!([
            method,
            format!("0x{}", hex::encode((a, b, amount, true).encode())),
            at
        ]),
    )?)?;
    let result = Option::<u128>::decode_all(&mut bytes.as_slice())
        .map_err(|e| e.to_string())?
        .ok_or("当前链无有效资金池报价，或金额违反上游最小余额限制")?;
    Ok(Quote {
        amount_in: if exact_output { result } else { amount }.to_string(),
        amount_out: if exact_output { amount } else { result }.to_string(),
        lp_fee_parts: primitives::fee_policy::EXCHANGE_LP_FEE.deconstruct(),
    })
}
