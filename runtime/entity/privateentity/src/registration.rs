//! 私权机构登记、资料更新和名称索引。 / Private registration, updates and name indexing.

use super::*;
use entitybase::institution_name::NameIndex;

use crate::roles::RoleCodeOf;
use entitybase::accounts::AccountRegistry;
use entitybase::institution_governance::{self, NewInstitutionRegistration};
use entitybase::registration::Registration;
use frame_support::pallet_prelude::*;

entitybase::impl_institution_registration!(private = true);

impl<T: Config> Pallet<T> {
    /// 允许私权法人及其非法人分支。 / Accept private legal entities and their branches.
    pub(crate) fn ensure_lifecycle_institution_code(
        institution_code: &InstitutionCode,
    ) -> DispatchResult {
        ensure!(
            genesis::cid::code::is_private_legal_code(institution_code)
                || genesis::cid::code::is_unincorporated_code(institution_code),
            Error::<T>::InvalidInstitutionCode
        );
        Ok(())
    }
}


impl<T: Config> Pallet<T> {
    pub fn seed_genesis_foundation() {
        use voteengine::CitizenIdentityReader as _;
        use genesis::cid::number::parse_cid_number_parts;
        use genesis::genesis::{
            CITIZENCHAIN_FOUNDATION, LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER,
            LEGAL_REPRESENTATIVE_FAMILY_NAME, LEGAL_REPRESENTATIVE_GIVEN_NAME,
        };

        let foundation = CITIZENCHAIN_FOUNDATION;
        let code = parse_cid_number_parts(foundation.cid_number).expect("genesis foundation CID").institution;
        assert_eq!(code, *b"SFGY");
        let cid: CidNumberOf<T> = foundation.cid_number.as_bytes().to_vec().try_into().expect("foundation CID fits");
        let raw_person = LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER;
        assert_eq!(parse_cid_number_parts(raw_person).expect("genesis foundation representative CID").institution, *b"CTZN");
        let person = voteengine::types::CidNumber::try_from(raw_person.as_bytes().to_vec())
            .expect("genesis foundation representative CID fits");
        let appointed = T::CitizenIdentityReader::person_account(&person).map(|_| {
            CidNumberOf::<T>::try_from(person.to_vec()).expect("foundation representative CID fits")
        });
        let name = |value: &str| AccountNameOf::<T>::try_from(value.as_bytes().to_vec()).expect("foundation name fits");
        let now = BlockNumberFor::<T>::default();
        Institutions::<T>::insert(&cid, InstitutionInfo {
            full_name: name(foundation.full_name),
            short_name: name(foundation.short_name),
            full_name_zh: name(foundation.full_name_zh),
            short_name_zh: name(foundation.short_name_zh),
            full_name_en: name(foundation.full_name_en),
            short_name_en: name(foundation.short_name_en),
            town_code: Default::default(),
            legal_representative: appointed.as_ref().map(|person| entitybase::LegalRepresentative {
                family_name: name(LEGAL_REPRESENTATIVE_FAMILY_NAME),
                given_name: name(LEGAL_REPRESENTATIVE_GIVEN_NAME),
                person_cid: person.clone(),
            }),
            institution_code: code,
            created_at: now,
        });
        let registrar: CidNumberOf<T> = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID
            .as_bytes().to_vec().try_into().expect("genesis federal registrar CID");
        if !InstitutionRegistrarByCid::<T>::contains_key(&cid) {
            InstitutionRegistrarByCid::<T>::insert(&cid, registrar);
        }
        Self::seed_protocol_accounts(&cid, code, Some((foundation.main_account, foundation.pay_account)), now);
        Self::seed_foundation_roles(&cid, appointed.as_ref()).expect("genesis foundation roles and appointments");
    }
}
