//! 市注册局登记与受保护任免授权。 / Municipal registration and protected appointments.

use entitybase::{
    configuration::ConfigurationSigner,
    roles::{
        appointment_in_scope_at, is_registry_commissioner_role, ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
    },
    InstitutionRoleQuery,
};
use genesis::cid::{code::InstitutionCode, country::country_zf::FEDERAL_REGISTRY_CID};
use sp_std::vec::Vec;

use crate::{CidNumberOf, Config, InstitutionRegistrarByCid, Institutions, Pallet};

impl<T: Config> Pallet<T> {
    pub(crate) fn city_commissioner_role(cid: &[u8], code: InstitutionCode) -> Option<(entitybase::roles::RoleSpec, bool)> {
        (code == *b"CREG" && Self::city_registration_can_initialize_roles(cid))
            .then_some((entitybase::roles::CITY_REGISTRY_COMMISSIONER, true))
    }

    pub fn city_registration_can_initialize_roles(actor: &[u8]) -> bool {
        if !is_registry_commissioner_role(actor, ROLE_CODE_CITY_REGISTRY_COMMISSIONER) {
            return false;
        }
        let Ok(cid) = CidNumberOf::<T>::try_from(actor.to_vec()) else {
            return false;
        };
        Institutions::<T>::contains_key(&cid)
            && InstitutionRegistrarByCid::<T>::get(&cid)
                .is_some_and(|registrar| registrar.as_slice() == FEDERAL_REGISTRY_CID.as_bytes())
    }

    /// 市局签署前同时核对本市辖区及目标登记归属。
    pub fn city_appointment_signers(
        who: &T::AccountId,
        actor: &[u8],
        role: &[u8],
        target: &[u8],
        target_code: InstitutionCode,
        registrar: Option<&[u8]>,
    ) -> Option<Vec<ConfigurationSigner>> {
        let scope = genesis::cid::number::cid_scope_codes(target).ok()?;
        Self::city_appointment_signers_at(who, actor, role, target, target_code, registrar, scope)
    }

    /// 私权机构迁址后以当前注册地校验市局任免辖区。
    pub fn city_appointment_signers_at(
        who: &T::AccountId,
        actor: &[u8],
        role: &[u8],
        target: &[u8],
        target_code: InstitutionCode,
        registrar: Option<&[u8]>,
        scope: ([u8; 2], [u8; 3]),
    ) -> Option<Vec<ConfigurationSigner>> {
        if registrar != Some(actor)
            || role != ROLE_CODE_CITY_REGISTRY_COMMISSIONER
            || !appointment_in_scope_at(actor, role, target, target_code, scope)
            || !Self::city_registration_can_initialize_roles(actor)
            || !Self::is_active_assignment(actor, who, role)
        {
            return None;
        }
        Some(Self::registry_approval_roster(actor, role))
    }
}
