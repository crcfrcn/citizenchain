//! 私权账户登记、查询、开户与销户。 / Private account registration, queries and lifecycle.

extern crate alloc;

use entitybase::accounts::AccountRegistry;

use alloc::vec::Vec;
use codec::Encode;
use voteengine::types::InstitutionCode;
use entitybase::{
    InstitutionMultisigQuery,
};
use frame_support::{
    ensure,
};
use genesis::accounts::AccountKind;
use sp_runtime::{DispatchError, DispatchResult};

use crate::pallet::{
    self, AccountNameOf, AccountRegisteredCid, CidNumberOf, Config, Error, Event,
    InstitutionAccounts, Institutions, Pallet,
};
use crate::BalanceOf;

entitybase::impl_institution_accounts!();
entitybase::impl_account_operations!();
