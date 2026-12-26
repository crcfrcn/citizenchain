//! 完整机构调用基准：setup只准备所属临时状态，计时内执行真实注册局/岗位授权。 / Complete institutional call benchmark: setup only prepares the temporary state to which it belongs, and executes the real registry/post authorization within the time.
#![cfg(feature = "runtime-benchmarks")]
use crate::{pallet::*, Call, Config, InstitutionAccountInfo, Pallet, RegisteredInstitution, RoleCodeOf};

extern crate alloc;
use alloc::format;
use voteengine::CitizenIdentityReader as _;
use entitybase::{
    BusinessActionId, InstitutionAssignment, InstitutionAssignmentSource,
    InstitutionAssignmentStatus, InstitutionRole, InstitutionRoleStatus, RoleBusinessPermission,
    RolePermissionOperation, RoleSubject,
};
use frame_benchmarking::v2::*;
use frame_support::{ensure, traits::{Get, UnixTime}};
use frame_system::RawOrigin;
use sp_runtime::sp_std::{vec, vec::Vec};

/// 注册局上下文由Runtime复用其真实地址授权准备入口；不修改生产鉴权接口。 / The context of the registry is authorized by Runtime to reuse its real address to prepare the entrance; the production authentication interface is not modified.
pub struct Registry<AccountId> {
    pub caller: AccountId,
    pub cid: Vec<u8>,
    pub role: Vec<u8>,
    pub province: Vec<u8>,
    pub city: Vec<u8>,
}
pub trait BenchmarkSetup: Config {
    fn registry() -> Registry<Self::AccountId>;

    fn registration_payer() -> Self::AccountId;
    fn registration_payment(
        registry: &Registry<Self::AccountId>, cid: &[u8],
        registration: &entitybase::registration::NewInstitutionRegistration,
    ) -> entitybase::registration::RegistrationPayment;

    fn prepare_name_index() {
        crate::InstitutionNameIndex::<Self>::put(entitybase::institution_name::IndexProgress {
            cursor: None,
            ready: true,
        });
    }

    fn federal_registry_for_direct_registration() -> Registry<Self::AccountId> {
        Self::registry()
    }

    fn city_registry_for_direct_registration() -> Registry<Self::AccountId> {
        Self::registry()
    }
}
struct FixturePerson<AccountId> {
    account_id: AccountId,
    cid_number: voteengine::CidNumber,
}

fn fixture_person<T: Config>(account_id: T::AccountId) -> FixturePerson<T::AccountId> {
    T::CitizenIdentityReader::benchmark_seed_identity(&account_id, &voteengine::PopulationScope::Country);
    let cid_number = T::CitizenIdentityReader::person_cid(&account_id).expect("基准人员必须有有效绑定");
    FixturePerson { account_id, cid_number }
}

struct Fixture<T: Config> {
    registry: Registry<T::AccountId>,
    cid: CidNumberOf<T>,
    caller: T::AccountId,
    role: crate::roles::RoleCodeOf,
    people: Vec<FixturePerson<T::AccountId>>,
}
fn prepare<T: BenchmarkSetup>() -> Fixture<T> {
    prepare_institution::<T>(T::registry())
}

fn prepare_institution<T: Config>(registry: Registry<T::AccountId>) -> Fixture<T> {
    frame_system::Pallet::<T>::set_block_number(1u32.into());
    let province = core::str::from_utf8(&registry.province).unwrap();
    let city = core::str::from_utf8(&registry.city).unwrap();
    let number = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: "weights-publicentity",
            p1: "0",
            province_code: province,
            province_name: "基准省",
            city_code: city,
            city_name: "基准市",
            year: 2026,
            institution: "CGOV",
        },
    )
    .unwrap();
    let cid: CidNumberOf<T> = number.into_bytes().try_into().unwrap();
    let role: crate::roles::RoleCodeOf = b"BENCHMARK_ROLE".to_vec().try_into().unwrap();
    let count = <T as Config>::MaxRoleEntries::get();
    let people = (0..count).map(|i| fixture_person::<T>(account("entity-person", i, 0))).collect::<Vec<_>>();
    let caller = people[0].account_id.clone();
    Institutions::<T>::insert(
        &cid,
        crate::InstitutionInfo {
            full_name: b"Benchmark".to_vec().try_into().unwrap(),
            short_name: b"Bench".to_vec().try_into().unwrap(),
            full_name_zh: b"Benchmark".to_vec().try_into().unwrap(),
            short_name_zh: b"Bench".to_vec().try_into().unwrap(),
            full_name_en: b"Test Institution".to_vec().try_into().unwrap(),
            short_name_en: b"Test Institution".to_vec().try_into().unwrap(),
            town_code: Default::default(),
            legal_representative: None,
            institution_code: *b"CGOV",
            created_at: 1u32.into(),
        },
    );

    InstitutionGovernanceThresholds::<T>::insert(&cid, count / 2 + 1);
    InstitutionRoles::<T>::insert(
        &cid,
        &role,
        InstitutionRole {
            cid_number: cid.clone(),
            role_code: role.clone(),
            role_name: b"Benchmark".to_vec().try_into().unwrap(),
            term_required: false,
            role_status: InstitutionRoleStatus::Active,
                    seats: T::MaxRoleEntries::get(),
        },
    );
    let assignments: crate::roles::RoleAssignmentsOf<T> = people
        .iter()
        .map(|a| InstitutionAssignment {
            cid_number: cid.clone(),
            person_cid: a.cid_number.to_vec().try_into().unwrap(),
            role_code: role.clone(),
            term_start: 0,
            term_end: 0,
            assignment_source: InstitutionAssignmentSource::Genesis,
            assignment_source_ref: Default::default(),
            assignment_status: InstitutionAssignmentStatus::Active,
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    InstitutionRoleAssignments::<T>::insert(&cid, &role, assignments);
    let permissions: crate::roles::RolePermissionsOf<T> = [
        entitybase::business_action::ACTION_INSTITUTION_CLOSE,
        entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
    ]
    .into_iter()
    .flat_map(|action| {
        [
            RolePermissionOperation::Propose,
            RolePermissionOperation::Vote,
        ]
        .map(|operation| RoleBusinessPermission {
            role_subject: RoleSubject {
                cid_number: cid.clone(),
                role_code: role.clone(),
            },
            business_action_id: BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec().try_into().unwrap(),
                action_code: action,
            },
            operation,
        })
    })
    .collect::<Vec<_>>()
    .try_into()
    .unwrap();
    InstitutionRolePermissions::<T>::insert(&cid, &role, permissions);
    Fixture {
        registry,
        cid,
        caller,
        role,
        people,
    }
}
#[cfg(test)]
impl BenchmarkSetup for crate::tests::Test {
    fn registry() -> Registry<Self::AccountId> {
        Registry {
            caller: crate::tests::creator_account_id(),
            cid: crate::tests::registry_cid().into_inner(),
            role: b"REGISTRY-ROLE".to_vec(),
            province: b"GD".to_vec(),
            city: b"001".to_vec(),
        }
    }
}










/// 最大有效政策夹具；只有runtime-benchmarks暴露，生产不增加写入入口。 / Maximum effective policy fixtures; only runtime-benchmarks are exposed, and production does not increase the writing input.
pub fn policy_fixture<T: BenchmarkSetup>() -> (
    T::AccountId,
    CidNumberOf<T>,
    crate::RoleCodeOf,
    entitybase::InstitutionPolicyAction,
    [u8; 32],
) {
    // 政策只治理本机构，不执行登记，不创建或借用注册局权限。 / The policy only governs the institution, does not implement registration, does not create or borrow the authority of the registry.
    let mut f = prepare_institution::<T>(Registry {
        caller: account("unused-registrar", 0, 0),
        cid: Vec::new(),
        role: Vec::new(),
        province: b"GD".to_vec(),
        city: b"001".to_vec(),
    });
    let old = f.role.clone();
    let code: crate::RoleCodeOf =
        entitybase::generate_dynamic_role_code(crate::MODULE_TAG, &f.cid, 0, 700)
            .try_into()
            .unwrap();
    let mut role = InstitutionRoles::<T>::take(&f.cid, &old).unwrap();
    role.role_code = code.clone();
    role.role_name = vec![b'G'; T::MaxAccountNameLength::get() as usize]
        .try_into()
        .unwrap();
    let mut assignments = InstitutionRoleAssignments::<T>::take(&f.cid, &old);
    for assignment in &mut assignments {
        assignment.role_code = code.clone();
        assignment.assignment_source_ref = vec![b'r'; 128].try_into().unwrap();
    }
    InstitutionRolePermissions::<T>::remove(&f.cid, &old);
    InstitutionRoles::<T>::insert(&f.cid, &code, role);
    InstitutionRoleAssignments::<T>::insert(&f.cid, &code, assignments);
    f.role = code;
    Pallet::<T>::store_default_legal_representative_role(&f.cid).unwrap();
    let count =
        entitybase::institution_governance::MAX_POLICY_ROLES.min(T::MaxRoleEntries::get()) - 1;
    let legal: crate::RoleCodeOf = b"LR".to_vec().try_into().unwrap();
    let mut budget = entitybase::institution_governance::MAX_POLICY_PERMISSIONS
        - InstitutionRolePermissions::<T>::get(&f.cid, &legal).len() as u32;
    let mut changes = Vec::new();
    for index in 0..count {
        let code: crate::RoleCodeOf = entitybase::generate_dynamic_role_code(
            crate::MODULE_TAG,
            &f.cid,
            u64::from(index),
            700,
        )
        .try_into()
        .unwrap();
        if index > 0 {
            let mut name = alloc::format!("Native {index:02}").into_bytes();
            name.resize(T::MaxAccountNameLength::get() as usize, b'R');
            InstitutionRoles::<T>::insert(
                &f.cid,
                &code,
                InstitutionRole {
                    cid_number: f.cid.clone(),
                    role_code: code.clone(),
                    role_name: name.try_into().unwrap(),
                    term_required: false,
                    role_status: InstitutionRoleStatus::Active,
                    seats: 1,
                },
            );
        }
        UsedRoleCodes::<T>::insert(&f.cid, &code, true);
        // 预留其余岗位各两项治理权限；固定LR权限同样计入总量。 / Reserve two governance permissions for each of the remaining positions; fixed LR permissions are also included in the total amount.
        let size = budget.saturating_sub((count - index - 1) * 2).min(6);
        let permissions = [
            (crate::MODULE_TAG, 3),
            (crate::MODULE_TAG, 2),
            (entitybase::business_action::MODULE_MULTISIG, 0),
        ]
        .into_iter()
        .flat_map(|(tag, action_code)| {
            [
                RolePermissionOperation::Propose,
                RolePermissionOperation::Vote,
            ]
            .map(|operation| entitybase::RolePermissionSpec {
                business_action_id: BusinessActionId {
                    module_tag: tag.to_vec(),
                    action_code,
                },
                operation,
            })
        })
        .take(size as usize)
        .collect::<Vec<_>>();
        budget -= permissions.len() as u32;
        let stored = permissions
            .iter()
            .map(|spec| RoleBusinessPermission {
                role_subject: RoleSubject {
                    cid_number: f.cid.clone(),
                    role_code: code.clone(),
                },
                business_action_id: BusinessActionId {
                    module_tag: spec
                        .business_action_id
                        .module_tag
                        .clone()
                        .try_into()
                        .unwrap(),
                    action_code: spec.business_action_id.action_code,
                },
                operation: spec.operation,
            })
            .collect::<Vec<_>>();
        let stored: crate::RolePermissionsOf<T> = stored.try_into().unwrap();
        InstitutionRolePermissions::<T>::insert(&f.cid, &code, stored);
        changes.push(entitybase::RolePermissionChange {
            role_code: code.to_vec(),
            permissions,
        });
    }
    InstitutionRoleNonce::<T>::insert(&f.cid, u64::from(count));
    Pallet::<T>::ensure_configuration(&f.cid).unwrap();
    let state = Pallet::<T>::registration_state_hash(&f.cid).unwrap();
    (
        f.caller,
        f.cid,
        f.role,
        entitybase::InstitutionPolicyAction {
            permission_changes: changes,
            threshold: None,
        },
        state,
    )
}

fn direct_registration_fixture<T: BenchmarkSetup>(
    registry: Registry<T::AccountId>,
    branch: bool,
) -> (
    Registry<T::AccountId>,
    CidNumberOf<T>,
    entitybase::institution_governance::NewInstitutionRegistration,
) {
    T::prepare_name_index();
    frame_system::Pallet::<T>::set_block_number(1u32.into());
    let representative = fixture_person::<T>(T::registration_payer());
    let cid: CidNumberOf<T> = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: "benchmark-direct-registration",
            p1: if branch { "0" } else { "0" },
            province_code: core::str::from_utf8(&registry.province).unwrap(),
            province_name: "基准省",
            city_code: core::str::from_utf8(&registry.city).unwrap(),
            city_name: "基准市",
            year: 2026,
            institution: if branch { "UNIN" } else { "TGOV" },
        },
    )
    .unwrap()
    .into_bytes()
    .try_into()
    .unwrap();
    let max = T::MaxAccountNameLength::get() as usize;
    let mut town_code = Vec::new();
    if !branch {
        genesis::cid::country::area::for_each_area(|area| {
            if let genesis::cid::country::area::AreaItem::Town(town) = area {
                if town_code.is_empty() && town.province_code.as_bytes() == registry.province
                    && town.city_code.as_bytes() == registry.city {
                    town_code = town.town_code.as_bytes().to_vec();
                }
            }
        });
        assert!(!town_code.is_empty(), "benchmark registry must cover a town");
    }
    let mut registration = entitybase::institution_governance::NewInstitutionRegistration {
        trade_name: None,
        payment: None,
        initial: entitybase::registration::InitialInstitutionRoles {
            system_administrators: (0..2).map(|n| fixture_person::<T>(account("registration-system-admin", n, 0)).cid_number.to_vec()).collect(),
            account_administrators: (0..3).map(|n| fixture_person::<T>(account("registration-payment-admin", n, 0)).cid_number.to_vec()).collect(),
            ..Default::default()
        },
        names: core::array::from_fn(|index| vec![b'a' + index as u8; max]),
        town_code,
        parent_cid: branch.then(|| direct_registration_parent::<T>(&registry, "CGOV")),
        representative: entitybase::LegalRepresentative {
            family_name: vec![b'f'; max],
            given_name: vec![b'g'; max],
            person_cid: representative.cid_number.to_vec(),
        },
    };
    registration.payment = Some(T::registration_payment(&registry, &cid, &registration));
    (registry, cid, registration)
}

fn direct_registration_parent<T: Config>(
    registry: &Registry<T::AccountId>,
    institution: &str,
) -> Vec<u8> {
    let parent: CidNumberOf<T> = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: "benchmark-direct-registration-legal-parent",
            p1: "0",
            province_code: core::str::from_utf8(&registry.province).unwrap(),
            province_name: "基准省",
            city_code: core::str::from_utf8(&registry.city).unwrap(),
            city_name: "基准市",
            year: 2026,
            institution,
        },
    )
    .unwrap()
    .into_bytes()
    .try_into()
    .unwrap();
    let institution_code = genesis::cid::code::institution_code_from_str(institution).unwrap();
    let name: AccountNameOf<T> = b"Benchmark legal parent".to_vec().try_into().unwrap();
    Institutions::<T>::insert(
        &parent,
        crate::InstitutionInfo {
            full_name: name.clone(),
            short_name: name.clone(),
            full_name_zh: name.clone(),
            short_name_zh: name.clone(),
            full_name_en: name.clone(),
            short_name_en: name,
            town_code: Default::default(),
            legal_representative: None,
            institution_code,
            created_at: 1u32.into(),
        },
    );
    let main = genesis::accounts::RESERVED_NAME_MAIN;
    let account_name: AccountNameOf<T> = main.to_vec().try_into().unwrap();
    let (account_id, _) = Pallet::<T>::derive_institution_account(&parent, main).unwrap();
    InstitutionAccounts::<T>::insert(
        &parent,
        &account_name,
        InstitutionAccountInfo {
            account_id: account_id.clone(),
            initial_balance: 0u32.into(),
            created_at: 1u32.into(),
        },
    );
    AccountRegisteredCid::<T>::insert(
        &account_id,
        RegisteredInstitution {
            cid_number: parent.clone(),
            account_name,
        },
    );
    parent.into_inner()
}

fn verify_direct_registration<T: Config>(
    cid: &CidNumberOf<T>,
    expected_actor: &CidNumberOf<T>,
    person_cid: &[u8],
    _branch: bool,
) {
    assert_eq!(
        InstitutionRegistrarByCid::<T>::get(cid).as_ref(),
        Some(expected_actor)
    );
    let registered = Institutions::<T>::get(cid).unwrap();
    assert_eq!(
        registered
            .legal_representative
            .unwrap()
            .person_cid
            .as_slice(),
        person_cid
    );
    assert_eq!(
        InstitutionGovernanceThresholds::<T>::get(cid),
        None
    );
    assert_eq!(InstitutionAccounts::<T>::iter_prefix(cid).count(), 2);
}

#[benchmarks(where T:BenchmarkSetup)]
mod benchmarks {
    use super::*;

    #[benchmark(extra)]
    fn configuration_permissions() {
        let (_, cid, _, action, _) = policy_fixture::<T>();
        #[block]
        {
            Pallet::<T>::apply_policy(&cid, &action).unwrap();
        }
    }

    #[benchmark]
    fn update_institution() {
        T::prepare_name_index();
        let f = prepare::<T>();
        InstitutionRegistrarByCid::<T>::insert(
            &f.cid,
            CidNumberOf::<T>::try_from(f.registry.cid.clone()).expect("benchmark registry CID fits"),
        );
        let name: AccountNameOf<T> = vec![b'n'; T::MaxAccountNameLength::get() as usize]
            .try_into()
            .unwrap();
        #[extrinsic_call]
        _(
            RawOrigin::Signed(f.registry.caller),
            f.cid.clone(),
            name.clone(),
            name.clone(),
            name.clone(),
            name.clone(),
            name.clone(),
            name.clone(),
            f.registry.cid,
            f.registry.role,
        );
        assert_eq!(Institutions::<T>::get(f.cid).unwrap().full_name, name);
    }
    /// Measure the complete call with maximum-length names, three distinct bound people,
    /// and the largest protocol account set for a directly registered legal institution.
    #[benchmark]
    fn register_institution() {
        let (registry, cid, registration) = direct_registration_fixture::<T>(T::federal_registry_for_direct_registration(), false);
        let actor: CidNumberOf<T> = registry.cid.try_into().unwrap();
        let role: crate::roles::RoleCodeOf = registry.role.try_into().unwrap();
        let expected_actor = actor.clone();
        let person_cid = registration.representative.person_cid.clone();
        #[extrinsic_call]
        _(RawOrigin::Signed(registry.caller), cid.clone(), registration, actor, role);
        verify_direct_registration::<T>(&cid, &expected_actor, &person_cid, false);
    }
    /// Exercise the real CREG authorization path with the maximum assignment roster.
    #[benchmark(extra)]
    fn register_institution_city() {
        let (registry, cid, registration) = direct_registration_fixture::<T>(T::city_registry_for_direct_registration(), false);
        let actor: CidNumberOf<T> = registry.cid.try_into().unwrap();
        let role: crate::roles::RoleCodeOf = registry.role.try_into().unwrap();
        let expected_actor = actor.clone();
        let person_cid = registration.representative.person_cid.clone();
        #[extrinsic_call]
        register_institution(RawOrigin::Signed(registry.caller), cid.clone(), registration, actor, role);
        verify_direct_registration::<T>(&cid, &expected_actor, &person_cid, false);
    }

    /// Branch registration exercises the parent's cross-entity account lookup.
    #[benchmark(extra)]
    fn register_institution_branch() {
        let (registry, cid, registration) = direct_registration_fixture::<T>(T::city_registry_for_direct_registration(), true);
        let actor: CidNumberOf<T> = registry.cid.try_into().unwrap();
        let role: crate::roles::RoleCodeOf = registry.role.try_into().unwrap();
        let expected_actor = actor.clone();
        let person_cid = registration.representative.person_cid.clone();
        #[extrinsic_call]
        register_institution(RawOrigin::Signed(registry.caller), cid.clone(), registration, actor, role);
        verify_direct_registration::<T>(&cid, &expected_actor, &person_cid, true);
    }




    #[benchmark]
    fn add_institution_account() {
        let f = prepare::<T>();
        let admins = &f.people[..3];
        Pallet::<T>::set_account_administrators(&f.cid, admins.iter().map(|person|
            entitybase::InstitutionAssignmentTarget {
                person_cid: person.cid_number.to_vec(), term_start: 0, term_end: 0,
                assignment_source: InstitutionAssignmentSource::Registry, assignment_source_ref: vec![],
                assignment_status: InstitutionAssignmentStatus::Active,
            }).collect(), &[1], InstitutionAssignmentSource::Registry).unwrap();
        let remaining = T::MaxInstitutionAccounts::get() as usize
            - InstitutionAccounts::<T>::iter_prefix(&f.cid).count();
        let names: InstitutionAccountNamesOf<T> = (0..remaining)
            .map(|i| AccountNameOf::<T>::try_from(format!("benchmark-open-{i}").into_bytes()).unwrap())
            .collect::<Vec<_>>().try_into().unwrap();
        Pallet::<T>::add_institution_account(RawOrigin::Signed(admins[0].account_id.clone()).into(),
            f.cid.clone(), None, names.clone()).unwrap();
        #[extrinsic_call]
        _(RawOrigin::Signed(admins[1].account_id.clone()), f.cid, Some(0), names);
    }

    #[benchmark]
    fn institution_governance() {
        let f = prepare::<T>();
        let action = entitybase::InstitutionGovernanceAction {
            role_mutations: vec![entitybase::InstitutionRoleMutation::Rename {
                role_code: f.role.to_vec(),
                role_name: b"Benchmark renamed".to_vec(),
            }],
            assignment_changes: vec![],
            legal_representative_change: None,
        };
        #[extrinsic_call]
        _(
            RawOrigin::Signed(f.caller),
            f.cid.clone(),
            action,
            f.cid.to_vec(),
            f.role,
        );
    }
    #[benchmark]
    fn governance_names() {
        let f = prepare::<T>();
        let action = entitybase::InstitutionGovernanceAction {
            role_mutations: vec![entitybase::InstitutionRoleMutation::Rename {
                role_code: f.role.to_vec(),
                role_name: vec![b'R'; T::MaxAccountNameLength::get() as usize],
            }],
            assignment_changes: vec![],
            legal_representative_change: None,
        };
        #[extrinsic_call]
        institution_governance(
            RawOrigin::Signed(f.caller),
            f.cid.clone(),
            action,
            f.cid.to_vec(),
            f.role,
        );
    }
    #[benchmark]
    fn close_institution_account() {
        let f = prepare::<T>();
        let admins = &f.people[..3];
        Pallet::<T>::set_account_administrators(&f.cid, admins.iter().map(|person|
            entitybase::InstitutionAssignmentTarget {
                person_cid: person.cid_number.to_vec(), term_start: 0, term_end: 0,
                assignment_source: InstitutionAssignmentSource::Registry, assignment_source_ref: vec![],
                assignment_status: InstitutionAssignmentStatus::Active,
            }).collect(), &[1], InstitutionAssignmentSource::Registry).unwrap();
        let name: AccountNameOf<T> = b"benchmark-close".to_vec().try_into().unwrap();
        let (funding, _) = Pallet::<T>::derive_institution_account(f.cid.as_slice(), name.as_slice()).unwrap();
        InstitutionAccounts::<T>::insert(&f.cid, &name, InstitutionAccountInfo {
            account_id: funding.clone(), initial_balance: 0u32.into(), created_at: 1u32.into(),
        });
        AccountRegisteredCid::<T>::insert(&funding, RegisteredInstitution {
            cid_number: f.cid.clone(), account_name: name,
        });
        Pallet::<T>::close_institution_account(RawOrigin::Signed(admins[0].account_id.clone()).into(),
            f.cid.clone(), None, funding.clone()).unwrap();
        #[extrinsic_call]
        _(RawOrigin::Signed(admins[1].account_id.clone()), f.cid, Some(0), funding.clone());
        assert!(!AccountRegisteredCid::<T>::contains_key(funding));
    }
    #[cfg(test)]
    mod registration_fixture_tests {
        use super::*;
        #[test]
        fn configuration_permission_benchmark_fixture_executes() {
            use frame_benchmarking::BenchmarkingSetup;
            crate::tests::new_test_ext().execute_with(|| {
                <configuration_permissions as BenchmarkingSetup<crate::tests::Test>>::unit_test_instance(
                    &configuration_permissions,
                    &[],
                ).unwrap();
            });
        }


    }
}

impl<T: Config> Pallet<T> {
    /// 固定岗位代码和席位沿用协议真源，仅补足任职引用的既有字节边界。 / The fixed post code and seat follow the original source of the agreement, and only supplement the existing byte boundaries of the job reference.
    pub fn benchmark_fixed_roles(raw: &[u8]) -> sp_runtime::DispatchResult {
        let cid: CidNumberOf<T> = raw
            .to_vec()
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark CID"))?;
        let entries =
            InstitutionRoleAssignments::<T>::iter_prefix(&cid).collect::<sp_std::vec::Vec<_>>();
        for (role, mut assignments) in entries {
            for assignment in assignments.iter_mut() {
                assignment.assignment_source_ref =
                    sp_std::vec![b'r';entitybase::ASSIGNMENT_SOURCE_REF_MAX_BYTES as usize]
                        .try_into()
                        .unwrap();
            }
            InstitutionRoleAssignments::<T>::insert(&cid, role, assignments);
        }
        Ok(())
    }

    /// 仅基准准备阶段使用：验证真实名册、岗位与固定席位后写入所属任职存储。 / Only used in the benchmark preparation stage: after verifying the real roster, position and fixed seat, it will be written into the job storage.
    pub fn benchmark_seed_role(
        cid: &[u8],
        role: &[u8],
        action: u32,
        accounts: sp_std::vec::Vec<T::AccountId>,
    ) -> sp_runtime::DispatchResult {
        let cid: CidNumberOf<T> = cid
            .to_vec()
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark CID"))?;
        let role: crate::roles::RoleCodeOf = role
            .to_vec()
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark role"))?;
        let institution = Institutions::<T>::get(&cid).ok_or(sp_runtime::DispatchError::Other(
            "benchmark institution missing",
        ))?;
        use entitybase::InstitutionCapabilityPolicy;
        let business_action_id = entitybase::BusinessActionId {
            module_tag: entitybase::business_action::MODULE_LEGISLATION_YUAN.to_vec(),
            action_code: action,
        };
        // 参议会仅有Vote能力；发起权限只授予能力目录实际允许的机构。 / The Senate only has the ability to Vote; the authority to initiate is only granted to the institutions that are actually allowed by the capacity directory.
        let operations = [
            entitybase::RolePermissionOperation::Propose,
            entitybase::RolePermissionOperation::Vote,
        ]
        .into_iter()
        .filter(|operation| {
            T::InstitutionCapabilityPolicy::allows(cid.as_slice(), &business_action_id, *operation)
        })
        .collect::<sp_std::vec::Vec<_>>();
        ensure!(
            operations.contains(&entitybase::RolePermissionOperation::Vote),
            sp_runtime::DispatchError::Other("benchmark vote capability")
        );
        if !InstitutionRoles::<T>::contains_key(&cid, &role) {
            InstitutionRoles::<T>::insert(
                &cid,
                &role,
                entitybase::InstitutionRole {
                    cid_number: cid.clone(),
                    role_code: role.clone(),
                    role_name: entitybase::roles::member_composition_by_identity(
                        institution.institution_code,
                        cid.as_slice(),
                    )
                    .expect("立法基准必须使用真实成员岗位")
                    .role_name
                    .to_vec()
                    .try_into()
                    .unwrap(),
                    term_required: false,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                    seats: accounts.len().max(1) as u32,
                },
            );
        }
        let permissions: crate::roles::RolePermissionsOf<T> = operations
            .into_iter()
            .map(|operation| entitybase::RoleBusinessPermission {
                role_subject: entitybase::RoleSubject {
                    cid_number: cid.clone(),
                    role_code: role.clone(),
                },
                business_action_id: entitybase::BusinessActionId {
                    module_tag: business_action_id.module_tag.clone().try_into().unwrap(),
                    action_code: action,
                },
                operation,
            })
            .collect::<sp_std::vec::Vec<_>>()
            .try_into()
            .unwrap();
        InstitutionRolePermissions::<T>::insert(&cid, &role, permissions);
        Self::benchmark_seed_role_assignments(&cid, &role, accounts)
    }

    /// 在基准 externalities 配置人员任职，保留所属岗位的权限。 / Assemploy personnel in the benchmark externalities and retain the authority of the position.
    pub fn benchmark_seed_role_assignments(
        cid: &[u8],
        role: &[u8],
        accounts: Vec<T::AccountId>,
    ) -> sp_runtime::DispatchResult {
        let cid = CidNumberOf::<T>::try_from(cid.to_vec()).map_err(|_| Error::<T>::AssignmentCidMismatch)?;
        let role = RoleCodeOf::try_from(role.to_vec()).map_err(|_| Error::<T>::InvalidRoleCode)?;
        let institution = Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
        let info = InstitutionRoles::<T>::get(&cid, &role)
            .ok_or(sp_runtime::DispatchError::Other("benchmark role missing"))?;
        ensure!(
            info.role_status == entitybase::InstitutionRoleStatus::Active,
            sp_runtime::DispatchError::Other("benchmark inactive role")
        );
        if let Some(seats) = entitybase::roles::fixed_role_seats_by_identity(
            institution.institution_code,
            cid.as_slice(),
            role.as_slice(),
        ) {
            ensure!(
                accounts.len() == seats as usize,
                sp_runtime::DispatchError::Other("benchmark fixed seats")
            );
        }
        let day = u32::try_from(<T as voteengine::Config>::TimeProvider::now().as_secs() / 86400)
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark date"))?;
        let assignments = accounts
            .into_iter()
            .map(|account_id| {
                let person_cid = T::CitizenIdentityReader::person_cid(&account_id)
                    .ok_or(sp_runtime::DispatchError::Other("benchmark person binding absent"))?;
                let person_cid = CidNumberOf::<T>::try_from(person_cid.into_inner())
                    .map_err(|_| sp_runtime::DispatchError::Other("benchmark person CID exceeds bound"))?;
                Ok(entitybase::InstitutionAssignment {
                    cid_number: cid.clone(),
                    person_cid,
                    role_code: role.clone(),
                    term_start: if info.term_required { day.max(1) } else { 0 },
                    term_end: if info.term_required {
                        day.saturating_add(365)
                    } else {
                        0
                    },
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                })
            })
            .collect::<Result<sp_std::vec::Vec<_>, sp_runtime::DispatchError>>()?;
        let assignments: crate::roles::RoleAssignmentsOf<T> = assignments
            .try_into()
            .map_err(|_| sp_runtime::DispatchError::Other("benchmark capacity"))?;
        InstitutionRoleAssignments::<T>::insert(cid, role, assignments);
        Ok(())
    }
}
