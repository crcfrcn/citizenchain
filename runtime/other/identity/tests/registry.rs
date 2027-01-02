//! 验证CID登记、双向账户索引及重复和非法编号拒绝。 / Verify CID registration, two-way account index and duplicate and illegal number rejection.

use super::*;

/// NodeGuard 镜像 `CidRecord` 的完整字段序和状态判别值；任一变化都属于 storage 契约变化。 / NodeGuard mirrors the complete field order and state discrimination value of `CidRecord`; any change is a storage contract change.
#[test]
fn cid_record_scale_contract_matches_node_guard() {
    use codec::Encode;

    assert_eq!(CidRecordStatus::Active.encode(), vec![0]);
    assert_eq!(CidRecordStatus::Revoked.encode(), vec![1]);

    let record = CidRecord {
        registrar_cid_number: registrar_cid_number(),
        commitment: [2u8; 32],
        residence_province_code: b"GD".to_vec().try_into().expect("province"),
        residence_city_code: b"001".to_vec().try_into().expect("city"),
        status: CidRecordStatus::Revoked,
        registered_at: 8u32,
        revoked_at: Some(9u32),
    };
    assert_eq!(
        record.encode(),
        (
            registrar_cid_number().to_vec(),
            [2u8; 32],
            b"GD".to_vec(),
            b"001".to_vec(),
            CidRecordStatus::Revoked,
            8u32,
            Some(9u32),
        )
            .encode()
    );
}

#[test]
fn genesis_cid_binding_writes_active_registry_and_bidirectional_indexes() {
    use codec::Encode;

    let cid_number = cid(&citizen_cid_number("genesis-binding"));
    let registrar = registrar_cid_number();
    new_test_ext_with_cid_bindings(vec![(cid_number.clone(), 42, registrar.clone())]).execute_with(
        || {
            let record = CidRegistry::<Test>::get(&cid_number).expect("创世 CID 必须存在登记记录");
            assert_eq!(record.registrar_cid_number, registrar);
            assert_eq!(
                record.commitment,
                sp_io::hashing::blake2_256(&42u64.encode())
            );
            assert!(record.residence_province_code.is_empty());
            assert!(record.residence_city_code.is_empty());
            assert_eq!(record.status, CidRecordStatus::Active);
            assert_eq!(record.registered_at, 0);
            assert_eq!(record.revoked_at, None);
            assert_eq!(AccountIdByCid::<Test>::get(&cid_number), Some(42));
            assert_eq!(CidByAccountId::<Test>::get(42), Some(cid_number.clone()));
            assert!(!VotingIdentityByCid::<Test>::contains_key(&cid_number));
            assert!(!CandidateIdentityByCid::<Test>::contains_key(&cid_number));
        },
    );
}

#[test]
#[should_panic(expected = "创世 CID 不能重复")]
fn genesis_cid_binding_rejects_duplicate_cid() {
    let cid_number = cid(&citizen_cid_number("genesis-duplicate-cid"));
    let registrar = registrar_cid_number();
    let _ = new_test_ext_with_cid_bindings(vec![
        (cid_number.clone(), 42, registrar.clone()),
        (cid_number, 43, registrar),
    ]);
}

#[test]
#[should_panic(expected = "创世 CID 必须是合法的 CTZN 或 NATP 人主体号码")]
fn genesis_cid_binding_rejects_invalid_cid_number() {
    let _ = new_test_ext_with_cid_bindings(vec![(cid(b"not-a-cid"), 42, registrar_cid_number())]);
}

#[test]
#[should_panic(expected = "创世 AccountId 不能绑定多个 CID")]
fn genesis_cid_binding_rejects_duplicate_account_id() {
    let registrar = registrar_cid_number();
    let _ = new_test_ext_with_cid_bindings(vec![
        (
            cid(&citizen_cid_number("genesis-account-a")),
            42,
            registrar.clone(),
        ),
        (cid(&citizen_cid_number("genesis-account-b")), 42, registrar),
    ]);
}

#[test]
fn self_occupy_cid_binds_account_and_stays_anonymous() {
    use codec::Encode;
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("self1");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        // 占即绑:双向绑定成立。 / Occupy and tie: two-way binding is established.
        assert_eq!(AccountIdByCid::<Test>::get(cid(&cid_bytes)), Some(1));
        assert_eq!(CidByAccountId::<Test>::get(1), Some(cid(&cid_bytes)));
        assert!(sp_io::storage::exists(&codec::Encode::encode(&(
            b"evm-receive-registration",
            &1u64
        ))));
        // 登记记录:SELF registrar + 空居住地 + Active + commitment = blake2_256(account_id)。 / Registration record: SELF registrar + empty place of residence + Active + commitment = blake2_256(account_id).
        let rec = CidRegistry::<Test>::get(cid(&cid_bytes)).expect("record");
        assert_eq!(
            rec.registrar_cid_number.to_vec(),
            SELF_OCCUPY_REGISTRAR.to_vec()
        );
        assert!(rec.residence_province_code.is_empty());
        assert!(rec.residence_city_code.is_empty());
        assert_eq!(rec.status, CidRecordStatus::Active);
        assert_eq!(rec.commitment, sp_io::hashing::blake2_256(&1u64.encode()));
        // 匿名:无投票身份。 / Anonymous: No voting identity.
        assert!(!VotingIdentityByCid::<Test>::contains_key(cid(&cid_bytes)));
        assert_eq!(Identity::person_cid(&1), Some(cid(&cid_bytes)));
        assert_eq!(Identity::person_account(&cid(&cid_bytes)), Some(1));
    });
}

#[test]
fn self_occupy_cid_rejects_replay_without_changing_binding() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("self2");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        assert_noop!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)), Error::<Test>::CidAlreadyOccupied);
        assert_eq!(Identity::binding_accounts(&cid(&cid_bytes)), Some(test_accounts(1)));
        assert_eq!(Identity::person_account(&cid(&cid_bytes)), Some(1));
    });
}

#[test]
fn self_occupy_cid_rejects_second_cid_for_same_account_id() {
    new_test_ext().execute_with(|| {
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&citizen_cid_number("self3a"))));
        // 一账户一 CID:同账户再占另一个 CID 被拒。 / One account and one CID: The same account occupies another CID and is rejected.
        assert_noop!(
            self_occupy(RuntimeOrigin::signed(1), cid(&citizen_cid_number("self3b"))),
            Error::<Test>::AccountIdAlreadyBoundToAnotherCid
        );
    });
}

#[test]
fn self_occupy_cid_rejects_cid_taken_by_another_account_id() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("self4");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        // CID 已被账户 1 占绑,账户 2 占同一 CID 被拒(双向闭环)。 / CID has been tied to account 1, and account 2 has the same CID to be rejected (two-way closed-loop).
        assert_noop!(
            self_occupy(RuntimeOrigin::signed(2), cid(&cid_bytes)),
            Error::<Test>::CidAlreadyOccupied
        );
    });
}

#[test]
fn self_occupy_cid_rejects_non_citizen_code() {
    new_test_ext().execute_with(|| {
        // 自助占号只认 CTZN;机构码(CGOV)CID 被 ensure_valid_citizen_cid 拒。 / Only CTZN is recognized for self-service account; the institution code (CGOV) CID is rejected by ensure_valid_citizen_cid.
        assert_noop!(
            self_occupy(RuntimeOrigin::signed(1), cid(&public_cid_number("self5"))),
            Error::<Test>::InvalidCitizenCode
        );
    });
}

#[test]
fn self_occupy_cid_accepts_resident_natp_type() {
    new_test_ext().execute_with(|| {
        // q3:用户可自选 NATP(居民)作为匿名身份类型(与 CTZN 公民并列)。 / Q3: Users can choose NATP (resident) as an anonymous identity type (apparted with CTZN citizens).
        let natp = genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "natp-self",
                p1: "1",
                province_code: "",
                province_name: "",
                city_code: "",
                city_name: "",
                year: 2026,
                institution: "NATP",
            },
        )
        .expect("natp cid should generate")
        .into_bytes();
        assert_ok!(self_occupy(RuntimeOrigin::signed(3), cid(&natp)));
        assert_eq!(CidByAccountId::<Test>::get(3), Some(cid(&natp)));
        // 匿名:居民也不写投票身份。 / Anonymous: Residents do not write voting identities.
        assert!(!VotingIdentityByCid::<Test>::contains_key(cid(&natp)));
        assert_eq!(Identity::person_cid(&3), Some(cid(&natp)));
        assert_eq!(Identity::person_account(&cid(&natp)), Some(3));
    });
}

#[test]
fn real_name_registration_claims_self_issued_citizens_and_residents_without_voting() {
    for kind in ["CTZN", "NATP"] {
        new_test_ext().execute_with(|| {
            let number = genesis::cid::generator::generate_cid_number(
                genesis::cid::generator::GenerateCidNumberInput {
                    public_key: "real-name-fixture",
                    p1: "1",
                    province_code: "",
                    province_name: "",
                    city_code: "",
                    city_name: "",
                    year: 2026,
                    institution: kind,
                },
            ).unwrap();
            let cid = cid(number.as_bytes());
            assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid.clone()));
            let before = CidRegistry::<Test>::get(&cid).unwrap();
            assert_eq!(before.registrar_cid_number.as_slice(), SELF_OCCUPY_REGISTRAR);
            let payload = RealNameIdentityPayload {
                cid_number: cid.clone(),
                account_id: 1,
                registrar_cid_number: registrar_cid_number(),
                archive_commitment: [7; 32],
                residence_province_code: b"43".to_vec().try_into().unwrap(),
                residence_city_code: b"4301".to_vec().try_into().unwrap(),
            };
            let send = |origin, payload| Identity::register_real_name_identity(
                origin, registrar_cid_number(), registrar_role_code(), payload,
                0, identity_expires_at(), valid_signature(),
            );
            assert_noop!(
                send(RuntimeOrigin::signed(4), payload.clone()),
                pallet::Error::<Test>::UnauthorizedRegistrar
            );
            let mut wrong_recipient = payload.clone();
            wrong_recipient.registrar_cid_number = super::cid(CITY_REGISTRY_CID);
            assert_noop!(
                send(RuntimeOrigin::signed(100), wrong_recipient),
                pallet::Error::<Test>::UnauthorizedRegistrar
            );
            assert_ok!(send(RuntimeOrigin::signed(100), payload.clone()));
            assert_eq!(CidRegistry::<Test>::get(&cid).unwrap().registrar_cid_number, registrar_cid_number());
            assert_eq!(CidRegistry::<Test>::get(&cid).unwrap().registered_at, before.registered_at);
            assert_eq!(RealNameIdentityByCid::<Test>::get(&cid), Some([7; 32]));
            assert_eq!(Identity::person_account(&cid), Some(1));
            assert!(!VotingIdentityByCid::<Test>::contains_key(&cid));
            assert!(!CandidateIdentityByCid::<Test>::contains_key(&cid));
            assert_eq!(CidCount::<Test>::get(), 1);
            assert_noop!(
                send(RuntimeOrigin::signed(100), payload),
                pallet::Error::<Test>::RealNameIdentityAlreadyRegistered
            );
        });
    }
}

#[test]
fn identity_registration_rejects_repeats_and_downgrades() {
    for real_name_first in [false, true] {
        new_test_ext().execute_with(|| {
            occupy_tag("IDENTITY-UPGRADES");
            let number = citizen_cid_number("IDENTITY-UPGRADES");
            let cid_number = cid(&number);
            let real_name = || Identity::register_real_name_identity(
                RuntimeOrigin::signed(100), registrar_cid_number(), registrar_role_code(),
                RealNameIdentityPayload {
                    cid_number: cid_number.clone(), account_id: 1,
                    registrar_cid_number: registrar_cid_number(), archive_commitment: [7; 32],
                    residence_province_code: code(b"43"), residence_city_code: code(b"4301"),
                },
                identity_version(&number), identity_expires_at(), valid_signature(),
            );
            let voting = || Identity::register_voting_identity(
                RuntimeOrigin::signed(100), registrar_cid_number(), registrar_role_code(),
                voting_payload(1, &number), identity_version(&number), identity_expires_at(), valid_signature(),
            );
            let candidate = || Identity::upgrade_to_candidate_identity(
                RuntimeOrigin::signed(100), registrar_cid_number(), registrar_role_code(),
                candidate_payload(1, &number), identity_version(&number), identity_expires_at(), valid_signature(),
            );
            if real_name_first {
                assert_ok!(real_name());
            }
            assert_ok!(voting());
            assert_noop!(real_name(), pallet::Error::<Test>::RealNameIdentityAlreadyRegistered);
            assert_noop!(
                Identity::update_candidate_identity(
                    RuntimeOrigin::signed(100), registrar_cid_number(), registrar_role_code(),
                    candidate_payload(1, &number), identity_version(&number), identity_expires_at(), valid_signature(),
                ),
                pallet::Error::<Test>::CandidateIdentityNotFound
            );
            assert_ok!(candidate());
            assert_noop!(real_name(), pallet::Error::<Test>::RealNameIdentityAlreadyRegistered);
            assert_noop!(voting(), pallet::Error::<Test>::VotingIdentityAlreadyExists);
            assert_noop!(candidate(), pallet::Error::<Test>::CandidateIdentityAlreadyExists);
            assert_eq!(RealNameIdentityByCid::<Test>::contains_key(&cid_number), real_name_first);
            assert!(CandidateIdentityByCid::<Test>::contains_key(&cid_number));
        });
    }
}


fn smtp_cid_number() -> CidNumberBound {
    let number = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: "smtp-self",
            p1: "1",
            province_code: "",
            province_name: "",
            city_code: "",
            city_name: "",
            year: 2026,
            institution: "SMTP",
        },
    )
    .expect("智能人 CID 测试夹具必须符合格式");
    cid(number.as_bytes())
}

#[test]
fn self_occupy_cid_rejects_smtp_type() {
    new_test_ext().execute_with(|| {
        // 自助只限 CTZN/NATP:智能人 SMTP 不可自助占号(须其它流程)。 / Self-service is limited to CTZN/NATP: Smart people SMTP cannot occupy the number by self-service (other processes are required).
        assert_noop!(
            self_occupy(RuntimeOrigin::signed(3), smtp_cid_number()),
            Error::<Test>::InvalidCitizenCode
        );
    });
}

#[test]
fn person_queries_reject_invalid_cids_even_with_matching_indexes() {
    new_test_ext().execute_with(|| {
        let valid = citizen_cid_number("person-query-format");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&valid)));
        let record = CidRegistry::<Test>::get(cid(&valid)).expect("有效登记测试夹具");
        let mut padded = valid.clone();
        padded.push(b' ');
        let mut bad_checksum = valid.clone();
        let checksum = bad_checksum
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b'-')
            .nth(1)
            .expect("有效 CID 包含第二个分隔符")
            .0
            - 1;
        bad_checksum[checksum] = if bad_checksum[checksum] == b'0' {
            b'1'
        } else {
            b'0'
        };

        // 即使异常状态保有登记及双向索引，查询也必须校验完整类型和格式。 / Even if the abnormal status maintains the registration and two-way index, the query must check the complete type and format.
        for invalid in [
            CidNumberBound::default(),
            cid(b"CTZN"),
            cid(&padded),
            cid(&bad_checksum),
            smtp_cid_number(),
            cid(&public_cid_number("person-query-institution")),
        ] {
            CidRegistry::<Test>::insert(&invalid, &record);
            AccountIdByCid::<Test>::insert(&invalid, 2);
            CidByAccountId::<Test>::insert(2, &invalid);
            assert_eq!(Identity::person_cid(&2), None);
            assert_eq!(Identity::person_account(&invalid), None);
        }
    });
}

#[test]
fn person_queries_require_active_registry_and_matching_indexes() {
    new_test_ext().execute_with(|| {
        let person_cid = cid(&citizen_cid_number("person-query-binding"));
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), person_cid.clone()));
        let assert_missing = || {
            assert_eq!(Identity::person_cid(&1), None);
            assert_eq!(Identity::person_account(&person_cid), None);
        };

        CidByAccountId::<Test>::remove(1);
        assert_missing();
        CidByAccountId::<Test>::insert(1, cid(&citizen_cid_number("other-person")));
        assert_missing();
        CidByAccountId::<Test>::insert(1, &person_cid);
        AccountIdByCid::<Test>::remove(&person_cid);
        assert_missing();
        AccountIdByCid::<Test>::insert(&person_cid, 2);
        assert_missing();
        AccountIdByCid::<Test>::insert(&person_cid, 1);

        CidRegistry::<Test>::mutate(&person_cid, |record| {
            // 异常登记同时标记有效和吊销时间时拒绝查询。 / Refuse to query when the abnormal registration is marked with validity and revocation time at the same time.
            record.as_mut().expect("有效登记测试夹具").revoked_at = Some(1);
        });
        assert_missing();
        CidRegistry::<Test>::remove(&person_cid);
        assert_missing();
    });
}

#[test]
fn person_queries_read_an_explicit_snapshot_without_writing_or_hiding_corruption() {
    use entitybase::institution::closing::{Job, Jobs};
    new_test_ext().execute_with(|| {
        let person = cid(&citizen_cid_number("person-snapshot"));
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), person.clone()));
        let keys = [
            CidByAccountId::<Test>::hashed_key_for(1),
            AccountIdByCid::<Test>::hashed_key_for(&person),
            CidRegistry::<Test>::hashed_key_for(&person),
        ];
        let state: std::collections::BTreeMap<_, _> = keys
            .into_iter()
            .map(|key| {
                let raw = sp_io::storage::get(&key).unwrap().to_vec();
                (key, raw)
            })
            .collect();
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let stop_key = Jobs::hashed_key_for(&person);
        let expected = [
            CidByAccountId::<Test>::hashed_key_for(1),
            AccountIdByCid::<Test>::hashed_key_for(&person),
            stop_key.clone(),
            CidRegistry::<Test>::hashed_key_for(&person),
        ];
        let reads = core::cell::RefCell::new(Vec::new());
        assert_eq!(
            Identity::person_cid_at(&1, |k| {
                reads.borrow_mut().push(k.to_vec());
                Ok(state.get(k).cloned())
            }),
            Ok(Some(person.clone()))
        );
        assert_eq!(*reads.borrow(), expected, "主钱包读取双向索引、停办键及登记记录");
        let backup = test_accounts(1)[1];
        let backup_key = CidByAccountId::<Test>::hashed_key_for(backup);
        let backups_key = BackupAccountsByCid::<Test>::hashed_key_for(&person);
        let mut backup_state = state.clone();
        for key in [&backup_key, &backups_key] {
            backup_state.insert(key.clone(), sp_io::storage::get(key).unwrap().to_vec());
        }
        reads.borrow_mut().clear();
        assert_eq!(Identity::person_cid_at(&backup, |key| {
            reads.borrow_mut().push(key.to_vec());
            Ok(backup_state.get(key).cloned())
        }), Ok(Some(person.clone())));
        assert_eq!(*reads.borrow(), [
            backup_key, expected[1].clone(), backups_key, stop_key.clone(), expected[3].clone(),
        ]);
        let mut stopped = state.clone();
        stopped.insert(stop_key, Job { started: 1 }.encode());
        assert_eq!(Identity::person_cid_at(&1, |key| Ok(stopped.get(key).cloned())), Ok(None));
        assert_eq!(Identity::person_account_at(&person, |key| Ok(stopped.get(key).cloned())), Ok(None));
        assert_eq!(
            Identity::person_account_at(&person, |k| Ok(state.get(k).cloned())),
            Ok(Some(1))
        );
        assert_eq!(
            Identity::person_cid_at(&2, |k| Ok(state.get(k).cloned())),
            Ok(None)
        );
        let failed = sp_runtime::DispatchError::Other("读取失败");
        assert_eq!(Identity::person_cid_at(&1, |_| Err(failed)), Err(failed));
        for key in state.keys() {
            let mut bad = state.clone();
            bad.get_mut(key).unwrap().push(0);
            assert!(Identity::person_cid_at(&1, |k| Ok(bad.get(k).cloned())).is_err());
            assert!(Identity::person_account_at(&person, |k| Ok(bad.get(k).cloned())).is_err());
            let mut absent = state.clone();
            absent.remove(key);
            assert_eq!(
                Identity::person_cid_at(&1, |k| Ok(absent.get(k).cloned())),
                Ok(None)
            );
            assert_eq!(
                Identity::person_account_at(&person, |k| Ok(absent.get(k).cloned())),
                Ok(None)
            );
        }
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

#[test]
fn duplicate_cid_cannot_move_to_another_account_id() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置。 / Occupy number first: identity is written in front.
        occupy_tag("0001");

        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &citizen_cid_number("0001")),
            identity_version(&citizen_cid_number("0001")),
            identity_expires_at(),
            valid_signature(),
        ));

        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(2, &citizen_cid_number("0001")),
                identity_version(&citizen_cid_number("0001")),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::VotingIdentityAlreadyExists
        );
    });
}

#[test]
fn updating_identity_cannot_replace_permanent_cid() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置(占即绑,两号绑不同账户)。 / Occupy the number first: the identity is written in the front (occupy is tied, and the two numbers are tied to different accounts).
        occupy_tag_as("0001", 1);
        occupy_tag_as("0002", 2);

        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &citizen_cid_number("0001")),
            identity_version(&citizen_cid_number("0001")),
            identity_expires_at(),
            valid_signature(),
        ));
        assert_noop!(
            Identity::update_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(1, &citizen_cid_number("0002")),
                identity_version(&citizen_cid_number("0002")),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::CidAccountIdBindingMismatch
        );
        assert_eq!(
            AccountIdByCid::<Test>::get(cid(&citizen_cid_number("0001"))),
            Some(1)
        );
        // 占即绑:0002 虽未登记投票身份,占号时已绑账户 2(匿名 CID)。 / Occupy is tied: 0002 Although the voting identity has not been registered, the account 2 (anonymous CID) has been tied when occupying the number.
        assert_eq!(
            AccountIdByCid::<Test>::get(cid(&citizen_cid_number("0002"))),
            Some(2)
        );
    });
}

#[test]
fn citizen_subject_requires_active_bidirectional_cid_account_id_binding() {
    new_test_ext().execute_with(|| {
        occupy_tag("SUBJECT");
        let cid_number = citizen_cid_number("SUBJECT");
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &cid_number),
            identity_version(&cid_number),
            identity_expires_at(),
            valid_signature(),
        ));

        assert_eq!(
            Identity::citizen_subject(&1),
            Some(CitizenSubject {
                cid_number: cid(&cid_number),
                account_id: 1,
            })
        );

        // 反向绑定与账户存储键不一致时 fail-closed，不能只凭裸账户形成主体。 / When the reverse binding is inconsistent with the account storage key, it is fail-closed, and the bare account alone cannot form the main body.
        AccountIdByCid::<Test>::insert(cid(&cid_number), 2);
        assert_eq!(Identity::citizen_subject(&1), None);
        assert!(Identity::voting_subject(&1, &town_scope()).is_none());
    });
}

#[test]
fn citizen_subject_rejects_revoked_identity_and_cid() {
    new_test_ext().execute_with(|| {
        occupy_tag("SUBJECT-REVOKED");
        let cid_number = citizen_cid_number("SUBJECT-REVOKED");
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &cid_number),
            identity_version(&cid_number),
            identity_expires_at(),
            valid_signature(),
        ));
        assert_ok!(Identity::revoke_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&cid_number),
        ));

        assert_eq!(Identity::citizen_subject(&1), None);
    });
}

#[test]
fn invalid_citizen_code_is_rejected() {
    new_test_ext().execute_with(|| {
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(1, b"OLD-0001"),
                identity_version(b"OLD-0001"),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::InvalidCitizenCode
        );
    });
}

#[test]
fn strict_calendar_validation_handles_months_leap_years_and_year_boundary() {
    new_test_ext().execute_with(|| {
        assert!(Identity::is_plausible_yyyymmdd(20240229));
        assert!(!Identity::is_plausible_yyyymmdd(20230229));
        assert!(!Identity::is_plausible_yyyymmdd(20260431));
        assert_eq!(crate::next_calendar_date(20240229), Some(20240301));
        assert_eq!(crate::next_calendar_date(20261231), Some(20270101));
        assert_eq!(crate::next_calendar_date(99991231), None);
    });
}

#[test]
fn current_date_int_matches_fixed_time() {
    new_test_ext().execute_with(|| {
        // FixedTime = 2026-07-02 00:00 UTC → UTC+8 折算 20260702。 / FixedTime = 2026-07-02 00:00 UTC → UTC+8 converted to 20260702.
        assert_eq!(Identity::current_date_int(), 20260702);
    });
}

#[test]
fn age_from_birth_date_handles_birthday_boundary() {
    new_test_ext().execute_with(|| {
        // 固定链上日 20260702。 / Fixed chain date 20260702.
        assert_eq!(Identity::age_from_birth_date(20000701), Some(26)); // 生日已过 / The birthday has passed.
        assert_eq!(Identity::age_from_birth_date(20000702), Some(26)); // 今日生日 / Today's birthday
        assert_eq!(Identity::age_from_birth_date(20000703), Some(25)); // 生日未到 / The birthday has not come yet.
        assert_eq!(Identity::age_from_birth_date(0), None); // 空 / Empty
        assert_eq!(Identity::age_from_birth_date(20300101), None); // 未来出生 / Future birth
    });
}

#[test]
fn non_citizen_family_code_is_rejected() {
    new_test_ext().execute_with(|| {
        // 真实格式的公权机构号(CGOV)打到公民入口必须被家族断言拒绝。 / The real format of the public authority number (CGOV) to the citizen entrance must be rejected by the family assertions.
        let institution_number = genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "gov",
                p1: "0",
                province_code: "GD",
                province_name: "广东省",
                city_code: "001",
                city_name: "荔湾市",
                year: 2026,
                institution: "CGOV",
            },
        )
        .expect("institution cid should generate")
        .into_bytes();

        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(1, &institution_number),
                identity_version(&institution_number),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::InvalidCitizenCode
        );
    });
}

#[test]
fn occupy_cid_binds_account_and_stays_anonymous() {
    use codec::Encode;
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("OCC-BIND");
        let expires_at = rebind_expires_at();
        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&cid_bytes),
            test_accounts(7),
            expires_at,
            occupy_signature(7, &cid_bytes, expires_at),
        ));
        // 占即绑:双向绑定成立。 / Occupy and tie: two-way binding is established.
        assert_eq!(AccountIdByCid::<Test>::get(cid(&cid_bytes)), Some(7));
        assert_eq!(CidByAccountId::<Test>::get(7), Some(cid(&cid_bytes)));
        // 登记记录:注册局 registrar + 空居住地(全国号)+ Active + commitment=blake2_256(账户)。 / Registration record: registry + empty residence (national number) + Active + commitment=blake2_256 (account).
        let rec = CidRegistry::<Test>::get(cid(&cid_bytes)).expect("record");
        assert_eq!(rec.registrar_cid_number, registrar_cid_number());
        assert!(rec.residence_province_code.is_empty());
        assert!(rec.residence_city_code.is_empty());
        assert_eq!(rec.status, CidRecordStatus::Active);
        assert_eq!(rec.commitment, sp_io::hashing::blake2_256(&7u64.encode()));
        // 匿名:无投票身份。 / Anonymous: No voting identity.
        assert!(!VotingIdentityByCid::<Test>::contains_key(cid(&cid_bytes)));
    });
}

#[test]
fn occupy_cid_accepts_resident_natp_type() {
    new_test_ext().execute_with(|| {
        let natp = genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "occ-natp",
                p1: "1",
                province_code: "",
                province_name: "",
                city_code: "",
                city_name: "",
                year: 2026,
                institution: "NATP",
            },
        )
        .expect("natp cid should generate")
        .into_bytes();
        let expires_at = rebind_expires_at();
        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&natp),
            test_accounts(8),
            expires_at,
            occupy_signature(8, &natp, expires_at),
        ));
        assert_eq!(CidByAccountId::<Test>::get(8), Some(cid(&natp)));
    });
}

#[test]
fn occupy_cid_rejects_replay_after_first_binding() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("OCC-1", 1);
        let cid_bytes = citizen_cid_number("OCC-1");
        let expires_at = rebind_expires_at();
        // 首次绑定证明公开后不得再次提交，哪怕注册局、CID 与账户完全相同。 / The first binding certificate shall not be submitted again after the disclosure, even if the registry, CID and account are exactly the same.
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                test_accounts(1),
                expires_at,
                occupy_signature(1, &cid_bytes, expires_at),
            ),
            Error::<Test>::CidAlreadyOccupied
        );
        // 已登记的 CID 拒绝再次占号。 / A registered CID cannot be claimed again.
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&cid_bytes),
                test_accounts(2),
                expires_at,
                occupy_signature(2, &cid_bytes, expires_at),
            ),
            Error::<Test>::CidAlreadyOccupied
        );
    });
}

#[test]
fn register_without_occupation_is_rejected() {
    new_test_ext().execute_with(|| {
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(1, &citizen_cid_number("NO-OCC")),
                identity_version(&citizen_cid_number("NO-OCC")),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::CidNotOccupied
        );
    });
}

#[test]
fn revoke_cid_tombstones_and_revokes_bound_identity() {
    new_test_ext().execute_with(|| {
        occupy_tag("RV-1");
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &citizen_cid_number("RV-1")),
            identity_version(&citizen_cid_number("RV-1")),
            identity_expires_at(),
            valid_signature(),
        ));

        assert_ok!(Identity::revoke_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&citizen_cid_number("RV-1")),
        ));
        // 登记表墓碑 + 身份联动吊销 + 退出人口分母。 / Registration form tombstone + identity linkage cancellation + exit population denominator.
        let rec = CidRegistry::<Test>::get(cid(&citizen_cid_number("RV-1"))).expect("record kept");
        assert_eq!(rec.status, CidRecordStatus::Revoked);
        assert_eq!(Identity::person_cid(&1), None);
        assert_eq!(
            Identity::person_account(&cid(&citizen_cid_number("RV-1"))),
            None
        );
        assert_eq!(
            CidByAccountId::<Test>::get(1),
            Some(cid(&citizen_cid_number("RV-1")))
        );
        assert_eq!(
            VotingIdentityByCid::<Test>::get(cid(&citizen_cid_number("RV-1")))
                .expect("identity kept")
                .citizen_status,
            CitizenStatus::Revoked
        );

        // 再吊销:已墓碑。 / Re-revoke: the tombstone.
        assert_noop!(
            Identity::revoke_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&citizen_cid_number("RV-1")),
            ),
            Error::<Test>::CidAlreadyRevoked
        );
        // 墓碑号原绑定账户也不可再占(号码永不复用;绑定闭环放行、do_occupy 见墓碑拒)。 / The original binding account of the tombstone number can no longer be occupied (the number will never be reused; binding closed-loop release, do_occupy see the tombstone to reject).
        assert_noop!(
            Identity::occupy_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&citizen_cid_number("RV-1")),
                test_accounts(1),
                rebind_expires_at(),
                core::array::from_fn(|_| valid_signature()),
            ),
            Error::<Test>::CidAlreadyOccupied
        );
        // 墓碑号也不能再注册身份：永久 CID 身份与账户绑定均保留， / The tombstone number can no longer be registered: the permanent CID identity and account binding are retained.
        // 归属检查先于墓碑检查拦截(双保险,谁先触发都拒绝)。 / Attribution check precedes tombstone check and interception (double insurance, whoever triggers it first will be rejected).
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(2, &citizen_cid_number("RV-1")),
                identity_version(&citizen_cid_number("RV-1")),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::CidAlreadyRevoked
        );
    });
}

#[test]
fn permanent_cid_update_keeps_registry_record_active() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("CHG-A", 1);
        occupy_tag_as("CHG-B", 2);
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &citizen_cid_number("CHG-A")),
            identity_version(&citizen_cid_number("CHG-A")),
            identity_expires_at(),
            valid_signature(),
        ));
        let mut updated = voting_payload(1, &citizen_cid_number("CHG-A"));
        updated.residence_town_code = code(b"4301002");
        assert_ok!(Identity::update_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            updated.clone(),
            voting_version(&updated),
            identity_expires_at(),
            valid_signature(),
        ));
        assert_eq!(
            CidRegistry::<Test>::get(cid(&citizen_cid_number("CHG-A")))
                .expect("permanent record kept")
                .status,
            CidRecordStatus::Active
        );
        assert_eq!(
            CidRegistry::<Test>::get(cid(&citizen_cid_number("CHG-B")))
                .expect("unrelated occupied record kept")
                .status,
            CidRecordStatus::Active
        );
    });
}

/// 创世登记条数直接就是初始计数：挖矿页读到的第一个数字必须等于创世公民数。 / The number of Genesis registrations is directly the initial count: the first number read on the mining page must be equal to the number of Genesis citizens.
#[test]
fn cid_count_starts_at_genesis_binding_len() {
    let registrar = registrar_cid_number();
    new_test_ext_with_cid_bindings(vec![
        (
            cid(&citizen_cid_number("count-genesis-a")),
            41,
            registrar.clone(),
        ),
        (cid(&citizen_cid_number("count-genesis-b")), 42, registrar),
    ])
    .execute_with(|| {
        assert_eq!(CidCount::<Test>::get(), 2);
    });
}

/// 无创世登记时计数为 0，不是 `ValueQuery` 默认值巧合，而是没有任何 Active 记录。 / The count is 0 when there is no creation registration, which is not a coincidence of the `ValueQuery` default value, but there is no Active record.
#[test]
fn cid_count_is_zero_without_any_occupied_cid() {
    new_test_ext().execute_with(|| {
        assert_eq!(CidCount::<Test>::get(), 0);
        assert_eq!(CidRegistry::<Test>::iter().count(), 0);
    });
}

/// 自助占号每成功一个 +1。 / +1 for each successful self-service account.
#[test]
fn cid_count_increments_on_self_occupy() {
    new_test_ext().execute_with(|| {
        assert_eq!(CidCount::<Test>::get(), 0);
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&citizen_cid_number("count-self-1"))));
        assert_eq!(CidCount::<Test>::get(), 1);
        assert_ok!(self_occupy(RuntimeOrigin::signed(2), cid(&citizen_cid_number("count-self-2"))));
        assert_eq!(CidCount::<Test>::get(), 2);
    });
}

/// 注册局占即绑同样 +1，与自助口径一致。 / The registration office occupies the same +1, which is consistent with the self-service caliber.
#[test]
fn cid_count_increments_on_registrar_occupy() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("count-reg-1", 1);
        assert_eq!(CidCount::<Test>::get(), 1);
        occupy_tag_as("count-reg-2", 2);
        assert_eq!(CidCount::<Test>::get(), 2);
    });
}

/// 幂等重入不得加 1：同账户同 CID 重复提交只是恢复路径，链上没有新登记记录。 / Idempotent reentry must not increment the count: repeating the same account and CID is only a recovery path and creates no new on-chain registration record.
/// 少了这条守卫，用户建档失败重试一次就把计数虚增一个，且永远无法回落。 / Without this guard, if the user fails to build a file and try again, the count will be increased by one, and it will never fall back.
#[test]
fn cid_count_stays_flat_on_rejected_reoccupy() {
    new_test_ext().execute_with(|| {
        let cid_bytes = citizen_cid_number("count-idem");
        assert_ok!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)));
        assert_eq!(CidCount::<Test>::get(), 1);
        assert_noop!(self_occupy(RuntimeOrigin::signed(1), cid(&cid_bytes)), Error::<Test>::CidAlreadyOccupied);
        assert_eq!(CidCount::<Test>::get(), 1);
        assert_eq!(CidRegistry::<Test>::iter().count(), 1);
    });
}

/// 注册局吊销 −1，且墓碑仍留在登记表里：计数只跟 Active，不跟记录条数。 / The registry revoked -1, and the tombstone remained in the registration form: the count only followed Active, not the number of records.
#[test]
fn cid_count_decrements_on_revoke_cid_while_tombstone_remains() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("count-revoke", 1);
        assert_eq!(CidCount::<Test>::get(), 1);

        assert_ok!(Identity::revoke_cid(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&citizen_cid_number("count-revoke")),
        ));
        assert_eq!(CidCount::<Test>::get(), 0);
        // 墓碑不删除：登记表仍有 1 条记录，但它已不是有效 CID。 / The tombstone is not deleted: there is still 1 record in the registration form, but it is no longer a valid CID.
        assert_eq!(CidRegistry::<Test>::iter().count(), 1);
        assert_eq!(
            CidRegistry::<Test>::get(cid(&citizen_cid_number("count-revoke")))
                .expect("tombstone kept")
                .status,
            CidRecordStatus::Revoked
        );
    });
}

/// 身份吊销联动路径（`revoke_identity`）同样 −1：两条吊销入口共用 tombstone helper， / Identity revocation linkage path (`revoke_identity`) is the same −1: two revocation entrances share tombstone helper,
/// 任何一条漏减都会让计数永久偏高。 / Any omission will make the count permanently high.
#[test]
fn cid_count_decrements_on_revoke_identity() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("count-revoke-id", 1);
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &citizen_cid_number("count-revoke-id")),
            identity_version(&citizen_cid_number("count-revoke-id")),
            identity_expires_at(),
            valid_signature(),
        ));
        assert_eq!(CidCount::<Test>::get(), 1);

        assert_ok!(Identity::revoke_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&citizen_cid_number("count-revoke-id")),
        ));
        assert_eq!(CidCount::<Test>::get(), 0);
    });
}

/// 版本必须精确等于链上当前值，超前同样被拒。 / The version must be exactly equal to the current value on the chain, and the advance will also be rejected.
#[test]
fn future_identity_version_is_rejected() {
    new_test_ext().execute_with(|| {
        occupy_tag("VER-AHEAD");
        let cid_bytes = citizen_cid_number("VER-AHEAD");
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(1, &cid_bytes),
                identity_version(&cid_bytes) + 1,
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::IdentityVersionMismatch
        );
    });
}
