//! 维护广场帖子发布事实、会员订阅和创作者方案及价格治理。 / Maintain the facts of the square post release, member subscription and creator program and price governance.

#![cfg_attr(not(feature = "std"), no_std)]
//! # 广场内容业务模块 (square) / # Square Content Business Module (square)
//!
//! 本 pallet 是「广场内容域」的唯一链上模块，承载两类职责： / This pallet is the only on-chain module of the "Square Content Domain", which carries two types of responsibilities:
//! 1. 广场动态链上发布索引（`publish_post`）——只记录发布事实、内容哈希和存储回执， / 1. Release index on the square dynamic chain (`publish_post`) - only record the publication facts, content hash and store receipts,
//!    媒体内容必须保存在独立内容存储网络，不得写入 runtime storage。 / Media content must be stored in an independent content storage network and must not be written to runtime storage.
//! 2. 会员订阅自动扣款核（公民币单轨）——用户签名订阅后由 runtime 按共识时间戳和 / 2. Membership subscription automatic deduction check (citizen coin single track) - after the user signs the subscription, the runtime will stamp according to the consensus time and
//!    真实 UTC 公历自动扣款，只有用户签名取消才撤销持续扣款授权。 / Real UTC Gregorian calendar automatic deduction, only the user's signature cancellation can cancel the continuous deduction authorization.
//!
//! 订阅类型和公历换算见 [`subscription`]，自动扣款见 [`billing`]。 / See [`subscription`] for subscription type and Gregorian conversion, and see [`billing`] for automatic deduction.
//! 开发期零用户、重新创世模型：平台三档价由创世播种，不设任何迁移。 / Zero users in the development period, re-creation model: the three-stage price of the platform is sown by creation, and there is no migration.

pub use pallet::*;
#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarking;
pub mod billing;
pub mod proposal;
pub mod subscription;
pub mod weights;

pub use subscription::{
    BillingPeriod, CreatorTier, CreatorTierInput, CreatorTiers, IssuerKey, MembershipLevel,
    PeriodPrice, PeriodPrices, SubscriptionPlan, SubscriptionState, SubscriptionStatus,
    SuspendReason, TierId, TierName,
};

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::BoundedVec;
use scale_info::TypeInfo;
use sp_runtime::Debug;
use sp_std::vec::Vec;

/// 统一投票引擎 ProposalData 的模块前缀。 / The module prefix of the unified voting engine ProposalData.
pub const MODULE_TAG: &[u8] = b"sqr-sub";

/// 广场发布内容类型。枚举顺序已经进入跨端 SCALE 协议，禁止调整。 / The type of content released in the square. The enumeration order has entered the cross-end SCALE protocol, and adjustment is prohibited.
#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
pub enum SquarePostType {
    /// 公文。 / Official documents.
    Document = 0,
    /// 文章。 / Article.
    Article = 1,
    /// 视频。 / Video.
    Video = 2,
}

/// 广场发布分类；只能由 runtime 根据交易执行区块的身份派生。 / Square release classification; it can only be derived from runtime according to the identity of the transaction execution block.
#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
pub enum SquarePostCategory {
    /// 普通动态，所有 active CID 都可以发布。 / Ordinary dynamics, all active CIDs can be released.
    Normal = 0,
    /// 竞选动态，必须是 active CID 当前绑定且具有有效竞选身份的账户。 / The campaign dynamics must be an account currently bound by active CID and have a valid campaign identity.
    Campaign = 1,
}

/// 广场动态链上索引。 / Square dynamic chain index.
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct Square<AccountId, BlockNumber, PostId, CidNumber, StorageReceiptId> {
    pub post_id: PostId,
    /// 帖子唯一用户归属；CID 换绑不得改变历史帖子归属。 / The only user of the post belongs; CID binding cannot change the historical post attribution.
    pub cid_number: CidNumber,
    /// 本次发布交易的实际签名账户，仅作链上审计证据。 / The actual signature account of this transaction is only used as on-chain audit evidence.
    pub signer_account_id: AccountId,
    pub post_type: SquarePostType,
    pub post_category: SquarePostCategory,
    pub content_hash: [u8; 32],
    pub storage_receipt_id: StorageReceiptId,
    pub storage_until: u64,
    pub created_block: BlockNumber,
}

/// 公民身份读取适配器。 / Citizenship reading adapter.
///
/// runtime 负责把它接到 identity；本 pallet 不直接依赖具体身份 pallet。 / Runtime is responsible for receiving it to identity; this pallet does not directly rely on the specific identity pallet.
pub trait SquarePostCitizenIdentityProvider<AccountId> {
    /// 从当前签名账户解析 active CID，并完成正反绑定闭环校验。 / Analyze active CID from the current signature account and complete the closed-loop verification of positive and negative binding.
    fn active_cid_number(account_id: &AccountId) -> Option<Vec<u8>>;
    /// 从 active CID 解析当前绑定账户，并完成正反绑定闭环校验。 / Parse the current binding account from active CID and complete the closed-loop verification of positive and negative binding.
    fn current_account_id(cid_number: &[u8]) -> Option<AccountId>;
    /// Campaign 在 active CID 基础上额外要求有效竞选身份。 / Campaign requires an additional valid campaign status on the basis of active CID.
    fn is_campaign_eligible(cid_number: &[u8], account_id: &AccountId) -> bool;
    /// benchmark externalities 中播种可用身份；生产构建不暴露此入口。 / Sowing available identity in benchmark externalities; production construction does not expose this entrance.
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_seed_identity(account_id: &AccountId) -> Vec<u8>;
}

impl<AccountId> SquarePostCitizenIdentityProvider<AccountId> for () {
    fn active_cid_number(_account_id: &AccountId) -> Option<Vec<u8>> {
        None
    }

    fn current_account_id(_cid_number: &[u8]) -> Option<AccountId> {
        None
    }

    fn is_campaign_eligible(_cid_number: &[u8], _account_id: &AccountId) -> bool {
        false
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_seed_identity(_account_id: &AccountId) -> Vec<u8> {
        Vec::new()
    }
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;
    use frame_support::{
        ensure,
        pallet_prelude::*,
        traits::{Currency, UnixTime},
    };
    use frame_system::pallet_prelude::*;

    pub(crate) const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);
    pub(crate) const FREEDOM_PRICE_FEN: u128 = 199_900;
    pub(crate) const DEMOCRACY_PRICE_FEN: u128 = 599_900;
    pub(crate) const SPARK_PRICE_FEN: u128 = 5_999_900;

    pub type PostIdOf<T> = BoundedVec<u8, <T as Config>::MaxSquarePostIdLen>;
    pub type CidNumberOf<T> = BoundedVec<u8, <T as Config>::MaxSquareCidNumberLen>;
    pub type StorageReceiptIdOf<T> = BoundedVec<u8, <T as Config>::MaxSquareStorageReceiptIdLen>;
    pub type SquarePostOf<T> = Square<
        <T as frame_system::Config>::AccountId,
        BlockNumberFor<T>,
        PostIdOf<T>,
        CidNumberOf<T>,
        StorageReceiptIdOf<T>,
    >;

    /// 扣款余额类型。 / Type of debit balance.
    pub type BalanceOf<T> =
        <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

    /// 创作者收款主体以永久 CID 标识，实际收款账户在每次扣款时解析。 / The creator's collection subject is marked with permanent CID, and the actual collection account is analyzed at each deduction.
    pub type IssuerKeyOf<T> = IssuerKey<CidNumberOf<T>>;
    /// 订阅关系键：`(订阅者 CID, 收款主体)`，CID 换绑不改写业务真源。 / Subscription relationship key: `(subscriber CID, collection subject)`, CID binding does not rewrite the real source of the business.
    pub type SubKeyOf<T> = (CidNumberOf<T>, IssuerKeyOf<T>);

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        /// 公民身份与当前签名/收付款账户的唯一读取入口。 / The only reading entrance of citizenship and current signature/receipt and payment account.
        type Identity: SquarePostCitizenIdentityProvider<Self::AccountId>;

        /// 公民币扣款/收款货币。 / Citizen currency deduction/collection currency.
        type Currency: Currency<Self::AccountId>;

        /// 链上共识挂钟（`pallet_timestamp`）；自动扣款只使用该共识时间源。 / On-chain consensus wall clock (`pallet_timestamp`); automatic deduction only uses the consensus time source.
        type TimeProvider: UnixTime;

        /// 机构账户查询：平台会员收款方=公民链基金会费用账户由此派生。 / Institutional account inquiry: platform member payee = CitizenChain foundation fee account derived from this.
        type InstitutionAccountQuery: entitybase::InstitutionMultisigQuery<Self::AccountId>;

        /// 平台调价只能经统一内部投票引擎创建提案。 / Platform price adjustment can only create proposals through a unified internal voting engine.
        type InternalVoteEngine: engingcore::InternalVoteEngine<Self::AccountId>;

        /// 公民链基金会岗位业务授权真源。 / CitizenChain Foundation's job business authorization is the true source.
        type InstitutionRoleAuthorization: entitybase::InstitutionRoleAuthorizationQuery<
            Self::AccountId,
        >;

        #[pallet::constant]
        type MaxSquarePostIdLen: Get<u32>;
        #[pallet::constant]
        type MaxSquareCidNumberLen: Get<u32>;
        #[pallet::constant]
        type MaxSquareStorageReceiptIdLen: Get<u32>;
        /// 单区块最多处理的到期周期数；包含链停后恢复时的历史到期周期。 / The maximum number of expiration cycles processed by a single block; including the historical expiration cycle when the chain is stopped and restored.
        #[pallet::constant]
        type MaxSubscriptionRenewalsPerBlock: Get<u32>;
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 以 Worker 预生成的 post_id 作为链上发布索引主键。 / Use Worker's pre-generated post_id as the primary key of the on-chain release index.
    #[pallet::storage]
    pub type SquarePosts<T: Config> =
        StorageMap<_, Blake2_128Concat, PostIdOf<T>, SquarePostOf<T>, OptionQuery>;

    /// 每个 CID 累计成功发布数量，换绑账户不得重置。 / The cumulative number of successful releases for each CID cannot be reset.
    #[pallet::storage]
    pub type PublishedPostCountByCid<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, u64, ValueQuery>;

    /// 订阅关系真源：`(订阅者 CID, 收款主体 CID/平台) -> 订阅状态`。单 hasher 元组键。 / The true source of the subscription relationship: `(subscriber CID, receiving subject CID/platform) -> subscription status`. Single hasher tufle key.
    #[pallet::storage]
    pub type Subscriptions<T: Config> =
        StorageMap<_, Blake2_128Concat, SubKeyOf<T>, SubscriptionState, OptionQuery>;

    /// 自动扣款时间索引。第一键使用大端时间戳，使 storage 迭代顺序等于真实时间顺序。 / Automatic deduction time index. The first button uses the large-end time stamp to make the storage iteration order equal to the real time sequence.
    #[pallet::storage]
    pub type RenewalSchedule<T: Config> =
        StorageDoubleMap<_, Identity, [u8; 8], Blake2_128Concat, SubKeyOf<T>, (), OptionQuery>;

    /// 订阅关系到当前扣款时间的反向索引，供取消和换档精确移除旧调度。 / The subscription is related to the reverse index of the current deduction time, for the cancellation and gear change to accurately remove the old scheduling.
    #[pallet::storage]
    pub type RenewalIndex<T: Config> =
        StorageMap<_, Blake2_128Concat, SubKeyOf<T>, u64, OptionQuery>;

    /// 平台三档价（分）。链上可变真源，由公民链基金会经治理写入。 / Platform three-speed price (points). The variable true source on the chain is written by the CitizenChain Foundation.
    #[pallet::storage]
    pub type PlatformPrice<T: Config> =
        StorageMap<_, Twox64Concat, MembershipLevel, u128, OptionQuery>;

    /// 创作者链上付款套餐；只保存扣款所需的档位编号、周期和价格。 / Creator's on-chain payment package; only save the gear number, cycle and price required for deduction.
    #[pallet::storage]
    pub type CreatorPlans<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberOf<T>, CreatorTiers, ValueQuery>;

    /// 创作者档位名称链上真源；与付款计划分表，避免改变既有 `CreatorPlans` SCALE 编码。 / The real source on the creator's file name chain; and the payment plan sub-table, avoid changing the existing `CreatorPlans` SCALE code.
    #[pallet::storage]
    pub type CreatorTierNames<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberOf<T>,
        Blake2_128Concat,
        TierId,
        TierName,
        OptionQuery,
    >;

    /// 平台三档价创世播种：重新创世时无条件写入默认价，之后仅经统一内部投票调整。 / The third price of the platform is Genesis: the default price is unconditionally written when re-created, and then only adjusted by unified internal voting.
    #[pallet::genesis_config]
    pub struct GenesisConfig<T: Config> {
        pub _marker: PhantomData<T>,
    }

    impl<T: Config> Default for GenesisConfig<T> {
        fn default() -> Self {
            Self {
                _marker: PhantomData,
            }
        }
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            PlatformPrice::<T>::insert(MembershipLevel::Freedom, FREEDOM_PRICE_FEN);
            PlatformPrice::<T>::insert(MembershipLevel::Democracy, DEMOCRACY_PRICE_FEN);
            PlatformPrice::<T>::insert(MembershipLevel::Spark, SPARK_PRICE_FEN);
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 广场动态发布交易已入块。 / The dynamic release transaction of the square has been entered into the block.
        SquarePostPublished {
            post_id: PostIdOf<T>,
            cid_number: CidNumberOf<T>,
            signer_account_id: T::AccountId,
            post_type: SquarePostType,
            post_category: SquarePostCategory,
            content_hash: [u8; 32],
            storage_receipt_id: StorageReceiptIdOf<T>,
            storage_until: u64,
            created_block: BlockNumberFor<T>,
        },
        /// 首扣或 runtime 自动续费已经完成，并登记下一次真实公历扣款时间。 / The first deduction or runtime automatic renewal has been completed, and the next real Gregorian deduction time has been registered.
        SubscriptionCharged {
            subscriber_cid_number: CidNumberOf<T>,
            payer_account_id: T::AccountId,
            issuer: IssuerKeyOf<T>,
            plan: SubscriptionPlan,
            price_fen: u128,
            charged_at: u64,
            paid_until: u64,
        },
        /// 已取消但尚未到期的相同计划恢复，当前已付周期不重复扣款。 / The same plan that has been canceled but has not expired will be resumed, and the current paid cycle will not be deducted twice.
        SubscriptionResumed {
            subscriber_cid_number: CidNumberOf<T>,
            issuer: IssuerKeyOf<T>,
            paid_until: u64,
        },
        /// 续费被挂起（创作者改价待再签名 / 余额不足待充值再签），保留粉丝关系、退出续费调度。 / The renewal is suspended (the creator's price change needs to be signed again / the balance is insufficient to be recharged before signing), the fan relationship is retained, and the renewal schedule is withdrawn.
        SubscriptionSuspended {
            subscriber_cid_number: CidNumberOf<T>,
            issuer: IssuerKeyOf<T>,
            reason: SuspendReason,
            suspended_at: u64,
        },
        /// 创作者改价后订阅者到期前再签名，已授权价更新为当前价、当前周期不重复扣款。 / After the creator changes the price, the subscriber will sign before the expiration. The authorized price will be updated to the current price, and the current cycle will not be deducted repeatedly.
        SubscriptionReconsented {
            subscriber_cid_number: CidNumberOf<T>,
            issuer: IssuerKeyOf<T>,
            price_fen: u128,
        },
        /// 创作者掉平台会员，其粉丝订阅暂停扣费但保留、仍留调度，创作者恢复即自动续。 / If the creator loses the platform membership, the fan subscription fee will be suspended but retained and still scheduled, and the creator will be automatically renewed when it is restored.
        SubscriptionIssuerPaused {
            subscriber_cid_number: CidNumberOf<T>,
            issuer: IssuerKeyOf<T>,
            paused_at: u64,
        },
        /// 公历换算失效等真实失败，自动扣款已经终止。 / Real failures such as the failure of the Gregorian calendar conversion, and the automatic deduction has been terminated.
        SubscriptionRenewalStopped {
            subscriber_cid_number: CidNumberOf<T>,
            issuer: IssuerKeyOf<T>,
            stopped_at: u64,
        },
        /// 取消后 `paid_until` 之前的已付权益仍有效。 / After cancellation, the paid rights and interests before `paid_until` are still valid.
        SubscriptionCancelled {
            subscriber_cid_number: CidNumberOf<T>,
            issuer: IssuerKeyOf<T>,
            paid_until: u64,
        },
        /// 换挡立即生效：`charged_now` 为本次折算实际扣款额，`paid_until` 为新到期时间。 / The gear change will take effect immediately: `charged_now` is the actual deduction amount for this conversion, and `paid_until` is the new expiration time.
        SubscriptionPlanChanged {
            subscriber_cid_number: CidNumberOf<T>,
            payer_account_id: T::AccountId,
            issuer: IssuerKeyOf<T>,
            new_plan: SubscriptionPlan,
            charged_now: u128,
            paid_until: u64,
        },
        /// 创作者已经覆盖式更新自己的链上付款套餐。 / Creators have overwritten and updated their on-chain payment packages.
        CreatorPlansSet {
            creator_cid_number: CidNumberOf<T>,
            signer_account_id: T::AccountId,
            tier_count: u32,
        },
        /// 创作者只修改现有档位名称；价格、授权、续费调度和扣款状态均不改变。 / The creator only modifies the existing file name; the price, authorization, renewal scheduling and deduction status do not change.
        CreatorTierNameUpdated {
            creator_cid_number: CidNumberOf<T>,
            signer_account_id: T::AccountId,
            tier_id: TierId,
        },
        /// 平台价格调整提案已交给统一投票引擎。 / The platform price adjustment proposal has been submitted to the unified voting engine.
        PlatformPriceChangeProposed {
            proposal_id: u128,
            actor_cid_number: engingcore::types::CidNumber,
            membership_level: MembershipLevel,
            new_price_fen: u128,
        },
        /// 统一投票通过后，平台价格已落地。 / After the unified vote is passed, the platform price has been implemented.
        PlatformPriceChanged {
            proposal_id: u128,
            membership_level: MembershipLevel,
            old_price_fen: Option<u128>,
            new_price_fen: u128,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        EmptyPostId,
        FieldTooLong,
        DuplicatePostId,
        EmptyContentHash,
        EmptyStorageReceiptId,
        /// 当前签名账户没有 active CID 双向绑定。 / The current signed account does not have active CID two-way binding.
        CitizenIdentityUnavailable,
        /// 当前 CID 在交易执行区块没有尚未到期的平台会员权益。 / At present, CID has no platform membership rights and interests that have not expired in the transaction execution block.
        PlatformMembershipRequired,
        /// 不能订阅自己（创作者订阅）。 / You can't subscribe to yourself (creator subscription).
        CannotSubscribeSelf,
        /// 订阅记录不存在。 / The subscription record does not exist.
        SubscriptionNotFound,
        /// 收款主体与签名条款不匹配。 / The subject of the collection does not match the signature terms.
        PlanIssuerMismatch,
        /// 平台该档价未设置。 / The price of the platform has not been set.
        PlatformPriceNotSet,
        /// 公民链基金会费用账户不可派生（平台 CID 为创世固定常量，正常不发生，保留 fail-closed）。 / CitizenChain foundation fee account cannot be derived (the platform CID is a fixed constant of creation, which does not occur normally and is kept fail-closed).
        PlatformNotBound,
        /// 创作者不是当前有效平台会员（不能被订阅）。 / The creator is not a current valid platform member (cannot be subscribed).
        CreatorNotPlatformMember,
        /// 价格必须大于 0。 / The price must be greater than 0.
        ZeroPrice,
        /// 交易签名价已不等于当前平台价，客户端必须刷新后重新签名。 / The transaction signature price is no longer equal to the current platform price, and the client must refresh and re-sign.
        SignedPriceChanged,
        /// 已付款周期内条款锁定，不在 runtime 做换档折算。 / The terms have been pinned within the payment cycle, and the conversion is not done during the runtime.
        TermsLocked,
        /// 共识时间戳增加真实公历周期后超出可表示范围。 / The consensus time stamp exceeds the representable range after adding the real Gregorian calendar cycle.
        CalendarOverflow,
        /// 创作者付款档位不存在或缺少目标周期价格。 / The creator's payment slot does not exist or the target cycle price is missing.
        CreatorPlanNotFound,
        EmptyTierId,
        DuplicateTierId,
        DuplicateBillingPeriod,
        TooManyCreatorTiers,
        /// 档位名称不是有效 UTF-8、为空、含控制字符或首尾空白。 / The gear name is not valid UTF-8, empty, contains control characters or blank at the beginning and end.
        InvalidTierName,
        /// 档位名称超过 20 个 Unicode 标量或 80 个 UTF-8 字节。 / The file name exceeds 20 Unicode scaprars or 80 UTF-8 bytes.
        TierNameTooLong,
        /// 平台调价发起 CID 不是公民链基金会。 / The platform price adjustment initiated CID, not the CitizenChain Foundation.
        NotPlatformInstitution,
        /// CID 无法解析为合法机构码。 / CID cannot be parsed into a legal institution code.
        InvalidInstitution,
        /// 平台价格必须大于 0。 / The price of the platform must be greater than 0.
        InvalidPlatformPrice,
        /// 投票提案数据不存在或不属于本模块。 / The voting proposal data does not exist or does not belong to this module.
        ProposalActionNotFound,
        /// 投票尚未通过或提案作用域不匹配。 / The vote has not been passed or the scope of the proposal does not match.
        ProposalNotPassed,
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        /// 到期续费必须在 `on_initialize` 完成，使余额变化进入 NodeGuard 的 finalize 前状态。 / The due renewal must be completed on `on_initialize`, so that the balance change enters the pre-finalize state of NodeGuard.
        ///
        /// 此时 Timestamp inherent 尚未执行，故使用上一块已确认时间；正常出块时最多延后 / At this time, Timestamp inherent has not been executed, so the confirmed time of the previous block is used; the maximum delay when the block is released normally
        /// 一个区块，绝不提前扣款。每块仍受 `MaxSubscriptionRenewalsPerBlock` 硬上限约束。 / One block, never deduct money in advance. Each block is still subject to the hard limit of `MaxSubscriptionRenewalsPerBlock`.
        fn on_initialize(_n: BlockNumberFor<T>) -> Weight {
            let per = T::WeightInfo::process_one_due()
                .max(T::WeightInfo::renewal_success())
                .max(T::WeightInfo::renewal_creator());
            let base = T::WeightInfo::on_initialize_base();
            let max = T::BlockWeights::get().max_block;
            let budget =
                Weight::from_parts(max.ref_time() / 32, max.proof_size() / 32).saturating_sub(base);
            let time = budget.ref_time() / per.ref_time().max(1);
            let proof = if per.proof_size() == 0 {
                u64::MAX
            } else {
                budget.proof_size() / per.proof_size()
            };
            let cap = u64::from(T::MaxSubscriptionRenewalsPerBlock::get())
                .min(time)
                .min(proof) as u32;
            if cap == 0 {
                return base;
            }
            let processed = Self::process_due_subscriptions(Self::now_ms(), cap);
            base.saturating_add(per.saturating_mul(u64::from(processed)))
        }

        #[cfg(feature = "try-runtime")]
        fn try_state(_n: BlockNumberFor<T>) -> Result<(), sp_runtime::TryRuntimeError> {
            // 运行期不变量（非迁移专属）：订阅状态与到期调度双向索引必须一致。 / Runtime invariants (non-migration exclusive): The subscription status must be consistent with the two-way index of the expiration scheduling.
            for (key, state) in Subscriptions::<T>::iter() {
                match state.subscription_status {
                    // 留在调度里的两态：IssuerPaused 的重试 due 不等于 paid_until， / Two states left in the dispatch: IssuerPaused's retry due is not equal to paid_until,
                    // 故只校验「有调度项且双向一致」，不再绑定 paid_until。 / Therefore, only check "there is a dispatch item and two-way consistency", and no longer bind paid_until.
                    SubscriptionStatus::Active | SubscriptionStatus::IssuerPaused => {
                        ensure!(
                            matches!(
                                RenewalIndex::<T>::get(&key),
                                Some(due) if RenewalSchedule::<T>::contains_key(due.to_be_bytes(), &key)
                            ),
                            "square try_state: scheduled subscription missing renewal entry"
                        );
                    }
                    SubscriptionStatus::Cancelled
                    | SubscriptionStatus::Terminated
                    | SubscriptionStatus::Suspended => {
                        ensure!(
                            !RenewalIndex::<T>::contains_key(&key),
                            "square try_state: inactive subscription remains scheduled"
                        );
                    }
                }
            }
            for (due_key, key, ()) in RenewalSchedule::<T>::iter() {
                ensure!(
                    RenewalIndex::<T>::get(&key) == Some(u64::from_be_bytes(due_key)),
                    "square try_state: renewal reverse index mismatch"
                );
            }
            Ok(())
        }
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 发布广场动态链上索引。 / Release the dynamic chain index of the square.
        ///
        /// `signer_account_id` 由 signed origin 派生；`cid_number` 是唯一用户归属。 / `signer_account_id` is derived from signed origin; `cid_number` belongs to the only user.
        /// 客户端只提交内容类型、内容哈希和存储回执；分类与存储有效期由 runtime 在 / The client only submits the content type, content hash and storage receipt; the classification and storage validity period are by runtime in
        /// 交易执行区块分别从竞选身份和平台会员状态派生，禁止客户端自报。 / The transaction execution block is derived from the campaign status and the platform membership status respectively, and the client is prohibited from self-reporting.
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::publish_post())]
        pub fn publish_post(
            origin: OriginFor<T>,
            post_id: Vec<u8>,
            post_type: SquarePostType,
            content_hash: [u8; 32],
            storage_receipt_id: Vec<u8>,
        ) -> DispatchResult {
            let signer_account_id = ensure_signed(origin)?;
            ensure!(!post_id.is_empty(), Error::<T>::EmptyPostId);
            ensure!(
                content_hash.iter().any(|byte| *byte != 0),
                Error::<T>::EmptyContentHash
            );
            ensure!(
                !storage_receipt_id.is_empty(),
                Error::<T>::EmptyStorageReceiptId
            );
            let post_id = PostIdOf::<T>::try_from(post_id).map_err(|_| Error::<T>::FieldTooLong)?;
            let storage_receipt_id = StorageReceiptIdOf::<T>::try_from(storage_receipt_id)
                .map_err(|_| Error::<T>::FieldTooLong)?;
            ensure!(
                !SquarePosts::<T>::contains_key(&post_id),
                Error::<T>::DuplicatePostId
            );

            let cid_number = Self::active_cid_number_for_account(&signer_account_id)?;
            let post_category = if T::Identity::is_campaign_eligible(
                cid_number.as_slice(),
                &signer_account_id,
            ) {
                SquarePostCategory::Campaign
            } else {
                SquarePostCategory::Normal
            };
            let now = Self::now_ms();
            let storage_until = Subscriptions::<T>::get((cid_number.clone(), IssuerKey::Platform))
                .filter(|state| {
                    matches!(state.plan, SubscriptionPlan::Platform { .. })
                        && matches!(
                            state.subscription_status,
                            SubscriptionStatus::Active | SubscriptionStatus::Cancelled
                        )
                        && now < state.paid_until
                })
                .map(|state| state.paid_until)
                .ok_or(Error::<T>::PlatformMembershipRequired)?;

            let created_block = frame_system::Pallet::<T>::block_number();
            let square_post = Square {
                post_id: post_id.clone(),
                cid_number: cid_number.clone(),
                signer_account_id: signer_account_id.clone(),
                post_type,
                post_category,
                content_hash,
                storage_receipt_id: storage_receipt_id.clone(),
                storage_until,
                created_block,
            };

            SquarePosts::<T>::insert(&post_id, square_post);
            PublishedPostCountByCid::<T>::mutate(&cid_number, |count| {
                *count = count.saturating_add(1);
            });

            Self::deposit_event(Event::SquarePostPublished {
                post_id,
                cid_number,
                signer_account_id,
                post_type,
                post_category,
                content_hash,
                storage_receipt_id,
                storage_until,
                created_block,
            });
            Ok(())
        }

        /// 订阅平台会员或创作者会员。客户端必须按签名账户的 Hot/Cold 模式 / Subscribe to platform members or creator members. The client must follow the Hot/Cold mode of the signature account.
        /// 提交标准 extrinsic；首扣即时完成。 / Submit the standard extrinsic; the first deduction is completed immediately.
        #[pallet::call_index(1)]
        #[pallet::weight(T::WeightInfo::subscribe())]
        pub fn subscribe(
            origin: OriginFor<T>,
            issuer: IssuerKeyOf<T>,
            plan: SubscriptionPlan,
            expected_price_fen: u128,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_subscribe(who, issuer, plan, expected_price_fen)
        }

        /// 取消订阅（写 Cancelled 保留记录，停止续扣）。 / Unsubscribe (write Cancelled to keep the record and stop the renewal).
        #[pallet::call_index(2)]
        #[pallet::weight(T::WeightInfo::cancel())]
        pub fn cancel(origin: OriginFor<T>, issuer: IssuerKeyOf<T>) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_cancel(who, issuer)
        }

        /// 创作者覆盖式更新自己的链上付款套餐与档位名称。 / Creators overwrite and update their own on-chain payment packages and file names.
        #[pallet::call_index(3)]
        #[pallet::weight(T::WeightInfo::set_creator_plans(tiers.len() as u32))]
        pub fn set_creator_plans(
            origin: OriginFor<T>,
            tiers: Vec<CreatorTierInput>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_set_creator_plans(who, tiers)
        }

        /// 立即生效并按剩余权益折算：升档补扣差额、降档把信用折成额外时长。 / It will take effect immediately and be converted according to the remaining equity: upgrade to deduct the difference, downgrade to reduce the credit into an additional time.
        #[pallet::call_index(4)]
        #[pallet::weight(T::WeightInfo::change_subscription_plan())]
        pub fn change_subscription_plan(
            origin: OriginFor<T>,
            issuer: IssuerKeyOf<T>,
            new_plan: SubscriptionPlan,
            expected_price_fen: u128,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_change_subscription_plan(who, issuer, new_plan, expected_price_fen)
        }

        /// 发起平台价格调整内部投票。 / Launch an internal vote for platform price adjustment.
        /// 投票资格、岗位有效选民快照、机构阈值、计票和终态推进全部由统一投票引擎处理。 / Voting qualifications, post valid voter snapshots, institutional thresholds, vote counting and final promotion are all handled by the unified voting engine.
        #[pallet::call_index(5)]
        #[pallet::weight(T::WeightInfo::propose_set_platform_price())]
        pub fn propose_set_platform_price(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            proposer_role_code: engingcore::types::RoleCode,
            membership_level: MembershipLevel,
            new_price_fen: u128,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            crate::proposal::propose_price_change::<T>(
                who,
                actor_cid_number,
                proposer_role_code,
                membership_level,
                new_price_fen,
            )
        }

        /// 修改现有创作者档位名称；不触碰任何付款或订阅状态。 / Modify the file name of the existing creator; do not touch any payment or subscription status.
        #[pallet::call_index(6)]
        #[pallet::weight(T::WeightInfo::update_creator_tier_name())]
        pub fn update_creator_tier_name(
            origin: OriginFor<T>,
            tier_id: TierId,
            tier_name: TierName,
        ) -> DispatchResult {
            let signer_account_id = ensure_signed(origin)?;
            Self::do_update_creator_tier_name(signer_account_id, tier_id, tier_name)
        }
    }

    impl<T: Config> Pallet<T> {
        pub(crate) fn active_cid_number_for_account(
            account_id: &T::AccountId,
        ) -> Result<CidNumberOf<T>, Error<T>> {
            let cid_number = T::Identity::active_cid_number(account_id)
                .ok_or(Error::<T>::CitizenIdentityUnavailable)?;
            CidNumberOf::<T>::try_from(cid_number).map_err(|_| Error::<T>::FieldTooLong)
        }

        pub(crate) fn current_account_id_for_cid(
            cid_number: &CidNumberOf<T>,
        ) -> Result<T::AccountId, Error<T>> {
            T::Identity::current_account_id(cid_number.as_slice())
                .ok_or(Error::<T>::CitizenIdentityUnavailable)
        }
    }
}

pub use proposal::InternalVoteExecutor;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
