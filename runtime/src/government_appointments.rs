//! 将政府任免接入现有的代表机关表决及公民身份。 / Connect government appointments to representative voting and citizenship.

use alloc::vec::Vec;
use engingcore::types::{
    AuthorizationSubject, BusinessActionId, CidNumber, RoleSubject, VotePlanOf, VotingEngineKind,
};
use legislationvote::types::{
    RepresentativeBody, RepresentativeRoute, RepresentativeVoteRule, VoteProcedure,
};
use primitives::cid::code::{NRP, NSN};
use publicentity::institution::government_appointments::{
    GovernmentAppointments, Legislature, APPOINTMENT_VOTE_OWNER,
};
use sp_runtime::DispatchError;

use crate::{AccountId, Identity, LegislationVote, Runtime, System};

pub struct RuntimeGovernmentAppointments;

impl RuntimeGovernmentAppointments {
    fn chamber(legislature: Legislature, senate: bool) -> Option<RepresentativeBody> {
        let cid = match legislature {
            Legislature::National => {
                let code = if senate { NSN } else { NRP };
                primitives::institution_constraints::singleton_institutions()
                    .into_iter()
                    .find(|body| body.code == code)?
                    .cid_number
                    .as_bytes()
                    .to_vec()
            }
            Legislature::Provincial(province) => {
                let seat = primitives::cid::country::country_zf::COUNTRY_ZF
                    .iter()
                    .find(|entry| {
                        entry.cid_number.as_bytes().starts_with(&province)
                            && primitives::cid::code::institution_code_from_cid_number(
                                entry.cid_number,
                            ) == Some(*b"PGV\0")
                    })?;
                primitives::cid::official::provincial_legislature_cid(
                    seat.cid_number.as_bytes().get(..5)?,
                    if senate { "PSN" } else { "PRP" },
                )?
                .into_bytes()
            }
        };
        let cid_number: CidNumber = cid.try_into().ok()?;
        publicentity::Institutions::<Runtime>::contains_key(&cid_number).then_some(())?;
        Some(RepresentativeBody {
            cid_number,
            role_code: if senate {
                b"SENATOR".to_vec()
            } else {
                b"REPRESENTATIVE".to_vec()
            }
            .try_into()
            .ok()?,
        })
    }
}

impl GovernmentAppointments<AccountId> for RuntimeGovernmentAppointments {
    fn house(legislature: Legislature) -> Option<Vec<u8>> {
        Some(Self::chamber(legislature, false)?.cid_number.into_inner())
    }

    fn vote_weight(legislature: Legislature, major: bool) -> frame_support::weights::Weight {
        let mut weight = frame_support::weights::Weight::from_parts(500_000_000, 48_000);
        for senate in [true, false].into_iter().filter(|senate| *senate || major) {
            if let Some(body) = Self::chamber(legislature, senate) {
                let count = publicentity::InstitutionRoleAssignments::<Runtime>::decode_len(
                    &body.cid_number,
                    &body.role_code,
                )
                .unwrap_or(0) as u32;
                weight = weight.saturating_add(
                    engingcore::Pallet::<Runtime>::frozen_snapshot_weight(count, 1),
                );
            }
        }
        weight
    }

    fn create_vote(
        who: AccountId,
        actor: &[u8],
        actor_role: &[u8],
        target: &[u8],
        legislature: Legislature,
        major: bool,
        data: Vec<u8>,
    ) -> Result<u128, DispatchError> {
        use engingcore::InstitutionRoleProvider;
        let invalid = DispatchError::Other("政府任免代表表决配置无效");
        let senate = Self::chamber(legislature, true).ok_or(invalid)?;
        let (route, rule) = if major {
            let house = Self::chamber(legislature, false).ok_or(invalid)?;
            (
                RepresentativeRoute::Sequential(
                    alloc::vec![house, senate].try_into().map_err(|_| invalid)?,
                ),
                RepresentativeVoteRule::Major,
            )
        } else {
            (
                RepresentativeRoute::Single(senate),
                RepresentativeVoteRule::Regular,
            )
        };
        for body in route.bodies() {
            let people = crate::configs::RuntimeInstitutionRoleProvider::active_persons_for_role(
                &body.cid_number,
                &body.role_code,
            );
            let minimum = match (legislature, body.role_code.as_slice()) {
                (Legislature::National, b"SENATOR") => 105,
                (Legislature::National, _) => 305,
                (Legislature::Provincial(_), _) => 1,
            };
            frame_support::ensure!(people.len() >= minimum, invalid);
        }
        let actor: CidNumber = actor.to_vec().try_into().map_err(|_| invalid)?;
        let owner: frame_support::BoundedVec<
            u8,
            frame_support::traits::ConstU32<{ entitybase::BUSINESS_MODULE_TAG_MAX_BYTES }>,
        > = APPOINTMENT_VOTE_OWNER
            .to_vec()
            .try_into()
            .map_err(|_| invalid)?;
        let plan = VotePlanOf::<AccountId>::try_new(
            BusinessActionId {
                module_tag: owner.clone(),
                action_code: u32::from(major),
            },
            owner,
            AuthorizationSubject::Institution(RoleSubject {
                cid_number: actor.clone(),
                role_code: actor_role.to_vec().try_into().map_err(|_| invalid)?,
            }),
            route
                .bodies()
                .into_iter()
                .map(AuthorizationSubject::Institution)
                .collect(),
            VotingEngineKind::Legislation,
            sp_io::hashing::blake2_256(&data),
        )
        .map_err(|_| invalid)?;
        // 提名签名和代表表决分别提交。 / A nomination and the representative ballot are submitted separately.
        let id = LegislationVote::do_create_representative_proposal(
            who,
            actor,
            plan,
            route,
            rule,
            VoteProcedure::RepresentativeOnly,
            alloc::vec![target.to_vec().try_into().map_err(|_| invalid)?]
                .try_into()
                .map_err(|_| invalid)?,
            None,
        )?;
        engingcore::Pallet::<Runtime>::register_proposal_data(
            id,
            APPOINTMENT_VOTE_OWNER,
            data,
            System::block_number(),
        )?;
        Ok(id)
    }

    fn candidate_qualifies(
        person: &[u8],
        minimum_age: u32,
        birth_province: Option<[u8; 2]>,
    ) -> bool {
        let Ok(cid) = identity::CidNumberBound::try_from(person.to_vec()) else {
            return false;
        };
        let Some(wallet) = Identity::person_account(&cid) else {
            return false;
        };
        let Some(candidate) = identity::CandidateIdentityByCid::<Runtime>::get(&cid) else {
            return false;
        };
        let Some(voter) = identity::VotingIdentityByCid::<Runtime>::get(&cid) else {
            return false;
        };
        let birth = candidate.birth_province_code.as_slice();
        let born_in_country = primitives::cid::code::PROVINCE_CODE_INFOS
            .iter()
            .any(|province| province.province_code.as_slice() == birth);
        let today = Identity::current_date_int();
        born_in_country
            && today != 0
            && birth_province.is_none_or(|province| birth == province)
            && voter.passport_valid_from <= today
            && today <= voter.passport_valid_until
            && Identity::candidate_age(&wallet).is_some_and(|age| age >= minimum_age)
    }

    fn five_year_term(start: u32, end: u32) -> bool {
        let (year, month, day) = identity::civil_from_days(i64::from(start));
        let (end_year, end_month, end_day) = identity::civil_from_days(i64::from(end) + 1);
        let anniversary_year = year + 5;
        let anniversary_day = if month == 2 && day == 29 { 28 } else { day };
        end >= start && (end_year, end_month, end_day) == (anniversary_year, month, anniversary_day)
    }
}
