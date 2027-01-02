// Regression tests, expanded in their original module scopes.

macro_rules! registry_citizens_tests {
    (citizens_directory) => {
        #[test]
        fn latest_registrar_owns_the_person_even_with_same_residence() {
            let mut record = finalized_directory::Person {
                registrar: b"previous".to_vec(),
                area: [b"GZ".to_vec(), b"018".to_vec(), Vec::new()],
                registered_at: 12,
            };
            let provinces = Some(vec!["GZ"]);
            assert!(belongs_to_registry(&record, b"previous", &provinces, Some("018"), None));
            record.registrar = b"receiving".to_vec();
            assert!(!belongs_to_registry(&record, b"previous", &provinces, Some("018"), None));
            assert!(belongs_to_registry(&record, b"receiving", &provinces, Some("018"), None));
            record.set_residence(identity::VotingIdentity {
                passport_valid_from: 10, passport_valid_until: 20,
                citizen_status: identity::CitizenStatus::Normal,
                residence_province_code: b"GD".to_vec().try_into().unwrap(),
                residence_city_code: b"001".to_vec().try_into().unwrap(),
                residence_town_code: b"006".to_vec().try_into().unwrap(),
                updated_at: 42,
            });
            assert!(!belongs_to_registry(&record, b"receiving", &provinces, Some("018"), None));
            assert!(belongs_to_registry(&record, b"receiving", &Some(vec!["GD"]), Some("001"), Some("006")));
        }
        #[test]
        fn directory_cursor_keeps_its_position_when_the_anchor_leaves() {
            let mut cids = ["directory-a", "directory-b", "directory-c"]
                .map(|seed| nodeon::testing::person_for("CTZN", seed));
            cids.sort();
            let [first, second, third] = cids;
            let mut owned = vec![(0, third.clone()), (21, second.clone()), (21, first.clone())];
            let (page, next) = directory_window(&mut owned, None, 1).unwrap();
            assert_eq!(page, &[(21, first.clone())]);
            let next = next.unwrap();
            assert_eq!(next, format!("21:{first}"));

            owned.retain(|(_, cid)| cid != &first);
            let (page, next) = directory_window(&mut owned, Some(&next), 1).unwrap();
            assert_eq!(page, &[(21, second.clone())]);
            let next = next.unwrap();
            let (page, next) = directory_window(&mut owned, Some(&next), 1).unwrap();
            assert_eq!(page, &[(0, third.clone())]);
            assert!(next.is_none());
            let last = format!("0:{third}");
            let (page, next) = directory_window(&mut owned, Some(&last), 1).unwrap();
            assert!(page.is_empty());
            assert!(next.is_none());
            assert!(directory_window(&mut [], None, 1).unwrap().0.is_empty());

            for invalid in [
                "chain:".into(), "bad".into(), "18446744073709551615:bad".into(),
                format!("021:{second}"), "21:invalid-cid".into(), format!("21:{second}:extra"),
            ] {
                assert_eq!(directory_window(&mut owned, Some(&invalid), 1).unwrap_err(), "invalid page cursor");
            }
        }

    };

    (citizens_signing_deadline) => {
        #[test]
        fn citizen_archive_cleanup_is_idempotent_and_scoped() {
            let root = std::env::temp_dir().canonicalize().unwrap()
                .join(format!("citizen-file-{}", uuid::Uuid::new_v4()));
            let cid = "fixture-citizen";
            let dir = root.join(cid);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("archive");
            let other = root.join("other");
            std::fs::write(&file, b"test attachment").unwrap();
            std::fs::write(&other, b"other attachment").unwrap();
            assert!(crate::documents::remove_archive(&root, cid, &other).is_err());
            crate::documents::remove_archive(&root, cid, &file).unwrap();
            crate::documents::remove_archive(&root, cid, &file).unwrap();
            assert_eq!(std::fs::read(&other).unwrap(), b"other attachment");
            std::fs::remove_dir_all(root).unwrap();
        }

        #[test]
        #[ignore = "需要隔离的 PostgreSQL 19.0 测试库"]
        fn citizen_upload_rechecks_the_archive_after_concurrent_deregistration() {
            use crate::citizens::admin_entry::CitizenWrites;
            use crate::documents::{handler::CitizenDocuments, model::CitizenDocument};
            use nodeon::{Db, institutions::IsolatedTestDb};
            use onpsql::institution::registry_projection::{self, EntityKind};

            let sandbox = IsolatedTestDb::new();
            let cid = "fixture-citizen";
            let account = format!("0x{}", "11".repeat(32));
            let writer = sandbox.db.clone();
            let handle = sandbox.db.with_client(move |conn| {
                conn.execute("INSERT INTO citizen(cid_number,province_code,city_code,citizen_status,voting_eligible,creator_account)
                    VALUES($1,'GZ','018','ACTIVE',false,$2)", &[&cid,&account]).unwrap();
                let mut tx = conn.transaction().unwrap();
                Db::lock_citizen_conn(&mut tx,cid)?;
                let (started, ready) = std::sync::mpsc::channel();
                let handle = std::thread::spawn(move || {
                    started.send(()).unwrap();
                    writer.insert_citizen_document(&CitizenDocument {
                        id: 0, cid_number: cid.into(), file_name: "test".into(), document_type: "证件".into(),
                        file_size: 1, file_hash: "fixture".into(), uploader_account_id: account,
                        uploaded_at: chrono::Utc::now(),
                    }, "GZ", "018", "fixture-upload")
                });
                ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
                registry_projection::deregister(&mut tx, cid, EntityKind::Citizen)?;
                tx.commit().map_err(|error| error.to_string())?;
                Ok(handle)
            }).unwrap();
            let error = handle.join().unwrap().err().unwrap();
            assert_eq!(error, "公民档案已不存在");
            sandbox.db.with_client(|conn| {
                assert_eq!(conn.query_one("SELECT count(*) FROM document", &[]).unwrap().get::<_, i64>(0), 0);
                Ok(())
            }).unwrap();
        }

        #[test]
        fn identity_review_uses_one_bounded_deadline() {
            let issued = chrono::DateTime::<chrono::Utc>::from_timestamp(1_800_000_000, 0).unwrap();
            let deadline = issued + chrono::Duration::seconds(600);
            for elapsed in [0, 50, 300, 599] {
                let resumed = issued + chrono::Duration::seconds(elapsed);
                let expiry = identity_signing_deadline(resumed, deadline.timestamp() as u64).unwrap();
                assert_eq!(expiry, deadline);
                let request = nodeon::qr::build_sign_request_bytes(
                    "fixture-identity-admin-qr", resumed.timestamp(), expiry.timestamp(),
                    &format!("0x{}", "11".repeat(32)), &[1, 2, 3], 2560,
                ).unwrap();
                let body: serde_json::Value = serde_json::from_str(&request).unwrap();
                assert_eq!(body["e"], deadline.timestamp());
            }
            assert!(identity_signing_deadline(deadline, deadline.timestamp() as u64).is_none());
            assert!(identity_signing_deadline(issued, deadline.timestamp() as u64 + 1).is_none());
        }
    };


    (citizens_admin_entry_chain_projection_tests) => {
        // 验证公民录入的恢复租约、投影事务及CID种子和nonce传递。 / Verify the restoration of leases, projection transactions and CID seeds and nonce transmissions entered by citizens.

        use super::*;
        use crate::citizens::chain_identity::IdentityOperations;
        use chrono::Duration;
        use nodeon::transactions::handler::origin_matches_binding;
        use nodeon::transactions::handler::test_support::chain_session_with_context;
        use nodeon::transactions::session::SessionLease;
        #[tokio::test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        async fn recovery_lease_and_projection_commit_survive_revocation_failure_and_retry() {
            use nodeon::authentication::{login::NodeInstitutionBinding, repo};
            use nodeon::chain_identity::{FinalizedCidStatus, FinalizedCitizenIdentity};
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let owner = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
            );
            let citizen = format!(
                "CN000-CTZN{}-100000000-2026",
                genesis::cid::number::checksum_char_m1("CN000CTZN1000000002026", true)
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

                identity_version: 0,
                supports_real_name: false,
                real_name: None,
                voting: None,
                candidate: None,
            };
            let mut finalized = nodeon::chain_submit::FinalizedChainSubmit {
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
                let year = genesis::cid::number::parse_cid_number_parts(&cid)
                    .unwrap()
                    .year;
                let seeded = if nonce == 0 {
                    seed.clone()
                } else {
                    format!("{seed}|n{nonce}")
                };
                let expected = genesis::cid::generator::generate_cid_number(
                    genesis::cid::generator::GenerateCidNumberInput {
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
    };

    (citizens_admin_entry_citizen_id_tests) => {
        // 验证公民编号并发唯一及容量耗尽错误。 / Verify the uniqueness of the citizen number and the capacity exhaustion error.

        use super::*;
        use crate::citizens::admin_entry::CitizenWrites;

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn concurrent_ids_are_unique_and_capacity_exhaustion_is_explicit() {
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let handles = (0..8)
                .map(|_| {
                    let db = sandbox.db.clone();
                    std::thread::spawn(move || {
                        (0..16)
                            .map(|_| db.with_client(Db::allocate_citizen_id_conn).unwrap())
                            .collect::<Vec<_>>()
                    })
                })
                .collect::<Vec<_>>();
            let ids = handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap())
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(ids.len(), 128);
            assert_eq!(ids.first(), Some(&1));
            assert_eq!(ids.last(), Some(&128));
            sandbox
                .db
                .with_client(|conn| {
                    conn.execute(
                        "UPDATE sequence SET last_value=9223372036854775807 WHERE seq_key='citizen_id'",
                        &[],
                    )
                    .unwrap();
                    assert!(Db::allocate_citizen_id_conn(conn).is_err());
                    Ok(())
                })
                .unwrap();
        }
    };

    (citizens_admin_entry_edit_tests) => {
        // 验证公民规范账户输出及并发编辑和过期投影的事务回滚。 / Verify the transaction rollback of citizen-standard account output and concurrent editing and expired projection.

        use super::*;
        use crate::citizens::admin_entry::CitizenWrites;
        use crate::citizens::chain_identity::IdentityOperations;

        fn base_record() -> CitizenRecord {
            CitizenRecord {
                id: 1,
                cid_number: format!(
                    "CN000-CTZN{}-100000000-2026",
                    genesis::cid::number::checksum_char_m1("CN000CTZN1000000002026", true)
                ),
                passport_no: String::new(),
                family_name: String::new(),
                given_name: String::new(),
                citizen_sex: String::new(),
                citizen_birth_date: String::new(),
                account_id: None,

                binding_block_number: None,
                binding_block_hash: None,
                citizen_status: CitizenStatus::Normal,
                voting_eligible: false,
                passport_valid_from: String::new(),
                passport_valid_until: String::new(),
                status_updated_at: None,
                province_code: "GZ".to_string(),
                city_code: "018".to_string(),
                town_code: String::new(),
                birth_province_code: String::new(),
                birth_city_code: String::new(),
                birth_town_code: String::new(),
                archive_hash: None,
                onchain_tx_hash: None,
                onchain_block_number: None,
                onchain_at: None,
                creator_account_id: "0x".to_string() + &"9c".repeat(32),
                created_at: chrono::DateTime::from_timestamp(1_779_580_800, 0).unwrap(),
                updater_account_id: None,
                updated_at: chrono::DateTime::from_timestamp(1_779_580_800, 0).unwrap(),
            }
        }

        #[test]
        fn citizen_outputs_only_expose_canonical_account_identity() {
            let mut record = base_record();
            let account_id = format!("0x{}", "11".repeat(32));
            record.account_id = Some(account_id.clone());
            for output in [
                serde_json::to_value(create_output_from_record(record.clone())).unwrap(),
                serde_json::to_value(crate::citizens::model::citizen_row_from_record(&record)).unwrap(),
            ] {
                assert_eq!(output["accountId"], account_id);
                assert!(output.get("cc58Address").is_none());
                assert!(output.get("cc58_address").is_none());
            }
            assert_eq!(
                resolve_citizen_account(&account_id).unwrap().account_id,
                account_id
            );
            for invalid in [
                "",
                "0x11",
                "11",
                "0xAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            ] {
                assert!(resolve_citizen_account(invalid).is_err());
            }
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn citizen_list_uses_created_at_and_row_id_for_nonempty_pages() {
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let mut older = base_record();
            let mut newer = base_record();
            newer.cid_number = format!(
                "CN000-CTZN{}-100000001-2026",
                genesis::cid::number::checksum_char_m1("CN000CTZN1000000012026", true)
            );
            newer.updater_account_id = Some(format!("0x{}", "23".repeat(32)));
            older.id = sandbox.db.upsert_citizen_row(&older).unwrap();
            newer.id = sandbox.db.upsert_citizen_row(&newer).unwrap();
            assert!(older.id < newer.id);
            let scope = || Some(vec!["GZ"]);
            let db = sandbox.db.clone();
            let page = std::thread::spawn(move || {
                let db = db.worker_database(
                    genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID,
                    onpsql::institution::Application::Registry,
                ).unwrap();
                db.list_citizens_page("", scope(), Some("018"), None, None, 1, None).unwrap()
            }).join().unwrap();
            assert_eq!(page.items[0].cid_number, newer.cid_number);
            assert!(page.has_more);
            let cursor = page.next_cursor.as_deref().unwrap();
            let anchor = decode_db_page_cursor(Some(cursor)).unwrap().unwrap();
            assert_eq!(anchor.created_at, newer.created_at);
            assert_eq!(anchor.id, i64::try_from(newer.id).unwrap());

            let page = sandbox.db.list_citizens_page("", scope(), Some("018"), None, Some(cursor), 1, None).unwrap();
            assert_eq!(page.items[0].cid_number, older.cid_number);
            assert!(!page.has_more);
            assert!(page.next_cursor.is_none());

            let page = sandbox.db.list_citizens_page(&newer.cid_number, scope(), Some("018"), None, None, 1, None).unwrap();
            assert_eq!(page.items[0].cid_number, newer.cid_number);
            assert!(sandbox.db.list_citizens_page("", Some(vec!["GD"]), None, None, None, 1, None).unwrap().items.is_empty());

            sandbox.db.with_client(|conn| {
                conn.execute("INSERT INTO document(cid_number,province_code,city_code,file_name,document_type,file_path,file_hash,uploader_account,uploaded_at)
                    VALUES($1,'GZ','018','档案','证件','fixture-prior-file','fixture-hash',$2,now())",
                    &[&newer.cid_number, &"0x1111111111111111111111111111111111111111111111111111111111111111"]).map_err(|error| error.to_string())?;
                Ok(())
            }).unwrap();

            // 第二页已经返回链上条目后，另一数据库连接补建第三页的档案。
            let mut fresh = ["100000010", "100000011"].map(|id| {
                let stem = format!("CN000CTZN{id}2026");
                let checksum = genesis::cid::number::checksum_char_m1(&stem, true);
                format!("CN000-CTZN{checksum}-{id}-2026")
            });
            fresh.sort();
            let owned = vec![(22, older.cid_number.clone()), (21, fresh[1].clone()), (21, fresh[0].clone())];
            let (first, cursor) = crate::citizens::handler::directory_page(&sandbox.db, owned.clone(), &[], None, 1).unwrap();
            assert_eq!(first[0]["cidNumber"], older.cid_number);
            let (second, cursor) = crate::citizens::handler::directory_page(&sandbox.db, owned.clone(), &[], cursor.as_deref(), 1).unwrap();
            assert_eq!(second[0]["cidNumber"], fresh[0]);
            assert!(second[0]["id"].is_null());
            let mut incoming = base_record();
            incoming.cid_number = fresh[1].clone();
            incoming.given_name = "补建档案".into();
            let db = sandbox.db.clone();
            std::thread::spawn(move || db.upsert_citizen_row(&incoming).unwrap()).join().unwrap();

            let (third, next) = crate::citizens::handler::directory_page(&sandbox.db, owned.clone(), &[], cursor.as_deref(), 1).unwrap();
            assert_eq!(third[0]["cidNumber"], fresh[1]);
            assert_eq!(third[0]["givenName"], "补建档案");
            assert!(next.is_none());
            let (all, next) = crate::citizens::handler::directory_page(&sandbox.db, owned, &[], None, 3).unwrap();
            assert_eq!(all, [first, second, third].concat());
            assert!(next.is_none());
            assert_eq!(sandbox.db.list_citizens_page(&newer.cid_number, scope(), Some("018"), None, None, 1, None).unwrap().items.len(), 1);
            let attachment = sandbox.db.with_client(|conn| {
                conn.query_one("SELECT file_path FROM document WHERE cid_number=$1", &[&newer.cid_number])
                    .map(|row| row.get::<_, String>(0)).map_err(|error| error.to_string())
            }).unwrap();
            assert_eq!(attachment, "fixture-prior-file");
        }

        fn input() -> AdminEditCitizenInput {
            AdminEditCitizenInput {
                province_name: None,
                actor_role_code: None,
                family_name: "程".to_string(),
                given_name: "伟".to_string(),
                city_code: "018".to_string(),
                // 唯一 china.sqlite 中 GZ/018 的真实三位镇码（坪乐镇）。 / The only real three-digit town code of GZ/018 in china.sqlite (Pingle Town).
                town_code: "013".to_string(),
                voting_eligible: true,
                citizen_sex: "MALE".to_string(),
                citizen_birth_date: "1988-05-20".to_string(),
                birth_province_code: "GZ".to_string(),
                birth_city_code: "018".to_string(),
                birth_town_code: "013".to_string(),
            }
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn concurrent_edits_lock_identity_and_stale_projection_rolls_back_all_indexes() {
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let owner = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
            );
            let ctx = nodeon::authentication::login::AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: nodeon::testing::person_cid(),
                roles: vec![nodeon::authentication::login::AdminRole { code: "CITY_REGISTRY_COMMISSIONER".into(), province: Some("贵州省".into()), city: Some("绥阳市".into()), town: None }],
                account_id: format!("0x{}", "9c".repeat(32)),
                institution_cid_number: owner.clone(),
                institution_code: "CREG".into(),
                admin_level: Some("CITY".into()),
                family_name: "测".into(),
                given_name: "试".into(),
                scope_province_name: Some("贵州省".into()),
                scope_city_name: Some("绥阳市".into()),
                scope_town_name: None,
                short_name: None,
            };
            let record = base_record();
            let binding = nodeon::authentication::login::NodeInstitutionBinding {
                binding_id: "edit-binding".into(),
                candidate_id: "edit-candidate".into(),
                institution_code: "CREG".into(),
                institution_cid_number: owner,
                bound_account_id: ctx.account_id.clone(),
                bound_at: record.created_at,
                status: "ACTIVE".into(),
            };
            sandbox
                .db
                .with_client(|conn| {
                    nodeon::authentication::repo::upsert_active_node_binding_conn(conn, &binding)
                })
                .unwrap();
            let initial_cid = format!(
                "CN000-CTZN{}-100000001-2026",
                genesis::cid::number::checksum_char_m1("CN000CTZN1000000012026", true),
            );
            let initial_fields = validate_citizen_input(&ctx, &AdminCreateCitizenInput {
                province_name: None,
                cid_type: "CTZN".into(), account_ids: None, actor_role_code: None,
            }).ok().expect("valid test registry scope");
            let snapshot = FinalizedCitizenIdentity {
                genesis_hash: [1; 32],
                finalized_block_hash: [2; 32],
                finalized_block_number: 12,
                chain_now_seconds: 1_800_000_000,
                cid_status: nodeon::chain_identity::FinalizedCidStatus::Active,
                registrar_cid_number: Some(b"SELF".to_vec()),
                commitment: None,
                residence_province_code: vec![],
                residence_city_code: vec![],
                account_id: Some([0x22; 32]),
                backups: None,
                identity_version: 0,
                supports_real_name: false,
                real_name: None,
                voting: None,
                candidate: None,
            };
            let initial = Some((initial_fields, snapshot));
            let mut invalid = input();
            invalid.city_code = "999".into();
            assert!(sandbox.db.with_client(|conn| {
                apply_citizen_edit_conn(conn, &ctx, "edit-binding", &initial_cid, &invalid, initial.as_ref())
            }).unwrap().is_err());
            assert!(sandbox.db.find_citizen_by_cid(&initial_cid).unwrap().is_none());
            let created = sandbox.db.with_client(|conn| {
                apply_citizen_edit_conn(conn, &ctx, "edit-binding", &initial_cid, &input(), initial.as_ref())
            }).unwrap().ok().expect("first edit creates an archive");
            assert_eq!(created.cid_number, initial_cid);
            assert_eq!(created.account_id, Some(format!("0x{}", "22".repeat(32))));
            assert!(created.onchain_tx_hash.is_none());
            assert!(!created.passport_no.is_empty());

            sandbox.db.upsert_citizen_row(&record).unwrap();
            let handles = ["1988-05-20", "1989-05-20"]
                .into_iter()
                .map(|birth| {
                    let db = sandbox.db.clone();
                    let ctx = ctx.clone();
                    let cid = record.cid_number.clone();
                    std::thread::spawn(move || {
                        let mut edit = input();
                        edit.citizen_birth_date = birth.into();
                        db.with_client(|conn| {
                            apply_citizen_edit_conn(conn, &ctx, "edit-binding", &cid, &edit, None)
                        })
                        .unwrap()
                        .is_ok()
                    })
                })
                .collect::<Vec<_>>();
            assert_eq!(
                handles
                    .into_iter()
                    .map(|handle| handle.join().unwrap())
                    .filter(|success| *success)
                    .count(),
                1
            );
            let saved = sandbox
                .db
                .find_citizen_by_cid(&record.cid_number)
                .unwrap()
                .unwrap();
            assert!(!saved.passport_no.is_empty());
            assert!(saved.id > 0);
            let mut current = saved.clone();
            current.binding_block_number = Some(2);
            current.account_id = Some(format!("0x{}", "33".repeat(32)));
            sandbox.db.upsert_citizen_row(&current).unwrap();
            let mut stale = saved;
            stale.province_code = "GD".into();
            stale.city_code = "001".into();
            assert!(sandbox.db.upsert_citizen_row(&stale).is_err());
            let reread = sandbox
                .db
                .find_citizen_by_cid(&record.cid_number)
                .unwrap()
                .unwrap();
            assert_eq!(reread.province_code, "GZ");
            assert_eq!(reread.binding_block_number, Some(2));
            sandbox
                .db
                .with_client(|conn| {
                    let province: String = conn
                        .query_one(
                            "SELECT province_code FROM identity WHERE cid_number=$1",
                            &[&record.cid_number],
                        )
                        .unwrap()
                        .get(0);
                    assert_eq!(province, "GZ");
                    let passports: i64 = conn
                        .query_one(
                            "SELECT COUNT(*) FROM passport WHERE cid_number=$1",
                            &[&record.cid_number],
                        )
                        .unwrap()
                        .get(0);
                    assert_eq!(passports, 1);
                    Ok(())
                })
                .unwrap();
            sandbox
                .db
                .with_client(|conn| {
                    nodeon::authentication::repo::deactivate_active_node_binding_conn(conn).map(|_| ())
                })
                .unwrap();
            assert!(sandbox
                .db
                .with_client(|conn| apply_citizen_edit_conn(
                    conn,
                    &ctx,
                    "edit-binding",
                    &record.cid_number,
                    &input(),
                    None,
                ))
                .unwrap()
                .is_err());
        }

        #[test]
        fn empty_immutable_fields_are_initialized() {
            let locked = resolve_locked_identity(&base_record(), &input()).expect("ok");
            assert_eq!(locked.citizen_sex, "MALE");
            assert_eq!(locked.citizen_birth_date, "1988-05-20");
            assert_eq!(locked.birth_town_code, "013");
        }

        #[test]
        fn immutable_birth_date_cannot_change() {
            let mut existing = base_record();
            existing.citizen_birth_date = "1988-05-20".to_string(); // 已初始化 / Initialized
            let mut edit = input();
            edit.citizen_birth_date = "1990-01-01".to_string(); // 试图改出生日期 / Try to change the date of birth
            let err = resolve_locked_identity(&existing, &edit).unwrap_err();
            assert!(err.contains("出生日期"));
        }

        #[test]
        fn name_is_mutable_not_locked() {
            // 姓名可变:即便现存已有姓名,改名也不应触发锁定拒绝(姓名不进 LockedIdentity)。 / The name can be changed: Even if there is already a name, the name change should not trigger the pinned rejection (the name does not enter LockedIdentity).
            let mut existing = base_record();
            existing.citizen_sex = "MALE".to_string();
            let mut edit = input();
            edit.family_name = "王".to_string(); // 改姓 / Change the surname
            edit.given_name = "五".to_string(); // 改名 / Rename
            edit.citizen_sex = "MALE".to_string(); // 不可变一致 → 保持 / Immatable consistency → Maintain
            let locked = resolve_locked_identity(&existing, &edit).expect("ok");
            assert_eq!(locked.citizen_sex, "MALE"); // 不可变字段仍锁定 / Immunable fields are still pinned
                                                    // 姓名的实际采用在 handler 直接取 input,不受 lock 影响。 / The actual use of the name is directly used in the handler to take input, which is not affected by lock.
        }

        #[test]
        fn immutable_field_kept_when_input_matches_or_empty() {
            let mut existing = base_record();
            existing.citizen_birth_date = "1988-05-20".to_string();
            existing.citizen_sex = "MALE".to_string();
            let mut edit = input();
            edit.citizen_birth_date = String::new(); // 入参空 → 保持 / Enter the air → maintain
            edit.citizen_sex = "MALE".to_string(); // 一致 → 保持 / Consistent → Maintain
            let locked = resolve_locked_identity(&existing, &edit).expect("ok");
            assert_eq!(locked.citizen_birth_date, "1988-05-20");
            assert_eq!(locked.citizen_sex, "MALE");
        }

        #[test]
        fn voting_eligible_requires_birth_date() {
            let existing = base_record(); // 出生日期空 / Date of birth empty
            let mut edit = input();
            edit.citizen_birth_date = String::new();
            // 隔离出生日期校验:清空出生地三段与居住市镇,避免行政区校验先行拦截。 / Quarantine date of birth verification: empty the three sections of the place of birth and the town where you live, so as to avoid the first interception of the administrative verification.
            edit.birth_province_code = String::new();
            edit.birth_city_code = String::new();
            edit.birth_town_code = String::new();
            edit.voting_eligible = true;
            let locked = resolve_locked_identity(&existing, &edit).expect("lock ok");
            let err = validate_locked_identity(&existing, &locked, true, "", "").unwrap_err();
            assert!(err.contains("出生日期"));
        }

        #[test]
        fn illegal_sex_is_rejected() {
            let existing = base_record();
            let mut edit = input();
            edit.citizen_sex = "X".to_string();
            let locked = resolve_locked_identity(&existing, &edit).expect("lock ok");
            let err = validate_locked_identity(&existing, &locked, false, "", "").unwrap_err();
            assert!(err.contains("性别"));
        }
    };

    (citizens_authorization) => {
        // 验证自动岗位选择稳定性、操作权限隔离及客户端岗位输入拒绝。 / Verify the stability of automatic job selection, operation permission isolation and client position input rejection.

        use super::*;

        #[test]
        fn automatic_role_is_stable_and_frozen_role_never_switches() {
            let roles = vec!["ROLE_B".to_string(), "ROLE_A".to_string()];
            assert_eq!(choose_role(&roles[..1], None).unwrap(), "ROLE_B");
            assert_eq!(choose_role(&roles, None).unwrap(), "ROLE_A");
            assert_eq!(
                choose_role(&[roles[1].clone(), roles[0].clone()], None).unwrap(),
                "ROLE_A"
            );
            assert_eq!(choose_role(&roles, Some("ROLE_B")).unwrap(), "ROLE_B");
            assert_eq!(
                choose_role(&[], None).unwrap_err().status(),
                StatusCode::FORBIDDEN
            );
            for frozen in ["", "FOREIGN_ROLE", " ROLE_A "] {
                assert_eq!(
                    choose_role(&roles, Some(frozen)).unwrap_err().status(),
                    StatusCode::FORBIDDEN
                );
            }
            // 固定的ROLE_B被撤销时，即使ROLE_A仍有效也不能切换继续原签名。 / When the fixed ROLE_B is revoked, even if the ROLE_A is still valid, the original signature cannot be switched to continue.
            assert_eq!(
                choose_role(&roles[1..], Some("ROLE_B"))
                    .unwrap_err()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }

        #[test]
        fn city_registry_business_accepts_statutory_roles_inside_its_jurisdiction() {
            let cid = b"NX013-CREGN-937676656-2026";
            use entitybase::roles::{ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
            for role in [ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR] {
                assert!(role_in_scope(cid, role, Some((b"NX", b"013"))));
                assert!(!role_in_scope(cid, role, Some((b"NX", b"014"))));
            }
            assert!(!role_in_scope(cid, b"LOCAL_LR", Some((b"NX", b"013"))));
        }

        #[test]
        fn federal_registry_business_has_nationwide_scope() {
            use entitybase::roles::{ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
            let registry = entitybase::institution::federal_registry_institution();
            let cid = registry.cid_number.as_bytes();
            for role in [ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR] {
                assert!(role_in_scope(cid, role, None));
                assert!(role_in_scope(cid, role, Some((b"GD", b"001"))));
                assert!(role_in_scope(cid, role, Some((b"GZ", b"001"))));
            }
            assert!(!role_in_scope(cid, b"PROVINCE_COMMISSIONER_GD", Some((b"GD", b"001"))));
        }

        #[test]
        fn cold_identity_submit_compares_the_version_in_the_original_scale_payload() {
            use codec::Encode;

            let payload = identity::RealNameIdentityPayload {
                cid_number: identity::CidNumberBound::try_from(b"CN220-CTZN2-198805200-2026".to_vec()).unwrap(),
                account_id: [0x11_u8; 32],
                registrar_cid_number: identity::CidNumberBound::try_from(b"ZS001-FRG07-249474503-2026".to_vec()).unwrap(),
                archive_commitment: [0x22; 32],
                residence_province_code: b"GZ".to_vec().try_into().unwrap(),
                residence_city_code: b"018".to_vec().try_into().unwrap(),
            };
            let scheduled_version = 7_u64;
            let wire = (payload, scheduled_version, 1_800_000_600_u64, vec![0x33_u8; 64]).encode();
            let operation = CitizenOperation::RegisterRealNameIdentity;
            assert!(check_identity_revision(operation, &wire, scheduled_version).is_ok());
            assert_eq!(check_identity_revision(operation, &wire, scheduled_version + 1).unwrap_err().status(),
                StatusCode::CONFLICT);
            assert_eq!(check_identity_revision(operation, &wire[..31], scheduled_version).unwrap_err().status(),
                StatusCode::CONFLICT);
        }

        #[test]
        fn automatic_role_requests_never_accept_an_actor_role() {
            use super::super::{
                chain_identity::{CompleteCitizenOnchainInput, PrepareCitizenOnchainInput},
                occupy::{PrepareCitizenRebindInput, PrepareCitizenRevokeInput},
            };
            macro_rules! check {
                ($kind:ty, $value:expr) => {{
                    let mut value = $value;
                    assert!(serde_json::from_value::<$kind>(value.clone()).is_ok());
                    value["actorRoleCode"] = serde_json::json!("FORGED_ROLE");
                    assert!(serde_json::from_value::<$kind>(value).is_err());
                }};
            }
            check!(
                PrepareCitizenOnchainInput,
                serde_json::json!({"accountId":"wallet","identityLevel":"voting"})
            );
            check!(
                CompleteCitizenOnchainInput,
                serde_json::json!({"accountId":"wallet","identityLevel":"voting","signResponse":"signature"})
            );
            check!(
                PrepareCitizenRebindInput,
                serde_json::json!({"cidNumber":"cid","slot":0,"newAccountId":"wallet"})
            );
            check!(PrepareCitizenRevokeInput, serde_json::json!({}));
        }

        #[test]
        fn city_registry_scope_cannot_cross_city_or_province() {
            let cid = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
            );
            assert!(role_in_scope(
                cid.as_bytes(),
                entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
                Some((b"GZ", b"018"))
            ));
            assert!(!role_in_scope(
                cid.as_bytes(),
                entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
                Some((b"GZ", b"019"))
            ));
            assert!(!role_in_scope(
                cid.as_bytes(),
                entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
                Some((b"GD", b"018"))
            ));
            assert!(role_in_scope(cid.as_bytes(), entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER, None));
        }

        #[tokio::test]
        async fn each_automatic_prepare_keeps_the_real_session_gate() {
            use axum::{body::Body, http::Request};
            use tower::ServiceExt;
            let app = nodeon::testing::router_for(std::sync::Arc::new(crate::module::Module::default()));
            for (path, body) in [
                ("/api/onstate/registry/citizens", serde_json::json!({"cidType":"CTZN"})),
                (
                    "/api/onstate/registry/citizens/rebind/prepare",
                    serde_json::json!({"cidNumber":"fixture"}),
                ),
                (
                    "/api/onstate/registry/citizens/fixture/onchain/revoke/prepare",
                    serde_json::json!({}),
                ),
                (
                    "/api/onstate/registry/citizens/fixture/onchain/prepare",
                    serde_json::json!({"accountId":"wallet","identityLevel":"voting"}),
                ),
            ] {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method("POST")
                            .uri(path)
                            .header("content-type", "application/json")
                            .body(Body::from(body.to_string()))
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
            }
        }

        #[test]
        fn identity_levels_accept_only_strict_upgrades() {
            let registrations = [
                CitizenOperation::RegisterRealNameIdentity,
                CitizenOperation::RegisterVotingIdentity,
                CitizenOperation::UpgradeCandidateIdentity,
            ];
            let cases = [
                (IdentityStage::Anonymous, [true, true, true]),
                (IdentityStage::RealName, [false, true, true]),
                (IdentityStage::Voting, [false, false, true]),
                (IdentityStage::Candidate, [false, false, false]),
            ];
            for (stage, allowed) in cases {
                for (operation, allowed) in registrations.into_iter().zip(allowed) {
                    let result = ensure_identity_transition(operation, stage);
                    if allowed {
                        assert!(result.is_ok());
                    } else {
                        assert_eq!(result.unwrap_err().status(), StatusCode::CONFLICT);
                    }
                }
            }
            assert_eq!(IdentityStage::from_records(false, false, true), IdentityStage::Candidate);
        }

        #[test]
        fn identity_level_lock_does_not_block_wallet_rebind_or_legal_revocation() {
            for operation in [
                CitizenOperation::OccupyCid,
                CitizenOperation::RebindWallet,
                CitizenOperation::RevokeIdentity,
            ] {
                assert!(ensure_identity_transition(operation, IdentityStage::Candidate).is_ok());
            }
        }
    };

    (citizens_model) => {
        // 验证公民档案状态和有效期决定的身份状态。 / Verify the status of the citizen's file and the status of the validity period.

        use super::*;
        use chrono::NaiveDate;

        fn normal_record() -> CitizenRecord {
            let now = DateTime::from_timestamp(1_779_580_800, 0).unwrap();
            CitizenRecord {
                id: 1,
                cid_number: format!(
                    "CN000-CTZN{}-100000000-2026",
                    genesis::cid::number::checksum_char_m1("CN000CTZN1000000002026", true)
                ),
                passport_no: "GD12345678A".to_string(),
                family_name: "测".to_string(),
                given_name: "试公民".to_string(),
                citizen_sex: "FEMALE".to_string(),
                citizen_birth_date: "2000-01-01".to_string(),
                account_id: Some(format!("0x{}", "ab".repeat(32))),

                binding_block_number: Some(7),
                binding_block_hash: Some(format!("0x{}", "11".repeat(32))),
                citizen_status: CitizenStatus::Normal,
                voting_eligible: true,
                passport_valid_from: "2026-05-24".to_string(),
                passport_valid_until: "2036-05-23".to_string(),
                status_updated_at: Some(1_779_580_800),
                province_code: "GD".to_string(),
                city_code: "001".to_string(),
                town_code: "001001".to_string(),
                birth_province_code: "GD".to_string(),
                birth_city_code: "001".to_string(),
                birth_town_code: "001001".to_string(),
                archive_hash: None,
                onchain_tx_hash: None,
                onchain_block_number: None,
                onchain_at: None,
                creator_account_id: format!("0x{}", "cd".repeat(32)),
                created_at: now,
                updater_account_id: None,
                updated_at: now,
            }
        }

        #[test]
        fn citizen_record_computes_identity_status_from_status_and_validity() {
            let record = normal_record();

            assert_eq!(
                record.computed_identity_status_on_date(NaiveDate::from_ymd_opt(2026, 5, 24).unwrap()),
                CitizenStatus::Normal
            );
            assert_eq!(
                record.computed_identity_status_on_date(NaiveDate::from_ymd_opt(2036, 5, 23).unwrap()),
                CitizenStatus::Normal
            );
            assert_eq!(
                record.computed_identity_status_on_date(NaiveDate::from_ymd_opt(2036, 5, 24).unwrap()),
                CitizenStatus::Revoked
            );
            assert_eq!(record.computed_vote_status(), CitizenStatus::Normal);
        }
    };

    (citizens_occupy) => {
        // 验证CID换绑字段、链时间期限及吊销或不一致绑定拒绝。 / Verify the CID binding field, chain time period and cancellation or inconsistent binding rejection.

        use super::*;

        #[test]
        fn submit_rebind_input_uses_exact_current_and_new_account_fields() {
            let current_account_id = format!("0x{}", "11".repeat(32));
            let new_account_id = format!("0x{}", "22".repeat(32));
            let input: SubmitCitizenRebindInput = serde_json::from_value(serde_json::json!({
                "requestId": "request-1",
                "currentAccountId": current_account_id,
                "currentAccountSignature": format!("0x{}", "33".repeat(64)),
                "newAccountId": new_account_id,
                "newAccountSignature": format!("0x{}", "44".repeat(64)),
            }))
            .expect("official account field names must deserialize");
            assert_eq!(
                input.current_account_id.as_deref(),
                Some(current_account_id.as_str())
            );
            assert_eq!(input.new_account_id, new_account_id);

            let alias_result = serde_json::from_value::<SubmitCitizenRebindInput>(serde_json::json!({
                "requestId": "request-1",
                "currentAccountId": current_account_id,
                "currentAccountSignature": format!("0x{}", "33".repeat(64)),
                "newAccountId": format!("0x{}", "22".repeat(32)),
                "newAccountSignature": format!("0x{}", "44".repeat(64)),
                "accountId": format!("0x{}", "22".repeat(32)),
                "rebindSignature": format!("0x{}", "44".repeat(64)),
            }));
            assert!(alias_result.is_err(), "废弃泛化字段不得作为兼容输入");
        }

        fn finalized_snapshot(
            cid_status: FinalizedCidStatus,
            account_id: Option<[u8; 32]>,

            chain_now_seconds: u64,
        ) -> FinalizedCidBinding {
            FinalizedCidBinding {
                genesis_hash: [0xaau8; 32],
                finalized_block_hash: [0xbbu8; 32],
                finalized_block_number: 9,
                chain_now_seconds,
                cid_status,
                registrar_cid_number: (cid_status != FinalizedCidStatus::Missing)
                    .then(|| b"CN001-CREG-0001".to_vec()),
                commitment: (cid_status != FinalizedCidStatus::Missing).then_some([0x55u8; 32]),
                residence_province_code: b"GD".to_vec(),
                residence_city_code: b"001".to_vec(),
                account_id,
                backups: None,
                identity_version: 0,
                supports_real_name: false,
                real_name: None,
                voting: None,
                candidate: None,
            }
        }

        #[test]
        fn authorization_expiry_uses_the_shared_utc_window() {
            assert_eq!(authorization_expires_at(1_000), Some(1_600));
            assert!(authorization_is_live(1_000, 1_600));
            assert!(authorization_is_live(1_599, 1_600));
            assert!(!authorization_is_live(1_600, 1_600));
            // 即使传入未来超过 Runtime 最大窗口的时间也必须 fail-closed。 / Even if the time passed in the future exceeds the maximum window of Runtime, it must fail-closed.
            assert!(!authorization_is_live(1_000, 1_601));
            assert_eq!(authorization_expires_at(u64::MAX), None);
        }

        #[test]
        fn revoked_or_inconsistent_cid_never_becomes_rebind_source() {
            let account_id = [0x11u8; 32];
            assert_eq!(
                finalized_snapshot(
                    FinalizedCidStatus::Revoked,
                    Some(account_id),

                    1_000
                )
                .active_binding(),
                None
            );
            assert_eq!(
                finalized_snapshot(FinalizedCidStatus::Active, None, 1_000)
                    .active_binding(),
                None
            );
            assert!(finalized_snapshot(FinalizedCidStatus::Missing, None, 1_000).is_unoccupied());
        }

        #[test]
        fn finalized_target_rejects_pending_failed_and_accepts_only_exact_target() {
            let current_account_id = [0x11u8; 32];
            let new_account_id = [0x22u8; 32];
            let expectation = FinalizedBindingExpectation {
                slot: 0,
                expected_backups: None,
                genesis_hash: [0xaau8; 32],
                current_binding: Some([Some(current_account_id), None, None]),
                target_account_id: new_account_id,

                occupy_record: None,
                authorization_expires_at: 1_300,
            };
            // nonce 即使已被 txpool 推进，只要 finalized storage 仍是交易前绑定就只能等待。 / Even if nonce has been promoted by txpool, as long as finalized storage is still binding before the transaction, it can only wait.
            assert_eq!(
                finalized_target_state(
                    &finalized_snapshot(
                        FinalizedCidStatus::Active,
                        Some(current_account_id),

                        1_100,
                    ),
                    &expectation,
                ),
                FinalizedTargetState::Pending
            );
            assert_eq!(
                finalized_target_state(
                    &finalized_snapshot(
                        FinalizedCidStatus::Active,
                        Some(new_account_id),

                        1_200,
                    ),
                    &expectation,
                ),
                FinalizedTargetState::Confirmed
            );
            // 失败交易、并发换绑或确认超时都不得冒充成功。 / Failed transactions, concurrent tying or confirmation of timeouts should not be pretended to be successful.
            assert_eq!(
                finalized_target_state(
                    &finalized_snapshot(
                        FinalizedCidStatus::Active,
                        Some(current_account_id),

                        1_300,
                    ),
                    &expectation,
                ),
                FinalizedTargetState::Conflict
            );
            assert_eq!(
                finalized_target_state(
                    &finalized_snapshot(
                        FinalizedCidStatus::Active,
                        Some([0x33u8; 32]),

                        1_200,
                    ),
                    &expectation,
                ),
                FinalizedTargetState::Conflict
            );
        }

        #[test]
        fn finalized_occupy_target_requires_same_registrar_and_account_commitment() {
            let account_id = [0x22u8; 32];
            let registrar = b"CN001-CREG-0001".to_vec();
            let commitment = blake2_256(&account_id);
            let expectation = FinalizedBindingExpectation {
                slot: 0,
                expected_backups: None,
                genesis_hash: [0xaau8; 32],
                current_binding: None,
                target_account_id: account_id,

                occupy_record: Some((registrar.clone(), commitment)),
                authorization_expires_at: 1_300,
            };
            let mut snapshot =
                finalized_snapshot(FinalizedCidStatus::Active, Some(account_id), 1_200);
            snapshot.registrar_cid_number = Some(registrar);
            snapshot.commitment = Some(commitment);
            assert_eq!(
                finalized_target_state(&snapshot, &expectation),
                FinalizedTargetState::Confirmed
            );

            snapshot.registrar_cid_number = Some(b"CN999-FRG-0001".to_vec());
            assert_eq!(
                finalized_target_state(&snapshot, &expectation),
                FinalizedTargetState::Conflict
            );
            snapshot.registrar_cid_number = Some(b"CN001-CREG-0001".to_vec());
            snapshot.commitment = Some([0x99u8; 32]);
            assert_eq!(
                finalized_target_state(&snapshot, &expectation),
                FinalizedTargetState::Conflict
            );
        }

        /// 占号调用字节 golden:锁死链↔onstate 字节契约(pallet 10 / call 6 占即绑新签名)。 / Occupy number call byte golden: lock chain↔onstate byte contract (pallet 10 / call 6 occupy the new signature).
        /// 布局 = [10][6] Compact(len)+actor_cid ‖ Compact(len)+actor_role ‖ Compact(len)+cid / Layout = [10] [6] Compact(len)+actor_cid ‖ Compact(len)+actor_role ‖ Compact(len)+cid
        ///        ‖ account_id(32 裸字节) ‖ expires_at(u64 LE) ‖ Compact(len)+occupy_signature。 / ‖ account_id(32 naked bytes) ‖ expires_at(u64 LE) ‖ Compact(len)+occupy_signature.
        #[test]
        fn encode_occupy_cid_call_byte_golden() {
            let accounts = [[0x11u8; 32], [0x33u8; 32], [0x44u8; 32]];
            let signatures = [vec![0x22u8; 4], vec![0x33u8; 4], vec![0x44u8; 4]];
            let out = encode_occupy_cid_call(
                "A",
                "B",
                "C",
                &accounts,
                0x0102_0304_0506_0708,
                &signatures,
            );
            let expected = format!(
                "0a06044104420443{}{}{}0807060504030201102222222210333333331044444444",
                "11".repeat(32), "33".repeat(32), "44".repeat(32),
            );
            assert_eq!(hex::encode(out), expected);
        }

        /// 换绑调用字节金标覆盖 pallet 10、call 7、账户位置和截止时间。
        #[test]
        fn encode_registrar_rebind_cid_call_byte_golden() {
            let new_account_id = [0x11u8; 32];
            let new_account_signature = [0x22u8; 4];
            let out = encode_registrar_rebind_cid_call(
                "A",
                "B",
                "C",
                2,
                &new_account_id,
                0x0102_0304_0506_0708,
                &new_account_signature,
            );
            // ... | new_account | expires LE | Compact(sig len) | sig
            let expected = concat!(
                "0a07",
                "0441",
                "0442",
                "0443",
                "02",
                "1111111111111111111111111111111111111111111111111111111111111111",
                "0807060504030201",
                "10",
                "22222222",
            );
            assert_eq!(hex::encode(out), expected);
        }

        /// 占号验签往返:真签名通过、篡改 cid 拒、换绑域验签器验占号签名拒(域分离防重放)。 / Occupy number signature verification round trip: real signature pass, tamper cid rejection, change binding domain signature verification device verification account signature rejection (domain separation to prevent replay).
        #[test]
        fn verify_occupy_signature_roundtrip_and_domain_separation() {
            let pair = sr25519::Pair::from_seed(&[7u8; 32]);
            let account = pair.public().0;
            let accounts = [account, [3; 32], [4; 32]];
            let account_hex = format!("0x{}", hex::encode(account));
            let cid = "CN220-CTZN2-198805200-2026";
            let genesis_hash = [0xabu8; 32];
            let expires_at = 1_800_000_000;
            let payload = encode_cid_occupy_authorization(&genesis_hash, cid, &accounts, expires_at);
            let msg = genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_OCCUPY, &payload);
            let sig_hex = format!("0x{}", hex::encode(pair.sign(&msg).0));

            assert!(verify_occupy_signature(
                account_hex.as_str(),
                &payload,
                sig_hex.as_str()
            ));
            // 篡改 CID、创世哈希、过期时间均拒。 / Tampering with CID, Genesis hash, and expiration time are all rejected.
            let changed_cid = encode_cid_occupy_authorization(
                &genesis_hash,
                "CN220-CTZN2-000000000-2026",
                &accounts,
                expires_at,
            );
            assert!(!verify_occupy_signature(
                account_hex.as_str(),
                &changed_cid,
                sig_hex.as_str()
            ));
            let changed_genesis = encode_cid_occupy_authorization(&[0xacu8; 32], cid, &accounts, expires_at);
            assert!(!verify_occupy_signature(
                account_hex.as_str(),
                &changed_genesis,
                sig_hex.as_str()
            ));
            let changed_expiry =
                encode_cid_occupy_authorization(&genesis_hash, cid, &accounts, expires_at + 1);
            assert!(!verify_occupy_signature(
                account_hex.as_str(),
                &changed_expiry,
                sig_hex.as_str()
            ));
            // 占号签名拿去过换绑域验签器 → 拒(0x12 与 0x1F 分离)。 / The signature has been taken to change the binding domain signature verification device → reject (0x12 is separated from 0x1F).
            assert!(!verify_registrar_rebind_signature(
                account_hex.as_str(),
                &payload,
                sig_hex.as_str()
            ));
        }

        /// 换绑验签往返 + 反向域分离。 / Change the signature verification round trip + reverse domain separation.
        #[test]
        fn verify_registrar_rebind_signature_roundtrip_and_domain_separation() {
            let pair = sr25519::Pair::from_seed(&[9u8; 32]);
            let account = pair.public().0;
            let account_hex = format!("0x{}", hex::encode(account));
            let cid = "CN330-NATP3-111111111-2026";
            let genesis_hash = [0xcdu8; 32];
            let current_account = [0x44u8; 32];
            let accounts = [Some([0x77; 32]), Some([0x55; 32]), Some(current_account)];
            let expires_at = 1_800_000_000;
            let payload = encode_cid_rebind_authorization(
                &genesis_hash,
                cid,
                2,
                &current_account,
                &account,
                &accounts,
                expires_at,
            );
            let msg =
                genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_REGISTRAR_REBIND, &payload);
            let sig_hex = format!("0x{}", hex::encode(pair.sign(&msg).0));

            assert!(verify_registrar_rebind_signature(
                account_hex.as_str(),
                &payload,
                sig_hex.as_str()
            ));
            for changed in [
                encode_cid_rebind_authorization(
                    &[0xceu8; 32],
                    cid,
                    2,
                    &current_account,
                    &account,
                    &accounts,
                    expires_at,
                ),
                encode_cid_rebind_authorization(
                    &genesis_hash,
                    cid,
                    2,
                    &[0x45u8; 32],
                    &account,
                    &accounts,
                    expires_at,
                ),
                encode_cid_rebind_authorization(
                    &genesis_hash,
                    cid,
                    2,
                    &current_account,
                    &account,
                    &[accounts[0], Some([0x66; 32]), accounts[2]],
                    expires_at,
                ),
                encode_cid_rebind_authorization(
                    &genesis_hash,
                    cid,
                    2,
                    &current_account,
                    &account,
                    &accounts,
                    expires_at + 1,
                ),
            ] {
                assert!(!verify_registrar_rebind_signature(
                    account_hex.as_str(),
                    &changed,
                    sig_hex.as_str()
                ));
            }
            // 换绑签名拿去过占号域验签器 → 拒。 / Change the binding signature and go to the account domain signature verification device → reject.
            assert!(!verify_occupy_signature(
                account_hex.as_str(),
                &payload,
                sig_hex.as_str()
            ));
        }

        #[test]
        fn verify_current_account_signature_requires_chain_current_account_and_own_domain() {
            let current_pair = sr25519::Pair::from_seed(&[7u8; 32]);
            let new_pair = sr25519::Pair::from_seed(&[8u8; 32]);
            let current_account = current_pair.public().0;
            let new_account = new_pair.public().0;
            let current_account_hex = format!("0x{}", hex::encode(current_account));
            let payload = encode_cid_rebind_authorization(
                &[0xaau8; 32],
                "CN330-NATP3-111111111-2026",
                2,
                &current_account,
                &new_account,
                &[Some([1; 32]), Some([2; 32]), Some(current_account)],
                1_800_000_000,
            );
            let current_message =
                genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_REBIND, &payload);
            let current_account_signature =
                format!("0x{}", hex::encode(current_pair.sign(&current_message).0));

            assert!(verify_current_account_signature(
                current_account_hex.as_str(),
                &payload,
                current_account_signature.as_str()
            ));
            assert!(!verify_current_account_signature(
                format!("0x{}", hex::encode(new_account)).as_str(),
                &payload,
                current_account_signature.as_str()
            ));
            assert!(!verify_registrar_rebind_signature(
                current_account_hex.as_str(),
                &payload,
                current_account_signature.as_str()
            ));
        }

        #[test]
        fn occupy_request_accepts_role_choice_without_accepting_client_jurisdiction() {
            let input: crate::citizens::admin_entry::AdminCreateCitizenInput =
                serde_json::from_value(serde_json::json!({"cidType":"NATP","actorRoleCode":"LR"})).unwrap();
            assert_eq!(input.cid_type, "NATP");
            assert_eq!(input.actor_role_code.as_deref(), Some("LR"));
            assert!(
                serde_json::from_value::<crate::citizens::admin_entry::AdminCreateCitizenInput>(
                    serde_json::json!({"cidType":"CTZN","provinceCode":"FORGED"})
                )
                .is_err()
            );
        }
    };

    (passport) => {
        // 验证护照号城市命名空间、校验位、序号和年龄有效期。 / Verify the city namespace, verification bit, serial number and age validity of the passport number.

        use super::{
            build_passport_no, passport_city_namespace, passport_valid_until, passport_validity_years,
            PASSPORT_CITY_NAMESPACE_COUNT, PASSPORT_LOCAL_CAPACITY,
        };
        use chrono::{TimeZone, Utc};

        #[test]
        fn passport_city_namespace_is_unique_for_city_codes_in_scope() {
            let mut seen = std::collections::BTreeSet::new();
            for city in 1..=392 {
                let code = format!("{city:03}");
                let namespace = passport_city_namespace("GD", &code).expect("namespace");
                assert!(namespace < PASSPORT_CITY_NAMESPACE_COUNT);
                assert!(seen.insert(namespace));
            }
        }

        #[test]
        fn passport_no_uses_province_body_and_check_char() {
            let no = build_passport_no("gd", "001", 1).expect("passport no");
            assert_eq!(no.len(), 11);
            assert!(no.starts_with("GD"));
            assert!(no
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
        }

        #[test]
        fn passport_no_supports_last_local_sequence() {
            let no = build_passport_no("GD", "392", PASSPORT_LOCAL_CAPACITY as i64).expect("passport no");
            assert_eq!(no.len(), 11);
        }

        #[test]
        fn passport_validity_switches_at_sixteen() {
            let created = Utc.with_ymd_and_hms(2026, 6, 30, 12, 0, 0).unwrap();
            assert_eq!(
                passport_validity_years(
                    created,
                    chrono::NaiveDate::from_ymd_opt(2010, 6, 30).unwrap()
                ),
                10
            );
            assert_eq!(
                passport_validity_years(
                    created,
                    chrono::NaiveDate::from_ymd_opt(2010, 7, 1).unwrap()
                ),
                5
            );
            assert_eq!(passport_valid_until(created, 10), "2036-06-29");
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 隔离数据库后执行"]
        fn passport_counter_returns_last_value_and_rolls_back_without_skipping() {
            use super::allocate_sequence;
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            sandbox
                .db
                .with_client(|conn| {
                    assert_eq!(allocate_sequence(conn, "passport_no:GZ018")?, 1);
                    assert_eq!(allocate_sequence(conn, "passport_no:GZ018")?, 2);
                    assert_eq!(allocate_sequence(conn, "passport_no:GD001")?, 1);
                    let stored: i64 = conn
                        .query_one(
                            "SELECT last_value FROM sequence WHERE seq_key='passport_no:GZ018'",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(stored, 2);
                    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
                    assert_eq!(allocate_sequence(&mut tx, "passport_no:GZ018")?, 3);
                    tx.rollback().map_err(|e| e.to_string())?;
                    assert_eq!(allocate_sequence(conn, "passport_no:GZ018")?, 3);
                    Ok(())
                })
                .unwrap();
            // 同一地域并发领取唯一，且库中值等于最后返回值。 / The same region receives the only one at the same time, and the middle value of the library is equal to the last return value.
            let handles = (0..4)
                .map(|_| {
                    let db = sandbox.db.clone();
                    std::thread::spawn(move || {
                        (0..8)
                            .map(|_| {
                                db.with_client(|conn| allocate_sequence(conn, "passport_no:GD002"))
                                    .unwrap()
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect::<Vec<_>>();
            let values = handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap())
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(values.len(), 32);
            assert_eq!(values.first(), Some(&1));
            assert_eq!(values.last(), Some(&32));
        }
    };
}


#[cfg(test)]
macro_rules! registry_vote_tests {
    (vote) => {
        use super::*;

        #[test]
        fn vote_eligibility_preserves_u128_proposal_ids_as_decimal_strings() {
            for proposal_id in [0, 9_007_199_254_740_993, u64::MAX as u128 + 1, u128::MAX] {
                let output = AppVoteEligibilityOutput {
                    account_id: format!("0x{}", "07".repeat(32)),
                    proposal_id,
                    cid_number: "CN001-CTZN-TEST-2026".into(),
                    citizen_status: CitizenStatus::Normal,
                    identity_status: CitizenStatus::Normal,
                    vote_status: CitizenStatus::Normal,
                    eligible: true,
                    province_code: "001".into(),
                    city_code: "001".into(),
                    town_code: "001".into(),
                };
                let json = serde_json::to_value(output).unwrap();
                assert_eq!(json["proposalId"], proposal_id.to_string());
                let input: AppVoteEligibilityInput = serde_json::from_value(serde_json::json!({
                    "accountId": json["accountId"],
                    "proposalId": json["proposalId"],
                }))
                .unwrap();
                assert_eq!(input.proposal_id, proposal_id);
            }
        }
    };
}
