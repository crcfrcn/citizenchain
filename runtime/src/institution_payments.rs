//! Runtime 机构资金用途、归属和跨模块结算。 / Ownership and settlement rules for institution payments.

use alloc::vec::Vec;
use entitybase::{
    payment::{InstitutionPayment, InstitutionPaymentKind, InstitutionPaymentPolicy, PaymentCid},
    InstitutionMultisigQuery, ProtectedSourceChecker,
};
use frame_support::{
    ensure,
    traits::{Currency, ExistenceRequirement},
};
use primitives::{
    cid::country::country_cb::{COUNTRY_CB, SAFETY_FUND_ACCOUNT},
    fee_policy::{calculate_transfer_fee, OnchainFeeCharger},
    institution_asset::{InstitutionAsset, InstitutionAssetAction},
};
use sp_runtime::{DispatchError, DispatchResult};

use crate::{
    configs::{RuntimeInstitutionAsset, RuntimeInstitutionQuery, RuntimeProtectedSourceChecker},
    AccountId, Balances, Runtime,
};

pub struct RuntimeInstitutionPayments;

pub(crate) type ExecutionFee = onchain::OnchainExecutionFeeCharger<
    Runtime,
    Balances,
    crate::configs::OnchainExecutionFeeDistributor,
>;

impl RuntimeInstitutionPayments {
    fn public(institution: &PaymentCid) -> Result<bool, DispatchError> {
        match (
            publicentity::Institutions::<Runtime>::contains_key(institution),
            privateentity::Institutions::<Runtime>::contains_key(institution),
        ) {
            (true, false) => Ok(true),
            (false, true) => Ok(false),
            _ => Err(DispatchError::Other(
                "payment institution is unknown or ambiguous",
            )),
        }
    }

    fn native_fee(payment: &InstitutionPayment<AccountId>) -> u128 {
        calculate_transfer_fee(payment.amount, !payment.remark.is_empty())
    }
}

impl InstitutionPaymentPolicy<AccountId> for RuntimeInstitutionPayments {
    fn person(who: &AccountId) -> Option<PaymentCid> {
        identity::Pallet::<Runtime>::person_cid(who)
    }

    fn roster(institution: &PaymentCid) -> Vec<(PaymentCid, [u8; 32])> {
        match Self::public(institution) {
            Ok(true) => publicentity::Pallet::<Runtime>::account_administrator_roster(institution),
            Ok(false) => {
                privateentity::Pallet::<Runtime>::account_administrator_roster(institution)
            }
            Err(_) => Vec::new(),
        }
    }

    fn check(payment: &InstitutionPayment<AccountId>) -> DispatchResult {
        let public = Self::public(&payment.institution)?;
        ensure!(
            payment.amount > 0 && payment.source != payment.recipient,
            DispatchError::Other("invalid institution payment")
        );
        ensure!(
            RuntimeInstitutionQuery::account_belongs_to(&payment.institution, &payment.source)
                && RuntimeInstitutionQuery::lookup_cid(&payment.source).as_deref()
                    == Some(payment.institution.as_slice()),
            DispatchError::Other("payment source belongs to another institution")
        );
        match payment.kind {
            InstitutionPaymentKind::CitizenPay { .. } => {
                return citizenpay::check_org_payment::<Runtime>(payment)
            }
            InstitutionPaymentKind::CloseAccount => {
                ensure!(
                    payment.remark.is_empty(),
                    DispatchError::Other("remarks are not supported for closing accounts")
                );
                return if public {
                    publicentity::close::check_signed_close::<Runtime>(
                        &payment.institution,
                        &payment.source,
                        &payment.recipient,
                        payment.amount,
                    )
                } else {
                    privateentity::close::check_signed_close::<Runtime>(
                        &payment.institution,
                        &payment.source,
                        &payment.recipient,
                        payment.amount,
                    )
                };
            }
            _ => {}
        }

        let action = if payment.kind == InstitutionPaymentKind::SafetyFund {
            ensure!(
                payment.institution.as_slice() == COUNTRY_CB[0].cid_number.as_bytes()
                    && payment.source == AccountId::new(SAFETY_FUND_ACCOUNT),
                DispatchError::Other("invalid reserve safety fund source")
            );
            InstitutionAssetAction::NrcSafetyFundTransfer
        } else {
            InstitutionAssetAction::MultisigTransferExecute
        };
        ensure!(
            RuntimeInstitutionAsset::can_spend(&payment.source, action)
                && !RuntimeProtectedSourceChecker::is_protected(&payment.recipient),
            DispatchError::Other("institution payment account is restricted")
        );
        ensure!(
            payment.amount >= Balances::minimum_balance(),
            DispatchError::Other("payment is below the existential deposit")
        );
        let required = payment
            .amount
            .checked_add(Self::native_fee(payment))
            .and_then(|amount| amount.checked_add(Balances::minimum_balance()))
            .ok_or(DispatchError::Other("institution payment amount overflow"))?;
        ensure!(
            Balances::free_balance(&payment.source) >= required,
            DispatchError::Other("insufficient institution payment balance")
        );
        Ok(())
    }

    fn execute(
        id: u128,
        payment: &InstitutionPayment<AccountId>,
    ) -> Result<(AccountId, u128), DispatchError> {
        Self::check(payment)?;
        match payment.kind {
            InstitutionPaymentKind::CitizenPay { .. } => {
                citizenpay::settle_org_payment::<Runtime>(id, payment)
                    .map(|fee| (payment.source.clone(), fee))
            }
            InstitutionPaymentKind::CloseAccount => {
                if Self::public(&payment.institution)? {
                    publicentity::close::settle_signed_close::<Runtime>(
                        id,
                        &payment.institution,
                        &payment.source,
                        &payment.recipient,
                        payment.amount,
                    )
                } else {
                    privateentity::close::settle_signed_close::<Runtime>(
                        id,
                        &payment.institution,
                        &payment.source,
                        &payment.recipient,
                        payment.amount,
                    )
                }
            }
            InstitutionPaymentKind::Native | InstitutionPaymentKind::SafetyFund => {
                frame_support::storage::with_storage_layer(|| {
                    let fee = ExecutionFee::charge(
                        &payment.source,
                        payment.amount,
                        !payment.remark.is_empty(),
                    )?;
                    <Balances as Currency<AccountId>>::transfer(
                        &payment.source,
                        &payment.recipient,
                        payment.amount,
                        ExistenceRequirement::KeepAlive,
                    )?;
                    Ok((payment.source.clone(), fee))
                })
            }
        }
    }
}

#[cfg(feature = "runtime-benchmarks")]
impl multisig::BenchmarkSetup<AccountId> for RuntimeInstitutionPayments {
    fn payment() -> (Vec<AccountId>, InstitutionPayment<AccountId>) {
        let nrc = &COUNTRY_CB[0];
        let institution = PaymentCid::try_from(nrc.cid_number.as_bytes().to_vec()).unwrap();
        if !publicentity::Institutions::<Runtime>::contains_key(&institution) {
            ::genesis::institution::build::<Runtime>();
        }
        let mut wallets = (0..1989)
            .map(|index| frame_benchmarking::account("payment-admin", index, 0))
            .collect::<Vec<_>>();
        wallets[0] = AccountId::new(mldsa::account_id(&mldsa::public_key(&[0x4a; 32])));
        drop(Balances::make_free_balance_be(&wallets[0], 10_000));
        crate::configs::seed_benchmark_identities(&wallets);
        let role: publicentity::RoleCodeOf = primitives::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR
            .to_vec()
            .try_into()
            .unwrap();
        publicentity::InstitutionRoles::<Runtime>::insert(
            &institution,
            &role,
            entitybase::InstitutionRole {
                cid_number: institution.clone(),
                role_code: role.clone(),
                role_name: primitives::roles::ACCOUNT_ADMINISTRATOR
                    .role_name
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .unwrap(),
                term_required: false,
                role_status: entitybase::InstitutionRoleStatus::Active,
                seats: 1989,
            },
        );
        publicentity::Pallet::<Runtime>::benchmark_seed_role_assignments(
            &institution,
            &role,
            wallets.clone(),
        )
        .unwrap();
        let source = AccountId::new(nrc.main_account);
        drop(Balances::make_free_balance_be(&source, 10_000_000));
        (
            wallets,
            InstitutionPayment {
                kind: InstitutionPaymentKind::Native,
                institution,
                source,
                recipient: AccountId::new([0xc8; 32]),
                amount: 10_000,
                remark: Default::default(),
            },
        )
    }
}
