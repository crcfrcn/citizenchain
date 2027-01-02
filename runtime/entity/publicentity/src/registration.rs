//! 登记公权机构，更新资料和名称。 / Register public institutions and update their records and names.

use super::*;
use entitybase::institution_name::NameIndex;

use entitybase::accounts::AccountRegistry;
use entitybase::institution_governance::{self, NewInstitutionRegistration};
use entitybase::registration::Registration;
use frame_support::pallet_prelude::*;

entitybase::impl_institution_registration!(private = false);

/// 公权机构普通资料维护沿用原调用及六项名称索引。
#[allow(clippy::too_many_arguments)]
pub(crate) fn do_update_institution_info<T: Config>(
    submitter: T::AccountId,
    cid_number: CidNumberOf<T>,
    full_name: AccountNameOf<T>,
    short_name: AccountNameOf<T>,
    full_name_zh: AccountNameOf<T>,
    short_name_zh: AccountNameOf<T>,
    full_name_en: AccountNameOf<T>,
    short_name_en: AccountNameOf<T>,
    actor_cid_number: Vec<u8>,
    actor_role_code: Vec<u8>,
) -> DispatchResult {
    ensure!(!cid_number.is_empty(), Error::<T>::EmptyCidNumber);
    ensure!(
        entitybase::registration::valid_names([
            &full_name, &short_name, &full_name_zh, &short_name_zh, &full_name_en, &short_name_en,
        ].map(|name| name.as_slice())),
        Error::<T>::EmptyAccountName
    );
    let mut info = Institutions::<T>::get(&cid_number).ok_or(Error::<T>::InstitutionNotFound)?;
    ensure!(
        InstitutionRegistrarByCid::<T>::get(&cid_number).is_some_and(|cid| cid.as_slice() == actor_cid_number)
            && T::RegistryAuthority::can_register_institution_origin(
                &submitter, &actor_cid_number, &actor_role_code, &cid_number, info.institution_code,
            ),
        Error::<T>::RegistryAuthorityDenied
    );
    Pallet::<T>::update_name_index(
        &cid_number, [&info.full_name, &info.full_name_zh, &info.full_name_en],
        [&full_name, &full_name_zh, &full_name_en],
    )?;
    info.full_name = full_name.clone();
    info.short_name = short_name.clone();
    info.full_name_zh = full_name_zh.clone();
    info.short_name_zh = short_name_zh.clone();
    info.full_name_en = full_name_en.clone();
    info.short_name_en = short_name_en.clone();
    Institutions::<T>::insert(&cid_number, info);
    Pallet::<T>::deposit_event(Event::<T>::InstitutionInfoUpdated {
        cid_number, full_name, short_name, full_name_zh, short_name_zh, full_name_en, short_name_en, submitter,
    });
    Ok(())
}

impl<T: Config> Pallet<T> {
    /// 构造注册局专员和系统管理员的有效名册。 / Resolve both current approval roles.
    pub(crate) fn registry_approval_roster(
        actor: &[u8],
        commissioner: &[u8],
    ) -> Vec<entitybase::configuration::ConfigurationSigner> {
        let mut signers: Vec<_> = [
            commissioner,
            entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR,
        ]
        .into_iter()
        .flat_map(|role| {
            Self::snapshot_role_persons(actor, role)
                .into_iter()
                .filter(|person| Self::has_person_binding(person))
                .map(
                    move |person| entitybase::configuration::ConfigurationSigner {
                        role: role.to_vec(),
                        person,
                    },
                )
        })
        .collect();
        signers.sort_unstable();
        signers.dedup();
        signers
    }

    pub fn registry_appointment_weight(
        actor: &[u8],
        target: &[u8],
    ) -> frame_support::weights::Weight {
        use entitybase::institution_governance::RegistryAppointmentAuthority;
        use frame_support::weights::Weight;
        let Some(authority) = RegistryAppointmentAuthority::for_actor(actor, target) else {
            return Weight::zero();
        };
        let cid = CidNumberOf::<T>::truncate_from(actor.to_vec());
        let people = [
            authority.commissioner_role(),
            entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR,
        ]
        .into_iter()
        .map(|role| {
            InstitutionRoleAssignments::<T>::decode_len(
                &cid,
                RoleCodeOf::truncate_from(role.to_vec()),
            )
            .unwrap_or(0) as u64
        })
        .sum::<u64>();
        T::DbWeight::get()
            .reads(10u64.saturating_add(people.saturating_mul(10)))
            .saturating_add(Weight::from_parts(60_000_000, 18_000).saturating_mul(people))
    }

    pub(crate) fn update_public_registration_keys(
        cid: &CidNumberOf<T>, town: &[u8], old: Option<[&[u8]; 3]>, names: [&[u8]; 3],
    ) -> DispatchResult {
        use entitybase::institution_name::public_registration_keys;
        let keys = public_registration_keys(cid, town, names).map_err(|_| Error::<T>::InvalidCidNumber)?;
        if keys.is_empty() { return Ok(()); }
        ensure!(PublicRegistrationIndex::<T>::get().ready, Error::<T>::PublicRegistrationIndexBuilding);
        let old = match old {
            Some(old) => public_registration_keys(cid, town, old).map_err(|_| Error::<T>::InvalidCidNumber)?,
            None => Vec::new(),
        };
        for key in keys.iter().filter(|key| !old.contains(key)) {
            ensure!(PublicRegistrationKeys::<T>::get(key) == 0, Error::<T>::PublicRegistrationAlreadyExists);
            PublicRegistrationKeys::<T>::insert(key, 1);
        }
        for key in old.iter().filter(|key| !keys.contains(key)) {
            PublicRegistrationKeys::<T>::mutate_exists(key, |count| {
                *count = count.and_then(|value| value.checked_sub(1)).filter(|value| *value != 0);
            });
        }
        Ok(())
    }

    // 独立游标补齐创世与存量。补齐前拒绝占用新的公权类型或学校名称。
    pub(crate) fn backfill_public_registration(remaining: Weight) -> Weight {
        let db = T::DbWeight::get();
        let mut weight = db.reads(1);
        if !weight.all_lte(remaining) { return Weight::zero(); }
        let mut progress = PublicRegistrationIndex::<T>::get();
        if progress.ready { return weight; }
        let row = db.reads_writes(5, 4).saturating_add(Weight::from_parts(20_000_000, 32_768));
        let mut entries = match progress.cursor.as_ref() {
            Some(cid) => Institutions::<T>::iter_from_key(cid),
            None => Institutions::<T>::iter(),
        };
        while weight.saturating_add(row).all_lte(remaining) {
            weight = weight.saturating_add(row);
            let Some((cid, info)) = entries.next() else {
                progress.ready = true;
                PublicRegistrationIndex::<T>::put(progress);
                break;
            };
            if let Ok(keys) = entitybase::institution_name::public_registration_keys(
                &cid, &info.town_code, [&info.full_name, &info.full_name_zh, &info.full_name_en],
            ) {
                for key in keys {
                    PublicRegistrationKeys::<T>::mutate(key, |count| *count = count.saturating_add(1));
                }
            }
            progress.cursor = Some(cid);
            PublicRegistrationIndex::<T>::put(&progress);
        }
        weight
    }

    /// 校验公权机构生命周期允许的机构码。 / Check the institutional code allowed by the public authority lifecycle.
    pub(crate) fn ensure_lifecycle_institution_code(
        institution_code: &InstitutionCode,
    ) -> DispatchResult {
        ensure!(
            genesis::cid::code::is_public_legal_code(institution_code)
                || genesis::cid::code::is_fixed_governance_code(institution_code)
                || genesis::cid::code::is_unincorporated_code(institution_code),
            Error::<T>::InvalidInstitutionCode
        );
        Ok(())
    }
}


// The Runtime genesis builder calls this after citizen identities have been bound.
impl<T: Config> Pallet<T> {
    pub fn seed_genesis_institutions() {
        use genesis::cid::country::{
            country_cb::COUNTRY_CB, country_ch::COUNTRY_CH, country_jc::COUNTRY_JC,
            country_jy::COUNTRY_JY, country_lf::COUNTRY_LF, country_sf::COUNTRY_SF,
            country_zf::COUNTRY_ZF,
        };
        for node in COUNTRY_CB.iter() {
            let cid = Self::seed_genesis_institution(node.cid_number, [
                node.full_name, node.short_name, node.full_name_zh,
                node.short_name_zh, node.full_name_en, node.short_name_en,
            ], Some((node.main_account, node.pay_account)));
            Self::seed_fixed_roles(&cid).expect("genesis reserve committee roles");
        }
        for node in COUNTRY_CH.iter() {
            let cid = Self::seed_genesis_institution(node.cid_number, [
                node.full_name, node.short_name, node.full_name_zh,
                node.short_name_zh, node.full_name_en, node.short_name_en,
            ], Some((node.main_account, node.pay_account)));
            Self::seed_fixed_roles(&cid).expect("genesis reserve bank roles");
        }
        // These catalogs deliberately retain their existing genesis write order.
        macro_rules! seed_catalog {
            ($catalog:expr) => {
                for node in $catalog.iter() {
                    Self::seed_genesis_institution(node.cid_number, [
                        node.full_name, node.short_name, node.full_name_zh,
                        node.short_name_zh, node.full_name_en, node.short_name_en,
                    ], Some((node.main_account, node.pay_account)));
                }
            }
        }
        seed_catalog!(COUNTRY_ZF);
        seed_catalog!(COUNTRY_JC);
        seed_catalog!(COUNTRY_SF);
        seed_catalog!(COUNTRY_LF);
        seed_catalog!(COUNTRY_JY);

        let njd = COUNTRY_SF.iter().find(|node| {
            genesis::cid::code::institution_code_from_cid_number(node.cid_number)
                == Some(genesis::cid::code::NJD)
        }).expect("genesis judicial institution");
        let cid = njd.cid_number.as_bytes().to_vec().try_into().expect("genesis judicial CID");
        Self::seed_fixed_roles(&cid).expect("genesis judicial roles");
        Self::seed_federal_registry_roles();
        Self::seed_security_office_appointments();
        genesis::cid::official_derive::for_each_public_institution(|item| {
            Self::seed_genesis_institution(item.cid_number, [
                item.full_name, item.short_name, item.full_name_zh,
                item.short_name_zh, item.full_name_en, item.short_name_en,
            ], None);
        });
        Self::seed_genesis_registrars();
    }

    /// 只对创世目录写入归属，市镇公权机构使用目录中对应的市注册局。 / Seed registrar ownership from the genesis directory.
    fn seed_genesis_registrars() {
        use entitybase::roles::requires_municipal_registrar;
        use genesis::cid::{country::country_zf::FEDERAL_REGISTRY_CID, number::cid_scope_codes};
        let federal: CidNumberOf<T> = FEDERAL_REGISTRY_CID.as_bytes().to_vec().try_into()
            .expect("genesis federal registrar CID");
        let cities: sp_std::collections::btree_map::BTreeMap<_, _> = Institutions::<T>::iter()
            .filter(|(_, info)| info.institution_code == *b"CREG")
            .map(|(cid, _)| (cid_scope_codes(&cid).expect("genesis municipal registry jurisdiction"), cid))
            .collect();
        for (cid, info) in Institutions::<T>::iter() {
            let registrar = if requires_municipal_registrar(info.institution_code) {
                let scope = cid_scope_codes(&cid).expect("genesis institution jurisdiction");
                cities.get(&scope).expect("genesis institution has a municipal registry")
            } else {
                &federal
            };
            if !InstitutionRegistrarByCid::<T>::contains_key(&cid) {
                InstitutionRegistrarByCid::<T>::insert(&cid, registrar);
            }
        }
    }

    fn seed_genesis_institution(
        cid_text: &str,
        names: [&str; 6],
        main_and_pay: Option<([u8; 32], [u8; 32])>,
    ) -> CidNumberOf<T> {
        use genesis::cid::{code, number};
        let parts = number::parse_cid_number_parts(cid_text).expect("genesis institution CID");
        let code = parts.institution;
        if main_and_pay.is_none() {
            assert!(code::is_public_legal_code(&code), "genesis template must be public");
        }
        let cid: CidNumberOf<T> = cid_text.as_bytes().to_vec().try_into().expect("genesis CID fits");
        let [full_name, short_name, full_name_zh, short_name_zh, full_name_en, short_name_en] =
            names.map(|name| AccountNameOf::<T>::try_from(name.as_bytes().to_vec()).expect("genesis institution name fits"));
        let now = BlockNumberFor::<T>::default();
        Institutions::<T>::insert(&cid, InstitutionInfo {
            full_name, short_name, full_name_zh, short_name_zh, full_name_en, short_name_en,
            town_code: Default::default(),
            legal_representative: None,
            institution_code: code,
            created_at: now,
        });
        Self::store_default_legal_representative_role(&cid).expect("genesis legal representative role");
        if code == code::FSC && main_and_pay.is_some() {
            Self::store_genesis_director_role(&cid).expect("genesis security office director role");
        }
        Self::seed_protocol_accounts(&cid, code, main_and_pay, now);
        cid
    }
}
