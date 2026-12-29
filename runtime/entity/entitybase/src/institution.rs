//! 机构资料、目录、层级与辖区。 / Institution records, directories, hierarchy and jurisdiction.

use crate::{institution_name, LegalRepresentative};
use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use scale_info::TypeInfo;

use crate::roles::{
    NJD_JUDICIAL_SEATS, NRC_COMMITTEE_SEATS, PRB_DIRECTOR_SEATS, PRC_COMMITTEE_SEATS,
};
use alloc::{vec, vec::Vec};
use genesis::cid::{
    code::{
        institution_code_from_cid_number, InstitutionCode, FRG, NED, NJD, NLG, NRC, NRP, NSN, NSP,
        PRB, PRC, PRS,
    },
    country::{
        country_cb::COUNTRY_CB, country_ch::COUNTRY_CH, country_jc::COUNTRY_JC,
        country_jy::COUNTRY_JY, country_lf::COUNTRY_LF, country_sf::COUNTRY_SF,
        country_zf::COUNTRY_ZF,
    },
};

/// 总统府使用创世登记的唯一机构 CID。 / The Presidential Office uses its unique genesis CID.
pub fn presidential_office_cid() -> &'static [u8] {
    COUNTRY_ZF
        .iter()
        .find(|entry| {
            institution_code_from_cid_number(entry.cid_number) == Some(genesis::cid::code::PRS)
        })
        .expect("COUNTRY_ZF must contain PRS")
        .cid_number
        .as_bytes()
}

/// 国家级单例机构的创世身份。 / Genesis identity of a national singleton.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SingletonInstitution {
    pub code: InstitutionCode,
    pub cid_number: &'static str,
    pub main_account: [u8; 32],
}

fn singleton_from_lf(code: InstitutionCode) -> SingletonInstitution {
    let item = COUNTRY_LF
        .iter()
        .find(|item| institution_code_from_cid_number(item.cid_number) == Some(code))
        .expect("COUNTRY_LF must contain national legislature singleton");
    SingletonInstitution {
        code,
        cid_number: item.cid_number,
        main_account: item.main_account,
    }
}

/// 六个国家级永久单例。 / The six permanent national singletons.
pub fn singleton_institutions() -> Vec<SingletonInstitution> {
    let prs = &COUNTRY_ZF[0];
    let nsp = &COUNTRY_JC[0];
    let ned = &COUNTRY_JY[0];
    vec![
        SingletonInstitution {
            code: PRS,
            cid_number: prs.cid_number,
            main_account: prs.main_account,
        },
        singleton_from_lf(NLG),
        singleton_from_lf(NSN),
        singleton_from_lf(NRP),
        SingletonInstitution {
            code: NSP,
            cid_number: nsp.cid_number,
            main_account: nsp.main_account,
        },
        SingletonInstitution {
            code: NED,
            cid_number: ned.cid_number,
            main_account: ned.main_account,
        },
    ]
}

/// 识别国家级单例机构码。 / Identify national singleton codes.
pub fn is_permanent_singleton_code(code: &InstitutionCode) -> bool {
    matches!(*code, PRS | NLG | NSN | NRP | NSP | NED)
}

/// 按机构码和 CID 查询国家级单例。 / Find a national singleton by code and CID.
pub fn singleton_by_identity(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<SingletonInstitution> {
    singleton_institutions().into_iter().find(|institution| {
        institution.code == code && institution.cid_number.as_bytes() == cid_number
    })
}

/// 按 CID 查询国家级单例。 / Find a national singleton by CID.
pub fn singleton_by_cid(cid_number: &[u8]) -> Option<SingletonInstitution> {
    singleton_institutions()
        .into_iter()
        .find(|institution| institution.cid_number.as_bytes() == cid_number)
}

/// 国家立法院的两个组成机构。 / The two houses of the national legislature.
pub fn national_legislature_components() -> [SingletonInstitution; 2] {
    [singleton_from_lf(NSN), singleton_from_lf(NRP)]
}

/// 按完整机构 CID 识别联邦政府登记目录。 / Identify federal government institutions by their full registered CID.
pub fn is_federal_government_institution(cid: &[u8]) -> bool {
    COUNTRY_ZF
        .iter()
        .any(|entry| entry.cid_number.as_bytes() == cid)
}

/// 按已登记父机构的类型和辖区检查分支。 / Check a branch against its registered parent’s type and jurisdiction.
pub fn institution_parent_covers(parent: &[u8], branch: &[u8]) -> bool {
    use genesis::cid::{code, number};
    let Ok(parts) = number::parse_cid_number_parts_bytes(parent) else {
        return false;
    };
    let Ok(parent_scope) = number::cid_scope_codes(parent) else {
        return false;
    };
    let Ok(branch_scope) = number::cid_scope_codes(branch) else {
        return false;
    };
    if code::is_education_institution_code(&parts.institution) {
        return parent_scope == branch_scope;
    }
    if code::is_private_legal_code(&parts.institution) {
        return true;
    }
    if !code::is_public_legal_code(&parts.institution) {
        return false;
    }
    match code::admin_level(&parts.institution) {
        Some(code::AdminLevel::National) => true,
        Some(code::AdminLevel::Province) => parent_scope.0 == branch_scope.0,
        _ => parent_scope == branch_scope,
    }
}

/// 受保护机构的创世配置。 / Genesis specification of a protected institution.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FixedInstitution {
    /// 机构码。 / Institution code.
    pub code: InstitutionCode,
    /// 创世主账户。 / Genesis main account.
    pub main_account: [u8; 32],
    /// 创世 CID。 / Genesis CID.
    pub cid_number: &'static str,
    /// 创世预期任职人数。 / Expected number of appointees at genesis.
    pub expected_len: u32,
}

/// 列出受保护的创世治理机构。 / List protected genesis institutions.
pub fn fixed_institutions() -> Vec<FixedInstitution> {
    let mut out = Vec::new();
    for node in COUNTRY_CB.iter() {
        let Some(code) = institution_code_from_cid_number(node.cid_number) else {
            continue;
        };
        if code == NRC {
            out.push(FixedInstitution {
                code: NRC,
                main_account: node.main_account,
                cid_number: node.cid_number,
                expected_len: NRC_COMMITTEE_SEATS,
            });
        } else if code == PRC {
            out.push(FixedInstitution {
                code: PRC,
                main_account: node.main_account,
                cid_number: node.cid_number,
                expected_len: PRC_COMMITTEE_SEATS,
            });
        }
    }
    for node in COUNTRY_CH.iter() {
        if institution_code_from_cid_number(node.cid_number) == Some(PRB) {
            out.push(FixedInstitution {
                code: PRB,
                main_account: node.main_account,
                cid_number: node.cid_number,
                expected_len: PRB_DIRECTOR_SEATS,
            });
        }
    }
    for node in COUNTRY_SF.iter() {
        if institution_code_from_cid_number(node.cid_number) == Some(NJD) {
            out.push(FixedInstitution {
                code: NJD,
                main_account: node.main_account,
                cid_number: node.cid_number,
                expected_len: NJD_JUDICIAL_SEATS,
            });
        }
    }
    out.push(federal_registry_institution());
    out
}

/// 按机构码和 CID 查询受保护机构。 / Find a protected institution by code and CID.
pub fn fixed_institution_by_identity(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<FixedInstitution> {
    fixed_institutions().into_iter().find(|institution| {
        institution.code == code && institution.cid_number.as_bytes() == cid_number
    })
}

/// 按 CID 查询受保护机构。 / Find a protected institution by CID.
pub fn fixed_institution_by_cid(cid_number: &[u8]) -> Option<FixedInstitution> {
    fixed_institutions()
        .into_iter()
        .find(|institution| institution.cid_number.as_bytes() == cid_number)
}

/// 注销队列使用同一个停办记录，身份及机构业务共用查询。
pub mod closing {
    use super::*;
    use frame_support::{
        Blake2_128Concat,
        storage::types::{OptionQuery, StorageMap},
        traits::StorageInstance,
    };

    type Cid = frame_support::BoundedVec<
        u8,
        frame_support::traits::ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>,
    >;

    #[derive(Clone, Copy, Encode, Decode, MaxEncodedLen)]
    pub struct Job {
        pub started: u32,
    }

    pub struct JobsStore;
    impl StorageInstance for JobsStore {
        fn pallet_prefix() -> &'static str {
            "RuntimeInactivity"
        }
        const STORAGE_PREFIX: &'static str = "Closing";
    }

    pub type Jobs = StorageMap<JobsStore, Blake2_128Concat, Cid, Job, OptionQuery>;
    pub struct DeadlinesStore;
    impl StorageInstance for DeadlinesStore {
        fn pallet_prefix() -> &'static str {
            "RuntimeInactivity"
        }
        const STORAGE_PREFIX: &'static str = "Deadline";
    }
    pub type Deadlines = StorageMap<DeadlinesStore, Blake2_128Concat, Cid, u32, OptionQuery>;

    pub fn contains(cid: &[u8]) -> bool {
        Cid::try_from(cid.to_vec()).is_ok_and(Jobs::contains_key)
    }

    pub fn stopped(cid: &[u8], now: impl sp_runtime::traits::UniqueSaturatedInto<u32>) -> bool {
        let now = now.unique_saturated_into();
        Cid::try_from(cid.to_vec()).is_ok_and(|cid| {
            Jobs::contains_key(&cid) || Deadlines::get(cid).is_some_and(|due| due < now)
        })
    }

    pub fn ensure_open(
        cid: &[u8],
        now: impl sp_runtime::traits::UniqueSaturatedInto<u32>,
    ) -> sp_runtime::DispatchResult {
        frame_support::ensure!(
            !stopped(cid, now),
            sp_runtime::DispatchError::Other("主体已停办")
        );
        Ok(())
    }
}

/// 公权和私权分别持有本模块资料，按活跃前缀逐批删除。
#[macro_export]
macro_rules! institution_deregistration {
    () => {
        impl<T: crate::pallet::Config> crate::pallet::Pallet<T> {
            pub fn remove_person_assignments(
                person: &crate::pallet::CidNumberOf<T>,
            ) -> Result<bool, sp_runtime::DispatchError> {
                use crate::pallet::*;
                use frame_support::ensure;
                use sp_runtime::DispatchError;

                ensure!(
                    AssignmentIndexReady::<T>::get(),
                    DispatchError::Other("任职索引正在回填")
                );
                let Some((cid, role)) = PersonAssignments::<T>::iter_key_prefix(person).next()
                else {
                    return Ok(true);
                };
                let mut rows = InstitutionRoleAssignments::<T>::get(&cid, &role);
                rows.retain(|row| row.person_cid != *person);
                Self::put_role_assignments(&cid, &role, rows);
                PersonAssignments::<T>::remove(person, (&cid, &role));
                Institutions::<T>::mutate(&cid, |info| {
                    if let Some(info) = info {
                        if info
                            .legal_representative
                            .as_ref()
                            .is_some_and(|rep| rep.person_cid == *person)
                        {
                            info.legal_representative = None;
                        }
                    }
                });
                Ok(false)
            }

            pub fn remove_empty_account(
                cid: &crate::pallet::CidNumberOf<T>,
                name: &crate::pallet::AccountNameOf<T>,
            ) -> sp_runtime::DispatchResult {
                use crate::pallet::*;
                use frame_support::{ensure, traits::Currency};
                use sp_runtime::{DispatchError, traits::Zero};

                ensure!(
                    $crate::institution::closing::contains(cid),
                    DispatchError::Other("机构未进入注销")
                );
                let account = InstitutionAccounts::<T>::get(cid, name)
                    .ok_or(DispatchError::Other("注销账户不存在"))?;
                ensure!(
                    T::Currency::total_balance(&account.account_id).is_zero(),
                    DispatchError::Other("机构账户尚有余额")
                );
                AccountRegisteredCid::<T>::remove(&account.account_id);
                InstitutionAccounts::<T>::remove(cid, name);
                Ok(())
            }

            fn clear_registration(
                cid: &crate::pallet::CidNumberOf<T>,
                limit: u32,
            ) -> Result<bool, sp_runtime::DispatchError> {
                use crate::pallet::*;
                if let Some(role) = InstitutionRoleAssignments::<T>::iter_key_prefix(cid).next() {
                    Self::remove_role_assignments(cid, role);
                    return Ok(false);
                }
                // 每步只处理一个前缀。提交后，下次从该前缀的首个存活键继续。
                macro_rules! clear {
                    ($table:ident) => {{
                        let keys: sp_std::vec::Vec<_> = $table::<T>::iter_key_prefix(cid)
                            .take(limit as usize)
                            .collect();
                        if !keys.is_empty() {
                            for key in keys {
                                $table::<T>::remove(cid, key);
                            }
                            return Ok(false);
                        }
                    }};
                }
                clear!(InstitutionRoles);
                clear!(InstitutionRolePermissions);
                clear!(UsedRoleCodes);
                clear!(AccountOperationRequests);
                Ok(true)
            }

            fn finish_registration(
                cid: &crate::pallet::CidNumberOf<T>,
                info: &crate::pallet::InstitutionInfoOf<T>,
            ) -> sp_runtime::DispatchResult {
                use crate::pallet::*;
                use frame_support::ensure;
                use sp_runtime::{DispatchError, traits::Zero};
                use $crate::institution_name::{NameIndex, Scope, index_existing_names};

                ensure!(
                    !info.created_at.is_zero()
                        && $crate::institution::fixed_institution_by_cid(cid).is_none()
                        && $crate::institution::closing::contains(cid),
                    DispatchError::Other("机构不可注销")
                );
                // 协议账户保留到主体删除同一块，前置步骤已逐个结清。
                let allowed =
                    $crate::accounts::allowed_protocol_account_kinds(info.institution_code, cid)
                        .ok_or(DispatchError::Other("机构协议账户类型无效"))?;
                let names: sp_std::vec::Vec<_> = InstitutionAccounts::<T>::iter_key_prefix(cid)
                    .take(allowed.len() + 1)
                    .collect();
                ensure!(
                    names.len() <= allowed.len(),
                    DispatchError::Other("机构协议账户索引无效")
                );
                for name in names {
                    ensure!(
                        genesis::accounts::institution_protocol_kind_by_name(&name).is_some(),
                        DispatchError::Other("自定义账户尚未清理")
                    );
                    Self::remove_empty_account(cid, &name)?;
                }
                let progress = InstitutionNameIndex::<T>::get();
                if progress.ready
                    || progress.cursor.is_some_and(|cursor| {
                        Institutions::<T>::hashed_key_for(cid)
                            <= Institutions::<T>::hashed_key_for(cursor)
                    })
                {
                    let scope = Scope::for_cid(cid).map_err(DispatchError::Other)?;
                    index_existing_names(
                        [&info.full_name, &info.full_name_zh, &info.full_name_en],
                        scope,
                        |key| <Self as NameIndex>::change_name_count(key, false),
                    );
                }
                NextAccountOperationId::<T>::remove(cid);
                RegisteredParent::<T>::remove(cid);
                InstitutionRegistrarByCid::<T>::remove(cid);
                InstitutionGovernanceThresholds::<T>::remove(cid);
                InstitutionRoleNonce::<T>::remove(cid);
                AppointmentRevision::<T>::remove(cid);
                ConfigurationRevision::<T>::remove(cid);
                Institutions::<T>::remove(cid);
                Ok(())
            }
        }
    };
}

/// 联邦注册局的固定机构配置。 / Fixed specification of the federal registry.
pub fn federal_registry_institution() -> FixedInstitution {
    let node = COUNTRY_ZF
        .iter()
        .find(|node| institution_code_from_cid_number(node.cid_number) == Some(FRG))
        .expect("COUNTRY_ZF must contain FRG");
    FixedInstitution {
        code: FRG,
        main_account: node.main_account,
        cid_number: node.cid_number,
        expected_len: crate::roles::FEDERAL_REGISTRY_COMMISSIONER.seats.min,
    }
}

/// 机构信息(链上最小集)。 / Institutional information (the smallest set on the chain).
///
/// 链上只保存全国可见的机构身份事实:`cid_number` 作 storage key 已编码省/市/机构码/法人/盈利; / Only the national visible institutional identity facts are saved on the chain: `cid_number` as the storage key has been coded province/city/institution code/legal person/profit;
/// 镇归属使用统一字段 `town_code`:镇行政区公权机构由注册局创建时写入,当前私权机构写空值; / Town affiliation uses the unified field `town_code`: the public authority of the town administrative district is written when it is created by the registry, and the current private authority is written empty value;
/// 主账户/公民付账户由 `(cid_number, 保留名)` 派生且常驻 `InstitutionAccounts`,故不在此重复存; / Main account / Citizen Pay account is derived from `(cid_number, reserved name)` and resides in `InstitutionAccounts`, so it is not duplicated here;
/// 岗位任职和治理阈值由所属实体分别保存。 / The position and governance thresholds are kept separately by the entities to which they belong.
/// 公权/私权机构名称均以上链字段为准;OnState 只保留查询缓存。 / The names of public/private institutions shall be subject to the above chain fields; OnState only retains the query cache.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct InstitutionInfo<BlockNumber, AccountName, CidNumber> {
    /// 机构全称。 / The full name of the institution.
    pub full_name: AccountName,
    /// 机构简称。 / Abbreviation of the institution.
    pub short_name: AccountName,
    /// 中文全称。 / Chinese full name.
    pub full_name_zh: AccountName,
    /// 中文简称。 / Chinese short name.
    pub short_name_zh: AccountName,
    /// 英文全称。 / English full name.
    pub full_name_en: AccountName,
    /// 英文简称。 / English short name.
    pub short_name_en: AccountName,
    /// 所属镇代码。非镇行政区机构与当前私权机构写空值;镇行政区公权机构由注册局创建时写入。 / The town code. Write empty values for non-town administrative institutions and current private institutions; write empty values for public institutions in township administrative regions when they are created by the Registration Bureau.
    pub town_code: AccountName,
    /// 法定代表人公开人员信息。创世没有真实任免资料时为 None。 / The legal representative discloses personnel information. When there is no real appointment and dismissal information in Genesis, it is None.
    pub legal_representative: Option<LegalRepresentative<AccountName, CidNumber>>,
    /// 机构分类和业务路由使用的机构码。 / The agency code used for institutional classification and business routing.
    pub institution_code: InstitutionCode,
    /// 机构注册创建区块号。 / The institution registers and creates the block number.
    pub created_at: BlockNumber,
}

/// runtime 内实体生命周期分类。 / The entity lifecycle classification in runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityKind {
    /// 公权机构生命周期，由 `publicentity` 承载。 / The public power institution lifecycle is carried by `publicentity`.
    PublicInstitution,
    /// 私权机构生命周期，由 `privateentity` 承载。 / The private rights institution lifecycle is carried by `privateentity`.
    PrivateInstitution,
    /// 个人多签生命周期，由 `personal` 承载。 / Personal multi-sign lifecycle, carried by `personal`.
    PersonalMultisig,
}

/// 机构 CID 是否已在某个实体生命周期 pallet 中登记。 / Whether the institution CID has been registered in an entity lifecycle pallet.
///
/// 用于 public/private 两个机构生命周期模块互相查询，防止同一 CID / It is used for public/private two institutional lifecycle modules to query each other to prevent the same CID
/// 在两个模块中重复登记。本 trait 不持有 storage，不形成第二个共享真源。 / Repeat the registration in two modules. This trait does not hold storage and does not form a second shared true source.
pub trait InstitutionCidQuery<CidNumber> {
    /// CID 是否已存在。 / Whether CID already exists.
    fn cid_exists(cid_number: &CidNumber) -> bool;

    fn institution_names_ready() -> bool {
        true
    }

    fn institution_name_count(_key: &institution_name::NameKey) -> u32 {
        0
    }
}

impl<CidNumber> InstitutionCidQuery<CidNumber> for () {
    fn cid_exists(_cid_number: &CidNumber) -> bool {
        false
    }
}
