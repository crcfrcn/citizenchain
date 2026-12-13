//! 接入机构登记、岗位授权与资金用途规则。

use crate::{
    Agreements, AuthorizationId, Config, Error, Event, InstitutionActor, Pallet, Payments,
    PayoutApprovalsOf, PayoutOf, PayoutPolicies, PayoutPolicy, PayoutPolicyOf, PayoutRoleOf,
    PayoutSource, Payouts, RecipientCid, RecipientSubject,
};
use codec::Encode;
use frame_support::pallet_prelude::Get;
use frame_support::{ensure, traits::Time, BoundedVec};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::{traits::Zero, DispatchError, DispatchResult};
use alloc::{collections::BTreeSet, vec::Vec};

pub trait AccountPolicy<AccountId> {
    fn ready() -> bool;
    fn eligible_recipient(subject: &RecipientSubject, account: &AccountId) -> bool;
    fn can_manage(who: &AccountId, account: &AccountId, actor: Option<&InstitutionActor>) -> bool;
    fn can_spend(account: &AccountId) -> bool;
    fn person_cid(wallet: &AccountId) -> Option<RecipientCid>;
    fn payout_role_people(cid: &RecipientCid, role: &[u8]) -> Option<Vec<RecipientCid>>;
    fn person_wallets(cid: &RecipientCid) -> Option<[AccountId; 3]>;
    fn verify_payout_signature(account: &AccountId, message: &[u8; 32], signature: &[u8]) -> bool;

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_recipient() -> (RecipientSubject, AccountId);

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_recipient() -> (RecipientSubject, AccountId);

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_payer() -> (RecipientCid, AccountId);
}

pub fn agreement_id<AccountId: Encode>(
    payer: &AccountId,
    authorization_id: AuthorizationId,
) -> [u8; 32] {
    sp_io::hashing::blake2_256(&(b"citizenpay/v1", payer, authorization_id).encode())
}

/// 同一 CID 的绑定钱包共用同一个成功付款幂等键。
pub fn cid_payment_id(cid: &RecipientCid, authorization_id: AuthorizationId) -> [u8; 32] {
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
    let id = match payer_cid {
        Some(cid) => {
            ensure!(actor.is_none() && who == payer, Error::<T>::Unauthorized);
            ensure!(
                T::AccountPolicy::person_cid(who).as_ref() == Some(cid),
                Error::<T>::Unauthorized
            );
            cid_payment_id(cid, authorization_id)
        }
        None => agreement_id(payer, authorization_id),
    };
    ensure!(
        !Agreements::<T>::contains_key(id) && !Payments::<T>::contains_key(id, 0),
        Error::<T>::DuplicateAuthorization
    );
    Ok(id)
}

impl<T: Config> Pallet<T> {
    /// 仅供已执行机构配置授权的 Runtime 内部入口调用。
    pub fn set_payout_policy(
        cid: RecipientCid,
        roles: BoundedVec<PayoutRoleOf<T>, T::MaxPayoutRoles>,
        threshold: u32,
    ) -> DispatchResult {
        let policy = PayoutPolicy { roles, threshold };
        let _ = policy_people::<T>(&cid, &policy)?;
        PayoutPolicies::<T>::insert(&cid, policy);
        Self::deposit_event(Event::<T>::PayoutPolicySet { cid });
        Ok(())
    }

    /// 所有签名者对同一个 SCALE 出款载荷签名。
    pub fn payout_message(payout: &PayoutOf<T>) -> [u8; 32] {
        use primitives::sign::{signing_message, OP_SIGN_CITIZENPAY_PAYOUT};
        signing_message(OP_SIGN_CITIZENPAY_PAYOUT, &payout.encode())
    }
}

fn policy_people<T: Config>(
    cid: &RecipientCid,
    policy: &PayoutPolicyOf<T>,
) -> Result<BTreeSet<RecipientCid>, Error<T>> {
    let mut roles = BTreeSet::new();
    let mut people = BTreeSet::new();
    let mut assignments = 0usize;
    for role in &policy.roles {
        ensure!(roles.insert(role), Error::<T>::InvalidPayoutPolicy);
        let members = T::AccountPolicy::payout_role_people(cid, role)
            .ok_or(Error::<T>::InvalidPayoutPolicy)?;
        assignments = assignments.saturating_add(members.len());
        ensure!(
            assignments <= T::MaxPayoutApprovals::get() as usize,
            Error::<T>::InvalidPayoutPolicy
        );
        people.extend(members);
    }

    let count = people.len() as u32;
    ensure!(
        policy.threshold >= count.div_ceil(2).max(2) && policy.threshold <= count,
        Error::<T>::InvalidPayoutPolicy
    );
    Ok(people)
}

pub(crate) fn authorize_payout<T: Config>(
    payout: &PayoutOf<T>,
    approvals: &PayoutApprovalsOf<T>,
) -> DispatchResult {
    ensure!(T::AccountPolicy::ready(), Error::<T>::Unavailable);
    ensure!(
        payout.genesis_hash == frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::zero()),
        Error::<T>::PayoutChainMismatch
    );
    ensure!(payout.amount > 0, Error::<T>::ZeroAmount);
    ensure!(payout.source_account_id != payout.recipient_account_id, Error::<T>::SelfPayment);
    ensure!(payout.valid_until_ms > T::Clock::now(), Error::<T>::AuthorizationExpired);
    ensure!(
        !Payouts::<T>::contains_key(&payout.source_account_id, payout.payout_id),
        Error::<T>::DuplicateAuthorization
    );
    match &payout.source {
        PayoutSource::Person(cid) => {
            ensure!(
                T::AccountPolicy::eligible_recipient(
                    &RecipientSubject::Person(cid.clone()),
                    &payout.source_account_id,
                ),
                Error::<T>::AccountMismatch
            );
            let wallets = T::AccountPolicy::person_wallets(cid).ok_or(Error::<T>::Unauthorized)?;
            ensure!(approvals.len() == 2, Error::<T>::Unauthorized);
            ensure!(
                approvals[0].account_id != approvals[1].account_id,
                Error::<T>::DuplicateApproval
            );
            ensure!(
                approvals.iter().all(|approval| wallets.contains(&approval.account_id)),
                Error::<T>::Unauthorized
            );
        }
        PayoutSource::Institution(cid) => {
            ensure!(
                T::AccountPolicy::eligible_recipient(
                    &RecipientSubject::Institution(cid.clone()),
                    &payout.source_account_id,
                ),
                Error::<T>::AccountMismatch
            );
            let policy = PayoutPolicies::<T>::get(cid).ok_or(Error::<T>::InvalidPayoutPolicy)?;
            let people = policy_people::<T>(cid, &policy)?;
            ensure!(approvals.len() >= policy.threshold as usize, Error::<T>::Unauthorized);
            let mut signed = BTreeSet::new();
            for approval in approvals {
                let person = T::AccountPolicy::person_cid(&approval.account_id)
                    .filter(|person| people.contains(person))
                    .ok_or(Error::<T>::Unauthorized)?;
                ensure!(signed.insert(person), Error::<T>::DuplicateApproval);
            }
        }
    }

    let message = Pallet::<T>::payout_message(payout);
    ensure!(
        approvals.iter().all(|approval| T::AccountPolicy::verify_payout_signature(
            &approval.account_id, &message, &approval.signature,
        )),
        Error::<T>::InvalidPayoutSignature
    );
    Ok(())
}
