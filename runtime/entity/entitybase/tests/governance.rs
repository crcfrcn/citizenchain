//! 治理动作和固定权限。 / Governance actions and fixed permissions.

use crate::roles::ROLE_CODE_LEGAL_REPRESENTATIVE;
use crate::roles::{
    ROLE_CODE_CHIEF_JUSTICE, ROLE_CODE_COMMITTEE_MEMBER, ROLE_CODE_DIRECTOR, ROLE_CODE_JUSTICE,
};
use crate::roles::{ROLE_CODE_GENESIS_PRODUCT_MANAGER, ROLE_CODE_GENESIS_PROGRAMMER};
use crate::RolePermissionOperation;
use genesis::cid::code::{FSC, NJD, PRB};

use crate::business_action::*;
use genesis::cid::country::{
    country_cb::COUNTRY_CB, country_ch::COUNTRY_CH, country_sf::COUNTRY_SF,
};

fn has(
    permissions: &[FixedRolePermissionSpec],
    module_tag: &[u8],
    action_code: u32,
    operation: RolePermissionOperation,
) -> bool {
    permissions.iter().any(|permission| {
        permission.module_tag == module_tag
            && permission.action_code == action_code
            && permission.operation == operation
    })
}

#[test]
fn runtime_upgrade_is_shared_by_nrc_and_prc_committees() {
    for entry in COUNTRY_CB {
        let permissions = fixed_role_permission_specs(
            genesis::cid::code::institution_code_from_cid_number(entry.cid_number)
                .expect("COUNTRY_CB CID encodes institution code"),
            entry.cid_number.as_bytes(),
            ROLE_CODE_COMMITTEE_MEMBER,
        );
        assert!(has(
            &permissions,
            MODULE_RUNTIME_UPGRADE,
            ACTION_RUNTIME_UPGRADE,
            RolePermissionOperation::Propose,
        ));
        assert!(has(
            &permissions,
            MODULE_RUNTIME_UPGRADE,
            ACTION_RUNTIME_UPGRADE,
            RolePermissionOperation::Vote,
        ));
    }
}

#[test]
fn committee_members_have_no_grandpa_key_governance_permissions() {
    for entry in COUNTRY_CB {
        let permissions = fixed_role_permission_specs(
            genesis::cid::code::institution_code_from_cid_number(entry.cid_number).unwrap(),
            entry.cid_number.as_bytes(), ROLE_CODE_COMMITTEE_MEMBER,
        );
        assert!(!permissions.iter().any(|permission| permission.module_tag == b"gra-key"));
    }
}

#[test]
fn fsc_legacy_roles_have_no_transfer_voting_permissions() {
    use genesis::cid::code::institution_code_from_cid_number;
    use genesis::cid::country::country_zf::COUNTRY_ZF;

    let fsc_cid = COUNTRY_ZF
        .iter()
        .find(|n| institution_code_from_cid_number(n.cid_number) == Some(FSC))
        .expect("COUNTRY_ZF must include FSC")
        .cid_number;

    // 法代和局长均不能发起或表决资金转账。 / Neither office can propose or vote on fund transfers.
    for role_code in [
        ROLE_CODE_LEGAL_REPRESENTATIVE,
        crate::roles::ROLE_CODE_BUREAU_DIRECTOR,
    ] {
        let perms = fixed_role_permission_specs(FSC, fsc_cid.as_bytes(), role_code);
        assert!(!has(
            &perms,
            MODULE_MULTISIG,
            ACTION_MULTISIG_TRANSFER,
            RolePermissionOperation::Propose,
        ));
        assert!(!has(
            &perms,
            MODULE_MULTISIG,
            ACTION_MULTISIG_TRANSFER,
            RolePermissionOperation::Vote,
        ));
    }
    assert!(fixed_role_permission_specs(FSC, fsc_cid.as_bytes(), ROLE_CODE_DIRECTOR).is_empty());

    // 不外溢:其它机构(国家储委会)的法定代表人不得拿到多签转账权限。 / Prevent privilege leakage: the legal representative of another institution, such as the National Reserve Committee, must not obtain multisig transfer permissions.
    let nrc = &COUNTRY_CB[0];
    let nrc_lr = fixed_role_permission_specs(
        institution_code_from_cid_number(nrc.cid_number).expect("NRC code"),
        nrc.cid_number.as_bytes(),
        ROLE_CODE_LEGAL_REPRESENTATIVE,
    );
    assert!(!has(
        &nrc_lr,
        MODULE_MULTISIG,
        ACTION_MULTISIG_TRANSFER,
        RolePermissionOperation::Propose,
    ));
    assert!(!has(
        &nrc_lr,
        MODULE_MULTISIG,
        ACTION_MULTISIG_TRANSFER,
        RolePermissionOperation::Vote,
    ));
}

#[test]
fn protocol_upgrade_and_resolution_issuance_give_prb_vote_only() {
    let entry = &COUNTRY_CH[0];
    let permissions =
        fixed_role_permission_specs(PRB, entry.cid_number.as_bytes(), ROLE_CODE_DIRECTOR);
    for (module_tag, action_code) in [
        (MODULE_RUNTIME_UPGRADE, ACTION_RUNTIME_UPGRADE),
        (MODULE_RESOLUTION_ISSUANCE, ACTION_RESOLUTION_ISSUANCE),
    ] {
        assert!(has(
            &permissions,
            module_tag,
            action_code,
            RolePermissionOperation::Vote,
        ));
        assert!(!has(
            &permissions,
            module_tag,
            action_code,
            RolePermissionOperation::Propose,
        ));
    }
}

#[test]
fn judicial_and_technology_roles_are_least_privilege() {
    let njd = &COUNTRY_SF[0];
    let chief =
        fixed_role_permission_specs(NJD, njd.cid_number.as_bytes(), ROLE_CODE_CHIEF_JUSTICE);
    let justice = fixed_role_permission_specs(NJD, njd.cid_number.as_bytes(), ROLE_CODE_JUSTICE);
    assert!(has(
        &chief,
        MODULE_PUBLIC_MANAGE,
        ACTION_INSTITUTION_GOVERNANCE,
        RolePermissionOperation::Propose,
    ));
    assert!(!has(
        &justice,
        MODULE_PUBLIC_MANAGE,
        ACTION_INSTITUTION_GOVERNANCE,
        RolePermissionOperation::Propose,
    ));

    let foundation = genesis::genesis::CITIZENCHAIN_FOUNDATION;
    let product = fixed_role_permission_specs(
        *b"SFGY",
        foundation.cid_number.as_bytes(),
        ROLE_CODE_GENESIS_PRODUCT_MANAGER,
    );
    let programmer = fixed_role_permission_specs(
        *b"SFGY",
        foundation.cid_number.as_bytes(),
        ROLE_CODE_GENESIS_PROGRAMMER,
    );
    for permissions in [&product, &programmer] {
        assert!(has(
            permissions,
            MODULE_PRIVATE_MANAGE,
            ACTION_INSTITUTION_GOVERNANCE,
            RolePermissionOperation::Propose,
        ));
        assert!(has(
            permissions,
            MODULE_PRIVATE_MANAGE,
            ACTION_INSTITUTION_GOVERNANCE,
            RolePermissionOperation::Vote,
        ));
        for operation in [
            RolePermissionOperation::Propose,
            RolePermissionOperation::Vote,
        ] {
            assert!(!has(permissions, b"sqr-sub", 5, operation));
        }
    }
}

#[test]
fn legislation_lr_and_institution_capabilities_are_separate() {
    let lr = fixed_role_permission_specs(
        *b"NRP\0",
        b"LN001-NRP0G-000000001-2026",
        ROLE_CODE_LEGAL_REPRESENTATIVE,
    );
    for action_code in [ACTION_ENACT_LAW, ACTION_AMEND_LAW, ACTION_REPEAL_LAW] {
        assert!(has(
            &lr,
            MODULE_LEGISLATION_YUAN,
            action_code,
            RolePermissionOperation::Vote,
        ));
        assert!(!has(
            &lr,
            MODULE_LEGISLATION_YUAN,
            action_code,
            RolePermissionOperation::Propose,
        ));
        assert!(legislation_institution_capability_allows(
            *b"CLEG",
            MODULE_LEGISLATION_YUAN,
            action_code,
            RolePermissionOperation::Propose,
        ));
    }

    assert!(!legislation_institution_capability_allows(
        *b"PRS\0",
        MODULE_LEGISLATION_YUAN,
        ACTION_ENACT_LAW,
        RolePermissionOperation::Propose,
    ));
    assert!(legislation_institution_capability_allows(
        *b"PRS\0",
        MODULE_LEGISLATION_YUAN,
        ACTION_ENACT_LAW,
        RolePermissionOperation::Vote,
    ));
    assert!(legislation_institution_capability_allows(
        NJD,
        MODULE_LEGISLATION_YUAN,
        ACTION_AMEND_LAW,
        RolePermissionOperation::Vote,
    ));
    assert!(!legislation_institution_capability_allows(
        NJD,
        MODULE_LEGISLATION_YUAN,
        ACTION_ENACT_LAW,
        RolePermissionOperation::Vote,
    ));
}

// 使用已存在的真实市注册局 CID；只增加测试输入，不新增固定岗位或创世权限。 / Use the existing real city registry CID; only add test input, do not add fixed positions or creation permissions.
const CREG_CID: &[u8] = b"NX013-CREGN-937676656-2026";

#[test]
fn creg_capability_opens_only_listed_direct_registration_actions() {
    for (module, actions) in [
        (
            MODULE_CITIZEN_IDENTITY,
            &[
                ACTION_REGISTER_VOTING_IDENTITY,
                ACTION_UPGRADE_CANDIDATE_IDENTITY,
                ACTION_UPDATE_VOTING_IDENTITY,
                ACTION_UPDATE_CANDIDATE_IDENTITY,
                ACTION_REVOKE_IDENTITY,
                ACTION_OCCUPY_CID,
                ACTION_REGISTRAR_REBIND_CID,
                ACTION_REVOKE_CID,
            ][..],
        ),
        (
            MODULE_INSTITUTION_REGISTRATION,
            &[ACTION_REGISTER_INSTITUTION][..],
        ),
    ] {
        for action in actions {
            assert!(registry_institution_capability_allows(
                *b"CREG",
                CREG_CID,
                module,
                *action,
                RolePermissionOperation::Propose
            ));
            assert!(!registry_institution_capability_allows(
                *b"CREG",
                CREG_CID,
                module,
                *action,
                RolePermissionOperation::Vote
            ));
        }
    }
    for (module, action) in [
        (b"addr-reg".as_slice(), 0),
        (MODULE_CITIZEN_IDENTITY, 5),
        (MODULE_CITIZEN_IDENTITY, 9),
        (b"addr-reg".as_slice(), 5),
        (MODULE_INSTITUTION_REGISTRATION, 1),
        (MODULE_MULTISIG, ACTION_MULTISIG_TRANSFER),
        (MODULE_RUNTIME_UPGRADE, ACTION_RUNTIME_UPGRADE),
        (b"unknown".as_slice(), 0),
    ] {
        assert!(!registry_institution_capability_allows(
            *b"CREG",
            CREG_CID,
            module,
            action,
            RolePermissionOperation::Propose
        ));
    }
}

#[test]
fn registry_capability_requires_exact_city_registry_identity_and_grants_no_fixed_role() {
    for cid in [
        b"invalid".as_slice(),
        COUNTRY_CB[0].cid_number.as_bytes(),
        b"CN000-CREG0-000000001-2026",
    ] {
        assert!(!registry_institution_capability_allows(
            *b"CREG",
            cid,
            MODULE_CITIZEN_IDENTITY,
            ACTION_OCCUPY_CID,
            RolePermissionOperation::Propose
        ));
    }
    for code in [genesis::cid::code::FRG, FSC, *b"SFGY", *b"CLEG"] {
        assert!(!registry_institution_capability_allows(
            code,
            CREG_CID,
            MODULE_CITIZEN_IDENTITY,
            ACTION_OCCUPY_CID,
            RolePermissionOperation::Propose
        ));
    }
    // 新目录只开放配置资格；原固定岗位权限和对应 SCALE 契约不发生变化。 / The new catalog is only open to configuration qualifications; the original fixed post authority and the corresponding SCALE contract do not change.
    for role in [
        ROLE_CODE_LEGAL_REPRESENTATIVE,
        b"R_00000000000000000000000000000000".as_slice(),
    ] {
        assert!(fixed_role_permission_specs(*b"CREG", CREG_CID, role).is_empty());
    }
    assert!(!fixed_institution_capability_allows(
        *b"CREG",
        CREG_CID,
        MODULE_CITIZEN_IDENTITY,
        ACTION_OCCUPY_CID,
        RolePermissionOperation::Propose
    ));
}

#[test]
fn ordinary_policy_boundary_preserves_fixed_identities_and_rejects_non_institutions() {
    use crate::business_action::is_ordinary_institution;
    for code in ["CGOV", "SFLP"] {
        let cid = genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "ordinary-policy-boundary",
                p1: "0",
                province_code: "GD",
                province_name: "广东省",
                city_code: "001",
                city_name: "荔湾市",
                year: 2026,
                institution: code,
            },
        )
        .unwrap();
        let parts = genesis::cid::number::parse_cid_number_parts_bytes(cid.as_bytes()).unwrap();
        assert!(is_ordinary_institution(parts.institution, cid.as_bytes()));
        assert!(!is_ordinary_institution(*b"FRG\0", cid.as_bytes()));
    }
    for institution in crate::institution::fixed_institutions() {
        assert!(!is_ordinary_institution(
            institution.code,
            institution.cid_number.as_bytes()
        ));
    }
    for institution in crate::institution::singleton_institutions() {
        assert!(!is_ordinary_institution(
            institution.code,
            institution.cid_number.as_bytes()
        ));
    }
    let foundation = genesis::genesis::CITIZENCHAIN_FOUNDATION;
    let code =
        genesis::cid::number::parse_cid_number_parts_bytes(foundation.cid_number.as_bytes())
            .unwrap()
            .institution;
    assert!(!is_ordinary_institution(
        code,
        foundation.cid_number.as_bytes()
    ));
    assert!(!is_ordinary_institution(*b"SFLP", b"invalid"));
}
