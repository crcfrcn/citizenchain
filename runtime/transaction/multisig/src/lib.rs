//! 机构资金逐笔签署。 / On-chain signatures for institution payments.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

use codec::{Decode, Encode, MaxEncodedLen};
use engingcore::InstitutionCode;
use entitybase::payment::{
    InstitutionPayment, InstitutionPaymentKind, InstitutionPaymentPolicy, InstitutionPayments,
    PaymentCid as CidNumber, PaymentRemark,
};
use frame_support::{ensure, pallet_prelude::*, traits::Currency, BoundedVec};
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
pub mod weights;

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
    pub required: u32,
    pub expires_at: BlockNumber,
    pub signers: BoundedVec<CidNumber, ConstU32<MAX_SIGNERS>>,
    pub executed_at: Option<BlockNumber>,
}

/// 安全基金转账动作：从国家储委会安全基金账户向指定收款地址转账。 / Safety fund transfer action: transfer money from the safety fund account of the National Reserve Board to the designated collection address.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
#[scale_info(skip_type_params(MaxRemarkLen))]
pub struct SafetyFundAction<AccountId, Balance, MaxRemarkLen: Get<u32>> {
    /// 国家储委会唯一 CID。 / The only CID of the National Reserve Committee.
    pub actor_cid_number: CidNumber,
    /// 国家储委会安全基金账户。 / National Reserve Committee safety fund account.
    pub institution_account_id: AccountId,
    /// 收款地址 / Receiving address
    pub beneficiary_account_id: AccountId,
    /// 转账金额 / Transfer amount
    pub amount: Balance,
    /// 备注 / Remarks
    pub remark: BoundedVec<u8, MaxRemarkLen>,
    /// 发起管理员 / Initiate the administrator
    pub proposer_account_id: AccountId,
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;
        type Currency: Currency<Self::AccountId>;
        #[pallet::constant]
        type MaxRemarkLen: Get<u32>;
        type PaymentPolicy: InstitutionPaymentPolicy<Self::AccountId>;
        #[cfg(feature = "runtime-benchmarks")]
        type BenchmarkSetup: crate::BenchmarkSetup<Self::AccountId>;
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    /// 旧安全基金提案历史，由归档读取。 / Archived proposals used by historical reads.
    #[pallet::storage]
    #[pallet::getter(fn funds_safety_action)]
    pub type SafetyFundProposalActions<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        SafetyFundAction<T::AccountId, BalanceOf<T>, T::MaxRemarkLen>,
        OptionQuery,
    >;

    #[pallet::storage]
    pub type NextPaymentId<T: Config> = StorageValue<_, u128>;

    #[pallet::storage]
    pub type InstitutionPaymentRequests<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumber,
        Twox64Concat,
        u128,
        PaymentRequest<T::AccountId, BlockNumberFor<T>>,
        OptionQuery,
    >;

    #[pallet::storage]
    pub type InstitutionPaymentCount<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumber, u64, ValueQuery>;

    #[pallet::storage]
    pub type InstitutionPaymentByNumber<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, CidNumber, Twox64Concat, u64, u128>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 旧版转账提案事件，供历史区块解码。 / Legacy transfer proposal event for decoding historical blocks.
        TransferProposed {
            proposal_id: u128,
            institution_code: InstitutionCode,
            actor_cid_number: Option<CidNumber>,
            proposer_account_id: T::AccountId,
            funding_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            /// 原文 remark,供管理员投票前核对。 / The original remark is for the administrator to check before voting.
            remark: BoundedVec<u8, T::MaxRemarkLen>,
            /// 投票引擎分配的超时区块,供 citizenapp 倒计时 / The timeout block assigned by the voting engine is for citizenapp to count down
            expires_at: BlockNumberFor<T>,
        },
        /// 投票通过但执行失败（投票已记录，提案数据保留，可通过 VotingEngine 统一入口手动重试） / The vote was passed but the execution failed (the vote has been recorded, the proposal data is retained, and you can try again manually through the unified entrance of VotingEngine)
        TransferExecutionFailed {
            proposal_id: u128,
            funding_account_id: T::AccountId,
        },
        /// 付款已执行，含手续费。 / The payment settled, including its fee.
        TransferExecuted {
            proposal_id: u128,
            funding_account_id: T::AccountId,
            fee_payer: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 旧版安全基金提案事件，供历史区块解码。 / Legacy safety fund proposal event for decoding historical blocks.
        SafetyFundTransferProposed {
            proposal_id: u128,
            actor_cid_number: CidNumber,
            proposer_account_id: T::AccountId,
            institution_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            /// 原文 remark,供管理员投票前核对。 / The original remark is for the administrator to check before voting.
            remark: BoundedVec<u8, T::MaxRemarkLen>,
            expires_at: BlockNumberFor<T>,
        },
        /// 安全基金转账已执行 / Safety fund transfer has been executed
        SafetyFundTransferExecuted {
            proposal_id: u128,
            fee_payer: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 旧版安全基金执行失败事件，供历史区块解码。 / Legacy safety fund settlement failure event for decoding historical blocks.
        SafetyFundExecutionFailed { proposal_id: u128 },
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
        InvalidRemark,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 发起普通机构付款。 / Start a native institution payment.
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::propose_transfer().max(Pallet::<T>::payment_weight()))]
        #[frame_support::transactional]
        pub fn propose_transfer(
            origin: OriginFor<T>,
            actor_cid_number: Option<CidNumber>,
            proposer_role_code: Option<engingcore::RoleCode>,
            funding_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            remark: BoundedVec<u8, T::MaxRemarkLen>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            ensure!(
                proposer_role_code
                    .as_ref()
                    .is_some_and(|role| role.as_slice()
                        == primitives::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR),
                Error::<T>::UnauthorizedAdmin
            );
            let institution = actor_cid_number.ok_or(Error::<T>::InvalidInstitution)?;
            let payment = InstitutionPayment {
                kind: InstitutionPaymentKind::Native,
                institution,
                source: funding_account_id,
                recipient: beneficiary_account_id,
                amount: amount.saturated_into(),
                remark: PaymentRemark::try_from(remark.into_inner())
                    .map_err(|_| Error::<T>::InvalidRemark)?,
            };
            <Self as InstitutionPayments<T::AccountId>>::start(who, payment).map(|_| ())
        }

        /// 发起安全基金付款。 / Start a safety fund payment.
        #[pallet::call_index(1)]
        #[pallet::weight(T::WeightInfo::propose_safety_fund_transfer().max(Pallet::<T>::payment_weight()))]
        #[frame_support::transactional]
        pub fn propose_safety_fund_transfer(
            origin: OriginFor<T>,
            actor_cid_number: CidNumber,
            proposer_role_code: engingcore::RoleCode,
            institution_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            remark: BoundedVec<u8, T::MaxRemarkLen>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            ensure!(
                proposer_role_code.as_slice() == primitives::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR,
                Error::<T>::UnauthorizedAdmin
            );
            let payment = InstitutionPayment {
                kind: InstitutionPaymentKind::SafetyFund,
                institution: actor_cid_number,
                source: institution_account_id,
                recipient: beneficiary_account_id,
                amount: amount.saturated_into(),
                remark: PaymentRemark::try_from(remark.into_inner())
                    .map_err(|_| Error::<T>::InvalidRemark)?,
            };
            <Self as InstitutionPayments<T::AccountId>>::start(who, payment).map(|_| ())
        }

        /// 发起付款并记录第一位账户管理员的签名。 / Start a payment and record the first signature.
        #[pallet::call_index(2)]
        #[pallet::weight(Pallet::<T>::payment_weight())]
        #[frame_support::transactional]
        pub fn start_payment(
            origin: OriginFor<T>,
            payment: InstitutionPayment<T::AccountId>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            <Self as InstitutionPayments<T::AccountId>>::start(who, payment).map(|_| ())
        }

        /// 独立确认完整付款对象。达到门槛的签名与划款在同一事务中执行。 / Confirm the exact payment and settle atomically at quorum.
        #[pallet::call_index(3)]
        #[pallet::weight(Pallet::<T>::payment_weight())]
        #[frame_support::transactional]
        pub fn sign_payment(
            origin: OriginFor<T>,
            payment_id: u128,
            payment: InstitutionPayment<T::AccountId>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let institution = &payment.institution;
            InstitutionPaymentRequests::<T>::try_mutate(institution, payment_id, |stored| {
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
            T::DbWeight::get()
                .reads_writes(70, 36)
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
            ensure!(roster.len() >= 3, Error::<T>::TooFewAccountAdministrators);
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
            expires_at: BlockNumberFor<T>,
        ) -> DispatchResult {
            use sp_runtime::traits::Zero;
            let now = frame_system::Pallet::<T>::block_number();
            ensure!(expires_at > now, Error::<T>::InvalidExpiry);
            let amount: BalanceOf<T> = payment.amount.saturated_into();
            ensure!(
                !amount.is_zero() && amount.saturated_into::<u128>() == payment.amount,
                Error::<T>::InvalidAmount
            );
            let (person, roster_hash, required) =
                Self::signer_and_roster(&who, &payment.institution)?;
            T::PaymentPolicy::check(&payment)?;
            let id = NextPaymentId::<T>::get().unwrap_or(FIRST_PAYMENT_ID);
            let next = id.checked_add(1).ok_or(Error::<T>::PaymentIdExhausted)?;
            let institution = payment.institution.clone();
            let mut signers = BoundedVec::default();
            signers
                .try_push(person.clone())
                .map_err(|_| Error::<T>::InvalidRoster)?;
            let number = InstitutionPaymentCount::<T>::get(&institution)
                .checked_add(1)
                .ok_or(Error::<T>::PaymentIdExhausted)?;
            InstitutionPaymentRequests::<T>::insert(
                &institution,
                id,
                PaymentRequest {
                    payment,
                    roster_hash,
                    required,
                    expires_at,
                    signers,
                    executed_at: None,
                },
            );
            InstitutionPaymentCount::<T>::insert(&institution, number);
            InstitutionPaymentByNumber::<T>::insert(&institution, number, id);
            NextPaymentId::<T>::put(next);
            Self::deposit_event(Event::PaymentRequested {
                institution,
                payment_id: id,
                person,
                required,
            });
            Ok(())
        }

        pub fn can_sign_payment(who: &T::AccountId, institution: &CidNumber, id: u128) -> bool {
            let Some(request) = InstitutionPaymentRequests::<T>::get(institution, id) else {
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
                && T::PaymentPolicy::check(&request.payment).is_ok()
        }
    }

    impl<T: Config> InstitutionPayments<T::AccountId> for Pallet<T> {
        fn start(
            who: T::AccountId,
            payment: InstitutionPayment<T::AccountId>,
        ) -> Result<u128, sp_runtime::DispatchError> {
            let now = frame_system::Pallet::<T>::block_number();
            let id = NextPaymentId::<T>::get().unwrap_or(FIRST_PAYMENT_ID);
            Self::open_payment(
                who,
                payment,
                now.saturating_add(DEFAULT_LIFETIME.saturated_into()),
            )?;
            Ok(id)
        }
    }
}

#[cfg(test)]
#[path = "../tests/signatures.rs"]
mod signature_tests;
