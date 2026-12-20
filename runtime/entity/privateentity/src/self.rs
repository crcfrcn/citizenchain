//! 私权机构自主登记。 / Self-registration of private institutions.

extern crate alloc;

use super::*;
use alloc::vec::Vec;
use alloc::collections::BTreeSet;
use codec::{Decode, DecodeWithMemTracking, Encode};
use entitybase::{accounts::AccountRegistry, institution_name::NameIndex, RegistryAuthority as _};
use frame_support::traits::UnixTime;
use genesis::cid::{code, number};
use scale_info::TypeInfo;
use voteengine::CitizenIdentityReader;

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo)]
pub struct Administrator<Account, Cid> {
    pub cid: Cid,
    pub wallet: Account,
    pub signature: BoundedVec<u8, ConstU32<8192>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo)]
pub struct Registration<Cid, Name, Administrators> {
    pub names: [Name; 6],
    pub parent_cid: Option<Cid>,
    pub representative: entitybase::LegalRepresentative<Name, Cid>,
    pub expires_at: u64,
    pub administrators: Administrators,
}

pub type RegistrationOf<T> = Registration<
    CidNumberOf<T>,
    AccountNameOf<T>,
    BoundedVec<Administrator<<T as frame_system::Config>::AccountId, CidNumberOf<T>>, <T as Config>::MaxRoleEntries>,
>;

pub trait Identity<Cid, Name> {
    fn city_registry_exists(cid: &[u8]) -> bool;
    fn eligible_name(representative: &entitybase::LegalRepresentative<Name, Cid>) -> bool;
}

/// 签名共同绑定登记内容和完整名册。 / Approvals bind the registration and the full roster.
pub fn approval_payload<Hash: Encode, Account: Encode, Cid: Encode, Name: Encode>(
    genesis: &Hash,
    cid: &Cid,
    wallet: &Account,
    registration: &Registration<Cid, Name, impl AsRef<[Administrator<Account, Cid>]>>,
) -> Vec<u8> {
    let roster: Vec<_> = registration.administrators.as_ref().iter()
        .map(|administrator| (&administrator.cid, &administrator.wallet))
        .collect();
    (
        genesis, cid, &registration.names, &registration.parent_cid, &registration.representative,
        wallet, registration.expires_at, roster,
    ).encode()
}

/// 席位编号将各管理员的签名限定到自己的岗位和钱包。 / The index binds each signature to its own administrator seat.
pub fn approval_message(payload: &[u8], index: u32) -> [u8; 32] {
    let mut preimage = genesis::sign::SELF_REGISTRATION_APPROVAL_DOMAIN.to_vec();
    preimage.extend_from_slice(payload);
    index.encode_to(&mut preimage);
    sp_io::hashing::blake2_256(&preimage)
}

impl<T: Config> Pallet<T> {
    pub(crate) fn register_self(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        registration: RegistrationOf<T>,
    ) -> DispatchResult {
        let genesis = frame_system::Pallet::<T>::block_hash(
            frame_system::pallet_prelude::BlockNumberFor::<T>::default(),
        );
        let now = <T::TimeProvider as UnixTime>::now().as_secs();
        ensure!(
            registration.expires_at > now
                && registration.expires_at <= now.saturating_add(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS),
            Error::<T>::StalePolicyState
        );
        ensure!(
            registration.administrators.len() >= entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS,
            Error::<T>::TooFewRegistrationAdministrators
        );
        let payload = approval_payload(&genesis, &cid, &who, &registration);
        let Registration {
            names,
            parent_cid,
            representative,
            expires_at: _,
            administrators,
        } = registration;
        let parts =
            number::parse_cid_number_parts_bytes(&cid).map_err(|_| Error::<T>::InvalidCidNumber)?;
        let institution = parts.institution;
        Self::ensure_lifecycle_institution_code(&institution)?;
        ensure!(
            !Institutions::<T>::contains_key(&cid) && !T::SiblingInstitutionQuery::cid_exists(&cid),
            Error::<T>::CidAlreadyRegistered
        );
        let registrar = genesis::cid::official::city_registry_cid(parts.r5.as_bytes())
            .filter(|city| T::SelfRegistrationIdentity::city_registry_exists(city.as_bytes()))
            .and_then(|city| CidNumberOf::<T>::try_from(city.into_bytes()).ok())
            .ok_or(Error::<T>::RegistryAuthorityDenied)?;
        match (institution, parent_cid.as_ref()) {
            (code::UNIN, Some(parent)) => {
                let owner =
                    Institutions::<T>::get(parent).ok_or(Error::<T>::InstitutionNotFound)?;
                let parent_parts = number::parse_cid_number_parts_bytes(parent)
                    .map_err(|_| Error::<T>::InvalidCidNumber)?;
                ensure!(
                    code::is_private_legal_code(&owner.institution_code)
                        && owner.institution_code == parent_parts.institution
                        && parent_parts.profit == parts.profit
                        && entitybase::institution::institution_parent_covers(parent, &cid),
                    Error::<T>::InvalidInstitutionCode
                );
            }
            (code::UNIN, None) | (_, Some(_)) => {
                return Err(Error::<T>::InvalidInstitutionCode.into())
            }
            _ => {}
        }
        ensure!(
            T::CitizenIdentityReader::person_cid(&who)
                .is_some_and(|person| person.as_slice() == representative.person_cid.as_slice()),
            Error::<T>::InvalidAssignmentPerson
        );
        ensure!(
            entitybase::valid_legal_representative_name(&representative.family_name)
                && entitybase::valid_legal_representative_name(&representative.given_name)
                && T::SelfRegistrationIdentity::eligible_name(&representative),
            Error::<T>::InvalidAssignmentPerson
        );
        ensure!(
            entitybase::registration::valid_names(names.each_ref().map(|name| name.as_slice())),
            Error::<T>::EmptyAccountName
        );

        let mut seen = BTreeSet::new();
        ensure!(administrators.iter().all(|administrator| seen.insert(&administrator.cid)), Error::<T>::DuplicateAssignment);
        for (slot, administrator) in administrators.iter().enumerate() {
            ensure!(
                T::CitizenIdentityReader::person_cid(&administrator.wallet)
                    .is_some_and(|person| person.as_slice() == administrator.cid.as_slice()),
                Error::<T>::InvalidAssignmentPerson
            );
            ensure!(
                T::RegistryAuthority::verify_role_signature(
                    &administrator.wallet, &approval_message(&payload, slot as u32),
                    &administrator.signature,
                ),
                Error::<T>::InvalidRegistrationApproval
            );
        }

        let reference = entitybase::institution_governance::registration_reference(
            b"private-self-registration",
            &(
                &cid,
                &registrar,
                &names,
                &parent_cid,
                &representative,
                &administrators,
            ),
        );
        let [full_name, short_name, full_name_zh, short_name_zh, full_name_en, short_name_en] =
            names;
        Self::update_name_index(&cid, [b""; 3], [&full_name, &full_name_zh, &full_name_en])?;
        let now = frame_system::Pallet::<T>::block_number();
        let person_cid = representative.person_cid.clone();
        Institutions::<T>::insert(
            &cid,
            InstitutionInfo {
                full_name,
                short_name,
                full_name_zh,
                short_name_zh,
                full_name_en,
                short_name_en,
                town_code: Default::default(),
                legal_representative: Some(representative),
                institution_code: institution,
                created_at: now,
            },
        );
        InstitutionRegistrarByCid::<T>::insert(&cid, &registrar);
        SelfRegistrations::<T>::insert(&cid, &parent_cid);
        Self::store_default_legal_representative_role(&cid)?;
        let legal_role =
            roles::RoleCodeOf::try_from(entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec())
                .map_err(|_| Error::<T>::InvalidRoleCode)?;
        let source = InstitutionAssignmentSource::NominationAppointment;
        let assignment = InstitutionAssignment {
            cid_number: cid.clone(),
            person_cid,
            role_code: legal_role.clone(),
            term_start: 0,
            term_end: 0,
            assignment_source: source,
            assignment_source_ref: reference
                .to_vec()
                .try_into()
                .map_err(|_| Error::<T>::AssignmentSourceRefEmpty)?,
            assignment_status: InstitutionAssignmentStatus::Active,
        };
        InstitutionRoleAssignments::<T>::try_mutate(&cid, &legal_role, |rows| {
            rows.try_push(assignment)
                .map_err(|_| Error::<T>::TooManyInstitutionAssignments)
        })?;
        let kinds = entitybase::accounts::required_protocol_account_kinds(
            institution,
            &cid,
            parent_cid.as_ref().map(|parent| parent.as_slice()),
        )
        .ok_or(Error::<T>::InvalidInstitutionCode)?;
        Self::register_protocol_accounts(&cid, kinds, now)?;
        for administrator in administrators {
            Self::appoint_administrator(
                &cid,
                None,
                Some(administrator.cid.into_inner()),
                reference,
                source,
            )?;
        }
        Self::deposit_event(Event::<T>::InstitutionSelfRegistered {
            cid_number: cid,
            registrar_cid_number: registrar,
            parent_cid,
            submitter: who,
        });
        Ok(())
    }
}
