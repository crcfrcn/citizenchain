//! 公民 App 平台会员的公民付适配：冻结报价、首订、换档和取消。

use crate::{
    authorization, schedule::period_time, AccountPolicy, ActiveCidAgreements, AgreementId,
    AuthorizationId, CidAgreement, CidAgreements, CidOutcome, CidPayments, Config, Due, Error,
    Event, Interval, Pallet, Party, PayerCid, RecipientCid, RecipientSubject, Termination,
};
use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{dispatch::DispatchResult, ensure, traits::Time};
use frame_system::pallet_prelude::BlockNumberFor;
use scale_info::TypeInfo;
use sp_runtime::traits::Zero;

const NAMESPACE: &[u8] = b"citizenapp/membership/v1";

/// 金额使用本链最小单位。报价摘要绑定服务端保留的原始报价。
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct MembershipOrder<AccountId> {
    pub payer_cid: PayerCid,
    pub recipient_cid: RecipientCid,
    pub recipient_account_id: AccountId,
    pub amount: u128,
    pub renewal_amount: u128,
    pub authorization_id: AuthorizationId,
    pub quote_digest: [u8; 32],
    pub quoted_at: u64,
    pub expires_at: u64,
}

/// 换档和取消锁定报价所见的合约状态。
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct MembershipTerms {
    pub agreement_id: AgreementId,
    pub terms_revision: u64,
    pub next_period: u64,
    pub next_due: u64,
}

impl<T: Config> Pallet<T> {
    pub(crate) fn subscribe_for_citizen_app(
        signer: &T::AccountId,
        order: MembershipOrder<T::AccountId>,
    ) -> DispatchResult {
        let now = T::Clock::now();
        let payer = Self::authorize_membership(signer, &order, now)?;
        ensure!(order.amount > 0, Error::<T>::ZeroAmount);
        let active_key = Self::membership_key(&order);
        ensure!(
            !ActiveCidAgreements::<T>::contains_key(active_key),
            Error::<T>::ActiveAgreement
        );
        let genesis = frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::zero());
        let id =
            sp_io::hashing::blake2_256(&(genesis, active_key, order.authorization_id).encode());
        let next_due =
            period_time(now, Interval::Monthly, 1).ok_or(Error::<T>::ScheduleExhausted)?;
        let agreement = CidAgreement {
            payer_cid: order.payer_cid.clone(),
            recipient_cid: order.recipient_cid.clone(),
            recipient_account_id: order.recipient_account_id.clone(),
            renewal_amount: order.renewal_amount,
            interval: Interval::Monthly,
            terms_revision: 1,
            next_period: 1,
            next_due,
            anchor_ms: now,
            anchor_period: 0,
            next_retry_block: None,
            failures: 0,
            termination: None,
            active_key,
        };
        let receipt = match Self::settle_cid(&payer, &agreement, order.amount) {
            Ok(fee) => {
                CidAgreements::<T>::insert(id, &agreement);
                ActiveCidAgreements::<T>::insert(active_key, id);
                Due::<T>::insert(next_due.to_be_bytes(), id, ());
                Self::deposit_event(Event::AgreementStarted { agreement_id: id });
                let receipt = Self::cid_receipt(
                    id,
                    &agreement,
                    Some(0),
                    CidOutcome::Paid,
                    order.amount,
                    fee,
                    Some(payer),
                    1,
                    now,
                );
                Self::record_cid_payment(id, 0, &receipt);
                receipt
            }
            Err(reason) => Self::cid_receipt(
                id,
                &agreement,
                None,
                CidOutcome::Failed { reason },
                order.amount,
                0,
                None,
                1,
                now,
            ),
        };
        Self::record_cid_authorization(order.authorization_id, order.quote_digest, receipt);
        Ok(())
    }

    pub(crate) fn change_for_citizen_app(
        signer: &T::AccountId,
        order: MembershipOrder<T::AccountId>,
        previous: MembershipTerms,
        next_due: u64,
    ) -> DispatchResult {
        let now = T::Clock::now();
        let payer = Self::authorize_membership(signer, &order, now)?;
        let id = previous.agreement_id;
        let mut agreement = Self::membership_agreement(&order, &previous)?;
        ensure!(
            now < agreement.next_due && agreement.next_retry_block.is_none(),
            Error::<T>::StaleTerms
        );
        ensure!(now < next_due, Error::<T>::StaleTerms);
        let revision = agreement
            .terms_revision
            .checked_add(1)
            .ok_or(Error::<T>::ScheduleExhausted)?;
        let payment = if order.amount == 0 {
            None
        } else {
            match Self::settle_cid(&payer, &agreement, order.amount) {
                Ok(fee) => Some((payer, fee)),
                Err(reason) => {
                    let receipt = Self::cid_receipt(
                        id,
                        &agreement,
                        None,
                        CidOutcome::Failed { reason },
                        order.amount,
                        0,
                        None,
                        1,
                        now,
                    );
                    Self::record_cid_authorization(
                        order.authorization_id,
                        order.quote_digest,
                        receipt,
                    );
                    return Ok(());
                }
            }
        };
        Due::<T>::remove(agreement.next_due.to_be_bytes(), id);
        agreement.terms_revision = revision;
        agreement.renewal_amount = order.renewal_amount;
        agreement.next_due = next_due;
        agreement.anchor_ms = next_due;
        agreement.anchor_period = agreement.next_period;
        Due::<T>::insert(next_due.to_be_bytes(), id, ());
        CidAgreements::<T>::insert(id, &agreement);
        let (status, charged, fee, attempts) = match payment {
            Some((wallet, fee)) => (CidOutcome::Paid, Some(wallet), fee, 1),
            None => (CidOutcome::Applied, None, 0, 0),
        };
        let receipt = Self::cid_receipt(
            id,
            &agreement,
            None,
            status,
            order.amount,
            fee,
            charged,
            attempts,
            now,
        );
        Self::record_cid_authorization(order.authorization_id, order.quote_digest, receipt);
        Ok(())
    }

    pub(crate) fn cancel_for_citizen_app(
        signer: &T::AccountId,
        order: MembershipOrder<T::AccountId>,
        previous: MembershipTerms,
    ) -> DispatchResult {
        let now = T::Clock::now();
        Self::authorize_membership(signer, &order, now)?;
        let id = previous.agreement_id;
        let mut agreement = Self::membership_agreement(&order, &previous)?;
        ensure!(
            order.amount == 0 && order.renewal_amount == agreement.renewal_amount,
            Error::<T>::StaleTerms
        );
        agreement.terms_revision = agreement
            .terms_revision
            .checked_add(1)
            .ok_or(Error::<T>::ScheduleExhausted)?;
        Self::finish_cid(id, &mut agreement, Termination::ByParty(Party::Payer));
        if CidPayments::<T>::contains_key(id, agreement.next_period) {
            let receipt = Self::cid_receipt(
                id,
                &agreement,
                Some(agreement.next_period),
                CidOutcome::Cancelled,
                0,
                0,
                None,
                agreement.failures,
                now,
            );
            Self::record_cid_payment(id, agreement.next_period, &receipt);
        }
        let receipt = Self::cid_receipt(
            id,
            &agreement,
            None,
            CidOutcome::Cancelled,
            0,
            0,
            None,
            0,
            now,
        );
        Self::record_cid_authorization(order.authorization_id, order.quote_digest, receipt);
        Ok(())
    }

    fn authorize_membership(
        signer: &T::AccountId,
        order: &MembershipOrder<T::AccountId>,
        now: u64,
    ) -> Result<T::AccountId, sp_runtime::DispatchError> {
        let main = authorization::authorize_cid::<T>(
            signer,
            &order.payer_cid,
            order.authorization_id,
            order.quoted_at,
            order.expires_at,
            now,
        )?;
        ensure!(order.renewal_amount > 0, Error::<T>::ZeroAmount);
        ensure!(main != order.recipient_account_id, Error::<T>::SelfPayment);
        ensure!(
            T::AccountPolicy::eligible_recipient(
                &RecipientSubject::Institution(order.recipient_cid.clone()),
                &order.recipient_account_id,
            ),
            Error::<T>::RecipientIneligible
        );
        Ok(main)
    }

    fn membership_key(order: &MembershipOrder<T::AccountId>) -> [u8; 32] {
        sp_io::hashing::blake2_256(&(NAMESPACE, &order.payer_cid, &order.recipient_cid).encode())
    }

    fn membership_agreement(
        order: &MembershipOrder<T::AccountId>,
        previous: &MembershipTerms,
    ) -> Result<CidAgreement<T::AccountId>, sp_runtime::DispatchError> {
        let agreement =
            CidAgreements::<T>::get(previous.agreement_id).ok_or(Error::<T>::UnknownAgreement)?;
        ensure!(
            agreement.active_key == Self::membership_key(order)
                && agreement.recipient_account_id == order.recipient_account_id,
            Error::<T>::AccountMismatch
        );
        ensure!(
            agreement.termination.is_none()
                && agreement.terms_revision == previous.terms_revision
                && agreement.next_period == previous.next_period
                && agreement.next_due == previous.next_due,
            Error::<T>::StaleTerms
        );
        Ok(agreement)
    }
}
