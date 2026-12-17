//! 登记和名称索引 / Registration and name indexing

use super::*;
use engingcore::InternalVoteEngine as _;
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
            initial: entitybase::registration::InitialInstitutionRoles {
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
        let proposal_before = VotingEngine::next_proposal_id();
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
            <<Test as crate::Config>::MaxRoleEntries as frame_support::traits::Get<u32>>::get()
        );
        assert!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &fixed.role_code).is_empty());
        assert_eq!(VotingEngine::next_proposal_id(), proposal_before);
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
                initial: entitybase::registration::InitialInstitutionRoles {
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
            assert_ok!(PrivateEntity::register_institution(
                RuntimeOrigin::signed(registrar()),
                cid,
                registration,
                actor.clone(),
                role.clone(),
            ));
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
        let [full, short, full_zh, short_zh, full_en, short_en] = replacements;
        assert_ok!(PrivateEntity::update_institution(
            RuntimeOrigin::signed(registrar()),
            first,
            full,
            short,
            full_zh,
            short_zh,
            full_en,
            short_en,
            actor.to_vec(),
            role.to_vec(),
        ));
        assert_eq!(pallet::InstitutionNameCounts::<Test>::get(key), 1);
    });
}
