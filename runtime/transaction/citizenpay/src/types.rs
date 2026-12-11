//! 公民付签名字段、合约状态与可独立核验的付款结果。

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{traits::ConstU32, BoundedVec};
use scale_info::TypeInfo;

pub type AgreementId = [u8; 32];
pub type AuthorizationId = [u8; 32];

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct InstitutionActor {
    pub cid: BoundedVec<u8, ConstU32<32>>,
    pub role: BoundedVec<u8, ConstU32<32>>,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    MaxEncodedLen,
    TypeInfo,
)]
pub enum Interval {
    #[codec(index = 0)]
    Monthly,
    #[codec(index = 1)]
    Yearly,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    MaxEncodedLen,
    TypeInfo,
)]
pub enum Party {
    #[codec(index = 0)]
    Payer,
    #[codec(index = 1)]
    Recipient,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    MaxEncodedLen,
    TypeInfo,
)]
pub enum Failure {
    Unavailable,
    RecipientIneligible,
    PayerRestricted,
    InsufficientFunds,
    FeeFailed,
    TransferFailed,
    ScheduleExhausted,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    MaxEncodedLen,
    TypeInfo,
)]
pub enum Termination {
    ByParty(Party),
    RetryExhausted(Failure),
    ScheduleExhausted,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct Agreement<AccountId> {
    pub payer_account_id: AccountId,
    pub recipient_account_id: AccountId,
    pub amount: u128,
    pub interval: Interval,
    pub anchor_ms: u64,
    pub next_period: u64,
    pub next_attempt_ms: u64,
    pub next_attempt_block: Option<u64>,
    pub failures: u8,
    pub termination: Option<Termination>,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    MaxEncodedLen,
    TypeInfo,
)]
pub enum PaymentStatus {
    Paid {
        fee: u128,
    },
    Retrying {
        reason: Failure,
        next_attempt_block: u64,
    },
    Failed {
        reason: Failure,
    },
    Cancelled,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct Payment<AccountId> {
    pub payer_account_id: AccountId,
    pub recipient_account_id: AccountId,
    pub amount: u128,
    pub status: PaymentStatus,
    pub attempts: u8,
    pub block_number: u64,
}
