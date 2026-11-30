//! 绑定矿工奖励账户，按PoW出块及固定制度发放全节点奖励。 / Bind the miner reward account, and issue full node rewards according to the PoW block and fixed system.

#![cfg_attr(not(feature = "std"), no_std)]
//! 全节点发行：全节点PoW铸块奖励发行制度说明（不可治理） / Full-node distribution: Description of full-node PoW block reward issuance system (ungoverable)
//! ============================================================================
//! 一、制度定位 / I. Institutional positioning
//! ---------------------------------------------------------------------------
//! 1. 本模块 `fullnodeissue` 是【系统级、制度性】的货币发行模块； / 1. This module `fullnodeissue` is a [system-level, institutional] currency issuance module;
//! 2. 用于在 Substrate PoW 共识下，对成功铸造新区块的【全节点】发放铸块奖励； / 2. It is used to issue block rewards to the [full node] of successful casting new blocks under the Substrate PoW consensus;
//! 3. 本模块不属于治理参数范畴，不接受链上治理修改； / 3. This module does not belong to the category of governance parameters and does not accept on-chain governance modification;
//! 4. 本模块只保留发奖资格、奖励账户绑定与节点守卫审计所需的最小 Runtime Storage；发行金额与高度规则完全由编译期常量决定。 / 4. This module only retains the minimum Runtime Storage required for award qualification, reward account binding and node guard audit; the issuance amount and height rules are completely determined by the compilation period constant.
//!
//! 二、发行规则（写死于 primitives::pow_const） / II. Distribution rules (written to die in primitives::pow_const)
//! ---------------------------------------------------------------------------
//! 1. 单块奖励金额：每成功铸造 1 个新区块，系统铸造并发放：9999.00 元数字公民币（即 999,900 分）； / 1. Single reward amount: for each successful minting of 1 new block, the system mints and issues: 9999.00 yuan of digital citizen coins (i.e. 999,900 points);
//! 2. 奖励区块高度区间（含首尾）：起始区块高度：1 ，结束区块高度：9,999,999； / 2. Reward block height range (including beginning and end): starting block height: 1, ending block height: 9,999,999;
//! 3. 发行终止规则（永久）：当区块高度 > 9,999,999 时：系统永久停止全节点 PoW 铸块奖励发行，后续新区块不再产生任何全节点铸块奖励； / 3. Issuance termination rules (permanent): When the block height > 9,999,999: the system permanently stops the full-node PoW block reward issuance, and the subsequent new block will no longer generate any full-node block reward;
//! 4. 发行总量（仅用于审计）：总发行区块数：9,999,999 个，全节点铸块奖励总发行量：999,900 × 9,999,999 = 99,989,990,001.00 元。 / 4. Total issuance (for audit only): total number of issuance blocks: 9,999,999, total issuance of full-node casting block reward: 999,900 × 9,999,999 = 99,989,990,001.00 yuan.
//!
//! 三、技术实现原则 / III. Principle of technical realization
//! ---------------------------------------------------------------------------
//! 1. 本模块不参与PoW共识过程，仅消费共识结果，PoW共识由Substrate框架原生实现，通过PreRuntime Digest + FindAuthor获取区块作者； / 1. This module does not participate in the PoW consensus process, but only consumes the consensus results. The PoW consensus is natively implemented by the Substrate framework, and the block author is obtained through PreRuntime Digest + FindAuthor;
//! 2. 本模块不保存逐块奖励列表，只保存累计奖励块数、累计发行额和最近一次奖励审计元组，供节点原生守卫独立复算； / 2. This module does not save the list of rewards piece by block, but only saves the cumulative number of reward blocks, the cumulative issuance amount and the latest reward audit tuple for independent recalculation by the native guard of the node;
//! 3. 奖励发放时机：奖励在区块执行完成后的 on_finalize 阶段发放，属于对“已完成铸块行为”的结算，而非预测性激励； / 3. Reward distribution timing: Rewards are issued in the on_finalize stage after the completion of the block execution, which belongs to the settlement of "completed casting behavior", not predictive incentives;
//! 4. 区块高度作为唯一时间与次数约束，区块高度全网一致、不可篡改的事实状态，不依赖任何人为或治理输入。 / 4. As the only time and number constraint, the block height is consistent in the whole network and cannot be tampered with in the factual state, and does not rely on anyone's input.
//!
//! 四、不可改动声明（对以下内容的任何修改，都会构成【货币发行制度的根本性变更】） / IV. The statement cannot be changed (any modification of the following will constitute a [fundamental change in the currency issuance system])
//! ---------------------------------------------------------------------------
//! 1. 单块奖励金额； / 1. The amount of the reward for a single block;
//! 2. 奖励起止区块高度； / 2. Reward the height of the starting and ending blocks;
//! 3. 永久停止发行的规则； / 3. The rules of permanent suspension of distribution;
//! 4. 发行触发条件（PoW 铸块）。 / 4. Release trigger conditions (PoW cast block).
//!
//! 上述内容不得修改。 / The above content shall not be modified.
//! ============================================================================

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod weights;

pub use pallet::*;
pub use weights::WeightInfo;

#[frame_support::pallet]
pub mod pallet {
    use crate::weights::WeightInfo;
    use frame_support::{
        pallet_prelude::*,
        traits::{Currency, FindAuthor, Imbalance},
    };
    use frame_system::pallet_prelude::*;
    use sp_runtime::traits::{SaturatedConversion, Saturating};
    // 全节点 PoW 发行制度常量（来自 primitives） / Full-node PoW issuance system constant (from primitives)
    use primitives::pow_const::{
        FULLNODE_BLOCK_REWARD, FULLNODE_REWARD_END_BLOCK, FULLNODE_REWARD_START_BLOCK,
    };

    #[pallet::config]
    pub trait Config: frame_system::Config {
        /// 公民币货币系统（通常对接 pallet-balances 或自定义币模块） / Citizen currency system (usually docking with pallet-balances or custom currency modules)
        type Currency: Currency<Self::AccountId>;

        /// PoW 区块作者查找接口（来自 Substrate 共识层） / PoW block author search interface (from Substrate consensus layer)
        type FindAuthor: FindAuthor<Self::AccountId>;

        /// 权重信息（由 benchmark 自动生成或手动估算） / Weight information (automatically generated or manually estimated by benchmark)
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    /// 余额类型别名 / Balance type alias
    pub type BalanceOf<T> =
        <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;
    /// 最近一次奖励审计记录的固定字段布局。 / The fixed field layout of the latest reward audit record.
    pub type RewardAudit<AccountId, Balance> = (u32, AccountId, AccountId, Balance);

    /// 矿工身份账户（powr）到奖励接收账户的绑定表。 / Binding form from the miner identity account (powr) to the reward receiving account.
    #[pallet::storage]
    #[pallet::getter(fn reward_account_id_by_miner)]
    pub type RewardAccountIdByMiner<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, T::AccountId, OptionQuery>;

    /// 矿工身份账户（powr）最近一次真实出块的区块高度。 / The block height of the most recent real block of the miner identity account (powr).
    #[pallet::storage]
    #[pallet::getter(fn last_authored_block_by_miner)]
    pub type LastAuthoredBlockByMiner<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, u32, OptionQuery>;

    /// 已成功发放全节点 PoW 奖励的区块数量。 / The number of blocks that have successfully issued full-node PoW rewards.
    ///
    /// 本值只提供可被节点原生守卫复算的审计落点，制度真源仍是节点二进制中的固定高度区间。 / The original value only provides an audit landing point that can be recalculated by the node native guard, and the true source of the system is still the fixed height interval in the node binary.
    #[pallet::storage]
    #[pallet::getter(fn rewarded_block_count)]
    pub type RewardedBlockCount<T: Config> = StorageValue<_, u32, ValueQuery>;

    /// 全节点 PoW 奖励累计发行额，单位与 Balances 一致。 / The cumulative issuance amount of full-node PoW rewards is consistent with Balances.
    #[pallet::storage]
    #[pallet::getter(fn total_fullnode_issued)]
    pub type TotalFullnodeIssued<T: Config> = StorageValue<_, BalanceOf<T>, ValueQuery>;

    /// 最近一次全节点奖励审计记录：`(区块高度, 矿工账户, 奖励接收账户, 金额)`。 / The latest full node reward audit record: `(block height, miner account, reward receiving account, amount)`.
    #[pallet::storage]
    #[pallet::getter(fn last_reward_audit)]
    pub type LastRewardAudit<T: Config> =
        StorageValue<_, RewardAudit<T::AccountId, BalanceOf<T>>, OptionQuery>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// powr 矿工身份完成一次性奖励接收账户绑定。 / Powr miner status to complete the one-time reward receiving account binding.
        RewardAccountBound {
            miner_account_id: T::AccountId,
            reward_account_id: T::AccountId,
        },
        /// 本区块 PoW 奖励已发放到绑定账户。 / The PoW reward of this block has been issued to the binding account.
        FullnodeIssuanceIssued {
            block: u32,
            miner_account_id: T::AccountId,
            reward_account_id: T::AccountId,
            amount: BalanceOf<T>,
        },
        /// 本区块奖励跳过：未能从 digest 识别出作者。 / This block reward skip: failed to identify the author from digest.
        FullnodeIssuanceSkippedNoAuthor { block: u32 },
        /// 矿工身份奖励接收账户重新绑定。 / The miner's identity reward receiving account is rebound.
        RewardAccountRebound {
            miner_account_id: T::AccountId,
            new_reward_account_id: T::AccountId,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 同一个矿工身份只允许绑定一次奖励接收账户。 / The same miner status is only allowed to bind a reward receiving account once.
        RewardAccountAlreadyBound,
        /// 矿工身份未绑定奖励接收账户。 / The miner status is not bound to the reward receiving account.
        RewardAccountNotBound,
        /// 奖励接收账户不得与矿工身份账户相同。 / The reward receiving account cannot be the same as the miner's account.
        RewardAccountCannotBeMiner,
        /// 新奖励接收账户必须不同于当前绑定账户。 / The new reward receiving account must be different from the current binding account.
        RewardAccountUnchanged,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 由矿工身份账户（powr 对应账户）发起一次性绑定。 / One-time binding initiated by the miner identity account (powr corresponding account).
        ///
        /// 语义为「预绑定」：不要求矿工已经出过块。新装节点的 powr 账户由首启自动生成， / The semantics is "pre-binding": it is not required that the miner has already made blocks. The powr account of the newly installed node is automatically generated by Shouqi,
        /// 而能否抢到 PoW 出块是概率事件（本链交易池为空时还会跳过挖矿），若以出块记录 / And whether you can grab the PoW block is a probability event (the mining will be skipped when the chain trading pool is empty). If it is recorded with the block
        /// 作为绑定门槛，算力弱的节点将长期甚至永远无法配置收款账户，且其首个区块的 / As a binding threshold, nodes with weak computing power will be unable to configure the collection account for a long time or even never, and its first block
        /// 全节点手续费分成必然按 `RewardAccountUnbound` 销毁。绑定表只在出块时被 / The full-node handling fee will be destroyed according to `RewardAccountUnbound`. The binding table is only used when the block is out.
        /// `get(&author)` 读取，未出块账户登记的记录读不到、不产生任何效果，故该门槛 / `get(&author)` reading, the record of the unblock account registration cannot be read and does not produce any effect, so the threshold
        /// 收益为零而代价实在。防垃圾登记由交易手续费本身承担。 / The profit is zero and the price is real. Anti-garbage registration shall be borne by the transaction handling fee itself.
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::bind_reward_account())]
        pub fn bind_reward_account(
            origin: OriginFor<T>,
            reward_account_id: T::AccountId,
        ) -> DispatchResult {
            let miner_account_id = ensure_signed(origin)?;
            ensure!(
                !RewardAccountIdByMiner::<T>::contains_key(&miner_account_id),
                Error::<T>::RewardAccountAlreadyBound
            );
            ensure!(
                reward_account_id != miner_account_id,
                Error::<T>::RewardAccountCannotBeMiner
            );

            // 绑定表只决定奖励接收账户，不改变出块作者身份本身。 / The binding table only determines the reward receiving account, and does not change the identity of the block author itself.
            RewardAccountIdByMiner::<T>::insert(&miner_account_id, &reward_account_id);
            Self::deposit_event(Event::<T>::RewardAccountBound {
                miner_account_id,
                reward_account_id,
            });
            Ok(())
        }

        /// 允许矿工身份账户主动重绑奖励接收账户（无需治理权限）。 / Allow the miner identity account to actively rebind the reward receiving account (no governance permission required).
        #[pallet::call_index(1)]
        #[pallet::weight(T::WeightInfo::rebind_reward_account())]
        pub fn rebind_reward_account(
            origin: OriginFor<T>,
            new_reward_account_id: T::AccountId,
        ) -> DispatchResult {
            let miner_account_id = ensure_signed(origin)?;
            let current_reward_account_id = RewardAccountIdByMiner::<T>::get(&miner_account_id)
                .ok_or(Error::<T>::RewardAccountNotBound)?;
            ensure!(
                new_reward_account_id != miner_account_id,
                Error::<T>::RewardAccountCannotBeMiner
            );
            ensure!(
                new_reward_account_id != current_reward_account_id,
                Error::<T>::RewardAccountUnchanged
            );
            // 重绑后仅影响后续区块奖励，历史已经发放的奖励不会被追溯重定向。 / After rebinding, it will only affect the subsequent block rewards, and the rewards that have been issued in history will not be retroactively redirected.
            RewardAccountIdByMiner::<T>::insert(&miner_account_id, &new_reward_account_id);
            Self::deposit_event(Event::<T>::RewardAccountRebound {
                miner_account_id,
                new_reward_account_id,
            });
            Ok(())
        }
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        #[cfg(feature = "std")]
        fn integrity_test() {
            let reward: BalanceOf<T> = FULLNODE_BLOCK_REWARD.saturated_into();
            let reward_back: u128 = reward.saturated_into();
            assert_eq!(
                reward_back, FULLNODE_BLOCK_REWARD,
                "FULLNODE_BLOCK_REWARD must fit into runtime Balance"
            );
        }

        fn on_initialize(n: BlockNumberFor<T>) -> Weight {
            let block_number = n.saturated_into::<u64>();
            if block_number >= u64::from(FULLNODE_REWARD_START_BLOCK)
                && block_number <= u64::from(FULLNODE_REWARD_END_BLOCK)
            {
                // 预申报 on_finalize 最坏路径预算： / Pre-declaration on_finalize worst path budget:
                // digest + 真实出块记录 + 奖励账户映射 + balances/issuance + event 相关读写 / Digest + real block record + reward account mapping + balances/issue + event related reading and writing
                T::WeightInfo::on_finalize_reward()
            } else {
                Weight::zero()
            }
        }

        fn on_finalize(n: BlockNumberFor<T>) {
            // 区间判断使用 u64，避免把运行时 BlockNumber 强绑定为 u32。 / Use u64 for interval judgment to avoid binding the runtime BlockNumber to u32.
            let block_number_u64 = n.saturated_into::<u64>();

            // 是否处于全节点 PoW 奖励区间 [1, 9,999,999] / Whether it is in the full node PoW reward range [1, 9,999,999]
            if block_number_u64 < u64::from(FULLNODE_REWARD_START_BLOCK)
                || block_number_u64 > u64::from(FULLNODE_REWARD_END_BLOCK)
            {
                return;
            }
            // 固定奖励区间本身写死在 u32 范围内，进入区间后再转为存储和事件字段。 / The fixed reward interval itself is written within the u32 range, and then converted to storage and event fields after entering the interval.
            let block_number: u32 = block_number_u64.saturated_into();

            // 从共识 PreRuntime Digest 中获取 PoW 出块作者 / Get the PoW block author from the consensus PreRuntime Digest
            let digest = <frame_system::Pallet<T>>::digest();
            let pre_runtime_digests = digest.logs().iter().filter_map(|d| d.as_pre_runtime());

            let author = match T::FindAuthor::find_author(pre_runtime_digests) {
                Some(a) => a,
                None => {
                    Self::deposit_event(Event::<T>::FullnodeIssuanceSkippedNoAuthor {
                        block: block_number,
                    });
                    return;
                } // 理论上不应发生，发生则不发奖励 / Theoretically, it should not happen, and if it happens, no reward will be given.
            };

            // 只记录共识 digest 证明的真实出块高度；绑定奖励接收账户无需等待首次出块。 / Only record the real block height of the consensus digest certificate; there is no need to wait for the first block to bind the reward receiving account.
            LastAuthoredBlockByMiner::<T>::insert(&author, block_number);

            // 已绑定奖励接收账户则发到该账户，未绑定则默认发到矿工自身账户。 / If the reward receiving account is bound, it will be sent to that account, and if it is not bound, it will be sent to the miner's own account by default.
            let recipient_account_id =
                RewardAccountIdByMiner::<T>::get(&author).unwrap_or_else(|| author.clone());

            // 发放固定的全节点 PoW 铸块奖励 / Issue fixed full-node PoW block rewards
            // 奖励金额完全由制度常量决定，绑定表只决定”发给谁”，不影响”发多少”。 / The reward amount is completely determined by the system constant, and the binding table only determines "who to send" and does not affect "how much to send".
            let reward: BalanceOf<T> = FULLNODE_BLOCK_REWARD.saturated_into();
            // deposit_creating 会在奖励账户尚未建户时自动建户，并同步增加总发行量。 / deposit_creating will automatically create an account when the reward account has not been established, and increase the total circulation at the same time.
            let imbalance = T::Currency::deposit_creating(&recipient_account_id, reward);
            debug_assert_eq!(
                imbalance.peek(),
                reward,
                "deposit_creating must return full reward"
            );

            // 三个审计状态由节点守卫按高度、PoW 作者和固定奖励独立复算；runtime 升级即使改写 / The three audit statuses are independently recalculated by the node guard according to height, PoW author and fixed reward; runtime upgrade even if it is rewritten
            // 本模块逻辑，只要产出与固定公式不一致，诚实节点仍会在 BlockImport 层拒绝该块。 / The logic of this module is that as long as the output is inconsistent with the fixed formula, the honest node will still reject the block at the BlockImport layer.
            RewardedBlockCount::<T>::mutate(|count| *count = count.saturating_add(1));
            TotalFullnodeIssued::<T>::mutate(|total| *total = total.saturating_add(reward));
            LastRewardAudit::<T>::put((
                block_number,
                author.clone(),
                recipient_account_id.clone(),
                reward,
            ));
            Self::deposit_event(Event::<T>::FullnodeIssuanceIssued {
                block: block_number,
                miner_account_id: author,
                reward_account_id: recipient_account_id,
                amount: reward,
            });
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
