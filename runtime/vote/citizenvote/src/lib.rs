//! 公民公投、普选和现有岗位互选的资格、计票与结算。 / Eligibility, tallying, and settlement for citizen referendums, popular elections, and existing role elections.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod cleanup;
pub mod mutual;
pub mod population;
pub mod popular;
pub mod referendum;
pub mod snapshot;
pub mod tally;
#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
pub mod types;
pub mod weights;

pub use pallet::*;

use frame_support::{ensure, pallet_prelude::DispatchResult};
use frame_system::pallet_prelude::BlockNumberFor;

#[frame_support::pallet]
pub mod pallet {
    use voteengine::InstitutionRoleProvider as _;
    use frame_support::ensure;
    use frame_support::{
        pallet_prelude::*,
        storage::{with_transaction, TransactionOutcome},
        weights::WeightMeter,
        Blake2_128Concat,
    };
    use frame_system::pallet_prelude::*;
    use genesis::core_const::VOTING_DURATION_BLOCKS;
    use sp_runtime::{
        traits::{SaturatedConversion, Saturating},
        DispatchError,
    };
    use sp_std::vec::Vec;

    use crate::types::{
        ElectionMeta, ElectionMode, ElectionTally as ElectionTallyData, ElectionVoter,
        ElectionWinner, PopularElectionVote,
    };
    use crate::weights::WeightInfo;

    pub const MODULE_TAG: &[u8] = b"citizen-vote";

    pub type MaxElectionCandidatesOf<T> = <T as Config>::MaxElectionCandidates;
    pub type CitizenSubjectOf<T> =
        voteengine::CitizenSubject<<T as frame_system::Config>::AccountId>;
    pub type PopularElectionVoteOf<T> = PopularElectionVote<<T as frame_system::Config>::AccountId>;
    pub type ElectionVoterOf<T> = ElectionVoter<<T as frame_system::Config>::AccountId>;
    pub type ElectionWinnerOf<T> = ElectionWinner<<T as frame_system::Config>::AccountId>;

    #[pallet::config]
    pub trait Config: frame_system::Config + voteengine::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        /// 单场选举最大候选人数。 / The maximum number of candidates in a single election.
        #[pallet::constant]
        type MaxElectionCandidates: Get<u32>;

        /// 互选岗位任职读取器；只提供 entity 的有效任职事实，不解释业务权限。 / Inter-selected position service reader; only provide the valid employment facts of the entity, and do not explain the business authority.
        type InstitutionRoleProvider: voteengine::InstitutionRoleProvider<Self::AccountId>;

        /// 选举写票和候选人计票路径的实测权重。 / The actual weight of the election vote writing and the candidate's vote counting path.
        type WeightInfo: crate::weights::WeightInfo;
        /// 投票人数维护只读身份事实。
        type PopulationIdentity: crate::population::PopulationIdentity;
    }

    /// 重新创世直接使用含人口作用域的最终选举元数据布局。 / Re-creation directly uses the layout of the final election metadata including the population scope.
    pub const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 选举机构岗位和运行边界快照。 / Snapshot of election agency posts and running boundaries.
    #[pallet::storage]
    pub type ElectionMetaStore<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, ElectionMeta, OptionQuery>;

    /// 候选人快照。 / Snapshot of candidates.
    #[pallet::storage]
    pub type ElectionCandidates<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        BoundedVec<CitizenSubjectOf<T>, T::MaxElectionCandidates>,
        OptionQuery,
    >;

    /// 普选投票记录：proposal_id + 永久公民 CID → 完整选民和候选主体。 / Universal sufrage voting record: proposal_id + permanent citizen CID → full voters and candidate subjects.
    #[pallet::storage]
    pub type PopularElectionVotesByCid<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        voteengine::types::CidNumber,
        PopularElectionVoteOf<T>,
        OptionQuery,
    >;

    /// 互选投票记录：proposal_id + (CID + 岗位码 + 账户) → candidate。 / Mutual voting record: proposal_id + (CID + job code + account) → candidate.
    #[pallet::storage]
    pub type MutualElectionVotesByTicket<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        voteengine::types::InstitutionVoteTicket,
        CitizenSubjectOf<T>,
        OptionQuery,
    >;

    /// 候选人票数：proposal_id + 永久公民 CID，换绑不得拆分或新增候选人计票。 / Number of candidate votes: proposal_id + permanent citizen CID, no splitting or adding new candidate votes.
    #[pallet::storage]
    pub type ElectionCandidateTallies<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        voteengine::types::CidNumber,
        u32,
        ValueQuery,
    >;

    /// 本场选举已投票人数。 / The number of voters in this election.
    #[pallet::storage]
    pub type ElectionTallyStore<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, ElectionTallyData, ValueQuery>;

    /// 当选结果快照。业务模块只读消费并复核，投票引擎不得直接写入 entity。 / Snapshot of the election results. The business module can only read, consume and review, and the voting engine may not be directly written to entity.
    #[pallet::storage]
    pub type ElectionResults<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        BoundedVec<ElectionWinnerOf<T>, T::MaxElectionCandidates>,
        OptionQuery,
    >;

    /// 公民公投票据：`(proposal_id, 永久公民 CID) → 完整公民主体 + 票值`。 / Citizen referendum: `(proposal_id, permanent citizen CID) → full citizen subject + vote value`.
    ///
    /// 按 CID 而不是账户去重，保证公民更换绑定账户后仍只能投一票。 / By CID instead of account, it is guaranteed that citizens can only vote for one vote after changing the binding account.
    #[pallet::storage]
    pub type ReferendumVotesByCid<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u128,
        Blake2_128Concat,
        voteengine::CidNumber,
        voteengine::CitizenReferendumTicket<T::AccountId>,
        OptionQuery,
    >;

    #[pallet::storage]
    #[pallet::getter(fn referendum_tally)]
    pub type ReferendumTallies<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, voteengine::VoteCountU64, ValueQuery>;

    #[pallet::storage]
    pub type PopulationCounts<T: Config> = StorageMap<
        _, Blake2_128Concat, voteengine::PopulationScope, crate::population::PopulationCount, ValueQuery,
    >;

    #[pallet::storage]
    pub type PopulationFacts<T: Config> = StorageMap<
        _, Blake2_128Concat, voteengine::types::CidNumber, crate::population::PopulationFact, OptionQuery,
    >;

    #[pallet::storage]
    pub type PopulationChanges<T: Config> =
        StorageMap<_, Blake2_128Concat, voteengine::types::CidNumber, (), OptionQuery>;

    #[pallet::storage]
    pub type PopulationTransitions<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, u32, Blake2_128Concat, voteengine::types::CidNumber, (), OptionQuery,
    >;

    /// 统计已处理到的 UTC 日期，以及是否还有待处理的身份变更。
    #[pallet::storage]
    pub type PopulationDate<T: Config> = StorageValue<_, (u32, bool), ValueQuery>;

    #[pallet::storage]
    pub type PopulationScan<T: Config> =
        StorageValue<_, (u32, Option<voteengine::types::CidNumber>), OptionQuery>;

    #[pallet::storage]
    pub type PopulationFaulted<T: Config> = StorageValue<_, bool, ValueQuery>;

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_poll(_: BlockNumberFor<T>, meter: &mut WeightMeter) {
            // 时间戳已写入，独立预算避免人口维护被块尾索引回填抢占。
            meter.consume(Self::maintain_population(meter.remaining()));
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 选举提案已创建。 / The election proposal has been created.
        ElectionCreated {
            proposal_id: u128,
            mode: ElectionMode,
            actor_cid_number: voteengine::types::CidNumber,
            role_code: voteengine::types::RoleCode,
            seat_count: u16,
        },
        /// 选民已投票；选民证据和候选人都保存完整授权主体。 / The voters have voted; the evidence of the voters and the candidates keep the complete authorized subjects.
        ElectionVoteCast {
            proposal_id: u128,
            voter: ElectionVoterOf<T>,
            candidate_subject: CitizenSubjectOf<T>,
        },
        /// 当选结果已生成。 / The election result has been generated.
        ElectionResultReady { proposal_id: u128 },
        /// 因无票或席位边界同票,当前框架拒绝本次结果,等待选举法细化规则。 / Due to no votes or the same vote in the seat boundary, the current framework rejects this result and waits for the election law to refine the rules.
        ElectionRejectedByTieOrNoVotes { proposal_id: u128 },
        /// 联合公投已投出一票。 / One vote has been cast in the joint referendum.
        ReferendumVoteCast {
            proposal_id: u128,
            voter_subject: voteengine::CitizenSubject<T::AccountId>,
            approve: bool,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// entity 目标岗位码为空。 / Entity The target position code is empty.
        EmptyRoleCode,
        /// 候选人快照为空。 / The candidate snapshot is empty.
        EmptyCandidateSnapshot,
        /// 互选岗位有效选民快照为空。 / The snapshot of valid voters in the mutual election position is empty.
        EmptyVoterSnapshot,
        /// 候选人数量超过上限。 / The number of candidates exceeds the upper limit.
        TooManyCandidates,
        /// 候选人快照内重复使用同一永久公民 CID。 / Reuse the same permanent citizen CID in the candidate snapshot.
        DuplicateCandidateCid,
        /// 席位数非法。 / The number of seats is illegal.
        InvalidSeatCount,
        /// 任期快照非法。 / The snapshot of the term of office is illegal.
        InvalidTerm,
        /// 选举元数据缺失。 / The election metadata is missing.
        ElectionMetaMissing,
        /// 调用者不是组织机构管理员。 / The caller is not the administrator of the organization.
        NotOrganizerAdmin,
        /// 投票人不在选民快照内。 / The voter is not in the voter snapshot.
        VoterNotInSnapshot,
        /// 候选人不在候选快照内。 / The candidate is not in the candidate snapshot.
        CandidateNotInSnapshot,
        /// 普选选民不具备 identity 投票资格。 / Universal voters are not eligible for identity voting.
        VoterNotEligible,
        /// 候选人 CID、当前账户与竞选身份未形成 identity 认可的完整主体。 / Candidate CID, current account and campaign identity have not formed a complete subject of identity recognition.
        CandidateSubjectInvalid,
        /// 选举缺少与模式匹配的资格作用域。 / The election lacks the qualification scope that matches the pattern.
        ElectionScopeMissing,
        /// 选举计划与模式、机构岗位主体不一致。 / The election plan is inconsistent with the model and the main body of the institutional position.
        InvalidVotePlan,
        /// 发起和拟任职机构无法从唯一 actor CID 解析。 / The initiating and in-service institutions cannot be analyzed from the unique actor CID.
        InvalidInstitutionCid,
        /// 公民公投的有效人口快照缺失或为空。 / The referendum has no nonempty voter snapshot.
        CitizenEligibleTotalNotSet,
        /// 签名账户不属于快照中的合格公民。 / The signer is ineligible under the citizen snapshot.
        CitizenNotEligible,
        /// 本案已使用全部冻结票权。 / All referendum voting rights have been used.
        ReferendumSnapshotExhausted,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 公民按冻结资格对公投投票。 / Cast a referendum vote using frozen citizen eligibility.
        #[pallet::call_index(4)]
        #[pallet::weight(<T as Config>::WeightInfo::cast_referendum())]
        pub fn cast_referendum(origin: OriginFor<T>, proposal_id: u128, approve: bool) -> DispatchResult {
            Self::do_referendum_vote(ensure_signed(origin)?, proposal_id, approve)
        }

        /// 普选投票。 / Universal vote.
        #[pallet::call_index(2)]
        #[pallet::weight(<T as Config>::WeightInfo::cast_popular_vote(
            ElectionCandidates::<T>::get(*proposal_id)
                .map(|items| items.len() as u32)
                .unwrap_or_default()
        ))]
        pub fn cast_popular_vote(
            origin: OriginFor<T>,
            proposal_id: u128,
            candidate_subject: CitizenSubjectOf<T>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_cast_popular_vote(who, proposal_id, candidate_subject)
        }

        /// 互选投票。 / Vote for each other.
        #[pallet::call_index(3)]
        #[pallet::weight(<T as Config>::WeightInfo::cast_mutual_vote(
            ElectionCandidates::<T>::get(*proposal_id)
                .map(|items| items.len() as u32)
                .unwrap_or_default()
        ).saturating_add(voteengine::Pallet::<T>::frozen_vote_weight()
        ))]
        pub fn cast_mutual_vote(
            origin: OriginFor<T>,
            proposal_id: u128,
            voter_role_code: voteengine::types::RoleCode,
            candidate_subject: CitizenSubjectOf<T>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_cast_mutual_vote(who, proposal_id, voter_role_code, candidate_subject)
        }
    }

    impl<T: Config> Pallet<T> {
        fn stage_duration() -> BlockNumberFor<T> {
            (VOTING_DURATION_BLOCKS as u64).saturated_into()
        }

        fn resolve_subject_cid_numbers(
            actor_cid_number: &voteengine::types::CidNumber,
            vote_plan: &voteengine::types::VotePlanOf<T::AccountId>,
        ) -> Result<voteengine::types::ProposalSubjectCidNumbers, DispatchError> {
            let mut raw = Vec::from([actor_cid_number.to_vec()]);
            for subject in &vote_plan.voter_subjects {
                if let voteengine::types::AuthorizationSubject::Institution(role) = subject {
                    raw.push(role.cid_number.to_vec());
                }
            }
            voteengine::Pallet::<T>::bound_subject_cid_numbers(raw)
        }

        #[allow(clippy::too_many_arguments)]
        pub(crate) fn do_create_election(
            who: T::AccountId,
            vote_plan: voteengine::types::VotePlanOf<T::AccountId>,
            mode: ElectionMode,
            actor_cid_number: voteengine::types::CidNumber,
            role_code: voteengine::types::RoleCode,
            seat_count: u16,
            term_start: u32,
            term_end: u32,
            population_scope: Option<voteengine::PopulationScope>,
            candidates: Vec<CitizenSubjectOf<T>>,
        ) -> Result<u128, DispatchError> {
            ensure!(!role_code.is_empty(), Error::<T>::EmptyRoleCode);
            ensure!(seat_count > 0, Error::<T>::InvalidSeatCount);
            ensure!(term_start <= term_end, Error::<T>::InvalidTerm);
            let actor_code = voteengine::types::institution_code_from_cid_number(
                core::str::from_utf8(actor_cid_number.as_slice())
                    .map_err(|_| Error::<T>::InvalidInstitutionCid)?,
            )
            .ok_or(Error::<T>::InvalidInstitutionCid)?;
            ensure!(
                vote_plan.voting_engine == voteengine::types::VotingEngineKind::Citizen,
                Error::<T>::InvalidVotePlan
            );
            let proposer_role = match &vote_plan.proposer_subject {
                voteengine::types::AuthorizationSubject::Institution(role) => role,
                voteengine::types::AuthorizationSubject::PersonalMultisig(_) => {
                    return Err(Error::<T>::InvalidVotePlan.into())
                }
            };
            ensure!(
                proposer_role.cid_number == actor_cid_number
                    && T::InstitutionRoleProvider::is_active_assignment(
                        actor_cid_number.as_slice(),
                        &who,
                        proposer_role.role_code.as_slice(),
                    ),
                Error::<T>::NotOrganizerAdmin
            );

            let candidate_scope = match (mode, population_scope.as_ref()) {
                (ElectionMode::Popular, Some(scope)) => {
                    ensure!(
                        vote_plan.voter_subjects.is_empty(),
                        Error::<T>::InvalidVotePlan
                    );
                    scope.clone()
                }
                (ElectionMode::Mutual, None) => {
                    ensure!(
                        !vote_plan.voter_subjects.is_empty()
                            && vote_plan.voter_subjects.iter().all(|subject| matches!(
                                subject,
                                voteengine::types::AuthorizationSubject::Institution(role)
                                    if role.cid_number == actor_cid_number
                            )),
                        Error::<T>::InvalidVotePlan
                    );
                    voteengine::PopulationScope::Country
                }
                _ => return Err(Error::<T>::ElectionScopeMissing.into()),
            };
            let bounded_candidates = Self::bounded_candidates(candidates, &candidate_scope)?;
            ensure!(
                usize::from(seat_count) <= bounded_candidates.len(),
                Error::<T>::InvalidSeatCount
            );

            let now = frame_system::Pallet::<T>::block_number();
            let end = now.saturating_add(Self::stage_duration());
            let stage = mode.stage();
            let subject_cid_numbers =
                Self::resolve_subject_cid_numbers(&actor_cid_number, &vote_plan)?;
            let proposal_owner = vote_plan.proposal_owner.to_vec();
            let proposal = voteengine::Proposal {
                kind: voteengine::PROPOSAL_KIND_ELECTION,
                stage,
                status: voteengine::STATUS_VOTING,
                internal_code: Some(actor_code),
                actor_cid_number: Some(actor_cid_number.clone()),
                execution_account_id: None,
                subject_cid_numbers,
                start: now,
                end,
            };
            let meta = ElectionMeta {
                mode,
                population_scope: population_scope.clone(),
                actor_cid_number: actor_cid_number.clone(),
                role_code: role_code.clone(),
                seat_count,
                term_start,
                term_end,
            };

            let result = with_transaction(|| {
                let id = match voteengine::Pallet::<T>::allocate_proposal_id() {
                    Ok(id) => id,
                    Err(err) => return TransactionOutcome::Rollback(Err(err)),
                };
                if let Err(err) =
                    voteengine::limit::try_add_active_proposals::<T>(proposal.subject_keys(), id)
                {
                    return TransactionOutcome::Rollback(Err(err));
                }
                voteengine::pallet::Proposals::<T>::insert(id, proposal);
                ElectionMetaStore::<T>::insert(id, meta);
                ElectionCandidates::<T>::insert(id, bounded_candidates.clone());
                ElectionTallyStore::<T>::insert(id, crate::types::ElectionTally::default());
                if mode == ElectionMode::Mutual {
                    for subject in &vote_plan.voter_subjects {
                        let voteengine::types::AuthorizationSubject::Institution(role) = subject
                        else {
                            return TransactionOutcome::Rollback(Err(
                                Error::<T>::InvalidVotePlan.into()
                            ));
                        };
                        let voters = T::InstitutionRoleProvider::active_persons_for_role(
                            role.cid_number.as_slice(),
                            role.role_code.as_slice(),
                        );
                        if let Err(err) = voteengine::Pallet::<T>::snapshot_role_voters(
                            id,
                            subject.clone(),
                            voters,
                        ) {
                            return TransactionOutcome::Rollback(Err(err));
                        }
                    }
                }
                if let Some(scope) = population_scope.as_ref() {
                    match voteengine::Pallet::<T>::create_population_snapshot(id, scope) {
                        Ok(0) => {
                            return TransactionOutcome::Rollback(Err(
                                Error::<T>::EmptyVoterSnapshot.into(),
                            ))
                        }
                        Ok(_) => {}
                        Err(err) => return TransactionOutcome::Rollback(Err(err)),
                    }
                }
                // VotePlan 必须先于 ProposalOwner 绑定；随后登记业务数据时再校验 owner 一致。 / VotePlan must be bound to the ProposalOwner first; then check the owner consistency when registering the business data.
                if let Err(err) = voteengine::Pallet::<T>::bind_vote_plan(id, vote_plan) {
                    return TransactionOutcome::Rollback(Err(err));
                }
                if let Err(err) = voteengine::Pallet::<T>::register_proposal_data(
                    id,
                    proposal_owner.as_slice(),
                    Vec::new(),
                    now,
                ) {
                    return TransactionOutcome::Rollback(Err(err));
                }
                if let Err(err) = voteengine::Pallet::<T>::schedule_proposal_expiry(id, end) {
                    return TransactionOutcome::Rollback(Err(err));
                }
                voteengine::Pallet::<T>::emit_proposal_created(
                    id,
                    voteengine::PROPOSAL_KIND_ELECTION,
                    stage,
                    end,
                );
                Self::deposit_event(Event::<T>::ElectionCreated {
                    proposal_id: id,
                    mode,
                    actor_cid_number,
                    role_code,
                    seat_count,
                });
                TransactionOutcome::Commit(Ok(id))
            });
            result
        }

        pub(crate) fn do_cast_election_vote(
            who: T::AccountId,
            proposal_id: u128,
            expected_stage: u8,
            voter_role_code: Option<voteengine::types::RoleCode>,
            candidate_subject: CitizenSubjectOf<T>,
        ) -> DispatchResult {
            let proposal = voteengine::Pallet::<T>::ensure_open_proposal(proposal_id)?;
            ensure!(
                proposal.kind == voteengine::PROPOSAL_KIND_ELECTION,
                voteengine::Error::<T>::InvalidProposalKind
            );
            ensure!(
                proposal.stage == expected_stage,
                voteengine::Error::<T>::InvalidProposalStage
            );
            ensure!(
                Self::candidate_exists(proposal_id, &candidate_subject),
                Error::<T>::CandidateNotInSnapshot
            );
            let voter = if expected_stage == voteengine::STAGE_ELECTION_POPULAR {
                ensure!(voter_role_code.is_none(), Error::<T>::VoterNotInSnapshot);
                let voter_subject =
                    voteengine::Pallet::<T>::voting_subject_at_population_snapshot(
                        proposal_id,
                        &who,
                    )
                    .ok_or(Error::<T>::VoterNotEligible)?;
                ensure!(
                    !PopularElectionVotesByCid::<T>::contains_key(
                        proposal_id,
                        &voter_subject.cid_number,
                    ),
                    voteengine::Error::<T>::AlreadyVoted
                );
                PopularElectionVotesByCid::<T>::insert(
                    proposal_id,
                    &voter_subject.cid_number,
                    PopularElectionVote {
                        voter_subject: voter_subject.clone(),
                        candidate_subject: candidate_subject.clone(),
                    },
                );
                ElectionVoter::Citizen(voter_subject)
            } else {
                let role_code = voter_role_code.ok_or(Error::<T>::VoterNotInSnapshot)?;
                let actor_cid_number = ElectionMetaStore::<T>::get(proposal_id)
                    .ok_or(Error::<T>::ElectionMetaMissing)?
                    .actor_cid_number;
                let role_subject = voteengine::types::RoleSubject {
                    cid_number: actor_cid_number,
                    role_code,
                };
                let subject =
                    voteengine::types::AuthorizationSubject::Institution(role_subject.clone());
                ensure!(
                    voteengine::Pallet::<T>::is_subject_voter_in_snapshot(
                        proposal_id,
                        subject.clone(),
                        &who,
                    ),
                    Error::<T>::VoterNotInSnapshot
                );
                // 按该提案冻结的实际钱包去重，版本取自同一不可变快照，不能继承或重置旧票。 / The actual wallet frozen by the proposal is removed. The version is taken from the same immumable snapshot, and the old ticket cannot be inherited or reset.
                let person_cid =
                    voteengine::Pallet::<T>::resolve_snapshot_voter(proposal_id, &subject, &who)
                        .ok_or(voteengine::Error::<T>::NoPermission)?;
                let ticket = voteengine::types::InstitutionVoteTicket {
                    role_subject,
                    person_cid,
                };
                ensure!(
                    !MutualElectionVotesByTicket::<T>::contains_key(proposal_id, &ticket),
                    voteengine::Error::<T>::AlreadyVoted
                );
                MutualElectionVotesByTicket::<T>::insert(proposal_id, &ticket, &candidate_subject);
                ElectionVoter::Institution(ticket)
            };
            ElectionCandidateTallies::<T>::mutate(
                proposal_id,
                &candidate_subject.cid_number,
                |votes| {
                    *votes = votes.saturating_add(1);
                },
            );
            let tally = ElectionTallyStore::<T>::mutate(proposal_id, |t| {
                t.casted = t.casted.saturating_add(1);
                *t
            });
            Self::deposit_event(Event::<T>::ElectionVoteCast {
                proposal_id,
                voter,
                candidate_subject,
            });

            let eligible_total = if expected_stage == voteengine::STAGE_ELECTION_POPULAR {
                voteengine::Pallet::<T>::population_eligible_total_of(proposal_id)
                    .ok_or(Error::<T>::EmptyVoterSnapshot)?
            } else {
                let actor_cid_number = ElectionMetaStore::<T>::get(proposal_id)
                    .ok_or(Error::<T>::ElectionMetaMissing)?
                    .actor_cid_number;
                u64::from(
                    voteengine::Pallet::<T>::institution_ticket_count(
                        proposal_id,
                        actor_cid_number,
                    )
                    .ok_or(Error::<T>::EmptyVoterSnapshot)?,
                )
            };
            if u64::from(tally.casted) >= eligible_total {
                Self::finalize_election_result(proposal_id)?;
            }
            Ok(())
        }
    }
}

impl<T: pallet::Config> voteengine::ElectionProposalFinalizer<BlockNumberFor<T>, T::AccountId>
    for pallet::Pallet<T>
{
    fn finalize_election_popular_timeout(
        proposal: &voteengine::Proposal<BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            frame_system::Pallet::<T>::block_number() > proposal.end,
            voteengine::Error::<T>::VoteNotExpired
        );
        pallet::Pallet::<T>::finalize_election_result(proposal_id)
    }

    fn finalize_election_mutual_timeout(
        proposal: &voteengine::Proposal<BlockNumberFor<T>, T::AccountId>,
        proposal_id: u128,
    ) -> DispatchResult {
        ensure!(
            frame_system::Pallet::<T>::block_number() > proposal.end,
            voteengine::Error::<T>::VoteNotExpired
        );
        pallet::Pallet::<T>::finalize_election_result(proposal_id)
    }
}

impl<T: pallet::Config> voteengine::CitizenVoteResultCallback for pallet::Pallet<T> {
    fn on_election_vote_finalized(
        vote_proposal_id: u128,
        approved: bool,
    ) -> Result<voteengine::ProposalExecutionOutcome, sp_runtime::DispatchError> {
        if !pallet::ElectionMetaStore::<T>::contains_key(vote_proposal_id) {
            return Ok(voteengine::ProposalExecutionOutcome::Ignored);
        }
        if approved && !pallet::ElectionResults::<T>::contains_key(vote_proposal_id) {
            return Ok(voteengine::ProposalExecutionOutcome::FatalFailed);
        }
        // 这里只确认投票引擎已形成完整结果快照。候选资格、目标岗位、席位、任期和 / It is only confirmed here that the voting engine has formed a complete snapshot of the results. Candidate qualifications, target positions, seats, term of office and
        // 结果写回都属于创建提案的具体选举业务模块；未经业务复核不得写 entity。 / As a result, it belongs to the specific election business module for creating the proposal; entity shall not be written without business review.
        Ok(voteengine::ProposalExecutionOutcome::Executed)
    }
}
