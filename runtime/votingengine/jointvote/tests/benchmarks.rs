//! 基准测量联合投票机构终票、公投写票和两类超时。 / Benchmark measurement of the final vote of the joint voting body, referendum writing and two types of timeout.

#![cfg(feature = "runtime-benchmarks")]

/// 清理基准只需有界且互异的票据键，无须配置身份。 / The cleaning benchmark only needs a bounded and different ticket key, and there is no need to configure the identity.
fn cleanup_cid(index: u32) -> engingcore::types::CidNumber {
    let mut bytes = sp_runtime::sp_std::vec![b'C'; 32];
    bytes[..4].copy_from_slice(&index.to_le_bytes());
    bytes.try_into().expect("清理基准 CID 键长度")
}

use frame_benchmarking::v2::*;
use frame_system::RawOrigin;
use sp_runtime::traits::SaturatedConversion;
use engingcore::CitizenIdentityReader;

use crate::pallet::{
    Config, JointInstitutionTallies, JointVotesByInstitution, Pallet, ReferendumVotesByCid,
};
use crate::Call;



fn setup_proposal<T: Config>(
    stage: u8,
) -> (
    u128,
    engingcore::Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
) {
    let proposal_id = 0u128;
    let nrc = &primitives::cid::country::country_cb::COUNTRY_CB[0];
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
    fn cast_role_vote() {
        let (proposal_id, _) = setup_proposal::<T>(engingcore::STAGE_JOINT);
        let entry = &primitives::cid::country::country_cb::COUNTRY_CB[0];
        let actor_cid_number: engingcore::CidNumber = entry
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NRC CID fits runtime bound");
        let voter: T::AccountId = frame_benchmarking::account(entry.cid_number, 0, 0);
        let voter_role_code: engingcore::RoleCode =
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits");
        engingcore::Pallet::<T>::snapshot_role_voters(
            proposal_id,
            engingcore::AuthorizationSubject::Institution(engingcore::RoleSubject {
                cid_number: actor_cid_number.clone(),
                role_code: voter_role_code.clone(),
            }),
            (0..primitives::count_const::NRC_COMMITTEE_SEATS).map(|index| {
                let voter: T::AccountId = frame_benchmarking::account(entry.cid_number, index, 0);
                T::CitizenIdentityReader::benchmark_seed_identity(&voter, &engingcore::PopulationScope::Country);
                T::CitizenIdentityReader::person_cid(&voter).expect("基准选民身份").into_inner()
            }).collect(),
        )
        .expect("NRC role snapshot");
        let threshold =
            engingcore::fixed_governance_pass_threshold(&engingcore::NRC).expect("NRC threshold");
        JointInstitutionTallies::<T>::insert(
            proposal_id,
            &actor_cid_number,
            engingcore::VoteCountU32 {
                yes: threshold.saturating_sub(1),
                no: 0,
            },
        );

        #[extrinsic_call]
        _(
            RawOrigin::Signed(voter),
            proposal_id,
            actor_cid_number.clone(),
            voter_role_code,
            true,
        );

        assert!(JointVotesByInstitution::<T>::contains_key(
            proposal_id,
            actor_cid_number
        ));
    }

    #[benchmark]
    fn cast_referendum() {
        let (proposal_id, _) = setup_proposal::<T>(engingcore::STAGE_REFERENDUM);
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
    fn finalize_joint_timeout() {
        let (proposal_id, proposal) = setup_proposal::<T>(engingcore::STAGE_JOINT);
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
            Pallet::<T>::do_finalize_joint_timeout(&proposal, proposal_id)
                .expect("expired joint stage advances");
        }

        assert_eq!(
            engingcore::pallet::Proposals::<T>::get(proposal_id).map(|item| item.stage),
            Some(engingcore::STAGE_REFERENDUM)
        );
    }

    #[benchmark]
    fn finalize_jointreferendum_timeout() {
        let (proposal_id, proposal) = setup_proposal::<T>(engingcore::STAGE_REFERENDUM);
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
            Pallet::<T>::do_finalize_jointreferendum_timeout(&proposal, proposal_id)
                .expect("expired referendum finalizes");
        }

        assert_eq!(
            engingcore::pallet::Proposals::<T>::get(proposal_id).map(|item| item.status),
            Some(engingcore::STATUS_REJECTED)
        );
    }
    #[benchmark]
    fn cleanup_votes(n: Linear<1, 256>) {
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
            crate::JointVotesByTicket::<T>::insert(0u128, _ticket, true);
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(engingcore::PROPOSAL_KIND_JOINT, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_institutions(n: Linear<1, 256>) {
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
            crate::JointVotesByInstitution::<T>::insert(0u128, cid, true);
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(engingcore::PROPOSAL_KIND_JOINT, 0, n);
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
            crate::JointInstitutionTallies::<T>::insert(
                0u128,
                cid,
                engingcore::VoteCountU32 { yes: 1, no: 0 },
            );
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(engingcore::PROPOSAL_KIND_JOINT, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_referendum(n: Linear<1, 256>) {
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
            crate::ReferendumVotesByCid::<T>::insert(
                0u128,
                cid,
                benchmark_value::<engingcore::CitizenReferendumTicket<T::AccountId>>(),
            );
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(engingcore::PROPOSAL_KIND_JOINT, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_terminal() {
        crate::JointTallies::<T>::insert(0u128, engingcore::VoteCountU32 { yes: 1, no: 0 });
        crate::ReferendumTallies::<T>::insert(0u128, engingcore::VoteCountU64 { yes: 1, no: 0 });
        #[block]
        {
            assert!(<Pallet<T> as engingcore::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_terminal(engingcore::PROPOSAL_KIND_JOINT, 0)
            .is_some());
        }
    }
}

// 清理阶段只消费键和值；计时区间始终执行所属真实清理路由。 / The cleaning stage only consumes keys and values; the timing interval always executes the real cleaning route to which it belongs.
fn benchmark_value<V: codec::Decode>() -> V {
    V::decode(&mut sp_runtime::traits::TrailingZeroInput::zeroes()).expect("基准类型必须可构造")
}
