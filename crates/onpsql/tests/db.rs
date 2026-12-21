#![allow(clippy::expect_used, clippy::unwrap_used)]
use super::*;
use Pool as Db;

fn token_hash(token: &str) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(token.as_bytes()))
}

struct IsolatedTestDb {
    db: Db,
    config: postgres::Config,
    schema: String,
}

fn validate_test_database(config: &postgres::Config) -> Result<(), &'static str> {
    if !config
        .get_dbname()
        .is_some_and(|name| name.starts_with("onstate_test"))
    {
        return Err("仅允许隔离数据库");
    }
    if !config.get_hosts().iter().all(|host| match host {
        Host::Tcp(name) => matches!(name.as_str(), "localhost" | "127.0.0.1" | "::1"),
        #[cfg(unix)]
        Host::Unix(_) => true,
    }) || !config
        .get_hostaddrs()
        .iter()
        .all(|address| address.is_loopback())
    {
        return Err("测试目标必须位于本机");
    }
    Ok(())
}

impl IsolatedTestDb {
    fn new() -> Self {
        let mut sandbox = schema_fixture(false);
        let mut config = sandbox.config.clone();
        config.options(&format!("-c search_path={}", sandbox.schema));
        sandbox.db = Db::connect(config, true).unwrap();
        sandbox
    }
}

impl Drop for IsolatedTestDb {
    fn drop(&mut self) {
        let db = std::mem::replace(&mut self.db, Db::empty());
        drop(db);
        let mut control = self.config.connect(postgres::NoTls).unwrap();
        control
            .batch_execute(&format!("DROP SCHEMA {} CASCADE", self.schema))
            .unwrap();
    }
}

#[test]
fn tcp_database_hosts_require_every_host_to_be_local() {
    for value in [
        "user=citizenchain dbname=onstate",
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
    let config: postgres::Config = std::env::var("ONSTATE_TEST_DATABASE_URL")
        .unwrap()
        .parse()
        .unwrap();
    validate_test_database(&config).unwrap();
    let schema = format!("onstate_{}", uuid::Uuid::new_v4().as_simple());
    let mut admin = config.connect(postgres::NoTls).unwrap();
    admin
        .batch_execute(&format!("CREATE SCHEMA {schema}"))
        .unwrap();
    let mut sandbox = IsolatedTestDb {
        db: Db::empty(),
        config,
        schema,
    };
    let mut scoped = sandbox.config.clone();
    scoped.options(&format!("-c search_path={}", sandbox.schema));
    let mut conn = scoped.connect(postgres::NoTls).unwrap();
    if base {
        let mut tx = conn.transaction().unwrap();
        Db::init_base_schema(&mut tx).unwrap();
        Db::set_schema_version(&mut tx, 4).unwrap();
        tx.commit().unwrap();
        let columns: Vec<String> = conn
            .query(
                "SELECT c.relname || '|' || string_agg(
    a.attname || ':' || format_type(a.atttypid,a.atttypmod) || ':' || a.attnotnull::text || ':' ||
    COALESCE(pg_get_expr(d.adbin,d.adrelid),'-'), ',' ORDER BY a.attname)
    FROM pg_class c JOIN pg_attribute a ON a.attrelid=c.oid
    LEFT JOIN pg_attrdef d ON d.adrelid=c.oid AND d.adnum=a.attnum
    WHERE c.relnamespace=current_schema()::regnamespace AND c.relkind IN ('r','p')
      AND NOT c.relispartition AND a.attnum>0 AND NOT a.attisdropped
    GROUP BY c.relname ORDER BY c.relname",
                &[],
            )
            .unwrap()
            .into_iter()
            .map(|row| row.get(0))
            .collect();
        assert_eq!(
            columns,
            VERSION_FOUR_COLUMNS
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>(),
            "初始建表必须保持四版发布结构"
        );
    }
    sandbox.db = Db::from_test_connection(conn, scoped);
    sandbox
}

#[test]
#[ignore = "由控制台交付本机 onstate_test 隔离数据库后执行"]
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
                &[&token_hash(key), &session])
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
#[ignore = "由控制台交付本机 onstate_test 隔离数据库后执行"]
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn real_name_schema_creates_or_adopts_the_receipt_table_in_place() {
    let version_thirteen = SCHEMA_CHANGES
        .iter()
        .position(|change| change.target.version == REAL_NAME_SCHEMA_VERSION.version)
        .unwrap();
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn real_name_schema_rejects_a_mismatched_receipt_table() {
    let sandbox = schema_fixture(false);
    sandbox
        .db
        .with_client(|conn| {
            let version_thirteen = SCHEMA_CHANGES
                .iter()
                .position(|change| change.target.version == REAL_NAME_SCHEMA_VERSION.version)
                .unwrap();
            Db::update_schema(conn, &SCHEMA_CHANGES[..version_thirteen])?;
            conn.batch_execute(REAL_NAME_SCHEMA)
                .map_err(|e| e.to_string())?;
            conn.batch_execute("ALTER TABLE realname DROP CONSTRAINT realname_pkey")
                .map_err(|e| e.to_string())?;
            assert!(Db::init_current_schema(conn).is_err());
            assert_eq!(
                Db::schema_state(conn, &SCHEMA_CHANGES[..version_thirteen]).unwrap_err(),
                "onstate database format mismatch; explicit data operation required"
            );
            let version: String = Db::inspect_schema(conn)?.get(0);
            assert_eq!(version, "onstate:13");
            Ok(())
        })
        .unwrap();
}

#[test]
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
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
#[ignore = "由控制台交付本机 onstate_test 数据库后执行隔离 PostgreSQL 集成回归"]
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
        let token = token_hash("fixture-personal");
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
#[ignore = "由控制台交付本机 onstate_test 数据库后执行隔离 PostgreSQL 集成回归"]
fn registry_db_replaces_only_the_poisoned_connection() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .try_init();
    let mut sandbox = IsolatedTestDb::new();
    let db = &mut sandbox.db;
    let connection = |db: &Db, slot| {
        db.next_client_idx.store(slot, Ordering::Relaxed);
        db.with_client(|conn| {
            let row = conn
                .query_one("SELECT pg_backend_pid(), current_schema()::text", &[])
                .map_err(|error| postgres_error_text(&error))?;
            Ok((row.get::<_, i32>(0), row.get::<_, String>(1)))
        })
    };
    let first = connection(db, 0).unwrap();
    let second = connection(db, 1).unwrap();
    assert_ne!(first.0, second.0);
    assert_eq!(first.1, sandbox.schema);

    db.next_client_idx.store(0, Ordering::Relaxed);
    let error = db
        .with_client(|conn| {
            conn.batch_execute("SELECT 1 / 0")
                .map_err(|error| postgres_error_text(&error))
        })
        .unwrap_err();
    assert!(error.starts_with("22012"));
    assert_eq!(connection(db, 0).unwrap(), first);

    db.next_client_idx.store(0, Ordering::Relaxed);
    let executions = AtomicUsize::new(0);
    let error = db
        .with_client::<()>(|_| {
            executions.fetch_add(1, Ordering::Relaxed);
            panic!("隔离测试的持锁异常");
        })
        .unwrap_err();
    assert_eq!(error, "postgres worker thread panicked");
    assert_eq!(executions.load(Ordering::Relaxed), 1);
    assert!(db.clients.0[0].is_poisoned());
    assert_eq!(connection(db, 1).unwrap(), second);

    let config = Arc::clone(&db.config);
    let mut unavailable = (*config).clone();
    unavailable.dbname(&format!("{}_missing", sandbox.schema));
    db.config = Arc::new(unavailable);
    assert_eq!(
        connection(db, 0).unwrap_err(),
        "postgres client reconnect failed"
    );
    assert!(db.clients.0[0].is_poisoned());
    assert_eq!(connection(db, 1).unwrap(), second);

    db.config = config;
    let restored = connection(db, 0).unwrap();
    assert_ne!(restored.0, first.0);
    assert_eq!(restored.1, first.1);
    assert!(!db.clients.0[0].is_poisoned());
    assert_eq!(connection(db, 0).unwrap(), restored);
    assert_eq!(connection(db, 1).unwrap(), second);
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
    let schema: String = conn
        .query_one("SELECT current_schema()", &[])
        .unwrap()
        .get(0);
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn concurrent_hosts_recheck_schema_under_lock() {
    for base in [false, true] {
        let sandbox = schema_fixture(base);
        if base {
            prepare_name_columns(&sandbox.db);
        }
        let mut config = sandbox.config.clone();
        config.options(&format!("-c search_path={}", sandbox.schema));
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let config = config.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let mut conn = config.connect(postgres::NoTls).unwrap();
                    assert_eq!(
                        Db::schema_state(&mut conn, SCHEMA_CHANGES).unwrap(),
                        base.then_some(4)
                    );
                    barrier.wait();
                    Db::update_schema(&mut conn, SCHEMA_CHANGES).unwrap();
                    assert!(Db::schema_ready(&mut conn).unwrap());
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        if base {
            sandbox
                .db
                .with_client(|conn| {
                    let value: i64 = conn
                        .query_one(
                            "SELECT last_value FROM sequence WHERE seq_key='synthetic'",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(value, 9);
                    Ok(())
                })
                .unwrap();
        }
    }
}

#[test]
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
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
            assert_eq!(format, "onstate:4");
            Ok(())
        })
        .unwrap();
}

#[test]
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn personal_session_upgrade_expires_existing_tokens_and_keeps_institution_tokens() {
    let sandbox = schema_fixture(false);
    sandbox
        .db
        .with_client(|conn| {
            let before = SCHEMA_CHANGES
                .iter()
                .position(|change| change.target.version == 8)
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
            conn.execute(
                "INSERT INTO session(token_hash,payload_json) VALUES($1,$2),($3,$4)",
                &[&personal_hash, &personal, &institution_hash, &institution],
            )
            .map_err(|error| error.to_string())?;
            // 只核对第 8 版；第 11 版清理旧机构会话有独立用例。 / Check version 8 here; a separate test covers version 11 retiring legacy institution sessions.
            Db::update_schema(conn, &SCHEMA_CHANGES[..=before])?;
            let saved = conn
                .query("SELECT token_hash,payload_json FROM session", &[])
                .map_err(|error| error.to_string())?;
            assert_eq!(saved.len(), 1);
            assert_eq!(saved[0].get::<_, String>(0), institution_hash);
            assert_eq!(saved[0].get::<_, serde_json::Value>(1), institution);
            assert!(conn
                .execute(
                    "INSERT INTO session(token_hash,payload_json) VALUES($1,$2)",
                    &[&personal_hash, &personal]
                )
                .is_err());
            Ok(())
        })
        .unwrap();
}

// 下一版与跨版都走正式通用执行器；合成变更仅存在于隔离用例。 / Synthetic future versions use the production executor only inside isolated tests.
#[test]
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn fresh_base_and_current_databases_share_all_pending_changes() {
    let mut changes = SCHEMA_CHANGES.to_vec();
    let current = *schema_target(SCHEMA_CHANGES);
    changes.push(SchemaChange {
        target: SchemaVersion {
            version: current.version + 1,
            ..current
        },
        sql: "ALTER TABLE subject RENAME COLUMN full_name TO display_name",
    });
    changes.push(SchemaChange {
        target: SchemaVersion {
            version: current.version + 2,
            columns: current.columns + 1,
            ..current
        },
        sql: "ALTER TABLE subject ADD COLUMN alternate_name TEXT",
    });
    let empty = schema_fixture(false);
    let previous = schema_fixture(true);
    let installed = IsolatedTestDb::new();
    prepare_name_columns(&previous.db);
    prepare_name_columns(&installed.db);
    let mut definitions = Vec::new();
    for sandbox in [&empty, &previous, &installed] {
        sandbox
            .db
            .with_client(|conn| {
                let existing = !original_rows(conn).iter().all(|(_, rows)| rows.is_empty());
                let objects = original_objects(conn);
                Db::update_schema(conn, &changes)?;
                assert_eq!(Db::schema_state(conn, &changes)?, Some(current.version + 2));
                definitions.push(schema_definition(conn));
                if existing {
                    let migrated = original_objects(conn);
                    assert!(objects.iter().all(|object| migrated.contains(object)));
                    let value: String = conn
                        .query_one(
                            "SELECT display_name FROM subject WHERE cid_number='synthetic-public'",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(value, "保留机构全称");
                    let counter: i64 = conn
                        .query_one(
                            "SELECT last_value FROM sequence WHERE seq_key='synthetic'",
                            &[],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(counter, 9);
                }
                conn.batch_execute("BEGIN READ ONLY")
                    .map_err(|e| e.to_string())?;
                Db::update_schema(conn, &changes)?;
                conn.batch_execute("COMMIT").map_err(|e| e.to_string())?;
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(definitions[0], definitions[1]);
    assert_eq!(definitions[0], definitions[2]);
}

#[test]
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn missing_change_rolls_back_both_base_creation_and_existing_updates() {
    let mut changes = SCHEMA_CHANGES.to_vec();
    let current = *schema_target(SCHEMA_CHANGES);
    changes.push(SchemaChange {
        target: SchemaVersion {
            version: current.version + 2,
            columns: current.columns + 1,
            ..current
        },
        sql: "ALTER TABLE subject ADD COLUMN alternate_name TEXT",
    });
    for base in [false, true] {
        let sandbox = schema_fixture(base);
        if base {
            prepare_name_columns(&sandbox.db);
        }
        sandbox
            .db
            .with_client(|conn| {
                let rows = original_rows(conn);
                let objects = original_objects(conn);
                assert!(Db::update_schema(conn, &changes)
                    .unwrap_err()
                    .contains("sequence is incomplete"));
                assert_eq!(Db::schema_state(conn, &changes)?, base.then_some(4));
                assert_eq!(original_rows(conn), rows);
                assert_eq!(original_objects(conn), objects);
                Ok(())
            })
            .unwrap();
    }
}

#[test]
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn incorrect_target_rolls_back_every_pending_field_change() {
    let mut changes = SCHEMA_CHANGES.to_vec();
    let current = *schema_target(SCHEMA_CHANGES);
    changes.push(SchemaChange {
        target: SchemaVersion {
            version: current.version + 1,
            columns: current.columns + 2,
            ..current
        },
        sql: "ALTER TABLE subject ADD COLUMN alternate_name TEXT",
    });
    let sandbox = schema_fixture(true);
    prepare_name_columns(&sandbox.db);
    sandbox
        .db
        .with_client(|conn| {
            let rows = original_rows(conn);
            let objects = original_objects(conn);
            assert!(Db::update_schema(conn, &changes)
                .unwrap_err()
                .contains("change is incomplete"));
            assert_eq!(Db::schema_state(conn, &changes)?, Some(4));
            assert_eq!(original_rows(conn), rows);
            assert_eq!(original_objects(conn), objects);
            Ok(())
        })
        .unwrap();
}

#[cfg(unix)]
#[test]
fn archive_paths_preserve_spaces_quotes_and_owned_configuration_is_idempotent() {
    use crate::db::embedded::{archive_command, configure_postgresql_conf};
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
fn private_passkey_scope_migrates_without_losing_records() {
    let public = "18446744073709551616";
    let private = format!("https://private.crcfrcn.com:{public}");
    let wrong_origin = format!("https://other.crcfrcn.com:{public}");
    let account = format!("0x{}", "11".repeat(32));
    let inserts = [
        ("credential", "INSERT INTO credential(credential_id,person_cid,wallet_epoch,account_id,passkey_data) VALUES($1,'person',$2,$3,'{}')"),
        ("ceremony", "INSERT INTO ceremony(ceremony_id,person_cid,wallet_epoch,account_id,institution_cid,record_kind,state_data,expires_at) VALUES($1,'person',$2,$3,'institution','REG','{}',now())"),
        ("assertion", "INSERT INTO assertion(assertion_id,person_cid,wallet_epoch,account_id,institution_cid,expires_at) VALUES($1,'person',$2,$3,'institution',now())"),
    ];
    for upgrade in [true, false] {
        let sandbox = schema_fixture(false);
        sandbox.db.with_client(|conn| {
            if upgrade {
                Db::update_schema(conn, &SCHEMA_CHANGES[..SCHEMA_CHANGES.len() - 1])?;
                for (_, sql) in inserts {
                    conn.execute(sql, &[&"existing", &public, &account]).map_err(|e| e.to_string())?;
                    let error = conn.execute(sql, &[&"private", &private, &account]).unwrap_err();
                    assert_eq!(error.code(), Some(&postgres::error::SqlState::CHECK_VIOLATION));
                }
            }
            Db::init_current_schema(conn)?;
            for (table, sql) in inserts {
                conn.execute(sql, &[&"private", &private, &account]).map_err(|e| e.to_string())?;
                let rows = conn.query(&format!("SELECT wallet_epoch FROM {table} ORDER BY wallet_epoch"), &[])
                    .map_err(|e| e.to_string())?;
                let epochs: Vec<String> = rows.iter().map(|r| r.get(0)).collect();
                let expected = if upgrade { vec![public, private.as_str()] } else { vec![private.as_str()] };
                assert_eq!(epochs, expected);
                for bad in [&wrong_origin, "garbage"] {
                    let error = conn.execute(sql, &[&"bad", &bad, &account]).unwrap_err();
                    assert_eq!(error.code(), Some(&postgres::error::SqlState::CHECK_VIOLATION));
                }
            }
            Ok(())
        }).unwrap();
    }
}

#[test]
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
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
#[ignore = "由控制台交付本机onstate_test隔离数据库后执行"]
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
                    "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),'onstate:2')",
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
            assert_eq!(format, "onstate:2");
            Ok(())
        })
        .unwrap();
}
