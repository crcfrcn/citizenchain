//! 宪法规定的政府职务任免程序。 / Constitutional appointments to government offices.

use codec::{Decode, Encode};
use entitybase::institution_governance::{
    CommissionerAppointment, ConfigurationSigner, GovernmentOfficeAction, GovernmentOfficeChange,
    GovernmentOfficeProcedure, GovernmentOfficeStatus, InstitutionAppointment,
};
use entitybase::InstitutionRoleQuery;
use frame_support::{ensure, pallet_prelude::Get, traits::UnixTime, weights::Weight};
use primitives::{
    cid::{
        code::InstitutionCode,
        country::country_zf::FEDERAL_REGISTRY_CID,
        number::cid_scope_codes,
    },
    institution_constraints::{
        presidential_office_cid, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT,
    },
    roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
};
use scale_info::TypeInfo;
use sp_runtime::{DispatchError, DispatchResult};
use sp_std::vec::Vec;

use crate::{
    institution::role::RoleAssignmentsOf, CidNumberOf, Config, Error, GovernmentOfficeCases,
    GovernmentOfficeTerms, GovernmentOfficeVoteById, GovernmentResidenceQualifications,
    InstitutionRoleAssignments, InstitutionRoles, Institutions, Pallet, RoleCodeOf, UsedRoleCodes,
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

const NATIONAL_MINISTRIES: &[&[u8; 4]] = &[
    b"MFA\0", b"MDF\0", b"MHS\0", b"MCW\0", b"MHU\0", b"MAG\0", b"MCM\0", b"MFT\0", b"MEN\0",
    b"MTR\0",
];

fn procedure(code: InstitutionCode, role: &[u8], province: [u8; 2]) -> Option<Procedure> {
    use Authority::*;
    let national = Legislature::National;
    let provincial = Legislature::Provincial(province);
    match (code, role) {
        (code, b"SECRETARY") if NATIONAL_MINISTRIES.contains(&&code) => {
            Some(Procedure::Legislature {
                authority: President,
                body: national,
            })
        }
        (code, b"DEPUTY_SECRETARY") if NATIONAL_MINISTRIES.contains(&&code) => {
            Some(Procedure::Legislature {
                authority: Minister,
                body: national,
            })
        }
        (code, b"SECRETARY") if matches!(&code, b"ARM\0" | b"NAV\0" | b"AIR\0" | b"SPF\0") => {
            Some(Procedure::Direct(President))
        }
        (code, b"BUREAU_DIRECTOR")
            if matches!(
                &code,
                b"FSC\0" | b"FIB\0" | b"FSS\0" | b"FPR\0" | b"FRG\0" | b"NGB\0" | b"FDA\0"
            ) =>
        {
            Some(Procedure::Direct(President))
        }
        (code, b"CHIEF_OF_GENERAL_STAFF" | b"DEPUTY_CHIEF_OF_GENERAL_STAFF")
            if code == *b"JOS\0" =>
        {
            Some(Procedure::Direct(President))
        }
        (code, b"COMMANDER") if is_command(code) => Some(Procedure::Nomination {
            nominator: ChiefOfGeneralStaff,
            appoints: President,
        }),
        (code, b"DEPUTY_COMMANDER") if is_command(code) => Some(Procedure::Nomination {
            nominator: Commander,
            appoints: ChiefOfGeneralStaff,
        }),
        (code, b"GOVERNOR") if code == *b"PGV\0" => Some(Procedure::Legislature {
            authority: President,
            body: provincial,
        }),
        (code, b"LIEUTENANT_GOVERNOR") if code == *b"PGV\0" => Some(Procedure::Legislature {
            authority: Governor,
            body: provincial,
        }),
        (code, b"DEPARTMENT_SECRETARY") if is_provincial_department(code) => {
            Some(Procedure::Legislature {
                authority: Governor,
                body: provincial,
            })
        }
        (code, b"DEPUTY_DEPARTMENT_SECRETARY") if is_provincial_department(code) => {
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
    primitives::cid::country::country_zf::COUNTRY_ZF
        .iter()
        .find_map(|entry| {
            let cid = entry.cid_number.as_bytes();
            (primitives::cid::code::institution_code_from_cid_number(entry.cid_number)
                == Some(code)
                && province.is_none_or(|p| cid.starts_with(&p)))
            .then_some(cid)
        })
}

impl<T: Config> Pallet<T> {
    pub fn government_office_status(cid: &CidNumberOf<T>) -> Vec<GovernmentOfficeStatus> {
        let Some(institution) = Institutions::<T>::get(cid) else {
            return Vec::new();
        };
        let Ok((province, _)) = cid_scope_codes(cid) else {
            return Vec::new();
        };
        if !Self::federal_government_target(cid, institution.institution_code) {
            return Vec::new();
        }
        primitives::roles::for_institution(cid)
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
                        .and_then(engingcore::Pallet::<T>::proposals)
                        .is_some_and(|proposal| proposal.status == engingcore::STATUS_PASSED),
                })
            })
            .collect()
    }

    pub(super) fn federal_government_target(cid: &CidNumberOf<T>, code: InstitutionCode) -> bool {
        code != *b"CREG"
            && (primitives::institution_constraints::is_federal_government_institution(cid)
                || (primitives::cid::code::is_government_appointment_code(&code)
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
            InstitutionAppointment::GovernmentOffice { .. }
            | InstitutionAppointment::GovernmentResidence { .. } => {
                T::DbWeight::get().reads_writes(25, 12)
            }
            _ => Weight::zero(),
        }
    }

    pub(super) fn office_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        actor_role: &RoleCodeOf,
        change: &GovernmentOfficeChange,
        action: GovernmentOfficeAction,
    ) -> Option<Vec<ConfigurationSigner>> {
        let code = Institutions::<T>::get(cid)?.institution_code;
        if !Self::federal_government_target(cid, code) {
            return None;
        }
        let province = cid_scope_codes(cid).ok()?.0;
        let rule = procedure(code, &change.role, province)?;
        let role = RoleCodeOf::try_from(change.role.clone()).ok()?;
        Self::validate_office_change(cid, province, &role, change, rule, false).ok()?;
        let state = GovernmentOfficeCases::<T>::get(cid, &role).unwrap_or_default();
        if state.vote.is_some()
            || ((state.pending.is_some()
                || state.regular_rejections != 0
                || state.major_rejections != 0)
                && state.previous != change.previous)
        {
            return None;
        }
        let authority = match (rule, action) {
            (Procedure::Direct(authority), GovernmentOfficeAction::Apply) => authority,
            (Procedure::Nomination { nominator, .. }, GovernmentOfficeAction::Nominate) => {
                nominator
            }
            (Procedure::Nomination { appoints, .. }, GovernmentOfficeAction::Apply)
                if state.pending.as_ref() == Some(change) =>
            {
                appoints
            }
            (Procedure::Legislature { authority, .. }, GovernmentOfficeAction::Nominate)
                if state.regular_rejections < 3 =>
            {
                authority
            }
            (Procedure::Legislature { body, .. }, GovernmentOfficeAction::Nominate)
                if state.major_rejections < 3 =>
            {
                let house = T::GovernmentAppointments::house(body)?;
                return (actor.as_slice() == house
                    && actor_role.as_slice() == b"REPRESENTATIVE"
                    && Self::is_active_assignment(actor, who, actor_role))
                .then(Vec::new);
            }
            (Procedure::Legislature { authority, .. }, GovernmentOfficeAction::Apply)
                if state.regular_rejections == 3 && state.major_rejections == 3 =>
            {
                authority
            }
            _ => return None,
        };
        Self::office_authority_signers(who, cid, actor, actor_role, province, authority)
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
            return Self::presidential_approval_roster(who, actor, role);
        }
        let (author, authorized_role): (&[u8], &[u8]) = match authority {
            Authority::Minister => (cid.as_slice(), b"SECRETARY"),
            Authority::Governor => (
                federal_genesis_identity(*b"PGV\0", Some(province))?,
                b"GOVERNOR",
            ),
            Authority::DepartmentSecretary => (cid.as_slice(), b"DEPARTMENT_SECRETARY"),
            Authority::ChiefOfGeneralStaff => (
                federal_genesis_identity(*b"JOS\0", None)?,
                b"CHIEF_OF_GENERAL_STAFF",
            ),
            Authority::Commander => (cid.as_slice(), b"COMMANDER"),
            Authority::President => return None,
        };
        (actor.as_slice() == author
            && role.as_slice() == authorized_role
            && Self::is_active_assignment(actor, who, role))
        .then(Vec::new)
    }

    pub(super) fn presidential_approval_roster(
        who: &T::AccountId,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
    ) -> Option<Vec<ConfigurationSigner>> {
        if actor.as_slice() != presidential_office_cid()
            || !matches!(
                role.as_slice(),
                ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_PRESIDENT
            )
            || !Self::is_active_assignment(actor, who, role)
        {
            return None;
        }
        [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT]
            .into_iter()
            .map(|role| {
                let people = Self::snapshot_role_persons(actor, role);
                let [person] = people.as_slice() else {
                    return None;
                };
                Some(ConfigurationSigner {
                    role: role.to_vec(),
                    person: person.clone(),
                })
            })
            .collect()
    }

    pub(super) fn residence_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
    ) -> Option<Vec<ConfigurationSigner>> {
        (actor.as_slice() == FEDERAL_REGISTRY_CID.as_bytes()
            && actor == cid
            && role.as_slice() == ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
            && Self::is_active_assignment(actor, who, role))
        .then(Vec::new)
    }

    pub(super) fn certify_government_residence(
        raw_person: Vec<u8>,
        province: Option<[u8; 2]>,
        completed_years: u8,
    ) -> DispatchResult {
        let person = CidNumberOf::<T>::try_from(raw_person)
            .map_err(|_| Error::<T>::InvalidAssignmentPerson)?;
        let citizen = engingcore::CidNumber::try_from(person.to_vec()).map_err(|_| Error::<T>::InvalidAssignmentPerson)?;
        ensure!(
            Self::has_candidate_identity(&citizen)
                && province.is_none_or(|p| primitives::cid::code::province_code_text(&p).is_some())
                && completed_years <= 125,
            Error::<T>::InvalidAssignmentPerson
        );
        if completed_years == 0 {
            GovernmentResidenceQualifications::<T>::remove(person, province);
        } else {
            GovernmentResidenceQualifications::<T>::insert(person, province, completed_years);
        }
        Ok(())
    }

    pub(super) fn govern_office(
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
        let spec = primitives::roles::for_institution(cid)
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
                seats: spec.capacity(T::MaxRoleEntries::get()),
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
            if role.as_slice() == b"COMMANDER" {
                Self::sync_joint_staff(
                    change.previous.as_deref(),
                    Some(&record.person_cid),
                    reference,
                )?;
            }
            InstitutionRoles::<T>::insert(cid, &role, definition);
            UsedRoleCodes::<T>::insert(cid, &role, true);
        } else if role.as_slice() == b"COMMANDER" {
            Self::sync_joint_staff(change.previous.as_deref(), None, reference)?;
        }
        InstitutionRoleAssignments::<T>::insert(cid, &role, rows);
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
        let role = RoleCodeOf::truncate_from(b"CHIEF_OF_STAFF".to_vec());
        let spec = primitives::roles::for_institution(&cid)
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
            seats: spec.capacity(T::MaxRoleEntries::get()),
        };
        InstitutionRoleAssignments::<T>::try_mutate(&cid, &role, |rows| -> DispatchResult {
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
        let spec = primitives::roles::for_institution(cid)
            .find(|spec| spec.role_code.as_bytes() == role.as_slice())
            .ok_or(Error::<T>::AssignmentRoleNotFound)?;
        ensure!(
            count <= spec.capacity(T::MaxRoleEntries::get()) as usize,
            Error::<T>::FixedRoleSeatsMismatch
        );
        if let Procedure::Legislature { body, .. } = rule {
            let (age, birth_province, residence_province, years) = match role.as_slice() {
                b"GOVERNOR" | b"LIEUTENANT_GOVERNOR" => (30, Some(province), Some(province), 10),
                b"DEPARTMENT_SECRETARY" | b"DEPUTY_DEPARTMENT_SECRETARY" => {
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

impl<T: Config> engingcore::LegislationVoteResultCallback for GovernmentAppointmentVoteExecutor<T> {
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
    ) -> Result<engingcore::ProposalExecutionOutcome, DispatchError> {
        use engingcore::ProposalExecutionOutcome::*;
        if !engingcore::Pallet::<T>::is_proposal_owner(id, APPOINTMENT_VOTE_OWNER) {
            return Ok(Ignored);
        }
        ensure!(
            engingcore::Pallet::<T>::is_callback_execution_scope(id),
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
                    Pallet::<T>::federal_government_target(&cid, institution.institution_code),
                    Error::<T>::RegistryAuthorityDenied
                );
                let plan = engingcore::Pallet::<T>::proposal_vote_plan(id)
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
