//! 联邦注册局归属机构的专属任免授权。 / Federal Registry authorization for appointments at institutions registered with it.

use entitybase::{
    configuration::ConfigurationSigner, roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
    InstitutionRoleQuery,
};
use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
use sp_std::vec::Vec;

use crate::{CidNumberOf, Config, Error, GovernmentResidenceQualifications, Pallet, RoleCodeOf};
use frame_support::ensure;
use genesis::cid::code::InstitutionCode;
use sp_runtime::DispatchResult;

impl<T: Config> Pallet<T> {
    pub(crate) fn seed_federal_registry_roles() {
        let cid = FEDERAL_REGISTRY_CID.as_bytes().to_vec().try_into().expect("genesis federal registry CID");
        Self::seed_fixed_roles(&cid).expect("genesis federal registry roles");
    }

    pub(crate) fn federal_commissioner_role(cid: &[u8], code: InstitutionCode) -> Option<(entitybase::roles::RoleSpec, bool)> {
        (code == genesis::cid::code::FRG && cid == FEDERAL_REGISTRY_CID.as_bytes())
            .then_some((entitybase::roles::FEDERAL_REGISTRY_COMMISSIONER, false))
    }

    pub(crate) fn residence_signers(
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

    pub(crate) fn certify_government_residence(
        raw_person: Vec<u8>,
        province: Option<[u8; 2]>,
        completed_years: u8,
    ) -> DispatchResult {
        let person = CidNumberOf::<T>::try_from(raw_person)
            .map_err(|_| Error::<T>::InvalidAssignmentPerson)?;
        let citizen = engingcore::CidNumber::try_from(person.to_vec())
            .map_err(|_| Error::<T>::InvalidAssignmentPerson)?;
        ensure!(
            Self::has_candidate_identity(&citizen)
                && province.is_none_or(|p| genesis::cid::code::province_code_text(&p).is_some())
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

    pub fn federal_registration_can_initialize_roles(actor: &[u8]) -> bool {
        actor == FEDERAL_REGISTRY_CID.as_bytes()
    }

    pub fn federal_appointment_signers(
        who: &T::AccountId,
        actor: &[u8],
        role: &[u8],
        registrar: Option<&[u8]>,
    ) -> Option<Vec<ConfigurationSigner>> {
        let federal = FEDERAL_REGISTRY_CID.as_bytes();
        if actor != federal
            || registrar != Some(federal)
            || role != ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
            || !Self::is_active_assignment(federal, who, role)
        {
            return None;
        }

        Some(Self::registry_approval_roster(federal, role))
    }
}
