// Moved db regression tests, mounted beside their original implementation scopes.

macro_rules! db_tests {
    (database_maintenance_database_host_tests) => {
        // 验证维护数据库仅接受本地目标及HTTPS监听配置。 / The verification and maintenance database only accepts local targets and HTTPS monitoring configurations.

        use super::database_url_targets_local_host_only;

        // 只解析配置，不连接数据库；各原生宿主共用相同TCP判断边界。 / Only parse the configuration and do not connect to the database; each native host shares the same TCP judgment boundary.
        #[test]
        fn tcp_database_hosts_require_every_host_to_be_local() {
            for value in [
                "user=citizenchain dbname=onchina",
                "host=localhost user=citizenchain",
                "host=LOCALHOST user=citizenchain",
                "host=127.0.0.1 user=citizenchain",
                "host=::1 user=citizenchain",
                "host=localhost,127.0.0.1 user=citizenchain",
            ] {
                assert!(
                    database_url_targets_local_host_only(value).unwrap(),
                    "{value}"
                );
            }
            for value in [
                "host=db.example.invalid user=citizenchain",
                "host=0.0.0.0 user=citizenchain",
                "host=localhost,db.example.invalid user=citizenchain",
            ] {
                assert!(
                    !database_url_targets_local_host_only(value).unwrap(),
                    "{value}"
                );
            }
            assert!(database_url_targets_local_host_only("host").is_err());
        }

        #[cfg(unix)]
        #[test]
        fn unix_database_sockets_remain_local_without_accepting_remote_peers() {
            assert!(database_url_targets_local_host_only("host=/tmp user=citizenchain").unwrap());
            assert!(!database_url_targets_local_host_only(
                "host=/tmp,db.example.invalid user=citizenchain"
            )
            .unwrap());
        }

        #[test]
        fn https_entry_uses_the_declared_host_and_listener_port() {
            let url = reqwest::Url::parse(&crate::platform_url()).unwrap();
            assert_eq!(url.host_str(), Some(crate::PLATFORM_HOST));
            assert_eq!(url.port(), Some(crate::PLATFORM_PORT));
            assert_eq!(url.scheme(), "https");
            assert_eq!(url.path(), "/");
        }
    };

    (database_records_governance_citizen_tests) => {
        // 验证治理身份读取、缺失值及数据库错误传播。 / Verify governance identity reading, missing values and database error propagation.

        use super::*;

        #[test]
        fn empty_identity_is_absent_and_database_failure_is_preserved() {
            let db = Db::empty_for_route_test();
            assert!(db.find_governance_citizen_by_cid("  ").unwrap().is_none());
            assert!(db.find_governance_citizen_by_cid("\t").unwrap().is_none());
            assert_eq!(
                db.find_governance_citizen_by_cid("account").unwrap_err(),
                "postgres client pool is empty"
            );
            assert_eq!(
                db.find_governance_citizen_by_cid("cid").unwrap_err(),
                "postgres client pool is empty"
            );
        }

        #[test]
        #[ignore = "由控制台交付本机 onchina_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn governance_identity_keeps_fields_latest_order_and_missing_values() {
            let sandbox = crate::database::IsolatedTestDb::new();
            let actor = format!("0x{}", "11".repeat(32));
            // 只写本测试独占schema，原分区、字段约束和实际查询均参与回归。 / Only write this test to monopolize the schema, and the original partition, field constraints and actual queries all participate in regression testing.
            sandbox.db.with_client(|conn| {
                    conn.execute(
                        "INSERT INTO citizen(cid_number, family_name, given_name, account_id,
                 province_code, city_code, citizen_status, voting_eligible, creator_account, created_at)
                 VALUES ('old', '旧姓', '旧名', $1, 'GZ', '001', 'NORMAL', true, $1, now() - interval '1 second'),
                        ('latest', '新姓', '新名', $1, 'GZ', '001', 'NORMAL', true, $1, now()),
                        ('unbound', '未绑定', '公民', NULL, 'GZ', '001', 'NORMAL', false, $1, now())",
                        &[&actor],
                    ).map_err(|e| e.to_string())?;
                    Ok(())
                }).unwrap();
            let expected = crate::institutions::GovernanceCitizen {
                cid_number: "latest".into(),
                family_name: "新姓".into(),
                given_name: "新名".into(),
                account_id: Some(actor.clone()),
            };
            assert_eq!(
                sandbox
                    .db
                    .find_governance_citizen_by_cid(" latest ")
                    .unwrap(),
                Some(expected)
            );
            let old = sandbox
                .db
                .find_governance_citizen_by_cid(" old ")
                .unwrap()
                .unwrap();
            assert_eq!(
                (
                    old.cid_number.as_str(),
                    old.family_name.as_str(),
                    old.given_name.as_str(),
                    old.account_id.as_deref()
                ),
                ("old", "旧姓", "旧名", Some(actor.as_str()))
            );
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid("unbound")
                .unwrap()
                .unwrap()
                .account_id
                .is_none());
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid("missing")
                .unwrap()
                .is_none());
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid(&format!("0x{}", "22".repeat(32)))
                .unwrap()
                .is_none());
            // schema内临时隐藏源表，确保真实SQL失败不会伪装为未找到。 / Temporarily hide the source table in the schema to ensure that the real SQL failure will not be disguised as unfound.
            sandbox
                .db
                .with_client(|conn| {
                    conn.batch_execute("ALTER TABLE citizen RENAME TO citizens_unavailable")
                        .map_err(|e| e.to_string())
                })
                .unwrap();
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid("latest")
                .unwrap_err()
                .contains("query governance citizen by cid failed"));
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid(&actor)
                .unwrap_err()
                .contains("query governance citizen by cid failed"));
        }
    };

    (database_schema_tests) => {
        // 验证数据库最终结构、无写重开及旧结构和损坏拒绝。 / Verify the final structure of the database, write-free reopening and old structure and damage rejection.

        use super::*;

        // 四版发布结构金标固定在测试中，防止后续只修改初始建表而遗漏原库。 / Freeze the published base columns so later changes cannot silently alter only fresh databases.
        const VERSION_FOUR_COLUMNS: &[&str] = &[
            "account|account_id:text:false:-,account_name:text:true:-,cid_number:text:true:-,city_code:text:false:-,created_at:timestamp with time zone:true:-,province_code:text:true:-",
            "assertion|account_id:text:true:-,assertion_id:text:true:-,binding_revision:text:true:-,expires_at:timestamp with time zone:true:-,institution_cid:text:true:-,person_cid:text:true:-,role_code:text:true:-",
            "attachment|cid_number:text:true:-,city_code:text:false:-,doc_type:text:true:-,file_name:text:true:-,file_path:text:true:-,file_size:bigint:true:0,province_code:text:true:-,row_id:bigint:true:nextval('attachment_row_id_seq'::regclass),uploaded_at:timestamp with time zone:true:-,uploader_account:text:true:-",
            "audit|action_kind:text:true:-,actor_account:text:false:-,city_code:text:false:-,created_at:timestamp with time zone:true:now(),detail_json:jsonb:true:-,province_code:text:true:-,row_id:bigint:true:nextval('audit_row_id_seq'::regclass),target_cid:text:false:-",
            "binding|binding_id:text:true:-,bound_account:text:true:-,bound_at:timestamp with time zone:true:-,candidate_id:text:true:-,institution_cid:text:true:-,institution_code:text:true:-,state_code:text:true:-",
            "ceremony|account_id:text:true:-,binding_revision:text:true:-,ceremony_id:text:true:-,expires_at:timestamp with time zone:true:-,institution_cid:text:true:-,person_cid:text:true:-,record_kind:text:true:-,role_code:text:true:-,state_data:jsonb:true:-",
            "challenge|payload_json:jsonb:true:-",
            "citizen|account_id:text:false:-,archive_hash:text:false:-,binding_block:bigint:false:-,binding_hash:text:false:-,binding_revision:bigint:true:0,birth_city:text:true:''::text,birth_date:text:true:''::text,birth_province:text:true:''::text,birth_town:text:true:''::text,block_number:bigint:false:-,cid_number:text:true:-,citizen_sex:text:true:''::text,citizen_status:text:true:-,city_code:text:true:-,created_at:timestamp with time zone:true:now(),creator_account:text:true:-,family_name:text:true:''::text,given_name:text:true:''::text,onchain_at:timestamp with time zone:false:-,passport_no:text:true:''::text,province_code:text:true:-,row_id:bigint:false:-,status_at:bigint:false:-,town_code:text:true:''::text,tx_hash:text:false:-,updated_at:timestamp with time zone:true:now(),updater_account:text:false:-,valid_from:text:true:''::text,valid_until:text:true:''::text,voting_eligible:boolean:true:-",
            "credential|account_id:text:true:-,binding_revision:text:true:-,created_at:timestamp with time zone:true:now(),credential_id:text:true:-,passkey_data:jsonb:true:-,person_cid:text:true:-",
            "document|cid_number:text:true:-,city_code:text:true:-,document_type:text:true:-,file_hash:text:true:-,file_name:text:true:-,file_path:text:true:-,file_size:bigint:true:0,province_code:text:true:-,row_id:bigint:true:nextval('document_row_id_seq'::regclass),uploaded_at:timestamp with time zone:true:now(),uploader_account:text:true:-",
            "enrollment|payload_json:jsonb:true:-",
            "government|cid_number:text:true:-,city_code:text:false:-,institution_code:text:true:-,province_code:text:true:-,source_kind:text:true:'CHAIN'::text,town_code:text:false:-",
            "grant|payload_json:jsonb:true:-",
            "identity|cid_number:text:true:-,city_code:text:false:-,created_at:timestamp with time zone:true:now(),province_code:text:true:-,record_kind:text:true:-",
            "login|payload_json:jsonb:true:-",
            "operation|actor_role:text:true:-,authorization_until:bigint:true:-,cid_number:text:true:-,citizen_account:text:true:-,expires_at:timestamp with time zone:true:-,identity_level:text:true:-,identity_version:bigint:true:-,institution_code:text:true:-,operation_id:text:true:-,payload_hex:text:true:-,registrar_account:text:true:-,signed_at:timestamp with time zone:false:-",
            "passport|cid_number:text:true:-,city_code:text:true:-,created_at:timestamp with time zone:true:now(),passport_no:text:true:-,province_code:text:true:-",
            "photo|created_at:timestamp with time zone:true:now(),file_data:bytea:true:-,file_name:text:true:-,file_path:text:true:-,institution_cid:text:false:-,mime_type:text:true:-,uploader_account:text:true:-",
            "projection|account_count:bigint:true:0,block_hash:text:true:''::text,block_number:bigint:false:-,genesis_hash:text:true:-,item_count:bigint:true:0,projection_key:text:true:-,state_code:text:true:-,synced_at:timestamp with time zone:true:now()",
            "recycle|deleted_at:timestamp with time zone:true:now(),passport_no:text:true:-,pool_id:text:true:-,released_at:timestamp with time zone:true:now(),source_cid:text:true:''::text,used_at:timestamp with time zone:false:-,used_cid:text:false:-",
            "result|challenge_id:text:true:-,payload_json:jsonb:true:-",
            "sequence|last_value:bigint:true:-,seq_key:text:true:-",
            "session|payload_json:jsonb:true:-,token_hash:text:true:-",
            "signing|account_id:text:true:-,call_data:text:true:-,checked_at:timestamp with time zone:false:-,consumed_at:timestamp with time zone:false:-,context_json:jsonb:true:-,created_at:timestamp with time zone:true:now(),expires_at:timestamp with time zone:true:-,nonce_value:bigint:true:-,processing_token:text:false:-,processing_until:timestamp with time zone:false:-,request_id:text:true:-,sign_purpose:text:true:-,signing_hash:text:true:-",
            "subject|chain_status:text:false:-,cid_number:text:true:-,city_code:text:false:-,created_at:timestamp with time zone:true:-,creator_account:text:false:-,education_type:text:false:-,family_name:text:false:-,full_name:text:false:-,given_name:text:false:-,institution_code:text:false:-,legal_personality:boolean:false:-,parent_cid:text:false:-,partnership_kind:text:false:-,private_type:text:false:-,profit_kind:text:false:-,province_code:text:true:-,record_kind:text:true:-,representative_account:text:false:-,representative_cid:text:false:-,short_name:text:false:-,source_type:text:false:-,state_code:text:false:-,subject_kind:text:false:-,town_code:text:false:-,updated_at:timestamp with time zone:true:-,updater_account:text:false:-",
            "transaction|amount_fen:bigint:true:-,block_number:bigint:true:-,block_timestamp:timestamp with time zone:false:-,created_at:timestamp with time zone:true:now(),event_index:smallint:true:-,extrinsic_index:smallint:false:-,fee_fen:bigint:false:-,recipient_account:text:false:-,row_id:bigint:true:nextval('transaction_row_id_seq'::regclass),sender_account:text:false:-,tx_type:text:true:-",
        ];

        // 仅创建测试专属空schema或固定四版现场，清理由既有IsolatedTestDb负责。 / Create an isolated empty or version-four schema and reuse the existing cleanup owner.
        fn schema_fixture(base: bool) -> IsolatedTestDb {
            let config: postgres::Config = std::env::var("ONCHINA_TEST_DATABASE_URL").unwrap().parse().unwrap();
            validate_test_database(&config).unwrap();
            let schema = format!("onchina_{}", uuid::Uuid::new_v4().as_simple());
            let mut admin = config.connect(postgres::NoTls).unwrap();
            admin.batch_execute(&format!("CREATE SCHEMA {schema}")).unwrap();
            let mut sandbox = IsolatedTestDb { db: Db::empty_for_route_test(), config, schema };
            let mut scoped = sandbox.config.clone();
            scoped.options(&format!("-c search_path={}", sandbox.schema));
            let mut conn = scoped.connect(postgres::NoTls).unwrap();
            if base {
                let mut tx = conn.transaction().unwrap();
                Db::init_base_schema(&mut tx).unwrap();
                Db::set_schema_version(&mut tx, 4).unwrap();
                tx.commit().unwrap();
                let columns: Vec<String> = conn.query("SELECT c.relname || '|' || string_agg(
            a.attname || ':' || format_type(a.atttypid,a.atttypmod) || ':' || a.attnotnull::text || ':' ||
            COALESCE(pg_get_expr(d.adbin,d.adrelid),'-'), ',' ORDER BY a.attname)
            FROM pg_class c JOIN pg_attribute a ON a.attrelid=c.oid
            LEFT JOIN pg_attrdef d ON d.adrelid=c.oid AND d.adnum=a.attnum
            WHERE c.relnamespace=current_schema()::regnamespace AND c.relkind IN ('r','p')
              AND NOT c.relispartition AND a.attnum>0 AND NOT a.attisdropped
            GROUP BY c.relname ORDER BY c.relname", &[]).unwrap().into_iter().map(|row|row.get(0)).collect();
                assert_eq!(columns, VERSION_FOUR_COLUMNS.iter().map(|value| value.to_string()).collect::<Vec<_>>(), "初始建表必须保持四版发布结构");
            }
            sandbox.db.clients = Arc::new(vec![Mutex::new(conn)]);
            sandbox.db.config = Arc::new(scoped);
            sandbox
        }

        #[test]
        #[ignore = "由控制台交付本机 onchina_test 隔离数据库后执行"]
        fn institution_session_upgrade_preserves_personal_session_and_passkey() {
            let sandbox = schema_fixture(false);
            sandbox.db.with_client(|conn| {
                let update = SCHEMA_CHANGES.iter().position(|change| change.target.version == 11).unwrap();
                Db::update_schema(conn, &SCHEMA_CHANGES[..update])?;
                let account = format!("0x{}", "11".repeat(32));
                let old = serde_json::json!({
                    "accountId": &account, "institutionCode": "FRG", "candidateId": "old-candidate",
                    "roleCode": "REGISTRAR", "expiresAt": 2_000_000_000_000i64, "lastActiveAt": 1,
                });
                let personal = serde_json::json!({
                    "kind":"personal", "expiresAt":2_000_000_000_000i64,
                    "identity":{"cid":"fixture-person","wallet":&account,"mainWallet":&account,"genesisHash":&account},
                    "checked":{"height":1,"hash":vec![0; 32]},
                });
                for (key, session) in [("old-role", old), ("personal", personal.clone())] {
                    conn.execute("INSERT INTO session(token_hash,payload_json) VALUES($1,$2)",
                        &[&crate::authentication::repo::admin_session_token_hash(key), &session])
                        .map_err(|error| postgres_error_text(&error))?;
                }
                conn.execute(
                    "INSERT INTO credential(credential_id,person_cid,wallet_epoch,account_id,passkey_data,created_at)
                     VALUES ('fixture-key','fixture-person','300000000000000000000000000000000000000',$1,'{}',now())",
                    &[&account],
                ).map_err(|error| postgres_error_text(&error))?;
                let changes = &SCHEMA_CHANGES[..=update];
                Db::update_schema(conn, changes)?;
                let rows = conn.query("SELECT payload_json FROM session", &[])
                    .map_err(|error| postgres_error_text(&error))?;
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].get::<_, serde_json::Value>(0), personal);
                let count: i64 = conn.query_one("SELECT count(*) FROM credential WHERE credential_id='fixture-key'", &[])
                    .map_err(|error| postgres_error_text(&error))?.get(0);
                assert_eq!(count, 1);
                assert_eq!(Db::schema_state(conn, changes)?, Some(11));
                Ok(())
            }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机 onchina_test 隔离数据库后执行"]
        fn receipt_index_upgrade_marks_the_old_cursor_and_preserves_receipts() {
            let sandbox = schema_fixture(false);
            sandbox.db.with_client(|conn| {
                let update = SCHEMA_CHANGES.iter().position(|change| change.target.version == 12).unwrap();
                Db::update_schema(conn, &SCHEMA_CHANGES[..update])?;
                conn.batch_execute(
                    "INSERT INTO paycursor(chain_genesis,block_height,block_hash)
                     VALUES ('chain',15,'block');
                     INSERT INTO payreceipt(chain_genesis,owner_cid,payment_id,period_index,recipient_account,block_height,block_hash,receipt_data)
                     VALUES ('chain','cid','payment',0,'account',15,'block','{}');",
                ).map_err(|error| postgres_error_text(&error))?;
                Db::update_schema(conn, SCHEMA_CHANGES)?;
                let cursor = conn.query_one("SELECT block_height,index_version FROM paycursor WHERE chain_genesis='chain'", &[])
                    .map_err(|error| postgres_error_text(&error))?;
                assert_eq!((cursor.get::<_, i64>(0), cursor.get::<_, i32>(1)), (15, 1));
                let receipt = conn.query_one("SELECT owner_cid,block_height FROM payreceipt WHERE payment_id='payment'", &[])
                    .map_err(|error| postgres_error_text(&error))?;
                assert_eq!((receipt.get::<_, String>(0), receipt.get::<_, i64>(1)), ("cid".into(), 15));
                Ok(())
            }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn real_name_schema_creates_or_adopts_the_receipt_table_in_place() {
            let version_thirteen = SCHEMA_CHANGES.iter()
                .position(|change| change.target.version == REAL_NAME_SCHEMA_VERSION.version).unwrap();
            for existing in [false, true] {
                let sandbox = schema_fixture(false);
                sandbox.db.with_client(move |conn| {
                    Db::update_schema(conn, &SCHEMA_CHANGES[..version_thirteen])?;
                    if existing {
                        conn.batch_execute(REAL_NAME_SCHEMA).map_err(|e| e.to_string())?;
                        conn.batch_execute(
                            "INSERT INTO realname VALUES ('chain','cid',42,'block','2026-12-12 00:00:00+00')",
                        ).map_err(|e| e.to_string())?;
                    }
                    let before: Option<i64> = conn.query_one("SELECT to_regclass('realname')::oid::bigint", &[])
                        .map_err(|e| e.to_string())?.get(0);
                    assert!(Db::schema_ready(conn).is_err());
                    Db::init_current_schema(conn)?;
                    assert!(Db::schema_ready(conn)?);
                    let after: i64 = conn.query_one("SELECT 'realname'::regclass::oid::bigint", &[])
                        .map_err(|e| e.to_string())?.get(0);
                    if let Some(before) = before {
                        assert_eq!(after, before);
                    }
                    let receipts = conn.query(
                        "SELECT genesis_hash, cid_number, block_number, block_hash,
                                retry_at='2026-12-12 00:00:00+00'::timestamptz FROM realname",
                        &[],
                    ).map_err(|e| e.to_string())?;
                    assert_eq!(receipts.len(), usize::from(existing));
                    if let Some(receipt) = receipts.first() {
                        assert_eq!(receipt.get::<_, &str>(0), "chain");
                        assert_eq!(receipt.get::<_, &str>(1), "cid");
                        assert_eq!(receipt.get::<_, i64>(2), 42);
                        assert_eq!(receipt.get::<_, &str>(3), "block");
                        assert!(receipt.get::<_, bool>(4));
                    }
                    conn.batch_execute("BEGIN READ ONLY").map_err(|e| e.to_string())?;
                    Db::init_current_schema(conn)?;
                    conn.batch_execute("ROLLBACK").map_err(|e| e.to_string())?;
                    Ok(())
                }).unwrap();
            }
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn real_name_schema_rejects_a_mismatched_receipt_table() {
            let sandbox = schema_fixture(false);
            sandbox.db.with_client(|conn| {
                let version_thirteen = SCHEMA_CHANGES.iter()
                    .position(|change| change.target.version == REAL_NAME_SCHEMA_VERSION.version).unwrap();
                Db::update_schema(conn, &SCHEMA_CHANGES[..version_thirteen])?;
                conn.batch_execute(REAL_NAME_SCHEMA).map_err(|e| e.to_string())?;
                conn.batch_execute("ALTER TABLE realname DROP CONSTRAINT realname_pkey")
                    .map_err(|e| e.to_string())?;
                assert!(Db::init_current_schema(conn).is_err());
                assert_eq!(Db::schema_state(conn, &SCHEMA_CHANGES[..version_thirteen]).unwrap_err(),
                    "onchina database format mismatch; explicit data operation required");
                let version: String = Db::inspect_schema(conn)?.get(0);
                assert_eq!(version, "onchina:13");
                Ok(())
            }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn identity_deadline_upgrade_preserves_the_signed_expiry() {
            let sandbox = schema_fixture(false);
            sandbox.db.with_client(|conn| {
                let upgrade = SCHEMA_CHANGES.iter()
                    .position(|change| change.target.version == 15).unwrap();
                Db::update_schema(conn, &SCHEMA_CHANGES[..upgrade])?;
                let account = format!("0x{}", "22".repeat(32));
                conn.execute(
                    "INSERT INTO operation
                       (operation_id,registrar_account,institution_code,actor_role,cid_number,
                        citizen_account,identity_level,payload_hex,identity_version,authorization_until,expires_at)
                     VALUES ('fixture',$1,'FRG','REGISTRAR','fixture-cid',$1,'candidate','00',1,
                             1800000600,to_timestamp(1800000120))",
                    &[&account],
                ).map_err(|e| e.to_string())?;
                Db::init_current_schema(conn)?;
                let actual: i64 = conn.query_one(
                    "SELECT extract(epoch FROM expires_at)::bigint FROM operation WHERE operation_id='fixture'",
                    &[],
                ).map_err(|e| e.to_string())?.get(0);
                assert_eq!(actual, 1800000600);
                Ok(())
            }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机 onchina_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn legacy_passkey_cleanup_removes_only_retired_binding_values() {
            let sandbox = schema_fixture(false);
            sandbox.db.with_client(|conn| {
                let before_rename = SCHEMA_CHANGES.iter()
                    .position(|change| change.target.version == 9).unwrap();
                let cleanup = SCHEMA_CHANGES.iter()
                    .position(|change| change.target.version == 13).unwrap();
                Db::update_schema(conn, &SCHEMA_CHANGES[..before_rename])?;
                let account = format!("0x{}", "11".repeat(32));
                conn.execute(
                    "INSERT INTO credential(credential_id,person_cid,binding_revision,account_id,passkey_data,created_at)
                     VALUES ('old-one','fixture-person','1',$1,'{}',now()),
                            ('old-max','fixture-person','18446744073709551615',$1,'{}',now())",
                    &[&account],
                ).map_err(|error| postgres_error_text(&error))?;
                Db::update_schema(conn, &SCHEMA_CHANGES[..cleanup])?;
                conn.execute(
                    "INSERT INTO credential(credential_id,person_cid,wallet_epoch,account_id,passkey_data,created_at)
                     VALUES ('current','fixture-person','300000000000000000000000000000000000000',$1,'{}',now()),
                            ('outside-old-range','fixture-person','18446744073709551616',$1,'{}',now())",
                    &[&account],
                ).map_err(|error| postgres_error_text(&error))?;
                let personal = serde_json::json!({
                    "kind": "personal", "expiresAt": 2_000_000_000_000i64,
                    "identity": {"cid":"fixture-person","wallet":&account,"mainWallet":&account,"genesisHash":&account},
                    "checked": {"height":1,"hash":vec![0; 32]},
                });
                let token = crate::authentication::repo::admin_session_token_hash("fixture-personal");
                conn.execute(
                    "INSERT INTO session(token_hash,payload_json) VALUES($1,$2)",
                    &[&token, &personal],
                ).map_err(|error| postgres_error_text(&error))?;
                conn.batch_execute(
                    "INSERT INTO payproject(chain_genesis,owner_cid,project_id,project_name,amount_fen,payment_mode,revision_no)
                     VALUES ('fixture-chain','fixture-person','fixture-project','项目','500','once',2)",
                ).map_err(|error| postgres_error_text(&error))?;
                let changes = &SCHEMA_CHANGES[..=cleanup];
                Db::update_schema(conn, changes)?;
                Db::update_schema(conn, changes)?;
                assert_eq!(Db::schema_state(conn, changes)?, Some(13));
                let ids: Vec<String> = conn.query("SELECT credential_id FROM credential ORDER BY credential_id", &[])
                    .map_err(|error| postgres_error_text(&error))?
                    .iter().map(|row| row.get(0)).collect();
                assert_eq!(ids, ["current", "outside-old-range"]);
                let session: serde_json::Value = conn.query_one("SELECT payload_json FROM session WHERE token_hash=$1", &[&token])
                    .map_err(|error| postgres_error_text(&error))?.get(0);
                let revision: i64 = conn.query_one("SELECT revision_no FROM payproject WHERE project_id='fixture-project'", &[])
                    .map_err(|error| postgres_error_text(&error))?.get(0);
                assert_eq!(session, personal);
                assert_eq!(revision, 2);
                Ok(())
            }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机 onchina_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn registry_db_replaces_only_the_poisoned_connection() {
            let _ = tracing_subscriber::fmt().with_writer(std::io::stderr).try_init();
            let mut sandbox = IsolatedTestDb::new();
            let db = &mut sandbox.db;
            let connection = |db: &Db, slot| {
                db.next_client_idx.store(slot, Ordering::Relaxed);
                db.with_client(|conn| {
                    let row = conn.query_one("SELECT pg_backend_pid(), current_schema()::text", &[])
                        .map_err(|error| postgres_error_text(&error))?;
                    Ok((row.get::<_, i32>(0), row.get::<_, String>(1)))
                })
            };
            let first = connection(db, 0).unwrap();
            let second = connection(db, 1).unwrap();
            assert_ne!(first.0, second.0);
            assert_eq!(first.1, sandbox.schema);

            db.next_client_idx.store(0, Ordering::Relaxed);
            let error = db.with_client(|conn| {
                conn.batch_execute("SELECT 1 / 0").map_err(|error| postgres_error_text(&error))
            }).unwrap_err();
            assert!(error.starts_with("22012"));
            assert_eq!(connection(db, 0).unwrap(), first);

            db.next_client_idx.store(0, Ordering::Relaxed);
            let executions = AtomicUsize::new(0);
            let error = db.with_client::<()>(|_| {
                executions.fetch_add(1, Ordering::Relaxed);
                panic!("隔离测试的持锁异常");
            }).unwrap_err();
            assert_eq!(error, "postgres worker thread panicked");
            assert_eq!(executions.load(Ordering::Relaxed), 1);
            assert!(db.clients[0].is_poisoned());
            assert_eq!(connection(db, 1).unwrap(), second);

            let config = Arc::clone(&db.config);
            let mut unavailable = (*config).clone();
            unavailable.dbname(&format!("{}_missing", sandbox.schema));
            db.config = Arc::new(unavailable);
            assert_eq!(connection(db, 0).unwrap_err(), "postgres client reconnect failed");
            assert!(db.clients[0].is_poisoned());
            assert_eq!(connection(db, 1).unwrap(), second);

            db.config = config;
            let restored = connection(db, 0).unwrap();
            assert_ne!(restored.0, first.0);
            assert_eq!(restored.1, first.1);
            assert!(!db.clients[0].is_poisoned());
            assert_eq!(connection(db, 0).unwrap(), restored);
            assert_eq!(connection(db, 1).unwrap(), second);
        }

        #[test]
        #[ignore = "由控制台交付本机 onchina_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn registry_db_decodes_lists_and_details_by_column_name() {
            use crate::institutions::InstitutionListFilter;

            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            db.with_client(|conn| {
                conn.batch_execute("
                    INSERT INTO subject (cid_number,record_kind,subject_kind,profit_kind,
                        province_code,city_code,institution_code,private_type,full_name,
                        registrar_cid,state_code,created_at,updated_at)
                    SELECT cid,kind,category,profit,province,'018',code,private_type,
                        cid,'city-one','ACTIVE',now(),now()
                    FROM (VALUES
                        ('city-one','PUBLIC','GOV_INSTITUTION','0','GZ','CREG',NULL),
                        ('city-two','PUBLIC','GOV_INSTITUTION','0','GZ','CREG',NULL),
                        ('federal','PUBLIC','GOV_INSTITUTION','0','ZS','FRG',NULL),
                        ('public','PUBLIC','GOV_INSTITUTION','0','GZ','PJD',NULL),
                        ('school','PUBLIC','GOV_INSTITUTION','0','GZ','CEDU',NULL),
                        ('sole','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFGT','SOLE'),
                        ('partnership','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGP','PARTNERSHIP'),
                        ('company','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGQ','COMPANY'),
                        ('corporation','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGF','CORPORATION'),
                        ('welfare','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFGY','WELFARE'),
                        ('association','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFAS','ASSOCIATION')
                    ) AS fixture(cid,kind,category,profit,province,code,private_type);
                    INSERT INTO government (cid_number,province_code,city_code,institution_code)
                    VALUES ('city-one','GZ','018','CREG'),('city-two','GZ','018','CREG'),
                           ('federal','ZS','018','FRG'),('public','GZ','018','PJD');
                    INSERT INTO account (cid_number,province_code,city_code,account_name,created_at)
                    VALUES ('federal','ZS','018','fixture',now());
                ").map_err(|error| postgres_error_text(&error))
            }).unwrap();

            let city = |offset| {
                db.list_official_institutions_scope(&["GZ"], Some("018"), None, "", Some("CREG"), offset, 1)
            };
            let first = city(0).unwrap();
            let next = first.next_cursor.as_deref().unwrap().parse().unwrap();
            assert_eq!(first.items[0].cid_number, "city-one");
            assert_eq!(first.items[0].registrar_cid_number.as_deref(), Some("city-one"));
            assert_eq!(city(next).unwrap().items[0].cid_number, "city-two");
            assert_eq!(db.chain_public_institution_cid_by_code("FRG").unwrap().as_deref(), Some("federal"));
            let (federal, accounts) = db.get_institution_with_accounts("federal").unwrap().unwrap();
            assert_eq!(federal.status, "ACTIVE");
            assert_eq!(federal.photo_size, None);
            assert_eq!(accounts.len(), 1);
            assert_eq!(accounts[0].account_name, "fixture");

            for (filter, kind, cid) in [
                (InstitutionListFilter::Gov, None, "public"),
                (InstitutionListFilter::Education, None, "school"),
                (InstitutionListFilter::Private, Some("SOLE"), "sole"),
                (InstitutionListFilter::Private, Some("PARTNERSHIP"), "partnership"),
                (InstitutionListFilter::Private, Some("COMPANY"), "company"),
                (InstitutionListFilter::Private, Some("CORPORATION"), "corporation"),
                (InstitutionListFilter::Private, Some("WELFARE"), "welfare"),
                (InstitutionListFilter::Private, Some("ASSOCIATION"), "association"),
            ] {
                let page = db.list_institutions_exact(filter, kind, &["GZ"], Some("018"), "", None, 20).unwrap();
                assert_eq!(page.items.len(), 1, "{filter:?} {kind:?}");
                assert_eq!(page.items[0].cid_number, cid);
                assert_eq!(page.items[0].registrar_cid_number.as_deref(), Some("city-one"));
                assert!(db.list_institutions_exact(filter, kind, &["GZ"], Some("001"), "", None, 20)
                    .unwrap().items.is_empty());
            }

            let union = db.list_institutions_exact(
                InstitutionListFilter::Gov, None, &["GZ", "ZS"], None, "", None, 20,
            ).unwrap();
            let mut institutions: Vec<_> = union.items.iter().map(|row| row.cid_number.as_str()).collect();
            institutions.sort_unstable();
            assert_eq!(institutions, ["federal", "public"]);

            db.with_client(|conn| {
                conn.batch_execute("UPDATE subject SET state_code=NULL WHERE cid_number='city-one'")
                    .map_err(|error| postgres_error_text(&error))
            }).unwrap();
            assert!(city(0).err().unwrap().contains("institution column state_code"));
            assert_eq!(city(1).unwrap().items[0].cid_number, "city-two");
            assert!(db.get_institution_with_accounts("city-one").unwrap_err()
                .contains("institution column state_code"));
            assert!(db.clients.iter().all(|slot| !slot.is_poisoned()));
        }

        #[test]
        #[ignore = "由控制台交付本机 onchina_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn institution_search_normalizes_full_cids_and_preserves_name_queries() {
            use crate::institutions::InstitutionListFilter;
            use primitives::cid::number::checksum_char_m1;

            let company = format!("GZ018-SFGQ{}-000000001-2026",
                checksum_char_m1("GZ018SFGQ0000000012026", true));
            let registrar = format!("GZ018-CREG{}-000000002-2026",
                checksum_char_m1("GZ018CREG0000000022026", false));
            assert_eq!(canonical_search_cid(&company).as_deref(), Some(company.as_str()));
            assert_eq!(canonical_search_cid(&registrar).as_deref(), Some(registrar.as_str()));
            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            db.with_client(|conn| {
                conn.execute(
                    "INSERT INTO subject (cid_number,record_kind,subject_kind,profit_kind,
                        province_code,city_code,institution_code,private_type,full_name,full_name_en,
                        state_code,created_at,updated_at)
                     VALUES ($1,'PRIVATE','PRIVATE_INSTITUTION','1','GZ','018','SFGQ','COMPANY',
                             '示例股权公司','Ex-Ample Holdings','ACTIVE',now(),now()),
                            ($2,'PUBLIC','GOV_INSTITUTION','0','GZ','018','CREG',NULL,
                             '贵阳登记窗口',NULL,'ACTIVE',now(),now())",
                    &[&company, &registrar],
                ).map_err(|error| postgres_error_text(&error))?;
                conn.execute(
                    "INSERT INTO government (cid_number,province_code,city_code,institution_code)
                     VALUES ($1,'GZ','018','CREG')", &[&registrar],
                ).map_err(|error| postgres_error_text(&error))?;
                Ok(())
            }).unwrap();

            let exact = |word: &str, city: &str| db.list_institutions_exact(
                InstitutionListFilter::Private, Some("COMPANY"), &["GZ"], Some(city), word, None, 10,
            ).unwrap();
            let official = |word: &str, city: &str| db.list_official_institutions_scope(
                &["GZ"], Some(city), None, word, Some("CREG"), 0, 10,
            ).unwrap();
            let forms = |cid: &str| [
                cid.to_owned(),
                format!("{}{}", &cid[..5], cid[5..].to_ascii_lowercase()),
                format!(" {} ", cid.replace('-', "").to_ascii_lowercase()),
            ];
            for word in forms(&company) {
                let page = exact(&word, "018");
                assert_eq!(page.items.len(), 1);
                assert_eq!(page.items[0].cid_number, company);
                assert!(exact(&word, "001").items.is_empty());
            }
            for word in forms(&registrar) {
                let page = official(&word, "018");
                assert_eq!(page.items.len(), 1);
                assert_eq!(page.items[0].cid_number, registrar);
                assert!(official(&word, "001").items.is_empty());
            }
            let mut invalid = company.clone();
            invalid.replace_range(10..11, if &company[10..11] == "0" { "1" } else { "0" });
            assert!(exact(&invalid, "018").items.is_empty());
            assert!(canonical_search_cid(&invalid.replace('-', "")).is_none());
            assert!(canonical_search_cid(company.rsplit_once('-').unwrap().0).is_none());
            assert!(canonical_search_cid("贵阳市").is_none());
            assert_eq!(exact("ex-ample holdings", "018").items[0].cid_number, company);
            assert!(exact("Ex-Ample", "018").items.is_empty());
            assert_eq!(official("登记窗口", "018").items[0].cid_number, registrar);
            assert_eq!(official("GZ018-CREG", "018").items[0].cid_number, registrar);
        }

        fn prepare_name_columns(db: &Db) {
            db.with_client(|conn| {
                conn.batch_execute("INSERT INTO subject(cid_number,record_kind,province_code,full_name,short_name,created_at,updated_at) VALUES
            ('synthetic-public','PUBLIC','AH','保留机构全称','机构简称',now(),now()),
            ('synthetic-private','PRIVATE','GZ','保留私权全称',NULL,now(),now()),
            ('synthetic-citizen','CITIZEN','AH','保留人员姓名',NULL,now(),now());
            INSERT INTO sequence(seq_key,last_value) VALUES('synthetic',9);
            INSERT INTO account(cid_number,province_code,account_name,created_at)
                VALUES('synthetic-public','AH','保留账户名称',now());")
                    .map_err(|e| e.to_string())
            }).unwrap();
        }

        // 比较新库与原库更新后的完整字段、默认值、约束、索引和分区；不比较物理OID。 / Compare columns, defaults, constraints, indexes and partitions across fresh and updated databases without physical OIDs.
        fn schema_definition(conn: &mut postgres::Client) -> Vec<String> {
            let schema: String = conn.query_one("SELECT current_schema()", &[]).unwrap().get(0);
            conn.query("SELECT jsonb_build_object(
        'table',c.relname,'kind',c.relkind::text,'partition',pg_get_expr(c.relpartbound,c.oid),
        'key',pg_get_partkeydef(c.oid),
        'columns',(SELECT jsonb_agg(jsonb_build_object('name',a.attname,'type',format_type(a.atttypid,a.atttypmod),
            'required',a.attnotnull,'default',pg_get_expr(d.adbin,d.adrelid)) ORDER BY a.attnum)
            FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum
            WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped),
        'constraints',(SELECT jsonb_agg(pg_get_constraintdef(k.oid) ORDER BY k.conname)
            FROM pg_constraint k WHERE k.conrelid=c.oid),
        'indexes',(SELECT jsonb_agg(pg_get_indexdef(i.indexrelid) ORDER BY x.relname)
            FROM pg_index i JOIN pg_class x ON x.oid=i.indexrelid WHERE i.indrelid=c.oid)
        ) FROM pg_class c WHERE c.relnamespace=current_schema()::regnamespace
          AND c.relkind IN ('r','p') ORDER BY c.relname", &[]).unwrap().into_iter().map(|row| {
                    let value: serde_json::Value = row.get(0);
                    value.to_string().replace(&schema,"$schema")
                }).collect()
        }

        fn original_rows(conn: &mut postgres::Client) -> Vec<(String, Vec<serde_json::Value>)> {
            conn.query("SELECT relname FROM pg_class WHERE relnamespace=current_schema()::regnamespace
        AND relkind IN ('r','p') AND NOT relispartition AND relname NOT IN ('payproject','payreceipt','paycursor','wallet') ORDER BY relname", &[]).unwrap()
                .into_iter().map(|row| {
                    let name: String = row.get(0);
                    // Compare the original subject columns across schema upgrades.
                    let projection = if name == "subject" {
                        "to_jsonb(t) - ARRAY['full_name_zh', 'short_name_zh', 'full_name_en', 'short_name_en', 'registrar_cid']"
                    } else if name == "citizen" {
                        "to_jsonb(t) - 'binding_revision'"
                    } else if matches!(name.as_str(), "credential" | "ceremony" | "assertion") {
                        "to_jsonb(t) - ARRAY['binding_revision','wallet_epoch']
                            || jsonb_build_object('wallet_epoch',
                                COALESCE(to_jsonb(t)->'wallet_epoch',to_jsonb(t)->'binding_revision'))"
                    } else {
                        "to_jsonb(t)"
                    };
                    let sql: String = conn.query_one(
                        "SELECT format('SELECT %s FROM %I.%I t ORDER BY 1', $2::text, current_schema(), $1::text)",
                        &[&name, &projection],
                    ).unwrap().get(0);
                    let rows = conn.query(&sql, &[]).unwrap().into_iter().map(|r| r.get(0)).collect();
                    (name, rows)
                }).collect()
        }

        fn original_objects(conn: &mut postgres::Client) -> Vec<(i64, i64)> {
            conn.query(
                "SELECT oid::bigint,relfilenode::bigint FROM pg_class
        WHERE relnamespace=current_schema()::regnamespace ORDER BY oid",
                &[],
            )
            .unwrap()
            .into_iter()
            .map(|row| (row.get(0), row.get(1)))
            .collect()
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn institution_names_complete_in_place_and_reopen_read_only() {
            let sandbox = schema_fixture(true);
            prepare_name_columns(&sandbox.db);
            sandbox.db.with_client(|conn| {
                let rows = original_rows(conn);
                let objects = original_objects(conn);
                // 模块入口只核验，不能代替宿主改库。 / Module checks cannot change the schema in place of the host.
                assert!(Db::schema_ready(conn).is_err());
                assert_eq!(original_rows(conn), rows);
                assert_eq!(original_objects(conn), objects);
                Db::init_current_schema(conn)?;
                assert!(Db::schema_ready(conn)?);
                let (added, retained): (Vec<_>, Vec<_>) = original_rows(conn)
                    .into_iter().partition(|(table, _)| matches!(table.as_str(), "realname" | "localrole" | "localrolestate"));
                assert_eq!(retained, rows);
                assert_eq!(added.len(), 3);
                assert!(added.iter().all(|(_, rows)| rows.is_empty()));
                let original_objects_after = original_objects(conn);
                assert!(objects.iter().all(|object| original_objects_after.contains(object)), "禁止重建原表、分区或索引");
                let definitions = conn.query_one("SELECT
            (SELECT count(*) FROM pg_partition_tree('subject'::regclass) WHERE isleaf),
            count(*) FILTER (WHERE a.atttypid='text'::regtype AND NOT a.attnotnull AND NOT a.atthasdef)
            FROM pg_partition_tree('subject'::regclass) t JOIN pg_attribute a ON a.attrelid=t.relid
            WHERE a.attnum>0 AND NOT a.attisdropped
              AND a.attname IN ('full_name_zh','short_name_zh','full_name_en','short_name_en','registrar_cid')", &[])
                    .map_err(|e| e.to_string())?;
                assert_eq!(definitions.get::<_,i64>(0), 43);
                assert_eq!(definitions.get::<_,i64>(1), 44 * 5);
                let values: i64 = conn.query_one("SELECT count(*) FROM subject WHERE
            full_name_zh IS NOT NULL OR short_name_zh IS NOT NULL
            OR full_name_en IS NOT NULL OR short_name_en IS NOT NULL OR registrar_cid IS NOT NULL", &[])
                    .map_err(|e| e.to_string())?.get(0);
                assert_eq!(values, 0, "迁移新增的名称和登记机关列应为空");
                conn.batch_execute("BEGIN READ ONLY").map_err(|e| e.to_string())?;
                Db::init_current_schema(conn)?;
                conn.batch_execute("COMMIT").map_err(|e| e.to_string())?;
                Ok(())
            }).unwrap();
            let mut config = sandbox.config.clone();
            config.options(&format!("-c search_path={}", sandbox.schema));
            let mut reopened = config.connect(postgres::NoTls).unwrap();
            reopened.batch_execute("BEGIN READ ONLY").unwrap();
            assert!(Db::schema_ready(&mut reopened).unwrap());
            Db::init_current_schema(&mut reopened).unwrap();
            reopened.batch_execute("COMMIT").unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn concurrent_hosts_recheck_schema_under_lock() {
            for base in [false, true] {
                let sandbox = schema_fixture(base);
                if base { prepare_name_columns(&sandbox.db); }
                let mut config = sandbox.config.clone();
                config.options(&format!("-c search_path={}", sandbox.schema));
                let barrier = Arc::new(std::sync::Barrier::new(2));
                let workers: Vec<_> = (0..2).map(|_| {
                    let config = config.clone();
                    let barrier = barrier.clone();
                    std::thread::spawn(move || {
                        let mut conn = config.connect(postgres::NoTls).unwrap();
                        assert_eq!(Db::schema_state(&mut conn, SCHEMA_CHANGES).unwrap(), base.then_some(4));
                        barrier.wait();
                        Db::update_schema(&mut conn, SCHEMA_CHANGES).unwrap();
                        assert!(Db::schema_ready(&mut conn).unwrap());
                    })
                }).collect();
                for worker in workers { worker.join().unwrap(); }
                if base {
                    sandbox.db.with_client(|conn| {
                        let value: i64 = conn.query_one("SELECT last_value FROM sequence WHERE seq_key='synthetic'", &[])
                            .map_err(|e| e.to_string())?.get(0);
                        assert_eq!(value, 9);
                        Ok(())
                    }).unwrap();
                }
            }
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn institution_name_columns_and_format_roll_back_together() {
            let sandbox = schema_fixture(true);
            prepare_name_columns(&sandbox.db);
            sandbox.db.with_client(|conn| {
                let rows = original_rows(conn);
                let objects = original_objects(conn);
                let trigger = format!("namefailure{}", uuid::Uuid::new_v4().as_simple());
                // 仅对本测试schema的COMMENT注入失败，验证已执行ALTER也会整体回滚。 / Fail only this test schema's COMMENT to verify the preceding ALTER rolls back too.
                conn.batch_execute(&format!("CREATE FUNCTION failnames() RETURNS event_trigger LANGUAGE plpgsql AS $$
            BEGIN IF current_schema() = '{}' THEN RAISE EXCEPTION 'synthetic format write failure'; END IF; END $$;
            CREATE EVENT TRIGGER {trigger} ON ddl_command_start WHEN TAG IN ('COMMENT') EXECUTE FUNCTION failnames();", sandbox.schema))
                    .map_err(|e| e.to_string())?;
                let result = Db::init_current_schema(conn);
                conn.batch_execute(&format!("DROP EVENT TRIGGER {trigger}; DROP FUNCTION failnames();"))
                    .map_err(|e| e.to_string())?;
                assert!(result.unwrap_err().contains("synthetic format write failure"));
                assert_eq!(Db::schema_state(conn, SCHEMA_CHANGES)?, Some(4));
                assert_eq!(original_rows(conn), rows);
                assert_eq!(original_objects(conn), objects);
                let count: i64 = conn.query_one("SELECT count(*) FROM pg_attribute
            WHERE attrelid='subject'::regclass AND attnum>0 AND NOT attisdropped
              AND attname IN ('full_name_zh','short_name_zh','full_name_en','short_name_en')", &[])
                    .map_err(|e| e.to_string())?.get(0);
                assert_eq!(count, 0);
                Db::init_current_schema(conn)?;
                assert!(Db::schema_ready(conn)?);
                Ok(())
            }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn partial_institution_name_source_is_rejected_without_changes() {
            let sandbox = schema_fixture(true);
            prepare_name_columns(&sandbox.db);
            sandbox
                .db
                .with_client(|conn| {
                    // 维持204列但混入错误类型的目标列，不能仅凭版本和总数补库。 / Keep 204 columns but add a target column with the wrong type; version and totals alone must not permit completion.
                    conn.batch_execute(
                        "ALTER TABLE subject ADD COLUMN full_name_zh BIGINT, DROP COLUMN short_name",
                    )
                    .map_err(|e| e.to_string())?;
                    let rows = original_rows(conn);
                    let objects = original_objects(conn);
                    assert!(Db::init_current_schema(conn).is_err());
                    assert_eq!(original_rows(conn), rows);
                    assert_eq!(original_objects(conn), objects);
                    let format: String = conn
                        .query_one(
                            "SELECT obj_description(current_schema()::regnamespace,'pg_namespace')",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(format, "onchina:4");
                    Ok(())
                })
                .unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn personal_session_upgrade_expires_existing_tokens_and_keeps_institution_tokens() {
            let sandbox = schema_fixture(false);
            sandbox.db.with_client(|conn| {
                let before = SCHEMA_CHANGES.iter().position(|change| change.target.version == 8)
                    .expect("personal session migration");
                Db::update_schema(conn, &SCHEMA_CHANGES[..before])?;
                let personal_hash = "ab".repeat(32);
                let institution_hash = "cd".repeat(32);
                let wallet = format!("0x{}", "11".repeat(32));
                let genesis = format!("0x{}", "22".repeat(32));
                let personal = serde_json::json!({"kind":"personal","expiresAt":2_000_000_000_000i64,
                    "identity":{"cid":"synthetic","wallet":wallet,"mainWallet":wallet,
                        "genesisHash":genesis,"bindingRevision":"1"}});
                let institution = serde_json::json!({"accountId":wallet,"institutionCode":"CREG",
                    "candidateId":"synthetic","expiresAt":2_000_000_000_000i64,"lastActiveAt":1});
                conn.execute("INSERT INTO session(token_hash,payload_json) VALUES($1,$2),($3,$4)",
                    &[&personal_hash, &personal, &institution_hash, &institution])
                    .map_err(|error| error.to_string())?;
                // 只核对第 8 版；第 11 版清理旧机构会话有独立用例。 / Check version 8 here; a separate test covers version 11 retiring legacy institution sessions.
                Db::update_schema(conn, &SCHEMA_CHANGES[..=before])?;
                let saved = conn.query("SELECT token_hash,payload_json FROM session", &[])
                    .map_err(|error| error.to_string())?;
                assert_eq!(saved.len(), 1);
                assert_eq!(saved[0].get::<_, String>(0), institution_hash);
                assert_eq!(saved[0].get::<_, serde_json::Value>(1), institution);
                assert!(conn.execute("INSERT INTO session(token_hash,payload_json) VALUES($1,$2)",
                    &[&personal_hash, &personal]).is_err());
                Ok(())
            }).unwrap();
        }

        // 下一版与跨版都走正式通用执行器；合成变更仅存在于隔离用例。 / Synthetic future versions use the production executor only inside isolated tests.
        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn fresh_base_and_current_databases_share_all_pending_changes() {
            let mut changes = SCHEMA_CHANGES.to_vec();
            let current = *schema_target(SCHEMA_CHANGES);
            changes.push(SchemaChange {
                target: SchemaVersion { version: current.version + 1, ..current },
                sql: "ALTER TABLE subject RENAME COLUMN full_name TO display_name",
            });
            changes.push(SchemaChange {
                target: SchemaVersion { version: current.version + 2, columns: current.columns + 1, ..current },
                sql: "ALTER TABLE subject ADD COLUMN alternate_name TEXT",
            });
            let empty = schema_fixture(false);
            let previous = schema_fixture(true);
            let installed = IsolatedTestDb::new();
            prepare_name_columns(&previous.db);
            prepare_name_columns(&installed.db);
            let mut definitions = Vec::new();
            for sandbox in [&empty, &previous, &installed] {
                sandbox.db.with_client(|conn| {
                    let existing = !original_rows(conn).iter().all(|(_, rows)| rows.is_empty());
                    let objects = original_objects(conn);
                    Db::update_schema(conn, &changes)?;
                    assert_eq!(Db::schema_state(conn, &changes)?, Some(current.version + 2));
                    definitions.push(schema_definition(conn));
                    if existing {
                        let migrated = original_objects(conn);
                        assert!(objects.iter().all(|object| migrated.contains(object)));
                        let value: String = conn.query_one("SELECT display_name FROM subject WHERE cid_number='synthetic-public'", &[])
                            .map_err(|e| e.to_string())?.get(0);
                        assert_eq!(value, "保留机构全称");
                        let counter: i64 = conn.query_one("SELECT last_value FROM sequence WHERE seq_key='synthetic'", &[])
                            .map_err(|e| e.to_string())?.get(0);
                        assert_eq!(counter, 9);
                    }
                    conn.batch_execute("BEGIN READ ONLY").map_err(|e| e.to_string())?;
                    Db::update_schema(conn, &changes)?;
                    conn.batch_execute("COMMIT").map_err(|e| e.to_string())?;
                    Ok(())
                }).unwrap();
            }
            assert_eq!(definitions[0], definitions[1]);
            assert_eq!(definitions[0], definitions[2]);
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn missing_change_rolls_back_both_base_creation_and_existing_updates() {
            let mut changes = SCHEMA_CHANGES.to_vec();
            let current = *schema_target(SCHEMA_CHANGES);
            changes.push(SchemaChange {
                target: SchemaVersion { version: current.version + 2, columns: current.columns + 1, ..current },
                sql: "ALTER TABLE subject ADD COLUMN alternate_name TEXT",
            });
            for base in [false, true] {
                let sandbox = schema_fixture(base);
                if base { prepare_name_columns(&sandbox.db); }
                sandbox.db.with_client(|conn| {
                    let rows = original_rows(conn);
                    let objects = original_objects(conn);
                    assert!(Db::update_schema(conn, &changes).unwrap_err().contains("sequence is incomplete"));
                    assert_eq!(Db::schema_state(conn, &changes)?, base.then_some(4));
                    assert_eq!(original_rows(conn), rows);
                    assert_eq!(original_objects(conn), objects);
                    Ok(())
                }).unwrap();
            }
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn incorrect_target_rolls_back_every_pending_field_change() {
            let mut changes = SCHEMA_CHANGES.to_vec();
            let current = *schema_target(SCHEMA_CHANGES);
            changes.push(SchemaChange {
                target: SchemaVersion { version: current.version + 1, columns: current.columns + 2, ..current },
                sql: "ALTER TABLE subject ADD COLUMN alternate_name TEXT",
            });
            let sandbox = schema_fixture(true);
            prepare_name_columns(&sandbox.db);
            sandbox.db.with_client(|conn| {
                let rows = original_rows(conn);
                let objects = original_objects(conn);
                assert!(Db::update_schema(conn, &changes).unwrap_err().contains("change is incomplete"));
                assert_eq!(Db::schema_state(conn, &changes)?, Some(4));
                assert_eq!(original_rows(conn), rows);
                assert_eq!(original_objects(conn), objects);
                Ok(())
            }).unwrap();
        }

        #[cfg(unix)]
        #[test]
        fn archive_paths_preserve_spaces_quotes_and_owned_configuration_is_idempotent() {
            use crate::database_embedded::{archive_command, configure_postgresql_conf};
            struct Scratch(std::path::PathBuf);
            impl Drop for Scratch {
                fn drop(&mut self) {
                    let _ = std::fs::remove_dir_all(&self.0);
                }
            }
            let base = std::path::PathBuf::from(std::env::var("CITIZENCHAIN_WORK_DIR").unwrap())
                .join(format!("archive-{}", uuid::Uuid::new_v4()));
            let scratch = Scratch(base);
            std::fs::create_dir_all(&scratch.0).unwrap();
            let directory = scratch.0.join("archive with ' quote $HOME");
            let conf = scratch.0.join("postgresql.conf");
            std::fs::write(
                &conf,
                "max_connections = 37\narchive_command = 'old'\narchive_mode = on\n",
            )
            .unwrap();
            configure_postgresql_conf(&scratch.0, directory.to_str()).unwrap();
            let first = std::fs::read_to_string(&conf).unwrap();
            configure_postgresql_conf(&scratch.0, directory.to_str()).unwrap();
            assert_eq!(std::fs::read_to_string(&conf).unwrap(), first);
            assert!(first.contains("max_connections = 37"));
            assert_eq!(
                first
                    .lines()
                    .filter(|line| line.starts_with("archive_command ="))
                    .count(),
                1
            );
            assert!(!first.contains("'old'"));
            let input = scratch.0.join("input");
            std::fs::write(&input, "original").unwrap();
            let command = archive_command(directory.to_str().unwrap())
                .replace("%p", input.to_str().unwrap())
                .replace("%f", "segment");
            assert!(std::process::Command::new("/bin/sh")
                .args(["-c", &command])
                .status()
                .unwrap()
                .success());
            std::fs::write(&input, "changed").unwrap();
            assert!(!std::process::Command::new("/bin/sh")
                .args(["-c", &command])
                .status()
                .unwrap()
                .success());
            assert_eq!(
                std::fs::read_to_string(directory.join("segment")).unwrap(),
                "original"
            );
            configure_postgresql_conf(&scratch.0, None).unwrap();
            let disabled = std::fs::read_to_string(&conf).unwrap();
            assert!(disabled.contains("archive_mode = off"));
            assert!(!disabled
                .lines()
                .any(|line| line.starts_with("archive_command =")));
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn current_schema_is_exact_and_reopens_without_schema_writes() {
            let sandbox = IsolatedTestDb::new();
            sandbox.db.with_client(|conn| {
                    assert!(Db::schema_ready(conn)?);
                    // 只读事务内再次初始化必须只核验，不能执行CREATE或COMMENT。 / Re-initialization in the read-only transaction must only be verified, and CREATE or COMMENT cannot be executed.
                    conn.batch_execute("BEGIN READ ONLY").map_err(|e| e.to_string())?;
                    Db::init_current_schema(conn)?;
                    conn.batch_execute("ROLLBACK").map_err(|e| e.to_string())?;
                    // 直接核对PostgreSQL目录，覆盖逻辑表、列、显式索引和全部省分区。 / Check the PostgreSQL directory directly, covering logical tables, columns, explicit indexes and all provincial partitions.
                    let counts = conn.query_one(
                        "SELECT
                    (SELECT count(*) FROM pg_class c WHERE c.relnamespace=current_schema()::regnamespace AND c.relkind IN ('r','p') AND NOT c.relispartition),
                    (SELECT count(*) FROM pg_attribute a JOIN pg_class c ON c.oid=a.attrelid WHERE c.relnamespace=current_schema()::regnamespace AND c.relkind IN ('r','p') AND NOT c.relispartition AND a.attnum>0 AND NOT a.attisdropped),
                    (SELECT count(*) FROM pg_index i JOIN pg_class t ON t.oid=i.indrelid JOIN pg_class x ON x.oid=i.indexrelid WHERE t.relnamespace=current_schema()::regnamespace AND NOT t.relispartition AND NOT EXISTS(SELECT 1 FROM pg_constraint k WHERE k.conindid=x.oid)),
                    (SELECT count(*) FROM pg_class c WHERE c.relnamespace=current_schema()::regnamespace AND c.relkind='p'),
                    (SELECT count(*) FROM pg_class c WHERE c.relnamespace=current_schema()::regnamespace AND c.relispartition AND c.relkind='r')",
                        &[],
                    ).map_err(|e| e.to_string())?;
                    for (index,expected) in [33_i64,243,52,7,301].into_iter().enumerate() {
                        assert_eq!(counts.get::<_,i64>(index),expected);
                    }
                    for table in ["admin","member","replay","request","nonce","private"] {
                        let count:i64=conn.query_one("SELECT count(*) FROM pg_class WHERE relnamespace=current_schema()::regnamespace AND relname=$1", &[&table]).map_err(|e| e.to_string())?.get(0);
                        assert_eq!(count,0,"退役表不得重建: {table}");
                    }
                    let old_columns:i64=conn.query_one("SELECT count(*) FROM information_schema.columns WHERE table_schema=current_schema() AND ((table_name='subject' AND column_name IN ('issuer_cid','proposal_id')) OR (table_name='government' AND column_name IN ('home_province','home_city')) OR (table_name='sequence' AND column_name='next_seq'))", &[]).map_err(|e| e.to_string())?.get(0);
                    assert_eq!(old_columns,0);
                    for (table,expected) in [("challenge",1_i64),("grant",1),("login",1),("enrollment",1),("session",2),("result",2)] {
                        let count:i64=conn.query_one("SELECT count(*) FROM information_schema.columns WHERE table_schema=current_schema() AND table_name=$1", &[&table]).map_err(|e| e.to_string())?.get(0);
                        assert_eq!(count,expected,"{table}");
                    }
                    Ok(())
                }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn legacy_and_damaged_schema_are_rejected_without_repair_or_data_loss() {
            let sandbox = IsolatedTestDb::new();
            sandbox.db.with_client(|conn| {
                    conn.batch_execute("CREATE TABLE admin_sessions(legacy_value TEXT); INSERT INTO admin_sessions VALUES('synthetic retained record')").map_err(|e| e.to_string())?;
                    assert!(Db::init_current_schema(conn).is_err());
                    let value:String=conn.query_one("SELECT legacy_value FROM admin_sessions", &[]).map_err(|e| e.to_string())?.get(0);
                    assert_eq!(value,"synthetic retained record");
                    conn.batch_execute("DROP TABLE admin_sessions; ALTER TABLE subject RENAME COLUMN full_name TO legacy").map_err(|e| e.to_string())?;
                    assert!(Db::init_current_schema(conn).is_err());
                    let count:i64=conn.query_one("SELECT count(*) FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='subject' AND column_name='legacy'", &[]).map_err(|e| e.to_string())?.get(0);
                    assert_eq!(count,1);
                    Ok(())
                }).unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn old_format_is_rejected_without_changing_counter_or_schema() {
            let sandbox = IsolatedTestDb::new();
            sandbox
                .db
                .with_client(|conn| {
                    conn.execute(
                        "INSERT INTO sequence(seq_key,last_value) VALUES('synthetic',9)",
                        &[],
                    )
                    .map_err(|e| e.to_string())?;
                    let comment: String = conn
                        .query_one(
                            "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),'onchina:2')",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    conn.batch_execute(&comment).map_err(|e| e.to_string())?;
                    conn.batch_execute("BEGIN READ ONLY")
                        .map_err(|e| e.to_string())?;
                    assert!(Db::init_current_schema(conn).is_err());
                    conn.batch_execute("ROLLBACK").map_err(|e| e.to_string())?;
                    let value: i64 = conn
                        .query_one(
                            "SELECT last_value FROM sequence WHERE seq_key='synthetic'",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(value, 9);
                    let format: String = conn
                        .query_one(
                            "SELECT obj_description(current_schema()::regnamespace,'pg_namespace')",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(format, "onchina:2");
                    Ok(())
                })
                .unwrap();
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn private_subject_is_one_record_with_nullable_personality_and_atomic_constraints() {
            use crate::institutions::Institution;
            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            let cid = format!(
                "GZ018-SFGQ{}-000000001-2026",
                primitives::cid::number::checksum_char_m1("GZ018SFGQ0000000012026", false)
            );
            let mut inst: Institution = serde_json::from_value(serde_json::json!({
                "status":"ACTIVE","subjectProperty":"S","chainStatus":"ACTIVE_ON_CHAIN",
                "cidNumber":cid,"fullName":"测试公司","shortName":"测试",
                "category":"PRIVATE_INSTITUTION","p1":"1","provinceName":"贵州省",
                "cityName":"绥阳市","provinceCode":"GZ","cityCode":"018",
                "institutionCode":"SFGQ","privateType":"COMPANY","createdAt":chrono::Utc::now()
            }))
            .unwrap();
            // NULL、false、true均保持主体正本的实际读取语义。 / NULL, false and true all maintain the actual reading semantics of the original of the subject.
            for personality in [None, Some(false), Some(true)] {
                inst.has_legal_personality = personality;
                db.upsert_institution_row(&inst).unwrap();
                let actual = db.get_institution_with_accounts(&cid).unwrap().unwrap().0;
                assert_eq!(actual.private_type.as_deref(), Some("COMPANY"));
                assert_eq!(actual.has_legal_personality, personality);
            }
            // 每个失败都经过真实事务，身份索引和旧省主体不得被部分更新。 / Each failure goes through real affairs, and the identity index and the old provincial body shall not be partially updated.
            for case in 0..5 {
                let mut invalid = inst.clone();
                match case {
                    0 => invalid.private_type = Some("UNKNOWN".into()),
                    1 => invalid.partnership_kind = Some("UNKNOWN".into()),
                    2 => invalid.p1 = "2".into(),
                    3 => invalid.city_code = "000".into(),
                    _ => {
                        invalid.province_code = "GD".into();
                        invalid.city_code = String::new();
                    }
                }
                assert!(db.upsert_institution_row(&invalid).is_err(), "case={case}");
                let actual = db.get_institution_with_accounts(&cid).unwrap().unwrap().0;
                assert_eq!(actual.province_code, "GZ");
                assert_eq!(actual.city_code, "018");
                assert_eq!(actual.private_type.as_deref(), Some("COMPANY"));
                db.with_client(|conn| {
                    let province: String = conn
                        .query_one(
                            "SELECT province_code FROM identity WHERE cid_number=$1",
                            &[&cid],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(province, "GZ");
                    Ok(())
                })
                .unwrap();
            }
            // 未分类记录原本不写私权副表，不新增全部私权都必须分类的规则。 / Unclassified records did not originally write a private rights sub-list, and did not add the rule that all private rights must be classified.
            inst.private_type = None;
            inst.city_code = "000".into();
            db.upsert_institution_row(&inst).unwrap();
            assert!(db
                .get_institution_with_accounts(&cid)
                .unwrap()
                .unwrap()
                .0
                .private_type
                .is_none());
        }

        #[test]
        #[ignore = "由控制台交付本机onchina_test隔离数据库后执行"]
        fn private_maintenance_uses_subject_for_backup_and_cleanup() {
            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            let inst: crate::institutions::Institution = serde_json::from_value(serde_json::json!({
                "status":"ACTIVE","subjectProperty":"S","cidNumber":"synthetic-invalid-cid",
                "fullName":"维护测试","category":"PRIVATE_INSTITUTION","p1":"1",
                "provinceName":"贵州省","cityName":"绥阳市","provinceCode":"GZ",
                "cityCode":"018","institutionCode":"SFGQ","privateType":"COMPANY",
                "createdAt":chrono::Utc::now()
            }))
            .unwrap();
            db.upsert_institution_row(&inst).unwrap();
            // dry_run真实遍历动态清理清单并回滚，不能引用已退役副表。 / dry_run traverses the actual dynamic cleanup list and rolls back; it must not reference retired auxiliary tables.
            db.purge_legacy_cid_rows(true).unwrap();
            assert!(db
                .get_institution_with_accounts(&inst.cid_number)
                .unwrap()
                .is_some());
            let work = std::env::var("CITIZENCHAIN_WORK_DIR").expect("控制台必须提供本轮独立现场");
            let backup = std::path::Path::new(&work).join(format!("orphan-{}.sql", uuid::Uuid::new_v4()));
            let scope =
                std::collections::BTreeMap::from([("GZ".to_string(), vec![inst.cid_number.clone()])]);
            db.export_orphan_backup(&scope, backup.to_str().unwrap())
                .unwrap();
            let exported = std::fs::read_to_string(&backup).unwrap();
            std::fs::remove_file(backup).unwrap();
            assert!(exported.contains("TABLE=subject"));
            assert!(exported.contains(&inst.cid_number));
            assert!(!exported.contains("TABLE=private"));
            assert_eq!(
                db.delete_orphan_institutions_by_province("GZ", &[], &[inst.cid_number.clone()])
                    .unwrap(),
                1
            );
            assert!(db
                .get_institution_with_accounts(&inst.cid_number)
                .unwrap()
                .is_none());
        }
    };
}
