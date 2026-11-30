//! 定义法律层级、状态、动作及表决类型的共用枚举。 / Define the common enumeration of legal levels, states, actions and voting types.

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::pallet_prelude::Debug;
use legislationvote::RepresentativeVoteRule;
use scale_info::TypeInfo;

/// 法律层级。宪法为最高层级,只能由国家立法院按宪法第十九条修改。 / Legal hierarchy. The Constitution is the highest level and can only be amended by the Legislative Yuan in accordance with Article 19 of the Constitution.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum Tier {
    /// 宪法(最高层级) / Constitution (the highest level)
    Constitution,
    /// 国家法律(国家立法院) / National Law (National Legislative Yuan)
    National,
    /// 省行政区法律(省立法院) / Laws of Provincial Administrative Regions (Provincial Legislative Yuan)
    Provincial,
    /// 市行政区法律(市立法会) / Laws of Municipal Administrative Regions (City Legislative Council)
    Municipal,
}

/// 法律状态机。 / Legal status machine.
///
/// `Voting` 阶段由投票引擎的提案状态承载,不在 Law 上重复表达; / The 'Voting' stage is carried by the proposal status of the Voting engine and does not repeat the expression on Law;
/// 旧版本被新版本替代后留在 `LawVersions` 历史里,不单独标 Law 状态。 / The old version is replaced by the new version and remains in the history of `LawVersions` and does not mark the Law status separately.
/// 故 Law 实际可达状态为 Pending(通过待生效)/ Effective(生效)/ Repealed(废止)。 / Therefore, the actual status of Law is Pending/Effective/Repealed.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum LawStatus {
    /// 已通过、未到生效时间 / It has been approved, but it has not yet taken effect.
    Pending,
    /// 生效中 / In effect
    Effective,
    /// 已废止 / It has been abolished
    Repealed,
}

/// 立法业务表决类型（公民宪法第45/46条规定的五类）。 / Legislative business voting types (five categories stipulated in Article 45/46 of the Citizen Constitution).
/// 教育变体只决定提案机构和代表机构路由，数学规则复用同级强类型规则。 / Educational variants only determine the route of the proposal body and the representative body, and the mathematical rules reuse the strong type rules of the same level.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum VoteType {
    /// 常规案(>80% 参与,≥60% 赞成) / Regular case (>80% participation, ≥60% approval)
    Regular,
    /// 常规教育案(教委会起草;阈值同常规案) / Regular education plan (drafted by the Education Committee; threshold and regular plan)
    RegularEducation,
    /// 重要案(>90% 参与,≥70% 赞成) / Important cases (>90% participation, ≥70% in favor)
    Major,
    /// 重要教育案(教委会起草;阈值同重要案) / Important education plan (drafted by the Education Committee; threshold and important case)
    MajorEducation,
    /// 特别案(全员 ≥70% 赞成 + 强制公民投票),含核心修宪;教育类不适用 / Special case (all ≥70% in favor + compulsory referendum), including core constitutional amendment; education is not applicable
    Special,
}

impl VoteType {
    /// 映射到投票引擎唯一负责的三类数学规则。 / Mapped to the three mathematical rules that the voting engine is solely responsible for.
    pub fn representative_rule(&self) -> RepresentativeVoteRule {
        match self {
            VoteType::Regular | VoteType::RegularEducation => RepresentativeVoteRule::Regular,
            VoteType::Major | VoteType::MajorEducation => RepresentativeVoteRule::Major,
            VoteType::Special => RepresentativeVoteRule::Special,
        }
    }

    /// 是否教育类(教委会起草、走教委会→参议会 / 市教委会→市立法会 路由)。 / Whether it is education (drafted by the Education Committee, go to the Education Committee → Senate / Municipal Education Committee → Municipal Legislative Council Route).
    pub fn is_education(&self) -> bool {
        matches!(self, VoteType::RegularEducation | VoteType::MajorEducation)
    }
}

/// 立法动作。 / Legislative action.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum LawAction {
    /// 立法(新法) / Legislation (New Law)
    Enact,
    /// 修法 / Practice the law
    Amend,
    /// 废法 / Abolition of the law
    Repeal,
}
