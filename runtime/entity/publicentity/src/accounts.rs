//! 派生及查询机构账户，处理开户、销户和余额结算。 / Derive and look up institution accounts, and handle openings, closures, and settlement.

extern crate alloc;

use entitybase::accounts::AccountRegistry;

use alloc::vec::Vec;
use codec::Encode;
use engingcore::types::InstitutionCode;
use entitybase::{
    InstitutionMultisigQuery,
    RegisteredInstitution,
};
use frame_support::{
    ensure,
};
use genesis::{
    accounts::{AccountKind, RESERVED_NAME_MAIN},
    cid::number::parse_cid_number_parts_bytes,
};
use sp_runtime::{DispatchError, DispatchResult};

use crate::pallet::{
    self, AccountNameOf, AccountRegisteredCid, CidNumberOf, Config, Error, Event,
    InstitutionAccounts, Institutions, Pallet,
};
use crate::BalanceOf;

/// 识别登记为市注册局主账户的 CID。 / Identify the CID of a registered municipal registry main account.
pub fn city_registry_main_cid<T: Config>(
    account: &RegisteredInstitution<CidNumberOf<T>, AccountNameOf<T>>,
) -> Option<&CidNumberOf<T>> {
    if account.account_name.as_slice() != RESERVED_NAME_MAIN {
        return None;
    }
    let parts = parse_cid_number_parts_bytes(&account.cid_number).ok()?;
    (parts.institution == *b"CREG").then_some(&account.cid_number)
}

entitybase::impl_institution_accounts!();
entitybase::impl_account_operations!();
