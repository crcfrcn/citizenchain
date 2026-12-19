//! 导出引擎创建、资格查询、业务回调、终结和清理的公开接口。 / The public interface for export engine creation, qualification query, business callback, termination and cleaning.

mod cleanup {
    //! 各投票 mode 的有界分块清理接口。 / The bounded block cleaning interface of each voting mode.

    use frame_support::dispatch::DispatchResult;

    /// 单步分块清理结果。`(removed_count, has_remaining)`。 / Single-step block cleaning results. `(removed_count, has_remaining)`.
    pub type CleanupChunkResult = (u32, bool);

    /// internal mode 的 chunked cleanup 入口。 / The chunked cleanup entrance of internal mode.
    ///
    /// voteengine 主 crate 维护 `PendingProposalCleanups` 状态机,但 internal mode / VoteEngine main crate maintains `PendingProposalCleanups` state machine, but internal mode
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
    /// JointTallies)
    /// 住在 jointvote pallet,voteengine 主 crate 通过本 trait 派发清理。 / Live in jointvote pallet, the main crate of voteengine is distributed and cleaned up through this trait.
    pub trait JointCleanupHandler {
        fn cleanup_joint_role_votes_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
        fn cleanup_joint_institution_votes_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
        fn cleanup_joint_institution_tallies_chunk(proposal_id: u128, limit: u32) -> CleanupChunkResult;
        /// 终态清理:删 JointTallies。 / Final state cleaning: Delete JointTallies.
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
        fn cleanup_joint_terminal(_proposal_id: u128) {}
    }

    /// 立法投票 mode 的 chunked cleanup 入口。 / The chunked cleanup entrance of legislative voting mode.
    /// legislatevote 自有账本（RepresentativeVotesByTicket / RepresentativeTallies / / Legislatevote own ledger (RepresentativeVotesByTicket / RepresentativeTallies /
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
}

mod engines {
    //! 业务模块创建内部或联合投票提案的统一引擎入口。 / The business module creates a unified engine entrance for internal or joint voting proposals.

    use sp_runtime::DispatchError;

    use crate::types::{InstitutionCode, VotePlanOf};

    pub trait JointVoteEngine<AccountId> {
        fn create_joint_proposal_with_data(
            who: AccountId,
            actor_cid_number: sp_std::vec::Vec<u8>,
            vote_plan: VotePlanOf<AccountId>,
            data: sp_std::vec::Vec<u8>,
        ) -> Result<u128, DispatchError>;

        fn create_joint_proposal_with_data_and_object(
            who: AccountId,
            actor_cid_number: sp_std::vec::Vec<u8>,
            vote_plan: VotePlanOf<AccountId>,
            data: sp_std::vec::Vec<u8>,
            object_kind: u8,
            object_data: sp_std::vec::Vec<u8>,
        ) -> Result<u128, DispatchError>;
    }

    impl<AccountId> JointVoteEngine<AccountId> for () {
        fn create_joint_proposal_with_data(
            _who: AccountId,
            _actor_cid_number: sp_std::vec::Vec<u8>,
            _vote_plan: VotePlanOf<AccountId>,
            _data: sp_std::vec::Vec<u8>,
        ) -> Result<u128, DispatchError> {
            Err(DispatchError::Other("JointVoteEngineNotConfigured"))
        }

        fn create_joint_proposal_with_data_and_object(
            _who: AccountId,
            _actor_cid_number: sp_std::vec::Vec<u8>,
            _vote_plan: VotePlanOf<AccountId>,
            _data: sp_std::vec::Vec<u8>,
            _object_kind: u8,
            _object_data: sp_std::vec::Vec<u8>,
        ) -> Result<u128, DispatchError> {
            Err(DispatchError::Other("JointVoteEngineNotConfigured"))
        }
    }

    /// 事项模块接入内部投票时,统一由投票引擎创建提案并返回真实提案 ID。 / When the matter module is connected to the internal voting, the voting engine creates a proposal and returns the real proposal ID.
    ///
    /// 内部投票是所有机构共用的投票程序，不代表所有机构都能发起每一种业务。 / Internal voting is a voting procedure shared by all institutions, which does not mean that all institutions can initiate every business.
    /// 投票引擎负责内部投票模式准入，转账、销毁、密钥变更等具体权限由对应业务模块 / The voting engine is responsible for the internal voting mode access, and the specific permissions such as transfer, destruction, key change, etc. are provided by the corresponding business module.
    /// 校验；只有模式准入与业务权限同时通过，提案才可创建并执行。 / Verification; Only when the mode access and business authority are passed at the same time can the proposal be created and executed.
    ///
    /// 业务模块只能选择“提案语义”，不能传入“本次投票通过阈值”。 / The business module can only select "proposal semantics" and cannot enter the "threshrest to pass this vote".
    /// 阈值读取、快照、计票、自动赞成票与通过/否决判定全部归属投票引擎。 / Threshoreshm reading, snapshots, vote counting, automatic approval votes and approval/veto judgment all belong to the voting engine.
    pub trait InternalVoteEngine<AccountId> {
        /// 创建机构内部提案。机构唯一主体是 CID；具体资产账户仅作为执行上下文。 / Create an internal proposal of the institution. The only subject of the institution is CID; the specific asset account is only used as the execution context.
        fn create_institution_proposal_with_data(
            who: AccountId,
            institution_code: InstitutionCode,
            actor_cid_number: sp_std::vec::Vec<u8>,
            execution_account_id: Option<AccountId>,
            subject_cid_numbers: sp_std::vec::Vec<sp_std::vec::Vec<u8>>,
            vote_plan: VotePlanOf<AccountId>,
            data: sp_std::vec::Vec<u8>,
        ) -> Result<u128, DispatchError>;

        ///
        /// `dynamic_threshold` 是注册后普通业务使用的动态阈值配置，不是本次注册投票阈值。 / `dynamic_threshold` is the dynamic threshold configuration used by ordinary business after registration, not the voting threshold of this registration.
        /// 本次注册投票阈值由投票引擎按 `admins.len()` 写全员通过快照。 / The voting threshold for this registration is written by the voting engine by pressing `admins.len()` to pass the snapshot of all people.
        ///
        /// 本次投票仍使用当前 active 阈值；`new_threshold` 只表示变更执行成功后 / This vote still uses the current active threshold; `new_threshold` only indicates that after the change is successfully executed
        /// 写入投票引擎的下一阶段动态阈值。 / Write the dynamic threshold of the next stage of the voting engine.
        /// 读取机构治理阈值。实现只能从 entity 真源读取，不得在投票引擎另建阈值状态。 / Read the threshold of institutional governance. The realization can only be read from the entity source, and the threshold state cannot be built in the voting engine.
        fn active_institution_threshold(
            _institution_code: InstitutionCode,
            _cid_number: &[u8],
        ) -> Option<u32> {
            None
        }

    }

    impl<AccountId> InternalVoteEngine<AccountId> for () {
        fn create_institution_proposal_with_data(
            _who: AccountId,
            _institution_code: InstitutionCode,
            _actor_cid_number: sp_std::vec::Vec<u8>,
            _execution_account: Option<AccountId>,
            _subject_cid_numbers: sp_std::vec::Vec<sp_std::vec::Vec<u8>>,
            _vote_plan: VotePlanOf<AccountId>,
            _data: sp_std::vec::Vec<u8>,
        ) -> Result<u128, DispatchError> {
            Err(DispatchError::Other("InternalVoteEngineNotConfigured"))
        }
    }
}

mod finalizers {
    //! 核心引擎派发到各投票 mode 的超时终结接口。 / The core engine is distributed to the timeout end interface of each voting mode.

    use frame_support::dispatch::DispatchResult;
    use sp_runtime::DispatchError;

    /// 内部投票超时结算入口,由 internalvote pallet 实现。 / Internal voting timeout settlement entrance is realized by internalvote pallet.
    ///
    /// voteengine 主 crate 的 `finalize_proposal` extrinsic 与 `on_initialize` / `finalize_proposal` extrinsic and `on_initialize` of voteengine main crate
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
    /// 结算机构联合投票阶段。 / Finalize the institutional joint voting stage.
    /// voteengine 主 crate 的 finalize 路径根据 stage 选择派发到这两个 fn。 / The finalize path of voteengine main crate is distributed to these two fn according to the stage selection.
    pub trait JointProposalFinalizer<BlockNumber, AccountId> {
        fn finalize_joint_timeout(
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

    }

    // 立法投票(legislatevote)mode trait(立法与宪法协议) / Legislative vote (legislatevote) mode trait (legislation and constitutional agreement)
    // 核心 voteengine 按 PROPOSAL_KIND_LEGISLATION / STAGE_LEG_* 分发到这些 trait。 / The core voteengine is distributed to these traits according to PROPOSAL_KIND_LEGISLATION / STAGE_LEG_*.
    // 内部/联合/选举投票 sub-pallet 逻辑零改动。 / Internal/joint/election voting sub-pallet logic zero change.
    /// 立法投票超时结算入口。legislatevote sub-pallet 实现。 / Legislative voting timeout settlement entrance. Legislatevote sub-pallet realization.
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

    // 选举投票(citizenvote)mode trait / Election vote mode trait
    // 核心 voteengine 按 PROPOSAL_KIND_ELECTION / STAGE_ELECTION_* 分发到这些 trait。 / The core voteengine is distributed to these traits according to PROPOSAL_KIND_ELECTION / STAGE_ELECTION_*.
    // 职位、任期、候选来源等规则不放在核心,只由 citizenvote 保存运行态快照。 / Rules such as position, term of office, candidate source, etc. are not placed in the core, and only the running state snapshot is saved by citizenvote.
    /// 选举投票超时结算入口。citizenvote sub-pallet 实现。 / Election voting timeout settlement entrance. CitizenVote sub-pallet realization.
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
}

mod providers {
    //! 公民身份、机构人员名册与岗位任职资格的只读提供者。 / A read-only provider of citizenship, institutional personnel roster and job qualifications.

    use crate::types::InstitutionCode;

    /// 公民身份只读接口。投票引擎只能读链上公民身份模块的资格和人口数， / Citizenship read-only interface. The voting engine can only read the qualifications and population of the citizenship module on the chain.
    /// 不再接收注册局链下签发的人口快照或投票凭证。 / No longer receive population snapshots or voting vouchers issued under the registry chain.
    pub trait CitizenIdentityReader<AccountId> {
        /// 从当前签名钱包读取有效、双向一致的人员 CID，包括公民与居民。 / Read valid, two-way consistent personnel CID from the current signature wallet, including citizens and residents.
        fn person_cid(_who: &AccountId) -> Option<crate::types::CidNumber> {
            None
        }

        /// 查询有效人员 CID 的当前签名钱包。 / Query the current signature wallet of the valid person CID.
        fn person_account(_person_cid: &crate::types::CidNumber) -> Option<AccountId> {
            None
        }

        /// 读取 CID↔账户双向绑定、身份状态和 CID 状态全部有效的完整公民主体。 / Read the CID↔account two-way binding, identity status and CID status are all valid complete citizen subjects.
        fn citizen_subject(_who: &AccountId) -> Option<identity::CitizenSubject<AccountId>> {
            None
        }

        /// Checks the registered candidate profile independently of the wallet binding and voting window.
        fn has_registered_candidate(_cid: &crate::types::CidNumber) -> bool {
            false
        }

        fn voting_subject(
            who: &AccountId,
            scope: &identity::PopulationScope,
        ) -> Option<identity::CitizenSubject<AccountId>>;
        fn candidate_subject(
            who: &AccountId,
            scope: &identity::PopulationScope,
        ) -> Option<identity::CitizenSubject<AccountId>>;

        /// 读取投票引擎生成快照所需的四级人口数据；日期未完整推进时必须返回 `None`。 / Read the fourth-level population data required by the voting engine to generate snapshots; `None` must be returned when the date is not fully advanced.
        /// 身份模块不得创建、保存或绑定任何投票快照。 / The identity module shall not create, save or bind any voting snapshots.
        fn population_data(
            scope: &identity::PopulationScope) -> Option<identity::PopulationData> {
            let _ = scope;
            None
        }

        /// 按投票引擎冻结的人口数据验证账户在建案时是否具备投票资格。 / According to the population data frozen by the voting engine, verify whether the account is qualified to vote at the time of building the case.
        fn voting_subject_at(
            _who: &AccountId,
            _population_data: &identity::PopulationData,
        ) -> Option<identity::CitizenSubject<AccountId>> {
            None
        }

        /// FRAME benchmark 专用：写入一个同时具备投票和参选资格的账户， / FRAME benchmark dedicated: write to an account that is qualified to vote and run for election at the same time,
        /// 并同步人口分母。生产调用路径不会调用此函数。 / And synchronize the denominator of the population. The production call path will not call this function.
        #[cfg(feature = "runtime-benchmarks")]
        fn benchmark_seed_identity(_who: &AccountId, _scope: &identity::PopulationScope) {}
    }

    impl<AccountId> CitizenIdentityReader<AccountId> for () {
        fn voting_subject(
            _who: &AccountId,
            _scope: &identity::PopulationScope,
        ) -> Option<identity::CitizenSubject<AccountId>> {
            None
        }

        fn candidate_subject(
            _who: &AccountId,
            _scope: &identity::PopulationScope,
        ) -> Option<identity::CitizenSubject<AccountId>> {
            None
        }
    }

    /// 内部投票只读接口，返回实体的治理阈值及个人多签成员。 / The internal voting read-only interface returns the governance threshold of the entity and the individual multi-signing members.
    pub trait InternalVoteProvider<AccountId> {
        /// 基准专用：写入目标机构的测试岗位任职。 / Benchmark dedicated: written to the test position of the target institution.
        #[cfg(feature = "runtime-benchmarks")]
        fn benchmark_seed_institution_voter(_cid_number: &[u8], _voter: &AccountId) {}

        /// 读取机构治理阈值唯一真源。 / Read the only true source of the institutional governance threshold.
        ///
        /// 阈值属于机构而不是管理员集合或投票引擎；生产实现必须路由到对应 entity / The threshold belongs to the institution, not the administrator set or voting engine; the production implementation must be routed to the corresponding entity.
        /// 模块，投票引擎只在建案时读取并冻结快照。 / Module, the voting engine only reads and freezes snapshots when building a case.
        fn institution_threshold(
            _institution_code: InstitutionCode,
            _cid_number: &[u8],
        ) -> Option<u32> {
            None
        }

        /// 获取机构法定代表人(立法与宪法协议 立法签署人)。 / Obtain the legal representative of the institution (legislation and constitutional agreement, legislative signatory).
        /// 默认 None(个人账户/尚未任命);机构公开事实由 entity 的 `InstitutionInfo` 提供。 / Default None (personal account/not appointed); the institutional disclosure fact is provided by the entity's `InstitutionInfo`.
        fn legal_representative(_cid_number: &[u8]) -> Option<AccountId> {
            None
        }

    }

    impl<AccountId> InternalVoteProvider<AccountId> for () {}

    /// 机构岗位任职快照提供器。 / Snapshot provider for institutional positions.
    ///
    /// 本接口只暴露岗位任职事实，不解释业务权限。业务模块必须在调用投票引擎前通过 / This interface only exposes the facts of the position and does not explain the business authority. The business module must pass before calling the voting engine.
    /// `InstitutionRoleAuthorizationQuery` 完成“CID + 岗位码 + 业务动作”的授权校验。 / `InstitutionRoleAuthorizationQuery` completes the authorization verification of "CID + job code + business action".
    pub trait InstitutionRoleProvider<AccountId> {
        /// 当前签名钱包是否具备指定岗位的有效授权；仅用于建案和当前业务。 / Whether the current signature wallet has the valid authorization of the designated position; it is only used for case construction and current business.
        fn is_active_assignment(cid_number: &[u8], who: &AccountId, role_code: &[u8]) -> bool;

        /// 建案时读取该岗位完整有效人员 CID。 / Read the complete and valid personnel CID of the position when creating the case.
        /// 不得预先排除缺钱包的有效任职，否则会降低原分母；不用于旧提案资格复查。 / The valid position of the missing wallet shall not be excluded in advance, otherwise the original denominator will be reduced; it shall not be used for the qualification review of the old proposal.
        fn active_persons_for_role(cid_number: &[u8], role_code: &[u8])
            -> sp_std::vec::Vec<sp_std::vec::Vec<u8>>;
    }

    impl<AccountId> InstitutionRoleProvider<AccountId> for () {
        fn is_active_assignment(_cid_number: &[u8], _who: &AccountId, _role_code: &[u8]) -> bool {
            false
        }

        fn active_persons_for_role(
            _cid_number: &[u8],
            _role_code: &[u8],
        ) -> sp_std::vec::Vec<sp_std::vec::Vec<u8>> {
            sp_std::vec::Vec::new()
        }
    }
}


pub use crate::callbacks::*;
pub use cleanup::*;
pub use engines::*;
pub use finalizers::*;
pub use providers::*;
