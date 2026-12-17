//! 管理独立个人多签账户、签署与执行。 / Manage independent personal multisig accounts, approvals and execution.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub use pallet::*;

pub mod close;
pub mod create;
pub mod execute;
mod members;
mod personal;
pub mod types;
pub mod weights;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

pub use types::*;

/// 个人多签每个成员占用一个签署位。 / Each personal multisig member occupies one approval bit.
pub const MAX_PERSONAL_ADMINS: u32 = u64::BITS;

sp_api::decl_runtime_apis! {
    #[api_version(2)]
    pub trait AdminPolicyApi {
        /// 节点核对个人多签的 CID 政策。 / Expose the personal multisig CID policy.
        fn personal_multisig_cid_mandated() -> bool;

        /// 在候选生效前检查旧阈值能否完整迁移。 / Check that all old thresholds can migrate before activation.
        fn personal_threshold_migration_ready() -> bool;
    }
}

use codec::{Decode, Encode};
use genesis::cid::code::InstitutionCode;
use frame_support::{
    ensure,
    pallet_prelude::*,
    storage::with_storage_layer,
    weights::Weight,
    traits::{Currency, ReservableCurrency},
    BoundedVec,
};
use frame_system::pallet_prelude::*;
use sp_std::prelude::*;

pub(crate) type BalanceOf<T> =
    <<T as pallet::Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;
    pub(crate) const STORAGE_VERSION: StorageVersion = StorageVersion::new(1);

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        type Currency: Currency<Self::AccountId> + ReservableCurrency<Self::AccountId>;

        /// 自动执行维护权重。 / Budget for automatic operation maintenance.
        type MaintenanceBudget: Get<Weight>;

        type AccountValidator: genesis::accounts::AccountValidator<Self::AccountId>;
        type ReservedAccountChecker: genesis::accounts::ReservedAccountGuard<Self::AccountId>;
        type ProtectedSourceChecker: genesis::accounts::ProtectedSourceChecker<Self::AccountId>;
        type InstitutionAsset: entitybase::accounts::InstitutionAsset<Self::AccountId>;

        /// 个人多签创建入金和注销转出的链上费统一执行器。 / Personal multi-signing to create deposit and cancel the transfer of on-chain fee unified actuator.
        type OnchainFeeCharger: genesis::core_const::OnchainFeeCharger<
            Self::AccountId,
            BalanceOf<Self>,
        >;

        /// 个人多签账户名称最大字节数 / The maximum number of bytes of personal multi-sign account name
        #[pallet::constant]
        type MaxAccountNameLength: Get<u32>;

        /// 单个个人多签账户管理员最大数量上限。 / The maximum number of multiple account administrators for a single individual.
        #[pallet::constant]
        type MaxPersonalAccountAdmins: Get<u32>;

        /// 创建时最低入金(默认 111 分 = 1.11 元) / Minimum deposit at the time of creation (default 111 points = 1.11 yuan)
        #[pallet::constant]
        type MinCreateAmount: Get<BalanceOf<Self>>;

        type WeightInfo: crate::weights::WeightInfo;
    }

    pub type AdminsOf<T> = BoundedVec<
        Admin<<T as frame_system::Config>::AccountId>,
        <T as Config>::MaxPersonalAccountAdmins,
    >;

    pub type AdminAccountOf<T> =
        AdminAccount<AdminsOf<T>, <T as frame_system::Config>::AccountId, BlockNumberFor<T>>;

    pub type PersonalAccountOf<T> = PersonalAccount<
        <T as frame_system::Config>::AccountId,
        AccountNameOf<T>,
        BlockNumberFor<T>,
    >;

    pub type AccountNameOf<T> = BoundedVec<u8, <T as Config>::MaxAccountNameLength>;

    pub type PersonalCreateActionOf<T> =
        PersonalCreateAction<<T as frame_system::Config>::AccountId, BalanceOf<T>>;

    pub type PersonalCloseActionOf<T> = PersonalCloseAction<<T as frame_system::Config>::AccountId>;

    pub type Review = BoundedVec<u8, ConstU32<32768>>;
    pub type Remark = BoundedVec<u8, ConstU32<256>>;
    pub type Reason = BoundedVec<u8, ConstU32<102400>>;
    pub type MembersOf<T> =
        BoundedVec<<T as frame_system::Config>::AccountId, ConstU32<MAX_PERSONAL_ADMINS>>;
    pub type ActionOf<T> = Action<<T as frame_system::Config>::AccountId, BalanceOf<T>, AdminsOf<T>, Remark>;
    pub type OperationOf<T> = Operation<<T as frame_system::Config>::AccountId, BlockNumberFor<T>, MembersOf<T>, ActionOf<T>, Review>;

    #[pallet::storage]
    #[pallet::getter(fn active_threshold)]
    pub type ActiveThresholds<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, u32>;

    #[pallet::storage]
    pub type NextOperation<T: Config> = StorageValue<_, u128, ValueQuery>;

    #[pallet::storage]
    pub type AccountGenerations<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, u128, ValueQuery>;

    #[pallet::storage]
    #[pallet::getter(fn operations)]
    pub type Operations<T: Config> = StorageMap<_, Blake2_128Concat, u128, OperationOf<T>>;

    #[pallet::storage]
    #[pallet::getter(fn active_operations)]
    pub type ActiveOperations<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, BoundedVec<u128, ConstU32<10>>, ValueQuery>;

    #[pallet::storage]
    pub type ConfigurationLock<T: Config> = StorageMap<_, Blake2_128Concat, T::AccountId, u128>;

    /// 大端区块号和编号，支持依截止顺序有界维护。 / Big-endian block and operation numbers for bounded deadline processing.
    #[pallet::storage]
    pub type Deadlines<T: Config> = StorageMap<_, Identity, [u8; 32], ()>;

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 个人多签账户配置。key 为 personal_account_id。 / Personal multi-sign account configuration. Key is personal_account_id.
    ///
    /// 本表统一保存 creator_account_id/account_name/created_at/status。 / This table uniformly saves creator_account_id/account_name/created_at/status.
    /// 成员集合、成员数量只从本模块 AdminAccounts 读取； / The set of members and the number of members are only read from AdminAccounts in this module;
    /// 普通动态阈值从本模块 ActiveThresholds 读取。 / Read the ordinary threshold from this pallet’s ActiveThresholds.
    #[pallet::storage]
    #[pallet::getter(fn personal_accounts)]
    pub type PersonalAccounts<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, PersonalAccountOf<T>, OptionQuery>;

    /// 待确认的开户操作保存其预留金额。 / Pending openings retain their reserved funds.
    ///
    /// 资金模型: 发起时 reserve(amount + fee), 通过后 unreserve + transfer + withdraw fee, / Fund model: reserve(amount + fee) at the time of initiation, unreserve + transfer + withdraw fee after approval,
    /// 否决/终态失败 unreserve。 / Veto/final failure unreserve.
    #[pallet::storage]
    #[pallet::getter(fn pending_personal_create)]
    pub type PendingPersonalCreate<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, PersonalCreateActionOf<T>, OptionQuery>;

    /// 个人多签账户当前进行中的关闭提案 ID(防止并发注销提案)。 / The current closing proposal ID of the personal multi-signing account (to prevent the cancellation of the proposal at the same time).
    /// 发起销户时写入，操作结束后清除。 / Record on closing proposal creation and clear when it ends.
    #[pallet::storage]
    #[pallet::getter(fn pending_close_proposal)]
    pub type PendingCloseProposal<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, u128, OptionQuery>;

    /// 个人多签成员集合，沿用原记录字段、状态编码及按钱包授权规则。 / Individual multi-sign member collection, follow the original record field, status code and wallet authorization rules.
    #[pallet::storage]
    #[pallet::getter(fn admin_account_of)]
    pub type AdminAccounts<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, AdminAccountOf<T>, OptionQuery>;

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_initialize(now: BlockNumberFor<T>) -> Weight { Self::service_operations(now) }

        fn integrity_test() {
            assert_eq!(T::MaxPersonalAccountAdmins::get(), MAX_PERSONAL_ADMINS);
        }
    }

    #[pallet::genesis_config]
    pub struct GenesisConfig<T: Config> {
        pub _phantom: core::marker::PhantomData<T>,
    }

    impl<T: Config> Default for GenesisConfig<T> {
        fn default() -> Self {
            Self {
                _phantom: Default::default(),
            }
        }
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {}
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 个人多签账户创建提案已发起(pending 状态预写入)。 / The proposal to create an individual multi-sign account has been initiated (pending status pre-written).
        /// citizenapp 扫描此事件后引导其他管理员到投票引擎统一入口 `internal_vote` 投票。 / After scanning this event, citizenapp guides other administrators to vote at the unified entrance `internal_vote` of the voting engine.
        PersonalCreateProposed {
            proposal_id: u128,
            account_id: T::AccountId,
            proposer_account_id: T::AccountId,
            account_name: AccountNameOf<T>,
            admins: AdminsOf<T>,
            admins_len: u32,
            threshold: u32,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
            expires_at: BlockNumberFor<T>,
        },
        /// 个人多签账户创建成功(投票通过,入金完成,状态变为 Active)。 / The personal multi-sign account has been created successfully (the vote is passed, the deposit is completed, and the status is changed to Active).
        PersonalCreated {
            proposal_id: u128,
            account_id: T::AccountId,
            creator_account_id: T::AccountId,
            admins_len: u32,
            threshold: u32,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 创建提案投票通过但执行失败。 / The proposal was voted through but failed to be implemented.
        CreateExecutionFailed {
            proposal_id: u128,
            account_id: T::AccountId,
        },
        /// 开户操作被否决，待开户状态已清理。 / The opening was rejected and its pending state was cleared.
        PersonalCreateRejected {
            proposal_id: u128,
            account_id: T::AccountId,
        },
        /// 关闭个人多签账户提案已发起。 / The proposal to close the personal multi-sign account has been launched.
        PersonalCloseProposed {
            proposal_id: u128,
            account_id: T::AccountId,
            proposer_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
        },
        /// 个人多签账户注销成功(投票通过,余额转出,PersonalAccounts 删除)。 / The personal multi-sign account was successfully canceled (vote passed, the balance was transferred, and PersonalAccounts was deleted).
        PersonalClosed {
            proposal_id: u128,
            account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            admins_len: u32,
            threshold: u32,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 关闭提案投票通过但执行失败。 / The closing proposal was voted through but the execution failed.
        CloseExecutionFailed {
            proposal_id: u128,
            account_id: T::AccountId,
        },

        /// 已发起个人多签管理员集合变更提案。 / A collective change proposal for individual multi-sign administrators has been launched.
        AdminSetChangeProposed {
            proposal_id: u128,
            account: T::AccountId,
            proposer: T::AccountId,
            old_admins_len: u32,
            new_admins_len: u32,
            new_threshold: u32,
        },
        /// 个人多签管理员集合已完成执行。 / The execution of the personal multi-sign administrator collection has been completed.
        AdminSetChanged {
            proposal_id: u128,
            account: T::AccountId,
            admins_len: u32,
            threshold: u32,
        },
        /// 个人多签管理员集合提案通过后执行失败。 / The execution failed after the personal multi-signing administrator's collective proposal was passed.
        AdminSetChangeExecutionFailed { proposal_id: u128 },
        /// 个人多签管理员账户已写入 Pending。 / The personal multi-sign administrator account has been written into Pending.
        AdminAccountPendingCreated {
            account: T::AccountId,
            creator_account_id: T::AccountId,
            admins_len: u32,
        },
        /// 个人多签管理员账户已激活。 / The personal multi-sign administrator account has been activated.
        AdminAccountActivated { account: T::AccountId },
        /// Pending 个人多签管理员账户已清理。 / The pending personal multi-sign administrator account has been cleared.
        AdminAccountPendingRemoved { account: T::AccountId },
        /// 个人多签管理员账户已关闭。 / The personal multi-sign administrator account has been closed.
        AdminAccountClosed { account: T::AccountId },
        TransferProposed { proposal_id: u128, funding_account_id: T::AccountId, beneficiary_account_id: T::AccountId, amount: BalanceOf<T>, remark: Remark, expires_at: BlockNumberFor<T> },
        TransferExecuted { proposal_id: u128, funding_account_id: T::AccountId, beneficiary_account_id: T::AccountId, amount: BalanceOf<T>, fee: BalanceOf<T> },
        Confirmed { proposal_id: u128, who: T::AccountId, approve: bool },
        OperationFinished { proposal_id: u128, status: OperationStatus },
        TransferExecutionFailed { proposal_id: u128, funding_account_id: T::AccountId },

    }

    #[pallet::error]
    pub enum Error<T> {
        IncompleteParameters,
        InvalidAccount,
        AccountReserved,
        DuplicateAdmin,
        InvalidFamilyName,
        InvalidGivenName,
        InvalidThreshold,
        InsufficientAmount,
        CreateAmountBelowMinimum,
        CloseBalanceBelowMinimum,
        PermissionDenied,
        InvalidAdminsLen,
        AdminsLenMismatch,
        PersonalNotFound,
        PersonalNotActive,
        InvalidBeneficiary,
        ProtectedSource,
        DerivedAccountDecodeFailed,
        ReservedBalanceRemaining,
        // 已退役的错误编号 19 留空。 / Retire error index 19.
        #[codec(index = 20)]
        ProposalActionNotFound,
        #[codec(index = 21)]
        TransferFailed,
        #[codec(index = 22)]
        EmptyPersonalName,
        #[codec(index = 23)]
        PersonalAlreadyExists,
        #[codec(index = 24)]
        CloseAlreadyPending,
        #[codec(index = 25)]
        ReserveFailed,
        #[codec(index = 26)]
        ReserveReleaseFailed,
        #[codec(index = 27)]
        FeeWithdrawFailed,
        #[codec(index = 28)]
        CloseTransferBelowED,
        /// 销户源账户必须属于个人多签。 / Closing requires a personal multisig source.
        #[codec(index = 29)]
        NotPersonalAccount,
        // 并入成员错误只追加，原生命周期错误编号不变。 / The merged member error is only added, and the original lifecycle error number remains unchanged.
        #[codec(index = 30)]
        AdminSetUnchanged,
        #[codec(index = 31)]
        InvalidLifecycleScope,
        #[codec(index = 32)]
        TooManyOperations,
        #[codec(index = 33)]
        ConfigurationConflict,
        #[codec(index = 34)]
        AlreadyConfirmed,
        #[codec(index = 35)]
        ReviewMismatch,
        #[codec(index = 36)]
        OperationExpired,
        #[codec(index = 37)]
        NotExpired,
        #[codec(index = 38)]
        NotRetryable,
        #[codec(index = 39)]
        StorageNotReady,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 发起开户，全员签署后激活。 / Start opening an account; activate after all members sign.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_create(admins.len() as u32))]
        pub fn create(origin: OriginFor<T>, account_name: AccountNameOf<T>, admins: AdminsOf<T>, regular_threshold: u32, amount: BalanceOf<T>) -> DispatchResult {
            let who = ensure_signed(origin)?;
            crate::create::do_propose_create::<T>(who, account_name, admins, regular_threshold, amount)
        }

        /// 用当前配置确认成员和普通阈值变更。 / Authorize member and threshold changes using the current configuration.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_admin_set_change(T::MaxPersonalAccountAdmins::get()))]
        pub fn change_members(origin: OriginFor<T>, account: T::AccountId, admins: AdminsOf<T>, new_threshold: u32) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::propose_member_change(who, account, admins, new_threshold)
        }

        /// 个人多签转账，本金和执行费从同一账户扣减。 / Personal transfer with principal and fee debited from the same account.
        #[pallet::call_index(2)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn transfer(origin: OriginFor<T>, account_id: T::AccountId, beneficiary_account_id: T::AccountId, amount: BalanceOf<T>, remark: Remark) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::propose_transfer(who, account_id, beneficiary_account_id, amount, remark)
        }

        /// 发起销户，全员签署后结清。 / Start closing the account; settle after all members sign.
        #[pallet::call_index(3)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_close())]
        pub fn close(origin: OriginFor<T>, account_id: T::AccountId, beneficiary_account_id: T::AccountId) -> DispatchResult {
            let who = ensure_signed(origin)?;
            crate::close::do_propose_close::<T>(who, account_id, beneficiary_account_id)
        }

        /// 逐钱包确认完整操作，一名成员只确认一次。 / Confirm the reviewed operation once per member wallet.
        #[pallet::call_index(4)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn confirm(origin: OriginFor<T>, proposal_id: u128, review: Review, approve: bool) -> DispatchResult {
            Self::confirm_operation(ensure_signed(origin)?, proposal_id, &review, approve)
        }

        /// 结算已到期操作。 / Settle an expired operation.
        #[pallet::call_index(5)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn finalize_expired(origin: OriginFor<T>, proposal_id: u128) -> DispatchResult {
            ensure_signed(origin)?;
            Self::expire_operation(proposal_id)
        }

        /// 重试已达标但执行失败的转账。 / Retry a transfer whose approvals passed but whose execution failed.
        #[pallet::call_index(6)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn retry_execution(origin: OriginFor<T>, proposal_id: u128, review: Review) -> DispatchResult {
            Self::retry_operation(ensure_signed(origin)?, proposal_id, Some(&review))
        }

        /// 取消已达标但无法继续执行的操作。 / Cancel an approved operation that cannot finish.
        #[pallet::call_index(7)]
        #[pallet::weight(Pallet::<T>::operation_weight())]
        pub fn cancel_execution(origin: OriginFor<T>, proposal_id: u128, _reason: Reason) -> DispatchResult {
            Self::retry_operation(ensure_signed(origin)?, proposal_id, None)
        }
    }

    impl<T: Config> Pallet<T> {
        /// 派生个人多签账户。 / Derive personal multi-signing account.
        ///
        /// 地址只依赖 creator_account_id 与 account_name,与管理员列表无关, / The address only depends on creator_account_id and account_name, and has nothing to do with the administrator list.
        /// 所以未来换管理员地址不变。 / Therefore, the administrator's address will remain unchanged in the future.
        pub fn derive_personal_account(
            creator_account_id: &T::AccountId,
            account_name: &[u8],
        ) -> Result<T::AccountId, DispatchError> {
            // 个人账户派生载荷由创建者的 32 字节公钥和账户名组成。 / The personal account payload consists of the creator's 32-byte public key and the account name.
            let encoded = creator_account_id.encode();
            ensure!(encoded.len() >= 32, Error::<T>::DerivedAccountDecodeFailed);
            let mut creator_32 = [0u8; 32];
            creator_32.copy_from_slice(&encoded[..32]);
            let digest = genesis::accounts::AccountKind::Personal {
                creator_account_id: &creator_32,
                account_name,
            }
            .derive(<T as frame_system::Config>::CC58Prefix::get());
            T::AccountId::decode(&mut &digest[..])
                .map_err(|_| Error::<T>::DerivedAccountDecodeFailed.into())
        }

        /// 校验管理员集合和用户输入的普通业务动态阈值。 / Check the general business dynamic threshold entered by the administrator collection and the user.
        pub(crate) fn ensure_admin_config(
            who: &T::AccountId,
            admins: &AdminsOf<T>,
            regular_threshold: u32,
        ) -> Result<u32, DispatchError> {
            let admins_len = admins.len() as u32;
            ensure!(admins_len >= 2, Error::<T>::InvalidAdminsLen);
            ensure!(
                admins_len <= <T as Config>::MaxPersonalAccountAdmins::get(),
                Error::<T>::InvalidAdminsLen
            );
            ensure!((1..=admins_len).contains(&regular_threshold), Error::<T>::InvalidThreshold);
            Self::ensure_unique_admins(admins)?;
            ensure!(
                admins.iter().any(|admin| &admin.account_id == who),
                Error::<T>::PermissionDenied
            );
            Ok(regular_threshold)
        }

        /// 将缺失的管理员姓、名规范化为“管理”“员”，授权字段保持账户不变。 / Standardize the missing administrator's surname and first name as "management" and "member", and keep the account unchanged in the authorization field.
        pub(crate) fn normalize_admins(admins: AdminsOf<T>) -> AdminsOf<T> {
            AdminsOf::<T>::truncate_from(
                admins
                    .into_inner()
                    .into_iter()
                    .map(Admin::normalize_names)
                    .collect(),
            )
        }

        pub(crate) fn ensure_unique_admins(admins: &AdminsOf<T>) -> Result<(), DispatchError> {
            use sp_std::collections::btree_set::BTreeSet;
            let mut seen = BTreeSet::new();
            for admin in admins.iter() {
                ensure!(!admin.family_name.is_empty(), Error::<T>::InvalidFamilyName);
                ensure!(!admin.given_name.is_empty(), Error::<T>::InvalidGivenName);
                ensure!(
                    seen.insert(admin.account_id.clone()),
                    Error::<T>::DuplicateAdmin
                );
            }
            Ok(())
        }

        /// 校验发起人 free 余额覆盖 amount + fee + ED,返回 (reserve_total = amount + fee, fee)。 / Check the initiator's free balance coverage amount + fee + ED, return (reserve_total = amount + fee, fee).
        pub(crate) fn ensure_proposer_can_afford(
            who: &T::AccountId,
            amount: BalanceOf<T>,
        ) -> Result<(BalanceOf<T>, BalanceOf<T>), DispatchError> {
            use sp_runtime::{traits::CheckedAdd, SaturatedConversion};
            let amount_u128: u128 = amount.saturated_into();
            let fee_u128 = genesis::core_const::calculate_onchain_fee(amount_u128);
            let fee: BalanceOf<T> = fee_u128.saturated_into();
            let reserve_total = amount
                .checked_add(&fee)
                .ok_or(Error::<T>::InsufficientAmount)?;
            let ed = T::Currency::minimum_balance();
            let required = reserve_total
                .checked_add(&ed)
                .ok_or(Error::<T>::InsufficientAmount)?;
            ensure!(
                T::Currency::free_balance(who) >= required,
                Error::<T>::InsufficientAmount
            );
            Ok((reserve_total, fee))
        }

    }
}
