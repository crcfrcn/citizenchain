//! 在公民首次登记链上身份时排队并发放一次性认证奖励。 / When citizens register their identity on the chain for the first time, queue up and issue one-time authentication rewards.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
mod citizen;
pub mod weights;

pub use citizen::*;

pub use pallet::*;

#[frame_support::pallet]
pub mod pallet {
    use identity::{OnVotingIdentityRegistered, OnVotingIdentityRegisteredWeight};
    use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
    use frame_support::{
        pallet_prelude::*,
        traits::{Currency, Imbalance},
        Blake2_128Concat, Twox64Concat,
    };
    use frame_system::pallet_prelude::BlockNumberFor;
    use scale_info::TypeInfo;
    use sp_runtime::traits::{SaturatedConversion, Zero};
    use sp_runtime::Debug;

    use crate::weights::WeightInfo;
    use crate::citizen::{
        CITIZEN_ISSUANCE_HIGH_REWARD, CITIZEN_ISSUANCE_HIGH_REWARD_COUNT,
        CITIZEN_ISSUANCE_MAX_COUNT, CITIZEN_ISSUANCE_NORMAL_REWARD, CITIZEN_ISSUANCE_ONE_TIME_ONLY,
    };

    // 链上规则强制“一次性奖励”，禁止通过配置关闭该约束。 / On-chain rules enforce "one-time rewards" and prohibit the closure of the constraint through configuration.
    const _: () = assert!(
        CITIZEN_ISSUANCE_ONE_TIME_ONLY,
        "CITIZEN_ISSUANCE_ONE_TIME_ONLY must be true"
    );
    // 奖励金额属于制度常量，必须在编译期保持非零。 / The reward amount is a system constant and must be kept non-zero during the compilation period.
    const _: () = assert!(
        CITIZEN_ISSUANCE_HIGH_REWARD > 0,
        "CITIZEN_ISSUANCE_HIGH_REWARD must be greater than zero"
    );
    // 常规奖励同样不允许配置成零，零奖励只保留运行时类型转换兜底。 / Regular rewards must also be configured nonzero; zero rewards are retained only as a defensive fallback for runtime type conversion.
    const _: () = assert!(
        CITIZEN_ISSUANCE_NORMAL_REWARD > 0,
        "CITIZEN_ISSUANCE_NORMAL_REWARD must be greater than zero"
    );

    pub type BalanceOf<T> =
        <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        type Currency: Currency<Self::AccountId>;
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::storage]
    #[pallet::getter(fn rewarded_count)]
    /// 全局累计已领奖人数，用于控制总发放上限与奖励档位切换。 / The cumulative number of people who have received the prize in the whole situation is used to control the total distribution limit and the switch of the reward gear.
    pub type RewardedCount<T> = StorageValue<_, u64, ValueQuery>;

    #[pallet::storage]
    #[pallet::getter(fn reward_claimed)]
    /// 按规范 cid_number 防重，确保同一公民身份不会重复领取奖励。 / According to the standard cid_number, ensure that the same citizenship will not receive rewards twice.
    // unit 是 StorageMap 的存在标记值，不是函数返回类型，不能按 lint 建议删除。 / Unit is the existence mark value of StorageMap, not the function return type, and cannot be deleted according to lint's suggestion.
    #[allow(clippy::unused_unit)]
    pub type IdentityRewardClaimed<T: Config> =
        StorageMap<_, Blake2_128Concat, identity::CidNumberBound, (), ValueQuery>;

    #[pallet::storage]
    #[pallet::getter(fn account_rewarded)]
    /// 按账户维度再做一次防重，避免同一账户换绑 CID 后再次领奖。 / Do another weight prevention according to the account dimension to avoid receiving the prize again after the same account is tied to CID.
    // unit 是 StorageMap 的存在标记值，不是函数返回类型，不能按 lint 建议删除。 / Unit is the existence mark value of StorageMap, not the function return type, and cannot be deleted according to lint's suggestion.
    #[allow(clippy::unused_unit)]
    pub type AccountRewarded<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, (), ValueQuery>;

    /// finalize 前可由节点读取的单笔待发奖励凭据；金额由累计序号和制度常量独立推导。 / A single pending reward credentials that can be read by the node before finalize; the amount is independently derived from the cumulative serial number and the system constant.
    #[derive(
        Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
    )]
    pub struct PendingCertificationReward<AccountId> {
        pub account_id: AccountId,
        /// 奖励唯一身份键；账户只是第二防重键和实际收款账户。 / Reward the unique identity key; the account is only the second key and the actual collection account.
        pub cid_number: identity::CidNumberBound,
    }

    #[pallet::storage]
    /// 本块已排队的奖励数量；`on_finalize` 必须消费后归零。 / The number of rewards that have been queued in this block; `on_finalize` must be zeroed after consumption.
    pub type PendingRewardCount<T> = StorageValue<_, u32, ValueQuery>;

    #[pallet::storage]
    /// 按本块登记顺序保存待发凭据，保证跨奖励档位时顺序可复算。 / Save the pending credentials according to the registration order of this block to ensure that the order can be recalculated when crossing the reward gear.
    pub type PendingRewards<T: Config> =
        StorageMap<_, Twox64Concat, u32, PendingCertificationReward<T::AccountId>, OptionQuery>;

    #[pallet::storage]
    /// 本块规范 CID 临时防重表；finalize 后必须清空，不形成第二套永久真源。 / This block standard CID temporary weight prevention table; it must be emptied after finalize, so as not to form a second set of permanent true sources.
    pub type PendingIdentityRewardClaimed<T: Config> =
        StorageMap<_, Blake2_128Concat, identity::CidNumberBound, (), ValueQuery>;

    #[pallet::storage]
    /// 本块账户临时防重表；finalize 后必须清空，不形成第二套永久真源。 / This block account is a temporary anti-heavy table; it must be emptied after finalizing, so as not to form a second set of permanent real sources.
    pub type PendingAccountRewarded<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, (), ValueQuery>;

    /// 描述奖励被跳过的具体原因，用于链上事件记录和前端展示。 / Describe the specific reasons why the reward is skipped, which is used for on-chain event recording and front-end display.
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
    pub enum SkipReason {
        /// 同一公民身份已经领取过奖励。 / The same citizenship has been rewarded.
        DuplicateCitizenIdentity,
        /// 全局累计发放人数已达上限。 / The cumulative number of people distributed in the whole country has reached the upper limit.
        MaxCountReached,
        /// 该账户已通过其他公民身份领取过奖励，不可再领。 / This account has received rewards through other citizenship and cannot be received again.
        AccountAlreadyRewarded,
        /// 奖励常量已由编译期断言锁定为非零；该分支只兜底 Balance 转换异常。 / Compile-time assertions guarantee a nonzero reward constant; this branch is only a safeguard against an exceptional Balance conversion.
        ZeroRewardConfigured,
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 公民投票身份首次登记后，认证发行模块执行一次奖励发放。 / After the first registration of the referendum status, the authentication distribution module will carry out a reward distribution.
        CertificationRewardIssued {
            account_id: T::AccountId,
            cid_number: identity::CidNumberBound,
            reward: BalanceOf<T>,
        },
        /// 奖励因重复、超限等原因被跳过时触发，reason 字段说明具体原因。 / The reward is triggered when it is skipped due to repetition, exceeding the limit and other reasons, and the reason field explains the specific reason.
        CertificationRewardSkipped {
            account_id: T::AccountId,
            cid_number: identity::CidNumberBound,
            reason: SkipReason,
        },
    }

    /// 本模块不暴露 extrinsic，所有逻辑通过回调触发，因此无需定义错误类型。 / This module does not expose extrinsic, and all logic is triggered by callbacks, so there is no need to define the error type.
    #[pallet::error]
    pub enum Error<T> {}

    /// 本模块不暴露 extrinsic，奖励发放由公民身份登记回调驱动，无需用户直接调用。 / This module does not expose extrinsic, and the reward distribution is driven by the citizen registration callback, and there is no need for users to call it directly.
    #[pallet::call]
    impl<T: Config> Pallet<T> {}

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_finalize(_n: BlockNumberFor<T>) {
            let pending_count = PendingRewardCount::<T>::take();
            for index in 0..pending_count {
                let Some(pending) = PendingRewards::<T>::take(index) else {
                    // 正常 runtime 不会形成空洞；节点守卫会在区块导入前 fail-closed。 / Normal runtime will not form a void; the node guard will fail-closed before the block is imported.
                    debug_assert!(false, "公民认证待发队列存在空洞:index={index}");
                    continue;
                };

                let rewarded_count = RewardedCount::<T>::get();
                let reward_amount = Self::reward_amount_at(rewarded_count);
                let reward: BalanceOf<T> = reward_amount.saturated_into();
                debug_assert!(!reward.is_zero(), "citizen reward must remain non-zero");

                let imbalance = T::Currency::deposit_creating(&pending.account_id, reward);
                debug_assert_eq!(
                    imbalance.peek(),
                    reward,
                    "deposit_creating must return full citizen reward"
                );
                // 先结算发行凭证，使 Balances::Issued 事件稳定早于本模块业务事件。 / Settle the issuance voucher first, so that the Balances::Issued event is stable earlier than the business event of this module.
                drop(imbalance);

                RewardedCount::<T>::put(rewarded_count.saturating_add(1));
                IdentityRewardClaimed::<T>::insert(&pending.cid_number, ());
                AccountRewarded::<T>::insert(&pending.account_id, ());
                PendingIdentityRewardClaimed::<T>::remove(&pending.cid_number);
                PendingAccountRewarded::<T>::remove(&pending.account_id);

                Self::deposit_event(Event::<T>::CertificationRewardIssued {
                    account_id: pending.account_id,
                    cid_number: pending.cid_number,
                    reward,
                });
            }
        }
    }

    impl<T: Config> Pallet<T> {
        /// 调用方在 weight 宏中引用此值。 / The caller refers to this value in the weight macro.
        pub fn on_voting_identity_registered_weight() -> Weight {
            // 上游 identity 在申报 weight 时会叠加这里的回调预算。 / The upstream identity will superimpose the callback budget here when declaring weight.
            T::WeightInfo::on_voting_identity_registered()
        }

        fn reward_amount_at(rewarded_count: u64) -> u128 {
            if rewarded_count < CITIZEN_ISSUANCE_HIGH_REWARD_COUNT {
                CITIZEN_ISSUANCE_HIGH_REWARD
            } else {
                CITIZEN_ISSUANCE_NORMAL_REWARD
            }
        }

        fn try_queue_certification_reward(
            account_id: &T::AccountId,
            cid_number: &identity::CidNumberBound,
        ) -> Result<BalanceOf<T>, SkipReason> {
            // 先查公民身份，再查账户，优先返回更贴近业务语义的跳过原因。 / Check the citizenship first, then check the account, and give priority to the reason for skipping that is closer to business semantics.
            if IdentityRewardClaimed::<T>::contains_key(cid_number)
                || PendingIdentityRewardClaimed::<T>::contains_key(cid_number)
            {
                return Err(SkipReason::DuplicateCitizenIdentity);
            }

            if AccountRewarded::<T>::contains_key(account_id)
                || PendingAccountRewarded::<T>::contains_key(account_id)
            {
                return Err(SkipReason::AccountAlreadyRewarded);
            }

            let rewarded_count = RewardedCount::<T>::get();
            let pending_count = PendingRewardCount::<T>::get();
            let effective_count = rewarded_count.saturating_add(u64::from(pending_count));
            // 总人数达到上限后直接跳过，不再尝试铸币或写入任何领奖标记。 / Skip directly after the total number of people reaches the upper limit, and do not try to mint coins or write any prize marks.
            if effective_count >= CITIZEN_ISSUANCE_MAX_COUNT {
                return Err(SkipReason::MaxCountReached);
            }

            // 奖励档位完全由全局累计人数决定，避免链下参与者各自推导口径不一致。 / The reward gear is completely determined by the cumulative number of people in the whole situation, so as to avoid the inconsistent caliber of the participants under the chain.
            let reward_amount = Self::reward_amount_at(effective_count);

            let reward: BalanceOf<T> = reward_amount.saturated_into();
            debug_assert!(
                !reward.is_zero(),
                "citizen issuance reward constants must stay greater than zero"
            );
            // 制度奖励常量已编译期锁定非零，这里保留为 Balance 类型转换后的防御性兜底。 / The policy reward constant is guaranteed nonzero at compile time; retain this defensive fallback after conversion to Balance.
            if reward.is_zero() {
                return Err(SkipReason::ZeroRewardConfigured);
            }
            let next_pending_count = pending_count
                .checked_add(1)
                .ok_or(SkipReason::MaxCountReached)?;

            PendingRewards::<T>::insert(
                pending_count,
                PendingCertificationReward {
                    account_id: account_id.clone(),
                    cid_number: cid_number.clone(),
                },
            );
            PendingIdentityRewardClaimed::<T>::insert(cid_number, ());
            PendingAccountRewarded::<T>::insert(account_id, ());
            PendingRewardCount::<T>::put(next_pending_count);

            Ok(reward)
        }
    }

    /// 实现 identity 的登记回调，在公民投票身份首次登记后自动尝试发放认证奖励。 / Realize the registration callback of identity, and automatically try to issue authentication rewards after the first registration of the referendum identity.
    impl<T: Config> OnVotingIdentityRegistered<T::AccountId> for Pallet<T> {
        fn on_voting_identity_registered(
            account_id: &T::AccountId,
            cid_number: &identity::CidNumberBound,
        ) {
            match Self::try_queue_certification_reward(account_id, cid_number) {
                Ok(_reward) => {}
                Err(reason) => {
                    Self::deposit_event(Event::<T>::CertificationRewardSkipped {
                        account_id: account_id.clone(),
                        cid_number: cid_number.clone(),
                        reason,
                    });
                }
            }
        }
    }

    /// 向上游提供回调的 weight 预算，供 identity 在申报交易权重时叠加。 / Provide the weight budget of the callback upstream for identity to be superimposed when declaring the transaction weight.
    impl<T: Config> OnVotingIdentityRegisteredWeight for Pallet<T> {
        fn on_voting_identity_registered_weight() -> Weight {
            Pallet::<T>::on_voting_identity_registered_weight()
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit.rs"]
mod tests;
