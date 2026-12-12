//! 内部投票产出机构结果，联合投票汇总这些结果。 / Internal votes produce institution outcomes for joint voting.

use crate::pow_const;

// 创世机构和岗位。 / Genesis institutions and roles.
pub const NRC_COMMITTEE_SEATS: u32 = 19; // 国家储委会席位 / National Reserve Committee seats
pub const PRC_COMMITTEE_SEATS: u32 = 9; // 每个省储委会席位 / Seats per provincial reserve committee
pub const PRB_DIRECTOR_SEATS: u32 = 9; // 每家省储行董事席位 / Director seats per provincial reserve bank
pub const FRG_COMMISSIONER_SEATS: u32 = 5; // 每个省专员岗位席位 / Seats per provincial commissioner role
pub const NJD_JUDICIAL_SEATS: u32 = 15; // 国家司法院固定席位 / Fixed national court seats
pub const PRC_COUNT: u32 = (crate::cid::country::country_cb::COUNTRY_CB.len() - 1) as u32; // 初始省储委会数量 / Initial provincial reserve committee count
pub const PRB_COUNT: u32 = crate::cid::country::country_ch::COUNTRY_CH.len() as u32; // 初始省储行数量 / Initial provincial reserve bank count

// 内部投票阈值。 / Internal vote thresholds.
pub const NRC_INTERNAL_THRESHOLD: u32 = 13; // 国家储委会 / National Reserve Committee
pub const PRC_INTERNAL_THRESHOLD: u32 = 6; // 省储委会 / Provincial reserve committee
pub const PRB_INTERNAL_THRESHOLD: u32 = 6; // 省储行 / Provincial reserve bank
pub const FRG_INTERNAL_THRESHOLD: u32 = 3; // 联邦注册局省专员组 / Federal registry provincial group
pub const NJD_INTERNAL_THRESHOLD: u32 = 8; // 国家司法院 / National court

// 联合投票权重与阈值。 / Joint vote weights and thresholds.
pub const NRC_JOINT_VOTE_WEIGHT: u32 = 19; // 国储会通过内部投票时计 19 票，否则计 0 票 / National committee contributes 19 votes on internal approval, otherwise zero
pub const PRC_JOINT_VOTE_WEIGHT: u32 = 1; // 每个获内部批准的省储委会票重 / Weight per internally approved provincial committee
pub const PRB_JOINT_VOTE_WEIGHT: u32 = 1; // 每家获内部批准的省储行票重 / Weight per internally approved provincial bank
pub const JOINT_VOTE_TOTAL: u32 = NRC_JOINT_VOTE_WEIGHT
    + (PRC_COUNT * PRC_JOINT_VOTE_WEIGHT)
    + (PRB_COUNT * PRB_JOINT_VOTE_WEIGHT); // 联合投票总票重 / Total joint vote weight
pub const JOINT_VOTE_PASS_THRESHOLD: u32 = 105; // 全票执行，否则进入公民投票 / Execute unanimously or proceed to a citizen vote

// 以区块计的投票期限。 / Voting periods in blocks.
pub const VOTING_DURATION_DAYS: u32 = 30; // 默认期限为 30 天 / Default period of 30 days
pub const BLOCKS_PER_DAY: u32 = pow_const::BLOCKS_PER_DAY as u32; // 每日区块数 / Blocks per day
pub const VOTING_DURATION_BLOCKS: u32 = BLOCKS_PER_DAY * VOTING_DURATION_DAYS; // 以区块计的默认期限 / Default period in blocks

// 决议发行限额。 / Resolution issuance limits.
pub const RESOLUTION_ISSUANCE_MAX_REASON_LEN: u32 = 1024; // 发行理由最大长度 / Maximum issuance reason length
pub const RESOLUTION_ISSUANCE_MAX_ALLOCATIONS: u32 = PRC_COUNT; // 单次分配条目上限 / Maximum allocations per resolution

/// 宪法不可修改条款。 / Immutable constitutional articles.
pub const IMMUTABLE_CONSTITUTION_ARTICLES: [u32; 8] = [1, 2, 3, 17, 19, 24, 34, 42];
