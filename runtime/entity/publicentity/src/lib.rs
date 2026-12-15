//! 管理公权机构、账户、岗位及机构治理和注册局登记入口。 / Manage the registration entrance of public authorities, accounts, positions and institutional governance and registration bureaus.

#![cfg_attr(not(feature = "std"), no_std)]

/// 模块标识前缀，用于在 ProposalData 中区分不同业务模块，防止跨模块误解码。 / The module identification prefix is used to distinguish different business modules in ProposalData to prevent cross-module misunderstanding codes.
/// 长度 8 字节（`b"pub-mgmt"`）；实体、钱包及协议消费者的解码必须保持一致。 / Length 8 bytes (`b"pub-mgmt"`); the decoding of entities, wallets and protocol consumers must be consistent.
pub const MODULE_TAG: &[u8] = b"pub-mgmt";

pub use pallet::*;
pub mod add;
#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
pub mod benchmarks;
pub mod close;
pub mod creg;
pub mod institution;
mod name_index;
mod registration;
pub mod traits;
pub mod weights;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

use codec::{Decode, DecodeAll, Encode};
use engingcore::{
    types::{
        AuthorizationSubject, BusinessActionId, CidNumber, InstitutionCode, RoleCode, RoleSubject,
        VotePlanOf, VotingEngineKind,
    },
    CitizenIdentityReader as _, InternalVoteEngine, InternalVoteResultCallback, ProposalExecutionOutcome,
};
#[cfg(feature = "runtime-benchmarks")]
use frame_support::traits::UnixTime;
use frame_support::{
    ensure,
    pallet_prelude::*,
    traits::{Currency, ReservableCurrency},
    BoundedVec,
};
use frame_system::pallet_prelude::*;
use sp_std::prelude::*;
pub use traits::{
    AccountValidator, InstitutionCidQuery, InstitutionMultisigQuery, ProtectedSourceChecker,
    RegistryAuthority, ReservedAccountGuard,
};

pub use entitybase::{
    InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionGovernanceAction, InstitutionGovernanceProposal, InstitutionGovernanceResult,
    InstitutionPolicyAction, InstitutionRole,
    InstitutionRoleAuthorizationQuery, InstitutionRoleMutation, InstitutionRoleRegistration,
    InstitutionRoleStatus, LegalRepresentative, RolePermissionOperation, RolePermissionSpec,
};
pub use institution::role::{
    InstitutionAssignmentOf, InstitutionAssignmentsOf, InstitutionRoleOf,
    InstitutionRolesOf, ModuleTagOf, RoleCodeOf, RolePermissionsOf,
};
pub use institution::types::{
    AddInstitutionAccountAction, CloseInstitutionAction, CreateInstitutionAccount,
    InstitutionAccountInfo, InstitutionInfo, InstitutionInitialAccount, RegisteredInstitution,
};
pub use primitives::account_derive::{AccountKind, RESERVED_NAME_PAY, RESERVED_NAME_MAIN};

pub(crate) type BalanceOf<T> =
    <<T as pallet::Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;

    // 第2版补齐机构六名称；人员CID和统一实体前缀保持。 / Version 2 adds six institution names, retaining person CIDs and entity prefixes.
    const STORAGE_VERSION: StorageVersion = StorageVersion::new(2);

    #[pallet::config]
    pub trait Config: frame_system::Config + engingcore::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        type Currency: Currency<Self::AccountId> + ReservableCurrency<Self::AccountId>;

        /// 即使声明的账户余额为零，也要登记其收款别名。 / Register a receive alias even for a declared account with zero balance.
        type OnAccountRegistered: frame_support::traits::OnNewAccount<Self::AccountId> + Get<Weight>;

        /// 内部投票引擎 / Internal voting engine
        type InternalVoteEngine: engingcore::InternalVoteEngine<Self::AccountId>;

        type GovernmentAppointments: crate::institution::government_appointments::GovernmentAppointments<Self::AccountId>;

        /// 兄弟机构 CID 查询入口，用于禁止同一 CID 在私权模块重复登记。 / Query the sibling institution module's CIDs to prevent duplicate registration of the same CID in the private-institution module.
        type SiblingInstitutionQuery: InstitutionCidQuery<CidNumberOf<Self>>;

        /// 完整 CID 的顶层业务能力策略；未知能力必须拒绝。 / Top-level business-capability policy for a complete CID; reject unknown capabilities.
        type InstitutionCapabilityPolicy: entitybase::InstitutionCapabilityPolicy;

        type AccountValidator: AccountValidator<Self::AccountId>;
        type ReservedAccountChecker: ReservedAccountGuard<Self::AccountId>;
        type ProtectedSourceChecker: ProtectedSourceChecker<Self::AccountId>;
        type InstitutionAsset: primitives::institution_asset::InstitutionAsset<Self::AccountId>;
        /// 操作机构账户关系查询；非零初始余额只能由同一 actor CID 的明确账户出资。 / Account relationship inquiry of operating institutions; non-zero initial balance can only be funded by a clear account of the same actor CID.
        type InstitutionQuery: entitybase::InstitutionMultisigQuery<Self::AccountId>;
        /// 投票回调中的链上交易费统一执行器。 / The on-chain transaction fee unified actuator in the voting callback.
        type OnchainFeeCharger: primitives::fee_policy::OnchainFeeCharger<
            Self::AccountId,
            BalanceOf<Self>,
        >;
        /// 注册局登记授权校验入口。 / Registration and authorization verification entrance of the registry.
        ///
        /// 依据注册局岗位、业务权限与目标机构辖区校验签名人。 / Validate the signer against the registrar role, business permissions, and the target institution's jurisdiction.
        type RegistryAuthority: RegistryAuthority<Self::AccountId>;

        #[pallet::constant]
        type MaxRoleEntries: Get<u32>;

        #[pallet::constant]
        type MaxCidNumberLength: Get<u32>;

        /// 机构全称与机构账户名共用的最大字节长度。 / The maximum byte length shared by the full name of the institution and the account name of the institution.
        #[pallet::constant]
        type MaxAccountNameLength: Get<u32>;

        /// runtime 为单个机构自动生成的协议账户数量上限。 / Runtime is the maximum number of protocol accounts automatically generated by a single institution.
        #[pallet::constant]
        type MaxInstitutionAccounts: Get<u32>;

        type WeightInfo: crate::weights::WeightInfo;
    }

    pub type CidNumberOf<T> = BoundedVec<u8, <T as Config>::MaxCidNumberLength>;
    pub type AccountNameOf<T> = BoundedVec<u8, <T as Config>::MaxAccountNameLength>;
    /// 「新增机构自定义命名账户」提案(call 7 `propose_add_institution_account`)的待新增账户名列表。 / A list of account names to be added in the proposal of "New Institution Custom Named Account" (call 7 `propose_add_institution_account`).
    pub type InstitutionAccountNamesOf<T> =
        BoundedVec<AccountNameOf<T>, <T as Config>::MaxInstitutionAccounts>;
    /// 机构创建时用户输入的账户初始余额列表项。 / The list of the initial balance of the account entered by the user when the institution was created.
    pub type InstitutionInitialAccountOf<T> =
        InstitutionInitialAccount<AccountNameOf<T>, BalanceOf<T>>;
    /// 机构创建时用户输入的账户初始余额列表。 / The list of account initial balance entered by the user when the institution was created.
    pub type InstitutionInitialAccountsOf<T> =
        BoundedVec<InstitutionInitialAccountOf<T>, <T as Config>::MaxInstitutionAccounts>;
    /// 机构注册交易中保存的已派生账户项。 / Derived account items saved in institutional registration transactions.
    pub type CreateInstitutionAccountOf<T> = CreateInstitutionAccount<
        AccountNameOf<T>,
        <T as frame_system::Config>::AccountId,
        BalanceOf<T>,
    >;
    /// 机构注册交易中保存的已派生账户列表。 / A list of derived accounts saved in institutional registration transactions.
    pub type CreateInstitutionAccountsOf<T> =
        BoundedVec<CreateInstitutionAccountOf<T>, <T as Config>::MaxInstitutionAccounts>;
    /// 机构级信息(链上最小集)。 / Institution-level information (the smallest set on the chain).
    pub type InstitutionInfoOf<T> = InstitutionInfo<
        BlockNumberFor<T>,
        AccountNameOf<T>,
        CidNumberOf<T>,
    >;
    /// 机构账户信息。 / Institutional account information.
    pub type InstitutionAccountInfoOf<T> = InstitutionAccountInfo<
        <T as frame_system::Config>::AccountId,
        BalanceOf<T>,
        BlockNumberFor<T>,
    >;
    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// CID 机构登记反向索引：account_id -> { cid_number, nonce } / CID institutional registration reverse index: account_id -> { cid_number, nonce }
    #[pallet::storage]
    #[pallet::getter(fn account_registered_cid)]
    pub type AccountRegisteredCid<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        T::AccountId,
        RegisteredInstitution<CidNumberOf<T>, AccountNameOf<T>>,
        OptionQuery,
    >;

    /// 机构级信息(链上最小集)：key 为 cid_number。 / Institution-level information (the smallest set on the chain): key is cid_number.
    ///
    /// 只保存全国可见的机构身份事实:名称(仅公权)、机构码与创建块号。 / Only keep the identity facts of the institution visible throughout the country: name (public rights only), institution code and creation block number.
    /// 主账户/公民付账户由 (cid_number, 保留名) 派生且常驻 InstitutionAccounts,不在此重复; / The main account / Citizen Pay account is derived from (cid_number, reserved name) and resides in InstitutionAccounts, which is not repeated here;
    /// 机构治理阈值由 `InstitutionGovernanceThresholds` 保存。建案时冻结岗位任职和阈值。 / Institutional governance thresholds are saved by `InstitutionGovernanceThresholds`. When the case is established, the position and threshold are frozen.
    #[pallet::storage]
    #[pallet::getter(fn institution_of)]
    pub type Institutions<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, InstitutionInfoOf<T>, OptionQuery>;

    #[pallet::storage]
    pub type InstitutionNameCounts<T: Config> =
        StorageMap<_, Blake2_128Concat, entitybase::institution_name::NameKey, u32, ValueQuery>;

    #[pallet::storage]
    pub type InstitutionNameIndex<T: Config> =
        StorageValue<_, entitybase::institution_name::IndexProgress<CidNumberOf<T>>, ValueQuery>;

    /// 机构登记归属，由成功登记交易写入。 / Registry ownership established by a successful registration.
    #[pallet::storage]
    pub type InstitutionRegistrarByCid<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, CidNumberOf<T>, OptionQuery>;

    #[pallet::storage]
    #[pallet::unbounded]
    pub type GovernmentOfficeCases<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, CidNumberOf<T>, Blake2_128Concat, RoleCodeOf,
        crate::institution::government_appointments::OfficeCase, OptionQuery,
    >;

    #[pallet::storage]
    pub type GovernmentOfficeVoteById<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, (CidNumberOf<T>, RoleCodeOf), OptionQuery>;

    #[pallet::storage]
    pub type GovernmentOfficeTerms<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, (CidNumberOf<T>, RoleCodeOf), Blake2_128Concat, CidNumberOf<T>, u8, ValueQuery,
    >;

    #[pallet::storage]
    pub type GovernmentResidenceQualifications<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, CidNumberOf<T>, Blake2_128Concat, Option<[u8; 2]>, u8, ValueQuery,
    >;


    /// 受保护任职动作的版本，识别离任后再次任职。 / Appointment revision distinguishing a subsequent appointment of the same person.
    #[pallet::storage]
    pub type AppointmentRevision<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u64, ValueQuery>;

    /// 总统府首次法代任职是否已完成。 / Whether the first Presidential Office representative has been initialized.
    #[pallet::storage]
    pub type PresidentialOfficeInitialized<T: Config> = StorageValue<_, bool, ValueQuery>;

    /// 已执行的共同签署配置版本。 / Revision of applied jointly signed configuration.
    #[pallet::storage]
    pub type ConfigurationRevision<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u64, ValueQuery>;

    /// 机构治理所用阈值，建立投票时冻结。 / The threshold used in institutional governance is frozen when voting is established.
    #[pallet::storage]
    #[pallet::getter(fn institution_governance_threshold)]
    pub type InstitutionGovernanceThresholds<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u32, OptionQuery>;

    /// 机构岗位目录：同一个 `role_code` 只在本机构 CID 内唯一。 / Institutional job directory: The same `role_code` is only unique in the CID of this institution.
    #[pallet::storage]
    #[pallet::getter(fn institution_role_of)]
    pub type InstitutionRoles<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        crate::institution::role::RoleCodeOf,
        crate::institution::role::InstitutionRoleOf<T>,
        OptionQuery,
    >;

    /// 按机构和岗位保存人员 CID、任期及任职来源。 / Save personnel CID, term of office and source of service by institution and position.
    #[pallet::storage]
    #[pallet::getter(fn institution_role_assignments)]
    pub type InstitutionRoleAssignments<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        crate::institution::role::RoleCodeOf,
        crate::institution::role::RoleAssignmentsOf<T>,
        ValueQuery,
    >;

    /// 机构岗位原生业务权限；岗位改名不改变权限，普通政策可原子替换。 / Native business permissions for institution roles; renaming a role does not change its permissions, and ordinary policies may replace them atomically.
    #[pallet::storage]
    #[pallet::getter(fn institution_role_permissions)]
    pub type InstitutionRolePermissions<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        crate::institution::role::RoleCodeOf,
        crate::institution::role::RolePermissionsOf<T>,
        ValueQuery,
    >;

    /// 每个机构单调递增的动态岗位码 nonce。 / The monotonically increasing dynamic post code of each institution is nonce.
    /// 仅分配新动态岗位时推进；权限、任职及阈值直接参与机构状态指纹。 / Only promote when assigning new dynamic positions; authority, position and threshold directly participate in the status fingerprint of the institution.
    #[pallet::storage]
    #[pallet::getter(fn institution_role_nonce)]
    pub type InstitutionRoleNonce<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u64, ValueQuery>;

    /// 机构内全部历史已用岗位码；岗位删除后永久保留。 / All history in the institution has used the job code; the position will be permanently retained after it is deleted.
    #[pallet::storage]
    #[pallet::getter(fn used_role_code)]
    pub type UsedRoleCodes<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        crate::institution::role::RoleCodeOf,
        bool,
        ValueQuery,
    >;

    /// 机构账户表：(cid_number, account_name) -> 账户地址与激活状态。 / Institution account table: (cid_number, account_name) -> account address and activation status.
    #[pallet::storage]
    #[pallet::getter(fn institution_account_of)]
    pub type InstitutionAccounts<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        AccountNameOf<T>,
        InstitutionAccountInfoOf<T>,
        OptionQuery,
    >;

    /// 公权机构多签当前进行中的关闭提案 ID（防止并发注销提案）。 / The active closure-proposal ID for a public institution's multisig account, preventing concurrent deregistration proposals.
    /// 发起 propose_close 时写入，execute_close 成功或执行失败后清除。 / Write when initiating propose_close, and clear after execution_close is successful or failed.
    /// PendingCloseProposal 分两份:个人侧在 personal 自持, / PendingCloseProposal is divided into two copies: personal side in personal self-holding,
    /// 机构侧由本表承载,作用域为公权机构多签账户。 / The institutional side is supported by this table, and the scope is the multi-signing account of the public authority institution.
    #[pallet::storage]
    #[pallet::getter(fn institution_pending_close)]
    pub type InstitutionPendingClose<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, u128, OptionQuery>;

    /// 公权机构当前进行中的新增账户提案 ID（防止并发新增提案）。 / The active account-addition proposal ID for a public institution, preventing concurrent addition proposals.
    /// 与关闭账户的 `InstitutionPendingClose` 对称,但新增账户在落库前无账户地址可作键, / It is symmetrical with the `InstitutionPendingClose` of the closed account, but there is no account address to be used as a key before the new account is settled.
    /// 故按机构 CID 号锁定:同一机构同一时刻只允许一笔进行中的新增账户提案。 / Therefore, according to the CID number of the institution pinned: only one new account proposal in progress is allowed at the same time in the same institution.
    /// 发起 propose_add 时写入,执行成功、否决或执行失败终态后清除。 / Write when initiating propose_add, and clear after successful execution, veto or failure of execution.
    #[pallet::storage]
    #[pallet::getter(fn institution_pending_add)]
    pub type InstitutionPendingAdd<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u128, OptionQuery>;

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
        /// 机构关闭提案已发起。 / The proposal to close the institution has been launched.
        InstitutionCloseProposed {
            proposal_id: u128,
            account_id: T::AccountId,
            proposer_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
        },
        /// 机构关闭投票已提交。 / The institutional closure vote has been submitted.
        InstitutionCloseVoteSubmitted {
            proposal_id: u128,
            who: T::AccountId,
            approve: bool,
        },
        /// 机构关闭成功(投票通过,余额转出)。 / The institution was successfully closed (the vote was passed, and the balance was transferred out).
        InstitutionClosed {
            proposal_id: u128,
            account_id: T::AccountId,
            fee_payer: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 机构关闭执行失败。 / The execution of the institution shutdown failed.
        InstitutionCloseExecutionFailed {
            proposal_id: u128,
            account_id: T::AccountId,
        },
        /// 机构注册创建成功：机构和账户均已登记。 / Institution registration has been created successfully: both the institution and the account have been registered.
        InstitutionCreated {
            cid_number: CidNumberOf<T>,
            main_account: T::AccountId,
            account_count: u32,
            initial_total: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 已完成的业务结果原子更新机构岗位、任职和法定代表人。 / A completed business outcome atomically updates institution roles, appointments, and the legal representative.
        InstitutionGovernanceApplied {
            cid_number: CidNumberOf<T>,
            role_mutations: u32,
            assignment_changes: u32,
            legal_representative_updated: bool,
            result_source_ref: crate::institution::role::AssignmentSourceRefOf,
        },
        /// 机构内部治理提案已创建，后续由内部投票引擎计票和回调执行。 / The internal governance proposal of the institution has been created, and the follow-up will be counted and implemented by the internal voting engine.
        InstitutionGovernanceProposed {
            proposal_id: u128,
            cid_number: CidNumberOf<T>,
            proposer_account_id: T::AccountId,
        },
        /// 注册局已完成机构岗位和人员任职登记。 / The Registry has completed the registration of institutional positions and personnel.
        InstitutionRolesRegistered {
            cid_number: CidNumberOf<T>,
            submitter: T::AccountId,
        },
        /// 机构信息(全称/简称)已更新。 / The institutional information (full name/abbreviation) has been updated.
        InstitutionInfoUpdated {
            cid_number: CidNumberOf<T>,
            full_name: AccountNameOf<T>,
            short_name: AccountNameOf<T>,
            full_name_zh: AccountNameOf<T>,
            short_name_zh: AccountNameOf<T>,
            full_name_en: AccountNameOf<T>,
            short_name_en: AccountNameOf<T>,
            submitter: T::AccountId,
        },
        /// 机构新增账户提案已发起,后续由内部投票引擎计票和回调执行。 / The agency's new account proposal has been launched, followed by the internal voting engine counting and callback.
        InstitutionAccountAddProposed {
            proposal_id: u128,
            cid_number: CidNumberOf<T>,
            proposer_account_id: T::AccountId,
        },
        /// 已给存量机构新增账户(投票通过,finalizer 落库)。 / An account has been added to the inventory institution (voted, finalizer is deposited).
        InstitutionAccountAdded {
            cid_number: CidNumberOf<T>,
            account_name: AccountNameOf<T>,
            account_id: T::AccountId,
            submitter: T::AccountId,
        },
        /// 机构新增账户执行失败。 / The execution of the new account of the institution failed.
        InstitutionAddAccountExecutionFailed {
            proposal_id: u128,
            cid_number: CidNumberOf<T>,
        },
        /// 政策已建案，不代表表决通过或执行完成。 / The policy has been established, but it does not mean that the vote is passed or the implementation is completed.
        InstitutionPolicyProposed {
            proposal_id: u128,
            cid_number: CidNumberOf<T>,
            proposer_account_id: T::AccountId,
        },
        /// 原生权限及共同阈值已在同一存储事务内应用。 / Native permissions and common thresholds have been applied in the same storage transaction.
        InstitutionPolicyApplied {
            proposal_id: u128,
            cid_number: CidNumberOf<T>,
            permission_changes: u32,
            threshold: u32,
        },
        InstitutionRegistered {
            cid_number: CidNumberOf<T>,
            registrar_cid_number: CidNumberOf<T>,
            submitter: T::AccountId,
        },
        InstitutionConfigured {
            cid_number: CidNumberOf<T>,
            revision: u64,
            reference: [u8; 32],
        },

    }

    #[pallet::error]
    pub enum Error<T> {
        /// 参数不完整 / Incomplete parameters
        IncompleteParameters,
        /// 账户非法 / The account is illegal
        InvalidAccount,
        /// 账户为制度保留账户，不允许注册 / The account is reserved for the system, and registration is not allowed.
        AccountReserved,
        /// 账户已存在（已初始化） / The account already exists (initialized)
        AccountAlreadyExists,
        /// 保留已退役错误的编码位置。 / Keep the wrong coding position that has been retired.
        Reserved4,
        /// 保留已退役错误的编码位置。 / Keep the wrong coding position that has been retired.
        Reserved5,
        /// 保留已退役错误的编码位置。 / Keep the wrong coding position that has been retired.
        Reserved6,
        /// 阈值不合法 / The threshold is illegal.
        InvalidThreshold,
        /// 金额不足 / Insufficient amount
        InsufficientAmount,
        /// 初始余额非零时缺少明确资金账户。 / When the initial balance is not zero, there is no clear fund account.
        FundingAccountRequired,
        /// 初始余额为零时不得携带无实际用途的资金账户。 / A zero initial balance must not carry a funding account that serves no actual purpose.
        UnexpectedFundingAccount,
        /// 资金账户不属于操作机构或不允许执行机构创建入金。 / The funding account does not belong to the acting institution or is not permitted to fund institution creation.
        InvalidFundingAccount,
        /// 创建金额低于最小门槛 / The amount of creation is below the minimum threshold.
        CreateAmountBelowMinimum,
        /// 机构账户初始余额低于最小门槛 / The initial balance of the institutional account is below the minimum threshold.
        AccountInitialAmountBelowMinimum,
        /// 注销时账户余额低于最小门槛 / The account balance is lower than the minimum threshold at the time of cancellation.
        CloseBalanceBelowMinimum,
        /// 权限不足 / Insufficient authority
        PermissionDenied,
        /// 注册局无权登记目标机构 / The Registry has no authority to register the target institution.
        RegistryAuthorityDenied,
        /// 保留已退役错误的编码位置。 / Keep the wrong coding position that has been retired.
        Reserved17,
        /// 保留已退役错误的编码位置。 / Keep the wrong coding position that has been retired.
        Reserved18,
        /// 机构账户须使用支持的公权或私权法人机构码。 / The institutional account must use the supported public or private legal institution code.
        /// 非法人必须由 CID 上层按所属法人归属显式路由。 / The unincorporated person must be explicitly routed by the upper layer of CID according to the affiliation of the legal person to which they belong.
        InvalidInstitutionCode,
        /// 多签账户不存在 / The multi-sign account does not exist.
        AccountNotFound,
        /// 注销收款账户非法（不允许等于 account_id） / It is illegal to cancel the collection account (not allowed equal to account_id)
        InvalidBeneficiary,
        /// 资金转出源地址受保护，不允许转出 / The source address of the fund transfer is protected and is not allowed to be transferred out.
        ProtectedSource,
        /// CID ID 重复登记 / CID ID duplicate registration
        CidAlreadyRegistered,
        /// CID ID 为空 / CID ID is empty
        EmptyCidNumber,
        /// CID 号格式或机构码家族非法 / CID number format or institution code family is illegal
        InvalidCidNumber,
        /// 目标机构不存在。 / The target institution does not exist.
        InstitutionNotFound,
        /// 镇行政区机构必须携带 3 字节 town_code,非镇行政区机构必须为空。 / Town administrative institutions must carry a 3-byte town_code, and non-town administrative institutions must be empty.
        InvalidTownCode,
        /// 无法将派生地址转换为账户ID / Unable to convert the derived address into account ID
        DerivedAccountDecodeFailed,
        /// 账户仍有保留余额，不允许注销 / The account still has a reserved balance and is not allowed to cancel.
        ReservedBalanceRemaining,
        /// nonce 已耗尽 / Nonce has been exhausted
        NonceOverflow,
        /// runtime 配置不合法 / Runtime configuration is illegal
        InvalidRuntimeConfig,
        /// 提案业务数据未找到 / The business data of the proposal was not found.
        ProposalActionNotFound,
        /// 转账失败 / Transfer failed
        TransferFailed,
        /// 管理员非本提案管理员 / The administrator is not the administrator of this proposal.
        UnauthorizedAdmin,
        /// 机构账户名为空 / The account name of the institution is empty
        EmptyAccountName,
        /// 法定代表人公开姓名为空 / The public name of the legal representative is empty.
        EmptyLegalRepresentativeName,
        /// 法定代表人公民 CID 为空 / Legal representative citizen CID is empty
        EmptyLegalRepresentativeCidNumber,
        /// 机构级创建缺少主账户 / Organization-level creation lacks main account
        MissingMainAccount,
        /// 机构级创建缺少公民付账户 / Institution-level creation is missing Citizen Pay account
        MissingPayAccount,
        /// 机构级创建账户名重复 / Agency-level creation account name duplicate
        DuplicateAccountName,
        /// 机构已经存在 / The institution already exists.
        InstitutionAlreadyExists,
        /// propose_close 校验:仅机构地址可走本入口(个人地址转 personal)。 / propose_close verification: Only the institutional address can go to this entrance (personal address to personal).
        NotInstitutionAccount,
        /// 机构账户列表为空 / The list of institutional accounts is empty.
        EmptyInstitutionAccounts,
        /// 机构账户数量超过上限 / The number of institutional accounts exceeds the upper limit.
        TooManyInstitutionAccounts,
        /// 初始余额累计溢出 / Cumulative overflow of the initial balance
        InitialAmountOverflow,
        /// 手续费扣取失败 / Failed to deduct the handling fee
        FeeWithdrawFailed,
        /// 注销后转账金额低于 ED / The transfer amount after cancellation is lower than ED
        CloseTransferBelowED,
        /// 该多签账户已有进行中的关闭提案，不允许重复发起 / The multi-signing account has an ongoing closure proposal, and repeated launch is not allowed.
        CloseAlreadyPending,
        /// 该机构已有进行中的新增账户提案，不允许重复发起 / The agency has a new account proposal in progress, and repeated launch is not allowed.
        AddAlreadyPending,
        /// 账户名占用保留角色名（"主账户"/"公民付账户" 必须走 Role::Main/Fee， / The account name occupies the reserved role name ("main account"/" Citizen Pay account" must go to Role::Main/Fee,
        /// 禁止作为 Role::Named 的自定义命名参数） / It is forbidden to use as a custom naming parameter for Role::Named)
        ReservedAccountName,
        /// sr25519 签名长度必须恰好为 64 字节 / Sr25519 The signature length must be exactly 64 bytes.
        MalformedSignature,
        /// 创世写入的封存公权机构永不可注销关闭 / The sealed public authority institution written in Genesis must never be canceled and closed.
        CannotCloseProtectedInstitution,
        /// 治理机构(国家储委会/省储委会/省储行)永不可注销关闭 / Governance institutions (National Reserve Commission/Provincial Reserve Bank/Provincial Reserve Bank) can never be canceled and closed.
        CannotCloseGovernance,
        /// 机构创建必须至少定义一个岗位。 / At least one position must be defined for the creation of an institution.
        InstitutionRolesEmpty,
        /// 机构创建必须至少绑定一条管理员任职。 / The creation of an institution must bind at least one administrator.
        InstitutionAssignmentsEmpty,
        /// 岗位所属 CID 与创建目标不一致。 / The CID to which the position belongs is inconsistent with the creation target.
        RoleCidMismatch,
        /// 岗位代码为空或超过边界。 / The job code is empty or exceeds the boundary.
        InvalidRoleCode,
        /// 岗位名称为空。 / The job title is empty.
        InvalidRoleName,
        /// 初始岗位必须直接处于有效状态。 / The initial position must be directly in a valid state.
        InitialRoleMustBeActive,
        /// 同一机构内岗位代码重复。 / Duplicate job codes in the same institution.
        DuplicateRoleCode,
        /// 同一机构内岗位名称重复；同名席位必须归属于同一个岗位码。 / The job name in the same institution is duplicated; the seat of the same name must belong to the same job code.
        DuplicateRoleName,
        /// 任职所属 CID 与创建目标不一致。 / The CID to which the position belongs is inconsistent with the creation target.
        AssignmentCidMismatch,
        /// 任职来源与当前写入流程不一致。 / The source of employment is inconsistent with the current writing process.
        InvalidAssignmentSource,
        /// 初始任职必须直接处于有效状态。 / The initial position must be directly in a valid state.
        InitialAssignmentMustBeActive,
        /// 任职引用的岗位不存在。 / The position cited does not exist.
        AssignmentRoleNotFound,
        /// 必须设置任期的岗位没有合法任期。 / Positions that must have a term of office do not have a legal term of office.
        InvalidAssignmentTerm,
        /// 无任期岗位携带了任期值。 / Non-term positions carry tenure values.
        UnexpectedAssignmentTerm,
        /// 同一人员 CID 在同一岗位存在重复任职。 / The same person CID has duplicate positions in the same position.
        DuplicateAssignment,
        /// 初始岗位没有任何管理员任职。 / There is no administrator in the initial position.
        RoleHasNoAssignment,
        /// 一组岗位任职记录超过机构处理上限。 / The service record of a group of positions exceeds the upper limit of institutional processing.
        TooManyInstitutionAssignments,
        /// 治理结果的机构CID或机构码不匹配。 / The institutional CID or institutional code of the governance result does not match.
        InvalidAssignmentResultInstitution,
        /// 保留既有治理错误编码；现行任职按人员CID校验。 / Keep the existing governance error code; check the current position according to personnel CID.
        InvalidAssignmentResultAdmins,
        /// 任职人数违反岗位定义或协议要求的席位范围。 / The number of people in office violates the job definition or the scope of seats required by the agreement.
        FixedRoleSeatsMismatch,
        /// 治理结果缺少投票、选举或任命追溯引用。 / There is a lack of retroactive references to voting, elections or appointments for governance results.
        AssignmentSourceRefEmpty,
        /// 治理结果没有岗位、任职或法定代表人变化。 / There is no change in the position, position or legal representative in the results of governance.
        GovernanceResultEmpty,
        /// 单次治理结果包含的岗位或任职变化超过机构上限。 / The changes in positions or positions included in a single governance result exceed the upper limit of the institution.
        TooManyGovernanceChanges,
        /// 同一治理结果重复提交同一个岗位定义。 / The same governance result is repeatedly submitted to the same job definition.
        DuplicateGovernanceRoleChange,
        /// 同一治理结果重复提交同一个岗位任职集合。 / The same governance result is repeatedly submitted to the same position.
        DuplicateGovernanceAssignmentChange,
        /// 89 个受保护创世机构的岗位定义不可由运行期业务修改。 / The job definition of 89 protected creation institutions cannot be modified by the operation period business.
        FixedRoleDefinitionImmutable,
        /// 已停用岗位仍有有效任职。 / There are still valid positions that have been decommissioned.
        InactiveRoleHasAssignments,
        /// 法定成员机构缺少唯一指定成员岗位，或该岗位已被停用。 / The statutory member institution lacks the only designated member position, or the position has been deactivated.
        RequiredMemberRoleMissing,
        /// 法定成员岗位名称不符合永久规格。 / The job title of the legal member does not meet the permanent specifications.
        RequiredMemberRoleNameMismatch,
        /// 法定成员岗位及 admins 人数超出永久区间。 / The number of legal member positions and admins exceeds the permanent range.
        RequiredMemberCountOutOfRange,
        /// 辅助岗位引入了法定成员岗位之外的管理员账户。 / The auxiliary position introduces administrator accounts other than the legal member position.
        NonMemberAdminForbidden,
        /// 机构治理提案载荷为空或不能解码。 / The institution-governance proposal payload is empty or cannot be decoded.
        InvalidInstitutionGovernanceAction,
        /// 动态链上岗位必须至少绑定一项真实原生权限。 / Dynamic on-chain positions must bind at least one real native permission.
        RolePermissionsEmpty,
        /// 岗位权限字段或模块标签非法。 / The job permission field or module label is illegal.
        InvalidRolePermission,
        /// 同一岗位重复提交相同业务权限。 / Repeatedly submit the same business permission for the same position.
        DuplicateRolePermission,
        /// 单个岗位权限数量超过协议上限。 / The number of permissions for a single position exceeds the upper limit of the agreement.
        TooManyRolePermissions,
        /// 目标权限超出完整 CID 的顶层业务能力。 / The target permission exceeds the top-level business capability of the complete CID.
        InstitutionCapabilityDenied,
        /// 动态岗位 nonce 已耗尽。 / Dynamic position nonce has been exhausted.
        RoleNonceOverflow,
        /// 有限次碰撞重试后仍无法生成未使用岗位码。 / After a limited collision retry, the unused post code still cannot be generated.
        RoleCodeGenerationExhausted,
        /// 签名前读取的机构状态已变化，须刷新后重签。 / The institution state read before signing has changed; refresh it and sign again.
        StaleRegistrationState,
        /// 保留退役登记动作的错误编码；现行登记直接使用岗位与任职载荷。 / Retain the error code of the retirement registration action; the current registration directly uses the post and service payload.
        InvalidRegistrationAction,
        /// 保留退役登记错误编号。 / Reserved former registration error index.
        ReservedRegistrationError,
        /// 当前机构业务尚未配置投票阈值。 / The institution has no voting threshold for the current business action.
        MissingInitialConfiguration,
        /// 成立后的岗位定义和权限变化须走机构自身治理。 / Changes in job definition and authority after establishment shall be governed by the institution itself.
        RegistrationRoleChangeDenied,
        /// 人员 CID 类型或当前钱包绑定不符合任职条件。 / The personnel CID type or current wallet binding is not eligible for the position.
        InvalidAssignmentPerson,
        /// 固定机构或非动态岗位不能通过普通原生政策修改。 / Ordinary native policies cannot modify fixed institutions or nondynamic roles.
        InstitutionPolicyDenied,
        /// 政策签名固定的原机构状态已变化，禁止重定向执行。 / The original institution state fixed by the policy signature has changed; execution must not be redirected.
        StalePolicyState,
        InstitutionNameIndexBuilding,
        InstitutionNameInUse,
    }

    /// 提案操作类型标记：存储在 ProposalData 的第一个字节。 / Proposal operation type tag: the first byte stored in ProposalData.
    /// ACTION = 1 永久保留空位,不复用。 / ACTION = 1 Keep the empty space permanently and will not be reused.
    pub const ACTION_CLOSE: u8 = 2;
    pub const ACTION_GOVERNANCE: u8 = 3;
    /// 新增账户提案:仅用于 ProposalData 内部 finalizer 路由,与投票授权用的 / New account proposal: only used for ProposalData internal finalizer routing, and voting authorization
    /// BusinessActionId(复用 `ACTION_INSTITUTION_CLOSE` 账户生命周期能力)相互正交。 / BusinessActionId (reuse `ACTION_INSTITUTION_CLOSE` account lifecycle capability) is orthogonal to each other.
    pub const ACTION_ADD_ACCOUNT: u8 = 4;
    /// 普通原生政策业务载荷，旧分支编码保持不变。 / Ordinary native policy business load, the old branch code remains unchanged.

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_idle(_: BlockNumberFor<T>, remaining_weight: Weight) -> Weight {
            Self::backfill_names(remaining_weight)
        }
    }

    #[pallet::extra_constants]
    impl<T: Config> Pallet<T> {
        /// 普通机构岗位总量，包含固定LR；固定机构仍按其原制度。 / The total number of positions in ordinary institutions, including fixed LR; fixed institutions are still in accordance with their original system.
        #[pallet::constant_name(MaxPolicyRoles)]
        fn max_policy_roles() -> u32 {
            entitybase::institution_governance::MAX_POLICY_ROLES.min(T::MaxRoleEntries::get())
        }
        /// 普通机构原生权限总量，不包含任何OnChina本地权限。 / The total amount of native permissions of ordinary institutions does not include any OnChina local permissions.
        #[pallet::constant_name(MaxPolicyPermissions)]
        fn max_policy_permissions() -> u32 {
            entitybase::institution_governance::MAX_POLICY_PERMISSIONS
        }
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        // 注意：call_index 取值属于链上 ABI，必须保持稳定。 / NOTE: `call_index` values are the on-chain ABI and must remain stable.

        // call_index = 0 永久保留空位,不复用 / call_index = 0 Permanently keep the empty space and do not reuse

        // call_index = 5 永久关闭旧普通机构直写创建入口；恢复创建时必须使用新的 / call_index = 5 Permanently close the direct writing creation entrance of the old ordinary institution; a new one must be used when restoring creation.
        // 新登记使用 call 12，保留旧调用索引。 / Direct registration uses call 12 and preserves the old call index.

        /// 注册局专员直接登记机构，初始化状态在同一笔交易提交。 / A registry officer directly registers the institution and its initial state.
        #[pallet::call_index(12)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::register_institution()
            .saturating_add(T::DbWeight::get().reads_writes(30, 6))
            .saturating_add(Weight::from_parts(50_000_000, 80_000)))]
        #[frame_support::transactional]
        pub fn register_institution(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            registration: entitybase::institution_governance::NewInstitutionRegistration,
            actor_cid_number: CidNumberOf<T>,
            actor_role_code: super::institution::role::RoleCodeOf,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            Self::register_new_institution(registrar, cid_number, registration, actor_cid_number, actor_role_code)
        }

        /// 注册局更新机构全称/简称(链是机构信息唯一真源)。 / The full name/abbreviated name of the registry update agency (the chain is the only true source of institutional information).
        /// 机构码/CID/省市码物理编码在 CID 里,不可改故不作为参数。 / The physical code of the institution code/CID/provincial code is in CID and cannot be changed, so it is not used as a parameter.
        // 原机构钱包轮换调用 10 已退役。 / The original institutional wallet rotation call 10 has been retired.
        #[pallet::call_index(6)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::update_institution_info()
            .saturating_add(T::DbWeight::get().reads_writes(27, 12))
            .saturating_add(Weight::from_parts(50_000_000, 80_000)))]
        #[frame_support::transactional]
        #[allow(clippy::too_many_arguments)]
        pub fn update_institution_info(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            full_name: AccountNameOf<T>,
            short_name: AccountNameOf<T>,
            full_name_zh: AccountNameOf<T>,
            short_name_zh: AccountNameOf<T>,
            full_name_en: AccountNameOf<T>,
            short_name_en: AccountNameOf<T>,
            actor_cid_number: Vec<u8>,
            actor_role_code: Vec<u8>,
        ) -> DispatchResult {
            let submitter = ensure_signed(origin)?;
            crate::institution::maintain::do_update_institution_info::<T>(
                submitter,
                cid_number,
                full_name,
                short_name,
                full_name_zh,
                short_name_zh,
                full_name_en,
                short_name_en,
                actor_cid_number,
                actor_role_code,
            )
        }

        /// 发起"给已存在机构新增自定义命名账户"提案。 / Launch the proposal of "adding custom named accounts to existing institutions".
        ///
        /// 与关闭账户完全对称:授权改为本机构自身(`build_institution_vote_plan` 校验 / Completely symmetrical with the closed account: the authorization is changed to the institution itself (`build_institution_vote_plan` verification
        /// 人员 CID 的有效任职与岗位业务权限),发起时派生+校验并冻结进提案载荷, / The effective position and job business authority of personnel CID), derive + verify and freeze the proposal load at the time of initiation,
        /// 内部投票通过后由 `add::execute_institution_add_account_with_finalizer` 落库。 / After the internal vote is passed, it will be released by `add::execute_institution_add_account_with_finalizer`.
        #[pallet::call_index(7)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::add_institution_account())]
        pub fn propose_add_institution_account(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            account_names: InstitutionAccountNamesOf<T>,
            proposer_role_code: RoleCodeOf,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            crate::add::do_propose_add_institution_account::<T>(
                who,
                cid_number,
                account_names,
                proposer_role_code,
            )
        }

        /// 本机构指定岗位任职人发起机构内部治理提案。 / The person in the designated position of the institution initiates the internal governance proposal of the institution.
        ///
        /// 本入口只允许治理 `actor_cid_number == cid_number` 的本机构；注册局替 / This entrance only allows the institution that governs `actor_cid_number == cid_number`; the registry replaces
        /// 目标机构登记任职必须走 `register_institution_roles`。 / The registered position and position of the target institution must follow `register_institution_roles`.
        #[pallet::call_index(8)]
        #[pallet::weight(Pallet::<T>::governance_weight(&cid_number, &action))]
        #[allow(clippy::too_many_arguments)]
        pub fn propose_institution_governance(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            action: InstitutionGovernanceAction,
            actor_cid_number: Vec<u8>,
            proposer_role_code: RoleCodeOf,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_propose_institution_governance(
                who,
                cid_number,
                action,
                actor_cid_number,
                proposer_role_code,
            )
        }

        /// 注册局按岗位权限和辖区原子登记机构人员任职。 / The registrar atomically registers institution roles and personnel appointments within role permissions and jurisdiction.
        #[pallet::call_index(9)]
        #[pallet::weight(Pallet::<T>::registration_weight(&cid_number, &action))]
        #[allow(clippy::too_many_arguments)]
        pub fn register_institution_roles(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            action: InstitutionRoleRegistration,
            actor_cid_number: Vec<u8>,
            actor_role_code: Vec<u8>,
            expected_state_hash: [u8; 32],
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_register_institution_roles(
                who,
                cid_number,
                action,
                actor_cid_number,
                actor_role_code,
                expected_state_hash,
            )
        }

        /// 变更机构受保护任职。 / Change protected institution appointments.
        #[pallet::call_index(13)]
        #[pallet::weight(Weight::from_parts(400_000_000, 800_000)
            .saturating_add(T::DbWeight::get().reads_writes(12, 8))
            .saturating_add(T::DbWeight::get().reads(8).saturating_mul(request.encoded_size().div_ceil(25) as u64))
            .saturating_add(Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals.len() as u64))
            .saturating_add(Pallet::<T>::government_appointment_weight(&cid_number, &request.change)))]
        #[frame_support::transactional]
        pub fn appoint_institution(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            actor_cid_number: CidNumberOf<T>,
            actor_role_code: super::institution::role::RoleCodeOf,
            request: entitybase::institution_governance::AppointmentRequest,
            approvals: Vec<entitybase::institution_governance::RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::apply_appointment(who, cid_number, actor_cid_number, actor_role_code, request, approvals)
        }

        /// 发起"关闭公权机构多签账户"提案。 / Launch the proposal of "closing multiple accounts of public authorities".
        ///
        /// 仅服务于 CID 注册机构地址(`AccountRegisteredCid` 命中); / Only serving the address of the CID registrar (`AccountRegisteredCid` hit);
        /// 个人多签关闭走 personal::propose_close 入口, / Personal multi-sign close go personal::propose_close entrance,
        /// 输入个人地址会返回 `Error::NotInstitutionAccount`。 / Entering a personal address will return `Error::NotInstitutionAccount`.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::propose_close_public_institution())]
        pub fn propose_close_public_institution(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberOf<T>,
            proposer_role_code: RoleCodeOf,
            institution_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            crate::close::do_propose_institution_close::<T>(
                who,
                actor_cid_number,
                proposer_role_code,
                institution_account_id,
                beneficiary_account_id,
            )
        }

        // 旧的阈值投票配置入口 11 已退役。 / The previous threshold-vote configuration call 11 is retired.
        /// 法代与系统管理员共同签署后，原子应用配置。 / Apply an approved configuration atomically.
        #[pallet::call_index(14)]
        #[pallet::weight(Pallet::<T>::configuration_weight(&cid_number, &request, approvals.len()))]
        #[frame_support::transactional]
        pub fn configure_institution(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            role_code: RoleCodeOf,
            request: entitybase::institution_governance::ConfigurationRequest,
            approvals: Vec<entitybase::institution_governance::RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            Self::apply_configuration(ensure_signed(origin)?, cid_number, role_code, request, approvals)
        }

        // call_index(4) 已永久废弃：拒绝和执行失败清理由 engingcore 终态回调完成。 / call_index(4) is permanently retired; engingcore's terminal-state callback handles rejection and execution-failure cleanup.
    }

    impl<T: Config> Pallet<T> {
        /// 由 (cid_number, account_name) 派生机构账户地址 + 返回其 `AccountKind`。 / Derive the institutional account address from (cid_number, account_name) + return its `AccountKind`.
        ///
        /// 唯一真源 = `primitives::account_derive`(op_tag/保留名/路由/payload/派生入口)。 / The only true source = `primitives::account_derive`(op_tag/reserved name/route/payload/derivation entrance).
        /// 本函数仅做薄适配:把 `account_derive` 的派生结果 + 注册策略翻译成本 pallet 的 / This function only does thin adaptation: translate the derived result of `account_derive` + registration strategy into the cost pallet
        /// `DispatchError`,并把 32 字节 digest 解码为 `T::AccountId`: / `DispatchError`, and decode the 32-byte digest to `T::AccountId`:
        /// - 空 account_name → `EmptyAccountName` / - Empty account_name → `EmptyAccountName`
        /// - `永久质押`/`安全基金`/`两和基金`(制度专属)→ `ReservedAccountName`(普通机构禁止注册) / - Protocol-reserved permanent-staking, safety-fund, and Reconciliation Fund names return `ReservedAccountName`; ordinary institutions cannot register them.
        /// - `主账户`/`公民付账户` → `InstitutionMain`/`InstitutionPay`(强制默认路由) / - ` main account `/` Citizen Pay account ` → `InstitutionMain`/`InstitutionPay` (forced default routing)
        /// - 其他非空 → `InstitutionNamed` / - Other non-empty → `InstitutionNamed`
        ///
        /// 这是机构创建、维护与关闭等入口的唯一派生入口。 / This is the only derivative entrance of the institution's creation, maintenance and closure.
        ///
        /// 返回的 `AccountKind` 借用入参 `cid_number`/`account_name`，供调用方判断 / The returned `AccountKind` borrows the input parameter `cid_number`/`account_name` for the caller to judge.
        /// 协议账户或自定义命名账户。 / Protocol account or custom named account.
        pub fn derive_institution_account<'a>(
            cid_number: &'a [u8],
            account_name: &'a [u8],
        ) -> Result<(T::AccountId, AccountKind<'a>), DispatchError> {
            ensure!(!account_name.is_empty(), Error::<T>::EmptyAccountName);
            // institution_kind_by_name 对非空名必返回 Some(空名已在上面拦截)。 / institution_kind_by_name must return Some for non-empty names (empty names have been intercepted on it).
            // 命中保留名 → Main/Fee;否则 → Named。质押/安全/两和已被 forbidden 拦下, / Reserved names map to Main/Fee; other names map to Named. Staking, safety-fund, and Reconciliation Fund names have already been rejected by forbidden,
            // 故此处只可能得到 Main/Fee/Named 三种机构种类。 / Therefore, only three types of institutions can be obtained here: Main/Fee/Named.
            let kind =
                primitives::account_derive::institution_kind_by_name(cid_number, account_name)
                    .ok_or(Error::<T>::EmptyAccountName)?;
            let digest = kind.derive(T::CC58Prefix::get());
            let account_id = T::AccountId::decode(&mut &digest[..])
                .map_err(|_| Error::<T>::DerivedAccountDecodeFailed)?;
            Ok((account_id, kind))
        }

        // derive_personal_account 在 personal::Pallet; / derive_personal_account in personal::Pallet;
        // publicentity 的机构地址只走 derive_institution_account。 / The institutional address of publicity only goes to derive_institution_account.

        /// 按最大岗位选民数与本案投票岗位数预留建案权重。 / Reserve the weight of the case according to the maximum number of voters and the number of voting positions in this case.
        pub fn governance_weight(
            cid: &CidNumberOf<T>,
            action: &InstitutionGovernanceAction,
        ) -> Weight {
            if Institutions::<T>::get(cid).is_some_and(|info| {
                entitybase::business_action::is_ordinary_institution(info.institution_code, cid)
            }) {
                return <T as Config>::WeightInfo::propose_institution_governance()
                    .saturating_add(Self::policy_state_weight(cid, action.encoded_size() as u32));
            }
            let business = BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec(),
                action_code: entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
            };
            let subjects = <Self as entitybase::InstitutionRoleAuthorizationQuery<T::AccountId>>
                ::role_subjects_with_permission(cid, &business, RolePermissionOperation::Vote).len() as u32;
            <T as Config>::WeightInfo::propose_institution_governance()
                .max(<T as Config>::WeightInfo::governance_names())
                .saturating_add(engingcore::Pallet::<T>::frozen_snapshot_weight(T::MaxRoleEntries::get(), subjects))
        }

        fn ensure_governance_action_valid(action: &InstitutionGovernanceAction) -> DispatchResult {
            ensure!(
                action.encoded_size()
                    <= <T as engingcore::Config>::MaxProposalDataLen::get() as usize,
                Error::<T>::TooManyGovernanceChanges
            );
            let InstitutionGovernanceAction {
                role_mutations,
                assignment_changes,
                legal_representative_change,
            } = action;
            ensure!(
                !role_mutations.is_empty()
                    || !assignment_changes.is_empty()
                    || legal_representative_change.is_some(),
                Error::<T>::GovernanceResultEmpty
            );
            use primitives::institution_constraints::{
                ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT, ROLE_CODE_SYSTEM_ADMINISTRATOR,
            };
            ensure!(
                legal_representative_change.is_none()
                    && assignment_changes.iter().all(|change| !matches!(
                        change.role_code.as_slice(),
                        ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_PRESIDENT | ROLE_CODE_SYSTEM_ADMINISTRATOR
                    )),
                Error::<T>::RegistrationRoleChangeDenied
            );
            let people = role_mutations
                .iter()
                .filter_map(|mutation| match mutation {
                    InstitutionRoleMutation::Create { assignments, .. } => Some(assignments),
                    _ => None,
                })
                .chain(assignment_changes.iter().map(|change| &change.assignments))
                .flatten();
            for target in people {
                ensure!(target.assignment_source == InstitutionAssignmentSource::InstitutionGovernance, Error::<T>::InvalidAssignmentSource);
                ensure!(Self::has_person_binding(&target.person_cid), Error::<T>::InvalidAssignmentPerson);
            }
            Ok(())
        }

        #[allow(clippy::too_many_arguments)]
        #[frame_support::transactional]
        pub(crate) fn do_propose_institution_governance(
            who: T::AccountId,
            cid_number: CidNumberOf<T>,
            action: InstitutionGovernanceAction,
            actor_cid_number: Vec<u8>,
            proposer_role_code: RoleCodeOf,
        ) -> DispatchResult {
            ensure!(!cid_number.is_empty(), Error::<T>::EmptyCidNumber);
            ensure!(
                actor_cid_number.as_slice() == cid_number.as_slice(),
                Error::<T>::RegistryAuthorityDenied
            );
            let info =
                Institutions::<T>::get(&cid_number).ok_or(Error::<T>::InstitutionNotFound)?;
            Self::ensure_lifecycle_institution_code(&info.institution_code)?;
            ensure!(action.is_independent_appointment(info.institution_code, &cid_number, false),
                Error::<T>::InstitutionPolicyDenied);
            Self::ensure_governance_action_valid(&action)?;
            ensure!(info.institution_code != primitives::cid::code::FRG, Error::<T>::InstitutionPolicyDenied);
            let proposal = InstitutionGovernanceProposal {
                institution_code: info.institution_code,
                cid_number: cid_number.to_vec(),
                action,
            };
            let mut data = Vec::from(crate::MODULE_TAG);
            data.push(ACTION_GOVERNANCE);
            data.extend_from_slice(&proposal.encode());
            let vote_plan = Self::build_institution_vote_plan(
                &who,
                cid_number.as_slice(),
                proposer_role_code.as_slice(),
                entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
                &data,
            )?;
            let proposal_id = T::InternalVoteEngine::create_institution_proposal_with_data(
                who.clone(),
                info.institution_code,
                cid_number.to_vec(),
                None,
                Vec::new(),
                vote_plan,
                data,
            )?;
            Self::deposit_event(Event::<T>::InstitutionGovernanceProposed {
                proposal_id,
                cid_number,
                proposer_account_id: who,
            });
            Ok(())
        }

        /// 业务模块唯一构造机构内部投票计划的入口。 / The business module is the only entrance to the internal voting plan of the construction agency.
        pub(crate) fn build_institution_vote_plan(
            who: &T::AccountId,
            cid_number: &[u8],
            proposer_role_code: &[u8],
            action_code: u32,
            business_data: &[u8],
        ) -> Result<VotePlanOf<T::AccountId>, sp_runtime::DispatchError> {
            let business_action_id = BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec(),
                action_code,
            };
            let proposer_subject = entitybase::RoleSubject {
                cid_number: cid_number.to_vec(),
                role_code: proposer_role_code.to_vec(),
            };
            ensure!(
                <Self as InstitutionRoleAuthorizationQuery<T::AccountId>>::is_authorized(
                    who,
                    &proposer_subject,
                    &business_action_id,
                    RolePermissionOperation::Propose,
                ),
                Error::<T>::PermissionDenied
            );
            let voter_roles =
                <Self as InstitutionRoleAuthorizationQuery<T::AccountId>>::role_subjects_with_permission(
                    cid_number,
                    &business_action_id,
                    RolePermissionOperation::Vote,
                );

            let voter_roles = if Institutions::<T>::get(
                CidNumberOf::<T>::try_from(cid_number.to_vec())
                    .map_err(|_| Error::<T>::InvalidCidNumber)?,
            )
            .is_some_and(|info| {
                entitybase::business_action::is_ordinary_institution(
                    info.institution_code,
                    cid_number,
                )
            }) {
                voter_roles
                    .into_iter()
                    .filter(|role| {
                        !Self::snapshot_role_persons(cid_number, &role.role_code).is_empty()
                    })
                    .collect()
            } else {
                voter_roles
            };

            let owner: BoundedVec<
                u8,
                frame_support::traits::ConstU32<{ entitybase::BUSINESS_MODULE_TAG_MAX_BYTES }>,
            > = crate::MODULE_TAG
                .to_vec()
                .try_into()
                .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?;
            let proposer_cid = CidNumber::try_from(cid_number.to_vec())
                .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?;
            let proposer_role = RoleCode::try_from(proposer_role_code.to_vec())
                .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?;
            let voter_subjects = voter_roles
                .into_iter()
                .map(|role| {
                    Ok(AuthorizationSubject::Institution(RoleSubject {
                        cid_number: CidNumber::try_from(role.cid_number)
                            .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?,
                        role_code: RoleCode::try_from(role.role_code)
                            .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?,
                    }))
                })
                .collect::<Result<Vec<_>, sp_runtime::DispatchError>>()?;
            VotePlanOf::<T::AccountId>::try_new(
                BusinessActionId {
                    module_tag: owner.clone(),
                    action_code,
                },
                owner,
                AuthorizationSubject::Institution(RoleSubject {
                    cid_number: proposer_cid,
                    role_code: proposer_role,
                }),
                voter_subjects,
                VotingEngineKind::Internal,
                sp_io::hashing::blake2_256(business_data),
            )
            .map_err(|_| engingcore::Error::<T>::InvalidVotePlan.into())
        }

        #[allow(clippy::too_many_arguments)]
        pub(crate) fn do_register_institution_roles(
            who: T::AccountId,
            cid_number: CidNumberOf<T>,
            action: InstitutionRoleRegistration,
            actor_cid_number: Vec<u8>,
            actor_role_code: Vec<u8>,
            expected_state_hash: [u8; 32],
        ) -> DispatchResult {
            let _ = (who, cid_number, action, actor_cid_number, actor_role_code, expected_state_hash);
            Err(Error::<T>::RegistrationRoleChangeDenied.into())
        }

        pub(crate) fn execute_governance_proposal(
            proposal_id: u128,
            proposal: InstitutionGovernanceProposal,
        ) -> DispatchResult {
            // 历史动作也不兼容执行：拒绝发生在FRG分流和任何业务写入之前。 / Historical actions are not executed through compatibility paths either; reject them before FRG routing or any business write.
            ensure!(
                engingcore::Pallet::<T>::is_callback_execution_scope(proposal_id),
                Error::<T>::PermissionDenied
            );
            ensure!(proposal.action.is_independent_appointment(proposal.institution_code, &proposal.cid_number, false),
                Error::<T>::InstitutionPolicyDenied);
            ensure!(proposal.institution_code != primitives::cid::code::FRG, Error::<T>::InstitutionPolicyDenied);
            let result_source_ref = proposal_id.to_le_bytes().to_vec();
            let InstitutionGovernanceAction { role_mutations, assignment_changes, legal_representative_change } = proposal.action;
            Self::apply_institution_governance_result(InstitutionGovernanceResult {
                institution_code: proposal.institution_code,
                cid_number: proposal.cid_number,
                proposal_id,
                role_mutations,
                assignment_changes,
                legal_representative_change,
                result_source_ref,
            })
        }

        /// 校验公权机构生命周期允许的机构码。 / Check the institutional code allowed by the public authority lifecycle.
        pub(crate) fn ensure_lifecycle_institution_code(
            institution_code: &InstitutionCode,
        ) -> DispatchResult {
            ensure!(
                primitives::cid::code::is_public_legal_code(institution_code)
                    || primitives::cid::code::is_fixed_governance_code(institution_code)
                    || primitives::cid::code::is_unincorporated_code(institution_code),
                Error::<T>::InvalidInstitutionCode
            );
            Ok(())
        }

        /// 从任意机构账户反查机构码。 / Check the institution code from the account of any institution.
        ///
        /// 机构账户必须使用公权/私权法人机构码；PMUL 只属于个人多签。 / Institutional accounts must use the public/private legal entity code; PMUL only belongs to individuals.
        pub fn resolve_institution_code_for_account(
            account_id: &T::AccountId,
        ) -> Option<InstitutionCode> {
            let registered = AccountRegisteredCid::<T>::get(account_id)?;
            Institutions::<T>::get(&registered.cid_number).map(|inst| inst.institution_code)
        }

        // 投票回调执行体: / Voting callback execution body:
        // - ACTION_CLOSE → crate::close::execute_institution_close_with_finalizer
        // (ACTION_CREATE_PERSONAL 在 personal 独立 pallet) / (ACTION_CREATE_PERSONAL in personal independent pallet)
    }
}

// ──── InstitutionMultisigQuery 实现:对 multisig-transfer / runtime config 暴露查询 ──── / ──── InstitutionMultisigQuery implementation: exposure query to multisig-transfer / runtime config ────
//
// 输入机构账户，通过实体账户正反向索引解析唯一机构CID。 / Enter the institutional account and parse the unique institutional CID through the positive and reverse index of the entity account.
// 再按 Institutions[cid_number].institution_code 读取机构码。这条路径保证 / Then read the institution code by pressing Institutions[cid_number].institution_code. This path guarantees
// 机构账户只使用公权/私权法人机构码,不再把机构账户错误塞到 PMUL。 / The institutional account only uses the public/private legal person institutional code, and the institutional account will no longer be mistakenly stuffed into PMUL.

impl<T: pallet::Config> traits::InstitutionMultisigQuery<T::AccountId> for pallet::Pallet<T> {
    fn lookup_institution_account(cid_number: &[u8], account_name: &[u8]) -> Option<T::AccountId> {
        if account_name == RESERVED_NAME_PAY {
            let (address, _) = Self::derive_institution_account(cid_number, account_name).ok()?;
            return Self::account_belongs_to(cid_number, &address).then_some(address);
        }
        let cid_number = pallet::CidNumberOf::<T>::try_from(cid_number.to_vec()).ok()?;
        let account_name = pallet::AccountNameOf::<T>::try_from(account_name.to_vec()).ok()?;
        let stored = pallet::InstitutionAccounts::<T>::get(&cid_number, &account_name)?;
        let reverse = pallet::AccountRegisteredCid::<T>::get(&stored.account_id)?;
        let (derived, _) = Self::derive_institution_account(&cid_number, &account_name).ok()?;
        (reverse.cid_number == cid_number
            && reverse.account_name == account_name
            && stored.account_id == derived)
            .then_some(stored.account_id)
    }

    fn account_belongs_to(cid_number: &[u8], addr: &T::AccountId) -> bool {
        let Some(registered) = pallet::AccountRegisteredCid::<T>::get(addr) else {
            return false;
        };
        registered.cid_number.as_slice() == cid_number
            && pallet::InstitutionAccounts::<T>::get(
                &registered.cid_number,
                &registered.account_name,
            )
            .is_some_and(|stored| stored.account_id == *addr)
    }

    fn lookup_cid(addr: &T::AccountId) -> Option<Vec<u8>> {
        pallet::AccountRegisteredCid::<T>::get(addr)
            .map(|registered| registered.cid_number.to_vec())
    }

    fn lookup_org(addr: &T::AccountId) -> Option<InstitutionCode> {
        pallet::Pallet::<T>::resolve_institution_code_for_account(addr)
    }

    fn account_exists(addr: &T::AccountId) -> bool {
        let Some(registered) = pallet::AccountRegisteredCid::<T>::get(addr) else {
            return false;
        };
        pallet::InstitutionAccounts::<T>::get(&registered.cid_number, &registered.account_name)
            .map(|account_id| account_id.account_id == *addr)
            .unwrap_or(false)
    }
}

impl<T: pallet::Config> traits::InstitutionCidQuery<pallet::CidNumberOf<T>> for pallet::Pallet<T> {
    fn cid_exists(cid_number: &pallet::CidNumberOf<T>) -> bool {
        pallet::Institutions::<T>::contains_key(cid_number)
    }
    fn institution_names_ready() -> bool {
        pallet::InstitutionNameIndex::<T>::get().ready
    }

    fn institution_name_count(key: &entitybase::institution_name::NameKey) -> u32 {
        pallet::InstitutionNameCounts::<T>::get(key)
    }
}

impl<T: pallet::Config> traits::InstitutionLegalRepresentativeQuery<T::AccountId>
    for pallet::Pallet<T>
{
    fn legal_representative(cid_number: &[u8]) -> Option<T::AccountId> {
        let cid_number = pallet::CidNumberOf::<T>::try_from(cid_number.to_vec()).ok()?;
        let representative = pallet::Institutions::<T>::get(cid_number)?.legal_representative?;
        let person_cid = CidNumber::try_from(representative.person_cid.into_inner()).ok()?;
        if !Self::has_candidate_identity(&person_cid) {
            return None;
        }
        T::CitizenIdentityReader::person_account(&person_cid)
    }

    fn legal_representative_cid(cid_number: &[u8]) -> Option<Vec<u8>> {
        let cid_number = pallet::CidNumberOf::<T>::try_from(cid_number.to_vec()).ok()?;
        pallet::Institutions::<T>::get(cid_number)?
            .legal_representative
            .map(|representative| representative.person_cid.to_vec())
    }
}

// ──── 投票终态回调:把已通过的机构账户新增/关闭提案落地到链上 ──── / ──—— Voting final callback: add/close the approved institutional account proposal to the chain ────
//
// 投票统一由投票引擎承担,提案通过(或否决)经 / The voting is unified by the voting engine, and the proposal is approved (or rejected) after
// [`engingcore::InternalVoteResultCallback`] 广播回来。 / [`engingcore::InternalVoteResultCallback`] Broadcast back.
// 本 Executor(机构侧)按 `MODULE_TAG + ACTION 字节` 认领机构管理提案: / This Executor (on the institutional side) claims the institutional management proposal according to `MODULE_TAG + ACTION byte`:
// - `ACTION_ADD_ACCOUNT` + approved → 分派到 `add::execute_institution_add_account_with_finalizer`; / - `ACTION_ADD_ACCOUNT` + approved → assigned to `add::execute_institution_add_account_with_finalizer`;
// - `ACTION_CLOSE` + approved → 分派到 `close::execute_institution_close_with_finalizer`; / - `ACTION_CLOSE` + approved → assigned to `close::execute_institution_close_with_finalizer`;
// - `approved = false` → 清理对应 Pending(新增按 CID、关闭按账户),释放占用。 / - `approved = false` → Clean up the corresponding Pending (add by CID, close by account), release the occupation.
pub struct InternalVoteExecutor<T>(core::marker::PhantomData<T>);

impl<T: pallet::Config> InternalVoteResultCallback for InternalVoteExecutor<T> {
    fn on_internal_vote_finalized(
        proposal_id: u128,
        approved: bool,
    ) -> Result<ProposalExecutionOutcome, sp_runtime::DispatchError> {
        use frame_support::storage::{with_transaction, TransactionOutcome};
        let raw = match engingcore::Pallet::<T>::get_proposal_data(proposal_id) {
            Some(raw) if raw.starts_with(crate::MODULE_TAG) => raw,
            _ => return Ok(ProposalExecutionOutcome::Ignored),
        };
        let tag = crate::MODULE_TAG;
        if raw.len() <= tag.len() {
            return Ok(ProposalExecutionOutcome::Ignored);
        }
        let action_byte = raw[tag.len()];

        if approved {
            match action_byte {
                ACTION_ADD_ACCOUNT => {
                    let action = AddInstitutionAccountAction::<
                        T::AccountId,
                        CidNumberOf<T>,
                        AccountNameOf<T>,
                    >::decode(&mut &raw[tag.len() + 1..])
                    .map_err(|_| pallet::Error::<T>::ProposalActionNotFound)?;
                    let exec_result = with_transaction(|| {
                        match crate::add::execute_institution_add_account_with_finalizer::<T>(
                            proposal_id,
                            &action,
                        ) {
                            Ok(()) => TransactionOutcome::Commit(Ok(())),
                            Err(e) => TransactionOutcome::Rollback(Err(e)),
                        }
                    });
                    if exec_result.is_err() {
                        pallet::Pallet::<T>::deposit_event(
                            pallet::Event::<T>::InstitutionAddAccountExecutionFailed {
                                proposal_id,
                                cid_number: action.actor_cid_number,
                            },
                        );
                        return Ok(ProposalExecutionOutcome::RetryableFailed);
                    }
                    return Ok(ProposalExecutionOutcome::Executed);
                }
                ACTION_CLOSE => {
                    let action = CloseInstitutionAction::<T::AccountId, CidNumberOf<T>>::decode(
                        &mut &raw[tag.len() + 1..],
                    )
                    .map_err(|_| pallet::Error::<T>::ProposalActionNotFound)?;
                    let exec_result = with_transaction(|| {
                        match crate::close::execute_institution_close_with_finalizer::<T>(
                            proposal_id,
                            &action,
                        ) {
                            Ok(()) => TransactionOutcome::Commit(Ok(())),
                            Err(e) => TransactionOutcome::Rollback(Err(e)),
                        }
                    });
                    if exec_result.is_err() {
                        pallet::Pallet::<T>::deposit_event(
                            pallet::Event::<T>::InstitutionCloseExecutionFailed {
                                proposal_id,
                                account_id: action.institution_account_id,
                            },
                        );
                        return Ok(ProposalExecutionOutcome::RetryableFailed);
                    }
                    return Ok(ProposalExecutionOutcome::Executed);
                }
                // 已退役的配置提案只结束，不能执行旧授权。 / Retired configuration proposals cannot execute.
                5 => return Ok(ProposalExecutionOutcome::FatalFailed),
                ACTION_GOVERNANCE => {
                    let Ok(proposal) = InstitutionGovernanceProposal::decode_all(&mut &raw[tag.len() + 1..]) else {
                        return Ok(ProposalExecutionOutcome::FatalFailed);
                    };
                    let exec_result =
                        with_transaction(
                            || match pallet::Pallet::<T>::execute_governance_proposal(
                                proposal_id,
                                proposal,
                            ) {
                                Ok(()) => TransactionOutcome::Commit(Ok(())),
                                Err(e) => TransactionOutcome::Rollback(Err(e)),
                            },
                        );
                    return Ok(match exec_result {
                        Ok(()) => ProposalExecutionOutcome::Executed,
                        Err(error) if error == Error::<T>::InstitutionPolicyDenied.into() => ProposalExecutionOutcome::FatalFailed,
                        Err(_) => ProposalExecutionOutcome::RetryableFailed,
                    });
                }
                _ => return Ok(ProposalExecutionOutcome::Ignored),
            }
        } else {
            // 否决:清理对应 Pending 记录,释放占用(新增按 CID、关闭按账户)。 / Veto: clean up the corresponding Pending record and release the occupation (add by CID, close by account).
            if action_byte == ACTION_ADD_ACCOUNT {
                if let Ok(action) = AddInstitutionAccountAction::<
                    T::AccountId,
                    CidNumberOf<T>,
                    AccountNameOf<T>,
                >::decode(&mut &raw[tag.len() + 1..])
                {
                    InstitutionPendingAdd::<T>::remove(&action.actor_cid_number);
                }
            } else if action_byte == ACTION_CLOSE {
                if let Ok(action) = CloseInstitutionAction::<T::AccountId, CidNumberOf<T>>::decode(
                    &mut &raw[tag.len() + 1..],
                ) {
                    InstitutionPendingClose::<T>::remove(&action.institution_account_id);
                }
            }
        }
        Ok(ProposalExecutionOutcome::Executed)
    }

    fn execution_weight() -> frame_support::weights::Weight {
        use crate::weights::WeightInfo;
        <T as crate::pallet::Config>::WeightInfo::policy_state(
            entitybase::institution_governance::MAX_POLICY_ROLES,
            entitybase::institution_governance::MAX_POLICY_PERMISSIONS,
            T::MaxRoleEntries::get(),
            <T as engingcore::Config>::MaxProposalDataLen::get().saturating_add(255) / 256,
        )
        .max(<T as crate::pallet::Config>::WeightInfo::propose_institution_governance())
        .max(<T as crate::pallet::Config>::WeightInfo::governance_names())
        .max(<T as crate::pallet::Config>::WeightInfo::add_institution_account())
        .max(<T as crate::pallet::Config>::WeightInfo::propose_close_public_institution())
        // 执行过程可能一次声明整批零余额账户。 / Execution may declare an entire zero-balance account batch.
        .saturating_add(
            <T::OnAccountRegistered as Get<Weight>>::get()
                .saturating_mul(T::MaxInstitutionAccounts::get() as u64),
        )
    }

    fn terminal_weight() -> frame_support::weights::Weight {
        use crate::weights::WeightInfo;
        <T as crate::pallet::Config>::WeightInfo::terminal_callback()
            .max(<T as crate::pallet::Config>::WeightInfo::terminal_callback_ignored())
    }

    fn on_execution_failed_terminal(proposal_id: u128) -> DispatchResult {
        let raw = match engingcore::Pallet::<T>::get_proposal_data(proposal_id) {
            Some(raw) if raw.starts_with(crate::MODULE_TAG) => raw,
            _ => return Ok(()),
        };
        let tag = crate::MODULE_TAG;
        ensure!(
            raw.len() > tag.len(),
            pallet::Error::<T>::ProposalActionNotFound
        );
        if raw[tag.len()] == ACTION_ADD_ACCOUNT {
            let action = AddInstitutionAccountAction::<
                T::AccountId,
                CidNumberOf<T>,
                AccountNameOf<T>,
            >::decode(&mut &raw[tag.len() + 1..])
            .map_err(|_| pallet::Error::<T>::ProposalActionNotFound)?;
            InstitutionPendingAdd::<T>::remove(&action.actor_cid_number);
        } else if raw[tag.len()] == ACTION_CLOSE {
            let action = CloseInstitutionAction::<T::AccountId, CidNumberOf<T>>::decode(
                &mut &raw[tag.len() + 1..],
            )
            .map_err(|_| pallet::Error::<T>::ProposalActionNotFound)?;
            InstitutionPendingClose::<T>::remove(&action.institution_account_id);
        }
        Ok(())
    }
}

#[cfg(feature = "runtime-benchmarks")]
impl<T: Config> Pallet<T> {
    /// 固定岗位代码和席位沿用协议真源，仅补足任职引用的既有字节边界。 / The fixed post code and seat follow the original source of the agreement, and only supplement the existing byte boundaries of the job reference.
    pub fn benchmark_fixed_roles(raw: &[u8]) -> sp_runtime::DispatchResult {
        let cid: CidNumberOf<T> = raw
            .to_vec()
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark CID"))?;
        let entries =
            InstitutionRoleAssignments::<T>::iter_prefix(&cid).collect::<sp_std::vec::Vec<_>>();
        for (role, mut assignments) in entries {
            for assignment in assignments.iter_mut() {
                assignment.assignment_source_ref =
                    sp_std::vec![b'r';entitybase::ASSIGNMENT_SOURCE_REF_MAX_BYTES as usize]
                        .try_into()
                        .unwrap();
            }
            InstitutionRoleAssignments::<T>::insert(&cid, role, assignments);
        }
        Ok(())
    }

    /// 仅基准准备阶段使用：验证真实名册、岗位与固定席位后写入所属任职存储。 / Only used in the benchmark preparation stage: after verifying the real roster, position and fixed seat, it will be written into the job storage.
    pub fn benchmark_seed_role(
        cid: &[u8],
        role: &[u8],
        action: u32,
        accounts: sp_std::vec::Vec<T::AccountId>,
    ) -> sp_runtime::DispatchResult {
        use frame_support::ensure;
        let cid: CidNumberOf<T> = cid
            .to_vec()
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark CID"))?;
        let role: crate::institution::role::RoleCodeOf = role
            .to_vec()
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark role"))?;
        let institution = Institutions::<T>::get(&cid).ok_or(sp_runtime::DispatchError::Other(
            "benchmark institution missing",
        ))?;
        use entitybase::InstitutionCapabilityPolicy;
        let business_action_id = entitybase::BusinessActionId {
            module_tag: entitybase::business_action::MODULE_LEGISLATION_YUAN.to_vec(),
            action_code: action,
        };
        // 参议会仅有Vote能力；发起权限只授予能力目录实际允许的机构。 / The Senate only has the ability to Vote; the authority to initiate is only granted to the institutions that are actually allowed by the capacity directory.
        let operations = [
            entitybase::RolePermissionOperation::Propose,
            entitybase::RolePermissionOperation::Vote,
        ]
        .into_iter()
        .filter(|operation| {
            T::InstitutionCapabilityPolicy::allows(cid.as_slice(), &business_action_id, *operation)
        })
        .collect::<sp_std::vec::Vec<_>>();
        ensure!(
            operations.contains(&entitybase::RolePermissionOperation::Vote),
            sp_runtime::DispatchError::Other("benchmark vote capability")
        );
        if !InstitutionRoles::<T>::contains_key(&cid, &role) {
            InstitutionRoles::<T>::insert(
                &cid,
                &role,
                entitybase::InstitutionRole {
                    cid_number: cid.clone(),
                    role_code: role.clone(),
                    role_name: primitives::institution_constraints::member_composition_by_identity(
                        institution.institution_code,
                        cid.as_slice(),
                    )
                    .expect("立法基准必须使用真实成员岗位")
                    .role_name
                    .to_vec()
                    .try_into()
                    .unwrap(),
                    term_required: false,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                    seats: accounts.len().max(1) as u32,
                },
            );
        }
        let permissions: crate::institution::role::RolePermissionsOf<T> = operations
            .into_iter()
            .map(|operation| entitybase::RoleBusinessPermission {
                role_subject: entitybase::RoleSubject {
                    cid_number: cid.clone(),
                    role_code: role.clone(),
                },
                business_action_id: entitybase::BusinessActionId {
                    module_tag: business_action_id.module_tag.clone().try_into().unwrap(),
                    action_code: action,
                },
                operation,
            })
            .collect::<sp_std::vec::Vec<_>>()
            .try_into()
            .unwrap();
        InstitutionRolePermissions::<T>::insert(&cid, &role, permissions);
        Self::benchmark_seed_role_assignments(&cid, &role, accounts)
    }

    /// 在基准 externalities 配置人员任职，保留所属岗位的权限。 / Assemploy personnel in the benchmark externalities and retain the authority of the position.
    pub fn benchmark_seed_role_assignments(
        cid: &[u8],
        role: &[u8],
        accounts: Vec<T::AccountId>,
    ) -> sp_runtime::DispatchResult {
        let cid = CidNumberOf::<T>::try_from(cid.to_vec()).map_err(|_| Error::<T>::AssignmentCidMismatch)?;
        let role = RoleCodeOf::try_from(role.to_vec()).map_err(|_| Error::<T>::InvalidRoleCode)?;
        let institution = Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
        let info = InstitutionRoles::<T>::get(&cid, &role)
            .ok_or(sp_runtime::DispatchError::Other("benchmark role missing"))?;
        ensure!(
            info.role_status == entitybase::InstitutionRoleStatus::Active,
            sp_runtime::DispatchError::Other("benchmark inactive role")
        );
        if let Some(seats) = primitives::governance_skeleton::fixed_role_seats_by_identity(
            institution.institution_code,
            cid.as_slice(),
            role.as_slice(),
        ) {
            ensure!(
                accounts.len() == seats as usize,
                sp_runtime::DispatchError::Other("benchmark fixed seats")
            );
        }
        let day = u32::try_from(<T as engingcore::Config>::TimeProvider::now().as_secs() / 86400)
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark date"))?;
        let assignments = accounts
            .into_iter()
            .map(|account_id| {
                let person_cid = T::CitizenIdentityReader::person_cid(&account_id)
                    .ok_or(sp_runtime::DispatchError::Other("benchmark person binding absent"))?;
                let person_cid = CidNumberOf::<T>::try_from(person_cid.into_inner())
                    .map_err(|_| sp_runtime::DispatchError::Other("benchmark person CID exceeds bound"))?;
                Ok(entitybase::InstitutionAssignment {
                    cid_number: cid.clone(),
                    person_cid,
                    role_code: role.clone(),
                    term_start: if info.term_required { day.max(1) } else { 0 },
                    term_end: if info.term_required {
                        day.saturating_add(365)
                    } else {
                        0
                    },
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                })
            })
            .collect::<Result<sp_std::vec::Vec<_>, sp_runtime::DispatchError>>()?;
        let assignments: crate::institution::role::RoleAssignmentsOf<T> = assignments
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark capacity"))?;
        InstitutionRoleAssignments::<T>::insert(cid, role, assignments);
        Ok(())
    }
}
