//! 岗位字段及目录规则。 / Role fields and catalog rules.

#![allow(clippy::expect_used)]
use crate::institution::*;
use codec::Encode;
use genesis::cid::code::*;

use crate::roles::*;

/// Node Guard 按枚举声明序解码岗位和任职状态；任一重排都必须先修改节点协议。 / Node Guard decodes the position and service status according to the order of enumeration declaration; any reordering must first modify the node protocol.
#[test]
fn status_discriminants_match_governance_skeleton() {
    assert_eq!(
        InstitutionRoleStatus::Active as u8,
        crate::roles::ROLE_STATUS_ACTIVE
    );
    assert_eq!(
        InstitutionAssignmentStatus::Active as u8,
        crate::roles::ASSIGNMENT_STATUS_ACTIVE
    );
}

/// 权限操作和授权主体的枚举序号属于跨端 SCALE 契约。 / The enumeration serial number of the permission operation and the authorized subject belongs to the cross-end SCALE contract.
#[test]
fn role_permission_discriminants_are_stable() {
    assert_eq!(RolePermissionOperation::Propose.encode(), vec![0]);
    assert_eq!(RolePermissionOperation::Vote.encode(), vec![1]);

    let institution =
        AuthorizationSubject::<Vec<u8>, Vec<u8>, [u8; 32]>::Institution(RoleSubject {
            cid_number: b"CID-1".to_vec(),
            role_code: b"ROLE-1".to_vec(),
        });
    let personal = AuthorizationSubject::<Vec<u8>, Vec<u8>, [u8; 32]>::PersonalMultisig([9u8; 32]);
    assert_eq!(institution.encode()[0], 0);
    assert_eq!(personal.encode()[0], 1);
}

#[test]
fn dynamic_role_code_uses_exact_domain_and_never_accepts_lowercase() {
    let code = generate_dynamic_role_code(b"pub-mgmt", b"CID-1", 0, 42);
    assert_eq!(code.len(), 34);
    assert!(code.starts_with(b"R_"));
    assert!(code[2..]
        .iter()
        .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(byte)));
    assert_ne!(
        code,
        generate_dynamic_role_code(b"pub-mgmt", b"CID-1", 1, 42),
        "nonce 变化必须生成不同岗位码"
    );
    assert_ne!(
        code,
        generate_dynamic_role_code(b"pub-mgmt", b"CID-1", 0, 43),
        "proposal_id 变化必须生成不同岗位码"
    );
    assert_ne!(
        code,
        generate_dynamic_role_code(b"pri-mgmt", b"CID-1", 0, 42),
        "MODULE_TAG 变化必须生成不同岗位码(哈希域分隔)"
    );
}

/// 完整岗位业务权限的字段声明序就是五端共同使用的 SCALE 格式。 / The field declaration order of the complete position business authority is the SCALE format commonly used by the five ends.
#[test]
fn role_business_permission_field_order_is_stable() {
    let permission = RoleBusinessPermission {
        role_subject: RoleSubject {
            cid_number: b"CID-1".to_vec(),
            role_code: b"ROLE-1".to_vec(),
        },
        business_action_id: BusinessActionId {
            module_tag: b"rt-upg".to_vec(),
            action_code: 7,
        },
        operation: RolePermissionOperation::Propose,
    };
    assert_eq!(
        permission.encode(),
        (
            (b"CID-1".to_vec(), b"ROLE-1".to_vec()),
            (b"rt-upg".to_vec(), 7u32),
            RolePermissionOperation::Propose,
        )
            .encode()
    );
}

/// 岗位字段声明序就是 `PublicEntity::InstitutionRoles` 的链上 SCALE 值格式。 / The job field declaration order is the on-chain SCALE value format of `PublicEntity::InstitutionRoles`.
#[test]
fn institution_role_field_order_matches_node_guard() {
    let role = InstitutionRole {
        cid_number: b"CID-1".to_vec(),
        role_code: b"ROLE-1".to_vec(),
        role_name: "岗位一".as_bytes().to_vec(),
        term_required: true,
        role_status: InstitutionRoleStatus::Active,
        seats: 3,
    };
    assert_eq!(
        role.encode(),
        (
            b"CID-1".to_vec(),
            b"ROLE-1".to_vec(),
            "岗位一".as_bytes().to_vec(),
            true,
            InstitutionRoleStatus::Active,
            3u32,
        )
            .encode()
    );
}

/// 任职字段声明序就是 `PublicEntity::InstitutionRoleAssignments` 元素的链上 SCALE 格式。 / The job field declaration order is the on-chain SCALE format of the `PublicEntity::InstitutionRoleAssignments` element.
#[test]
fn institution_assignment_field_order_matches_node_guard() {
    let assignment = InstitutionAssignment {
        cid_number: b"CID-1".to_vec(),
        person_cid: b"PERSON-CID".to_vec(),
        role_code: b"ROLE-1".to_vec(),
        term_start: 10,
        term_end: 20,
        assignment_source: InstitutionAssignmentSource::PopularElection,
        assignment_source_ref: b"VOTE-1".to_vec(),
        assignment_status: InstitutionAssignmentStatus::Active,
    };
    assert_eq!(
        assignment.encode(),
        (
            b"CID-1".to_vec(),
            b"PERSON-CID".to_vec(),
            b"ROLE-1".to_vec(),
            10u32,
            20u32,
            InstitutionAssignmentSource::PopularElection,
            b"VOTE-1".to_vec(),
            InstitutionAssignmentStatus::Active,
        )
            .encode()
    );
}

#[test]
fn fixed_role_catalog_matches_existing_special_and_common_roles() {
    use crate::roles::{self, SeatRange};
    use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
    use genesis::genesis::CITIZENCHAIN_FOUNDATION;

    let federal = roles::by_institution_cid(FEDERAL_REGISTRY_CID.as_bytes());
    assert_eq!(federal, &[roles::FEDERAL_REGISTRY_COMMISSIONER]);
    assert_eq!(
        federal[0].seats,
        SeatRange {
            min: 0,
            max: None,
            allow_vacancy: true
        }
    );
    assert_eq!(
        federal[0].selection_method,
        Some(roles::SelectionMethod::NominationAppointment)
    );
    let foundation: Vec<_> = roles::for_institution(CITIZENCHAIN_FOUNDATION.cid_number.as_bytes())
        .map(|role| role.role_code)
        .collect();
    assert_eq!(
        foundation,
        [
            "LR",
            "SYSTEM_ADINISTRATOR",
            "ACCOUNT_ADMINISTRATOR",
            "GENESIS_PRODUCT_MANAGER",
            "GENESIS_PROGRAMMER"
        ]
    );
    assert_eq!(
        roles::ACCOUNT_ADMINISTRATOR.seats,
        SeatRange {
            min: 3,
            max: Some(99),
            allow_vacancy: false
        }
    );
    assert_eq!(
        roles::CITY_REGISTRY_COMMISSIONER.seats,
        SeatRange {
            min: 0,
            max: None,
            allow_vacancy: false
        }
    );
    let system = roles::SYSTEM_ADMINISTRATOR.seats;
    assert_eq!(system, SeatRange { min: 2, max: Some(20), allow_vacancy: false });
    assert_eq!(system.min as usize, roles::MIN_CONFIGURATION_ADMINISTRATORS);
    assert!(!roles::valid_assignment_count(system, 0));
    assert!(!roles::valid_assignment_count(system, 1));
    assert!(roles::valid_assignment_count(system, 2));
    assert_eq!(roles::capacity(&roles::SYSTEM_ADMINISTRATOR, 1989), 20);
    assert!(roles::valid_assignment_count(roles::SYSTEM_ADMINISTRATOR.seats,20));
    assert!(!roles::valid_assignment_count(roles::SYSTEM_ADMINISTRATOR.seats,21));
    assert!(roles::valid_assignment_count(roles::ACCOUNT_ADMINISTRATOR.seats,99));
    assert!(!roles::valid_assignment_count(roles::ACCOUNT_ADMINISTRATOR.seats,100));
    assert_eq!(
        roles::PRESIDENT.seats,
        SeatRange {
            min: 1,
            max: Some(1),
            allow_vacancy: true
        }
    );
    assert_eq!(
        roles::PRESIDENT.selection_method,
        Some(roles::SelectionMethod::PopularElection)
    );
    assert_eq!(roles::FSC_DIRECTOR.role_name_zh, "局长");
}

#[test]
fn constitutional_catalog_uses_distinct_titles_and_statutory_allocations() {
    use crate::roles::{self, SeatAllocation, SelectionMethod};

    assert_ne!(roles::FSC_DIRECTOR.role_code.as_bytes(), ROLE_CODE_DIRECTOR);
    assert_eq!(
        roles::by_institution_code(PRB)
            .iter()
            .find(|role| role.role_code == "DIRECTOR")
            .unwrap()
            .role_name_zh,
        "董事"
    );
    for code in [*b"CSLF", *b"TSLF", *b"CEDU", NED, PRC] {
        let roles = roles::by_institution_code(code);
        assert!(roles
            .iter()
            .any(|role| role.role_code == "CHAIR" && role.role_name_zh == "主席"));
        assert!(roles
            .iter()
            .any(|role| role.role_code == "VICE_CHAIR" && role.role_name_zh == "副主席"));
    }
    for (code, min, max) in [
        (NRC, 15, 19),
        (PRC, 7, 9),
        (NED, 105, 155),
        (*b"TSLF", 11, 11),
    ] {
        let seats = roles::by_institution_code(code)
            .iter()
            .find(|role| role.role_code == "COMMITTEE_MEMBER")
            .unwrap()
            .seats;
        assert!(!valid_assignment_count(seats, min - 1));
        assert!(valid_assignment_count(seats, min) && valid_assignment_count(seats, max));
        assert!(!valid_assignment_count(seats, max + 1));
    }
    let directors = roles::by_institution_code(PRB)
        .iter().find(|role| role.role_code == "DIRECTOR").unwrap().seats;
    assert!(!valid_assignment_count(directors, 6));
    assert!(valid_assignment_count(directors, 7) && valid_assignment_count(directors, 9));
    assert!(!valid_assignment_count(directors, 10));
    for (code, member) in [
        (NRC, "COMMITTEE_MEMBER"),
        (PRC, "COMMITTEE_MEMBER"),
        (PRB, "DIRECTOR"),
    ] {
        let role = roles::by_institution_code(code)
            .iter()
            .find(|role| role.role_code == member)
            .unwrap();
        assert_eq!(
            role.selection_method,
            Some(SelectionMethod::InstitutionGovernance)
        );
    }
    for (code, member, allocation) in [
        (*b"CSLF", "COMMITTEE_MEMBER", SeatAllocation::OnePerTown),
        (*b"PSN\0", "SENATOR", SeatAllocation::OnePerCity),
        (
            *b"PRP\0",
            "REPRESENTATIVE",
            SeatAllocation::PopulationPerCity,
        ),
        (
            *b"CLEG",
            "COMMITTEE_MEMBER",
            SeatAllocation::PopulationPerTown,
        ),
        (
            *b"GUN\0",
            "COMMITTEE_MEMBER",
            SeatAllocation::UniversityConstituencies,
        ),
        (
            *b"GSCH",
            "COMMITTEE_MEMBER",
            SeatAllocation::SchoolConstituencies,
        ),
    ] {
        assert_eq!(
            roles::by_institution_code(code)
                .iter()
                .find(|role| role.role_code == member)
                .unwrap()
                .seat_allocation,
            Some(allocation)
        );
    }
    assert_eq!(roles::RESERVE_JOINT_MEETING.len(), 2);
}

#[test]
fn assignment_terms_use_inclusive_days_and_allow_permanent_active_appointments() {
    use crate::roles::{is_effective_assignment, valid_assignment_term};

    assert!(valid_assignment_term(false, 0, 0));
    assert!(!valid_assignment_term(false, 1, 1));
    assert!(!valid_assignment_term(true, 0, 1));
    assert!(!valid_assignment_term(true, 2, 1));
    assert!(is_effective_assignment(true, false, 0, 0, || panic!(
        "permanent role reads no time"
    )));
    assert!(!is_effective_assignment(false, true, 3, 5, || panic!(
        "ended assignment reads no time"
    )));
    for (day, effective) in [(2, false), (3, true), (5, true), (6, false)] {
        assert_eq!(
            is_effective_assignment(true, true, 3, 5, || day * 86_400),
            effective
        );
    }
    assert!(!is_effective_assignment(true, true, 3, u32::MAX, || {
        u64::MAX
    }));
}

#[test]
fn fixed_institutions_cover_fixed_codes_with_expected_counts() {
    let list = fixed_institutions();

    assert_eq!(list.len(), 89, "受保护创世治理机构必须精确为 89 个");
    assert_eq!(list.iter().filter(|item| item.code == NRC).count(), 1);
    assert_eq!(list.iter().filter(|item| item.code == PRC).count(), 43);
    assert_eq!(list.iter().filter(|item| item.code == PRB).count(), 43);
    assert_eq!(list.iter().filter(|item| item.code == NJD).count(), 1);
    assert_eq!(list.iter().filter(|item| item.code == FRG).count(), 1);

    let mut cids = list.iter().map(|item| item.cid_number).collect::<Vec<_>>();
    cids.sort_unstable();
    cids.dedup();
    assert_eq!(cids.len(), list.len(), "保护清单 CID 不得重复");
    let mut accounts = list
        .iter()
        .map(|item| item.main_account)
        .collect::<Vec<_>>();
    accounts.sort_unstable();
    accounts.dedup();
    assert_eq!(accounts.len(), list.len(), "保护清单主账户不得重复");

    let nrc = list.iter().find(|f| f.code == NRC).expect("NRC 必须在册");
    assert_eq!(nrc.expected_len, NRC_COMMITTEE_SEATS);

    let njd = list.iter().find(|f| f.code == NJD).expect("NJD 必须在册");
    assert_eq!(njd.expected_len, NJD_JUDICIAL_SEATS);
    let court = fixed_role_specs(NJD)
        .into_iter()
        .find(|role| role.role_code == ROLE_CODE_CONSTITUTION_GUARD)
        .expect("NJD 必须有护宪岗位");
    assert_eq!(court.role_name, ROLE_CONSTITUTION_GUARD);
    assert_eq!(court.seats, NJD_CONSTITUTION_GUARD_SEATS);

    assert!(list
        .iter()
        .any(|f| f.code == PRC && f.expected_len == PRC_COMMITTEE_SEATS));
    assert!(list
        .iter()
        .any(|f| f.code == PRB && f.expected_len == PRB_DIRECTOR_SEATS));
    let frg = list
        .iter()
        .find(|f| f.code == FRG)
        .expect("FRG 必须作为受保护创世机构在册");
    assert_eq!(frg.expected_len, 0);
}

#[test]
fn fixed_identity_requires_code_and_cid_to_match() {
    let institution = fixed_institutions()[0];
    assert!(
        fixed_institution_by_identity(institution.code, institution.cid_number.as_bytes(),)
            .is_some()
    );
    assert!(fixed_institution_by_identity(institution.code, b"not-genesis-cid",).is_none());
    assert!(fixed_institution_by_identity(*b"CGOV", institution.cid_number.as_bytes(),).is_none());
}

#[test]
fn legal_representative_has_one_role_and_zero_or_one_assignment() {
    use crate::roles::{self, SeatRange};

    let seats = roles::LEGAL_REPRESENTATIVE.seats;
    assert_eq!(
        seats,
        SeatRange {
            min: 1,
            max: Some(1),
            allow_vacancy: true
        }
    );
    assert_eq!(roles::capacity(&roles::LEGAL_REPRESENTATIVE, 1989), 1);
    assert!(valid_assignment_count(seats, 0));
    assert!(valid_assignment_count(seats, 1));
    assert!(!valid_assignment_count(seats, 2));

    for institution in fixed_institutions() {
        assert_eq!(
            fixed_role_assignment_bounds_by_identity(
                institution.code,
                institution.cid_number.as_bytes(),
                ROLE_CODE_LEGAL_REPRESENTATIVE,
            ),
            Some((0, 1)),
            "{} 的法定代表人岗位只允许空缺或一人任职",
            institution.cid_number
        );
    }
}

#[test]
fn nrc_committee_has_nineteen_seats_and_at_least_fifteen_serving_members() {
    let institution = fixed_institutions()
        .into_iter()
        .find(|institution| institution.code == NRC)
        .expect("国家储委会必须在受保护机构清单内");
    assert_eq!(
        fixed_role_assignment_bounds_by_identity(
            NRC,
            institution.cid_number.as_bytes(),
            ROLE_CODE_COMMITTEE_MEMBER,
        ),
        Some((15, 19))
    );
}

#[test]
fn njd_guard_seats_is_seven() {
    // 核对护宪终审的七个席位。 / Verify the seven constitutional review seats.
    assert_eq!(NJD_CONSTITUTION_GUARD_SEATS, 7);
}

#[test]
fn registry_first_registration_and_ownership_are_independent_of_province() {
    let frg = federal_registry_institution().cid_number.as_bytes();
    let city = b"NX013-CREGN-937676656-2026";
    assert!(crate::roles::registry_can_handle_person(frg, b"SELF", true));
    assert!(!crate::roles::registry_can_handle_person(
        frg, b"SELF", false
    ));
    assert!(!crate::roles::registry_can_handle_person(
        city, b"SELF", true
    ));
    assert!(!crate::roles::registry_can_handle_person(frg, city, true));
    assert!(!crate::roles::registry_can_handle_person(city, frg, true));
    assert!(crate::roles::registry_can_handle_person(city, city, false));
    assert!(crate::roles::registry_can_handle_person(frg, frg, false));
}

#[test]
fn role_literal_is_stable() {
    assert_eq!(ROLE_CONSTITUTION_GUARD, "护宪大法官".as_bytes());
}

#[test]
fn fixed_role_seat_lookup_covers_judicial_and_federal_registry_roles() {
    assert_eq!(fixed_role_seats(NJD, ROLE_CODE_CONSTITUTION_GUARD), Some(7));
    assert_eq!(
        fixed_role_seats(FRG, crate::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER),
        None
    );
    assert_eq!(fixed_role_seats(NJD, b"UNKNOWN"), None);
}

mod genesis_fixed_roles {
    use alloc::{vec, vec::Vec};
    use genesis::cid::code::{FRG, NJD, NRC, PRB, PRC};
    use crate::institution::fixed_institutions;
    use crate::roles::{
        self, SeatRange, ROLE_CODE_COMMITTEE_MEMBER, ROLE_CODE_DIRECTOR, ROLE_CODE_LEGAL_REPRESENTATIVE,
        NJD_JUDICIAL_SEATS, NRC_COMMITTEE_SEATS, PRB_DIRECTOR_SEATS, PRC_COMMITTEE_SEATS,
    };

    #[test]
    fn fixed_positions_match_explicit_seat_counts() {
        let institutions = fixed_institutions();
        let roles_for = |code| {
            let cid = institutions
                .iter()
                .find(|item| item.code == code)
                .unwrap()
                .cid_number;
            roles::institution_roles(code, cid.as_bytes())
                .filter(|row| roles::is_genesis_governance_role(code, row.role_code.as_bytes()))
                .collect::<Vec<_>>()
        };
        for (institution, role, minimum, seats) in [
            (NRC, ROLE_CODE_COMMITTEE_MEMBER, 15, NRC_COMMITTEE_SEATS),
            (PRC, ROLE_CODE_COMMITTEE_MEMBER, 7, PRC_COMMITTEE_SEATS),
            (PRB, ROLE_CODE_DIRECTOR, 7, PRB_DIRECTOR_SEATS),
        ] {
            let rows = roles_for(institution);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].role_code.as_bytes(), role);
            assert_eq!(
                rows[0].seats,
                SeatRange {
                    min: minimum,
                    max: Some(seats),
                    allow_vacancy: false,
                }
            );
        }
        let mut judicial = roles_for(NJD);
        judicial.sort_by_key(|row| row.seats.max);
        assert_eq!(
            judicial
                .iter()
                .map(|row| row.seats.max.unwrap())
                .collect::<Vec<_>>(),
            vec![1, 2, 5, 7]
        );
        assert_eq!(
            judicial
                .iter()
                .map(|row| row.seats.max.unwrap())
                .sum::<u32>(),
            NJD_JUDICIAL_SEATS
        );
        assert!(judicial
            .iter()
            .all(|row| row.role_code.as_bytes() != ROLE_CODE_LEGAL_REPRESENTATIVE));
    }

    #[test]
    fn federal_registry_defines_one_vacant_commissioner_role() {
        let cid = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        let rows: Vec<_> = roles::institution_roles(FRG, cid.as_bytes())
            .filter(|row| roles::is_genesis_governance_role(FRG, row.role_code.as_bytes()))
            .collect();
        assert_eq!(rows, vec![&roles::FEDERAL_REGISTRY_COMMISSIONER]);
        assert!(roles::valid_assignment_count(rows[0].seats, 0));
        assert!(rows[0].seats.max.is_none());
    }
}
