//! 公民认证奖励。 / Citizen certification rewards.

use crate::genesis::GENESIS_CITIZEN_MAX;

// 奖励数量和阶段。 / Reward caps and phases.
pub const CITIZEN_ISSUANCE_MAX_COUNT: u64 = GENESIS_CITIZEN_MAX; // 获奖节点总上限 / Total cap on rewarded nodes
pub const CITIZEN_ISSUANCE_HIGH_REWARD_COUNT: u64 = 14_436_417; // 高额奖励阶段的节点上限 / Node cap for the higher reward

// 单笔奖励以分计。 / Rewards per node in fen.
pub const CITIZEN_ISSUANCE_HIGH_REWARD: u128 = 999_900; // 早期奖励 9,999 元 / Early reward of 9,999 yuan
pub const CITIZEN_ISSUANCE_NORMAL_REWARD: u128 = 99_900; // 常规奖励 999 元 / Regular reward of 999 yuan

// 奖励领取规则。 / Reward claim rule.
pub const CITIZEN_ISSUANCE_ONE_TIME_ONLY: bool = true; // 每个 CID 限领一次 / One claim per CID


/// CID 的有效身份等级。投票和竞选记录优先于独立的实名登记记录。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IdentityStage {
    Anonymous,
    RealName,
    Voting,
    Candidate,
}

impl IdentityStage {
    pub const fn from_records(real_name: bool, voting: bool, candidate: bool) -> Self {
        if candidate {
            Self::Candidate
        } else if voting {
            Self::Voting
        } else if real_name {
            Self::RealName
        } else {
            Self::Anonymous
        }
    }

    pub fn can_upgrade_to(self, target: Self) -> bool {
        self < target
    }
}
