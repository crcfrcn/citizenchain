//! 登记资料及注册局权限校验。 / Registration data and registry authorization.

use crate::{
    institution_name::NameIndex, InstitutionCidQuery, InstitutionInfo, InstitutionMultisigQuery,
};
use alloc::vec::Vec;
use codec::{Decode, DecodeWithMemTracking, Encode};
use frame_support::{ensure, storage::StorageMap};
use genesis::cid::code::InstitutionCode;
use genesis::cid::{code, number};
use scale_info::TypeInfo;

/// 注册局登记/维护权限抽象。 / Abstract of the registration/maintenance authority of the registry.
///
/// 以签名、注册局机构 CID 和岗位码确定行权人员，再按目标机构的登记权限和辖区校验。 / Determine the acting person from the signature, registrar institution CID, and role code, then validate registration permissions and jurisdiction for the target institution.
pub trait RegistryAuthority<AccountId> {
    /// 当前 origin 是否可代表 actor CID 登记/维护目标机构。 / Can the current origin register/maintain the target institution on behalf of actor CID?
    fn can_register_institution_origin(
        registrar: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        target_cid_number: &[u8],
        target_institution_code: InstitutionCode,
    ) -> bool;

    fn can_initialize_registration_roles(_actor: &[u8]) -> bool {
        false
    }

    /// 返回经办注册局的有效联署名册。
    fn registry_appointment_signers(
        _who: &AccountId,
        _actor: &[u8],
        _role: &[u8],
        _target: &[u8],
        _target_code: InstitutionCode,
        _registrar: Option<&[u8]>,
    ) -> Option<Vec<crate::configuration::ConfigurationSigner>> {
        None
    }

    fn registry_appointment_weight(
        _actor: &[u8],
        _target: &[u8],
    ) -> frame_support::weights::Weight {
        frame_support::weights::Weight::zero()
    }

    fn settle_registry_registration(
        _registrar: &AccountId, _cid: &[u8], _actor: &[u8], _role: &[u8],
        _registration: &NewInstitutionRegistration, _private: bool,
    ) -> frame_support::dispatch::DispatchResult {
        Err(sp_runtime::DispatchError::Other("Registration payment unavailable"))
    }

    fn settle_self_registration(
        _payer: &AccountId, _registrar: &[u8], _recipient: &[u8; 32],
    ) -> frame_support::dispatch::DispatchResult {
        Err(sp_runtime::DispatchError::Other("Registration payment unavailable"))
    }

    /// 岗位审批的离线签署。 / Detached role approval.
    fn verify_role_signature(_who: &AccountId, _message: &[u8; 32], _signature: &[u8]) -> bool {
        false
    }
}

impl<AccountId> RegistryAuthority<AccountId> for () {
    fn can_register_institution_origin(
        _registrar: &AccountId,
        _actor_cid_number: &[u8],
        _actor_role_code: &[u8],
        _target_cid_number: &[u8],
        _target_institution_code: InstitutionCode,
    ) -> bool {
        false
    }
}

/// 只读链阶段，用于私权机构保留既有的法定代表人资料校验规则。 / In the read-only chain stage, it is used for private rights institutions to retain the existing legal representative information verification rules.
pub trait ChainPhaseCheck {
    fn is_operation() -> bool;
}

impl ChainPhaseCheck for () {
    fn is_operation() -> bool {
        false
    }
}

/// 私权登记没有完整链上姓名时，姓、名同时为空。
pub fn valid_representative_names(family: &[u8], given: &[u8], private: bool) -> bool {
    (private && family.is_empty() && given.is_empty())
        || (crate::valid_legal_representative_name(family)
            && crate::valid_legal_representative_name(given))
}

/// 注册局直接登记机构时提交的名称、属地、上级机构和法定代表人。 / Names, locality, parent institution, and legal representative submitted for direct registration.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct NewInstitutionRegistration {
    pub names: [Vec<u8>; 6],
    pub town_code: Vec<u8>,
    pub parent_cid: Option<Vec<u8>>,
    pub representative: crate::LegalRepresentative<Vec<u8>, Vec<u8>>,
    pub initial: InitialInstitutionRoles,
    pub payment: Option<RegistrationPayment>,
    pub trade_name: Option<crate::institution_name::TradeName>,
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct RegistrationPayment {
    pub wallet: [u8; 32],
    pub recipient: [u8; 32],
    pub expires_at: u64,
    pub signature: frame_support::BoundedVec<u8, frame_support::traits::ConstU32<8192>>,
}

pub struct RegistrationPaymentIntent<'a> {
    pub genesis: &'a [u8],
    pub registrar_wallet: &'a [u8; 32],
    pub cid: &'a str,
    pub registrar: &'a str,
    pub role: &'a [u8],
    pub registration: &'a NewInstitutionRegistration,
    pub wallet: &'a [u8; 32],
    pub recipient: &'a [u8; 32],
    pub private: bool,
    pub expires_at: u64,
}

// Struct serialization fixes field order across the node and Wasm builds.
#[derive(serde::Serialize)]
struct RegistrationPaymentReview<'a> {
    domain: &'static str,
    qr_proto: &'static str,
    action_type: &'static str,
    actor_cid_number: &'a str,
    actor_province_name: &'static str,
    account_id: &'a str,
    target: &'a str,
    before_hash: &'static str,
    after_hash: &'a str,
    action_id: &'a str,
    request_hash: &'a str,
    expires_at: u64,
}

fn payment_hex(bytes: &[u8]) -> alloc::string::String {
    use core::fmt::Write;
    let mut inventory = alloc::string::String::from("0x");
    for byte in bytes {
        let _ = write!(inventory, "{byte:02x}");
    }
    inventory
}

impl RegistrationPaymentIntent<'_> {
    pub fn payload(&self) -> Result<(alloc::string::String, Vec<u8>), &'static str> {
        use sp_runtime::traits::{BlakeTwo256, Hash};
        let (principal, fee) = genesis::core_const::institution_registration_quote(self.private);
        let commitment = BlakeTwo256::hash_of(&(
            b"institution-registration-payment-v1", self.genesis, self.registrar_wallet,
            self.cid.as_bytes(), self.registrar.as_bytes(), self.role, self.registration.draft(),
            self.wallet, self.recipient, principal, fee, self.expires_at,
        ));
        let request = payment_hex(commitment.as_bytes());
        let name = core::str::from_utf8(&self.registration.names[0]).map_err(|_| "Invalid institution name")?;
        let target = alloc::format!(
            "{} · {} · 收款 {} · 注册费 {}.{:02} 元 · 手续费 {}.{:02} 元 · 合计 {}.{:02} 元",
            name, self.cid, payment_hex(self.recipient), principal / 100, principal % 100,
            fee / 100, fee % 100, (principal + fee) / 100, (principal + fee) % 100,
        );
        let account_id = payment_hex(self.wallet);
        let payload = serde_json::to_vec(&RegistrationPaymentReview {
            domain: "onstate_admin_governance",
            qr_proto: "QR_V1",
            action_type: "确认担任法定代表人并支付注册费",
            actor_cid_number: self.registrar,
            actor_province_name: "",
            account_id: &account_id,
            target: &target,
            before_hash: "",
            after_hash: &request,
            action_id: &request,
            request_hash: &request,
            expires_at: self.expires_at,
        }).map_err(|_| "Invalid registration payment payload")?;
        Ok((request, payload))
    }
}


#[derive(Default, Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InitialInstitutionRoles {
    pub system_administrators: Vec<Vec<u8>>,
    pub account_administrators: Vec<Vec<u8>>,
    pub roles: Vec<crate::InstitutionRoleMutation>,
}

impl InitialInstitutionRoles {
    pub fn work(&self) -> u64 {
        self.roles.iter().fold(
            (self.system_administrators.len() + self.account_administrators.len()) as u64,
            |total, mutation| match mutation {
                crate::InstitutionRoleMutation::Create { permissions, assignments, .. } =>
                    total.saturating_add(1 + (permissions.len() + assignments.len()) as u64),
                _ => total.saturating_add(1),
            },
        )
    }
}

impl NewInstitutionRegistration {
    /// 管理员仍对原登记资料编码签名，不包含法定代表人的付款回执。
    pub fn draft(&self) -> impl Encode + '_ {
        (&self.names, &self.town_code, &self.parent_cid, &self.representative, &self.initial, &self.trade_name)
    }

    pub fn valid_scope_lengths(&self, max_name: usize, max_cid: usize) -> bool {
        self.town_code.len() <= max_name
            && self
                .parent_cid
                .as_ref()
                .is_none_or(|parent| parent.len() <= max_cid)
    }
}

pub const INSTITUTION_NAME_MAX_BYTES: u32 = 128;

pub fn valid_names(names: [&[u8]; 6]) -> bool {
    names
        .into_iter()
        .all(crate::valid_legal_representative_name)
}

/// 共用登记与更名校验。各实体提供本模块存储、错误和人员资格判断。
/// Registration and renaming share checks while each pallet supplies storage, errors and eligibility.
pub trait Registration: NameIndex
where
    Self::Name: codec::FullCodec + Clone + TryFrom<Vec<u8>>,
    Self::Cid: Clone + TryFrom<Vec<u8>>,
    Self::Block: codec::FullCodec,
{
    type Account;
    type Authority: RegistryAuthority<Self::Account>;
    type Directory: InstitutionMultisigQuery<Self::Account>;
    type Records: StorageMap<
        Self::Cid,
        InstitutionInfo<Self::Block, Self::Name, Self::Cid>,
        Query = Option<InstitutionInfo<Self::Block, Self::Name, Self::Cid>>,
    >;
    type Registrars: StorageMap<Self::Cid, Self::Cid, Query = Option<Self::Cid>>;
    const PRIVATE: bool;
    const INVALID_NAME: Self::Error;
    const INVALID_REPRESENTATIVE: Self::Error;
    const INVALID_PERSON: Self::Error;
    const ALREADY_REGISTERED: Self::Error;
    const DENIED: Self::Error;
    const NOT_FOUND: Self::Error;
    const EMPTY_CID: Self::Error;

    fn person_eligible(person: &[u8]) -> bool;

    fn prepare_registration(
        registrar: &Self::Account,
        cid: &Self::Cid,
        registration: &NewInstitutionRegistration,
        actor: &[u8],
        role: &[u8],
        max_name: usize,
        now: Self::Block,
    ) -> Result<
        (
            InstitutionInfo<Self::Block, Self::Name, Self::Cid>,
            Self::Cid,
        ),
        Self::Error,
    > {
        // Bound decoded input before checking text or hashing the registration.
        let max_cid = genesis::core_const::CID_NUMBER_MAX_BYTES as usize;
        let representative = &registration.representative;
        ensure!(
            registration.names.iter().all(|name| name.len() <= max_name),
            Self::INVALID_NAME
        );
        ensure!(
            representative.family_name.len() <= max_name
                && representative.given_name.len() <= max_name,
            Self::INVALID_REPRESENTATIVE
        );
        ensure!(
            representative.person_cid.len() <= max_cid,
            Self::INVALID_PERSON
        );
        ensure!(
            registration.valid_scope_lengths(max_name, max_cid),
            Self::INVALID_CID
        );
        let parts =
            number::parse_cid_number_parts_bytes(cid.as_ref()).map_err(|_| Self::INVALID_CID)?;
        let code = parts.institution;
        let needs_town = code::admin_level(&code) == Some(code::AdminLevel::Town);
        ensure!(
            needs_town != registration.town_code.is_empty(),
            Self::INVALID_CID
        );
        let ordinary = crate::business_action::is_ordinary_institution(code, cid.as_ref());
        let independent = Self::PRIVATE && matches!(&code, b"SFGT" | b"SFGP");
        let parent = registration.parent_cid.as_deref();
        ensure!(
            ordinary || independent || code == code::UNIN,
            Self::INVALID_CID
        );
        ensure!(
            if Self::PRIVATE {
                !code::is_public_legal_code(&code)
            } else {
                !code::is_private_legal_code(&code)
            },
            Self::INVALID_CID
        );
        ensure!(
            !Self::Records::contains_key(cid) && !Self::Sibling::cid_exists(cid),
            Self::ALREADY_REGISTERED
        );
        ensure!(
            Self::Authority::can_register_institution_origin(
                registrar,
                actor,
                role,
                cid.as_ref(),
                code
            ),
            Self::DENIED
        );
        if crate::roles::requires_municipal_registrar(code) {
            let registrar = number::parse_cid_number_parts_bytes(actor).map_err(|_| Self::DENIED)?;
            ensure!(registrar.institution == *b"CREG", Self::DENIED);
        }
        if code == code::UNIN {
            let parent = parent.ok_or(Self::INVALID_CID)?;
            ensure!(
                crate::institution::institution_parent_covers(parent, cid.as_ref()),
                Self::INVALID_CID
            );
            let parent_parts =
                number::parse_cid_number_parts_bytes(parent).map_err(|_| Self::INVALID_CID)?;
            ensure!(
                code::is_private_legal_code(&parent_parts.institution) == Self::PRIVATE,
                Self::INVALID_CID
            );
            ensure!(
                Self::Directory::lookup_institution_account(
                    parent,
                    genesis::accounts::RESERVED_NAME_MAIN,
                )
                .is_some(),
                Self::NOT_FOUND
            );
            ensure!(parts.profit == parent_parts.profit, Self::INVALID_CID);
        } else {
            ensure!(parent.is_none(), Self::INVALID_CID);
        }
        ensure!(
            valid_representative_names(
                &representative.family_name, &representative.given_name, Self::PRIVATE,
            ),
            Self::INVALID_REPRESENTATIVE
        );
        ensure!(
            Self::person_eligible(&representative.person_cid),
            Self::INVALID_PERSON
        );
        let name = |bytes: &[u8]| -> Result<Self::Name, Self::Error> {
            ensure!(
                crate::valid_legal_representative_name(bytes),
                Self::INVALID_NAME
            );
            bytes.to_vec().try_into().map_err(|_| Self::INVALID_NAME)
        };
        let [full_name, short_name, full_name_zh, short_name_zh, full_name_en, short_name_en] =
            &registration.names;
        let person_cid: Self::Cid = representative
            .person_cid
            .clone()
            .try_into()
            .map_err(|_| Self::INVALID_PERSON)?;
        let info = InstitutionInfo {
            full_name: name(full_name)?,
            short_name: name(short_name)?,
            full_name_zh: name(full_name_zh)?,
            short_name_zh: name(short_name_zh)?,
            full_name_en: name(full_name_en)?,
            short_name_en: name(short_name_en)?,
            town_code: registration
                .town_code
                .clone()
                .try_into()
                .map_err(|_| Self::INVALID_CID)?,
            legal_representative: Some(crate::LegalRepresentative {
                family_name: representative.family_name.clone().try_into().map_err(|_| Self::INVALID_REPRESENTATIVE)?,
                given_name: representative.given_name.clone().try_into().map_err(|_| Self::INVALID_REPRESENTATIVE)?,
                person_cid: person_cid.clone(),
            }),
            institution_code: code,
            created_at: now,
        };

        Ok((info, person_cid))
    }

    fn rename(
        submitter: &Self::Account,
        cid: &Self::Cid,
        names: [&Self::Name; 6],
        actor: &[u8],
        role: &[u8],
    ) -> Result<(), Self::Error> {
        ensure!(!cid.as_ref().is_empty(), Self::EMPTY_CID);
        ensure!(
            valid_names(names.map(|name| name.as_ref())),
            Self::INVALID_NAME
        );
        let mut info = Self::Records::get(cid).ok_or(Self::NOT_FOUND)?;
        ensure!(
            Self::Registrars::get(cid).is_some_and(|registered| registered.as_ref() == actor),
            Self::DENIED
        );
        ensure!(
            Self::Authority::can_register_institution_origin(
                submitter,
                actor,
                role,
                cid.as_ref(),
                info.institution_code
            ),
            Self::DENIED
        );
        let [full, short, zh, short_zh, en, short_en] = names;
        Self::update_name_index(
            cid,
            [
                info.full_name.as_ref(),
                info.full_name_zh.as_ref(),
                info.full_name_en.as_ref(),
            ],
            [full.as_ref(), zh.as_ref(), en.as_ref()],
        )?;
        info.full_name = full.clone();
        info.short_name = short.clone();
        info.full_name_zh = zh.clone();
        info.short_name_zh = short_zh.clone();
        info.full_name_en = en.clone();
        info.short_name_en = short_en.clone();
        Self::Records::insert(cid, info);
        Ok(())
    }
}

/// 将核验通过的登记、任职、账户与名称写入调用模块。 / Persist verified records, appointments, accounts and names in the invoking pallet.
#[macro_export]
macro_rules! impl_institution_registration {
    (private = $private:literal) => {
        impl<T: Config> Pallet<T> {
            pub(crate) fn register_new_institution(
                registrar: T::AccountId,
                cid: CidNumberOf<T>,
                registration: NewInstitutionRegistration,
                actor: CidNumberOf<T>,
                role: RoleCodeOf,
            ) -> DispatchResult {
                let now = frame_system::Pallet::<T>::block_number();
                let (info, person_cid) = Self::prepare_registration(
                    &registrar,
                    &cid,
                    &registration,
                    &actor,
                    &role,
                    T::MaxAccountNameLength::get() as usize,
                    now,
                )?;
                let initial = &registration.initial;
                ensure!(
                    initial.work() == 0 || T::RegistryAuthority::can_initialize_registration_roles(&actor),
                    Error::<T>::RegistrationRoleChangeDenied
                );
                ensure!(
                    registration.encoded_size() <= <T as voteengine::Config>::MaxProposalDataLen::get() as usize,
                    Error::<T>::TooManyGovernanceChanges
                );
                ensure!(
                    initial.system_administrators.len() >= entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS,
                    Error::<T>::FixedRoleSeatsMismatch
                );
                let limit = T::MaxRoleEntries::get() as usize;
                ensure!(
                    initial.system_administrators.len() <= entitybase::seats::SYSTEM_LIMIT as usize
                        && initial.account_administrators.len() <= entitybase::seats::ACCOUNT_LIMIT as usize
                        && initial.roles.len() <= limit,
                    Error::<T>::TooManyGovernanceChanges
                );
                ensure!(
                    initial.roles.iter().all(|change| matches!(change, entitybase::InstitutionRoleMutation::Create { .. })),
                    Error::<T>::RegistrationRoleChangeDenied
                );
                let code = info.institution_code;
                let parent = registration.parent_cid.as_deref();
                Self::update_name_index(
                    &cid,
                    [b""; 3],
                    [&info.full_name, &info.full_name_zh, &info.full_name_en],
                )?;
                let reference = institution_governance::registration_reference(
                    crate::MODULE_TAG,
                    &(&cid, &actor, &role, registration.draft()),
                );
                Institutions::<T>::insert(&cid, info);
                InstitutionRegistrarByCid::<T>::insert(&cid, &actor);
                Self::store_default_legal_representative_role(&cid)?;
                let legal_role: RoleCodeOf = entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE
                    .to_vec()
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidRoleCode)?;
                let assignment = InstitutionAssignment {
                    cid_number: cid.clone(),
                    person_cid,
                    role_code: legal_role.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: InstitutionAssignmentSource::Registry,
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

                let kinds =
                    entitybase::accounts::required_protocol_account_kinds(code, &cid, parent)
                        .ok_or(Error::<T>::InvalidInstitutionCode)?;
                Self::register_protocol_accounts(&cid, kinds, now)?;

                let mut seen = sp_std::collections::btree_set::BTreeSet::new();
                for person in &initial.system_administrators {
                    ensure!(seen.insert(person), Error::<T>::DuplicateAssignment);
                    Self::appoint_administrator(&cid, None, Some(person.clone()), reference, InstitutionAssignmentSource::Registry)?;
                }
                {
                    let targets = initial.account_administrators.iter().cloned().map(|person_cid|
                        entitybase::InstitutionAssignmentTarget {
                            person_cid, term_start: 0, term_end: 0,
                            assignment_source: InstitutionAssignmentSource::Registry,
                            assignment_source_ref: reference.to_vec(),
                            assignment_status: InstitutionAssignmentStatus::Active,
                        }
                    ).collect();
                    Self::set_account_administrators(&cid, targets, &reference, InstitutionAssignmentSource::Registry)?;
                }
                if !initial.roles.is_empty() {
                    Self::apply_role_changes(
                        code, cid.to_vec(), initial.roles.clone(), Vec::new(), None, reference.to_vec(),
                        None, Some(InstitutionAssignmentSource::Registry),
                    )?;
                    Self::ensure_configuration(&cid)?;
                }

                T::RegistryAuthority::settle_registry_registration(
                    &registrar, &cid, &actor, &role, &registration, $private,
                )?;

                Self::deposit_event(Event::<T>::InstitutionRegistered {
                    cid_number: cid,
                    registrar_cid_number: actor,
                    submitter: registrar,
                });
                Ok(())
            }
        }

        pub(crate) fn do_update_institution_info<T: pallet::Config>(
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
            Pallet::<T>::rename(
                &submitter,
                &cid_number,
                [
                    &full_name,
                    &short_name,
                    &full_name_zh,
                    &short_name_zh,
                    &full_name_en,
                    &short_name_en,
                ],
                &actor_cid_number,
                &actor_role_code,
            )?;
            Pallet::<T>::deposit_event(Event::<T>::InstitutionInfoUpdated {
                cid_number,
                full_name,
                short_name,
                full_name_zh,
                short_name_zh,
                full_name_en,
                short_name_en,
                submitter,
            });
            Ok(())
        }

        impl<T: pallet::Config> entitybase::InstitutionCidQuery<pallet::CidNumberOf<T>>
            for pallet::Pallet<T>
        {
            fn cid_exists(cid_number: &pallet::CidNumberOf<T>) -> bool {
                pallet::Institutions::<T>::contains_key(cid_number)
            }
            fn institution_names_ready() -> bool {
                pallet::InstitutionNameIndex::<T>::get().ready
            }

            fn institution_name_count(key: &entitybase::institution_name::NameKey) -> u32 {
                pallet::InstitutionNameCounts::<T>::get(key)
            }
        }

        impl<T: Config> NameIndex for Pallet<T> {
            type Cid = CidNumberOf<T>;
            type Name = AccountNameOf<T>;
            type Block = BlockNumberFor<T>;
            type Counts = InstitutionNameCounts<T>;
            type Progress = InstitutionNameIndex<T>;
            type Sibling = T::SiblingInstitutionQuery;
            type Error = Error<T>;
            const BUILDING: Self::Error = Error::<T>::InstitutionNameIndexBuilding;
            const INVALID_CID: Self::Error = Error::<T>::InvalidInstitutionCode;
            const CONFLICT: Self::Error = Error::<T>::InstitutionNameInUse;
            fn db_weight() -> frame_support::weights::RuntimeDbWeight {
                T::DbWeight::get()
            }
            fn entries(
                cursor: Option<&Self::Cid>,
            ) -> impl Iterator<Item = (Self::Cid, InstitutionInfoOf<T>)> {
                match cursor {
                    Some(cid) => Institutions::<T>::iter_from_key(cid),
                    None => Institutions::<T>::iter(),
                }
            }
        }

        impl<T: Config> Registration for Pallet<T> {
            type Account = T::AccountId;
            type Authority = T::RegistryAuthority;
            type Directory = T::InstitutionQuery;
            type Records = Institutions<T>;
            type Registrars = InstitutionRegistrarByCid<T>;
            const PRIVATE: bool = $private;
            const INVALID_NAME: Self::Error = Error::<T>::EmptyAccountName;
            const INVALID_REPRESENTATIVE: Self::Error = Error::<T>::EmptyLegalRepresentativeName;
            const INVALID_PERSON: Self::Error = Error::<T>::InvalidAssignmentPerson;
            const ALREADY_REGISTERED: Self::Error = Error::<T>::CidAlreadyRegistered;
            const DENIED: Self::Error = Error::<T>::RegistryAuthorityDenied;
            const NOT_FOUND: Self::Error = Error::<T>::InstitutionNotFound;
            const EMPTY_CID: Self::Error = Error::<T>::EmptyCidNumber;

            fn person_eligible(person: &[u8]) -> bool {
                Self::has_person_binding(person)
            }
        }
    };
}
