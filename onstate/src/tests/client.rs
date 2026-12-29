// Moved client regression tests, mounted beside their original implementation scopes.

macro_rules! client_tests {
    (client_public_institution) => {
        // 验证公权机构目录数据库字段及公开DTO的敏感字段隔离。 / Verify the database fields of the public authority directory and the isolation of sensitive fields of public DTO.

        use super::*;

        fn sample_row() -> PublicInstitutionRow {
            PublicInstitutionRow {
                cid_number: format!(
                    "AH001-PGV0{}-123456789-2026",
                    genesis::cid::number::checksum_char_mod36("AH001PGV01234567892026")
                ),
                full_name: Some("安徽省人民政府".to_string()),
                short_name: Some("皖府".to_string()),
                full_name_zh: Some("安徽省人民政府".to_string()),
                short_name_zh: Some("皖府".to_string()),
                full_name_en: Some("Test Institution".to_string()),
                short_name_en: Some("Test Institution".to_string()),
                category: InstitutionCategory::GovInstitution,
                p1: "0".to_string(),
                province_code: "AH".to_string(),
                city_code: "001".to_string(),
                town_code: String::new(),
                institution_code: "PGV".to_string(),
                has_legal_personality: Some(true),
                legal_representative: Some(crate::institutions::LegalRepresentative {
                    family_name: "张".to_string(),
                    given_name: "三".to_string(),
                    cid_number: format!(
                        "CN000-CTZN{}-100000000-2026",
                        genesis::cid::number::checksum_char_m1("CN000CTZN1000000002026", true)
                    ),
                    account_id: Some(format!("0x{}", "11".repeat(32))),
                }),
                parent_cid_number: None,
                account_count: 2,
                custom_account_names: vec!["业务专户A".to_string()],
                created_at: chrono::DateTime::from_timestamp(1_779_580_800, 0).unwrap(),
            }
        }

        #[test]
        #[ignore = "由控制台交付本机 onstate_test 隔离数据库后执行"]
        fn public_catalog_reads_real_columns_and_keeps_published_contract() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let row = sample_row();
            let representative = row.legal_representative.as_ref().unwrap();
            let other = format!(
                "AH001-PGV0{}-123456790-2026",
                genesis::cid::number::checksum_char_mod36("AH001PGV01234567902026")
            );
            sandbox.db.with_client(|conn| {
                    for cid in [&row.cid_number, &other] {
                        conn.execute("INSERT INTO subject(cid_number,record_kind,province_code,city_code,subject_kind,profit_kind,institution_code,full_name,short_name,family_name,given_name,representative_cid,representative_account,created_at,full_name_zh,short_name_zh,full_name_en,short_name_en,updated_at) VALUES($1,'PUBLIC','AH','001','GOV_INSTITUTION','0','PGV',$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,now())",
                            &[cid,&row.full_name,&row.short_name,&representative.family_name,&representative.given_name,&representative.cid_number,&representative.account_id,&row.created_at,&row.full_name_zh,&row.short_name_zh,&row.full_name_en,&row.short_name_en]).map_err(|e| e.to_string())?;
                        conn.execute("INSERT INTO government(cid_number,province_code,city_code,institution_code) VALUES($1,'AH','001','PGV')", &[cid]).map_err(|e| e.to_string())?;
                    }
                    conn.execute("INSERT INTO account(cid_number,province_code,city_code,account_name,created_at) VALUES($1,'AH','001','测试专户',now())", &[&row.cid_number]).map_err(|e| e.to_string())?;
                    for reserved in genesis::accounts::RESERVED_ACCOUNT_NAMES {
                        let name = std::str::from_utf8(reserved).unwrap();
                        conn.execute("INSERT INTO account(cid_number,province_code,city_code,account_name,created_at) VALUES($1,'AH','001',$2,now())",
                            &[&row.cid_number, &name]).map_err(|e| e.to_string())?;
                    }
                    conn.execute("INSERT INTO projection(projection_key,genesis_hash,block_hash,block_number,item_count,account_count,state_code) VALUES('public-gov','synthetic-genesis','synthetic-block',1,2,1,'OK')", &[]).map_err(|e| e.to_string())?;
                    Ok(())
                }).unwrap();
            let mut state = nodeon::application_state(sandbox.db.store().clone()).unwrap();
            state.db = sandbox.db.clone();
            let (items, more, next) =
                query_public_institutions(&state, "AH", Some("001"), None, None, 1).unwrap();
            assert_eq!(items.len(), 1);
            assert!(more);
            assert_eq!(next.as_deref(), Some(items[0].cid_number.as_str()));
            let json = serde_json::to_value(&items[0]).unwrap();
            for (key, expected) in [
                ("full_name", row.full_name.as_ref()), ("short_name", row.short_name.as_ref()),
                ("full_name_zh", row.full_name_zh.as_ref()), ("short_name_zh", row.short_name_zh.as_ref()),
                ("full_name_en", row.full_name_en.as_ref()), ("short_name_en", row.short_name_en.as_ref()),
            ] { assert_eq!(json[key].as_str(), expected.map(String::as_str), "{key}"); }
            assert_eq!(json["legal_representative"]["family_name"], "张");
            assert!(json.get("cidNumber").is_none());
            assert!(json.get("creator_account_id").is_none());
            let (last, more, next) =
                query_public_institutions(&state, "AH", Some("001"), next, None, 1).unwrap();
            assert_eq!(last.len(), 1);
            assert!(!more);
            assert!(next.is_none());
            let version = current_chain_projection_version(&state.db).unwrap();
            assert!(
                query_public_institutions(&state, "AH", None, None, Some(version), 1)
                    .unwrap()
                    .0
                    .is_empty()
            );
            let names = custom_account_names_for(&state, "AH", &[row.cid_number.clone()]).unwrap();
            assert_eq!(names[&row.cid_number], vec!["测试专户"]);
            assert_eq!(
                scope_version_and_count(&state, "AH", Some("001"))
                    .unwrap()
                    .1,
                2
            );
            assert!(serde_json::from_value::<PublicInstitutionListQuery>(
                serde_json::json!({"province_name":"安徽省","page_size":1})
            )
            .is_ok());
            assert!(serde_json::from_value::<PublicInstitutionListQuery>(
                serde_json::json!({"provinceName":"安徽省"})
            )
            .is_err());
        }

        #[test]
        fn public_dto_excludes_sensitive_admin_fields() {
            let json = serde_json::to_string(&sample_row()).expect("serialize public row");
            for forbidden in ["creator_account_id", "private_type", "partnership_kind"] {
                assert!(
                    !json.contains(forbidden),
                    "公开 DTO 泄露敏感字段: {forbidden}"
                );
            }
            assert!(json.contains("custom_account_names"));
            assert!(json.contains("业务专户A"));
            assert!(json.contains("安徽省人民政府"));
            // 法定代表人姓名属已确认可公开的目录字段,必须随公开行下发。 / The name of the legal representative is a directory field that has been confirmed to be public and must be issued with the public line.
            assert!(json.contains("legal_representative"));
            assert!(json.contains("family_name"));
            assert!(json.contains("given_name"));
            assert!(json.contains("张"));
            assert!(json.contains("三"));
        }

        #[test]
        fn public_dto_keeps_directory_fields() {
            let row = sample_row();
            assert!(crate::cid::validate_cid_number_format(&row.cid_number).is_ok());
            assert!(crate::cid::validate_cid_number_format(
                &row.legal_representative.as_ref().unwrap().cid_number
            )
            .is_ok());
            assert_eq!(row.account_count, 2);
            assert_eq!(row.institution_code, "PGV");
        }

        #[test]
        fn citizen_public_filter_keeps_all_public_institutions() {
            assert!(onpsql::db::sql::client::public_institution_count().contains("s.subject_kind = 'GOV_INSTITUTION'"));
            assert!(onpsql::db::sql::client::public_institution_count().contains("s.institution_code IN ('SFGT', 'SFGP', 'UNIN')"));
            assert!(onpsql::db::sql::client::public_institution_count().contains("par.subject_kind = 'GOV_INSTITUTION'"));
            assert!(!onpsql::db::sql::client::public_institution_count().contains("CITY_POLICE"));
            // 公民端公权视图不排除教育机构(教育也在此展示)。 / The view of citizens' public power does not exclude educational institutions (education is also displayed here).
            assert!(!onpsql::db::sql::client::public_institution_count().contains("institution_code NOT IN ('NED'"));
        }

        #[test]
        fn legal_representative_remains_visible_without_current_binding() {
            let mut row = sample_row();
            row.legal_representative.as_mut().unwrap().account_id = None;
            let value = serde_json::to_value(row.legal_representative.as_ref().unwrap()).unwrap();
            assert_eq!(value["family_name"], "张");
            assert!(value["account_id"].is_null());
            assert!(!value["cid_number"].as_str().unwrap().is_empty());
        }
    };
}

// 公开索引回归，挂载到相应的链读取与数据库实现分区。
macro_rules! indexer_tests {
    (indexer_db) => {
        use onpsql::institution::wallet_index::WALLET_INDEX_KEY;
        // 验证区块记录、索引进度和链锚点一起提交或回滚。 / Verify that block records, indexing progress, and the chain anchor are committed or rolled back together.

        use super::*;
        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn block_rows_progress_and_chain_anchor_commit_or_roll_back_together() {
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let record = |block, index| TxRecordInsert {
                block_number: block,
                extrinsic_index: Some(0),
                event_index: index,
                tx_type: "transfer",
                sender_account_id: None,
                recipient_account_id: None,
                amount_fen: 1,
                fee_fen: None,
                block_timestamp: None,
            };
            sandbox
                .db
                .with_client(|conn| {
                    ensure_indexer_chain(conn, "genesis-a")?;
                    insert_block_records(
                        conn,
                        1,
                        "genesis-a",
                        "block-1",
                        "genesis-a",
                        &[record(1, 0)],
                    )?;
                    insert_block_records(
                        conn,
                        1,
                        "genesis-a",
                        "block-1",
                        "genesis-a",
                        &[record(1, 0)],
                    )?;
                    assert!(insert_block_records(
                        conn,
                        2,
                        "genesis-a",
                        "block-2",
                        "block-1",
                        &[record(2, 0), record(2, 0)]
                    )
                    .is_err());
                    assert!(insert_block_records(conn, 3, "genesis-a", "block-3", "block-1", &[]).is_err());
                    assert!(insert_block_records(conn, 2, "genesis-b", "block-2", "block-1", &[]).is_err());
                    assert!(
                        insert_block_records(conn, 2, "genesis-a", "block-2", "wrong-parent", &[]).is_err()
                    );
                    assert_eq!(read_last_indexed_block(conn)?, 1);
                    assert_eq!(
                        conn.query_one("SELECT COUNT(*) FROM \"transaction\"", &[])
                            .unwrap()
                            .get::<_, i64>(0),
                        1
                    );
                    let anchor = conn
                        .query_one(
                            "SELECT block_hash,block_number FROM projection WHERE projection_key=$1",
                            &[&WALLET_INDEX_KEY],
                        )
                        .unwrap();
                    assert_eq!(anchor.get::<_, String>(0), "block-1");
                    assert_eq!(anchor.get::<_, Option<i64>>(1), Some(1));
                    assert!(ensure_indexer_chain(conn, "genesis-b").is_err());
                    conn.execute(
                        "DELETE FROM projection WHERE projection_key=$1",
                        &[&WALLET_INDEX_KEY],
                    )
                    .unwrap();
                    assert!(ensure_indexer_chain(conn, "genesis-a").is_err());
                    assert!(query_tx_records(
                        conn,
                        "genesis-a",
                        &format!("0x{}", "11".repeat(32)),
                        None,
                        None,
                        10
                    )
                    .is_err());
                    Ok(())
                })
                .unwrap();
        }
    };

    (indexer_event_parser) => {
        // 按当前Runtime真实事件字段类型构造索引回归，保留原业务断言。 / Construct index regression testing according to the current Runtime real event field type, and retain the original business assertions.
        use super::*;
        use codec::{Decode, Encode};

        /// 索引器必须解码当前 Runtime 的真实元数据与 EventRecord，禁止仅伪造字段名测试。 / The indexer must decode the real metadata and EventRecord of the current Runtime, and it is forbidden to forge only the field name test.
        fn runtime_event(
            pallet: &str,
            variant: &str,
            fields: impl Encode,
        ) -> subxt::events::Events<PolkadotConfig> {
            let bytes = runtime::Runtime::metadata().encode();
            let metadata = subxt::Metadata::decode(&mut bytes.as_slice()).unwrap();
            let module = metadata.pallet_by_name(pallet).unwrap();
            let event = module
                .event_variants()
                .unwrap()
                .iter()
                .find(|event| event.name == variant)
                .unwrap();
            let mut encoded = vec![module.index(), event.index];
            encoded.extend(fields.encode());
            let event = runtime::RuntimeEvent::decode(&mut encoded.as_slice()).unwrap();
            let record = (
                Phase::ApplyExtrinsic(3),
                event,
                Vec::<subxt::utils::H256>::new(),
            );
            subxt::events::Events::decode_from(vec![record].encode(), metadata)
        }

        #[test]
        fn personal_transfer_projects_the_funding_account_and_execution_fee() {
            let funding = [0x22u8; 32];
            let beneficiary = [0x11u8; 32];
            let events = runtime_event(
                "Personal", "TransferExecuted",
                (1u128 << 127, funding, beneficiary, 123u128, 2u128),
            );
            let rows = parse_block_events(&events, 7, None).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].tx_type, "proposal_transfer");
            assert_eq!(rows[0].sender_account_id, Some(account_id_text(&funding)));
            assert_eq!(rows[0].recipient_account_id, Some(account_id_text(&beneficiary)));
            assert_eq!(rows[0].amount_fen, 123);
            assert_eq!(rows[0].fee_fen, Some(2));
        }

        #[test]
        fn runtime_issuance_and_personal_events_project_real_fields() {
            let account = [0x11u8; 32];
            let other = [0x22u8; 32];
            for (events, kind, recipient) in [
                (
                    runtime_event(
                        "FullnodeIssue",
                        "FullnodeIssuanceIssued",
                        (7u32, other, account, 123u128),
                    ),
                    "block_reward",
                    account,
                ),
                (
                    runtime_event(
                        "PrbBankIssue",
                        "ProvincialBankInterestMinted",
                        (2026u32, account, 123u128),
                    ),
                    "bank_interest",
                    account,
                ),
                (
                    runtime_event(
                        "CitizenIssue",
                        "CertificationRewardIssued",
                        (
                            account,
                            format!(
                                "CN000-CTZN{}-100000000-2026",
                                genesis::cid::number::checksum_char_m1("CN000CTZN1000000002026", true)
                            )
                            .into_bytes(),
                            123u128,
                        ),
                    ),
                    "lightnode_reward",
                    account,
                ),
                (
                    runtime_event(
                        "Multisig",
                        "TransferExecuted",
                        (1u128, other, other, account, 123u128, 2u128),
                    ),
                    "proposal_transfer",
                    account,
                ),
                (
                    runtime_event(
                        "Personal",
                        "PersonalCreated",
                        (1u128, account, other, 3u32, 2u32, 123u128, 2u128),
                    ),
                    "institution_multisig_create",
                    account,
                ),
                (
                    runtime_event(
                        "Personal",
                        "PersonalClosed",
                        (1u128, other, account, 3u32, 2u32, 123u128, 2u128),
                    ),
                    "institution_multisig_close",
                    account,
                ),
            ] {
                let records = parse_block_events(&events, 7, Some(1_700_000_000_000)).unwrap();
                assert_eq!(records.len(), 1);
                let record = &records[0];
                assert_eq!(record.tx_type, kind);
                assert_eq!(
                    record.recipient_account_id.as_deref(),
                    Some(account_id_text(&recipient).as_str())
                );
                assert_eq!(record.amount_fen, 123);
                assert_eq!(record.extrinsic_index, Some(3));
                assert_eq!(record.event_index, 0);
            }
        }

        #[test]
        fn empty_event_vectors_and_invalid_count_prefixes_follow_scale_decode() {
            let metadata =
                subxt::Metadata::decode(&mut runtime::Runtime::metadata().encode().as_slice()).unwrap();
            for bytes in [Vec::new(), vec![0u8]] {
                let events = subxt::events::Events::decode_from(bytes, metadata.clone());
                assert!(parse_block_events(&events, 7, None).unwrap().is_empty());
                assert_eq!(
                    collect_entity_projection_cids(&events).unwrap(),
                    EntityEvents::default()
                );
            }
            for bytes in [vec![1u8], vec![2u8], vec![3u8], vec![0xffu8, 0xffu8]] {
                let events = subxt::events::Events::decode_from(bytes, metadata.clone());
                assert!(
                    matches!(parse_block_events(&events, 7, None), Err(error) if error.starts_with("decode event count failed:"))
                );
                assert!(
                    matches!(collect_entity_projection_cids(&events), Err(error) if error.starts_with("decode event count failed:"))
                );
            }
        }

        #[test]
        fn overflow_corrupt_and_truncated_events_stop_the_batch() {
            let events = runtime_event(
                "PrbBankIssue",
                "ProvincialBankInterestMinted",
                (2026u32, [0x11u8; 32], i64::MAX as u128 + 1),
            );
            assert!(parse_block_events(&events, 7, None).is_err());
            let metadata =
                subxt::Metadata::decode(&mut runtime::Runtime::metadata().encode().as_slice()).unwrap();
            for bytes in [vec![4u8], vec![4u8, 0u8, 0u8], vec![0xffu8], vec![0u8, 1u8]] {
                let corrupt = subxt::events::Events::decode_from(bytes, metadata.clone());
                assert!(parse_block_events(&corrupt, 7, None).is_err());
                assert!(collect_entity_projection_cids(&corrupt).is_err());
            }
            let unknown = runtime_event(
                "PrbBankIssue",
                "ProvincialBankYearSettled",
                (2026u32, 43u32, 123u128),
            );
            assert!(parse_block_events(&unknown, 7, None).unwrap().is_empty());
            assert!(parse_block_events(&unknown, 7, Some(u64::MAX)).is_err());
        }

        #[test]
        fn deregistration_events_classify_cids_and_reject_invalid_targets() {
            let citizen = format!("CN000-CTZN{}-100000000-2026",
                genesis::cid::number::checksum_char_m1("CN000CTZN1000000002026", true));
            let public = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
            let private = "GZ018-SFGYR-201206100-2026".to_string();
            for (pallet, variant, expected, cid) in [
                ("Identity", "CidDeregistered", EntityKind::Citizen, citizen),
                ("PublicEntity", "InstitutionDeregistered", EntityKind::Public, public),
                ("PrivateEntity", "InstitutionDeregistered", EntityKind::Private, private),
            ] {
                let event = runtime_event(pallet, variant, (cid.as_bytes().to_vec(),));
                let bytes = runtime::Runtime::metadata().encode();
                let metadata = subxt::Metadata::decode(&mut bytes.as_slice()).unwrap();
                let mut raw = codec::Compact(2u32).encode();
                let mut record = event.bytes();
                assert_eq!(codec::Compact::<u32>::decode(&mut record).unwrap().0, 1);
                raw.extend_from_slice(record);
                raw.extend_from_slice(record);
                let repeated = subxt::events::Events::decode_from(raw, metadata);
                let result = collect_entity_projection_cids(&repeated).unwrap();
                assert_eq!(result.deregistered, vec![(expected, cid)]);
                let invalid = runtime_event(pallet, variant, (b"invalid".to_vec(),));
                assert!(collect_entity_projection_cids(&invalid).is_err());
            }
        }

        #[test]
        fn private_entity_events_refresh_the_real_institution_after_runtime_rename() {
            let cid = b"GZ018-SFGYR-201206100-2026".to_vec();
            let events = runtime_event(
                "PrivateEntity",
                "InstitutionCreated",
                (cid.clone(), [0x11u8; 32], 2u32, 0u128, 0u128),
            );
            let changes = collect_entity_projection_cids(&events).unwrap();
            assert!(changes.citizens.is_empty());
            assert_eq!(changes.institutions, vec![String::from_utf8(cid).unwrap()]);
        }
    };
}


#[cfg(test)]
macro_rules! host_http_tests {
    (routes) => {
        use super::*;
        use axum::extract::State;
        use tower::ServiceExt;
        use onpsql::db::SqlConnection;

        #[tokio::test]
        #[ignore = "使用塔塔交付的独立 PostgreSQL 实例"]
        async fn federal_index_is_pinned_even_inside_a_city_session() {
            use onpsql::institution::Application;
            use axum::{body::{Body, to_bytes}, http::Request};
            let url = std::env::var("ONPSQL_TEST_ROUTED_DATABASE_URL").unwrap();
            assert_eq!(url.parse::<postgres::Config>().unwrap().get_dbname(), Some("onpsql_test_recipient"));
            let store = onpsql::Store::open(&url).unwrap();
            let state = nodeon::application_state(store.clone()).unwrap();
            let city = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
            let federal = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
            let expected = format!("{federal}_registry");
            let name = |db: &crate::Db| db.with_client(|conn| conn.read_one("SELECT current_database()", &[])
                .map(|row| row.get::<_, String>(0)).map_err(|e| e.to_string())).unwrap();
            let direct = catalog::public_index(&state.db).unwrap();
            let path = "/api/onstate/host/test-index";
            let probe = nodeon::modules::model::ModuleRoute::new("app", path, &["GET"],
                get(move |State(state): State<AppState>| async move { name(&state.db) }));
            let router = assemble_routes(state.clone(), public_index_routes(&state, vec![probe]));
            store.scope(&city, Application::Registry, async {
                assert_eq!(name(&state.db), format!("{city}_registry"));
                assert_eq!(name(&direct), expected);
                let reply = router.oneshot(Request::builder().uri(path)
                    .header("x-institution-cid", &city).body(Body::empty()).unwrap()).await.unwrap();
                assert_eq!(reply.status(), axum::http::StatusCode::OK);
                assert_eq!(to_bytes(reply.into_body(), 100).await.unwrap().as_ref(), expected.as_bytes());
                assert_eq!(name(&state.db), format!("{city}_registry"));
            }).await.unwrap();
            assert!(store.subjects(Application::Public).unwrap().is_empty());
        }

    };

    (registry_quorum) => {
        use super::*;
        use entitybase::configuration::ConfigurationSigner;
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
        use std::collections::BTreeSet;

        fn signer(role: &[u8], person: u8) -> ConfigurationSigner {
            ConfigurationSigner {
                role: role.to_vec(),
                person: vec![person],
            }
        }

        #[test]
        fn registry_quorums_keep_roles_and_distinct_people() {
            for policy in [FEDERAL, CITY] {
                let commissioner = policy.actor_role;
                assert!((policy.quorum)(&BTreeSet::from([
                    signer(commissioner, 1),
                    signer(ROLE_CODE_SYSTEM_ADMINISTRATOR, 2),
                ])));
                assert!(!(policy.quorum)(&BTreeSet::from([
                    signer(commissioner, 1),
                    signer(ROLE_CODE_SYSTEM_ADMINISTRATOR, 1),
                ])));
                assert!(!(policy.quorum)(&BTreeSet::from([
                    signer(ROLE_CODE_LEGAL_REPRESENTATIVE, 1),
                    signer(ROLE_CODE_SYSTEM_ADMINISTRATOR, 2),
                ])));
                assert!((policy.quorum)(&BTreeSet::from([
                    signer(commissioner, 1),
                    signer(commissioner, 2),
                    signer(commissioner, 3),
                ])));
            }
        }
    };

    (local_roles) => {
        use super::*;
        use nodeon::local_roles::memberships;

        #[test]
        fn local_codes_and_permissions_cannot_represent_chain_authority() {
            let cid = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
            let role = LocalRole {
                code: format!("LOCAL_{}", "0".repeat(32)),
                name: "本地资料查看".into(),
                permissions: vec![VIEW_PROFILE.into()],
                people: vec![nodeon::testing::person_cid()],
            };
            assert!(validate_change(
                &Change::Save {
                    role: role.clone(),
                    create: true
                },
                cid
            ));
            for (code, name, permission) in [
                ("LR", role.name.as_str(), VIEW_ROLES),
                (&role.code, "系统管理员", VIEW_ROLES),
                (&role.code, &role.name, "RegisterInstitution"),
            ] {
                assert!(!validate_change(
                    &Change::Save {
                        role: LocalRole {
                            code: code.into(),
                            name: name.into(),
                            permissions: vec![permission.into()],
                            people: role.people.clone(),
                        },
                        create: true
                    },
                    cid
                ));
            }
        }

        #[test]
        #[ignore = "使用独立 onpsql_test PostgreSQL"]
        fn local_roles_require_current_node_binding_and_cannot_replay_a_saved_revision() {
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let cid = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
            let person = nodeon::testing::person_cid();
            let role = LocalRole {
                code: format!("LOCAL_{}", "0".repeat(32)),
                name: "本节点读档".into(),
                permissions: vec![VIEW_ROLES.into()],
                people: vec![person.clone()],
            };
            let mut binding = nodeon::authentication::login::NodeInstitutionBinding {
                binding_id: "old-binding".into(),
                candidate_id: cid.into(),
                institution_code: "FRG".into(),
                institution_cid_number: cid.into(),
                bound_account_id: format!("0x{}", "11".repeat(32)),
                bound_at: Utc::now(),
                status: "ACTIVE".into(),
            };
            sandbox
                .db
                .with_client(|conn| repo::upsert_active_node_binding_conn(conn, &binding))
                .unwrap();
            let draft = Draft {
                change: Change::Save {
                    role: role.clone(),
                    create: true,
                },
                binding_id: binding.binding_id.clone(),
                revision: 0,
                roster_hash: "fixture".into(),
                expires_at: 0,
            };
            assert!(write_change(&sandbox.db, cid, draft.clone()).unwrap());
            assert!(!write_change(&sandbox.db, cid, draft.clone()).unwrap());
            assert_eq!(
                memberships(&sandbox.db, cid, &person).unwrap()[0].code,
                role.code
            );
            assert!(memberships(&sandbox.db, "other", &person)
                .unwrap()
                .is_empty());
            assert!(write_change(
                &sandbox.db,
                cid,
                Draft {
                    change: Change::Delete { code: role.code },
                    revision: 1,
                    ..draft.clone()
                }
            )
            .unwrap());
            assert!(memberships(&sandbox.db, cid, &person).unwrap().is_empty());
            binding.binding_id = "replacement".into();
            sandbox
                .db
                .with_client(|conn| repo::upsert_active_node_binding_conn(conn, &binding))
                .unwrap();
            assert!(!write_change(
                &sandbox.db,
                cid,
                Draft {
                    revision: 2,
                    ..draft
                }
            )
            .unwrap());
        }
    };

    (updates) => {
        use super::*;

        #[test]
        fn independent_update_can_change_software_version_without_expanding_permissions() {
            let base = nodeon::modules::test_support::fixture_description();
            let mut candidate = base.clone();
            candidate.version = "1.0.1".into();
            assert!(validate_update(&base, &candidate).is_ok());
            candidate.actions.push("unexpected_action".into());
            assert!(validate_update(&base, &candidate).is_err());
            assert!(!valid_package_version("../current"));
            assert!(!valid_package_version("1.0.1-not-a-release"));
            assert!(valid_package_version("1.0.1-1234567890abcdef1234567890abcdef"));
        }

        #[test]
        fn installed_selection_and_rollback_use_the_bundled_version_floor() {
            let root = std::env::temp_dir().canonicalize().unwrap()
                .join(format!("onstate-selection-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&root).unwrap();
            let mut description = nodeon::modules::test_support::fixture_description();
            description.version = "1.10.0".into();
            let base = PreparedModule {
                start: tokio::sync::Mutex::new(()), description,
                executable: root.join("bundled"),
                frontend: Frontend { directory: root.clone(), script_hash: String::new(), stylesheet_hash: String::new() },
                bundled_version: Some("1.10.0".into()),
            };
            for selection in [
                "1.9.9-1234567890abcdef1234567890abcdef",
                "1.10.0-abcdef1234567890abcdef1234567890",
            ] {
                std::fs::write(root.join("current"), selection).unwrap();
                assert!(configured_package(&base, &root).unwrap().is_none());
                assert_eq!(std::fs::read_to_string(root.join("current")).unwrap(), selection);
                assert!(base.require_newer(selection.split_once('-').unwrap().0).is_err());
            }
            assert!(base.require_newer("1.10.1").is_ok());
            std::fs::write(root.join("current"), "1.10.1-1234567890abcdef1234567890abcdef").unwrap();
            assert!(configured_package(&base, &root).is_err(), "strictly newer packages still must pass package verification");
            std::fs::remove_dir_all(root).unwrap();
        }

        #[tokio::test]
        async fn same_version_install_is_rejected_before_resolving_the_package_directory() {
            let catalog = Arc::new(ModuleCatalog::new(None));
            let modules = InstalledModules::new(catalog.clone());
            let description = nodeon::modules::test_support::fixture_description();
            let id = description.id.clone();
            let version = description.version.clone();
            let base = PreparedModule {
                start: tokio::sync::Mutex::new(()),
                description,
                executable: PathBuf::new(),
                frontend: Frontend { directory: PathBuf::new(), script_hash: String::new(), stylesheet_hash: String::new() },
                bundled_version: Some(version.clone()),
            };
            assert!(modules.installed.set(BTreeMap::from([(id.clone(), base)])).is_ok());
            let selection = format!("{version}-ffffffffffffffffffffffffffffffff");
            let error = modules.replace(&id, &selection, "").await.unwrap_err();
            assert!(error.contains("必须高于整包内置版本"));
            assert!(catalog.remote(&id).is_none());
        }
    };

    (modules) => {
        use super::*;
        use nodeon::modules::model;
        #[cfg(unix)]
        fn write_module_fixture(package: &Path, version: &str, script: &str, stylesheet: &str) {
            use std::os::unix::fs::PermissionsExt;

            std::fs::create_dir_all(package.join("frontend")).unwrap();
            let mut description = nodeon::modules::test_support::fixture_description();
            description.version = version.into();
            description.capabilities.clear();
            description.workspaces.clear();
            let executable = package.join("onstate-fixture");
            std::fs::write(
                &executable,
                format!(
                    "#!/bin/sh\ncat <<'ONSTATE_TEST'\n{}\nONSTATE_TEST\n",
                    serde_json::to_string(&description).unwrap()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
            let header = format!(
                "/*onstate:{}*/\n",
                serde_json::json!({"id":"fixture","version":version,"interface_version":model::MODULE_INTERFACE_VERSION})
            );
            for (name, content) in [("module.js", script), ("module.css", stylesheet)] {
                std::fs::write(package.join("frontend").join(name), format!("{header}{content}")).unwrap();
            }
        }

        /// 首次随包初始化必须完整校验并原子提交；已有活动目录不能被新版本覆盖。 / The first package initialization must be fully checked and submitted atomically; the existing active directory cannot be overwritten by the new version.
        #[cfg(unix)]
        #[test]
        fn bundled_modules_initialize_once_and_failed_copy_leaves_no_active_root() {
            let root = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("onstate-bundle-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&root).unwrap();
            let bundle = root.join("bundle");
            let package = bundle.join("fixture");
            write_module_fixture(&package, "1.0.0", "", "");
            let active = root.join("active");
            initialize_modules(&active, Some(&bundle)).unwrap();
            assert!(active.join("fixture/onstate-fixture").is_file());
            std::fs::write(
                active.join("fixture/frontend/module.js"),
                "independent update",
            )
            .unwrap();
            initialize_modules(&active, Some(&bundle)).unwrap();
            assert_eq!(
                std::fs::read_to_string(active.join("fixture/frontend/module.js")).unwrap(),
                "independent update"
            );
            // 来源校验失败必须清理本次临时根，不能发布可装载的半包。 / If the source verification fails, the temporary root must be cleaned up, and the loadable half package cannot be released.
            std::fs::remove_file(package.join("frontend/module.css")).unwrap();
            let failed = root.join("failed");
            assert!(initialize_modules(&failed, Some(&bundle)).is_err());
            assert!(!failed.exists());
            assert!(!root.join(".failed-initializing").exists());
            assert!(!std::fs::read_dir(&root).unwrap().any(|e| e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".onstate-modules-")));
            assert!(initialize_modules(Path::new("relative"), Some(&bundle)).is_err());
            std::os::unix::fs::symlink(&bundle, root.join("linked")).unwrap();
            assert!(initialize_modules(&root.join("other"), Some(&root.join("linked"))).is_err());
            assert!(initialize_modules(&root.join("linked/nested"), Some(&bundle)).is_err());
            assert!(!bundle.join("nested").exists());
            std::fs::remove_dir_all(root).unwrap();
        }

        #[cfg(unix)]
        #[test]
        fn module_selection_prefers_the_bundle_on_ties_and_hashes_the_served_files() {
            let root = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("onstate-bundle-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&root).unwrap();
            let active = root.join("active");
            let bundle = root.join("bundle");
            let installed = active.join("fixture");
            let packaged = bundle.join("fixture");
            write_module_fixture(&installed, "1.0.0", "// installed", "/* installed */");
            write_module_fixture(&packaged, "1.0.0", "// bundled", "/* installed */");
            let old = InstalledModules::prepare_one(&installed).unwrap();
            let read_selected = || {
                module_sources(&active, Some(&bundle), &BTreeMap::new()).unwrap()
                    .remove(std::ffi::OsStr::new("fixture")).unwrap().prepare().unwrap()
            };
            let selected = read_selected();
            assert_eq!(selected.executable, packaged.join("onstate-fixture"));
            assert_eq!(selected.frontend.directory, packaged.join("frontend"));
            let asset = |module: &PreparedModule| {
                nodeon::modules::module_asset(&module.description, &module.frontend.script_hash, &module.frontend.stylesheet_hash)
            };
            let old_assets = asset(&old);
            let bundle_assets = asset(&selected);
            assert_eq!(bundle_assets.version, "1.0.0");
            assert_ne!(old_assets.script, bundle_assets.script);
            assert_eq!(old_assets.stylesheet, bundle_assets.stylesheet);
            let content = std::fs::read(selected.frontend.directory.join("module.js")).unwrap();
            assert_eq!(bundle_assets.script, format!("/modules/fixture/module.js?v={}", hex::encode(Sha256::digest(content))));

            write_module_fixture(&packaged, "1.0.0", "// bundled", "/* bundled */");
            let updated = asset(&read_selected());
            assert_eq!(updated.script, bundle_assets.script);
            assert_ne!(updated.stylesheet, bundle_assets.stylesheet);

            write_module_fixture(&installed, "1.10.0", "// newer install", "");
            write_module_fixture(&packaged, "1.9.0", "// older bundle", "");
            assert_eq!(read_selected().frontend.directory, installed.join("frontend"));

            write_module_fixture(&packaged, "2.0.0", "// newer bundle", "");
            assert_eq!(read_selected().frontend.directory, packaged.join("frontend"));

            // Packaged deployments retain the version floor even if a bundled asset is missing.
            std::fs::remove_file(packaged.join("frontend/module.css")).unwrap();
            let versions = BTreeMap::from([("fixture".into(), "2.0.0".into())]);
            assert!(module_sources(&active, Some(&bundle), &versions).unwrap()
                .remove(std::ffi::OsStr::new("fixture")).unwrap().prepare().is_none());
            // An explicit developer deployment can still start its own complete module.
            assert_eq!(read_selected().frontend.directory, installed.join("frontend"));
            std::fs::remove_dir_all(root).unwrap();
        }

        #[test]
        #[ignore = "isolated child for national default-path verification"]
        fn national_defaults_child() {
            let expected = private::country_dir(&private::data_root().unwrap(),genesis::core_const::CHAIN_ID).unwrap();
            assert_eq!(module_directory().unwrap(),expected.join("modules"));
            assert_eq!(nodeon::tls::tls_dir().unwrap(),expected.join("onstate-tls"));
            std::env::set_var("ONSTATE_MODULE_DIR",expected.join("custom-modules"));
            std::env::set_var("ONSTATE_TLS_DIR",expected.join("custom-tls"));
            assert_eq!(module_directory().unwrap(),expected.join("custom-modules"));
            assert_eq!(nodeon::tls::tls_dir().unwrap(),expected.join("custom-tls"));
        }

        #[test]
        fn standalone_defaults_and_explicit_overrides_are_national_in_both_profiles() {
            let root = std::env::current_dir().unwrap().join("target/national-default-path-test");
            std::fs::create_dir_all(&root).unwrap();
            let root = root.canonicalize().unwrap();
            for profile in ["production","development"] {
                assert!(std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["national_defaults_child","--ignored"])
                    .env("HOME",&root).env("APPDATA",&root).env("XDG_DATA_HOME",&root)
                    .env("CITIZENCHAIN_DATA_PROFILE",profile)
                    .status().unwrap().success());
            }
            assert!(!root.join("gmb").exists());
            assert!(!root.join("gmb.dev").exists());
            std::fs::remove_dir_all(root).unwrap();
        }

        #[tokio::test]
        async fn absent_module_reports_load_stage() {
            let catalog = InstalledModules::new(Arc::new(ModuleCatalog::new(None)));
            let error = catalog.start("judicial", "unused").await.expect_err("module is absent");
            assert_eq!(error.stage, "load");
        }

        #[test]
        fn installed_module_root_never_follows_another_country_junction() {
            let root=std::env::current_dir().unwrap().join("target").join(format!("module-leaf-link-{}",std::process::id()));
            let other=root.join("other-modules");std::fs::create_dir_all(&other).unwrap();
            std::fs::write(other.join("marker"),b"foreign module fixture").unwrap();
            let alias=root.join("national-modules");
            #[cfg(unix)] std::os::unix::fs::symlink(&other,&alias).unwrap();
            #[cfg(windows)] assert!(std::process::Command::new("cmd").args(["/C","mklink","/J"]).arg(&alias).arg(&other).status().unwrap().success());
            assert!(initialize_modules(&alias,None).is_err());
            assert_eq!(std::fs::read(other.join("marker")).unwrap(),b"foreign module fixture");
            std::fs::remove_dir_all(root).unwrap();
        }
    };
}
