//! 验证公民录入的恢复租约、投影事务及CID种子和nonce传递。 / Verify the restoration of leases, projection transactions and CID seeds and nonce transmissions entered by citizens.

use super::*;
use crate::citizens::chain_identity::IdentityOperations;
use chrono::Duration;
use onchina::transactions::handler::origin_matches_binding;
use onchina::transactions::handler::test_support::chain_session_with_context;
use onchina::transactions::session::SessionLease;
#[tokio::test]
#[ignore = "由控制台交付本机 onchina_test 数据库后执行隔离 PostgreSQL 集成回归"]
async fn recovery_lease_and_projection_commit_survive_revocation_failure_and_retry() {
    use onchina::authentication::{login::NodeInstitutionBinding, repo};
    use onchina::chain_identity::{FinalizedCidStatus, FinalizedCitizenIdentity};
    let sandbox = onchina::database::IsolatedTestDb::new();
    let owner = format!(
        "GZ018-CREG{}-000000001-2026",
        primitives::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
    );
    let citizen = format!(
        "CN000-CTZN{}-100000000-2026",
        primitives::cid::number::checksum_char_m1("CN000CTZN1000000002026", true)
    );
    let binding = NodeInstitutionBinding {
        binding_id: "original".into(),
        candidate_id: "one-institution".into(),
        institution_code: "CREG".into(),
        institution_cid_number: owner.clone(),
        bound_account_id: format!("0x{}", "11".repeat(32)),
        bound_at: Utc::now(),
        status: "ACTIVE".into(),
    };
    sandbox
        .db
        .with_client(|conn| repo::upsert_active_node_binding_conn(conn, &binding))
        .unwrap();
    let mut session = chain_session_with_context(serde_json::json!({
        "origin_binding_id":binding.binding_id,"origin_institution_cid":owner,"origin_institution_code":"CREG",
        "cid_number":citizen,"finalized_tx_hash":format!("0x{}","55".repeat(32)),"finalized_block_number":7,"finalized_block_hash":format!("0x{}","22".repeat(32)),
        "validated":{"cidType":"CTZN","familyName":"","givenName":"","citizenSex":"","citizenBirthDate":"","provinceName":"贵州省","cityName":"绥阳市","provinceCode":"GZ","cityCode":"018","townCode":"","birthProvinceCode":"","birthCityCode":"","birthTownCode":"","votingEligible":false}
    }));
    session.purpose = crate::citizens::occupy::PURPOSE_CITIZEN_OCCUPY.into();
    session.call_data = vec![
        crate::citizens::occupy::CITIZEN_IDENTITY_PALLET_INDEX,
        crate::citizens::occupy::OCCUPY_CID_CALL_INDEX,
    ];
    session.expires_at = Utc::now() - Duration::hours(1); // 已提交事务恢复不受签名会话到期阻断。 / The recovery of the submitted transaction is not blocked by the expiration of the signature session.
    sandbox.db.with_client(|conn| {
        conn.execute("INSERT INTO signing(request_id,sign_purpose,account_id,call_data,nonce_value,signing_hash,context_json,expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8)", &[&session.request_id,&session.purpose,&session.account_id,&hex::encode(&session.call_data),&i64::from(session.nonce),&session.signing_hash,&session.context,&session.expires_at]).unwrap();
        // 没有当前管理员行，恢复依然只按已确认会话的原机构完成，不能用于发新交易。 / Without the current administrator line, the recovery is still only completed according to the original institution of the confirmed session, and cannot be used to send new transactions.
        assert!(conn.query_one("SELECT to_regclass(current_schema()||'.admin') IS NULL",&[]).unwrap().get::<_,bool>(0));
        Ok(())
    }).unwrap();
    let lease = SessionLease::acquire(&sandbox.db, &session.request_id)
        .unwrap()
        .unwrap();
    assert!(SessionLease::acquire(&sandbox.db, &session.request_id)
        .unwrap()
        .is_none());
    let snapshot = FinalizedCitizenIdentity {
        genesis_hash: [1; 32],
        finalized_block_hash: [0x22; 32],
        finalized_block_number: 7,
        chain_now_seconds: 1_700_000_000,
        cid_status: FinalizedCidStatus::Active,
        registrar_cid_number: Some(binding.institution_cid_number.as_bytes().to_vec()),
        commitment: Some([3; 32]),
        residence_province_code: b"GZ".to_vec(),
        residence_city_code: b"018".to_vec(),
        account_id: Some([0x33; 32]),
        backups: None,
        binding_revision: Some(1),
        identity_version: 0,
        voting: None,
        candidate: None,
    };
    let mut finalized = onchina::chain_submit::FinalizedChainSubmit {
        tx_hash: "different-finalized-hash".into(),
        block_hash: [0x22; 32],
        block_number: 7,
    };
    assert!(super::commit_module_projection(
        &sandbox.db,
        &session,
        &lease,
        &finalized,
        Some(&snapshot)
    )
    .await
    .is_err());
    assert!(sandbox.db.find_citizen_by_cid(&citizen).unwrap().is_none()); // 消费失败须回滚已写的公民/ID。 / If you fail to consume, you must roll back the written citizen/ID.
    let hash = format!("0x{}", "55".repeat(32));
    finalized.tx_hash = hash.clone();
    let output =
        super::commit_module_projection(&sandbox.db, &session, &lease, &finalized, Some(&snapshot))
            .await
            .unwrap()
            .unwrap();
    assert!(output["id"].as_u64().unwrap() > 0);
    assert!(sandbox
        .db
        .find_chain_sign_session(&session.request_id)
        .unwrap()
        .unwrap()
        .consumed_at
        .is_some());
    assert!(super::commit_module_projection(
        &sandbox.db,
        &session,
        &lease,
        &finalized,
        Some(&snapshot)
    )
    .await
    .is_err());
    assert_eq!(
        sandbox
            .db
            .find_citizen_by_cid(&citizen)
            .unwrap()
            .unwrap()
            .id,
        output["id"].as_u64().unwrap()
    );
    assert!(origin_matches_binding(&session, &binding));
    let mut another_assignment=chain_session_with_context(session.context.clone());another_assignment.context["origin_institution_cid"]="another-assignment".into();
    assert!(origin_matches_binding(&another_assignment,&binding)); // 所选任职不改变宿主生命周期标识。 / The selected position does not change the host lifecycle logo.
    let other = NodeInstitutionBinding {
        binding_id:"rebound-node".into(),
        institution_cid_number: "different-institution".into(),
        ..binding.clone()
    };
    assert!(!origin_matches_binding(&session, &other));
    let fresh = chain_session_with_context(serde_json::json!({}));
    assert!(!origin_matches_binding(&fresh, &binding));
}

#[test]
fn archive_seed_and_nonce_are_passed_to_the_cid_protocol_unchanged() {
    let input = ValidatedCitizenInput {
        cid_type: "CTZN".into(),
        family_name: "张".into(),
        given_name: "三".into(),
        citizen_sex: "男".into(),
        citizen_birth_date: "2000-01-02".into(),
        province_name: "广东省".into(),
        city_name: "荔湾市".into(),
        province_code: "GD".into(),
        city_code: "001".into(),
        town_code: "001".into(),
        birth_province_code: "GD".into(),
        birth_city_code: "001".into(),
        birth_town_code: "002".into(),
        voting_eligible: false,
    };
    let seed = cid_seed(&input);
    assert_eq!(
        seed,
        "citizen-local-0x03961f7c25a3950ef62e7716a0e55054a60f330370ac82c65e44c88922913944"
    );
    assert_eq!(seed.len(), 80);
    assert!(seed.starts_with("citizen-local-0x"));
    assert_eq!(
        seed,
        local_citizen_cid_seed(
            "张",
            "三",
            "男",
            "2000-01-02",
            "GD",
            "001",
            "001",
            "GD",
            "001",
            "002"
        )
    );
    assert!(normalize_account_id(&seed).is_none());
    for nonce in [0u32, 1, 2, 999] {
        let cid = generate_citizen_cid_candidate(&input, &seed, nonce).unwrap();
        let year = primitives::cid::number::parse_cid_number_parts(&cid)
            .unwrap()
            .year;
        let seeded = if nonce == 0 {
            seed.clone()
        } else {
            format!("{seed}|n{nonce}")
        };
        let expected = primitives::cid::generator::generate_cid_number(
            primitives::cid::generator::GenerateCidNumberInput {
                public_key: &seeded,
                p1: "1",
                province_code: "GD",
                province_name: "广东省",
                city_code: "000",
                city_name: "荔湾市",
                year,
                institution: "CTZN",
            },
        )
        .unwrap();
        assert_eq!(cid, expected, "nonce={nonce}");
    }
}
