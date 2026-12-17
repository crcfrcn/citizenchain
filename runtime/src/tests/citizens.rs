//! 公民身份、登记和钱包绑定 / Citizen identity, registration and wallets

use super::*;

#[test]
fn runtime_real_name_registry_claim_accepts_all_current_wallets_without_permission_grants() {
    new_test_ext().execute_with(|| {
        let (_, registrar, registry_cid, role) = setup_frg_citizen_identity_admin();
        publicentity::InstitutionRolePermissions::<Runtime>::remove(&registry_cid, &role);
        let foreign = sr25519::Pair::from_string("//unbound-real-name-fixture", None).unwrap();
        let expires_at = cid_authorization_expires_at();
        for kind in ["CTZN", "NATP"] {
            for slot in 0..3 {
                let seed = format!("//real-name-{kind}-{slot}");
                let holder = sr25519::Pair::from_string(&seed, None).unwrap();
                let main = AccountId::new(holder.public().0);
                let [first, second] = cid_backup_pairs(&main);
                let number: identity::CidNumberBound =
                    real_cid_number(&seed, kind, "1").try_into().unwrap();
                assert_ok!(self_occupy(main.clone(), number.clone()));
                let signer = [&holder, &first, &second][slot];
                let payload = identity::RealNameIdentityPayload {
                    cid_number: number.clone(),
                    account_id: AccountId::new(signer.public().0),
                    registrar_cid_number: registry_cid.clone(),
                    archive_commitment: [55; 32],
                    residence_province_code: test_area_code(b"HU"),
                    residence_city_code: test_area_code(b"4301"),
                };
                let submit =
                    |pair: &sr25519::Pair, input: identity::RealNameIdentityPayload<AccountId>| {
                        let bytes = [
                            b"CID_REAL_NAME_V1".to_vec(),
                            System::block_hash(0).encode(),
                            input.encode(),
                            0u64.encode(),
                            expires_at.encode(),
                        ]
                        .concat();
                        Identity::register_real_name_identity(
                            RuntimeOrigin::signed(registrar.clone()),
                            registry_cid.clone(),
                            role.clone(),
                            input,
                            0,
                            expires_at,
                            sign_citizen_identity_message(
                                pair,
                                genesis::sign::OP_SIGN_CITIZEN_IDENTITY,
                                &bytes,
                            ),
                        )
                    };
                let mut wrong_registrar = payload.clone();
                wrong_registrar.registrar_cid_number =
                    test_cid_number(b"NX013-CREGN-937676656-2026");
                assert_noop!(
                    submit(signer, wrong_registrar),
                    identity::Error::<Runtime>::UnauthorizedRegistrar
                );
                let mut foreign_payload = payload.clone();
                foreign_payload.account_id = AccountId::new(foreign.public().0);
                assert_noop!(
                    submit(&foreign, foreign_payload),
                    identity::Error::<Runtime>::CidAccountIdBindingMismatch
                );
                assert_noop!(
                    submit(&foreign, payload.clone()),
                    identity::Error::<Runtime>::InvalidCitizenSignature
                );
                let mut expected_accounts = cid_accounts(&main);
                if slot == 2 {
                    let replacement_pair =
                        sr25519::Pair::from_string(&format!("//replacement-{kind}"), None).unwrap();
                    let replacement = AccountId::new(replacement_pair.public().0);
                    let authorization = identity::SelfRebindAuthorization {
                        mode: identity::RebindMode::SelfSigned,
                        genesis_hash: System::block_hash(0),
                        cid_number: number.clone(),
                        slot: identity::CidSlot::First,
                        current_account_id: expected_accounts[1].clone(),
                        new_account_id: replacement.clone(),
                        accounts: expected_accounts.clone().map(Some),
                        expires_at,
                    };
                    let signature = sign_citizen_identity_message(
                        &first,
                        genesis::sign::OP_SIGN_CID_REBIND,
                        &authorization.encode(),
                    );
                    assert_ok!(Identity::self_rebind_cid_account_id(
                        RuntimeOrigin::signed(replacement.clone()),
                        number.clone(),
                        identity::CidSlot::First,
                        expires_at,
                        signature,
                    ));
                    let mut retired = payload.clone();
                    retired.account_id = expected_accounts[1].clone();
                    assert_noop!(
                        submit(&first, retired),
                        identity::Error::<Runtime>::CidAccountIdBindingMismatch
                    );
                    expected_accounts[1] = replacement;
                }
                assert_ok!(submit(signer, payload));
                assert_eq!(Identity::person_account(&number), Some(main.clone()));
                assert_eq!(Identity::binding_accounts(&number), Some(expected_accounts));
                assert_eq!(
                    identity::CidRegistry::<Runtime>::get(&number)
                        .unwrap()
                        .registrar_cid_number,
                    registry_cid
                );
                assert_eq!(
                    identity::RealNameIdentityByCid::<Runtime>::get(&number),
                    Some([55; 32])
                );
                assert!(!identity::VotingIdentityByCid::<Runtime>::contains_key(
                    &number
                ));
            }
        }
    });
}

// 公民身份上链统一由 identity 承载：注册局管理员提交交易，公民钱包签名确认。 / The identity on the chain of citizenship is unified and carried by identity: the administrator of the registry submits the transaction, and the CitizenWallet signs for confirmation.
#[test]
fn runtime_citizen_identity_frg_admin_registers_voting_identity() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) = setup_frg_citizen_identity_admin();
        let signer_pair =
            sr25519::Pair::from_string("//citizen-wallet-1", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let citizen_cid_number: identity::CidNumberBound =
            real_cid_number("RUNTIME-0001", "CTZN", "1")
                .try_into()
                .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();
        // 占号先行:身份写入前置(占即绑用户钱包账户 + 用户占号签名)。 / Occupy the number first: the identity is written in front (occupy and bind the user's wallet account + user's account signature).
        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            actor_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&account_id),
            expires_at,
            sign_cid_occupy(&signer_pair, &citizen_cid_number, &account_id, expires_at,),
        ));
        let payload = build_voting_identity_payload(
            account_id.clone(),
            &real_cid_number("RUNTIME-0001", "CTZN", "1"),
            b"HU",
            b"4301",
            b"4301001",
        );
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(
                &signer_pair,
                &payload.cid_number.clone(),
                &payload,
            );

        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            actor_role_code,
            payload,
            identity_version,
            authorization_expires_at,
            signature,
        ));

        assert!(identity::VotingIdentityByCid::<Runtime>::contains_key(
            &citizen_cid_number
        ));
        assert_eq!(
            Identity::citizen_subject(&account_id),
            Some(identity::CitizenSubject {
                cid_number: citizen_cid_number,
                account_id,
            })
        );
        assert_eq!(identity::CountryVotingCount::<Runtime>::get(), 1);
    });
}

#[test]
fn registration_accepts_all_three_wallets_and_rewards_the_main_account() {
    use codec::Encode;

    for candidate in [false, true] {
        for slot in 0..3 {
            new_test_ext().execute_with(|| {
                let (_, registrar, actor_cid, actor_role) = setup_frg_citizen_identity_admin();
                let main_pair = sr25519::Pair::from_seed(&[51; 32]);
                let backup_pair = sr25519::Pair::from_seed(&[52; 32]);
                let pq_seed = [53; 32];
                let main = AccountId::new(main_pair.public().0);
                let backup = AccountId::new(backup_pair.public().0);
                let pq = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&pq_seed)));
                let cid = test_cid_number(&real_cid_number("IDENTITY-THREE-WALLETS", "CTZN", "1"));
                let accounts = [main.clone(), backup.clone(), pq.clone()];
                let expires_at = cid_authorization_expires_at();
                let binding = identity::CidOccupyAuthorization {
                    genesis_hash: System::block_hash(0),
                    cid_number: cid.clone(),
                    accounts: accounts.clone(),
                    add_backups: false,
                    expires_at,
                };
                let sign = |message: &[u8], index| -> identity::SignatureOf<Runtime> {
                    let bytes = match index {
                        0 => main_pair.sign(message).0.to_vec(),
                        1 => backup_pair.sign(message).0.to_vec(),
                        _ => {
                            let (public, signature) =
                                crate::mldsa::sign_with_public(&pq_seed, message).unwrap();
                            crate::mldsa::encode_pq_signature(&public, &signature)
                        }
                    };
                    bytes.try_into().expect("bounded signature")
                };
                let message = genesis::sign::signing_message(
                    genesis::sign::OP_SIGN_CID_OCCUPY,
                    &binding.encode(),
                );
                assert_ok!(Identity::occupy_cid(
                    RuntimeOrigin::signed(registrar.clone()),
                    actor_cid.clone(),
                    actor_role.clone(),
                    cid.clone(),
                    accounts,
                    expires_at,
                    [sign(&message, 0), sign(&message, 1), sign(&message, 2)],
                ));
                assert!(!crate::extrinsic::PqPublicKey::contains_key(&pq));

                let voting =
                    build_voting_identity_payload(main.clone(), &cid, b"HU", b"4301", b"4301001");
                let sign_registration = |payload: Vec<u8>| {
                    let authorization = [
                        System::block_hash(0).encode(),
                        payload,
                        0u64.encode(),
                        expires_at.encode(),
                    ]
                    .concat();
                    let message = genesis::sign::signing_message(
                        genesis::sign::OP_SIGN_CITIZEN_IDENTITY,
                        &authorization,
                    );
                    sign(&message, slot)
                };
                if candidate {
                    let payload = identity::CandidateIdentityPayload {
                        voting,
                        birth_province_code: test_area_code(b"HU"),
                        birth_city_code: test_area_code(b"4301"),
                        birth_town_code: test_area_code(b"4301001"),
                        family_name: b"Runtime".to_vec().try_into().unwrap(),
                        given_name: b"Citizen".to_vec().try_into().unwrap(),
                        citizen_sex: identity::CitizenSex::Male,
                        birth_date: 20000101,
                    };
                    let signature = sign_registration(payload.encode());
                    assert_ok!(Identity::upgrade_to_candidate_identity(
                        RuntimeOrigin::signed(registrar),
                        actor_cid,
                        actor_role,
                        payload,
                        0,
                        expires_at,
                        signature,
                    ));
                } else {
                    let signature = sign_registration(voting.encode());
                    if slot == 1 {
                        // The same signed request becomes invalid once its signer leaves the binding.
                        identity::CidByAccountId::<Runtime>::remove(&backup);
                        assert_noop!(
                            Identity::register_voting_identity(
                                RuntimeOrigin::signed(registrar.clone()),
                                actor_cid.clone(),
                                actor_role.clone(),
                                voting.clone(),
                                0,
                                expires_at,
                                signature.clone(),
                            ),
                            identity::Error::<Runtime>::InvalidCitizenSignature
                        );
                        identity::CidByAccountId::<Runtime>::insert(&backup, &cid);
                    }
                    assert_ok!(Identity::register_voting_identity(
                        RuntimeOrigin::signed(registrar),
                        actor_cid,
                        actor_role,
                        voting,
                        0,
                        expires_at,
                        signature,
                    ));
                }
                assert!(citizenissue::PendingAccountRewarded::<Runtime>::contains_key(&main));
                assert!(!citizenissue::PendingAccountRewarded::<Runtime>::contains_key(&backup));
                assert!(!citizenissue::PendingAccountRewarded::<Runtime>::contains_key(&pq));
            });
        }
    }
}

#[test]
fn runtime_federal_commissioner_can_register_self_cid_in_another_province() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) = setup_frg_citizen_identity_admin();
        let signer_pair =
            sr25519::Pair::from_string("//citizen-wallet-2", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let payload = build_voting_identity_payload(
            account_id,
            &real_cid_number("RUNTIME-0002", "CTZN", "1"),
            b"GD",
            b"4401",
            b"4401001",
        );
        let cid = payload.cid_number.clone();
        assert_ok!(self_occupy(payload.account_id.clone(), cid.clone()));
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(
                &signer_pair,
                &payload.cid_number.clone(),
                &payload,
            );

        identity::CidRegistry::<Runtime>::mutate(&cid, |record| {
            record.as_mut().unwrap().registrar_cid_number =
                test_cid_number(b"NX013-CREGN-937676656-2026");
        });
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(registrar.clone()),
                actor_cid_number.clone(),
                actor_role_code.clone(),
                payload.clone(),
                identity_version,
                authorization_expires_at,
                signature.clone(),
            ),
            identity::Error::<Runtime>::UnauthorizedRegistrar
        );
        identity::CidRegistry::<Runtime>::mutate(&cid, |record| {
            record.as_mut().unwrap().registrar_cid_number = test_cid_number(b"SELF");
        });
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(registrar),
            actor_cid_number.clone(),
            actor_role_code,
            payload,
            identity_version,
            authorization_expires_at,
            signature,
        ));
        assert_eq!(
            identity::CidRegistry::<Runtime>::get(&cid)
                .unwrap()
                .registrar_cid_number,
            actor_cid_number
        );
    });
}

#[test]
fn runtime_citizen_identity_reader_reads_voting_and_candidate_identity() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) = setup_frg_citizen_identity_admin();
        let signer_pair =
            sr25519::Pair::from_string("//citizen-wallet-3", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let citizen_cid_number: identity::CidNumberBound =
            real_cid_number("RUNTIME-0003", "CTZN", "1")
                .try_into()
                .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();
        // 占号先行:身份写入前置(占即绑用户钱包账户 + 用户占号签名)。 / Occupy the number first: the identity is written in front (occupy and bind the user's wallet account + user's account signature).
        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            actor_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&account_id),
            expires_at,
            sign_cid_occupy(&signer_pair, &citizen_cid_number, &account_id, expires_at,),
        ));
        let voting = build_voting_identity_payload(
            account_id.clone(),
            &real_cid_number("RUNTIME-0003", "CTZN", "1"),
            b"HU",
            b"4301",
            b"4301001",
        );
        let candidate = identity::CandidateIdentityPayload {
            voting,
            birth_province_code: test_area_code(b"HU"),
            birth_city_code: test_area_code(b"4301"),
            birth_town_code: test_area_code(b"4301001"),
            family_name: b"Runtime".to_vec().try_into().expect("family name fits"),
            given_name: b"Citizen".to_vec().try_into().expect("given name fits"),
            citizen_sex: identity::CitizenSex::Male,
            birth_date: 20000101,
        };
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(
                &signer_pair,
                &candidate.voting.cid_number.clone(),
                &candidate,
            );

        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            actor_role_code,
            candidate,
            identity_version,
            authorization_expires_at,
            signature,
        ));

        let town_scope = identity::PopulationScope::Town(
            test_area_code(b"HU"),
            test_area_code(b"4301"),
            test_area_code(b"4301001"),
        );
        assert!(RuntimeCitizenIdentityReader::voting_subject(&account_id, &town_scope).is_some());
        assert!(
            RuntimeCitizenIdentityReader::candidate_subject(&account_id, &town_scope).is_some()
        );
        assert_eq!(
            RuntimeCitizenIdentityReader::population_data(&town_scope)
                .expect("runtime population data should be ready")
                .eligible_total,
            1
        );
    });
}

#[test]
fn runtime_federal_registrar_rebind_preserves_candidate_cid() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, hu_role_code) = setup_frg_citizen_identity_admin();
        let current_pair =
            sr25519::Pair::from_string("//candidate-current-account", None).expect("current pair");
        let current_account_id = AccountId::new(current_pair.public().0);
        let new_pair =
            sr25519::Pair::from_string("//candidate-new-account", None).expect("new pair");
        let new_account_id = AccountId::new(new_pair.public().0);
        let citizen_cid_number: identity::CidNumberBound =
            real_cid_number("RUNTIME-REBIND-CANDIDATE", "CTZN", "1")
                .try_into()
                .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();

        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            hu_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&current_account_id),
            expires_at,
            sign_cid_occupy(
                &current_pair,
                &citizen_cid_number,
                &current_account_id,
                expires_at,
            ),
        ));
        let voting = build_voting_identity_payload(
            current_account_id.clone(),
            citizen_cid_number.as_slice(),
            b"HU",
            b"4301",
            b"4301001",
        );
        let candidate = identity::CandidateIdentityPayload {
            voting,
            birth_province_code: test_area_code(b"HU"),
            birth_city_code: test_area_code(b"4301"),
            birth_town_code: test_area_code(b"4301001"),
            family_name: b"Runtime".to_vec().try_into().expect("family name fits"),
            given_name: b"Rebind".to_vec().try_into().expect("given name fits"),
            citizen_sex: identity::CitizenSex::Female,
            birth_date: 20000101,
        };
        let (candidate_identity_version, candidate_expires_at, candidate_signature) =
            sign_citizen_identity_authorization(
                &current_pair,
                &candidate.voting.cid_number.clone(),
                &candidate,
            );
        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            hu_role_code.clone(),
            candidate,
            candidate_identity_version,
            candidate_expires_at,
            candidate_signature,
        ));
        let voting_identity_before =
            identity::VotingIdentityByCid::<Runtime>::get(&citizen_cid_number)
                .expect("voting identity exists");
        let candidate_identity_before =
            identity::CandidateIdentityByCid::<Runtime>::get(&citizen_cid_number)
                .expect("candidate identity exists");
        let new_account_signature = sign_cid_registrar_rebind(
            &new_pair,
            &citizen_cid_number,
            &current_account_id,
            &new_account_id,
            expires_at,
        );

        // 联邦专员可以为本局 CID 办理换绑。
        assert_ok!(Identity::registrar_rebind_cid(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            hu_role_code,
            citizen_cid_number.clone(),
            identity::CidSlot::Main,
            new_account_id.clone(),
            expires_at,
            new_account_signature,
        ));
        assert_eq!(
            identity::AccountIdByCid::<Runtime>::get(&citizen_cid_number),
            Some(new_account_id.clone())
        );
        assert_eq!(
            identity::CidByAccountId::<Runtime>::get(&current_account_id),
            None
        );
        assert_eq!(
            identity::VotingIdentityByCid::<Runtime>::get(&citizen_cid_number),
            Some(voting_identity_before)
        );
        assert_eq!(
            identity::CandidateIdentityByCid::<Runtime>::get(&citizen_cid_number),
            Some(candidate_identity_before)
        );
        let town_scope = identity::PopulationScope::Town(
            test_area_code(b"HU"),
            test_area_code(b"4301"),
            test_area_code(b"4301001"),
        );
        assert!(
            RuntimeCitizenIdentityReader::voting_subject(&current_account_id, &town_scope)
                .is_none()
        );
        assert!(
            RuntimeCitizenIdentityReader::candidate_subject(&current_account_id, &town_scope)
                .is_none()
        );
        assert!(
            RuntimeCitizenIdentityReader::voting_subject(&new_account_id, &town_scope).is_some()
        );
        assert!(
            RuntimeCitizenIdentityReader::candidate_subject(&new_account_id, &town_scope).is_some()
        );
    });
}

#[test]
fn runtime_cid_registers_backups_that_have_not_sent_a_transaction() {
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(&real_cid_number("CID-PQ-BACKUPS", "CTZN", "1"));
        let main = AccountId::new([52; 32]);
        let first_seed = [53; 32];
        let second_seed = [54; 32];
        let first = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&first_seed)));
        let second = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&second_seed)));
        let accounts = [main.clone(), first.clone(), second.clone()];
        let expires_at = cid_authorization_expires_at();
        let authorization = identity::CidOccupyAuthorization {
            genesis_hash: System::block_hash(0),
            cid_number: cid.clone(),
            accounts: accounts.clone(),
            add_backups: false,
            expires_at,
        };
        let message = genesis::sign::signing_message(
            genesis::sign::OP_SIGN_CID_OCCUPY,
            &codec::Encode::encode(&authorization),
        );
        let [first_signature, second_signature]: [identity::SignatureOf<Runtime>; 2] =
            [first_seed, second_seed].map(|seed| {
                let (public, signature) = crate::mldsa::sign_with_public(&seed, &message).unwrap();
                crate::mldsa::encode_pq_signature(&public, &signature)
                    .try_into()
                    .unwrap()
            });
        assert!(!crate::extrinsic::PqPublicKey::contains_key(&first));
        assert!(!crate::extrinsic::PqPublicKey::contains_key(&second));
        assert_noop!(
            Identity::self_occupy_cid(
                RuntimeOrigin::signed(main.clone()),
                cid.clone(),
                [first.clone(), second.clone()],
                expires_at,
                [second_signature.clone(), first_signature.clone()],
            ),
            identity::Error::<Runtime>::InvalidOccupySignature
        );
        assert_ok!(Identity::self_occupy_cid(
            RuntimeOrigin::signed(main),
            cid.clone(),
            [first, second],
            expires_at,
            [first_signature, second_signature],
        ));
        assert_eq!(Identity::binding_accounts(&cid), Some(accounts));
    });
}

/// 四个公民身份签名域在普通 runtime 与 `runtime-benchmarks` 下必须保持同一验证结果。 / The four citizenship signature domains must maintain the same verification results under ordinary runtime and `runtime-benchmarks`.
/// 非空且长度正确的伪造签名不能因为 feature 改变而通过。 / Fake signatures that are not empty and have the correct length cannot be passed because of the change of feature.
#[test]
fn citizen_identity_signature_verifiers_reject_nonempty_forgery_in_every_feature() {
    use identity::CitizenIdentityAuthority as _;

    new_test_ext().execute_with(|| {
        let signer_pair = sr25519::Pair::from_seed(&[0x31; 32]);
        let account_id = AccountId::new(signer_pair.public().0);
        let other_account_id = AccountId::new(sr25519::Pair::from_seed(&[0x32; 32]).public().0);
        let payload = b"citizen-identity-verifier-regression";
        let forged_signature: identity::pallet::SignatureOf<Runtime> =
            [0xA5u8; 64].to_vec().try_into().expect("signature fits");
        let short_signature: identity::pallet::SignatureOf<Runtime> =
            [0xA5u8; 63].to_vec().try_into().expect("signature fits");

        let citizen_signature = sign_citizen_identity_message(
            &signer_pair,
            genesis::sign::OP_SIGN_CITIZEN_IDENTITY,
            payload,
        );
        let rebind_signature = sign_citizen_identity_message(
            &signer_pair,
            genesis::sign::OP_SIGN_CID_REBIND,
            payload,
        );
        let occupy_signature = sign_citizen_identity_message(
            &signer_pair,
            genesis::sign::OP_SIGN_CID_OCCUPY,
            payload,
        );
        let registrar_rebind_signature = sign_citizen_identity_message(
            &signer_pair,
            genesis::sign::OP_SIGN_CID_REGISTRAR_REBIND,
            payload,
        );

        assert!(RuntimeCitizenIdentityAuthority::verify_citizen_signature(
            &account_id,
            payload,
            &citizen_signature,
        ));
        assert!(RuntimeCitizenIdentityAuthority::verify_rebind_signature(
            &account_id,
            payload,
            &rebind_signature,
        ));
        assert!(RuntimeCitizenIdentityAuthority::verify_occupy_signature(
            &account_id,
            payload,
            &occupy_signature,
        ));
        assert!(
            RuntimeCitizenIdentityAuthority::verify_registrar_rebind_signature(
                &account_id,
                payload,
                &registrar_rebind_signature,
            )
        );

        assert!(!RuntimeCitizenIdentityAuthority::verify_citizen_signature(
            &account_id,
            payload,
            &forged_signature,
        ));
        assert!(!RuntimeCitizenIdentityAuthority::verify_rebind_signature(
            &account_id,
            payload,
            &forged_signature,
        ));
        assert!(!RuntimeCitizenIdentityAuthority::verify_occupy_signature(
            &account_id,
            payload,
            &forged_signature,
        ));
        assert!(
            !RuntimeCitizenIdentityAuthority::verify_registrar_rebind_signature(
                &account_id,
                payload,
                &forged_signature,
            )
        );

        // 相同密钥、相同载荷也不能跨操作码复用；账户或长度错误同样拒绝。 / The same key and the same load cannot be reused across operation codes; the account or length error is also rejected.
        assert!(!RuntimeCitizenIdentityAuthority::verify_rebind_signature(
            &account_id,
            payload,
            &citizen_signature,
        ));
        assert!(!RuntimeCitizenIdentityAuthority::verify_citizen_signature(
            &other_account_id,
            payload,
            &citizen_signature,
        ));
        assert!(!RuntimeCitizenIdentityAuthority::verify_citizen_signature(
            &account_id,
            payload,
            &short_signature,
        ));
    });
}

/// Runtime 校验 sr25519 签名和链上有效期，并拒绝钱包换回后重放已使用授权。
#[test]
fn unified_self_rebind_real_signatures_expire_and_cannot_be_replayed_after_swap_back() {
    new_test_ext().execute_with(|| {
        let first = sr25519::Pair::from_seed(&[0x61; 32]);
        let second = sr25519::Pair::from_seed(&[0x62; 32]);
        let a = AccountId::new(first.public().0);
        let b = AccountId::new(second.public().0);
        let cid = test_cid_number(&real_cid_number("unified-clock", "CTZN", "CN"));
        assert_ok!(self_occupy(a.clone(), cid.clone()));
        let sign = |pair: &sr25519::Pair, target: &AccountId, expires_at| {
            let accounts = Identity::binding_accounts(&cid).unwrap();
            let payload = identity::SelfRebindAuthorization {
                mode: identity::RebindMode::SelfSigned,
                genesis_hash: System::block_hash(0),
                cid_number: cid.clone(),
                slot: identity::CidSlot::Main,
                current_account_id: accounts[0].clone(),
                new_account_id: target.clone(),
                accounts: accounts.map(Some),
                expires_at,
            };
            sign_citizen_identity_message(
                pair,
                genesis::sign::OP_SIGN_CID_REBIND,
                &codec::Encode::encode(&payload),
            )
        };
        let expires_at = cid_authorization_expires_at();
        let forward = sign(&first, &b, expires_at);
        Timestamp::set_timestamp(Timestamp::get() + 1_000);
        assert_ok!(Identity::self_rebind_cid_account_id(
            RuntimeOrigin::signed(b.clone()),
            cid.clone(),
            identity::CidSlot::Main,
            expires_at,
            forward.clone(),
        ));
        assert_eq!(identity::CidByAccountId::<Runtime>::get(&a), None);
        assert_ok!(Identity::self_rebind_cid_account_id(
            RuntimeOrigin::signed(a.clone()),
            cid.clone(),
            identity::CidSlot::Main,
            expires_at,
            sign(&second, &a, expires_at),
        ));
        assert_eq!(Identity::person_account(&cid), Some(a));
        assert_eq!(identity::CidByAccountId::<Runtime>::get(&b), None);
        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(b.clone()),
                cid.clone(),
                identity::CidSlot::Main,
                expires_at,
                forward.clone(),
            ),
            identity::Error::<Runtime>::RebindAuthorizationConsumed
        );
        Timestamp::set_timestamp(expires_at * 1_000);
        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(b),
                cid.clone(),
                identity::CidSlot::Main,
                expires_at,
                forward,
            ),
            identity::Error::<Runtime>::CidAuthorizationExpired
        );
    });
}
