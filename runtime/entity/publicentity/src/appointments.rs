//! 处理机构任免及政府职务的宪法程序。 / Handle institutional appointments and constitutional procedures for government offices.

use codec::{Decode, Encode};
use voteengine::types::{
    AuthorizationSubject, BusinessActionId, CidNumber, RoleSubject, VotePlanOf, VotingEngineKind,
};
use voteengine::CitizenIdentityReader as _;
use entitybase::institution::presidential_office_cid;
use entitybase::institution_governance::{
    AppointmentRequest, CommissionerAppointment, ConfigurationSigner, GovernmentOfficeAction,
    GovernmentOfficeChange, GovernmentOfficeProcedure, GovernmentOfficeStatus,
    InstitutionAppointment,
};
use entitybase::roles::{
    ROLE_CODE_BUREAU_DIRECTOR, ROLE_CODE_CHIEF_OF_GENERAL_STAFF, ROLE_CODE_CHIEF_OF_STAFF,
    ROLE_CODE_COMMANDER, ROLE_CODE_DEPARTMENT_SECRETARY, ROLE_CODE_DEPUTY_CHIEF_OF_GENERAL_STAFF,
    ROLE_CODE_DEPUTY_COMMANDER, ROLE_CODE_DEPUTY_DEPARTMENT_SECRETARY, ROLE_CODE_DEPUTY_SECRETARY,
    ROLE_CODE_GOVERNOR, ROLE_CODE_LEGAL_REPRESENTATIVE,
    ROLE_CODE_LIEUTENANT_GOVERNOR, ROLE_CODE_REPRESENTATIVE,
    ROLE_CODE_SECRETARY, ROLE_CODE_SENATOR, ROLE_CODE_SYSTEM_ADMINISTRATOR,
};
use entitybase::{
    InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionLegalRepresentativeChange, InstitutionLegalRepresentativeQuery, InstitutionRole,
    InstitutionRoleQuery, InstitutionRoleStatus, RegistryAuthority as _,
};
use frame_support::{
    ensure,
    pallet_prelude::{ConstU32, Get},
    traits::UnixTime,
    weights::Weight,
};
use legislatevote::types::{
    RepresentativeBody, RepresentativeRoute, RepresentativeVoteRule, VoteProcedure,
};
use genesis::cid::{
    code::{InstitutionCode, NRP, NSN},
    country::country_zf::FEDERAL_REGISTRY_CID,
    number::cid_scope_codes,
};
use scale_info::TypeInfo;
use sp_runtime::{DispatchError, DispatchResult};
use sp_std::{collections::btree_set::BTreeSet, vec, vec::Vec};

use crate::{
    pallet::{self, AccountNameOf},
    roles::{InstitutionAssignmentOf, InstitutionRoleOf, RoleAssignmentsOf},
    CidNumberOf, Config, Error, GovernmentOfficeCases, GovernmentOfficeTerms,
    GovernmentOfficeVoteById, GovernmentResidenceQualifications, InstitutionRoleAssignments,
    InstitutionRolePermissions, InstitutionRoles, Institutions, Pallet, RoleCodeOf, UsedRoleCodes,
};

pub const APPOINTMENT_VOTE_OWNER: &[u8] = b"government-appointment";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Legislature {
    National,
    Provincial([u8; 2]),
}

pub trait GovernmentAppointments<AccountId> {
    fn house(_legislature: Legislature) -> Option<Vec<u8>> {
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn create_vote(
        _who: AccountId,
        _actor: &[u8],
        _actor_role: &[u8],
        _target: &[u8],
        _legislature: Legislature,
        _major: bool,
        _data: Vec<u8>,
    ) -> Result<u128, DispatchError> {
        Err(DispatchError::Other(
            "government appointment voting unavailable",
        ))
    }

    fn candidate_qualifies(
        _person: &[u8],
        _minimum_age: u32,
        _birth_province: Option<[u8; 2]>,
    ) -> bool {
        false
    }

    fn five_year_term(_start: u32, _end: u32) -> bool {
        false
    }

    fn vote_weight(_legislature: Legislature, _major: bool) -> Weight {
        Weight::zero()
    }
}

impl<AccountId> GovernmentAppointments<AccountId> for () {}

pub struct GovernmentAppointmentPolicy<T>(core::marker::PhantomData<T>);

impl<T> GovernmentAppointmentPolicy<T>
where
    T: Config<MaxCidNumberLength = ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>>
        + legislatevote::Config
        + identity::Config,
{
    fn chamber(legislature: Legislature, senate: bool) -> Option<RepresentativeBody> {
        let cid = match legislature {
            Legislature::National => {
                let code = if senate { NSN } else { NRP };
                entitybase::institution::singleton_institutions()
                    .into_iter()
                    .find(|body| body.code == code)?
                    .cid_number
                    .as_bytes()
                    .to_vec()
            }
            Legislature::Provincial(province) => {
                let seat = genesis::cid::country::country_zf::COUNTRY_ZF
                    .iter()
                    .find(|entry| {
                        entry.cid_number.as_bytes().starts_with(&province)
                            && genesis::cid::code::institution_code_from_cid_number(
                                entry.cid_number,
                            ) == Some(*b"PGV\0")
                    })?;
                genesis::cid::official::provincial_legislature_cid(
                    seat.cid_number.as_bytes().get(..5)?,
                    if senate { "PSN" } else { "PRP" },
                )?
                .into_bytes()
            }
        };
        let cid_number: CidNumber = cid.try_into().ok()?;
        Institutions::<T>::contains_key(&cid_number).then_some(())?;
        Some(RepresentativeBody {
            cid_number,
            role_code: if senate {
                ROLE_CODE_SENATOR.to_vec()
            } else {
                ROLE_CODE_REPRESENTATIVE.to_vec()
            }
            .try_into()
            .ok()?,
        })
    }
}

impl<T> GovernmentAppointments<T::AccountId> for GovernmentAppointmentPolicy<T>
where
    T: Config<MaxCidNumberLength = ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>>
        + legislatevote::Config
        + identity::Config,
{
    fn house(legislature: Legislature) -> Option<Vec<u8>> {
        Some(Self::chamber(legislature, false)?.cid_number.into_inner())
    }

    fn vote_weight(legislature: Legislature, major: bool) -> frame_support::weights::Weight {
        let mut weight = frame_support::weights::Weight::from_parts(500_000_000, 48_000)
            .saturating_add(voteengine::Pallet::<T>::proposal_publication_weight());
        for senate in [true, false].into_iter().filter(|senate| *senate || major) {
            if let Some(body) = Self::chamber(legislature, senate) {
                let count =
                    InstitutionRoleAssignments::<T>::decode_len(&body.cid_number, &body.role_code)
                        .unwrap_or(0) as u32;
                weight = weight
                    .saturating_add(voteengine::Pallet::<T>::frozen_snapshot_weight(count, 1));
            }
        }
        weight
    }

    fn create_vote(
        who: T::AccountId,
        actor: &[u8],
        actor_role: &[u8],
        target: &[u8],
        legislature: Legislature,
        major: bool,
        data: Vec<u8>,
    ) -> Result<u128, DispatchError> {
        use voteengine::InstitutionRoleProvider;
        let invalid = DispatchError::Other("政府任免代表表决配置无效");
        let senate = Self::chamber(legislature, true).ok_or(invalid)?;
        let (route, rule) = if major {
            let house = Self::chamber(legislature, false).ok_or(invalid)?;
            (
                RepresentativeRoute::Sequential(
                    sp_std::vec![house, senate]
                        .try_into()
                        .map_err(|_| invalid)?,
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
            let people =
                <T as legislatevote::Config>::InstitutionRoleProvider::active_persons_for_role(
                    &body.cid_number,
                    &body.role_code,
                );
            let minimum = match (legislature, body.role_code.as_slice()) {
                (Legislature::National, ROLE_CODE_SENATOR) => 105,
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
        let plan = VotePlanOf::<T::AccountId>::try_new(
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
            VotingEngineKind::Legislate,
            sp_io::hashing::blake2_256(&data),
        )
        .map_err(|_| invalid)?;
        // 提名签名和代表表决分别提交。 / A nomination and the representative ballot are submitted separately.
        let id = legislatevote::Pallet::<T>::do_create_representative_proposal(
            who,
            actor,
            plan,
            route,
            rule,
            VoteProcedure::RepresentativeOnly,
            sp_std::vec![target.to_vec().try_into().map_err(|_| invalid)?]
                .try_into()
                .map_err(|_| invalid)?,
            None,
        )?;
        voteengine::Pallet::<T>::register_proposal_data(
            id,
            APPOINTMENT_VOTE_OWNER,
            data,
            frame_system::Pallet::<T>::block_number(),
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
        let Some(wallet) = identity::Pallet::<T>::person_account(&cid) else {
            return false;
        };
        let Some(candidate) = identity::CandidateIdentityByCid::<T>::get(&cid) else {
            return false;
        };
        let Some(voter) = identity::VotingIdentityByCid::<T>::get(&cid) else {
            return false;
        };
        let birth = candidate.birth_province_code.as_slice();
        let born_in_country = genesis::cid::code::PROVINCE_CODE_INFOS
            .iter()
            .any(|province| province.province_code.as_slice() == birth);
        let today = identity::Pallet::<T>::current_date_int();
        born_in_country
            && today != 0
            && birth_province.is_none_or(|province| birth == province)
            && voter.passport_valid_from <= today
            && today <= voter.passport_valid_until
            && identity::Pallet::<T>::candidate_age(&wallet).is_some_and(|age| age >= minimum_age)
    }

    fn five_year_term(start: u32, end: u32) -> bool {
        let (year, month, day) = identity::civil_from_days(i64::from(start));
        let (end_year, end_month, end_day) = identity::civil_from_days(i64::from(end) + 1);
        let anniversary_year = year + 5;
        let anniversary_day = if month == 2 && day == 29 { 28 } else { day };
        end >= start && (end_year, end_month, end_day) == (anniversary_year, month, anniversary_day)
    }
}

#[derive(Clone, Encode, Decode, TypeInfo, Debug, Default)]
pub struct OfficeCase {
    previous: Option<Vec<u8>>,
    regular_rejections: u8,
    major_rejections: u8,
    rejected_nominees: Vec<Vec<u8>>,
    pending: Option<GovernmentOfficeChange>,
    vote: Option<u128>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Authority {
    President,
    Minister,
    Governor,
    DepartmentSecretary,
    ChiefOfGeneralStaff,
    Commander,
}

#[derive(Clone, Copy)]
enum Procedure {
    Direct(Authority),
    Nomination {
        nominator: Authority,
        appoints: Authority,
    },
    Legislature {
        authority: Authority,
        body: Legislature,
    },
}

enum OfficeAppointer {
    Institution(Authority),
    House(Legislature),
}

fn office_appointer(
    rule: Procedure,
    action: GovernmentOfficeAction,
    state: &OfficeCase,
    matches_pending: bool,
) -> Option<OfficeAppointer> {
    if state.vote.is_some() {
        return None;
    }
    let authority = match (rule, action) {
        (Procedure::Direct(authority), GovernmentOfficeAction::Apply) => authority,
        (Procedure::Nomination { nominator, .. }, GovernmentOfficeAction::Nominate) => nominator,
        (Procedure::Nomination { appoints, .. }, GovernmentOfficeAction::Apply)
            if matches_pending => appoints,
        (Procedure::Legislature { authority, .. }, GovernmentOfficeAction::Nominate)
            if state.regular_rejections < 3 => authority,
        (Procedure::Legislature { body, .. }, GovernmentOfficeAction::Nominate)
            if state.major_rejections < 3 => return Some(OfficeAppointer::House(body)),
        (Procedure::Legislature { authority, .. }, GovernmentOfficeAction::Apply)
            if state.regular_rejections == 3 && state.major_rejections == 3 => authority,
        _ => return None,
    };
    Some(OfficeAppointer::Institution(authority))
}

const NATIONAL_MINISTRIES: &[&[u8; 4]] = &[
    b"MFA\0", b"MDF\0", b"MHS\0", b"MCW\0", b"MHU\0", b"MAG\0", b"MCM\0", b"MFT\0", b"MEN\0",
    b"MTR\0",
];

fn procedure(code: InstitutionCode, role: &[u8], province: [u8; 2]) -> Option<Procedure> {
    use Authority::*;
    let national = Legislature::National;
    let provincial = Legislature::Provincial(province);
    match (code, role) {
        (code, ROLE_CODE_SECRETARY) if NATIONAL_MINISTRIES.contains(&&code) => {
            Some(Procedure::Legislature {
                authority: President,
                body: national,
            })
        }
        (code, ROLE_CODE_DEPUTY_SECRETARY) if NATIONAL_MINISTRIES.contains(&&code) => {
            Some(Procedure::Legislature {
                authority: Minister,
                body: national,
            })
        }
        (code, ROLE_CODE_SECRETARY)
            if matches!(&code, b"ARM\0" | b"NAV\0" | b"AIR\0" | b"SPF\0") =>
        {
            Some(Procedure::Direct(President))
        }
        (code, ROLE_CODE_BUREAU_DIRECTOR)
            if matches!(
                &code,
                b"FSC\0" | b"FIB\0" | b"FSS\0" | b"FPR\0" | b"FRG\0" | b"NGB\0" | b"FDA\0"
            ) =>
        {
            Some(Procedure::Direct(President))
        }
        (code, ROLE_CODE_CHIEF_OF_GENERAL_STAFF | ROLE_CODE_DEPUTY_CHIEF_OF_GENERAL_STAFF)
            if code == *b"JOS\0" =>
        {
            Some(Procedure::Direct(President))
        }
        (code, ROLE_CODE_COMMANDER) if is_command(code) => Some(Procedure::Nomination {
            nominator: ChiefOfGeneralStaff,
            appoints: President,
        }),
        (code, ROLE_CODE_DEPUTY_COMMANDER) if is_command(code) => Some(Procedure::Nomination {
            nominator: Commander,
            appoints: ChiefOfGeneralStaff,
        }),
        (code, ROLE_CODE_GOVERNOR) if code == *b"PGV\0" => Some(Procedure::Legislature {
            authority: President,
            body: provincial,
        }),
        (code, ROLE_CODE_LIEUTENANT_GOVERNOR) if code == *b"PGV\0" => {
            Some(Procedure::Legislature {
                authority: Governor,
                body: provincial,
            })
        }
        (code, ROLE_CODE_DEPARTMENT_SECRETARY) if is_provincial_department(code) => {
            Some(Procedure::Legislature {
                authority: Governor,
                body: provincial,
            })
        }
        (code, ROLE_CODE_DEPUTY_DEPARTMENT_SECRETARY) if is_provincial_department(code) => {
            Some(Procedure::Legislature {
                authority: DepartmentSecretary,
                body: provincial,
            })
        }
        _ => None,
    }
}

fn is_command(code: InstitutionCode) -> bool {
    matches!(&code, b"ARC\0" | b"NVC\0" | b"AFC\0" | b"SFC\0" | b"NGC\0")
}

fn is_provincial_department(code: InstitutionCode) -> bool {
    matches!(
        &code,
        b"PDF\0"
            | b"PHS\0"
            | b"PCW\0"
            | b"PHU\0"
            | b"PAG\0"
            | b"PCM\0"
            | b"PFT\0"
            | b"PEN\0"
            | b"PTR\0"
    )
}

fn federal_genesis_identity(
    code: InstitutionCode,
    province: Option<[u8; 2]>,
) -> Option<&'static [u8]> {
    genesis::cid::country::country_zf::COUNTRY_ZF
        .iter()
        .find_map(|entry| {
            let cid = entry.cid_number.as_bytes();
            (genesis::cid::code::institution_code_from_cid_number(entry.cid_number)
                == Some(code)
                && province.is_none_or(|p| cid.starts_with(&p)))
            .then_some(cid)
        })
}

impl<T: Config> Pallet<T> {
    /// 写入系统管理已批准的本机构任职。 / Apply approved system-role appointments.
    pub fn apply_system_appointment(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        change: entitybase::appointments::SystemAppointment,
    ) -> DispatchResult {
        use entitybase::appointments::SystemAppointment;
        ensure!(Institutions::<T>::contains_key(&cid), Error::<T>::InstitutionNotFound);
        let revision = crate::pallet::AppointmentRevision::<T>::get(&cid)
            .checked_add(1).ok_or(Error::<T>::RoleNonceOverflow)?;
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG, &(&cid, revision, &change),
        );
        let source = InstitutionAssignmentSource::InstitutionGovernance;
        match change {
            SystemAppointment::Representative(change) => Self::appoint_representative(&cid, change, reference)?,
            SystemAppointment::Administrator { previous, person } => {
                Self::appoint_administrator(&cid, previous, person, reference, source)?;
            }
            SystemAppointment::AccountAdministrators(people) => {
                Self::set_account_administrators(&cid, entitybase::appointments::account_appointment_targets(people), &reference, source)?;
            }
            SystemAppointment::RegistryCommissioners(members) => Self::appoint_commissioners(&cid, members, reference)?,
        }
        crate::pallet::AppointmentRevision::<T>::insert(&cid, revision);
        Self::deposit_event(crate::pallet::Event::<T>::InstitutionRolesRegistered { cid_number: cid, submitter: who });
        Ok(())
    }

    pub fn government_office_status(cid: &CidNumberOf<T>) -> Vec<GovernmentOfficeStatus> {
        let Some(institution) = Institutions::<T>::get(cid) else {
            return Vec::new();
        };
        let Ok((province, _)) = cid_scope_codes(cid) else {
            return Vec::new();
        };
        if !Self::government_office_target(cid, institution.institution_code) {
            return Vec::new();
        }
        entitybase::roles::for_institution(cid)
            .filter_map(|spec| {
                let role = RoleCodeOf::try_from(spec.role_code.as_bytes().to_vec()).ok()?;
                let procedure = match procedure(institution.institution_code, &role, province)? {
                    Procedure::Direct(_) => GovernmentOfficeProcedure::Direct,
                    Procedure::Nomination { .. } => GovernmentOfficeProcedure::Nomination,
                    Procedure::Legislature { .. } => GovernmentOfficeProcedure::Legislature,
                };
                let state = GovernmentOfficeCases::<T>::get(cid, &role).unwrap_or_default();
                Some(GovernmentOfficeStatus {
                    role: role.into_inner(),
                    procedure,
                    regular_rejections: state.regular_rejections,
                    major_rejections: state.major_rejections,
                    vote: state.vote,
                    pending: state.pending,
                    approved: state
                        .vote
                        .and_then(voteengine::Pallet::<T>::proposals)
                        .is_some_and(|proposal| proposal.status == voteengine::STATUS_PASSED),
                })
            })
            .collect()
    }

    fn government_office_target(cid: &CidNumberOf<T>, code: InstitutionCode) -> bool {
        code != *b"CREG"
            && (entitybase::institution::is_federal_government_institution(cid)
                || (genesis::cid::code::is_government_appointment_code(&code)
                    && crate::InstitutionRegistrarByCid::<T>::get(cid).is_some_and(|registrar| {
                        registrar.as_slice() == FEDERAL_REGISTRY_CID.as_bytes()
                    })))
    }

    pub(crate) fn government_appointment_weight(
        cid: &CidNumberOf<T>,
        change: &InstitutionAppointment,
    ) -> Weight {
        match change {
            InstitutionAppointment::GovernmentOffice {
                change,
                action: GovernmentOfficeAction::Nominate,
            } => {
                let (Some(institution), Ok((province, _)), Ok(role)) = (
                    Institutions::<T>::get(cid),
                    cid_scope_codes(cid),
                    RoleCodeOf::try_from(change.role.clone()),
                ) else {
                    return T::DbWeight::get().reads(1);
                };
                let base = T::DbWeight::get()
                    .reads_writes(28, 14)
                    .saturating_add(Weight::from_parts(800_000_000, 64_000));
                if let Some(Procedure::Legislature { body, .. }) =
                    procedure(institution.institution_code, &role, province)
                {
                    let major = GovernmentOfficeCases::<T>::get(cid, role)
                        .is_some_and(|case| case.regular_rejections == 3);
                    return base
                        .saturating_add(T::GovernmentAppointments::vote_weight(body, major));
                }
                base
            }
            InstitutionAppointment::ReserveMembers(people) => {
                let role = RoleCodeOf::truncate_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec());
                let administrators = InstitutionRoleAssignments::<T>::decode_len(cid, role)
                    .unwrap_or(0) as u64;
                let count = people.len() as u64 + administrators;
                T::DbWeight::get()
                    .reads_writes(13 + 4 * count, 2)
                    .saturating_add(Weight::from_parts(90_000_000, 9_000).saturating_mul(count))
            }
            InstitutionAppointment::GovernmentOffice { .. }
            | InstitutionAppointment::GovernmentResidence { .. } => {
                T::DbWeight::get().reads_writes(25, 12)
            }
            _ => Weight::zero(),
        }
    }

    fn office_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        actor_role: &RoleCodeOf,
        change: &GovernmentOfficeChange,
        action: GovernmentOfficeAction,
    ) -> Option<Vec<ConfigurationSigner>> {
        let (province, rule) = Self::office_rule(cid, &change.role)?;
        let role = RoleCodeOf::try_from(change.role.clone()).ok()?;
        Self::validate_office_change(cid, province, &role, change, rule, false).ok()?;
        let state = GovernmentOfficeCases::<T>::get(cid, &role).unwrap_or_default();
        if (state.pending.is_some() || state.regular_rejections != 0 || state.major_rejections != 0)
            && state.previous != change.previous
        {
            return None;
        }
        let appointer = office_appointer(rule, action, &state, state.pending.as_ref() == Some(change))?;
        Self::office_appointer_signers(who, cid, actor, actor_role, province, appointer)
    }

    /// 人员查询仅核对当前阶段的任免机关和在任身份。
    pub fn government_office_can_lookup(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        actor_role: &RoleCodeOf,
        role: &RoleCodeOf,
        action: GovernmentOfficeAction,
    ) -> bool {
        let Some((province, rule)) = Self::office_rule(cid, role.as_slice()) else { return false };
        let state = GovernmentOfficeCases::<T>::get(cid, role).unwrap_or_default();
        // 提名已有待执行人员时，执行入口使用原人选，不开放新的人员查询。
        office_appointer(rule, action, &state, false).is_some_and(|appointer|
            Self::office_appointer_signers(who, cid, actor, actor_role, province, appointer).is_some())
    }

    fn office_rule(cid: &CidNumberOf<T>, role: &[u8]) -> Option<([u8; 2], Procedure)> {
        let code = Institutions::<T>::get(cid)?.institution_code;
        if !Self::government_office_target(cid, code) {
            return None;
        }
        let province = cid_scope_codes(cid).ok()?.0;
        Some((province, procedure(code, role, province)?))
    }

    fn office_appointer_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        actor_role: &RoleCodeOf,
        province: [u8; 2],
        appointer: OfficeAppointer,
    ) -> Option<Vec<ConfigurationSigner>> {
        match appointer {
            OfficeAppointer::Institution(authority) =>
                Self::office_authority_signers(who, cid, actor, actor_role, province, authority),
            OfficeAppointer::House(body) => {
                let house = T::GovernmentAppointments::house(body)?;
                (actor.as_slice() == house
                    && actor_role.as_slice() == ROLE_CODE_REPRESENTATIVE
                    && Self::is_active_assignment(actor, who, actor_role))
                .then(Vec::new)
            }
        }
    }

    fn office_authority_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
        province: [u8; 2],
        authority: Authority,
    ) -> Option<Vec<ConfigurationSigner>> {
        if authority == Authority::President {
            return Self::presidential_target_signers(who, cid, actor, role);
        }
        let (author, authorized_role): (&[u8], &[u8]) = match authority {
            Authority::Minister => (cid.as_slice(), ROLE_CODE_SECRETARY),
            Authority::Governor => (
                federal_genesis_identity(*b"PGV\0", Some(province))?,
                ROLE_CODE_GOVERNOR,
            ),
            Authority::DepartmentSecretary => (cid.as_slice(), ROLE_CODE_DEPARTMENT_SECRETARY),
            Authority::ChiefOfGeneralStaff => (
                federal_genesis_identity(*b"JOS\0", None)?,
                ROLE_CODE_CHIEF_OF_GENERAL_STAFF,
            ),
            Authority::Commander => (cid.as_slice(), ROLE_CODE_COMMANDER),
            Authority::President => return None,
        };
        (actor.as_slice() == author
            && role.as_slice() == authorized_role
            && Self::is_active_assignment(actor, who, role))
        .then(Vec::new)
    }

    fn govern_office(
        who: T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        actor_role: &RoleCodeOf,
        change: GovernmentOfficeChange,
        action: GovernmentOfficeAction,
        reference: [u8; 32],
    ) -> DispatchResult {
        let code = Institutions::<T>::get(cid)
            .ok_or(Error::<T>::InstitutionNotFound)?
            .institution_code;
        let province = cid_scope_codes(cid)
            .map_err(|_| Error::<T>::InvalidInstitutionCode)?
            .0;
        let rule =
            procedure(code, &change.role, province).ok_or(Error::<T>::RegistryAuthorityDenied)?;
        let role =
            RoleCodeOf::try_from(change.role.clone()).map_err(|_| Error::<T>::InvalidRoleCode)?;
        Self::validate_office_change(cid, province, &role, &change, rule, false)?;

        if action == GovernmentOfficeAction::Nominate {
            let mut state = GovernmentOfficeCases::<T>::get(cid, &role).unwrap_or_default();
            if state.regular_rejections < 3 {
                if let Some(member) = &change.member {
                    ensure!(
                        !state.rejected_nominees.contains(&member.person),
                        Error::<T>::RegistrationRoleChangeDenied
                    );
                }
            }
            state.previous = change.previous.clone();
            state.pending = Some(change.clone());
            if let Procedure::Legislature { body, .. } = rule {
                let vote = T::GovernmentAppointments::create_vote(
                    who,
                    actor,
                    actor_role,
                    cid,
                    body,
                    state.regular_rejections == 3,
                    (cid, &change).encode(),
                )?;
                state.vote = Some(vote);
                GovernmentOfficeVoteById::<T>::insert(vote, (cid, &role));
            }
            GovernmentOfficeCases::<T>::insert(cid, role, state);
            return Ok(());
        }

        Self::write_office_assignment(cid, role, change, rule, reference)
    }

    fn write_office_assignment(
        cid: &CidNumberOf<T>,
        role: RoleCodeOf,
        change: GovernmentOfficeChange,
        rule: Procedure,
        reference: [u8; 32],
    ) -> DispatchResult {
        let spec = entitybase::roles::for_institution(cid)
            .find(|spec| spec.role_code.as_bytes() == role.as_slice())
            .ok_or(Error::<T>::AssignmentRoleNotFound)?;
        let mut rows = InstitutionRoleAssignments::<T>::get(cid, &role);
        if let Some(previous) = &change.previous {
            let previous = previous.as_slice();
            rows.retain(|row| row.person_cid.as_slice() != previous);
        }
        if let Some(member) = change.member {
            let term_required = matches!(rule, Procedure::Legislature { .. })
                || InstitutionRoles::<T>::get(cid, &role).is_some_and(|role| role.term_required);
            let definition = entitybase::InstitutionRole {
                cid_number: cid.clone(),
                role_code: role.clone(),
                role_name: spec
                    .role_name
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidRoleName)?,
                term_required,
                role_status: entitybase::InstitutionRoleStatus::Active,
                seats: entitybase::roles::capacity(&spec, T::MaxRoleEntries::get()),
            };
            let record = Self::appointment_record(
                &definition,
                member.person,
                member.term_start,
                member.term_end,
                reference,
            )?;
            if matches!(rule, Procedure::Legislature { .. }) {
                GovernmentOfficeTerms::<T>::mutate((cid, &role), &record.person_cid, |count| {
                    *count += 1
                });
            }
            rows.try_push(record.clone())
                .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
            if role.as_slice() == ROLE_CODE_COMMANDER {
                Self::sync_joint_staff(
                    change.previous.as_deref(),
                    Some(&record.person_cid),
                    reference,
                )?;
            }
            InstitutionRoles::<T>::insert(cid, &role, definition);
            UsedRoleCodes::<T>::insert(cid, &role, true);
        } else if role.as_slice() == ROLE_CODE_COMMANDER {
            Self::sync_joint_staff(change.previous.as_deref(), None, reference)?;
        }
        Self::put_role_assignments(cid, &role, rows);
        GovernmentOfficeCases::<T>::remove(cid, role);
        Ok(())
    }

    fn sync_joint_staff(
        previous: Option<&[u8]>,
        person: Option<&CidNumberOf<T>>,
        reference: [u8; 32],
    ) -> DispatchResult {
        let cid = CidNumberOf::<T>::try_from(
            federal_genesis_identity(*b"JOS\0", None)
                .ok_or(Error::<T>::InstitutionNotFound)?
                .to_vec(),
        )
        .map_err(|_| Error::<T>::InvalidCidNumber)?;
        ensure!(
            Institutions::<T>::contains_key(&cid),
            Error::<T>::InstitutionNotFound
        );
        let role = RoleCodeOf::truncate_from(ROLE_CODE_CHIEF_OF_STAFF.to_vec());
        let spec = entitybase::roles::for_institution(&cid)
            .find(|spec| spec.role_code.as_bytes() == role.as_slice())
            .ok_or(Error::<T>::AssignmentRoleNotFound)?;
        let definition = entitybase::InstitutionRole {
            cid_number: cid.clone(),
            role_code: role.clone(),
            role_name: spec
                .role_name
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::InvalidRoleName)?,
            term_required: false,
            role_status: entitybase::InstitutionRoleStatus::Active,
            seats: entitybase::roles::capacity(&spec, T::MaxRoleEntries::get()),
        };
        Self::change_role_assignments(&cid, &role, |rows| -> DispatchResult {
            if let Some(previous) = previous {
                rows.retain(|row| row.person_cid.as_slice() != previous);
            }
            if let Some(person) = person {
                ensure!(
                    rows.iter().all(|row| &row.person_cid != person),
                    Error::<T>::DuplicateAssignment
                );
                ensure!(
                    rows.len() < definition.seats as usize,
                    Error::<T>::FixedRoleSeatsMismatch
                );
                let assignment =
                    Self::appointment_record(&definition, person.to_vec(), 0, 0, reference)?;
                rows.try_push(assignment)
                    .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
            }
            Ok(())
        })?;
        InstitutionRoles::<T>::insert(&cid, &role, definition);
        UsedRoleCodes::<T>::insert(&cid, &role, true);
        Ok(())
    }

    fn validate_office_change(
        cid: &CidNumberOf<T>,
        province: [u8; 2],
        role: &RoleCodeOf,
        change: &GovernmentOfficeChange,
        rule: Procedure,
        adjudicated: bool,
    ) -> DispatchResult {
        ensure!(
            change.previous.is_some() || change.member.is_some(),
            Error::<T>::GovernanceResultEmpty
        );
        let rows: RoleAssignmentsOf<T> = InstitutionRoleAssignments::<T>::get(cid, role);
        if let Some(previous) = &change.previous {
            ensure!(
                rows.iter().any(|row| row.person_cid.as_slice() == previous),
                Error::<T>::InvalidAssignmentPerson
            );
        }
        let Some(member) = &change.member else {
            return Ok(());
        };
        let person = CidNumberOf::<T>::try_from(member.person.clone())
            .map_err(|_| Error::<T>::InvalidAssignmentPerson)?;
        ensure!(
            Self::has_person_binding(&person),
            Error::<T>::InvalidAssignmentPerson
        );
        ensure!(
            rows.iter().all(|row| row.person_cid != person
                || change.previous.as_deref() == Some(person.as_slice())),
            Error::<T>::DuplicateAssignment
        );
        let count = rows
            .len()
            .saturating_sub(usize::from(change.previous.is_some()))
            + 1;
        let spec = entitybase::roles::for_institution(cid)
            .find(|spec| spec.role_code.as_bytes() == role.as_slice())
            .ok_or(Error::<T>::AssignmentRoleNotFound)?;
        let capacity = match entitybase::seats::limit::<T::SeatPopulation>(cid,&role) {
            entitybase::seats::SeatLimit::Other => entitybase::roles::capacity(&spec,T::MaxRoleEntries::get()),
            entitybase::seats::SeatLimit::Known(seats) => seats,
            entitybase::seats::SeatLimit::Unknown => return Err(Error::<T>::FixedRoleSeatsMismatch.into()),
        };
        ensure!(count <= capacity as usize, Error::<T>::FixedRoleSeatsMismatch);
        if let Procedure::Legislature { body, .. } = rule {
            let (age, birth_province, residence_province, years) = match role.as_slice() {
                ROLE_CODE_GOVERNOR | ROLE_CODE_LIEUTENANT_GOVERNOR => {
                    (30, Some(province), Some(province), 10)
                }
                ROLE_CODE_DEPARTMENT_SECRETARY | ROLE_CODE_DEPUTY_DEPARTMENT_SECRETARY => {
                    (25, None, Some(province), 10)
                }
                _ => (30, None, None, 15),
            };
            let today = <T::TimeProvider as UnixTime>::now().as_secs() / 86_400;
            let term_is_current = if adjudicated {
                u64::from(member.term_end) >= today
            } else {
                u64::from(member.term_start) >= today
            };
            ensure!(
                matches!(body, Legislature::National) == residence_province.is_none()
                    && term_is_current
                    && T::GovernmentAppointments::five_year_term(
                        member.term_start,
                        member.term_end
                    )
                    && GovernmentOfficeTerms::<T>::get((cid, role), &person) < 2
                    && GovernmentResidenceQualifications::<T>::get(&person, residence_province)
                        >= years
                    && T::GovernmentAppointments::candidate_qualifies(&person, age, birth_province),
                Error::<T>::InvalidAssignmentPerson
            );
        }
        Ok(())
    }
}

/// 将代表机关的真实终态保存到任免记录，供后续审阅。 / Keep the representative outcome in the appointment case.
pub struct GovernmentAppointmentVoteExecutor<T>(core::marker::PhantomData<T>);

impl<T: Config> voteengine::LegislateVoteResultCallback for GovernmentAppointmentVoteExecutor<T> {
    fn execution_weight() -> Weight {
        T::DbWeight::get()
            .reads_writes(4, 2)
            .saturating_add(Weight::from_parts(50_000_000, 32_768))
    }

    fn terminal_weight() -> Weight {
        Self::execution_weight()
    }

    fn on_legislation_vote_finalized(
        id: u128,
        approved: bool,
    ) -> Result<voteengine::ProposalExecutionOutcome, DispatchError> {
        use voteengine::ProposalExecutionOutcome::*;
        if !voteengine::Pallet::<T>::is_proposal_owner(id, APPOINTMENT_VOTE_OWNER) {
            return Ok(Ignored);
        }
        ensure!(
            voteengine::Pallet::<T>::is_callback_execution_scope(id),
            DispatchError::BadOrigin
        );
        let (cid, role) = GovernmentOfficeVoteById::<T>::get(id)
            .ok_or(DispatchError::Other("appointment vote index missing"))?;
        if approved {
            let applied: DispatchResult = frame_support::storage::with_storage_layer(|| {
                let state = GovernmentOfficeCases::<T>::get(&cid, &role)
                    .ok_or(DispatchError::Other("appointment case missing"))?;
                ensure!(
                    state.vote == Some(id),
                    DispatchError::Other("appointment vote index mismatch")
                );
                let change = state
                    .pending
                    .ok_or(DispatchError::Other("appointment payload missing"))?;
                let institution =
                    Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
                ensure!(
                    Pallet::<T>::government_office_target(&cid, institution.institution_code),
                    Error::<T>::RegistryAuthorityDenied
                );
                let plan = voteengine::Pallet::<T>::proposal_vote_plan(id)
                    .ok_or(DispatchError::Other("appointment proposal plan missing"))?;
                ensure!(
                    plan.business_object_hash
                        == sp_io::hashing::blake2_256(&(&cid, &change).encode()),
                    DispatchError::Other("appointment proposal content mismatch")
                );
                let province = cid_scope_codes(&cid)
                    .map_err(|_| Error::<T>::InvalidInstitutionCode)?
                    .0;
                let rule = procedure(institution.institution_code, &role, province)
                    .ok_or(Error::<T>::RegistryAuthorityDenied)?;
                ensure!(
                    matches!(rule, Procedure::Legislature { .. }),
                    Error::<T>::RegistryAuthorityDenied
                );
                Pallet::<T>::validate_office_change(&cid, province, &role, &change, rule, true)?;
                let revision = crate::AppointmentRevision::<T>::get(&cid)
                    .checked_add(1)
                    .ok_or(Error::<T>::RoleNonceOverflow)?;
                let reference = entitybase::institution_governance::registration_reference(
                    APPOINTMENT_VOTE_OWNER,
                    &(&cid, &role, id, revision, &change),
                );
                Pallet::<T>::write_office_assignment(&cid, role.clone(), change, rule, reference)?;
                crate::AppointmentRevision::<T>::insert(&cid, revision);
                GovernmentOfficeVoteById::<T>::remove(id);
                Ok(())
            });
            return Ok(if applied.is_ok() {
                Executed
            } else {
                RetryableFailed
            });
        }
        GovernmentOfficeCases::<T>::try_mutate(&cid, &role, |maybe| {
            let state = maybe
                .as_mut()
                .ok_or(DispatchError::Other("appointment case missing"))?;
            ensure!(
                state.vote == Some(id),
                DispatchError::Other("appointment vote index mismatch")
            );
            state.vote = None;
            let pending = state.pending.take();
            if state.regular_rejections < 3 {
                state.regular_rejections += 1;
                if let Some(CommissionerAppointment { person, .. }) =
                    pending.and_then(|change| change.member)
                {
                    state.rejected_nominees.push(person);
                }
            } else {
                state.major_rejections += 1;
            }
            GovernmentOfficeVoteById::<T>::remove(id);
            Ok(Executed)
        })
    }

    fn on_execution_failed_terminal(id: u128) -> DispatchResult {
        if let Some((cid, role)) = GovernmentOfficeVoteById::<T>::take(id) {
            if GovernmentOfficeCases::<T>::get(&cid, &role)
                .is_some_and(|state| state.vote == Some(id))
            {
                GovernmentOfficeCases::<T>::remove(cid, role);
            }
        }
        Ok(())
    }
}

impl<T: Config> Pallet<T> {
    /// 受保护任职的已审阅状态包含岗位与专用修订号。 / State reviewed for protected appointments.
    pub fn appointment_state_hash(
        cid: &CidNumberOf<T>,
        change: &InstitutionAppointment,
    ) -> Option<[u8; 32]> {
        let institution = Institutions::<T>::get(cid)?;
        if let InstitutionAppointment::ReserveMembers(_) = change {
            let spec = entitybase::roles::reserve_appointment_role(institution.institution_code, cid)?;
            let role = RoleCodeOf::try_from(spec.role_code.as_bytes().to_vec()).ok()?;
            return Some(entitybase::institution_governance::registration_state_hash(
                crate::MODULE_TAG,
                &(
                    cid,
                    &role,
                    spec.seats.min,
                    spec.seats.max,
                    InstitutionRoleAssignments::<T>::get(cid, &role),
                    crate::pallet::ConfigurationRevision::<T>::get(cid),
                    crate::pallet::AppointmentRevision::<T>::get(cid),
                ),
            ));
        }
        let lr = RoleCodeOf::try_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()).ok()?;
        let admin = RoleCodeOf::try_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec()).ok()?;
        let office_role = match change {
            InstitutionAppointment::GovernmentOffice { change, .. } => Some(&change.role),
            _ => None,
        };
        let role_state = if let Some(role) = office_role {
            let code = RoleCodeOf::try_from(role.clone()).ok()?;
            Some((
                Self::role_definition(cid, &code),
                InstitutionRoleAssignments::<T>::get(cid, &code),
                InstitutionRolePermissions::<T>::get(cid, &code),
                crate::GovernmentOfficeCases::<T>::get(cid, &code),
            ))
        } else {
            None
        };
        let residence = match change {
            InstitutionAppointment::GovernmentResidence {
                person, province, ..
            } => {
                let person = CidNumberOf::<T>::try_from(person.clone()).ok()?;
                Some(crate::GovernmentResidenceQualifications::<T>::get(
                    person, province,
                ))
            }
            _ => None,
        };
        Some(entitybase::institution_governance::registration_state_hash(
            crate::MODULE_TAG,
            &(
                cid,
                institution.legal_representative,
                crate::pallet::InstitutionRegistrarByCid::<T>::get(cid),
                InstitutionRoleAssignments::<T>::get(cid, lr),
                InstitutionRoleAssignments::<T>::get(cid, admin),
                role_state,
                residence,
                crate::pallet::ConfigurationRevision::<T>::get(cid),
                crate::pallet::AppointmentRevision::<T>::get(cid),
            ),
        ))
    }

    pub(crate) fn apply_appointment(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        actor: CidNumberOf<T>,
        actor_role: RoleCodeOf,
        request: AppointmentRequest,
        approvals: Vec<entitybase::institution_governance::RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        let now = <T::TimeProvider as UnixTime>::now().as_secs();
        ensure!(request.expires_at > now, Error::<T>::StaleRegistrationState);
        use voteengine::CitizenIdentityReader as _;
        use entitybase::appointments::{appointment_review_hash, RegistryAppointmentAuthority};
        use manage::approval::appointment_approved;
        let registry = RegistryAppointmentAuthority::for_actor(&actor, &cid);
        let signers = Self::appointment_signers(&who, &cid, &actor, &actor_role, &request.change)
            .ok_or(Error::<T>::RegistryAuthorityDenied)?;
        let target_hash = Self::appointment_state_hash(&cid, &request.change)
            .ok_or(Error::<T>::StaleRegistrationState)?;
        ensure!(
            appointment_review_hash(target_hash, &actor, &signers) == request.expected,
            Error::<T>::StaleRegistrationState
        );
        if signers.is_empty() {
            ensure!(registry.is_none() && approvals.is_empty(), Error::<T>::InvalidRegistrationAction);
        } else {
            let genesis = frame_system::Pallet::<T>::block_hash(
                frame_system::pallet_prelude::BlockNumberFor::<T>::default(),
            );
            ensure!(
                appointment_approved(
                    &genesis,
                    &cid,
                    &request,
                    &signers,
                    &approvals,
                    &who,
                    &actor_role,
                    |wallet| T::CitizenIdentityReader::person_cid(wallet).map(|cid| cid.to_vec()),
                    T::RegistryAuthority::verify_role_signature,
                    registry.map(|authority| (authority, actor.as_slice())),
                    |signers, signed| {
                        if let Some(authority) = registry {
                            authority.quorum(signed)
                        } else {
                            Self::presidential_appointment_quorum(signers, signed)
                                .unwrap_or_else(|| manage::approval::configuration_quorum(signers, signed))
                        }
                    },
                ),
                Error::<T>::PermissionDenied
            );
        }
        let next = crate::pallet::AppointmentRevision::<T>::get(&cid)
            .checked_add(1)
            .ok_or(Error::<T>::RoleNonceOverflow)?;
        let reference = entitybase::institution_governance::registration_reference(
            crate::MODULE_TAG,
            &(&cid, &actor, &actor_role, next, &request),
        );
        match request.change {
            InstitutionAppointment::Representative(change) => {
                Self::appoint_representative(&cid, change, reference)?;
            }
            InstitutionAppointment::Administrator { previous, person } => {
                let source = if registry.is_some() {
                    InstitutionAssignmentSource::Registry
                } else {
                    InstitutionAssignmentSource::NominationAppointment
                };
                Self::appoint_administrator(&cid, previous, person, reference, source)?;
            }
            InstitutionAppointment::ReserveMembers(people) => {
                ensure!(actor == cid, Error::<T>::RegistryAuthorityDenied);
                Self::set_reserve_members(&cid, people, &reference)?;
            }
            InstitutionAppointment::AccountAdministrators(targets) => {
                ensure!(registry.is_some(), Error::<T>::RegistryAuthorityDenied);
                Self::set_account_administrators(&cid, targets, &reference, InstitutionAssignmentSource::Registry)?;
            }
            InstitutionAppointment::GovernmentOffice { change, action } => {
                Self::govern_office(
                    who.clone(),
                    &cid,
                    &actor,
                    &actor_role,
                    change,
                    action,
                    reference,
                )?;
            }
            InstitutionAppointment::GovernmentResidence {
                person,
                province,
                completed_years,
            } => {
                Self::certify_government_residence(person, province, completed_years)?;
            }

        }
        crate::pallet::AppointmentRevision::<T>::insert(&cid, next);
        Self::deposit_event(crate::pallet::Event::<T>::InstitutionRolesRegistered {
            cid_number: cid,
            submitter: who,
        });
        Ok(())
    }

    /// 返回当前任免所需的独立岗位签署。 / Resolve the current approval roles for a protected appointment.
    pub fn appointment_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
        change: &InstitutionAppointment,
    ) -> Option<Vec<entitybase::institution_governance::ConfigurationSigner>> {
        use entitybase::institution_governance::RegistryAppointmentAuthority;
        use manage::approval::configuration_threshold;
        use entitybase::InstitutionRoleQuery as _;
        let institution = Institutions::<T>::get(cid)?;
        let protected_people = matches!(
            change,
            InstitutionAppointment::Representative(_)
                | InstitutionAppointment::Administrator { .. }
        );
        if matches!(change, InstitutionAppointment::ReserveMembers(_)) {
            entitybase::roles::reserve_appointment_role(institution.institution_code, cid)?;
            if actor != cid {
                return None;
            }
            let signers = Self::current_configuration_signers(
                cid,
                institution.legal_representative.as_ref().map(|lr| lr.person_cid.as_slice()),
            );
            configuration_threshold(&signers)?;
            return Self::is_active_assignment(cid, who, role)
                .then_some(signers)
                .filter(|signers| signers.iter().any(|signer| signer.role == role.as_slice()));
        }
        if RegistryAppointmentAuthority::for_actor(actor, cid).is_some() {
            if !protected_people && !matches!(change, InstitutionAppointment::AccountAdministrators(_)) {
                return None;
            }
            let registrar = crate::pallet::InstitutionRegistrarByCid::<T>::get(cid);
            return T::RegistryAuthority::registry_appointment_signers(
                who, actor, role, cid, institution.institution_code, registrar.as_ref().map(|cid| cid.as_slice()),
            );
        }

        if institution.institution_code == *b"CREG" {
            return None;
        }
        match change {
            InstitutionAppointment::GovernmentOffice { change, action } => {
                return Self::office_signers(who, cid, actor, role, change, *action)
            }
            InstitutionAppointment::GovernmentResidence { .. } => {
                return Self::residence_signers(who, cid, actor, role)
            }
            _ => {}
        }
        if actor.as_slice() == presidential_office_cid() && actor != cid {
            return protected_people
                .then(|| Self::presidential_target_signers(who, cid, actor, role))
                .flatten();
        }
        None
    }

    pub(crate) fn appoint_representative(
        cid: &CidNumberOf<T>,
        change: InstitutionLegalRepresentativeChange,
        reference: [u8; 32],
    ) -> DispatchResult {
        let role_code = RoleCodeOf::truncate_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec());
        let role = InstitutionRoles::<T>::get(cid, &role_code)
            .ok_or(Error::<T>::AssignmentRoleNotFound)?;
        let previous = Institutions::<T>::get(cid)
            .ok_or(Error::<T>::InstitutionNotFound)?
            .legal_representative;
        let mut assignments = RoleAssignmentsOf::<T>::default();
        let representative = match change {
            InstitutionLegalRepresentativeChange::Set {
                family_name,
                given_name,
                person_cid,
            } => {
                ensure!(
                    entitybase::valid_legal_representative_name(&family_name)
                        && entitybase::valid_legal_representative_name(&given_name),
                    Error::<T>::EmptyLegalRepresentativeName
                );
                ensure!(
                    previous
                        .as_ref()
                        .is_none_or(|old| old.person_cid.as_slice() != person_cid
                            || old.family_name.as_slice() != family_name
                            || old.given_name.as_slice() != given_name),
                    Error::<T>::GovernanceResultEmpty
                );
                let assigned = Self::appointment_record(&role, person_cid, 0, 0, reference)?;
                let representative = entitybase::LegalRepresentative {
                    family_name: family_name
                        .try_into()
                        .map_err(|_| Error::<T>::EmptyLegalRepresentativeName)?,
                    given_name: given_name
                        .try_into()
                        .map_err(|_| Error::<T>::EmptyLegalRepresentativeName)?,
                    person_cid: assigned.person_cid.clone(),
                };
                assignments
                    .try_push(assigned)
                    .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
                Some(representative)
            }
            InstitutionLegalRepresentativeChange::Clear => {
                ensure!(previous.is_some(), Error::<T>::GovernanceResultEmpty);
                None
            }
        };
        ensure!(
            entitybase::roles::valid_assignment_count(
                entitybase::roles::LEGAL_REPRESENTATIVE.seats,
                assignments.len()
            ),
            Error::<T>::FixedRoleSeatsMismatch
        );
        Institutions::<T>::mutate(cid, |info| {
            if let Some(info) = info {
                info.legal_representative = representative;
            }
        });
        Self::put_role_assignments(cid, &role_code, assignments);
        Ok(())
    }

    pub(crate) fn appoint_administrator(
        cid: &CidNumberOf<T>,
        previous: Option<Vec<u8>>,
        person: Option<Vec<u8>>,
        reference: [u8; 32],
        source: InstitutionAssignmentSource,
    ) -> DispatchResult {
        ensure!(previous != person, Error::<T>::GovernanceResultEmpty);
        let role = Self::system_administrator(cid).ok_or(Error::<T>::AssignmentRoleNotFound)?;
        Self::change_role_assignments(cid, &role.role_code, |rows| {
            if let Some(person) = person.as_ref() {
                ensure!(
                    rows.iter().all(|row| row.person_cid.as_slice() != person),
                    Error::<T>::DuplicateAssignment
                );
            }
            match (previous, person) {
                (Some(old), replacement) => {
                    let index = rows
                        .iter()
                        .position(|row| row.person_cid.as_slice() == old)
                        .ok_or(Error::<T>::InvalidAssignmentPerson)?;
                    if let Some(person) = replacement {
                        let mut row = Self::appointment_record(&role, person, 0, 0, reference)?;
                        row.assignment_source = source;
                        rows[index] = row;
                    } else {
                        rows.remove(index);
                    }
                }
                (None, Some(person)) => {
                    ensure!(
                        rows.len() < role.seats as usize,
                        Error::<T>::FixedRoleSeatsMismatch
                    );
                    let mut row = Self::appointment_record(&role, person, 0, 0, reference)?;
                    row.assignment_source = source;
                    rows.try_push(row)
                        .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
                }
                (None, None) => return Err(Error::<T>::GovernanceResultEmpty.into()),
            }
            Ok(())
        })
    }

    fn appoint_commissioners(
        cid: &CidNumberOf<T>,
        members: Vec<CommissionerAppointment>,
        reference: [u8; 32],
    ) -> DispatchResult {
        let code = Institutions::<T>::get(cid).ok_or(Error::<T>::InstitutionNotFound)?.institution_code;
        let (spec, term_required) = Self::federal_commissioner_role(cid, code)
            .or_else(|| Self::city_commissioner_role(cid, code))
            .ok_or(Error::<T>::RegistryAuthorityDenied)?;
        ensure!(entitybase::roles::valid_assignment_count(spec.seats, members.len()),
            Error::<T>::FixedRoleSeatsMismatch);
        let role_code = RoleCodeOf::try_from(spec.role_code.as_bytes().to_vec())
            .map_err(|_| Error::<T>::InvalidRoleCode)?;
        if !InstitutionRoles::<T>::contains_key(cid, &role_code) {
            InstitutionRoles::<T>::insert(cid, &role_code, InstitutionRole {
                cid_number: cid.clone(),
                role_code: role_code.clone(),
                role_name: AccountNameOf::<T>::truncate_from(spec.role_name.as_bytes().to_vec()),
                term_required,
                role_status: InstitutionRoleStatus::Active,
                seats: entitybase::roles::capacity(&spec, T::MaxRoleEntries::get()),
            });
            UsedRoleCodes::<T>::insert(cid, &role_code, true);
            if !term_required {
                Self::store_genesis_fixed_role_permissions(cid, &role_code)?;
            }
        }
        let role = InstitutionRoles::<T>::get(cid, &role_code)
            .ok_or(Error::<T>::AssignmentRoleNotFound)?;
        ensure!(role.cid_number == *cid && role.role_code == role_code
            && role.term_required == term_required && members.len() <= role.seats as usize,
            Error::<T>::FixedRoleSeatsMismatch);
        let previous = InstitutionRoleAssignments::<T>::get(cid, &role_code);
        let mut assignments = RoleAssignmentsOf::<T>::default();
        let mut seen = BTreeSet::new();
        for member in members {
            ensure!(
                seen.insert(member.person.clone()),
                Error::<T>::DuplicateAssignment
            );
            let unchanged = previous.iter().find(|row| {
                row.person_cid.as_slice() == member.person.as_slice()
                    && row.term_start == member.term_start
                    && row.term_end == member.term_end
                    && row.assignment_status == InstitutionAssignmentStatus::Active
            });
            let row = match unchanged {
                Some(row) => row.clone(),
                None => {
                    let mut row = Self::appointment_record(
                        &role, member.person, member.term_start, member.term_end, reference,
                    )?;
                    row.assignment_source = InstitutionAssignmentSource::InstitutionGovernance;
                    row
                }
            };
            assignments
                .try_push(row)
                .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
        }
        ensure!(assignments != previous, Error::<T>::GovernanceResultEmpty);
        Self::put_role_assignments(cid, &role_code, assignments);
        Ok(())
    }

    /// 按既有岗位、人员和任期规则构造任职记录。
    pub fn appointment_record(
        role: &InstitutionRoleOf<T>,
        person: Vec<u8>,
        start: u32,
        end: u32,
        reference: [u8; 32],
    ) -> Result<InstitutionAssignmentOf<T>, sp_runtime::DispatchError> {
        ensure!(
            role.role_status == InstitutionRoleStatus::Active,
            Error::<T>::AssignmentRoleNotFound
        );
        ensure!(
            Self::has_person_binding(&person),
            Error::<T>::InvalidAssignmentPerson
        );
        Self::ensure_governance_assignment_term(role, start, end)?;
        Ok(InstitutionAssignment {
            cid_number: role.cid_number.clone(),
            person_cid: person
                .try_into()
                .map_err(|_| Error::<T>::InvalidAssignmentPerson)?,
            role_code: role.role_code.clone(),
            term_start: start,
            term_end: end,
            assignment_source: InstitutionAssignmentSource::NominationAppointment,
            assignment_source_ref: reference
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::AssignmentSourceRefEmpty)?,
            assignment_status: InstitutionAssignmentStatus::Active,
        })
    }
}

impl<T: pallet::Config> InstitutionLegalRepresentativeQuery<T::AccountId> for pallet::Pallet<T> {
    fn legal_representative(cid_number: &[u8]) -> Option<T::AccountId> {
        let cid_number = pallet::CidNumberOf::<T>::try_from(cid_number.to_vec()).ok()?;
        let representative = pallet::Institutions::<T>::get(cid_number)?.legal_representative?;
        let person_cid = CidNumber::try_from(representative.person_cid.into_inner()).ok()?;
        if !Self::has_candidate_identity(&person_cid) {
            return None;
        }
        T::CitizenIdentityReader::person_account(&person_cid)
    }

    fn legal_representative_cid(cid_number: &[u8]) -> Option<Vec<u8>> {
        let cid_number = pallet::CidNumberOf::<T>::try_from(cid_number.to_vec()).ok()?;
        pallet::Institutions::<T>::get(cid_number)?
            .legal_representative
            .map(|representative| representative.person_cid.to_vec())
    }
}


impl<T: Config> Pallet<T> {
    pub(crate) fn seed_security_office_appointments() {
        use entitybase::roles::FSC_FIXED_ROLES;
        use genesis::cid::{
            code::{institution_code_from_cid_number, FSC},
            country::country_zf::{COUNTRY_ZF, FSC_GOVERNANCE_THRESHOLD},
        };
        use genesis::genesis::{
            LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER, LEGAL_REPRESENTATIVE_FAMILY_NAME,
            LEGAL_REPRESENTATIVE_GIVEN_NAME,
        };
        let node = COUNTRY_ZF.iter()
            .find(|node| institution_code_from_cid_number(node.cid_number) == Some(FSC))
            .expect("genesis security office");
        let cid: CidNumberOf<T> = node.cid_number.as_bytes().to_vec().try_into().expect("security office CID fits");
        assert_eq!(FSC_FIXED_ROLES.len(), 2);
        assert_eq!(FSC_GOVERNANCE_THRESHOLD, 2);

        let person = CidNumber::try_from(LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes().to_vec())
            .expect("genesis legal representative CID fits");
        if T::CitizenIdentityReader::person_account(&person).is_some() {
            let person: CidNumberOf<T> = person.to_vec().try_into().expect("security office person CID fits");
            Institutions::<T>::mutate(&cid, |entry| {
                entry.as_mut().expect("security office already registered").legal_representative =
                    Some(entitybase::LegalRepresentative {
                        family_name: LEGAL_REPRESENTATIVE_FAMILY_NAME.as_bytes().to_vec().try_into().expect("family name fits"),
                        given_name: LEGAL_REPRESENTATIVE_GIVEN_NAME.as_bytes().to_vec().try_into().expect("given name fits"),
                        person_cid: person.clone(),
                    });
            });
            for code in FSC_FIXED_ROLES {
                let role_code = RoleCodeOf::try_from(code.to_vec()).expect("security office role code fits");
                let rows: RoleAssignmentsOf<T> = vec![InstitutionAssignment {
                    cid_number: cid.clone(),
                    person_cid: person.clone(),
                    role_code: role_code.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: InstitutionAssignmentStatus::Active,
                }].try_into().expect("one security office appointment per role");
                Self::put_role_assignments(&cid, role_code, rows);
            }
        }
        crate::InstitutionGovernanceThresholds::<T>::insert(&cid, FSC_GOVERNANCE_THRESHOLD);
    }
}
