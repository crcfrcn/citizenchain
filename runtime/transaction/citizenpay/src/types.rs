//! 公民付签名字段、合约状态与可独立核验的付款结果。

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{traits::ConstU32, BoundedVec};
use scale_info::TypeInfo;

pub type AgreementId = [u8; 32];
pub type AuthorizationId = [u8; 32];
pub type RecipientCid = BoundedVec<u8, ConstU32<32>>;

/// 公民付余额的持有人。地址由签名绑定，并按持有人核对。
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub enum PayoutSource {
    #[codec(index = 1)]
    Person(RecipientCid),
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct Payout<Hash, AccountId> {
    pub genesis_hash: Hash,
    pub source: PayoutSource,
    pub source_account_id: AccountId,
    pub recipient_account_id: AccountId,
    pub amount: u128,
    pub max_fee: u128,
    pub valid_until_ms: u64,
    pub payout_id: AuthorizationId,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct PayoutApproval<AccountId, Signature> {
    pub account_id: AccountId,
    pub signature: Signature,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct OrgPayoutActor {
    pub cid: RecipientCid,
    pub role: engingcore::types::RoleCode,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct OrgPayout<AccountId> {
    pub source_account_id: AccountId,
    pub recipient_account_id: AccountId,
    pub amount: u128,
    pub max_fee: u128,
    pub valid_until_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct PayoutReceipt<AccountId, BlockNumber> {
    pub recipient_account_id: AccountId,
    pub amount: u128,
    pub fee: u128,
    pub block_number: BlockNumber,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct OrgPayoutReceipt<AccountId, BlockNumber> {
    pub source_account_id: AccountId,
    pub payout: PayoutReceipt<AccountId, BlockNumber>,
}

pub const MAX_ORG_PAYOUT_SIGNERS: u32 = 1989;

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, MaxEncodedLen, TypeInfo)]
pub struct OrgPayoutRequest<AccountId, BlockNumber> {
    pub payout: OrgPayout<AccountId>,
    pub roster_hash: [u8; 32],
    pub required: u32,
    pub signers: BoundedVec<RecipientCid, ConstU32<MAX_ORG_PAYOUT_SIGNERS>>,
    pub executed_at: Option<BlockNumber>,
}

/// 公民付资金收款主体。地址单独签署，并由 Runtime 核对。
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub enum RecipientSubject {
    #[codec(index = 0)]
    Institution(RecipientCid),
    #[codec(index = 1)]
    Person(RecipientCid),
}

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
    pub recipient_subject: RecipientSubject,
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
    pub recipient_subject: RecipientSubject,
    /// 仅在付款原子提交成功时保存实际到账地址。
    pub credited_account_id: Option<AccountId>,
}
