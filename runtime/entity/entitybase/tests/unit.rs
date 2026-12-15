//! 实体共用编码、动作权限和岗位规则测试。 / Entity shared coding, action permissions and job rule test.

mod actions {
    use crate::RolePermissionOperation;
    use primitives::cid::country::citizenchain::{
        ROLE_CODE_GENESIS_PRODUCT_MANAGER, ROLE_CODE_GENESIS_PROGRAMMER,
    };
    use primitives::cid::code::{FSC, NJD, PRB};
    use primitives::governance_skeleton::{
        ROLE_CODE_CHIEF_JUSTICE, ROLE_CODE_COMMITTEE_MEMBER, ROLE_CODE_DIRECTOR, ROLE_CODE_JUSTICE,
    };
    use primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE;

    use crate::business_action::*;
    use primitives::cid::country::{country_cb::COUNTRY_CB, country_ch::COUNTRY_CH, country_sf::COUNTRY_SF};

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
                primitives::cid::code::institution_code_from_cid_number(entry.cid_number)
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
    fn grandpa_rotation_is_direct_but_emergency_recovery_is_internal_vote() {
        for entry in COUNTRY_CB {
            let permissions = fixed_role_permission_specs(
                primitives::cid::code::institution_code_from_cid_number(entry.cid_number)
                    .expect("COUNTRY_CB CID encodes institution code"),
                entry.cid_number.as_bytes(),
                ROLE_CODE_COMMITTEE_MEMBER,
            );
            assert!(has(
                &permissions,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_EMERGENCY_RECOVERY,
                RolePermissionOperation::Propose,
            ));
            assert!(has(
                &permissions,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_EMERGENCY_RECOVERY,
                RolePermissionOperation::Vote,
            ));
            assert!(has(
                &permissions,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_ROTATION,
                RolePermissionOperation::Propose,
            ));
            assert!(!has(
                &permissions,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_ROTATION,
                RolePermissionOperation::Vote,
            ));
        }
    }

    #[test]
    fn fsc_legacy_roles_have_no_transfer_voting_permissions() {
        use primitives::cid::country::country_zf::COUNTRY_ZF;
        use primitives::cid::code::institution_code_from_cid_number;

        let fsc_cid = COUNTRY_ZF
            .iter()
            .find(|n| institution_code_from_cid_number(n.cid_number) == Some(FSC))
            .expect("COUNTRY_ZF must include FSC")
            .cid_number;

        // FSC 的法定代表人与局长两岗都拿到多签转账 Propose+Vote。 / Both the legal representative and the director of FSC got a multi-sign transfer Propose+Vote.
        for role_code in [ROLE_CODE_LEGAL_REPRESENTATIVE, primitives::roles::ROLE_CODE_BUREAU_DIRECTOR] {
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
        let justice =
            fixed_role_permission_specs(NJD, njd.cid_number.as_bytes(), ROLE_CODE_JUSTICE);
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

        let foundation = primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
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
            for operation in [RolePermissionOperation::Propose, RolePermissionOperation::Vote] {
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
                MODULE_ADDRESS_REGISTRY,
                &[
                    ACTION_SET_ADDRESS_NAME,
                    ACTION_REMOVE_ADDRESS_NAME,
                    ACTION_SET_ADDRESS,
                    ACTION_REMOVE_ADDRESS,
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
            (MODULE_ADDRESS_REGISTRY, ACTION_SET_ADDRESS_CATALOG),
            (MODULE_CITIZEN_IDENTITY, 5),
            (MODULE_CITIZEN_IDENTITY, 9),
            (MODULE_ADDRESS_REGISTRY, 5),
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
        for code in [primitives::cid::code::FRG, FSC, *b"SFGY", *b"CLEG"] {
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
}
mod roles {
    use codec::Encode;

    use crate::institution_role::*;

    /// Node Guard 按枚举声明序解码岗位和任职状态；任一重排都必须先修改节点协议。 / Node Guard decodes the position and service status according to the order of enumeration declaration; any reordering must first modify the node protocol.
    #[test]
    fn status_discriminants_match_governance_skeleton() {
        assert_eq!(
            InstitutionRoleStatus::Active as u8,
            primitives::governance_skeleton::ROLE_STATUS_ACTIVE
        );
        assert_eq!(
            InstitutionAssignmentStatus::Active as u8,
            primitives::governance_skeleton::ASSIGNMENT_STATUS_ACTIVE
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
        let personal =
            AuthorizationSubject::<Vec<u8>, Vec<u8>, [u8; 32]>::PersonalMultisig([9u8; 32]);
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
}

mod registration {
    use crate::{InstitutionGovernanceAction, InstitutionLegalRepresentativeChange,
        InstitutionRoleRegistration};
    use codec::{DecodeAll, Encode};

    #[test]
    fn registration_payload_contains_only_appointments() {
        let registration = InstitutionRoleRegistration {
            assignment_changes: vec![crate::InstitutionRoleAssignmentChange {
                role_code: b"R_EXISTING".to_vec(),
                assignments: vec![],
            }],
        };
        let bytes = registration.encode();
        assert_eq!(InstitutionRoleRegistration::decode_all(&mut bytes.as_slice()).unwrap(), registration);
        assert_eq!(registration.registration_work(), (1, 1, 0, 0));
        let governance = InstitutionGovernanceAction {
            role_mutations: vec![],
            assignment_changes: registration.assignment_changes,
            legal_representative_change: Some(InstitutionLegalRepresentativeChange::Clear),
        };
        assert!(InstitutionRoleRegistration::decode_all(&mut governance.encode().as_slice()).is_err());
    }


}
#[test]
fn ordinary_policy_boundary_preserves_fixed_identities_and_rejects_non_institutions() {
    use crate::business_action::is_ordinary_institution;
    for code in ["CGOV", "SFLP"] {
        let cid = primitives::cid::generator::generate_cid_number(
            primitives::cid::generator::GenerateCidNumberInput {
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
        let parts = primitives::cid::number::parse_cid_number_parts_bytes(cid.as_bytes()).unwrap();
        assert!(is_ordinary_institution(parts.institution, cid.as_bytes()));
        assert!(!is_ordinary_institution(*b"FRG\0", cid.as_bytes()));
    }
    for institution in primitives::governance_skeleton::fixed_institutions() {
        assert!(!is_ordinary_institution(
            institution.code,
            institution.cid_number.as_bytes()
        ));
    }
    for institution in primitives::institution_constraints::singleton_institutions() {
        assert!(!is_ordinary_institution(
            institution.code,
            institution.cid_number.as_bytes()
        ));
    }
    let foundation = primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
    let code =
        primitives::cid::number::parse_cid_number_parts_bytes(foundation.cid_number.as_bytes())
            .unwrap()
            .institution;
    assert!(!is_ordinary_institution(
        code,
        foundation.cid_number.as_bytes()
    ));
    assert!(!is_ordinary_institution(*b"SFLP", b"invalid"));
}

#[test]
fn configuration_counts_roles_independently_and_wallets_for_one_role_once() {
    use crate::institution_governance::{
        configuration_approved, configuration_message, ConfigurationRequest, ConfigurationSigner,
        InstitutionConfiguration, RoleApproval,
    };
    use primitives::institution_constraints::{
        ROLE_CODE_LEGAL_REPRESENTATIVE as LEGAL, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN,
    };

    let cid = b"institution";
    let genesis = [7u8; 32];
    let signer = |role: &[u8], person| ConfigurationSigner {
        role: role.to_vec(),
        person: vec![person],
    };
    let signers = [signer(LEGAL, 1), signer(ADMIN, 1), signer(ADMIN, 2), signer(ADMIN, 3), signer(ADMIN, 4)];
    let request = ConfigurationRequest {
        change: InstitutionConfiguration {
            role_mutations: vec![],
            assignment_changes: vec![],
            policy: None,
        },
        expected: [8; 32],
        expires_at: 100,
    };
    fn person_of(wallet: &u8) -> Option<Vec<u8>> {
        match wallet {
            10 => Some(vec![1]),
            20 | 21 => Some(vec![2]),
            30 => Some(vec![3]),
            _ => None,
        }
    }
    let approve = |role: &[u8], wallet| RoleApproval {
        role: role.to_vec(),
        signer: wallet,
        signature: configuration_message(
            &genesis,
            cid,
            &request,
            &signer(role, person_of(&wallet).unwrap()[0]),
        ).to_vec(),
    };
    let check = |approvals: &[RoleApproval<u8>], person_of: fn(&u8) -> Option<Vec<u8>>| {
        configuration_approved(
            &genesis, cid, &request, &signers, approvals, &10, LEGAL, person_of,
            |_, digest, signature| digest == signature,
        )
    };
    assert!(check(&[approve(LEGAL, 10), approve(ADMIN, 10), approve(ADMIN, 20)], person_of));
    assert!(!check(&[approve(LEGAL, 10), approve(ADMIN, 20), approve(ADMIN, 21)], person_of));
    assert!(!check(&[approve(LEGAL, 10), approve(ADMIN, 10), approve(ADMIN, 20)], |wallet| {
        if *wallet == 20 { None } else { person_of(wallet) }
    }));
}


#[test]
fn configuration_quorum_accepts_representative_majority_or_all_administrators() {
    use crate::institution_governance::{configuration_quorum, configuration_threshold, ConfigurationSigner};
    use primitives::institution_constraints::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
    let make = |role: &[u8], person| ConfigurationSigner { role: role.to_vec(), person: vec![person] };
    let legal = make(LR, 9);
    let mut roster = vec![legal.clone()];
    roster.extend((1..=3).map(|person| make(ADMIN, person)));
    assert_eq!(configuration_threshold(&roster), None);
    roster.push(make(ADMIN, 4));
    assert!(configuration_quorum(&roster, &[legal.clone(), make(ADMIN, 1), make(ADMIN, 2)].into_iter().collect()));
    assert!(!configuration_quorum(&roster, &(1..=3).map(|person| make(ADMIN, person)).collect()));
    assert!(configuration_quorum(&roster, &(1..=4).map(|person| make(ADMIN, person)).collect()));
    roster.push(make(ADMIN, 5));
    assert!(!configuration_quorum(&roster, &[legal.clone(), make(ADMIN, 1), make(ADMIN, 2)].into_iter().collect()));
    assert!(configuration_quorum(&roster, &[legal, make(ADMIN, 1), make(ADMIN, 2), make(ADMIN, 3)].into_iter().collect()));
    roster.remove(0);
    assert!(!configuration_quorum(&roster, &(1..=4).map(|person| make(ADMIN, person)).collect()));
    assert!(configuration_quorum(&roster, &(1..=5).map(|person| make(ADMIN, person)).collect()));
}
