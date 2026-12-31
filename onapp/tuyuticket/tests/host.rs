//! 以真实 Hi.Events 验证机构主管理后台、员工名单授权及原版验票写入。
#![allow(clippy::unwrap_used)]

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use tuyuticket::tuyuwork::Call;
use onpsql::{
    Cluster, Store,
    db::embedded,
    institution::{Application, TuyuWorkDevice, WriteReceipt},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    net::TcpListener,
    path::PathBuf,
    process::{Command, Stdio},
};
use tuyuticket::{
    host::{Host, Runtime},
    tuyuwork::{self, Employee},
};

#[test]
fn tuyuwork_only_accepts_scoped_ticket_routes() {
    let call =
        |route: &str, method: &str, body: Value| json!({"path":route,"method":method,"body":body});
    assert!(
        !tuyuwork::authorize(
            &call(
                "/api/events/1/check-in-lists/2/attendees",
                "GET",
                Value::Null
            ),
            false
        )
        .unwrap()
    );
    let route = "/api/events/1/check-in-lists/2/attendees/ticket_1/check-in";
    assert!(tuyuwork::authorize(&call(route, "POST", json!({"action":"check-in"})), false).unwrap());
    assert!(tuyuwork::authorize(&call(route, "POST", json!({"action":"check-out"})), false).unwrap());
    for invalid in [
        call(
            route,
            "POST",
            json!({"action":"check-in-and-mark-order-as-paid"}),
        ),
        call(
            "/api/events/1/check-in-lists/2/attendees/..",
            "GET",
            Value::Null,
        ),
        call(
            "/api/public/check-in-lists/example/attendees",
            "GET",
            Value::Null,
        ),
        call("/api/events/1/orders", "GET", Value::Null),
    ] {
        assert!(tuyuwork::authorize(&invalid, false).is_err());
    }
}

#[tokio::test]
#[ignore = "使用锁定 Hi.Events PHP 运行件和隔离 PostgreSQL"]
async fn stock_ticketing_checks_in_replays_and_reverses_after_restart() {
    let fixture: Value = serde_json::from_str(include_str!("host.json")).unwrap();
    let scratch = Scratch::new();
    let tools = PathBuf::from(std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap());
    let resources = PathBuf::from(std::env::var_os("ONAPP_TEST_TICKET_RUNTIME").unwrap());
    let workbench = resources.join("frontend/index.html").is_file();
    let data = scratch.0.join("pgdata");
    let (cluster, store) = tokio::task::spawn_blocking(move || {
        let cluster = Cluster::start(embedded::Config {
            bin: tools,
            data,
            archive: None,
            port: port(),
        })
        .unwrap();
        let store = Store::open(&cluster.maintenance_url()).unwrap();
        (cluster, store)
    })
    .await
    .unwrap();
    let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let other = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    let runtime = Runtime {
        resources,
        data: scratch.0.join("sites"),
        origin: reqwest::Url::parse(&format!("https://{}", fixture["host"].as_str().unwrap()))
            .unwrap(),
    };
    let host = Host::new(runtime.clone(), store.clone());
    if workbench {
        host.verify().unwrap();
        let page = host
            .admin(
                &cid,
                "manager",
                Request::get(fixture["workbench"].as_str().unwrap())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(page.status(), StatusCode::OK);
        let body = to_bytes(page.into_body(), 1024 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains("<title>Hi.Events</title>"));
        let script = html.split_once("src=\"/assets/").unwrap().1.split('"').next().unwrap();
        let asset = host.admin(&cid, "manager",
            Request::get(format!("/assets/{script}")).body(Body::empty()).unwrap()
        ).await.unwrap();
        assert_eq!(asset.status(), StatusCode::OK);
        assert!(!to_bytes(asset.into_body(), 2 * 1024 * 1024).await.unwrap().is_empty());
    }
    let me = admin(&host, &cid, "GET", "/api/users/me", None).await;
    assert_eq!(me["data"]["email"], "tuyu-system-administrator@localhost");
    let password = format!("Aa!{}9", uuid::Uuid::new_v4().simple());
    let seeded = seed(&runtime, &store, &cid, &fixture, &password);
    let event = seeded["event"].as_u64().unwrap();
    let attendee = seeded["attendee"].as_str().unwrap();
    let list = admin(
        &host,
        &cid,
        "POST",
        &format!("/api/events/{event}/check-in-lists"),
        Some(json!({
            "name":fixture["list"],"product_ids":[seeded["product"]],
        })),
    )
    .await;
    let list_id = list["data"]["id"].as_u64().unwrap();
    let name = fixture["employee"].as_str().unwrap();
    assert!(
        host.employee(&cid, name, "incorrect-password")
            .await
            .is_err()
    );
    let employee = host.employee(&cid, name, &password).await.unwrap();
    let events = employee_call(&employee, "/api/events", "GET", None).await;
    assert_eq!(events.1["data"][0]["title"], fixture["event"]);
    let lists = employee_call(
        &employee,
        &format!("/api/events/{event}/check-in-lists"),
        "GET",
        None,
    )
    .await;
    assert_eq!(lists.1["data"][0]["name"], fixture["list"]);
    assert!(lists.1["data"][0].get("short_id").is_none());
    let people = format!("/api/events/{event}/check-in-lists/{list_id}/attendees");
    let scan = format!("{people}/{attendee}");
    let person = employee_call(&employee, &scan, "GET", None).await;
    assert_eq!(person.0, 200);
    assert_eq!(person.1["data"]["public_id"], attendee);
    assert!(person.1["data"].get("check_in").is_none());
    assert_eq!(
        employee_call(
            &employee,
            &format!(
                "/api/events/{}/check-in-lists/{list_id}/attendees/{attendee}",
                event + 1
            ),
            "GET",
            None
        )
        .await
        .0,
        404
    );

    // 同一请求号留在机构库，重复提交复用原版回执，重启后仍可读回。
    let receipts = store.tuyuwork(&cid, "tuyuticket", "fixture").unwrap();
    receipts
        .invite(
            &TuyuWorkDevice {
                grant_id: "fixture-grant".into(),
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
        receipts.claim("fixture-grant", "one", "same").unwrap(),
        WriteReceipt::First
    ));
    let change = format!("{scan}/check-in");
    let result = employee_call(
        &employee,
        &change,
        "POST",
        Some(json!({"action":"check-in"})),
    )
    .await;
    assert_eq!(result.0, 200);
    let checked = result.1["data"]["check_in"]["short_id"]
        .as_str()
        .unwrap()
        .to_owned();
    receipts
        .finish("fixture-grant", "one", result.0, &result.1.to_string())
        .unwrap();
    match receipts.claim("fixture-grant", "one", "same").unwrap() {
        WriteReceipt::Done(status, body) => {
            assert_eq!(status, 200);
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap()["data"]["check_in"]["short_id"],
                checked
            );
        }
        _ => panic!("重复请求应读回已确认的验票记录"),
    }
    assert_eq!(
        employee_call(
            &employee,
            &change,
            "POST",
            Some(json!({"action":"check-in"}))
        )
        .await
        .0,
        409
    );
    drop(employee);
    drop(host);
    let host = Host::new(runtime, store.clone());
    let employee = host.employee(&cid, name, &password).await.unwrap();
    assert_eq!(
        employee_call(&employee, &scan, "GET", None).await.1["data"]["check_in"]["short_id"],
        checked
    );
    let retracted = employee_call(
        &employee,
        &change,
        "POST",
        Some(json!({"action":"check-out"})),
    )
    .await;
    assert_eq!(retracted.0, 200);
    assert!(retracted.1["data"].get("check_in").is_none());
    drop(employee);
    drop(host);
    tokio::task::spawn_blocking(move || {
        let another = store
            .application_database(Application::Ticket, &other, &"a".repeat(64))
            .unwrap();
        let owned = store
            .application_database(Application::Ticket, &cid, &"b".repeat(64))
            .unwrap();
        assert_eq!(owned.name, format!("{cid}_tuyuticket"));
        assert_ne!(another.name, owned.name);
        assert!(
            postgres::Config::new()
                .host(&owned.host)
                .port(owned.port)
                .user(&owned.role)
                .password("b".repeat(64))
                .dbname(&another.name)
                .connect(postgres::NoTls)
                .is_err()
        );
        drop(cluster);
    })
    .await
    .unwrap();
}

async fn admin(host: &Host, cid: &str, method: &str, path: &str, data: Option<Value>) -> Value {
    let response = host
        .admin(
            cid,
            "manager",
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(data.map_or_else(Body::empty, |value| Body::from(value.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    assert!(
        status.is_success(),
        "{path} returned {status}: {}",
        String::from_utf8_lossy(&body)
    );
    serde_json::from_slice(&body).unwrap()
}

async fn employee_call(
    employee: &Employee,
    path: &str,
    method: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let reply = employee
        .perform(Call {
            path: path.into(),
            method: method.into(),
            query: BTreeMap::new(),
            body,
        })
        .await
        .unwrap();
    (reply.status, serde_json::from_str(&reply.body).unwrap())
}

fn seed(runtime: &Runtime, store: &Store, cid: &str, fixture: &Value, password: &str) -> Value {
    let path = runtime.data.join(cid);
    let secret = fs::read_to_string(path.join("database")).unwrap();
    let database = store
        .application_database(Application::Ticket, cid, &secret)
        .unwrap();
    let temp = path.join("storage");
    let php = runtime
        .resources
        .join("php/bin")
        .join(format!("php{}", std::env::consts::EXE_SUFFIX));
    let mut child = Command::new(php)
        .args([
            "-n",
            "-d",
            "display_errors=stderr",
            "-r",
            include_str!("seed.php").trim_start_matches("<?php"),
        ])
        .current_dir(runtime.resources.join("backend"))
        .env_remove("DATABASE_URL")
        .env("APP_ENV", "testing")
        .env(
            "APP_KEY",
            "base64:MDEyMzQ1Njc4OTAxMjM0NTY3ODkwMTIzNDU2Nzg5MDE=",
        )
        .env("JWT_SECRET", fs::read_to_string(path.join("jwt")).unwrap())
        .env("DB_DATABASE", database.name)
        .env("DB_USERNAME", database.role)
        .env("DB_PASSWORD", secret)
        .env("DB_HOST", database.host)
        .env("DB_PORT", database.port.to_string())
        .env("DB_SCHEMA", "public")
        .env("LARAVEL_STORAGE_PATH", &temp)
        .env("APP_PACKAGES_CACHE", temp.join("bootstrap/packages.php"))
        .env("APP_SERVICES_CACHE", temp.join("bootstrap/services.php"))
        .env("CACHE_STORE", "database")
        .env("FILESYSTEM_PUBLIC_DISK", "public")
        .env("FILESYSTEM_PRIVATE_DISK", "local")
        .env("QUEUE_CONNECTION", "database")
        .env("APP_DEBUG", "true")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = fixture.clone();
    input["password"] = json!(password);
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "隔离票务夹具准备失败");
    serde_json::from_slice(&output.stdout).expect("票务夹具必须返回完整 JSON")
}

fn port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
fn scratch_root() -> PathBuf {
    std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("ticket-{}", uuid::Uuid::new_v4().simple()))
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = scratch_root();
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if std::thread::panicking() && std::env::var_os("ONAPP_TEST_RETAIN").is_some() {
            eprintln!("隔离票务夹具 {}", self.0.display());
        } else {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
