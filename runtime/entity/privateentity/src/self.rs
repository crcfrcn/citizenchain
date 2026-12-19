//! 私权机构自主登记。 / Self-registration of private institutions.

use super::*;
use codec::{Decode, DecodeWithMemTracking, Encode};
use entitybase::{accounts::AccountRegistry, institution_name::NameIndex};
use genesis::cid::{code, number};
use scale_info::TypeInfo;
use voteengine::CitizenIdentityReader;

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo)]
pub struct NameProof<Account, Cid> {
    pub registrar_cid: Cid,
    pub role: roles::RoleCodeOf,
    pub signer: Account,
    pub expires_at: u64,
    pub signature: BoundedVec<u8, ConstU32<8192>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo)]
pub struct Registration<Account, Cid, Name, Administrators> {
    pub names: [Name; 6],
    pub parent_cid: Option<Cid>,
    pub representative: entitybase::LegalRepresentative<Name, Cid>,
    pub name_proof: Option<NameProof<Account, Cid>>,
    pub administrators: Administrators,
}

pub type RegistrationOf<T> = Registration<
    <T as frame_system::Config>::AccountId,
    CidNumberOf<T>,
    AccountNameOf<T>,
    BoundedVec<CidNumberOf<T>, <T as Config>::MaxRoleEntries>,
>;

pub trait Identity<Account, Cid, Name> {
    fn city_registry_exists(cid: &[u8]) -> bool;
    fn eligible_name(
        representative: &entitybase::LegalRepresentative<Name, Cid>,
        proof: Option<&NameProof<Account, Cid>>,
    ) -> bool;
}

/// 将法代姓名证明绑定到链、本人、认证档案和签发岗位。 / Bind a name attestation to its chain, person, archive, and issuing role.
pub fn name_message<Hash: Encode, Account: Encode, Cid: Encode, Name: Encode>(
    genesis: &Hash,
    identity_anchor: &[u8; 32],
    representative: &entitybase::LegalRepresentative<Name, Cid>,
    proof: &NameProof<Account, Cid>,
) -> [u8; 32] {
    let mut preimage = genesis::sign::SELF_REGISTRATION_NAME_DOMAIN.to_vec();
    preimage.extend(name_payload(genesis, identity_anchor, representative, proof));
    sp_io::hashing::blake2_256(&preimage)
}

/// 使用同一份 SCALE 载荷生成姓名证明二维码和链上验签摘要。
/// Share the SCALE preimage fields between the name QR and on-chain verification.
pub fn name_payload<Hash: Encode, Account: Encode, Cid: Encode, Name: Encode>(
    genesis: &Hash,
    identity_anchor: &[u8; 32],
    representative: &entitybase::LegalRepresentative<Name, Cid>,
    proof: &NameProof<Account, Cid>,
) -> Vec<u8> {
    (genesis, identity_anchor, representative, &proof.registrar_cid, &proof.role, &proof.signer, proof.expires_at).encode()
}

impl<T: Config> Pallet<T> {
    pub(crate) fn register_self(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        registration: RegistrationOf<T>,
    ) -> DispatchResult {
        let Registration {
            names,
            parent_cid,
            representative,
            name_proof,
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
                && T::SelfRegistrationIdentity::eligible_name(&representative, name_proof.as_ref()),
            Error::<T>::InvalidAssignmentPerson
        );
        ensure!(
            entitybase::registration::valid_names(names.each_ref().map(|name| name.as_slice())),
            Error::<T>::EmptyAccountName
        );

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
                Some(administrator.into_inner()),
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
