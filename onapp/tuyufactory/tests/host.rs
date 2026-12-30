//! 用原版 ERPNext、新建机构库和真实员工权限验收厂家工作流。
#![allow(clippy::unwrap_used)]
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use onpsql::{
    Cluster, Store,
    db::embedded,
    institution::{Application, StaffDevice, WriteReceipt},
};
use postgres::NoTls;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tuyufactory::{
    host::{Host, Runtime},
    tuyuwork::{self, Call, Employee},
};

fn fixture() -> Value {
    serde_json::from_str(include_str!("factory.json")).unwrap()
}

#[test]
fn staff_requests_match_the_factory_golden() {
    for item in fixture()["routes"].as_array().unwrap() {
        let mut request = item.clone();
        let write = request.as_object_mut().unwrap().remove("write").unwrap();
        assert_eq!(
            tuyuwork::authorize(&request).unwrap(),
            write.as_bool().unwrap()
        );
    }
    for rejected in [
        json!({"method":"GET","path":"/api/resource/User"}),
        json!({"method":"GET","path":"/api/resource/Item","query":{"fields":"[\"*\" ]"}}),
        json!({"method":"GET","path":"/api/resource/Bin","query":{"cmd":"frappe.client.delete"}}),
        json!({"method":"GET","path":"/api/resource/Item","query":{"start":"-1"}}),
        json!({"method":"PUT","path":"/api/resource/Sales Order"}),
        json!({"method":"POST","path":"/api/resource/Sales Order","body":{
            "company":"C","customer":"A","item_code":"I","delivery_date":"2026-12-28","qty":1,"docstatus":1
        }}),
        json!({"method":"POST","path":"/api/resource/Stock Entry","body":{
            "company":"C","item_code":"I","t_warehouse":"W","qty":0
        }}),
    ] {
        assert!(tuyuwork::authorize(&rejected).is_err());
    }
    assert!(!tuyuwork::valid_employee("Administrator"));
}

#[tokio::test]
#[ignore = "使用固定 ERPNext 运行件及隔离 PostgreSQL 19.0"]
async fn factory_boots_stock_erpnext_and_keeps_drafts_in_the_institution() {
    let mut gold = fixture();
    let (room, port) = Room::new();
    let pg = PathBuf::from(std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap());
    let data = room.0.join("pgdata");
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
    let certificate = room.0.join("cert.pem");
    let key = room.0.join("key.pem");
    fs::write(&certificate, cert.cert.pem()).unwrap();
    fs::write(&key, cert.key_pair.serialize_pem()).unwrap();
    let resources = PathBuf::from(std::env::var_os("ONAPP_TEST_FACTORY_RUNTIME").unwrap());
    assert!(resources.to_string_lossy().contains(' '), "运行件路径须包含空格");
    let runtime = Runtime {
        resources,
        scripts: Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("src/frappe"),
        data: room.0.join("sites"),
        origin,
        certificate,
        key,
    };
    let host = Host::new(runtime.clone(), store.clone());
    host.verify().unwrap();
    let page = host
        .admin(
            &cid,
            "manager",
            Request::get("/desk").body(Body::empty()).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let log = fs::read_to_string(room.0.join("pgdata/postgres.log")).unwrap();
    assert!(!log.lines().any(|line| line.contains("FATAL:") && line.contains("role \"") && line.contains("does not exist")),
        "厂家首次建站不得用未分配的数据库角色连接");
    let html = to_bytes(page.into_body(), 4 * 1024 * 1024).await.unwrap();
    assert!(std::str::from_utf8(&html).unwrap().contains("/assets/"));
    let password = format!("A!{}8", uuid::Uuid::new_v4().simple());
    gold["password"] = json!(&password);
    let seed_runtime = runtime.clone();
    let directory = runtime.data.join(&cid).join("bench/sites");
    let values = gold.clone();
    let seed = tokio::task::spawn_blocking(move || seed(&seed_runtime, &directory, &values))
        .await
        .unwrap();
    let item = gold["item"].as_str().unwrap();
    let account = gold["employee"].as_str().unwrap();
    assert!(
        host.employee(&cid, account, "wrong-password")
            .await
            .is_err()
    );
    let worker = host.employee(&cid, account, &password).await.unwrap();
    let products = call(&worker, "/api/resource/Item", "GET", None).await;
    assert_eq!(products.0, 200);
    assert_eq!(products.1["data"][0]["item_code"], item);
    let inventory = call(&worker, "/api/resource/Bin", "GET", None).await;
    assert_eq!(inventory.0, 200);
    assert_eq!(
        inventory.1["data"][0]["actual_qty"].as_f64(),
        gold["stock"].as_f64()
    );
    assert_eq!(inventory.1["data"][0]["warehouse"], seed["warehouse"]);

    let warehouse = host
        .employee(&cid, gold["warehouseEmployee"].as_str().unwrap(), &password)
        .await
        .unwrap();
    let sale = json!({
        "company":gold["company"],"customer":seed["customer"],"item_code":item,
        "qty":gold["salesQuantity"],"delivery_date":"2099-01-02","warehouse":seed["warehouse"],
    });
    let denied = call(
        &warehouse,
        "/api/resource/Sales Order",
        "POST",
        Some(sale.clone()),
    )
    .await;
    assert_eq!(denied.0, 403, "原版库存岗位不可创建销售订单");
    drop(warehouse);
    let receipts = store.staff(&cid, "tuyufactory", "fixture").unwrap();
    let grant = uuid::Uuid::new_v4().to_string();
    receipts
        .invite(
            &StaffDevice {
                grant_id: grant.clone(),
                person_cid: cid.clone(),
                user_name: account.into(),
                can_charge: false,
                paired: false,
            },
            &grant,
            i64::MAX,
        )
        .unwrap();
    assert!(matches!(
        receipts.claim(&grant, "sale", "same").unwrap(),
        WriteReceipt::First
    ));
    let created = call(&worker, "/api/resource/Sales Order", "POST", Some(sale)).await;
    assert_eq!(created.0, 200, "原版销售订单草稿");
    assert_eq!(created.1["data"]["docstatus"], 0);
    assert_eq!(created.1["data"]["items"][0]["warehouse"], seed["warehouse"]);
    let order = created.1["data"]["name"].as_str().unwrap().to_owned();
    let amount = gold["salesQuantity"].as_f64().unwrap() * gold["price"].as_f64().unwrap();
    assert_eq!(created.1["data"]["grand_total"].as_f64(), Some(amount));
    assert_eq!(created.1["data"]["currency"], "CNY");
    receipts
        .finish(&grant, "sale", created.0, &created.1.to_string())
        .unwrap();
    assert!(matches!(
        receipts.claim(&grant, "sale", "same").unwrap(),
        WriteReceipt::Done(200, _)
    ));

    let stock = call(
        &worker,
        "/api/resource/Stock Entry",
        "POST",
        Some(json!({
            "company":gold["company"],"item_code":item,"t_warehouse":seed["warehouse"],"qty":3,
        })),
    )
    .await;
    assert_eq!(stock.0, 200, "原版入库草稿");
    assert_eq!(stock.1["data"]["docstatus"], 0);
    let intake = stock.1["data"]["name"].as_str().unwrap().to_owned();
    let inventory = call(&worker, "/api/resource/Bin", "GET", None).await;
    assert_eq!(
        inventory.1["data"][0]["actual_qty"].as_f64(),
        gold["stock"].as_f64()
    );
    drop(worker);
    drop(host);

    let restarted = Host::new(runtime, store.clone());
    let worker = restarted.employee(&cid, account, &password).await.unwrap();
    for (path, name) in [
        ("/api/resource/Sales Order", order),
        ("/api/resource/Stock Entry", intake),
    ] {
        let list = call(&worker, path, "GET", None).await;
        assert_eq!(list.0, 200);
        assert!(
            list.1["data"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["name"] == name)
        );
    }
    drop(worker);
    drop(restarted);

    tokio::task::spawn_blocking(move || {
        let password = "a".repeat(64);
        let factory = store
            .application_database(Application::Factory, &cid, &password)
            .unwrap();
        let other = store
            .application_database(Application::Factory, &other, &"b".repeat(64))
            .unwrap();
        assert_ne!(factory.name, other.name);
        let food = store
            .application_database(Application::Food, &cid, &"c".repeat(64))
            .unwrap();
        assert_eq!(factory.name, format!("{cid}_tuyufactory"));
        assert_ne!(factory.name, food.name);
        let mut pg = postgres::Config::new();
        pg.host(&factory.host)
            .port(port)
            .user(&factory.role)
            .password(&password)
            .dbname(&other.name);
        assert!(pg.connect(NoTls).is_err(), "厂家角色不可连接其他 CID 库");
        let mut owner = pg.dbname(&factory.name).connect(NoTls).unwrap();
        let access = owner
            .query_one(
                "SELECT current_setting('server_version_num')::integer,
                    has_database_privilege(current_user, $1::text, 'CONNECT')",
                &[&food.name],
            )
            .unwrap();
        assert_eq!(access.get::<_, i32>(0), 190000);
        assert!(!access.get::<_, bool>(1), "厂家角色不可连接同机构餐饮库");
        let drafts: i64 = owner
            .query_one(
                r#"SELECT count(*) FROM module_tuyufactory."tabSales Order""#,
                &[],
            )
            .unwrap()
            .get(0);
        assert_eq!(drafts, 1);
        drop(owner);
        drop(cluster);
    })
    .await
    .unwrap();
}

async fn call(employee: &Employee, path: &str, method: &str, body: Option<Value>) -> (u16, Value) {
    let response = employee
        .perform(Call {
            path: path.into(),
            method: method.into(),
            query: BTreeMap::new(),
            body,
        })
        .await
        .unwrap();
    (
        response.status,
        serde_json::from_str(&response.body).unwrap(),
    )
}

fn seed(runtime: &Runtime, sites: &Path, values: &Value) -> Value {
    let resources = &runtime.resources;
    let package_dir = if cfg!(windows) {
        "python/Lib/site-packages"
    } else {
        "python/lib/python3.14/site-packages"
    };
    let paths = std::env::join_paths([
        resources.join("adapter"),
        runtime.resources.join(package_dir),
        resources.join("bench/apps/frappe"),
        resources.join("bench/apps/erpnext"),
    ])
    .unwrap();
    let mut child = Command::new(
        resources
            .join("python/bin")
            .join(format!("python3{}", std::env::consts::EXE_SUFFIX)),
    )
    .args(["-B", "-c", include_str!("seed.py")])
    .current_dir(sites)
    .env("PYTHONPATH", paths)
    .env("PYTHONNOUSERSITE", "1")
    .env("TUYU_POSTGRES_ONLY", "1")
    .env("TUYU_FRAPPE_SITE", runtime.origin.host_str().unwrap())
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(values.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "原版 ERPNext 夹具初始化失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = String::from_utf8(output.stdout).unwrap();
    serde_json::from_str(
        output
            .lines()
            .find_map(|line| line.strip_prefix("ONAPP-FACTORY:"))
            .unwrap(),
    )
    .unwrap()
}

struct Room(PathBuf);

impl Room {
    fn new() -> (Self, u16) {
        let base = std::env::temp_dir().canonicalize().unwrap();
        // 定向重跑可复用本任务保留的已建站夹具。常规验收始终冷启动。
        if let Some(saved) = std::env::var_os("ONAPP_TEST_FACTORY_SITE") {
            let path = PathBuf::from(saved).canonicalize().unwrap();
            assert_eq!(path.parent(), Some(base.as_path()));
            assert!(
                path.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("factory-host-")
            );
            assert!(path.join(".factory-fixture").is_file());
            let port = fs::read_to_string(path.join("port"))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            return (Self(path), port);
        }
        let path = base.join(format!("factory-host-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&path).unwrap();
        let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        fs::write(path.join("port"), port.to_string()).unwrap();
        fs::write(path.join(".factory-fixture"), "").unwrap();
        (Self(path), port)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if std::thread::panicking() && std::env::var_os("ONAPP_TEST_FACTORY_RETAIN").is_some() {
            eprintln!("隔离厂家现场 {}", self.0.display());
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}
