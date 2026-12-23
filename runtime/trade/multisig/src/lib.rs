//! 机构资金逐笔签署。 / On-chain signatures for institution payments.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

use codec::{Decode, Encode, MaxEncodedLen};
use entitybase::payment::{InstitutionPayment, InstitutionPaymentPolicy, PaymentCid as CidNumber};
use frame_support::{BoundedVec, ensure, pallet_prelude::*, traits::Currency};
use frame_system::pallet_prelude::*;
use scale_info::TypeInfo;
use sp_runtime::traits::{BlakeTwo256, Hash, SaturatedConversion, Saturating};

pub use pallet::*;
pub const MODULE_TAG: &[u8] = b"multisig";
const FIRST_PAYMENT_ID: u128 = 1 << 127;
const DEFAULT_LIFETIME: u32 = 1_200;
const MAX_SIGNERS: u32 = 1_989;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod payment;

#[cfg(feature = "runtime-benchmarks")]
pub trait BenchmarkSetup<AccountId> {
    fn payment() -> (alloc::vec::Vec<AccountId>, InstitutionPayment<AccountId>);
}

type BalanceOf<T> =
    <<T as pallet::Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct PaymentRequest<AccountId, BlockNumber> {
    pub payment: InstitutionPayment<AccountId>,
    pub roster_hash: [u8; 32],
    pub source_revision: [u8; 32],
    pub required: u32,
    pub expires_at: BlockNumber,
    pub signers: BoundedVec<CidNumber, ConstU32<MAX_SIGNERS>>,
    pub executed_at: Option<BlockNumber>,
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;
        type Currency: Currency<Self::AccountId>;
        type PaymentPolicy: InstitutionPaymentPolicy<Self::AccountId>;
        #[cfg(feature = "runtime-benchmarks")]
        type BenchmarkSetup: crate::BenchmarkSetup<Self::AccountId>;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::storage]
    pub type NextTransferId<T: Config> = StorageValue<_, u128>;

    #[pallet::storage]
    pub type TransferRequests<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumber,
        Twox64Concat,
        u128,
        PaymentRequest<T::AccountId, BlockNumberFor<T>>,
        OptionQuery,
    >;

    #[pallet::storage]
    pub type TransferCount<T: Config> = StorageMap<_, Blake2_128Concat, CidNumber, u64, ValueQuery>;

    #[pallet::storage]
    pub type TransferByNumber<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, CidNumber, Twox64Concat, u64, u128>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 付款已执行，含手续费。 / The payment settled, including its fee.
        TransferExecuted {
            proposal_id: u128,
            funding_account_id: T::AccountId,
            fee_payer: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        PaymentRequested {
            institution: CidNumber,
            payment_id: u128,
            person: CidNumber,
            required: u32,
        },
        PaymentSigned {
            institution: CidNumber,
            payment_id: u128,
            person: CidNumber,
            signed: u32,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        UnauthorizedAdmin,
        InvalidInstitution,
        TooFewAccountAdministrators,
        InvalidRoster,
        RosterChanged,
        PaymentMissing,
        PaymentMismatch,
        AlreadySigned,
        AlreadyExecuted,
        InvalidExpiry,
        PaymentIdExhausted,
        InvalidAmount,
        SourceChanged,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 发起付款并记录第一位账户管理员的签名。 / Start a payment and record the first signature.
        #[pallet::call_index(0)]
        #[pallet::weight(Pallet::<T>::payment_weight())]
        #[frame_support::transactional]
        pub fn start_payment(
            origin: OriginFor<T>,
            payment: InstitutionPayment<T::AccountId>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::open_payment(who, payment).map(|_| ())
        }

        /// 独立确认完整付款对象。达到门槛的签名与划款在同一事务中执行。 / Confirm the exact payment and settle atomically at quorum.
        #[pallet::call_index(1)]
        #[pallet::weight(Pallet::<T>::payment_weight())]
        #[frame_support::transactional]
        pub fn sign_payment(
            origin: OriginFor<T>,
            payment_id: u128,
            payment: InstitutionPayment<T::AccountId>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let institution = &payment.institution;
            TransferRequests::<T>::try_mutate(institution, payment_id, |stored| {
                let request = stored.as_mut().ok_or(Error::<T>::PaymentMissing)?;
                ensure!(request.payment == payment, Error::<T>::PaymentMismatch);
                ensure!(request.executed_at.is_none(), Error::<T>::AlreadyExecuted);
                let now = frame_system::Pallet::<T>::block_number();
                ensure!(now < request.expires_at, Error::<T>::InvalidExpiry);
                let (person, hash, required) = Self::signer_and_roster(&who, institution)?;
                ensure!(
                    request.roster_hash == hash && request.required == required,
                    Error::<T>::RosterChanged
                );
                ensure!(
                    !request.signers.contains(&person),
                    Error::<T>::AlreadySigned
                );
                ensure!(
                    T::PaymentPolicy::source_revision(&payment) == Some(request.source_revision),
                    Error::<T>::SourceChanged
                );
                T::PaymentPolicy::check(&payment)?;
                request
                    .signers
                    .try_push(person.clone())
                    .map_err(|_| Error::<T>::InvalidRoster)?;
                let signed = request.signers.len() as u32;
                Self::deposit_event(Event::PaymentSigned {
                    institution: institution.clone(),
                    payment_id,
                    person,
                    signed,
                });
                if signed == required {
                    let (fee_payer, fee) = T::PaymentPolicy::execute(payment_id, &payment)?;
                    request.executed_at = Some(now);
                    Self::deposit_event(Event::TransferExecuted {
                        proposal_id: payment_id,
                        funding_account_id: payment.source.clone(),
                        fee_payer,
                        beneficiary_account_id: payment.recipient.clone(),
                        amount: payment.amount.saturated_into(),
                        fee: fee.saturated_into(),
                    });
                }
                Ok(())
            })
        }
    }

    impl<T: Config> Pallet<T> {
        fn payment_weight() -> Weight {
            // 覆盖清算提款在收签、执行前后对登记、账户、负债及余额的复核。
            T::DbWeight::get()
                .reads_writes(106, 36)
                .saturating_add(Weight::from_parts(1_200_000_000, 850_000))
        }

        fn signer_and_roster(
            who: &T::AccountId,
            institution: &CidNumber,
        ) -> Result<(CidNumber, [u8; 32], u32), sp_runtime::DispatchError> {
            let person = T::PaymentPolicy::person(who).ok_or(Error::<T>::UnauthorizedAdmin)?;
            let mut roster = T::PaymentPolicy::roster(institution);
            ensure!(
                roster.len() <= MAX_SIGNERS as usize,
                Error::<T>::InvalidRoster
            );
            ensure!(
                roster.len() >= entitybase::roles::ACCOUNT_ADMINISTRATOR.seats.min as usize,
                Error::<T>::TooFewAccountAdministrators
            );
            roster.sort_unstable_by(|left, right| left.0.cmp(&right.0));
            ensure!(
                roster.windows(2).all(|pair| pair[0].0 != pair[1].0),
                Error::<T>::InvalidRoster
            );
            ensure!(
                roster
                    .binary_search_by(|entry| entry.0.cmp(&person))
                    .is_ok(),
                Error::<T>::UnauthorizedAdmin
            );
            let hash = BlakeTwo256::hash_of(&roster).into();
            Ok((person, hash, roster.len() as u32 / 2 + 1))
        }

        fn open_payment(
            who: T::AccountId,
            payment: InstitutionPayment<T::AccountId>,
        ) -> Result<u128, sp_runtime::DispatchError> {
            use sp_runtime::traits::Zero;
            let now = frame_system::Pallet::<T>::block_number();
            let expires_at = now.saturating_add(DEFAULT_LIFETIME.saturated_into());
            ensure!(expires_at > now, Error::<T>::InvalidExpiry);
            let amount: BalanceOf<T> = payment.amount.saturated_into();
            ensure!(
                !amount.is_zero() && amount.saturated_into::<u128>() == payment.amount,
                Error::<T>::InvalidAmount
            );
            let (person, roster_hash, required) =
                Self::signer_and_roster(&who, &payment.institution)?;
            T::PaymentPolicy::check(&payment)?;
            let source_revision =
                T::PaymentPolicy::source_revision(&payment).ok_or(Error::<T>::SourceChanged)?;
            let id = NextTransferId::<T>::get().unwrap_or(FIRST_PAYMENT_ID);
            let next = id.checked_add(1).ok_or(Error::<T>::PaymentIdExhausted)?;
            let institution = payment.institution.clone();
            let mut signers = BoundedVec::default();
            signers
                .try_push(person.clone())
                .map_err(|_| Error::<T>::InvalidRoster)?;
            let number = TransferCount::<T>::get(&institution)
                .checked_add(1)
                .ok_or(Error::<T>::PaymentIdExhausted)?;
            TransferRequests::<T>::insert(
                &institution,
                id,
                PaymentRequest {
                    payment,
                    roster_hash,
                    source_revision,
                    required,
                    expires_at,
                    signers,
                    executed_at: None,
                },
            );
            TransferCount::<T>::insert(&institution, number);
            TransferByNumber::<T>::insert(&institution, number, id);
            NextTransferId::<T>::put(next);
            Self::deposit_event(Event::PaymentRequested {
                institution,
                payment_id: id,
                person,
                required,
            });
            Ok(id)
        }

        pub fn can_sign_payment(who: &T::AccountId, institution: &CidNumber, id: u128) -> bool {
            let Some(request) = TransferRequests::<T>::get(institution, id) else {
                return false;
            };
            request.executed_at.is_none()
                && frame_system::Pallet::<T>::block_number() < request.expires_at
                && Self::signer_and_roster(who, institution).is_ok_and(
                    |(person, hash, required)| {
                        hash == request.roster_hash
                            && required == request.required
                            && !request.signers.contains(&person)
                    },
                )
                && T::PaymentPolicy::source_revision(&request.payment)
                    == Some(request.source_revision)
                && T::PaymentPolicy::check(&request.payment).is_ok()
        }
    }
}

#[cfg(test)]
#[path = "../tests/signatures.rs"]
mod signature_tests;
