//! 系统配置、模块参数和业务接线。 / System configuration, pallet parameters and wiring.

// This is free and unencumbered software released into the public domain.
//
// Anyone is free to copy, modify, publish, use, compile, sell, or
// distribute this software, either in source code form or as a compiled
// binary, for any purpose, commercial or non-commercial, and by any
// means.
//
// In jurisdictions that recognize copyright laws, the author or authors
// of this software dedicate any and all copyright interest in the
// software to the public domain. We make this dedication for the benefit
// of the public at large and to the detriment of our heirs and
// successors. We intend this dedication to be an overt act of
// relinquishment in perpetuity of all present and future rights to this
// software under copyright law.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
// EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
// IN NO EVENT SHALL THE AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR
// OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
// ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
// OTHER DEALINGS IN THE SOFTWARE.
//
// For more information, please refer to <http://unlicense.org>

use alloc::vec::Vec;
use codec::Decode;
use entitybase::InstitutionMultisigQuery;
use entitybase::{
    InstitutionRoleAuthorizationQuery, InstitutionRoleQuery, RolePermissionOperation,
};
use frame_support::{
    derive_impl,
    dispatch::{DispatchClass, DispatchResult},
    parameter_types,
    storage::types::{OptionQuery, StorageMap},
    traits::{
        fungible::{Balanced, Credit},
        ConstU128, ConstU32, ConstU64, ConstU8, EnsureOrigin, FindAuthor, OnKilledAccount,
        OnUnbalanced, StorageInstance, StoredMap, VariantCountOf,
    },
    weights::{
        constants::{RocksDbWeight, WEIGHT_REF_TIME_PER_SECOND},
        ConstantMultiplier, Weight,
    },
    Blake2_128Concat,
};
use frame_system::limits::{BlockLength, BlockWeights};
use pallet_transaction_payment::{ConstFeeMultiplier, Multiplier};
use sp_core::Void;
use sp_runtime::{traits::One, Perbill};
use sp_version::RuntimeVersion;

// 本地模块导入。 / Local module imports
use super::{
    AccountId, Assets, Balance, Balances, Block, BlockNumber, CitizenIssue, CitizenVote, Genesis,
    Hash, InternalVote, JointVote, Legislation, LegislateVote, Nonce, PalletInfo, PrivateEntity,
    PublicEntity, Runtime, RuntimeCall, RuntimeEvent, RuntimeFreezeReason, RuntimeHoldReason,
    RuntimeOrigin, RuntimeTask, System, BLOCK_HASH_COUNT, EXISTENTIAL_DEPOSIT, VERSION,
};
#[cfg(not(feature = "runtime-benchmarks"))]
use super::{ResolutionIssue, Upgrade};

#[path = "entities.rs"]
mod entities;
pub use entities::RuntimeSeatPopulation;
#[path = "funds.rs"]
mod funds;
#[path = "governance.rs"]
mod governance;

#[cfg(feature = "runtime-benchmarks")]
pub use crate::benchmarks::RuntimeCitizenIdentityBenchmarkHelper;
pub use crate::ethereum::{
    ReviveCodeHashLockupDepositPercent, ReviveMaxEthExtrinsicWeight, RuntimeNativeFee,
};
pub use crate::extrinsic::RuntimeCallFilter;
pub use crate::migrations::InitializePresidentialOffice;
pub use entities::*;
pub use funds::*;
pub use governance::*;

const NORMAL_DISPATCH_RATIO: Perbill =
    Perbill::from_percent(genesis::core_const::NORMAL_DISPATCH_PERCENT);

parameter_types! {
    pub const BlockHashCount: BlockNumber = BLOCK_HASH_COUNT;
    /// 使用 BlockNumber 类型声明重试宽限期，避免与具体 u32 常量类型耦合。 / Use the BlockNumber type to declare the retry grace period to avoid coupling with the specific u32 constant type.
    pub const VotingExecutionRetryGraceBlocks: BlockNumber = 21_600;
    pub VotingMaintenanceBudget: Weight = {
        let max=RuntimeBlockWeights::get().max_block;
        Weight::from_parts(max.ref_time()/4*3,max.proof_size()/4*3)
    };
    pub const Version: RuntimeVersion = VERSION;

    /// 普通交易使用 12 MiB 证明预算，使 Revive 的事件和区块构建开销符合执行器内存限额。
    pub RuntimeBlockWeights: BlockWeights = {
        let max_block = Weight::from_parts(60 * WEIGHT_REF_TIME_PER_SECOND, 64 * 1024 * 1024);
        let normal_share = NORMAL_DISPATCH_RATIO * max_block;
        BlockWeights::builder()
            .for_class(DispatchClass::Normal, |weights| {
                weights.max_total = Some(Weight::from_parts(normal_share.ref_time(), 12 * 1024 * 1024));
            })
            .for_class(DispatchClass::Operational, |weights| {
                weights.max_total = Some(max_block);
                weights.reserved = Some(max_block.saturating_sub(normal_share));
            })
            .avg_block_initialization(Perbill::from_percent(10))
            .build_or_panic()
    };
    pub RuntimeBlockLength: BlockLength = BlockLength::builder()
        .max_length(genesis::core_const::MAX_BLOCK_BYTES)
        .modify_max_length_for_class(
            DispatchClass::Normal,
            |max_length| *max_length = NORMAL_DISPATCH_RATIO * *max_length,
        )
        .build();
    /// 公民币主链地址编号（CC58 前缀）：统一来源于 genesis 常量。 / Citizen coin main chain address number (CC58 prefix): uniformly derived from genesis constants.
    pub const CC58Prefix: u16 = genesis::core_const::CC58_FORMAT;
}

/// 默认类型由 derive_impl 从 SoloChainDefaultConfig 注入，并按需要覆盖。
/// The default types are being injected by [`derive_impl`](`frame_support::derive_impl`) from
/// [`SoloChainDefaultConfig`](`struct@frame_system::config_preludes::SolochainDefaultConfig`),
/// but overridden as needed.
#[derive_impl(frame_system::config_preludes::SolochainDefaultConfig)]
impl frame_system::Config for Runtime {
    /// Runtime 的区块类型。 / The block type for the runtime.
    type Block = Block;
    /// 区块和 extrinsic 的权重，包括基础值与上限。 / Block & extrinsics weights: base values and limits.
    type BlockWeights = RuntimeBlockWeights;
    /// 区块最大长度，单位为字节。 / The maximum length of a block (in bytes).
    type BlockLength = RuntimeBlockLength;
    /// 用于区分账户的标识符。 / The identifier used to distinguish between accounts.
    type AccountId = AccountId;
    /// 用于记录账户已签署 extrinsic 数量的类型。 / The type for storing how many extrinsics an account has signed.
    type Nonce = Nonce;
    /// 用于计算区块和 Trie 哈希的类型。 / The type for hashing blocks and tries.
    type Hash = Hash;
    /// 保留的区块号到区块哈希映射的最大数量，最旧的映射优先裁剪。 / Maximum number of block number to block hash mappings to keep (oldest pruned first).
    type BlockHashCount = BlockHashCount;
    /// Runtime 可调用的数据库操作的权重。 / The weight of database operations that the runtime can invoke.
    type DbWeight = RocksDbWeight;
    /// Runtime 版本。 / Version of the runtime.
    type Version = Version;
    /// 存储在账户中的数据。 / The data to be stored in an account.
    type AccountData = pallet_balances::AccountData<Balance>;
    /// 地址显示编号（CC58 前缀），统一来自 genesis 制度常量。 / The address display number (CC58 prefix) is unified from the genesis system constant.
    type CC58Prefix = CC58Prefix;
    /// 全局调用过滤器，禁止 stake_account 参与 force_* 余额调用，并封禁强制总发行量调整入口。 / Global call filter, prohibit stake_account from participating in force_* balance call, and block the forced total circulation adjustment entrance.
    type BaseCallFilter = RuntimeCallFilter;
    // 即使 System 中的余额账户被回收，收款别名仍须保留。 / Receive aliases persist even when the System balance account is reaped.
    type OnNewAccount = crate::ethereum::EvmAccountMapping;
    type OnKilledAccount = SaveAccountNonce;
    type PostInherents = governance::FinalityTransition;
    type PostTransactions = funds::DeregisterInactive;
    type MultiBlockMigrator = ();
    type MaxConsumers = frame_support::traits::ConstU32<16>;
    type SingleBlockMigrations = (
        crate::migrations::StartAssignmentIndexes,
        crate::migrations::RetireIdentityPopulation,
        crate::migrations::MoveVoteEngineStorage,
        crate::migrations::StartInstitutionCleanupMigration,
        crate::migrations::MoveOffbankStorage,
        InitializePresidentialOffice,
        crate::migrations::RenameInstitutionPayAccounts,
        crate::migrations::MovePersonalThresholds,
        crate::migrations::ConsolidateFederalRegistryCommissioners,
        crate::migrations::RemoveFederalRegistryGovernanceThreshold,
        crate::migrations::RenameFederalSecurityBureauDirector,
        crate::migrations::ReassignLocalPublicRegistrars,
        crate::migrations::RetireAddressRegistry,
        crate::migrations::RetireLegacyStorage,
        crate::migrations::MoveManageStorage,
        crate::migrations::MoveGrandpaKeys,
        crate::migrations::MoveAccountKeys,
        crate::migrations::CrossChainFinality,
        crate::migrations::ReplaceCitizenWallets,
        crate::migrations::InstallCandidateIdentities,
        crate::migrations::ReviewMigratedSeatResidences,
        crate::migrations::InstallAppointments,
        crate::migrations::TransferMinerFunds,
    );
}

impl pallet_timestamp::Config for Runtime {
    /// 时间戳，以 Unix 纪元以来的毫秒数表示。 / A timestamp: milliseconds since the unix epoch.
    type Moment = u64;
    // 纯 PoW 共识：时间戳不再依赖 Aura 插槽回调。 / Pure PoW consensus: Timestamps no longer rely on Aura slot callback.
    type OnTimestampSet = ();
    // PoW 找到即出块；这里只要求时间戳至少递增 1ms，不用时间戳人为节流。 / PoW is found and the block is output; here only the time stamp is required to increase by at least 1ms, and the time stamp is not used to be throttled.
    type MinimumPeriod = ConstU64<1>;
    type WeightInfo = pallet_timestamp::weights::SubstrateWeight<Runtime>;
}

impl pallet_balances::Config for Runtime {
    type MaxLocks = ConstU32<50>;
    type MaxReserves = ();
    type ReserveIdentifier = [u8; 8];
    /// 用于记录账户余额的类型。 / The type for recording an account's balance.
    type Balance = Balance;
    /// 统一事件类型。 / The ubiquitous event type.
    type RuntimeEvent = RuntimeEvent;
    type DustRemoval = RuntimeDustHandler;
    type ExistentialDeposit = ConstU128<EXISTENTIAL_DEPOSIT>;
    type AccountStore = RuntimeBalanceAccounts;
    type WeightInfo = pallet_balances::weights::SubstrateWeight<Runtime>;
    type FreezeIdentifier = RuntimeFreezeReason;
    type MaxFreezes = VariantCountOf<RuntimeFreezeReason>;
    type RuntimeHoldReason = RuntimeHoldReason;
    type RuntimeFreezeReason = RuntimeFreezeReason;
    type DoneSlashHandler = ();
}

parameter_types! {
    pub const MaxGrandpaAuthorities: u32 = 64;
    pub const MaxGrandpaNominators: u32 = 0;
    // 保留最近若干 set_id 与会话映射，便于后续接入等值投票追溯/举报能力。 / Keep the latest set_id and session mapping, which is convenient for subsequent access to the equivalent vote traceability/reporting ability.
    pub const MaxSetIdSessionEntries: u64 = 128;
}

impl pallet_grandpa::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type WeightInfo = ();
    type MaxAuthorities = MaxGrandpaAuthorities;
    type MaxNominators = MaxGrandpaNominators;
    type MaxSetIdSessionEntries = MaxSetIdSessionEntries;
    // 当前版本不启用链上等值投票惩罚（无 session/historical 证明体系）。 / The current version does not enable on-chain equivalent voting punishment (no session/historical proof system).
    // 但保留 MaxSetIdSessionEntries 以便后续平滑接入。 / But keep MaxSetIdSessionEntries for subsequent smooth access.
    type KeyOwnerProof = Void;
    type EquivocationReportSystem = ();
}

parameter_types! {
    pub FeeMultiplier: Multiplier = Multiplier::one();
}

impl pallet_transaction_payment::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type OnChargeTransaction = onchain::OnchainChargeAdapter<
        Balances,
        onchain::OnchainFeeRouter<
            Runtime,
            Balances,
            PowDigestAuthor,
            RuntimeNrcAccountProvider,
            RuntimeSafetyFundAccountProvider,
        >,
        RuntimeFeeRouter,
    >;
    type OperationalFeeMultiplier = ConstU8<{ genesis::core_const::OPERATIONAL_FEE_MULTIPLIER }>;
    type WeightToFee = ConstantMultiplier<Balance, ConstU128<0>>;
    type LengthToFee = ConstantMultiplier<Balance, ConstU128<0>>;
    type FeeMultiplierUpdate = ConstFeeMultiplier<FeeMultiplier>;
    type WeightInfo = crate::ethereum::EvmPaymentWeight;
}

parameter_types! {
    /// 链上交易费率下发到 metadata 的转发值；真源恒为 `genesis::core_const`。 / The on-chain transaction rate is sent to the forward value of metadata; the true source is always `genesis::core_const`.
    pub const RuntimeOnchainFeeRate: Perbill = genesis::core_const::ONCHAIN_FEE_RATE;
}

impl pallet_utility::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type PalletsOrigin = crate::OriginCaller;
    type WeightInfo = pallet_utility::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub const TransferFeeTiming: genesis::core_const::FeeTiming = genesis::core_const::TRANSFER_FEE_TIMING;
}

impl onchain::pallet::Config for Runtime {
    type FeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type TransferFeeTiming = TransferFeeTiming;
    type WeightInfo = crate::ethereum::EvmOnchainWeight;
    type Currency = Balances;
    type MaxTransferRemarkLen = ConstU32<99>;
    // 三项收费参数只做转发，不在此处另立数字；客户端从 metadata 读取后自行预估费用。 / The three charging parameters are only forwarded, and there is no separate number here; the client estimates the cost by itself after reading from the metadata.
    type OnchainMinFee = ConstU128<{ genesis::core_const::ONCHAIN_MIN_FEE }>;
    type OnchainFeeRate = RuntimeOnchainFeeRate;
    type FLAT_FEE = ConstU128<{ genesis::core_const::FLAT_FEE }>;
}

/// 省储行利息模块配置： / Provincial Reserve Bank Interest Module Configuration:
/// - 使用 Balances 作为铸币/记账货币 / - Use Balances as coinage/accounting currency
/// - 每年区块数统一采用 genesis 中的制度常量 / - The number of blocks uniformly adopts the institutional constant in genesis every year.
impl prbbankissue::Config for Runtime {
    type Currency = Balances;
    type BlocksPerYear = ConstU64<{ genesis::pow_const::BLOCKS_PER_YEAR }>;
    type WeightInfo = crate::ethereum::EvmProvincialWeight;
}

/// PoW 作者解析器： / PoW Author Parser:
/// 从区块 pre-runtime digest 中读取 POW_ENGINE_ID 的负载（sr25519 公钥）， / Read the load of POW_ENGINE_ID from the block pre-runtime digest (sr25519 public key),
/// 派生为 AccountId。配合 seal 中的签名实现矿工身份密码学绑定。 / Derived from AccountId. Cooperate with the signature in the seal to realize the cryptographic binding of the miner's identity.
pub struct PowDigestAuthor;

impl FindAuthor<AccountId> for PowDigestAuthor {
    fn find_author<'a, I>(digests: I) -> Option<AccountId>
    where
        I: 'a + IntoIterator<Item = (sp_runtime::ConsensusEngineId, &'a [u8])>,
    {
        digests.into_iter().find_map(|(engine_id, data)| {
            if engine_id == sp_consensus_pow::POW_ENGINE_ID {
                sp_core::sr25519::Public::decode(&mut &data[..])
                    .ok()
                    .map(|public| {
                        use sp_runtime::traits::IdentifyAccount;
                        sp_runtime::MultiSigner::from(public).into_account()
                    })
            } else {
                None
            }
        })
    }
}

/// 全节点发行模块配置： / Full-node distribution module configuration:
/// - 链上货币使用 Balances / - On-chain currency uses Balances
/// - 作者识别完全基于 PoW digest（不依赖 Aura/Grandpa） / - Author identification is completely based on PoW digest (not dependent on Aura/Grandpa)
impl fullnodeissue::Config for Runtime {
    type Currency = Balances;
    type FindAuthor = PowDigestAuthor;
    type WeightInfo = crate::ethereum::EvmFullnodeWeight;
}

impl publicentity::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type OnAccountRegistered = crate::ethereum::EvmAccountMapping;
    type Currency = Balances;
    type InternalVoteEngine = InternalVote;
    type GovernmentAppointments = publicentity::appointments::GovernmentAppointmentPolicy<Runtime>;
    type SiblingInstitutionQuery = PrivateEntity;
    type InstitutionCapabilityPolicy = RuntimeInstitutionCapabilityPolicy;
    type AccountValidator = RuntimeAccountValidator;
    type ReservedAccountChecker = RuntimeReservedAccountGuard;
    type ProtectedSourceChecker = RuntimeProtectedSourceChecker;
    type InstitutionAsset = RuntimeInstitutionAsset;
    type InstitutionQuery = RuntimeInstitutionQuery;
    type OnchainFeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type RegistryAuthority = RuntimeRegistryAuthority;
    type SeatPopulation = RuntimeSeatPopulation;
    type MaxRoleEntries = MaxSnapshotVoters;
    type MaxCidNumberLength = ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>;
    type MaxAccountNameLength = ConstU32<{ entitybase::registration::INSTITUTION_NAME_MAX_BYTES }>;
    type MaxInstitutionAccounts = ConstU32<16>;
    type WeightInfo = publicentity::weights::SubstrateWeight<Runtime>;
}

impl privateentity::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type OnAccountRegistered = crate::ethereum::EvmAccountMapping;
    type Currency = Balances;
    type InternalVoteEngine = InternalVote;
    type SiblingInstitutionQuery = PublicEntity;
    type InstitutionCapabilityPolicy = RuntimeInstitutionCapabilityPolicy;
    type AccountValidator = RuntimeAccountValidator;
    type ReservedAccountChecker = RuntimeReservedAccountGuard;
    type ProtectedSourceChecker = RuntimeProtectedSourceChecker;
    type InstitutionAsset = RuntimeInstitutionAsset;
    type InstitutionQuery = RuntimeInstitutionQuery;
    type OnchainFeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type RegistryAuthority = RuntimeRegistryAuthority;
    type SelfRegistrationIdentity = RuntimeSelfRegistrationIdentity;
    type ChainPhase = RuntimeChainPhase;
    type MaxRoleEntries = MaxSnapshotVoters;
    type MaxCidNumberLength = ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>;
    type MaxAccountNameLength = ConstU32<{ entitybase::registration::INSTITUTION_NAME_MAX_BYTES }>;
    type MaxInstitutionAccounts = ConstU32<16>;
    type WeightInfo = privateentity::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub PersonalMaintenanceBudget: Weight = {
        let max = RuntimeBlockWeights::get().max_block;
        Weight::from_parts(max.ref_time() / 32, max.proof_size() / 32)
    };
}

impl personal::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type MaintenanceBudget = PersonalMaintenanceBudget;
    type AccountValidator = RuntimeAccountValidator;
    type ReservedAccountChecker = RuntimeReservedAccountGuard;
    type ProtectedSourceChecker = RuntimeProtectedSourceChecker;
    type InstitutionAsset = RuntimeInstitutionAsset;
    type OnchainFeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type MaxAccountNameLength = ConstU32<128>;
    type MaxPersonalAccountAdmins = MaxPersonalAccountAdmins;
    type MinCreateAmount = ConstU128<111>;
    type WeightInfo = crate::ethereum::EvmPersonalWeight;
}

impl identity::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type OnAccountRegistered = crate::ethereum::EvmAccountMapping;
    type MaxCitizenSignatureLength = ConstU32<{ crate::mldsa::SIGNATURE_ENVELOPE_BYTES as u32 }>;
    type CitizenIdentityAuthority = RuntimeCitizenIdentityAuthority;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = RuntimeCitizenIdentityBenchmarkHelper;
    type OnVotingIdentityRegistered = CitizenIssue;
    type TimeProvider = crate::Timestamp;
    type OnIdentityChanged = RuntimeIdentityChange;
    type WeightInfo = identity::weights::SubstrateWeight<Runtime>;
}

impl citizenissue::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type WeightInfo = crate::ethereum::EvmCitizenWeight;
}

parameter_types! {
    /// 决议发行治理参数（统一来源于 genesis 常量）。 / Resolve the issuance of governance parameters (unified from genesis constants).
    pub const ResolutionIssuanceMaxReasonLen: u32 = genesis::core_const::RESOLUTION_ISSUANCE_MAX_REASON_LEN;
    pub const ResolutionIssuanceMaxAllocations: u32 = genesis::core_const::RESOLUTION_ISSUANCE_MAX_ALLOCATIONS;
    pub const ResolutionIssuanceMaxTotalIssuance: u128 = u128::MAX;
    pub const ResolutionIssuanceMaxSingleIssuance: u128 = 14_434_973_780_000;
    /// Runtime 升级治理提案备注最大长度。 / Runtime upgrades the maximum length of the governance proposal note.
    pub const RuntimeUpgradeMaxReasonLen: u32 = 1024;
    /// Runtime wasm 最大长度（字节）。 / Runtime wasm maximum length (bytes).
    pub const RuntimeUpgradeMaxCodeSize: u32 = 5 * 1024 * 1024;
    /// 管理员治理：单个注册机构账户管理员上限。 / Administrator governance: the upper limit of the account administrator of a single registered institution.
    ///
    /// 机构岗位快照覆盖1989人场景，不约束个人成员或个人冻结快照。 / Institutional post snapshots cover 1989 people, and do not restrict individual members or personal freeze snapshots.
    pub const MaxSnapshotVoters: u32 = 1989;
    /// 管理员治理：单个个人账户管理员上限。 / Administrator governance: the upper limit of a single personal account administrator.
    pub const MaxPersonalAccountAdmins: u32 = personal::MAX_PERSONAL_ADMINS;
    /// GRANDPA authority set 变更生效延迟（单位：区块）。 / GRANDPA authority set change effective delay (unit: block).
    /// 取非 0，给运维注入新 gran 私钥预留窗口，避免立即切换导致短时失票。 / Take non-0 and inject a new gran private key reserved window into the operation and maintenance to avoid immediate switching leading to short-term ticket loss.
    pub const GrandpaAuthoritySetChangeDelay: u32 = 30;
}

impl destroy::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type InternalVoteEngine = InternalVote;
    type InstitutionRoleAuthorization = RuntimeInstitutionRoleAuthorization;
    type InstitutionQuery = RuntimeInstitutionQuery;
    type OnchainFeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type WeightInfo = destroy::weights::SubstrateWeight<Runtime>;
}

impl ::manage::Config for Runtime {
    type Institutions = RuntimeSystemInstitutions;
    type TimeProvider = crate::Timestamp;
    type GrandpaChangeDelay = GrandpaAuthoritySetChangeDelay;
    type GrandpaWeightInfo = ::manage::grandpakey::SubstrateGrandpaWeight<Runtime>;
}

impl citizenpay::Config for Runtime {
    type Currency = Balances;
    type Clock = crate::Timestamp;
    type AccountPolicy = RuntimeCitizenPayAccounts;
    type FeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type WeightInfo = citizenpay::weights::SubstrateWeight<Runtime>;
    type MaxPayoutApprovals = MaxSnapshotVoters;
    type MaxPayoutSignatureLength = ConstU32<{ crate::mldsa::SIGNATURE_ENVELOPE_BYTES as u32 }>;
}

// 岗位证明始终携带完整 PQ 公钥；外层交易的已登记短证明不适用于此处。
impl offbank::OperatorVerifier for Runtime {
    fn verify(account: &sp_runtime::AccountId32, digest: &[u8; 32], proof: &[u8]) -> bool {
        match crate::extrinsic::signature_parts(proof) {
            Ok((None, _)) => crate::extrinsic::verify_account(account, digest, proof),
            Ok((Some(_), _)) => crate::mldsa::decode_pq_signature(proof).is_ok_and(|(pk, sig)| {
                crate::extrinsic::PqPublicKey::get(account).is_none_or(|known| known == pk)
                    && crate::mldsa::verify_account_signature(account.as_ref(), &pk, digest, &sig)
            }),
            Err(_) => false,
        }
    }
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_proof(digest: &[u8;32]) -> (sp_runtime::AccountId32, offbank::OperatorProof) {
        let (pk, sig) = crate::mldsa::sign_with_public(&[0x4b;32], digest).expect("benchmark ML-DSA-65");
        let account = sp_runtime::AccountId32::new(crate::mldsa::account_id(&pk));
        crate::extrinsic::PqPublicKey::insert(&account, pk.clone());
        (account, crate::mldsa::encode_pq_signature(&pk,&sig).try_into().expect("完整信封须可编码"))
    }
}

impl offbank::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type Clock = crate::Timestamp;
    type MaxBatchSize = ConstU32<100_000>;
    type MaxBatchSignatureLength = ConstU32<{ crate::mldsa::SIGNATURE_ENVELOPE_BYTES as u32 }>;
    type OperatorVerifier = Runtime;
    type InstitutionAsset = RuntimeInstitutionAsset;
    type CidAccountQuery = MultisigCidAccountQuery;
    type OnchainFeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type WeightInfo = offbank::weights::SubstrateWeight<Runtime>;
}

impl resolutionissue::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type ProposeOrigin = EnsureJointProposer;
    type WeightInfo = resolutionissue::weights::SubstrateWeight<Runtime>;
    type JointVoteEngine = JointVote;
    type InstitutionRoleAuthorization = publicentity::Pallet<Runtime>;
    type MaxReasonLen = ResolutionIssuanceMaxReasonLen;
    type MaxAllocations = ResolutionIssuanceMaxAllocations;
    type MaxTotalIssuance = ResolutionIssuanceMaxTotalIssuance;
    type MaxSingleIssuance = ResolutionIssuanceMaxSingleIssuance;
}

impl upgrade::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type ProposeOrigin = EnsureJointProposer;
    type DeveloperUpgradeOrigin = EnsureNrcMember;
    type JointVoteEngine = JointVote;
    type InstitutionRoleAuthorization = publicentity::Pallet<Runtime>;
    type RuntimeCodeExecutor = RuntimeSetCodeExecutor;
    type DeveloperUpgradeCheck = Genesis;
    type MaxReasonLen = RuntimeUpgradeMaxReasonLen;
    type MaxRuntimeCodeSize = RuntimeUpgradeMaxCodeSize;
    type WeightInfo = upgrade::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    // 立法院模块边界常量(立法与宪法协议,第1步) / Legislative Yuan Module Boundary Constant (Legislation and Constitutional Agreement, Step 1)
    pub const LegislationMaxTitleLen: u32 = 256;
    pub const LegislationMaxTextLen: u32 = 8192; // 条/款正文(宪法部分条较长) / Article/text (the article of the constitution is longer)
    pub const LegislationMaxClausesPerArticle: u32 = 50;
    pub const LegislationMaxArticlesPerSection: u32 = 200;
    pub const LegislationMaxSectionsPerChapter: u32 = 50;
    pub const LegislationMaxChaptersPerLaw: u32 = 50;
    pub const LegislationMaxPendingActivations: u32 = 100;
}

impl election::Config for Runtime {}

impl legislation::Config for Runtime {
    type ActivationWeightBudget = voteengine::BlockWeightFraction<Runtime, 32>;
    type RuntimeEvent = RuntimeEvent;
    // 立法投票引擎接真实 legislatevote sub-pallet(立法与宪法协议),投票端到端流程打通。 / The legislative voting engine connects the real legislatevote sub-pallet (legislation and constitutional agreement), and the voting end-to-end process is opened.
    type LegislateVoteEngine = LegislateVote;
    type InstitutionCidQuery = RuntimeInstitutionCidQuery;
    type InstitutionRoleAuthorization = RuntimeInstitutionRoleAuthorization;
    type MaxTitleLen = LegislationMaxTitleLen;
    type MaxTextLen = LegislationMaxTextLen;
    type MaxClausesPerArticle = LegislationMaxClausesPerArticle;
    type MaxArticlesPerSection = LegislationMaxArticlesPerSection;
    type MaxSectionsPerChapter = LegislationMaxSectionsPerChapter;
    type MaxChaptersPerLaw = LegislationMaxChaptersPerLaw;
    type MaxPendingActivations = LegislationMaxPendingActivations;
    type WeightInfo = legislation::weights::SubstrateWeight<Runtime>;
}

#[cfg(feature = "runtime-benchmarks")]
type BenchmarkInternalVote = crate::benchmarks::BenchmarkVote;
#[cfg(not(feature = "runtime-benchmarks"))]
type BenchmarkInternalVote = ();

pub struct ClosingInstitutionRoles;

impl voteengine::InstitutionRoleProvider<AccountId> for ClosingInstitutionRoles {
    fn is_active_assignment(cid: &[u8], who: &AccountId, role: &[u8]) -> bool {
        !entitybase::institution::closing::stopped(cid, System::block_number())
            && RuntimeInstitutionRoleProvider::is_active_assignment(cid, who, role)
    }

    fn active_persons_for_role(cid: &[u8], role: &[u8]) -> Vec<Vec<u8>> {
        if entitybase::institution::closing::stopped(cid, System::block_number()) {
            return Vec::new();
        }
        RuntimeInstitutionRoleProvider::active_persons_for_role(cid, role)
    }
}

type InstitutionCallbacks = (
    publicentity::InternalVoteExecutor<Runtime>,
    privateentity::InternalVoteExecutor<Runtime>,
);

pub struct ClosingInstitutionVotes;

impl voteengine::InternalVoteResultCallback for ClosingInstitutionVotes {
    fn execution_weight() -> Weight {
        InstitutionCallbacks::execution_weight()
            .saturating_add(RocksDbWeight::get().reads(3))
            .saturating_add(Weight::from_parts(0, 110_000))
    }

    fn terminal_weight() -> Weight {
        InstitutionCallbacks::terminal_weight()
    }

    fn on_internal_vote_finalized(
        id: u128,
        approved: bool,
    ) -> Result<voteengine::types::ProposalExecutionOutcome, sp_runtime::DispatchError> {
        if approved
            && voteengine::Pallet::<Runtime>::proposals(id)
                .and_then(|proposal| proposal.actor_cid_number)
                .is_some_and(|cid| {
                    entitybase::institution::closing::stopped(&cid, System::block_number())
                })
            && voteengine::Pallet::<Runtime>::get_proposal_data(id).is_some_and(|data| {
                data.starts_with(publicentity::MODULE_TAG)
                    || data.starts_with(privateentity::MODULE_TAG)
            })
        {
            return Ok(voteengine::types::ProposalExecutionOutcome::FatalFailed);
        }
        InstitutionCallbacks::on_internal_vote_finalized(id, approved)
    }

    fn can_cancel_passed_proposal(
        id: u128,
    ) -> Result<voteengine::types::ProposalCancelDecision, sp_runtime::DispatchError> {
        InstitutionCallbacks::can_cancel_passed_proposal(id)
    }

    fn on_execution_failed_terminal(id: u128) -> DispatchResult {
        InstitutionCallbacks::on_execution_failed_terminal(id)
    }
}

type AppointmentVotes = publicentity::appointments::GovernmentAppointmentVoteExecutor<Runtime>;
pub struct ClosingAppointmentVotes;

impl voteengine::LegislateVoteResultCallback for ClosingAppointmentVotes {
    fn execution_weight() -> Weight {
        AppointmentVotes::execution_weight().saturating_add(RocksDbWeight::get().reads(3))
    }

    fn terminal_weight() -> Weight {
        AppointmentVotes::terminal_weight()
    }

    fn on_legislation_vote_finalized(
        id: u128,
        approved: bool,
    ) -> Result<voteengine::types::ProposalExecutionOutcome, sp_runtime::DispatchError> {
        if approved
            && publicentity::GovernmentOfficeVoteById::<Runtime>::get(id).is_some_and(|(cid, _)| {
                entitybase::institution::closing::stopped(&cid, System::block_number())
            })
        {
            return Ok(voteengine::types::ProposalExecutionOutcome::FatalFailed);
        }
        AppointmentVotes::on_legislation_vote_finalized(id, approved)
    }

    fn can_cancel_passed_proposal(
        id: u128,
    ) -> Result<voteengine::types::ProposalCancelDecision, sp_runtime::DispatchError> {
        AppointmentVotes::can_cancel_passed_proposal(id)
    }

    fn on_execution_failed_terminal(id: u128) -> DispatchResult {
        AppointmentVotes::on_execution_failed_terminal(id)
    }
}

impl voteengine::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type MaxVoteNonceLength = ConstU32<64>;
    type MaxVoteSignatureLength = ConstU32<64>;
    type MaxAutoFinalizePerBlock = ConstU32<2_048>;
    type MaxAutoFinalizeWeightPerBlock = VotingMaintenanceBudget;
    type MaxExecutionWeightPerBlock = VotingMaintenanceBudget;
    type MaxCleanupWeightPerBlock = VotingMaintenanceBudget;
    type MaxProposalsPerExpiry = ConstU32<2_048>;
    type MaxInternalProposalMutexBindings = ConstU32<256>;
    type MaxActiveProposals = ConstU32<10>;
    type MaxProposalDataLen = ConstU32<{ 100 * 1024 }>;
    type MaxProposalObjectLen = ConstU32<{ 10 * 1024 * 1024 }>;
    type MaxModuleTagLen = ConstU32<32>;
    type MaxManualExecutionAttempts = ConstU32<3>;
    type ExecutionRetryGraceBlocks = VotingExecutionRetryGraceBlocks;
    type MaxExecutionRetryDeadlinesPerBlock = ConstU32<2_048>;
    type MaxPendingRetryExpirationsPerBlock = ConstU32<256>;
    type MaxCleanupStepsPerBlock = ConstU32<8>;
    type MaxCleanupActivationsPerBlock = ConstU32<64>;
    type CleanupKeysPerStep = ConstU32<256>;
    type CitizenIdentityReader = RuntimeCitizenIdentityReader;
    type PopulationProvider = crate::CitizenVote;
    type JointVoteResultCallback = RuntimeJointVoteResultCallback;
    type InternalVoteResultCallback = (
        ClosingInstitutionVotes,
        destroy::InternalVoteExecutor<Runtime>,
        BenchmarkInternalVote,
    );
    type InternalVoteProvider = RuntimeInternalVoteProvider;
    type MaxSnapshotVoters = MaxSnapshotVoters;
    type TimeProvider = pallet_timestamp::Pallet<Runtime>;
    type WeightInfo = voteengine::weights::SubstrateWeight<Runtime>;
    // 四类 timeout / cleanup / mode 终态副作用通过递归 Track tuple 派发。 / Four types of timeout / cleanup / mode end-state side effects are distributed by recursive Track tuple.
    type TrackHandlers = (
        InternalVote,
        (JointVote, (LegislateVote, (CitizenVote, ()))),
    );
    // 立法投票(立法与宪法协议):终态业务回调接 legislation，Track 接 legislatevote。 / Legislative voting (legislation and constitutional agreement): final business callback to legislation, Track to legislatevote.
    // ProposalOwner 决定由法律、任免或预算业务认领；B1 先装配法律业务壳。 / ProposalOwner decides to be claimed by law, appointment and dismissal or budget business; B1 first assembles the legal business shell.
    type LegislateVoteResultCallback = (
        Legislation,
        ClosingAppointmentVotes,
    );
    type CitizenVoteResultCallback = CitizenVote;
}

// Sub-pallet Config 注入。共用基础设施 voteengine::Config 已 impl 完; / Sub-pallet Config injection. Shared infrastructure voteengine::Config has been completed;
// sub-pallet 各自 Config 需 RuntimeEvent + 自家 WeightInfo。 / Sub-pallet each Config requires RuntimeEvent + its own WeightInfo.
impl internalvote::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = ClosingInstitutionRoles;
    type WeightInfo = internalvote::weights::SubstrateWeight<Runtime>;
}

impl jointvote::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = ClosingInstitutionRoles;
    type WeightInfo = jointvote::weights::SubstrateWeight<Runtime>;
}

impl citizenvote::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type MaxElectionCandidates = ConstU32<256>;
    // 互选选民来自 VotePlan 指定岗位的有效任职快照，不从 admins 推导。 / The valid job snapshots of the alternate voters from the designated positions of VotePlan are not derived from admins.
    type InstitutionRoleProvider = ClosingInstitutionRoles;
    type WeightInfo = citizenvote::weights::SubstrateWeight<Runtime>;
    type PopulationIdentity = RuntimeIdentityChange;
}

impl legislatevote::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = ClosingInstitutionRoles;
    type WeightInfo = legislatevote::weights::SubstrateWeight<Runtime>;
}

impl difficulty::Config for Runtime {
    type WeightInfo = difficulty::weights::SubstrateWeight<Runtime>;
}

frame_support::parameter_types! {
    pub const MaxDeclarationLen: u32 = 2048;
}

/// 将 Runtime 阶段接给私权机构校验。 / Expose the Runtime phase to private institutions.
pub struct RuntimeChainPhase;

impl entitybase::ChainPhaseCheck for RuntimeChainPhase {
    fn is_operation() -> bool {
        Genesis::phase() == ::genesis::chain::ChainPhase::Operation
    }
}

/// Build institutional genesis records after identity genesis data.
pub struct RuntimeGenesisSeeder;
impl RuntimeGenesisSeeder {
    pub(crate) fn seed_institutions() {
        PublicEntity::seed_genesis_institutions();
        PrivateEntity::seed_genesis_foundation();
    }
}
impl ::genesis::chain::GenesisInstitutionSeeder for RuntimeGenesisSeeder {
    fn seed() {
        Self::seed_institutions();
    }
}

impl ::genesis::chain::Config for Runtime {
    type WeightInfo = ::genesis::chain::SubstrateWeight<Runtime>;
    type MaxDeclarationLen = MaxDeclarationLen;
    type InstitutionSeeder = RuntimeGenesisSeeder;
}

// 跨链国家货币映射的多资产内核，外部原生资产管理调用保持关闭。 / Multi-asset ledger for national-currency representations; external asset management remains disabled.
parameter_types! {
    /// 资产 metadata 字符串字段长度上限(name / symbol / description), / Asset metadata string field length limit (name / symbol / description),
    pub const AssetsStringLimit: u32 = 64;
    /// 单批 destroy 时一次清理的账户/审批上限。 / The upper limit of the account/approval cleared at the time of a single batch of destroy.
    pub const AssetsRemoveItemsLimit: u32 = 1000;
    /// pallet_assets 自身 deposit 系列常量；均设为 0，不承担业务收费职责。 / pallet_assets own deposit series constants; all set to 0, do not bear the responsibility of business charges.
    pub const AssetsDepositZero: Balance = 0;
}

impl pallet_assets::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Balance = Balance;
    type RemoveItemsLimit = AssetsRemoveItemsLimit;
    type AssetId = u32;
    type AssetIdParameter = codec::Compact<u32>;
    type Currency = Balances;
    /// 外部 extrinsic 全部被 RuntimeCallFilter reject,这里 origin 设啥不影响实际入口。 / External extrinsic are all rejected by RuntimeCallFilter, and the origin setting here does not affect the actual entrance.
    /// CreateOrigin 接 EnsureSigned 仅为满足 trait Success=AccountId 约束; / CreateOrigin connects to EnsureSigned only to meet the trait Success=AccountId constraint;
    /// 跨链协议通过 fungibles trait 操作内核；Root 为底层管理来源。 / The cross-chain protocol uses fungibles traits; Root remains the underlying administrative origin.
    /// (Create / Mutate)直接调内核 API,不走 extrinsic origin 路径。 / (Create / Mutate) Directly tune the kernel API without taking the extrinsic origin path.
    type CreateOrigin =
        frame_support::traits::AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId>>;
    type ForceOrigin = frame_system::EnsureRoot<AccountId>;
    type AssetDeposit = AssetsDepositZero;
    type AssetAccountDeposit = AssetsDepositZero;
    type MetadataDepositBase = AssetsDepositZero;
    type MetadataDepositPerByte = AssetsDepositZero;
    type ApprovalDeposit = AssetsDepositZero;
    type StringLimit = AssetsStringLimit;
    type Freezer = ();
    type Holder = ();
    type Extra = ();
    type CallbackHandle = ();
    type ReserveData = ();
    type WeightInfo = pallet_assets::weights::SubstrateWeight<Runtime>;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = ();
}

// 兑换只复用上游资产与资金池内核；本币、外来币和LP份额不混账。 / Exchange reuses upstream kernels with separate native, foreign, and LP ledgers.
pub type ExchangeAsset = crosschain::exchange::Asset;
pub type NativeAndAssets = frame_support::traits::fungible::UnionOf<
    Balances,
    Assets,
    frame_support::traits::fungible::NativeFromLeft,
    ExchangeAsset,
    AccountId,
>;

parameter_types! {
    pub const AssetConversionPalletId: frame_support::PalletId = frame_support::PalletId(*b"py/ascon");
    pub const ExchangeNative: ExchangeAsset = ExchangeAsset::Native;
    pub const ExchangeWithdrawalFee: sp_runtime::Permill = sp_runtime::Permill::zero();
    pub const ExchangeLpFee: sp_runtime::Permill = genesis::core_const::EXCHANGE_LP_FEE;
    // 单位为LP最小份额，不套用任何货币的小数位。 / Units are minimum LP shares, not currency decimals.
    pub const ExchangeMinLiquidity: Balance = 1;
}

impl pallet_assets::Config<pallet_assets::Instance1> for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Balance = Balance;
    type AssetId = u32;
    type AssetIdParameter = codec::Compact<u32>;
    type ReserveData = ();
    type Currency = Balances;
    type CreateOrigin =
        frame_support::traits::AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId>>;
    type ForceOrigin = frame_system::EnsureRoot<AccountId>;
    type AssetDeposit = AssetsDepositZero;
    type AssetAccountDeposit = AssetsDepositZero;
    type MetadataDepositBase = AssetsDepositZero;
    type MetadataDepositPerByte = AssetsDepositZero;
    type ApprovalDeposit = AssetsDepositZero;
    type StringLimit = AssetsStringLimit;
    type Holder = ();
    type Freezer = ();
    type Extra = ();
    type CallbackHandle = ();
    type RemoveItemsLimit = AssetsRemoveItemsLimit;
    type WeightInfo = pallet_assets::weights::SubstrateWeight<Runtime>;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = ();
}

/// 仅开放本币与已验收的外来国家资产，不添加另一份币种表。 / Accept native/verified-foreign pairs without a second currency registry.
pub fn exchange_pair_allowed(a: &ExchangeAsset, b: &ExchangeAsset) -> bool {
    crosschain::exchange::pair_allowed::<Runtime>(a, b)
}

pub(crate) fn exchange_call_assets_allowed(call: &pallet_asset_conversion::Call<Runtime>) -> bool {
    crosschain::exchange::call_assets_allowed::<Runtime>(call)
}

/// 签名及费用路由复用兑换模块的同账户校验。 / Signing and fee routing share the swap module's same-account policy.
pub fn exchange_same_account(who: &AccountId, call: &RuntimeCall) -> bool {
    let RuntimeCall::AssetConversion(call) = call else {
        return true;
    };
    crosschain::exchange::same_account::<Runtime>(who, call)
}

pub type RuntimeExchangeWeights = crosschain::weights::ExchangeWeight<Runtime>;

impl pallet_asset_conversion::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Balance = Balance;
    type HigherPrecisionBalance = sp_core::U256;
    type AssetKind = ExchangeAsset;
    type Assets = NativeAndAssets;
    type PoolId = (ExchangeAsset, ExchangeAsset);
    type PoolLocator = pallet_asset_conversion::WithFirstAsset<
        ExchangeNative,
        AccountId,
        ExchangeAsset,
        pallet_asset_conversion::AccountIdConverter<AssetConversionPalletId, Self::PoolId>,
    >;
    type PoolAssetId = u32;
    type PoolAssets = crate::PoolAssets;
    type LPFee = ExchangeLpFee;
    type PoolSetupFee = ConstU128<0>;
    type PoolSetupFeeAsset = ExchangeNative;
    type PoolSetupFeeTarget = ();
    type LiquidityWithdrawalFee = ExchangeWithdrawalFee;
    type MintMinLiquidity = ExchangeMinLiquidity;
    type MaxSwapPathLength = ConstU32<2>;
    type PalletId = AssetConversionPalletId;
    type WeightInfo = RuntimeExchangeWeights;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = pallet_asset_conversion::NativeOrWithIdFactory<u32>;
}

frame_support::parameter_types! {
    pub const CrossChainCountry: [u8; 2] = genesis::cid::code::COUNTRY_CODE;
    pub const CrossChainDecimals: u8 = genesis::core_const::TOKEN_DECIMALS as u8;
}

pub struct CrossChainRegistrationMetadata;
impl frame_support::traits::Get<sp_core::H256> for CrossChainRegistrationMetadata {
    fn get() -> sp_core::H256 {
        use genesis::core_const::*;
        let entry = genesis::cid::code::COUNTRY_ENTRY;
        crosschain::registration_metadata(
            CHAIN_NAME,
            CHAIN_ID,
            entry.chain_type,
            entry.protocol_id,
            CrossChainCountry::get(),
            CC58_FORMAT,
            TOKEN_SYMBOL,
            CrossChainDecimals::get(),
            entry.properties.signature_algorithms.transaction,
            entry.properties.signature_algorithms.finality,
        )
    }
}
impl crosschain::Config for Runtime {
    type Currency = Balances;
    type Assets = Assets;
    type Time = crate::Timestamp;
    type Country = CrossChainCountry;
    type NativeDecimals = CrossChainDecimals;
    type RegistrationMetadata = CrossChainRegistrationMetadata;
    type FeeCharger =
        onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>;
    type WeightInfo = crosschain::weights::SubstrateWeight<Runtime>;
}
