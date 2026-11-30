//! 核对省储行本金保护及年度利率、发行和审计记录。 / Check the principal protection and annual interest rates, issuance and audit records of Provincial Reserve Bank.

use crate::guard::FinalizeIssuancePlan;
use crate::guard::MAccountInfo;
use codec::Decode;
use codec::Encode;
use primitives::cid::country::country_ch::COUNTRY_CH;
use primitives::core_const::PROVINCIALBANK_INITIAL_INTEREST_BP;
use primitives::core_const::PROVINCIALBANK_INTEREST_DECREASE_BP;
use primitives::core_const::PROVINCIALBANK_INTEREST_DURATION_YEARS;
use primitives::pow_const::BLOCKS_PER_YEAR;

use std::collections::BTreeMap;
use std::collections::BTreeSet;

const PALLET_NAME: &[u8] = b"PrbBankIssue";

const SYSTEM_PALLET: &[u8] = b"System";

const BASIS_POINTS_DENOMINATOR: u128 = 10_000;

const NEW_BALANCES_FLAGS: u128 = 0x80000000_00000000_00000000_00000000;

#[derive(Clone, Debug, Decode, Encode, Eq, PartialEq)]
struct MProvincialBankInterestAudit {
    year: u32,
    bank_count: u32,
    total_interest: u128,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum GuardError {
    StorageValueDecodeFailed(&'static str),
    UnknownStorageKey(Vec<u8>),
    StorageVersionInvalid(u16),
    LastSettledYearInvalid { expected: u32, found: u32 },
    TotalInterestIssuedInvalid { expected: u128, found: u128 },
    LastAuditMissing,
    LastAuditUnexpected,
    LastAuditInvalid,
    StateChangedBeforeFinalize,
    InterestOverflow,
    FinalizeIssuanceOverflow,
    StakeAccountMissing([u8; 32]),
    StakeAccountDecodeFailed([u8; 32]),
    StakeAccountChanged([u8; 32]),
}

fn decode_exact<T: Decode>(raw: &[u8], label: &'static str) -> Result<T, GuardError> {
    let mut input = raw;
    let value = T::decode(&mut input).map_err(|_| {
        crate::guard::provincialbank_interest::GuardError::StorageValueDecodeFailed(label)
    })?;
    if !input.is_empty() {
        return Err(
            crate::guard::provincialbank_interest::GuardError::StorageValueDecodeFailed(label),
        );
    }
    Ok(value)
}

fn decode_or_zero<T: Decode + Default>(
    raw: Option<Vec<u8>>,
    label: &'static str,
) -> Result<T, GuardError> {
    raw.map(|bytes| decode_exact(&bytes, label))
        .transpose()
        .map(|value| value.unwrap_or_default())
}

fn expected_year(block: u32) -> u32 {
    u32::try_from(u64::from(block) / BLOCKS_PER_YEAR)
        .unwrap_or(u32::MAX)
        .min(PROVINCIALBANK_INTEREST_DURATION_YEARS)
}

fn interest_bp(year: u32) -> u32 {
    PROVINCIALBANK_INITIAL_INTEREST_BP.saturating_sub(
        year.saturating_sub(1)
            .saturating_mul(PROVINCIALBANK_INTEREST_DECREASE_BP),
    )
}

fn interest_for_principal(principal: u128, year: u32) -> Result<u128, GuardError> {
    principal
        .checked_mul(u128::from(interest_bp(year)))
        .map(|gross| gross / BASIS_POINTS_DENOMINATOR)
        .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)
}

fn expected_annual_audit(year: u32) -> Result<MProvincialBankInterestAudit, GuardError> {
    let principal_units = COUNTRY_CH.iter().try_fold(0u128, |total, bank| {
        if bank.stake_amount % BASIS_POINTS_DENOMINATOR != 0 {
            return Err(crate::guard::provincialbank_interest::GuardError::InterestOverflow);
        }
        total
            .checked_add(bank.stake_amount / BASIS_POINTS_DENOMINATOR)
            .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)
    })?;
    let total_interest = principal_units
        .checked_mul(u128::from(interest_bp(year)))
        .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)?;
    Ok(MProvincialBankInterestAudit {
        year,
        bank_count: u32::try_from(COUNTRY_CH.len())
            .map_err(|_| crate::guard::provincialbank_interest::GuardError::InterestOverflow)?,
        total_interest,
    })
}

fn expected_total(last_year: u32) -> Result<u128, GuardError> {
    if last_year == 0 {
        return Ok(0);
    }
    let first = u128::from(PROVINCIALBANK_INITIAL_INTEREST_BP);
    let decrease = u128::from(PROVINCIALBANK_INTEREST_DECREASE_BP);
    let years = u128::from(last_year);
    let last = first
        .checked_sub(
            years
                .saturating_sub(1)
                .checked_mul(decrease)
                .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)?,
        )
        .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)?;
    let rate_sum = years
        .checked_mul(
            first
                .checked_add(last)
                .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)?,
        )
        .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)?
        / 2;
    let principal_units = COUNTRY_CH.iter().try_fold(0u128, |total, bank| {
        if bank.stake_amount % BASIS_POINTS_DENOMINATOR != 0 {
            return Err(crate::guard::provincialbank_interest::GuardError::InterestOverflow);
        }
        total
            .checked_add(bank.stake_amount / BASIS_POINTS_DENOMINATOR)
            .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)
    })?;
    principal_units
        .checked_mul(rate_sum)
        .ok_or(crate::guard::provincialbank_interest::GuardError::InterestOverflow)
}

fn check_audit_state<F>(block: u32, read: &F) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let storage_version: u16 = decode_or_zero(
        read(&crate::guard::provincialbank_interest::storage_key::storage_version()),
        "StorageVersion",
    )?;
    if storage_version != 0 {
        return Err(
            crate::guard::provincialbank_interest::GuardError::StorageVersionInvalid(
                storage_version,
            ),
        );
    }
    let year = expected_year(block);
    let found_year: u32 = decode_or_zero(
        read(&crate::guard::provincialbank_interest::storage_key::last_settled_year()),
        "LastSettledYear",
    )?;
    if found_year != year {
        return Err(
            crate::guard::provincialbank_interest::GuardError::LastSettledYearInvalid {
                expected: year,
                found: found_year,
            },
        );
    }
    let expected_total = expected_total(year)?;
    let found_total: u128 = decode_or_zero(
        read(&crate::guard::provincialbank_interest::storage_key::total_interest_issued()),
        "TotalProvincialBankInterestIssued",
    )?;
    if found_total != expected_total {
        return Err(
            crate::guard::provincialbank_interest::GuardError::TotalInterestIssuedInvalid {
                expected: expected_total,
                found: found_total,
            },
        );
    }

    let audit = read(&crate::guard::provincialbank_interest::storage_key::last_interest_audit())
        .map(|raw| {
            crate::guard::provincialbank_interest::decode_exact::<MProvincialBankInterestAudit>(
                &raw,
                "LastProvincialBankInterestAudit",
            )
        })
        .transpose()?;
    if year == 0 {
        if audit.is_some() {
            return Err(crate::guard::provincialbank_interest::GuardError::LastAuditUnexpected);
        }
    } else if audit.ok_or(crate::guard::provincialbank_interest::GuardError::LastAuditMissing)?
        != expected_annual_audit(year)?
    {
        return Err(crate::guard::provincialbank_interest::GuardError::LastAuditInvalid);
    }
    Ok(())
}

fn check_stake_account<F>(read: &F, account: [u8; 32], principal: u128) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let raw = read(&crate::guard::provincialbank_interest::storage_key::system_account(&account))
        .ok_or(
        crate::guard::provincialbank_interest::GuardError::StakeAccountMissing(account),
    )?;
    let info = crate::guard::provincialbank_interest::decode_exact::<MAccountInfo>(
        &raw,
        "省储行 stake System::Account",
    )
    .map_err(|_| {
        crate::guard::provincialbank_interest::GuardError::StakeAccountDecodeFailed(account)
    })?;
    // 质押账户只禁「支出/减少」，允许「转入/增加」。 / Only "expenditure/reduction" is prohibited for the pledge account, and "transfer/increase" is allowed.
    // 年度利息按固定常量本金(stake_amount)计算，与账户实际余额无关，故转入无害； / The annual interest is calculated according to the fixed constant principal (stake_amount), which has nothing to do with the actual balance of the account, so it is harmless to transfer;
    // 只要求 free 不得「低于」本金：free < principal = 被支出/被 slash → 拒; / It is only required that free must not be "less than" the principal: free < principal = spent/slash → rejected;
    // free == principal(未动)或 free > principal(被转入)→ 放行。 / Free == principal (not moved) or free > principal (transferred in) → release.
    // 转出必须由该账户自己签名 → nonce != 0，已被下方 nonce 检查一并挡住。 / Transfer must be signed by the account itself → nonce ! = 0, which has been blocked by the nonce check below.
    if info.nonce != 0
        || info.consumers != 0
        || info.providers != 1
        || info.sufficients != 0
        || info.data.free < principal
        || info.data.reserved != 0
        || info.data.frozen != 0
        || info.data.flags != NEW_BALANCES_FLAGS
    {
        return Err(
            crate::guard::provincialbank_interest::GuardError::StakeAccountChanged(account),
        );
    }
    Ok(())
}

fn check_all_stake_accounts<F>(read: &F) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    for bank in COUNTRY_CH.iter() {
        check_stake_account(read, bank.stake_account, bank.stake_amount)?;
    }
    Ok(())
}

fn known_pallet_keys() -> BTreeSet<Vec<u8>> {
    [
        crate::guard::provincialbank_interest::storage_key::last_settled_year(),
        crate::guard::provincialbank_interest::storage_key::total_interest_issued(),
        crate::guard::provincialbank_interest::storage_key::last_interest_audit(),
        crate::guard::provincialbank_interest::storage_key::storage_version(),
    ]
    .into_iter()
    .collect()
}

fn reject_unknown_pallet_keys<'a, I>(keys: I) -> Result<(), GuardError>
where
    I: IntoIterator<Item = &'a Vec<u8>>,
{
    let prefix = crate::guard::provincialbank_interest::storage_key::pallet_prefix();
    let known = known_pallet_keys();
    for key in keys {
        if key.starts_with(&prefix) && !known.contains(key) {
            return Err(
                crate::guard::provincialbank_interest::GuardError::UnknownStorageKey(key.clone()),
            );
        }
    }
    Ok(())
}

/// 普通区块校验：年度审计只能在 finalize 原子推进，年度利息逐户登记到共享发行计划。 / Ordinary block verification: The annual audit can only be promoted by finalize atom, and the annual interest is registered to the shared issuance plan one by one.
pub(crate) fn check_transition<FParent, FPre, FPost>(
    block: u32,
    pre_delta: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    post_delta: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    parent: &FParent,
    pre: &FPre,
    post: &FPost,
    issuance_plan: &mut FinalizeIssuancePlan,
) -> Result<(), GuardError>
where
    FParent: Fn(&[u8]) -> Option<Vec<u8>>,
    FPre: Fn(&[u8]) -> Option<Vec<u8>>,
    FPost: Fn(&[u8]) -> Option<Vec<u8>>,
{
    reject_unknown_pallet_keys(pre_delta.keys().chain(post_delta.keys()))?;
    check_audit_state(block.saturating_sub(1), parent)?;
    check_audit_state(block.saturating_sub(1), pre).map_err(|_| {
        crate::guard::provincialbank_interest::GuardError::StateChangedBeforeFinalize
    })?;
    check_audit_state(block, post)?;

    // 永久质押账户若在任一执行阶段被触及，目标状态必须仍与创世规范逐字段一致。 / If the permanent staking account is touched at any stage of execution, the target status must still be consistent with the Genesis specification field by field.
    for bank in COUNTRY_CH.iter() {
        let key =
            crate::guard::provincialbank_interest::storage_key::system_account(&bank.stake_account);
        if pre_delta.contains_key(&key) || post_delta.contains_key(&key) {
            check_stake_account(parent, bank.stake_account, bank.stake_amount)?;
            check_stake_account(pre, bank.stake_account, bank.stake_amount)?;
            check_stake_account(post, bank.stake_account, bank.stake_amount)?;
        }
    }

    if expected_year(block) > expected_year(block.saturating_sub(1)) {
        let year = expected_year(block);
        for bank in COUNTRY_CH.iter() {
            issuance_plan
                .add(interest_for_principal(bank.stake_amount, year)?)
                .map_err(|_| {
                    crate::guard::provincialbank_interest::GuardError::FinalizeIssuanceOverflow
                })?;
        }
    }
    Ok(())
}

/// 创世启动、年度审计状态及 runtime 升级全检共用实际高度的固定本金和年度审计检查。 / Genesis start-up, annual audit status and runtime upgrade full inspection share the actual height of fixed principal and annual audit inspection.
pub(crate) fn check_full_state<F>(block: u32, read: &F) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    check_audit_state(block, read)?;
    check_all_stake_accounts(read)
}

/// 按导入区块的实际高度核对年度审计和固定本金；启动创世检查显式传入 0。 / Check the annual audit and fixed principal according to the actual height of the import block; start the creation check to explicitly import 0.
pub(crate) fn check_recorded_state<'a, I>(block: u32, pairs: I) -> Result<(), GuardError>
where
    I: IntoIterator<Item = (&'a Vec<u8>, &'a Vec<u8>)>,
{
    let state: BTreeMap<Vec<u8>, Vec<u8>> = pairs
        .into_iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    reject_unknown_pallet_keys(state.keys())?;
    check_full_state(block, &|key| state.get(key).cloned())
}

/// 审计状态单遍分区只保留本 pallet 和 43 个永久质押账户。 / Only this pallet and 43 permanent staking accounts are kept in the audit status single partition.
pub(crate) fn relevant_import_keys() -> BTreeSet<Vec<u8>> {
    let mut keys = known_pallet_keys();
    keys.extend(COUNTRY_CH.iter().map(|bank| {
        crate::guard::provincialbank_interest::storage_key::system_account(&bank.stake_account)
    }));
    keys
}

pub mod storage_key {
    use crate::guard::provincialbank_interest::PALLET_NAME;
    use crate::guard::provincialbank_interest::SYSTEM_PALLET;
    use sp_crypto_hashing::twox_128;

    fn storage_value(pallet: &[u8], storage: &[u8]) -> Vec<u8> {
        nodedesktop::storage::prefix(pallet, storage)
    }

    fn blake2_map(pallet: &[u8], storage: &[u8], encoded_key: &[u8]) -> Vec<u8> {
        nodedesktop::storage::blake2_map(pallet, storage, encoded_key)
    }

    pub fn pallet_prefix() -> [u8; 16] {
        twox_128(PALLET_NAME)
    }

    pub fn last_settled_year() -> Vec<u8> {
        storage_value(PALLET_NAME, b"LastSettledYear")
    }

    pub fn total_interest_issued() -> Vec<u8> {
        storage_value(PALLET_NAME, b"TotalProvincialBankInterestIssued")
    }

    pub fn last_interest_audit() -> Vec<u8> {
        storage_value(PALLET_NAME, b"LastProvincialBankInterestAudit")
    }

    pub fn storage_version() -> Vec<u8> {
        let mut key = pallet_prefix().to_vec();
        key.extend_from_slice(&twox_128(b":__STORAGE_VERSION__:"));
        key
    }

    pub fn system_account(account: &[u8; 32]) -> Vec<u8> {
        blake2_map(SYSTEM_PALLET, b"Account", account)
    }
}
#[cfg(test)]
#[path = "../tests/interest.rs"]
mod tests;
