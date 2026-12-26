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
            to_regnamespace('staff') IS NULL FROM pg_roles WHERE rolname=current_user",&[]).unwrap();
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
    assert!(store.staff(&first, "unknown", "chain-a").is_err());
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
    let staff = reopened.staff(&first, "tuyufood", "chain-a").unwrap();
    let other = reopened.staff(&second, "tuyufood", "chain-a").unwrap();
    let hotel = reopened.staff(&first, "tuyuhotel", "chain-a").unwrap();
    let device = StaffDevice {
        grant_id: "grant".into(),
        person_cid: first.clone(),
        user_name: "staff@example.invalid".into(),
        can_charge: false,
        paired: false,
    };
    staff.invite(&device, "invite-fixture", 100).unwrap();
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
        staff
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
    staff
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
        staff
            .consume("grant", "other-device", "challenge", 21)
            .unwrap()
            .is_none()
    );
    assert!(
        staff
            .consume("grant", "device", "challenge", 21)
            .unwrap()
            .is_some()
    );
    assert!(
        staff
            .consume("grant", "device", "challenge", 21)
            .unwrap()
            .is_none()
    );
    assert!(
        staff
            .activate("grant", "device", "wallet", "staff-session", 22, 110)
            .unwrap()
    );
    assert!(
        !staff
            .session("staff-session", 23)
            .unwrap()
            .unwrap()
            .can_charge
    );
    assert!(other.session("staff-session", 23).unwrap().is_none());
    assert!(
        staff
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
        staff.claim("grant", "request", "content").unwrap(),
        WriteReceipt::First
    ));
    assert!(matches!(
        staff.claim("grant", "request", "content").unwrap(),
        WriteReceipt::Pending
    ));
    assert!(staff.claim("grant", "request", "changed").is_err());
    staff.finish("grant", "request", 200, "receipt").unwrap();
    assert!(
        matches!(staff.claim("grant","request","content").unwrap(), WriteReceipt::Done(200,text) if text=="receipt")
    );
    staff.revoke("grant", 25).unwrap();
    assert!(staff.session("staff-session", 26).unwrap().is_none());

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
