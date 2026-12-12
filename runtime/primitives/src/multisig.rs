//! 多签共用的账户校验、配置和快照。 / Shared multisig account checks, configuration, and snapshots.

use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::pallet_prelude::DecodeWithMemTracking;
use scale_info::TypeInfo;
use sp_runtime::Debug;
use sp_std::vec::Vec;

/// 个人多签名册与投票快照共用的人数上限。 / Shared limit for personal multisig rosters and vote snapshots.
pub const MAX_PERSONAL_ADMINS: u32 = 64;


/// 检查账户是否合法。 / Check whether the account is valid.
pub trait AccountValidator<AccountId> {
    fn is_valid(address: &AccountId) -> bool;
}

impl<AccountId> AccountValidator<AccountId> for () {
    fn is_valid(_address: &AccountId) -> bool {
        true
    }
}

/// 检查账户是否为制度保留地址。 / Check whether the address is reserved.
pub trait ReservedAccountGuard<AccountId> {
    fn is_reserved(address: &AccountId) -> bool;
}

impl<AccountId> ReservedAccountGuard<AccountId> for () {
    fn is_reserved(_address: &AccountId) -> bool {
        false
    }
}

/// 检查账户是否受保护。 / Check whether the account is protected.
pub trait ProtectedSourceChecker<AccountId> {
    fn is_protected(address: &AccountId) -> bool;
}

impl<AccountId> ProtectedSourceChecker<AccountId> for () {
    fn is_protected(_address: &AccountId) -> bool {
        false
    }
}


/// 多签管理员配置。 / Multisig administrator configuration.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
#[scale_info(skip_type_params(MaxAdmins))]
pub struct MultisigConfig<AccountId, MaxAdmins>
where
    MaxAdmins: frame_support::traits::Get<u32>,
{
    pub admins: frame_support::BoundedVec<AccountId, MaxAdmins>,
    pub admins_len: u32,
    pub threshold: u32,
}

/// 以普通向量返回的管理员配置快照。 / Administrator snapshot returned with an unbounded vector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultisigConfigSnapshot<AccountId> {
    pub admins: Vec<AccountId>,
    pub admins_len: u32,
    pub threshold: u32,
}
