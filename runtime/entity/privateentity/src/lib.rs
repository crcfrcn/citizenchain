//! 私权机构存储、事件与链上调用。 / Private institution storage, events and calls.

#![cfg_attr(not(feature = "std"), no_std)]

/// 模块标识前缀，用于在 ProposalData 中区分不同业务模块，防止跨模块误解码。 / The module identification prefix is used to distinguish different business modules in ProposalData to prevent cross-module misunderstanding codes.
/// 长度 8 字节（`b"pri-mgmt"`）；实体、钱包及协议消费者的解码必须保持一致。 / Length 8 bytes (`b"pri-mgmt"`); the decoding of entities, wallets and protocol consumers must be consistent.
pub const MODULE_TAG: &[u8] = b"pri-mgmt";

pub use pallet::*;
pub mod accounts;
pub mod appointments;
#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
pub mod benchmarks;
mod configuration;
mod governance;
mod registration;
#[path = "self.rs"]
pub mod self_registration;
pub mod roles;
pub mod weights;
pub use governance::InternalVoteExecutor;
pub use registration::{InstitutionArea, InstitutionAreaStatus, RegistrationChange, RegistrationSignature};

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

use codec::Encode;
use voteengine::types::InstitutionCode;
use frame_support::{
    pallet_prelude::*,
    traits::{Currency, ReservableCurrency},
    BoundedVec,
};
use frame_system::pallet_prelude::*;
use sp_std::prelude::*;
pub use entitybase::{
    AccountValidator, InstitutionCidQuery, InstitutionMultisigQuery, ProtectedSourceChecker,
    RegistryAuthority, ReservedAccountGuard,
};

pub use entitybase::{
    InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionGovernanceAction, InstitutionGovernanceProposal, InstitutionGovernanceResult,
    InstitutionPolicyAction, InstitutionRole,
    InstitutionRoleAuthorizationQuery, InstitutionRoleMutation,
    InstitutionRoleStatus, RolePermissionOperation, RolePermissionSpec,
};
pub use roles::{
    InstitutionAssignmentOf, RoleAssignmentsOf, InstitutionRoleOf,
    InstitutionRolesOf, ModuleTagOf, RoleCodeOf, RolePermissionsOf,
};
pub use entitybase::{
    InstitutionAccountInfo, InstitutionInfo, RegisteredInstitution,
};
pub use genesis::accounts::{AccountKind, RESERVED_NAME_PAY, RESERVED_NAME_MAIN};

entitybase::institution_deregistration!();

impl<T: Config> Pallet<T> {
    pub fn deregister(cid: &CidNumberOf<T>, limit: u32) -> Result<bool, sp_runtime::DispatchError> {
        let info = Institutions::<T>::get(cid)
            .ok_or(sp_runtime::DispatchError::Other("私权机构不存在"))?;
        if !Self::clear_registration(cid, limit)? {
            return Ok(false);
        }
        Self::remove_registration_area(cid)?;
        Self::finish_registration(cid, &info)?;
        InstitutionTradeNames::<T>::remove(cid);
        SelfRegistrations::<T>::remove(cid);
        Self::deposit_event(Event::InstitutionDeregistered {
            cid_number: cid.clone(),
        });
        Ok(true)
    }
}

pub(crate) type BalanceOf<T> =
    <<T as pallet::Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;

    // 第2版补齐机构六名称；人员CID和统一实体前缀保持。 / Version 2 adds six institution names, retaining person CIDs and entity prefixes.
    const STORAGE_VERSION: StorageVersion = StorageVersion::new(2);

    #[pallet::config]
    pub trait Config: frame_system::Config + voteengine::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        type Currency: Currency<Self::AccountId> + ReservableCurrency<Self::AccountId>;

        /// 即使声明的账户余额为零，也要登记其收款别名。 / Register a receive alias even for a declared account with zero balance.
        type OnAccountRegistered: frame_support::traits::OnNewAccount<Self::AccountId> + Get<Weight>;

        /// 内部投票引擎 / Internal voting engine
        type InternalVoteEngine: voteengine::InternalVoteEngine<Self::AccountId>;

        /// 兄弟机构生命周期查询入口，用于禁止同一 CID 在公权模块重复登记。 / Query the sibling institution module's lifecycle state to prevent duplicate registration of the same CID in the public-institution module.
        type SiblingInstitutionQuery: InstitutionCidQuery<CidNumberOf<Self>>;

        /// 完整 CID 的顶层业务能力策略；未知能力必须拒绝。 / Top-level business-capability policy for a complete CID; reject unknown capabilities.
        type InstitutionCapabilityPolicy: entitybase::InstitutionCapabilityPolicy;

        type AccountValidator: AccountValidator<Self::AccountId>;
        type ReservedAccountChecker: ReservedAccountGuard<Self::AccountId>;
        type ProtectedSourceChecker: ProtectedSourceChecker<Self::AccountId>;
        type InstitutionAsset: entitybase::accounts::InstitutionAsset<Self::AccountId>;
        /// 操作机构账户关系查询；非零初始余额只能由同一 actor CID 的明确账户出资。 / Account relationship inquiry of operating institutions; non-zero initial balance can only be funded by a clear account of the same actor CID.
        type InstitutionQuery: entitybase::InstitutionMultisigQuery<Self::AccountId>;
        /// 投票回调中的链上交易费统一执行器。 / The on-chain transaction fee unified actuator in the voting callback.
        type OnchainFeeCharger: genesis::core_const::OnchainFeeCharger<
            Self::AccountId,
            BalanceOf<Self>,
        >;
        /// 注册局登记授权校验入口。 / Registration and authorization verification entrance of the registry.
        ///
        /// 依据注册局岗位、业务权限与目标机构辖区校验签名人。 / Validate the signer against the registrar role, business permissions, and the target institution's jurisdiction.
        type RegistryAuthority: RegistryAuthority<Self::AccountId>;

        type SelfRegistrationIdentity: crate::self_registration::Identity<CidNumberOf<Self>, AccountNameOf<Self>>;

        /// 运行期强制门控(由 genesis 相位注入);仅 Operation 期强制 LR 岗四要素完整。 / Forced gate control during the operation period (injected by genesis phase); only the four elements of the forced LR post during the Operation period are complete.
        type ChainPhase: entitybase::ChainPhaseCheck;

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
    /// 「新增机构自定义命名账户」提案(call 5 `add_institution_account`)的待新增账户名列表。 / A list of account names to be added in the proposal of "New Institution Custom Named Account" (call 5 `add_institution_account`).
    pub type InstitutionAccountNamesOf<T> =
        BoundedVec<AccountNameOf<T>, <T as Config>::MaxInstitutionAccounts>;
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
    /// 只保存全国可见的机构身份事实：名称、机构码、创建块号和法定代表人。 / Only keep the identity facts of the institution that can be seen nationwide: name, institution code, creation block number and legal representative.
    /// 各类协议账户由 (cid_number, 保留名) 派生且常驻 InstitutionAccounts，不在此重复； / All kinds of agreement accounts are derived from (cid_number, reserved name) and reside in InstitutionAccounts, and are not repeated here;
    /// 人员任职由 InstitutionRoleAssignments 保存；机构治理阈值由下方 / Personnel positions are kept by InstitutionRoleAssignments; institutional governance thresholds are below
    /// `InstitutionGovernanceThresholds` 独立保存，均不嵌入机构信息。 / `InstitutionGovernanceThresholds` are saved independently and do not embed institutional information.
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

    #[pallet::storage]
    pub type RegisteredTradeNames<T: Config> = StorageMap<
        _, Blake2_128Concat, entitybase::institution_name::NameKey, entitybase::institution_name::TradeProof, OptionQuery,
    >;

    #[pallet::storage]
    pub type InstitutionTradeNames<T: Config> = StorageMap<
        _, Blake2_128Concat, CidNumberOf<T>, entitybase::institution_name::TradeName, OptionQuery,
    >;

    /// 机构登记归属，由成功登记交易写入。 / Registry ownership established by a successful registration.
    #[pallet::storage]
    pub type InstitutionRegistrarByCid<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, CidNumberOf<T>, OptionQuery>;

    /// 按永久机构 CID 保存现行注册地。空地点表示旧记录待核对。
    #[pallet::storage]
    pub type InstitutionAreas<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, InstitutionArea, OptionQuery>;

    #[pallet::storage]
    pub type InstitutionAreaBackfill<T: Config> =
        StorageValue<_, (bool, Option<CidNumberOf<T>>), ValueQuery>;

    /// 教育法人所属分支总数及按现行市辖区的分支数。
    #[pallet::storage]
    pub type EducationBranches<T: Config> = StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u32, ValueQuery>;

    #[pallet::storage]
    pub type EducationBranchesAt<T: Config> =
        StorageDoubleMap<_, Blake2_128Concat, CidNumberOf<T>, Blake2_128Concat, [u8; 5], u32, ValueQuery>;

    /// 仅注册局正式登记的分支写入，不能用自主登记的上级替代。
    #[pallet::storage]
    pub type RegisteredParent<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, CidNumberOf<T>, OptionQuery>;

    /// 键存在即为自主登记，历史载荷中的可选上级不构成清算行资格。
    #[pallet::storage]
    pub type SelfRegistrations<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, Option<CidNumberOf<T>>, OptionQuery>;

    /// 已执行的共同签署配置版本。 / Revision of applied jointly signed configuration.
    #[pallet::storage]
    pub type ConfigurationRevision<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u64, ValueQuery>;


    /// 受保护任职版本，防止状态往返后旧授权重放。 / Protected appointment revision.
    #[pallet::storage]
    pub type AppointmentRevision<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u64, ValueQuery>;



    /// 机构治理阈值唯一真源；与 admins 人数、岗位数量分别独立。 / The only true source of the institutional governance threshold; it is independent of the number of admins and the number of positions.
    /// 投票引擎只能在建案时读取并冻结提案快照，不得保存第二份机构阈值。 / The voting engine may read and freeze the proposal snapshot only at creation; it must not store a second institution threshold.
    #[pallet::storage]
    #[pallet::getter(fn institution_governance_threshold)]
    pub type InstitutionGovernanceThresholds<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u32, OptionQuery>;

    /// 私权机构自己的动态岗位目录。 / The directory of dynamic positions of private power institutions.
    #[pallet::storage]
    pub type AccountSeatBackfill<T: Config> = StorageValue<_, (bool, Option<CidNumberOf<T>>), ValueQuery>;

    #[pallet::storage]
    #[pallet::getter(fn institution_role_of)]
    pub type InstitutionRoles<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        crate::roles::RoleCodeOf,
        crate::roles::InstitutionRoleOf<T>,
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
        crate::roles::RoleCodeOf,
        crate::roles::RoleAssignmentsOf<T>,
        ValueQuery,
    >;

    /// 人员到机构岗位的定位索引，授权仍以原任职和有效期为准。
    #[pallet::storage]
    pub type PersonAssignments<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, CidNumberOf<T>, Blake2_128Concat,
        (CidNumberOf<T>, crate::roles::RoleCodeOf), (), OptionQuery,
    >;

    /// 一次性回填的物理游标；完成后不再扫描任职表。
    #[pallet::storage]
    pub type AssignmentIndexCursor<T: Config> = StorageValue<_, BoundedVec<u8, ConstU32<256>>, ValueQuery>;
    #[pallet::storage]
    pub type AssignmentIndexReady<T: Config> = StorageValue<_, bool, ValueQuery>;

    /// 私权机构岗位原生权限，普通政策可原子替换。 / Native permissions for private-institution roles; ordinary policies may replace them atomically.
    #[pallet::storage]
    #[pallet::getter(fn institution_role_permissions)]
    pub type InstitutionRolePermissions<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        crate::roles::RoleCodeOf,
        crate::roles::RolePermissionsOf<T>,
        ValueQuery,
    >;

    /// 每个机构单调递增的动态岗位码 nonce。 / The monotonically increasing dynamic post code of each institution is nonce.
    /// 仅分配新动态岗位时推进；权限、任职及阈值直接参与机构状态指纹。 / Only promote when assigning new dynamic positions; authority, position and threshold directly participate in the status fingerprint of the institution.
    #[pallet::storage]
    #[pallet::getter(fn institution_role_nonce)]
    pub type InstitutionRoleNonce<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u64, ValueQuery>;

    /// 已分配岗位码索引。 / Index of allocated role codes.
    #[pallet::storage]
    #[pallet::getter(fn used_role_code)]
    pub type UsedRoleCodes<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        crate::roles::RoleCodeOf,
        bool,
        ValueQuery,
    >;

    /// 机构账户表：(cid_number, account_name) -> 账户地址、初始余额与创建块号。 / Institutional account table: (cid_number, account_name) -> account address, initial balance and creation block number.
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

    #[pallet::storage]
    pub type AccountRegistrationEpoch<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, u64, ValueQuery>;

    pub type AccountOperationOf<T> = entitybase::accounts::AccountOperation<
        InstitutionAccountNamesOf<T>, <T as frame_system::Config>::AccountId,
    >;

    #[pallet::storage]
    pub type NextAccountOperationId<T: Config> = StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u128, ValueQuery>;

    #[pallet::storage]
    pub type AccountOperationRequests<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, CidNumberOf<T>, Twox64Concat, u128,
        entitybase::accounts::AccountOperationRequest<CidNumberOf<T>, AccountOperationOf<T>, BlockNumberFor<T>>,
    >;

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
        fn build(&self) {
            // 新链的后续创世任职全部经过索引写入；旧链由升级有界回填。
            AssignmentIndexReady::<T>::put(true);
            InstitutionAreaBackfill::<T>::put((true, None::<CidNumberOf<T>>));
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        AccountOperationRequested { cid_number: CidNumberOf<T>, request_id: u128, person: CidNumberOf<T>, required: u32 },
        AccountOperationSigned { cid_number: CidNumberOf<T>, request_id: u128, person: CidNumberOf<T>, signed: u32 },
        AccountOperationExecuted { cid_number: CidNumberOf<T>, request_id: u128 },
        /// 机构注册创建成功：机构和账户已登记。 / The institution registration has been created successfully: the institution and account have been registered.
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
            result_source_ref: crate::roles::AssignmentSourceRefOf,
        },
        /// 机构内部治理提案已创建，后续由内部投票引擎计票和回调执行。 / The internal governance proposal of the institution has been created, and the follow-up will be counted and implemented by the internal voting engine.
        InstitutionGovernanceProposed {
            proposal_id: u128,
            cid_number: CidNumberOf<T>,
            proposer_account_id: T::AccountId,
        },
        /// 已更新机构任职。 / Institution appointments applied.
        InstitutionRolesRegistered {
            cid_number: CidNumberOf<T>,
            submitter: T::AccountId,
        },
        /// CID 机构登记 / CID institutional registration
        CidInstitutionRegistered {
            cid_number: CidNumberOf<T>,
            account_name: AccountNameOf<T>,
            account_id: T::AccountId,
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

        /// 自主登记已写入机构及其属地。 / A self-registered institution and its registrar have been stored.
        InstitutionSelfRegistered {
            cid_number: CidNumberOf<T>,
            registrar_cid_number: CidNumberOf<T>,
            parent_cid: Option<CidNumberOf<T>>,
            submitter: T::AccountId,
        },
        InstitutionDeregistered { cid_number: CidNumberOf<T> },
        InstitutionRegistrationChanged {
            cid_number: CidNumberOf<T>,
            previous_registrar: CidNumberOf<T>,
            registrar: CidNumberOf<T>,
            area: [u8; 5],
            submitter: T::AccountId,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        InvalidAccountAdministratorRoster,
        AccountOperationMissing,
        AccountOperationChanged,
        /// 账户非法 / The account is illegal
        InvalidAccount,
        /// 账户为制度保留账户，不允许注册 / The account is reserved for the system, and registration is not allowed.
        AccountReserved,
        /// 账户已存在（已初始化） / The account already exists (initialized)
        AccountAlreadyExists,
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
        /// 机构账户非零初始余额低于链上 ED / The non-zero initial balance of the institutional account is lower than the ED on the chain
        AccountInitialAmountBelowMinimum,
        /// 权限不足 / Insufficient authority
        PermissionDenied,
        /// 注册局无权登记目标机构 / The Registry has no authority to register the target institution.
        RegistryAuthorityDenied,
        /// 机构账户须使用支持的公权或私权法人机构码。 / The institutional account must use the supported public or private legal institution code.
        /// 非法人必须由 CID 上层按所属法人归属显式路由。 / The unincorporated person must be explicitly routed by the upper layer of CID according to the affiliation of the legal person to which they belong.
        InvalidInstitutionCode,
        /// 机构账户不存在 / The institutional account does not exist.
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
        /// 私权机构当前不接收镇归属,必须传空 town_code。 / Private rights institutions do not accept town affiliation at present, and must pass empty town_code.
        InvalidTownCode,
        /// 无法将派生地址转换为账户ID / Unable to convert the derived address into account ID
        DerivedAccountDecodeFailed,
        /// 账户仍有保留余额，不允许注销 / The account still has a reserved balance and is not allowed to cancel.
        ReservedBalanceRemaining,
        /// runtime 配置不合法 / Runtime configuration is illegal
        InvalidRuntimeConfig,
        /// 提案业务数据未找到 / The business data of the proposal was not found.
        ProposalActionNotFound,
        /// 转账失败 / Transfer failed
        TransferFailed,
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
        /// 该自定义账户已有进行中的关闭提案，不允许重复发起 / The custom account has an ongoing closure proposal, and repeated initiation is not allowed.
        CloseAlreadyPending,
        /// 该机构已有进行中的新增账户提案，不允许重复发起 / The agency has a new account proposal in progress, and repeated launch is not allowed.
        AddAlreadyPending,
        /// 账户名占用当前机构不允许拥有的协议账户名，或试图把协议名当作自定义账户名 / The account name occupies the agreement account name that the current institution does not allow, or tries to use the agreement name as a custom account name.
        ReservedAccountName,
        /// sr25519 签名长度必须恰好为 64 字节 / Sr25519 The signature length must be exactly 64 bytes.
        MalformedSignature,
        /// 主账户、公民付账户及其他制度协议账户永久存在，不允许关闭 / Main account, Citizen Pay account and other institutional agreement accounts exist permanently and are not allowed to be closed.
        CannotCloseProtectedInstitution,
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
        /// 治理结果目标 CID 不存在或与机构码不匹配。 / The governance result target CID does not exist or does not match the institution code.
        InvalidAssignmentResultInstitution,
        /// 保留既有治理错误编码；现行任职按人员CID校验。 / Keep the existing governance error code; check the current position according to personnel CID.
        InvalidAssignmentResultAdmins,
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
        /// 已停用岗位仍有有效任职。 / There are still valid positions that have been decommissioned.
        InactiveRoleHasAssignments,
        /// 受保护创世机构固定岗位名称、状态或席位数发生变化。 / The name, status or number of fixed positions, status or number of seats of protected creation institutions have changed.
        FixedRoleSeatsMismatch,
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
        InvalidRegistrationAction,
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
        /// 自主登记的系统管理员人数低于统一下限。 / The self-registration administrator roster is below the shared minimum.
        TooFewRegistrationAdministrators,
        /// 系统管理员签名不匹配登记名册。 / An administrator signature does not match the registration roster.
        InvalidRegistrationApproval,
        InvalidRegistrationArea,
        RegistrationAreaPending,
    }

    /// 提案操作类型标记：存储在 ProposalData 的第一个字节。 / Proposal operation type tag: the first byte stored in ProposalData.
    pub const ACTION_GOVERNANCE: u8 = 3;
    /// 新增账户提案:仅用于 ProposalData 内部 finalizer 路由,与投票授权用的 / New account proposal: only used for ProposalData internal finalizer routing, and voting authorization
    /// BusinessActionId(复用 `ACTION_INSTITUTION_CLOSE` 账户生命周期能力)相互正交。 / BusinessActionId (reuse `ACTION_INSTITUTION_CLOSE` account lifecycle capability) is orthogonal to each other.
    /// 普通原生政策业务载荷，旧分支编码保持不变。 / Ordinary native policy business load, the old branch code remains unchanged.

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_idle(_: BlockNumberFor<T>, remaining_weight: Weight) -> Weight {
            let names = <Self as entitybase::institution_name::NameIndex>::backfill_names(remaining_weight);
            let used = names.saturating_add(Self::backfill_assignment_index(remaining_weight.saturating_sub(names)));
            let used = used.saturating_add(Self::backfill_account_seats(remaining_weight.saturating_sub(used)));
            used.saturating_add(Self::backfill_registration_areas(remaining_weight.saturating_sub(used)))
        }
    }

    #[pallet::extra_constants]
    impl<T: Config> Pallet<T> {
        /// 普通机构岗位总量，包含固定LR；固定机构仍按其原制度。 / The total number of positions in ordinary institutions, including fixed LR; fixed institutions are still in accordance with their original system.
        #[pallet::constant_name(MaxPolicyRoles)]
        fn max_policy_roles() -> u32 {
            entitybase::institution_governance::MAX_POLICY_ROLES.min(T::MaxRoleEntries::get())
        }
        /// 普通机构原生权限总量，不包含任何OnState本地权限。 / The total amount of native permissions of ordinary institutions does not include any OnState local permissions.
        #[pallet::constant_name(MaxPolicyPermissions)]
        fn max_policy_permissions() -> u32 {
            entitybase::institution_governance::MAX_POLICY_PERMISSIONS
        }
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 登记机构和初始配置。 / Register an institution and its initial configuration.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::register_institution()
            .saturating_add(T::DbWeight::get().reads_writes(59, 20))
            .saturating_add(Weight::from_parts(1_100_000_000, 160_000))
            .saturating_add(Weight::from_parts(1_000_000_000, 85_000).saturating_mul(registration.initial.work()))
            .saturating_add(T::DbWeight::get().reads_writes(registration.initial.work(), registration.initial.work().saturating_mul(2)))
            .saturating_add(Weight::from_parts(100_000_000, 2048).saturating_mul(registration.initial.work())))]
        #[frame_support::transactional]
        pub fn register_institution(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            registration: entitybase::institution_governance::NewInstitutionRegistration,
            actor_cid_number: CidNumberOf<T>,
            actor_role_code: super::roles::RoleCodeOf,
        ) -> DispatchResult {
            entitybase::institution::closing::ensure_open(&cid_number, frame_system::Pallet::<T>::block_number())?;
            entitybase::institution::closing::ensure_open(&actor_cid_number, frame_system::Pallet::<T>::block_number())?;
            if let Some(parent) = &registration.parent_cid {
                entitybase::institution::closing::ensure_open(parent, frame_system::Pallet::<T>::block_number())?;
            }
            let registrar = ensure_signed(origin)?;
            let area = Self::initial_registration_area(&cid_number).ok_or(Error::<T>::InvalidRegistrationArea)?;
            Self::record_trade_name(&cid_number, &area, &registration.names[0], registration.trade_name.as_ref(), true)?;
            ensure!(
                registration.names[0] == registration.names[2] && registration.names[0] == registration.names[4],
                sp_runtime::DispatchError::Other("TradeNameFullNameMismatch"),
            );
            let parent = registration.parent_cid.clone();
            Self::register_new_institution(registrar, cid_number.clone(), registration, actor_cid_number, actor_role_code)?;
            if let Some(parent) = parent {
                let owner = CidNumberOf::<T>::try_from(parent).map_err(|_| Error::<T>::InvalidCidNumber)?;
                RegisteredParent::<T>::insert(&cid_number, owner);
            }
            Self::initialize_registration_area(&cid_number, Some(area))?;
            Ok(())
        }

        /// 当前归属局提交已获本机构法代或系统管理员授权的资料变更。
        #[pallet::call_index(1)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::update_institution()
            .saturating_add(T::DbWeight::get().reads_writes(74, 25))
            .saturating_add(Weight::from_parts(250_000_000, 160_000)))]
        #[frame_support::transactional]
        #[allow(clippy::too_many_arguments)]
        pub fn update_institution(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            source: CidNumberOf<T>,
            role: RoleCodeOf,
            change: RegistrationChange<CidNumberOf<T>, AccountNameOf<T>, T::AccountId>,
            signature: RegistrationSignature,
        ) -> DispatchResult {
            Self::change_registration(ensure_signed(origin)?, cid_number, source, role, change, &signature)
        }

        /// 变更机构受保护任职。 / Change protected institution appointments.
        #[pallet::call_index(2)]
        #[pallet::weight(Weight::from_parts(400_000_000, 800_000)
            .saturating_add(T::DbWeight::get().reads_writes(12, 8))
            .saturating_add(T::DbWeight::get().reads(8).saturating_mul(request.encoded_size().div_ceil(25) as u64))
            .saturating_add(Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals.len() as u64))
            .saturating_add(T::RegistryAuthority::registry_appointment_weight(&actor_cid_number, &cid_number)))]
        #[frame_support::transactional]
        pub fn appoint_institution(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            actor_cid_number: CidNumberOf<T>,
            actor_role_code: super::roles::RoleCodeOf,
            request: entitybase::institution_governance::AppointmentRequest,
            approvals: Vec<entitybase::institution_governance::RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            entitybase::institution::closing::ensure_open(&cid_number, frame_system::Pallet::<T>::block_number())?;
            entitybase::institution::closing::ensure_open(&actor_cid_number, frame_system::Pallet::<T>::block_number())?;
            let who = ensure_signed(origin)?;
            Self::apply_appointment(who, cid_number, actor_cid_number, actor_role_code, request, approvals)
        }

        /// 本机构联署配置岗位和权限。 / Configure roles and permissions with institutional approval.
        #[pallet::call_index(3)]
        #[pallet::weight(Pallet::<T>::configuration_weight(&cid_number, &request, approvals.len()))]
        #[frame_support::transactional]
        pub fn configure_institution(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            role_code: RoleCodeOf,
            request: entitybase::institution_governance::ConfigurationRequest,
            approvals: Vec<entitybase::institution_governance::RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            entitybase::institution::closing::ensure_open(&cid_number, frame_system::Pallet::<T>::block_number())?;
            Self::apply_configuration(ensure_signed(origin)?, cid_number, role_code, request, approvals)
        }

        /// 办理机构内部治理。 / Propose an internal institutional decision.
        #[pallet::call_index(4)]
        #[pallet::weight(Pallet::<T>::governance_weight(&cid_number, &action).saturating_add(voteengine::Pallet::<T>::proposal_publication_weight()))]
        #[allow(clippy::too_many_arguments)]
        pub fn institution_governance(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            action: InstitutionGovernanceAction,
            actor_cid_number: Vec<u8>,
            proposer_role_code: RoleCodeOf,
        ) -> DispatchResult {
            entitybase::institution::closing::ensure_open(&cid_number, frame_system::Pallet::<T>::block_number())?;
            entitybase::institution::closing::ensure_open(&actor_cid_number, frame_system::Pallet::<T>::block_number())?;
            let who = ensure_signed(origin)?;
            Self::do_propose_institution_governance(
                who,
                cid_number,
                action,
                actor_cid_number,
                proposer_role_code,
            )
        }

        /// 新增机构自定义账户。 / Propose adding a named institution account.
        #[pallet::call_index(5)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::add_institution_account())]
        #[frame_support::transactional]
        pub fn add_institution_account(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            request_id: Option<u128>,
            account_names: InstitutionAccountNamesOf<T>,
        ) -> DispatchResult {
            entitybase::institution::closing::ensure_open(&cid_number, frame_system::Pallet::<T>::block_number())?;
            Self::apply_account_operation(ensure_signed(origin)?, cid_number, request_id,
                entitybase::accounts::AccountOperation::Open(account_names))
        }

        /// 签署自定义账户注销。 / Approve removing a named account registration.
        #[pallet::call_index(6)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::close_institution_account())]
        #[frame_support::transactional]
        pub fn close_institution_account(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            request_id: Option<u128>,
            institution_account_id: T::AccountId,
        ) -> DispatchResult {
            entitybase::institution::closing::ensure_open(&cid_number, frame_system::Pallet::<T>::block_number())?;
            Self::apply_account_operation(ensure_signed(origin)?, cid_number, request_id,
                entitybase::accounts::AccountOperation::Close(institution_account_id))
        }

        /// 由法代的现绑钱包自主登记。 / Register an institution from the representative's current wallet.
        #[pallet::call_index(7)]
        #[pallet::weight(<T as Config>::WeightInfo::self_registration(registration.administrators.len() as u32)
            .saturating_add(T::DbWeight::get().reads_writes(40, 12))
            .saturating_add(Weight::from_parts(200_000_000, 80_000)))]
        #[frame_support::transactional]
        pub fn self_registration(
            origin: OriginFor<T>,
            cid_number: CidNumberOf<T>,
            registration: crate::self_registration::RegistrationOf<T>,
        ) -> DispatchResult {
            entitybase::institution::closing::ensure_open(&cid_number, frame_system::Pallet::<T>::block_number())?;
            Self::register_self(ensure_signed(origin)?, cid_number, registration)
        }

    }
}
