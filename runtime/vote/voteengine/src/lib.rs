//! 提供四类投票共用的提案状态、调度、执行重试及维护入口。 / Provide the proposal status, scheduling, execution retry and maintenance entrances shared by four types of voting.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
pub mod benchmarks;
mod callbacks;
pub mod cleanup;
#[path = "institution_cleanup.rs"]
mod institution_cleanup;
pub mod data;
mod execution;
mod expiry;
// 同一文件内维护编号与索引，同时保留原有公开模块路径。 / Keep identifiers and indexes in one file with their public module paths intact.
#[path = "index.rs"]
mod indexes;
mod lifecycle;
mod publication;
// 配额和互斥共用一个文件，各自沿用原有公开模块路径。 / Limits and mutexes share a file and retain their public module paths.
#[path = "limit.rs"]
mod limits;
pub use indexes::{id, index};
pub use limits::{limit, mutex};
pub mod snapshot;
pub mod tracks;
pub mod traits;
pub mod types;
pub mod weights;

use crate::weights::WeightInfo as _;
use frame_system::pallet_prelude::BlockNumberFor;
pub use identity::{CitizenSubject, PopulationData, PopulationScope};
pub use pallet::*;

pub use tracks::*;
pub use traits::*;
pub use types::*;

use core::marker::PhantomData;
use frame_support::{dispatch::DispatchResult, traits::Get, weights::Weight};

/// 从 Runtime 最大区块权重派生独立维护管线预算。 / Independent maintenance pipeline budget is derived from the maximum block weight of Runtime.
///
/// 该配置类型不属于 benchmark 生成物，避免重生 `weights.rs` 时被覆盖。 / This configuration type is not a benchmark product to avoid being overwritten when reborn `weights.rs`.
pub struct BlockWeightFraction<T, const DIVISOR: u64>(PhantomData<T>);

impl<T: frame_system::Config, const DIVISOR: u64> Get<Weight> for BlockWeightFraction<T, DIVISOR> {
    fn get() -> Weight {
        let divisor = DIVISOR.max(1);
        let max = <T as frame_system::Config>::BlockWeights::get().max_block;
        Weight::from_parts(max.ref_time() / divisor, max.proof_size() / divisor)
    }
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;

    use frame_support::{pallet_prelude::*, Blake2_128Concat, Identity, Twox64Concat};
    use frame_system::pallet_prelude::*;

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        #[pallet::constant]
        type MaxVoteNonceLength: Get<u32>;

        #[pallet::constant]
        type MaxVoteSignatureLength: Get<u32>;

        /// 每个区块自动处理的“到期提案”上限，避免 on_initialize 无界增长。 / The upper limit of the "expiration proposal" automatically processed by each block avoids on_initialize unlimited growth.
        #[pallet::constant]
        type MaxAutoFinalizePerBlock: Get<u32>;

        /// 自动终结类别的预算上界；维护总预算取三类上界最大值并共享。 / Automatically end the budget upper bound of the category; maintain the total budget to take the maximum value of the upper bound of the three categories and share it.
        type MaxAutoFinalizeWeightPerBlock: Get<Weight>;

        /// 执行类别的预算上界，与自动终结、清理共享本块维护总预算。 / The upper budget boundary of the execution category, and the total budget of this block is maintained with automatic termination and cleaning.
        type MaxExecutionWeightPerBlock: Get<Weight>;

        /// 清理类别的预算上界，与其它维护类别共享本块维护总预算。 / Clear the upper budget of the category and share the total maintenance budget of this block with other maintenance categories.
        type MaxCleanupWeightPerBlock: Get<Weight>;

        /// 单个到期区块允许挂载的提案 ID 上限，避免 expiry 桶无界增长。 / A single expiration block allows the upper limit of the proposed ID to be mounted to avoid the unlimited growth of the expiration bucket.
        #[pallet::constant]
        type MaxProposalsPerExpiry: Get<u32>;

        /// 单个提案最多持有的内部互斥锁 binding 数量。 / The maximum number of internal mutually exclusive locking bindings held by a single proposal.
        #[pallet::constant]
        type MaxInternalProposalMutexBindings: Get<u32>;

        /// 每个主体最多允许同时存在的活跃提案数量。 / Each subject allows the maximum number of active proposals that exist at the same time.
        ///
        /// 机构类主体以 CID 计数,个人多签以账户计数。 / Institutional subjects are counted by CID, and individuals are counted by account.
        #[pallet::constant]
        type MaxActiveProposals: Get<u32>;

        /// 每个区块最多执行多少个清理步骤，避免历史提案清理拖垮 on_initialize。 / How many cleaning steps can each block perform at most to avoid the historical proposal cleaning and dragging on_initialize.
        #[pallet::constant]
        type MaxCleanupStepsPerBlock: Get<u32>;

        /// 每块最多把多少个已到期任务从延迟 FIFO 激活到就绪 FIFO。 / How many expired tasks can be activated from delayed FIFO to ready FIFO for each block?
        #[pallet::constant]
        type MaxCleanupActivationsPerBlock: Get<u32>;

        /// 每个清理步骤最多删除多少条前缀项。 / How many prefix items can be deleted in each cleaning step?
        #[pallet::constant]
        type CleanupKeysPerStep: Get<u32>;

        /// 提案业务数据最大长度（字节），各业务模块序列化后的数据不超过此限制。 / The maximum length of the proposed business data (bytes), and the serialized data of each business module does not exceed this limit.
        #[pallet::constant]
        type MaxProposalDataLen: Get<u32>;

        /// 提案大对象数据最大长度（字节），用于 runtime wasm 等大载荷。 / The maximum length (bytes) of the proposed large object data is used for large loads such as runtime wasm.
        #[pallet::constant]
        type MaxProposalObjectLen: Get<u32>;

        /// 业务模块标识最大长度，用于 ProposalOwner 绑定。 / The maximum length of the business module identification is used for ProposalOwner binding.
        #[pallet::constant]
        type MaxModuleTagLen: Get<u32>;

        /// 自动执行失败后允许的最大手动失败次数。 / The maximum number of manual failures allowed after automatic execution failure.
        #[pallet::constant]
        type MaxManualExecutionAttempts: Get<u32>;

        /// 自动执行失败后等待管理员手动执行的宽限区块数。 / After the automatic execution fails, the number of grace blocks waiting for the administrator to manually execute.
        #[pallet::constant]
        type ExecutionRetryGraceBlocks: Get<BlockNumberFor<Self>>;

        /// 单个区块最多处理多少个执行重试超时提案。 / How many execution retry timeout proposals can be processed by a single block?
        #[pallet::constant]
        type MaxExecutionRetryDeadlinesPerBlock: Get<u32>;

        /// 每块最多处理多少个因 deadline 重排失败进入待处理队列的 retry 提案。 / How many retry proposals can be processed for each block to enter the pending queue due to deadline rearrangem failure.
        #[pallet::constant]
        type MaxPendingRetryExpirationsPerBlock: Get<u32>;

        type CitizenIdentityReader: CitizenIdentityReader<Self::AccountId>;

        type JointVoteResultCallback: JointVoteResultCallback;
        /// 内部投票终态回调(对称于 `JointVoteResultCallback`)。 / Internal voting end-state callback (symmetrical to `JointVoteResultCallback`).
        /// Runtime 用 tuple 注册多个业务模块的 Executor,投票引擎在提案进入 / Runtime uses tuple to register the Executor of multiple business modules, and the voting engine enters the proposal.
        /// `STATUS_PASSED` / `STATUS_REJECTED` 时广播到每个成员。 / Broadcast to each member when `STATUS_PASSED` / `STATUS_REJECTED`.
        type InternalVoteResultCallback: InternalVoteResultCallback;
        type InternalVoteProvider: InternalVoteProvider<Self::AccountId>;
        /// 单个机构岗位人员快照的最大人数；个人快照使用独立上限。 / The maximum number of snapshots of individual institutional positions; individual snapshots use an independent upper limit.
        #[pallet::constant]
        type MaxSnapshotVoters: Get<u32>;

        /// 时间源，用于提案 ID 编码年份。 / Time source, used for proposal ID coding year.
        type TimeProvider: frame_support::traits::UnixTime;

        type WeightInfo: crate::weights::WeightInfo;

        /// 四类投票 Track 的统一生命周期路由。 / The unified lifecycle route of the four types of voting Track.
        ///
        /// Runtime 使用递归 tuple 注册 sub-pallet；核心不再维护 mode/stage 分支。 / Runtime uses recursive tuple to register sub-pallet; the kernel no longer maintains the mode/stage branch.
        type TrackHandlers: crate::tracks::ProposalTracks<BlockNumberFor<Self>, Self::AccountId>;

        /// 立法投票终态业务回调(立法与宪法协议),由 legislation 业务壳实现。 / Legislative voting final business callback (legislation and constitutional agreement), which is realized by the legislation business shell.
        /// 核心在 PROPOSAL_KIND_LEGISLATION 提案达终态时按 kind 广播。第1步装 `()`。 / The core broadcasts by kind when the PROPOSAL_KIND_LEGISLATION proposal reaches the final state. Step 1 Install `()`.
        type LegislateVoteResultCallback: LegislateVoteResultCallback;

        /// 公民投票终态业务回调，可接收 citizenvote 生成的结果快照。 / The citizen voting completion callback can receive the result snapshot from citizenvote.
        type CitizenVoteResultCallback: CitizenVoteResultCallback;
    }

    use crate::weights::WeightInfo;

    pub type VoteNonceOf<T> = BoundedVec<u8, <T as Config>::MaxVoteNonceLength>;
    pub type VoteSignatureOf<T> = BoundedVec<u8, <T as Config>::MaxVoteSignatureLength>;

    /// VoteEngine 主 pallet on-chain storage 版本。 / VoteEngine main pallet on-chain storage version.
    ///
    /// 布局:提案主键纯单调 u128 + ProposalDisplayId 展示号 + / Layout: Proposal primary key pure monotone u128 + ProposalDisplayId display number +
    /// ProposalsByCode/Institution/Owner/Year 4 张反向索引,创世直写,无历史回填。 / ProposalsByCode/Institution/Owner/Year 4 reverse indexes, direct writing of creation, no historical backfill.
    pub const STORAGE_VERSION: StorageVersion = StorageVersion::new(1);

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 当前提案年份（用于年度计数器重置）。 / Current proposal year (used for annual counter reset).
    #[pallet::storage]
    pub type CurrentProposalYear<T> = StorageValue<_, u32, ValueQuery>;

    /// 当前年份内的提案计数器（每年从 0 开始）。 / Proposal counter in the current year (starting from 0 per year).
    #[pallet::storage]
    pub type YearProposalCounter<T> = StorageValue<_, u64, ValueQuery>;

    /// 主键计数器:下一次 `allocate_proposal_id` 要返回的 u128。 / Primary key counter: The u128 to be returned next time `allocate_proposal_id`.
    ///
    /// 双层 ID 设计:主键 `proposal_id` 全局单调累加,跨业务/跨年/跨机构唯一; / Double-layer ID design: primary key `proposal_id` global monotonous accumulation, cross-business/cross-year/cross-institution unique;
    /// 展示号 `(year, seq_in_year)` 单独存于 `ProposalDisplayId[id]` 反查表, / The display number `(year, seq_in_year)` is stored separately in the `ProposalDisplayId[id]` reverse check form,
    /// 渲染层基于其拼成 "2026000123" 风格,**与主键解耦**。 / The rendering layer is based on its "2026000123" style, **decoupled with the primary key**.
    #[pallet::storage]
    #[pallet::getter(fn next_proposal_id)]
    pub type NextProposalId<T> = StorageValue<_, u128, ValueQuery>;

    /// 全局提案表：proposal_id → 提案元数据（类型/阶段/状态/起止区块/机构等）。 / Global proposal table: proposal_id → proposal metadata (type/stage/status/start and end block/organization, etc.).
    /// 由 `create_internal_proposal` 写入，`set_status_and_emit` 更新状态，超时清理自动删除。 / Written by `create_internal_proposal`, `set_status_and_emit` updates the status, and the timeout cleanup is automatically deleted.
    #[pallet::storage]
    #[pallet::getter(fn proposals)]
    pub type Proposals<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        Proposal<BlockNumberFor<T>, T::AccountId>,
        OptionQuery,
    >;

    /// 回调执行作用域：只在拒绝回调或异步执行队列调用业务回调期间临时存在。 / Callback execution scope: It only exists temporarily during the callback rejection or asynchronous execution queue call business callback.
    ///
    /// 生产业务模块通过回调返回 `ProposalExecutionOutcome`；该作用域保护 / The production business module returns `ProposalExecutionOutcome` through callback; this scope protection
    /// 测试和回调执行入口，避免非回调路径绕过最终事件和互斥锁释放逻辑。 / Test and callback execution entrance to avoid the non-back path bypassing the final event and mutual exclusion lock release logic.
    #[pallet::storage]
    pub type CallbackExecutionScopes<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, (), OptionQuery>;

    /// 以“阶段截止区块”索引提案，用于 on_initialize 自动超时结算。 / Index the proposal with "stage cut-off block" for on_initialize automatic timeout settlement.
    #[pallet::storage]
    #[pallet::getter(fn proposals_by_expiry)]
    pub type ProposalsByExpiry<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        BlockNumberFor<T>,
        BoundedVec<u128, <T as Config>::MaxProposalsPerExpiry>,
        ValueQuery,
    >;

    /// 自动结算游标：记录上个区块未处理完的过期桶。 / Automatic settlement cursor: record the expired buckets that have not been processed in the last block.
    #[pallet::storage]
    #[pallet::getter(fn pending_expiry_bucket)]
    pub type PendingExpiryBucket<T: Config> = StorageValue<_, BlockNumberFor<T>, OptionQuery>;

    /// 分块清理游标：按提案维度逐步清理历史投票状态，避免 finalize 路径单次无界删除。 / Clean up the cursor in blocks: gradually clean up the historical voting status according to the proposal dimension to avoid the single boundaryless deletion of the finalize path.
    #[pallet::storage]
    pub type CleanupCursor<T> = StorageValue<_, BoundedVec<u8, ConstU32<64>>, OptionQuery>;
    /// 待过期表的轮转位置；仅记录维护进度。 / The rotation position of the waiting table; only record the maintenance progress.
    #[pallet::storage]
    pub type RetryCursor<T> = StorageValue<_, BoundedVec<u8, ConstU32<64>>, OptionQuery>;

    #[pallet::storage]
    #[pallet::getter(fn pending_cleanup_stage)]
    pub type PendingProposalCleanups<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, PendingCleanupStage, OptionQuery>;

    /// 历史个人多签快照按原来的 64 人上限解码和清理。 / Historical personal multisig snapshots retain the original 64-member decoding and cleanup.
    /// 机构投票使用岗位快照，当前个人多签由个人模块冻结名单。 / Institutional votes use role snapshots; current personal multisig freezes members in its pallet.
    #[pallet::storage]
    pub type AdminSnapshot<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        ProposalSubject<T::AccountId>,
        BoundedVec<T::AccountId, ConstU32<64>>,
        OptionQuery,
    >;

    /// 提案投票计划。联合提案必须在创建事务内绑定且只能绑定一次。 / Proposal voting plan. The joint proposal must be bound in the creation transaction and can only be bound once.
    #[pallet::storage]
    #[pallet::getter(fn proposal_vote_plan)]
    pub type ProposalVotePlans<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, crate::types::VotePlanOf<T::AccountId>, OptionQuery>;

    /// 提案冻结的机构岗位人员 CID。实际签名钱包由 identity 在投票时解析。 / The proposed frozen institutional position personnel CID. The actual signature wallet is parsed by identity when voting.
    #[pallet::storage]
    pub type RoleVoters<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        crate::types::RoleSubject<crate::types::CidNumber, crate::types::RoleCode>,
        BoundedVec<crate::types::CidNumber, T::MaxSnapshotVoters>,
        OptionQuery,
    >;

    /// 提案创建时冻结的机构岗位票据总数。 / The total number of institutional post bills frozen at the time of proposal creation.
    ///
    /// 数量等于该机构全部投票岗位快照中的有效任职席位之和，不按账户去重； / The number is equal to the sum of the valid seats in the snapshot of all voting positions of the institution, and it is not weighed according to the account;
    /// 具体资格始终由 `RoleVoters` 中的完整 CID + 岗位码校验。 / Specific qualifications are always verified by the complete CID + job code in `RoleVoters`.
    #[pallet::storage]
    pub type InstitutionTicketCountSnapshot<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        crate::types::CidNumber,
        u32,
        OptionQuery,
    >;

    /// 提案业务数据（由各业务模块序列化后写入，投票引擎统一存储和清理）。 / Proposal business data (serialized and written by each business module, and the voting engine stores and cleans up uniformly).
    #[pallet::storage]
    #[pallet::getter(fn proposal_data)]
    pub type ProposalData<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, BoundedVec<u8, T::MaxProposalDataLen>, OptionQuery>;

    /// 提案 owner：proposal_id → 业务模块 MODULE_TAG。 / Proposal owner: proposal_id → business module MODULE_TAG.
    ///
    /// ProposalOwner 是投票引擎分发自动执行、手动重试和取消的唯一归属来源。 / ProposalOwner is the only source of ownership for automatic execution, manual retry and cancellation of voting engine distribution.
    /// 业务模块不再只依赖 ProposalData 前缀自认领，避免跨模块覆写后静默跳过。 / Business modules no longer rely only on ProposalData prefix self-claim, avoiding silent skipping after cross-module overwriting.
    #[pallet::storage]
    #[pallet::getter(fn proposal_owner)]
    pub type ProposalOwner<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, BoundedVec<u8, T::MaxModuleTagLen>, OptionQuery>;

    /// 投票引擎根据 identity 四级人口数据生成的提案人口快照。 / The proposal population snapshot generated by the voting engine based on the population data of the fourth level of identity.
    /// 身份模块只提供人口数据和历史资格判断，不保存本投票快照。 / The identity module only provides population data and historical qualification judgment, and does not save the snapshot of this vote.
    #[pallet::storage]
    #[pallet::getter(fn proposal_population_snapshot)]
    pub type ProposalPopulationSnapshots<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        crate::types::ProposalPopulationSnapshot<BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 自动执行失败后的可重试状态。 / The retryable state after automatic execution failure.
    #[pallet::storage]
    #[pallet::getter(fn proposal_execution_retry_state)]
    pub type ProposalExecutionRetryStates<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, ExecutionRetryState<BlockNumberFor<T>>, OptionQuery>;

    /// 通过判定与业务执行解耦后的待执行队列。 / The queue to be executed after determining the decoupling from the business execution.
    #[pallet::storage]
    pub type PendingProposalExecutions<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        crate::types::PendingExecutionState<BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 自动业务执行达到失败上限后，等待补齐终态副作用的独立队列。 / After the automatic business execution reaches the failure limit, wait for the independent queue to complete the final side effect.
    ///
    /// 提案已经进入 EXECUTION_FAILED，后续只能登记延迟清理、释放业务侧 pending / The proposal has entered EXECUTION_FAILED, and the follow-up can only be registered to delay the cleanup and release the business side pending.
    /// 状态和执行 Track 终态钩子，绝不能再次调用通过提案的业务执行回调。 / Status and execution of the Track final state hook, and must not call the business execution callback through the proposal again.
    #[pallet::storage]
    pub type PendingTerminalFinalizations<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        crate::types::PendingExecutionState<BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 终态副作用连续失败达到上限后的 dead-letter 记录，供治理人工检查。 / Dead-letter records after the continuous failure of terminal side effects reaches the upper limit for manual examination.
    #[pallet::storage]
    pub type TerminalFinalizationDeadLetters<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, u8, OptionQuery>;

    /// 自动超时终结失败后的有限退避状态。 / Automatic timeout ends the limited retreat state after failure.
    #[pallet::storage]
    pub type AutoFinalizeRetryStates<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        crate::types::PendingExecutionState<BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 自动超时终结连续失败达到上限或重试桶已满后的 dead-letter 记录。 / Automatic timeout end dead-letter record after continuous failure reaches the upper limit or retry bucket is full.
    #[pallet::storage]
    pub type AutoFinalizeDeadLetters<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, u8, OptionQuery>;

    /// 执行重试 deadline 重排失败后的待处理队列。 / Execute the retry deadline to rearrow the pending queue after failure.
    ///
    /// 只要提案仍处于 PASSED + retry state，就必须保留一个可观测入口； / As long as the proposal is still in the PASSED + retry state, an observable entrance must be reserved;
    /// 不能因为 deadline 桶连续满而丢失后续 on_initialize 处理机会。 / You can't lose the subsequent on_initialize processing opportunity because the deadline bucket is continuously full.
    #[pallet::storage]
    pub type PendingExecutionRetryExpirations<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, BlockNumberFor<T>, OptionQuery>;

    /// 执行失败终态通知失败后的待处理队列。 / The pending queue after the execution failure end state notification failure.
    ///
    /// 提案已经进入 EXECUTION_FAILED 终态时，业务模块释放 pending 锁等 / When the proposal has entered the EXECUTION_FAILED terminal state, the business module releases the pending lock, etc.
    /// 清理通知不能被静默吞掉；失败后保留 proposal_id，后续 on_initialize 有界重试。 / The cleaning notification cannot be swallowed silently; after failure, keep the proposal_id, and the subsequent on_initialize will try again with a bound.
    #[pallet::storage]
    pub type PendingTerminalCleanups<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, (), OptionQuery>;

    /// 执行重试超时队列：retry_deadline → proposal_id 列表。 / Execute retry timeout queue: retry_deadline → proposal_id list.
    #[pallet::storage]
    #[pallet::getter(fn execution_retry_deadlines)]
    pub type ExecutionRetryDeadlines<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        BlockNumberFor<T>,
        BoundedVec<u128, T::MaxExecutionRetryDeadlinesPerBlock>,
        ValueQuery,
    >;

    /// 提案对象层元数据（对象类型 / 长度 / 哈希），由投票引擎统一存储和清理。 / The proposed object layer metadata (object type / length / hash) is stored and cleaned up by the voting engine.
    #[pallet::storage]
    #[pallet::getter(fn proposal_object_meta)]
    pub type ProposalObjectMeta<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, ProposalObjectMetadata<T::Hash>, OptionQuery>;

    /// 提案对象层原始数据（例如 runtime wasm），由投票引擎统一存储和清理。 / The original data of the proposal object layer (such as runtime wasm) is stored and cleaned up by the voting engine.
    #[pallet::storage]
    #[pallet::getter(fn proposal_object)]
    pub type ProposalObject<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, BoundedVec<u8, T::MaxProposalObjectLen>, OptionQuery>;

    /// 提案辅助元数据（创建时间、通过时间，由投票引擎统一存储和清理）。 / Proposal auxiliary metadata (creation time, approval time, unified storage and cleaning by the voting engine).
    #[pallet::storage]
    #[pallet::getter(fn proposal_meta)]
    pub type ProposalMeta<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, ProposalMetadata<BlockNumberFor<T>>, OptionQuery>;

    /// 独立编码，兼容无公告记录的存量提案和原有清理调度。
    #[pallet::storage]
    #[pallet::getter(fn proposal_publication)]
    pub type ProposalPublications<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, ProposalPublication<BlockNumberFor<T>>, OptionQuery>;

    /// 按大端截止高度与提案 ID 排序，可只读取最早到期的一项。
    #[pallet::storage]
    pub type InstitutionCleanupByExpiry<T> = StorageMap<_, Identity, [u8; 24], (), OptionQuery>;

    /// 生效的清理截止高度；迁入的存量任务保留原队列高度。
    #[pallet::storage]
    #[pallet::getter(fn institution_cleanup_deadline)]
    pub type InstitutionCleanupDeadline<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, BlockNumberFor<T>, OptionQuery>;

    /// 小档原子事务超限回滚后，该提案下次直接使用完整预算。
    #[pallet::storage]
    pub type InstitutionCleanupNeedsFullBudget<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, (), OptionQuery>;

    /// 重试桶挤满时记下实际落桶高度，机构提案结束时可以精确释放引用。
    #[pallet::storage]
    pub type InstitutionCleanupRetryBucket<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, BlockNumberFor<T>, OptionQuery>;

    /// 次序游标和升级时的旧队列尾部。只迁未开始清理的旧任务。
    #[pallet::storage]
    pub type InstitutionCleanupMigration<T> = StorageValue<_, (u64, u64), OptionQuery>;

    #[pallet::storage]
    pub type InstitutionCleanupMigrationStarted<T> = StorageValue<_, bool, ValueQuery>;

    /// 延迟清理 FIFO：序号 → 清理到期区块与 proposal_id。 / Delay cleaning FIFO: serial number → clean up the expiration block and proposal_id.
    ///
    /// 所有任务使用同一固定保留期，因此写入顺序即到期顺序；无需有界区块桶和顺延扫描。 / All tasks use the same fixed retention period, so the writing order is the expiration order; there is no need for bounded block buckets and delayed scanning.
    #[pallet::storage]
    pub type ScheduledCleanups<T: Config> =
        StorageMap<_, Twox64Concat, u64, ScheduledCleanup<BlockNumberFor<T>>, OptionQuery>;

    #[pallet::storage]
    pub type ScheduledCleanupHead<T> = StorageValue<_, u64, ValueQuery>;

    #[pallet::storage]
    pub type ScheduledCleanupTail<T> = StorageValue<_, u64, ValueQuery>;

    /// 已到期清理任务的公平 FIFO。每完成一个步骤，未结束任务排回队尾。 / The fair FIFO of the clearing task has expired. Every time you complete a step, go back to the end of the queue without finishing the task.
    #[pallet::storage]
    pub type PendingCleanupQueue<T> = StorageMap<_, Twox64Concat, u64, u128, OptionQuery>;

    #[pallet::storage]
    pub type PendingCleanupQueueHead<T> = StorageValue<_, u64, ValueQuery>;

    #[pallet::storage]
    pub type PendingCleanupQueueTail<T> = StorageValue<_, u64, ValueQuery>;

    /// 每个主体的活跃提案 ID 列表（全局管控，不区分提案类型，上限由 Runtime 配置）。 / List of active proposal IDs for each subject (highball control, no distinction between proposal types, and the upper limit is configured by Runtime).
    ///
    /// 机构类主体 key=ProposalSubject::InstitutionCid(cid_number); / Institutional class subject key=ProposalSubject::InstitutionCid(cid_number);
    /// 个人多签 key=ProposalSubject::PersonalAccount(account)。 / Personal multi-sign key=ProposalSubject::PersonalAccount(account).
    #[pallet::storage]
    #[pallet::getter(fn active_proposals_by_subject)]
    pub type ActiveProposalsBySubject<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        ProposalSubject<T::AccountId>,
        BoundedVec<u128, T::MaxActiveProposals>,
        ValueQuery,
    >;

    /// 同一主体的内部提案互斥状态。 / The internal proposals of the same subject are mutually exclusive.
    #[pallet::storage]
    #[pallet::getter(fn internal_proposal_mutex)]
    pub type InternalProposalMutexes<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        ProposalSubject<T::AccountId>,
        InternalProposalMutexState,
        OptionQuery,
    >;

    /// 提案持有的互斥锁列表，用于终态或联合投票进入联合公投阶段时释放。 / The list of mutually exclusive locks held by the proposal is used to be released in the final state or when the joint vote enters the joint referendum stage.
    #[pallet::storage]
    #[pallet::getter(fn proposal_mutex_bindings)]
    pub type ProposalMutexBindings<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        BoundedVec<InternalProposalMutexBinding<T::AccountId>, T::MaxInternalProposalMutexBindings>,
        ValueQuery,
    >;

    // ──── 双层 ID 与反向索引 ──── / ──── Double-layer ID and reverse index ────

    /// 提案展示号:`proposal_id → (year, seq_in_year)`。 / Proposal display number: `proposal_id → (year, seq_in_year)`.
    ///
    /// 主键纯单调 u128 溢出时拒绝分配;展示号在创建提案时同步写入,渲染走该表查询。 / The primary key is pure monotonous u128 and refuses to be assigned when overflowing; the display number is written synchronously when creating the proposal, and the table query is rendered.
    /// 客户端"2026-#000123"格式由前端基于本表内容拼接,链端不持有展示格式。 / The client "2026-#000123" format is spliced by the front-end based on the content of this table, and the chain end does not hold the display format.
    #[pallet::storage]
    pub type ProposalDisplayId<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, ProposalDisplayMeta, OptionQuery>;

    /// 反向索引:institution_code → 该机构码下所有提案 ID。 / Reverse index: institution_code → All proposal IDs under the institution code.
    /// 客户端按"国家储委会/省储委会/省储行/多签"分类查询时直接迭代该表,无需扫全表。 / The client directly iterates the table when querying according to the classification of "National Reserve Commission/Provincial Reserve Bank/Multi-signature", and there is no need to scan the whole table.
    #[pallet::storage]
    pub type ProposalsByCode<T: Config> =
        StorageDoubleMap<_, Twox64Concat, InstitutionCode, Twox64Concat, u128, (), OptionQuery>;

    /// 反向索引:cid_number → 该机构主体所有关联提案 ID。 / Reverse index: cid_number → All related proposal IDs of the main body of the institution.
    /// 机构详情页和订阅提案流以 CID 为唯一真源。 / The agency details page and subscription proposal flow take CID as the only true source.
    #[pallet::storage]
    pub type ProposalsByCid<T: Config> =
        StorageDoubleMap<_, Twox64Concat, CidNumber, Twox64Concat, u128, (), OptionQuery>;

    /// 反向索引:业务模块 MODULE_TAG → 该模块所有提案 ID。 / Reverse index: Business module MODULE_TAG → All proposal IDs of this module.
    /// "只看 runtime 升级提案 / 只看决议销毁提案"等视图走该表。 / "Only look at the runtime upgrade proposal / only look at the resolution destruction proposal" and other views follow the table.
    #[pallet::storage]
    pub type ProposalsByOwner<T: Config> = StorageDoubleMap<
        _,
        Twox64Concat,
        BoundedVec<u8, T::MaxModuleTagLen>,
        Twox64Concat,
        u128,
        (),
        OptionQuery,
    >;

    /// 反向索引:年份 → 该年所有提案 ID。 / Reverse index: Year → All proposal IDs of the year.
    /// 历史年份归档查询走该表,不再依赖主键的"年份编码"心智。 / The historical year archive query goes to this table, and no longer relies on the "year code" mind of the primary key.
    #[pallet::storage]
    pub type ProposalsByYear<T: Config> =
        StorageDoubleMap<_, Twox64Concat, u32, Twox64Concat, u128, (), OptionQuery>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 提案已创建，记录类型、阶段和截止区块。 / The proposal has been created, and the record type, stage and deadline block.
        ProposalCreated {
            proposal_id: u128,
            kind: u8,
            stage: u8,
            end: BlockNumberFor<T>,
        },
        /// 联合投票阶段非全票通过或超时，提案推进到联合公投阶段。 / If the joint voting stage is not unaniminallly passed or timed, the proposal will be advanced to the joint referendum stage.
        ProposalAdvancedToReferendum {
            proposal_id: u128,
            referendum_end: BlockNumberFor<T>,
            eligible_total: u64,
        },
        /// 投票阶段完成或执行状态变化；PASSED 是执行授权/可重试态，不是终态。 / The voting stage is completed or the execution status changes; PASSED is the execution authorization/retryable state, not the final state.
        ProposalFinalized { proposal_id: u128, status: u8 },
        /// 自动执行失败，提案进入 PASSED 可重试态。 / Automatic execution fails, and the proposal enters the PASSED state and can be retryed.
        ProposalExecutionRetryScheduled {
            proposal_id: u128,
            retry_deadline: BlockNumberFor<T>,
        },
        /// 管理员手动执行已尝试。 / The administrator has tried to execute it manually.
        ProposalExecutionRetried {
            proposal_id: u128,
            manual_attempts: u8,
            outcome: u8,
        },
        /// PASSED 可重试提案超过宽限期，转入执行失败终态。 / PASSED can retry the proposal beyond the grace period and transfer to the final state of execution failure.
        ProposalExecutionRetryExpired { proposal_id: u128 },
        /// retry deadline 无法重新登记到 deadline 桶，已进入待处理重试队列。 / Retry deadline cannot be re-registered to the deadline bucket and has entered the pending retry queue.
        ProposalExecutionRetryExpirationQueued {
            proposal_id: u128,
            retry_deadline: BlockNumberFor<T>,
        },
        /// 执行失败终态通知业务模块失败，已进入待处理重试队列。 / The end state of execution failure notifies the failure of the business module and has entered the pending retry queue.
        ProposalTerminalCleanupQueued { proposal_id: u128 },
        /// 待处理的执行失败终态通知已补偿完成。 / The pending execution failure final state notification has been compensated for.
        ProposalTerminalCleanupCompleted { proposal_id: u128 },
        /// 管理员取消 PASSED 可重试提案，转入执行失败终态。 / The administrator cancels the PASSED can retry the proposal and transfers to the execution failure final state.
        ProposalExecutionCancelled { proposal_id: u128 },
        /// 通过提案已进入异步业务执行队列。 / It has entered the asynchronous business execution queue through the proposal.
        ProposalExecutionQueued { proposal_id: u128 },
        /// 回调错误后已按指数退避登记下一次执行。 / After the callback error, the next execution has been withdrawn according to the index.
        ProposalExecutionDeferred {
            proposal_id: u128,
            attempts: u8,
            next_attempt_at: BlockNumberFor<T>,
        },
        /// 回调连续错误达到上限，已进入执行失败终态。 / The continuous error of the callback has reached the upper limit and has entered the execution failure terminal state.
        ProposalExecutionDeadLettered { proposal_id: u128, attempts: u8 },
        /// EXECUTION_FAILED 的终态副作用失败，已按指数退避。 / The final side effect of EXECUTION_FAILED failed and has been avoided by index.
        ProposalTerminalFinalizationDeferred {
            proposal_id: u128,
            attempts: u8,
            next_attempt_at: BlockNumberFor<T>,
        },
        /// EXECUTION_FAILED 的终态副作用连续失败，已进入独立 dead-letter。 / The terminal side effects of EXECUTION_FAILED have failed continuously and have entered an independent dead-letter.
        ProposalTerminalFinalizationDeadLettered { proposal_id: u128, attempts: u8 },
        /// 自动超时终结失败，已退避到后续区块重试。 / The automatic timeout termination failed, and it has been retreated to the subsequent block to try again.
        ProposalAutoFinalizeDeferred {
            proposal_id: u128,
            attempts: u8,
            next_attempt_at: BlockNumberFor<T>,
        },
        /// 自动超时终结连续失败或重试桶已满，已进入 dead-letter。 / Automatic timeout ends continuous failure or retry bucket is full and has entered dead-letter.
        ProposalAutoFinalizeDeadLettered { proposal_id: u128, attempts: u8 },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 提案不存在或已被清理。 / The proposal does not exist or has been cleared.
        ProposalNotFound,
        /// 提案类型与当前操作不匹配（内部/联合）。 / The proposal type does not match the current operation (internal/joint).
        InvalidProposalKind,
        /// 提案所处阶段与当前操作不匹配（内部/联合/公民）。 / The stage of the proposal does not match the current operation (internal/joint/citizen).
        InvalidProposalStage,
        /// 提案状态不允许当前操作（例如已终结的提案不可投票）。 / The proposal status does not allow the current operation (for example, the finished proposal cannot be voted on).
        InvalidProposalStatus,
        /// 个人多签管理员快照缺失。 / The snapshot of the personal multi-sign administrator is missing.
        MissingAdminSnapshot,
        /// 投票计划尚未绑定或对应岗位投票人快照为空。 / The voting plan has not been bound or the snapshot of the corresponding position voter is empty.
        MissingVoterSnapshot,
        /// 提案已经绑定投票计划，禁止覆盖。 / The proposal has been bound to the voting plan, and it is forbidden to cover it.
        VotePlanAlreadyBound,
        /// 投票计划与提案、业务数据或业务对象不一致。 / The voting plan is inconsistent with the proposal, business data or business object.
        InvalidVotePlan,
        /// 机构标识不属于任何已知类型（NRC/PRC/PRB/多签）。 / The institutional identification does not belong to any known type (NRC/PRC/PRB/multi-sign).
        InvalidInstitution,
        /// 调用者无权执行此操作（非管理员或外部 extrinsic 直接调用）。 / The caller has no right to perform this operation (non-administrator or external extrinsic direct call).
        NoPermission,
        /// 投票已截止（当前区块 > end）。 / Voting has been closed (current block > end).
        VoteClosed,
        /// 提案尚未到期，不可手动触发超时结算。 / The proposal has not expired yet, and the timeout settlement cannot be triggered manually.
        VoteNotExpired,
        /// 同一身份已对该提案投过票。 / The same identity has voted on the proposal.
        AlreadyVoted,
        /// 提案已终结，不可重复结算。 / The proposal has been completed and cannot be settled repeatedly.
        ProposalAlreadyFinalized,
        /// 提案主键 u128 单调累加溢出(不得回绕)。 / The main key of the proposal u128 monotonous cumulative overflow (do not go back).
        ProposalIdOverflow,
        /// 年内提案计数器 u64 溢出，拒绝分配以防止年内展示序号回绕。 / The annual proposal counter overflows u64; reject allocation to prevent its display sequence number from wrapping.
        YearCounterOverflow,
        /// 单个到期区块的提案数超出上限。 / The number of proposals for a single due block exceeds the upper limit.
        TooManyProposalsAtExpiry,
        /// 该机构活跃提案数已达上限（10 个），需等待现有提案完成后再发起。 / The number of active proposals of the institution has reached the upper limit (10), and we need to wait for the completion of the existing proposals before launching.
        ActiveProposalLimitReached,
        /// 同一治理账户已有管理员集合变更提案活跃，普通提案需等待其结束。 / The same governance account has an active administrator collective change proposal, and the ordinary proposal needs to wait for its end.
        AdminSetMutationProposalActive,
        /// 同一治理账户已有普通提案活跃，管理员更换需等待普通提案结束。 / The same governance account has an active ordinary proposal, and the administrator needs to wait for the end of the general proposal to be replaced.
        RegularInternalProposalActive,
        /// 内部提案互斥计数溢出。 / Internal proposal mutual exclusion count overflow.
        InternalProposalMutexOverflow,
        /// 单个提案持有的互斥锁数量超出上限。 / The number of mutual exclusion locks held by a single proposal exceeds the upper limit.
        TooManyInternalProposalMutexBindings,
        /// 管理员更换提案不是当前治理账户的独占锁 owner。 / The administrator replacement proposal is not the exclusive lock owner of the current governance account.
        InternalProposalMutexOwnerMismatch,
        /// 提案尚未绑定业务 owner。 / The proposal has not been bound to the business owner.
        ProposalOwnerMissing,
        /// 提案 owner 与当前业务模块不匹配。 / The proposal owner does not match the current business module.
        ProposalOwnerMismatch,
        /// 提案业务数据已绑定，禁止跨模块覆写。 / The proposal business data has been bound, and cross-module overwriting is prohibited.
        ProposalDataAlreadyRegistered,
        /// 提案不是可手动执行状态。 / The proposal is not in a state that can be executed manually.
        ProposalNotRetryable,
        /// 手动执行失败次数已达上限。 / The number of manual execution failures has reached the upper limit.
        ManualExecutionAttemptsExceeded,
        /// 手动执行宽限期已过。 / The grace period for manual execution has passed.
        ExecutionRetryDeadlinePassed,
        /// 单个区块执行重试超时队列已满。 / The single block execution retry timeout queue is full.
        TooManyExecutionRetryDeadlines,
        /// owner 模块没有明确允许取消该 PASSED 重试提案。 / The owner module does not explicitly allow the cancellation of the PASSED retry proposal.
        ProposalCancellationNotAllowed,
        /// 兼容清理队列的递增序号已耗尽。
        CleanupQueueSequenceExhausted,
        /// identity 尚未把四级有效人口完整推进到当前 UTC+8 日期。 / Identity has not fully advanced the fourth-level effective population to the current UTC+8 date.
        PopulationDataNotReady,
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_initialize(n: BlockNumberFor<T>) -> Weight {
            use sp_runtime::traits::SaturatedConversion;
            let total = T::MaxAutoFinalizeWeightPerBlock::get()
                .max(T::MaxExecutionWeightPerBlock::get())
                .max(T::MaxCleanupWeightPerBlock::get());
            // 固定有界的队列搬移先执行，避免过去区块的截止桶被遗落。 / The fixed bounded queue move is executed first to avoid the cut-off bucket of the past block being left behind.
            let mut used = Self::process_execution_retry_deadlines(n);
            let reserve = T::WeightInfo::terminal_base()
                .saturating_mul(8)
                .saturating_add(T::WeightInfo::scheduled_base())
                .saturating_add(T::WeightInfo::cleanup_base());
            let first = n.saturated_into::<u64>() % 3;
            for offset in 0..3 {
                let available = total.saturating_sub(used).saturating_sub(reserve);
                match (first + offset) % 3 {
                    0 => {
                        used = used.saturating_add(Self::process_expiries(
                            n,
                            available.min(T::MaxAutoFinalizeWeightPerBlock::get()),
                        ))
                    }
                    1 => {
                        let budget = available.min(T::MaxExecutionWeightPerBlock::get());
                        let mut spent = Weight::zero();
                        let subfirst = (n.saturated_into::<u64>() / 3) % 3;
                        for sub in 0..3 {
                            let remaining = budget.saturating_sub(spent);
                            let value = match (subfirst + sub) % 3 {
                                0 => Self::process_pending_proposal_executions(n, remaining),
                                1 => Self::process_pending_terminal_finalizations(n, remaining),
                                _ => {
                                    Self::process_pending_execution_retry_expirations(n, remaining)
                                }
                            };
                            spent = spent.saturating_add(value);
                        }
                        used = used.saturating_add(spent);
                    }
                    _ => {
                        let budget = available.min(T::MaxCleanupWeightPerBlock::get());
                        let terminal = Self::process_pending_terminal_cleanups(budget);
                        let remaining = budget.saturating_sub(terminal);
                        let migrated = Self::migrate_institution_cleanup(remaining);
                        let remaining = remaining.saturating_sub(migrated);
                        // 两条清理路径轮流先取剩余预算。
                        let direct_first = n.saturated_into::<u64>() % 2 == 0;
                        let first = if direct_first {
                            Self::process_institution_cleanups(n, remaining)
                        } else {
                            Self::process_legacy_cleanups(n, remaining)
                        };
                        let remaining = remaining.saturating_sub(first);
                        let second = if direct_first {
                            Self::process_legacy_cleanups(n, remaining)
                        } else {
                            Self::process_institution_cleanups(n, remaining)
                        };
                        used = used.saturating_add(terminal).saturating_add(migrated)
                            .saturating_add(first).saturating_add(second);
                    }
                }
            }
            used
        }
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        // 引擎核心仅承载生命周期 extrinsic(超时结算 / 重试 / 取消)。 / The engine core only carries lifecycle extrinsic (timeout settlement / retry / cancellation).
        // mode-specific 投票 extrinsic 由各 sub-pallet 提供: / Mode-specific voting extrinsic is provided by each sub-pallet:
        //   - InternalVote::cast(20.0)
        //   - JointVote::cast_role_vote(21.0)
        //   - CitizenVote::cast_referendum(22.4)
        // call_index 从 3 起,0/1/2 留空。 / call_index from 3, 0/1/2 left blank.

        #[pallet::call_index(3)]
        #[pallet::weight(
            T::WeightInfo::finalize_proposal()
                .saturating_add(T::DbWeight::get().reads(1))
                .saturating_add(Pallet::<T>::track_timeout_weight(*proposal_id))
                .saturating_add(Pallet::<T>::institution_cleanup_schedule_weight())
        )]
        pub fn finalize_proposal(
            origin: OriginFor<T>,
            proposal_id: u128,
        ) -> DispatchResultWithPostInfo {
            let _who = ensure_signed(origin)?;
            let proposal = Proposals::<T>::get(proposal_id).ok_or(Error::<T>::ProposalNotFound)?;

            let result = <T::TrackHandlers as crate::tracks::ProposalTracks<
                BlockNumberFor<T>,
                T::AccountId,
            >>::finalize_timeout(&proposal, proposal_id)
            .ok_or(Error::<T>::InvalidProposalStage)?;
            result?;

            // 调用注解已按 proposal_id 叠加所属 Track 权重，无需再返回 actual_weight。 / The call annotation has been superimposed on the Track weight according to proposal_id, and there is no need to return actual_weight.
            Ok(().into())
        }

        /// 统一手动执行已通过但自动执行失败的提案。 / Unify the manual execution of proposals that have been passed but automatically failed.
        ///
        /// 业务模块不得再各自暴露 execute_xxx 重试入口；所有手动执行 / Business modules shall not be exposed to execute_xxx retry entrance; all manual execution
        /// 都必须经过投票引擎校验 PASSED 状态、机构岗位选民/个人管理员快照、 / All must go through the voting engine verification PASS status, institutional position voter/personal administrator snapshot,
        /// 重试次数和宽限期。 / The number of retrials and grace period.
        #[pallet::call_index(4)]
        #[pallet::weight(Pallet::<T>::retry_bound())]
        pub fn retry_passed_proposal(origin: OriginFor<T>, proposal_id: u128) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::retry_passed_proposal_inner(&who, proposal_id)
        }

        /// 统一取消已通过但无法继续执行的提案。 / Cancel the proposals that have been approved but cannot be continued to be implemented.
        ///
        /// 取消只允许 `PASSED -> EXECUTION_FAILED`，进入执行失败终态后 / Cancel only allow `PASSED -> EXECUTION_FAILED`, after entering the execution failure terminal state
        /// 不再允许重试或再次取消。 / Retry or cancel again is no longer allowed.
        #[pallet::call_index(5)]
        #[pallet::weight(T::WeightInfo::cancel_passed_proposal().saturating_add(Pallet::<T>::terminal_peak()))]
        pub fn cancel_passed_proposal(
            origin: OriginFor<T>,
            proposal_id: u128,
            _reason: BoundedVec<u8, T::MaxProposalDataLen>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::cancel_passed_proposal_inner(&who, proposal_id)
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

#[cfg(feature = "runtime-benchmarks")]
impl<T: Config> Pallet<T> {
    /// 基准仅准备已失败的终态，保留真实创建产生的owner、载荷及个人账户关联。 / The benchmark only prepares the failed end state, and retains the owner, payload and personal account associations generated by real creation.
    pub fn benchmark_terminal(proposal_id: u128) {
        Proposals::<T>::mutate(proposal_id, |proposal| {
            proposal.as_mut().expect("基准提案必须先真实创建").status = STATUS_EXECUTION_FAILED;
        });
    }

    /// 独立失败/忽略路径夹具；校验唯一owner及数据上限，只有基准Runtime包含此入口。 / Independent failure/ignore path fixtures; check the unique owner and data upper limit, only the benchmark Runtime contains this entrance.
    pub fn benchmark_proposal(proposal_id: u128, owner: &[u8], data: sp_std::vec::Vec<u8>) {
        assert!(data.starts_with(owner));
        let owner: frame_support::BoundedVec<u8, T::MaxModuleTagLen> =
            owner.to_vec().try_into().expect("基准owner越界");
        let data: frame_support::BoundedVec<u8, T::MaxProposalDataLen> =
            data.try_into().expect("基准data越界");
        Proposals::<T>::insert(
            proposal_id,
            Proposal {
                kind: PROPOSAL_KIND_INTERNAL,
                stage: STAGE_INTERNAL,
                status: STATUS_EXECUTION_FAILED,
                internal_code: Some(crate::types::PMUL),
                actor_cid_number: None,
                execution_account_id: Some(frame_benchmarking::account::<T::AccountId>(
                    "terminal-owner",
                    0,
                    0,
                )),
                subject_cid_numbers: Default::default(),
                start: 0u32.into(),
                end: 1u32.into(),
            },
        );
        ProposalOwner::<T>::insert(proposal_id, owner);
        ProposalData::<T>::insert(proposal_id, data);
    }
}

impl<T: Config> Pallet<T> {
    pub(crate) fn execution_peak() -> Weight {
        T::InternalVoteResultCallback::execution_weight()
            .max(T::JointVoteResultCallback::execution_weight())
            .max(T::LegislateVoteResultCallback::execution_weight())
            .max(T::CitizenVoteResultCallback::execution_weight())
    }
    pub(crate) fn retry_bound() -> Weight {
        T::WeightInfo::retry_passed_proposal().max(Self::execution_peak())
            .saturating_add(<<T as frame_system::Config>::SystemWeightInfo as frame_system::weights::WeightInfo>::set_code())
            .saturating_add(T::WeightInfo::cleanup_final(T::MaxInternalProposalMutexBindings::get())).saturating_add(Self::terminal_peak())
    }
    pub(crate) fn terminal_weight(kind: u8) -> Weight {
        match kind {
            PROPOSAL_KIND_INTERNAL => T::InternalVoteResultCallback::terminal_weight(),
            PROPOSAL_KIND_JOINT => T::JointVoteResultCallback::terminal_weight(),
            PROPOSAL_KIND_LEGISLATION => T::LegislateVoteResultCallback::terminal_weight(),
            PROPOSAL_KIND_ELECTION => T::CitizenVoteResultCallback::terminal_weight(),
            _ => Weight::zero(),
        }
    }
    pub(crate) fn terminal_bound() -> Weight {
        T::WeightInfo::finalize_proposal()
            .max(T::WeightInfo::cancel_passed_proposal())
            .saturating_add(T::WeightInfo::cleanup_final(
                T::MaxInternalProposalMutexBindings::get(),
            ))
            .saturating_add(Self::terminal_peak())
            .saturating_add(<T::TrackHandlers as crate::tracks::ProposalTracks<
                BlockNumberFor<T>,
                T::AccountId,
            >>::max_timeout_weight())
    }
    pub(crate) fn terminal_peak() -> Weight {
        T::InternalVoteResultCallback::terminal_weight()
            .max(T::JointVoteResultCallback::terminal_weight())
            .max(T::LegislateVoteResultCallback::terminal_weight())
            .max(T::CitizenVoteResultCallback::terminal_weight())
            .saturating_add(Self::institution_cleanup_schedule_weight())
    }
    pub(crate) fn budget_items(limit: u32, budget: Weight, base: Weight, per: Weight) -> usize {
        let remaining = budget.saturating_sub(base);
        let time = remaining.ref_time() / per.ref_time().max(1);
        let proof = if per.proof_size() == 0 {
            u64::MAX
        } else {
            remaining.proof_size() / per.proof_size()
        };
        u64::from(limit).min(time).min(proof) as usize
    }
}
