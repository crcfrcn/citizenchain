//! 使用固定 Kamra 运行件验证浏览器工作台和员工操作。
#![allow(clippy::unwrap_used, clippy::expect_used)]

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use frappehost::session::Call;
use onpsql::{Cluster, Store, db::embedded};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
};
use tuyuhotel::{
    Runtime,
    host::Host,
    tuyuwork::{self, Employee},
};

#[test]
fn hotel_staff_contract_rejects_other_modules_and_unapproved_writes() {
    let value =
        |path: &str, method: &str, body: Value| json!({"path":path,"method":method,"body":body});
    assert!(
        !tuyuwork::authorize(
            &value("/api/method/kamra.api.my_properties", "GET", Value::Null),
            false
        )
        .unwrap()
    );
    assert!(
        tuyuwork::authorize(
            &value(
                "/api/method/kamra.api.check_out",
                "POST",
                json!({"reservation":"fixture"})
            ),
            false
        )
        .unwrap()
    );
    for call in [
        value(
            "/api/method/kamra.api.add_folio_payment",
            "POST",
            json!({"folio":"fixture","amount":300}),
        ),
        value(
            "/api/method/ury.ury_pos.api.getPosProfile",
            "GET",
            Value::Null,
        ),
        value("/api/method/kamra.api.check_out", "GET", Value::Null),
        value(
            "/api/method/kamra.api.create_booking",
            "POST",
            json!({"cmd":"different"}),
        ),
    ] {
        assert!(tuyuwork::authorize(&call, false).is_err());
    }
}

#[tokio::test]
#[ignore = "需要固定 Kamra 运行件和隔离 PostgreSQL"]
async fn native_kamra_checks_in_and_out_and_keeps_the_reservation_after_restart() {
    let inputs: Value = serde_json::from_str(include_str!("host.json")).unwrap();
    let scratch = Scratch::new();
    let pg = PathBuf::from(std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap());
    let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let database = scratch.0.join("pgdata");
    let (cluster, store) = tokio::task::spawn_blocking(move || {
        let cluster = Cluster::start(embedded::Config {
            bin: pg,
            data: database,
            archive: None,
            port,
        })
        .unwrap();
        let store = Store::open(&cluster.maintenance_url()).unwrap();
        (cluster, store)
    })
    .await
    .unwrap();
    let name = inputs["host"].as_str().unwrap();
    let cert = rcgen::generate_simple_self_signed(vec![name.to_owned()]).unwrap();
    let (certificate, key) = (scratch.0.join("cert.pem"), scratch.0.join("key.pem"));
    fs::write(&certificate, cert.cert.pem()).unwrap();
    fs::write(&key, cert.key_pair.serialize_pem()).unwrap();
    let resources = PathBuf::from(std::env::var_os("ONAPP_TEST_HOTEL_RUNTIME").unwrap());
    assert!(resources.to_string_lossy().contains(' '), "运行件路径须包含空格");
    let runtime = Runtime {
        resources,
        scripts: Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("src/frappe"),
        data: scratch.0.join("sites"),
        origin: reqwest::Url::parse(&format!("https://{name}")).unwrap(),
        certificate,
        key,
    };
    let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let other = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    let hotel = Host::new(runtime.clone(), store.clone());
    hotel.verify().unwrap();
    let page = hotel
        .admin(
            &cid,
            "manager",
            Request::get(inputs["workbench"].as_str().unwrap())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let log = fs::read_to_string(scratch.0.join("pgdata/postgres.log")).unwrap();
    assert!(!log.lines().any(|line| line.contains("FATAL:") && line.contains("role \"") && line.contains("does not exist")),
        "酒店首次建站不得用未分配的数据库角色连接");
    let html = to_bytes(page.into_body(), 512 * 1024).await.unwrap();
    let html = std::str::from_utf8(&html).unwrap();
    assert!(html.contains("Kamra PMS"));
    let asset = html
        .split_once("src=\"/assets/kamra/")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let response = hotel
        .admin(
            &cid,
            "manager",
            Request::get(format!("/assets/kamra/{asset}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let property = inputs["property"].as_str().unwrap();
    let restricted = inputs["restricted"].as_str().unwrap();
    for location in [property, restricted] {
        let response = manager(
            &hotel,
            &cid,
            "/api/method/kamra.api.setup_property",
            json!({
                "payload":{"property":{"property_name":location,"city":"Guangzhou"},
                    "room_types":[{"code":"KING","name":"King","base_price":inputs["rate"]}],
                    "rooms":[{"room_type_code":"KING","numbers":[inputs["room"]]}]}
            }),
        )
        .await;
        assert_eq!(response["message"]["property"], location);
    }
    let name = inputs["employee"].as_str().unwrap();
    let password = format!("Aa!{}9", uuid::Uuid::new_v4().simple());
    seed(
        &runtime,
        &cid,
        json!({
            "employee":name, "password":password, "property":property, "site":inputs["host"],
        }),
    )
    .await;
    let employee = hotel.employee(&cid, name, &password).await.unwrap();
    let properties = rpc(&employee, "my_properties", &[], None).await;
    assert_eq!(properties.as_array().unwrap().len(), 1);
    assert_eq!(properties[0]["name"], property);
    assert_eq!(
        employee
            .perform(call(
                "front_desk_snapshot",
                &[("property", restricted)],
                None
            ))
            .await
            .unwrap()
            .status,
        StatusCode::FORBIDDEN.as_u16()
    );
    let today = utc_date(&hotel, &cid, property).await;
    let options = rpc(
        &employee,
        "booking_options",
        &[("property", property)],
        None,
    )
    .await;
    let room_type = options["room_types"][0]["name"].as_str().unwrap();
    let availability = rpc(
        &employee,
        "availability_calendar",
        &[
            ("property", property),
            ("start_date", &today),
            ("days", "2"),
        ],
        None,
    )
    .await;
    assert_eq!(
        availability["room_types"][0]["cells"][0]["rate"].as_f64(),
        inputs["rate"].as_f64()
    );
    let date = next_date(&today);
    let booked = rpc(
        &employee,
        "create_booking",
        &[],
        Some(json!({
            "property":property,"room_type":room_type,"check_in_date":today,"check_out_date":date,
            "guest_name":"Onapp Hotel Guest","adults":1,
        })),
    )
    .await;
    let reservation = booked["reservation"].as_str().unwrap();
    assert_eq!(booked["status"], inputs["states"][0]);
    rpc(
        &employee,
        "check_in",
        &[],
        Some(json!({"reservation":reservation})),
    )
    .await;
    let detail = rpc(
        &employee,
        "reservation_detail",
        &[("reservation", reservation)],
        None,
    )
    .await;
    assert_eq!(detail["status"], inputs["states"][1]);
    rpc(
        &employee,
        "check_out",
        &[],
        Some(json!({"reservation":reservation})),
    )
    .await;
    let detail = rpc(
        &employee,
        "reservation_detail",
        &[("reservation", reservation)],
        None,
    )
    .await;
    assert_eq!(detail["status"], inputs["states"][2]);
    let room = detail["room"].as_str().unwrap();
    rpc(
        &employee,
        "set_housekeeping_status",
        &[],
        Some(json!({"room":room,"status":"Inspected"})),
    )
    .await;
    let snapshot = rpc(
        &employee,
        "front_desk_snapshot",
        &[("property", property)],
        None,
    )
    .await;
    assert!(
        snapshot["rooms"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["name"] == room && item["housekeeping_status"] == "Inspected")
    );
    tokio::task::spawn_blocking(move || drop(hotel))
        .await
        .unwrap();
    let hotel = Host::new(runtime, store.clone());
    let employee = hotel.employee(&cid, name, &password).await.unwrap();
    let page = hotel
        .admin(
            &cid,
            "restarted",
            Request::get("/kamra").body(Body::empty()).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let restored = rpc(
        &employee,
        "reservation_detail",
        &[("reservation", reservation)],
        None,
    )
    .await;
    assert_eq!(restored["name"], reservation);
    assert_eq!(restored["status"], detail["status"]);
    assert_eq!(restored["money"], detail["money"]);
    tokio::task::spawn_blocking(move || {
        drop(hotel);
        let first = store
            .application_database(
                onpsql::institution::Application::Hotel,
                &cid,
                &"a".repeat(64),
            )
            .unwrap();
        let second = store
            .application_database(
                onpsql::institution::Application::Hotel,
                &other,
                &"b".repeat(64),
            )
            .unwrap();
        assert_eq!(first.name, format!("{cid}_tuyuhotel"));
        assert_ne!(first.name, second.name);
        assert!(
            postgres::Config::new()
                .host(&first.host)
                .port(first.port)
                .user(&first.role)
                .dbname(&second.name)
                .password("a".repeat(64))
                .connect(postgres::NoTls)
                .is_err()
        );
        drop(cluster);
    })
    .await
    .unwrap();
}

async fn seed(runtime: &Runtime, cid: &str, fixture: Value) {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let directory = runtime.data.join(cid).join("bench/sites");
    let resources = runtime.resources.clone();
    tokio::task::spawn_blocking(move || {
        let package_dir = if cfg!(windows) {
            "python/Lib/site-packages"
        } else {
            "python/lib/python3.14/site-packages"
        };
        let paths = std::env::join_paths([
            resources.join(package_dir),
            resources.join("bench/apps/frappe"),
            resources.join("bench/apps/kamra"),
        ]).unwrap();
        let python = resources
            .join("python/bin")
            .join(format!("python3{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(python);
        let mut child = command
            .args(["-B", "-c", include_str!("seed.py")])
            .current_dir(directory)
            .env("PYTHONPATH", paths)
            .env("PYTHONNOUSERSITE", "1")
            .env("TUYU_POSTGRES_ONLY", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(fixture.to_string().as_bytes())
            .unwrap();
        assert!(
            child.wait().unwrap().success(),
            "原版 Kamra 员工夹具准备失败"
        );
    })
    .await
    .unwrap();
}

fn call(name: &str, query: &[(&str, &str)], body: Option<Value>) -> Call {
    Call {
        path: format!("/api/method/kamra.api.{name}"),
        method: if body.is_some() { "POST" } else { "GET" }.into(),
        query: query
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect::<BTreeMap<_, _>>(),
        body,
    }
}

async fn rpc(
    employee: &Employee,
    name: &str,
    query: &[(&str, &str)],
    body: Option<Value>,
) -> Value {
    let response = employee.perform(call(name, query, body)).await.unwrap();
    assert_eq!(response.status, 200, "{name}");
    serde_json::from_str::<Value>(&response.body).unwrap()["message"].clone()
}

async fn manager(hotel: &Host, cid: &str, path: &str, body: Value) -> Value {
    let response = hotel
        .admin(
            cid,
            "manager",
            Request::post(path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
    let result: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    assert!(
        status.is_success(),
        "{path}: {status}, {:?}",
        result["exc_type"].as_str()
    );
    result
}

async fn utc_date(hotel: &Host, cid: &str, property: &str) -> String {
    manager(
        hotel,
        cid,
        "/api/method/kamra.api.front_desk_snapshot",
        json!({"property":property}),
    )
    .await["message"]["date"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn next_date(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .unwrap()
        .succ_opt()
        .unwrap()
        .to_string()
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("hotel-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if std::thread::panicking() && std::env::var_os("ONAPP_TEST_RETAIN").is_some() {
            eprintln!("保留隔离酒店测试现场 {}", self.0.display());
        } else {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
