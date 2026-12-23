//! 接入机构登记、岗位授权与资金用途规则。

use crate::{
    AuthorizationId, Config, Error, InstitutionActor, PaymentId, Payments, RecipientCid,
    RecipientSubject,
};
use codec::Encode;
use frame_support::ensure;
use sp_runtime::DispatchError;

pub trait AccountPolicy<AccountId> {
    fn ready() -> bool;
    fn eligible_recipient(subject: &RecipientSubject, account: &AccountId) -> bool;
    fn can_manage(who: &AccountId, account: &AccountId, actor: Option<&InstitutionActor>) -> bool;
    fn can_spend(account: &AccountId) -> bool;
    fn person_cid(wallet: &AccountId) -> Option<RecipientCid>;
    fn account_administrator_roster(
        _cid: &RecipientCid,
    ) -> alloc::vec::Vec<(RecipientCid, [u8; 32])> {
        alloc::vec::Vec::new()
    }
    fn person_wallets(cid: &RecipientCid) -> Option<[AccountId; 3]>;
    fn verify_payout_signature(account: &AccountId, message: &[u8; 32], signature: &[u8]) -> bool;

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_orgout() -> (
        alloc::vec::Vec<AccountId>,
        crate::OrgPayoutActor,
        crate::OrgPayout<AccountId>,
    );

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_approvals(
        cid: &RecipientCid,
        message: &[u8; 32],
    ) -> [(AccountId, alloc::vec::Vec<u8>); 2];

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_recipient() -> (RecipientSubject, AccountId);

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_payer() -> (RecipientCid, AccountId);
}

pub fn payment_id<AccountId: Encode>(
    payer: &AccountId,
    authorization_id: AuthorizationId,
) -> PaymentId {
    sp_io::hashing::blake2_256(&(b"citizenpay/v1", payer, authorization_id).encode())
}

/// 同一 CID 的绑定钱包共用同一个成功付款幂等键。
pub fn cid_payment_id(cid: &RecipientCid, authorization_id: AuthorizationId) -> PaymentId {
    sp_io::hashing::blake2_256(&(b"citizenpay/cid/v1", cid, authorization_id).encode())
}

pub(crate) fn authorize<T: Config>(
    who: &T::AccountId,
    payer: &T::AccountId,
    recipient: &T::AccountId,
    recipient_subject: &RecipientSubject,
    amount: u128,
    authorization_id: AuthorizationId,
    valid_until_ms: u64,
    now_ms: u64,
    actor: Option<&InstitutionActor>,
    payer_cid: Option<&RecipientCid>,
) -> Result<PaymentId, DispatchError> {
    ensure!(actor.is_none(), Error::<T>::PayerRestricted);
    ensure!(T::AccountPolicy::ready(), Error::<T>::Unavailable);
    ensure!(payer != recipient, Error::<T>::SelfPayment);
    ensure!(amount > 0, Error::<T>::ZeroAmount);
    ensure!(valid_until_ms > now_ms, Error::<T>::AuthorizationExpired);
    ensure!(
        T::AccountPolicy::eligible_recipient(recipient_subject, recipient),
        Error::<T>::RecipientIneligible
    );
    ensure!(
        T::AccountPolicy::can_manage(who, payer, actor),
        Error::<T>::Unauthorized
    );
    let id = match payer_cid {
        Some(cid) => {
            ensure!(actor.is_none() && who == payer, Error::<T>::Unauthorized);
            ensure!(
                T::AccountPolicy::person_cid(who).as_ref() == Some(cid),
                Error::<T>::Unauthorized
            );
            cid_payment_id(cid, authorization_id)
        }
        None => payment_id(payer, authorization_id),
    };
    ensure!(
        !Payments::<T>::contains_key(id),
        Error::<T>::DuplicateAuthorization
    );
    Ok(id)
}
