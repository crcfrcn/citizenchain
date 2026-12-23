//! 机构逐笔付款协议。 / Per-payment institution authorization protocol.

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{traits::ConstU32, BoundedVec};
use scale_info::TypeInfo;
use sp_runtime::{DispatchError, DispatchResult};

pub type PaymentCid = BoundedVec<u8, ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>>;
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
    #[codec(index = 4)]
    SweepNamedAccount { gross: u128 },
    /// 只限本次清算行登记的经营提款，不具备注销或清空权限。
    #[codec(index = 5)]
    OffbankWithdrawal { registration_id: [u8;32] },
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

/// Runtime 校验归属并复用各模块的实际扣款实现。 / Runtime validates ownership and delegates settlement.
pub trait InstitutionPaymentPolicy<AccountId> {
    fn person(who: &AccountId) -> Option<PaymentCid>;
    /// 有效任职的人员与任职版本。换任后即使同一人重新进入岗位，版本也不同。
    fn roster(institution: &PaymentCid) -> alloc::vec::Vec<(PaymentCid, [u8; 32])>;
    fn source_revision(payment: &InstitutionPayment<AccountId>) -> Option<[u8; 32]>;
    fn check(payment: &InstitutionPayment<AccountId>) -> DispatchResult;
    fn execute(
        id: u128,
        payment: &InstitutionPayment<AccountId>,
    ) -> Result<(AccountId, u128), DispatchError>;
}
