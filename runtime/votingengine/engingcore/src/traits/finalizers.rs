//! 核心引擎派发到各投票 mode 的超时终结接口。 / The core engine is distributed to the timeout end interface of each voting mode.

use frame_support::dispatch::DispatchResult;
use sp_runtime::DispatchError;

/// 内部投票超时结算入口,由 internalvote pallet 实现。 / Internal voting timeout settlement entrance is realized by internalvote pallet.
///
/// engingcore 主 crate 的 `finalize_proposal` extrinsic 与 `on_initialize` / `finalize_proposal` extrinsic and `on_initialize` of engingcore main crate
/// 自动结算逻辑遇到 `STAGE_INTERNAL` 时通过本 trait 派发,业务实现住在 sub-pallet。 / When the automatic settlement logic encounters `STAGE_INTERNAL`, it is distributed through this trait, and the business is realized in sub-pallet.
pub trait InternalProposalFinalizer<BlockNumber, AccountId> {
    fn finalize_internal_timeout(
        proposal: &crate::Proposal<BlockNumber, AccountId>,
        proposal_id: u128,
    ) -> DispatchResult;
}

impl<BlockNumber, AccountId> InternalProposalFinalizer<BlockNumber, AccountId> for () {
    fn finalize_internal_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Err(DispatchError::Other(
            "InternalProposalFinalizerNotConfigured",
        ))
    }
}

/// 联合投票超时结算入口。jointvote sub-pallet 实现。 / Joint voting timeout settlement entrance. Jointvote sub-pallet implementation.
///
/// 联合投票分两阶段:内部投票阶段(STAGE_JOINT)+ 联合公投阶段(STAGE_REFERENDUM)。 / Joint voting is divided into two stages: internal voting stage (STAGE_JOINT) + joint referendum stage (STAGE_REFERENDUM).
/// engingcore 主 crate 的 finalize 路径根据 stage 选择派发到这两个 fn。 / The finalize path of engingcore main crate is distributed to these two fn according to the stage selection.
pub trait JointProposalFinalizer<BlockNumber, AccountId> {
    fn finalize_joint_timeout(
        proposal: &crate::Proposal<BlockNumber, AccountId>,
        proposal_id: u128,
    ) -> DispatchResult;

    fn finalize_jointreferendum_timeout(
        proposal: &crate::Proposal<BlockNumber, AccountId>,
        proposal_id: u128,
    ) -> DispatchResult;
}

impl<BlockNumber, AccountId> JointProposalFinalizer<BlockNumber, AccountId> for () {
    fn finalize_joint_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Err(DispatchError::Other("JointProposalFinalizerNotConfigured"))
    }

    fn finalize_jointreferendum_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Err(DispatchError::Other("JointProposalFinalizerNotConfigured"))
    }
}

// 立法投票(legislationvote)mode trait(立法与宪法协议) / Legislative vote (legislationvote) mode trait (legislation and constitutional agreement)
// 核心 engingcore 按 PROPOSAL_KIND_LEGISLATION / STAGE_LEG_* 分发到这些 trait。 / The core engingcore is distributed to these traits according to PROPOSAL_KIND_LEGISLATION / STAGE_LEG_*.
// 内部/联合/选举投票 sub-pallet 逻辑零改动。 / Internal/joint/election voting sub-pallet logic zero change.
/// 立法投票超时结算入口。legislationvote sub-pallet 实现。 / Legislative voting timeout settlement entrance. Legislationvote sub-pallet realization.
/// 代表机构表决阶段支持单机构和多机构顺序推进，法律专属阶段继续处理公投、签署和护宪终审。 / The voting stage of the representative body supports the sequential promotion of single institutions and multiple institutions, and the legal exclusive stage continues to handle the referendum, signing and the final judgment of constitutional protection.
/// + 强制公投(STAGE_LEG_REFERENDUM)+ 行政签署(STAGE_LEG_SIGN)+ 三人会签(STAGE_LEG_OVERRIDE)。 / + COMPULSORY REFERENDUM (STAGE_LEG_REFERENDUM) + ADMINISTRATIVE SIGNATURE (STAGE_LEG_SIGN) + THREE-PERSON SIGNATURE (STAGE_LEG_OVERRIDE).
pub trait LegislationProposalFinalizer<BlockNumber, AccountId> {
    fn finalize_legislation_representative_timeout(
        proposal: &crate::Proposal<BlockNumber, AccountId>,
        proposal_id: u128,
    ) -> DispatchResult;

    fn finalize_legislation_referendum_timeout(
        proposal: &crate::Proposal<BlockNumber, AccountId>,
        proposal_id: u128,
    ) -> DispatchResult;

    /// 行政签署阶段超时:市行政区(无 legislature)= 视为通过(PASSED);省行政区/国家 = 退回三人会签。 / Timeout of the administrative signing stage: municipal administrative district (no legislature) = deemed passed (PASSED); provincial administrative district/state = returned to three people to sign.
    fn finalize_legislation_sign_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Ok(())
    }

    /// 三人会签阶段超时:法案否决(REJECTED)。 / Three-person signing stage timeout: the bill was REJECTED.
    fn finalize_legislation_override_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Ok(())
    }

    /// 护宪大法官终审阶段超时(仅修宪):未获4名及以上赞成 → 法案否决(REJECTED)。 / The final judgment stage of the constitutional protection judge timed (only amends the constitution): did not get 4 or more people in favor → the bill was REJECTED.
    fn finalize_legislation_guard_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Ok(())
    }
}

impl<BlockNumber, AccountId> LegislationProposalFinalizer<BlockNumber, AccountId> for () {
    fn finalize_legislation_representative_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Err(DispatchError::Other(
            "LegislationProposalFinalizerNotConfigured",
        ))
    }

    fn finalize_legislation_referendum_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Err(DispatchError::Other(
            "LegislationProposalFinalizerNotConfigured",
        ))
    }
}

// 选举投票(electionvote)mode trait / Election vote mode trait
// 核心 engingcore 按 PROPOSAL_KIND_ELECTION / STAGE_ELECTION_* 分发到这些 trait。 / The core engingcore is distributed to these traits according to PROPOSAL_KIND_ELECTION / STAGE_ELECTION_*.
// 职位、任期、候选来源等规则不放在核心,只由 electionvote 保存运行态快照。 / Rules such as position, term of office, candidate source, etc. are not placed in the core, and only the running state snapshot is saved by electionvote.
/// 选举投票超时结算入口。electionvote sub-pallet 实现。 / Election voting timeout settlement entrance. Electionvote sub-pallet realization.
pub trait ElectionProposalFinalizer<BlockNumber, AccountId> {
    fn finalize_election_popular_timeout(
        proposal: &crate::Proposal<BlockNumber, AccountId>,
        proposal_id: u128,
    ) -> DispatchResult;

    fn finalize_election_mutual_timeout(
        proposal: &crate::Proposal<BlockNumber, AccountId>,
        proposal_id: u128,
    ) -> DispatchResult;
}

impl<BlockNumber, AccountId> ElectionProposalFinalizer<BlockNumber, AccountId> for () {
    fn finalize_election_popular_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Err(DispatchError::Other(
            "ElectionProposalFinalizerNotConfigured",
        ))
    }

    fn finalize_election_mutual_timeout(
        _proposal: &crate::Proposal<BlockNumber, AccountId>,
        _proposal_id: u128,
    ) -> DispatchResult {
        Err(DispatchError::Other(
            "ElectionProposalFinalizerNotConfigured",
        ))
    }
}
