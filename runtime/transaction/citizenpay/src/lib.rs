//! 第三方协议付款。签约首付、授权管理和自动续期共用同一资金规则。
#![cfg_attr(not(feature = "std"), no_std)]

mod authorization;
mod citizenapp;
mod schedule;
mod settlement;
mod types;
pub mod weights;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

pub use authorization::{agreement_id, AccountPolicy};
pub use citizenapp::{MembershipOrder, MembershipTerms};
pub use pallet::*;
pub use types::*;

#[frame_support::pallet]
pub mod pallet {
    use crate::{authorization, weights::WeightInfo, *};
    use frame_support::{
        pallet_prelude::*,
        traits::{Currency, Time},
        transactional,
    };
    use frame_system::pallet_prelude::*;
    use primitives::fee_policy::OnchainFeeCharger;

    #[pallet::config]
    pub trait Config: frame_system::Config<RuntimeEvent: From<Event<Self>>> {
        type Currency: Currency<Self::AccountId, Balance = u128>;
        type Clock: Time<Moment = u64>;
        type AccountPolicy: crate::AccountPolicy<Self::AccountId>;
        type FeeCharger: OnchainFeeCharger<Self::AccountId, u128>;
        type WeightInfo: WeightInfo;
        #[pallet::constant]
        type MaxWorkPerBlock: Get<u32>;
        type MaintenanceBudget: Get<Weight>;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::storage]
    pub type Agreements<T: Config> =
        StorageMap<_, Blake2_128Concat, AgreementId, Agreement<T::AccountId>>;

    #[pallet::storage]
    pub type AgreementsByPayer<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, T::AccountId, Identity, AgreementId, ()>;

    #[pallet::storage]
    pub type AgreementsByRecipient<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, T::AccountId, Identity, AgreementId, ()>;

    /// 首笔实际到账后保留固定地址归属，钱包换绑不改索引。
    #[pallet::storage]
    pub type PersonalRecipientsByAccount<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, RecipientCid>;

    #[pallet::storage]
    pub type AgreementsByRecipientSubject<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, RecipientSubject, Identity, AgreementId, ()>;

    #[pallet::storage]
    pub type PaymentsByRecipientSubject<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, RecipientSubject, Identity, (AgreementId, u64), ()>;

    #[pallet::storage]
    pub type Payments<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        AgreementId,
        Twox64Concat,
        u64,
        Payment<T::AccountId>,
    >;

    #[pallet::storage]
    pub type CidAgreements<T: Config> =
        StorageMap<_, Blake2_128Concat, AgreementId, CidAgreement<T::AccountId>>;

    #[pallet::storage]
    pub type ActiveCidAgreements<T: Config> =
        StorageMap<_, Blake2_128Concat, [u8; 32], AgreementId>;

    #[pallet::storage]
    pub type CidAuthorizationResults<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        PayerCid,
        Blake2_128Concat,
        AuthorizationId,
        CidReceipt<T::AccountId>,
    >;

    #[pallet::storage]
    pub type CidPayments<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        AgreementId,
        Twox64Concat,
        u64,
        CidReceipt<T::AccountId>,
    >;

    /// 大端时间使存储迭代按到期顺序读取，只在每块预算内取队首。
    #[pallet::storage]
    pub type Due<T: Config> =
        StorageDoubleMap<_, Identity, [u8; 8], Blake2_128Concat, AgreementId, ()>;

    /// 退避使用区块高度，独立于出块间隔和公历周期。
    #[pallet::storage]
    pub type Retries<T: Config> =
        StorageDoubleMap<_, Identity, [u8; 8], Blake2_128Concat, AgreementId, ()>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(crate) fn deposit_event)]
    pub enum Event<T: Config> {
        AgreementStarted {
            agreement_id: AgreementId,
        },
        PaymentUpdated {
            agreement_id: AgreementId,
            period: u64,
            status: PaymentStatus,
        },
        AgreementTerminated {
            agreement_id: AgreementId,
            reason: Termination,
        },
        CidAuthorizationRecorded {
            payer_cid: PayerCid,
            authorization_id: AuthorizationId,
            agreement_id: AgreementId,
            status: CidOutcome,
        },
        CidPaymentRecorded {
            agreement_id: AgreementId,
            period: u64,
            status: CidOutcome,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        Unavailable,
        SelfPayment,
        ZeroAmount,
        AuthorizationExpired,
        RecipientIneligible,
        Unauthorized,
        DuplicateAuthorization,
        InsufficientFunds,
        FeeFailed,
        TransferFailed,
        PayerRestricted,
        ScheduleExhausted,
        UnknownAgreement,
        AccountMismatch,
        QuoteNotYetValid,
        StaleTerms,
        ActiveAgreement,
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_initialize(block: BlockNumberFor<T>) -> Weight {
            Self::process_due(block)
        }
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::pay_once())]
        pub fn pay_once(
            origin: OriginFor<T>,
            payer_account_id: T::AccountId,
            recipient_account_id: T::AccountId,
            recipient_subject: RecipientSubject,
            amount: u128,
            authorization_id: AuthorizationId,
            valid_until_ms: u64,
            actor: Option<InstitutionActor>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let id = authorization::authorize::<T>(
                &who,
                &payer_account_id,
                &recipient_account_id,
                &recipient_subject,
                amount,
                authorization_id,
                valid_until_ms,
                T::Clock::now(),
                actor.as_ref(),
            )?;
            Self::settle(
                id,
                0,
                &payer_account_id,
                &recipient_account_id,
                &recipient_subject,
                amount,
                1,
            )
            .map_err(Self::payment_error)?;
            Ok(())
        }

        #[pallet::call_index(1)]
        #[pallet::weight(T::WeightInfo::start_recurring())]
        #[transactional]
        pub fn start_recurring(
            origin: OriginFor<T>,
            payer_account_id: T::AccountId,
            recipient_account_id: T::AccountId,
            recipient_subject: RecipientSubject,
            amount: u128,
            interval: Interval,
            authorization_id: AuthorizationId,
            valid_until_ms: u64,
            actor: Option<InstitutionActor>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let now = T::Clock::now();
            let id = authorization::authorize::<T>(
                &who,
                &payer_account_id,
                &recipient_account_id,
                &recipient_subject,
                amount,
                authorization_id,
                valid_until_ms,
                now,
                actor.as_ref(),
            )?;
            let next = crate::schedule::period_time(now, interval, 1)
                .ok_or(Error::<T>::ScheduleExhausted)?;
            Self::settle(
                id,
                0,
                &payer_account_id,
                &recipient_account_id,
                &recipient_subject,
                amount,
                1,
            )
            .map_err(Self::payment_error)?;
            AgreementsByPayer::<T>::insert(&payer_account_id, id, ());
            AgreementsByRecipient::<T>::insert(&recipient_account_id, id, ());
            AgreementsByRecipientSubject::<T>::insert(&recipient_subject, id, ());
            Agreements::<T>::insert(
                id,
                Agreement {
                    payer_account_id,
                    recipient_account_id,
                    amount,
                    interval,
                    anchor_ms: now,
                    next_period: 1,
                    next_attempt_ms: next,
                    next_attempt_block: None,
                    failures: 0,
                    termination: None,
                    recipient_subject,
                },
            );
            Due::<T>::insert(next.to_be_bytes(), id, ());
            Self::deposit_event(Event::AgreementStarted { agreement_id: id });
            Ok(())
        }

        #[pallet::call_index(2)]
        #[pallet::weight(T::WeightInfo::terminate())]
        pub fn terminate(
            origin: OriginFor<T>,
            agreement_id: AgreementId,
            payer_account_id: T::AccountId,
            recipient_account_id: T::AccountId,
            party: Party,
            actor: Option<InstitutionActor>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let agreement =
                Agreements::<T>::get(agreement_id).ok_or(Error::<T>::UnknownAgreement)?;
            ensure!(
                agreement.payer_account_id == payer_account_id
                    && agreement.recipient_account_id == recipient_account_id,
                Error::<T>::AccountMismatch
            );
            ensure!(
                party != Party::Recipient
                    || matches!(
                        agreement.recipient_subject,
                        RecipientSubject::Institution(_)
                    ),
                Error::<T>::Unauthorized
            );
            let account = match party {
                Party::Payer => &payer_account_id,
                Party::Recipient => &recipient_account_id,
            };
            ensure!(
                T::AccountPolicy::can_manage(&who, account, actor.as_ref()),
                Error::<T>::Unauthorized
            );
            if agreement.termination.is_some() {
                return Ok(());
            }
            if let Some(retry) = agreement.next_attempt_block {
                Retries::<T>::remove(retry.to_be_bytes(), agreement_id);
                Self::write_payment(
                    agreement_id,
                    agreement.next_period,
                    &payer_account_id,
                    &recipient_account_id,
                    &agreement.recipient_subject,
                    agreement.amount,
                    PaymentStatus::Cancelled,
                    agreement.failures,
                );
            } else {
                Due::<T>::remove(agreement.next_attempt_ms.to_be_bytes(), agreement_id);
            }
            Self::finish(agreement_id, agreement, Termination::ByParty(party));
            Ok(())
        }

        #[pallet::call_index(3)]
        #[pallet::weight(T::WeightInfo::cid_start())]
        #[transactional]
        pub fn citizen_app_subscribe(
            origin: OriginFor<T>,
            order: MembershipOrder<T::AccountId>,
        ) -> DispatchResult {
            Self::subscribe_for_citizen_app(&ensure_signed(origin)?, order)
        }

        #[pallet::call_index(4)]
        #[pallet::weight(T::WeightInfo::cid_change())]
        #[transactional]
        pub fn citizen_app_change_subscription(
            origin: OriginFor<T>,
            order: MembershipOrder<T::AccountId>,
            previous: MembershipTerms,
            next_due: u64,
        ) -> DispatchResult {
            Self::change_for_citizen_app(&ensure_signed(origin)?, order, previous, next_due)
        }

        #[pallet::call_index(5)]
        #[pallet::weight(T::WeightInfo::cid_cancel())]
        #[transactional]
        pub fn citizen_app_cancel_subscription(
            origin: OriginFor<T>,
            order: MembershipOrder<T::AccountId>,
            previous: MembershipTerms,
        ) -> DispatchResult {
            Self::cancel_for_citizen_app(&ensure_signed(origin)?, order, previous)
        }
    }

    impl<T: Config> Pallet<T> {
        fn payment_error(reason: Failure) -> Error<T> {
            match reason {
                Failure::Unavailable => Error::<T>::Unavailable,
                Failure::RecipientIneligible => Error::<T>::RecipientIneligible,
                Failure::PayerRestricted => Error::<T>::PayerRestricted,
                Failure::InsufficientFunds => Error::<T>::InsufficientFunds,
                Failure::FeeFailed => Error::<T>::FeeFailed,
                Failure::TransferFailed => Error::<T>::TransferFailed,
                Failure::ScheduleExhausted => Error::<T>::ScheduleExhausted,
            }
        }
    }
}
