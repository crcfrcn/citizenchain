//! 验证随包餐饮站点、员工流程及按机构隔离的真实 PostgreSQL。
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "staff.rs"]
mod staff;

use axum::http::{StatusCode, header};
use onpsql::{Cluster, Store, db::embedded};
use serde_json::{Value, json};
use std::{
    fs,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    time::Duration,
};

struct Scratch(PathBuf, bool);

impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("onapp-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&root).unwrap();
        Self(root, false)
    }

    fn for_food() -> Self {
        match std::env::var_os("ONAPP_TEST_SITE_FIXTURE") {
            Some(path) => {
                let root = PathBuf::from(path).canonicalize().unwrap();
                let temp = std::env::temp_dir().canonicalize().unwrap();
                assert_eq!(root.parent(), Some(temp.as_path()));
                assert!(root.join(".onapp-host-fixture").is_file());
                Self(root, true)
            }
            None => {
                let mut scratch = Self::new();
                scratch.1 = std::env::var_os("ONAPP_TEST_RETAIN").is_some();
                fs::write(scratch.0.join(".onapp-host-fixture"), "").unwrap();
                scratch
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if self.1 && std::thread::panicking() {
            eprintln!("保留隔离餐饮夹具以复验：{}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn golden() -> Value {
    serde_json::from_str(include_str!("host.json")).unwrap()
}

#[tokio::test]
#[ignore = "使用已验收运行件、工具库和专用 PostgreSQL 现场"]
async fn food_starts_stock_ury_and_keeps_the_institution_database() {
    let scratch = Scratch::for_food();
    let stock = reqwest::Url::parse(golden()["url"].as_str().unwrap()).unwrap();
    let pg_bin =
        PathBuf::from(std::env::var_os("ONPSQL_TEST_PG_BIN").expect("隔离 PostgreSQL 工具"));
    let runtime_path =
        PathBuf::from(std::env::var_os("ONAPP_TEST_RUNTIME").expect("阶段 3 运行件"));
    let port_file = scratch.0.join("postgres-port");
    let port = if let Ok(port) = fs::read_to_string(&port_file) {
        port.parse::<u16>().unwrap()
    } else {
        let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        fs::write(port_file, port.to_string()).unwrap();
        port
    };
    let database = scratch.0.join("pgdata");
    let (cluster, store) = tokio::task::spawn_blocking(move || {
        let cluster = Cluster::start(embedded::Config {
            bin: pg_bin,
            data: database,
            archive: None,
            port,
        })
        .unwrap();
        let store = Store::open(&cluster.control_url(), true).unwrap();
        (cluster, store)
    })
    .await
    .unwrap();
    let pid_file = scratch.0.join("pgdata/postmaster.pid");
    let pid = fs::read_to_string(&pid_file).unwrap();
    let pid = pid.lines().next().unwrap();
    let host = stock.host_str().unwrap().to_owned();
    let cert = rcgen::generate_simple_self_signed(vec![host.clone()]).unwrap();
    let certificate = scratch.0.join("cert.pem");
    let key = scratch.0.join("key.pem");
    fs::write(&certificate, cert.cert.pem()).unwrap();
    fs::write(&key, cert.key_pair.serialize_pem()).unwrap();
    let runtime = tuyufood::Runtime {
        resources: runtime_path,
        scripts: Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("platform/frappe"),
        data: scratch.0.join("sites"),
        origin: stock,
        certificate,
        key,
    };
    let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let other = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    let next = std::env::var_os("ONAPP_TEST_PACKAGE_NEXT").map(PathBuf::from);
    let mut guest_order: Option<(String, Value)> = None;
    for first_start in [true, false] {
        let mut start = runtime.clone();
        if let Some(bundle) = next.as_ref().filter(|_| !first_start) {
            let module = bundle.join("Contents/Resources/modules/tuyufood");
            start.resources = module.join("runtime");
            start.scripts = module.join("scripts");
            start.check(tuyufood::PROFILE).unwrap();
        }
        let installed_assets = start.resources.join("bench/sites/assets");
        let tenant_store = store.clone();
        let tenant_cid = cid.clone();
        let mut site = tokio::task::spawn_blocking(move || {
            start.start(&tenant_store, &tenant_cid, tuyufood::PROFILE)
        })
        .await
        .unwrap()
        .unwrap();
        let assets_link = runtime.data.join(&cid).join("bench/sites/assets");
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, site.address)
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(75))
            .add_root_certificate(
                reqwest::Certificate::from_pem(cert.cert.pem().as_bytes()).unwrap(),
            )
            .build()
            .unwrap();
        let mut origin = runtime.origin.clone();
        origin.set_port(Some(site.address.port())).unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(600);
        let sid = loop {
            if let Ok(sid) = tuyufood::login(&client, &origin, site.login_password()).await {
                break sid;
            }
            assert!(!site.exited().unwrap(), "餐饮运行件提前退出");
            assert!(tokio::time::Instant::now() < deadline, "餐饮运行件就绪超时");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        let result = client
            .get(
                origin
                    .join("api/method/frappe.auth.get_logged_user")
                    .unwrap(),
            )
            .header(header::COOKIE, &sid)
            .send()
            .await
            .unwrap();
        assert_eq!(result.status(), StatusCode::OK);
        assert_eq!(
            result.json::<Value>().await.unwrap()["message"],
            "Administrator"
        );
        let assets = client
            .get(origin.join("assets/assets.json").unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(assets.status(), StatusCode::OK);
        assert_eq!(fs::read_to_string(&pid_file).unwrap().lines().next(), Some(pid));
        assert_eq!(
            assets_link.canonicalize().unwrap(),
            installed_assets.canonicalize().unwrap()
        );
        let assets = assets.json::<Value>().await.unwrap();
        let scanner = assets["onapp-scanner.bundle.js"].as_str().unwrap();
        assert!(scanner.starts_with("/assets/frappe/onapp/"));
        let desk = client
            .get(origin.join("desk").unwrap())
            .header(header::COOKIE, &sid)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            desk.contains(&format!("src=\"{scanner}\"")),
            "Frappe Desk 未加载随包扫码脚本"
        );
        let mut page = client
            .get(
                origin
                    .join(golden()["workbench"].as_str().unwrap())
                    .unwrap(),
            )
            .header(header::COOKIE, &sid)
            .send()
            .await
            .unwrap();
        if page.status().is_redirection() {
            let next = origin
                .join(page.headers()[header::LOCATION].to_str().unwrap())
                .unwrap();
            assert_eq!(next.origin(), origin.origin());
            assert_eq!(next.path(), golden()["firstUse"].as_str().unwrap());
            page = client
                .get(next)
                .header(header::COOKIE, &sid)
                .send()
                .await
                .unwrap();
        }
        assert_eq!(page.status(), StatusCode::OK);
        if let Some((session, expected)) = &guest_order {
            let mut order = origin
                .join("api/method/ury.ury.api.self_ordering.get_customer_order")
                .unwrap();
            order.query_pairs_mut().append_pair("session", session);
            let restored = client
                .get(order)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json::<Value>()
                .await
                .unwrap();
            assert_eq!(
                &restored["message"], expected,
                "重启后应保留顾客的同一张订单"
            );
        }
        let guest_token = if first_start && std::env::var_os("ONAPP_TEST_EMPLOYEE").is_some() {
            Some(
                staff::exercise_native_ury(&runtime, &cid, &host, origin.clone(), client.clone())
                    .await,
            )
        } else {
            None
        };
        let tenant = store.clone();
        let selected = cid.clone();
        let credential = fs::read_to_string(runtime.data.join(&cid).join("database")).unwrap();
        tokio::task::spawn_blocking(move || {
            let database = tenant.application_database(onpsql::institution::Application::Food, &selected, &credential).unwrap();
            let mut client = postgres::Config::new().host(&database.host).port(database.port)
                .user(&database.role).dbname(&database.name).password(&credential)
                .connect(postgres::NoTls).unwrap();
            if first_start {
                client.batch_execute(
                    "CREATE TABLE IF NOT EXISTS module_ury.fixture (marker TEXT PRIMARY KEY);
                     INSERT INTO module_ury.fixture VALUES('stored-before-restart') ON CONFLICT DO NOTHING",
                ).unwrap();
            }
            let row = client.query_one("SELECT marker FROM module_ury.fixture", &[]).unwrap();
            assert_eq!(row.get::<_, String>(0), "stored-before-restart");
        })
        .await
        .unwrap();
        tokio::task::spawn_blocking(move || drop(site))
            .await
            .unwrap();
        if let Some(token) = guest_token {
            guest_order = Some(exercise_shop(&runtime, &store, &cid, &token).await);
        }
        let site_config = runtime
            .data
            .join(&cid)
            .join("bench/sites")
            .join(&host)
            .join("site_config.json");
        let mut settings: Value = serde_json::from_slice(&fs::read(&site_config).unwrap()).unwrap();
        let database = settings["db_name"].as_str().unwrap();
        assert!(database.starts_with("onpsql_"));
        if first_start {
            // 模拟已迁完机构库、餐饮站点尚未改名的恢复阶段。
            settings["db_name"] = json!(database.replacen("onpsql_", "ondb_", 1));
            fs::write(&site_config, settings.to_string()).unwrap();
        }
    }
    let owned = store.clone();
    tokio::task::spawn_blocking(move || {
        let first = owned
            .application_database(
                onpsql::institution::Application::Food,
                &cid,
                &"a".repeat(64),
            )
            .unwrap();
        let second = owned
            .application_database(
                onpsql::institution::Application::Food,
                &other,
                &"b".repeat(64),
            )
            .unwrap();
        assert_ne!(first.name, second.name);
        assert_ne!(first.role, second.role);
        let result = postgres::Config::new()
            .host(&first.host)
            .port(port)
            .user(&first.role)
            .dbname(&second.name)
            .password("a".repeat(64))
            .connect(postgres::NoTls);
        assert!(result.is_err(), "其他机构的角色无权连接目标库");
        drop(cluster);
    })
    .await
    .unwrap();
}

async fn exercise_shop(
    runtime: &tuyufood::Runtime,
    store: &Store,
    cid: &str,
    token: &str,
) -> (String, Value) {
    use axum::{body::Body, http::Request};
    let site = reqwest::Url::parse("https://shop.example.invalid").unwrap();
    let scope = runtime.data.parent().unwrap();
    fs::write(
        scope.join("shops.json"),
        json!([{
            "origin":site.origin().ascii_serialization(),
            "institutionCid":cid,"pages":["/fixture-shop"]
        }])
        .to_string(),
    )
    .unwrap();
    let shop = tuyufood::host::Host::new(runtime.clone(), store.clone());
    let page = || Request::get("/fixture-shop").body(Body::empty()).unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        if let Ok(response) = shop.public(site.clone(), page()).await {
            let data = axum::body::to_bytes(response.into_body(), 512 * 1024)
                .await
                .unwrap();
            assert!(
                std::str::from_utf8(&data)
                    .unwrap()
                    .contains("Onapp fixture shop")
            );
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "门店官网未就绪");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let wrong = reqwest::Url::parse("https://unknown.example.invalid").unwrap();
    assert!(shop.public(wrong, page()).await.is_err());
    let form = Request::post("/ordering")
        .header(header::CONTENT_TYPE,"application/x-www-form-urlencoded")
        .body(Body::from("origin=https%3A%2F%2Fshop.example.invalid&profile=Onapp+fixture+ordering&table=Onapp+fixture+table")).unwrap();
    let code = shop.admin(cid, "fixture-manager", form).await.unwrap();
    assert_eq!(code.status(), StatusCode::OK);
    let code = axum::body::to_bytes(code.into_body(), 512 * 1024)
        .await
        .unwrap();
    let code = std::str::from_utf8(&code).unwrap();
    assert!(code.contains("data:image/svg+xml;base64,"));
    assert!(code.contains("https://shop.example.invalid/order?token="));
    let screen = Request::get(format!("/order?token={token}"))
        .body(Body::empty())
        .unwrap();
    let page = shop.public(site.clone(), screen).await.unwrap();
    let page = axum::body::to_bytes(page.into_body(), 512 * 1024)
        .await
        .unwrap();
    let page = std::str::from_utf8(&page).unwrap();
    assert!(page.contains("/onapp-shop.js"));
    let csrf = page
        .split_once("window.csrf_token = \"")
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0;
    async fn exchange(
        shop: &tuyufood::host::Host,
        site: &reqwest::Url,
        request: Request<Body>,
    ) -> Value {
        let response = shop.public(site.clone(), request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 512 * 1024)
            .await
            .unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()["message"].clone()
    }
    let rpc = "/api/method/ury.ury.api.self_ordering.";
    let context = exchange(
        &shop,
        &site,
        Request::get(format!("{rpc}get_ordering_context?token={token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let session = context["session"].as_str().unwrap();
    let menu = exchange(
        &shop,
        &site,
        Request::get(format!("{rpc}get_customer_menu?session={session}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(menu["items"][0]["item"], "Onapp fixture product");
    let payload =
        json!({"session":session,"items":"[{\"item\":\"Onapp fixture product\",\"qty\":1}]"});
    let key = uuid::Uuid::new_v4().to_string();
    let send = || {
        Request::post(format!("{rpc}add_customer_items"))
            .header(header::ORIGIN, site.origin().ascii_serialization())
            .header("x-frappe-csrf-token", csrf)
            .header(header::CONTENT_TYPE, "application/json")
            .header("idempotency-key", &key)
            .body(Body::from(payload.to_string()))
            .unwrap()
    };
    let added = exchange(&shop, &site, send()).await;
    let replay = exchange(&shop, &site, send()).await;
    assert_eq!(replay, added);
    let order = exchange(
        &shop,
        &site,
        Request::get(format!("{rpc}get_customer_order?session={session}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(order["items"][0]["qty"].as_f64(), Some(1.0));
    tokio::task::spawn_blocking(move || drop(shop))
        .await
        .unwrap();
    (session.to_owned(), order)
}
