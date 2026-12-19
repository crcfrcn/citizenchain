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

#[test]
fn self_registration_accepts_each_identity_path_and_rejects_a_forged_name() {
    use privateentity::self_registration::{name_message, Identity as _, NameProof};

    new_test_ext().execute_with(|| {
        let (pair, signer, registrar, role) = setup_frg_citizen_identity_admin();
        for (index, kind, real_name, voting, candidate) in [
            (11, "NATP", true, false, false),
            (12, "CTZN", true, false, false),
            (13, "CTZN", false, true, false),
            (14, "CTZN", false, false, true),
            (15, "CTZN", false, false, false),
            (16, "NATP", false, true, false),
        ] {
            let wallet = AccountId::new([index; 32]);
            let person_cid = if candidate {
                let cid = fixture_candidate(&wallet);
                identity::VotingIdentityByCid::<Runtime>::remove(&cid);
                cid
            } else {
                fixture_person(&wallet, kind)
            };
            identity::CidRegistry::<Runtime>::mutate(&person_cid, |row| {
                row.as_mut().unwrap().registrar_cid_number = registrar.clone();
            });
            if real_name {
                identity::RealNameIdentityByCid::<Runtime>::insert(&person_cid, [7; 32]);
            }
            if voting {
                identity::VotingIdentityByCid::<Runtime>::insert(&person_cid, identity::VotingIdentity {
                    passport_valid_from: 20260101,
                    passport_valid_until: 20300101,
                    citizen_status: identity::CitizenStatus::Normal,
                    residence_province_code: Default::default(),
                    residence_city_code: Default::default(),
                    residence_town_code: Default::default(),
                    updated_at: 1,
                });
            }
            let mut representative = entitybase::LegalRepresentative {
                family_name: b"Fixture".to_vec().try_into().unwrap(),
                given_name: b"Candidate".to_vec().try_into().unwrap(),
                person_cid,
            };
            let mut proof = NameProof {
                registrar_cid: registrar.clone(), role: role.clone(),
                signer: signer.clone(), expires_at: Timestamp::get() / 1000 + 60,
                signature: Default::default(),
            };
            let anchor = if real_name { [7; 32] } else { [0; 32] };
            let digest = name_message(&System::block_hash(0u32), &anchor, &representative, &proof);
            proof.signature = pair.sign(&digest).0.to_vec().try_into().unwrap();
            let proof_option = (!candidate).then_some(&proof);
            assert_eq!(
                crate::configs::RuntimeSelfRegistrationIdentity::eligible_name(&representative, proof_option),
                index <= 14,
                "identity fixture {index}",
            );
            representative.given_name = b"Forged".to_vec().try_into().unwrap();
            assert!(!crate::configs::RuntimeSelfRegistrationIdentity::eligible_name(&representative, proof_option));
            if index <= 13 {
                representative.given_name = b"Candidate".to_vec().try_into().unwrap();
                proof.expires_at = Timestamp::get() / 1000;
                let digest = name_message(&System::block_hash(0u32), &anchor, &representative, &proof);
                proof.signature = pair.sign(&digest).0.to_vec().try_into().unwrap();
                assert!(!crate::configs::RuntimeSelfRegistrationIdentity::eligible_name(&representative, Some(&proof)));
            }
        }
    });
}

#[test]
fn self_registration_routes_the_fee_and_records_the_canonical_city_registry() {
    use onchain::CallFeeRoute as _;
    new_test_ext().execute_with(|| {
        let who = AccountId::new([27; 32]);
        let person_cid = fixture_candidate(&who);
        let cid_number = test_cid_number(&real_cid_number("autonomous-private-registry", "SFLP", "1"));
        let parts = genesis::cid::number::parse_cid_number_parts_bytes(&cid_number).unwrap();
        let registrar = genesis::cid::official::city_registry_cid(parts.r5.as_bytes()).unwrap();
        let registrar = test_cid_number(registrar.as_bytes());
        assert!(publicentity::Institutions::<Runtime>::contains_key(&registrar));
        let ready = entitybase::institution_name::IndexProgress { cursor: None, ready: true };
        publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
        privateentity::InstitutionNameIndex::<Runtime>::put(ready);
        let registration = privateentity::self_registration::Registration {
            names: [b"Autonomous full".as_slice(), b"Autonomous", b"Local full", b"Local", b"English full", b"English"]
                .map(|n| n.to_vec().try_into().unwrap()),
            parent_cid: None,
            representative: entitybase::LegalRepresentative {
                family_name: b"Fixture".to_vec().try_into().unwrap(),
                given_name: b"Candidate".to_vec().try_into().unwrap(),
                person_cid,
            },
            name_proof: None,
            administrators: Default::default(),
        };
        let call = RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
            cid_number: cid_number.clone(), registration: registration.clone(),
        });
        assert!(matches!(
            RuntimeFeeRouter::fee_route(&who, &call),
            genesis::core_const::FeeRoute::Onchain {
                fee_amount, payer_account_id, timing: genesis::core_const::FeeTiming::Outer,
            } if payer_account_id == who && fee_amount == genesis::core_const::calculate_onchain_fee(0)
        ));
        assert_ok!(PrivateEntity::self_registration(RuntimeOrigin::signed(who), cid_number.clone(), registration));
        assert_eq!(privateentity::InstitutionRegistrarByCid::<Runtime>::get(&cid_number), Some(registrar));
        assert_eq!(privateentity::SelfRegistrations::<Runtime>::get(&cid_number), Some(None));
    });
}

#[test]
fn self_registration_name_signing_matches_shared_golden() {
    use privateentity::self_registration::{NameProof, name_message, name_payload};
    let person = entitybase::LegalRepresentative {
        family_name: "李".as_bytes().to_vec(), given_name: "明".as_bytes().to_vec(),
        person_cid: b"CN220-CTZN2-198805200-2026".to_vec(),
    };
    let proof = NameProof {
        registrar_cid: b"NX013-CREGN-937676656-2026".to_vec(),
        role: entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER.to_vec().try_into().unwrap(),
        signer: [0xa5u8; 32], expires_at: 2_000_000_000, signature: Default::default(),
    };
    let fixtures: serde_json::Value = serde_json::from_str(include_str!("../../genesis/gold/call.json")).unwrap();
    let golden = &fixtures["self_registration_name"];
    new_test_ext().execute_with(|| {
        let payload = name_payload(&[0x11u8; 32], &[0x22; 32], &person, &proof);
        let digest = name_message(&[0x11u8; 32], &[0x22; 32], &person, &proof);
        assert_eq!(format!("0x{}", hex::encode(&payload)), golden["expected_payload_hex"].as_str().unwrap());
        assert_eq!(format!("0x{}", hex::encode(digest)), golden["expected_digest_hex"].as_str().unwrap());
    });
}

#[cfg(feature = "signing")]
#[test]
fn self_registration_v5_uses_main_and_both_backup_wallets_and_emits_receipts() {
    use codec::{DecodeAll, Encode};
    use genesis::cid::country::area::{AreaItem, for_each_area};
    use pallet_revive::evm::runtime::EthExtra;
    use privateentity::self_registration::{NameProof, Registration, name_message};
    use sp_runtime::traits::{Header as _, TransactionExtension};
    new_test_ext().execute_with(|| {
        let (issuer, author, archive_registry, role) = setup_frg_citizen_identity_admin();
        let seeds = [[0x61u8; 32], [0x62; 32], [0x63; 32]];
        let wallets = seeds.map(|seed| AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&seed))));
        let person_cid = fixture_person(&wallets[0], "NATP");
        identity::CidRegistry::<Runtime>::mutate(&person_cid, |record| {
            record.as_mut().unwrap().registrar_cid_number = archive_registry.clone();
        });
        identity::BackupAccountsByCid::<Runtime>::insert(&person_cid, [wallets[1].clone(), wallets[2].clone()]);
        for wallet in &wallets[1..] {
            identity::CidByAccountId::<Runtime>::insert(wallet, &person_cid);
        }
        for wallet in &wallets {
            let _ = Balances::deposit_creating(wallet, EXISTENTIAL_DEPOSIT * 100);
        }
        let archive = [0xc1; 32];
        identity::RealNameIdentityByCid::<Runtime>::insert(&person_cid, archive);
        let ready = entitybase::institution_name::IndexProgress { cursor: None, ready: true };
        publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
        privateentity::InstitutionNameIndex::<Runtime>::put(ready);
        let header = Header::new(2, Default::default(), Default::default(), Default::default(), Default::default());
        Executive::initialize_block(&header);
        Timestamp::set_timestamp(1_800_000_000_000);

        let representative = entitybase::LegalRepresentative {
            family_name: b"Example".to_vec().try_into().unwrap(), given_name: b"Signer".to_vec().try_into().unwrap(),
            person_cid,
        };
        let mut proof = NameProof { registrar_cid: archive_registry, role, signer: author,
            expires_at: Timestamp::get() / 1000 + 60, signature: Default::default() };
        let digest = name_message(&System::block_hash(0), &archive, &representative, &proof);
        proof.signature = issuer.sign(&digest).0.to_vec().try_into().unwrap();

        let parent = test_cid_number(&real_cid_number("native-self-registration-parent", "SFLP", "1"));
        let parent_city = genesis::cid::number::parse_cid_number_parts_bytes(&parent).unwrap().r5;
        let mut city = None;
        for_each_area(|area| match area {
            AreaItem::City(row) if city.is_none() => {
                let r5 = format!("{}{}", row.province_code, row.city_code);
                if r5 != parent_city { city = Some(r5); }
            }
            _ => {}
        });
        let city = genesis::cid::country::area::city_area(city.expect("a second city is available").as_bytes()).unwrap();
        let mut hashes = Vec::new();
        let output = std::env::var_os("CITIZEN_REGISTRATION_RECEIPTS");
        let mut receipts = Vec::new();
        for (index, (seed, wallet)) in seeds.iter().zip(&wallets).enumerate() {
            let is_branch = index != 0;
            let cid = if is_branch {
                let seed = format!("native-self-registration-branch-{index}");
                test_cid_number(genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput {
                    public_key: &seed, p1: "1", province_code: city.province_code, province_name: city.province_name,
                    city_code: city.city_code, city_name: city.city_name, year: 2026, institution: "UNIN",
                }).unwrap().as_bytes())
            } else { parent.clone() };
            let branch_parent = is_branch.then_some(parent.clone());
            let parts = genesis::cid::number::parse_cid_number_parts_bytes(&cid).unwrap();
            let registrar = test_cid_number(genesis::cid::official::city_registry_cid(parts.r5.as_bytes()).unwrap().as_bytes());
            let names = core::array::from_fn(|slot| format!("Autonomous isolated {index} {slot}").into_bytes().try_into().unwrap());
            let call = RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
                cid_number: cid.clone(), registration: Registration {
                    names, parent_cid: branch_parent.clone(), representative: representative.clone(),
                    name_proof: Some(proof.clone()), administrators: Default::default(),
                },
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
            assert_eq!(privateentity::SelfRegistrations::<Runtime>::get(&cid), Some(branch_parent.clone()));
            assert!(System::events().iter().any(|record| record.phase == frame_system::Phase::ApplyExtrinsic(index)
                && matches!(&record.event, RuntimeEvent::PrivateEntity(privateentity::Event::InstitutionSelfRegistered {
                    cid_number, registrar_cid_number, parent_cid, submitter,
                }) if cid_number == &cid && registrar_cid_number == &registrar && parent_cid == &branch_parent && submitter == wallet)));
            let hash = sp_io::hashing::blake2_256(&raw);
            hashes.push(hash);
            if output.is_some() {
                receipts.push(serde_json::json!({
                    "raw": hex::encode(raw), "hash": hash,
                    "institution_cid": std::str::from_utf8(&cid).unwrap(),
                    "registrar_cid": std::str::from_utf8(&registrar).unwrap(),
                    "parent_cid": branch_parent.as_ref().map(|parent| std::str::from_utf8(parent).unwrap()),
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
