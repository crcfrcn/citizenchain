//! 定义个人多签账户、成员状态、展示资料及原提案动作数据。 / Define personal multi-signing accounts, member status, display materials and original proposal action data.

use codec::{Decode, Encode, MaxEncodedLen};
use primitives::cid::code::InstitutionCode;
use frame_support::pallet_prelude::*;
use scale_info::TypeInfo;
use sp_runtime::Debug;

/// 多签账户状态 / Multi-sign account status
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum PersonalStatus {
    /// 提案投票中,尚未激活 / The proposal is being voted on and has not been activated yet.
    Pending,
    /// 已激活(投票通过并入金完成) / Activated (voting passed and deposit completed)
    Active,
}

#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct PersonalAccount<AccountId, AccountName, BlockNumber> {
    pub creator_account_id: AccountId,
    pub account_name: AccountName,
    pub created_at: BlockNumber,
    pub status: PersonalStatus,
}

/// 创建多签账户提案的业务数据(存入投票引擎 ProposalData)。 / Create the business data of the multi-signing account proposal (in the voting engine ProposalData).
///
/// `fee` 是提案创建当下的手续费快照,执行或清理时必须读取该字段, / `fee` is a snapshot of the current fee created by the proposal. This field must be read when executing or cleaning up.
/// 不能用当前 runtime 的 fee 公式重新计算。 / It cannot be recalculated with the fee formula of the current runtime.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct PersonalCreateAction<AccountId, Balance> {
    pub account_id: AccountId,
    pub proposer_account_id: AccountId,
    pub amount: Balance,
    pub fee: Balance,
}

/// 关闭多签账户提案的业务数据 / Close the business data of the multi-sign account proposal
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct PersonalCloseAction<AccountId> {
    pub account_id: AccountId,
    pub beneficiary_account_id: AccountId,
    pub proposer_account_id: AccountId,
}

/// 管理员姓、名各自的最大字节数；姓名只用于展示，不参与权限判断。 / The maximum number of bytes of the administrator's surname and first name; the name is only used for display and does not participate in permission judgment.
pub const ADMIN_PERSON_NAME_MAX_BYTES: u32 = 128;
/// 无法取得真实姓氏时使用的唯一默认姓。 / The unique default surname used when the real surname cannot be obtained.
pub const DEFAULT_ADMIN_FAMILY_NAME: &[u8] = "管理".as_bytes();
/// 无法取得真实名字时使用的唯一默认名。 / The unique default name used when the real name cannot be obtained.
pub const DEFAULT_ADMIN_GIVEN_NAME: &[u8] = "员".as_bytes();
/// 与链上中国公民字段同名的姓。 / The surname with the same name as the Chinese citizen field on the chain.
pub type FamilyName = BoundedVec<u8, ConstU32<ADMIN_PERSON_NAME_MAX_BYTES>>;
/// 与链上中国公民字段同名的名。 / The name of the same name as the Chinese citizen field on the chain.
pub type GivenName = BoundedVec<u8, ConstU32<ADMIN_PERSON_NAME_MAX_BYTES>>;

/// 个人多签成员只以钱包账户授权；姓、名仅作备注，不参与账户派生。 / Individual multi-sign members are only authorized by the wallet account; the surname and first name are only notes, and do not participate in account derivation.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct Admin<AccountId> {
    pub account_id: AccountId,
    pub family_name: FamilyName,
    pub given_name: GivenName,
}

impl<AccountId> Admin<AccountId> {
    /// 将缺失的姓、名分别规范化为“管理”“员”；账户始终由调用方强制提供。 / The missing surnames and first names are standardized as "management" and "member" respectively; the account is always provided by the caller.
    pub fn normalize_names(mut self) -> Self {
        if self.family_name.is_empty() {
            self.family_name = FamilyName::truncate_from(DEFAULT_ADMIN_FAMILY_NAME.to_vec());
        }
        if self.given_name.is_empty() {
            self.given_name = GivenName::truncate_from(DEFAULT_ADMIN_GIVEN_NAME.to_vec());
        }
        self
    }
}

/// 个人多签分类保留原SCALE判别值，不把它重排为0。 / The personal multi-sign classification retains the original SCALE discrimination value and does not rearrant it to 0.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum AdminAccountKind {
    #[codec(index = 2)]
    PersonalMultisig,
}

/// 成员账户生命周期，Pending/Active/Closed的原编码保持不变。 / Member account lifecycle, the original code of Pending/Active/Closed remains unchanged.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum AdminAccountStatus {
    /// 创建等待开户请求达到签署门槛。 / Waiting for the opening request to collect all approvals.
    Pending,
    /// 已激活，可发起常规治理、转账或管理员更换。 / It has been activated and can initiate regular governance, transfer or administrator replacement.
    Active,
    /// 已关闭，管理员集合不再有效。 / It is closed, and the administrator collection is no longer valid.
    Closed,
}

/// 个人多签成员账户记录，沿用原字段和字段顺序。 / Individuals sign more member account records, and follow the original fields and field order.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
#[scale_info(skip_type_params(AdminList))]
pub struct AdminAccount<AdminList, AccountId, BlockNumber> {
    pub institution_code: InstitutionCode,
    pub kind: AdminAccountKind,
    pub admins: AdminList,
    pub creator_account_id: AccountId,
    pub created_at: BlockNumber,
    pub updated_at: BlockNumber,
    pub status: AdminAccountStatus,
}

/// 成员集合变更动作，沿用原裸结构编码。 / The member collection changes the action, and follows the original naked structure coding.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
#[scale_info(skip_type_params(AccountId, AdminList))]
pub struct AdminSetChangeAction<AccountId, AdminList> {
    /// 需要变更成员集合的个人多签账户。 / It is necessary to change the personal multi-signing account of the member collection.
    pub personal_account_id: AccountId,
    /// 提案通过后写入的完整管理员集合。 / A complete collection of administrators written after the proposal is approved.
    pub admins: AdminList,
    /// 操作通过后生效的普通阈值。 / Ordinary threshold effective after the operation passes.
    pub new_threshold: u32,
}

/// 原生钱包逐笔签署的个人操作。 / A personal operation authorized by individual native wallet transactions.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum Action<AccountId, Balance, AdminList, Remark> {
    Create(PersonalCreateAction<AccountId, Balance>, u32),
    Configure(AdminSetChangeAction<AccountId, AdminList>),
    Transfer {
        account_id: AccountId,
        beneficiary_account_id: AccountId,
        proposer_account_id: AccountId,
        amount: Balance,
        remark: Remark,
    },
    Close(PersonalCloseAction<AccountId>),
}

/// 签署和执行状态。 / Signature collection and execution state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen)]
pub enum OperationStatus {
    Signing,
    Ready,
    Retry,
    Executed,
    Rejected,
    Failed,
}

/// 保存冻结成员、签署载荷、两组签署位和截止区块。 / Stores signers, reviewed bytes, approval bits and deadlines.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct Operation<AccountId, BlockNumber, Members, Action, Review> {
    pub account_id: AccountId,
    pub members: Members,
    pub threshold: u32,
    pub action: Action,
    pub review: Review,
    pub approvals: u64,
    pub rejections: u64,
    pub status: OperationStatus,
    pub expires_at: BlockNumber,
    pub scheduled_at: BlockNumber,
    pub retries: u8,
    pub generation: u128,
}
