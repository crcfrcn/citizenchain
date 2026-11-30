//! 各投票 mode 的有界分块清理接口。 / The bounded block cleaning interface of each voting mode.

use frame_support::dispatch::DispatchResult;

/// 单步分块清理结果。`(removed_count, has_remaining)`。 / Single-step block cleaning results. `(removed_count, has_remaining)`.
pub type CleanupChunkResult = (u32, bool);

/// internal mode 的 chunked cleanup 入口。 / The chunked cleanup entrance of internal mode.
///
/// engingcore 主 crate 维护 `PendingProposalCleanups` 状态机,但 internal mode / Engingcore main crate maintains `PendingProposalCleanups` state machine, but internal mode
/// 自己的 storage(`InternalVotesByTicket` / `InternalTallies` / `InternalThresholdSnapshot`) / Own storage(`InternalVotesByTicket` / `InternalTallies` / `InternalThresholdSnapshot`)
/// 住在 sub-pallet,所以清理动作必须通过本 trait 派发。 / Live in sub-pallet, so the cleaning action must be distributed through this trait.
pub trait InternalCleanupHandler {
    /// 内部提案成功执行后的 mode 侧副作用。 / Mode-side side effects after the successful implementation of the internal proposal.
    ///
    /// internalvote 在这里处理个人多签管理员变更对应的生效阈值；机构阈值 / Internalvote handles the effective threshold corresponding to personal multi-sign administrator changes here; institutional threshold
    /// 唯一真源在 public/private entity，不经过本回调改写。 / The only true source is in public/private entity, which is not rewritten by this callback.
    fn on_internal_proposal_executed(_proposal_id: u128) -> DispatchResult {
        Ok(())
    }

    /// 内部提案进入终态后的 mode 侧清理。 / Mode-side cleaning after the internal proposal enters the final state.
    ///
    /// 个人多签注册/管理员变更被拒绝或执行失败时清理其 pending 阈值。 / Clean up the pending threshold when the individual's multi-sign registration/administrator change is rejected or the execution fails.
    fn on_internal_proposal_terminal(_proposal_id: u128, _status: u8) -> DispatchResult {
        Ok(())
    }

    /// 分块清理 InternalVotesByTicket。 / Clean up InternalVotesByTicket in blocks.
    /// 返回 `(removed_this_chunk, has_remaining)`。 / Return `(removed_this_chunk, has_remaining)`.
    fn cleanup_internal_votes_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;

    /// 终态清理:删 InternalTallies + InternalThresholdSnapshot(单步完成,小 storage)。 / Final state cleaning: delete InternalTallies + InternalThresholdSnapshot (single-step completion, small storage).
    fn cleanup_internal_terminal(proposal_id: u128);
}

impl InternalCleanupHandler for () {
    fn cleanup_internal_votes_chunk(_proposal_id: u128, _limit: u32) -> CleanupChunkResult {
        (0, false)
    }

    fn cleanup_internal_terminal(_proposal_id: u128) {}
}

/// joint mode 的 chunked cleanup 入口。 / The chunked cleanup entrance of joint mode.
///
/// joint storage(JointVotesByTicket / JointInstitutionTallies / JointVotesByInstitution /
/// JointTallies / ReferendumVotesByCid / ReferendumTallies)
/// 住在 jointvote pallet,engingcore 主 crate 通过本 trait 派发清理。 / Live in jointvote pallet, the main crate of engingcore is distributed and cleaned up through this trait.
pub trait JointCleanupHandler {
    fn cleanup_joint_role_votes_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
    fn cleanup_joint_institution_votes_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
    fn cleanup_joint_institution_tallies_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
    fn cleanup_referendum_votes_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;

    /// 终态清理:删 JointTallies + ReferendumTallies(单步)。 / Final state cleaning: Delete JointTallies + ReferendumTallies (single step).
    fn cleanup_joint_terminal(proposal_id: u128);
}

impl JointCleanupHandler for () {
    fn cleanup_joint_role_votes_chunk(_proposal_id: u128, _limit: u32) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_joint_institution_votes_chunk(_proposal_id: u128, _limit: u32) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_joint_institution_tallies_chunk(
        _proposal_id: u128,
        _limit: u32,
    ) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_referendum_votes_chunk(_proposal_id: u128, _limit: u32) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_joint_terminal(_proposal_id: u128) {}
}

/// 立法投票 mode 的 chunked cleanup 入口。 / The chunked cleanup entrance of legislative voting mode.
/// legislationvote 自有账本（RepresentativeVotesByTicket / RepresentativeTallies / / Legislationvote own ledger (RepresentativeVotesByTicket / RepresentativeTallies /
/// LegReferendumVotesByCid 等）住在 sub-pallet，核心通过本 trait 派发清理。 / LegReferendumVotesByCid, etc.) live in sub-pallet, and the core is cleaned up through this trait distribution.
pub trait LegislationCleanupHandler {
    fn cleanup_legislation_representative_votes_chunk(
        proposal_id: u128,
        limit: u32,
    ) -> CleanupChunkResult;
    fn cleanup_legislation_referendum_votes_chunk(
        proposal_id: u128,
        limit: u32,
    ) -> CleanupChunkResult;

    /// 终态清理：删除代表元数据、法律元数据和各计票小 storage（单步）。 / Final state cleaning: delete representative metadata, legal metadata and each counting small storage (single step).
    fn cleanup_legislation_terminal(proposal_id: u128);
}

impl LegislationCleanupHandler for () {
    fn cleanup_legislation_representative_votes_chunk(
        _proposal_id: u128,
        _limit: u32,
    ) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_legislation_referendum_votes_chunk(
        _proposal_id: u128,
        _limit: u32,
    ) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_legislation_terminal(_proposal_id: u128) {}
}

/// election mode 的 chunked cleanup 入口。 / The chunked cleanup entrance of election mode.
pub trait ElectionCleanupHandler {
    fn cleanup_election_votes_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
    fn cleanup_election_voters_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
    fn cleanup_election_tallies_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;

    /// 终态清理:删 election meta / candidates / results 等小 storage。 / Final state cleaning: delete small storage such as election meta / candidates / results.
    fn cleanup_election_terminal(proposal_id: u128);
}

impl ElectionCleanupHandler for () {
    fn cleanup_election_votes_chunk(_proposal_id: u128, _limit: u32) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_election_voters_chunk(_proposal_id: u128, _limit: u32) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_election_tallies_chunk(_proposal_id: u128, _limit: u32) -> CleanupChunkResult {
        (0, false)
    }
    fn cleanup_election_terminal(_proposal_id: u128) {}
}
