//! 处理公民付单笔付款和公民付余额出款。
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

mod authorization;
mod institution;
mod personal;
mod settlement;
mod types;
pub mod weights;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

pub use authorization::{cid_payment_id, payment_id, AccountPolicy};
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
    use genesis::core_const::OnchainFeeCharger;

    pub type PayoutOf<T> =
        Payout<<T as frame_system::Config>::Hash, <T as frame_system::Config>::AccountId>;
    pub type OrgPayoutOf<T> = OrgPayout<<T as frame_system::Config>::AccountId>;
    pub type PayoutApprovalsOf<T> = BoundedVec<
        PayoutApproval<
            <T as frame_system::Config>::AccountId,
            BoundedVec<u8, <T as Config>::MaxPayoutSignatureLength>,
        >,
        <T as Config>::MaxPayoutApprovals,
    >;

    #[pallet::config]
    pub trait Config: frame_system::Config<RuntimeEvent: From<Event<Self>>> {
        type Currency: Currency<Self::AccountId, Balance = u128>;
        type Clock: Time<Moment = u64>;
        type AccountPolicy: crate::AccountPolicy<Self::AccountId>;
        type FeeCharger: OnchainFeeCharger<Self::AccountId, u128>;
        type WeightInfo: WeightInfo;
        #[pallet::constant]
        type MaxPayoutApprovals: Get<u32>;
        #[pallet::constant]
        type MaxPayoutSignatureLength: Get<u32>;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    /// 首笔实际到账后保留固定地址归属，钱包换绑不改索引。
    #[pallet::storage]
    pub type PersonalRecipientsByAccount<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, RecipientCid>;

    /// 已注销机构的派生账户仍受付款来源限制。
    #[pallet::storage]
    pub type RetiredInstitutionPayers<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, ()>;

    #[pallet::storage]
    pub type PaymentsByRecipientSubject<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, RecipientSubject, Identity, PaymentId, ()>;

    /// 成功回执同时作为授权防重记录。
    #[pallet::storage]
    pub type Payments<T: Config> =
        StorageMap<_, Blake2_128Concat, PaymentId, Payment<T::AccountId>>;

    #[pallet::storage]
    pub type NextOrgPayoutId<T: Config> = StorageValue<_, u128, ValueQuery>;

    #[pallet::storage]
    pub type OrgPayoutRequests<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        RecipientCid,
        Twox64Concat,
        u128,
        OrgPayoutRequest<T::AccountId, BlockNumberFor<T>>,
    >;

    #[pallet::storage]
    pub type OrgPayoutCount<T: Config> =
        StorageMap<_, Blake2_128Concat, RecipientCid, u64, ValueQuery>;

    #[pallet::storage]
    pub type OrgPayoutByNumber<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, RecipientCid, Twox64Concat, u64, u128>;

    #[pallet::storage]
    pub type OrgPayoutReceipts<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        RecipientCid,
        Twox64Concat,
        u128,
        OrgPayoutReceipt<T::AccountId, BlockNumberFor<T>>,
    >;

    /// 出款成功后保存回执，同时消费该来源的唯一编号。
    #[pallet::storage]
    pub type Payouts<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        T::AccountId,
        Identity,
        AuthorizationId,
        PayoutReceipt<T::AccountId, BlockNumberFor<T>>,
    >;

    #[pallet::event]
    #[pallet::generate_deposit(pub(crate) fn deposit_event)]
    pub enum Event<T: Config> {
        #[codec(index = 1)]
        PaymentUpdated { payment_id: PaymentId, fee: u128 },
        #[codec(index = 4)]
        PayoutExecuted {
            source_account_id: T::AccountId,
            payout_id: AuthorizationId,
            receipt: PayoutReceipt<T::AccountId, BlockNumberFor<T>>,
        },
        #[codec(index = 5)]
        OrgPayoutRequested {
            institution: RecipientCid,
            payout_id: u128,
            person: RecipientCid,
            required: u32,
        },
        #[codec(index = 6)]
        OrgPayoutExecuted {
            institution: RecipientCid,
            payout_id: u128,
            receipt: OrgPayoutReceipt<T::AccountId, BlockNumberFor<T>>,
        },
        #[codec(index = 7)]
        OrgPayoutSigned {
            institution: RecipientCid,
            payout_id: u128,
            person: RecipientCid,
            signed: u32,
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
        // 固定出款错误编号，避免删除排期错误后改变其含义。
        #[codec(index = 13)]
        AccountMismatch,
        #[codec(index = 14)]
        InvalidInstitutionProposal,
        #[codec(index = 15)]
        DuplicateApproval,
        #[codec(index = 16)]
        InvalidPayoutSignature,
        #[codec(index = 17)]
        PayoutFeeLimit,
        #[codec(index = 18)]
        PayoutChainMismatch,
        #[codec(index = 19)]
        InvalidAdministratorRoster,
        #[codec(index = 20)]
        AdministratorRosterChanged,
        #[codec(index = 21)]
        OrgPayoutMissing,
        #[codec(index = 22)]
        OrgPayoutMismatch,
        #[codec(index = 23)]
        OrgPayoutAlreadyExecuted,
        #[codec(index = 24)]
        OrgPayoutIdExhausted,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 指定付款 CID 时，从执行时仍绑定该 CID 的实际签名钱包扣款。
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::pay_once())]
        #[transactional]
        pub fn pay_once(
            origin: OriginFor<T>,
            payer_account_id: T::AccountId,
            recipient_account_id: T::AccountId,
            recipient_subject: RecipientSubject,
            amount: u128,
            authorization_id: AuthorizationId,
            valid_until_ms: u64,
            actor: Option<InstitutionActor>,
            payer_cid: Option<RecipientCid>,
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
                payer_cid.as_ref(),
            )?;
            Self::settle(
                id,
                &payer_account_id,
                &recipient_account_id,
                &recipient_subject,
                amount,
            )
            .map_err(Self::payment_error)?;
            Ok(())
        }

        /// 个人公民付余额出款，须由当前三个绑定钱包中的任意两只批准。
        #[pallet::call_index(1)]
        #[pallet::weight(T::WeightInfo::perout(approvals.len() as u32))]
        pub fn citizenpay_perout(
            origin: OriginFor<T>,
            payout: PayoutOf<T>,
            approvals: PayoutApprovalsOf<T>,
        ) -> DispatchResult {
            ensure_signed(origin)?;
            personal::authorize::<T>(&payout, &approvals)?;
            personal::settle::<T>(payout)
        }

        /// 由账户管理员发起机构出款，发起人计入首签。
        #[pallet::call_index(2)]
        #[pallet::weight(T::WeightInfo::orgout())]
        #[transactional]
        pub fn citizenpay_orgout(
            origin: OriginFor<T>,
            actor: OrgPayoutActor,
            payout: OrgPayoutOf<T>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::start_org_payout(who, actor, payout)
        }
        /// 账户管理员按人签署同一出款请求，过半后仅结算一次。
        #[pallet::call_index(3)]
        #[pallet::weight(T::WeightInfo::sign_org_payout())]
        #[transactional]
        pub fn sign_org_payout(
            origin: OriginFor<T>,
            institution: RecipientCid,
            payout_id: u128,
            payout: OrgPayoutOf<T>,
        ) -> DispatchResult {
            Self::approve_org_payout(ensure_signed(origin)?, institution, payout_id, payout)
        }
    }

    impl<T: Config> Pallet<T> {
        pub(crate) fn payment_error(reason: Failure) -> Error<T> {
            match reason {
                Failure::Unavailable => Error::<T>::Unavailable,
                Failure::RecipientIneligible => Error::<T>::RecipientIneligible,
                Failure::PayerRestricted => Error::<T>::PayerRestricted,
                Failure::InsufficientFunds => Error::<T>::InsufficientFunds,
                Failure::FeeFailed => Error::<T>::FeeFailed,
                Failure::TransferFailed => Error::<T>::TransferFailed,
            }
        }
    }
}
