//! 测量联合机构终票、阶段移交和账本清理。 / Benchmark final institutional votes, stage handoff, and ledger cleanup.

#![cfg(feature = "runtime-benchmarks")]

/// 清理基准只需有界且互异的票据键，无须配置身份。 / The cleaning benchmark only needs a bounded and different ticket key, and there is no need to configure the identity.
fn cleanup_cid(index: u32) -> voteengine::types::CidNumber {
    let mut bytes = sp_runtime::sp_std::vec![b'C'; 32];
    bytes[..4].copy_from_slice(&index.to_le_bytes());
    bytes.try_into().expect("清理基准 CID 键长度")
}

use frame_benchmarking::v2::*;
use frame_system::RawOrigin;
use sp_runtime::traits::SaturatedConversion;
use voteengine::CitizenIdentityReader;

use crate::pallet::{
    Config, JointInstitutionTallies, JointVotesByInstitution, Pallet,
};
use crate::Call;



fn setup_proposal<T: Config>(
    stage: u8,
) -> (
    u128,
    voteengine::Proposal<frame_system::pallet_prelude::BlockNumberFor<T>, T::AccountId>,
) {
    let proposal_id = 0u128;
    let nrc = &genesis::cid::country::country_cb::COUNTRY_CB[0];
    let now = 1u32.saturated_into();
    frame_system::Pallet::<T>::set_block_number(now);
    let proposal = voteengine::Proposal {
        kind: voteengine::PROPOSAL_KIND_JOINT,
        stage,
        status: voteengine::STATUS_VOTING,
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
    voteengine::pallet::Proposals::<T>::insert(proposal_id, proposal.clone());
    (proposal_id, proposal)
}

#[benchmarks]
mod benchmarks {
    use super::*;

    #[benchmark]
    fn cast_role_vote() {
        let (proposal_id, _) = setup_proposal::<T>(voteengine::STAGE_JOINT);
        let entry = &genesis::cid::country::country_cb::COUNTRY_CB[0];
        let actor_cid_number: voteengine::CidNumber = entry
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NRC CID fits runtime bound");
        let voter: T::AccountId = frame_benchmarking::account(entry.cid_number, 0, 0);
        let voter_role_code: voteengine::RoleCode =
            entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits");
        voteengine::Pallet::<T>::snapshot_role_voters(
            proposal_id,
            voteengine::AuthorizationSubject::Institution(voteengine::RoleSubject {
                cid_number: actor_cid_number.clone(),
                role_code: voter_role_code.clone(),
            }),
            (0..entitybase::roles::NRC_COMMITTEE_SEATS).map(|index| {
                let voter: T::AccountId = frame_benchmarking::account(entry.cid_number, index, 0);
                T::CitizenIdentityReader::benchmark_seed_identity(&voter, &voteengine::PopulationScope::Country);
                T::CitizenIdentityReader::person_cid(&voter).expect("基准选民身份").into_inner()
            }).collect(),
        )
        .expect("NRC role snapshot");
        let threshold =
            voteengine::fixed_governance_pass_threshold(&voteengine::NRC).expect("NRC threshold");
        JointInstitutionTallies::<T>::insert(
            proposal_id,
            &actor_cid_number,
            voteengine::VoteCountU32 {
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
    fn finalize_joint_timeout() {
        let (proposal_id, proposal) = setup_proposal::<T>(voteengine::STAGE_JOINT);
        let population_seed: T::AccountId = account("population", 0, 0);
        <T as voteengine::Config>::CitizenIdentityReader::benchmark_seed_identity(
            &population_seed,
            &voteengine::PopulationScope::Country,
        );
        voteengine::Pallet::<T>::create_population_snapshot(
            proposal_id,
            &voteengine::PopulationScope::Country,
        )
        .expect("joint proposal population snapshot");
        frame_system::Pallet::<T>::set_block_number(3u32.saturated_into());

        #[block]
        {
            Pallet::<T>::do_finalize_joint_timeout(&proposal, proposal_id)
                .expect("expired joint stage advances");
        }

        assert_eq!(
            voteengine::pallet::Proposals::<T>::get(proposal_id).map(|item| item.stage),
            Some(voteengine::STAGE_REFERENDUM)
        );
    }

    #[benchmark]
    fn cleanup_votes(n: Linear<1, 256>) {
        for i in 0..=n {
            let mut bytes = sp_runtime::sp_std::vec![b'C';32];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            let cid: voteengine::CidNumber = bytes.try_into().unwrap();
            let _ticket = voteengine::InstitutionVoteTicket {
                role_subject: voteengine::RoleSubject {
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
            result = <Pallet<T> as voteengine::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(voteengine::PROPOSAL_KIND_JOINT, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_institutions(n: Linear<1, 256>) {
        for i in 0..=n {
            let mut bytes = sp_runtime::sp_std::vec![b'C';32];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            let cid: voteengine::CidNumber = bytes.try_into().unwrap();
            let _ticket = voteengine::InstitutionVoteTicket {
                role_subject: voteengine::RoleSubject {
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
            result = <Pallet<T> as voteengine::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(voteengine::PROPOSAL_KIND_JOINT, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_tallies(n: Linear<1, 256>) {
        for i in 0..=n {
            let mut bytes = sp_runtime::sp_std::vec![b'C';32];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            let cid: voteengine::CidNumber = bytes.try_into().unwrap();
            let _ticket = voteengine::InstitutionVoteTicket {
                role_subject: voteengine::RoleSubject {
                    cid_number: cid.clone(),
                    role_code: sp_runtime::sp_std::vec![b'R';64].try_into().unwrap(),
                },
                person_cid: cleanup_cid(i),
            };
            crate::JointInstitutionTallies::<T>::insert(
                0u128,
                cid,
                voteengine::VoteCountU32 { yes: 1, no: 0 },
            );
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as voteengine::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(voteengine::PROPOSAL_KIND_JOINT, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }


    #[benchmark]
    fn cleanup_terminal() {
        crate::JointTallies::<T>::insert(0u128, voteengine::VoteCountU32 { yes: 1, no: 0 });
        #[block]
        {
            assert!(<Pallet<T> as voteengine::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_terminal(voteengine::PROPOSAL_KIND_JOINT, 0)
            .is_some());
        }
    }
}

// 清理阶段只消费键和值；计时区间始终执行所属真实清理路由。 / The cleaning stage only consumes keys and values; the timing interval always executes the real cleaning route to which it belongs.
fn benchmark_value<V: codec::Decode>() -> V {
    V::decode(&mut sp_runtime::traits::TrailingZeroInput::zeroes()).expect("基准类型必须可构造")
}
