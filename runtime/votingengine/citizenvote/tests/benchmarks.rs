//! 基准测量最后一票的选举终结及各类有界清理。 / Benchmark measurement of the end of the election of the last vote and all kinds of boundary cleaning.

#![cfg(feature = "runtime-benchmarks")]

/// 清理基准只需有界且互异的票据键，无须配置身份。 / The cleaning benchmark only needs a bounded and different ticket key, and there is no need to configure the identity.
fn cleanup_cid(index: u32) -> engingcore::types::CidNumber {
    let mut bytes = sp_runtime::sp_std::vec![b'C'; 32];
    bytes[..4].copy_from_slice(&index.to_le_bytes());
    bytes.try_into().expect("清理基准 CID 键长度")
}

use engingcore::{CitizenIdentityReader, InternalVoteProvider};
use frame_benchmarking::v2::*;
use frame_system::RawOrigin;
use sp_runtime::traits::SaturatedConversion;

use crate::{
    pallet::{
        Config, ElectionCandidates, ElectionMetaStore, ElectionResults, ElectionTallyStore, Pallet, ReferendumVotesByCid,
    },
    types::{ElectionMeta, ElectionMode, ElectionTally},
    Call,
};

fn setup_election<T: Config>(
    c: u32,
    mode: ElectionMode,
) -> (u128, T::AccountId, engingcore::CitizenSubject<T::AccountId>) {
    let proposal_id = 0u128;
    // 互选入口会按当前机构管理员真源解析签名账户，不能使用任意 benchmark 账户。 / The mutual selection entrance will parse the signature account according to the true source of the current institutional administrator, and any benchmark account cannot be used.
    // fresh spec 中 NRC 第一个在册管理员同时适用于普选夹具。 / The first registered administrator of NRC in fresh spec is also applicable to general selection fixtures.
    let voter = frame_benchmarking::account(
        genesis::cid::country::country_cb::COUNTRY_CB[0].cid_number, 0, 0,
    );
    let actor_cid_number: engingcore::CidNumber = genesis::cid::country::country_cb::COUNTRY_CB[0]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("NRC CID fits runtime bound");
    let scope = engingcore::PopulationScope::Country;
    let candidate_accounts: sp_std::vec::Vec<T::AccountId> =
        (0..c).map(|index| account("candidate", index, 0)).collect();
    let candidates: sp_std::vec::Vec<engingcore::CitizenSubject<T::AccountId>> = candidate_accounts
        .iter()
        .map(|candidate| {
            <T as engingcore::Config>::CitizenIdentityReader::benchmark_seed_identity(
                candidate, &scope,
            );
            <T as engingcore::Config>::CitizenIdentityReader::candidate_subject(candidate, &scope)
                .expect("benchmark candidate has a valid candidate identity")
        })
        .collect();
    let selected = candidates[0].clone();
    let bounded: frame_support::BoundedVec<
        engingcore::CitizenSubject<T::AccountId>,
        T::MaxElectionCandidates,
    > = candidates
        .try_into()
        .expect("runtime candidate bound covers benchmark range");
    let now = 1u32.saturated_into();
    frame_system::Pallet::<T>::set_block_number(now);
    engingcore::pallet::Proposals::<T>::insert(
        proposal_id,
        engingcore::Proposal {
            kind: engingcore::PROPOSAL_KIND_ELECTION,
            stage: mode.stage(),
            status: engingcore::STATUS_VOTING,
            internal_code: None,
            actor_cid_number: Some(actor_cid_number.clone()),
            execution_account_id: None,
            subject_cid_numbers: Default::default(),
            start: now,
            end: 2u32.saturated_into(),
        },
    );
    ElectionMetaStore::<T>::insert(
        proposal_id,
        ElectionMeta {
            mode,
            population_scope: (mode == ElectionMode::Popular)
                .then_some(engingcore::PopulationScope::Country),
            actor_cid_number: actor_cid_number.clone(),
            role_code: b"BENCHMARK_TARGET"
                .to_vec()
                .try_into()
                .expect("benchmark target role code"),
            seat_count: 1,
            term_start: 0,
            term_end: 1,
        },
    );
    ElectionCandidates::<T>::insert(proposal_id, bounded);
    if mode == ElectionMode::Popular {
        <T as engingcore::Config>::CitizenIdentityReader::benchmark_seed_identity(&voter, &scope);
        let mut population_data =
            <T as engingcore::Config>::CitizenIdentityReader::population_data(&scope)
                .expect("benchmark population data is ready");
        // 本用例只压测最后一票终结路径；候选身份不属于本场选民分母。 / This use case only tests the final path of the last vote; the candidate's identity does not belong to the denominator of this voter.
        population_data.eligible_total = 1;
        engingcore::ProposalPopulationSnapshots::<T>::insert(
            proposal_id,
            engingcore::ProposalPopulationSnapshot {
                population_data,
                created_at: now,
            },
        );
    } else {
        <T as engingcore::Config>::InternalVoteProvider::benchmark_seed_institution_voter(
            actor_cid_number.as_slice(),
            &voter,
        );
        let subject = engingcore::AuthorizationSubject::Institution(entitybase::RoleSubject {
            cid_number: actor_cid_number,
            role_code: b"BENCHMARK_MEMBER"
                .to_vec()
                .try_into()
                .expect("benchmark role code"),
        });
        engingcore::Pallet::<T>::snapshot_role_voters(
            proposal_id,
            subject.clone(),
            sp_runtime::sp_std::vec![T::CitizenIdentityReader::person_cid(&voter).expect("基准选民身份").into_inner()],
        )
        .expect("benchmark mutual role snapshot");
        assert!(
            engingcore::Pallet::<T>::is_subject_voter_in_snapshot(proposal_id, subject, &voter,),
            "benchmark mutual voter must pass the production snapshot resolver"
        );
    }
    ElectionTallyStore::<T>::insert(proposal_id, ElectionTally::default());
    (proposal_id, voter, selected)
}

fn setup_referendum<T: Config>(
    stage: u8,
) -> (
    u128,
    engingcore::Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
) {
    let proposal_id = 0u128;
    let nrc = &genesis::cid::country::country_cb::COUNTRY_CB[0];
    let now = 1u32.saturated_into();
    frame_system::Pallet::<T>::set_block_number(now);
    let proposal = engingcore::Proposal {
        kind: engingcore::PROPOSAL_KIND_JOINT,
        stage,
        status: engingcore::STATUS_VOTING,
        internal_code: None,
        actor_cid_number: Some(
            nrc.cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("NRC CID fits"),
        ),
        execution_account_id: None,
        subject_cid_numbers: Default::default(),
        start: 0u32.saturated_into(),
        end: 2u32.saturated_into(),
    };
    engingcore::pallet::Proposals::<T>::insert(proposal_id, proposal.clone());
    (proposal_id, proposal)
}

#[benchmarks]
mod benchmarks {
    use super::*;

    #[benchmark]
    fn cast_referendum() {
        let (proposal_id, _) = setup_referendum::<T>(engingcore::STAGE_REFERENDUM);
        let voter: T::AccountId = account("citizen", 0, 0);
        let scope = engingcore::PopulationScope::Country;
        <T as engingcore::Config>::CitizenIdentityReader::benchmark_seed_identity(&voter, &scope);
        let voter_subject =
            <T as engingcore::Config>::CitizenIdentityReader::voting_subject(&voter, &scope)
                .expect("benchmark citizen subject should exist");
        engingcore::Pallet::<T>::create_population_snapshot(proposal_id, &scope)
            .expect("benchmark proposal should create population snapshot");

        #[extrinsic_call]
        _(RawOrigin::Signed(voter.clone()), proposal_id, true);

        assert!(ReferendumVotesByCid::<T>::contains_key(
            proposal_id,
            voter_subject.cid_number
        ));
    }

    #[benchmark]
    fn finalize_referendum_timeout() {
        let (proposal_id, proposal) = setup_referendum::<T>(engingcore::STAGE_REFERENDUM);
        let population_seed: T::AccountId = account("population", 0, 0);
        <T as engingcore::Config>::CitizenIdentityReader::benchmark_seed_identity(
            &population_seed,
            &engingcore::PopulationScope::Country,
        );
        engingcore::Pallet::<T>::create_population_snapshot(
            proposal_id,
            &engingcore::PopulationScope::Country,
        )
        .expect("joint proposal population snapshot");
        frame_system::Pallet::<T>::set_block_number(3u32.saturated_into());

        #[block]
        {
            Pallet::<T>::do_finalize_referendum_timeout(&proposal, proposal_id)
                .expect("expired referendum finalizes");
        }

        assert_eq!(
            engingcore::pallet::Proposals::<T>::get(proposal_id).map(|item| item.status),
            Some(engingcore::STATUS_REJECTED)
        );
    }

    #[benchmark]
    fn cleanup_referendum(n: Linear<1, 256>) {
        for i in 0..=n {
            ReferendumVotesByCid::<T>::insert(
                0u128, cleanup_cid(i),
                benchmark_value::<engingcore::CitizenReferendumTicket<T::AccountId>>(),
            );
        }
        #[block]
        {
            assert_eq!(<Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId,
            >>::cleanup_citizen_referendum(0, n), Some(true));
        }
    }

    #[benchmark]
    fn cast_popular_vote(c: Linear<1, 256>) {
        let (proposal_id, voter, candidate) = setup_election::<T>(c, ElectionMode::Popular);

        #[extrinsic_call]
        _(RawOrigin::Signed(voter), proposal_id, candidate);

        assert!(ElectionResults::<T>::contains_key(proposal_id));
    }

    #[benchmark]
    fn cast_mutual_vote(c: Linear<1, 256>) {
        let (proposal_id, voter, candidate) = setup_election::<T>(c, ElectionMode::Mutual);

        #[extrinsic_call]
        _(
            RawOrigin::Signed(voter),
            proposal_id,
            b"BENCHMARK_MEMBER"
                .to_vec()
                .try_into()
                .expect("benchmark role code"),
            candidate,
        );

        assert!(ElectionResults::<T>::contains_key(proposal_id));
    }
    #[benchmark]
    fn cleanup_popular(n: Linear<1, 256>) {
        for i in 0..=n {
            let mut bytes = sp_runtime::sp_std::vec![b'C';32];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            let cid: engingcore::CidNumber = bytes.try_into().unwrap();
            let _ticket = engingcore::InstitutionVoteTicket {
                role_subject: engingcore::RoleSubject {
                    cid_number: cid.clone(),
                    role_code: sp_runtime::sp_std::vec![b'R';64].try_into().unwrap(),
                },
                person_cid: cleanup_cid(i),
            };
            crate::PopularElectionVotesByCid::<T>::insert(
                0u128,
                cid,
                benchmark_value::<crate::types::PopularElectionVote<T::AccountId>>(),
            );
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(engingcore::PROPOSAL_KIND_ELECTION, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_mutual(n: Linear<1, 256>) {
        for i in 0..=n {
            let mut bytes = sp_runtime::sp_std::vec![b'C';32];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            let cid: engingcore::CidNumber = bytes.try_into().unwrap();
            let _ticket = engingcore::InstitutionVoteTicket {
                role_subject: engingcore::RoleSubject {
                    cid_number: cid.clone(),
                    role_code: sp_runtime::sp_std::vec![b'R';64].try_into().unwrap(),
                },
                person_cid: cleanup_cid(i),
            };
            crate::MutualElectionVotesByTicket::<T>::insert(
                0u128,
                _ticket,
                benchmark_value::<engingcore::CitizenSubject<T::AccountId>>(),
            );
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(engingcore::PROPOSAL_KIND_ELECTION, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_tallies(n: Linear<1, 256>) {
        for i in 0..=n {
            let mut bytes = sp_runtime::sp_std::vec![b'C';32];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            let cid: engingcore::CidNumber = bytes.try_into().unwrap();
            let _ticket = engingcore::InstitutionVoteTicket {
                role_subject: engingcore::RoleSubject {
                    cid_number: cid.clone(),
                    role_code: sp_runtime::sp_std::vec![b'R';64].try_into().unwrap(),
                },
                person_cid: cleanup_cid(i),
            };
            crate::ElectionCandidateTallies::<T>::insert(0u128, cid, 1u32);
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(engingcore::PROPOSAL_KIND_ELECTION, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_terminal() {
        crate::ElectionMetaStore::<T>::insert(
            0u128,
            benchmark_value::<crate::types::ElectionMeta>(),
        );
        crate::ElectionCandidates::<T>::insert(
            0u128,
            frame_support::BoundedVec::<
                engingcore::CitizenSubject<T::AccountId>,
                T::MaxElectionCandidates,
            >::default(),
        );
        crate::ElectionResults::<T>::insert(
            0u128,
            frame_support::BoundedVec::<
                crate::types::ElectionWinner<T::AccountId>,
                T::MaxElectionCandidates,
            >::default(),
        );
        #[block]
        {
            assert!(<Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_terminal(engingcore::PROPOSAL_KIND_ELECTION, 0)
            .is_some());
        }
    }
}

// 清理阶段只消费键和值；计时区间始终执行所属真实清理路由。 / The cleaning stage only consumes keys and values; the timing interval always executes the real cleaning route to which it belongs.
fn benchmark_value<V: codec::Decode>() -> V {
    V::decode(&mut sp_runtime::traits::TrailingZeroInput::zeroes()).expect("基准类型必须可构造")
}
