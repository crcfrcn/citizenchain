//! 公民付签名字段、合约状态与可独立核验的付款结果。

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{traits::ConstU32, BoundedVec};
use scale_info::TypeInfo;

pub type AgreementId = [u8; 32];
pub type AuthorizationId = [u8; 32];
pub type PayerCid = RecipientCid;
pub type RecipientCid = BoundedVec<u8, ConstU32<32>>;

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

/// 同一 CID 合约跨钱包换绑延续。日历锚点可以随签署的条款修订更新。
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct CidAgreement<AccountId> {
    pub payer_cid: PayerCid,
    pub recipient_cid: RecipientCid,
    pub recipient_account_id: AccountId,
    pub renewal_amount: u128,
    pub interval: Interval,
    pub terms_revision: u64,
    pub next_period: u64,
    pub next_due: u64,
    pub anchor_ms: u64,
    pub anchor_period: u64,
    pub next_retry_block: Option<u64>,
    pub failures: u8,
    pub termination: Option<Termination>,
    pub(crate) active_key: [u8; 32],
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
pub enum CidOutcome {
    Paid,
    Applied,
    Cancelled,
    Retrying {
        reason: Failure,
        next_attempt_block: u64,
    },
    Failed {
        reason: Failure,
    },
    Ended {
        reason: Failure,
    },
}

/// 已执行金额和到账地址，以及执行时生效的条款快照。
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo,
)]
pub struct CidReceipt<AccountId> {
    pub agreement_id: AgreementId,
    pub payer_cid: PayerCid,
    pub recipient_cid: RecipientCid,
    pub recipient_account_id: AccountId,
    pub authorization_id: Option<AuthorizationId>,
    pub quote_digest: Option<[u8; 32]>,
    pub period: Option<u64>,
    pub status: CidOutcome,
    pub amount: u128,
    pub fee: u128,
    pub charged_account_id: Option<AccountId>,
    pub credited_account_id: Option<AccountId>,
    pub terms_revision: u64,
    pub renewal_amount: u128,
    pub next_period: u64,
    pub next_due: u64,
    pub attempts: u8,
    pub block_number: u64,
    pub executed_at: u64,
}
