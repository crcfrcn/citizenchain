//! 个人公民付使用当前绑定钱包的两份批准，保留签名域和原回执键。

use crate::{
    AccountPolicy, Config, Error, Event, Pallet, PayoutApprovalsOf, PayoutOf, PayoutSource,
    Payouts, RecipientSubject,
};
use codec::Encode;
use frame_support::{ensure, storage::with_storage_layer, traits::Time};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::{traits::Zero, DispatchResult};

impl<T: Config> Pallet<T> {
    /// 所有签名者对同一个 SCALE 出款载荷签名。
    pub fn payout_message(payout: &PayoutOf<T>) -> [u8; 32] {
        use primitives::sign::{signing_message, OP_SIGN_CITIZENPAY_PAYOUT};
        signing_message(OP_SIGN_CITIZENPAY_PAYOUT, &payout.encode())
    }
}

pub(crate) fn authorize<T: Config>(
    payout: &PayoutOf<T>,
    approvals: &PayoutApprovalsOf<T>,
) -> DispatchResult {
    ensure!(T::AccountPolicy::ready(), Error::<T>::Unavailable);
    ensure!(
        payout.genesis_hash == frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::zero()),
        Error::<T>::PayoutChainMismatch
    );
    ensure!(payout.amount > 0, Error::<T>::ZeroAmount);
    ensure!(
        payout.source_account_id != payout.recipient_account_id,
        Error::<T>::SelfPayment
    );
    ensure!(
        payout.valid_until_ms > T::Clock::now(),
        Error::<T>::AuthorizationExpired
    );
    ensure!(
        !Payouts::<T>::contains_key(&payout.source_account_id, payout.payout_id),
        Error::<T>::DuplicateAuthorization
    );
    let PayoutSource::Person(cid) = &payout.source;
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
        approvals
            .iter()
            .all(|approval| wallets.contains(&approval.account_id)),
        Error::<T>::Unauthorized
    );
    let message = Pallet::<T>::payout_message(payout);
    ensure!(
        approvals
            .iter()
            .all(|approval| T::AccountPolicy::verify_payout_signature(
                &approval.account_id,
                &message,
                &approval.signature,
            )),
        Error::<T>::InvalidPayoutSignature
    );
    Ok(())
}

pub(crate) fn settle<T: Config>(payout: PayoutOf<T>) -> DispatchResult {
    with_storage_layer(|| {
        let receipt = Pallet::<T>::settle_payout(
            &payout.source_account_id,
            payout.recipient_account_id,
            payout.amount,
            payout.max_fee,
        )?;
        Payouts::<T>::insert(&payout.source_account_id, payout.payout_id, &receipt);
        Pallet::<T>::deposit_event(Event::<T>::PayoutExecuted {
            source_account_id: payout.source_account_id,
            payout_id: payout.payout_id,
            receipt,
        });
        Ok(())
    })
}
