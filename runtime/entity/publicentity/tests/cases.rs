//! 验证公权机构治理、固定岗位和管理员登记的完整链状态。 / Verify the complete chain status of public authority governance, fixed positions and administrator registration.

use super::*;
use frame_support::traits::GetCallName;
use frame_support::{assert_noop, assert_ok};

use crate::{AccountKind, Error, RESERVED_NAME_PAY, RESERVED_NAME_MAIN};

const ACCOUNT_AMOUNT: Balance = 1_000;
const REGISTRY_FUNDING_BALANCE: Balance = 100_000;
const CUSTOM_ACCOUNT_NAME: &[u8] = "专项账户".as_bytes();

#[test]
fn direct_institution_creation_call_is_permanently_absent() {
    let calls = <pallet::Call<Test> as GetCallName>::get_call_names();
    assert!(!calls.contains(&"propose_create_public_institution"));
}

fn governance_assignment(
    account_id: AccountId32,
    term_start: u32,
    term_end: u32,
) -> entitybase::InstitutionAssignmentTarget {
    entitybase::InstitutionAssignmentTarget {
        person_cid: fixture_person(&account_id, "CTZN").to_vec(),
        term_start,
        term_end,
        assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
        assignment_source_ref: b"proposal-result".to_vec(),
        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
    }
}

fn governance_permission(
    operation: entitybase::RolePermissionOperation,
) -> entitybase::RolePermissionSpec {
    entitybase::RolePermissionSpec {
        business_action_id: entitybase::BusinessActionId {
            module_tag: b"pub-mgmt".to_vec(),
            action_code: 3,
        },
        operation,
    }
}

fn fund_registry_account() {
    assert_ok!(Balances::force_set_balance(
        RuntimeOrigin::root(),
        registry_funding_account(),
        REGISTRY_FUNDING_BALANCE,
    ));
}

fn create_cgov(tag: &str) -> pallet::CidNumberOf<Test> {
    let cid = generated_cid(tag, "CGOV");
    assert_ok!(super::accounts::register(&cid));
    // 后续任免和治理场景需要空缺的法代席位。 / Appointment and governance scenarios start with a vacant seat.
    assert_ok!(PublicEntity::appoint_representative(
        &cid, entitybase::InstitutionLegalRepresentativeChange::Clear, [1;32],
    ));
    grant_governance_role(&cid);
    pallet::InstitutionGovernanceThresholds::<Test>::insert(&cid, 2);
    cid
}

fn create_cgov_with_custom(tag: &str) -> pallet::CidNumberOf<Test> {
    fund_registry_account();
    let cid = create_cgov(tag);
    grant_close_role(&cid);
    // 为关闭账户测试预置自定义账户。 / Seed a custom account for the account closure tests.
    insert_custom_account(&cid, CUSTOM_ACCOUNT_NAME);
    assert_ok!(Balances::force_set_balance(
        RuntimeOrigin::root(),
        account_of(&cid, CUSTOM_ACCOUNT_NAME),
        ACCOUNT_AMOUNT,
    ));
    assert_ok!(Balances::force_set_balance(
        RuntimeOrigin::root(),
        account_of(&cid, RESERVED_NAME_MAIN),
        ACCOUNT_AMOUNT,
    ));
    assert_ok!(Balances::force_set_balance(
        RuntimeOrigin::root(),
        account_of(&cid, RESERVED_NAME_PAY),
        ACCOUNT_AMOUNT,
    ));
    cid
}

#[test]
fn dynamic_role_lifecycle_persists_permissions_and_never_reuses_code() {
    new_test_ext().execute_with(|| {
        use entitybase::{
            InstitutionRoleAuthorizationQuery, InstitutionRoleMutation, InstitutionRoleQuery,
            RolePermissionOperation, RoleSubject,
        };

        let cid = create_cgov("dynamic-role-lifecycle");
        let initial_nonce = pallet::InstitutionRoleNonce::<Test>::get(&cid);
        let first_code = entitybase::generate_dynamic_role_code(
            crate::MODULE_TAG,
            cid.as_slice(),
            initial_nonce,
            42,
        );
        let action = entitybase::BusinessActionId {
            module_tag: b"pub-mgmt".to_vec(),
            action_code: 3,
        };
        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("CGOV"),
                cid_number: cid.to_vec(),
                proposal_id: 42,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "财务负责人".as_bytes().to_vec(),
                    term_required: false, seats: 3,
                    permissions: vec![
                        governance_permission(RolePermissionOperation::Propose),
                        governance_permission(RolePermissionOperation::Vote),
                    ],
                    assignments: vec![governance_assignment(admin(0), 0, 0)],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-42".to_vec(),
            }
        ));

        let bounded_code: crate::roles::RoleCodeOf =
            first_code.clone().try_into().expect("code fits");
        assert_eq!(
            pallet::InstitutionRoleNonce::<Test>::get(&cid),
            initial_nonce + 1
        );
        assert!(pallet::UsedRoleCodes::<Test>::get(&cid, &bounded_code));
        assert!(pallet::InstitutionRoles::<Test>::contains_key(
            &cid,
            &bounded_code
        ));
        assert_eq!(
            pallet::InstitutionRolePermissions::<Test>::get(&cid, &bounded_code).len(),
            2
        );
        let subject = RoleSubject {
            cid_number: cid.to_vec(),
            role_code: first_code.clone(),
        };
        assert!(<PublicEntity as InstitutionRoleAuthorizationQuery<
            AccountId32,
        >>::is_authorized(
            &admin(0),
            &subject,
            &action,
            RolePermissionOperation::Propose,
        ));
        assert!(!<PublicEntity as InstitutionRoleAuthorizationQuery<
            AccountId32,
        >>::is_authorized(
            &admin(9),
            &subject,
            &action,
            RolePermissionOperation::Propose,
        ));

        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("CGOV"),
                cid_number: cid.to_vec(),
                proposal_id: 43,
                role_mutations: vec![InstitutionRoleMutation::Rename {
                    role_code: first_code.clone(),
                    role_name: "资金负责人".as_bytes().to_vec(),
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-43".to_vec(),
            }
        ));
        assert_eq!(
            pallet::InstitutionRoles::<Test>::get(&cid, &bounded_code)
                .expect("role exists")
                .role_name
                .as_slice(),
            "资金负责人".as_bytes()
        );

        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("CGOV"),
                cid_number: cid.to_vec(),
                proposal_id: 44,
                role_mutations: vec![InstitutionRoleMutation::Delete {
                    role_code: first_code.clone(),
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-44".to_vec(),
            }
        ));
        assert!(!pallet::InstitutionRoles::<Test>::contains_key(
            &cid,
            &bounded_code
        ));
        assert!(pallet::InstitutionRolePermissions::<Test>::get(&cid, &bounded_code).is_empty());
        assert!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &bounded_code).is_empty());
        assert!(pallet::UsedRoleCodes::<Test>::get(&cid, &bounded_code));

        let second_nonce = pallet::InstitutionRoleNonce::<Test>::get(&cid);
        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("CGOV"),
                cid_number: cid.to_vec(),
                proposal_id: 42,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "新岗位".as_bytes().to_vec(),
                    term_required: false, seats: 3,
                    permissions: vec![governance_permission(RolePermissionOperation::Propose)],
                    assignments: vec![],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-42-second".to_vec(),
            }
        ));
        let second_code = entitybase::generate_dynamic_role_code(
            crate::MODULE_TAG,
            cid.as_slice(),
            second_nonce,
            42,
        );
        assert_ne!(first_code, second_code);
        assert!(pallet::UsedRoleCodes::<Test>::get(
            &cid,
            crate::roles::RoleCodeOf::try_from(second_code).expect("code fits")
        ));
        assert!(
            !<PublicEntity as InstitutionRoleQuery<AccountId32>>::is_active_assignment(
                cid.as_slice(),
                &admin(0),
                first_code.as_slice(),
            )
        );
    });
}


#[test]
fn dynamic_role_name_cannot_duplicate_fixed_legal_representative_role() {
    new_test_ext().execute_with(|| {
        use entitybase::{InstitutionRoleMutation, RolePermissionOperation};

        let cid = create_cgov("duplicate-lr-name");
        assert_noop!(
            PublicEntity::apply_institution_governance_result(
                entitybase::InstitutionGovernanceResult {
                    institution_code: code_bytes("CGOV"),
                    cid_number: cid.to_vec(),
                    proposal_id: 78,
                    role_mutations: vec![InstitutionRoleMutation::Create {
                        role_name:
                            entitybase::roles::ROLE_NAME_LEGAL_REPRESENTATIVE
                                .to_vec(),
                        term_required: false, seats: 3,
                        permissions: vec![governance_permission(RolePermissionOperation::Propose,)],
                        assignments: vec![],
                    }],
                    assignment_changes: vec![],
                    legal_representative_change: None,
                    result_source_ref: b"proposal-78".to_vec(),
                }
            ),
            Error::<Test>::DuplicateRoleName
        );
    });
}

#[test]
fn assignment_authorization_respects_inclusive_term_window() {
    new_test_ext().execute_with(|| {
        use entitybase::{InstitutionRoleMutation, InstitutionRoleQuery, RolePermissionOperation};

        let cid = create_cgov("dynamic-role-term");
        let role_code = entitybase::generate_dynamic_role_code(
            crate::MODULE_TAG,
            cid.as_slice(),
            pallet::InstitutionRoleNonce::<Test>::get(&cid),
            77,
        );
        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("CGOV"),
                cid_number: cid.to_vec(),
                proposal_id: 77,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "任期岗位".as_bytes().to_vec(),
                    term_required: true, seats: 3,
                    permissions: vec![governance_permission(RolePermissionOperation::Vote)],
                    assignments: vec![
                        governance_assignment(admin(0), 20_635, 20_635),
                        governance_assignment(admin(1), 20_600, 20_634),
                    ],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-77".to_vec(),
            }
        ));

        assert!(
            <PublicEntity as InstitutionRoleQuery<AccountId32>>::is_active_assignment(
                cid.as_slice(),
                &admin(0),
                role_code.as_slice(),
            )
        );
        assert!(
            !<PublicEntity as InstitutionRoleQuery<AccountId32>>::is_active_assignment(
                cid.as_slice(),
                &admin(1),
                role_code.as_slice(),
            )
        );
    });
}

fn account_of(cid: &pallet::CidNumberOf<Test>, name: &[u8]) -> AccountId32 {
    pallet::InstitutionAccounts::<Test>::get(cid, account_name(name))
        .expect("institution account_id must exist")
        .account_id
}

#[test]
fn update_info_and_add_account_keep_cid_as_only_entity_key() {
    new_test_ext().execute_with(|| {
        let cid = create_cgov_with_custom("maintain-cid");
        pallet::InstitutionRegistrarByCid::<Test>::insert(&cid, registry_cid());
        // 改名仍由注册局直写。 / The name change is still written directly by the registration bureau.
        assert_ok!(PublicEntity::update_institution(
            RuntimeOrigin::signed(creator_account_id()),
            cid.clone(),
            full_name("更新后的机构全称".as_bytes()),
            short_name("更新简称".as_bytes()),
            full_name("更新后的机构全称".as_bytes()),
            full_name("更新简称".as_bytes()),
            full_name("Updated Institution".as_bytes()),
            full_name("Updated Inst.".as_bytes()),
            registry_cid().into_inner(),
            b"REGISTRY-ROLE".to_vec(),
        ));
        let updated = pallet::Institutions::<Test>::get(&cid).expect("institution remains");
        let before_names = Institutions::<Test>::get(&cid).unwrap();
        for field in 0..6 {
            for invalid in [vec![], b" name ".to_vec(), b"bad\nname".to_vec(), vec![0xff]] {
                let mut names: Vec<AccountNameOf<Test>> = (0..6)
                    .map(|_| b"Valid name".to_vec().try_into().unwrap()).collect();
                names[field] = invalid.try_into().unwrap();
                assert_noop!(PublicEntity::update_institution(
                    RuntimeOrigin::signed(creator_account_id()), cid.clone(),
                    names[0].clone(), names[1].clone(), names[2].clone(),
                    names[3].clone(), names[4].clone(), names[5].clone(),
                    registry_cid().into_inner(), b"REGISTRY-ROLE".to_vec()), Error::<Test>::EmptyAccountName);
                assert_eq!(Institutions::<Test>::get(&cid).unwrap(), before_names);
            }
        }
        assert_eq!(updated.full_name_zh.as_slice(), "更新后的机构全称".as_bytes());
        assert_eq!(updated.short_name_zh.as_slice(), "更新简称".as_bytes());
        assert_eq!(updated.full_name_en.as_slice(), b"Updated Institution");
        assert_eq!(updated.short_name_en.as_slice(), b"Updated Inst.");
        assert_eq!(
            updated.full_name.as_slice(),
            "更新后的机构全称".as_bytes()
        );

        assert!(pallet::Institutions::<Test>::contains_key(cid));
    });
}

#[test]
fn derive_account_distinguishes_protocol_and_custom_account_kinds() {
    new_test_ext().execute_with(|| {
        let cid = generated_cid("derive-kinds", "CGOV");
        let (_, main_kind) =
            PublicEntity::derive_institution_account(cid.as_slice(), RESERVED_NAME_MAIN).unwrap();
        let (_, fee_kind) =
            PublicEntity::derive_institution_account(cid.as_slice(), RESERVED_NAME_PAY).unwrap();
        let (_, custom_kind) =
            PublicEntity::derive_institution_account(cid.as_slice(), CUSTOM_ACCOUNT_NAME).unwrap();
        assert!(matches!(main_kind, AccountKind::InstitutionMain { .. }));
        assert!(matches!(fee_kind, AccountKind::InstitutionPay { .. }));
        assert!(matches!(custom_kind, AccountKind::InstitutionNamed { .. }));
    });
}

#[test]
fn public_role_rejects_resident_and_follows_citizen_wallet_rebinding() {
    use entitybase::{InstitutionRoleAssignmentChange, InstitutionRoleQuery};
    new_test_ext().execute_with(|| {
        let cid = create_cgov("public-person-binding");
        let role = grant_close_role(&cid);
        let current = admin(0);
        let next = admin(9);
        let person_cid = fixture_person(&current, "CTZN");
        assert!(<PublicEntity as InstitutionRoleQuery<AccountId32>>::is_active_assignment(&cid, &current, &role));
        bind_test_wallet(&person_cid, next.clone());
        assert!(!<PublicEntity as InstitutionRoleQuery<AccountId32>>::is_active_assignment(&cid, &current, &role));
        assert!(<PublicEntity as InstitutionRoleQuery<AccountId32>>::is_active_assignment(&cid, &next, &role));
        let resident = fixture_person(&admin(10), "NATP");
        let mut assignment = governance_assignment(next, 0, 0);
        assignment.person_cid = resident.to_vec();
        assert_noop!(
            PublicEntity::apply_institution_governance_result(
                entitybase::InstitutionGovernanceResult {
                    institution_code: *b"CGOV",
                    cid_number: cid.to_vec(),
                    proposal_id: 90,
                    role_mutations: vec![],
                    assignment_changes: vec![InstitutionRoleAssignmentChange {
                        role_code: role.to_vec(),
                        assignments: vec![assignment],
                    }],
                    legal_representative_change: None,
                    result_source_ref: b"fixture".to_vec(),
                }
            ),
            Error::<Test>::InvalidAssignmentPerson
        );
    });
}

// 原生政策回归：真实建案、原阈值投票、回调执行和失败终态。 / Native policy regression testing: real case construction, original threshold voting, callback execution and failure final state.
fn policy_fixture(tag: &str) -> (pallet::CidNumberOf<Test>, crate::RoleCodeOf) {
    let cid = create_cgov(tag);
    for (existing, mut permissions) in pallet::InstitutionRolePermissions::<Test>::iter_prefix(&cid) {
        permissions.retain(|permission| permission.business_action_id.module_tag.as_slice() != crate::MODULE_TAG
            || permission.business_action_id.action_code != entitybase::business_action::ACTION_INSTITUTION_CLOSE);
        pallet::InstitutionRolePermissions::<Test>::insert(&cid, existing, permissions);
    }
    let nonce = pallet::InstitutionRoleNonce::<Test>::get(&cid);
    let raw = entitybase::generate_dynamic_role_code(crate::MODULE_TAG, &cid, nonce, 900);
    let role: crate::RoleCodeOf = raw.clone().try_into().unwrap();
    assert_ok!(PublicEntity::apply_institution_governance_result(
        entitybase::InstitutionGovernanceResult {
            institution_code: code_bytes("CGOV"),
            cid_number: cid.to_vec(),
            proposal_id: 900,
            role_mutations: vec![entitybase::InstitutionRoleMutation::Create {
                role_name: b"Native treasury".to_vec(),
                term_required: false,
                seats: 5,
                permissions: policy_permissions(false),
                assignments: (0..3).map(|n| policy_assignment(admin(n))).collect(),
            }],
            assignment_changes: vec![],
            legal_representative_change: None,
            result_source_ref: b"proposal-900".to_vec(),
        }
    ));
    (cid, role)
}

fn policy_assignment(wallet: AccountId32) -> entitybase::InstitutionAssignmentTarget {
    entitybase::InstitutionAssignmentTarget {
        person_cid: fixture_person(&wallet, "CTZN").to_vec(),
        term_start: 0,
        term_end: 0,
        assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
        assignment_source_ref: b"policy-result".to_vec(),
        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
    }
}

fn policy_permissions(propose_governance: bool) -> Vec<entitybase::RolePermissionSpec> {
    let mut permissions = [
        entitybase::RolePermissionOperation::Propose,
        entitybase::RolePermissionOperation::Vote,
    ]
    .into_iter()
    .map(|operation| entitybase::RolePermissionSpec {
        business_action_id: entitybase::BusinessActionId {
            module_tag: crate::MODULE_TAG.to_vec(),
            action_code: entitybase::business_action::ACTION_INSTITUTION_CLOSE,
        },
        operation,
    })
    .collect::<Vec<_>>();
    if propose_governance {
        permissions.push(entitybase::RolePermissionSpec {
            business_action_id: entitybase::BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec(),
                action_code: 3,
            },
            operation: entitybase::RolePermissionOperation::Propose,
        });
    }
    permissions
}

fn policy_action(role: &crate::RoleCodeOf) -> entitybase::InstitutionPolicyAction {
    entitybase::InstitutionPolicyAction {
        permission_changes: vec![entitybase::RolePermissionChange {
            role_code: role.to_vec(),
            permissions: policy_permissions(true),
        }],
        threshold: None,
    }
}

fn configuration_signers(cid: &pallet::CidNumberOf<Test>) {
    use entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
    let legal = fixture_person(&admin(1), "CTZN");

    assert_ok!(PublicEntity::appoint_representative(cid, entitybase::InstitutionLegalRepresentativeChange::Set {
        family_name: b"Li".to_vec(), given_name: b"Ming".to_vec(), person_cid: legal.to_vec(),
    }, [1; 32]));
    let role = crate::RoleCodeOf::try_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec()).unwrap();
    let rows: crate::roles::RoleAssignmentsOf<Test> = [legal, fixture_person(&admin(2), "CTZN"), fixture_person(&admin(3), "CTZN"), fixture_person(&admin(4), "CTZN")].into_iter()
        .map(|person_cid| InstitutionAssignment {
            cid_number: cid.clone(), person_cid, role_code: role.clone(), term_start: 0, term_end: 0,
            assignment_status: InstitutionAssignmentStatus::Active,
            assignment_source: InstitutionAssignmentSource::NominationAppointment,
            assignment_source_ref: vec![1].try_into().unwrap(),
        }).collect::<Vec<_>>().try_into().unwrap();
    pallet::InstitutionRoleAssignments::<Test>::insert(cid, role, rows);
}

fn configuration_request(
    cid: &pallet::CidNumberOf<Test>,
    policy: entitybase::InstitutionPolicyAction,
) -> entitybase::institution_governance::ConfigurationRequest {
    use entitybase::institution_governance::{ConfigurationRequest, InstitutionConfiguration};
    ConfigurationRequest {
        change: InstitutionConfiguration {
            role_mutations: vec![], assignment_changes: vec![], policy: Some(policy),
        },
        expected: PublicEntity::configuration_state(cid).unwrap().hash,
        expires_at: u64::MAX,
    }
}

fn configuration_proof(
    cid: &pallet::CidNumberOf<Test>,
    request: &entitybase::institution_governance::ConfigurationRequest,
    index: u8,
    role: &[u8],
) -> entitybase::institution_governance::RoleApproval<AccountId32> {
    use entitybase::institution_governance::{configuration_message, ConfigurationSigner, RoleApproval};
    let signer = admin(index);
    let occupant = ConfigurationSigner { role: role.to_vec(), person: fixture_person(&signer, "CTZN").to_vec() };
    let digest = configuration_message(&System::block_hash(0), cid, request, &occupant);
    let signature = {
        use sp_core::Pair as _;
        derive_admin_pair(index).1.sign(&digest).0.to_vec()
    };
    RoleApproval { role: role.to_vec(), signer, signature }
}

fn configure_policy(
    cid: &pallet::CidNumberOf<Test>,
    policy: entitybase::InstitutionPolicyAction,
) -> sp_runtime::DispatchResult {
    let request = configuration_request(cid, policy);
    let approvals = vec![
        configuration_proof(cid, &request, 1, b"LR"),
        configuration_proof(cid, &request, 1, entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR),
        configuration_proof(cid, &request, 2, entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR),
    ];
    PublicEntity::configure_institution(
        RuntimeOrigin::signed(admin(1)), cid.clone(), b"LR".to_vec().try_into().unwrap(),
        request, approvals,
    )
}

#[test]
fn legal_representative_can_be_vacant_without_losing_the_single_seat() {
    use entitybase::InstitutionLegalRepresentativeChange;
    new_test_ext().execute_with(|| {
        let cid = create_cgov("vacant-legal-representative");
        let role: crate::RoleCodeOf = b"LR".to_vec().try_into().unwrap();
        let assignments = || pallet::InstitutionRoleAssignments::<Test>::get(&cid, &role);
        let seat = || pallet::InstitutionRoles::<Test>::get(&cid, &role).unwrap().seats;

        assert!(assignments().is_empty());
        assert_eq!(seat(), 1);
        let person = fixture_person(&admin(1), "CTZN");
        assert_ok!(PublicEntity::appoint_representative(
            &cid,
            InstitutionLegalRepresentativeChange::Set {
                family_name: b"Li".to_vec(),
                given_name: b"Ming".to_vec(),
                person_cid: person.to_vec(),
            },
            [1; 32],
        ));
        assert_eq!(assignments().len(), 1);
        assert_ok!(PublicEntity::appoint_representative(
            &cid,
            InstitutionLegalRepresentativeChange::Clear,
            [2; 32],
        ));
        assert!(assignments().is_empty());
        assert!(pallet::Institutions::<Test>::get(&cid).unwrap().legal_representative.is_none());
        assert_eq!(seat(), 1);
    });
}

#[test]
fn configuration_requires_a_majority_and_representative_even_when_one_person_holds_two_roles() {
    use entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN;
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("configuration-quorum");
        configuration_signers(&cid);
        let request = configuration_request(&cid, policy_action(&role));
        let legal = configuration_proof(&cid, &request, 1, b"LR");
        let admin_partner = configuration_proof(&cid, &request, 1, ADMIN);
        let other = configuration_proof(&cid, &request, 2, ADMIN);
        let execute = |request, approvals| PublicEntity::configure_institution(
            RuntimeOrigin::signed(admin(1)), cid.clone(), b"LR".to_vec().try_into().unwrap(), request, approvals,
        );
        assert_eq!(PublicEntity::configuration_state(&cid).unwrap().signers.len(), 5);
        assert_noop!(execute(request.clone(), vec![legal.clone()]), Error::<Test>::PermissionDenied);
        assert_noop!(execute(request.clone(), vec![admin_partner.clone(), other.clone(), configuration_proof(&cid, &request, 3, ADMIN)]), Error::<Test>::PermissionDenied);
        assert_noop!(execute(request.clone(), vec![legal.clone(), legal.clone()]), Error::<Test>::PermissionDenied);
        assert_noop!(execute(request.clone(), vec![legal.clone(), admin_partner.clone()]), Error::<Test>::PermissionDenied);
        let mut tampered = request.clone();
        tampered.change.policy.as_mut().unwrap().threshold = Some(3);
        assert_noop!(execute(tampered, vec![legal.clone(), admin_partner.clone(), other.clone()]), Error::<Test>::PermissionDenied);
        let mut expired = request.clone();
        expired.expires_at = 0;
        assert_noop!(execute(expired, vec![legal.clone(), admin_partner.clone(), other.clone()]), Error::<Test>::StalePolicyState);

        let before = VoteEngine::next_proposal_id();
        assert_ok!(execute(request.clone(), vec![legal.clone(), admin_partner.clone(), other.clone()]));
        assert_eq!(VoteEngine::next_proposal_id(), before);
        assert_eq!(pallet::ConfigurationRevision::<Test>::get(&cid), 1);
        assert_noop!(execute(request, vec![legal, admin_partner, other]), Error::<Test>::StalePolicyState);
    });
}

#[test]
fn unanimous_administrators_can_configure_when_the_representative_is_vacant() {
    use entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN;
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("unanimous-administrators");
        configuration_signers(&cid);
        pallet::Institutions::<Test>::mutate(&cid, |institution| {
            institution.as_mut().unwrap().legal_representative = None;
        });
        let request = configuration_request(&cid, policy_action(&role));
        let signed: Vec<_> = (1..=4).map(|index| configuration_proof(&cid, &request, index, ADMIN)).collect();
        let submit = |approvals| PublicEntity::configure_institution(RuntimeOrigin::signed(admin(1)),
            cid.clone(), ADMIN.to_vec().try_into().unwrap(), request.clone(), approvals);
        assert_noop!(submit(signed[..3].to_vec()), Error::<Test>::PermissionDenied);
        assert_ok!(submit(signed));
    });
}

#[test]
fn configuration_policy_rejects_invalid_permissions_and_funding_threshold_atomically() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("configuration-validation");
        configuration_signers(&cid);
        let state = PublicEntity::configuration_state(&cid).unwrap();
        let mut empty = policy_action(&role);
        empty.permission_changes[0].permissions.clear();
        assert_noop!(configure_policy(&cid, empty), Error::<Test>::RolePermissionsEmpty);
        let mut duplicate = policy_action(&role);
        let permission = duplicate.permission_changes[0].permissions[0].clone();
        duplicate.permission_changes[0].permissions.push(permission);
        assert_noop!(configure_policy(&cid, duplicate), Error::<Test>::DuplicateRolePermission);
        for threshold in [0, 1, 4] {
            let mut policy = policy_action(&role);
            policy.threshold = Some(threshold);
            assert_noop!(configure_policy(&cid, policy), Error::<Test>::InvalidThreshold);
        }
        let mut fixed = policy_action(&role);
        fixed.permission_changes[0].role_code = b"LR".to_vec();
        assert_noop!(configure_policy(&cid, fixed), Error::<Test>::InstitutionPolicyDenied);
        assert_eq!(PublicEntity::configuration_state(&cid).unwrap(), state);
    });
}

#[test]
fn configure_is_atomic_for_capacity_term_and_stop_and_delete() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("policy-configure");
        let result = |seats, term_required, role_status, assignments| {
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("CGOV"),
                cid_number: cid.to_vec(),
                proposal_id: 902,
                role_mutations: vec![entitybase::InstitutionRoleMutation::Configure {
                    role_code: role.to_vec(),
                    term_required,
                    seats,
                    role_status,
                }],
                assignment_changes: assignments,
                legal_representative_change: None,
                result_source_ref: b"proposal-902".to_vec(),
            }
        };
        let state = PublicEntity::registration_state_hash(&cid).unwrap();
        assert_noop!(
            PublicEntity::apply_institution_governance_result(result(
                2,
                false,
                entitybase::InstitutionRoleStatus::Active,
                vec![]
            )),
            Error::<Test>::FixedRoleSeatsMismatch
        );
        assert_noop!(
            PublicEntity::apply_institution_governance_result(result(
                5,
                true,
                entitybase::InstitutionRoleStatus::Active,
                vec![]
            )),
            Error::<Test>::InvalidAssignmentTerm
        );
        assert_eq!(PublicEntity::registration_state_hash(&cid).unwrap(), state);
        let assignments = (0..2).map(|n| policy_assignment(admin(n))).collect();
        assert_ok!(PublicEntity::apply_institution_governance_result(result(
            2,
            false,
            entitybase::InstitutionRoleStatus::Active,
            vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: role.to_vec(),
                assignments
            }]
        )));
        assert_eq!(
            pallet::InstitutionRoles::<Test>::get(&cid, &role)
                .unwrap()
                .seats,
            2
        );
        let today = 1_782_864_000u32 / 86_400;
        let assignments = (0..2)
            .map(|n| {
                let mut assignment = policy_assignment(admin(n));
                assignment.term_start = today;
                assignment.term_end = today;
                assignment
            })
            .collect();
        assert_ok!(PublicEntity::apply_institution_governance_result(result(
            2,
            true,
            entitybase::InstitutionRoleStatus::Active,
            vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: role.to_vec(),
                assignments
            }]
        )));
        assert_eq!(PublicEntity::snapshot_role_persons(&cid, &role).len(), 2);
        let state = PublicEntity::registration_state_hash(&cid).unwrap();
        let assignments = (0..2)
            .map(|n| {
                let mut assignment = policy_assignment(admin(n));
                assignment.term_start = today + 1;
                assignment.term_end = today + 1;
                assignment
            })
            .collect();
        assert_noop!(
            PublicEntity::apply_institution_governance_result(result(
                2,
                true,
                entitybase::InstitutionRoleStatus::Active,
                vec![entitybase::InstitutionRoleAssignmentChange {
                    role_code: role.to_vec(),
                    assignments
                }]
            )),
            Error::<Test>::InvalidThreshold
        );
        assert_eq!(PublicEntity::registration_state_hash(&cid).unwrap(), state);
        assert_ok!(PublicEntity::apply_institution_governance_result(result(
            2,
            false,
            entitybase::InstitutionRoleStatus::Inactive,
            vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: role.to_vec(),
                assignments: vec![]
            }]
        )));
        assert!(PublicEntity::snapshot_role_persons(&cid, &role).is_empty());
        configuration_signers(&cid);
        assert_ok!(configure_policy(&cid, entitybase::InstitutionPolicyAction {
            permission_changes: vec![], threshold: Some(2),
        }));
        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("CGOV"),
                cid_number: cid.to_vec(),
                proposal_id: 903,
                role_mutations: vec![entitybase::InstitutionRoleMutation::Delete {
                    role_code: role.to_vec()
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-903".to_vec(),
            }
        ));
        assert!(!pallet::InstitutionRoles::<Test>::contains_key(&cid, &role));
        assert!(pallet::UsedRoleCodes::<Test>::get(&cid, &role));
    });
}

#[test]
fn configuration_cannot_apply_funding_policy_with_an_unbound_business_voter() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("configuration-binding");
        configuration_signers(&cid);
        let person = fixture_person(&admin(0), "CTZN");
        PEOPLE.with(|people| { people.borrow_mut().remove(&person); });
        let state = PublicEntity::configuration_state(&cid).unwrap();
        assert_noop!(configure_policy(&cid, policy_action(&role)), Error::<Test>::InvalidAssignmentPerson);
        assert_eq!(PublicEntity::configuration_state(&cid).unwrap(), state);
    });
}

#[test]
fn lifecycle_threshold_rejects_mismatched_electorate_without_partial_roles() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("policy-threshold");
        let state = PublicEntity::registration_state_hash(&cid).unwrap();
        let assignments = (0..5).map(|n| policy_assignment(admin(n))).collect();
        assert_noop!(
            PublicEntity::apply_institution_governance_result(
                entitybase::InstitutionGovernanceResult {
                    institution_code: code_bytes("CGOV"),
                    cid_number: cid.to_vec(),
                    proposal_id: 904,
                    role_mutations: vec![],
                    assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                        role_code: role.to_vec(),
                        assignments
                    }],
                    legal_representative_change: None,
                    result_source_ref: b"proposal-904".to_vec(),
                }
            ),
            Error::<Test>::InvalidThreshold
        );
        assert_eq!(PublicEntity::registration_state_hash(&cid).unwrap(), state);
    });
}

// 登记会自动任命两名系统管理员。通过实际免职接口建立空缺场景，保留账户管理员名册。
fn vacant_system_administrators(tag: &str) -> pallet::CidNumberOf<Test> {
    let (cid, _) = policy_fixture(tag);
    let role = PublicEntity::system_administrator(&cid).unwrap().role_code;
    assert_eq!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &role).len(), 2);
    for n in 0..2 {
        let person = fixture_person(&admin(n), "CTZN").to_vec();
        assert_ok!(PublicEntity::appoint_administrator(
            &cid, Some(person), None, [1; 32], entitybase::InstitutionAssignmentSource::Registry,
        ));
    }
    assert!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &role).is_empty());
    cid
}

#[test]
fn existing_institution_has_fixed_system_administrator_without_storage_writes() {
    new_test_ext().execute_with(|| {
        let cid = vacant_system_administrators("fixed-system-administrator");
        let state = PublicEntity::registration_state_hash(&cid).unwrap();
        let fixed = PublicEntity::system_administrator(&cid).unwrap();
        assert_eq!(fixed.role_code.as_slice(), b"SYSTEM_ADINISTRATOR");
        assert_eq!(fixed.role_name.as_slice(), "系统管理员".as_bytes());
        assert_eq!(fixed.seats, <<Test as crate::Config>::MaxRoleEntries as frame_support::traits::Get<u32>>::get());
        assert!(!pallet::InstitutionRoles::<Test>::contains_key(&cid, &fixed.role_code));
        assert!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &fixed.role_code).is_empty());
        assert!(PublicEntity::system_administrator(b"unknown").is_none());
        assert_eq!(PublicEntity::registration_state_hash(&cid).unwrap(), state);
    });
}

#[test]
fn policy_rejects_oversized_changes_and_permission_sets_without_writes() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("policy-capacity");
        configuration_signers(&cid);
        let state = PublicEntity::registration_state_hash(&cid).unwrap();
        let mut action = policy_action(&role);
        action.permission_changes = vec![action.permission_changes[0].clone(); 65];
        assert_noop!(
            configure_policy(&cid, action),
            Error::<Test>::TooManyGovernanceChanges
        );
        let mut action = policy_action(&role);
        action.permission_changes[0].permissions = (0..257)
            .map(|action_code| entitybase::RolePermissionSpec {
                business_action_id: entitybase::BusinessActionId {
                    module_tag: b"x".to_vec(),
                    action_code,
                },
                operation: entitybase::RolePermissionOperation::Propose,
            })
            .collect();
        assert_noop!(
            configure_policy(&cid, action),
            Error::<Test>::TooManyRolePermissions
        );
        assert_eq!(PublicEntity::registration_state_hash(&cid).unwrap(), state);
    });
}

#[test]
fn protected_administrator_actions_replace_atomically_after_authorization() {
    use entitybase::InstitutionAssignmentSource::Registry;

    new_test_ext().execute_with(|| {
        let cid = vacant_system_administrators("appointment-replacement");
        let first = fixture_person(&admin(1), "CTZN").to_vec();
        let second = fixture_person(&admin(2), "CTZN").to_vec();
        let apply = |previous, person| PublicEntity::appoint_administrator(
            &cid, previous, person, [1; 32], Registry,
        );
        assert_ok!(apply(None, Some(first.clone())));
        assert_noop!(apply(None, Some(first.clone())), Error::<Test>::DuplicateAssignment);
        assert_ok!(apply(Some(first), Some(second.clone())));
        let role = PublicEntity::system_administrator(&cid).unwrap().role_code;
        let rows = pallet::InstitutionRoleAssignments::<Test>::get(&cid, &role);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].person_cid.as_slice(), second.as_slice());
        assert_ok!(apply(Some(second), None));
        assert!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, role).is_empty());
    });
}

#[test]
fn direct_registration_initializes_without_vote_and_preserves_registrar_ownership() {
    new_test_ext().execute_with(|| {
        let cid = generated_cid("direct-registry", "CGOV");
        let actor = registry_cid();
        let role = crate::RoleCodeOf::try_from(b"REGISTRY-ROLE".to_vec()).unwrap();
        let first = fixture_person(&admin(0), "CTZN").to_vec();
        let mut payload = entitybase::institution_governance::NewInstitutionRegistration {
            trade_name: None,
            payment: None,
            initial: entitybase::registration::InitialInstitutionRoles {
            system_administrators: (0..2).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
            account_administrators: (0..3).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
            ..Default::default()
        },
            names: core::array::from_fn(|_| b"Registered institution".to_vec()),
            town_code: vec![], parent_cid: None,
            representative: entitybase::LegalRepresentative {
                family_name: b" ".to_vec(), given_name: b"Ming".to_vec(), person_cid: first.clone(),
            },

        };
        let proposal_before = VoteEngine::next_proposal_id();
        assert_noop!(PublicEntity::register_institution(
            RuntimeOrigin::signed(creator_account_id()), cid.clone(), payload.clone(), actor.clone(), role.clone(),
        ), Error::<Test>::EmptyLegalRepresentativeName);
        assert!(!pallet::InstitutionRegistrarByCid::<Test>::contains_key(&cid));
        payload.representative.family_name = b"Li".to_vec();
        let mut oversized = payload.clone();
        oversized.representative.person_cid = vec![b'X'; 33];
        assert_noop!(PublicEntity::register_institution(
            RuntimeOrigin::signed(creator_account_id()), cid.clone(), oversized, actor.clone(), role.clone(),
        ), Error::<Test>::InvalidAssignmentPerson);
        assert_ok!(PublicEntity::register_institution(
            RuntimeOrigin::signed(creator_account_id()),
            cid.clone(),
            payload.clone(),
            actor.clone(),
            role.clone(),
        ));
        let duplicate = generated_cid("direct-registry-duplicate", "CGOV");
        payload.names[0] = b"Different full name".to_vec();
        payload.names[2] = b"Different Chinese full name".to_vec();
        payload.names[4] = b"REGISTERED INSTITUTION".to_vec();
        assert_noop!(
            PublicEntity::register_institution(
                RuntimeOrigin::signed(creator_account_id()),
                duplicate,
                payload,
                actor.clone(),
                role,
            ),
            Error::<Test>::InstitutionNameInUse
        );
        let occupied = generated_cid("direct-registry-another-name", "CGOV");
        let mut changed = entitybase::institution_governance::NewInstitutionRegistration {
            trade_name: None,
            payment: None,
            names: core::array::from_fn(|_| b"Unique department name".to_vec()),
            town_code: vec![], parent_cid: None,
            representative: entitybase::LegalRepresentative {
                family_name: b"Li".to_vec(), given_name: b"Ming".to_vec(), person_cid: first.clone(),
            },
            initial: entitybase::registration::InitialInstitutionRoles {
                system_administrators: (0..2).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                account_administrators: (0..3).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                ..Default::default()
            },
        };
        let role = crate::RoleCodeOf::try_from(b"REGISTRY-ROLE".to_vec()).unwrap();
        let register = |id, data| PublicEntity::register_institution(
            RuntimeOrigin::signed(creator_account_id()), id, data, actor.clone(), role.clone(),
        );
        assert_noop!(register(occupied.clone(), changed.clone()), Error::<Test>::PublicRegistrationAlreadyExists);
        assert!(!pallet::Institutions::<Test>::contains_key(&occupied));
        changed.parent_cid = Some(cid.to_vec());
        let branch = generated_cid("direct-registry-branch", "UNIN");
        assert_ok!(register(branch.clone(), changed));
        assert_eq!(pallet::RegisteredParent::<Test>::get(branch), Some(cid.clone()));
        assert_eq!(
            pallet::InstitutionRegistrarByCid::<Test>::get(&cid),
            Some(actor)
        );
        assert_eq!(VoteEngine::next_proposal_id(), proposal_before);
        assert_eq!(pallet::InstitutionGovernanceThresholds::<Test>::get(&cid), None);
        let fixed = PublicEntity::system_administrator(&cid).unwrap();
        assert_eq!(fixed.seats, <<Test as crate::Config>::MaxRoleEntries as frame_support::traits::Get<u32>>::get());
        assert_eq!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &fixed.role_code).len(), 2);
        assert!(pallet::Institutions::<Test>::get(&cid).unwrap().legal_representative.is_some());
        pallet::InstitutionRegistrarByCid::<Test>::insert(
            &cid, pallet::CidNumberOf::<Test>::try_from(b"OTHER-REGISTRY".to_vec()).unwrap(),
        );
        let name = full_name(b"Valid");
        assert_noop!(PublicEntity::update_institution(
            RuntimeOrigin::signed(creator_account_id()), cid.clone(),
            name.clone(), name.clone(), name.clone(), name.clone(), name.clone(), name,
            registry_cid().into_inner(), b"REGISTRY-ROLE".to_vec(),
        ), Error::<Test>::RegistryAuthorityDenied);
    });
}

// 人员索引与任职原记录必须在同一事务保持一致。
#[test]
fn person_assignment_index_updates_replaces_and_rolls_back() {
    new_test_ext().execute_with(|| {
        let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        let role: crate::roles::RoleCodeOf = b"SYSTEM_ADMINISTRATOR".to_vec().try_into().unwrap();
        let person = fixture_person(&admin(1), "CTZN");
        let second = fixture_person(&admin(2), "CTZN");
        let make = |person_cid| entitybase::InstitutionAssignment {
            cid_number: cid.clone(), person_cid, role_code: role.clone(), term_start: 0, term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::Registry,
            assignment_source_ref: BoundedVec::default(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        };
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![make(person.clone())].try_into().unwrap();
        Pallet::<Test>::put_role_assignments(&cid, &role, rows);
        assert!(pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let failed: Result<(), ()> = Pallet::<Test>::change_role_assignments(&cid, &role, |rows| { rows.clear(); Err(()) });
        assert!(failed.is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![make(second.clone())].try_into().unwrap();
        Pallet::<Test>::put_role_assignments(&cid, &role, rows);
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        assert!(pallet::PersonAssignments::<Test>::contains_key(&second, (&cid, &role)));
        let mut revoked = make(second.clone());
        revoked.assignment_status = entitybase::InstitutionAssignmentStatus::Ended;
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![revoked].try_into().unwrap();
        Pallet::<Test>::put_role_assignments(&cid, &role, rows);
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&second, (&cid, &role)));
        Pallet::<Test>::remove_role_assignments(&cid, &role);
        assert!(!pallet::InstitutionRoleAssignments::<Test>::contains_key(&cid, &role));
    });
}

#[test]
fn person_assignment_index_backfill_is_bounded_and_idempotent() {
    new_test_ext().execute_with(|| {
        let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        let role: crate::roles::RoleCodeOf = b"SYSTEM_ADMINISTRATOR".to_vec().try_into().unwrap();
        let person = fixture_person(&admin(1), "CTZN");
        let row = entitybase::InstitutionAssignment {
            cid_number: cid.clone(), person_cid: person.clone(), role_code: role.clone(), term_start: 0, term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::Registry,
            assignment_source_ref: BoundedVec::default(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        };
        // 旧最终状态有任职而没有反向索引，回填不得改写该原始值。
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![row].try_into().unwrap();
        pallet::InstitutionRoleAssignments::<Test>::insert(&cid, &role, &rows);
        pallet::AssignmentIndexReady::<Test>::kill();
        Pallet::<Test>::start_assignment_index();
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::zero());
        assert!(!pallet::AssignmentIndexReady::<Test>::get());
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::MAX);
        assert!(pallet::AssignmentIndexReady::<Test>::get());
        assert!(pallet::AssignmentIndexCursor::<Test>::get().is_empty());
        assert!(pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        assert_eq!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &role), rows);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Pallet::<Test>::start_assignment_index();
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::MAX);
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

// 只验证存储编码合同的非敏感字节向量，不用于身份注册或签名。
#[test]
fn person_assignment_storage_key_golden() {
    let person: pallet::CidNumberOf<Test> = b"ZS001-CTZN0-000000001-2026".to_vec().try_into().unwrap();
    let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
    let role: crate::roles::RoleCodeOf = b"SYSTEM_ADMINISTRATOR".to_vec().try_into().unwrap();
    let actual = pallet::PersonAssignments::<Test>::hashed_key_for(&person, (&cid, &role));
    assert_eq!(actual.iter().map(|byte| format!("{byte:02x}")).collect::<String>(), "9486a2a105ce8d81520ca297db10327e89e7c41184909a9ef4dc92957c6185102b754b8d1f31a9835ee7a8bb195dc639685a533030312d43545a4e302d3030303030303030312d32303236cb04aec159e439248c2a3438c164e4a0685a533030312d46524730372d3234393437343530332d323032365053595354454d5f41444d494e4953545241544f52");
}

#[test]
fn person_assignment_index_resumes_with_concurrent_membership_changes() {
    new_test_ext().execute_with(|| {
        let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        let person = fixture_person(&admin(1), "CTZN");
        let second = fixture_person(&admin(2), "CTZN");
        for i in 0..20 {
            let role: crate::roles::RoleCodeOf = format!("INDEX_ROLE_{i}").into_bytes().try_into().unwrap();
            let row = entitybase::InstitutionAssignment {
                cid_number: cid.clone(), person_cid: person.clone(), role_code: role.clone(), term_start: 0, term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::Registry,
                assignment_source_ref: BoundedVec::default(),
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            };
            let rows: crate::roles::RoleAssignmentsOf<Test> = vec![row].try_into().unwrap();
            pallet::InstitutionRoleAssignments::<Test>::insert(&cid, &role, rows);
        }
        pallet::AssignmentIndexReady::<Test>::kill();
        Pallet::<Test>::start_assignment_index();
        let budget = frame_support::weights::Weight::from_parts(1_000_000_000, 65_536);
        let used = Pallet::<Test>::backfill_assignment_index(budget);
        assert!(used.all_lte(budget));
        let first: Vec<_> = pallet::PersonAssignments::<Test>::iter_prefix(&person).collect();
        assert!(!first.is_empty() && first.len() < 20);
        assert!(!pallet::AssignmentIndexReady::<Test>::get());
        let ((_, role), ()) = &first[0];
        // 已经越过的记录发生正常成员替换，回填恢复不得把旧人员重新加入。
        Pallet::<Test>::change_role_assignments(&cid, role, |rows| -> Result<(), ()> {
            rows[0].person_cid = second.clone(); Ok(())
        }).unwrap();
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::MAX);
        assert!(pallet::AssignmentIndexReady::<Test>::get());
        assert_eq!(pallet::PersonAssignments::<Test>::iter_prefix(&person).count(), 19);
        assert!(pallet::PersonAssignments::<Test>::contains_key(&second, (&cid, role)));
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, role)));
    });
}


#[test]
fn public_school_registration_keys_allow_distinct_names_and_separate_school_codes() {
    new_test_ext().execute_with(|| {
        let first = generated_cid("school-first", "GUN");
        let second = generated_cid("school-second", "GUN");
        let primary = generated_cid("school-primary", "GSCH");
        let names = [b"Municipal University".as_slice(), b"Local University", b"Municipal University"];
        let renamed = [b"Industrial University".as_slice(), b"Industrial local", b"Industrial University"];
        assert_ok!(PublicEntity::update_public_registration_keys(&first, b"", None, names));
        assert_noop!(
            PublicEntity::update_public_registration_keys(&second, b"", None, names),
            Error::<Test>::PublicRegistrationAlreadyExists,
        );
        assert_ok!(PublicEntity::update_public_registration_keys(&second, b"", None, renamed));
        assert_ok!(PublicEntity::update_public_registration_keys(&primary, b"", None, names));
        assert_noop!(
            PublicEntity::update_public_registration_keys(&first, b"", Some(names), renamed),
            Error::<Test>::PublicRegistrationAlreadyExists,
        );
    });
}


#[test]
fn public_town_registration_requires_a_real_town_in_the_selected_city() {
    let mut fixture = None;
    genesis::cid::country::area::for_each_area(|area| {
        if let genesis::cid::country::area::AreaItem::Town(town) = area {
            if fixture.is_none() {
                let cid = genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput {
                    public_key: "test-town-slot", p1: "0", province_code: town.province_code, province_name: town.province_name,
                    city_code: town.city_code, city_name: town.city_name, year: 2026, institution: "TGOV",
                }).unwrap();
                fixture = Some((cid, town.town_code.as_bytes().to_vec()));
            }
        }
    });
    let (cid, town) = fixture.unwrap();
    let names = [b"Town authority".as_slice(); 3];
    assert!(entitybase::institution_name::public_registration_keys(cid.as_bytes(), &town, names).is_ok());
    assert!(entitybase::institution_name::public_registration_keys(cid.as_bytes(), b"@@@", names).is_err());
}
