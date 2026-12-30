//! 验证随包餐饮站点、员工流程及按机构隔离的真实 PostgreSQL。
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod staff {
    // 按公开接口金标校验员工请求边界，通用 Frappe API 不向分机开放。
    #![allow(clippy::unwrap_used)]

    use serde_json::Value;
    use tuyufood::tuyuwork::{Action, Call, classify};

    #[test]
    fn staff_module_contract_matches_golden() {
        let gold: Value = serde_json::from_str(include_str!("staff.json")).unwrap();
        for (key, expected) in [("allowed", true), ("denied", false)] {
            for input in gold[key].as_array().unwrap() {
                let call: Call = serde_json::from_value(input.clone()).unwrap();
                assert_eq!(
                    classify(&call).is_some(),
                    expected,
                    "{} {}",
                    call.method,
                    call.path
                );
                if call.path.ends_with(".make_invoice") {
                    assert_eq!(classify(&call), Some(Action::Payment));
                }
            }
        }
    }

    #[tokio::test]
    async fn staff_calls_use_employee_cookie_and_server_menu_prices() {
        use axum::{
            Json, Router,
            http::{HeaderMap, StatusCode, header},
            routing::{get, post},
        };
        use serde_json::json;
        use std::net::{Ipv4Addr, TcpListener};
        let _ = rustls::crypto::ring::default_provider().install_default();
        let host = "food.example.invalid";
        let cert = rcgen::generate_simple_self_signed(vec![host.to_string()]).unwrap();
        let pem = cert.cert.pem();
        let config = axum_server::tls_rustls::RustlsConfig::from_pem(
            pem.as_bytes().to_vec(),
            cert.key_pair.serialize_pem().into_bytes(),
        )
        .await
        .unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        fn employee(headers: &HeaderMap) {
            assert_eq!(headers[header::COOKIE], "sid=fixture-staff");
            assert_eq!(headers[header::ORIGIN], "https://food.example.invalid");
        }
        let app=Router::new()
            .route("/api/method/login",post(|| async {[(header::SET_COOKIE,"sid=fixture-staff; Secure; HttpOnly")]}))
            .route("/api/method/frappe.auth.get_logged_user",get(|headers:HeaderMap|async move{
                employee(&headers); Json(json!({"message":"operator@example.invalid"}))
            }))
            .route("/api/method/ury.ury_pos.api.getPosProfile",get(|headers:HeaderMap|async move{
                employee(&headers);Json(json!({"message":{"pos_profile":"front","branch":"local","cashier":"operator","owner":"operator","waiter":"operator"}}))
            }))
            .route("/api/resource/{doctype}/{name}",get(|axum::extract::Path((doctype,name)):axum::extract::Path<(String,String)>|async move {
                match (doctype.as_str(),name.as_str()) {
                    ("POS Profile","front") => Json(json!({"data":{"customer":"walk-in","payments":[{"mode_of_payment":"Cash","default":1}]}})),
                    ("POS Invoice","fixture-order") => Json(json!({"data":{"branch":"local","customer":"walk-in","restaurant_table":null}})),
                    _ => panic!("收到未声明的资源"),
                }
            }))
            .route("/api/method/ury.ury_pos.api.get_select_field_options",get(||async{
                Json(json!({"message":[{"name":"Dine In"},{"name":"Take Away"},{"name":"Delivery"}]}))
            }))
            .route("/api/method/ury.ury_pos.api.getRestaurantMenu",get(||async{
                Json(json!({"message":{"items":[{"item":"plate","item_name":"Plate","rate":15}]}}))
            }))
            .route("/api/method/ury.ury.doctype.ury_order.ury_order.sync_order",post(|headers:HeaderMap,Json(body):Json<Value>|async move{
                employee(&headers);
                assert_eq!(body["items"][0]["rate"],15);
                assert_eq!(body["cashier"],"operator");
                assert_eq!(body["customer"],"walk-in");
                Json(json!({"message":{"name":"fixture-order"}}))
            }))
            .route("/api/method/ury.ury.doctype.ury_order.ury_order.make_invoice",post(|headers:HeaderMap,Json(body):Json<Value>|async move{
                employee(&headers);
                assert_eq!(body["customer"],"walk-in");
                assert!(body.get("additionalDiscount").is_none());
                Json(json!({"message":{"status":"Paid"}}))
            }));
        let handle = axum_server::Handle::new();
        let server = tokio::spawn(
            axum_server::from_tcp_rustls(listener, config)
                .unwrap()
                .handle(handle.clone())
                .serve(app.into_make_service()),
        );
        assert_eq!(handle.listening().await, Some(address));
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve(host, address)
            .add_root_certificate(reqwest::Certificate::from_pem(pem.as_bytes()).unwrap())
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let origin = reqwest::Url::parse(&format!("https://{host}:{}", address.port())).unwrap();
        assert!(
            tuyufood::tuyuwork::Employee::login(
                client.clone(),
                origin.clone(),
                format!("https://{host}"),
                "Administrator",
                "fixture"
            )
            .await
            .is_err()
        );
        let session = tuyufood::tuyuwork::Employee::login(
            client,
            origin,
            format!("https://{host}"),
            "operator@example.invalid",
            "fixture",
        )
        .await
        .unwrap();
        for (rpc, body, message) in [
            (
                "sync_order",
                json!({"cashier":"spoof","customer":"spoof","items":[{"item":"plate","qty":1,"rate":0.1}]}),
                json!({"name":"fixture-order"}),
            ),
            (
                "make_invoice",
                json!({"invoice":"fixture-order","customer":"spoof","payments":[{"amount":15}],"additionalDiscount":100}),
                json!({"status":"Paid"}),
            ),
        ] {
            let call=serde_json::from_value(json!({"path":format!("/api/method/ury.ury.doctype.ury_order.ury_order.{rpc}"),"method":"POST","body":body})).unwrap();
            let reply = session.perform(call).await.unwrap();
            assert_eq!(reply.status, StatusCode::OK.as_u16());
            assert_eq!(
                serde_json::from_str::<Value>(&reply.body).unwrap()["message"],
                message
            );
        }
        handle.graceful_shutdown(Some(std::time::Duration::from_secs(1)));
        server.await.unwrap().unwrap();
    }

    /// 在锁定的 Frappe/URY 站点中以分店收银员身份走员工桥接。
    pub(super) async fn exercise_native_ury(
        runtime: &tuyufood::Runtime,
        cid: &str,
        host: &str,
        origin: reqwest::Url,
        client: reqwest::Client,
    ) -> String {
        use serde_json::json;
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let password = format!("Aa!{}9", uuid::Uuid::new_v4().simple());
        let settings = json!({"password":password});
        let sites = runtime.data.join(cid).join("bench/sites");
        let resources = runtime.resources.clone();
        let host_name = host.to_owned();
        let guest_token = tokio::task::spawn_blocking(move || {
            let python = resources.join("python");
            let paths = ["frappe", "erpnext", "hrms", "ury"]
                .map(|name| resources.join("bench/apps").join(name));
            let mut subprocess = Command::new(python.join("bin/python3"))
                .args(["-B", "-c", include_str!("seed.py")])
                .current_dir(sites)
                .env("PYTHONPATH", std::env::join_paths(paths).unwrap())
                .env("PYTHONNOUSERSITE", "1")
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .env("TUYU_POSTGRES_ONLY", "1")
                .env("TUYU_FRAPPE_SITE", host_name)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut input = subprocess.stdin.take().unwrap();
            input.write_all(settings.to_string().as_bytes()).unwrap();
            drop(input);
            let output = subprocess.wait_with_output().unwrap();
            assert!(output.status.success(), "原版餐饮员工夹具准备失败");
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .find_map(|line| line.strip_prefix("ONAPP-FIXTURE:"))
                .expect("原版 URY 桌码生成")
                .to_owned()
        })
        .await
        .unwrap();
        let employee = tuyufood::tuyuwork::Employee::login(
            client,
            origin,
            format!("https://{host}"),
            "e2e_p0_p1_cashier@example.com",
            &password,
        )
        .await
        .unwrap();
        async fn perform(
            employee: &tuyufood::tuyuwork::Employee,
            path: &str,
            method: &str,
            query: Value,
            body: Value,
        ) -> Value {
            let call =
                serde_json::from_value(json!({"path":path,"method":method,"query":query,"body":body}))
                    .unwrap();
            let reply = employee.perform(call).await.unwrap();
            assert_eq!(reply.status, 200, "原版餐饮拒绝 {}", path);
            serde_json::from_str::<Value>(&reply.body).unwrap()["message"].clone()
        }
        let profile = perform(
            &employee,
            "/api/method/ury.ury_pos.api.getPosProfile",
            "GET",
            json!({}),
            Value::Null,
        )
        .await;
        assert_eq!(profile["waiter"], "e2e_p0_p1_cashier@example.com");
        let menu = perform(
            &employee,
            "/api/method/ury.ury_pos.api.getRestaurantMenu",
            "GET",
            json!({"order_type":"Take Away"}),
            Value::Null,
        )
        .await;
        assert_eq!(menu["items"][0]["item"], "Onapp fixture product");
        let order=perform(&employee,"/api/method/ury.ury.doctype.ury_order.ury_order.sync_order","POST",json!({}),
            json!({"items":[{"item":"Onapp fixture product","qty":1}],"no_of_pax":1,"order_type":"Delivery",
                "mode_of_payment":"","last_invoice":null,"invoice":null})).await;
        let id = order["name"].as_str().expect("餐饮创建订单后返回原单号");
        let items = perform(
            &employee,
            "/api/method/ury.ury_pos.api.getPosInvoiceItems",
            "GET",
            json!({"invoice":id}),
            Value::Null,
        )
        .await;
        assert_eq!(items[0][0]["qty"].as_f64(), Some(1.0));
        let amount = order["rounded_total"]
            .as_f64()
            .or_else(|| order["grand_total"].as_f64())
            .expect("原版订单金额");
        perform(
            &employee,
            "/api/method/ury.ury.doctype.ury_order.ury_order.make_invoice",
            "POST",
            json!({}),
            json!({"invoice":id,"payments":[{"mode_of_payment":"Cash","amount":amount}]}),
        )
        .await;
        let paid = perform(
            &employee,
            "/api/method/ury.ury_pos.api.getPosInvoice",
            "GET",
            json!({"status":"Recently Paid","limit":"10","limit_start":"0"}),
            Value::Null,
        )
        .await;
        assert!(
            paid["data"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["name"] == id && row["order_type"] == "Delivery")
        );
        guest_token
    }
}

use axum::http::{StatusCode, header};
use onpsql::{Cluster, Store, db::embedded};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Command, Stdio},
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

const RECOVERY_MARKER: &str = "isolated-recovery-marker";

fn recover_partial_fixture(runtime: &tuyufood::Runtime, store: &Store, cid: &str) {
    // 本入口仅用于本测试新建的隔离库，不接受现有站点路径。
    let password = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let database = store.application_database(onpsql::institution::Application::Food, cid, &password).unwrap();
    let mut db = postgres::Config::new().host(&database.host).port(database.port)
        .user(&database.role).dbname(&database.name).password(&password).connect(postgres::NoTls).unwrap();
    db.batch_execute("CREATE UNLOGGED TABLE module_tuyufood.__tuyu_cache (
        cache_key text PRIMARY KEY, cache_value bytea NOT NULL, expires_at timestamptz);
        CREATE TABLE module_tuyufood.__tuyu_jobs (
        job_id uuid PRIMARY KEY, queue_name text NOT NULL, method text NOT NULL, payload bytea NOT NULL,
        status text NOT NULL DEFAULT 'queued', created_at timestamptz NOT NULL DEFAULT now(),
        started_at timestamptz, finished_at timestamptz, error text);").unwrap();
    db.execute("INSERT INTO module_tuyufood.__tuyu_cache VALUES ($1, $2, NULL)",
        &[&RECOVERY_MARKER, &&b"preserved"[..]]).unwrap();
    let data = runtime.data.join(cid);
    let sites = data.join("bench/sites");
    let host = runtime.origin.host_str().unwrap();
    let site = sites.join(host);
    assert!(!site.exists());
    fs::create_dir_all(&site).unwrap();
    private::write_secret_bytes_atomic(&data.join("database"), password.as_bytes()).unwrap();
    let settings = json!({"db_type":"postgres","db_name":database.name,"db_user":database.role,
        "db_password":password,"db_host":database.host,"db_port":database.port});
    private::write_secret_bytes_atomic(&site.join("site_config.json"), settings.to_string().as_bytes()).unwrap();

    let mut guarded = runtime.start(store, cid, tuyufood::PROFILE).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !guarded.exited().unwrap() {
        assert!(std::time::Instant::now() < deadline, "半初始化夹具应由普通启动拒绝");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!site.join(".onapp-runtime.json").exists());
    let tables: Vec<String> = db.query("SELECT tablename FROM pg_tables WHERE schemaname='module_tuyufood' ORDER BY tablename", &[])
        .unwrap().into_iter().map(|row| row.get(0)).collect();
    assert_eq!(tables, ["__tuyu_cache", "__tuyu_jobs"]);

    let python = runtime.resources.join("python/bin").join(format!("python3{}", std::env::consts::EXE_SUFFIX));
    let config = json!({"site":host,"runtime":runtime.resources,"sites":sites,"scripts":runtime.scripts,"python":python,
        "apps":tuyufood::PROFILE.apps,"setup":tuyufood::PROFILE.setup,"schema":"module_tuyufood",
        "database":database.name,"database_role":database.role,"database_password":password,
        "database_host":database.host,"database_port":database.port,"administrator_password":guarded.login_password()});
    let mut recovery = Command::new(&python).arg("-B").arg("-c").arg(r#"
import json, sys
from pathlib import Path
config = json.load(sys.stdin)
sys.path.insert(0, config['scripts'])
from common import run_bench
from runtime import runtime_environment, verify_site_database
sites = Path(config['sites'])
site = config['site']
verify_site_database(sites / site / 'site_config.json', config['database'], config['database_role'])
env = runtime_environment(config, Path(config['runtime']), Path(config['scripts']))
python = config['python']
run_bench(python, sites, env, 'new-site', site, '--force', '--no-setup-db', '--db-type', 'postgres',
          '--db-host', config['database_host'], '--db-port', str(config['database_port']),
          '--db-name', config['database'], '--db-user', config['database_role'],
          '--db-password', config['database_password'], '--admin-password', config['administrator_password'])
for app in config['apps'][1:]:
    run_bench(python, sites, env, '--site', site, 'install-app', app)
for setup in config['setup']:
    run_bench(python, sites, env, '--site', site, *setup)
"#).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let mut input = recovery.stdin.take().unwrap();
    serde_json::to_writer(&mut input, &config).unwrap();
    input.flush().unwrap();
    drop(input);
    assert!(recovery.wait().unwrap().success(), "隔离餐饮半初始化恢复失败");
    assert!(db.query_one("SELECT to_regclass('module_tuyufood.\"tabSingles\"') IS NOT NULL", &[])
        .unwrap().get::<_, bool>(0));
    // 初始站点没有任务；Frappe 安装应用时可在原表中登记新任务。
    let jobs_ready: bool = db.query_one("SELECT to_regclass('module_tuyufood.__tuyu_jobs') IS NOT NULL", &[])
        .unwrap().get(0);
    assert!(jobs_ready, "恢复必须保留任务表");
    let marker: Vec<u8> = db.query_one("SELECT cache_value FROM module_tuyufood.__tuyu_cache WHERE cache_key=$1",
        &[&RECOVERY_MARKER]).unwrap().get(0);
    assert_eq!(marker, b"preserved");
    println!("隔离餐饮半初始化已恢复：原缓存记录保留，任务表完整，基础表已建成");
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
    assert!(runtime_path.to_string_lossy().contains(' '), "运行件路径须包含空格");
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
        let store = Store::open(&cluster.maintenance_url()).unwrap();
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
            .join("src/frappe"),
        data: scratch.0.join("sites"),
        origin: stock,
        certificate,
        key,
    };
    let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let other = genesis::cid::official_derive::city_registry_cid(b"GZ001").unwrap();
    let recover_partial = std::env::var_os("ONAPP_TEST_RECOVER_PARTIAL").is_some();
    if recover_partial {
        let (fixture_runtime, fixture_store, fixture_cid) = (runtime.clone(), store.clone(), cid.clone());
        tokio::task::spawn_blocking(move || recover_partial_fixture(&fixture_runtime, &fixture_store, &fixture_cid))
            .await.unwrap();
    }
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
                .join("/api/onapp/tuyufood/ordering/get_customer_order")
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
            let ready: bool = client.query_one(
                "SELECT to_regclass('module_tuyufood.\"tabSingles\"') IS NOT NULL", &[]
            ).unwrap().get(0);
            assert!(ready, "Frappe 基础表须已建成");
            if first_start {
                client.batch_execute(
                    "CREATE TABLE IF NOT EXISTS module_tuyufood.fixture (marker TEXT PRIMARY KEY);
                     INSERT INTO module_tuyufood.fixture VALUES('stored-before-restart') ON CONFLICT DO NOTHING",
                ).unwrap();
            }
            let row = client.query_one("SELECT marker FROM module_tuyufood.fixture", &[]).unwrap();
            assert_eq!(row.get::<_, String>(0), "stored-before-restart");
            if recover_partial {
                let retained: Vec<u8> = client.query_one(
                    "SELECT cache_value FROM module_tuyufood.__tuyu_cache WHERE cache_key=$1",
                    &[&RECOVERY_MARKER],
                ).unwrap().get(0);
                assert_eq!(retained, b"preserved", "迁移和重启必须保留恢复前的缓存记录");
            }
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
        let settings: Value = serde_json::from_slice(&fs::read(&site_config).unwrap()).unwrap();
        assert_eq!(settings["db_name"], format!("{cid}_tuyufood"));
        if recover_partial {
            assert_eq!(settings["installed_apps"], json!(tuyufood::PROFILE.apps));
        }
    }
    let log = fs::read_to_string(scratch.0.join("pgdata/postgres.log")).unwrap();
    assert!(!log.lines().any(|line| line.contains("FATAL:") && line.contains("role \"") && line.contains("does not exist")),
        "干净站点建站不得使用未分配的数据库角色");

    // 独立机构模拟半初始化，确认启动保护保留原资料。
    let partial_store = store.clone();
    let partial_cid = other.clone();
    tokio::task::spawn_blocking(move || {
        let fixture_password = "b".repeat(64);
        let partial = partial_store.application_database(onpsql::institution::Application::Food, &partial_cid, &fixture_password).unwrap();
        let mut partial_db = postgres::Config::new().host(&partial.host).port(partial.port)
            .user(&partial.role).dbname(&partial.name).password(&fixture_password).connect(postgres::NoTls).unwrap();
        partial_db.batch_execute("CREATE TABLE module_tuyufood.fixture(marker TEXT PRIMARY KEY);
            INSERT INTO module_tuyufood.fixture VALUES ('before-bootstrap');").unwrap();
        let partial_data = runtime.data.join(&partial_cid);
        private::Directory::open(&partial_data, true).unwrap();
        private::write_secret_bytes_atomic(&partial_data.join("database"), fixture_password.as_bytes()).unwrap();
        let mut partial_site = runtime.start(&partial_store, &partial_cid, tuyufood::PROFILE).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !partial_site.exited().unwrap() {
            assert!(std::time::Instant::now() < deadline, "半初始化站点须停止启动");
            std::thread::sleep(Duration::from_millis(100));
        }
        let retained: String = partial_db.query_one("SELECT marker FROM module_tuyufood.fixture", &[]).unwrap().get(0);
        assert_eq!(retained, "before-bootstrap");
        let ready: bool = partial_db.query_one(
            "SELECT to_regclass('module_tuyufood.\"tabSingles\"') IS NOT NULL", &[]
        ).unwrap().get(0);
        assert!(!ready, "半初始化站点禁止继续建表");
    }).await.unwrap();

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
    let rpc = "/api/onapp/tuyufood/ordering/";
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
