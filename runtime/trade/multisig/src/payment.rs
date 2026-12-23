//! 机构多签付款的资金校验及结算。 / Funding checks and settlement for institution multisignature payments.

use alloc::vec::Vec;
use core::marker::PhantomData;
use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
use entitybase::{
    InstitutionMultisigQuery, ProtectedSourceChecker,
    payment::{InstitutionPayment, InstitutionPaymentKind, InstitutionPaymentPolicy, PaymentCid},
};
use frame_support::{
    ensure,
    traits::{ConstU32, ExistenceRequirement, ReservableCurrency},
};
use genesis::{
    cid::country::country_cb::{COUNTRY_CB, SAFETY_FUND_ACCOUNT},
    core_const::{OnchainFeeCharger, calculate_transfer_fee},
};
use sp_runtime::{AccountId32, DispatchError, DispatchResult};
use voteengine::CitizenIdentityReader;

type CidLimit = ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>;

pub struct PaymentSettlement<T, C, Directory, Asset, Protected, Fee>(
    PhantomData<(T, C, Directory, Asset, Protected, Fee)>,
);

impl<T, C, Directory, Asset, Protected, Fee>
    PaymentSettlement<T, C, Directory, Asset, Protected, Fee>
where
    T: publicentity::Config<MaxCidNumberLength = CidLimit>
        + privateentity::Config<MaxCidNumberLength = CidLimit>,
{
    fn public(institution: &PaymentCid) -> Result<bool, DispatchError> {
        match (
            publicentity::Institutions::<T>::contains_key(institution),
            privateentity::Institutions::<T>::contains_key(institution),
        ) {
            (true, false) => Ok(true),
            (false, true) => Ok(false),
            _ => Err(DispatchError::Other(
                "payment institution is unknown or ambiguous",
            )),
        }
    }

    fn native_fee(payment: &InstitutionPayment<AccountId32>) -> u128 {
        calculate_transfer_fee(payment.amount, !payment.remark.is_empty())
    }
}

impl<T, C, Directory, Asset, Protected, Fee> InstitutionPaymentPolicy<AccountId32>
    for PaymentSettlement<T, C, Directory, Asset, Protected, Fee>
where
    T: frame_system::Config<AccountId = AccountId32>
        + publicentity::Config<MaxCidNumberLength = CidLimit, Currency = C>
        + privateentity::Config<MaxCidNumberLength = CidLimit, Currency = C>,
    C: ReservableCurrency<AccountId32, Balance = u128>,
    Directory: InstitutionMultisigQuery<AccountId32>,
    Asset: InstitutionAsset<AccountId32>,
    Protected: ProtectedSourceChecker<AccountId32>,
    Fee: OnchainFeeCharger<AccountId32, u128>,
{
    fn person(who: &AccountId32) -> Option<PaymentCid> {
        <T as voteengine::Config>::CitizenIdentityReader::person_cid(who)
    }

    fn roster(institution: &PaymentCid) -> Vec<(PaymentCid, [u8; 32])> {
        match Self::public(institution) {
            Ok(true) => publicentity::Pallet::<T>::account_administrator_roster(institution),
            Ok(false) => privateentity::Pallet::<T>::account_administrator_roster(institution),
            Err(_) => Vec::new(),
        }
    }

    fn source_revision(payment: &InstitutionPayment<AccountId32>) -> Option<[u8; 32]> {
        Directory::registration_version(&payment.institution, &payment.source)
    }

    fn check(payment: &InstitutionPayment<AccountId32>) -> DispatchResult {
        Self::public(&payment.institution)?;
        ensure!(
            payment.amount > 0 && payment.source != payment.recipient,
            DispatchError::Other("invalid institution payment")
        );
        ensure!(
            Self::source_revision(payment).is_some(),
            DispatchError::Other("invalid institution account registration")
        );
        if matches!(
            payment.kind,
            InstitutionPaymentKind::SweepNamedAccount { .. }
        ) {
            ensure!(
                payment.remark.is_empty()
                    && Directory::is_named_account(&payment.institution, &payment.source)
                    && C::reserved_balance(&payment.source) == 0,
                DispatchError::Other("invalid named account sweep")
            );
        }

        let action = if payment.kind == InstitutionPaymentKind::SafetyFund {
            ensure!(
                payment.institution.as_slice() == COUNTRY_CB[0].cid_number.as_bytes()
                    && payment.source == AccountId32::new(SAFETY_FUND_ACCOUNT),
                DispatchError::Other("invalid reserve safety fund source")
            );
            InstitutionAssetAction::NrcSafetyFundTransfer
        } else {
            InstitutionAssetAction::MultisigTransferExecute
        };
        ensure!(
            !Protected::is_protected(&payment.recipient)
                && match payment.kind {
                    InstitutionPaymentKind::OffbankWithdrawal { registration_id } => payment
                        .amount
                        .checked_add(Self::native_fee(payment))
                        .is_some_and(|debit| Asset::offbank_withdrawal(
                            &payment.institution,
                            &payment.source,
                            registration_id,
                            debit
                        )),
                    _ => Asset::can_spend(&payment.source, action),
                },
            DispatchError::Other("institution payment account is restricted")
        );
        ensure!(
            payment.amount >= C::minimum_balance(),
            DispatchError::Other("payment is below the existential deposit")
        );
        let free = C::free_balance(&payment.source);
        if let InstitutionPaymentKind::SweepNamedAccount { gross } = payment.kind {
            ensure!(
                free == gross
                    && gross.checked_sub(calculate_transfer_fee(gross, false))
                        == Some(payment.amount),
                DispatchError::Other("account balance changed")
            );
        } else {
            let required = payment
                .amount
                .checked_add(Self::native_fee(payment))
                .and_then(|total| total.checked_add(C::minimum_balance()));
            ensure!(
                required.is_some_and(|required| free >= required),
                DispatchError::Other("insufficient institution payment balance")
            );
        }
        Ok(())
    }

    fn execute(
        _id: u128,
        payment: &InstitutionPayment<AccountId32>,
    ) -> Result<(AccountId32, u128), DispatchError> {
        Self::check(payment)?;
        frame_support::storage::with_storage_layer(|| {
            let sweep = matches!(
                payment.kind,
                InstitutionPaymentKind::SweepNamedAccount { .. }
            );
            let taxable = match payment.kind {
                InstitutionPaymentKind::SweepNamedAccount { gross } => gross,
                _ => payment.amount,
            };
            let fee = Fee::charge(&payment.source, taxable, !payment.remark.is_empty())?;
            C::transfer(
                &payment.source,
                &payment.recipient,
                payment.amount,
                if sweep {
                    ExistenceRequirement::AllowDeath
                } else {
                    ExistenceRequirement::KeepAlive
                },
            )?;
            ensure!(
                !sweep || C::free_balance(&payment.source) == 0,
                DispatchError::Other("account balance changed")
            );
            // 最后一签后复核实扣费和剩余资金，任何不符回滚本笔付款。
            if let InstitutionPaymentKind::OffbankWithdrawal { registration_id } = payment.kind {
                ensure!(
                    fee == Self::native_fee(payment)
                        && Asset::offbank_withdrawal(
                            &payment.institution,
                            &payment.source,
                            registration_id,
                            0
                        ),
                    DispatchError::Other("clearing withdrawal exceeds available capital")
                );
            }
            Ok((payment.source.clone(), fee))
        })
    }
}
