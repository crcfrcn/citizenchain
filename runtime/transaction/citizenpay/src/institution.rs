//! 机构公民付出款的逐笔签署入口和结算。
use entitybase::payment::{InstitutionPayment, InstitutionPaymentKind, InstitutionPayments};
use frame_support::{ensure, traits::Time};
use sp_runtime::{DispatchError, DispatchResult};

use crate::{
    AccountPolicy, Config, Error, Event, OrgPayoutActor, OrgPayoutOf, OrgPayoutReceipt, OrgPayouts,
    Pallet, RecipientSubject,
};

fn validate<T: Config>(cid: crate::RecipientCid, payout: &OrgPayoutOf<T>) -> DispatchResult {
    ensure!(T::AccountPolicy::ready(), Error::<T>::Unavailable);
    ensure!(payout.amount > 0, Error::<T>::ZeroAmount);
    ensure!(
        payout.source_account_id != payout.recipient_account_id,
        Error::<T>::SelfPayment
    );
    ensure!(
        T::Clock::now() < payout.valid_until_ms,
        Error::<T>::AuthorizationExpired
    );
    ensure!(
        T::AccountPolicy::eligible_recipient(
            &RecipientSubject::Institution(cid),
            &payout.source_account_id
        ),
        Error::<T>::AccountMismatch
    );
    ensure!(
        primitives::fee_policy::calculate_onchain_fee(payout.amount) <= payout.max_fee,
        Error::<T>::PayoutFeeLimit
    );
    Ok(())
}

pub(crate) fn propose<T: Config>(
    who: T::AccountId,
    actor: OrgPayoutActor,
    payout: OrgPayoutOf<T>,
) -> DispatchResult {
    ensure!(
        actor.role.as_slice() == primitives::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR,
        Error::<T>::Unauthorized
    );
    validate::<T>(actor.cid.clone(), &payout)?;
    let payment = InstitutionPayment {
        kind: InstitutionPaymentKind::CitizenPay {
            max_fee: payout.max_fee,
            valid_until_ms: payout.valid_until_ms,
        },
        institution: actor
            .cid
            .try_into()
            .map_err(|_| Error::<T>::AccountMismatch)?,
        source: payout.source_account_id,
        recipient: payout.recipient_account_id,
        amount: payout.amount,
        remark: Default::default(),
    };
    let proposal_id = T::InstitutionPayments::start(who, payment)?;
    Pallet::<T>::deposit_event(Event::OrgPayoutProposed { proposal_id });
    Ok(())
}

fn unpack<T: Config>(
    payment: &InstitutionPayment<T::AccountId>,
) -> Result<OrgPayoutOf<T>, DispatchError> {
    let InstitutionPaymentKind::CitizenPay {
        max_fee,
        valid_until_ms,
    } = payment.kind
    else {
        return Err(Error::<T>::AccountMismatch.into());
    };
    ensure!(payment.remark.is_empty(), Error::<T>::AccountMismatch);
    Ok(OrgPayoutOf::<T> {
        source_account_id: payment.source.clone(),
        recipient_account_id: payment.recipient.clone(),
        amount: payment.amount,
        max_fee,
        valid_until_ms,
    })
}

pub fn check_org_payment<T: Config>(payment: &InstitutionPayment<T::AccountId>) -> DispatchResult {
    let cid = crate::RecipientCid::try_from(payment.institution.to_vec())
        .map_err(|_| Error::<T>::AccountMismatch)?;
    validate::<T>(cid, &unpack::<T>(payment)?)
}

pub fn settle_org_payment<T: Config>(
    id: u128,
    payment: &InstitutionPayment<T::AccountId>,
) -> Result<u128, DispatchError> {
    check_org_payment::<T>(payment)?;
    let payout = unpack::<T>(payment)?;
    let receipt = Pallet::<T>::settle_payout(
        &payout.source_account_id,
        payout.recipient_account_id,
        payout.amount,
        payout.max_fee,
    )?;
    let fee = receipt.fee;
    let receipt = OrgPayoutReceipt {
        source_account_id: payout.source_account_id,
        payout: receipt,
    };
    OrgPayouts::<T>::insert(id, &receipt);
    Pallet::<T>::deposit_event(Event::OrgPayoutExecuted {
        proposal_id: id,
        receipt,
    });
    Ok(fee)
}
