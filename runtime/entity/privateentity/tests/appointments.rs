//! 任免与资格 / Appointments and eligibility

use super::*;

#[test]
fn private_legal_representative_role_is_unique_and_allows_zero_or_one_assignment() {
    new_test_ext().execute_with(|| {
        use entitybase::{
            InstitutionLegalRepresentativeChange, InstitutionRoleMutation, RolePermissionOperation,
        };

        let cid_number = generated_cid("private-lr", "SFLP");
        let code = code_bytes("SFLP");
        assert_ok!(create_institution(
            cid_number.clone(),
            code,
            initial_accounts(&[
                (crate::RESERVED_NAME_MAIN, 0),
                (crate::RESERVED_NAME_PAY, 0),
            ]),
        ));

        assert_noop!(
            PrivateEntity::apply_institution_governance_result(
                entitybase::InstitutionGovernanceResult {
                    institution_code: code,
                    cid_number: cid_number.to_vec(),
                    proposal_id: 52,
                    role_mutations: vec![InstitutionRoleMutation::Create {
                        role_name: entitybase::roles::ROLE_NAME_LEGAL_REPRESENTATIVE.to_vec(),
                        term_required: false,
                        seats: 3,
                        permissions: vec![entitybase::RolePermissionSpec {
                            business_action_id: entitybase::BusinessActionId {
                                module_tag: b"pri-mgmt".to_vec(),
                                action_code: 3,
                            },
                            operation: RolePermissionOperation::Propose,
                        }],
                        assignments: vec![],
                    }],
                    assignment_changes: vec![],
                    legal_representative_change: None,
                    result_source_ref: b"proposal-52".to_vec(),
                }
            ),
            Error::<Test>::DuplicateRoleName
        );

        let lr_code = entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec();
        use entitybase::institution_governance::InstitutionAppointment;
        pallet::InstitutionRegistrarByCid::<Test>::insert(
            &cid_number,
            pallet::CidNumberOf::<Test>::try_from(b"GD001-FRG00-000000001-2026".to_vec()).unwrap(),
        );
        let change = InstitutionLegalRepresentativeChange::Set {
            family_name: "张".as_bytes().to_vec(),
            given_name: "三".as_bytes().to_vec(),
            person_cid: fixture_person(&admin(1), "CTZN").to_vec(),
        };
        assert_ok!(PrivateEntity::appoint_representative(&cid_number, change, [1; 32]));
        assert_eq!(
            pallet::InstitutionRoleAssignments::<Test>::get(
                &cid_number,
                crate::RoleCodeOf::try_from(lr_code.clone()).expect("LR code fits"),
            )
            .len(),
            1
        );
        assert_noop!(
            PrivateEntity::apply_institution_governance_result(
                entitybase::InstitutionGovernanceResult {
                    institution_code: code,
                    cid_number: cid_number.to_vec(),
                    proposal_id: 54,
                    role_mutations: vec![],
                    assignment_changes: vec![],
                    legal_representative_change: Some(InstitutionLegalRepresentativeChange::Clear),
                    result_source_ref: b"proposal-54".to_vec(),
                }
            ),
            Error::<Test>::RegistrationRoleChangeDenied
        );
        assert_ok!(PrivateEntity::appoint_representative(
            &cid_number,
            InstitutionLegalRepresentativeChange::Clear,
            [1; 32],
        ));
        assert!(pallet::Institutions::<Test>::get(&cid_number)
            .unwrap()
            .legal_representative
            .is_none());
        let role: crate::RoleCodeOf = lr_code.try_into().expect("LR code fits");
        assert!(pallet::InstitutionRoleAssignments::<Test>::get(&cid_number, &role).is_empty());
        assert_eq!(
            pallet::InstitutionRoles::<Test>::get(&cid_number, &role)
                .unwrap()
                .seats,
            1
        );
        let read =
            InstitutionAppointment::Representative(InstitutionLegalRepresentativeChange::Clear);
        assert!(PrivateEntity::appointment_state_hash(&cid_number, &read).is_some());
    });
}


#[test]
fn operation_phase_requires_complete_legal_representative() {
    new_test_ext().execute_with(|| {
        use entitybase::InstitutionLegalRepresentativeChange::Set;
        let cid = generated_cid("private-lr-operation", "SFLP");
        assert_ok!(create_institution(
            cid.clone(),
            code_bytes("SFLP"),
            initial_accounts(&[
                (crate::RESERVED_NAME_MAIN, 0),
                (crate::RESERVED_NAME_PAY, 0)
            ])
        ));
        set_operation_phase(true);
        let person = fixture_person(&admin(1), "CTZN").to_vec();
        let change = |name: Vec<u8>, person_cid| Set {
            family_name: name,
            given_name: "三".as_bytes().to_vec(),
            person_cid,
        };
        assert_noop!(
            PrivateEntity::appoint_representative(&cid, change(vec![], person.clone()), [1; 32]),
            Error::<Test>::EmptyLegalRepresentativeName
        );
        assert_noop!(
            PrivateEntity::appoint_representative(&cid, change("张".as_bytes().to_vec(), vec![]), [1; 32]),
            Error::<Test>::InvalidAssignmentPerson
        );
        assert_ok!(PrivateEntity::appoint_representative(
            &cid,
            change("张".as_bytes().to_vec(), person),
            [1; 32],
        ));
    });
}

#[test]
fn private_self_appointment_requires_system_management() {
    use entitybase::institution_governance::{AppointmentRequest, InstitutionAppointment};
    use entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN;
    new_test_ext().execute_with(|| {
        let (cid, _) = policy_fixture("private-self-appointment");
        configuration_signers(&cid);
        assert_ok!(PrivateEntity::appoint_representative(
            &cid, entitybase::InstitutionLegalRepresentativeChange::Clear, [2; 32],
        ));
        let replacement = fixture_person(&admin(5), "CTZN");
        let change = entitybase::InstitutionLegalRepresentativeChange::Set {
            family_name: b"Li".to_vec(), given_name: b"Jing".to_vec(), person_cid: replacement.to_vec(),
        };
        let role = crate::RoleCodeOf::try_from(ADMIN.to_vec()).unwrap();
        assert_noop!(PrivateEntity::appoint_institution(
            RuntimeOrigin::signed(admin(1)), cid.clone(), cid.clone(), role,
            AppointmentRequest { change: InstitutionAppointment::Representative(change.clone()), expected: [0;32], expires_at: u64::MAX },
            vec![],
        ), Error::<Test>::RegistryAuthorityDenied);
        assert_ok!(PrivateEntity::apply_system_appointment(admin(1), cid.clone(), entitybase::appointments::SystemAppointment::Representative(change)));
        assert_eq!(pallet::Institutions::<Test>::get(cid).unwrap().legal_representative.unwrap().person_cid, replacement);
    });
}
