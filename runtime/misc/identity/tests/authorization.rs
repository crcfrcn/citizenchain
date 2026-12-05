//! 验证CID授权编码和自助换绑的真实签名、账户及状态边界。 / Verify the real signature, account and status boundaries of CID authorization code and self-service binding.

use super::*;

/// 四端共同签名协议的字段声明顺序就是 SCALE 顺序；任何重排都必须让本测试失败。 / The field declaration order of the four-end co-signature protocol is the SCALE order; any rearrow must make this test fail.
#[test]
fn cid_authorization_scale_contract_keeps_canonical_field_order() {
    use codec::Encode;

    let genesis_hash = sp_core::H256::repeat_byte(0x11);
    let cid_number: CidNumberBound = b"CID-AUTH".to_vec().try_into().expect("authorization CID");
    let current_account_id = [0x22u8; 32];
    let new_account_id = [0x33u8; 32];

    let rebind = CidRebindAuthorization {
        genesis_hash,
        cid_number: cid_number.clone(),
        slot: CidSlot::Main,
        current_account_id,
        new_account_id,
        expected_binding_revision: 7,
        expires_at: 8,
    };
    assert_eq!(
        rebind.encode(),
        (
            genesis_hash,
            cid_number.clone(),
            CidSlot::Main,
            current_account_id,
            new_account_id,
            7u64,
            8u64,
        )
            .encode()
    );

    let self_rebind = SelfRebindAuthorization {
        mode: RebindMode::SelfSigned,
        genesis_hash,
        cid_number: cid_number.clone(),
        slot: CidSlot::Main,
        current_account_id,
        new_account_id,
        expected_binding_revision: 7,
    };
    assert_eq!(
        self_rebind.encode(),
        (
            RebindMode::SelfSigned,
            genesis_hash,
            cid_number.clone(),
            CidSlot::Main,
            current_account_id,
            new_account_id,
            7u64
        )
            .encode()
    );

    let occupy = CidOccupyAuthorization {
        genesis_hash,
        cid_number: cid_number.clone(),
        accounts: [current_account_id, new_account_id, [0x44; 32]],
        expected_binding_revision: 0,
        expires_at: 9,
    };
    assert_eq!(
        occupy.encode(),
        (genesis_hash, cid_number, [current_account_id, new_account_id, [0x44; 32]], 0u64, 9u64).encode()
    );
}

#[test]
fn self_rebind_cid_account_id_moves_binding_to_new_account_id() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("rebind1");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        // 新账户 2 作 origin(证新账户受控)，当前账户 1 授权签名。 / The new account 2 is the origin (the new account is under control), and the current account 1 is authorized to sign.
        assert_ok!(Identity::self_rebind_cid_account_id(
            RuntimeOrigin::signed(2),
            cid(&cid_bytes),
            CidSlot::Main,
            1,
            self_rebind_signature(1, &cid_bytes, 1, 2, 1,),
        ));
        // 换绑后：CID 绑定新账户 2，此前账户 1 的反向索引清除。 / After changing the binding: CID binds the new account 2, and the reverse index of the previous account 1 is cleared.
        assert_eq!(AccountIdByCid::<Test>::get(cid(&cid_bytes)), Some(2));
        assert_eq!(CidByAccountId::<Test>::get(2), Some(cid(&cid_bytes)));
        assert_eq!(CidByAccountId::<Test>::get(1), None);
        assert_eq!(BindingRevisionByCid::<Test>::get(cid(&cid_bytes)), Some(2));
        assert_eq!(Identity::person_cid(&1), None);
        assert_eq!(Identity::person_cid(&2), Some(cid(&cid_bytes)));
        assert_eq!(Identity::person_account(&cid(&cid_bytes)), Some(2));
    });
}

#[test]
fn self_rebind_cid_account_id_rejects_unoccupied_cid() {
    new_test_ext().execute_with(|| {
        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2),
                cid(&citizen_cid_number("rebind_none")),
                CidSlot::Main,
                1,
                valid_signature(),
            ),
            Error::<Test>::NotBoundToAnyCid
        );
    });
}

#[test]
fn self_rebind_cid_account_id_rejects_invalid_current_account_signature() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("rebind2");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        let bad_sig: pallet::SignatureOf<Test> = b"nope".to_vec().try_into().expect("sig fits");
        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2),
                cid(&cid_bytes),
                CidSlot::Main,
                1,
                bad_sig,
            ),
            Error::<Test>::InvalidRebindSignature
        );
    });
}

#[test]
fn self_rebind_cid_account_id_rejects_new_account_bound_to_another_cid() {
    new_test_ext().execute_with(|| {
        // 账户 1 占 cidA;账户 2 占 cidB;把 cidA 换绑到已绑 cidB 的账户 2 → 拒。 / Account 1 accounts for cidA; account 2 accounts for cidB; change cidA to account 2 that has been tied to cidB → reject.
        let cid_a = citizen_cid_number("rebind3a");
        let cid_b = citizen_cid_number("rebind3b");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_a)));
        assert_ok!(self_occupy(RuntimeOrigin::signed(2), cid(&cid_b)));
        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2),
                cid(&cid_a),
                CidSlot::Main,
                1,
                self_rebind_signature(1, &cid_a, 1, 2, 1,),
            ),
            Error::<Test>::AccountIdAlreadyBoundToAnotherCid
        );
    });
}

#[test]
fn wallet_rebind_keeps_voting_identity() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("0001");
        let number = cid(&cid_bytes);
        occupy_tag("0001");
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &cid_bytes),
            identity_version(&cid_bytes),
            identity_expires_at(),
            valid_signature(),
        ));
        let identity = VotingIdentityByCid::<Test>::get(&number);
        let proof = self_rebind_signature(1, &cid_bytes, 1, 2, 1);
        assert_ok!(Identity::self_rebind_cid_account_id(
            RuntimeOrigin::signed(2), number.clone(), CidSlot::Main, 1, proof,
        ));
        assert_eq!(VotingIdentityByCid::<Test>::get(&number), identity);
        let [_, first, second] = test_accounts(1);
        assert_eq!(Identity::binding_accounts(&number), Some([2, first, second]));
        for account in [2, first, second] {
            assert_eq!(Identity::citizen_subject(&account).unwrap().cid_number, number);
        }
        assert!(Identity::citizen_subject(&1).is_none());
    });
}

#[test]
fn dual_rebind_requires_both_retained_accounts_and_changes_only_one_slot() {
    new_test_ext().execute_with(|| {
        let number = cid(&citizen_cid_number("dual"));
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), number.clone()));
        let [_, first, second] = test_accounts(1);
        let authorization = |mode, slot, current_account_id: u64| SelfRebindAuthorization {
            mode,
            genesis_hash: System::block_hash(0),
            cid_number: number.clone(),
            slot,
            current_account_id,
            new_account_id: 7,
            expected_binding_revision: 1,
        };
        let payload = authorization(RebindMode::DualSigned, CidSlot::Main, 1).encode();
        let signature = |account, payload: &[u8]| {
            pallet::SignatureOf::<Test>::try_from(rebind_signature_bytes(&account, payload).to_vec()).unwrap()
        };
        let proof = signature(first, &payload);
        assert_noop!(Identity::dual_rebind_cid_account_id(
            RuntimeOrigin::signed(1), number.clone(), CidSlot::Main, 7, 1, proof.clone(),
        ), Error::<Test>::CidAccountIdBindingMismatch);
        assert_noop!(Identity::dual_rebind_cid_account_id(
            RuntimeOrigin::signed(second), number.clone(), CidSlot::Main, 7, 1, signature(second, &payload),
        ), Error::<Test>::InvalidRebindSignature);
        assert_noop!(Identity::dual_rebind_cid_account_id(
            RuntimeOrigin::signed(second), number.clone(), CidSlot::First, 7, 1, proof.clone(),
        ), Error::<Test>::InvalidRebindSignature);
        assert_noop!(Identity::dual_rebind_cid_account_id(
            RuntimeOrigin::signed(second), number.clone(), CidSlot::Main, 7, 1,
            signature(first, &authorization(RebindMode::SelfSigned, CidSlot::Main, 1).encode()),
        ), Error::<Test>::InvalidRebindSignature);
        assert_noop!(Identity::dual_rebind_cid_account_id(
            RuntimeOrigin::signed(second), number.clone(), CidSlot::Main, first, 1, proof.clone(),
        ), Error::<Test>::DuplicateBindingAccount);
        assert_ok!(Identity::dual_rebind_cid_account_id(
            RuntimeOrigin::signed(second), number.clone(), CidSlot::Main, 7, 1, proof.clone(),
        ));
        assert_eq!(Identity::binding_accounts(&number), Some([7, first, second]));
        assert!(Identity::cid_for_signer(&1).is_none());
        assert_noop!(Identity::dual_rebind_cid_account_id(
            RuntimeOrigin::signed(second), number.clone(), CidSlot::Main, 8, 1, proof,
        ), Error::<Test>::BindingRevisionMismatch);
    });
}

#[test]
fn self_occupy_rejects_duplicate_backups_and_missing_signature_without_binding() {
    new_test_ext().execute_with(|| {
        let bytes = citizen_cid_number("reg-three");
        let number = cid(&bytes);
        let [main, first, second] = test_accounts(1);
        let expires = rebind_expires_at();
        let [_, first_signature, second_signature] = occupy_signature(main, &bytes, expires);
        assert_noop!(Identity::self_occupy_cid(
            RuntimeOrigin::signed(main), number.clone(), [first, first], expires,
            [first_signature.clone(), second_signature.clone()],
        ), Error::<Test>::DuplicateBindingAccount);
        assert_noop!(Identity::self_occupy_cid(
            RuntimeOrigin::signed(main), number.clone(), [first, second], expires,
            [first_signature.clone(), valid_signature()],
        ), Error::<Test>::InvalidOccupySignature);
        assert_ok!(Identity::self_occupy_cid(
            RuntimeOrigin::signed(main), number.clone(), [first, second], expires,
            [first_signature, second_signature],
        ));
        assert_eq!(Identity::binding_accounts(&number), Some([main, first, second]));
    });
}

#[test]
fn legacy_cid_binds_both_backups_in_one_transaction() {
    let bytes = citizen_cid_number("bind-legacy");
    let number = cid(&bytes);
    let other = cid(&citizen_cid_number("bind-occupied"));
    new_test_ext_with_cid_bindings(vec![
        (number.clone(), 1, registrar_cid_number()),
        (other, 4, registrar_cid_number()),
    ])
    .execute_with(|| {
        let expires = rebind_expires_at();
        let authorization = CidOccupyAuthorization {
            genesis_hash: System::block_hash(0),
            cid_number: number.clone(),
            accounts: [1_u64, 2, 3],
            expected_binding_revision: 1,
            expires_at: expires,
        };
        let proofs = |authorization: &CidOccupyAuthorization<_, u64>| {
            let payload = authorization.encode();
            [2_u64, 3].map(|account| {
                pallet::SignatureOf::<Test>::try_from(
                    rebind_signature_bytes(&account, &payload).to_vec(),
                )
                .unwrap()
            })
        };
        let signatures = proofs(&authorization);
        let bind = |submitter, backups, revision, expires_at, signatures| {
            Identity::bind_backups(
                RuntimeOrigin::signed(submitter),
                number.clone(),
                backups,
                revision,
                expires_at,
                signatures,
            )
        };
        assert_noop!(bind(2, [2, 3], 1, expires, signatures.clone()), Error::<Test>::CidAccountIdBindingMismatch);
        assert_noop!(bind(1, [2, 2], 1, expires, signatures.clone()), Error::<Test>::DuplicateBindingAccount);
        assert_noop!(bind(1, [1, 3], 1, expires, signatures.clone()), Error::<Test>::DuplicateBindingAccount);
        assert_noop!(bind(1, [2, 4], 1, expires, signatures.clone()), Error::<Test>::AccountIdAlreadyBoundToAnotherCid);
        assert_noop!(bind(1, [2, 3], 0, expires, signatures.clone()), Error::<Test>::BindingRevisionMismatch);
        assert_noop!(bind(1, [2, 3], 2, expires, signatures.clone()), Error::<Test>::BindingRevisionMismatch);
        assert_noop!(bind(1, [2, 3], 1, test_time_secs(), signatures.clone()), Error::<Test>::CidAuthorizationExpired);
        assert_noop!(bind(1, [3, 2], 1, expires, signatures.clone()), Error::<Test>::InvalidOccupySignature);
        assert_noop!(
            bind(1, [2, 3], 1, expires, [signatures[0].clone(), signatures[0].clone()]),
            Error::<Test>::InvalidOccupySignature
        );
        let registration_proof = CidOccupyAuthorization {
            expected_binding_revision: 0,
            ..authorization.clone()
        };
        assert_noop!(bind(1, [2, 3], 1, expires, proofs(&registration_proof)), Error::<Test>::InvalidOccupySignature);
        let other_chain_proof = CidOccupyAuthorization {
            genesis_hash: sp_core::H256::repeat_byte(7),
            ..authorization
        };
        assert_noop!(bind(1, [2, 3], 1, expires, proofs(&other_chain_proof)), Error::<Test>::InvalidOccupySignature);
        assert!(BackupAccountsByCid::<Test>::get(&number).is_none());
        assert!(CidByAccountId::<Test>::get(2).is_none());
        assert!(CidByAccountId::<Test>::get(3).is_none());

        let record = CidRegistry::<Test>::get(&number);
        assert_ok!(bind(1, [2, 3], 1, expires, signatures.clone()));
        assert_eq!(Identity::binding_accounts(&number), Some([1, 2, 3]));
        assert_eq!(BindingRevisionByCid::<Test>::get(&number), Some(2));
        assert_eq!(CidRegistry::<Test>::get(&number), record);
        assert_eq!(CidCount::<Test>::get(), 2);
        assert_noop!(bind(1, [2, 3], 2, expires, signatures), Error::<Test>::BackupAccountsAlreadyBound);
    });
}

#[test]
fn main_only_cid_allows_main_rebind_but_not_backup_or_dual_rebind() {
    let bytes = citizen_cid_number("bind-main-only");
    let number = cid(&bytes);
    new_test_ext_with_cid_bindings(vec![(number.clone(), 1, registrar_cid_number())])
        .execute_with(|| {
            let proof = self_rebind_signature(1, &bytes, 1, 2, 1);
            assert_noop!(
                Identity::self_rebind_cid_account_id(
                    RuntimeOrigin::signed(2), number.clone(), CidSlot::First, 1, proof.clone(),
                ),
                Error::<Test>::CidAccountIdBindingMismatch
            );
            assert_noop!(
                Identity::dual_rebind_cid_account_id(
                    RuntimeOrigin::signed(1), number.clone(), CidSlot::Main, 2, 1, proof.clone(),
                ),
                Error::<Test>::CidAccountIdBindingMismatch
            );
            assert_ok!(Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2), number.clone(), CidSlot::Main, 1, proof,
            ));
            assert_eq!(Identity::person_account(&number), Some(2));
            assert!(CidByAccountId::<Test>::get(1).is_none());

            let expires = rebind_expires_at();
            assert_ok!(Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100), registrar_cid_number(), registrar_role_code(),
                number.clone(), CidSlot::Main, 3, 2, expires,
                rebind_signature(3, &bytes, 2, 3, 2, expires),
            ));
            assert_eq!(Identity::person_account(&number), Some(3));
            assert!(CidByAccountId::<Test>::get(2).is_none());
            assert!(BackupAccountsByCid::<Test>::get(&number).is_none());
            assert_eq!(BindingRevisionByCid::<Test>::get(&number), Some(3));
        });
}

#[test]
fn self_rebind_rejects_wrong_revision_same_account_and_cross_chain_signature() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("rebind-guards");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        let signature = self_rebind_signature(1, &cid_bytes, 1, 2, 1);

        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2),
                cid(&cid_bytes),
                CidSlot::Main,
                2,
                signature.clone(),
            ),
            Error::<Test>::BindingRevisionMismatch
        );

        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(1),
                cid(&cid_bytes),
                CidSlot::Main,
                1,
                self_rebind_signature(1, &cid_bytes, 1, 1, 1,),
            ),
            Error::<Test>::RebindAccountIdUnchanged
        );

        frame_system::BlockHash::<Test>::insert(0, sp_core::H256::repeat_byte(9));
        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2),
                cid(&cid_bytes),
                CidSlot::Main,
                1,
                signature,
            ),
            Error::<Test>::InvalidRebindSignature
        );
    });
}

#[test]
fn self_rebind_rejects_a_historical_authorization_after_two_later_rotations() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("rebind-replay");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        let historical = self_rebind_signature(1, &cid_bytes, 1, 2, 1);
        assert_ok!(Identity::self_rebind_cid_account_id(
            RuntimeOrigin::signed(2),
            cid(&cid_bytes),
            CidSlot::Main,
            1,
            historical.clone(),
        ));
        assert_ok!(Identity::self_rebind_cid_account_id(
            RuntimeOrigin::signed(1),
            cid(&cid_bytes),
            CidSlot::Main,
            2,
            self_rebind_signature(2, &cid_bytes, 2, 1, 2,),
        ));
        assert_eq!(BindingRevisionByCid::<Test>::get(cid(&cid_bytes)), Some(3));
        assert_eq!(System::sufficients(&1), 0);
        assert_eq!(System::sufficients(&2), 0);
        assert_eq!(Identity::person_cid(&2), None);

        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2),
                cid(&cid_bytes),
                CidSlot::Main,
                1,
                historical,
            ),
            Error::<Test>::BindingRevisionMismatch
        );
    });
}

#[test]
fn registrar_rebind_cid_moves_binding_to_new_account_id() {
    new_test_ext().execute_with(|| {
        // 注册局占号绑账户 1（匿名），随后由有权限注册局直接换绑到账户 2； / The registry takes over the number to bind account 1 (anonymous), and then the authorized registry directly binds it to account 2;
        // 本入口只要求注册局鉴权与新账户签名，不要求当前账户签名。 / This entrance only requires the authentication of the registry and the signature of the new account, and does not require the signature of the current account.
        occupy_tag_as("adm1", 1);
        let cid_bytes = citizen_cid_number("adm1");
        let expires_at = rebind_expires_at();
        assert_ok!(Identity::registrar_rebind_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&cid_bytes),
            CidSlot::Main,
            2,
            1,
            expires_at,
            rebind_signature(2, &cid_bytes, 1, 2, 1, expires_at),
        ));
        assert_eq!(AccountIdByCid::<Test>::get(cid(&cid_bytes)), Some(2));
        assert_eq!(CidByAccountId::<Test>::get(2), Some(cid(&cid_bytes)));
        assert_eq!(CidByAccountId::<Test>::get(1), None);
        assert_eq!(BindingRevisionByCid::<Test>::get(cid(&cid_bytes)), Some(2));
        assert_eq!(Identity::person_cid(&1), None);
        assert_eq!(Identity::person_cid(&2), Some(cid(&cid_bytes)));
        assert_eq!(Identity::person_account(&cid(&cid_bytes)), Some(2));
    });
}

#[test]
fn registrar_rebind_cid_rejects_unoccupied_cid() {
    new_test_ext().execute_with(|| {
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&citizen_cid_number("adm_none")),
                CidSlot::Main,
                2,
                1,
                rebind_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::NotBoundToAnyCid
        );
    });
}

#[test]
fn registrar_rebind_cid_rebinds_civic_cid_with_scoped_registrar() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("0001");
        occupy_tag("0001");
        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            candidate_payload(1, &cid_bytes),
            identity_version(&cid_bytes),
            identity_expires_at(),
            valid_signature(),
        ));
        let voting_identity_before =
            VotingIdentityByCid::<Test>::get(cid(&cid_bytes)).expect("voting identity exists");
        let candidate_identity_before = CandidateIdentityByCid::<Test>::get(cid(&cid_bytes))
            .expect("candidate identity exists");
        let expires_at = rebind_expires_at();
        assert_ok!(Identity::registrar_rebind_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&cid_bytes),
            CidSlot::Main,
            2,
            1,
            expires_at,
            rebind_signature(2, &cid_bytes, 1, 2, 1, expires_at),
        ));
        assert_eq!(AccountIdByCid::<Test>::get(cid(&cid_bytes)), Some(2));
        // 投票、候选资料始终按 CID 存储；换绑只替换当前签名账户，不迁移或改写资料。 / Voting and candidate materials are always stored according to CID; rebinding only replaces the current signature account, and does not migrate or rewrite information.
        assert_eq!(
            VotingIdentityByCid::<Test>::get(cid(&cid_bytes)),
            Some(voting_identity_before)
        );
        assert_eq!(
            CandidateIdentityByCid::<Test>::get(cid(&cid_bytes)),
            Some(candidate_identity_before)
        );
        assert!(Identity::citizen_subject(&1).is_none());
        assert!(Identity::voting_subject(&1, &town_scope()).is_none());
        assert!(Identity::candidate_subject(&1, &town_scope()).is_none());
        assert_eq!(
            Identity::citizen_subject(&2)
                .expect("实名 CID 应由新钱包继续使用")
                .cid_number,
            cid(&cid_bytes)
        );
        assert!(Identity::voting_subject(&2, &town_scope()).is_some());
        assert!(Identity::candidate_subject(&2, &town_scope()).is_some());
    });
}

#[test]
fn registrar_rebind_cid_rejects_unauthorized_registrar() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("adm3", 1);
        let cid_bytes = citizen_cid_number("adm3");
        let expires_at = rebind_expires_at();
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(999),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                CidSlot::Main,
                2,
                1,
                expires_at,
                rebind_signature(2, &cid_bytes, 1, 2, 1, expires_at),
            ),
            Error::<Test>::UnauthorizedRegistrar
        );
    });
}

#[test]
fn registrar_rebind_cid_rejects_invalid_new_signature() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("adm2", 1);
        let bad_sig: pallet::SignatureOf<Test> = b"nope".to_vec().try_into().expect("sig fits");
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&citizen_cid_number("adm2")),
                CidSlot::Main,
                2,
                1,
                rebind_expires_at(),
                bad_sig,
            ),
            Error::<Test>::InvalidRegistrarRebindSignature
        );
    });
}

#[test]
fn registrar_rebind_rejects_stale_expired_same_account_and_cross_chain_authorizations() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("adm-guards");
        occupy_tag_as("adm-guards", 1);
        let expires_at = rebind_expires_at();
        let signature = rebind_signature(2, &cid_bytes, 1, 2, 1, expires_at);

        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                CidSlot::Main,
                2,
                2,
                expires_at,
                signature.clone(),
            ),
            Error::<Test>::BindingRevisionMismatch
        );
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                CidSlot::Main,
                2,
                1,
                test_time_secs(),
                signature.clone(),
            ),
            Error::<Test>::CidAuthorizationExpired
        );
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                CidSlot::Main,
                1,
                1,
                expires_at,
                rebind_signature(1, &cid_bytes, 1, 1, 1, expires_at),
            ),
            Error::<Test>::RebindAccountIdUnchanged
        );

        frame_system::BlockHash::<Test>::insert(0, sp_core::H256::repeat_byte(6));
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                CidSlot::Main,
                2,
                1,
                expires_at,
                signature,
            ),
            Error::<Test>::InvalidRegistrarRebindSignature
        );
        assert_eq!(AccountIdByCid::<Test>::get(cid(&cid_bytes)), Some(1));
        assert_eq!(BindingRevisionByCid::<Test>::get(cid(&cid_bytes)), Some(1));
    });
}

#[test]
fn registrar_rebind_cid_rejects_new_account_bound_to_another_cid() {
    new_test_ext().execute_with(|| {
        // adm4a 绑账户 1、adm4b 绑账户 2;把 adm4a 换绑到已绑 adm4b 的账户 2 → 拒。 / Adm4a bind account 1, adm4b bind account 2; change adm4a to the account that has been bound adm4b 2 → reject.
        occupy_tag_as("adm4a", 1);
        occupy_tag_as("adm4b", 2);
        let cid_bytes = citizen_cid_number("adm4a");
        let expires_at = rebind_expires_at();
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                CidSlot::Main,
                2,
                1,
                expires_at,
                rebind_signature(2, &cid_bytes, 1, 2, 1, expires_at),
            ),
            Error::<Test>::AccountIdAlreadyBoundToAnotherCid
        );
    });
}

#[test]
fn occupy_cid_rejects_invalid_signature() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("BAD-SIG");
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                test_accounts(1),
                rebind_expires_at(),
                core::array::from_fn(|_| b"nope".to_vec().try_into().expect("signature should fit")),
            ),
            Error::<Test>::InvalidOccupySignature
        );
    });
}

#[test]
fn occupy_cid_rejects_expired_overlong_and_cross_chain_authorizations() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("OCC-GUARDS");
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                test_accounts(1),
                test_time_secs(),
                occupy_signature(1, &cid_bytes, test_time_secs()),
            ),
            Error::<Test>::CidAuthorizationExpired
        );
        let overlong = test_time_secs() + MAX_CID_AUTHORIZATION_LIFETIME_SECS + 1;
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                test_accounts(1),
                overlong,
                occupy_signature(1, &cid_bytes, overlong),
            ),
            Error::<Test>::CidAuthorizationLifetimeTooLong
        );

        let expires_at = rebind_expires_at();
        let signature = occupy_signature(1, &cid_bytes, expires_at);
        frame_system::BlockHash::<Test>::insert(0, sp_core::H256::repeat_byte(7));
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                test_accounts(1),
                expires_at,
                signature,
            ),
            Error::<Test>::InvalidOccupySignature
        );
    });
}

#[test]
fn occupy_cid_rejects_unauthorized_registrar_and_bad_number() {
    new_test_ext().execute_with(|| {
        // 非在册注册局账户:匿名鉴权拒。 / Non-registered registry account: anonymous authentication refusal.
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(999),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&citizen_cid_number("OCC-2")),
                test_accounts(1),
                rebind_expires_at(),
                core::array::from_fn(|_| valid_signature()),
            ),
            Error::<Test>::UnauthorizedRegistrar
        );
        // 公权机构号打公民占号入口:类型断言拒(CTZN|NATP 之外)。 / Public authority institution number hit citizen account number entrance: type assertions refusal (outside CTZN|NATP).
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&public_cid_number("OCC-2")),
                test_accounts(1),
                rebind_expires_at(),
                core::array::from_fn(|_| valid_signature()),
            ),
            Error::<Test>::InvalidCitizenCode
        );
    });
}

#[test]
fn revoked_cid_rejects_self_and_registrar_rebind_without_state_changes() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("RV-REBIND");
        occupy_tag_as("RV-REBIND", 1);
        let expires_at = rebind_expires_at();
        let previous_self_authorization = self_rebind_signature(1, &cid_bytes, 1, 2, 1);
        let previous_admin_authorization = rebind_signature(2, &cid_bytes, 1, 2, 1, expires_at);

        assert_ok!(Identity::revoke_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&cid_bytes),
        ));
        let cid_number = cid(&cid_bytes);
        let record_before = CidRegistry::<Test>::get(&cid_number);
        assert_eq!(BindingRevisionByCid::<Test>::get(&cid_number), Some(2));

        assert_noop!(
            Identity::self_rebind_cid_account_id(
                RuntimeOrigin::signed(2),
                cid_number.clone(),
                CidSlot::Main,
                1,
                previous_self_authorization,
            ),
            Error::<Test>::CidAlreadyRevoked
        );
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid_number.clone(),
                CidSlot::Main,
                2,
                1,
                expires_at,
                previous_admin_authorization,
            ),
            Error::<Test>::CidAlreadyRevoked
        );

        assert_eq!(CidRegistry::<Test>::get(&cid_number), record_before);
        assert_eq!(AccountIdByCid::<Test>::get(&cid_number), Some(1));
        assert_eq!(CidByAccountId::<Test>::get(1), Some(cid_number.clone()));
        assert_eq!(CidByAccountId::<Test>::get(2), None);
        assert_eq!(BindingRevisionByCid::<Test>::get(&cid_number), Some(2));
    });
}

/// 过期授权被拒。 / The expired authorization has been rejected.
#[test]
fn expired_identity_authorization_is_rejected() {
    new_test_ext().execute_with(|| {
        occupy_tag("IDENT-EXPIRED");
        let cid_bytes = citizen_cid_number("IDENT-EXPIRED");
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(1, &cid_bytes),
                identity_version(&cid_bytes),
                test_time_secs(),
                valid_signature(),
            ),
            Error::<Test>::CidAuthorizationExpired
        );
    });
}

/// 授权有效期超过 600 秒上限被拒。 / The authorization is rejected if the validity period exceeds the upper limit of 600 seconds.
#[test]
fn overlong_identity_authorization_lifetime_is_rejected() {
    new_test_ext().execute_with(|| {
        occupy_tag("IDENT-LONG");
        let cid_bytes = citizen_cid_number("IDENT-LONG");
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(1, &cid_bytes),
                identity_version(&cid_bytes),
                identity_expires_at() + 1,
                valid_signature(),
            ),
            Error::<Test>::CidAuthorizationLifetimeTooLong
        );
    });
}

/// 授权载荷 SCALE 字段序：创世哈希、载荷、版本、过期时间；四端按此构造待签字节。 / Authorized payload SCALE field order: Genesis hash, payload, version, expiration time; the four ends are constructed according to this section to be signed.
#[test]
fn citizen_identity_authorization_scale_contract_is_stable() {
    new_test_ext().execute_with(|| {
        let payload = voting_payload(1, &citizen_cid_number("SCALE-ORDER"));
        let authorization = CitizenIdentityAuthorization {
            genesis_hash: frame_system::Pallet::<Test>::block_hash(0u64),
            payload: payload.clone(),
            expected_identity_version: 7,
            expires_at: 1_700_000_000,
        };

        let mut expected = frame_system::Pallet::<Test>::block_hash(0u64).encode();
        expected.extend_from_slice(&payload.encode());
        expected.extend_from_slice(&7u64.encode());
        expected.extend_from_slice(&1_700_000_000u64.encode());
        assert_eq!(authorization.encode(), expected);
    });
}

/// 内层授权不受链时间推进影响，二维码到期由签名会话处理。 / The inner authorization is not affected by the progress of chain time, and the expiration of the QR code is handled by the signature session.
#[test]
fn self_rebind_authorization_has_no_chain_clock_deadline() {
    new_test_ext().execute_with(|| {
        let id = citizen_cid_number("no-clock");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&id)));
        let proof = self_rebind_signature(1, &id, 1, 2, 1);
        TEST_TIME_SECS.with(|clock| clock.set(test_time_secs() + 3600));
        System::set_block_number(10000);
        assert_ok!(Identity::self_rebind_cid_account_id(
            RuntimeOrigin::signed(2),
            cid(&id),
            CidSlot::Main,
            1,
            proof,
        ));
        assert_eq!(BindingRevisionByCid::<Test>::get(cid(&id)), Some(2));
    });
}
