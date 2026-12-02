//! 兑换只构造上游29号调用并读取其报价，不实现另一套AMM。 / Swaps construct upstream index-29 calls and query upstream prices without another AMM.
use crate::chain::*;
use codec::{DecodeAll, Encode};
use runtime::{configs::ExchangeAsset, pallet_asset_conversion::Call};
use serde::Serialize;
use serde_json::{json, Value};
use sp_core::H256;
use sp_runtime::AccountId32;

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

pub fn prepare(
    url: &str,
    account: H256,
    input: Option<u32>,
    output: Option<u32>,
    amount: u128,
    limit: u128,
    exact_output: bool,
) -> Result<crate::transaction::Prepared, String> {
    quote(url, input, output, amount, exact_output)?;
    if limit == 0 {
        return Err("请明确设置最小到账或最大支出金额".into());
    }
    let path = vec![
        Box::new(input.map_or(ExchangeAsset::Native, ExchangeAsset::WithId)),
        Box::new(output.map_or(ExchangeAsset::Native, ExchangeAsset::WithId)),
    ];
    let send_to = AccountId32::new(*account.as_fixed_bytes());
    let call = if exact_output {
        Call::swap_tokens_for_exact_tokens {
            path,
            amount_out: amount,
            amount_in_max: limit,
            send_to,
            keep_alive: true,
        }
    } else {
        Call::swap_exact_tokens_for_tokens {
            path,
            amount_in: amount,
            amount_out_min: limit,
            send_to,
            keep_alive: true,
        }
    };
    crate::transaction::prepare_call(url, account, runtime::RuntimeCall::AssetConversion(call))
}

pub(crate) fn review(call: &runtime::RuntimeCall) -> Result<Value, String> {
    let runtime::RuntimeCall::AssetConversion(call) = call else {
        return Err("不是兑换调用".into());
    };
    let (path, amount, limit, to, exact_output) = match call {
        Call::swap_exact_tokens_for_tokens {
            path,
            amount_in,
            amount_out_min,
            send_to,
            keep_alive: true,
        } => (path, *amount_in, *amount_out_min, send_to, false),
        Call::swap_tokens_for_exact_tokens {
            path,
            amount_out,
            amount_in_max,
            send_to,
            keep_alive: true,
        } => (path, *amount_out, *amount_in_max, send_to, true),
        _ => return Err("节点兑换入口仅允许保留账户的直接换币".into()),
    };
    if path.len() != 2
        || amount == 0
        || limit == 0
        || !matches!(
            (path[0].as_ref(), path[1].as_ref()),
            (ExchangeAsset::Native, ExchangeAsset::WithId(_))
                | (ExchangeAsset::WithId(_), ExchangeAsset::Native)
        )
    {
        return Err("兑换只支持本币与一种外来资产，金额和限额必须非零".into());
    }
    let id = |asset: &ExchangeAsset| match asset {
        ExchangeAsset::Native => None,
        ExchangeAsset::WithId(id) => Some(*id),
    };
    Ok(
        json!({"action":"swap","input":id(&path[0]),"output":id(&path[1]),"path":path,"amount":amount.to_string(),"limit":limit.to_string(),"recipient":format!("0x{}",hex::encode(to.as_ref() as &[u8])),"exactOutput":exact_output,"lpFeeParts":primitives::fee_policy::EXCHANGE_LP_FEE.deconstruct()}),
    )
}

#[cfg(test)]
#[path = "../tests/swap.rs"]
mod tests;
