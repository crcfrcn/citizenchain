//! 公民身份、登记和钱包绑定 / Citizen identity, registration and wallets

use super::*;

pub(super) fn rebind_fixture_wallet(
    cid: &identity::CidNumberBound,
    slot: identity::CidSlot,
    previous: &sr25519::Pair,
    replacement: &sr25519::Pair,
) {
    let new_account_id = AccountId::new(replacement.public().0);
    let expires_at = cid_authorization_expires_at();
    let authorization = identity::SelfRebindAuthorization {
        mode: identity::RebindMode::SelfSigned, genesis_hash: System::block_hash(0),
        cid_number: cid.clone(), slot,
        current_account_id: AccountId::new(previous.public().0), new_account_id: new_account_id.clone(),
        accounts: Identity::binding_accounts(cid).unwrap().map(Some), expires_at,
    };
    let signature = sign_citizen_identity_message(
        previous, genesis::sign::OP_SIGN_CID_REBIND, &authorization.encode(),
    );
    assert_ok!(Identity::self_rebind_cid_account_id(RuntimeOrigin::signed(new_account_id),
        cid.clone(), slot, expires_at, signature));
}

#[test]
fn residence_change_accepts_subject_and_registry_backups_and_transfers_without_destination_signatures() {
    use frame_support::{traits::Hooks, weights::Weight};
    use identity::{BackupAccountsByCid, CandidateIdentityByCid, CidByAccountId, CidRegistry, ResidentArea, ResidenceChange, SeatResidents, VotingIdentityByCid};
    use onchain::CallFeeRoute;
    new_test_ext().execute_with(|| {
        let (_, federal_wallet, federal, federal_role) = setup_frg_citizen_identity_admin();
        let origin_area = *b"GZ018";
        let target_area = *b"GD001";
        let city = |area| test_cid_number(genesis::cid::official::city_registry_cid(area).unwrap().as_bytes());
        let old_city = city(&origin_area);
        let target = city(&target_area);
        let city_role = entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER;
        let city_wallet = AccountId::new([0x64; 32]);
        fixture_public_role_people(&old_city, city_role, core::slice::from_ref(&city_wallet));
        let old_city_role: identity::RoleCodeBound = city_role.to_vec().try_into().unwrap();
        publicentity::InstitutionRoles::<Runtime>::insert(&old_city, &old_city_role, entitybase::InstitutionRole {
            cid_number: old_city.clone(), role_code: old_city_role.clone(),
            role_name: entitybase::roles::CITY_REGISTRY_COMMISSIONER.role_name.as_bytes().to_vec().try_into().unwrap(),
            term_required: false, role_status: entitybase::InstitutionRoleStatus::Active, seats: 8,
        });

        let federal_person = Identity::person_cid(&federal_wallet).unwrap();
        let [first, second] = cid_backup_pairs(&federal_wallet).map(|pair| AccountId::new(pair.public().0));
        BackupAccountsByCid::<Runtime>::insert(&federal_person, [first.clone(), second.clone()]);
        CidByAccountId::<Runtime>::insert(&first, &federal_person);
        CidByAccountId::<Runtime>::insert(&second, &federal_person);

        for (kind, slot) in [("NATP", 0), ("CTZN", 1), ("CTZN", 2)] {
            let seed = format!("//residence-transfer-{kind}-{slot}");
            let main = sr25519::Pair::from_string(&seed, None).unwrap();
            let main_account = AccountId::new(main.public().0);
            let [backup1, backup2] = cid_backup_pairs(&main_account);
            let pair = [&main, &backup1, &backup2][slot];
            let signer = AccountId::new(pair.public().0);
            let number = test_cid_number(&real_cid_number(&seed, kind, "1"));
            assert_ok!(self_occupy(main_account.clone(), number.clone()));
            if kind == "NATP" {
                let payload = identity::RealNameIdentityPayload {
                    cid_number: number.clone(), account_id: main_account.clone(),
                    registrar_cid_number: federal.clone(), archive_commitment: [0x51; 32],
                    residence_province_code: test_area_code(&origin_area[..2]),
                    residence_city_code: test_area_code(&origin_area[2..]),
                };
                let expires = cid_authorization_expires_at();
                let authorization = identity::CitizenIdentityAuthorization {
                    genesis_hash: System::block_hash(0), payload: payload.clone(), expected_identity_version: 0,
                    expires_at: expires,
                };
                let signature = sign_citizen_identity_message(
                    &main, genesis::sign::OP_SIGN_CITIZEN_IDENTITY, &[b"CID_REAL_NAME_V1", authorization.encode().as_slice()].concat(),
                );
                assert_ok!(Identity::register_real_name_identity(
                    RuntimeOrigin::signed(federal_wallet.clone()), federal.clone(), federal_role.clone(),
                    payload, 0, expires, signature,
                ));
            } else {
                let payload = build_voting_identity_payload(main_account.clone(), &number, b"GZ", b"018", b"001");
                let (version, expires, signature) = sign_citizen_identity_authorization(&main, &number, &payload);
                assert_ok!(Identity::register_voting_identity(
                    RuntimeOrigin::signed(federal_wallet.clone()), federal.clone(), federal_role.clone(),
                    payload.clone(), version, expires, signature,
                ));
                if slot == 2 {
                    let candidate = identity::CandidateIdentityPayload {
                        voting: payload, birth_province_code: test_area_code(b"GZ"), birth_city_code: test_area_code(b"018"),
                        birth_town_code: test_area_code(b"001"), family_name: b"Fixture".to_vec().try_into().unwrap(),
                        given_name: b"Candidate".to_vec().try_into().unwrap(), citizen_sex: identity::CitizenSex::Female,
                        birth_date: 20000101,
                    };
                    let (version, expires, signature) = sign_citizen_identity_authorization(&main, &number, &candidate);
                    assert_ok!(Identity::upgrade_to_candidate_identity(
                        RuntimeOrigin::signed(federal_wallet.clone()), federal.clone(), federal_role.clone(),
                        candidate, version, expires, signature,
                    ));
                }
            }
            let original_candidate = CandidateIdentityByCid::<Runtime>::get(&number);

            let town_for = |area: &[u8; 5]| {
                let mut town = None;
                genesis::cid::country::area::for_city_towns(area, |code| { town.get_or_insert(code); });
                town.unwrap()
            };
            let prepare = |registrar, area: [u8; 5]| ResidenceChange {
                cid: number.clone(), signer: signer.clone(), registrar, area,
                town: (kind == "CTZN").then(|| town_for(&area)),
                expected: Identity::residence_state(&number).unwrap(),
                expires_at: cid_authorization_expires_at(),
            };
            let sign = |source: &identity::CidNumberBound, change: &ResidenceChange<AccountId>| {
                sign_citizen_identity_message(pair, genesis::sign::OP_SIGN_CITIZEN_IDENTITY,
                    &change.authorization(&System::block_hash(0), source))
            };
            let same = prepare(federal.clone(), origin_area);
            let authorization = sign(&federal, &same);
            assert_ok!(Identity::change_residence(
                RuntimeOrigin::signed(first.clone()), federal.clone(), federal_role.clone(), same.clone(), authorization.clone(),
            ));
            assert_noop!(Identity::change_residence(
                RuntimeOrigin::signed(first.clone()), federal.clone(), federal_role.clone(), same, authorization,
            ), identity::Error::<Runtime>::IdentityVersionMismatch);

            if slot == 1 {
                let stale = prepare(old_city.clone(), origin_area);
                let authorization = sign(&federal, &stale);
                let replacement = sr25519::Pair::from_string("//residence-backup-replacement", None).unwrap();
                rebind_fixture_wallet(&number, identity::CidSlot::First, pair, &replacement);
                rebind_fixture_wallet(&number, identity::CidSlot::First, &replacement, pair);
                assert_eq!(Identity::person_cid(&signer), Some(number.clone()));
                assert_eq!(identity::WalletBindingRevision::<Runtime>::get(&number), 2);
                assert_noop!(Identity::change_residence(
                    RuntimeOrigin::signed(second.clone()), federal.clone(), federal_role.clone(), stale, authorization,
                ), identity::Error::<Runtime>::IdentityVersionMismatch);
            }
            let change = prepare(old_city.clone(), origin_area);
            let authorization = sign(&federal, &change);
            let call = RuntimeCall::Identity(identity::Call::change_residence {
                source: federal.clone(), role: federal_role.clone(), change: change.clone(), signature: authorization.clone(),
            });
            assert!(matches!(RuntimeFeeRouter::fee_route(&second, &call), genesis::core_const::FeeRoute::Onchain { .. }));
            assert_ok!(Identity::change_residence(
                RuntimeOrigin::signed(second.clone()), federal.clone(), federal_role.clone(), change, authorization,
            ));
            let before = CidRegistry::<Runtime>::get(&number).unwrap();
            let mut invalid = prepare(target.clone(), origin_area);
            assert_noop!(Identity::change_residence(
                RuntimeOrigin::signed(city_wallet.clone()), old_city.clone(), old_city_role.clone(),
                invalid.clone(), sign(&old_city, &invalid),
            ), identity::Error::<Runtime>::UnauthorizedRegistrar);
            invalid.area = target_area;
            assert_noop!(Identity::change_residence(
                RuntimeOrigin::signed(first.clone()), federal.clone(), federal_role.clone(),
                invalid.clone(), sign(&federal, &invalid),
            ), identity::Error::<Runtime>::UnauthorizedRegistrar);
            assert_eq!(CidRegistry::<Runtime>::get(&number), Some(before));

            let change = prepare(target.clone(), target_area);
            let mut expired = change.clone();
            expired.expires_at = Timestamp::get() / 1_000;
            assert_noop!(Identity::change_residence(
                RuntimeOrigin::signed(city_wallet.clone()), old_city.clone(), old_city_role.clone(),
                expired.clone(), sign(&old_city, &expired),
            ), identity::Error::<Runtime>::CidAuthorizationExpired);
            let mut foreign = change.clone();
            foreign.signer = city_wallet.clone();
            assert_noop!(Identity::change_residence(
                RuntimeOrigin::signed(city_wallet.clone()), old_city.clone(), old_city_role.clone(),
                foreign.clone(), sign(&old_city, &foreign),
            ), identity::Error::<Runtime>::CidAccountIdBindingMismatch);
            if change.town.is_some() {
                let mut invalid_town = change.clone();
                invalid_town.town = Some(*b"BAD");
                assert_noop!(Identity::change_residence(
                    RuntimeOrigin::signed(city_wallet.clone()), old_city.clone(), old_city_role.clone(),
                    invalid_town.clone(), sign(&old_city, &invalid_town),
                ), identity::Error::<Runtime>::InvalidResidenceArea);
            }
            assert_ok!(Identity::change_residence(
                RuntimeOrigin::signed(city_wallet.clone()), old_city.clone(), old_city_role.clone(),
                change.clone(), sign(&old_city, &change),
            ));
            let current = CidRegistry::<Runtime>::get(&number).unwrap();
            <Identity as Hooks<BlockNumber>>::on_idle(1, Weight::MAX);
            assert_eq!(current.registrar_cid_number, target);
            assert_eq!(Identity::person_cid(&signer), Some(number.clone()));
            assert_eq!(CandidateIdentityByCid::<Runtime>::get(&number), original_candidate);
            if kind == "NATP" {
                assert_eq!(current.residence_province_code.as_slice(), b"GD");
                assert_eq!(current.residence_city_code.as_slice(), b"001");
                assert_eq!(identity::RealNameIdentityByCid::<Runtime>::get(&number), Some([0x51; 32]));
            } else {
                let identity = VotingIdentityByCid::<Runtime>::get(&number).unwrap();
                assert_eq!(identity.residence_province_code.as_slice(), b"GD");
                assert_eq!(identity.residence_city_code.as_slice(), b"001");
                assert_eq!(identity.residence_town_code.as_slice(), town_for(&target_area));
                assert_eq!(SeatResidents::<Runtime>::get(&number),
                    Some(ResidentArea::Town(*b"GD", *b"001", town_for(&target_area))));
            }
        }
    });
}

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
        let scope = voteengine::PopulationScope::Country;
        crate::CitizenVote::maintain_population(frame_support::weights::Weight::MAX);
        let previous_count = crate::CitizenVote::population_counts(&scope).unwrap().voters;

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
        assert!(crate::CitizenVote::population_counts(&scope).is_none());
        crate::CitizenVote::maintain_population(frame_support::weights::Weight::MAX);
        assert_eq!(crate::CitizenVote::population_counts(&scope).unwrap().voters, previous_count + 1);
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
        crate::CitizenVote::maintain_population(frame_support::weights::Weight::MAX);
        let counts = crate::CitizenVote::population_counts(&town_scope).expect("该镇统计应就绪");
        assert_eq!((counts.voters, counts.candidates), (1, 1));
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

fn seed_wallet_migration() {
    use crate::migrations::WALLET_BINDINGS;
    use identity::{AccountIdByCid, CidByAccountId, CidRecord, CidRecordStatus, CidRegistry};

    frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::from(genesis::genesis::GENESIS_HASH));
    for binding in &WALLET_BINDINGS {
        let cid: identity::CidNumberBound = binding.cid.to_vec().try_into().unwrap();
        let previous = AccountId::new(binding.previous);
        CidRegistry::<Runtime>::insert(&cid, CidRecord {
            registrar_cid_number: identity::SELF_OCCUPY_REGISTRAR.to_vec().try_into().unwrap(),
            commitment: [0x11; 32],
            residence_province_code: Default::default(),
            residence_city_code: Default::default(),
            status: CidRecordStatus::Active,
            registered_at: 1,
            revoked_at: None,
        });
        AccountIdByCid::<Runtime>::insert(&cid, &previous);
        CidByAccountId::<Runtime>::insert(&previous, &cid);
    }
}

#[test]
fn wallet_migration_changes_only_the_approved_cids_and_runs_once() {
    use crate::migrations::{ReplaceCitizenWallets, WalletsReplaced, WALLET_BINDINGS};
    use frame_support::traits::OnRuntimeUpgrade;
    use identity::{AccountIdByCid, BackupAccountsByCid, CidByAccountId, CidRegistry};

    new_test_ext().execute_with(|| {
        seed_wallet_migration();
        let outside: identity::CidNumberBound = b"CN583-CTZN2-763721825-2026".to_vec().try_into().unwrap();
        let [main, first, second] = [12, 13, 14].map(|byte| AccountId::new([byte; 32]));
        AccountIdByCid::<Runtime>::insert(&outside, &main);
        BackupAccountsByCid::<Runtime>::insert(&outside, [first.clone(), second.clone()]);
        for account in [&main, &first, &second] {
            CidByAccountId::<Runtime>::insert(account, &outside);
        }

        let first_cid: identity::CidNumberBound = WALLET_BINDINGS[0].cid.to_vec().try_into().unwrap();
        let record = CidRegistry::<Runtime>::get(&first_cid);
        ReplaceCitizenWallets::on_runtime_upgrade();
        assert_eq!(WalletsReplaced::get(), Some(true));
        for binding in &WALLET_BINDINGS {
            let cid: identity::CidNumberBound = binding.cid.to_vec().try_into().unwrap();
            assert_eq!(Identity::binding_accounts(&cid), Some(binding.accounts.map(AccountId::new)));
            assert_eq!(CidByAccountId::<Runtime>::get(AccountId::new(binding.previous)), None);
        }
        assert_eq!(CidRegistry::<Runtime>::get(&first_cid), record);
        assert_eq!(Identity::binding_accounts(&outside), Some([main, first, second]));

        // 后续 Runtime 升级不得把已经再次换绑的主账户改回清单地址。
        let [main, first, second] = WALLET_BINDINGS[0].accounts.map(AccountId::new);
        let replacement = AccountId::new([15; 32]);
        CidByAccountId::<Runtime>::remove(main);
        AccountIdByCid::<Runtime>::insert(&first_cid, &replacement);
        CidByAccountId::<Runtime>::insert(&replacement, &first_cid);
        ReplaceCitizenWallets::on_runtime_upgrade();
        assert_eq!(Identity::binding_accounts(&first_cid), Some([replacement, first, second]));
    });
}

#[test]
fn wallet_migration_does_not_write_any_binding_if_a_target_account_conflicts() {
    use crate::migrations::{ReplaceCitizenWallets, WalletsReplaced, WALLET_BINDINGS};
    use frame_support::traits::OnRuntimeUpgrade;
    use identity::{AccountIdByCid, BackupAccountsByCid, CidByAccountId};

    new_test_ext().execute_with(|| {
        seed_wallet_migration();
        let first = &WALLET_BINDINGS[0];
        let first_cid: identity::CidNumberBound = first.cid.to_vec().try_into().unwrap();
        let last = WALLET_BINDINGS.last().unwrap();
        CidByAccountId::<Runtime>::insert(AccountId::new(last.accounts[2]), &first_cid);
        ReplaceCitizenWallets::on_runtime_upgrade();
        assert_eq!(WalletsReplaced::get(), Some(false));
        for binding in &WALLET_BINDINGS {
            let cid: identity::CidNumberBound = binding.cid.to_vec().try_into().unwrap();
            let previous = AccountId::new(binding.previous);
            assert_eq!(AccountIdByCid::<Runtime>::get(&cid), Some(previous.clone()));
            assert_eq!(CidByAccountId::<Runtime>::get(previous), Some(cid.clone()));
            assert!(!BackupAccountsByCid::<Runtime>::contains_key(&cid));
        }
        assert_eq!(CidByAccountId::<Runtime>::get(AccountId::new(first.accounts[0])), None);
    });
}

fn seed_appointment_people() -> Vec<identity::CidNumberBound> {
    use crate::migrations::{appointments::REMAINING, ReplaceCitizenWallets, WALLET_BINDINGS, WalletsReplaced};
    use frame_support::traits::OnRuntimeUpgrade;
    use identity::{AccountIdByCid, BackupAccountsByCid, CidByAccountId, CidRecord, CidRecordStatus, CidRegistry};

    seed_wallet_migration();
    ReplaceCitizenWallets::on_runtime_upgrade();
    assert_eq!(WalletsReplaced::get(), Some(true));
    for (index, raw) in REMAINING.into_iter().enumerate() {
        let cid = test_cid_number(raw);
        let [main, first, second] = [62, 63, 64].map(|byte| AccountId::new([byte + index as u8 * 3; 32]));
        CidRegistry::<Runtime>::insert(&cid, CidRecord {
            registrar_cid_number: test_cid_number(identity::SELF_OCCUPY_REGISTRAR),
            commitment: [0x11; 32],
            residence_province_code: Default::default(),
            residence_city_code: Default::default(),
            status: CidRecordStatus::Active,
            registered_at: 1,
            revoked_at: None,
        });
        AccountIdByCid::<Runtime>::insert(&cid, &main);
        BackupAccountsByCid::<Runtime>::insert(&cid, [first.clone(), second.clone()]);
        for account in [main, first, second] { CidByAccountId::<Runtime>::insert(account, &cid); }
    }
    WALLET_BINDINGS.iter().map(|item| item.cid).chain(REMAINING).map(test_cid_number).collect()
}

#[test]
fn migrated_seat_residences_are_reviewed_without_rewriting_identity() {
    use crate::migrations::{InstallCandidateIdentities, ReviewMigratedSeatResidences};
    use frame_support::{traits::{Hooks, OnRuntimeUpgrade}, weights::Weight};
    use identity::{AccountIdByCid, CidByAccountId, ResidentArea, SeatResidenceReview, SeatResidents,
        VotingEligibilityVersions, VotingIdentityByCid};

    new_test_ext().execute_with(|| {
        let people = seed_appointment_people();
        let (_, registrar, registry, role) = setup_frg_citizen_identity_admin();
        InstallCandidateIdentities::on_runtime_upgrade();
        let flush = || <Identity as Hooks<BlockNumber>>::on_idle(System::block_number(), Weight::MAX);
        flush();
        let migrated = &people[..18];
        let reviewed = migrated.iter().find(|cid| matches!(
            SeatResidents::<Runtime>::get(*cid), Some(ResidentArea::Town(..))
        )).expect("迁移批次含可映射但未核实的默认城镇");
        let previous_area = SeatResidents::<Runtime>::get(reviewed).unwrap();
        let previous_count = Identity::registered_seat_population(previous_area).unwrap();
        let default_identity = VotingIdentityByCid::<Runtime>::get(reviewed).unwrap();
        assert_eq!(default_identity.residence_city_code.as_slice(), b"001");
        assert_eq!(default_identity.residence_town_code.as_slice(), b"001");
        assert!(previous_count > 0);

        let corrected = migrated.iter().find(|cid| *cid != reviewed).unwrap();
        // 仅在隔离夹具中绑定可签名的钱包，走实际身份更新入口。
        let pair = sr25519::Pair::from_string("//seat-residence-migration", None).unwrap();
        let account = AccountId::new(pair.public().0);
        let old_account = AccountIdByCid::<Runtime>::get(corrected).unwrap();
        CidByAccountId::<Runtime>::remove(old_account);
        AccountIdByCid::<Runtime>::insert(corrected, &account);
        CidByAccountId::<Runtime>::insert(&account, corrected);
        System::set_block_number(System::block_number() + 1);
        let payload = build_voting_identity_payload(account, corrected, b"GD", b"001", b"001");
        let (version, expires, signature) = sign_citizen_identity_authorization(&pair, corrected, &payload);
        assert_ok!(Identity::update_voting_identity(
            RuntimeOrigin::signed(registrar), registry, role, payload, version, expires, signature,
        ));
        let missing_history = migrated.iter().find(|cid| *cid != reviewed && *cid != corrected).unwrap();
        VotingEligibilityVersions::<Runtime>::remove(missing_history, 0);

        ReviewMigratedSeatResidences::on_runtime_upgrade();
        assert_eq!(Identity::registered_seat_population(previous_area), None);
        flush();
        assert!(SeatResidenceReview::<Runtime>::contains_key(reviewed));
        assert!(SeatResidenceReview::<Runtime>::contains_key(missing_history));
        assert_eq!(SeatResidenceReview::<Runtime>::iter_keys().count(), 17);
        assert_eq!(SeatResidents::<Runtime>::get(reviewed), Some(ResidentArea::Unmapped));
        assert_eq!(VotingIdentityByCid::<Runtime>::get(reviewed), Some(default_identity));
        assert!(!SeatResidenceReview::<Runtime>::contains_key(corrected));
        assert_eq!(SeatResidents::<Runtime>::get(corrected), Some(ResidentArea::Town(*b"GD", *b"001", *b"001")));
        let expected = u64::from(previous_area == ResidentArea::Town(*b"GD", *b"001", *b"001"));
        assert_eq!(Identity::registered_seat_population(previous_area), Some(expected));
        assert_eq!(Identity::seat_city_population(*b"GD", *b"001"), None);
        ReviewMigratedSeatResidences::on_runtime_upgrade();
        flush();
        assert_eq!(SeatResidenceReview::<Runtime>::iter_keys().count(), 17);
        assert_eq!(Identity::registered_seat_population(previous_area), Some(expected));
    });
}

#[test]
fn seat_population_follows_signed_moves_and_batched_deregistration() {
    use entitybase::institution::closing::{Job, Jobs};
    use frame_support::{traits::Hooks, weights::Weight};
    use genesis::cid::country::area::{for_city_towns, for_province_cities};
    use identity::{ResidentArea, SeatResidenceReview, SeatResidents, VotingIdentityByCid};

    new_test_ext().execute_with(|| {
        let (_, registrar, registry, role) = setup_frg_citizen_identity_admin();
        let pair = sr25519::Pair::from_string("//seat-residence-moves", None).unwrap();
        let account = AccountId::new(pair.public().0);
        let cid = test_cid_number(&real_cid_number("seat-residence-moves", "CTZN", "1"));
        assert_ok!(self_occupy(account.clone(), cid.clone()));

        let districts = |province: [u8; 2]| {
            let mut results = Vec::new();
            assert!(for_province_cities(&province, |city| {
                let scope = [province[0], province[1], city[0], city[1], city[2]];
                assert!(for_city_towns(&scope, |town| results.push((province, city, town))));
            }));
            results
        };
        let local = districts(*b"GD");
        let first = local[0];
        let second = *local.iter().find(|area| area.1 == first.1 && **area != first).unwrap();
        let other_city = *local.iter().find(|area| area.1 != first.1).unwrap();
        let other_province = districts(*b"GZ")[0];
        // 权限夹具也有公民身份，给它单独的可核实辖区，避免影响被测人口。
        let registry_person = Identity::person_cid(&registrar).unwrap();
        let (province, city, town) = districts(*b"HB")[0];
        VotingIdentityByCid::<Runtime>::mutate(&registry_person, |identity| {
            let identity = identity.as_mut().unwrap();
            identity.residence_province_code = test_area_code(&province);
            identity.residence_city_code = test_area_code(&city);
            identity.residence_town_code = test_area_code(&town);
        });
        let population = |(province, city, town)| Identity::seat_town_population(province, city, town);
        let payload = |(province, city, town): ([u8; 2], [u8; 3], [u8; 3])| {
            build_voting_identity_payload(account.clone(), &cid, &province, &city, &town)
        };
        let input = payload(first);
        let (version, expires, signature) = sign_citizen_identity_authorization(&pair, &cid, &input);
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(registrar.clone()), registry.clone(), role.clone(), input, version, expires, signature,
        ));
        let flush = || <Identity as Hooks<BlockNumber>>::on_idle(System::block_number(), Weight::MAX);
        flush();
        assert_eq!(population(first), Some(1));

        Identity::review_migrated_seat_residence(&cid);
        flush();
        let input = payload(first);
        let (version, expires, signature) = sign_citizen_identity_authorization(&pair, &cid, &input);
        assert_noop!(Identity::update_voting_identity(
            RuntimeOrigin::signed(registrar.clone()), registry.clone(), role.clone(),
            payload(second), version, expires, signature.clone(),
        ), identity::Error::<Runtime>::InvalidCitizenSignature);
        assert!(SeatResidenceReview::<Runtime>::contains_key(&cid));
        assert_eq!(SeatResidents::<Runtime>::get(&cid), Some(ResidentArea::Unmapped));
        assert_ok!(Identity::update_voting_identity(
            RuntimeOrigin::signed(registrar.clone()), registry.clone(), role.clone(), input, version, expires, signature,
        ));
        flush();
        assert!(!SeatResidenceReview::<Runtime>::contains_key(&cid));
        assert_eq!(population(first), Some(1));

        for (from, to) in [(first, second), (second, other_city), (other_city, other_province)] {
            let input = payload(to);
            let (version, expires, signature) = sign_citizen_identity_authorization(&pair, &cid, &input);
            assert_ok!(Identity::update_voting_identity(
                RuntimeOrigin::signed(registrar.clone()), registry.clone(), role.clone(), input, version, expires, signature,
            ));
            assert_eq!(population(from), None);
            flush();
            assert_eq!(population(from), Some(0));
            assert_eq!(population(to), Some(1));
            assert_eq!(Identity::seat_city_population(to.0, to.1), Some(1));
            if (from.0, from.1) != (to.0, to.1) {
                assert_eq!(Identity::seat_city_population(from.0, from.1), Some(0));
            }
        }

        Jobs::insert(&cid, Job { started: System::block_number() });
        assert!(!Identity::deregister(&cid, 1).unwrap());
        assert_eq!(population(other_province), Some(1));
        let versions = identity::VotingEligibilityVersionCount::<Runtime>::get(&cid);
        for _ in 1..versions {
            assert!(!Identity::deregister(&cid, 1).unwrap());
        }
        assert!(Identity::deregister(&cid, 1).unwrap());
        flush();
        assert_eq!(population(other_province), Some(0));
        assert!(!SeatResidents::<Runtime>::contains_key(&cid));
        assert!(!SeatResidenceReview::<Runtime>::contains_key(&cid));
        flush();
        assert_eq!(population(other_province), Some(0));
    });
}

#[test]
fn appointment_migration_preserves_the_roster_if_candidate_migration_fails() {
    use crate::migrations::{AppointmentsInstalled, CandidatesInstalled, InstallAppointments, InstallCandidateIdentities};
    use entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER;
    use frame_support::traits::OnRuntimeUpgrade;
    use genesis::cid::country::country_cb::COUNTRY_CB;
    use identity::{BackupAccountsByCid, CandidateIdentityByCid, NextEligibilityRevision, VotingIdentityByCid};
    use publicentity::{InstitutionRoleAssignments, RoleCodeOf};

    new_test_ext().execute_with(|| {
        let people = seed_appointment_people();
        assert!(people.iter().all(|cid| !Identity::has_registered_candidate(cid)));
        let cid = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let role = RoleCodeOf::truncate_from(ROLE_CODE_COMMITTEE_MEMBER.to_vec());
        let before = InstitutionRoleAssignments::<Runtime>::get(&cid, &role);
        let revision = NextEligibilityRevision::<Runtime>::get();
        // 最后一条缺副账户，前面已处理的身份写入也必须全部回滚。
        BackupAccountsByCid::<Runtime>::remove(&people[17]);

        InstallCandidateIdentities::on_runtime_upgrade();
        InstallAppointments::on_runtime_upgrade();

        assert_eq!(CandidatesInstalled::get(), Some(false));
        assert_eq!(AppointmentsInstalled::get(), Some(false));
        assert_eq!(NextEligibilityRevision::<Runtime>::get(), revision);
        assert!(people.iter().all(|person| {
            !VotingIdentityByCid::<Runtime>::contains_key(person)
                && !CandidateIdentityByCid::<Runtime>::contains_key(person)
        }));
        assert_eq!(InstitutionRoleAssignments::<Runtime>::get(&cid, &role), before);
    });
}

#[test]
fn appointment_migration_installs_the_confirmed_roster_once_and_keeps_existing_members() {
    use crate::migrations::{appointments::PLANS, AppointmentsInstalled, CandidatesInstalled, InstallAppointments, InstallCandidateIdentities};
    use entitybase::{roles::*, InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus};
    use frame_support::traits::OnRuntimeUpgrade;
    use identity::{CandidateIdentity, CandidateIdentityByCid, CidRegistry, CitizenSex, CitizenStatus, NextEligibilityRevision, VotingEligibilityVersions, VotingIdentity, VotingIdentityByCid};
    use publicentity::{InstitutionRoleAssignments, RoleCodeOf};

    new_test_ext().execute_with(|| {
        let people = seed_appointment_people();
        let untouched = &people[18];
        {
            let cid = untouched;
            VotingIdentityByCid::<Runtime>::insert(cid, VotingIdentity {
                passport_valid_from: 20260101,
                passport_valid_until: 20360101,
                citizen_status: CitizenStatus::Normal,
                residence_province_code: test_area_code(b"GD"),
                residence_city_code: test_area_code(b"GZ"),
                residence_town_code: test_area_code(b"018"),
                updated_at: 1,
            });
            CandidateIdentityByCid::<Runtime>::insert(cid, CandidateIdentity {
                birth_province_code: test_area_code(b"GD"),
                birth_city_code: test_area_code(b"GZ"),
                birth_town_code: test_area_code(b"018"),
                family_name: "程".as_bytes().to_vec().try_into().unwrap(),
                given_name: "伟".as_bytes().to_vec().try_into().unwrap(),
                citizen_sex: CitizenSex::Male,
                birth_date: 20000101,
                updated_at: 1,
            });
        }
        let old_voting = VotingIdentityByCid::<Runtime>::get(untouched);
        let old_candidate = CandidateIdentityByCid::<Runtime>::get(untouched);
        let old_registry = CidRegistry::<Runtime>::get(untouched);
        for plan in PLANS {
            // 保留创世机构及岗位定义，以六个已核准机构的旧名册作为测试输入。
            let org = test_cid_number(plan.cid.as_bytes());
            if plan.private {
                assert!(privateentity::Institutions::<Runtime>::contains_key(&org));
                privateentity::Institutions::<Runtime>::mutate(&org, |info| info.as_mut().unwrap().legal_representative = None);
                let _ = privateentity::InstitutionRoleAssignments::<Runtime>::clear_prefix(&org, u32::MAX, None);
            } else {
                assert!(publicentity::Institutions::<Runtime>::contains_key(&org));
                publicentity::Institutions::<Runtime>::mutate(&org, |info| info.as_mut().unwrap().legal_representative = None);
                let _ = InstitutionRoleAssignments::<Runtime>::clear_prefix(&org, u32::MAX, None);
            }
        }
        let nrc = test_cid_number(PLANS[0].cid.as_bytes());
        let committee = RoleCodeOf::truncate_from(ROLE_CODE_COMMITTEE_MEMBER.to_vec());
        let preserve = InstitutionAssignment {
            cid_number: nrc.clone(),
            role_code: committee.clone(),
            person_cid: people[0].clone(),
            term_start: 0,
            term_end: 0,
            assignment_source: InstitutionAssignmentSource::Genesis,
            assignment_source_ref: b"existing seat".to_vec().try_into().unwrap(),
            assignment_status: InstitutionAssignmentStatus::Active,
        };
        let outside = test_cid_number(b"CN807-CTZN6-728459044-2026");
        let retired = InstitutionAssignment { person_cid: outside.clone(), ..preserve.clone() };
        let old: publicentity::roles::RoleAssignmentsOf<Runtime> = vec![preserve.clone(), retired].try_into().unwrap();
        PublicEntity::put_role_assignments(&nrc, &committee, old);

        let revision_before = NextEligibilityRevision::<Runtime>::get();
        InstallCandidateIdentities::on_runtime_upgrade();
        assert_eq!(CandidatesInstalled::get(), Some(true));
        assert_eq!(NextEligibilityRevision::<Runtime>::get(), revision_before + 18);
        let upgrade_block = System::block_number() + 1;
        for person in &people[..18] {
            assert!(Identity::has_registered_candidate(person));
            let voting = VotingIdentityByCid::<Runtime>::get(person).unwrap();
            assert_eq!(voting.updated_at, upgrade_block);
            assert_eq!(VotingEligibilityVersions::<Runtime>::get(person, 0).unwrap().identity, voting);
            assert_eq!(CandidateIdentityByCid::<Runtime>::get(person).unwrap().updated_at, upgrade_block);
        }
        let fifth = CandidateIdentityByCid::<Runtime>::get(&people[4]).unwrap();
        assert_eq!((fifth.family_name.as_slice(), fifth.given_name.as_slice()), ("张".as_bytes(), "无忌".as_bytes()));
        let seventh = CandidateIdentityByCid::<Runtime>::get(&people[6]).unwrap();
        assert_eq!(seventh.birth_province_code.as_slice(), b"HB");
        assert_eq!(VotingIdentityByCid::<Runtime>::get(&people[6]).unwrap().residence_province_code.as_slice(), b"HB");
        assert_eq!(VotingIdentityByCid::<Runtime>::get(untouched), old_voting);
        assert_eq!(CandidateIdentityByCid::<Runtime>::get(untouched), old_candidate);
        assert_eq!(CidRegistry::<Runtime>::get(untouched), old_registry);
        assert_eq!(InstitutionRoleAssignments::<Runtime>::get(&nrc, &committee).len(), 2);

        InstallAppointments::on_runtime_upgrade();
        assert_eq!(AppointmentsInstalled::get(), Some(true));
        let members = InstitutionRoleAssignments::<Runtime>::get(&nrc, &committee);
        assert_eq!(members.len(), 19);
        assert!(members.contains(&preserve));
        assert!(!publicentity::PersonAssignments::<Runtime>::contains_key(&outside, (&nrc, &committee)));
        assert!(members.iter().any(|row| row.person_cid == people[17]));

        let frg = test_cid_number(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes());
        let commissioner = RoleCodeOf::truncate_from(ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER.to_vec());
        let commissioners = InstitutionRoleAssignments::<Runtime>::get(&frg, &commissioner);
        assert_eq!(commissioners.len(), 19);
        assert!(people.iter().all(|person| commissioners.iter().any(|row| row.person_cid == *person)));
        for plan in PLANS {
            let org = test_cid_number(plan.cid.as_bytes());
            for (code, numbers) in plan.roles {
                let role = RoleCodeOf::truncate_from(code.to_vec());
                let rows = if plan.private { privateentity::InstitutionRoleAssignments::<Runtime>::get(&org, &role) }
                    else { InstitutionRoleAssignments::<Runtime>::get(&org, &role) };
                assert_eq!(rows.len(), numbers.len());
                assert!(numbers.iter().all(|number| rows.iter().any(|row| {
                    row.person_cid == people[usize::from(*number) - 1]
                        && row.assignment_status == InstitutionAssignmentStatus::Active
                })));
            }
            for role in [ROLE_CODE_SYSTEM_ADMINISTRATOR, ROLE_CODE_ACCOUNT_ADMINISTRATOR] {
                let role = RoleCodeOf::truncate_from(role.to_vec());
                let rows = if plan.private { privateentity::InstitutionRoleAssignments::<Runtime>::get(&org, &role) }
                    else { InstitutionRoleAssignments::<Runtime>::get(&org, &role) };
                assert_eq!(rows.len(), 3);
                assert!(people[16..].iter().all(|member| rows.iter().any(|assignment| assignment.person_cid == *member)));
            }
        }
        let revision = publicentity::AppointmentRevision::<Runtime>::get(&nrc);
        InstallCandidateIdentities::on_runtime_upgrade();
        InstallAppointments::on_runtime_upgrade();
        assert_eq!(NextEligibilityRevision::<Runtime>::get(), revision_before + 18);
        assert_eq!(publicentity::AppointmentRevision::<Runtime>::get(&nrc), revision);
        assert_eq!(InstitutionRoleAssignments::<Runtime>::get(&nrc, &committee), members);
    });
}
