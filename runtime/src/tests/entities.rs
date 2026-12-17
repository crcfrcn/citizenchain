//! 机构归属与业务范围 / Institution ownership and scope

use super::*;

#[test]
fn city_registry_main_account_can_receive_before_qualifying_and_spend_afterwards() {
    use entitybase::InstitutionMultisigQuery;
    use genesis::accounts::{RESERVED_NAME_MAIN, RESERVED_NAME_PAY};

    new_test_ext().execute_with(|| {
        let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
        let main = RuntimeInstitutionQuery::lookup_institution_account(&cid, RESERVED_NAME_MAIN)
            .expect("city registry genesis main account");
        let fee = RuntimeInstitutionQuery::lookup_institution_account(&cid, RESERVED_NAME_PAY)
            .expect("city registry genesis Citizen Pay account");
        let payer = AccountId::new([173; 32]);
        let amount = EXISTENTIAL_DEPOSIT * 2;
        let _ = Balances::deposit_creating(&payer, amount * 4);
        let action = InstitutionAssetAction::MultisigTransferExecute;

        let before = Balances::free_balance(&main);
        assert_ok!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(payer.clone()),
            main.clone(),
            amount,
            Default::default(),
        ));
        assert_eq!(Balances::free_balance(&main), before + amount);
        assert!(!RuntimeInstitutionAsset::can_spend(&fee, action));
        assert_noop!(
            Multisig::start_payment(
                RuntimeOrigin::signed(payer.clone()),
                entitybase::payment::InstitutionPayment {
                    kind: entitybase::payment::InstitutionPaymentKind::Native,
                    institution: cid.clone(), source: main.clone(), recipient: payer,
                    amount, remark: Default::default(),
                },
            ),
            multisig::Error::<Runtime>::UnauthorizedAdmin
        );

        identity::CityRegistryProgress::<Runtime>::mutate(&cid, |progress| {
            progress.registered = 1_001;
            progress.rank = Some(1);
        });
        assert!(RuntimeInstitutionAsset::can_spend(&main, action));
    });
}

#[test]
fn creg_capability_requires_one_existing_public_entity() {
    use entitybase::{
        business_action::*, BusinessActionId, InstitutionCapabilityPolicy, RolePermissionOperation,
    };
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
        let action = BusinessActionId {
            module_tag: MODULE_CITIZEN_IDENTITY.to_vec(),
            action_code: ACTION_REGISTER_VOTING_IDENTITY,
        };
        assert!(RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Vote
        ));
        let info = publicentity::Institutions::<Runtime>::get(&cid).unwrap();
        privateentity::Institutions::<Runtime>::insert(&cid, info);
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
        publicentity::Institutions::<Runtime>::remove(&cid);
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
        privateentity::Institutions::<Runtime>::remove(&cid);
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
    });
}

#[test]
fn creg_commissioner_business_uses_effective_appointment_and_local_scope() {
    use entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER;
    use entitybase::{business_action::*, RegistryAuthority};
    use identity::CitizenIdentityAuthority;
    new_test_ext().execute_with(|| {
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        let (registrar_pair, registrar, federal, federal_role) = setup_frg_citizen_identity_admin();
        publicentity::InstitutionRolePermissions::<Runtime>::remove(&federal, &federal_role);
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&city, &federal);
        let officer = AccountId::new([61; 32]);
        let person_cid = fixture_candidate(&officer);
        let role: publicentity::RoleCodeOf = ROLE_CODE_CITY_REGISTRY_COMMISSIONER
            .to_vec()
            .try_into()
            .unwrap();
        let scope = |p, c, level, action| {
            RuntimeCitizenIdentityAuthority::can_manage_voting_identity(
                &officer, &city, &role, p, c, level, action,
            )
        };
        assert!(!scope(
            b"NX",
            b"013",
            identity::CitizenIdentityLevel::Voting,
            ACTION_REGISTER_VOTING_IDENTITY
        ));
        use entitybase::institution_governance::{
            AppointmentRequest, ConfigurationSigner, InstitutionAppointment, RoleApproval,
        };
        use entitybase::roles::{
            ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN,
        };
        use sp_core::Pair as _;
        let pairs: Vec<_> = (51..=54)
            .map(|index| sp_core::sr25519::Pair::from_seed(&[index; 32]))
            .collect();
        let wallets: Vec<_> = pairs
            .iter()
            .map(|pair| AccountId::new(pair.public().0))
            .collect();
        let people: Vec<_> = wallets.iter().map(fixture_candidate).collect();
        fixture_public_role_people(&federal, LR, &wallets[..1]);
        fixture_public_role_people(&federal, ADMIN, &wallets);
        publicentity::Institutions::<Runtime>::mutate(&federal, |info| {
            info.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                family_name: b"Test".to_vec().try_into().unwrap(),
                given_name: b"Registrar".to_vec().try_into().unwrap(),
                person_cid: people[0].clone(),
            });
        });
        let representative = InstitutionAppointment::Representative(
            entitybase::InstitutionLegalRepresentativeChange::Set {
                person_cid: people[0].to_vec(),
                family_name: b"Test".to_vec(),
                given_name: b"Registrar".to_vec(),
            },
        );
        use entitybase::institution_governance::{federal_registry_appointment_message, appointment_review_hash};
        let registrar_person = fixture_candidate(&registrar);
        let submit_assignment = |change, enough| {
            let signers = PublicEntity::appointment_signers(
                &registrar, &city, &federal, &federal_role, &change,
            ).unwrap();
            let expected = appointment_review_hash(
                PublicEntity::appointment_state_hash(&city, &change).unwrap(), &federal, &signers,
            );
            let request = AppointmentRequest { change, expected, expires_at: u64::MAX };
            let approval = |role: &[u8], person: &[u8], actor: &AccountId, pair: &sp_core::sr25519::Pair| {
                let signature = pair.sign(&federal_registry_appointment_message(
                    &System::block_hash(0), &city, &request, role, person,
                )).0.to_vec();
                RoleApproval { role: role.to_vec(), signer: actor.clone(), signature }
            };
            let mut approvals = vec![approval(&federal_role, &registrar_person, &registrar, &registrar_pair)];
            if enough {
                approvals.push(approval(ADMIN, &people[0], &wallets[0], &pairs[0]));
            }
            PublicEntity::appoint_institution(
                RuntimeOrigin::signed(registrar.clone()), city.clone(), federal.clone(),
                federal_role.clone(), request, approvals,
            )
        };
        assert_noop!(submit_assignment(representative.clone(), false), publicentity::Error::<Runtime>::PermissionDenied);
        assert_ok!(submit_assignment(representative, true));
        for person in &people {
            assert_ok!(submit_assignment(InstitutionAppointment::Administrator {
                previous: None,
                person: Some(person.to_vec())
            }, true));
        }
        use entitybase::appointments::{system_appointment_message, CommissionerAppointment, SystemAppointment, SystemAppointmentRequest};
        use entitybase::configuration::GovernanceMode;
        let request = SystemAppointmentRequest {
            change: SystemAppointment::RegistryCommissioners(vec![CommissionerAppointment {
                person: person_cid.to_vec(), term_start: 1, term_end: u32::MAX,
            }]),
            expected: crate::manage::governance_state(&city).unwrap().hash,
            expires_at: u64::MAX,
        };
        let approvals = [(0, LR), (0, ADMIN), (1, ADMIN)]
            .into_iter()
            .map(|(index, role)| {
                let identity = ConfigurationSigner {
                    role: role.to_vec(),
                    person: people[index].to_vec(),
                };
                let message =
                    system_appointment_message(&System::block_hash(0), GovernanceMode::LrAdministrators, &city, &request, &identity);
                RoleApproval {
                    role: role.to_vec(),
                    signer: wallets[index].clone(),
                    signature: pairs[index].sign(&message).0.to_vec(),
                }
            })
            .collect();
        assert_ok!(crate::manage::lr_administrators(
            RuntimeOrigin::signed(wallets[0].clone()),
            city.clone(),
            LR.to_vec().try_into().unwrap(),
            request,
            approvals,
        ));
        assert!(publicentity::InstitutionRolePermissions::<Runtime>::get(&city, &role).is_empty());
        for (level, action) in [
            (
                identity::CitizenIdentityLevel::Voting,
                ACTION_REGISTER_VOTING_IDENTITY,
            ),
            (
                identity::CitizenIdentityLevel::Candidate,
                ACTION_UPGRADE_CANDIDATE_IDENTITY,
            ),
            (
                identity::CitizenIdentityLevel::RealName,
                ACTION_REGISTER_REAL_NAME_IDENTITY,
            ),
        ] {
            assert!(scope(b"NX", b"013", level, action));
            assert!(!scope(b"NX", b"014", level, action));
        }
        for action in [
            ACTION_OCCUPY_CID,
            ACTION_REGISTRAR_REBIND_CID,
            ACTION_REVOKE_CID,
        ] {
            assert!(RuntimeCitizenIdentityAuthority::can_manage_anonymous_cid(
                &officer, &city, &role, action
            ));
            assert!(!RuntimeCitizenIdentityAuthority::can_manage_anonymous_cid(
                &officer, &city, b"LR", action
            ));
        }
        let target_checksum =
            genesis::cid::number::checksum_char_m1("NX013CLEG0000000012026", false);
        let target = format!("NX013-CLEG{target_checksum}-000000001-2026");
        assert!(RuntimeRegistryAuthority::can_register_institution_origin(
            &officer,
            &city,
            &role,
            target.as_bytes(),
            *b"CLEG"
        ));
        let target_cid = test_cid_number(target.as_bytes());
        let mut target_record = PublicEntity::institution_of(&city).unwrap();
        target_record.institution_code = *b"CLEG";
        publicentity::Institutions::<Runtime>::insert(&target_cid, target_record);
        assert!(!RuntimeRegistryAuthority::registry_appointment_signers(
            &officer,
            &city,
            &role,
            &target_cid,
            *b"CLEG",
            None,
        ).is_some());
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&target_cid, &federal);
        assert!(!RuntimeRegistryAuthority::registry_appointment_signers(
            &officer,
            &city,
            &role,
            &target_cid,
            *b"CLEG",
            Some(federal.as_slice()),
        ).is_some());
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&target_cid, &city);
        assert!(RuntimeRegistryAuthority::registry_appointment_signers(
            &officer,
            &city,
            &role,
            &target_cid,
            *b"CLEG",
            Some(city.as_slice()),
        ).is_some());
        assert!(!RuntimeRegistryAuthority::can_register_institution_origin(
            &officer, &city, &role, &city, *b"CREG"
        ));
        publicentity::InstitutionRoleAssignments::<Runtime>::mutate(&city, &role, |rows| {
            rows[0].term_end = 1
        });
        assert!(!scope(
            b"NX",
            b"013",
            identity::CitizenIdentityLevel::Voting,
            ACTION_REGISTER_VOTING_IDENTITY
        ));
    });
}
