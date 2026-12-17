//! 配置签名和原子性 / Configuration approvals and atomicity

use super::*;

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
        let execute = |request, approvals| {
            PrivateEntity::configure_institution(
                RuntimeOrigin::signed(admin(1)),
                cid.clone(),
                b"LR".to_vec().try_into().unwrap(),
                request,
                approvals,
            )
        };
        assert_eq!(
            PrivateEntity::configuration_state(&cid)
                .unwrap()
                .signers
                .len(),
            5
        );
        assert_noop!(
            execute(request.clone(), vec![legal.clone()]),
            Error::<Test>::PermissionDenied
        );
        assert_noop!(
            execute(
                request.clone(),
                vec![
                    admin_partner.clone(),
                    other.clone(),
                    configuration_proof(&cid, &request, 3, ADMIN)
                ]
            ),
            Error::<Test>::PermissionDenied
        );
        assert_noop!(
            execute(request.clone(), vec![legal.clone(), legal.clone()]),
            Error::<Test>::PermissionDenied
        );
        assert_noop!(
            execute(request.clone(), vec![legal.clone(), admin_partner.clone()]),
            Error::<Test>::PermissionDenied
        );
        let mut tampered = request.clone();
        tampered.change.policy.as_mut().unwrap().threshold = Some(3);
        assert_noop!(
            execute(
                tampered,
                vec![legal.clone(), admin_partner.clone(), other.clone()]
            ),
            Error::<Test>::PermissionDenied
        );
        let mut expired = request.clone();
        expired.expires_at = 0;
        assert_noop!(
            execute(
                expired,
                vec![legal.clone(), admin_partner.clone(), other.clone()]
            ),
            Error::<Test>::StalePolicyState
        );

        let before = VotingEngine::next_proposal_id();
        assert_ok!(execute(
            request.clone(),
            vec![legal.clone(), admin_partner.clone(), other.clone()]
        ));
        assert_eq!(VotingEngine::next_proposal_id(), before);
        assert_eq!(pallet::ConfigurationRevision::<Test>::get(&cid), 1);
        assert_noop!(
            execute(request, vec![legal, admin_partner, other]),
            Error::<Test>::StalePolicyState
        );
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
        let signed: Vec<_> = (1..=4)
            .map(|index| configuration_proof(&cid, &request, index, ADMIN))
            .collect();
        let submit = |approvals| {
            PrivateEntity::configure_institution(
                RuntimeOrigin::signed(admin(1)),
                cid.clone(),
                ADMIN.to_vec().try_into().unwrap(),
                request.clone(),
                approvals,
            )
        };
        assert_noop!(
            submit(signed[..3].to_vec()),
            Error::<Test>::PermissionDenied
        );
        assert_ok!(submit(signed));
    });
}

#[test]
fn configuration_policy_rejects_invalid_permissions_and_funding_threshold_atomically() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("configuration-validation");
        configuration_signers(&cid);
        let state = PrivateEntity::configuration_state(&cid).unwrap();
        let mut empty = policy_action(&role);
        empty.permission_changes[0].permissions.clear();
        assert_noop!(
            configure_policy(&cid, empty),
            Error::<Test>::RolePermissionsEmpty
        );
        let mut duplicate = policy_action(&role);
        let permission = duplicate.permission_changes[0].permissions[0].clone();
        duplicate.permission_changes[0].permissions.push(permission);
        assert_noop!(
            configure_policy(&cid, duplicate),
            Error::<Test>::DuplicateRolePermission
        );
        for threshold in [0, 1, 4] {
            let mut policy = policy_action(&role);
            policy.threshold = Some(threshold);
            assert_noop!(
                configure_policy(&cid, policy),
                Error::<Test>::InvalidThreshold
            );
        }
        let mut fixed = policy_action(&role);
        fixed.permission_changes[0].role_code = b"LR".to_vec();
        assert_noop!(
            configure_policy(&cid, fixed),
            Error::<Test>::InstitutionPolicyDenied
        );
        assert_eq!(PrivateEntity::configuration_state(&cid).unwrap(), state);
    });
}

#[test]
fn configure_is_atomic_for_capacity_term_and_stop_and_delete() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("policy-configure");
        let result = |seats, term_required, role_status, assignments| {
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("SFLP"),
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
        let state = PrivateEntity::registration_state_hash(&cid).unwrap();
        assert_noop!(
            PrivateEntity::apply_institution_governance_result(result(
                2,
                false,
                entitybase::InstitutionRoleStatus::Active,
                vec![]
            )),
            Error::<Test>::FixedRoleSeatsMismatch
        );
        assert_noop!(
            PrivateEntity::apply_institution_governance_result(result(
                5,
                true,
                entitybase::InstitutionRoleStatus::Active,
                vec![]
            )),
            Error::<Test>::InvalidAssignmentTerm
        );
        assert_eq!(PrivateEntity::registration_state_hash(&cid).unwrap(), state);
        let assignments = (0..2).map(|n| policy_assignment(admin(n))).collect();
        assert_ok!(PrivateEntity::apply_institution_governance_result(result(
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
        assert_ok!(PrivateEntity::apply_institution_governance_result(result(
            2,
            true,
            entitybase::InstitutionRoleStatus::Active,
            vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: role.to_vec(),
                assignments
            }]
        )));
        assert_eq!(PrivateEntity::snapshot_role_persons(&cid, &role).len(), 2);
        let state = PrivateEntity::registration_state_hash(&cid).unwrap();
        let assignments = (0..2)
            .map(|n| {
                let mut assignment = policy_assignment(admin(n));
                assignment.term_start = today + 1;
                assignment.term_end = today + 1;
                assignment
            })
            .collect();
        assert_noop!(
            PrivateEntity::apply_institution_governance_result(result(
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
        assert_eq!(PrivateEntity::registration_state_hash(&cid).unwrap(), state);
        assert_ok!(PrivateEntity::apply_institution_governance_result(result(
            2,
            false,
            entitybase::InstitutionRoleStatus::Inactive,
            vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: role.to_vec(),
                assignments: vec![]
            }]
        )));
        assert!(PrivateEntity::snapshot_role_persons(&cid, &role).is_empty());
        configuration_signers(&cid);
        assert_ok!(configure_policy(
            &cid,
            entitybase::InstitutionPolicyAction {
                permission_changes: vec![],
                threshold: Some(2),
            }
        ));
        assert_ok!(PrivateEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code_bytes("SFLP"),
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
        PEOPLE.with(|people| {
            people.borrow_mut().remove(&person);
        });
        let state = PrivateEntity::configuration_state(&cid).unwrap();
        assert_noop!(
            configure_policy(&cid, policy_action(&role)),
            Error::<Test>::InvalidAssignmentPerson
        );
        assert_eq!(PrivateEntity::configuration_state(&cid).unwrap(), state);
    });
}

#[test]
fn lifecycle_threshold_rejects_mismatched_electorate_without_partial_roles() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("policy-threshold");
        let state = PrivateEntity::registration_state_hash(&cid).unwrap();
        let assignments = (0..5).map(|n| policy_assignment(admin(n))).collect();
        assert_noop!(
            PrivateEntity::apply_institution_governance_result(
                entitybase::InstitutionGovernanceResult {
                    institution_code: code_bytes("SFLP"),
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
        assert_eq!(PrivateEntity::registration_state_hash(&cid).unwrap(), state);
    });
}

#[test]
fn policy_rejects_oversized_changes_and_permission_sets_without_writes() {
    new_test_ext().execute_with(|| {
        let (cid, role) = policy_fixture("policy-capacity");
        configuration_signers(&cid);
        let state = PrivateEntity::registration_state_hash(&cid).unwrap();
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
        assert_eq!(PrivateEntity::registration_state_hash(&cid).unwrap(), state);
    });
}
