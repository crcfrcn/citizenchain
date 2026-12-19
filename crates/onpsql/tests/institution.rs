//! 机构分库的隔离实例、旧库导入和权限回归。
#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::*;

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn institution_database_names_are_stable_bounded_and_distinct() {
    let first = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let second = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    assert_eq!(institution_cid(&first).unwrap(), first);
    assert!(institution_cid("unverified").is_err());
    assert_eq!(database_name(&first).len(), 63);
    assert!(database_name(&first).starts_with("onpsql_"));
    assert_eq!(
        database_name(&first),
        database_name(&institution_cid(&first).unwrap())
    );
    assert_ne!(database_name(&first), database_name(&second));
}

#[test]
#[ignore = "显式使用现有 PostgreSQL 19.0 启动独占实例"]
fn postgres_isolates_two_institutions_and_imports_the_verified_owner_once() {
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
    let url = cluster.control_url();
    let store = Store::open(&url, true).unwrap();
    let first = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let second = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    store.control().with_client(|conn| {
        conn.execute(
            "INSERT INTO binding (binding_id,candidate_id,institution_code,institution_cid,bound_account,bound_at,state_code)
             VALUES ('fixture','candidate','CREG',$1,'0x'||repeat('1',64),now(),'ACTIVE')",
            &[&first],
        ).map_err(|e| e.to_string())?;
        conn.execute("INSERT INTO identity(cid_number,record_kind,province_code) VALUES ('legacy','PRIVATE','GZ')", &[])
            .map_err(|e| e.to_string())?;
        Ok(())
    }).unwrap();

    let first_db = store.institution(&first).unwrap();
    let second_db = store.institution(&second).unwrap();
    let assert_scope = |pool: &Pool, own: &str, other: &str, expected: i64| {
        pool.with_client(|conn| {
            let row = conn
                .query_one(
                    "SELECT current_database()::text,current_user::text,
                    has_database_privilege($1::text,'CONNECT'),(SELECT count(*) FROM identity)",
                    &[&other],
                )
                .map_err(|e| e.to_string())?;
            assert_eq!(row.get::<_, String>(0), own);
            assert_eq!(row.get::<_, String>(1), own);
            assert!(!row.get::<_, bool>(2));
            assert_eq!(row.get::<_, i64>(3), expected);
            Ok(())
        })
        .unwrap();
    };
    let first_name = database_name(&first);
    let second_name = database_name(&second);
    assert_scope(&first_db, &first_name, &second_name, 1);
    assert_scope(&second_db, &second_name, &first_name, 0);

    let expiration = chrono::Utc::now() + chrono::Duration::minutes(1);
    store
        .bind_session("fixture-hash", &first, expiration)
        .unwrap();
    assert_eq!(
        store.session_cid("fixture-hash").unwrap().as_deref(),
        Some(first.as_str())
    );
    assert!(store.session_cid("unknown").unwrap().is_none());
    store.unbind_session("fixture-hash").unwrap();
    assert!(store.session_cid("fixture-hash").unwrap().is_none());

    first_db.with_client(|conn| {
        conn.execute("INSERT INTO identity(cid_number,record_kind,province_code) VALUES ('new','PRIVATE','GZ')", &[])
            .map(|_| ()).map_err(|e| e.to_string())
    }).unwrap();
    // 模拟另一宿主重连。已迁移的数据和新增业务均只存在于对应机构库。
    let restarted = Store::open(&url, false).unwrap();
    let reopened = restarted.institution(&first).unwrap();
    assert_scope(&reopened, &first_name, &second_name, 2);
    assert!(restarted.institutions().unwrap().contains(&first));
    drop(reopened);
    drop(restarted);
    assert_scope(&second_db, &second_name, &first_name, 0);

    // 曾被不同机构绑定的旧库不能仅凭当前节点位置自动认领。
    let third = genesis::cid::official_derive::city_registry_cid(b"GZ002").unwrap();
    store.control().with_client(|conn| {
        conn.execute("INSERT INTO binding(binding_id,candidate_id,institution_code,institution_cid,bound_account,bound_at,state_code)
            VALUES ('historic','candidate','CREG',$1,'0x'||repeat('2',64),now(),'INACTIVE')",
            &[&third],
        ).map(|_| ()).map_err(|e| e.to_string())
    }).unwrap();
    let third_db = store.institution(&third).unwrap();
    assert_scope(&third_db, &database_name(&third), &first_name, 0);
    let legacy_count: i64 = store
        .control()
        .with_client(|conn| {
            conn.query_one(
                "SELECT count(*) FROM identity WHERE cid_number='legacy'",
                &[],
            )
            .map(|row| row.get(0))
            .map_err(|e| e.to_string())
        })
        .unwrap();
    assert_eq!(legacy_count, 1);

    let app = store.application("tuyufood", "chain-a".into());
    let other_chain = store.application("tuyufood", "chain-b".into());
    let other_module = store.application("tuyuhotel", "chain-a".into());
    app.initialize().unwrap();
    app.put_challenge("request", "flow", &first, "wallet", 10, 40)
        .unwrap();
    assert_eq!(
        app.challenge("request", "flow").unwrap(),
        (first.clone(), "wallet".to_owned(), 40)
    );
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
    let proof = serde_json::json!({"fixture":"signed"});
    app.put_name("flow", &first, &proof, 20, 40).unwrap();
    assert_eq!(app.name("flow", &first, 30).unwrap(), Some(proof));
    assert_eq!(app.name("other-flow", &first, 30).unwrap(), None);
    assert_eq!(app.name("flow", &second, 30).unwrap(), None);
    assert_eq!(app.name("flow", &first, 40).unwrap(), None);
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

    let food = store
        .application_database(
            crate::institution::Application::Food,
            &first,
            &"1".repeat(64),
        )
        .unwrap();
    let route_hash = "route-before-rename";
    store.bind_session(route_hash, &first, expiration).unwrap();
    drop((first_db, second_db, third_db, store));
    let mut admin = url.parse::<Config>().unwrap().connect(NoTls).unwrap();
    let legacy_name = first_name.replacen("onpsql_", "ondb_", 1);
    admin
        .batch_execute(&format!(
            "ALTER SCHEMA onpsql RENAME TO ondb;
        ALTER DATABASE {first_name} RENAME TO {legacy_name};
        ALTER ROLE {first_name} RENAME TO {legacy_name};
        COMMENT ON DATABASE {legacy_name} IS 'ondb:{first}';"
        ))
        .unwrap();
    let old_oid: u32 = admin
        .query_one(
            "SELECT oid FROM pg_database WHERE datname=$1",
            &[&legacy_name],
        )
        .unwrap()
        .get(0);
    admin
        .batch_execute(&format!("CREATE ROLE {first_name} NOLOGIN"))
        .unwrap();
    assert!(Store::open(&url, true).is_err(), "目标同名角色应阻止迁移");
    assert!(
        admin
            .query_one("SELECT to_regnamespace('ondb') IS NOT NULL", &[])
            .unwrap()
            .get::<_, bool>(0)
    );
    assert_eq!(
        admin
            .query_one(
                "SELECT oid FROM pg_database WHERE datname=$1",
                &[&legacy_name]
            )
            .unwrap()
            .get::<_, u32>(0),
        old_oid
    );
    admin
        .batch_execute(&format!("DROP ROLE {first_name}"))
        .unwrap();
    let migrated = Store::open(&url, true).unwrap();
    assert_eq!(
        migrated.session_cid(route_hash).unwrap().as_deref(),
        Some(first.as_str())
    );
    assert!(migrated.institutions().unwrap().contains(&first));
    let new_oid: u32 = admin
        .query_one(
            "SELECT oid FROM pg_database WHERE datname=$1",
            &[&first_name],
        )
        .unwrap()
        .get(0);
    assert_eq!(old_oid, new_oid, "重命名必须保留原数据库");
    assert!(
        admin
            .query_opt(
                "SELECT oid FROM pg_database WHERE datname=$1",
                &[&legacy_name]
            )
            .unwrap()
            .is_none()
    );
    assert_scope(
        &migrated.institution(&first).unwrap(),
        &first_name,
        &second_name,
        2,
    );
    let renamed_food = migrated
        .application_database(
            crate::institution::Application::Food,
            &first,
            &"1".repeat(64),
        )
        .unwrap();
    assert_eq!(renamed_food.role, food.role);
    assert_eq!(renamed_food.name, first_name);
    let reopened = Store::open(&url, true).unwrap();
    assert_eq!(
        reopened.session_cid(route_hash).unwrap().as_deref(),
        Some(first.as_str())
    );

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
