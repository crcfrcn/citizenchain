//! PoW 难度和全节点发行。 / PoW difficulty and full-node issuance.

/// 创世难度。 / Genesis difficulty.
pub const POW_INITIAL_DIFFICULTY: u64 = 100;

/// 参数版本随 Runtime 升级递增。 / Parameter versions advance through Runtime upgrades.
pub const POW_PARAMS_VERSION: u32 = 1;

/// 首版动态难度公式。 / First dynamic difficulty formula.
pub const POW_ALGORITHM_VERSION: u16 = 1;

/// 创世难度调整周期，运行期读取 ActiveParams。 / Genesis retarget period. ActiveParams defines the live value.
pub const DIFFICULTY_ADJUSTMENT_INTERVAL: u32 = 600;

/// 创世难度增长倍率上限。 / Genesis cap on the difficulty increase factor.
pub const DIFFICULTY_MAX_ADJUST_FACTOR: u64 = 4;

/// 创世难度下降倍率的分母。 / Genesis denominator for the difficulty decrease factor.
pub const DIFFICULTY_MIN_ADJUST_FACTOR: u64 = 4;

/// 创世难度调整目标窗口。 / Genesis retarget target window.
pub const DIFFICULTY_TARGET_WINDOW_MS: u64 =
    DIFFICULTY_ADJUSTMENT_INTERVAL as u64 * POW_TARGET_BLOCK_TIME_MS;

/// 全节点区块奖励以分计。 / Full-node block rewards in fen.
pub const FULLNODE_BLOCK_REWARD: u128 = 999_900; // 每块 9,999 元 / 9,999 yuan per block

// 奖励高度范围。 / Reward block range.
pub const FULLNODE_REWARD_START_BLOCK: u32 = 1; // 首个奖励区块，含本高度 / First rewarded block, inclusive
pub const FULLNODE_REWARD_END_BLOCK: u32 = 9_999_999; // 最后一个奖励区块，含本高度 / Last rewarded block, inclusive

// 全节点发行总量。 / Total full-node issuance.
pub const FULLNODE_REWARD_BLOCK_COUNT: u32 = // 全节点奖励区块总数 / Total rewarded blocks
    FULLNODE_REWARD_END_BLOCK - FULLNODE_REWARD_START_BLOCK + 1;
pub const FULLNODE_TOTAL_ISSUANCE: u128 = // 发行总额以分计 / Total issuance in fen
    FULLNODE_BLOCK_REWARD * FULLNODE_REWARD_BLOCK_COUNT as u128;

// PoW 难度追踪 6 分钟的长期平均出块间隔。 / PoW retargeting aims for a long-run average of six minutes per block.
pub const POW_TARGET_BLOCK_TIME_MS: u64 = 360_000; // 目标间隔，毫秒 / Target interval in milliseconds

/// 制度期限按目标出块间隔换算。 / Policy periods use the target block interval.
pub const SECONDS_PER_BLOCK: u64 = 360; // 目标间隔，秒 / Target interval in seconds
pub const BLOCKS_PER_HOUR: u64 = 3_600 / SECONDS_PER_BLOCK; // 每小时目标区块数 / Target blocks per hour
pub const BLOCKS_PER_DAY: u64 = BLOCKS_PER_HOUR * 24; // 每日目标区块数 / Target blocks per day

/// 省储行年度结息周期，以区块计。 / Annual provincial reserve bank settlement period in blocks.
pub const BLOCKS_PER_YEAR: u64 = 87_600;
