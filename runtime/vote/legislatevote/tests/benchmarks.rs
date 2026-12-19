//! 基准测量代表写票、公投、行政签署、会签及护宪终审。 / Benchmark measurement represents vote writing, referendum, administrative signing, signing and constitutional protection final judgment.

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
use voteengine::{CitizenIdentityReader, InternalVoteProvider};

use crate::{
    pallet::{
        Config, LegGuardSigns, LegOverrideSigns, LegReferendumVotesByCid, LegislationMeta,
        LegislationMetas, Pallet, RepresentativeMeta, RepresentativeMetas,
        RepresentativeVotesByTicket,
    },
    Call, RepresentativeRoute, RepresentativeVoteRule, VoteProcedure,
};

fn insert_proposal<T: Config>(stage: u8) -> u128 {
    let proposal_id = 0u128;
    let now = 1u32.saturated_into();
    frame_system::Pallet::<T>::set_block_number(now);
    voteengine::pallet::Proposals::<T>::insert(
        proposal_id,
        voteengine::Proposal {
            kind: voteengine::PROPOSAL_KIND_LEGISLATION,
            stage,
            status: voteengine::STATUS_VOTING,
            internal_code: None,
            actor_cid_number: Some(national_legislature(0)),
            execution_account_id: None,
            subject_cid_numbers: Default::default(),
            start: now,
            end: 2u32.saturated_into(),
        },
    );
    proposal_id
}

fn national_legislature(index: usize) -> voteengine::CidNumber {
    genesis::cid::country::country_lf::COUNTRY_LF[index]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("national legislature CID fits runtime bound")
}

fn national_executive() -> voteengine::CidNumber {
    genesis::cid::country::country_zf::COUNTRY_ZF[0]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("national executive CID fits runtime bound")
}

fn role_subject(
    cid_number: voteengine::CidNumber,
    role_code: &[u8],
) -> crate::types::RepresentativeBody {
    entitybase::RoleSubject {
        cid_number,
        role_code: role_code
            .to_vec()
            .try_into()
            .expect("benchmark role code fits"),
    }
}

#[benchmarks]
mod benchmarks {
    use super::*;

    #[benchmark]
    fn cast_representative_vote() {
        let proposal_id = insert_proposal::<T>(voteengine::STAGE_LEG_REPRESENTATIVE);
        let body = national_legislature(1);
        let voter: T::AccountId = account("representative", 0, 0);
        <T as voteengine::Config>::InternalVoteProvider::benchmark_seed_institution_voter(
            body.as_slice(),
            &voter,
        );
        let role_subject = entitybase::RoleSubject {
            cid_number: body.clone(),
            role_code: b"BENCHMARK_MEMBER"
                .to_vec()
                .try_into()
                .expect("benchmark role code fits"),
        };
        voteengine::Pallet::<T>::snapshot_role_voters(
            proposal_id,
            voteengine::AuthorizationSubject::Institution(role_subject.clone()),
            sp_runtime::sp_std::vec![T::CitizenIdentityReader::person_cid(&voter).expect("基准选民身份").into_inner()],
        )
        .expect("representative role snapshot should be created");
        RepresentativeMetas::<T>::insert(
            proposal_id,
            RepresentativeMeta {
                route: RepresentativeRoute::Single(role_subject.clone()),
                current_body: 0,
                rule: RepresentativeVoteRule::Regular,
                procedure: VoteProcedure::RepresentativeOnly,
            },
        );

        #[extrinsic_call]
        _(
            RawOrigin::Signed(voter.clone()),
            proposal_id,
            b"BENCHMARK_MEMBER"
                .to_vec()
                .try_into()
                .expect("benchmark role code fits"),
            true,
        );

        assert!(RepresentativeVotesByTicket::<T>::contains_key(
            proposal_id,
            (
                0,
                voteengine::InstitutionVoteTicket {
                    role_subject,
                    person_cid: T::CitizenIdentityReader::person_cid(&voter).expect("基准选民身份"),
                }
            )
        ));
    }

    #[benchmark]
    fn cast_referendum_vote() {
        let proposal_id = insert_proposal::<T>(voteengine::STAGE_LEG_REFERENDUM);
        let voter: T::AccountId = account("citizen", 0, 0);
        let scope = voteengine::PopulationScope::Country;
        <T as voteengine::Config>::CitizenIdentityReader::benchmark_seed_identity(&voter, &scope);
        let voter_subject =
            <T as voteengine::Config>::CitizenIdentityReader::voting_subject(&voter, &scope)
                .expect("benchmark citizen subject should exist");
        voteengine::Pallet::<T>::create_population_snapshot(proposal_id, &scope)
            .expect("benchmark proposal population snapshot should be created");
        LegislationMetas::<T>::insert(
            proposal_id,
            LegislationMeta {
                executive: None,
                override_signers: Default::default(),
                needs_guard: false,
                guard: None,
            },
        );

        #[extrinsic_call]
        _(RawOrigin::Signed(voter.clone()), proposal_id, true);

        assert!(LegReferendumVotesByCid::<T>::contains_key(
            proposal_id,
            voter_subject.cid_number
        ));
    }

    #[benchmark]
    fn executive_sign() {
        let proposal_id = insert_proposal::<T>(voteengine::STAGE_LEG_SIGN);
        let executive = national_executive();
        LegislationMetas::<T>::insert(
            proposal_id,
            LegislationMeta {
                executive: Some(role_subject(executive, b"LR")),
                override_signers: Default::default(),
                needs_guard: false,
                guard: None,
            },
        );

        #[block]
        {
            Pallet::<T>::finalize_or_guard(proposal_id, false)
                .expect("executive approval reaches passed state");
        }

        assert!(voteengine::pallet::PendingProposalExecutions::<T>::contains_key(proposal_id));
    }

    #[benchmark]
    fn override_sign() {
        let proposal_id = insert_proposal::<T>(voteengine::STAGE_LEG_OVERRIDE);
        let senate = national_legislature(1);
        let house = national_legislature(2);
        let senate_role = role_subject(senate, b"BENCHMARK_MEMBER");
        let house_role = role_subject(house, b"BENCHMARK_MEMBER");
        let bodies: crate::RepresentativeBodies =
            sp_runtime::sp_std::vec![senate_role.clone(), house_role.clone()]
                .try_into()
                .expect("two representative bodies fit bound");
        RepresentativeMetas::<T>::insert(
            proposal_id,
            RepresentativeMeta {
                route: RepresentativeRoute::Sequential(bodies),
                current_body: 0,
                rule: RepresentativeVoteRule::Major,
                procedure: VoteProcedure::Legislation,
            },
        );
        LegislationMetas::<T>::insert(
            proposal_id,
            LegislationMeta {
                executive: Some(role_subject(national_executive(), b"LR")),
                override_signers: sp_runtime::sp_std::vec![
                    role_subject(national_legislature(0), b"LR"),
                    role_subject(senate_role.cid_number, b"LR"),
                    role_subject(house_role.cid_number, b"LR"),
                ]
                .try_into()
                .expect("three override signers fit"),
                needs_guard: false,
                guard: None,
            },
        );
        let who: T::AccountId = account("override-signer", 0, 0);
        T::CitizenIdentityReader::benchmark_seed_identity(&who, &voteengine::PopulationScope::Country);
        let person_cid = T::CitizenIdentityReader::person_cid(&who).expect("基准签署人");

        #[block]
        {
            let mut signs = LegOverrideSigns::<T>::get(proposal_id);
            signs
                .try_push((person_cid, true))
                .expect("first override signature fits");
            LegOverrideSigns::<T>::insert(proposal_id, signs);
        }

        assert_eq!(LegOverrideSigns::<T>::get(proposal_id).len(), 1);
    }

    #[benchmark]
    fn guard_vote() {
        let proposal_id = insert_proposal::<T>(voteengine::STAGE_LEG_CONSTITUTION_GUARD);
        let who: T::AccountId = account("constitution-guard", 0, 0);
        T::CitizenIdentityReader::benchmark_seed_identity(&who, &voteengine::PopulationScope::Country);
        let person_cid = T::CitizenIdentityReader::person_cid(&who).expect("基准签署人");

        #[block]
        {
            let mut signs = LegGuardSigns::<T>::get(proposal_id);
            signs
                .try_push((person_cid, true))
                .expect("first guard signature fits");
            LegGuardSigns::<T>::insert(proposal_id, signs);
        }

        assert_eq!(LegGuardSigns::<T>::get(proposal_id).len(), 1);
    }
    #[benchmark]
    fn cleanup_representative(n: Linear<1, 256>) {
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
            crate::RepresentativeVotesByTicket::<T>::insert(0u128, (0u32, _ticket), true);
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as voteengine::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(voteengine::PROPOSAL_KIND_LEGISLATION, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_referendum(n: Linear<1, 256>) {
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
            crate::LegReferendumVotesByCid::<T>::insert(
                0u128,
                cid,
                benchmark_value::<voteengine::CitizenReferendumTicket<T::AccountId>>(),
            );
        }
        let result;
        #[block]
        {
            result = <Pallet<T> as voteengine::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_chunk(voteengine::PROPOSAL_KIND_LEGISLATION, 0, n);
        }
        assert_eq!(result.expect("清理类型必须被认领").0, n);
    }

    #[benchmark]
    fn cleanup_terminal() {
        crate::RepresentativeMetas::<T>::insert(
            0u128,
            benchmark_value::<crate::pallet::RepresentativeMeta>(),
        );
        crate::LegislationMetas::<T>::insert(
            0u128,
            benchmark_value::<crate::pallet::LegislationMeta>(),
        );
        for i in 0..crate::MAX_REPRESENTATIVE_BODIES {
            crate::RepresentativeTallies::<T>::insert(
                0u128,
                i,
                voteengine::VoteCountU32 { yes: 1, no: 0 },
            );
        }
        crate::LegReferendumTally::<T>::insert(0u128, voteengine::VoteCountU64 { yes: 1, no: 0 });
        crate::LegOverrideSigns::<T>::insert(0u128,frame_support::BoundedVec::<(voteengine::types::CidNumber,bool),frame_support::traits::ConstU32<3>>::default());
        crate::LegGuardSigns::<T>::insert(
            0u128,
            frame_support::BoundedVec::<
                (voteengine::types::CidNumber, bool),
                frame_support::traits::ConstU32<{ crate::CONSTITUTION_GUARD_MEMBERS }>,
            >::default(),
        );
        #[block]
        {
            assert!(<Pallet<T> as voteengine::ProposalTrackHandler<
                frame_system::pallet_prelude::BlockNumberFor<T>,
                T::AccountId,
            >>::cleanup_terminal(voteengine::PROPOSAL_KIND_LEGISLATION, 0)
            .is_some());
        }
    }
}

// 清理阶段只消费键和值；计时区间始终执行所属真实清理路由。 / The cleaning stage only consumes keys and values; the timing interval always executes the real cleaning route to which it belongs.
fn benchmark_value<V: codec::Decode>() -> V {
    V::decode(&mut sp_runtime::traits::TrailingZeroInput::zeroes()).expect("基准类型必须可构造")
}
