//! 机构归属与业务范围 / Institution ownership and scope

use super::*;

#[test]
fn private_registration_change_keeps_cid_and_commits_name_area_and_registrar_together() {
    use entitybase::{InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
        institution_name::{TradeArea, TradeName, trade_full_name_at},
        roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR}};
    use frame_support::{traits::Hooks, weights::Weight};
    use privateentity::{InstitutionRegistrarByCid, Institutions, RegistrationChange};

    new_test_ext().execute_with(|| {
        let (_, registrar, source, role) = setup_frg_citizen_identity_admin();
        let cid = test_cid_number(&real_cid_number("private-registration-change", "SFLP", "1"));
        let initial_area = genesis::cid::number::parse_cid_number_parts_bytes(&cid).unwrap().r5;
        let initial_area: [u8; 5] = initial_area.as_bytes().try_into().unwrap();
        let area = if initial_area == *b"GD001" { *b"GZ018" } else { *b"GD001" };
        let destination = test_cid_number(genesis::cid::official::city_registry_cid(&area).unwrap().as_bytes());
        let name = |value: &[u8]| privateentity::AccountNameOf::<Runtime>::try_from(value.to_vec()).unwrap();
        PrivateEntity::store_default_legal_representative_role(&cid).unwrap();
        let mut signers = Vec::new();
        for (index, code) in [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR].into_iter().enumerate() {
            let pair = sr25519::Pair::from_string(&format!("//registration-change-{index}"), None).unwrap();
            let main = AccountId::new(pair.public().0);
            let person = fixture_person(&main, "CTZN");
            let [first, second] = cid_backup_pairs(&main);
            let backups = [AccountId::new(first.public().0), AccountId::new(second.public().0)];
            identity::BackupAccountsByCid::<Runtime>::insert(&person, &backups);
            for wallet in &backups {
                identity::CidByAccountId::<Runtime>::insert(wallet, &person);
            }
            let role = privateentity::RoleCodeOf::try_from(code.to_vec()).unwrap();
            let rows: privateentity::roles::RoleAssignmentsOf<Runtime> = vec![InstitutionAssignment {
                cid_number: cid.clone(), person_cid: person.clone(), role_code: role.clone(), term_start: 0, term_end: 0,
                assignment_source: InstitutionAssignmentSource::Genesis,
                assignment_source_ref: Default::default(), assignment_status: InstitutionAssignmentStatus::Active,
            }].try_into().unwrap();
            PrivateEntity::put_role_assignments(&cid, &role, rows);
            signers.push((person, role, [pair, first, second]));
        }
        let trade = TradeName::unregistered(TradeArea::City, "样本登记变更".as_bytes()).unwrap();
        let full = trade_full_name_at(&initial_area, b"SFLP", &trade).unwrap();
        Institutions::<Runtime>::insert(&cid, privateentity::InstitutionInfoOf::<Runtime> {
            full_name: name(full.as_bytes()), short_name: name(b"Fixture"),
            full_name_zh: name(full.as_bytes()), short_name_zh: name(b"Fixture"),
            full_name_en: name(full.as_bytes()), short_name_en: name(b"Fixture"),
            town_code: Default::default(),
            legal_representative: Some(entitybase::LegalRepresentative {
                family_name: Default::default(), given_name: Default::default(), person_cid: signers[0].0.clone(),
            }),
            institution_code: *b"SFLP", created_at: 1,
        });
        privateentity::InstitutionTradeNames::<Runtime>::insert(&cid, &trade);
        privateentity::InstitutionNameIndex::<Runtime>::put(entitybase::institution_name::IndexProgress {
            cursor: None, ready: true,
        });
        InstitutionRegistrarByCid::<Runtime>::insert(&cid, &source);
        // 模拟升级时已有主体，链上回填从 CID 写出初始的现行注册地。
        privateentity::InstitutionAreaBackfill::<Runtime>::put((false, None::<privateentity::CidNumberOf<Runtime>>));
        let read_registration = || {
            use codec::{DecodeAll, Encode};
            let bytes = crate::apis::api::dispatch("InstitutionApi_private_registration", &cid.encode()).unwrap();
            Option::<(privateentity::InstitutionAreaStatus, Vec<u8>, Option<[u8; 32]>)>::
                decode_all(&mut bytes.as_slice()).unwrap()
        };
        assert_eq!(PrivateEntity::registration_area(&cid), None);
        assert_eq!(read_registration(), Some((privateentity::InstitutionAreaStatus::Pending, source.to_vec(), None)));
        <PrivateEntity as Hooks<BlockNumber>>::on_idle(1, Weight::MAX);
        assert_eq!(PrivateEntity::registration_area(&cid), Some(initial_area));
        privateentity::InstitutionAreas::<Runtime>::mutate(&cid, |area| area.as_mut().unwrap().area = None);
        let review = PrivateEntity::registration_change_state(&cid).unwrap();
        assert_eq!(read_registration(), Some((privateentity::InstitutionAreaStatus::Unverified, source.to_vec(), Some(review))));
        let account = PrivateEntity::derive_institution_account(&cid, genesis::accounts::RESERVED_NAME_MAIN).unwrap();

        for (_, subject_role, wallets) in &signers {
            for pair in wallets {
                let signer = AccountId::new(pair.public().0);
                let change = RegistrationChange {
                    registrar: source.clone(), area: initial_area, names: None, trade: None,
                    signer_binding: Identity::wallet_binding_state(&signer).unwrap(),
                    signer, role: subject_role.clone(),
                    expected: PrivateEntity::registration_change_state(&cid).unwrap(),
                    expires_at: cid_authorization_expires_at(),
                };
                let signature = pair.sign(&change.authorization(&System::block_hash(0), &cid, &source));
                assert_ok!(PrivateEntity::update_institution(
                    RuntimeOrigin::signed(registrar.clone()), cid.clone(), source.clone(), role.clone(),
                    change, signature.0.to_vec().try_into().unwrap(),
                ));
            }
        }
        assert_eq!(read_registration().unwrap().0, privateentity::InstitutionAreaStatus::Ready(initial_area));

        let (holder_cid, subject_role, wallets) = &signers[1];
        let holder = &wallets[2];
        let signer = AccountId::new(holder.public().0);
        let new_trade = TradeName::unregistered(TradeArea::City, "样本迁址改名".as_bytes()).unwrap();
        let full = trade_full_name_at(&area, b"SFLP", &new_trade).unwrap();
        let mut change = RegistrationChange {
            registrar: destination.clone(), area, names: Some(core::array::from_fn(|index| {
                if index % 2 == 0 { name(full.as_bytes()) } else { name(b"New") }
            })), trade: Some(new_trade.clone()), signer: signer.clone(), role: subject_role.clone(),
            signer_binding: Identity::wallet_binding_state(&signer).unwrap(),
            expected: PrivateEntity::registration_change_state(&cid).unwrap(),
            expires_at: cid_authorization_expires_at(),
        };
        let send = |change: RegistrationChange<_, _, _>| {
            let signature = holder.sign(&change.authorization(&System::block_hash(0), &cid, &source));
            PrivateEntity::update_institution(RuntimeOrigin::signed(registrar.clone()), cid.clone(), source.clone(),
                role.clone(), change, signature.0.to_vec().try_into().unwrap())
        };
        let stale = change.clone();
        let old_signature = holder.sign(&stale.authorization(&System::block_hash(0), &cid, &source));
        let replacement = sr25519::Pair::from_string("//private-registration-backup-replacement", None).unwrap();
        super::citizens::rebind_fixture_wallet(holder_cid, identity::CidSlot::Second, holder, &replacement);
        super::citizens::rebind_fixture_wallet(holder_cid, identity::CidSlot::Second, &replacement, holder);
        assert_eq!(Identity::person_cid(&signer).as_ref(), Some(holder_cid));
        assert_noop!(PrivateEntity::update_institution(
            RuntimeOrigin::signed(registrar.clone()), cid.clone(), source.clone(), role.clone(),
            stale, old_signature.0.to_vec().try_into().unwrap(),
        ), privateentity::Error::<Runtime>::InvalidRegistrationApproval);
        change.signer_binding = Identity::wallet_binding_state(&signer).unwrap();
        let valid = change.clone();
        let mut wrong_role = valid.clone();
        wrong_role.role = entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR.to_vec().try_into().unwrap();
        change.names.as_mut().unwrap()[1] = name(b" invalid ");
        let state = PrivateEntity::registration_change_state(&cid);
        assert_noop!(send(wrong_role), privateentity::Error::<Runtime>::InvalidRegistrationApproval);
        assert_noop!(send(change), privateentity::Error::<Runtime>::EmptyAccountName);
        assert_eq!(PrivateEntity::registration_change_state(&cid), state);
        assert_eq!(privateentity::InstitutionTradeNames::<Runtime>::get(&cid), Some(trade));
        assert_ok!(send(valid.clone()));
        assert_eq!(InstitutionRegistrarByCid::<Runtime>::get(&cid), Some(destination.clone()));
        assert_eq!(PrivateEntity::registration_area(&cid), Some(area));
        assert_eq!(Institutions::<Runtime>::get(&cid).unwrap().full_name.as_slice(), full.as_bytes());
        assert_eq!(privateentity::InstitutionTradeNames::<Runtime>::get(&cid), Some(new_trade));
        assert_eq!(PrivateEntity::derive_institution_account(&cid, genesis::accounts::RESERVED_NAME_MAIN).unwrap().0, account.0);
        assert_noop!(send(valid), privateentity::Error::<Runtime>::RegistryAuthorityDenied);

        let officer = AccountId::new([0x65; 32]);
        let commissioner = entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER;
        let commissioner_role = publicentity::RoleCodeOf::try_from(commissioner.to_vec()).unwrap();
        fixture_public_role_people(&destination, commissioner, core::slice::from_ref(&officer));
        publicentity::InstitutionRoles::<Runtime>::insert(&destination, &commissioner_role, entitybase::InstitutionRole {
            cid_number: destination.clone(), role_code: commissioner_role.clone(),
            role_name: name(entitybase::roles::CITY_REGISTRY_COMMISSIONER.role_name.as_bytes()),
            term_required: false, role_status: entitybase::InstitutionRoleStatus::Active, seats: 8,
        });
        let appointment = entitybase::institution_governance::InstitutionAppointment::Administrator {
            previous: None, person: Some(signers[0].0.to_vec()),
        };
        assert!(PrivateEntity::appointment_signers(&officer, &cid, &destination, &commissioner_role, &appointment).is_some());
        assert!(PrivateEntity::appointment_signers(&registrar, &cid, &source, &role, &appointment).is_none());
    });
}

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
            expected: crate::Manage::governance_state(&city).unwrap().hash,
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
        assert_ok!(crate::Manage::lr_administrators(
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
        for business_role in [LR, ADMIN] {
            assert!(RuntimeCitizenIdentityAuthority::can_manage_voting_identity(
                &wallets[0], &city, business_role, b"NX", b"013",
                identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY,
            ));
            assert!(!RuntimeCitizenIdentityAuthority::can_manage_voting_identity(
                &wallets[0], &city, business_role, b"NX", b"014",
                identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY,
            ));
            assert!(RuntimeCitizenIdentityAuthority::can_manage_voting_identity(
                &wallets[0], &federal, business_role, b"GD", b"001",
                identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY,
            ));
            assert!(!RuntimeCitizenIdentityAuthority::can_manage_anonymous_cid(
                &officer, &federal, business_role, ACTION_OCCUPY_CID,
            ));
            assert!(RuntimeCitizenIdentityAuthority::can_manage_anonymous_cid(
                &wallets[0], &city, business_role, ACTION_OCCUPY_CID,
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

#[test]
fn self_registration_names_follow_the_cid_without_requiring_an_identity_stage() {
    use privateentity::self_registration::Identity as _;
    new_test_ext().execute_with(|| {
        for (index, kind, real_name, voting, candidate) in [
            (11, "NATP", false, false, false),
            (12, "NATP", true, false, false),
            (13, "CTZN", false, false, false),
            (14, "CTZN", true, false, false),
            (15, "CTZN", false, true, false),
            (16, "CTZN", false, true, true),
        ] {
            let wallet = AccountId::new([index; 32]);
            let person_cid = if voting { fixture_candidate(&wallet) } else { fixture_person(&wallet, kind) };
            if !candidate {
                identity::CandidateIdentityByCid::<Runtime>::remove(&person_cid);
            }
            if real_name {
                identity::RealNameIdentityByCid::<Runtime>::insert(&person_cid, [7; 32]);
            }
            let mut representative = entitybase::LegalRepresentative {
                family_name: b"Fixture".to_vec().try_into().unwrap(),
                given_name: b"Candidate".to_vec().try_into().unwrap(),
                person_cid,
            };
            assert_eq!(crate::configs::RuntimeSelfRegistrationIdentity::eligible_name(&representative), candidate);
            representative.given_name = b"Forged".to_vec().try_into().unwrap();
            assert!(!crate::configs::RuntimeSelfRegistrationIdentity::eligible_name(&representative));
            representative.given_name = Default::default();
            assert!(!crate::configs::RuntimeSelfRegistrationIdentity::eligible_name(&representative));
            representative.family_name = Default::default();
            assert_eq!(crate::configs::RuntimeSelfRegistrationIdentity::eligible_name(&representative), !candidate);
        }
    });
}

fn sign_registration(
    who: &AccountId,
    cid: &privateentity::CidNumberOf<Runtime>,
    registration: &mut privateentity::self_registration::RegistrationOf<Runtime>,
    representative_seed: Option<[u8; 32]>,
    administrator_count: usize,
) {
    let mut seeds = [[0x71; 32], [0x72; 32], [0x73; 32], [0x74; 32]];
    if let Some(seed) = representative_seed {
        seeds[0] = seed;
    }
    sign_registration_with_administrators(who, cid, registration, &seeds[..administrator_count]);
}

fn sign_registration_with_administrators(
    who: &AccountId,
    cid: &privateentity::CidNumberOf<Runtime>,
    registration: &mut privateentity::self_registration::RegistrationOf<Runtime>,
    seeds: &[[u8; 32]],
) {
    use privateentity::self_registration::{Administrator, approval_message, approval_payload};
    registration.administrators = seeds.iter().map(|seed| {
        let wallet = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(seed)));
        Administrator { cid: fixture_person(&wallet, "NATP"), wallet, signature: Default::default() }
    }).collect::<Vec<_>>().try_into().unwrap();
    let payload = approval_payload(&System::block_hash(0), cid, who, registration);
    for (index, (administrator, seed)) in registration.administrators.iter_mut().zip(seeds).enumerate() {
        let signature = crate::mldsa::sign(seed, &approval_message(&payload, index as u32)).unwrap();
        administrator.signature = crate::mldsa::encode_pq_signature(&crate::mldsa::public_key(seed), &signature).try_into().unwrap();
    }
}

#[test]
fn private_self_registration_accepts_all_six_identity_stages_in_each_role() {
    use entitybase::InstitutionMultisigQuery;
    new_test_ext().execute_with(|| {
        let seeds: [[u8; 32]; 6] = core::array::from_fn(|index| [0xd0 + index as u8; 32]);
        let wallets = seeds.map(|seed| AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&seed))));
        let people = fixture_private_registration_people(&wallets);
        let ready = entitybase::institution_name::IndexProgress { cursor: None, ready: true };
        publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
        privateentity::InstitutionNameIndex::<Runtime>::put(ready);
        let system_role = privateentity::roles::RoleCodeOf::truncate_from(
            entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec(),
        );

        for (index, (wallet, person)) in wallets.iter().zip(&people).enumerate() {
            let administrators = [(index + 1) % people.len(), (index + 2) % people.len()];
            let trade_name = alloc::format!("AutonomousRoster{index}");
            let cid = test_cid_number(&real_cid_number(&trade_name, "SFLP", "1"));
            let parts = genesis::cid::number::parse_cid_number_parts_bytes(&cid).unwrap();
            let registrar = test_cid_number(genesis::cid::official::city_registry_cid(parts.r5.as_bytes()).unwrap().as_bytes());
            let recipient = RuntimeInstitutionQuery::lookup_institution_account(&registrar, genesis::accounts::RESERVED_NAME_PAY).unwrap();
            let trade = entitybase::institution_name::TradeName::unregistered(
                entitybase::institution_name::TradeArea::City, trade_name.as_bytes(),
            ).unwrap();
            let chain_name = identity::CandidateIdentityByCid::<Runtime>::get(person);
            let family = chain_name.as_ref().map_or(&[][..], |name| name.family_name.as_slice());
            let given = chain_name.as_ref().map_or(&[][..], |name| name.given_name.as_slice());
            let mut registration = privateentity::self_registration::Registration {
                names: trade.full_names(&cid).unwrap().map(|name| name.try_into().unwrap()),
                parent_cid: None,
                representative: entitybase::LegalRepresentative {
                    family_name: family.to_vec().try_into().unwrap(),
                    given_name: given.to_vec().try_into().unwrap(),
                    person_cid: person.clone(),
                },
                expires_at: Timestamp::get() / 1000 + 60,
                administrators: Default::default(),
                recipient: *recipient.as_ref(),
                trade_name: Some(trade),
            };
            sign_registration_with_administrators(wallet, &cid, &mut registration, &administrators.map(|seat| seeds[seat]));
            let _ = Balances::deposit_creating(wallet, 20_000 + EXISTENTIAL_DEPOSIT);
            let payer_before = Balances::free_balance(wallet);
            let recipient_before = Balances::free_balance(&recipient);
            assert_ok!(PrivateEntity::self_registration(RuntimeOrigin::signed(wallet.clone()), cid.clone(), registration));
            let representative = PrivateEntity::institution_of(&cid).unwrap().legal_representative.unwrap();
            assert_eq!(&representative.person_cid, person);
            assert_eq!(representative.family_name.as_slice(), family);
            assert_eq!(representative.given_name.as_slice(), given);
            let assignments = PrivateEntity::institution_role_assignments(&cid, &system_role);
            assert_eq!(assignments.iter().map(|row| row.person_cid.clone()).collect::<Vec<_>>(), administrators.map(|seat| people[seat].clone()));
            assert_eq!(Balances::free_balance(wallet), payer_before - 10_010);
            assert_eq!(Balances::free_balance(&recipient), recipient_before + 10_000);
        }
    });
}

#[test]
fn self_registration_routes_the_fee_and_records_the_canonical_city_registry() {
    use onchain::CallFeeRoute as _;
    use entitybase::InstitutionMultisigQuery;
    new_test_ext().execute_with(|| {
        let who = AccountId::new([27; 32]);
        let person_cid = fixture_person(&who, "CTZN");
        let cid_number = test_cid_number(&real_cid_number("autonomous-private-registry", "SFLP", "1"));
        let parts = genesis::cid::number::parse_cid_number_parts_bytes(&cid_number).unwrap();
        let registrar = genesis::cid::official::city_registry_cid(parts.r5.as_bytes()).unwrap();
        let registrar = test_cid_number(registrar.as_bytes());
        assert!(publicentity::Institutions::<Runtime>::contains_key(&registrar));
        let recipient = crate::configs::RuntimeInstitutionQuery::lookup_institution_account(&registrar, genesis::accounts::RESERVED_NAME_PAY).unwrap();
        let ready = entitybase::institution_name::IndexProgress { cursor: None, ready: true };
        publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
        privateentity::InstitutionNameIndex::<Runtime>::put(ready);
        let mut registration = privateentity::self_registration::Registration {
            trade_name: None,
            recipient: *recipient.as_ref(),
            names: [b"Autonomous full".as_slice(), b"Autonomous", b"Local full", b"Local", b"English full", b"English"]
                .map(|n| n.to_vec().try_into().unwrap()),
            parent_cid: None,
            representative: entitybase::LegalRepresentative {
                family_name: Default::default(),
                given_name: Default::default(),
                person_cid: person_cid.clone(),
            },
            expires_at: Timestamp::get() / 1000 + 60,
            administrators: Default::default(),
        };
        let trade = entitybase::institution_name::TradeName::unregistered(
            entitybase::institution_name::TradeArea::City, b"AutonomousFixture",
        ).unwrap();
        registration.names = trade.full_names(&cid_number).unwrap().map(|name| name.try_into().unwrap());
        registration.trade_name = Some(trade);
        sign_registration(&who, &cid_number, &mut registration, None, 2);
        assert_eq!(registration.administrators.len(), 2);
        let call = RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
            cid_number: cid_number.clone(), registration: registration.clone(),
        });
        assert!(matches!(
            RuntimeFeeRouter::fee_route(&who, &call),
            genesis::core_const::FeeRoute::Onchain {
                fee_amount, payer_account_id, timing: genesis::core_const::FeeTiming::Execution,
            } if payer_account_id == who && fee_amount == 10
        ));
        let _ = Balances::deposit_creating(&who, 10_009);
        let before = Balances::free_balance(&who);
        let previous = Balances::free_balance(&recipient);
        assert!(PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid_number.clone(), registration.clone()).is_err());
        assert_eq!(Balances::free_balance(&who), before);
        assert_eq!(Balances::free_balance(&recipient), previous);
        assert!(!privateentity::Institutions::<Runtime>::contains_key(&cid_number));
        let _ = Balances::deposit_creating(&who, 20_000 + EXISTENTIAL_DEPOSIT);
        let before = Balances::free_balance(&who);
        let mut wrong = registration.clone();
        wrong.recipient = [55; 32];
        assert!(PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid_number.clone(), wrong).is_err());
        assert_eq!(Balances::free_balance(&who), before);
        assert_ok!(PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid_number.clone(), registration.clone()));
        assert_eq!(Balances::free_balance(&who), before - 10_010);
        assert_eq!(Balances::free_balance(&recipient), previous + 10_000);
        assert!(PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid_number.clone(), registration).is_err());
        assert_eq!(Balances::free_balance(&who), before - 10_010);
        assert_eq!(privateentity::InstitutionRegistrarByCid::<Runtime>::get(&cid_number), Some(registrar));
        assert_eq!(privateentity::SelfRegistrations::<Runtime>::get(&cid_number), Some(None));
        let representative = PrivateEntity::institution_of(&cid_number).unwrap().legal_representative.unwrap();
        assert_eq!(representative.person_cid, person_cid);
        assert!(representative.family_name.is_empty() && representative.given_name.is_empty());
    });
}

#[cfg(feature = "signing")]
#[test]
fn self_registration_v5_uses_main_and_both_backup_wallets_and_emits_receipts() {
    use codec::{DecodeAll, Encode};
    use genesis::cid::country::area::{AreaItem, for_each_area};
    use pallet_revive::evm::runtime::EthExtra;
    use privateentity::self_registration::Registration;
    use sp_runtime::traits::{Header as _, TransactionExtension};
    new_test_ext().execute_with(|| {
        let seeds = [[0x61u8; 32], [0x62; 32], [0x63; 32]];
        let wallets = seeds.map(|seed| AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&seed))));
        let person_cid = fixture_candidate(&wallets[0]);
        identity::BackupAccountsByCid::<Runtime>::insert(&person_cid, [wallets[1].clone(), wallets[2].clone()]);
        for wallet in &wallets[1..] {
            identity::CidByAccountId::<Runtime>::insert(wallet, &person_cid);
        }
        for wallet in &wallets {
            let _ = Balances::deposit_creating(wallet, 10_010 + EXISTENTIAL_DEPOSIT * 100);
        }
        let ready = entitybase::institution_name::IndexProgress { cursor: None, ready: true };
        publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
        privateentity::InstitutionNameIndex::<Runtime>::put(ready);
        let header = Header::new(2, Default::default(), Default::default(), Default::default(), Default::default());
        Executive::initialize_block(&header);
        Timestamp::set_timestamp(1_800_000_000_000);

        let representative = entitybase::LegalRepresentative {
            family_name: b"Fixture".to_vec().try_into().unwrap(), given_name: b"Candidate".to_vec().try_into().unwrap(),
            person_cid,
        };

        let first = test_cid_number(&real_cid_number("native-self-registration-first", "SFLP", "1"));
        let first_city = genesis::cid::number::parse_cid_number_parts_bytes(&first).unwrap().r5;
        let mut city = None;
        for_each_area(|area| match area {
            AreaItem::City(row) if city.is_none() => {
                let r5 = format!("{}{}", row.province_code, row.city_code);
                if r5 != first_city { city = Some(r5); }
            }
            _ => {}
        });
        let city = genesis::cid::country::area::city_area(city.expect("a second city is available").as_bytes()).unwrap();
        let mut hashes = Vec::new();
        let output = std::env::var_os("CITIZEN_REGISTRATION_RECEIPTS");
        let mut receipts = Vec::new();
        for (index, (seed, wallet)) in seeds.iter().zip(&wallets).enumerate() {
            let other_city = index != 0;
            let cid = if other_city {
                let seed = format!("native-self-registration-company-{index}");
                test_cid_number(genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput {
                    public_key: &seed, p1: "1", province_code: city.province_code, province_name: city.province_name,
                    city_code: city.city_code, city_name: city.city_name, year: 2026, institution: "SFGQ",
                }).unwrap().as_bytes())
            } else { first.clone() };
            let parts = genesis::cid::number::parse_cid_number_parts_bytes(&cid).unwrap();
            let registrar = test_cid_number(genesis::cid::official::city_registry_cid(parts.r5.as_bytes()).unwrap().as_bytes());
            let names = core::array::from_fn(|slot| format!("Autonomous isolated {index} {slot}").into_bytes().try_into().unwrap());
            use entitybase::InstitutionMultisigQuery;
            let recipient = crate::configs::RuntimeInstitutionQuery::lookup_institution_account(&registrar, genesis::accounts::RESERVED_NAME_PAY).unwrap();
            let mut registration = Registration {
                trade_name: None,
                recipient: *recipient.as_ref(),
                names, parent_cid: None, representative: representative.clone(),
                expires_at: Timestamp::get() / 1000 + 60, administrators: Default::default(),
            };
            let trade = entitybase::institution_name::TradeName::unregistered(
                entitybase::institution_name::TradeArea::City, format!("Autonomous{index}").as_bytes(),
            ).unwrap();
            registration.names = trade.full_names(&cid).unwrap().map(|name| name.try_into().unwrap());
            registration.trade_name = Some(trade);
            let administrator_count = if index == 0 { 2 } else { 4 };
            sign_registration(wallet, &cid, &mut registration, Some(*seed), administrator_count);
            assert_eq!(registration.administrators.len(), administrator_count);
            assert_eq!(registration.administrators[0].cid, registration.representative.person_cid);
            assert_eq!(&registration.administrators[0].wallet, wallet);
            let call = RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
                cid_number: cid.clone(), registration,
            });
            let mut checks: TxExtension = EthExtraImpl::get_eth_extension(0, 0);
            (checks.11).0 = Default::default();
            let implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
            let review = (call.clone(), checks.clone(), implicit).encode();
            let raw = crate::extrinsic::sign_transaction(seed, &review, false, &checks.encode(), &call.encode()).unwrap();
            let index = System::extrinsic_index().unwrap();
            let xt = UncheckedExtrinsic::decode_all(&mut raw.as_slice()).unwrap();
            assert_ok!(Executive::apply_extrinsic(xt), Ok(()));
            assert_eq!(privateentity::InstitutionRegistrarByCid::<Runtime>::get(&cid), Some(registrar.clone()));
            assert_eq!(privateentity::SelfRegistrations::<Runtime>::get(&cid), Some(None));
            assert!(System::events().iter().any(|record| record.phase == frame_system::Phase::ApplyExtrinsic(index)
                && matches!(&record.event, RuntimeEvent::PrivateEntity(privateentity::Event::InstitutionSelfRegistered {
                    cid_number, registrar_cid_number, parent_cid, submitter,
                }) if cid_number == &cid && registrar_cid_number == &registrar && parent_cid.is_none() && submitter == wallet)));
            let hash = sp_io::hashing::blake2_256(&raw);
            hashes.push(hash);
            if output.is_some() {
                receipts.push(serde_json::json!({
                    "raw": hex::encode(raw), "hash": hash,
                    "institution_cid": std::str::from_utf8(&cid).unwrap(),
                    "registrar_cid": std::str::from_utf8(&registrar).unwrap(),
                    "parent_cid": null,
                    "signer": <AccountId as AsRef<[u8; 32]>>::as_ref(wallet),
                }));
            }
        }
        assert_eq!(hashes.iter().collect::<std::collections::BTreeSet<_>>().len(), 3);
        let sealed = Executive::finalize_block();
        assert_eq!(*sealed.number(), 2);
        assert_ne!(sealed.hash(), Default::default());
        if let Some(output) = output {
            // 仅把隔离区块的公开回执交给宿主恢复验收复用。
            // Pass public receipts from this isolated block to the host recovery test.
            std::fs::write(output, serde_json::to_vec(&serde_json::json!({
                "block_hash": sealed.hash().0, "receipts": receipts,
            })).unwrap()).unwrap();
        }
    });
}
