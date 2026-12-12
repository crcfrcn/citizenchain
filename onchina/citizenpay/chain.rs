//! Read and sign against the published institutional CitizenPay ABI.
//! The personal-beneficiary ABI is enabled only after the shared interface is confirmed.

use codec::DecodeAll;
use onchina::chain_runtime::FinalizedChainView;
use serde::Serialize;
use subxt::dynamic::{storage, Value};

pub type Hash = [u8; 32];

const PALLET: &str = "CitizenPay";

pub fn hex_id(value: &Hash) -> String {
    format!("0x{}", hex::encode(value))
}

pub fn parse_id(value: &str) -> Result<Hash, String> {
    let value = value
        .strip_prefix("0x")
        .ok_or("缺少账户或合约的十六进制前缀")?;
    hex::decode(value)
        .map_err(|_| "无效的账户或合约编码".to_string())?
        .try_into()
        .map_err(|_| "账户或合约编号长度错误".into())
}

pub fn legacy_available(view: &FinalizedChainView) -> bool {
    let metadata = view.metadata();
    metadata.pallet_by_index(23).is_some_and(|pallet| {
        pallet.name() == PALLET
            && pallet
                .call_variant_by_index(0)
                .is_some_and(|call| {
                    call.name == "pay_once"
                        && call.fields.iter().map(|field| field.name.as_deref()).eq([
                            Some("payer_account_id"), Some("recipient_account_id"),
                            Some("recipient_subject"), Some("amount"), Some("authorization_id"),
                            Some("valid_until_ms"), Some("actor"), Some("payer_cid"),
                        ])
                })
            && pallet
                .call_variant_by_index(2)
                .is_some_and(|call| call.name == "terminate" && call.fields.len() == 5)
    })
}

pub fn ensure_legacy(view: &FinalizedChainView) -> Result<(), String> {
    legacy_available(view)
        .then_some(())
        .ok_or_else(|| "当前最终块尚未提供可用的公民付接口".into())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub genesis_hash: String,
    pub block_hash: String,
    pub block_height: u32,
}

impl Anchor {
    pub fn from_view(view: &FinalizedChainView) -> Self {
        Self {
            genesis_hash: hex_id(&view.genesis()),
            block_hash: hex_id(&view.hash()),
            block_height: view.block_height(),
        }
    }
}

pub async fn institution_account(
    view: &FinalizedChainView,
    cid: &str,
    code: &str,
) -> Result<Hash, String> {
    let code = primitives::cid::code::institution_code_from_str(code).ok_or("无效的机构类型")?;
    let accounts = onchina::chain_runtime::institution_accounts_lookup_at(&code, cid, view).await?;
    let mut matches = accounts.iter().filter(|row| {
        row.account_name.as_slice() == primitives::account_derive::RESERVED_NAME_PAY
            && row.cid_number == cid.as_bytes()
            && primitives::account_derive::is_institution_pay_account(
                cid.as_bytes(),
                &row.account_id,
                primitives::core_const::CC58_FORMAT,
            )
    });
    let account = matches.next().ok_or("本机构链上公民付账户缺失")?.account_id;
    if matches.next().is_some()
        || verified_institution_owner(view, account).await?.as_deref() != Some(cid)
    {
        return Err("公民付账户归属不一致".into());
    }
    Ok(account)
}

async fn owner_index(
    view: &FinalizedChainView,
    account: Hash,
) -> Result<Option<(String, String)>, String> {
    let at = view.storage();
    let mut owner = None;
    let mut found = false;
    for index in [30, 31] {
        let metadata = view.metadata();
        let Some(pallet) = metadata.pallet_by_index(index) else {
            continue;
        };
        let entry = at
            .fetch(&storage(
                pallet.name(),
                "AccountRegisteredCid",
                vec![Value::from_bytes(account)],
            ))
            .await
            .map_err(|e| e.to_string())?;
        if let Some(entry) = entry {
            let record = entitybase::RegisteredInstitution::<Vec<u8>, Vec<u8>>::decode_all(
                &mut entry.encoded(),
            )
            .map_err(|e| e.to_string())?;
            if found {
                return Err("机构账户在两套登记中重复".into());
            }
            found = true;
            if record.account_name.as_slice() == primitives::account_derive::RESERVED_NAME_PAY {
                let cid = String::from_utf8(record.cid_number).map_err(|e| e.to_string())?;
                owner = Some((cid, pallet.name().to_owned()));
            }
        }
    }
    Ok(owner)
}

pub async fn verified_institution_owner(
    view: &FinalizedChainView,
    account: Hash,
) -> Result<Option<String>, String> {
    let Some((cid, pallet)) = owner_index(view, account).await? else {
        return Ok(None);
    };
    if !primitives::account_derive::is_institution_pay_account(
        cid.as_bytes(),
        &account,
        primitives::core_const::CC58_FORMAT,
    ) {
        return Err("账户地址与机构公民付派生规则不符".into());
    }
    let at = view.storage();
    if at
        .fetch(&storage(
            pallet.as_str(),
            "Institutions",
            vec![Value::from_bytes(cid.as_bytes())],
        ))
        .await
        .map_err(|e| e.to_string())?
        .is_none()
    {
        return Ok(None);
    }
    let row = at
        .fetch(&storage(
            pallet,
            "InstitutionAccounts",
            vec![
                Value::from_bytes(cid.as_bytes()),
                Value::from_bytes(primitives::account_derive::RESERVED_NAME_PAY),
            ],
        ))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("机构公民付账户正向登记缺失")?;
    // The first field in the registered account record is the AccountId.
    if row.encoded().get(..32) != Some(account.as_slice()) {
        return Err("机构公民付账户正反登记不一致".into());
    }
    Ok(Some(cid))
}

pub async fn agreement(
    view: &FinalizedChainView,
    id: Hash,
) -> Result<Option<citizenpay::Agreement<Hash>>, String> {
    ensure_legacy(view)?;
    view.storage()
        .fetch(&storage(PALLET, "Agreements", vec![Value::from_bytes(id)]))
        .await
        .map_err(|e| e.to_string())?
        .map(|value| {
            citizenpay::Agreement::<Hash>::decode_all(&mut value.encoded())
                .map_err(|e| e.to_string())
        })
        .transpose()
}

pub async fn payment(
    view: &FinalizedChainView,
    id: Hash,
    period: u64,
) -> Result<Option<citizenpay::Payment<Hash>>, String> {
    ensure_legacy(view)?;
    view.storage()
        .fetch(&storage(
            PALLET,
            "Payments",
            vec![Value::from_bytes(id), Value::u128(period.into())],
        ))
        .await
        .map_err(|e| e.to_string())?
        .map(|value| {
            citizenpay::Payment::<Hash>::decode_all(&mut value.encoded()).map_err(|e| e.to_string())
        })
        .transpose()
}

#[cfg(test)]
#[path = "tests/chain.rs"]
mod tests;
