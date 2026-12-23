//! 岗位与权限 / Roles and permissions

use super::*;

#[test]
fn private_dynamic_role_is_authorized_only_for_assigned_admin() {
    new_test_ext().execute_with(|| {
        use entitybase::{
            InstitutionRoleAuthorizationQuery, InstitutionRoleMutation, RolePermissionOperation,
            RoleSubject,
        };

        let cid_number = generated_cid("private-role", "SFLP");
        let code = code_bytes("SFLP");
        assert_ok!(create_institution(
            cid_number.clone(),
            code,
            initial_accounts(&[
                (crate::RESERVED_NAME_MAIN, 0),
                (crate::RESERVED_NAME_PAY, 0),
            ]),
        ));
        let action = entitybase::BusinessActionId {
            module_tag: b"pri-mgmt".to_vec(),
            action_code: 3,
        };
        let role_nonce = pallet::InstitutionRoleNonce::<Test>::get(&cid_number);
        assert_ok!(PrivateEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: code,
                cid_number: cid_number.to_vec(),
                proposal_id: 51,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "财务负责人".as_bytes().to_vec(),
                    term_required: false,
                    seats: 3,
                    permissions: vec![entitybase::RolePermissionSpec {
                        business_action_id: action.clone(),
                        operation: RolePermissionOperation::Propose,
                    }],
                    assignments: vec![governance_assignment(admin(1))],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-51".to_vec(),
            }
        ));

        let role_code = entitybase::generate_dynamic_role_code(
            crate::MODULE_TAG,
            cid_number.as_slice(),
            role_nonce,
            51,
        );
        let subject = RoleSubject {
            cid_number: cid_number.to_vec(),
            role_code,
        };
        assert!(<PrivateEntity as InstitutionRoleAuthorizationQuery<
            AccountId32,
        >>::is_authorized(
            &admin(1),
            &subject,
            &action,
            RolePermissionOperation::Propose,
        ));
        assert!(!<PrivateEntity as InstitutionRoleAuthorizationQuery<
            AccountId32,
        >>::is_authorized(
            &admin(2),
            &subject,
            &action,
            RolePermissionOperation::Propose,
        ));
    });
}

#[test]
fn private_role_accepts_resident_cid() {
    use entitybase::{InstitutionAssignmentTarget, InstitutionRoleAssignmentChange};
    new_test_ext().execute_with(|| {
        let cid = generated_cid("private-resident", "SFLP");
        assert_ok!(create_institution(
            cid.clone(),
            *b"SFLP",
            initial_accounts(&[])
        ));
        let wallet = admin(9);
        let person_cid = fixture_person(&wallet, "NATP");
        let role_code = b"TEST_CLOSE_ROLE".to_vec();
        assert_ok!(PrivateEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: *b"SFLP",
                cid_number: cid.to_vec(),
                proposal_id: 90,
                role_mutations: vec![],
                assignment_changes: vec![InstitutionRoleAssignmentChange {
                    role_code: role_code.clone(),
                    assignments: vec![
                        InstitutionAssignmentTarget {
                            person_cid: person_cid.to_vec(),
                            term_start: 0,
                            term_end: 0,
                            assignment_source: InstitutionAssignmentSource::InstitutionGovernance,
                            assignment_source_ref: b"fixture".to_vec(),
                            assignment_status: InstitutionAssignmentStatus::Active,
                        },
                        governance_assignment(admin(2))
                    ],
                }],
                legal_representative_change: None,
                result_source_ref: b"fixture".to_vec(),
            }
        ));
        assert!(<PrivateEntity as entitybase::InstitutionRoleQuery<
            AccountId32,
        >>::is_active_assignment(&cid, &wallet, &role_code));
    });
}

#[test]
fn existing_institution_has_fixed_system_administrator_without_storage_writes() {
    new_test_ext().execute_with(|| {
        let (cid, _) = policy_fixture("fixed-system-administrator");
        let role = crate::RoleCodeOf::try_from(b"SYSTEM_ADINISTRATOR".to_vec()).unwrap();
        let before = pallet::InstitutionRoleAssignments::<Test>::get(&cid, &role);
        assert_eq!(before.len(), 2);
        let state = PrivateEntity::registration_state_hash(&cid).unwrap();
        let fixed = PrivateEntity::system_administrator(&cid).unwrap();
        assert_eq!(fixed.role_code.as_slice(), b"SYSTEM_ADINISTRATOR");
        assert_eq!(fixed.role_name.as_slice(), "系统管理员".as_bytes());
        assert_eq!(
            fixed.seats,
            <<Test as crate::Config>::MaxRoleEntries as frame_support::traits::Get<u32>>::get()
        );
        assert!(!pallet::InstitutionRoles::<Test>::contains_key(
            &cid,
            &fixed.role_code
        ));
        assert_eq!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &fixed.role_code), before);
        assert!(PrivateEntity::system_administrator(b"unknown").is_none());
        assert_eq!(PrivateEntity::registration_state_hash(&cid).unwrap(), state);
    });
}
