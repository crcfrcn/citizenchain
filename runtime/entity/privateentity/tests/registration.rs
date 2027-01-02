//! 登记和名称索引 / Registration and name indexing

use entitybase::institution_name::{TradeArea, TradeName};

use super::*;

#[test]
fn registration_area_backfill_resumes_and_counts_existing_education_branches_once() {
    use frame_support::{traits::{Get, Hooks}, weights::{RuntimeDbWeight, Weight}};
    new_test_ext().execute_with(|| {
        let template = generated_cid("area-template", "SFLP");
        assert_ok!(super::accounts::register(&template));
        let school = generated_cid("area-school", "SFSC");
        let branch = generated_cid("area-school-branch", "UNIN");
        let mut row = Institutions::<Test>::get(&template).unwrap();
        row.institution_code = *b"SFSC";
        Institutions::<Test>::insert(&school, row.clone());
        row.institution_code = *b"UNIN";
        Institutions::<Test>::insert(&branch, row);
        RegisteredParent::<Test>::insert(&branch, &school);
        InstitutionAreaBackfill::<Test>::put((false, None::<pallet::CidNumberOf<Test>>));
        assert_eq!(PrivateEntity::registration_area(&school), None);
        assert_eq!(PrivateEntity::registration_area(&branch), None);

        let db: RuntimeDbWeight = <Test as frame_system::Config>::DbWeight::get();
        let one_row = db.reads_writes(8, 4).saturating_add(Weight::from_parts(70_000_000, 16_384));
        PrivateEntity::backfill_registration_areas(one_row);
        assert!(InstitutionAreaBackfill::<Test>::get().1.is_some());
        assert!(!InstitutionAreaBackfill::<Test>::get().0);
        PrivateEntity::on_idle(1, Weight::MAX);

        let area = PrivateEntity::registration_area(&school).unwrap();
        assert_eq!(PrivateEntity::registration_area(&branch), Some(area));
        assert_eq!(EducationBranches::<Test>::get(&school), 1);
        assert_eq!(EducationBranchesAt::<Test>::get(&school, area), 1);
        assert!(PrivateEntity::registration_parent_covers(&school, &branch));
        InstitutionAreaBackfill::<Test>::put((false, None::<pallet::CidNumberOf<Test>>));
        PrivateEntity::backfill_registration_areas(Weight::MAX);
        assert_eq!(EducationBranches::<Test>::get(&school), 1);
        assert_eq!(EducationBranchesAt::<Test>::get(&school, area), 1);
        assert_ok!(PrivateEntity::remove_registration_area(&branch));
        assert_eq!(EducationBranches::<Test>::get(&school), 0);
        assert_eq!(EducationBranchesAt::<Test>::get(&school, area), 0);
    });
}
use voteengine::InternalVoteEngine as _;
use frame_support::traits::GetCallName;

#[test]
fn direct_institution_creation_call_is_permanently_absent() {
    let calls = <pallet::Call<Test> as GetCallName>::get_call_names();
    assert!(!calls.contains(&"propose_create_private_institution"));
}

#[test]
fn create_uses_cid_as_the_only_institution_identity() {
    new_test_ext().execute_with(|| {
        let cid_number = generated_cid("private-create", "SFLP");
        let code = code_bytes("SFLP");
        assert_ok!(create_institution(
            cid_number.clone(),
            code,
            initial_accounts(&[
                (crate::RESERVED_NAME_MAIN, 0),
                (crate::RESERVED_NAME_PAY, 0)
            ]),
        ));

        let main_account = account_of(&cid_number, crate::RESERVED_NAME_MAIN);
        let pay_account = account_of(&cid_number, crate::RESERVED_NAME_PAY);
        assert_ne!(main_account, pay_account);
        assert!(pallet::Institutions::<Test>::contains_key(&cid_number));
        assert_eq!(
            pallet::InstitutionAccounts::<Test>::get(
                &cid_number,
                account_name(crate::RESERVED_NAME_MAIN)
            )
            .map(|item| item.account_id),
            Some(main_account.clone())
        );
        assert_eq!(
            pallet::AccountRegisteredCid::<Test>::get(&pay_account).map(|item| item.cid_number),
            Some(cid_number.clone())
        );

        // 管理员和投票阈值均按 CID 寻址，机构账户不再充当管理员根或阈值 key。 / Administrators and voting thresholds are addressed according to CID, and institutional accounts no longer act as administrator root or threshold key.
        assert_eq!(
            InternalVote::active_institution_threshold(code, cid_number.as_slice()),
            Some(2)
        );
        assert!(pallet::InstitutionRoles::<Test>::contains_key(
            &cid_number,
            crate::RoleCodeOf::try_from(entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec())
                .expect("LR 岗位码必须受界")
        ));
        assert!(pallet::InstitutionRoleAssignments::<Test>::get(
            &cid_number,
            crate::RoleCodeOf::try_from(entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec())
                .expect("LR 岗位码必须受界")
        )
        .is_empty());
    });
}

#[test]
fn private_direct_registration_rolls_back_ownership_and_accounts_on_invalid_representative() {
    new_test_ext().execute_with(|| {
        let cid = generated_cid("direct-registry-private", "SFLP");
        let actor =
            pallet::CidNumberOf::<Test>::try_from(b"GD001-FRG00-000000001-2026".to_vec()).unwrap();
        let role = crate::RoleCodeOf::try_from(b"REGISTRY-ROLE".to_vec()).unwrap();
        let first = fixture_person(&admin(1), "CTZN").to_vec();
        let mut payload = entitybase::institution_governance::NewInstitutionRegistration {
            trade_name: None,
            payment: None,
            initial: entitybase::registration::InitialInstitutionRoles {
            system_administrators: (0..2).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
            account_administrators: (0..3).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
            ..Default::default()
        },
            names: core::array::from_fn(|_| b"Registered institution".to_vec()),
            town_code: vec![],
            parent_cid: None,
            representative: entitybase::LegalRepresentative {
                family_name: b"Li".to_vec(),
                given_name: b"Ming".to_vec(),
                person_cid: vec![0; 33],
            },
        };
        let trade = TradeName::unregistered(TradeArea::City, b"Registryfixture").unwrap();
        payload.names = trade.full_names(&cid).unwrap();
        payload.trade_name = Some(trade);
        let proposal_before = VoteEngine::next_proposal_id();
        let result = PrivateEntity::register_institution(
            RuntimeOrigin::signed(registrar()),
            cid.clone(),
            payload.clone(),
            actor.clone(),
            role.clone(),
        );
        assert!(result.is_err());
        assert!(!pallet::Institutions::<Test>::contains_key(&cid));
        assert!(!pallet::InstitutionRegistrarByCid::<Test>::contains_key(
            &cid
        ));
        assert!(pallet::InstitutionAccounts::<Test>::iter_prefix(&cid)
            .next()
            .is_none());
        payload.representative.person_cid = first;
        assert_ok!(PrivateEntity::register_institution(
            RuntimeOrigin::signed(registrar()),
            cid.clone(),
            payload,
            actor.clone(),
            role,
        ));
        assert_eq!(
            pallet::InstitutionRegistrarByCid::<Test>::get(&cid),
            Some(actor)
        );
        assert_eq!(
            pallet::InstitutionGovernanceThresholds::<Test>::get(&cid),
            None
        );
        let fixed = PrivateEntity::system_administrator(&cid).unwrap();
        assert_eq!(
            fixed.seats,
            entitybase::seats::SYSTEM_LIMIT
        );
        assert_eq!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &fixed.role_code).len(), 2);
        assert_eq!(VoteEngine::next_proposal_id(), proposal_before);
    });
}

#[test]
fn name_backfill_keeps_legacy_duplicates_reserved_until_the_last_rename() {
    use entitybase::institution_name::{conflict_keys, Field, Scope};
    use frame_support::{
        traits::{Get, Hooks},
        weights::{RuntimeDbWeight, Weight},
    };

    new_test_ext().execute_with(|| {
        let first = generated_cid("legacy-first", "SFLP");
        let second = generated_cid("legacy-second", "SFLP");
        let actor =
            pallet::CidNumberOf::<Test>::try_from(b"GD001-FRG00-000000001-2026".to_vec()).unwrap();
        let role = crate::RoleCodeOf::try_from(b"REGISTRY-ROLE".to_vec()).unwrap();
        let rep = fixture_person(&admin(1), "CTZN").to_vec();
        for (cid, name) in [
            (first.clone(), b"First".as_slice()),
            (second.clone(), b"Second".as_slice()),
        ] {
            let registration = entitybase::institution_governance::NewInstitutionRegistration {
                trade_name: None,
                payment: None,
                initial: entitybase::registration::InitialInstitutionRoles {
            system_administrators: (0..2).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
            account_administrators: (0..3).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
            ..Default::default()
        },
                names: core::array::from_fn(|_| name.to_vec()),
                town_code: vec![],
                parent_cid: None,
                representative: entitybase::LegalRepresentative {
                    family_name: b"Li".to_vec(),
                    given_name: b"Ming".to_vec(),
                    person_cid: rep.clone(),
                },
            };
            let mut registration = registration;
            let trade = TradeName::unregistered(TradeArea::City, name).unwrap();
            registration.names = trade.full_names(&cid).unwrap();
            registration.trade_name = Some(trade);
            let legacy_cid = cid.clone();
            assert_ok!(PrivateEntity::register_institution(
                RuntimeOrigin::signed(registrar()),
                cid,
                registration,
                actor.clone(),
                role.clone(),
            ));
            pallet::InstitutionTradeNames::<Test>::remove(&legacy_cid);
            pallet::Institutions::<Test>::mutate(&legacy_cid, |record| {
                let record = record.as_mut().unwrap();
                record.full_name = account_name(name);
                record.full_name_zh = account_name(name);
                record.full_name_en = account_name(name);
            });
        }
        pallet::Institutions::<Test>::mutate(&second, |record| {
            record.as_mut().unwrap().full_name_en = b"FIRST".to_vec().try_into().unwrap();
        });
        let _ = pallet::InstitutionNameCounts::<Test>::clear(u32::MAX, None);
        pallet::InstitutionNameIndex::<Test>::kill();
        let db: RuntimeDbWeight = <Test as frame_system::Config>::DbWeight::get();
        let one_row = Weight::from_parts(15_000_000, 36_864).saturating_add(db.reads_writes(9, 7));
        PrivateEntity::on_idle(1, one_row);
        let partial = pallet::InstitutionNameIndex::<Test>::get();
        assert!(partial.cursor.is_some() && !partial.ready);
        PrivateEntity::on_idle(2, Weight::from_parts(1_000_000_000, 1_000_000));
        assert!(pallet::InstitutionNameIndex::<Test>::get().ready);
        let key = conflict_keys(Field::English, "first", Scope::Nationwide)[0].unwrap();
        assert_eq!(pallet::InstitutionNameCounts::<Test>::get(key), 2);

        let replacements: [pallet::AccountNameOf<Test>; 6] =
            core::array::from_fn(|_| b"Updated".to_vec().try_into().unwrap());
        assert_ok!(submit_registration_names(&first, replacements));
        assert_eq!(pallet::InstitutionNameCounts::<Test>::get(key), 1);
    });
}

fn self_registration_fixture(
    who: &AccountId32,
    cid: &CidNumberOf<Test>,
    parent_cid: Option<CidNumberOf<Test>>,
    count: u8,
) -> crate::self_registration::RegistrationOf<Test> {
    use crate::self_registration::{Administrator, Registration, approval_message, approval_payload};
    let mut registration: crate::self_registration::RegistrationOf<Test> = Registration {
        trade_name: None,
        recipient: [0; 32],
        names: [b"Self full".as_slice(), b"Self short", b"Local full", b"Local short", b"English full", b"English short"]
            .map(account_name),
        parent_cid,
        representative: entitybase::LegalRepresentative {
            family_name: account_name(b"Family"), given_name: account_name(b"Given"),
            person_cid: fixture_person(who, "CTZN"),
        },
        expires_at: <TestTimeProvider as frame_support::traits::UnixTime>::now().as_secs() + 60,
        administrators: (0..count).map(|index| {
            let wallet = if index == 0 { who.clone() } else { admin(index + 4) };
            let cid = fixture_person(&wallet, "NATP");
            Administrator { cid, wallet, signature: Default::default() }
        }).collect::<Vec<_>>().try_into().unwrap(),
    };
    let trade = TradeName::unregistered(TradeArea::City, b"SelfFixture").unwrap();
    registration.names = trade.full_names(cid).unwrap().map(|name| account_name(&name));
    registration.trade_name = Some(trade);
    let payload = approval_payload(&System::block_hash(0), cid, who, &registration);
    for (index, administrator) in registration.administrators.iter_mut().enumerate() {
        administrator.signature = approval_message(&payload, index as u32).to_vec().try_into().unwrap();
    }
    registration
}

fn enable_self_registration_city(cid: &CidNumberOf<Test>) -> CidNumberOf<Test> {
    let parts = genesis::cid::number::parse_cid_number_parts_bytes(cid).unwrap();
    let registrar = genesis::cid::official::city_registry_cid(parts.r5.as_bytes()).unwrap();
    sp_io::storage::set(&[b"self-registration-test-city:", registrar.as_bytes()].concat(), &[1]);
    registrar.into_bytes().try_into().unwrap()
}

#[test]
fn self_registration_rejects_branches_and_corporations_and_assigns_local_registry() {
    new_test_ext().execute_with(|| {
        let who = admin(1);
        let parent = generated_cid("self-registration-parent", "SFLP");
        assert_ok!(create_institution(parent.clone(), code_bytes("SFLP"), initial_accounts(&[
            (crate::RESERVED_NAME_MAIN, 0), (crate::RESERVED_NAME_PAY, 0),
        ])));
        let cid: CidNumberOf<Test> = genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "self-registration-branch",
                p1: if genesis::cid::number::parse_cid_number_parts_bytes(&parent).unwrap().profit { "1" } else { "0" },
                province_code: "NX", province_name: "宁夏回族自治区", city_code: "013", city_name: "异地分支测试市",
                year: 2026, institution: "UNIN",
            },
        ).unwrap().into_bytes().try_into().unwrap();
        assert_ne!(
            genesis::cid::number::cid_scope_codes(&parent).unwrap(),
            genesis::cid::number::cid_scope_codes(&cid).unwrap(),
        );
        for (blocked, owner) in [(cid, Some(parent)), (generated_cid("restricted", "SFGF"), None)] {
            enable_self_registration_city(&blocked);
            let registration = self_registration_fixture(&who, &blocked, owner, 5);
            frame_support::assert_noop!(
                PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), blocked, registration),
                pallet::Error::<Test>::InvalidInstitutionCode,
            );
        }
        let cid = generated_cid("self-registration-local", "SFLP");
        let expected_registry = enable_self_registration_city(&cid);
        let registration = self_registration_fixture(&who, &cid, None, 5);
        let administrator = registration.administrators[0].cid.clone();

        let encoded = pallet::Call::<Test>::self_registration {
            cid_number: cid.clone(), registration: registration.clone(),
        }.encode();
        assert_eq!(encoded[0], 7);
        assert_ok!(PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid.clone(), registration.clone()));
        assert_eq!(pallet::SelfRegistrations::<Test>::get(&cid), Some(None));
        assert_eq!(pallet::InstitutionRegistrarByCid::<Test>::get(&cid), Some(expected_registry));
        let role = PrivateEntity::system_administrator(&cid).unwrap();
        let rows = crate::InstitutionRoleAssignments::<Test>::get(&cid, role.role_code);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].person_cid, administrator);
        assert_eq!(registration.representative.person_cid, administrator);
        assert!(pallet::Institutions::<Test>::contains_key(&cid));
        frame_support::assert_noop!(
            PrivateEntity::self_registration(RuntimeOrigin::signed(who), cid, registration),
            pallet::Error::<Test>::CidAlreadyRegistered,
        );
    });
}

#[test]
fn self_registration_rejects_wrong_signer_missing_city_and_duplicate_administrators() {
    new_test_ext().execute_with(|| {
        let who = admin(1);
        let cid = generated_cid("self-registration-guards", "SFLP");
        let registration = self_registration_fixture(&who, &cid, None, 4);
        frame_support::assert_noop!(
            PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid.clone(), registration.clone()),
            pallet::Error::<Test>::RegistryAuthorityDenied,
        );
        enable_self_registration_city(&cid);
        frame_support::assert_noop!(
            PrivateEntity::self_registration(RuntimeOrigin::signed(admin(3)), cid.clone(), registration.clone()),
            pallet::Error::<Test>::InvalidAssignmentPerson,
        );
        for count in 0..2 {
            frame_support::assert_noop!(
                PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid.clone(), self_registration_fixture(&who, &cid, None, count)),
                pallet::Error::<Test>::TooFewRegistrationAdministrators,
            );
        }
        let mut wrong_approval = registration.clone();
        wrong_approval.administrators[0].signature = wrong_approval.administrators[1].signature.clone();
        frame_support::assert_noop!(
            PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid.clone(), wrong_approval),
            pallet::Error::<Test>::InvalidRegistrationApproval,
        );
        let mut registration = registration;
        let duplicate = registration.administrators[0].clone();
        registration.administrators.try_push(duplicate).unwrap();
        frame_support::assert_noop!(
            PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid.clone(), registration),
            pallet::Error::<Test>::DuplicateAssignment,
        );
        assert!(!pallet::Institutions::<Test>::contains_key(&cid));
        assert!(!pallet::SelfRegistrations::<Test>::contains_key(&cid));

        let minimal = self_registration_fixture(&who, &cid, None, 2);
        frame_support::assert_ok!(PrivateEntity::self_registration(RuntimeOrigin::signed(who), cid.clone(), minimal));
        assert!(pallet::SelfRegistrations::<Test>::contains_key(&cid));
    });
}

#[test]
fn self_registration_rejects_public_codes_and_unattached_branches() {
    new_test_ext().execute_with(|| {
        let who = admin(1);
        let public = generated_cid("self-registration-public", "CGOV");
        let branch = generated_cid("self-registration-unattached", "UNIN");
        enable_self_registration_city(&branch);
        for cid in [public, branch] {
            let registration = self_registration_fixture(&who, &cid, None, 4);
            frame_support::assert_noop!(
                PrivateEntity::self_registration(RuntimeOrigin::signed(who.clone()), cid, registration.clone()),
                pallet::Error::<Test>::InvalidInstitutionCode,
            );
        }
    });
}

#[test]
fn private_and_church_schools_require_registry_registration() {
    new_test_ext().execute_with(|| {
        let representative = admin(1);
        let actor = pallet::CidNumberOf::<Test>::try_from(b"GD001-FRG00-000000001-2026".to_vec()).unwrap();
        let role = crate::RoleCodeOf::try_from(b"REGISTRY-ROLE".to_vec()).unwrap();
        for kind in ["SUN", "JUN", "SFSC", "JSCH"] {
            let cid = generated_cid(kind, kind);
            enable_self_registration_city(&cid);
            let self_registration = self_registration_fixture(&representative, &cid, None, 2);
            frame_support::assert_noop!(
                PrivateEntity::self_registration(RuntimeOrigin::signed(representative.clone()), cid.clone(), self_registration),
                pallet::Error::<Test>::InvalidInstitutionCode,
            );
            let trade = TradeName::unregistered(TradeArea::City, kind.as_bytes()).unwrap();
            let registration = entitybase::institution_governance::NewInstitutionRegistration {
                names: trade.full_names(&cid).unwrap(),
                trade_name: Some(trade),
                payment: None,
                initial: entitybase::registration::InitialInstitutionRoles {
                    system_administrators: (0..2).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                    account_administrators: (0..3).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                    ..Default::default()
                },
                town_code: vec![],
                parent_cid: None,
                representative: entitybase::LegalRepresentative {
                    family_name: b"Li".to_vec(), given_name: b"Ming".to_vec(),
                    person_cid: fixture_person(&representative, "CTZN").to_vec(),
                },
            };
            assert_ok!(PrivateEntity::register_institution(
                RuntimeOrigin::signed(registrar()), cid.clone(), registration, actor.clone(), role.clone(),
            ));
            assert_eq!(pallet::InstitutionRegistrarByCid::<Test>::get(&cid), Some(actor.clone()));
            assert!(!pallet::SelfRegistrations::<Test>::contains_key(&cid));
        }
    });
}

#[test]
fn registry_stores_joint_stock_parent_atomically() {
    new_test_ext().execute_with(|| {
        let actor = pallet::CidNumberOf::<Test>::try_from(b"GD001-FRG00-000000001-2026".to_vec()).unwrap();
        let role = crate::RoleCodeOf::try_from(b"REGISTRY-ROLE".to_vec()).unwrap();
        let company = generated_cid("official-company", "SFGF");
        let branch: CidNumberOf<Test> = genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "official-branch", p1: "1", province_code: "GD",
                province_name: "广东省", city_code: "001", city_name: "荔湾市",
                year: 2026, institution: "UNIN",
            },
        ).unwrap().into_bytes().try_into().unwrap();
        for (cid, parent, name) in [
            (company.clone(), None, "Company"),
            (branch.clone(), Some(company.to_vec()), "Branch"),
        ] {
            let data = entitybase::institution_governance::NewInstitutionRegistration {
                trade_name: None,
                payment: None,
                initial: entitybase::registration::InitialInstitutionRoles {
                    system_administrators: (0..2).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                    account_administrators: (0..3).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                    ..Default::default()
                },
                names: core::array::from_fn(|_| name.as_bytes().to_vec()),
                town_code: vec![],
                parent_cid: parent,
                representative: entitybase::LegalRepresentative {
                    family_name: b"Li".to_vec(), given_name: b"Ming".to_vec(),
                    person_cid: fixture_person(&admin(1), "CTZN").to_vec(),
                },
            };
            let mut data = data;
            let trade = TradeName::unregistered(TradeArea::City, name.as_bytes()).unwrap();
            data.names = trade.full_names(&cid).unwrap();
            data.trade_name = Some(trade);
            assert_ok!(PrivateEntity::register_institution(RuntimeOrigin::signed(registrar()), cid.clone(), data, actor.clone(), role.clone()));
            assert!(!pallet::SelfRegistrations::<Test>::contains_key(&cid));
            assert!(pallet::InstitutionAccounts::<Test>::contains_key(&cid,account_name(genesis::accounts::RESERVED_NAME_CLEARING)));
        }
        assert_eq!(pallet::RegisteredParent::<Test>::get(&branch), Some(company));
    });
}


#[test]
fn registered_trade_name_blocks_nonregistered_variants_and_checks_reuse_proof() {
    use entitybase::institution_name::TradeProof;
    new_test_ext().execute_with(|| {
        let cid = generated_cid("trade-root", "SFLP");
        let other = generated_cid("trade-variant", "SFLP");
        let actor = pallet::CidNumberOf::<Test>::try_from(b"GD001-FRG00-000000001-2026".to_vec()).unwrap();
        let role = crate::RoleCodeOf::try_from(b"REGISTRY-ROLE".to_vec()).unwrap();
        let register = |target: &CidNumberOf<Test>, trade: TradeName| {
            let payload = entitybase::institution_governance::NewInstitutionRegistration {
                names: trade.full_names(target).unwrap(),
                trade_name: Some(trade),
                payment: None,
                initial: entitybase::registration::InitialInstitutionRoles {
                    system_administrators: (0..2).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                    account_administrators: (0..3).map(|n| fixture_person(&admin(n), "CTZN").to_vec()).collect(),
                    ..Default::default()
                },
                town_code: vec![],
                parent_cid: None,
                representative: entitybase::LegalRepresentative {
                    family_name: b"Li".to_vec(),
                    given_name: b"Ming".to_vec(),
                    person_cid: fixture_person(&admin(1), "CTZN").to_vec(),
                },
            };
            PrivateEntity::register_institution(
                RuntimeOrigin::signed(registrar()), target.clone(), payload, actor.clone(), role.clone(),
            )
        };
        let mut root = TradeName::unregistered(TradeArea::City, "途遇".as_bytes()).unwrap();
        let proof = TradeProof {
            root: "途遇".as_bytes().to_vec().try_into().unwrap(),
            holder: [1; 32], certificate: [2; 32], evidence: [2; 32],
        };
        root.proof = Some(proof.clone());
        assert_ok!(register(&cid, root));
        let mut variant = TradeName::unregistered(TradeArea::City, "途遇科技".as_bytes()).unwrap();
        frame_support::assert_noop!(register(&other, variant.clone()), sp_runtime::DispatchError::Other("ProtectedTradeName"));

        use crate::self_registration::{approval_message, approval_payload};
        let who = admin(1);
        enable_self_registration_city(&other);
        let mut registration = self_registration_fixture(&who, &other, None, 2);
        registration.names = variant.full_names(&other).unwrap().map(|name| account_name(&name));
        registration.trade_name = Some(variant.clone());
        let payload = approval_payload(&System::block_hash(0), &other, &who, &registration);
        for (index, administrator) in registration.administrators.iter_mut().enumerate() {
            administrator.signature = approval_message(&payload, index as u32).to_vec().try_into().unwrap();
        }
        frame_support::assert_noop!(
            PrivateEntity::self_registration(RuntimeOrigin::signed(who), other.clone(), registration),
            sp_runtime::DispatchError::Other("ProtectedTradeName"),
        );

        variant.proof = Some(TradeProof { holder: [3; 32], evidence: [4; 32], ..proof.clone() });
        frame_support::assert_noop!(register(&other, variant.clone()), sp_runtime::DispatchError::Other("TradeNameProofMismatch"));
        variant.proof = Some(TradeProof { evidence: [4; 32], ..proof });
        assert_ok!(register(&other, variant.clone()));
        assert_eq!(InstitutionTradeNames::<Test>::get(other), Some(variant));
    });
}
