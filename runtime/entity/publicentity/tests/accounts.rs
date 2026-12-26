//! 用正式登记调用核对协议账户、反向索引与通知。 / Check account registration, reverse indexes and hooks through the dispatchable.

use super::*;
use frame_support::{assert_noop, assert_ok};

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
    PublicEntity::register_institution(
        RuntimeOrigin::signed(creator_account_id()),
        cid.clone(),
        payload,
        registry_cid(),
        b"REGISTRY-ROLE".to_vec().try_into().unwrap(),
    )
}

#[test]
fn registration_writes_both_account_indexes_and_notifies_each_address() {
    new_test_ext().execute_with(|| {
        let cid = generated_cid("registration-indexes", "CGOV");
        let before = VoteEngine::next_proposal_id();
        assert_ok!(register(&cid));
        assert_eq!(VoteEngine::next_proposal_id(), before);
        assert_eq!(
            pallet::InstitutionAccounts::<Test>::iter_prefix(&cid).count(),
            2
        );
        for raw in [crate::RESERVED_NAME_MAIN, crate::RESERVED_NAME_PAY] {
            let name = account_name(raw);
            let (address, _) = PublicEntity::derive_institution_account(&cid, raw).unwrap();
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
fn account_administrators_approve_registration_changes_without_voting() {
    new_test_ext().execute_with(|| {
        let cid = generated_cid("named-account-approval", "CGOV");
        assert_ok!(register(&cid));
        let name = account_name(b"Operations");
        let request = || vec![name.clone()].try_into().unwrap();
        let address = PublicEntity::derive_institution_account(&cid, &name).unwrap().0;
        let voting_before = VoteEngine::next_proposal_id();
        assert_noop!(PublicEntity::add_institution_account(RuntimeOrigin::signed(admin(9)),
            cid.clone(), None, request()), Error::<Test>::PermissionDenied);
        assert_noop!(PublicEntity::add_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, vec![account_name(crate::RESERVED_NAME_MAIN)].try_into().unwrap()),
            Error::<Test>::ReservedAccountName);
        assert_ok!(PublicEntity::add_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, request()));
        assert!(!pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        assert_noop!(PublicEntity::add_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), Some(0), request()), Error::<Test>::DuplicateAssignment);
        assert_ok!(PublicEntity::add_institution_account(RuntimeOrigin::signed(admin(1)),
            cid.clone(), Some(0), request()));
        assert!(pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        let fixed = PublicEntity::derive_institution_account(&cid, crate::RESERVED_NAME_MAIN).unwrap().0;
        assert_noop!(PublicEntity::close_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, fixed), Error::<Test>::CannotCloseProtectedInstitution);
        assert_ok!(PublicEntity::close_institution_account(RuntimeOrigin::signed(admin(0)),
            cid.clone(), None, address.clone()));
        assert!(pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        assert_ok!(PublicEntity::close_institution_account(RuntimeOrigin::signed(admin(1)),
            cid.clone(), Some(1), address.clone()));
        assert!(!pallet::InstitutionAccounts::<Test>::contains_key(&cid, &name));
        assert!(!pallet::AccountRegisteredCid::<Test>::contains_key(&address));
        assert_eq!(VoteEngine::next_proposal_id(), voting_before);
    });
}
