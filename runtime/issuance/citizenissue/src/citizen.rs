//! 公民认证奖励。 / Citizen certification rewards.

use genesis::genesis::GENESIS_CITIZEN_MAX;

// 奖励数量和阶段。 / Reward caps and phases.
pub const CITIZEN_ISSUANCE_MAX_COUNT: u64 = GENESIS_CITIZEN_MAX; // 获奖节点总上限 / Total cap on rewarded nodes
pub const CITIZEN_ISSUANCE_HIGH_REWARD_COUNT: u64 = 14_436_417; // 高额奖励阶段的节点上限 / Node cap for the higher reward

// 单笔奖励以分计。 / Rewards per node in fen.
pub const CITIZEN_ISSUANCE_HIGH_REWARD: u128 = 999_900; // 早期奖励 9,999 元 / Early reward of 9,999 yuan
pub const CITIZEN_ISSUANCE_NORMAL_REWARD: u128 = 99_900; // 常规奖励 999 元 / Regular reward of 999 yuan

// 奖励领取规则。 / Reward claim rule.
pub const CITIZEN_ISSUANCE_ONE_TIME_ONLY: bool = true; // 每个 CID 限领一次 / One claim per CID
