//! 用正式登记调用核对协议账户、反向索引与通知。 / Check account registration, reverse indexes and hooks through the dispatchable.

use super::*;

pub(super) fn register(cid: &pallet::CidNumberOf<Test>) -> sp_runtime::DispatchResult {
    let person_cid = fixture_person(&admin(9), "CTZN").to_vec();
    let payload = entitybase::registration::NewInstitutionRegistration {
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
            person_cid,
        },
    };
    let mut payload = payload;
    let trade = entitybase::institution_name::TradeName::unregistered(
        entitybase::institution_name::TradeArea::City, b"Accountfixture",
    ).unwrap();
    payload.names = trade.full_names(&cid).unwrap();
    payload.trade_name = Some(trade);
    PrivateEntity::register_institution(
        RuntimeOrigin::signed(registrar()),
        cid.clone(),
        payload,
        b"GD001-FRG00-000000001-2026".to_vec().try_into().unwrap(),
        b"REGISTRY-ROLE".to_vec().try_into().unwrap(),
    )
}

#[test]
fn registration_writes_both_account_indexes_and_notifies_each_address() {
    new_test_ext().execute_with(|| {
        let cid = generated_cid("registration-indexes", "SFLP");
        let before = VoteEngine::next_proposal_id();
        assert_ok!(register(&cid));
        assert_eq!(VoteEngine::next_proposal_id(), before);
        assert_eq!(
            pallet::InstitutionAccounts::<Test>::iter_prefix(&cid).count(),
            2
        );
        for raw in [crate::RESERVED_NAME_MAIN, crate::RESERVED_NAME_PAY] {
            let name = account_name(raw);
            let (address, _) = PrivateEntity::derive_institution_account(&cid, raw).unwrap();
            let info = pallet::InstitutionAccounts::<Test>::get(&cid, &name).unwrap();
            assert_eq!(info.account_id, address);
            assert_eq!(info.initial_balance, 0);
            let reverse = pallet::AccountRegisteredCid::<Test>::get(&address).unwrap();
            assert_eq!(reverse.cid_number, cid);
            assert_eq!(reverse.account_name, name);
            assert!(sp_io::storage::exists(&codec::Encode::encode(&(
                b"evm-receive-registration",
                &address
            ))));
        }
    });
}

#[test]
fn protocol_accounts_are_automatically_created_with_zero_balance() {
    new_test_ext().execute_with(|| {
        let zero_cid = generated_cid("private-zero", "SFLP");
        assert_ok!(register(&zero_cid));
        assert_eq!(
            pallet::InstitutionAccounts::<Test>::get(
                &zero_cid,
                account_name(crate::RESERVED_NAME_MAIN)
            )
            .expect("主账户必须存在")
            .initial_balance,
            0
        );

        assert_eq!(
            pallet::InstitutionAccounts::<Test>::get(
                &zero_cid,
                account_name(crate::RESERVED_NAME_PAY)
            )
            .expect("公民付账户必须存在")
            .initial_balance,
            0
        );
    });
}

#[test]
fn creation_derives_protocol_accounts_without_client_account_input() {
    new_test_ext().execute_with(|| {
        let cid_number = generated_cid("private-missing-fee", "SFLP");
        assert_ok!(register(&cid_number));
        assert!(pallet::InstitutionAccounts::<Test>::contains_key(
            &cid_number,
            account_name(crate::RESERVED_NAME_MAIN)
        ));
        assert!(pallet::InstitutionAccounts::<Test>::contains_key(
            &cid_number,
            account_name(crate::RESERVED_NAME_PAY)
        ));
    });
}

#[test]
fn update_and_add_account_keep_cid_as_the_target_key() {
    new_test_ext().execute_with(|| {
        let cid_number = generated_cid("private-maintain", "SFLP");
        assert_ok!(register(&cid_number));

        pallet::InstitutionRegistrarByCid::<Test>::insert(
            &cid_number,
            pallet::CidNumberOf::<Test>::try_from(b"GD001-FRG00-000000001-2026".to_vec()).unwrap(),
        );
        assert_noop!(PrivateEntity::update_institution(
            RuntimeOrigin::signed(registrar()),
            cid_number.clone(),
            account_name("更新后的机构全称".as_bytes()),
            account_name("更新简称".as_bytes()),
            account_name("更新后的机构全称".as_bytes()),
            account_name("更新简称".as_bytes()),
            account_name("Updated Institution".as_bytes()),
            account_name("Updated Inst.".as_bytes()),
            b"GD001-FRG00-000000001-2026".to_vec(),
            b"REGISTRY-ROLE".to_vec(),
        ), sp_runtime::DispatchError::Other("TradeNameFullNameMismatch"));
        // Legacy institutions retain the existing maintenance flow.
        pallet::InstitutionTradeNames::<Test>::remove(&cid_number);
        assert_ok!(PrivateEntity::update_institution(
            RuntimeOrigin::signed(registrar()),
            cid_number.clone(),
            account_name("更新后的机构全称".as_bytes()),
            account_name("更新简称".as_bytes()),
            account_name("更新后的机构全称".as_bytes()),
            account_name("更新简称".as_bytes()),
            account_name("Updated Institution".as_bytes()),
            account_name("Updated Inst.".as_bytes()),
            b"GD001-FRG00-000000001-2026".to_vec(),
            b"REGISTRY-ROLE".to_vec(),
        ));
        let updated = Institutions::<Test>::get(&cid_number).expect("institution remains");
        let before_names = Institutions::<Test>::get(&cid_number).unwrap();
        for field in 0..6 {
            for invalid in [
                vec![],
                b" name ".to_vec(),
                b"bad\nname".to_vec(),
                vec![0xff],
            ] {
                let mut names: Vec<AccountNameOf<Test>> = (0..6)
                    .map(|_| b"Valid name".to_vec().try_into().unwrap())
                    .collect();
                names[field] = invalid.try_into().unwrap();
                assert_noop!(
                    PrivateEntity::update_institution(
                        RuntimeOrigin::signed(registrar()),
                        cid_number.clone(),
                        names[0].clone(),
                        names[1].clone(),
                        names[2].clone(),
                        names[3].clone(),
                        names[4].clone(),
                        names[5].clone(),
                        b"GD001-FRG00-000000001-2026".to_vec(),
                        b"REGISTRY-ROLE".to_vec()
                    ),
                    Error::<Test>::EmptyAccountName
                );
                assert_eq!(
                    Institutions::<Test>::get(&cid_number).unwrap(),
                    before_names
                );
            }
        }
        assert_eq!(
            updated.full_name_zh.as_slice(),
            "更新后的机构全称".as_bytes()
        );
        assert_eq!(updated.short_name_zh.as_slice(), "更新简称".as_bytes());
        assert_eq!(updated.full_name_en.as_slice(), b"Updated Institution");
        assert_eq!(updated.short_name_en.as_slice(), b"Updated Inst.");
        assert_eq!(
            pallet::Institutions::<Test>::get(&cid_number)
                .expect("机构必须存在")
                .short_name,
            account_name("更新简称".as_bytes())
        );

        // 三名账户管理员中两人确认同一开户请求。 / Two of the three account administrators approve the same account registration.
        assert_ok!(PrivateEntity::add_institution_account(RuntimeOrigin::signed(admin(0)),
            cid_number.clone(), None, vec![account_name(b"additional")].try_into().unwrap()));
        assert_ok!(PrivateEntity::add_institution_account(RuntimeOrigin::signed(admin(1)),
            cid_number.clone(), Some(0), vec![account_name(b"additional")].try_into().unwrap()));
        assert!(pallet::InstitutionAccounts::<Test>::contains_key(cid_number, account_name(b"additional")));
    });
}


#[test]
fn account_administrators_approve_registration_changes_without_voting() {
    new_test_ext().execute_with(|| {
        let cid = generated_cid("named-account-approval", "SFLP");
        assert_ok!(register(&cid));
        let name = account_name(b"Operations");
        let request = || vec![name.clone()].try_into().unwrap();
        let address = PrivateEntity::derive_institution_account(&cid, &name).unwrap().0;
        let voting_before = VoteEngine::next_proposal_id();
        assert_noop!(PrivateEntity::add_institution_account(RuntimeOrigin::signed(admin(9)),
            cid.clone(), None, request()), Error::<Test>::PermissionDenied);
        assert_noop!(PrivateEntity::add_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, vec![account_name(crate::RESERVED_NAME_MAIN)].try_into().unwrap()),
            Error::<Test>::ReservedAccountName);
        assert_ok!(PrivateEntity::add_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, request()));
        assert!(!pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        assert_noop!(PrivateEntity::add_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), Some(0), request()), Error::<Test>::DuplicateAssignment);
        assert_ok!(PrivateEntity::add_institution_account(RuntimeOrigin::signed(admin(1)),
            cid.clone(), Some(0), request()));
        assert!(pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        let fixed = PrivateEntity::derive_institution_account(&cid, crate::RESERVED_NAME_MAIN).unwrap().0;
        assert_noop!(PrivateEntity::close_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, fixed), Error::<Test>::CannotCloseProtectedInstitution);
        assert_ok!(PrivateEntity::close_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, address.clone()));
        assert!(pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        assert_ok!(PrivateEntity::close_institution_account(RuntimeOrigin::signed(admin(1)),
            cid.clone(), Some(1), address.clone()));
        assert!(!pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        assert!(!pallet::AccountRegisteredCid::<Test>::contains_key(&address));
        assert_eq!(VoteEngine::next_proposal_id(), voting_before);
    });
}
