//! 主体与模块分库的金标、隔离实例及权限回归。
#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::*;

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn subject_module_database_golden() {
    use Application::*;
    // 与创世 CID 金标相同，库名保留完整 CID 和精确模块 ID。
    let person = "CN951-CTZN1-539598435-2026";
    let org = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    assert_eq!(Personal.database(person).unwrap(), "CN951-CTZN1-539598435-2026_personal");
    assert_eq!(CitizenPay.database(person).unwrap(), "CN951-CTZN1-539598435-2026_citizenpay");
    assert_ne!(Personal.role(person).unwrap(), CitizenPay.role(person).unwrap());
    assert!(Personal.database(&org).is_err());
    assert!(institution_cid(person).is_err());
    for (module, id) in [
        (Registry, "registry"), (Legislation, "legislation"), (Judicial, "judicial"),
        (Public, "public"), (Private, "private"), (CitizenPay, "citizenpay"), (Offbank, "offbank"),
        (Ticket, "tuyuticket"), (Food, "tuyufood"), (Hotel, "tuyuhotel"),
        (Tour, "tuyutour"), (Factory, "tuyufactory"),
    ] {
        assert_eq!(module.database(&org).unwrap(), format!("{org}_{id}"));
        if !matches!(module, CitizenPay) {
            assert!(module.database(person).is_err());
        }
        assert!(module.database("invalid").is_err());
        assert!(module.database(&format!(" {org}")).is_err());
        assert!(module.database(&format!("{org}_private")).is_err());
    }
}

#[test]
#[ignore = "显式使用现有 PostgreSQL 19.0 启动独占实例"]
fn postgres_isolates_subjects_and_modules() {
    use std::{
        net::{Ipv4Addr, TcpListener},
        path::PathBuf,
    };
    let bin =
        PathBuf::from(std::env::var_os("ONPSQL_TEST_PG_BIN").expect("塔塔控制台交付 PostgreSQL"));
    let fixture = Scratch(
        std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("onpsql-{}", uuid::Uuid::new_v4().as_simple())),
    );
    std::fs::create_dir(&fixture.0).unwrap();
    let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let cluster = Cluster::start(embedded::Config {
        bin,
        data: fixture.0.join("pgdata"),
        archive: None,
        port,
    })
    .unwrap();
    let url = cluster.maintenance_url();
    let store = Store::open(&url).unwrap();
    let first = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let second = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    // 同一 CID 五个物理库，逐个用实际登录角色验证同机构跨模块和跨机构拒绝。
    let mut admin = postgres::Client::connect(&url, NoTls).unwrap();
    assert_eq!(admin.query_one("SELECT count(*) FROM pg_database WHERE NOT datistemplate AND datname <> 'postgres'", &[]).unwrap().get::<_,i64>(0), 0);
    assert!(store.offbank_reader(&second).is_err());
    drop(admin);
    let offbank = store.offbank(&first).unwrap();
    let offbank_name = format!("{first}_offbank");
    assert!(store.application_database(Application::Offbank, &first, &"b".repeat(64)).is_err());
    offbank.with_client(|db| {
        let row = db.query_one("SELECT current_database()::text,rolcanlogin,rolsuper,
            to_regnamespace('tuyuwork') IS NULL FROM pg_roles WHERE rolname=current_user",&[]).unwrap();
        assert_eq!(row.get::<_,String>(0),offbank_name);
        let role: String = db.query_one("SELECT current_user::text", &[]).unwrap().get(0);
        assert!(role.starts_with("offbank_") && role.len() == 62);
        assert!(!row.get::<_,bool>(1) && !row.get::<_,bool>(2) && row.get::<_,bool>(3));
        Ok(())
    }).unwrap();
    // 同一清算行的工作台角色只有认证表权限，不能写入资金账本所在的 public。
    let management = store.application(&first, "offbank", "chain-a".into(), true).unwrap();
    management.db.with_client(|conn| {
        let row = conn.query_one("SELECT current_database(), current_user::text,
            has_schema_privilege('public','CREATE'),has_schema_privilege('onapp','CREATE')", &[])
            .map_err(|e|e.to_string())?;
        assert_eq!(row.get::<_,String>(0), offbank_name);
        assert_eq!(row.get::<_,String>(1), auth_role(&offbank_name));
        assert!(!row.get::<_,bool>(2));
        assert!(row.get::<_,bool>(3));
        Ok(())
    }).unwrap();
    assert!(store.existing(&first, Application::Offbank).is_err());
    drop(offbank);
    let mut previous: Option<String> = None;
    for (app, suffix) in [
        (Application::Food, "tuyufood"), (Application::Hotel, "tuyuhotel"),
        (Application::Ticket, "tuyuticket"), (Application::Tour, "tuyutour"),
        (Application::Factory, "tuyufactory"),
    ] {
        let secret = "a".repeat(64);
        let db = store.application_database(app, &first, &secret).unwrap();
        assert_eq!(db.name, format!("{first}_{suffix}"));
        let other = store.application_database(app, &second, &secret).unwrap();
        let mut access = Config::new();
        access.host(&db.host).port(db.port).user(&db.role).password(&secret);
        assert!(access.dbname(&offbank_name).connect(NoTls).is_err());
        assert!(access.dbname(&other.name).connect(NoTls).is_err());
        if let Some(ref prior) = previous {
            assert!(access.dbname(prior).connect(NoTls).is_err());
        }
        let mut client = access.dbname(&db.name).connect(NoTls).unwrap();
        client.batch_execute("CREATE TABLE fixture (id integer); INSERT INTO fixture VALUES(1)").unwrap();
        let again = Store::open(&url).unwrap().application_database(app, &first, &secret).unwrap();
        assert_eq!(again.name, db.name);
        assert_eq!(access.connect(NoTls).unwrap().query_one("SELECT id FROM fixture", &[]).unwrap().get::<_, i32>(0), 1);
        previous = Some(db.name);
    }
    let person = "CN951-CTZN1-539598435-2026";
    assert!(store.existing(person, Application::Personal).is_err());
    let personal = store.subject(person, Application::Personal).unwrap();
    let same_process = Store::open(&url).unwrap();
    let backend_id = |db: &mut postgres::Client| {
        Ok(db.query_one("SELECT pg_backend_pid()", &[]).unwrap().get::<_, i32>(0))
    };
    let same_person = same_process.existing(person, Application::Personal).unwrap();
    assert_eq!(personal.with_client(backend_id).unwrap(), same_person.with_client(backend_id).unwrap());
    let pay = store.subject(person, Application::CitizenPay).unwrap();
    let first_db = store.subject(&first, Application::Registry).unwrap();
    let second_db = store.subject(&second, Application::Registry).unwrap();
    for (pool, own, other) in [
        (&personal, format!("{person}_personal"), format!("{person}_citizenpay")),
        (&pay, format!("{person}_citizenpay"), format!("{person}_personal")),
        (&first_db, format!("{first}_registry"), format!("{second}_registry")),
        (&second_db, format!("{second}_registry"), format!("{first}_registry")),
    ] {
        pool.with_client(|conn| {
            let row = conn.query_one("SELECT current_database()::text,has_database_privilege($1::text,'CONNECT')", &[&other])
                .map_err(|e|e.to_string())?;
            assert_eq!(row.get::<_,String>(0), own);
            assert!(!row.get::<_,bool>(1));
            Ok(())
        }).unwrap();
    }
    assert_eq!(store.subjects(Application::Personal).unwrap(), [person]);
    assert!(store.tuyuwork(&first, "unknown", "chain-a").is_err());
    assert!(store.application_database(Application::Food, &first, "invalid").is_err());
    let app = store.application(&first, "tuyufood", "chain-a".into(), true).unwrap();
    let other_chain = store.application(&first, "tuyufood", "chain-b".into(), true).unwrap();
    let other_module = store.application(&first, "tuyuhotel", "chain-a".into(), true).unwrap();
    app.initialize().unwrap();
    app.put_challenge("request", "flow", &first, "wallet", 10, 40)
        .unwrap();
    assert_eq!(
        app.challenge("request", "flow").unwrap(),
        (first.clone(), "wallet".to_owned(), 40)
    );
    assert!(app.put_challenge("other", "flow", &second, "wallet", 10, 40).is_err());
    assert!(app.challenge("request", "other-flow").is_err());
    assert!(other_chain.challenge("request", "flow").is_err());
    app.redeem_challenge("request", "flow", "token-hash", 20, 50)
        .unwrap();
    assert!(
        app.redeem_challenge("request", "flow", "new-hash", 21, 50)
            .is_err()
    );
    assert_eq!(
        app.session_cid("token-hash", 21).unwrap().as_deref(),
        Some(first.as_str())
    );
    assert_eq!(app.session_cid("token-hash", 50).unwrap(), None);
    assert_eq!(other_module.session_cid("token-hash", 21).unwrap(), None);
    other_chain.remove_session("token-hash").unwrap();
    assert!(app.session_cid("token-hash", 21).unwrap().is_some());
    app.prepare_registration("registration", "flow", 1, "hash", 60)
        .unwrap();
    app.save_registration(
        "registration",
        "flow",
        &serde_json::json!({"state":"prepared"}),
    )
    .unwrap();
    let attempt = serde_json::json!({"hash":"original"});
    assert!(
        app.begin_registration("registration", "flow", &attempt)
            .unwrap()
    );
    assert!(
        !app.begin_registration("registration", "flow", &serde_json::json!({"hash":"other"}))
            .unwrap()
    );
    assert_eq!(
        app.registration("registration", "flow").unwrap().unwrap().1,
        Some(attempt)
    );
    assert_eq!(
        other_chain.registration("registration", "flow").unwrap(),
        None
    );

    let reopened = Store::open(&url).unwrap();
    assert_eq!(reopened.subjects(Application::Personal).unwrap(), [person]);
    assert!(reopened.existing(&first, Application::Registry).is_ok());
    assert!(reopened.existing(&first, Application::Judicial).is_err());
    let tuyuwork = reopened.tuyuwork(&first, "tuyufood", "chain-a").unwrap();
    let other = reopened.tuyuwork(&second, "tuyufood", "chain-a").unwrap();
    let hotel = reopened.tuyuwork(&first, "tuyuhotel", "chain-a").unwrap();
    let device = TuyuWorkDevice {
        grant_id: "grant".into(),
        person_cid: first.clone(),
        user_name: "tuyuwork@example.invalid".into(),
        can_charge: false,
        paired: false,
    };
    tuyuwork.invite(&device, "invite-fixture", 100).unwrap();
    assert!(
        other
            .challenge(
                "grant",
                "device",
                Some("invite-fixture"),
                "wallet",
                "challenge",
                20,
                80
            )
            .is_err()
    );
    assert!(hotel.devices().unwrap().is_empty());
    assert!(
        tuyuwork
            .challenge(
                "grant",
                "device",
                Some("wrong"),
                "wallet",
                "challenge",
                20,
                80
            )
            .is_err()
    );
    tuyuwork
        .challenge(
            "grant",
            "device",
            Some("invite-fixture"),
            "wallet",
            "challenge",
            20,
            80,
        )
        .unwrap();
    assert!(
        tuyuwork
            .consume("grant", "other-device", "challenge", 21)
            .unwrap()
            .is_none()
    );
    assert!(
        tuyuwork
            .consume("grant", "device", "challenge", 21)
            .unwrap()
            .is_some()
    );
    assert!(
        tuyuwork
            .consume("grant", "device", "challenge", 21)
            .unwrap()
            .is_none()
    );
    assert!(
        tuyuwork
            .activate("grant", "device", "wallet", "tuyuwork-session", 22, 110)
            .unwrap()
    );
    assert!(
        !tuyuwork
            .session("tuyuwork-session", 23)
            .unwrap()
            .unwrap()
            .can_charge
    );
    assert!(other.session("tuyuwork-session", 23).unwrap().is_none());
    assert!(
        tuyuwork
            .challenge(
                "grant",
                "other-device",
                Some("invite-fixture"),
                "wallet",
                "other-challenge",
                23,
                81
            )
            .is_err()
    );
    assert!(matches!(
        tuyuwork.claim("grant", "request", "content").unwrap(),
        WriteReceipt::First
    ));
    assert!(matches!(
        tuyuwork.claim("grant", "request", "content").unwrap(),
        WriteReceipt::Pending
    ));
    assert!(tuyuwork.claim("grant", "request", "changed").is_err());
    tuyuwork.finish("grant", "request", 200, "receipt").unwrap();

    // 将隔离夹具恢复成升级前的名称，再从新连接触发原位更名。
    let schema_oid = tuyuwork.db.with_client(|db| {
        db.batch_execute("ALTER SCHEMA tuyuwork RENAME TO staff")
            .map_err(|error| db::postgres_error_text(&error))?;
        db.query_one("SELECT 'staff'::regnamespace::oid::bigint", &[])
            .map(|row| row.get::<_, i64>(0))
            .map_err(|error| db::postgres_error_text(&error))
    }).unwrap();
    // 同一实例的 Store 共用连接池，移除本夹具的连接以模拟升级后的首次连接。
    reopened.pools.connections.lock().unwrap().remove(&Application::Food.database(&first).unwrap());
    let tuyuwork = reopened.tuyuwork(&first, "tuyufood", "chain-a").unwrap();
    tuyuwork.db.with_client(|db| {
        let row = db.query_one(
            "SELECT to_regnamespace('staff') IS NULL, 'tuyuwork'::regnamespace::oid::bigint", &[],
        ).map_err(|error| db::postgres_error_text(&error))?;
        assert!(row.get::<_, bool>(0));
        assert_eq!(row.get::<_, i64>(1), schema_oid);
        Ok(())
    }).unwrap();
    assert_eq!(tuyuwork.session("tuyuwork-session", 24).unwrap().unwrap().grant_id, "grant");
    assert!(
        matches!(tuyuwork.claim("grant","request","content").unwrap(), WriteReceipt::Done(200,text) if text=="receipt")
    );
    tuyuwork.revoke("grant", 25).unwrap();
    assert!(tuyuwork.session("tuyuwork-session", 26).unwrap().is_none());

    let north = reopened.guest(&first).unwrap();
    let south = reopened.guest(&second).unwrap();
    assert!(matches!(
        north.claim("session", "order", "hash").unwrap(),
        WriteReceipt::First
    ));
    assert!(matches!(
        north.claim("session", "order", "hash").unwrap(),
        WriteReceipt::Pending
    ));
    assert!(north.claim("session", "order", "changed").is_err());
    north
        .finish("session", "order", 200, "north order")
        .unwrap();
    assert!(
        matches!(north.claim("session", "order", "hash").unwrap(), WriteReceipt::Done(200, body) if body == "north order")
    );
    // 同样的顾客会话及请求编号在另一机构仍是独立操作。
    assert!(matches!(
        south.claim("session", "order", "hash").unwrap(),
        WriteReceipt::First
    ));
}

#[test]
#[ignore = "需要独占的 PostgreSQL 测试库"]
fn trade_name_proof_is_archived_once_in_the_original_registry() {
    let config: postgres::Config = std::env::var("ONPSQL_TEST_DATABASE_URL").unwrap().parse().unwrap();
    assert!(config.get_dbname().is_some_and(|name| name.starts_with("onpsql_test")));
    #[cfg(unix)]
    assert!(config.get_hosts().iter().all(|host| matches!(host, postgres::config::Host::Unix(_))));
    let mut connection = config.connect(postgres::NoTls).unwrap();
    let mut tx = connection.transaction().unwrap();
    tx.batch_execute("CREATE TEMP TABLE tradeproof (
        proof_id TEXT PRIMARY KEY, registry_cid TEXT, uploader_account TEXT, target_cid TEXT,
        institution_cid TEXT, trade_name TEXT, holder_hash BYTEA, file_digest BYTEA,
        file_name TEXT, file_data BYTEA, created_at TIMESTAMPTZ DEFAULT now());
        CREATE TEMP TABLE signing (
        request_id TEXT PRIMARY KEY, consumed_at TIMESTAMPTZ, expires_at TIMESTAMPTZ,
        processing_until TIMESTAMPTZ, context_json JSONB);
        CREATE TEMP TABLE attachment (
        row_id BIGSERIAL PRIMARY KEY, cid_number TEXT, province_code TEXT, city_code TEXT,
        file_name TEXT, doc_type TEXT, file_size BIGINT, file_path TEXT, uploader_account TEXT,
        uploaded_at TIMESTAMPTZ);").unwrap();
    let certificate: &[u8] = b"%PDF-certificate fixture";
    tx.execute(
        "INSERT INTO tradeproof(proof_id,registry_cid,uploader_account,target_cid,file_name,file_data,created_at)
         VALUES ('proof','registry','officer','target','certificate.pdf',$1,now()-interval '3 days'),
                ('unused','registry','officer',NULL,'unused.pdf',$1,now()-interval '2 days'),
                ('abandoned','registry','officer','abandoned','abandoned.pdf',$1,now()-interval '3 days'),
                ('busy','registry','officer','busy','busy.pdf',$1,now()-interval '3 days'),
                ('waiting','registry','officer','waiting','waiting.pdf',$1,now()-interval '3 days'),
                ('seen','registry','officer','seen','seen.pdf',$1,now()-interval '3 days'),
                ('failed','registry','officer','failed','failed.pdf',$1,now()-interval '3 days')", &[&certificate],
    ).unwrap();
    let digest = [7u8; 32];
    trade_proof::insert(&mut tx, trade_proof::StagedProof {
        id: "fresh", registry: "registry", actor: "officer", name: "商号",
        digest: &digest, filename: "fresh.pdf", bytes: certificate,
    }).unwrap();
    assert_eq!(trade_proof::trade_name_evidence(&mut tx, "fresh", "registry", "officer", "商号").unwrap(), Some(digest));
    assert_eq!(trade_proof::trade_name_evidence(&mut tx, "fresh", "other-registry", "officer", "商号").unwrap(), None);
    assert!(trade_proof::bind_trade_name_proof(&mut tx, "fresh", "registry", "officer", "fresh-target", [8; 32]).is_err());
    trade_proof::bind_trade_name_proof(&mut tx, "fresh", "registry", "officer", "fresh-target", digest).unwrap();
    assert!(trade_proof::recoverable_trade_proof(&mut tx, "fresh", "registry", "officer", "fresh-target").unwrap());
    assert!(trade_proof::bind_trade_name_proof(&mut tx, "fresh", "registry", "officer", "other-target", digest).is_err());
    for (id, key) in [
        ("proof", "finalized_tx_hash"), ("seen", "submitted_tx_hash"),
        ("busy", "processing"), ("waiting", "unsubmitted"), ("failed", "submitted_tx_hash"),
    ] {
        tx.execute("INSERT INTO signing(request_id, context_json, expires_at, processing_until)
            VALUES ($1::text, jsonb_build_object('trade_proof_id',$1::text,$2::text,'active'),
            now() + CASE WHEN $2='unsubmitted' THEN interval '1 hour' ELSE interval '-1 hour' END,
            CASE WHEN $2='processing' THEN now()+interval '1 minute' END)", &[&id, &key]).unwrap();
    }
    assert_eq!(trade_proof::prune_trade_name_proofs(&mut tx).unwrap(), 2);
    assert!(!trade_proof::finish_failed_trade_registration(&mut tx, "proof", "proof", "active").unwrap());
    assert!(!trade_proof::finish_failed_trade_registration(&mut tx, "waiting", "waiting", "active").unwrap());
    assert!(!trade_proof::finish_failed_trade_registration(&mut tx, "failed", "seen", "active").unwrap());
    assert!(!trade_proof::finish_failed_trade_registration(&mut tx, "failed", "failed", "wrong-hash").unwrap());
    assert!(trade_proof::finish_failed_trade_registration(&mut tx, "failed", "failed", "active").unwrap());
    assert!(!trade_proof::finish_failed_trade_registration(&mut tx, "failed", "failed", "active").unwrap());
    assert_eq!(trade_proof::prune_trade_name_proofs(&mut tx).unwrap(), 1);
    let remaining: Vec<String> = tx.query("SELECT proof_id FROM tradeproof ORDER BY proof_id", &[])
        .unwrap().iter().map(|row| row.get(0)).collect();
    assert_eq!(remaining, ["busy", "fresh", "proof", "seen", "waiting"]);
    assert!(trade_proof::archive_trade_name_proof(&mut tx, "proof", "other-registry", "officer", "target", "GD", "001").is_err());
    assert!(trade_proof::archive_trade_name_proof(&mut tx, "proof", "registry", "other-officer", "target", "GD", "001").is_err());
    assert!(trade_proof::archive_trade_name_proof(&mut tx, "proof", "registry", "officer", "other-target", "GD", "001").is_err());
    trade_proof::archive_trade_name_proof(&mut tx, "proof", "registry", "officer", "target", "GD", "001").unwrap();
    trade_proof::archive_trade_name_proof(&mut tx, "proof", "registry", "officer", "target", "GD", "001").unwrap();
    tx.execute("DELETE FROM signing", &[]).unwrap();
    assert_eq!(trade_proof::prune_trade_name_proofs(&mut tx).unwrap(), 3);
    let row = tx.query_one(
        "SELECT t.file_data, a.cid_number, a.doc_type FROM tradeproof t JOIN attachment a
         ON a.file_path='registry-db:trade-name:' || t.proof_id AND a.cid_number=t.institution_cid", &[],
    ).unwrap();
    assert_eq!(row.get::<_, Vec<u8>>(0), certificate);
    assert_eq!(row.get::<_, String>(1), "target");
    assert_eq!(row.get::<_, String>(2), "商标注册证书");
    assert_eq!(trade_proof::archived_bytes(&mut tx, "proof", "target").unwrap().as_deref(), Some(certificate));
    assert!(trade_proof::archived_bytes(&mut tx, "proof", "other-target").unwrap().is_none());
    tx.rollback().unwrap();
}
