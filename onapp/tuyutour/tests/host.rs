//! 验证员工范围金标及隔离 Voyant 工作台的真实业务闭环。
#![allow(clippy::unwrap_used)]

use crate::{
    host::{Host, Runtime},
    tuyuwork::{self, Call, Employee},
};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use onpsql::{
    Cluster, Store,
    db::embedded,
    institution::{Application, TuyuWorkDevice, WriteReceipt},
};
use postgres::NoTls;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    net::TcpListener,
    path::PathBuf,
};

fn fixture() -> Value {
    serde_json::from_str(include_str!("host.json")).unwrap()
}

#[test]
fn tuyuwork_routes_match_the_golden_and_reject_other_writes() {
    for sample in fixture()["routes"].as_array().unwrap() {
        let write = sample["write"].as_bool().unwrap();
        let mut input = sample.clone();
        input.as_object_mut().unwrap().remove("write");
        assert_eq!(tuyuwork::authorize(&input, false).unwrap(), write);
    }
    for input in [
        json!({"method":"GET","path":"/api/v1/bookings/../travelers"}),
        json!({"method":"GET","path":"/api/v1/admin/products","query":{"limit":"101"}}),
        json!({"method":"POST","path":"/api/v1/admin/bookings/book_demo/confirm","body":{"amount":1}}),
        json!({"method":"POST","path":"/api/v1/admin/bookings/book_demo/start","body":{}}),
        json!({"method":"GET","path":"/api/v1/admin/accounts"}),
    ] {
        assert!(tuyuwork::authorize(&input, false).is_err());
    }
    assert!(!tuyuwork::valid_employee("onapp-operator@node.invalid"));
}

#[tokio::test]
#[ignore = "使用固定 Voyant Node 运行件、隔离 PostgreSQL 和回环 TLS"]
async fn stock_voyant_works_through_the_host_and_keeps_booking_state() {
    let gold = fixture();
    let directory = Room::new();
    let pg = PathBuf::from(std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap());
    let tools = pg.clone();
    let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let data = directory.0.join("pgdata");
    let (cluster, store) = tokio::task::spawn_blocking(move || {
        let cluster = Cluster::start(embedded::Config {
            bin: pg,
            data,
            archive: None,
            port,
        })
        .unwrap();
        let store = Store::open(&cluster.maintenance_url()).unwrap();
        (cluster, store)
    })
    .await
    .unwrap();
    let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let other = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    let origin = reqwest::Url::parse(gold["origin"].as_str().unwrap()).unwrap();
    let cert =
        rcgen::generate_simple_self_signed(vec![origin.host_str().unwrap().to_owned()]).unwrap();
    let certificate = directory.0.join("cert.pem");
    let key = directory.0.join("key.pem");
    fs::write(&certificate, cert.cert.pem()).unwrap();
    fs::write(&key, cert.key_pair.serialize_pem()).unwrap();
    let runtime = Runtime {
        resources: PathBuf::from(std::env::var_os("ONAPP_TEST_TOUR_RUNTIME").unwrap()),
        data: directory.0.join("sites"),
        origin,
        certificate,
        key,
    };
    let host = Host::new(runtime.clone(), store.clone());
    host.verify().unwrap();
    let response = host
        .admin(
            &cid,
            "manager",
            Request::get(gold["workbench"].as_str().unwrap())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        response.status().is_success(),
        "Voyant 工作台返回 {}",
        response.status()
    );
    let html = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    let html = std::str::from_utf8(&html).unwrap();
    assert!(html.contains("<html") && html.contains("/assets/"));
    let me = host
        .admin(
            &cid,
            "manager",
            Request::get("/api/auth/me").body(Body::empty()).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me.status(), StatusCode::OK);

    let name = "voyant-employee@example.invalid";
    let password = format!("Ua!{}8", uuid::Uuid::new_v4().simple());
    let invite = host
        .admin(
            &cid,
            "manager",
            Request::post("/api/v1/admin/invitations")
                .header("content-type", "application/json")
                .body(Body::from(json!({"email":name}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invite.status(), StatusCode::OK, "Voyant 原版管理员邀请");
    let invite: Value = serde_json::from_slice(
        &to_bytes(invite.into_body(), 16 * 1024).await.unwrap(),
    )
    .unwrap();
    assert_eq!(invite["data"]["emailSent"], false);
    let accept = reqwest::Url::parse(invite["data"]["acceptUrl"].as_str().unwrap()).unwrap();
    let token = accept
        .query_pairs()
        .find(|(name, _)| name == "token")
        .unwrap()
        .1;
    let site = host.site(&cid).await.unwrap();
    let signup = site
        .auth(
            &format!("/api/v1/public/invitations/{token}/redeem"),
            json!({"name":"Voyant Employee","password":password}),
        )
        .await
        .unwrap();
    assert!(
        signup.status().is_success(),
        "Voyant 员工原版邀请核销返回 {}",
        signup.status()
    );
    let signup: Value = signup.json().await.unwrap();
    assert_eq!(signup["data"]["email"], name);
    let booking = gold["booking"].as_str().unwrap().to_owned();
    let seeded = booking.clone();
    let saved = store.clone();
    let owner = cid.clone();
    let secret = runtime.secret(&cid, "database").unwrap();
    tokio::task::spawn_blocking(move || {
        let db=saved.application_database(Application::Tour,&owner,&secret).unwrap();
        let mut connection=postgres::Config::new().host(&db.host).port(db.port).user("postgres").dbname(&db.name).connect(NoTls).unwrap();
        connection.execute("INSERT INTO public.bookings(id,booking_number,status,sell_currency,sell_amount_cents,hold_expires_at)
            VALUES($1,'ONAPP-TRIP-1','on_hold','CNY',12500,now()+interval '1 day')", &[&seeded]).unwrap();
        connection.batch_execute("
            INSERT INTO public.products(id,name,status,sell_currency,sell_amount_cents)
                VALUES('prod_fixture','Onapp Tour','active','CNY',12500);
            INSERT INTO public.availability_slots(id,product_id,date_local,starts_at,timezone,remaining_pax)
                VALUES('slot_fixture','prod_fixture',current_date + 14,now()+interval '14 days','UTC',9);
        ").unwrap();
        connection.execute("INSERT INTO public.booking_travelers(id,booking_id,first_name,last_name)
            VALUES('travel_fixture',$1,'Onapp','Traveler')",&[&seeded]).unwrap();
    }).await.unwrap();

    assert!(
        host.employee(&cid, name, "incorrect-password")
            .await
            .is_err()
    );
    let employee = host.employee(&cid, name, &password).await.unwrap();
    let products = call(&employee, "/api/v1/admin/products", "GET", None).await;
    assert_eq!(products.0, 200);
    assert!(
        products.1["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == "prod_fixture")
    );
    let slots = call(&employee, "/api/v1/availability/slots", "GET", None).await;
    assert_eq!(slots.0, 200);
    assert!(
        slots.1["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == "slot_fixture")
    );
    let travelers = call(
        &employee,
        &format!("/api/v1/bookings/{booking}/travelers"),
        "GET",
        None,
    )
    .await;
    assert_eq!(travelers.0, 200);
    assert_eq!(travelers.1["data"][0]["firstName"], "Onapp");
    let list = call(&employee, "/api/v1/admin/bookings", "GET", None).await;
    assert_eq!(list.0, 200);
    assert_eq!(
        list.1["data"][0]["bookingNumber"],
        gold["bookings"][0]["bookingNumber"]
    );
    assert_eq!(list.1["data"][0]["status"], gold["states"][0]);

    let receipts = store.tuyuwork(&cid, "tuyutour", "fixture").unwrap();
    receipts
        .invite(
            &TuyuWorkDevice {
                grant_id: "fixture-tour".into(),
                person_cid: cid.clone(),
                user_name: name.into(),
                can_charge: false,
                paired: false,
            },
            "fixture-invite",
            i64::MAX,
        )
        .unwrap();
    assert!(matches!(
        receipts.claim("fixture-tour", "one", "same").unwrap(),
        WriteReceipt::First
    ));
    let action = format!("/api/v1/admin/bookings/{booking}/confirm");
    let confirmed = call(&employee, &action, "POST", Some(json!({}))).await;
    assert_eq!(confirmed.0, 200, "Voyant 确认动作");
    receipts
        .finish("fixture-tour", "one", confirmed.0, &confirmed.1.to_string())
        .unwrap();
    assert!(matches!(
        receipts.claim("fixture-tour", "one", "same").unwrap(),
        WriteReceipt::Done(200, _)
    ));
    drop(employee);
    drop(site);
    drop(host);
    let restarted = Host::new(runtime.clone(), store.clone());
    let employee = restarted.employee(&cid, name, &password).await.unwrap();
    let list = call(&employee, "/api/v1/admin/bookings", "GET", None).await;
    assert_eq!(list.1["data"][0]["status"], gold["states"][1]);
    let cancelled = call(
        &employee,
        &format!("/api/v1/admin/bookings/{booking}/cancel"),
        "POST",
        Some(json!({"note":"fixture"})),
    )
    .await;
    assert_eq!(cancelled.0, 200, "Voyant 取消动作");
    let list = call(&employee, "/api/v1/admin/bookings", "GET", None).await;
    assert_eq!(list.1["data"][0]["status"], gold["states"][2]);
    drop(employee);
    drop(restarted);

    let expected_workflows = gold["workflowMigrations"].as_i64().unwrap();
    tokio::task::spawn_blocking(move || {
        let other = store
            .application_database(Application::Tour, &other, &"b".repeat(64))
            .unwrap();
        let owned = store
            .application_database(Application::Tour, &cid, &"a".repeat(64))
            .unwrap();
        assert_eq!(owned.name, format!("{cid}_tuyutour"));
        assert_ne!(owned.name, other.name);
        let mut institution = postgres::Config::new()
            .host(&owned.host)
            .port(port)
            .user(&owned.role)
            .password("a".repeat(64))
            .dbname(&owned.name)
            .connect(NoTls)
            .unwrap();
        let applied: i64 = institution
            .query_one("SELECT count(*) FROM public.workflow", &[])
            .unwrap()
            .get(0);
        assert_eq!(applied, expected_workflows);
        let current: i64 = institution
            .query_one(
                "SELECT count(*) FROM public.voyant_workflow_manifests WHERE is_current",
                &[],
            )
            .unwrap()
            .get(0);
        assert_eq!(current, 1);
        assert!(
            postgres::Config::new()
                .host(&owned.host)
                .port(port)
                .user(&owned.role)
                .password("a".repeat(64))
                .dbname(&other.name)
                .connect(NoTls)
                .is_err()
        );
        drop(cluster);
    })
    .await
    .unwrap();
}

async fn call(employee: &Employee, path: &str, method: &str, body: Option<Value>) -> (u16, Value) {
    let reply = employee
        .perform(Call {
            path: path.into(),
            method: method.into(),
            query: BTreeMap::new(),
            body,
        })
        .await
        .unwrap();
    let data = serde_json::from_str(&reply.body).unwrap_or_default();
    (reply.status, data)
}

struct Room(PathBuf);
impl Room {
    fn new() -> Self {
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("tour-host-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        if std::thread::panicking() && std::env::var_os("ONAPP_TEST_RETAIN").is_some() {
            eprintln!("隔离旅行团现场 {}", self.0.display());
        } else {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
