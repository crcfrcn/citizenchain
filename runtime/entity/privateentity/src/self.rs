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
    pub recipient: [u8; 32],
    pub trade_name: Option<entitybase::institution_name::TradeName>,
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

/// 股份公司、非法人分支和教育机构由注册局办理。
pub fn allowed_kind(kind: &genesis::cid::code::InstitutionCode) -> bool {
    !matches!(*kind, code::SFGF | code::UNIN)
        && !code::is_education_institution_code(kind)
        && (code::is_private_legal_code(kind) || code::is_unincorporated_code(kind))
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
        wallet, registration.expires_at, roster, &registration.trade_name,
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
    pub(crate) fn record_trade_name(
        cid: &CidNumberOf<T>, area: &[u8; 5], full_name: &[u8], trade: Option<&entitybase::institution_name::TradeName>,
        from_registry: bool,
    ) -> DispatchResult {
        use entitybase::institution_name::{normalize_trade_name, trade_full_name_at, trade_name_candidates, trade_name_key};
        let trade = trade.ok_or(sp_runtime::DispatchError::Other("TradeNameRequired"))?;
        let normalized = normalize_trade_name(&trade.name).map_err(sp_runtime::DispatchError::Other)?;
        let code = genesis::cid::number::parse_cid_number_parts_bytes(cid).map_err(sp_runtime::DispatchError::Other)?.institution;
        ensure!(
            trade_full_name_at(area, &code, trade).map_err(sp_runtime::DispatchError::Other)?.as_bytes() == full_name,
            sp_runtime::DispatchError::Other("TradeNameFullNameMismatch"),
        );
        let matched = trade_name_candidates(&normalized).into_iter()
            .find_map(|candidate| RegisteredTradeNames::<T>::get(trade_name_key(candidate)));
        match (&trade.proof, matched) {
            (None, None) => (),
            (None, Some(_)) => return Err(sp_runtime::DispatchError::Other("ProtectedTradeName")),
            (Some(proof), matched) => {
                ensure!(from_registry, sp_runtime::DispatchError::Other("TradeNameProofRequiresRegistry"));
                ensure!(proof.holder != [0; 32] && proof.certificate != [0; 32] && proof.evidence != [0; 32],
                    sp_runtime::DispatchError::Other("TradeNameProofInvalid"));
                if let Some(existing) = matched {
                    ensure!(proof.root == existing.root && proof.holder == existing.holder && proof.certificate == existing.certificate,
                        sp_runtime::DispatchError::Other("TradeNameProofMismatch"));
                } else {
                    ensure!(proof.root.as_slice() == normalized.as_bytes() && proof.certificate == proof.evidence,
                        sp_runtime::DispatchError::Other("TradeNameRootMismatch"));
                    RegisteredTradeNames::<T>::insert(trade_name_key(&normalized), proof);
                }
            }
        }
        InstitutionTradeNames::<T>::insert(cid, trade);
        Ok(())
    }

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
        ensure!(
            registration.administrators.len() <= entitybase::seats::SYSTEM_LIMIT as usize,
            Error::<T>::FixedRoleSeatsMismatch
        );
        let payload = approval_payload(&genesis, &cid, &who, &registration);
        let Registration {
            names,
            parent_cid,
            representative,
            expires_at: _,
            administrators,
            recipient,
            trade_name,
        } = registration;
        let parts =
            number::parse_cid_number_parts_bytes(&cid).map_err(|_| Error::<T>::InvalidCidNumber)?;
        let institution = parts.institution;
        Self::ensure_lifecycle_institution_code(&institution)?;
        ensure!(allowed_kind(&institution) && parent_cid.is_none(), Error::<T>::InvalidInstitutionCode);
        ensure!(
            !Institutions::<T>::contains_key(&cid) && !T::SiblingInstitutionQuery::cid_exists(&cid),
            Error::<T>::CidAlreadyRegistered
        );
        let registrar = genesis::cid::official::city_registry_cid(parts.r5.as_bytes())
            .filter(|city| T::SelfRegistrationIdentity::city_registry_exists(city.as_bytes()))
            .and_then(|city| CidNumberOf::<T>::try_from(city.into_bytes()).ok())
            .ok_or(Error::<T>::RegistryAuthorityDenied)?;
        ensure!(
            T::CitizenIdentityReader::person_cid(&who)
                .is_some_and(|person| person.as_slice() == representative.person_cid.as_slice()),
            Error::<T>::InvalidAssignmentPerson
        );
        ensure!(
            entitybase::registration::valid_representative_names(
                &representative.family_name, &representative.given_name, true,
            ) && T::SelfRegistrationIdentity::eligible_name(&representative),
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

        ensure!(names[0] == names[2] && names[0] == names[4],
            sp_runtime::DispatchError::Other("TradeNameFullNameMismatch"));
        let area = Self::initial_registration_area(&cid).ok_or(Error::<T>::InvalidRegistrationArea)?;
        Self::record_trade_name(&cid, &area, &names[0], trade_name.as_ref(), false)?;
        T::RegistryAuthority::settle_self_registration(&who, &registrar, &recipient)?;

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
        Self::initialize_registration_area(&cid, Some(area))?;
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
        Self::change_role_assignments(&cid, &legal_role, |rows| {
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
