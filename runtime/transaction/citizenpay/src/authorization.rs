//! 接入机构登记、岗位授权与资金用途规则。

use crate::{
    Agreements, AuthorizationId, CidAuthorizationResults, Config, Error, InstitutionActor,
    PayerCid, Payments, RecipientSubject,
};
use codec::Encode;
use frame_support::ensure;
use sp_runtime::DispatchError;

pub trait AccountPolicy<AccountId> {
    fn ready() -> bool;
    fn eligible_recipient(subject: &RecipientSubject, account: &AccountId) -> bool;
    fn can_manage(who: &AccountId, account: &AccountId, actor: Option<&InstitutionActor>) -> bool;
    fn can_spend(account: &AccountId) -> bool;
    fn person_cid(wallet: &AccountId) -> Option<PayerCid>;
    fn person_account(cid: &PayerCid) -> Option<AccountId>;

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_recipient() -> (RecipientSubject, AccountId);

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_recipient() -> (RecipientSubject, AccountId);

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_cid_payer() -> (PayerCid, AccountId);
}

pub fn agreement_id<AccountId: Encode>(
    payer: &AccountId,
    authorization_id: AuthorizationId,
) -> [u8; 32] {
    sp_io::hashing::blake2_256(&(b"citizenpay/v1", payer, authorization_id).encode())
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
) -> Result<[u8; 32], DispatchError> {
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
    let id = agreement_id(payer, authorization_id);
    ensure!(
        !Agreements::<T>::contains_key(id) && !Payments::<T>::contains_key(id, 0),
        Error::<T>::DuplicateAuthorization
    );
    Ok(id)
}

/// CID 付款的交易签署账户必须仍在有效的主／备钱包名单。
pub(crate) fn authorize_cid<T: Config>(
    signer: &T::AccountId,
    cid: &PayerCid,
    id: AuthorizationId,
    quoted_at: u64,
    expires_at: u64,
    now: u64,
) -> Result<T::AccountId, DispatchError> {
    ensure!(T::AccountPolicy::ready(), Error::<T>::Unavailable);
    ensure!(
        T::AccountPolicy::person_cid(signer).as_ref() == Some(cid),
        Error::<T>::Unauthorized
    );
    ensure!(quoted_at <= now, Error::<T>::QuoteNotYetValid);
    ensure!(now < expires_at, Error::<T>::AuthorizationExpired);
    ensure!(
        !CidAuthorizationResults::<T>::contains_key(cid, id),
        Error::<T>::DuplicateAuthorization
    );
    T::AccountPolicy::person_account(cid).ok_or_else(|| Error::<T>::Unauthorized.into())
}
