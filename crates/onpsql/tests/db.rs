#![allow(clippy::expect_used, clippy::unwrap_used)]
use super::*;
use Pool as Db;

struct IsolatedTestDb {
    db: Db,
    config: postgres::Config,
    schema: String,
}

fn validate_test_database(config: &postgres::Config) -> Result<(), &'static str> {
    if !config
        .get_dbname()
        .is_some_and(|name| name.starts_with("onpsql_test"))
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
        "user=citizenchain dbname=postgres",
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

fn schema_fixture(base: bool) -> IsolatedTestDb {
    let config: postgres::Config = std::env::var("ONPSQL_TEST_DATABASE_URL")
        .unwrap()
        .parse()
        .unwrap();
    validate_test_database(&config).unwrap();
    let schema = format!("onpsql_{}", uuid::Uuid::new_v4().as_simple());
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
    let conn = scoped.connect(postgres::NoTls).unwrap();
    sandbox.db = Db::from_test_connection(conn, scoped);
    if base { sandbox.db.with_client(Db::init_current_schema).unwrap(); }
    sandbox
}

#[test]
fn module_table_golden() {
    use crate::institution::Application::*;
    let names = |module| Db::tables(Some(module)).unwrap().into_iter().map(|(name,_)|name).collect::<Vec<_>>();
    assert_eq!(names(Personal), ["login","result","enrollment","session"]);
    assert_eq!(names(CitizenPay), ["payreceipt","paycursor"]);
    for app in [Public, Private, Judicial, Legislation] {
        let actual = names(app);
        assert_eq!(actual.len(), 22);
        assert!(actual.contains(&"signing") && actual.contains(&"credential"));
        assert!(!actual.contains(&"passport") && !actual.contains(&"payreceipt") && !actual.contains(&"filecleanup"));
    }
    assert_eq!(names(Registry).len(), 33);
    assert!(names(Registry).contains(&"filecleanup"));
    assert!(names(Registry).contains(&"tradeproof"));
    assert!(!names(Private).contains(&"tradeproof"));
    let mut expected = names(Public);
    expected.push("appointment");
    assert_eq!(names(Courtyard), expected);
    assert!(names(Registry).contains(&"appointment"));
    assert!(Db::tables(Some(Offbank)).is_err());
    assert!(Db::tables(Some(Food)).is_err());
}

#[test]
#[ignore = "需要独占的 PostgreSQL 测试库"]
fn registry_appointments_upgrade_scopes_records_and_keeps_first_submission() {
    use crate::institution::{Application::Registry, appointment};
    let sandbox = schema_fixture(false);
    sandbox.db.with_client(|conn| {
        Db::init_module(conn, Some(Registry))?;
        conn.batch_execute("DROP TABLE appointment;
            INSERT INTO identity(cid_number,record_kind,province_code) VALUES('existing','PUBLIC','GD');")
            .map_err(|error| error.to_string())?;
        let stamp: String = conn.query_one(
            "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),'registry:5')", &[],
        ).map_err(|error| error.to_string())?.get(0);
        conn.batch_execute(&stamp).map_err(|error| error.to_string())?;
        Db::init_module(conn, Some(Registry))?;
        assert!(Db::ready_at(conn, Some(Registry), 6)?);
        assert!(conn.query_one("SELECT EXISTS(SELECT 1 FROM identity WHERE cid_number='existing')", &[])
            .map_err(|error| error.to_string())?.get::<_, bool>(0));
        let own = serde_json::json!({"cidNumber":"own","change":{"kind":"administrator"}});
        let other = serde_json::json!({"cidNumber":"other","change":{"kind":"administrator"}});
        let first = serde_json::json!([{"personCid":"one"}]);
        let second = serde_json::json!([{"personCid":"one"},{"personCid":"two"}]);
        assert!(appointment::save(conn, "record", &own, &first, None)?);
        assert!(appointment::save(conn, "foreign", &other, &first, None)?);
        assert!(!appointment::save(conn, "record", &other, &second, None)?);
        assert!(!appointment::save(conn, "record", &own, &serde_json::json!([]), None)?);
        assert!(appointment::find_for_target(conn, "other", "record")?.is_none());
        assert_eq!(appointment::list_for_target(conn, "own", 0)?[0].id, "record");
        assert!(appointment::list_for_target(conn, "own", 1)?.is_empty());
        assert!(appointment::save(conn, "record", &own, &second, Some("first"))?);
        assert!(!appointment::save(conn, "record", &own, &second, Some("later"))?);
        assert!(appointment::matches_submission(conn, "record", "first", &own, &second)?);
        assert!(!appointment::matches_submission(conn, "record", "later", &own, &second)?);
        let mut tx = conn.transaction().map_err(|error| error.to_string())?;
        assert!(!appointment::complete(&mut tx, "record", "later", "hash", 1)?);
        assert!(appointment::complete(&mut tx, "record", "first", "hash", 1)?);
        tx.commit().map_err(|error| error.to_string())?;
        assert_eq!(appointment::find_for_target(conn, "own", "record")?.unwrap().record.receipt_block, Some(1));
        assert!(!appointment::record_failure(conn, "record", "first", "failed")?);
        assert!(appointment::save(conn, "failure", &own, &first, Some("failed-request"))?);
        assert!(appointment::record_failure(conn, "failure", "failed-request", "failed")?);
        assert_eq!(appointment::find_for_target(conn, "own", "failure")?.unwrap().failure_reason.as_deref(), Some("failed"));
        Db::init_module(conn, Some(Registry))?;
        assert!(appointment::find_for_target(conn, "own", "record")?.is_some());
        Ok(())
    }).unwrap();
}

#[test]
#[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
fn registry_db_discards_failed_lease_without_replaying_the_operation() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut sandbox = IsolatedTestDb::new();
    let db = &mut sandbox.db;
    let connection = |db: &Db| db.with_client(|conn| {
        let row = conn.query_one("SELECT pg_backend_pid(), current_schema()::text", &[])
            .map_err(|error| postgres_error_text(&error))?;
        Ok((row.get::<_, i32>(0), row.get::<_, String>(1)))
    });
    let first = connection(db).unwrap();
    assert_eq!(first.1, sandbox.schema);
    assert_eq!(db.clients.state.lock().unwrap().idle.len(), 1);

    let error = db.with_client(|conn| conn.batch_execute("SELECT 1 / 0")
        .map_err(|error| postgres_error_text(&error))).unwrap_err();
    assert!(error.starts_with("22012"));
    assert_eq!(connection(db).unwrap(), first);

    let executions = AtomicUsize::new(0);
    let error = db.with_client::<()>(|_| {
        executions.fetch_add(1, Ordering::Relaxed);
        panic!("隔离测试的持锁异常");
    }).unwrap_err();
    assert_eq!(error, "postgres worker thread panicked");
    assert_eq!(executions.load(Ordering::Relaxed), 1);
    assert!(db.clients.state.lock().unwrap().idle.is_empty());

    let config = db.config.clone();
    let mut unavailable = (**config.as_ref().unwrap()).clone();
    unavailable.dbname(&format!("{}_missing", sandbox.schema));
    db.config = Some(Arc::new(unavailable));
    assert!(connection(db).unwrap_err().contains("3D000"));
    assert_eq!(db.clients.state.lock().unwrap().borrowed, 0);

    db.config = config;
    let restored = connection(db).unwrap();
    assert_ne!(restored.0, first.0);
    assert_eq!(restored.1, first.1);
    assert_eq!(connection(db).unwrap(), restored);
}

#[test]
#[ignore = "由控制台交付本机onpsql_test隔离数据库后执行"]
fn concurrent_hosts_recheck_schema_under_lock() {
    for base in [false, true] {
        let sandbox = schema_fixture(base);
        if base {
            sandbox.db.with_client(|conn| conn.batch_execute("INSERT INTO sequence VALUES ('synthetic',9)").map_err(|e|e.to_string())).unwrap();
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
                        Db::schema_ready(&mut conn).unwrap(),
                        base
                    );
                    barrier.wait();
                    Db::init_current_schema(&mut conn).unwrap();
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
#[ignore = "由控制台交付本机onpsql_test隔离数据库后执行"]
fn current_schema_is_exact_and_reopens_without_schema_writes() {
    let sandbox = IsolatedTestDb::new();
    sandbox.db.with_client(|conn| {
            assert!(Db::schema_ready(conn)?);
            // 只读事务内再次初始化必须只核验，不能执行CREATE或COMMENT。 / Re-initialization in the read-only transaction must only be verified, and CREATE or COMMENT cannot be executed.
            conn.batch_execute("BEGIN READ ONLY").map_err(|e| e.to_string())?;
            Db::init_current_schema(conn)?;
            conn.batch_execute("ROLLBACK").map_err(|e| e.to_string())?;
            assert_eq!(Db::inspect_schema(conn)?.get::<_,String>(0), "fixture:5");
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
            for (index,expected) in [35_i64,258,53,7,301].into_iter().enumerate() {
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
#[ignore = "由控制台交付本机onpsql_test隔离数据库后执行"]
fn old_photo_address_is_converted_atomically_without_changing_contents() {
    use crate::institution::Application;
    for module in [None, Some(Application::Registry), Some(Application::Private)] {
        let sandbox = schema_fixture(false);
        sandbox.db.with_client(|conn| {
            Db::init_module(conn, module)?;
            let old = "/api/institutions/legal-representative/photo/12345678-1234-1234-1234-123456789abc";
            let new = "/api/node/institutions/legal-representative/photo/12345678-1234-1234-1234-123456789abc";
            let current = "/api/node/institutions/legal-representative/photo/12345678-1234-1234-1234-123456789abd";
            let photo: &[u8] = b"photo-fixture";
            for path in [old, current] {
                conn.execute("INSERT INTO photo(file_path,file_name,mime_type,file_data,uploader_account)
                    VALUES($1,'fixture.png','image/png',$2,'fixture')", &[&path, &photo]).map_err(|e| e.to_string())?;
            }
            let registry_schema = matches!(module, None | Some(Application::Registry));
            if registry_schema {
                conn.batch_execute("DROP TABLE tradeproof, filecleanup").map_err(|error| error.to_string())?;
            }
            if matches!(module, Some(Application::Registry)) {
                conn.batch_execute("DROP TABLE appointment").map_err(|error| error.to_string())?;
            }
            let stamp = format!("{}:1", module.map_or("fixture", |app| app.module()));
            let comment: String = conn.query_one("SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),$1::text)", &[&stamp])
                .map_err(|e| e.to_string())?.get(0);
            conn.batch_execute(&comment).map_err(|e| e.to_string())?;
            Db::init_module(conn, module)?;
            Db::init_module(conn, module)?;
            let version = match module { Some(Application::Registry) => 6, None => 5, _ => 2 };
            assert!(Db::ready_at(conn, module, version)?);
            let rows = conn.query("SELECT file_path,file_data FROM photo ORDER BY file_path", &[]).map_err(|e| e.to_string())?;
            assert_eq!(rows.len(), 2);
            for (row, path) in rows.iter().zip([new, current]) {
                assert_eq!(row.get::<_, String>(0), path);
                assert_eq!(row.get::<_, Vec<u8>>(1), photo);
            }
            Ok(())
        }).unwrap();
    }
}

#[test]
#[ignore = "需要独占的 PostgreSQL 测试库"]
fn trade_name_proof_upgrade_preserves_existing_registry_archives() {
    use crate::institution::Application::Registry;
    let sandbox = schema_fixture(false);
    sandbox.db.with_client(|conn| {
        Db::init_module(conn, Some(Registry))?;
        conn.batch_execute("DROP TABLE tradeproof, filecleanup, appointment").map_err(|e| e.to_string())?;
        let stamp: String = conn.query_one(
            "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),'registry:2')", &[],
        ).map_err(|e| e.to_string())?.get(0);
        conn.batch_execute(&stamp).map_err(|e| e.to_string())?;
        let bytes: &[u8] = b"old fixture";
        conn.execute("INSERT INTO photo(file_path,file_name,mime_type,file_data,uploader_account)
            VALUES('fixture','fixture.png','image/png',$1,'fixture')", &[&bytes]).map_err(|e| e.to_string())?;
        Db::init_module(conn, Some(Registry))?;
        assert!(Db::ready_at(conn, Some(Registry), 6)?);
        conn.batch_execute("DROP TABLE filecleanup, appointment; ALTER TABLE tradeproof ADD COLUMN reviewed_at TIMESTAMPTZ")
            .map_err(|e| e.to_string())?;
        let stamp: String = conn.query_one(
            "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),'registry:3')", &[],
        ).map_err(|e| e.to_string())?.get(0);
        conn.batch_execute(&stamp).map_err(|e| e.to_string())?;
        conn.execute("INSERT INTO tradeproof(proof_id,registry_cid,uploader_account,trade_name,holder_hash,
            file_digest,file_name,file_data,target_cid,institution_cid,reviewed_at)
            VALUES('proof','registry','officer','商号',$1,$1,'fixture.pdf',$2,'institution','institution',now())",
            &[&&[0u8; 32][..], &bytes]).map_err(|e| e.to_string())?;
        Db::init_module(conn, Some(Registry))?;
        assert!(Db::ready_at(conn, Some(Registry), 6)?);
        let archived: Vec<u8> = conn.query_one("SELECT file_data FROM tradeproof WHERE institution_cid='institution'", &[])
            .map_err(|e| e.to_string())?.get(0);
        assert_eq!(archived, bytes);
        let review_column: bool = conn.query_one(
            "SELECT EXISTS(SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema()
             AND table_name='tradeproof' AND column_name='reviewed_at')", &[],
        ).map_err(|e| e.to_string())?.get(0);
        assert!(!review_column);
        let actual: Vec<u8> = conn.query_one("SELECT file_data FROM photo WHERE file_path='fixture'", &[])
            .map_err(|e| e.to_string())?.get(0);
        assert_eq!(actual, bytes);
        Ok(())
    }).unwrap();
}

#[test]
#[ignore = "由控制台交付本机onpsql_test隔离数据库后执行"]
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
#[ignore = "由控制台交付本机onpsql_test隔离数据库后执行"]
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
                    "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),'module:2')",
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
            assert_eq!(format, "module:2");
            Ok(())
        })
        .unwrap();
}

#[test]
#[ignore = "由控制台交付本机 onpsql_test 隔离数据库后执行"]
fn citizenpay_receipt_replay_is_exact_and_only_verified_rows_are_listed() {
    use sql::receipts::{LIST_SELECT, RECORD_BLOCK_INSERT, RECORD_BLOCK_SELECT};
    let sandbox = IsolatedTestDb::new();
    sandbox.db.with_client(|conn| {
        let mut tx = conn.transaction().unwrap();
        tx.query_one(RECORD_BLOCK_SELECT, &[&"chain"]).unwrap();
        let data = serde_json::json!({"payer":"wallet","amount":"500","eventIndex":7});
        tx.execute("INSERT INTO payreceipt(chain_genesis,owner_cid,payment_id,recipient_account,block_height,block_hash,receipt_data)
            VALUES ('chain','owner','receipt','account',20,'block',$1),('chain','owner','unverified','account',20,'block',$1)", &[&data]).unwrap();
        let list = |tx: &mut postgres::Transaction<'_>, cid: &str, account: &str| {
            tx.query(LIST_SELECT, &[&"chain", &cid, &20i64, &None::<i64>, &None::<String>,
                &account, &"", &10i64]).unwrap()
        };
        assert!(list(&mut tx, "owner", "account").is_empty());
        let mut store = |cid: &str, address: &str, height: i64, hash: &str, body: &serde_json::Value| {
            tx.execute(RECORD_BLOCK_INSERT, &[&"chain", &cid, &"receipt", &address, &height, &hash, &body]).unwrap()
        };
        for _ in 0..2 { assert_eq!(store("owner", "account", 20, "block", &data), 1); }
        assert_eq!(store("other", "account", 20, "block", &data), 0);
        assert_eq!(store("owner", "other", 20, "block", &data), 0);
        assert_eq!(store("owner", "account", 21, "block", &data), 0);
        assert_eq!(store("owner", "account", 20, "fork", &data), 0);
        for (field, value) in [("amount", serde_json::json!("501")), ("eventIndex", serde_json::json!(8)),
            ("payer", serde_json::json!("other"))] {
            let mut changed = data.clone();
            changed[field] = value;
            assert_eq!(store("owner", "account", 20, "block", &changed), 0);
        }
        let rows = list(&mut tx, "owner", "account");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get::<_, serde_json::Value>("receipt_data"), data);
        assert!(list(&mut tx, "other", "account").is_empty());
        assert!(list(&mut tx, "owner", "other").is_empty());
        tx.rollback().unwrap();
        Ok(())
    }).unwrap();
}

#[test]
#[ignore = "由控制台交付独占的 onpsql_test 数据库"]
fn citizenpay_module_schema_golden_reopens_without_replacing_objects() {
    use crate::institution::Application::CitizenPay;
    let sandbox = schema_fixture(false);
    sandbox.db.with_client(|conn| {
        let schema = Some(CitizenPay);
        Db::init_module(conn, schema)?;
        assert!(Db::ready_at(conn, schema, 1)?);
        let snapshot = |c: &mut postgres::Client| {
            c.query("SELECT relname,oid::bigint FROM pg_class WHERE relnamespace=current_schema()::regnamespace
                AND relkind IN ('r','i') ORDER BY relname COLLATE \"C\"", &[]).unwrap()
                .iter().map(|row| (row.get::<_,String>(0),row.get::<_,i64>(1))).collect::<Vec<_>>()
        };
        let before = snapshot(conn);
        assert_eq!(before.iter().map(|v|v.0.as_str()).collect::<Vec<_>>(),
            ["bypayreceipt","paycursor","paycursor_pkey","payreceipt","payreceipt_pkey"]);
        let stamp: String = conn.query_one("SELECT obj_description(current_schema()::regnamespace,'pg_namespace')", &[]).unwrap().get(0);
        assert_eq!(stamp, "citizenpay:1");
        let fields = conn.query("SELECT table_name, string_agg(column_name,',' ORDER BY ordinal_position)
            FROM information_schema.columns WHERE table_schema=current_schema() GROUP BY table_name ORDER BY table_name", &[]).unwrap();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].get::<_, String>(1), "chain_genesis,block_height,block_hash,index_version");
        assert_eq!(fields[1].get::<_, String>(1), "chain_genesis,owner_cid,payment_id,recipient_account,block_height,block_hash,receipt_data");
        Db::init_module(conn, schema)?;
        assert_eq!(snapshot(conn), before);
        Ok(())
    }).unwrap();
}

#[test]
#[ignore = "child entry point for the embedded connection limit integration test"]
fn cluster_budget_child() {
    use std::io::{BufRead, Write};
    let port = std::env::var("ONPSQL_INSTANCE_PORT").unwrap();
    let config = format!("host=127.0.0.1 port={port} user=postgres dbname=postgres").parse().unwrap();
    let conn = connect(&config, ConnectionClass::Business).unwrap();
    println!("postgres-slot-held");
    std::io::stdout().flush().unwrap();
    let _ = std::io::stdin().lock().lines().next();
    drop(conn);
}

#[test]
#[ignore = "uses an isolated instance started with ONPSQL_TEST_PG_BIN"]
fn business_capacity_leaves_real_health_connections_and_recovers_child_slot() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let root = Scratch(std::env::temp_dir().canonicalize().unwrap().join(format!("onpsql-capacity-{}", uuid::Uuid::new_v4())));
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let cluster = crate::Cluster::start(embedded::Config {
        bin: std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap().into(),
        data: root.0.join("pgdata"),
        archive: None,
        port,
    }).unwrap();
    let url = cluster.maintenance_url();
    let config = url.parse::<postgres::Config>().unwrap();
    let store = crate::Store::open(&url).unwrap();
    let pool = Pool::new(config.clone(), None, None, None).unwrap();
    assert!(pool.clients.state.lock().unwrap().idle.is_empty());
    let pid = |conn: &mut postgres::Client| Ok(conn.query_one("SELECT pg_backend_pid()", &[])
        .map_err(|e| postgres_error_text(&e))?.get::<_, i32>(0));
    let first = pool.with_client(pid).unwrap();
    assert_eq!(pool.with_client(pid).unwrap(), first);
    assert_eq!(pool.clients.state.lock().unwrap().idle.len(), 1);
    pool.clients.state.lock().unwrap().idle[0].since = Instant::now() - IDLE_TIMEOUT;
    reap_idle(IDLE_TIMEOUT);
    assert!(pool.clients.state.lock().unwrap().idle.is_empty());
    assert_ne!(pool.with_client(pid).unwrap(), first);
    drop(pool);

    let mut child = Child(Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--nocapture", "cluster_budget_child"])
        .env("ONPSQL_INSTANCE_DIR", cluster.data_dir())
        .env("ONPSQL_INSTANCE_PORT", port.to_string())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap());
    let activated = BufReader::new(child.0.stdout.take().unwrap()).lines()
        .any(|line| line.unwrap() == "postgres-slot-held");
    assert!(activated, "child did not obtain its PostgreSQL slot");
    let clients: Vec<_> = (0..79).map(|_| connect(&config, ConnectionClass::Business).unwrap()).collect();
    assert!(reserve(&config, ConnectionClass::Business, 1, Instant::now()).is_err());
    let mut health = connect(&config, ConnectionClass::Health).unwrap();
    let (max, count): (i32, i64) = {
        let row = health.query_one("SELECT current_setting('max_connections')::int,             count(*) FROM pg_stat_activity WHERE backend_type='client backend'", &[]).unwrap();
        (row.get(0), row.get(1))
    };
    assert_eq!(max, 100);
    assert_eq!(count, 81);
    store.check_health().unwrap();
    drop(health);

    child.0.kill().unwrap();
    child.0.wait().unwrap();
    let replacement = connect(&config, ConnectionClass::Business).unwrap();
    assert!(reserve(&config, ConnectionClass::Business, 1, Instant::now()).is_err());
    drop(replacement);
    drop(clients);
    drop(cluster);
    thread::sleep(Duration::from_secs(1));
    assert!(store.check_health().is_err());
}

#[test]
#[ignore = "需要独占的 PostgreSQL 测试库"]
fn registry_cleanup_schema_upgrade_and_audit_scope() {
    use crate::institution::{Application::Registry, registry_projection::{self, EntityKind}};
    let sandbox = schema_fixture(false);
    sandbox.db.with_client(|conn| {
        Db::init_module(conn, Some(Registry))?;
        conn.batch_execute("DROP TABLE filecleanup, appointment;
            INSERT INTO identity(cid_number,record_kind,province_code) VALUES('fixture','PUBLIC','GD');
            INSERT INTO subject(cid_number,record_kind,province_code,created_at,updated_at)
                VALUES('fixture','PUBLIC','GD',now(),now());
            INSERT INTO attachment(cid_number,province_code,file_name,doc_type,file_path,uploader_account,uploaded_at) VALUES
                ('fixture','GD','attachment','other','fixture-file','0x' || repeat('ab',32),now()),
                ('fixture','GD','proof','other','registry-db:trade-name:fixture','0x' || repeat('ab',32),now());
            INSERT INTO audit(province_code,action_kind,target_cid,detail_json) VALUES
                ('GD','fixture','fixture','{}'),('GZ','fixture','fixture','{}'),('GD','fixture','other','{}')")
            .map_err(|error| postgres_error_text(&error))?;
        let old: String = conn.query_one("SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),'registry:4')", &[])
            .map_err(|error| postgres_error_text(&error))?.get(0);
        conn.batch_execute(&old).map_err(|error| postgres_error_text(&error))?;
        Db::init_module(conn, Some(Registry))?;
        assert!(Db::ready_at(conn, Some(Registry), 6)?);
        assert!(registry_projection::archive_exists(conn, "fixture", "GD", None)?);
        let mut tx = conn.transaction().map_err(|error| postgres_error_text(&error))?;
        registry_projection::deregister(&mut tx, "fixture", EntityKind::Public)?;
        assert!(registry_projection::claim(&mut tx)?.is_some());
        tx.rollback().map_err(|error| postgres_error_text(&error))?;
        assert!(registry_projection::archive_exists(conn, "fixture", "GD", None)?);
        assert!(registry_projection::claim(conn)?.is_none());
        let mut tx = conn.transaction().map_err(|error| postgres_error_text(&error))?;
        registry_projection::deregister(&mut tx, "fixture", EntityKind::Private)?;
        assert_eq!(tx.query_one("SELECT count(*) FROM audit", &[]).unwrap().get::<_, i64>(0), 3);
        registry_projection::deregister(&mut tx, "fixture", EntityKind::Public)?;
        tx.commit().map_err(|error| postgres_error_text(&error))?;
        let audits = conn.query("SELECT province_code,target_cid FROM audit ORDER BY province_code", &[]).unwrap();
        let keys: Vec<(String, String)> = audits.iter().map(|row| (row.get(0),row.get(1))).collect();
        assert_eq!(keys, [("GD".into(),"other".into()),("GZ".into(),"fixture".into())]);
        assert!(!registry_projection::archive_exists(conn, "fixture", "GD", None)?);
        let first = registry_projection::claim(conn)?.unwrap();
        assert_eq!(first.file_path, "fixture-file");
        assert!(registry_projection::claim(conn)?.is_none());
        conn.execute("UPDATE filecleanup SET retry_at=now() WHERE file_path=$1", &[&first.file_path])
            .map_err(|error| postgres_error_text(&error))?;
        let resumed = registry_projection::claim(conn)?.unwrap();
        registry_projection::finish(conn, &first)?;
        assert_eq!(conn.query_one("SELECT count(*) FROM filecleanup", &[]).unwrap().get::<_, i64>(0), 1);
        registry_projection::finish(conn, &resumed)?;
        assert_eq!(conn.query_one("SELECT count(*) FROM filecleanup", &[]).unwrap().get::<_, i64>(0), 0);
        conn.batch_execute("BEGIN READ ONLY").map_err(|error| postgres_error_text(&error))?;
        Db::init_module(conn, Some(Registry))?;
        conn.batch_execute("ROLLBACK").map_err(|error| error.to_string())
    }).unwrap();
}
