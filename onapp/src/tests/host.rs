//! 用独立数据目录回归默认挂载、登录和会话隔离。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::{
    modules::{self, Backend, Config, Operation},
    session::Auth,
    web,
};
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
    response::{IntoResponse, Response},
};
use onpsql::Store;
use serde_json::{Value, json};
use std::{
    fs,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tower::ServiceExt;

pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("onapp-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn golden() -> Value {
    serde_json::from_str(include_str!("host.gold.json")).unwrap()
}

fn fixture(root: &Path) -> Config {
    let gold = golden();
    let assets = root.join("frontend");
    fs::create_dir_all(&assets).unwrap();
    fs::write(assets.join("index.html"), "<div id=\"root\"></div>").unwrap();
    let module = json!([{
        "id": gold["id"], "name": gold["name"], "icon": gold["icon"], "url": gold["url"]
    }]);
    fs::write(root.join("modules.json"), module.to_string()).unwrap();
    assert!(Config::load(root, root, "uninstalled").is_err());
    Config::load(root, root, "example").unwrap()
}

#[test]
fn module_keeps_its_public_url_when_system_forwards_to_loopback() {
    let scratch = Scratch::new();
    let config = fixture(&scratch.0);
    assert_eq!(config.listen, "0.0.0.0:443".parse().unwrap());
    private::Directory::open(&config.data, true).unwrap();
    let path = config.data.join("listen");
    fs::write(&path, "127.0.0.1:8446\n").unwrap();
    let forwarded = Config::load(&scratch.0, &scratch.0, "example").unwrap();
    assert_eq!(forwarded.listen, "127.0.0.1:8446".parse().unwrap());
    assert_eq!(forwarded.origin, config.origin);
    fs::write(path, "0.0.0.0:8446").unwrap();
    assert!(Config::load(&scratch.0, &scratch.0, "example").is_err());
}

#[tokio::test]
async fn tuyuwork_routes_only_use_the_new_namespace() {
    let scratch = Scratch::new();
    let config = fixture(&scratch.0);
    let auth = Auth {
        store: Store::empty(),
        genesis: [7; 32],
        module_id: Arc::from(config.module.id.as_str()),
        origin: Arc::from(config.origin.origin().ascii_serialization()),
    };
    let app = web::router(web::App::new(config, auth, Arc::new(Example)));
    for (path, status) in [
        ("/tuyuwork", StatusCode::OK),
        ("/api/onapp/host/health", StatusCode::NO_CONTENT),
        ("/api/onapp/tuyuwork/devices", StatusCode::UNAUTHORIZED),
        ("/staff", StatusCode::SEE_OTHER),
        ("/api/staff/devices", StatusCode::SEE_OTHER),
        ("/api/onapp/staff/devices", StatusCode::SEE_OTHER),
    ] {
        let response = app.clone().oneshot(Request::get(path)
            .header(header::HOST, "app.example.invalid")
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), status, "{path}");
        if path == "/api/onapp/tuyuwork/devices" {
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }
    let removed_call = app.clone().oneshot(Request::post("/api/onapp/tuyuwork/call")
        .header(header::HOST, "app.example.invalid")
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(removed_call.status(), StatusCode::NOT_FOUND);
    let old_login = app.clone().oneshot(Request::post("/api/onapp/tuyuwork/session")
        .header(header::HOST, "app.example.invalid")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({
            "institutionCid":"institution","grantId":"grant","deviceId":"device",
            "requestId":"request","signature":"fixture","password":"fixture"
        }).to_string())).unwrap()).await.unwrap();
    assert_eq!(old_login.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let old_header = app.clone().oneshot(Request::post("/api/onapp/tuyuwork/logout")
        .header(header::HOST, "app.example.invalid")
        .header("x-staff-institution", "fixture")
        .header(header::AUTHORIZATION, format!("Bearer {}", "2".repeat(64)))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(old_header.status(), StatusCode::UNAUTHORIZED);
    let body = axum::body::to_bytes(old_header.into_body(), 4096).await.unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"message":"员工会话已失效"}));
}

#[tokio::test]
async fn public_host_routes_and_scope_match_golden() {
    let scratch = Scratch::new();
    let config = fixture(&scratch.0);
    let gold = golden();
    let auth = Auth {
        store: Store::empty(),
        genesis: [7; 32],
        module_id: Arc::from(config.module.id.as_str()),
        origin: Arc::from(config.origin.origin().ascii_serialization()),
    };
    let app = web::router(web::App::new(config, auth, Arc::new(Example)));
    let key = |name: &str| gold[name].as_str().unwrap();
    for route in ["login", "registration"] {
        let request = Request::get(key(route))
            .header(header::HOST, "app.example.invalid")
            .body(Body::empty())
            .unwrap();
        let result = app.clone().oneshot(request).await.unwrap();
        assert_eq!(result.status(), StatusCode::OK);
        let cookie = result.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.starts_with(&format!("{}=", key("flowCookie"))));
        assert!(cookie.contains("; Secure; HttpOnly; SameSite=Strict;"));
        let flow = cookie.split(';').next().unwrap();
        let req = Request::get("/api/onapp/registration/choices")
            .header(header::HOST, "app.example.invalid")
            .header(header::COOKIE, flow)
            .body(Body::empty())
            .unwrap();
        let result = app.clone().oneshot(req).await.unwrap();
        assert_eq!(result.status(), StatusCode::OK);
        let body = axum::body::to_bytes(result.into_body(), 65536)
            .await
            .unwrap();
        let choices: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(choices["minimumAdministrators"], 2);
        let kinds = choices["kinds"].as_array().unwrap();
        assert!(kinds.iter().any(|kind| kind["code"] == "SFLP"));
        for school in ["SUN", "JUN", "SFSC", "JSCH"] {
            assert!(kinds.iter().all(|kind| kind["code"] != school));
        }
        let retired = app.clone().oneshot(
            Request::get("/api/onapp/registration/check-name?name=Example&field=full&trade=true")
                .header(header::HOST, "app.example.invalid")
                .header(header::COOKIE, flow)
                .body(Body::empty()).unwrap(),
        ).await.unwrap();
        assert_eq!(retired.status(), StatusCode::NOT_FOUND);
    }
    for (route, expected) in [
        (key("health"), StatusCode::NO_CONTENT),
        (crate::modules::CITIZENPAY_MANIFEST, StatusCode::NOT_FOUND),
        (key("workbench"), StatusCode::SEE_OTHER),
        ("/api/onapp/registration/choices", StatusCode::UNAUTHORIZED),
        ("/api/onapp/registration/check-trade-name?name=Example", StatusCode::UNAUTHORIZED),
    ] {
        let result = app
            .clone()
            .oneshot(
                Request::get(route)
                    .header(header::HOST, "app.example.invalid")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(result.status(), expected);
        if route == key("workbench") {
            assert_eq!(result.headers()[header::LOCATION], key("login"));
        }
    }
    let body = json!({"requestId":"00000000-0000-4000-8000-000000000000","response":"fixture"})
        .to_string();
    let result = app
        .oneshot(
            Request::post("/api/onapp/registration/submit")
                .header(header::HOST, "app.example.invalid")
                .header(header::ORIGIN, "https://unrelated.invalid")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::FORBIDDEN);
}

#[cfg(feature = "tuyufood")]
#[tokio::test]
async fn merchant_restaurant_entry_requires_a_host_session() {
    merchant_entry_requires_a_host_session(tuyufood::host::ID, tuyufood::host::ORIGIN, tuyufood::host::ENTRY).await;
}

#[cfg(feature = "tuyuhotel")]
#[tokio::test]
async fn merchant_hotel_entry_requires_a_host_session() {
    merchant_entry_requires_a_host_session(tuyuhotel::host::ID, tuyuhotel::host::ORIGIN, tuyuhotel::host::ENTRY).await;
}

#[cfg(any(feature = "tuyufood", feature = "tuyuhotel"))]
async fn merchant_entry_requires_a_host_session(id: &str, origin: &str, native_entry: &str) {
    let scratch = Scratch::new();
    let mut config = fixture(&scratch.0);
    config.module.id = id.into();
    config.module.url = origin.into();
    config.origin = origin.parse().unwrap();
    let host = config.origin.host_str().unwrap().to_owned();
    let auth = Auth {
        store: Store::empty(),
        genesis: [7; 32],
        module_id: Arc::from(config.module.id.as_str()),
        origin: Arc::from(config.origin.origin().ascii_serialization()),
    };
    let backend = modules::backend(&config, &auth.store).unwrap();
    assert_eq!(backend.business_entry(), Some(native_entry));
    let app = web::router(web::App::new(config, auth, backend));
    let request = |path| Request::get(path)
        .header(header::HOST, host.as_str())
        .body(Body::empty()).unwrap();
    let page = app.clone().oneshot(request("/login")).await.unwrap();
    let flow = page.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap();
    let boot = app.clone().oneshot(Request::get("/api/onapp/host/boot")
        .header(header::HOST, host.as_str()).header(header::COOKIE, flow)
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(boot.status(), StatusCode::OK);
    let body = axum::body::to_bytes(boot.into_body(), 8192).await.unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["workbench"], "/onapp");
    let entry = app.oneshot(request("/onapp")).await.unwrap();
    assert_eq!(entry.headers()[header::LOCATION], "/login");
}

#[tokio::test]
async fn merchant_mounts_only_the_node_login_contract() {
    let scratch = Scratch::new();
    let config = fixture(&scratch.0);
    let auth = Auth {
        store: Store::empty(),
        genesis: [7; 32],
        module_id: Arc::from(config.module.id.as_str()),
        origin: Arc::from(config.origin.origin().ascii_serialization()),
    };
    let app = web::router(web::App::new(config, auth, Arc::new(Example)));
    let fixture = golden();
    let login_page = app.clone().oneshot(Request::get("/login")
        .header(header::HOST, "app.example.invalid").body(Body::empty()).unwrap()).await.unwrap();
    let cookie = login_page.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap();
    let payload = json!({"identityQr":"synthetic","origin":"https://app.example.invalid","sessionId":"session"});
    let mut fields: Vec<_> = payload.as_object().unwrap().keys().collect();
    fields.sort();
    assert_eq!(json!(fields), fixture["signRequestFields"]);
    let request = |path: &str, origin: &str, data: &Value| Request::post(path)
        .header(header::HOST, "app.example.invalid")
        .header(header::ORIGIN, origin)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(data.to_string()))
        .unwrap();
    let path = fixture["signRequest"].as_str().unwrap();
    let response = app.clone().oneshot(request(path, "https://other.example.invalid", &payload)).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let mut removed_field = payload.clone();
    removed_field[fixture["removedSignRequestField"].as_str().unwrap()] = json!("synthetic");
    let rejected = app.clone().oneshot(request(path, "https://app.example.invalid", &removed_field)).await.unwrap();
    assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY);
    for verb in ["challenge", "login"] {
        let path = format!("/api/onapp/host/{verb}");
        let response = app.clone().oneshot(request(&path, "https://app.example.invalid", &payload)).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}

#[cfg(all(unix, feature = "all"))]
#[tokio::test]
#[ignore = "需要本轮独占的 PostgreSQL 测试库"]
async fn merchant_hosts_keep_wallet_challenges_and_sessions_in_scope() {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use crate::session::merchant::{FLOW_COOKIE, SESSION_COOKIE};
    use sha2::{Digest, Sha256};
    use sp_core::{Pair, sr25519};

    struct BusinessFixture {
        entry: &'static str,
        binding: uuid::Uuid,
        session: std::sync::Mutex<Option<(String, String)>>,
    }

    impl Backend for BusinessFixture {
        fn verify(&self) -> Result<(), String> { Ok(()) }
        fn workbench(&self) -> &'static str { modules::BUSINESS }
        fn business_entry(&self) -> Option<&'static str> { Some(self.entry) }
        fn business_session<'a>(&'a self, cid: &'a str, key: &'a str) -> Operation<'a, (uuid::Uuid, &'static str)> {
            Box::pin(async move {
                if self.session.lock().unwrap().as_ref().is_some_and(|(owner, digest)| owner == cid && digest == key) {
                    Ok((self.binding, self.entry))
                } else {
                    Err(web::fail(StatusCode::UNAUTHORIZED, "业务会话已结束"))
                }
            })
        }
        fn admin<'a>(&'a self, _: &'a str, _: &'a str, _: Request<Body>) -> Operation<'a, Response> {
            Box::pin(async { Err(web::fail(StatusCode::NOT_FOUND, "业务路径不存在")) })
        }
        fn public(&self, _: reqwest::Url, _: Request<Body>) -> Operation<'_, Response> {
            Box::pin(async { Err(web::fail(StatusCode::NOT_FOUND, "业务域名不匹配")) })
        }
        fn logout<'a>(&'a self, key: &'a str) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
            Box::pin(async move {
                let mut session = self.session.lock().unwrap();
                if session.as_ref().is_some_and(|(_, digest)| digest == key) { *session = None; }
            })
        }
    }

    let socket = PathBuf::from(std::env::var_os("ONAPP_TEST_SESSION_SOCKET").unwrap());
    assert!(socket.is_absolute());
    let mut db = postgres::Config::new();
    db.host_path(socket)
        .port(28761)
        .user("onapp_test")
        .dbname("onapp_test_merchant");
    let store = Store::isolated(db).unwrap();
    let scratch = Scratch::new();
    fs::create_dir(scratch.0.join("frontend")).unwrap();
    fs::write(scratch.0.join("frontend/index.html"), "<div id=\"root\"></div>").unwrap();

    let manifests = [
        include_str!("../../tuyuticket/module.toml"),
        include_str!("../../tuyutour/module.toml"),
        include_str!("../../tuyuhotel/module.toml"),
        include_str!("../../tuyufood/module.toml"),
        include_str!("../../tuyufactory/module.toml"),
    ];
    let catalog = manifests.map(|manifest| {
        let fields = manifest
            .lines()
            .filter_map(|line| line.split_once(" = "))
            .collect::<std::collections::BTreeMap<_, _>>();
        json!({
            "id": serde_json::from_str::<String>(fields["id"]).unwrap(),
            "name": serde_json::from_str::<String>(fields["name"]).unwrap(),
            "icon": serde_json::from_str::<String>(fields["icon"]).unwrap(),
            "url": serde_json::from_str::<String>(fields["url"]).unwrap(),
        })
    });
    fs::write(scratch.0.join("modules.json"), serde_json::to_vec(&catalog).unwrap()).unwrap();

    let genesis = [7; 32];
    let chain = format!("0x{}", hex::encode(genesis));
    let cid = "GZ018-SFGYR-201206100-2026";
    let wallet = sr25519::Pair::from_seed(&[17; 32]);
    let account = format!("0x{}", hex::encode(wallet.public().0));
    let mut sessions = Vec::new();
    for module in &catalog {
        let id = module["id"].as_str().unwrap();
        let config = Config::load(&scratch.0, &scratch.0, id).unwrap();
        let host = config.origin.host_str().unwrap().to_owned();
        let origin = config.origin.origin().ascii_serialization();
        let delivered = match id {
            "tuyuticket" | "tuyutour" => true,
            "tuyufood" => cfg!(feature = "tuyufood"),
            "tuyuhotel" => cfg!(feature = "tuyuhotel"),
            "tuyufactory" => cfg!(feature = "tuyufactory"),
            _ => false,
        };
        assert_eq!(modules::supports(id), delivered, "{id}");
        let business = if delivered {
            let native = modules::backend(&config, &store).unwrap();
            let entry = native.business_entry().unwrap();
            if id == "tuyufood" { assert_eq!(entry, "/ury/dashboard"); }
            Some(Arc::new(BusinessFixture { entry, binding: uuid::Uuid::new_v4(), session: Default::default() }))
        } else { None };
        let backend: Arc<dyn Backend> = match &business {
            Some(fixture) => fixture.clone(),
            None => Arc::new(Example),
        };
        let workbench = backend.workbench();
        let auth = Auth {
            store: store.clone(),
            genesis,
            module_id: Arc::from(id),
            origin: Arc::from(origin.as_str()),
        };
        let app = web::router(web::App::new(config, auth, backend));
        let page = app.clone().oneshot(Request::get("/login").header(header::HOST, &host)
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(page.status(), StatusCode::OK, "{id}");
        let flow_cookie = page.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap();
        let flow = uuid::Uuid::parse_str(flow_cookie.strip_prefix(&format!("{FLOW_COOKIE}=")).unwrap()).unwrap();
        let browser = "fixture-browser";
        let scoped_flow = format!("{flow}:{browser}");
        let challenge = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().timestamp();
        let expires = now + 120;
        let records = store.application(cid, id, chain.clone(), true).unwrap();
        records.initialize().unwrap();
        records.put_challenge(&challenge, &scoped_flow, cid, &account, now, expires).unwrap();

        let poll = |session| Request::get(format!("/api/node/auth/qr/result?challengeId={challenge}&sessionId={session}&candidateCid={cid}"))
            .header(header::HOST, &host).header(header::COOKIE, flow_cookie)
            .body(Body::empty()).unwrap();
        let pending = app.clone().oneshot(poll(browser)).await.unwrap();
        assert_eq!(pending.status(), StatusCode::OK, "{id}");
        let body: Value = serde_json::from_slice(&axum::body::to_bytes(pending.into_body(), 8192).await.unwrap()).unwrap();
        assert_eq!(body["data"]["status"], "PENDING", "{id}");
        assert_eq!(app.clone().oneshot(poll("another-browser")).await.unwrap().status(), StatusCode::NOT_FOUND, "{id}");

        let message = nodeon::qr::build_signature_message(
            nodeon::qr::QrKind::SignResponse, &challenge, Some("https://other.example.invalid"), Some(expires), &account,
        );
        let signature = wallet.sign(message.as_bytes()).0;
        let wire = json!({"p":"QR_V1","k":2,"i":challenge,"e":expires,
            "b":{"u":URL_SAFE_NO_PAD.encode(wallet.public().0),"s":URL_SAFE_NO_PAD.encode(signature)}});
        let request = Request::post("/api/node/auth/qr/complete")
            .header(header::HOST, &host).header(header::ORIGIN, &origin)
            .header(header::COOKIE, flow_cookie).header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"challengeId":challenge,"sessionId":browser,"candidateCid":cid,
                "accountId":account,"signature":format!("0x{}", hex::encode(signature)), "response":wire.to_string()})
                .to_string())).unwrap();
        let rejected = app.clone().oneshot(request).await.unwrap();
        assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY, "{id}");
        assert!(!rejected.headers().contains_key(header::SET_COOKIE), "{id}");

        // 夹具从链上岗位核验后的持久化入口开始，后续请求走真实宿主路由。
        let token = format!("{cid}.{}", uuid::Uuid::new_v4().simple());
        let digest = hex::encode(Sha256::digest(token.as_bytes()));
        records.redeem_challenge(&challenge, &scoped_flow, &digest, now, now + 900).unwrap();
        if let Some(fixture) = &business {
            *fixture.session.lock().unwrap() = Some((cid.into(), digest.clone()));
        }
        assert!(records.redeem_challenge(&challenge, &scoped_flow, &digest, now, now + 900).is_err(), "{id}");
        assert_eq!(records.session_actor(&digest, now).unwrap(), Some((cid.to_owned(), account.clone())), "{id}");
        assert_eq!(app.clone().oneshot(poll(browser)).await.unwrap().status(), StatusCode::NOT_FOUND, "{id}");

        let submit_request = Request::post("/api/onapp/registration/submit")
            .header(header::HOST, &host).header(header::ORIGIN, &origin)
            .header(header::COOKIE, flow_cookie).header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"requestId":uuid::Uuid::new_v4().to_string(),"response":"fixture"}).to_string()))
            .unwrap();
        let missing = app.clone().oneshot(submit_request).await.unwrap();
        assert_eq!(missing.status(), StatusCode::BAD_REQUEST, "{id}");
        println!("{id} {origin} {workbench} scope and registration payload verified");
        sessions.push((id, app, host, origin, workbench, flow_cookie.to_owned(), token, business));
    }

    for (id, app, host, origin, workbench, flow, token, business) in &sessions {
        let cookie = |token: &str| format!("{flow}; {SESSION_COOKIE}={token}");
        for (owner, _, _, _, _, _, presented_token, _) in &sessions {
            let response = app.clone().oneshot(Request::get("/api/onapp/host/boot")
                .header(header::HOST, host).header(header::COOKIE, cookie(presented_token))
                .body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{id}");
            let body: Value = serde_json::from_slice(&axum::body::to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
            assert_eq!(body["signed"], *owner == *id, "{owner} → {id}");
            assert_eq!(body["workbench"], *workbench, "{id}");
            if *workbench == "/onapp" {
                let entry = app.clone().oneshot(Request::get("/onapp")
                    .header(header::HOST, host).header(header::COOKIE, cookie(presented_token))
                    .body(Body::empty()).unwrap()).await.unwrap();
                if *owner == *id {
                    assert_eq!(entry.status(), StatusCode::OK);
                    let html = axum::body::to_bytes(entry.into_body(), 65536).await.unwrap();
                    let entry = business.as_ref().unwrap().entry;
                    assert!(std::str::from_utf8(&html).unwrap().contains(&format!("src=\"{entry}\"")));
                } else {
                    assert_eq!(entry.headers()[header::LOCATION], "/login");
                }
            }
        }
        let mut logout = Request::post("/api/onapp/host/logout")
            .header(header::HOST, host).header(header::ORIGIN, origin).header(header::COOKIE, cookie(token));
        if let Some(fixture) = business { logout = logout.header("x-onapp-workbench", fixture.binding.to_string()); }
        let response = app.clone().oneshot(logout.body(Body::empty()).unwrap()).await.unwrap();
        if let Some(fixture) = business {
            assert_eq!(response.status(), StatusCode::NO_CONTENT, "{id}");
            assert!(fixture.session.lock().unwrap().is_none(), "{id}");
        } else {
            assert!(response.status().is_redirection(), "{id}");
        }
        assert!(response.headers()[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"), "{id}");
        let response = app.clone().oneshot(Request::get(*workbench)
            .header(header::HOST, host).header(header::COOKIE, cookie(token))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.headers()[header::LOCATION], "/login", "{id}");
    }
}

#[tokio::test]
async fn personal_application_serves_login_and_scopes_registration() {
    let scratch = Scratch::new();
    let _ = fixture(&scratch.0);
    let modules = json!([{
        "id": "personal", "name": "个人应用", "icon": "personal.png",
        "url": nodeon::PERSONAL_APPLICATION_ORIGIN,
    }]);
    fs::write(scratch.0.join("modules.json"), modules.to_string()).unwrap();
    let config = Config::load(&scratch.0, &scratch.0, "personal").unwrap();
    let store = Store::empty();
    let backend = modules::backend(&config, &store).unwrap();
    let auth = Auth { store, genesis: [3; 32], module_id: Arc::from("personal"),
        origin: Arc::from(nodeon::PERSONAL_APPLICATION_ORIGIN) };
    let app = web::router(web::App::new(config, auth, backend));
    for (path, status) in [
        ("/login", StatusCode::OK),
        ("/workbench", StatusCode::OK),
        ("/register", StatusCode::NOT_FOUND),
        ("/api/onapp/registration/choices", StatusCode::NOT_FOUND),
        ("/api/onapp/registration/check-trade-name?name=Example", StatusCode::NOT_FOUND),
        ("/tuyuwork", StatusCode::NOT_FOUND),
        ("/api/onapp/tuyuwork/status", StatusCode::NOT_FOUND),
        ("/api/onstate/registry/private/sole", StatusCode::NOT_FOUND),
    ] {
        let response = app.clone().oneshot(Request::get(path)
            .header(header::HOST, "personal.crcfrcn.com").body(Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(response.status(), status, "{path}");
    }
    for path in ["/api/onapp/registration/approval", "/api/onapp/registration/prepare", "/api/onapp/registration/submit"] {
        let response = app.clone().oneshot(Request::post(path)
            .header(header::HOST, "personal.crcfrcn.com")
            .header(header::ORIGIN, nodeon::PERSONAL_APPLICATION_ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}")).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
    let login = app.clone().oneshot(Request::get("/login")
        .header(header::HOST, "personal.crcfrcn.com").body(Body::empty()).unwrap()).await.unwrap();
    let flow = login.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap();
    for (origin, status, wallet) in [
        ("https://private.crcfrcn.com", StatusCode::FORBIDDEN, "invalid"),
        (nodeon::PERSONAL_APPLICATION_ORIGIN, StatusCode::BAD_REQUEST, "invalid"),
    ] {
        let response = app.clone().oneshot(Request::post("/api/onapp/personal/registration/prepare")
            .header(header::HOST, "personal.crcfrcn.com")
            .header(header::ORIGIN, origin)
            .header(header::COOKIE, flow)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"kind":"NATP","wallets":[format!("0x{}", "11".repeat(32)), wallet,
                format!("0x{}", "33".repeat(32))]}).to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), status);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        if status == StatusCode::BAD_REQUEST {
            let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
            let error: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(error["message"], "副账户 1 地址无效");
        }
    }
}

#[tokio::test]
async fn public_login_is_served_only_with_the_configured_tls_identity() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let scratch = Scratch::new();
    let mut config = fixture(&scratch.0);
    let host = config.origin.host_str().unwrap().to_owned();
    let signed = rcgen::generate_simple_self_signed(vec![host.clone()]).unwrap();
    let cert = signed.cert.pem();
    let tls = axum_server::tls_rustls::RustlsConfig::from_pem(
        cert.as_bytes().to_vec(),
        signed.key_pair.serialize_pem().into_bytes(),
    )
    .await
    .unwrap();
    let bind = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    bind.set_nonblocking(true).unwrap();
    let address = bind.local_addr().unwrap();
    config.origin.set_port(Some(address.port())).unwrap();
    let handle = axum_server::Handle::new();
    let auth = Auth {
        store: Store::empty(),
        genesis: [7; 32],
        module_id: Arc::from(config.module.id.as_str()),
        origin: Arc::from(config.origin.origin().ascii_serialization()),
    };
    let server = axum_server::from_tcp_rustls(bind, tls)
        .unwrap()
        .handle(handle.clone())
        .serve(web::router(web::App::new(config, auth, Arc::new(Example))).into_make_service());
    let server = tokio::spawn(server);
    assert_eq!(handle.listening().await, Some(address));
    let other = "other-module.invalid";
    let client = reqwest::Client::builder()
        .no_proxy()
        .resolve(&host, address)
        .resolve(other, address)
        .add_root_certificate(reqwest::Certificate::from_pem(cert.as_bytes()).unwrap())
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let port = address.port();
    let response = client
        .get(format!("https://{host}:{port}/login"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        client
            .get(format!("https://{other}:{port}/login"))
            .send()
            .await
            .is_err()
    );
    handle.graceful_shutdown(Some(Duration::from_secs(1)));
    server.await.unwrap().unwrap();
}

pub(crate) struct Example;

impl Backend for Example {
    fn verify(&self) -> Result<(), String> {
        Ok(())
    }
    fn workbench(&self) -> &'static str {
        "/workbench"
    }
    fn tuyuwork_enabled(&self) -> bool {
        true
    }

    fn business_session<'a>(&'a self, _: &'a str, _: &'a str)
        -> Operation<'a, (uuid::Uuid, &'static str)>
    {
        Box::pin(async { Ok((uuid::Uuid::nil(), "/employee")) })
    }

    fn upstream_path(&self, path: &str) -> bool {
        path == "/employee" || self.upstream_logout(path)
    }

    fn upstream_logout(&self, path: &str) -> bool {
        path == "/employee/logout"
    }

    fn staff_web<'a>(&'a self, _: &'a str, person: &'a str, _: &'a str)
        -> Operation<'a, String>
    {
        Box::pin(async move {
            if person == "fixture" {
                Ok("/employee".into())
            } else {
                Err(web::fail(StatusCode::FORBIDDEN, "测试员工没有业务岗位"))
            }
        })
    }
    fn admin<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: axum::extract::Request,
    ) -> Operation<'a, Response> {
        Box::pin(async { Ok(StatusCode::NO_CONTENT.into_response()) })
    }
    fn public(&self, origin: reqwest::Url, _: axum::extract::Request) -> Operation<'_, Response> {
        Box::pin(async move { Ok(origin.host_str().unwrap_or("").to_owned().into_response()) })
    }
    fn logout<'a>(
        &'a self,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
        Box::pin(async {})
    }
}

#[tokio::test]
async fn registered_modules_and_public_hosts_use_the_configured_mount() {
    let scratch = Scratch::new();
    let config = fixture(&scratch.0);
    let store = Store::empty();
    assert!(modules::backend(&config, &store).is_err());
    let auth = Auth {
        store,
        genesis: [0; 32],
        module_id: "sample".into(),
        origin: config.origin.origin().ascii_serialization().into(),
    };
    let app = web::router(web::App::new(config, auth, Arc::new(Example)));
    for host in ["north.example.invalid", "south.example.invalid"] {
        let request = Request::get("/api/onapp/registration/choices")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert!(!response.headers().contains_key(header::SET_COOKIE));
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 256)
                .await
                .unwrap()
                .as_ref(),
            host.as_bytes()
        );
    }
}


#[cfg(test)]
macro_rules! registration_tests {
    (registration) => {
        use super::*;
        use codec::DecodeAll;
        use std::{
            collections::HashMap,
            pin::pin,
            sync::Mutex,
            task::{Context, Poll, Waker},
        };

        const SIGNER: Account = [4; 32];
        const SECONDARY: Account = [5; 32];
        const TX_HASH: Hash = [7; 32];
        const BLOCK_HASH: Hash = [8; 32];

        #[derive(Default)]
        struct Fixture {
            store: Mutex<Store>,
        }

        #[derive(Default)]
        struct Store {
            institutions: HashMap<String, Institution>,
            people: HashMap<String, Person>,
            wallet_owners: HashMap<Account, String>,
            sessions: HashMap<String, (Scope, Session)>,
            outcome: Option<ChainStatus>,
            registration: Option<RegistrationState>,
            finalized_block: Option<Hash>,
            failure: Option<Broadcast>,
            broadcasts: usize,
            heading_codes: Option<Vec<entitybase::institution_name::TradeArea>>,
            approval_requests: usize,
            transaction_requests: usize,
        }

        impl Ports for Fixture {
            fn utc_seconds(&self) -> Answer<u64> {
                Ok(100)
            }
            fn utc_year(&self) -> u32 {
                2026
            }
            fn decode_wallet(&self, address: &str) -> Answer<Account> {
                match address {
                    "primary" => Ok(SIGNER),
                    "secondary" => Ok(SECONDARY),
                    _ => Ok(hex::decode(address).ok().and_then(|bytes| bytes.try_into().ok()).unwrap_or_default()),
                }
            }
            fn encode_wallet(&self, account: &Account) -> Answer<String> {
                Ok(match *account {
                    SIGNER => "primary".into(),
                    SECONDARY => "secondary".into(),
                    _ => hex::encode(account),
                })
            }
            async fn finalized_head(&self, _: &Scope) -> Answer<Anchor> {
                Ok(Anchor {
                    hash: [1; 32],
                    number: 10,
                    timestamp_secs: 100,
                })
            }
            async fn registry_pay_account(&self, _: &Scope, _: Hash, _: &str) -> Answer<Account> {
                Ok([90; 32])
            }
            async fn protected_trade_name(
                &self, _: &Scope, name: &str, registration: Option<(Hash, entitybase::institution_name::TradeArea)>,
            ) -> Answer<Option<String>> {
                if let Some((at, area)) = registration {
                    assert_eq!(at, [1; 32], "商号与抬头能力使用登记草稿固定的最终块");
                    if self.store.lock().unwrap().heading_codes.as_ref().is_some_and(|codes| !codes.contains(&area)) {
                        return Err(nodeon::chain_runtime::TRADE_AREA_UNSUPPORTED.into());
                    }
                }
                Ok(matches!(name, "途遇" | "途遇科技").then(|| "途遇".into()))
            }
            async fn institution_at(
                &self,
                _: &Scope,
                at: Hash,
                cid: &str,
            ) -> Answer<Option<Institution>> {
                assert_eq!(at, [1; 32]);
                Ok(self.store.lock().unwrap().institutions.get(cid).cloned())
            }
            async fn person_cid_at(&self, _: &Scope, _: Hash, wallet: Account) -> Answer<Option<String>> {
                Ok(self.store.lock().unwrap().wallet_owners.get(&wallet).cloned())
            }

            async fn person_at(&self, _: &Scope, at: Hash, cid: &str) -> Answer<Option<Person>> {
                assert_eq!(at, [1; 32]);
                Ok(self.store.lock().unwrap().people.get(cid).cloned())
            }
            fn approval_request(&self, _: &Scope, _: Account, _: &[u8], index: u32, _: u64) -> Answer<String> {
                self.store.lock().unwrap().approval_requests += 1;
                Ok(format!("isolated-approval-{index}"))
            }
            fn verify_approval(&self, _: &Scope, _: Account, _: &[u8], index: u32, _: u64, response: &str) -> Answer<Vec<u8>> {
                (response == format!("isolated-approval-{index}")).then(|| vec![1; 64])
                    .ok_or_else(|| "管理员签名无效".into())
            }
            async fn prepare_signing(
                &self,
                _: &Scope,
                _: &Anchor,
                _: Account,
                call: &[u8],
            ) -> Answer<Prepared> {
                assert_eq!(call[..2], ACTION);
                self.store.lock().unwrap().transaction_requests += 1;
                Ok(Prepared {
                    request_id: "request".into(),
                    sign_request: "isolated-sign-request".into(),
                })
            }
            async fn create_session(&self, scope: &Scope, session: Session) -> Answer<()> {
                self.store.lock().unwrap().sessions.insert(
                    session.prepared.request_id.clone(),
                    (scope.clone(), session),
                );
                Ok(())
            }
            async fn session(&self, scope: &Scope, id: &str) -> Answer<Option<Session>> {
                Ok(self
                    .store
                    .lock()
                    .unwrap()
                    .sessions
                    .get(id)
                    .filter(|(stored_scope, _)| stored_scope == scope)
                    .map(|(_, session)| session.clone()))
            }
            async fn verify_signed(
                &self,
                _: &Scope,
                session: &Session,
                response: &str,
            ) -> Answer<SignedTransaction> {
                if response != "isolated-valid-signature" {
                    return Err("invalid signature".into());
                }
                Ok(SignedTransaction {
                    hash: TX_HASH,
                    bytes: session.call.clone(),
                })
            }
            async fn begin_submission(
                &self,
                scope: &Scope,
                id: &str,
                attempt: Submission,
            ) -> Answer<bool> {
                let mut store = self.store.lock().unwrap();
                let (stored_scope, session) = store.sessions.get_mut(id).unwrap();
                assert!(stored_scope == scope);
                if session.submission.is_some() {
                    return Ok(false);
                }
                session.submission = Some(attempt);
                Ok(true)
            }
            async fn remember_rejection(
                &self,
                _: &Scope,
                id: &str,
                hash: Hash,
                reason: &str,
            ) -> Answer<()> {
                let mut store = self.store.lock().unwrap();
                let attempt = store
                    .sessions
                    .get_mut(id)
                    .unwrap()
                    .1
                    .submission
                    .as_mut()
                    .unwrap();
                assert_eq!(attempt.hash, hash);
                attempt.pool_rejection = Some(reason.into());
                Ok(())
            }
            async fn broadcast(&self, _: &Scope, tx: SignedTransaction) -> Answer<Broadcast> {
                let mut store = self.store.lock().unwrap();
                let attempt = store.sessions["request"].1.submission.as_ref().unwrap();
                assert_eq!(attempt.hash, tx.hash);
                assert_eq!(attempt.from.number, 10);
                store.broadcasts += 1;
                store
                    .failure
                    .take()
                    .ok_or_else(|| "connection dropped".into())
            }
            async fn chain_status(&self, _: &Scope, attempt: &Submission) -> Answer<ChainStatus> {
                let mut store = self.store.lock().unwrap();
                assert_eq!(
                    attempt.hash,
                    store.sessions["request"]
                        .1
                        .submission
                        .as_ref()
                        .unwrap()
                        .hash
                );
                Ok(store.outcome.take().unwrap_or(ChainStatus::Pending))
            }
            async fn registration_at(
                &self,
                _: &Scope,
                block: Hash,
                _: &str,
            ) -> Answer<Option<RegistrationState>> {
                let mut store = self.store.lock().unwrap();
                assert_eq!(block, store.finalized_block.unwrap_or(BLOCK_HASH));
                Ok(store.registration.take())
            }
        }

        fn execute<T>(future: impl Future<Output = T>) -> T {
            match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
                Poll::Ready(result) => result,
                Poll::Pending => panic!("fixture performs no external I/O"),
            }
        }

        fn scope() -> Scope {
            Scope {
                module_id: "isolated-module".into(),
                flow_id: "flow".into(),
                genesis_hash: [2; 32],
            }
        }

        fn cid(kind: &str, seed: &str, area: &genesis::cid::country::area::CityArea<'_>) -> String {
            generate_cid_number(GenerateCidNumberInput {
                public_key: seed,
                p1: "1",
                province_code: area.province_code,
                province_name: area.province_name,
                city_code: area.city_code,
                city_name: area.city_name,
                year: 2026,
                institution: kind,
            })
            .unwrap()
        }

        fn add_institution(store: &mut Store, cid: String, full_name: &str) {
            store.institutions.insert(
                cid.clone(),
                Institution {
                    cid,
                    full_name: full_name.into(),
                },
            );
        }

        fn fixture() -> (Fixture, Draft) {
            let ports = Fixture::default();
            let province = provinces()
                .into_iter()
                .find(|province| cities(&province.code).len() >= 2)
                .unwrap();
            let cities = cities(&province.code);
            let area = city_area(format!("{}{}", province.code, cities[0].code).as_bytes()).unwrap();
            let city_registry =
                city_registry_cid(format!("{}{}", area.province_code, area.city_code).as_bytes())
                    .unwrap();
            let citizen = cid("CTZN", "fixture-citizen", &area);
            let mut administrators = Vec::new();
            {
                let mut store = ports.store.lock().unwrap();
                add_institution(&mut store, city_registry, "属地市注册局");
                store.wallet_owners.insert(SECONDARY, citizen.clone());
                store.people.insert(citizen.clone(), Person {
                    active: true, wallets: vec![SIGNER, SECONDARY],
                    candidate_name: Some(Name { family_name: "张".into(), given_name: "民".into() }),
                });
                for index in 0..3 {
                    let cid = cid("NATP", &format!("fixture-resident-{index}"), &area);
                    if index == 0 { store.wallet_owners.insert(SIGNER, cid.clone()); }
                    store.people.insert(cid.clone(), Person {
                        active: true, wallets: vec![SIGNER], candidate_name: None,
                    });
                    administrators.push(Admin { cid, wallet: "primary".into() });
                }
            }
            let draft = Draft {
                trade_name: "测试机构".into(),
                trade_area: "city".into(),
                institution: "SFLP".into(),
                profitable: None,
                province: area.province_code.into(),
                city: area.city_code.into(),
                representative_cid: citizen,
                signer: "secondary".into(),
                administrators,
            };
            (ports, draft)
        }

        #[test]
        fn trade_name_check_validates_input_and_returns_the_protected_root() {
            let (ports, _) = fixture();
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            assert_eq!(execute(service.check_trade_name(" 途遇科技 ")).unwrap().as_deref(), Some("途遇"));
            assert_eq!(execute(service.check_trade_name("其他商号")).unwrap(), None);
            assert!(execute(service.check_trade_name(" ")).is_err());
        }

        #[test]
        fn autonomous_registration_requires_the_selected_finalized_heading_for_both_signing_requests() {
            use entitybase::institution_name::TradeArea;
            let (ports, mut draft) = fixture();
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            ports.store.lock().unwrap().heading_codes = Some(vec![TradeArea::ProvinceCity, TradeArea::Province, TradeArea::City]);
            assert_eq!(execute(service.check_trade_name("途遇科技")).unwrap().as_deref(), Some("途遇"));
            for heading in ["none", "provinceCity", "province", "city"] {
                draft.trade_area = heading.into();
                assert_eq!(execute(service.approval(ApprovalRequest {
                    draft: draft.clone(), index: 0, expires_at: Some(200), response: None,
                })).err().unwrap(), nodeon::chain_runtime::TRADE_AREA_UNSUPPORTED);
                assert_eq!(execute(service.prepare(request(draft.clone()))).err().unwrap(), nodeon::chain_runtime::TRADE_AREA_UNSUPPORTED);
            }
            assert!(ports.store.lock().unwrap().sessions.is_empty());
            ports.store.lock().unwrap().heading_codes = Some(vec![TradeArea::None]);
            draft.trade_area = "none".into();
            assert!(matches!(execute(service.approval(ApprovalRequest {
                draft: draft.clone(), index: 0, expires_at: Some(200), response: None,
            })).unwrap(), Approval::Ready { .. }));
            assert!(execute(service.prepare(request(draft))).is_ok());
        }

        #[test]
        fn autonomous_registration_rejects_protected_trade_name_variants() {
            let (ports, mut draft) = fixture();
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            for name in ["途遇", "途遇科技"] {
                draft.trade_name = name.into();
                assert!(execute(service.approval(ApprovalRequest {
                    draft: draft.clone(), index: 0, expires_at: None, response: None,
                })).err().unwrap().contains("受注册商号保护"));
            }
        }

        #[test]
        fn private_registration_with_an_unnamed_representative_signs_empty_names() {
            let (ports, mut draft) = fixture();
            draft.representative_cid = cid("NATP", "unnamed-representative", &city_area(
                format!("{}{}", draft.province, draft.city).as_bytes(),
            ).unwrap());
            {
                let mut store = ports.store.lock().unwrap();
                store.wallet_owners.insert(SECONDARY, draft.representative_cid.clone());
                store.people.insert(draft.representative_cid.clone(), Person {
                    active: true,
                    wallets: vec![SECONDARY],
                    candidate_name: None,
                });
            }
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            let person = execute(service.registration_person(&draft.signer)).unwrap();
            assert_eq!(person.cid, draft.representative_cid);
            assert!(person.name.is_none());
            let representative_cid = draft.representative_cid.as_bytes().to_vec();
            let prepared = execute(service.prepare(request(draft))).unwrap();
            let stored = execute(service.load(&prepared.request_id)).unwrap();
            let (action, _, registration) =
                <([u8; 2], Vec<u8>, Register)>::decode_all(&mut stored.call.as_slice()).unwrap();
            assert_eq!(action, [31, 7]);
            assert_eq!(stored.signer, SECONDARY);
            assert_eq!(registration.representative.person_cid, representative_cid);
            assert!(registration.representative.family_name.is_empty());
            assert!(registration.representative.given_name.is_empty());
        }

        #[test]
        fn private_registration_person_lookup_and_approvals_follow_each_seat() {
            let (ports, mut draft) = fixture();
            let area = city_area(format!("{}{}", draft.province, draft.city).as_bytes()).unwrap();
            let people: Vec<_> = ["NATP", "NATP", "CTZN", "CTZN", "CTZN", "CTZN"]
                .into_iter().enumerate().map(|(index, kind)| {
                    let wallet = [40 + index as u8; 32];
                    let cid = cid(kind, &format!("registration-person-{index}"), &area);
                    let mut store = ports.store.lock().unwrap();
                    store.wallet_owners.insert(wallet, cid.clone());
                    store.people.insert(cid.clone(), Person {
                        active: true,
                        wallets: vec![wallet],
                        candidate_name: (index == 5).then(|| Name { family_name: "欧阳".into(), given_name: "明 安".into() }),
                    });
                    Admin { cid, wallet: hex::encode(wallet) }
                }).collect();
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            for (index, person) in people.iter().enumerate() {
                draft.representative_cid.clone_from(&person.cid);
                draft.signer.clone_from(&person.wallet);
                draft.administrators = [0, 1].iter()
                    .map(|&seat| people[(index + seat) % people.len()].clone())
                    .collect();
                for entry in std::iter::once(person).chain(&draft.administrators) {
                    let resolved = execute(service.registration_person(&entry.wallet)).unwrap();
                    assert_eq!(resolved.cid, entry.cid);
                    assert_eq!(resolved.wallets, vec![entry.wallet.clone()]);
                    assert_eq!(resolved.name.is_some(), entry.cid == people[5].cid);
                }
                let prepared = execute(service.prepare(request(draft.clone()))).unwrap();
                let stored = execute(service.load(&prepared.request_id)).unwrap();
                let (action, _, registration) =
                    <([u8; 2], Vec<u8>, Register)>::decode_all(&mut stored.call.as_slice()).unwrap();
                assert_eq!(action, [31, 7]);
                assert_eq!(stored.signer, [40 + index as u8; 32]);
                let (family, given) = if index == 5 { ("欧阳", "明 安") } else { ("", "") };
                assert_eq!(registration.representative.family_name, family.as_bytes());
                assert_eq!(registration.representative.given_name, given.as_bytes());
                assert_eq!(registration.administrators.len(), draft.administrators.len());
                assert_eq!(registration.administrators[0].cid, registration.representative.person_cid);
                for (actual, expected) in registration.administrators.iter().zip(&draft.administrators) {
                    assert_eq!(actual.cid, expected.cid.as_bytes());
                    assert_eq!(hex::encode(actual.wallet), expected.wallet);
                    assert!(!actual.signature.is_empty());
                }
            }
        }

        #[test]
        fn partnership_uses_selected_registry_and_runtime_payload() {
            let (ports, draft) = fixture();
            let administrators: Vec<_> = draft.administrators.iter().map(|admin| admin.cid.as_bytes().to_vec()).collect();
            let scope = scope();
            let service = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            let registry = execute(service.city_registry(&draft.province, &draft.city)).unwrap();
            assert!(execute(service.registration_person(&draft.administrators[0].wallet))
                .unwrap()
                .name
                .is_none());
            assert_eq!(
                execute(service.registration_person(&draft.signer))
                    .unwrap()
                    .wallets
                    .len(),
                2
            );
            let prepared = execute(service.prepare(request(draft))).unwrap();
            let stored = execute(service.load(&prepared.request_id)).unwrap();
            type Payload = Register;
            let (action, cid, payload) =
                <([u8; 2], Vec<u8>, Payload)>::decode_all(&mut stored.call.as_slice()).unwrap();
            assert_eq!(action, [31, 7]);
            assert_eq!(cid, stored.institution_cid.as_bytes());
            assert!(payload.parent_cid.is_none());
            assert_eq!(payload.representative.given_name, "民".as_bytes());
            assert_eq!(payload.expires_at, 200);
            assert_eq!(payload.administrators.iter().map(|admin| admin.cid.clone()).collect::<Vec<_>>(), administrators);
            assert_eq!(stored.registrar_cid, registry.cid);
            assert_eq!(stored.signer, SECONDARY);
        }

        #[test]
        fn rejects_public_kind_wrong_city_unauthorized_wallet_and_duplicate_administrator() {
            let (ports, mut draft) = fixture();
            let scope = scope();
            let service = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            for blocked in ["CREG", "UNIN", "SFGF", "SUN", "JUN", "SFSC", "JSCH"] {
                assert!(!kinds().iter().any(|kind| kind.choice.code == blocked));
                let mut invalid = draft.clone();
                invalid.institution = blocked.into();
                assert!(execute(service.prepare(request(invalid))).is_err());
            }
            assert!(execute(service.city_registry(&draft.province, "ZZZ")).is_err());
            draft.signer = "unbound".into();
            assert_eq!(
                execute(service.prepare(request(draft.clone()))).unwrap_err(),
                "请选择法定代表人的当前绑定钱包"
            );
            draft.signer = "primary".into();
            draft.administrators.push(draft.administrators[0].clone());
            assert_eq!(
                execute(service.prepare(request(draft))).unwrap_err(),
                "该人员已占用本岗位的其他席位"
            );
        }

        fn request(draft: Draft) -> PrepareRequest {
            let approvals = (0..draft.administrators.len())
                .map(|index| format!("isolated-approval-{index}")).collect();
            PrepareRequest { draft, expires_at: 200, approvals }
        }

        #[test]
        fn autonomous_registration_checks_seat_limits_before_both_signing_requests() {
            let (ports, mut draft) = fixture();
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            let area = city_area(format!("{}{}", draft.province, draft.city).as_bytes()).unwrap();
            {
                let mut store = ports.store.lock().unwrap();
                for number in 3..21 {
                    let cid = cid("NATP", &format!("seat-fixture-{number}"), &area);
                    store.people.insert(cid.clone(), Person {
                        active: true, wallets: vec![SIGNER], candidate_name: None,
                    });
                    draft.administrators.push(Admin { cid, wallet: "primary".into() });
                }
            }
            let approve = |draft: Draft| execute(service.approval(ApprovalRequest {
                draft, index: 0, expires_at: Some(200), response: None,
            }));
            assert_eq!(draft.administrators.len(), 21);
            assert_eq!(approve(draft.clone()).err().unwrap(), "系统管理员最多20名");
            assert_eq!(execute(service.prepare(request(draft.clone()))).err().unwrap(), "系统管理员最多20名");
            {
                let store = ports.store.lock().unwrap();
                assert_eq!(store.approval_requests, 0);
                assert_eq!(store.transaction_requests, 0);
                assert!(store.sessions.is_empty());
            }
            draft.administrators.pop();
            assert!(matches!(approve(draft.clone()), Ok(Approval::Ready { .. })));
            assert!(execute(service.prepare(request(draft.clone()))).is_ok());
            draft.administrators.truncate(1);
            assert_eq!(approve(draft.clone()).err().unwrap(), "请填写至少2名系统管理员");
            assert_eq!(execute(service.prepare(request(draft))).err().unwrap(), "请填写至少2名系统管理员");
            let store = ports.store.lock().unwrap();
            assert_eq!(store.approval_requests, 1);
            assert_eq!(store.transaction_requests, 1);
        }

        #[test]
        fn nameless_admins_can_sign_and_extra_admin_requires_its_own_approval() {
            let (ports, mut draft) = fixture();
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            let resident = &draft.administrators[0].wallet;
            let person = execute(service.registration_person(resident)).unwrap();
            assert!(person.name.is_none());
            assert_eq!(person.wallets, vec!["primary"]);

            let less = request(Draft { administrators: draft.administrators[..1].to_vec(), ..draft.clone() });
            assert_eq!(execute(service.prepare(less)).unwrap_err(), "请填写至少2名系统管理员");
            draft.administrators.truncate(2);
            assert!(execute(service.prepare(request(draft.clone()))).is_ok());
            let area = city_area(format!("{}{}", draft.province, draft.city).as_bytes()).unwrap();
            let extra = cid("NATP", "additional-administrator", &area);
            ports.store.lock().unwrap().people.insert(extra.clone(), Person {
                active: true, wallets: vec![SIGNER], candidate_name: None,
            });
            draft.administrators.push(Admin { cid: extra, wallet: "primary".into() });
            let mut missing = request(draft.clone());
            missing.approvals.pop();
            assert_eq!(execute(service.prepare(missing)).unwrap_err(), "请先完成系统管理员签名");
            let mut swapped = request(draft.clone());
            swapped.approvals.swap(0, 1);
            assert_eq!(execute(service.prepare(swapped)).unwrap_err(), "管理员签名无效");
            let prepared = execute(service.prepare(request(draft))).unwrap();
            assert_eq!(prepared.request_id, "request");
        }

        #[test]
        fn verifies_before_broadcast_and_recovers_original_hash_after_disconnect() {
            let (ports, draft) = fixture();
            let scope = scope();
            let service = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            let prepared = execute(service.prepare(request(draft))).unwrap();
            let id = &prepared.request_id;
            assert!(execute(service.submit(id, "invalid")).is_err());
            assert_eq!(ports.store.lock().unwrap().broadcasts, 0);
            assert_eq!(
                execute(service.submit(id, "isolated-valid-signature")).unwrap(),
                Status::Pending {
                    tx_hash: hash_text(TX_HASH)
                }
            );
            let reopened = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            assert!(matches!(
                execute(reopened.submit(id, "invalid")).unwrap(),
                Status::Pending { .. }
            ));
            let foreign = Scope {
                genesis_hash: [3; 32],
                ..scope.clone()
            };
            assert!(execute(
                SelfRegistration {
                    ports: &ports,
                    scope: &foreign
                }
                .status(id)
            )
            .is_err());
            let session = execute(reopened.load(id)).unwrap();
            let expected = RegistrationState {
                institution_cid: session.institution_cid.clone(),
                registrar_cid: session.registrar_cid.clone(),
                parent_cid: session.parent_cid.clone(),
            };
            {
                let mut store = ports.store.lock().unwrap();
                store.outcome = Some(ChainStatus::Finalized {
                    block_hash: BLOCK_HASH,
                    system_success: true,
                    event: Some(RegistrationEvent {
                        state: expected,
                        submitter: SECONDARY,
                    }),
                });
                store.registration = Some(RegistrationState {
                    institution_cid: session.institution_cid.clone(),
                    registrar_cid: session.registrar_cid,
                    parent_cid: session.parent_cid,
                });
            }
            assert_eq!(
                execute(reopened.status(id)).unwrap(),
                Status::Finalized {
                    receipt: Receipt {
                        institution_cid: session.institution_cid,
                        tx_hash: hash_text(TX_HASH),
                        finalized_block_hash: hash_text(BLOCK_HASH),
                    }
                }
            );
            assert_eq!(ports.store.lock().unwrap().broadcasts, 1);
        }

        #[test]
        fn stops_new_school_submissions_but_recovers_historical_school_receipts() {
            let (ports, draft) = fixture();
            let scope = scope();
            let service = SelfRegistration { ports: &ports, scope: &scope };
            let area = city_area(format!("{}{}", draft.province, draft.city).as_bytes()).unwrap();
            let prepared = execute(service.prepare(request(draft))).unwrap();
            let id = &prepared.request_id;
            for school in ["SUN", "JUN", "SFSC", "JSCH"] {
                let institution_cid = cid(school, "historical-school", &area);
                ports.store.lock().unwrap().sessions.get_mut(id).unwrap().1.institution_cid = institution_cid;
                assert_eq!(execute(service.submit(id, "isolated-valid-signature")).unwrap_err(), "该机构类型须由注册局办理");
            }
            let stored = execute(service.load(id)).unwrap();
            let expected = RegistrationState {
                institution_cid: stored.institution_cid,
                registrar_cid: stored.registrar_cid,
                parent_cid: None,
            };
            {
                let mut store = ports.store.lock().unwrap();
                store.sessions.get_mut(id).unwrap().1.submission = Some(Submission {
                    hash: TX_HASH, from: execute(ports.finalized_head(&scope)).unwrap(), pool_rejection: None,
                });
                store.outcome = Some(ChainStatus::Finalized {
                    block_hash: BLOCK_HASH,
                    system_success: true,
                    event: Some(RegistrationEvent { state: expected.clone(), submitter: SECONDARY }),
                });
                store.registration = Some(expected.clone());
            }
            assert_eq!(execute(service.submit(id, "")).unwrap(), Status::Finalized {
                receipt: Receipt {
                    institution_cid: expected.institution_cid,
                    tx_hash: hash_text(TX_HASH),
                    finalized_block_hash: hash_text(BLOCK_HASH),
                },
            });
            assert_eq!(ports.store.lock().unwrap().broadcasts, 0);
        }

        #[test]
        fn wallet_change_before_submit_prevents_broadcast() {
            let (ports, draft) = fixture();
            let scope = scope();
            let service = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            let person = draft.representative_cid.clone();
            execute(service.prepare(request(draft))).unwrap();
            ports
                .store
                .lock()
                .unwrap()
                .people
                .get_mut(&person)
                .unwrap()
                .wallets = vec![SIGNER];
            assert_eq!(
                execute(service.submit("request", "isolated-valid-signature")).unwrap_err(),
                "法定代表人绑定钱包已变更"
            );
            assert_eq!(ports.store.lock().unwrap().broadcasts, 0);
        }

        #[test]
        fn pool_rejection_and_wrong_finalized_receipt_never_return_cid() {
            let (ports, draft) = fixture();
            let scope = scope();
            let service = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            execute(service.prepare(request(draft.clone()))).unwrap();
            ports.store.lock().unwrap().failure = Some(Broadcast::Rejected("pool rejected".into()));
            let expected = Status::Failed {
                message: "pool rejected".into(),
            };
            assert_eq!(
                execute(service.submit("request", "isolated-valid-signature")).unwrap(),
                expected
            );
            assert_eq!(execute(service.status("request")).unwrap(), expected);

            execute(service.prepare(request(draft))).unwrap();
            execute(service.submit("request", "isolated-valid-signature")).unwrap();
            ports.store.lock().unwrap().outcome = Some(ChainStatus::Failed("ExtrinsicFailed".into()));
            assert_eq!(
                execute(service.status("request")).unwrap(),
                Status::Failed {
                    message: "ExtrinsicFailed".into()
                }
            );
            ports.store.lock().unwrap().outcome = Some(ChainStatus::Finalized {
                block_hash: BLOCK_HASH,
                system_success: true,
                event: None,
            });
            assert_eq!(
                execute(service.status("request")).unwrap(),
                Status::Failed {
                    message: "最终块登记事件不匹配".into()
                }
            );
            let session = execute(service.load("request")).unwrap();
            ports.store.lock().unwrap().outcome = Some(ChainStatus::Finalized {
                block_hash: BLOCK_HASH,
                system_success: true,
                event: Some(RegistrationEvent {
                    state: RegistrationState {
                        institution_cid: session.institution_cid,
                        registrar_cid: session.registrar_cid,
                        parent_cid: session.parent_cid,
                    },
                    submitter: SECONDARY,
                }),
            });
            assert_eq!(
                execute(service.status("request")).unwrap(),
                Status::Failed {
                    message: "最终块登记记录不匹配".into()
                }
            );
        }

        #[test]
        #[ignore = "使用 Runtime 隔离区块输出的三笔真实签名回执"]
        fn self_registration_recovers_runtime_signed_receipts_by_original_hash() {
            #[derive(Deserialize)]
            struct Block {
                block_hash: Hash,
                receipts: Vec<SignedReceipt>,
            }
            #[derive(Deserialize)]
            struct SignedReceipt {
                raw: String,
                hash: Hash,
                institution_cid: String,
                registrar_cid: String,
                parent_cid: Option<String>,
                signer: Account,
            }
            let path =
                std::env::var_os("CITIZEN_REGISTRATION_RECEIPTS").expect("Runtime receipts path");
            let block: Block = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(block.receipts.len(), 3);
            for receipt in block.receipts {
                let raw = hex::decode(&receipt.raw).unwrap();
                assert_eq!(sp_crypto_hashing::blake2_256(&raw), receipt.hash);
                let scope = scope();
                let ports = Fixture::default();
                let state = RegistrationState {
                    institution_cid: receipt.institution_cid.clone(),
                    registrar_cid: receipt.registrar_cid.clone(),
                    parent_cid: receipt.parent_cid.clone(),
                };
                ports.store.lock().unwrap().sessions.insert(
                    "request".into(),
                    (
                        scope.clone(),
                        Session {
                            prepared: Prepared {
                                request_id: "request".into(),
                                sign_request: String::new(),
                            },
                            call: Vec::new(),
                            representative_cid: String::new(),
                            signer: receipt.signer,
                            institution_cid: receipt.institution_cid.clone(),
                            registrar_cid: receipt.registrar_cid,
                            parent_cid: receipt.parent_cid,
                            submission: Some(Submission {
                                hash: receipt.hash,
                                from: Anchor {
                                    hash: [1; 32],
                                    number: 1,
                                    timestamp_secs: 100,
                                },
                                pool_rejection: None,
                            }),
                        },
                    ),
                );
                let service = SelfRegistration {
                    ports: &ports,
                    scope: &scope,
                };
                assert_eq!(
                    execute(service.status("request")).unwrap(),
                    Status::Pending {
                        tx_hash: hash_text(receipt.hash)
                    }
                );
                {
                    let mut store = ports.store.lock().unwrap();
                    store.finalized_block = Some(block.block_hash);
                    store.registration = Some(state.clone());
                    store.outcome = Some(ChainStatus::Finalized {
                        block_hash: block.block_hash,
                        system_success: true,
                        event: Some(RegistrationEvent {
                            state,
                            submitter: receipt.signer,
                        }),
                    });
                }
                let reopened = SelfRegistration {
                    ports: &ports,
                    scope: &scope,
                };
                assert_eq!(
                    execute(reopened.submit("request", "ignored-after-broadcast")).unwrap(),
                    Status::Finalized {
                        receipt: Receipt {
                            institution_cid: receipt.institution_cid,
                            tx_hash: hash_text(receipt.hash),
                            finalized_block_hash: hash_text(block.block_hash)
                        },
                    }
                );
                assert_eq!(ports.store.lock().unwrap().broadcasts, 0);
            }
        }
    };
}


#[cfg(test)]
macro_rules! merchant_tests {
    (login) => {
        use super::*;

        #[test]
        fn merchant_choice_uses_only_current_chain_candidates() {
            use entitybase::roles::{ROLE_CODE_ACCOUNT_ADMINISTRATOR, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};

            let membership = |cid: &str, owner, role: &[u8]| ActiveMembership {
                short_name: cid.to_owned(), owner, institution_code: *b"UNIN",
                cid_number: cid.to_owned(), person_cid: "person".into(),
                role_code: String::from_utf8(role.to_vec()).unwrap(), role_name: String::new(),
                town_code: Vec::new(),
            };
            let public = membership("public", EntityPallet::Public, ROLE_CODE_LEGAL_REPRESENTATIVE);
            let manager = membership("first", EntityPallet::Private, ROLE_CODE_LEGAL_REPRESENTATIVE);
            let same = membership("first", EntityPallet::Private, ROLE_CODE_SYSTEM_ADMINISTRATOR);
            let second = membership("second", EntityPallet::Private, ROLE_CODE_SYSTEM_ADMINISTRATOR);
            let accounts = membership("accounts", EntityPallet::Private, ROLE_CODE_ACCOUNT_ADMINISTRATOR);
            let names = |rows| merchant_candidates(rows).into_keys().collect::<Vec<_>>();
            assert!(select_merchant_institution(&names(vec![public.clone(), accounts.clone()]), None).is_err());
            let single = names(vec![public.clone(), manager.clone(), same, accounts]);
            assert_eq!(single, ["first"]);
            assert_eq!(
                select_merchant_institution(&single, None).unwrap(),
                Some("first")
            );
            let candidates = names(vec![public, manager, second]);
            assert_eq!(candidates, ["first", "second"]);
            assert_eq!(
                select_merchant_institution(&candidates, None).unwrap(),
                None
            );
            assert_eq!(
                select_merchant_institution(&candidates, Some("second")).unwrap(),
                Some("second")
            );
            assert!(select_merchant_institution(&candidates[..1], Some("second")).is_err());
            assert!(select_merchant_institution(&candidates, Some("public")).is_err());
        }

        #[test]
        fn merchant_challenge_scope_binds_origin_and_browser_flow() {
            let auth = MerchantLogin {
                store: onpsql::Store::empty(),
                genesis: [3; 32],
                module: Arc::from("tuyuticket"),
                origin: Arc::from("https://ticket.example.invalid"),
                backend: Arc::new(crate::host_tests::Example),
                pending: Arc::default(),
            };
            let mut headers = HeaderMap::new();
            headers.insert(
                header::ORIGIN,
                "https://ticket.example.invalid".parse().unwrap(),
            );
            headers.insert(
                header::COOKIE,
                "__Host-onapp-flow=89152f38-4037-4c64-8752-bd11b95ffbc6"
                    .parse()
                    .unwrap(),
            );
            let first = auth.flow(&headers, "session-1", Method::POST).unwrap();
            assert_eq!(first, "89152f38-4037-4c64-8752-bd11b95ffbc6:session-1");
            assert_ne!(
                first,
                auth.flow(&headers, "session-2", Method::POST).unwrap()
            );
            headers.insert(
                header::ORIGIN,
                "https://foreign.example.invalid".parse().unwrap(),
            );
            assert!(auth.flow(&headers, "session-1", Method::POST).is_err());
            assert!(auth.flow(&headers, "session-1", Method::GET).is_err());
        }
    };
}


#[cfg(test)]
macro_rules! tuyuwork_host_tests {
    (tuyuwork) => {
        #[cfg(test)]
        #[test]
        fn tuyuwork_signature_is_bound_to_the_selected_device_and_institution() {
            use sp_core::Pair;
            let signer = sp_core::sr25519::Pair::from_seed(&[17; 32]);
            let account = format!("0x{}", hex::encode(signer.public().0));
            let mut input = Login {
                institution_cid: "institution".into(),
                grant_id: "grant".into(),
                device_id: "device".into(),
                request_id: "request".into(),
                signature: String::new(),
            };
            let challenge = onpsql::institution::TuyuWorkChallenge {
                person_cid: "person".into(),
                wallet: account.clone(),
                expires: 1800,
            };
            let origin = "https://food.tuyulove.com";
            let message = signing_message(origin, "example", &input, &challenge);
            assert_eq!(
                message,
                format!(
                    "TUYUWORK|1|https://food.tuyulove.com|example|institution|grant|device|request|1800|{account}"
                )
            );
            let signature = format!("0x{}", hex::encode(signer.sign(message.as_bytes()).0));
            let verify = nodeon::authentication::login::verify_admin_signature_bytes;
            assert!(verify(&account, message.as_bytes(), &signature));
            input.device_id = "other-device".into();
            assert!(!verify(
                &account,
                signing_message(origin, "example", &input, &challenge).as_bytes(),
                &signature
            ));
            input.device_id = "device".into();
            input.institution_cid = "other-institution".into();
            assert!(!verify(
                &account,
                signing_message(origin, "example", &input, &challenge).as_bytes(),
                &signature
            ));
        }

        #[cfg(all(unix, feature = "all"))]
        #[tokio::test]
        #[ignore = "需要独占的 PostgreSQL 19 测试实例"]
        async fn tuyuwork_web_redeems_once_and_obeys_device_grants() {
            use axum::{body::Body, http::{Request, header}};
            use crate::{host_tests::{Example, Scratch}, modules::{self, Backend}, web};
            use onpsql::institution::Application;
            use std::{net::TcpListener, sync::Arc};
            use tower::ServiceExt;

            let scratch = Scratch::new();
            let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            let config = onpsql::db::embedded::Config {
                bin: std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap().into(),
                data: scratch.0.join("pgdata"),
                archive: None,
                port,
            };
            let (_cluster, databases) = tokio::task::spawn_blocking(move || {
                let cluster = onpsql::Cluster::start(config).unwrap();
                let databases = onpsql::Store::open(&cluster.maintenance_url()).unwrap();
                (cluster, databases)
            }).await.unwrap();
            let cid = "GZ003-SFGT4-501251921-2026";
            let other = "GZ018-SFGYR-201206100-2026";
            let applications = [
                Application::Food,
                Application::Hotel,
                Application::Ticket,
                Application::Tour,
            ];

            std::fs::create_dir(scratch.0.join("frontend")).unwrap();
            std::fs::write(scratch.0.join("frontend/index.html"), r#"<div id="root"></div>"#).unwrap();
            let catalog = applications.map(|application| {
                let id = application.module();
                json!({"id":id,"name":id,"url":format!("https://{id}.example.invalid"),"icon":format!("{id}.png")})
            });
            std::fs::write(scratch.0.join("modules.json"), serde_json::to_vec(&catalog).unwrap()).unwrap();

            for application in applications {
                let module = application.module();
                for institution in [cid, other] {
                    let credential = format!("{}{}", random(), random());
                    databases.application_database(application, institution, &credential).unwrap();
                }
                let config = modules::Config::load(&scratch.0, &scratch.0, module).unwrap();
                let host = config.origin.host_str().unwrap().to_owned();
                let origin = config.origin.origin().ascii_serialization();
                let backend = Arc::new(Example);
                let staff = web::App::new(config, crate::session::Auth {
                    store: databases.clone(),
                    genesis: [7; 32],
                    module_id: module.into(),
                    origin: origin.into(),
                }, backend.clone());
                let app = web::router(staff.clone());
                let paired = store(&staff, cid).unwrap();
                let token = format!("{}{}", random(), random());
                let key = session_key(cid, &token);
                let grant = random();
                let device = Uuid::new_v4().to_string();
                let id = Uuid::new_v4().to_string();
                let wallet = format!("0x{}{}", random(), random());
                let invite = digest(random().as_bytes());
                let now = now();
                paired.invite(&TuyuWorkDevice {
                    grant_id: grant.clone(), person_cid: "fixture".into(), paired: false,
                }, &invite, now + 90).unwrap();
                paired.challenge(&grant, &device, Some(&invite), &wallet, &id, now, now + 90).unwrap();
                assert!(paired.consume(&grant, &device, &id, now).unwrap().is_some());
                assert!(paired.activate(&grant, &device, &wallet, &key, now, now + 120).unwrap());
                let Json(receipt) = issue_web(&staff, &paired, cid.into(), token, now + 120).await.unwrap();
                let ticket = receipt["ticket"].as_str().unwrap();
                let redeem = || Request::post("/api/onapp/tuyuwork/web")
                    .header(header::HOST, &host)
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::from(format!("ticket={ticket}"))).unwrap();
                let issued = app.clone().oneshot(redeem()).await.unwrap();
                assert_eq!(issued.status(), StatusCode::SEE_OTHER);
                assert_eq!(issued.headers()[header::LOCATION], "/employee");
                let cookie = issued.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap();
                assert!(cookie.starts_with(&format!("{WEB_COOKIE}=")));
                assert_eq!(app.clone().oneshot(redeem()).await.unwrap().status(), StatusCode::UNAUTHORIZED);

                let request = |path: &str, cookie: &str| Request::get(path).header(header::HOST, &host)
                    .header(header::COOKIE, cookie).body(Body::empty()).unwrap();
                let denied = app.clone().oneshot(request("/not-an-employee-page", cookie)).await.unwrap();
                assert_eq!(denied.status(), StatusCode::NOT_FOUND);
                let denied = app.clone().oneshot(request("/api/onapp/tuyuwork/devices", cookie)).await.unwrap();
                assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
                let denied = app.clone().oneshot(request("/employee/logout", cookie)).await.unwrap();
                assert_eq!(denied.status(), StatusCode::FORBIDDEN);
                let forged_cookie = cookie.replace(cid, other);
                let denied = app.clone().oneshot(request("/employee", &forged_cookie)).await.unwrap();
                assert!(matches!(denied.status(), StatusCode::UNAUTHORIZED | StatusCode::SEE_OTHER));
                let page = app.clone().oneshot(request("/employee", cookie)).await.unwrap();
                assert_eq!(page.status(), StatusCode::NO_CONTENT);

                paired.revoke(&grant, now + 1).unwrap();
                let ended = app.oneshot(request("/employee", cookie)).await.unwrap();
                assert_eq!(ended.headers()[header::LOCATION], "/login");
                let denied = backend.staff_web(cid, "unassigned", &key).await.unwrap_err();
                assert_eq!(denied.0, StatusCode::FORBIDDEN);
            }
        }
    };
}


#[cfg(test)]
macro_rules! native_staff_tests {
    () => {
        use super::*;
        use axum::Router;
        use std::{net::TcpListener, sync::atomic::{AtomicBool, AtomicUsize, Ordering}};

        fn credential(email: &str) -> Credential {
            Credential { email: email.into(), password: "fixture".into(), name: Some("员工".into()), member_id: None }
        }

        async fn upstream(module: Module, router: Router) -> (NativeStaff, Url) {
            let _ = rustls::crypto::ring::default_provider().install_default();
            let certificate = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
            let pem = certificate.cert.pem();
            let socket = TcpListener::bind("127.0.0.1:0").unwrap();
            socket.set_nonblocking(true).unwrap();
            let address = socket.local_addr().unwrap();
            let listener = axum_server::tls_rustls::RustlsConfig::from_pem(
                pem.as_bytes().to_vec(), certificate.key_pair.serialize_pem().into_bytes(),
            ).await.unwrap();
            let handle = axum_server::Handle::new();
            tokio::spawn(axum_server::from_tcp_rustls(socket, listener).unwrap()
                .handle(handle.clone()).serve(router.into_make_service()));
            handle.listening().await.unwrap();
            let client = reqwest::Client::builder().https_only(true).no_proxy()
                .resolve("localhost", address).redirect(reqwest::redirect::Policy::none())
                .add_root_certificate(reqwest::Certificate::from_pem(pem.as_bytes()).unwrap()).build().unwrap();
            let backend = NativeStaff { module, origin: "https://staff.example.invalid/".parse().unwrap(),
                store: onpsql::Store::empty(), client, sessions: Default::default(), team: Default::default() };
            (backend, format!("https://localhost:{}/", address.port()).parse().unwrap())
        }

        #[test]
        fn staff_session_requires_same_institution_and_assignment() {
            let original = vec![("editor".into(), "first".into())];
            let reappointed = vec![("editor".into(), "second".into())];
            let scope = Scope::new("institution-a", "employee", Some(original.clone()));
            assert!(scope.permits("institution-a", Some(&original)));
            assert!(!scope.permits("institution-b", Some(&original)));
            assert!(!scope.permits("institution-a", Some(&reappointed)));
            assert!(!scope.permits("institution-a", Some(&Vec::new())));
            assert!(!scope.permits("institution-a", None));
            assert_eq!(Module::Tour.role(&original), Some("editor"));
            assert_eq!(Module::Tour.role(&[("owner".into(), "first".into())]), None);
            assert_eq!(Module::Ticket.role(&[("VIEWER".into(), "first".into())]), Some("VIEWER"));
        }

        #[tokio::test]
        async fn ticket_staff_requires_active_member_and_expected_role() {
            let logged_in = Arc::new(AtomicBool::new(false));
            let active = Arc::new(AtomicBool::new(true));
            let member_reads = Arc::new(AtomicUsize::new(0));
            let router = Router::new().fallback({
                let logged_in = logged_in.clone();
                let active = active.clone();
                let member_reads = member_reads.clone();
                move |request: Request| {
                    let logged_in = logged_in.clone();
                    let active = active.clone();
                    let member_reads = member_reads.clone();
                    async move {
                        match request.uri().path() {
                            ticket_api::LOGIN => {
                                let body = to_bytes(request.into_body(), 4096).await.unwrap();
                                let body: Value = serde_json::from_slice(&body).unwrap();
                                assert_eq!(body["account_id"], 42);
                                assert_eq!(body["email"], "employee@example.invalid");
                                logged_in.store(true, Ordering::SeqCst);
                                ([("x-auth-token", "fixture-ticket")], Body::empty()).into_response()
                            }
                            ticket_api::MEMBER => {
                                member_reads.fetch_add(1, Ordering::SeqCst);
                                assert_eq!(request.headers()[header::COOKIE], "token=fixture-ticket");
                                if !logged_in.load(Ordering::SeqCst) { return StatusCode::UNAUTHORIZED.into_response(); }
                                axum::Json(json!({"data":{"email":"employee@example.invalid","account_id":42,
                                    "status":if active.load(Ordering::SeqCst) { "ACTIVE" } else { "INVITED" },
                                    "role":"VIEWER"}})).into_response()
                            }
                            ticket_api::LOGOUT => {
                                logged_in.store(false, Ordering::SeqCst);
                                StatusCode::NO_CONTENT.into_response()
                            }
                            _ => StatusCode::UNAUTHORIZED.into_response(),
                        }
                    }
                }
            });
            let (backend, origin) = upstream(Module::Ticket, router).await;
            let employee = credential("employee@example.invalid");
            let site = Site { origin: origin.to_string(), account_id: Some(42), manager: None, publishable_key: None };
            let cookie = backend.ticket_login(&origin, &site, &employee, "VIEWER").await.unwrap();
            assert_eq!(member_reads.load(Ordering::SeqCst), 1);
            backend.sign_out(&origin, &cookie).await.unwrap();
            assert_eq!(member_reads.load(Ordering::SeqCst), 2);
            assert!(!logged_in.load(Ordering::SeqCst));
            assert_eq!(backend.ticket_login(&origin, &site, &employee, "ADMIN").await.unwrap_err().0, StatusCode::FORBIDDEN);
            active.store(false, Ordering::SeqCst);
            assert_eq!(backend.ticket_login(&origin, &site, &employee, "VIEWER").await.unwrap_err().0, StatusCode::FORBIDDEN);
            assert!(!logged_in.load(Ordering::SeqCst));
        }

        #[tokio::test]
        async fn tour_staff_redeems_invite_and_retries_only_while_departed() {
            const MEMBER: &str = "43753e54-3c4c-4f12-aa60-d64e77201a31";
            let redeemed = Arc::new(AtomicBool::new(false));
            let signed = Arc::new(AtomicBool::new(false));
            let fail_next = Arc::new(AtomicBool::new(false));
            let deactivation_requests = Arc::new(AtomicUsize::new(0));
            let router = Router::new().fallback({
                let redeemed = redeemed.clone();
                let signed = signed.clone();
                let fail_next = fail_next.clone();
                let deactivation_requests = deactivation_requests.clone();
                move |request: Request| {
                    let redeemed = redeemed.clone();
                    let signed = signed.clone();
                    let fail_next = fail_next.clone();
                    let deactivation_requests = deactivation_requests.clone();
                    async move {
                        let path = request.uri().path();
                        let manager = request.headers().get(header::COOKIE).is_some_and(|v| v == "voyant-admin.session_token=fixture-manager");
                        match path {
                            tour_api::LOGIN => {
                                let body = to_bytes(request.into_body(), 4096).await.unwrap();
                                let body: Value = serde_json::from_slice(&body).unwrap();
                                let cookie = if body["email"] == "manager@example.invalid" {
                                    "voyant-admin.session_token=fixture-manager; HttpOnly; Secure"
                                } else {
                                    assert!(redeemed.load(Ordering::SeqCst));
                                    signed.store(true, Ordering::SeqCst);
                                    "voyant-admin.session_token=fixture-employee; HttpOnly; Secure"
                                };
                                ([(header::SET_COOKIE, cookie)], Body::empty()).into_response()
                            }
                            tour_api::MEMBERS if manager => {
                                let data = if redeemed.load(Ordering::SeqCst) {
                                    vec![json!({"id":MEMBER,"email":"employee@example.invalid","roleId":"editor","status":"active"})]
                                } else { Vec::new() };
                                axum::Json(json!({"data":data})).into_response()
                            }
                            tour_api::INVITATIONS if manager => {
                                let body = to_bytes(request.into_body(), 4096).await.unwrap();
                                let body: Value = serde_json::from_slice(&body).unwrap();
                                assert_eq!(body["roleId"], "editor");
                                axum::Json(json!({"data":{"acceptUrl":format!("https://example.invalid/accept-invite?token={}","a".repeat(43))}})).into_response()
                            }
                            path if path == format!("/{}/{}/redeem", tour_api::REDEEM.trim_start_matches('/'), "a".repeat(43)) => {
                                redeemed.store(true, Ordering::SeqCst);
                                axum::Json(json!({"data":{"id":MEMBER}})).into_response()
                            }
                            tour_api::LOGOUT => {
                                if !manager { signed.store(false, Ordering::SeqCst); }
                                axum::Json(json!({"success":true})).into_response()
                            }
                            path if path == format!("{}/{MEMBER}", tour_api::MEMBERS) && manager => {
                                assert_eq!(request.method(), Method::DELETE);
                                deactivation_requests.fetch_add(1, Ordering::SeqCst);
                                if fail_next.swap(false, Ordering::SeqCst) {
                                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                                }
                                signed.store(false, Ordering::SeqCst);
                                axum::Json(json!({"data":{"id":MEMBER,"status":"deactivated"}})).into_response()
                            }
                            "/api/auth/admin/get-session" => {
                                assert_eq!(request.uri().query(), Some("disableCookieCache=true"));
                                let data = if !manager && signed.load(Ordering::SeqCst) {
                                    json!({"user":{"id":MEMBER}})
                                } else { Value::Null };
                                axum::Json(data).into_response()
                            }
                            _ => StatusCode::NOT_FOUND.into_response(),
                        }
                    }
                }
            });
            let (backend, origin) = upstream(Module::Tour, router).await;
            let site = Site { origin: origin.to_string(), account_id: None,
                manager: Some(credential("manager@example.invalid")), publishable_key: None };
            let employee = credential("employee@example.invalid");
            let cookie = backend.tour_staff_login(&origin, &site, &employee, "editor", true).await.unwrap();
            assert!(redeemed.load(Ordering::SeqCst));
            backend.sign_out(&origin, &cookie).await.unwrap();
            assert!(!signed.load(Ordering::SeqCst));
            let cookie = backend.tour_login(&origin, &employee).await.unwrap();
            let manager = backend.tour_login(&origin, site.manager.as_ref().unwrap()).await.unwrap();
            assert!(signed.load(Ordering::SeqCst));
            let departed = AtomicBool::new(true);
            fail_next.store(true, Ordering::SeqCst);
            retry(|| async {
                let result = backend.stop_departed_member(&origin, &manager, &employee,
                    || Ok(departed.load(Ordering::SeqCst))).await;
                if result.is_err() { departed.store(false, Ordering::SeqCst); }
                result
            }).await.unwrap();
            assert_eq!(deactivation_requests.load(Ordering::SeqCst), 1);
            assert!(signed.load(Ordering::SeqCst));
            fail_next.store(true, Ordering::SeqCst);
            retry(|| backend.stop_departed_member(&origin, &manager, &employee, || Ok(true))).await.unwrap();
            assert_eq!(deactivation_requests.load(Ordering::SeqCst), 3);
            assert!(!signed.load(Ordering::SeqCst));
            backend.sign_out(&origin, &cookie).await.unwrap();
        }
    };
}

#[cfg(test)]
macro_rules! application_module_tests {
    (proxy) => {
        use super::Workspace;
        use axum::http::StatusCode;
        use reqwest::Client;

        #[tokio::test]
        async fn workspace_keeps_institution_routes_local_and_forwards_only_citizenpay() {
            use axum::{Router, body::{Body, to_bytes}, extract::{Path, Request}, http::header, routing::get};
            use std::net::{Ipv4Addr, TcpListener};
            use tower::ServiceExt;

            let _ = rustls::crypto::ring::default_provider().install_default();
            let certificate = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
            let pem = certificate.cert.pem();
            let bind = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            bind.set_nonblocking(true).unwrap();
            let address = bind.local_addr().unwrap();
            let router = Router::new().route("/api/onstate/citizenpay/receipts", get(|request: Request| async move {
                let origin = request.headers()[header::ORIGIN].to_str().unwrap();
                let token = &request.headers()[header::AUTHORIZATION];
                match nodeon::ApplicationAudience::from_origin(origin).unwrap() {
                    nodeon::ApplicationAudience::Private => assert_eq!(token, "Bearer private-app.fixture"),
                    nodeon::ApplicationAudience::Personal => assert_eq!(token, "Bearer personal-app.fixture"),
                }
                assert_eq!(request.uri().query(), Some("after=one"));
                assert!(!request.headers().contains_key(header::COOKIE));
                axum::Json(serde_json::json!({"code":0,"data":["shared-receipt"]}))
            }))
                .route("/api/onstate/host/health", get(|request: Request| async move {
                    assert!(!request.headers().contains_key(header::AUTHORIZATION));
                    axum::Json(serde_json::json!({"code":0,"data":{"modules":[
                        {"id":"registry","version":"1.0.0"},{"id":"citizenpay","version":"1.0.1"}
                    ]}}))
                }))
                .route("/modules/citizenpay/module.js", get(|request: Request| async move {
                    assert_eq!(request.uri().query(), Some("v=fixture"));
                    assert!(!request.headers().contains_key(header::COOKIE));
                    ([(header::CONTENT_TYPE,"text/javascript")], "new module")
                }));
            let handle = axum_server::Handle::new();
            let tls = axum_server::tls_rustls::RustlsConfig::from_pem(
                pem.as_bytes().to_vec(), certificate.key_pair.serialize_pem().into_bytes(),
            ).await.unwrap();
            let server = tokio::spawn(axum_server::from_tcp_rustls(bind, tls).unwrap()
                .handle(handle.clone()).serve(router.into_make_service()));
            handle.listening().await.unwrap();
            let payments = Client::builder().no_proxy()
                .resolve("localhost", address).redirect(reqwest::redirect::Policy::none())
                .add_root_certificate(reqwest::Certificate::from_pem(pem.as_bytes()).unwrap()).build().unwrap();
            let mut workspace = Workspace { router: Router::new(), payments,
                pay_url: format!("https://localhost:{}/", address.port()).parse().unwrap(),
                audience: nodeon::ApplicationAudience::Private };
            for (audience, token) in [
                (nodeon::ApplicationAudience::Private, "Bearer private-app.fixture"),
                (nodeon::ApplicationAudience::Personal, "Bearer personal-app.fixture"),
            ] {
                workspace.audience = audience;
                let request = Request::builder()
                    .uri("/api/onstate/citizenpay/receipts?after=one")
                    .header(header::AUTHORIZATION, token)
                    .header(header::COOKIE, "unrelated=fixture")
                    .body(Body::empty())
                    .unwrap();
                let response = workspace.request(request).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
                let payload = to_bytes(response.into_body(), 1024).await.unwrap();
                let result: serde_json::Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(result["data"][0], "shared-receipt");

                let id = match audience {
                    nodeon::ApplicationAudience::Private => "private",
                    nodeon::ApplicationAudience::Personal => "personal",
                };
                let origin: reqwest::Url = audience.origin().parse().unwrap();
                let host = origin.host_str().unwrap().to_owned();
                let config = super::Config {
                    module: super::Module { id: id.into(), name: id.into(), icon: String::new(), url: origin.to_string() },
                    origin,
                    assets: Default::default(),
                    data: Default::default(), certificate: Default::default(), key: Default::default(), listen: address,
                };
                let auth = crate::session::Auth {
                    store: onpsql::Store::empty(), genesis: [7; 32],
                    module_id: id.into(), origin: audience.origin().into(),
                };
                let institution_paths = ["accounts", "account-operations", "governance"];
                const CID: &str = "GZ018-SFGYR-201206100-2026";
                // 经过外层真实宿主与内层单 CID 提取器，隔离链和业务数据。
                let inner = institution_paths.into_iter().fold(Router::new(), |router, path| {
                    router.route(&format!("/api/node/institutions/{{cid}}/{path}"),
                        get(|Path(cid): Path<String>| async move { cid }))
                });
                let backend = std::sync::Arc::new(Workspace {
                    router: inner, payments: workspace.payments.clone(),
                    pay_url: workspace.pay_url.clone(), audience,
                });
                let app = crate::web::router(crate::web::App::new(config, auth, backend));
                for path in institution_paths {
                    let request = Request::get(format!("/api/node/institutions/{CID}/{path}"))
                        .header(header::HOST, &host).header(header::AUTHORIZATION, token)
                        .body(Body::empty()).unwrap();
                    let response = app.clone().oneshot(request).await.unwrap();
                    if id == "private" {
                        assert_eq!(response.status(), StatusCode::OK, "{path}");
                        assert_eq!(to_bytes(response.into_body(), 1024).await.unwrap(), CID);
                    } else {
                        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
                    }
                }
                for (path, expected) in [
                    (super::CITIZENPAY_MANIFEST, StatusCode::OK),
                    ("/api/onapp/host/unknown", StatusCode::NOT_FOUND),
                    ("/tuyuwork", StatusCode::NOT_FOUND),
                    ("/tuyuwork/", StatusCode::NOT_FOUND),
                    ("/api/onapp/tuyuwork", StatusCode::NOT_FOUND),
                    ("/api/onapp/tuyuwork/devices", StatusCode::NOT_FOUND),
                ] {
                    let req = Request::get(path).header(header::HOST, &host)
                        .header(header::AUTHORIZATION, token).body(Body::empty()).unwrap();
                    let response = app.clone().oneshot(req).await.unwrap();
                    assert_eq!(response.status(), expected, "{id} {path}");
                    if expected == StatusCode::OK {
                        let payload = to_bytes(response.into_body(), 1024).await.unwrap();
                        let manifest: serde_json::Value = serde_json::from_slice(&payload).unwrap();
                        assert_eq!(manifest["data"]["modules"], serde_json::json!([{"id":"citizenpay","version":"1.0.1"}]));
                    }
                }
                for path in ["/api/onapp/tuyuwork/challenge", "/api/onapp/tuyuwork/web"] {
                    let req = Request::post(path).header(header::HOST, &host)
                        .header(header::ORIGIN, audience.origin())
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from("{}")).unwrap();
                    let response = app.clone().oneshot(req).await.unwrap();
                    assert_eq!(response.status(), StatusCode::NOT_FOUND, "{id} {path}");
                }
            }

            let script = Request::builder().uri("/modules/citizenpay/module.js?v=fixture")
                .header(header::COOKIE,"fixture")
                .body(Body::empty()).unwrap();
            let script = workspace.request(script).await.unwrap();
            assert_eq!(script.headers()[header::CONTENT_TYPE],"text/javascript");
            assert_eq!(to_bytes(script.into_body(),1024).await.unwrap(),"new module");

            let registry = Request::builder().uri("/modules/registry/module.js")
                .body(Body::empty()).unwrap();
            assert_eq!(workspace.request(registry).await.unwrap_err().0, StatusCode::NOT_FOUND);

            let institution = Request::builder().method("POST").uri("/api/onstate/citizenpay/orgout/submit")
                .body(Body::empty()).unwrap();
            assert_eq!(workspace.request(institution).await.unwrap_err().0, StatusCode::NOT_FOUND);

            let archive = Request::builder().method("POST").uri("/api/onstate/registry/private/sole").body(Body::empty()).unwrap();
            assert_eq!(workspace.request(archive).await.unwrap_err().0, StatusCode::NOT_FOUND);
            workspace.audience = nodeon::ApplicationAudience::Private;
            workspace.router = Router::new().route("/api/node/institutions/own",
                get(|| async { StatusCode::NO_CONTENT }));
            let own = Request::builder().uri("/api/node/institutions/own").body(Body::empty()).unwrap();
            assert_eq!(workspace.request(own).await.unwrap().status(), StatusCode::NO_CONTENT);
            handle.shutdown();
            server.await.unwrap().unwrap();
        }
    };

    (offbank) => {
        /// 使用本轮独立库和真实宿主路由验证局域网边界，不连接正式节点。
        #[cfg(all(test,feature="offbank"))]
        #[test]
        #[ignore="独立 PostgreSQL 19 模块验收"]
        fn offbank_workspace_is_private_to_its_host(){
            use axum::{body::Body,http::header};
            use tower::ServiceExt;
            let dir=std::env::temp_dir().canonicalize().unwrap().join(format!("offbank-host-{}",uuid::Uuid::new_v4()));
            std::fs::create_dir(&dir).unwrap();
            {
                let port=std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
                let cluster=onpsql::Cluster::start(onpsql::db::embedded::Config{
                    bin:std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap().into(),data:dir.join("pgdata"),archive:None,port
                }).unwrap();
                let store=onpsql::Store::open(&cluster.maintenance_url()).unwrap();
                let origin=onapp_offbank::ORIGIN;
                let config=Config{module:Module{id:"offbank".into(),name:"清算行".into(),icon:"bank.svg".into(),url:origin.into()},
                    origin:origin.parse().unwrap(),data:dir.clone(),assets:dir.clone(),
                    certificate:dir.join("cert.pem"),key:dir.join("key.pem"),listen:"127.0.0.1:0".parse().unwrap()};
                std::fs::write(dir.join("index.html"),"<title>清算行经营工作台</title>").unwrap();
                let auth=crate::session::Auth{store:store.clone(),genesis:[1;32],module_id:"offbank".into(),origin:origin.into()};
                let service=Arc::new(onapp_offbank::Workspace::new(store,"fixture".into()).unwrap());
                let app=crate::web::App::new(config,auth,service);
                tokio::runtime::Runtime::new().unwrap().block_on(async move{
                    let router=crate::web::router(app);
                    for (path,host,proxy,status) in [
                        ("/workbench","offbank.crcfrcn.com",false,200),
                        ("/login","offbank.crcfrcn.com",false,200),
                        ("/login","offbanks.crcfrcn.com",false,404),
                        ("/login","offbank.crcfrcn.com",true,403),
                        ("/api/onapp/offbank/overview","offbank.crcfrcn.com",false,401),
                        ("/session","offbank.crcfrcn.com",false,404),
                        ("/offbank/batch","offbank.crcfrcn.com",false,404),
                        ("/api/onapp/tuyuwork","offbank.crcfrcn.com",false,404),
                        ("/api/onapp/registration/submit","offbank.crcfrcn.com",false,404),
                    ] {
                        let method=if matches!(path,"/workbench"|"/login") {"GET"}else{"POST"};
                        let mut req=Request::builder().method(method).uri(path).header(header::HOST,host)
                            .header(header::ORIGIN,origin).header(header::CONTENT_TYPE,"application/json");
                        if proxy{req=req.header("x-forwarded-for","192.0.2.1");}
                        let res=router.clone().oneshot(req.body(Body::from("{}")).unwrap()).await.unwrap();
                        assert_eq!(res.status().as_u16(),status,"{host}{path}");
                        if status==200{assert!(res.headers().contains_key(header::SET_COOKIE));}
                    }
                });
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    };
}
