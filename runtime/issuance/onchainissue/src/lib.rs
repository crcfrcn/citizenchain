//! 组织非公民币代币的元数据和提案框架及尚未开放的业务入口。 / Organize the metadata and proposal framework of non-citizen coin tokens and unopened business entrances.

#![cfg_attr(not(feature = "std"), no_std)]
// FRAME 宏从既定资产发行 extrinsic 生成多参数分发函数；参数顺序属于链上编码契约。 / FRAME macro generates a multi-parameter distribution function from the established asset issuance extrinsic; the parameter order belongs to the on-chain coding contract.
#![allow(clippy::too_many_arguments)]

pub mod blacklist;
pub mod execution;
pub mod monitor;
pub mod proposal;
#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
pub mod types;
pub mod validation;
pub mod weights;

pub use pallet::*;

/// 模块标识前缀,用于在投票引擎 ProposalData 中识别 onchainissue 提案。 / The module identification prefix is used to identify onchainissue proposals in the voting engine ProposalData.
///
/// 与 链上资产发行 第十节固定,跨端识别用户代币业务提案的稳定业务标签。 / Section 10 of on-chain asset issuance is fixed, and the stable business label of cross-terminal identification of user token business proposals.
pub const MODULE_TAG: &[u8] = b"onc-iss";

#[frame_support::pallet]
pub mod pallet {
    use crate::{types::OnchainAssetMeta, weights::WeightInfo};
    use entitybase::{
        BusinessActionId, InstitutionMultisigQuery, InstitutionRoleAuthorizationQuery,
        RolePermissionOperation, RoleSubject,
    };
    use frame_support::{pallet_prelude::*, traits::Currency};
    use frame_system::ensure_signed;
    use frame_system::pallet_prelude::{BlockNumberFor, OriginFor};
    use sp_std::vec::Vec;

    pub type BalanceOf<T> =
        <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

    /// pallet_assets 内核 AssetId(u32)。 / pallet_assets kernel AssetId(u32).
    ///
    /// onchainissue 对外使用 `asset_id`，它只表示资产编号。 / Onchainissue uses `asset_id` externally, which only indicates the asset number.
    pub type OnchainAssetId = u32;

    #[pallet::config]
    pub trait Config: frame_system::Config + engingcore::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        /// GMB 余额类型绑定；未实现业务不得在本 pallet 内另建付款规则。 / GMB balance type binding; unrealized business shall not build additional payment rules in this pallet.
        type Currency: Currency<Self::AccountId>;

        /// pallet_assets 内核类型绑定。runtime 接线时把 `pallet_assets::Pallet<Runtime>` 接到此处。 / Pallet_assets kernel type binding. When runningtime wiring, connect `pallet_assets::Pallet<Runtime>` here.
        type Assets: frame_support::traits::tokens::fungibles::Create<
                Self::AccountId,
                AssetId = OnchainAssetId,
                Balance = BalanceOf<Self>,
            > + frame_support::traits::tokens::fungibles::Mutate<Self::AccountId>;

        /// 机构账户归属唯一查询；仅用于校验显式 `actor_cid_number + execution_account_id`。 / The unique query of institutional account attribution; it is only used to verify the explicit `actor_cid_number + execution_account_id`.
        type InstitutionQuery: entitybase::InstitutionMultisigQuery<Self::AccountId>;

        /// 机构业务权限唯一查询；同时校验 CID、岗位码、有效任职账户和动作权限。 / Unique query of the business authority of the institution; at the same time, check CID, job code, valid service account and action authority.
        type InstitutionRoleAuthorization: InstitutionRoleAuthorizationQuery<Self::AccountId>;

        /// 资产元数据字符串字段最大长度(name / symbol / description)。 / The maximum length of the asset metadata string field (name / symbol / description).
        #[pallet::constant]
        type MaxAssetNameLen: Get<u32>;
        #[pallet::constant]
        type MaxAssetSymbolLen: Get<u32>;
        #[pallet::constant]
        type MaxAssetDescriptionLen: Get<u32>;

        /// 黑名单单词最大长度与黑名单总条目上限。 / The maximum length of blacklist words and the upper limit of total blacklist entries.
        #[pallet::constant]
        type MaxBlacklistWordLen: Get<u32>;
        #[pallet::constant]
        type MaxBlacklistEntries: Get<u32>;

        /// 监管动作 reason_hash 字节长度(固定 32B = sha256)。 / Regulatory action reason_hash byte length (fixed 32B = sha256).
        #[pallet::constant]
        type ReasonHashLen: Get<u32>;

        /// `ForceCloseSchedule` 单块到期处理上限(防 on_finalize 单块过载)。 / `ForceCloseSchedule` single-block expiration processing upper limit (prevent on_finalize single-block overload).
        #[pallet::constant]
        type MaxScheduledPerBlock: Get<u32>;

        type WeightInfo: WeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    /// asset_id → 资产元数据。 / asset_id → Asset metadata.
    ///
    /// 用户代币的唯一权威 storage，记录 actor CID、执行账户、class、decimals 和 state。 / The only authoritative storage of user tokens records actor CID, execution account, class, decimals and state.
    #[pallet::storage]
    #[pallet::getter(fn asset_meta)]
    pub type AssetMetas<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        OnchainAssetId,
        OnchainAssetMeta<T::AccountId>,
        OptionQuery,
    >;

    /// 下一个待分配的 AssetId(u32 自增,从 1 开始)。 / The next AssetId to be assigned (u32 self-increment, starting from 1).
    ///
    /// 不复用 pallet_assets 自身的 id 池,onchainissue 自管单调递增, / Do not reuse the id pool of pallet_assets itself, onchainissue self-management monotonous increment,
    /// 简化迁移与审计。close 后的 asset_id 永久标记为 Closed,不复用。 / Simplify migration and auditing. The asset_id after close is permanently marked as Closed and will not be reused.
    #[pallet::storage]
    #[pallet::getter(fn next_asset_id)]
    pub type NextAssetId<T: Config> = StorageValue<_, OnchainAssetId, ValueQuery>;

    /// 字符串黑名单:`name / symbol / description` 写入前过滤。 / String blacklist: `name / symbol / description` filter before writing.
    ///
    /// GenesisConfig 注入默认词表(法币/锚定/权威/数字货币 4 类), / GenesisConfig injects the default word list (fiat currency/anchoring/authority/digital currency 4 categories),
    /// 后续添词/删词走 Upgrade 投票,不可 sudo。 / Follow-up add words/delete words to Upgrade vote, can't be sudo.
    #[pallet::storage]
    #[pallet::getter(fn blacklist)]
    pub type Blacklist<T: Config> = StorageValue<
        _,
        BoundedVec<BoundedVec<u8, T::MaxBlacklistWordLen>, T::MaxBlacklistEntries>,
        ValueQuery,
    >;

    /// 强制销毁倒计时调度队列:expire_block → 该块到期的 asset_id 列表。 / Forced destruction countdown scheduling queue: expire_block → The list of expired asset_id of the block.
    ///
    /// NRC `monitor_force_close` 入此队列,30 天后由 `on_finalize` / NRC `monitor_force_close` enters this queue, and after 30 days, by `on_finalize`
    /// 通过 `ForceCloseSchedule::take(n)` O(1) 取出处理,**避免全表扫描 Assets**。 / Take out and process through `ForceCloseSchedule::take(n)` O(1), **avoid full-table scanning Assets**.
    #[pallet::storage]
    #[pallet::getter(fn force_close_schedule)]
    pub type ForceCloseSchedule<T: Config> = StorageMap<
        _,
        Twox64Concat,
        BlockNumberFor<T>,
        BoundedVec<OnchainAssetId, T::MaxScheduledPerBlock>,
        ValueQuery,
    >;

    #[pallet::genesis_config]
    pub struct GenesisConfig<T: Config> {
        /// 黑名单初始词表(法币 / 锚定 / 权威 / 数字货币 4 类)。 / Blacklist initial word list (fiat currency / anchoring / authority / digital currency 4 categories).
        pub initial_blacklist: Vec<Vec<u8>>,
        #[doc(hidden)]
        pub _phantom: PhantomData<T>,
    }

    impl<T: Config> Default for GenesisConfig<T> {
        fn default() -> Self {
            Self {
                initial_blacklist: crate::blacklist::default_blacklist_words(),
                _phantom: PhantomData,
            }
        }
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            // 黑名单初始化,超长词或超过条目上限 silently 跳过(应在编译期保证 fixture 正确)。 / Blacklist initialization, over-long words or exceeding the upper limit of the entry silently skip (the fixture should be correct during the compilation period).
            let mut bounded: BoundedVec<
                BoundedVec<u8, T::MaxBlacklistWordLen>,
                T::MaxBlacklistEntries,
            > = BoundedVec::new();
            for word in &self.initial_blacklist {
                let bw: BoundedVec<u8, T::MaxBlacklistWordLen> = match word.clone().try_into() {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if bounded.try_push(bw).is_err() {
                    break;
                }
            }
            Blacklist::<T>::put(bounded);
            NextAssetId::<T>::put(1u32);
        }
    }

    #[pallet::event]
    // deposit_event 由 FRAME 宏生成;事件枚举已定稿但尚无 emit 调用点, / deposit_event is generated by FRAME macro; the event enumeration has been finalized but there is no emit call point,
    // 待对应链上资产业务实装时消费。 / To be consumed when the corresponding on-chain asset business is installed.
    #[allow(dead_code)]
    #[pallet::generate_deposit(pub(crate) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 用户代币创建成功。 / The user token has been created successfully.
        AssetIssued {
            asset_id: OnchainAssetId,
            actor_cid_number: engingcore::types::CidNumber,
            execution_account_id: T::AccountId,
        },
        /// 用户代币增发。 / User tokens are issued more.
        Minted {
            asset_id: OnchainAssetId,
            to_account_id: T::AccountId,
            amount: BalanceOf<T>,
        },
        /// 用户代币销毁。 / User tokens are destroyed.
        Burned {
            asset_id: OnchainAssetId,
            account_id: T::AccountId,
            amount: BalanceOf<T>,
        },
        /// 用户代币转账。 / User token transfer.
        Transferred {
            asset_id: OnchainAssetId,
            from_account_id: T::AccountId,
            to_account_id: T::AccountId,
            amount: BalanceOf<T>,
        },
        /// 用户代币关闭(发行方主动)。 / User tokens are closed (issuer takes the initiative).
        AssetClosed { asset_id: OnchainAssetId },
        /// NRC 监管:冻结特定持仓。 / NRC supervision: freeze specific positions.
        MonitorFrozen {
            asset_id: OnchainAssetId,
            account_id: T::AccountId,
            reason_hash: [u8; 32],
        },
        /// NRC 监管:解冻。 / NRC supervision: thawing.
        MonitorUnfrozen {
            asset_id: OnchainAssetId,
            account_id: T::AccountId,
            reason_hash: [u8; 32],
        },
        /// NRC 监管:强制 burn(扣押)。 / NRC supervision: compulsory burn (detention).
        MonitorConfiscated {
            asset_id: OnchainAssetId,
            account_id: T::AccountId,
            amount: BalanceOf<T>,
            reason_hash: [u8; 32],
        },
        /// NRC 监管:强制划转。 / NRC supervision: compulsory transfer.
        MonitorForceTransferred {
            asset_id: OnchainAssetId,
            from_account_id: T::AccountId,
            to_account_id: T::AccountId,
            amount: BalanceOf<T>,
            reason_hash: [u8; 32],
        },
        /// NRC 监管:整币封禁(已入 ForceCloseSchedule,30 天后销毁)。 / NRC Supervision: Whole Coin Ban (Entered ForceCloseSchedule, Destroyed After 30 Days).
        MonitorForceCloseScheduled {
            asset_id: OnchainAssetId,
            expire_block: BlockNumberFor<T>,
            reason_hash: [u8; 32],
        },
        /// NRC 监管:整币封禁到期,持仓销毁完成。 / NRC Supervision: The whole currency ban expires, and the destruction of the position is completed.
        MonitorForceCloseExecuted { asset_id: OnchainAssetId },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 发行机构 CID 或资产执行账户不允许。 / Issuing institution CID or asset execution account is not allowed.
        InvalidInstitutionContext,
        /// decimals 越界(必须 0..=18)。 / Decimals cross the boundary (must 0.. =18).
        DecimalsOutOfRange,
        /// 字段命中字符串黑名单(法币 / 锚定 / 权威 / 数字货币词)。 / Field hit string blacklist (fiat currency / anchor / authority / digital currency words).
        BlacklistedWord,
        /// 资产不存在。 / Assets do not exist.
        AssetNotFound,
        /// 资产已关闭/封禁,不可操作。 / The asset has been closed/blocked and cannot be operated.
        AssetClosed,
        /// 提案体解码失败。 / The decoding of the proposed body failed.
        InvalidProposalData,
        /// AssetId 溢出(u32 自增达到上限)。 / AssetId overflow (u32 self-increment reaches the upper limit).
        AssetIdOverflow,
        /// pallet_assets 内核错误。 / pallet_assets kernel error.
        AssetsInternal,
        /// 字符串字段超长。 / The string field is overlong.
        FieldTooLong,
        /// 黑名单条目数已达上限。 / The number of blacklist entries has reached the upper limit.
        BlacklistFull,
        /// 资产 class 暂不支持(第一期仅 Plain)。 / Asset class is not supported for the time being (the first phase is only Plain).
        UnsupportedAssetClass,
        /// propose origin 校验未通过(业务 ACTION:proposer_account_id 不在 actor CID 的 admins; / Propose origin check failed (business ACTION:proposer_account_id is not in actor CID's admins;
        /// 监管 ACTION:proposer_account_id 不在 NRC admins)。 / Supervision ACTION:proposer_account_id is not in NRC admins).
        ProposeOriginNotAllowed,
        /// metadata 不可修改（链上资产发行铁律）。 / Metadata cannot be modified (the iron rule of on-chain asset issuance).
        MetadataImmutable,
        /// 单块强制销毁队列已满。 / The single block forced destruction queue is full.
        ScheduleFull,
        /// 业务尚未实装(链上资产发行)。执行入口一律拒绝, / The business has not been installed yet (on-chain asset issuance). All execution entrances are rejected,
        /// 禁止形成"投票通过但无任何链上副作用"的假成功。 / It is forbidden to form a false success of "voting passed but without any side effects on the chain".
        NotImplemented,
    }

    /// 业务 pallet 暴露 10 个 propose_X extrinsic(call_index 0..=4 业务 / 10..=14 监管)。 / Business pallet exposes 10 propose_X extrinsic(call_index 0.. =4 Business / 10.. =14 Supervision).
    ///
    /// 不暴露 execute/cancel wrapper(走 VotingEngine::retry_passed_proposal 9.4 / cancel_passed_proposal 9.5)。 / Do not expose execute/cancel wrapper (Go to VotingEngine::retry_passed_proposal 9.4 / cancel_passed_proposal 9.5).
    /// 框架阶段先统一执行 CID 管理员授权；创建资产还强制校验 execution_account_id 属于同一 CID。 / In the framework stage, the CID administrator authorization is first executed uniformly; the creation of assets is also mandatory to verify that execution_account_id belongs to the same CID.
    /// 资产业务执行、协议费用与投票创建仍由后续发行业务实现，但不得绕过本授权入口。 / Asset business execution, agreement fees and voting creation are still realized by subsequent issuance business, but this authorization entrance shall not be bypassed.
    ///
    /// call_index 5..=9 / 15+ 留洞不复用(永久 ABI)。 / call_index 5.. =9 / 15+ Leave a hole and do not reuse (permanent ABI).
    #[pallet::call]
    impl<T: Config> Pallet<T> {
        // ---------- 业务 propose_X(InternalVote)---------- / ---------- Business propose_X(InternalVote)----------

        /// 创建用户代币提案占位；runtime 在完整业务与费用执行落地前统一拒绝本调用。 / Create a user token proposal to occupy the place; runtime rejects this call before the complete business and cost execution land.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::issue())]
        pub fn propose_issue(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            execution_account_id: T::AccountId,
            class: crate::types::AssetClass,
            name: BoundedVec<u8, T::MaxAssetNameLen>,
            symbol: BoundedVec<u8, T::MaxAssetSymbolLen>,
            description: BoundedVec<u8, T::MaxAssetDescriptionLen>,
            decimals: u8,
            initial_supply: BalanceOf<T>,
        ) -> DispatchResult {
            let account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_ONCHAIN_ASSET_ISSUE,
                false,
            )?;
            ensure!(
                T::InstitutionQuery::lookup_cid(&execution_account_id).as_deref()
                    == Some(actor_cid_number.as_slice()),
                Error::<T>::InvalidInstitutionContext
            );
            // 业务逻辑参数防 unused 警告(框架阶段) / Business logic parameter anti-used warning (framework stage)
            let _ = (
                actor_cid_number,
                execution_account_id,
                class,
                name,
                symbol,
                description,
                decimals,
                initial_supply,
            );
            // 当前仅建立授权入口；资产发行与投票执行由发行业务统一实现。 / At present, only authorized entrances are established; asset issuance and voting execution are unified by the issuance business.
            //   1. validation::ensure_institution_context / ensure_decimals_in_range / ensure_class_supported
            //   2. 按业务动作校验 proposer_account_id 对目标 RoleSubject 的 Propose 权限 / 2. Check the Propose permission of proposer_account_id to the target RoleSubject by business action
            //   3. 字段过黑名单 / 3. The field is blacklisted
            //   4. 构造绑定业务对象与岗位选民主体的 VotePlan，再调用指定的内部投票引擎 / 4. Construct a VotePlan that binds the business object and the main body of the position voter, and then call the specified internal voting engine.
            Ok(())
        }

        /// 增发提案。 / Issuing additional proposals.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::mint())]
        pub fn propose_mint(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            to_account_id: T::AccountId,
            amount: BalanceOf<T>,
        ) -> DispatchResult {
            let account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_ONCHAIN_ASSET_MINT,
                false,
            )?;
            let _ = (actor_cid_number, asset_id, to_account_id, amount);
            // 当前仅建立授权入口；增发提案与投票执行由发行业务统一实现。 / At present, only the authorized entrance has been established; the implementation of additional proposals and voting is unified by the issuance business.
            Ok(())
        }

        /// 销毁提案。 / Destroy the proposal.
        #[pallet::call_index(2)]
        #[pallet::weight(<T as Config>::WeightInfo::burn())]
        pub fn propose_burn(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            from_account_id: T::AccountId,
            amount: BalanceOf<T>,
        ) -> DispatchResult {
            let account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_ONCHAIN_ASSET_BURN,
                false,
            )?;
            let _ = (actor_cid_number, asset_id, from_account_id, amount);
            // 当前仅建立授权入口；销毁提案与投票执行由发行业务统一实现。 / At present, only the authorized entrance has been established; the destruction of the proposal and the execution of voting are unified by the issuance business.
            Ok(())
        }

        /// 关闭代币提案(发行方主动)。 / Close the token proposal (the issuer takes the initiative).
        #[pallet::call_index(3)]
        #[pallet::weight(<T as Config>::WeightInfo::close())]
        pub fn propose_close(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
        ) -> DispatchResult {
            let account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_ONCHAIN_ASSET_CLOSE,
                false,
            )?;
            let _ = (actor_cid_number, asset_id);
            // 当前仅建立授权入口；关闭提案与投票执行由发行业务统一实现。 / At present, only the authorized entrance is established; the closure of proposals and voting execution are unified by the issuance business.
            Ok(())
        }

        /// 转账提案。 / Transfer proposal.
        #[pallet::call_index(4)]
        #[pallet::weight(<T as Config>::WeightInfo::transfer())]
        pub fn propose_transfer(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            from_account_id: T::AccountId,
            to_account_id: T::AccountId,
            amount: BalanceOf<T>,
        ) -> DispatchResult {
            let account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_ONCHAIN_ASSET_TRANSFER,
                false,
            )?;
            let _ = (
                actor_cid_number,
                asset_id,
                from_account_id,
                to_account_id,
                amount,
            );
            // 当前仅建立授权入口；转账提案与投票执行由发行业务统一实现。 / At present, only the authorized entrance has been established; the transfer proposal and voting execution are unified by the issuance business.
            Ok(())
        }

        // ---------- 监管 propose_monitor_X(JointVote)---------- / ---------- Supervision propose_monitor_X(JointVote)------------

        /// NRC 监管:冻结持仓提案。 / NRC Supervision: Freeze the position proposal.
        #[pallet::call_index(10)]
        #[pallet::weight(<T as Config>::WeightInfo::monitor_freeze())]
        pub fn propose_monitor_freeze(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            account_id: T::AccountId,
            reason_hash: [u8; 32],
        ) -> DispatchResult {
            let proposer_account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &proposer_account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_MONITOR_FREEZE,
                true,
            )?;
            let _ = (actor_cid_number, asset_id, account_id, reason_hash);
            // 当前仅建立 NRC 授权入口；冻结提案与联合投票执行由监控业务统一实现。 / At present, only NRC authorized entrances are established; frozen proposals and joint voting implementation are unified by monitoring business.
            //   校验 proposer_account_id 对 NRC 委员 RoleSubject 的监管冻结 Propose 权限 / Check the proposer_account_id to freeze the Propose authority of the NRC commissioner RoleSubject
            //   构造含 NRC 委员投票主体的固定 VotePlan，再调用指定的联合投票引擎 / Construct a fixed VotePlan containing the voting subjects of NRC members, and then call the designated joint voting engine.
            Ok(())
        }

        /// NRC 监管:解冻持仓提案。 / NRC Supervision: Unfreeze the position proposal.
        #[pallet::call_index(11)]
        #[pallet::weight(<T as Config>::WeightInfo::monitor_unfreeze())]
        pub fn propose_monitor_unfreeze(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            account_id: T::AccountId,
            reason_hash: [u8; 32],
        ) -> DispatchResult {
            let proposer_account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &proposer_account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_MONITOR_UNFREEZE,
                true,
            )?;
            let _ = (actor_cid_number, asset_id, account_id, reason_hash);
            // 当前仅建立 NRC 授权入口；解冻提案与联合投票执行由监控业务统一实现。 / At present, only the NRC authorized entrance has been established; the unfreezing proposal and joint voting execution are unified by the monitoring business.
            Ok(())
        }

        /// NRC 监管:强制 burn(扣押)提案。 / NRC supervision: compulsory burn (setention) proposal.
        #[pallet::call_index(12)]
        #[pallet::weight(<T as Config>::WeightInfo::monitor_confiscate())]
        pub fn propose_monitor_confiscate(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            account_id: T::AccountId,
            amount: BalanceOf<T>,
            reason_hash: [u8; 32],
        ) -> DispatchResult {
            let proposer_account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &proposer_account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_MONITOR_CONFISCATE,
                true,
            )?;
            let _ = (actor_cid_number, asset_id, account_id, amount, reason_hash);
            // 当前仅建立 NRC 授权入口；扣押提案与联合投票执行由监控业务统一实现。 / At present, only the NRC authorized entrance has been established; the seizure proposal and joint voting execution are unified by the monitoring business.
            Ok(())
        }

        /// NRC 监管:强制划转(追赃)提案。 / NRC Supervision: Compulsory Transfer (Stolory) Proposal.
        #[pallet::call_index(13)]
        #[pallet::weight(<T as Config>::WeightInfo::monitor_force_transfer())]
        pub fn propose_monitor_force_transfer(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            from_account_id: T::AccountId,
            to_account_id: T::AccountId,
            amount: BalanceOf<T>,
            reason_hash: [u8; 32],
        ) -> DispatchResult {
            let proposer_account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &proposer_account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_MONITOR_FORCE_TRANSFER,
                true,
            )?;
            let _ = (
                actor_cid_number,
                asset_id,
                from_account_id,
                to_account_id,
                amount,
                reason_hash,
            );
            // 当前仅建立 NRC 授权入口；追赃提案与联合投票执行由监控业务统一实现。 / At present, only the NRC authorized entrance has been established; the recovery proposal and joint voting implementation are unified by the monitoring business.
            Ok(())
        }

        /// NRC 监管:整币封禁(30 天后销毁)提案。 / NRC supervision: whole currency ban (destruction after 30 days) proposal.
        #[pallet::call_index(14)]
        #[pallet::weight(<T as Config>::WeightInfo::monitor_force_close())]
        pub fn propose_monitor_force_close(
            origin: OriginFor<T>,
            actor_cid_number: engingcore::types::CidNumber,
            actor_role_code: engingcore::types::RoleCode,
            asset_id: OnchainAssetId,
            reason_hash: [u8; 32],
        ) -> DispatchResult {
            let proposer_account_id = ensure_signed(origin)?;
            Self::ensure_actor_role(
                &proposer_account_id,
                &actor_cid_number,
                actor_role_code.as_slice(),
                entitybase::business_action::ACTION_MONITOR_FORCE_CLOSE,
                true,
            )?;
            let _ = (actor_cid_number, asset_id, reason_hash);
            // 当前仅建立 NRC 授权入口；整币封禁提案与联合投票执行由监控业务统一实现。 / At present, only the NRC authorization portal has been established; the whole currency blocking proposal and the implementation of joint voting are unified by the monitoring business.
            Ok(())
        }
    }

    impl<T: Config> Pallet<T> {
        /// 所有机构调用共用授权入口：CID、岗位码和签名账户必须同时匹配动作权限。 / All institutions call the shared authorization entrance: CID, job code and signature account must match the action permission at the same time.
        fn ensure_actor_role(
            account_id: &T::AccountId,
            actor_cid_number: &engingcore::types::CidNumber,
            actor_role_code: &[u8],
            action_code: u32,
            nrc_only: bool,
        ) -> DispatchResult {
            let actor_text = core::str::from_utf8(actor_cid_number.as_slice())
                .map_err(|_| Error::<T>::InvalidInstitutionContext)?;
            let institution_code =
                engingcore::types::institution_code_from_cid_number(actor_text)
                    .ok_or(Error::<T>::InvalidInstitutionContext)?;
            ensure!(
                !nrc_only || institution_code == engingcore::types::NRC,
                Error::<T>::InvalidInstitutionContext
            );
            ensure!(
                T::InstitutionRoleAuthorization::is_authorized(
                    account_id,
                    &RoleSubject {
                        cid_number: actor_cid_number.to_vec(),
                        role_code: actor_role_code.to_vec(),
                    },
                    &BusinessActionId {
                        module_tag: crate::MODULE_TAG.to_vec(),
                        action_code,
                    },
                    RolePermissionOperation::Propose,
                ),
                Error::<T>::ProposeOriginNotAllowed
            );
            Ok(())
        }
    }
}
