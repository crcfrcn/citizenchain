//! 决议发行沿用当前最终块的收款白名单和完整分配金额。

use codec::{DecodeAll, Encode};
use std::collections::BTreeMap;

pub fn recipients() -> Result<Vec<[u8; 32]>, String> {
    let key = nodeclient::query::value_key("ResolutionIssue", "AllowedRecipients");
    let stored = nodeclient::query::fetch_finalized_storage(&key)?.ok_or("缺少决议发行白名单")?;
    let rows = Vec::<[u8; 32]>::decode_all(
        &mut nodeclient::codec::decode_hex_storage(&stored)?.as_slice(),
    )
    .map_err(|err| err.to_string())?;
    if rows.is_empty()
        || rows.len() > genesis::core_const::RESOLUTION_ISSUANCE_MAX_ALLOCATIONS as usize
        || rows.iter().collect::<std::collections::BTreeSet<_>>().len() != rows.len()
    {
        return Err("决议发行白名单无效".into());
    }
    Ok(rows)
}

/// 保持最终块白名单顺序，按机构主账户补齐发行卡片资料。
pub fn recipient_details() -> Result<Vec<Recipient>, String> {
    describe_recipients(&recipients()?)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
    short_name: &'static str,
    cid_number: &'static str,
    account_id: String,
}

pub(crate) fn describe_recipients(accounts: &[[u8; 32]]) -> Result<Vec<Recipient>, String> {
    accounts.iter().map(|account| {
        let institution = genesis::cid::country::country_cb::COUNTRY_CB.iter().skip(1)
            .find(|entry| entry.main_account == *account)
            .ok_or("白名单收款账户缺少机构资料")?;
        Ok(Recipient {
            short_name: institution.short_name,
            cid_number: institution.cid_number,
            account_id: format!("0x{}", hex::encode(account)),
        })
    }).collect()
}

pub fn prepare(
    cid: &str,
    role: &str,
    reason: &str,
    rows: BTreeMap<[u8; 32], u128>,
) -> Result<Vec<u8>, String> {
    use genesis::cid::code::{NRC, PRC};
    let code = genesis::cid::code::institution_code_from_cid_number(cid)
        .filter(|value| matches!(*value, NRC | PRC))
        .ok_or("发行机构无效")?;
    if entitybase::institution::fixed_institution_by_identity(code, cid.as_bytes()).is_none()
        || role.as_bytes() != entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
    {
        return Err("发行机构或岗位无效".into());
    }
    let reason = reason.trim();
    if reason.is_empty()
        || reason.len() > genesis::core_const::RESOLUTION_ISSUANCE_MAX_REASON_LEN as usize
    {
        return Err("发行理由无效".into());
    }
    build(cid, role, reason, rows, &recipients()?)
}

pub(crate) fn build(
    cid: &str,
    role: &str,
    reason: &str,
    rows: BTreeMap<[u8; 32], u128>,
    allowed: &[[u8; 32]],
) -> Result<Vec<u8>, String> {
    if allowed.is_empty()
        || allowed.len() != rows.len()
        || allowed.iter().any(|account| !rows.contains_key(account))
    {
        return Err("发行分配须完整匹配链上收款白名单".into());
    }
    let total = rows.values().try_fold(0u128, |sum, amount| {
        if *amount == 0 {
            return Err("发行分配金额须大于零");
        }
        sum.checked_add(*amount).ok_or("发行总额溢出")
    })?;
    let allocations: Vec<_> = rows.into_iter().collect();
    let mut call = vec![8, 0];
    call.extend(
        (
            cid.as_bytes(),
            role.as_bytes(),
            reason.as_bytes(),
            total,
            allocations,
        )
            .encode(),
    );
    Ok(call)
}
