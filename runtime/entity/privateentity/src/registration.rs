//! 私权机构登记、资料更新和名称索引。 / Private registration, updates and name indexing.

use super::*;
use entitybase::institution_name::NameIndex;

use crate::roles::RoleCodeOf;
use entitybase::accounts::AccountRegistry;
use entitybase::institution_governance::{self, NewInstitutionRegistration};
use entitybase::registration::Registration;
use frame_support::pallet_prelude::*;
use frame_support::{storage::with_storage_layer, traits::UnixTime, weights::WeightMeter};
use sp_io::hashing::blake2_256;

entitybase::impl_institution_registration!(private = true);

#[derive(Clone, Copy, Encode, Decode, MaxEncodedLen, TypeInfo, Debug, PartialEq, Eq)]
pub struct InstitutionArea {
    pub area: Option<[u8; 5]>,
    pub revision: u64,
}

/// 查询端区分尚未回填、待核对和已登记地点。
#[derive(Clone, Copy, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo, Debug, PartialEq, Eq)]
pub enum InstitutionAreaStatus {
    Pending,
    Unverified,
    Ready([u8; 5]),
}

/// 法定代表人或系统管理员批准的完整资料变更。
#[derive(Clone, Encode, Decode, DecodeWithMemTracking, TypeInfo, Debug, PartialEq, Eq)]
pub struct RegistrationChange<Cid, Name, Account> {
    pub registrar: Cid,
    pub area: [u8; 5],
    pub names: Option<[Name; 6]>,
    pub trade: Option<entitybase::institution_name::TradeName>,
    pub signer: Account,
    pub signer_binding: [u8; 32],
    pub role: RoleCodeOf,
    pub expected: [u8; 32],
    pub expires_at: u64,
}

pub type RegistrationSignature = BoundedVec<u8, ConstU32<8192>>;

impl<Cid: Encode, Name: Encode, Account: Encode> RegistrationChange<Cid, Name, Account> {
    pub fn authorization(&self, genesis: &impl Encode, cid: &Cid, source: &Cid) -> [u8; 32] {
        blake2_256(&(b"PRIVATE_REGISTRATION_V1", genesis, cid, source, self).encode())
    }
}

impl<T: Config> Pallet<T> {
    /// 仅在创建和既有记录回填时从永久 CID 提取初始注册地。
    pub(crate) fn initial_registration_area(cid: &[u8]) -> Option<[u8; 5]> {
        let (province, city) = genesis::cid::number::cid_scope_codes(cid).ok()?;
        let area = [province[0], province[1], city[0], city[1], city[2]];
        genesis::cid::country::area::city_area(&area).map(|_| area)
    }

    pub fn registration_area(cid: &CidNumberOf<T>) -> Option<[u8; 5]> {
        InstitutionAreas::<T>::get(cid)?.area
    }

    pub fn registration_area_status(cid: &CidNumberOf<T>) -> InstitutionAreaStatus {
        match InstitutionAreas::<T>::get(cid) {
            None => InstitutionAreaStatus::Pending,
            Some(InstitutionArea { area: None, .. }) => InstitutionAreaStatus::Unverified,
            Some(InstitutionArea { area: Some(area), .. }) => InstitutionAreaStatus::Ready(area),
        }
    }

    pub(crate) fn registration_parent_covers(parent: &[u8], new_branch: &[u8]) -> bool {
        let Ok(parts) = genesis::cid::number::parse_cid_number_parts_bytes(parent) else {
            return false;
        };
        if !genesis::cid::code::is_private_legal_code(&parts.institution) {
            return false;
        }
        if !genesis::cid::code::is_education_institution_code(&parts.institution) {
            return true;
        }
        let (Ok(parent), Some(area)) = (CidNumberOf::<T>::try_from(parent.to_vec()), Self::initial_registration_area(new_branch)) else {
            return false;
        };
        Self::registration_area(&parent) == Some(area)
    }

    fn education_parent(cid: &CidNumberOf<T>) -> Option<CidNumberOf<T>> {
        let parent = RegisteredParent::<T>::get(cid)?;
        let parts = genesis::cid::number::parse_cid_number_parts_bytes(&parent).ok()?;
        genesis::cid::code::is_education_institution_code(&parts.institution).then_some(parent)
    }

    fn change_branch_count(count: &mut u32, add: bool) -> DispatchResult {
        *count = if add { count.checked_add(1) } else { count.checked_sub(1) }
            .ok_or(Error::<T>::InvalidRegistrationArea)?;
        Ok(())
    }

    fn index_branch_area(parent: &CidNumberOf<T>, area: Option<[u8; 5]>, add: bool) -> DispatchResult {
        if let Some(area) = area {
            EducationBranchesAt::<T>::try_mutate_exists(parent, area, |stored| {
                let mut count = stored.unwrap_or_default();
                Self::change_branch_count(&mut count, add)?;
                *stored = (count > 0).then_some(count);
                Ok::<_, sp_runtime::DispatchError>(())
            })?;
        }
        Ok(())
    }

    fn index_branch(parent: &CidNumberOf<T>, area: Option<[u8; 5]>, add: bool) -> DispatchResult {
        EducationBranches::<T>::try_mutate_exists(parent, |stored| {
            let mut count = stored.unwrap_or_default();
            Self::change_branch_count(&mut count, add)?;
            *stored = (count > 0).then_some(count);
            Ok::<_, sp_runtime::DispatchError>(())
        })?;
        Self::index_branch_area(parent, area, add)
    }

    pub(crate) fn initialize_registration_area(cid: &CidNumberOf<T>, area: Option<[u8; 5]>) -> DispatchResult {
        if InstitutionAreas::<T>::contains_key(cid) {
            return Ok(());
        }
        if let Some(parent) = Self::education_parent(cid) {
            Self::index_branch(&parent, area, true)?;
        }
        InstitutionAreas::<T>::insert(cid, InstitutionArea { area, revision: 0 });
        Ok(())
    }

    pub(crate) fn remove_registration_area(cid: &CidNumberOf<T>) -> DispatchResult {
        if let Some(area) = InstitutionAreas::<T>::take(cid) {
            if let Some(parent) = Self::education_parent(cid) {
                Self::index_branch(&parent, area.area, false)?;
            }
        }
        Ok(())
    }

    pub(crate) fn backfill_registration_areas(remaining: Weight) -> Weight {
        let db = T::DbWeight::get();
        let mut meter = WeightMeter::with_limit(remaining);
        if meter.try_consume(db.reads(1)).is_err() {
            return meter.consumed();
        }
        let (done, mut cursor) = InstitutionAreaBackfill::<T>::get();
        if done { return meter.consumed(); }
        let step = db.reads_writes(7, 4).saturating_add(Weight::from_parts(70_000_000, 16_384));
        for _ in 0..64 {
            if meter.try_consume(step).is_err() { break; }
            let next = match &cursor {
                Some(cid) => Institutions::<T>::iter_keys_from_key(cid).next(),
                None => Institutions::<T>::iter_keys().next(),
            };
            let Some(cid) = next else {
                InstitutionAreaBackfill::<T>::put((true, None::<CidNumberOf<T>>));
                break;
            };
            let result = with_storage_layer(|| {
                Self::initialize_registration_area(&cid, Self::initial_registration_area(&cid))?;
                InstitutionAreaBackfill::<T>::put((false, Some(cid.clone())));
                Ok::<_, sp_runtime::DispatchError>(())
            });
            if result.is_err() { break; }
            cursor = Some(cid);
        }
        meter.consumed()
    }

    pub fn registration_change_state(cid: &CidNumberOf<T>) -> Option<[u8; 32]> {
        let info = Institutions::<T>::get(cid)?;
        let area = InstitutionAreas::<T>::get(cid)?;
        Some(blake2_256(&(
            cid, info, area, InstitutionRegistrarByCid::<T>::get(cid),
            InstitutionTradeNames::<T>::get(cid), RegisteredParent::<T>::get(cid),
            AppointmentRevision::<T>::get(cid), ConfigurationRevision::<T>::get(cid),
        ).encode()))
    }

    pub(crate) fn change_registration(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        source: CidNumberOf<T>,
        role: RoleCodeOf,
        change: RegistrationChange<CidNumberOf<T>, AccountNameOf<T>, T::AccountId>,
        signature: &RegistrationSignature,
    ) -> DispatchResult {
        use entitybase::{InstitutionRoleQuery, roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR}};
        entitybase::institution::closing::ensure_open(&cid, frame_system::Pallet::<T>::block_number())?;
        let mut info = Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
        ensure!(InstitutionRegistrarByCid::<T>::get(&cid).as_ref() == Some(&source), Error::<T>::RegistryAuthorityDenied);
        ensure!(
            T::RegistryAuthority::can_change_registration(&who, &source, &role, &change.registrar, &change.area),
            Error::<T>::RegistryAuthorityDenied
        );
        ensure!(
            matches!(change.role.as_slice(), ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_SYSTEM_ADMINISTRATOR)
                && Self::is_active_assignment(&cid, &change.signer, &change.role)
                && T::RegistryAuthority::wallet_binding_state(&change.signer) == Some(change.signer_binding),
            Error::<T>::InvalidRegistrationApproval
        );
        let now = T::TimeProvider::now().as_secs();
        ensure!(change.expires_at > now && change.expires_at - now <= genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS,
            Error::<T>::StaleRegistrationState);
        let mut area = InstitutionAreas::<T>::get(&cid).ok_or(Error::<T>::RegistrationAreaPending)?;
        ensure!(Self::registration_change_state(&cid) == Some(change.expected), Error::<T>::StaleRegistrationState);
        let genesis = frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default());
        ensure!(
            T::RegistryAuthority::verify_role_signature(
                &change.signer, &change.authorization(&genesis, &cid, &source), signature,
            ),
            Error::<T>::InvalidRegistrationApproval
        );

        let address_changed = area.area != Some(change.area);
        if address_changed {
            if genesis::cid::code::is_education_institution_code(&info.institution_code) {
                ensure!(InstitutionAreaBackfill::<T>::get().0, Error::<T>::RegistrationAreaPending);
                ensure!(
                    EducationBranches::<T>::get(&cid) == EducationBranchesAt::<T>::get(&cid, change.area),
                    Error::<T>::InvalidRegistrationArea
                );
            }
            if let Some(parent) = Self::education_parent(&cid) {
                ensure!(Self::registration_area(&parent) == Some(change.area), Error::<T>::InvalidRegistrationArea);
                Self::index_branch_area(&parent, area.area, false)?;
                Self::index_branch_area(&parent, Some(change.area), true)?;
            }
        }
        if address_changed || change.names.is_some() || change.trade.is_some() {
            Self::apply_registration_names(&cid, &mut info, &change, &who)?;
        }
        area.area = Some(change.area);
        area.revision = area.revision.checked_add(1).ok_or(Error::<T>::StaleRegistrationState)?;
        InstitutionAreas::<T>::insert(&cid, area);
        InstitutionRegistrarByCid::<T>::insert(&cid, &change.registrar);
        Self::deposit_event(Event::<T>::InstitutionRegistrationChanged {
            cid_number: cid, previous_registrar: source, registrar: change.registrar, area: change.area, submitter: who,
        });
        Ok(())
    }

    fn apply_registration_names(
        cid: &CidNumberOf<T>,
        info: &mut InstitutionInfoOf<T>,
        change: &RegistrationChange<CidNumberOf<T>, AccountNameOf<T>, T::AccountId>,
        who: &T::AccountId,
    ) -> DispatchResult {
        let stored_trade = InstitutionTradeNames::<T>::get(cid);
        let trade = change.trade.as_ref().or(stored_trade.as_ref());
        let previous = [
            info.full_name.clone(), info.short_name.clone(), info.full_name_zh.clone(),
            info.short_name_zh.clone(), info.full_name_en.clone(), info.short_name_en.clone(),
        ];
        let mut names = change.names.clone().unwrap_or_else(|| previous.clone());
        if let Some(trade) = trade {
            let full = entitybase::institution_name::trade_full_name_at(&change.area, &info.institution_code, trade)
                .map_err(sp_runtime::DispatchError::Other)?;
            for index in [0, 2, 4] {
                if change.names.is_some() {
                    ensure!(names[index].as_slice() == full.as_bytes(), sp_runtime::DispatchError::Other("TradeNameFullNameMismatch"));
                } else {
                    names[index] = full.as_bytes().to_vec().try_into().map_err(|_| Error::<T>::EmptyAccountName)?;
                }
            }
        }
        if let Some(trade) = change.trade.as_ref() {
            Self::record_trade_name(cid, &change.area, &names[0], Some(trade), true)?;
        }
        if previous == names { return Ok(()); }
        let [full, short, zh, short_zh, en, short_en] = names;
        ensure!(
            entitybase::registration::valid_names([&full, &short, &zh, &short_zh, &en, &short_en].map(|name| name.as_slice())),
            Error::<T>::EmptyAccountName
        );
        Self::update_name_index(cid,
            [&info.full_name, &info.full_name_zh, &info.full_name_en], [&full, &zh, &en],
        )?;
        info.full_name = full.clone();
        info.short_name = short.clone();
        info.full_name_zh = zh.clone();
        info.short_name_zh = short_zh.clone();
        info.full_name_en = en.clone();
        info.short_name_en = short_en.clone();
        Institutions::<T>::insert(cid, &*info);
        Self::deposit_event(Event::<T>::InstitutionInfoUpdated {
            cid_number: cid.clone(), full_name: full, short_name: short,
            full_name_zh: zh, short_name_zh: short_zh, full_name_en: en, short_name_en: short_en,
            submitter: who.clone(),
        });
        Ok(())
    }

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
        Self::initialize_registration_area(&cid, Self::initial_registration_area(&cid))
            .expect("创世私权机构注册地索引有效");
        Self::seed_protocol_accounts(&cid, code, Some((foundation.main_account, foundation.pay_account)), now);
        Self::seed_foundation_roles(&cid, appointed.as_ref()).expect("genesis foundation roles and appointments");
    }
}
