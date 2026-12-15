//! 机构逐笔付款协议。 / Per-payment institution authorization protocol.

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{traits::ConstU32, BoundedVec};
use scale_info::TypeInfo;
use sp_runtime::{DispatchError, DispatchResult};

pub type PaymentCid = BoundedVec<u8, ConstU32<{ primitives::core_const::CID_NUMBER_MAX_BYTES }>>;
pub type PaymentRemark = BoundedVec<u8, ConstU32<256>>;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum InstitutionPaymentKind {
    Native,
    SafetyFund,
    CitizenPay { max_fee: u128, valid_until_ms: u64 },
    CloseAccount,
}

/// 完整的签名对象。 / Complete signing object.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct InstitutionPayment<AccountId> {
    pub kind: InstitutionPaymentKind,
    pub institution: PaymentCid,
    pub source: AccountId,
    pub recipient: AccountId,
    pub amount: u128,
    pub remark: PaymentRemark,
}

pub trait InstitutionPayments<AccountId> {
    fn start(who: AccountId, payment: InstitutionPayment<AccountId>)
        -> Result<u128, DispatchError>;
}

impl<AccountId> InstitutionPayments<AccountId> for () {
    fn start(_: AccountId, _: InstitutionPayment<AccountId>) -> Result<u128, DispatchError> {
        Err(DispatchError::Other("institution payments unavailable"))
    }
}

/// Runtime 校验归属并复用各模块的实际扣款实现。 / Runtime validates ownership and delegates settlement.
pub trait InstitutionPaymentPolicy<AccountId> {
    fn person(who: &AccountId) -> Option<PaymentCid>;
    /// 有效任职的人员与任职版本。换任后即使同一人重新进入岗位，版本也不同。
    fn roster(institution: &PaymentCid) -> alloc::vec::Vec<(PaymentCid, [u8; 32])>;
    fn check(payment: &InstitutionPayment<AccountId>) -> DispatchResult;
    fn execute(
        id: u128,
        payment: &InstitutionPayment<AccountId>,
    ) -> Result<(AccountId, u128), DispatchError>;
}
