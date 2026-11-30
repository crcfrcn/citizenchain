//! 定义选举模式及本次选举的候选、选民和运行态快照。 / Define the election mode and the candidates, voters and running snapshots of this election.

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use scale_info::TypeInfo;
use engingcore::{
    types::{CidNumber, InstitutionVoteTicket, RoleCode},
    CitizenSubject,
};

/// 选举模式：普选或机构内部互选。 / Election mode: universal suffrage or inter-election within institutions.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum ElectionMode {
    /// 公民按行政区/机构范围投票。 / Citizens vote according to the scope of administrative regions/institutions.
    Popular,
    /// 机构现任成员/管理员在成员快照内投票。 / The current members/administrators of the institution vote in the member snapshot.
    Mutual,
}

impl ElectionMode {
    pub const fn stage(self) -> u8 {
        match self {
            ElectionMode::Popular => engingcore::STAGE_ELECTION_POPULAR,
            ElectionMode::Mutual => engingcore::STAGE_ELECTION_MUTUAL,
        }
    }
}

/// 创建选举时固化的机构岗位快照。 / Create a snapshot of institutional positions solidified during the election.
///
/// 发起机构就是拟任职机构，岗位只使用 entity 已有的 `role_code`；具体选举规则由 / The initiating body is the body to be in office, and the position only uses the `role_code` existing in the entity; the specific election rules are
/// `runtime/public/` 下的业务模块定义，不在投票引擎另造职位编码或规则编号。 / The business module definition under `runtime/public/` does not create a separate position code or rule number in the voting engine.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct ElectionMeta {
    pub mode: ElectionMode,
    /// 普选固定人口作用域；互选为 None，资格来自 VotePlan 岗位任职快照。 / Universal sufrage is a fixed population scope; mutual election is None, and the qualification comes from the screenshot of the VotePlan position.
    pub population_scope: Option<engingcore::PopulationScope>,
    /// 发起和拟任职机构的唯一 CID；不得再保存第二个目标机构 CID。 / The only CID of the initiating and proposed institution; the second target institution CID shall no longer be saved.
    pub actor_cid_number: CidNumber,
    /// 当选后拟任职的 entity 真实岗位码。 / The real position code of the entity to be held after being elected.
    pub role_code: RoleCode,
    pub seat_count: u16,
    /// 任期开始日（自纪元起天数），与 entity 任职字段单位一致。 / The start date of the term of office (the number of days from the era) is consistent with the entity's service field unit.
    pub term_start: u32,
    /// 任期结束日（自纪元起天数），与 entity 任职字段单位一致。 / The end date of the term of office (the number of days since the era) is consistent with the entity's service field unit.
    pub term_end: u32,
}

/// 普选票据：永久 CID 负责去重，值同时冻结完整选民和候选公民主体。 / Universal sugute ballot: permanent CID is responsible for de-weighting, and the value freezes the whole voter and candidate citizen at the same time.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct PopularElectionVote<AccountId> {
    pub voter_subject: CitizenSubject<AccountId>,
    pub candidate_subject: CitizenSubject<AccountId>,
}

/// 选举事件中的完整选民证据。 / Complete evidence of voters in the election event.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub enum ElectionVoter<AccountId> {
    /// 普选公民主体。 / The subject of universal susute.
    Citizen(CitizenSubject<AccountId>),
    /// 互选机构岗位票据。 / Mutual selection of institutional position bills.
    Institution(InstitutionVoteTicket),
}

/// 选举计票汇总。 / Summary of election vote counting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct ElectionTally {
    pub casted: u32,
}

/// 当选结果项。 / Selected results.
#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct ElectionWinner<AccountId> {
    pub candidate_subject: CitizenSubject<AccountId>,
    pub votes: u32,
    pub seat_index: u16,
}
