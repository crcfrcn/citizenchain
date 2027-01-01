//! 验证身份写入、注册局达标顺序和当前及历史资格查询。

use super::*;

#[test]
fn city_registration_counts_first_identity_once_for_the_actual_registry() {
    new_test_ext().execute_with(|| {
        let registry = cid(CITY_REGISTRY_CID);
        let voting_cid = citizen_cid_number("city-voting");
        let candidate_cid = citizen_cid_number("city-candidate");
        occupy_tag_as("city-voting", 1);
        occupy_tag_as("city-candidate", 2);
        assert_eq!(CityRegistryProgress::<Test>::get(&registry).registered, 0);

        let register = |signature| {
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registry.clone(),
                registrar_role_code(),
                voting_payload(1, &voting_cid),
                identity_version(&voting_cid),
                identity_expires_at(),
                signature,
            )
        };
        CidRegistry::<Test>::mutate(cid(&voting_cid), |record| {
            record.as_mut().unwrap().registrar_cid_number = cid(SELF_OCCUPY_REGISTRAR);
        });
        assert_noop!(register(valid_signature()), Error::<Test>::UnauthorizedRegistrar);
        assert_eq!(CityRegistryProgress::<Test>::get(&registry).registered, 0);
        for number in [&voting_cid, &candidate_cid] {
            CidRegistry::<Test>::mutate(cid(number), |record| {
                record.as_mut().unwrap().registrar_cid_number = registry.clone();
            });
        }
        assert_noop!(register(Default::default()), Error::<Test>::InvalidCitizenSignature);
        assert_ok!(register(valid_signature()));
        assert_eq!(
            CidRegistry::<Test>::get(cid(&voting_cid)).expect("record").registrar_cid_number,
            registry
        );
        assert_noop!(
            Identity::revoke_cid(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&voting_cid),
            ),
            Error::<Test>::UnauthorizedRegistrar
        );
        assert_noop!(
            Identity::revoke_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid(&voting_cid),
            ),
            Error::<Test>::UnauthorizedRegistrar
        );
        assert_noop!(
            register(valid_signature()),
            Error::<Test>::VotingIdentityAlreadyExists
        );

        let candidate = |account, citizen_cid: &[u8]| {
            Identity::upgrade_to_candidate_identity(
                RuntimeOrigin::signed(100),
                registry.clone(),
                registrar_role_code(),
                candidate_payload(account, citizen_cid),
                identity_version(citizen_cid),
                identity_expires_at(),
                valid_signature(),
            )
        };
        assert_ok!(candidate(1, &voting_cid));
        assert_eq!(CityRegistryProgress::<Test>::get(&registry).registered, 1);
        assert_ok!(candidate(2, &candidate_cid));
        assert_eq!(
            CidRegistry::<Test>::get(cid(&candidate_cid)).expect("record").registrar_cid_number,
            registry
        );
        assert_eq!(CityRegistryProgress::<Test>::get(&registry).registered, 2);
        assert_eq!(
            CityRegistryProgress::<Test>::get(registrar_cid_number()).registered,
            0
        );

        assert_ok!(Identity::revoke_identity(
            RuntimeOrigin::signed(100),
            registry.clone(),
            registrar_role_code(),
            cid(&voting_cid),
        ));
        assert_eq!(CityRegistryProgress::<Test>::get(&registry).registered, 2);
    });
}

#[test]
fn city_registration_uses_the_next_national_rank_and_qualifies_once() {
    for (already_qualified, minimum) in [
        (0, 1_001),
        (99, 1_001),
        (100, 10_001),
        (999, 10_001),
        (1_000, 100_001),
    ] {
        new_test_ext().execute_with(|| {
            let registry = cid(CITY_REGISTRY_CID);
            QualifiedCityCount::<Test>::put(already_qualified);
            CityRegistryProgress::<Test>::mutate(&registry, |progress| {
                progress.registered = minimum - 2;
            });

            Identity::record_city_registration(&registry);
            assert_eq!(
                CityRegistryProgress::<Test>::get(&registry).registered,
                minimum - 1
            );
            assert_eq!(CityRegistryProgress::<Test>::get(&registry).rank, None);
            assert_eq!(QualifiedCityCount::<Test>::get(), already_qualified);

            Identity::record_city_registration(&registry);
            Identity::record_city_registration(&registry);
            assert_eq!(
                CityRegistryProgress::<Test>::get(&registry).rank,
                Some(already_qualified + 1)
            );
            assert_eq!(QualifiedCityCount::<Test>::get(), already_qualified + 1);
        });
    }
}

#[test]
fn register_voting_identity_stores_identity_and_scope() {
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

        assert!(VotingIdentityByCid::<Test>::contains_key(cid(
            &citizen_cid_number("0001")
        )));
        assert_eq!(
            AccountIdByCid::<Test>::get(cid(&citizen_cid_number("0001"))),
            Some(1)
        );
        assert_eq!(
            CidByAccountId::<Test>::get(1),
            Some(cid(&citizen_cid_number("0001")))
        );
        assert!(Identity::voting_subject(&1, &town_scope()).is_some());
    });
}

#[test]
fn natp_resident_cannot_become_voting_citizen() {
    new_test_ext().execute_with(|| {
        // q3 补充约束:NATP 居民永远无法升级投票/竞选公民(register 走 CTZN 校验)。 / Q3 Supplementary Constraint: NATP residents can never upgrade to voting/running for citizenship (register to go through CTZN verification).
        let natp = genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: "natp-civic",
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
        assert_ok!(self_occupy(RuntimeOrigin::signed(5), cid(&natp)));
        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                voting_payload(5, &natp),
                identity_version(&natp),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::InvalidCitizenCode
        );
    });
}

#[test]
fn candidate_identity_requires_full_profile_and_enables_candidate_reader() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置。 / Occupy number first: identity is written in front.
        occupy_tag("CANDIDATE");

        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            candidate_payload(1, &citizen_cid_number("CANDIDATE")),
            identity_version(&citizen_cid_number("CANDIDATE")),
            identity_expires_at(),
            valid_signature(),
        ));

        assert!(CandidateIdentityByCid::<Test>::contains_key(cid(
            &citizen_cid_number("CANDIDATE")
        )));
        assert!(Identity::voting_subject(&1, &town_scope()).is_some());
        assert!(Identity::candidate_subject(&1, &town_scope()).is_some());
    });
}

#[test]
fn candidate_identity_requires_family_name_and_given_name_separately() {
    new_test_ext().execute_with(|| {
        occupy_tag_as("EMPTY-FAMILY", 1);
        let mut empty_family = candidate_payload(1, &citizen_cid_number("EMPTY-FAMILY"));
        empty_family.family_name = Default::default();
        assert_noop!(
            Identity::upgrade_to_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                empty_family.clone(),
                candidate_version(&empty_family),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::EmptyFamilyName
        );

        occupy_tag_as("EMPTY-GIVEN", 2);
        let mut empty_given = candidate_payload(2, &citizen_cid_number("EMPTY-GIVEN"));
        empty_given.given_name = Default::default();
        assert_noop!(
            Identity::upgrade_to_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                empty_given.clone(),
                candidate_version(&empty_given),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::EmptyGivenName
        );
    });
}

#[test]
fn revoke_identity_marks_status_and_disables_eligibility() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置。 / Occupy number first: identity is written in front.
        occupy_tag("REVOKE");

        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            candidate_payload(1, &citizen_cid_number("REVOKE")),
            identity_version(&citizen_cid_number("REVOKE")),
            identity_expires_at(),
            valid_signature(),
        ));
        assert_ok!(Identity::revoke_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            cid(&citizen_cid_number("REVOKE")),
        ));

        let stored = VotingIdentityByCid::<Test>::get(cid(&citizen_cid_number("REVOKE")))
            .expect("identity should remain");
        assert_eq!(stored.citizen_status, CitizenStatus::Revoked);
        assert!(!CandidateIdentityByCid::<Test>::contains_key(cid(
            &citizen_cid_number("REVOKE")
        )));
        assert_eq!(
            AccountIdByCid::<Test>::get(cid(&citizen_cid_number("REVOKE"))),
            Some(1)
        );
        assert!(Identity::voting_subject(&1, &town_scope()).is_none());

        let cid_number = cid(&citizen_cid_number("REVOKE"));
        let identity_before = VotingIdentityByCid::<Test>::get(&cid_number);
        let record_before = CidRegistry::<Test>::get(&cid_number);
        let wallets_before = Identity::binding_accounts(&cid_number);
        assert_noop!(
            Identity::revoke_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                cid_number.clone(),
            ),
            Error::<Test>::CidAlreadyRevoked
        );
        assert_eq!(
            VotingIdentityByCid::<Test>::get(&cid_number),
            identity_before
        );
        assert_eq!(CidRegistry::<Test>::get(&cid_number), record_before);
        assert_eq!(
            Identity::binding_accounts(&cid_number),
            wallets_before
        );
    });
}

#[test]
fn frozen_eligibility_preserves_membership_before_identity_update() {
    new_test_ext().execute_with(|| {
        occupy_tag("SNAPSHOT-OLD");
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &citizen_cid_number("SNAPSHOT-OLD")),
            identity_version(&citizen_cid_number("SNAPSHOT-OLD")),
            identity_expires_at(),
            valid_signature(),
        ));

        let date = crate::utc_date(test_time_secs()).unwrap();
        let anchor = NextEligibilityRevision::<Test>::get();
        assert!(
            Identity::voting_subject_at_snapshot(&1, &town_scope(), date, anchor).is_some()
        );

        // 同一账户迁往另一乡镇后，旧提案仍按创建时身份判断；新提案使用新身份。 / After the same account is moved to another township, the old proposal is still judged according to the identity at the time of creation; the new proposal uses the new identity.
        let mut moved = voting_payload(1, &citizen_cid_number("SNAPSHOT-OLD"));
        moved.residence_town_code = code(b"4301002");
        assert_ok!(Identity::update_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            moved.clone(),
            voting_version(&moved),
            identity_expires_at(),
            valid_signature(),
        ));

        assert!(
            Identity::voting_subject_at_snapshot(&1, &town_scope(), date, anchor).is_some()
        );
        let updated = NextEligibilityRevision::<Test>::get();
        assert!(
            Identity::voting_subject_at_snapshot(&1, &town_scope(), date, updated).is_none()
        );
    });
}

#[test]
fn expired_passport_cannot_vote() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置。 / Occupy number first: identity is written in front.
        occupy_tag("EXPIRED");

        let mut payload = voting_payload(1, &citizen_cid_number("EXPIRED"));
        payload.passport_valid_from = 20200101;
        payload.passport_valid_until = 20250101;

        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            payload.clone(),
            voting_version(&payload),
            identity_expires_at(),
            valid_signature(),
        ));

        assert!(Identity::voting_subject(&1, &town_scope()).is_none());
        assert!(Identity::candidate_subject(&1, &town_scope()).is_none());
    });
}

#[test]
fn not_yet_valid_passport_cannot_vote() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置。 / Occupy number first: identity is written in front.
        occupy_tag("FUTURE");

        let mut payload = voting_payload(1, &citizen_cid_number("FUTURE"));
        payload.passport_valid_from = 20300101;
        payload.passport_valid_until = 20400101;

        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            payload.clone(),
            voting_version(&payload),
            identity_expires_at(),
            valid_signature(),
        ));

        assert!(Identity::voting_subject(&1, &town_scope()).is_none());
    });
}

#[test]
fn candidate_identity_stores_sex_and_public_profile() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置。 / Occupy number first: identity is written in front.
        occupy_tag("SEX");

        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            candidate_payload(1, &citizen_cid_number("SEX")),
            identity_version(&citizen_cid_number("SEX")),
            identity_expires_at(),
            valid_signature(),
        ));

        let stored = CandidateIdentityByCid::<Test>::get(cid(&citizen_cid_number("SEX")))
            .expect("candidate stored");
        assert_eq!(stored.citizen_sex, CitizenSex::Female);
        assert_eq!(stored.family_name, family_name(b"Citizen"));
        assert_eq!(stored.given_name, given_name(b"One"));
        assert_eq!(stored.birth_date, 20000131);
        // 固定链上日 20260702 − 出生 20000131 → 26 周岁。 / Fixed chain date 20260702 − birth 20000131 → 26 years old.
        assert_eq!(Identity::candidate_age(&1), Some(26));
    });
}

#[test]
fn candidate_birth_date_is_immutable_on_update() {
    new_test_ext().execute_with(|| {
        occupy_tag("IMMUT");
        let cid = citizen_cid_number("IMMUT");
        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            candidate_payload(1, &cid),
            identity_version(&cid),
            identity_expires_at(),
            valid_signature(),
        ));

        // 更新竞选身份时试图改出生日期 → 拒绝。 / When updating the campaign status, try to change the date of birth → refuse.
        let mut tampered = candidate_payload(1, &cid);
        tampered.birth_date = 19990101;
        assert_noop!(
            Identity::update_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                tampered.clone(),
                candidate_version(&tampered),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::BirthDateImmutable
        );
    });
}

#[test]
fn candidate_birth_scope_and_sex_are_immutable_on_update() {
    new_test_ext().execute_with(|| {
        occupy_tag("IMMUT-PROFILE");
        let cid = citizen_cid_number("IMMUT-PROFILE");
        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            candidate_payload(1, &cid),
            identity_version(&cid),
            identity_expires_at(),
            valid_signature(),
        ));

        // 更新竞选身份时试图改性别 → 拒绝(D4a:填后锁定)。 / When updating the campaign identity, try to change the gender → refuse (D4a: fill in and pinned).
        let mut tampered_sex = candidate_payload(1, &cid);
        tampered_sex.citizen_sex = CitizenSex::Male;
        assert_noop!(
            Identity::update_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                tampered_sex.clone(),
                candidate_version(&tampered_sex),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::CandidateProfileImmutable
        );

        // 试图改出生市码 → 同样拒绝。 / Try to change the birth code → also refuse.
        let mut tampered_city = candidate_payload(1, &cid);
        tampered_city.birth_city_code = code(b"4302");
        assert_noop!(
            Identity::update_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                tampered_city.clone(),
                candidate_version(&tampered_city),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::CandidateProfileImmutable
        );
    });
}

#[test]
fn candidate_illegal_birth_date_rejected() {
    new_test_ext().execute_with(|| {
        occupy_tag("BADDOB");
        let mut payload = candidate_payload(1, &citizen_cid_number("BADDOB"));
        payload.birth_date = 20261340; // 非法月/日 / Illegal month/day
        assert_noop!(
            Identity::upgrade_to_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                payload.clone(),
                candidate_version(&payload),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::InvalidBirthDate
        );
    });
}

#[test]
fn candidate_future_birth_date_rejected() {
    new_test_ext().execute_with(|| {
        occupy_tag("FUTDOB");
        let mut payload = candidate_payload(1, &citizen_cid_number("FUTDOB"));
        payload.birth_date = 20990101; // 未来出生 → 算不出年龄 / Future birth → I can't calculate the age
        assert_noop!(
            Identity::upgrade_to_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                payload.clone(),
                candidate_version(&payload),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::InvalidBirthDate
        );
    });
}

#[test]
fn candidate_under_sixteen_cannot_register_onchain_identity() {
    new_test_ext().execute_with(|| {
        // 占号先行:身份写入前置。 / Occupy number first: identity is written in front.
        occupy_tag("UNDERAGE");

        // 投票身份不再链上校验年龄;最小年龄门只在竞选身份按 birth_date 实时判定。 / Voting identity is no longer checked on-chain age; the minimum age gate is only determined in real time according to birth_date in the campaign identity.
        // 固定时间 20260702 下出生 20150301 → 11 周岁,未满 16。 / Fixed time 20260702 Born 20150301 → 11 years old, under 16 years old.
        let mut payload = candidate_payload(1, &citizen_cid_number("UNDERAGE"));
        payload.birth_date = 20150301;

        assert_noop!(
            Identity::upgrade_to_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                payload.clone(),
                candidate_version(&payload),
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::UnderCandidateAge
        );
    });
}

/// 历史载荷重放被拒：迁居换照后，旧签名不得把居住地与护照窗口回滚。 / Historical load is rejected: After moving to change the passport, the old signature shall not roll back the residence and the passport window.
#[test]
fn replaying_an_old_voting_payload_is_rejected_by_identity_version() {
    new_test_ext().execute_with(|| {
        occupy_tag("REPLAY-OLD");
        let cid_bytes = citizen_cid_number("REPLAY-OLD");
        let original = voting_payload(1, &cid_bytes);
        let original_version = identity_version(&cid_bytes);
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            original.clone(),
            original_version,
            identity_expires_at(),
            valid_signature(),
        ));

        // 公民迁往另一乡镇并换发护照，有效期延长。 / If a citizen moves to another township and is issued a new passport, the validity period will be extended.
        let mut moved = voting_payload(1, &cid_bytes);
        moved.residence_town_code = code(b"4301002");
        moved.passport_valid_until = 20400630;
        assert_ok!(Identity::update_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            moved,
            identity_version(&cid_bytes),
            identity_expires_at(),
            valid_signature(),
        ));

        // 原载荷 + 原版本号原样重提：版本已推进，拒绝。 / Original payload + original version number as it is: the version has been advanced, rejected.
        assert_noop!(
            Identity::update_voting_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                original,
                original_version,
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::IdentityVersionMismatch
        );

        // 链上仍是迁居后的状态，未被回滚。 / The on-chain state still reflects the relocation and was not rolled back.
        let current = VotingIdentityByCid::<Test>::get(cid(&cid_bytes)).expect("identity");
        assert_eq!(current.residence_town_code.as_slice(), b"4301002");
        assert_eq!(current.passport_valid_until, 20400630);
    });
}

/// 竞选身份写入同样受版本保护：旧版本号提交即拒。 / The campaign identity is also protected by the version: the old version number will be rejected if it is submitted.
#[test]
fn replaying_an_old_candidate_payload_is_rejected_by_identity_version() {
    new_test_ext().execute_with(|| {
        occupy_tag("REPLAY-CAND");
        let cid_bytes = citizen_cid_number("REPLAY-CAND");
        let payload = candidate_payload(1, &cid_bytes);
        let stale_version = identity_version(&cid_bytes);
        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            payload.clone(),
            stale_version,
            identity_expires_at(),
            valid_signature(),
        ));

        assert_noop!(
            Identity::update_candidate_identity(
                RuntimeOrigin::signed(100),
                registrar_cid_number(),
                registrar_role_code(),
                payload,
                stale_version,
                identity_expires_at(),
                valid_signature(),
            ),
            Error::<Test>::IdentityVersionMismatch
        );
    });
}


#[test]
fn seat_population_counts_registered_cid_independently_of_voting_and_refreshes_residence() {
    use frame_support::traits::Hooks;
    new_test_ext().execute_with(|| {
        occupy_tag_as("seats-resident", 1);
        let number = citizen_cid_number("seats-resident");
        let person = cid(&number);
        CidRegistry::<Test>::mutate(&person, |row| {
            let row = row.as_mut().unwrap();
            row.residence_province_code = code(b"GD");
            row.residence_city_code = code(b"001");
        });
        RealNameIdentityByCid::<Test>::insert(&person, [2u8; 32]);
        let flush = || <Identity as Hooks<u64>>::on_idle(1, frame_support::weights::Weight::MAX);
        assert_eq!(Identity::seat_city_population(*b"GD",*b"001"),None);
        flush();
        assert_eq!(Identity::seat_city_population(*b"GD",*b"001"),Some(1));
        assert_eq!(Identity::registered_seat_population(ResidentArea::CityWithoutTown(*b"GD",*b"001")),Some(1));
        assert_eq!(Identity::seat_town_population(*b"GD",*b"001",*b"001"),None);

        let mut towns = alloc::vec::Vec::new();
        genesis::cid::country::area::for_city_towns(b"GD001", |town| towns.push(town));
        assert!(towns.len() >= 2);
        let [first, second] = [towns[0], towns[1]];
        VotingIdentityByCid::<Test>::insert(&person,VotingIdentity {
            passport_valid_from:20200101,passport_valid_until:20210101,
            citizen_status:CitizenStatus::Normal,residence_province_code:code(b"GD"),
            residence_city_code:code(b"001"),residence_town_code:code(&first),updated_at:1,
        });
        SeatResidenceChanges::<Test>::insert(&person,());
        flush();
        assert_eq!(Identity::seat_city_population(*b"GD",*b"001"),Some(1));
        assert_eq!(Identity::seat_town_population(*b"GD",*b"001",first),Some(1));
        VotingIdentityByCid::<Test>::mutate(&person, |row| {
            row.as_mut().unwrap().residence_town_code = code(&second);
        });
        SeatResidenceChanges::<Test>::insert(&person,());
        flush();
        assert_eq!(Identity::seat_town_population(*b"GD",*b"001",first),Some(0));
        assert_eq!(Identity::seat_town_population(*b"GD",*b"001",second),Some(1));
        CidRegistry::<Test>::mutate(&person,|row|row.as_mut().unwrap().status=CidRecordStatus::Revoked);
        SeatResidenceChanges::<Test>::insert(&person,());
        flush();
        assert_eq!(Identity::seat_city_population(*b"GD",*b"001"),Some(0));
        assert_eq!(Identity::seat_town_population(*b"GD",*b"001",second),Some(0));
    });
}

#[test]
fn seat_review_is_removed_by_registrar_revocation() {
    use frame_support::{traits::Hooks, weights::Weight};
    new_test_ext().execute_with(|| {
        let tag = "seat-review-revocation";
        occupy_tag_as(tag, 1);
        let number = citizen_cid_number(tag);
        let person = cid(&number);
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(100),
            registrar_cid_number(),
            registrar_role_code(),
            voting_payload(1, &number),
            identity_version(&number),
            identity_expires_at(),
            valid_signature(),
        ));
        Identity::review_migrated_seat_residence(&person);
        let flush = || <Identity as Hooks<u64>>::on_idle(1, Weight::MAX);
        flush();
        assert!(SeatResidenceReview::<Test>::contains_key(&person));
        assert_eq!(Identity::registered_seat_population(ResidentArea::Unmapped), Some(1));

        assert_ok!(Identity::revoke_identity(
            RuntimeOrigin::signed(100), registrar_cid_number(), registrar_role_code(), person.clone(),
        ));
        assert_eq!(Identity::registered_seat_population(ResidentArea::Unmapped), None);
        flush();
        assert!(!SeatResidenceReview::<Test>::contains_key(&person));
        assert!(!SeatResidents::<Test>::contains_key(&person));
        assert_eq!(Identity::registered_seat_population(ResidentArea::Unmapped), Some(0));
    });
}
