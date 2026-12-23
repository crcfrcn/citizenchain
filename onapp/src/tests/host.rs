//! 用独立数据目录回归默认挂载、登录边界和锁定上游站点。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::{
    modules::{self, Backend, Config, Employee, Operation},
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

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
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
        let req = Request::get("/api/registration/choices")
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
        assert!(!choices["kinds"].as_array().unwrap().is_empty());
    }
    for (route, expected) in [
        (key("health"), StatusCode::NO_CONTENT),
        (crate::modules::CITIZENPAY_MANIFEST, StatusCode::NOT_FOUND),
        (key("workbench"), StatusCode::SEE_OTHER),
        ("/api/registration/choices", StatusCode::UNAUTHORIZED),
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
            Request::post("/api/registration/submit")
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
        let path = format!("/api/onapp/{verb}");
        let response = app.clone().oneshot(request(&path, "https://app.example.invalid", &payload)).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}

#[cfg(all(unix, feature = "all"))]
#[tokio::test]
#[ignore = "需要本轮独占的 PostgreSQL 测试库"]
async fn five_merchant_hosts_keep_wallet_challenges_and_sessions_in_scope() {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use nodeon::onauth::{FLOW_COOKIE, SESSION_COOKIE};
    use sha2::{Digest, Sha256};
    use sp_core::{Pair, sr25519};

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
        include_str!("../../tuyufood/module.toml"),
        include_str!("../../tuyuhotel/module.toml"),
        include_str!("../../tuyuticket/module.toml"),
        include_str!("../../tuyutour/module.toml"),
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
        let backend = modules::backend(&config, &store).unwrap();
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

        let poll = |session| Request::get(format!("/api/admin/auth/qr/result?challengeId={challenge}&sessionId={session}&candidateCid={cid}"))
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
        let request = Request::post("/api/admin/auth/qr/complete")
            .header(header::HOST, &host).header(header::ORIGIN, &origin)
            .header(header::COOKIE, flow_cookie).header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"challengeId":challenge,"sessionId":browser,"candidateCid":cid,
                "accountId":account,"signature":format!("0x{}", hex::encode(signature)), "response":wire.to_string()})
                .to_string())).unwrap();
        let rejected = app.clone().oneshot(request).await.unwrap();
        assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY, "{id}");
        assert!(!rejected.headers().contains_key(header::SET_COOKIE), "{id}");

        // 夹具从链上岗位核验后的持久化入口开始，后续请求走五个真实宿主。
        let token = format!("{cid}.{}", uuid::Uuid::new_v4().simple());
        let digest = hex::encode(Sha256::digest(token.as_bytes()));
        records.redeem_challenge(&challenge, &scoped_flow, &digest, now, now + 900).unwrap();
        assert!(records.redeem_challenge(&challenge, &scoped_flow, &digest, now, now + 900).is_err(), "{id}");
        assert_eq!(records.session_actor(&digest, now).unwrap(), Some((cid.to_owned(), account.clone())), "{id}");
        assert_eq!(app.clone().oneshot(poll(browser)).await.unwrap().status(), StatusCode::NOT_FOUND, "{id}");

        let submit_request = Request::post("/api/registration/submit")
            .header(header::HOST, &host).header(header::ORIGIN, &origin)
            .header(header::COOKIE, flow_cookie).header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"requestId":uuid::Uuid::new_v4().to_string(),"response":"fixture"}).to_string()))
            .unwrap();
        let missing = app.clone().oneshot(submit_request).await.unwrap();
        assert_eq!(missing.status(), StatusCode::BAD_REQUEST, "{id}");
        println!("{id} {origin} {workbench} scope and registration payload verified");
        sessions.push((id, app, host, origin, workbench, flow_cookie.to_owned(), token));
    }

    for (id, app, host, origin, workbench, flow, token) in &sessions {
        let cookie = |token: &str| format!("{flow}; {SESSION_COOKIE}={token}");
        for (owner, _, _, _, _, _, presented_token) in &sessions {
            let response = app.clone().oneshot(Request::get("/api/onapp/boot")
                .header(header::HOST, host).header(header::COOKIE, cookie(presented_token))
                .body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{id}");
            let body: Value = serde_json::from_slice(&axum::body::to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
            assert_eq!(body["signed"], *owner == *id, "{owner} → {id}");
            assert_eq!(body["workbench"], *workbench, "{id}");
        }
        let response = app.clone().oneshot(Request::post("/api/onapp/logout")
            .header(header::HOST, host).header(header::ORIGIN, origin)
            .header(header::COOKIE, cookie(token)).body(Body::empty()).unwrap()).await.unwrap();
        assert!(response.status().is_redirection(), "{id}");
        assert!(response.headers()[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"), "{id}");
        let response = app.clone().oneshot(Request::get(*workbench)
            .header(header::HOST, host).header(header::COOKIE, cookie(token))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.headers()[header::LOCATION], "/login", "{id}");
    }
}

#[tokio::test]
async fn personal_application_serves_login_and_rejects_registration_and_staff() {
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
        ("/api/registration/choices", StatusCode::NOT_FOUND),
        ("/staff", StatusCode::NOT_FOUND),
        ("/api/staff/status", StatusCode::NOT_FOUND),
        ("/api/private/sole", StatusCode::NOT_FOUND),
    ] {
        let response = app.clone().oneshot(Request::get(path)
            .header(header::HOST, "personal.crcfrcn.com").body(Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(response.status(), status, "{path}");
    }
    for path in ["/api/registration/approval", "/api/registration/prepare", "/api/registration/submit"] {
        let response = app.clone().oneshot(Request::post(path)
            .header(header::HOST, "personal.crcfrcn.com")
            .header(header::ORIGIN, nodeon::PERSONAL_APPLICATION_ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}")).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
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

struct Example;

impl Backend for Example {
    fn verify(&self) -> Result<(), String> {
        Ok(())
    }
    fn workbench(&self) -> &'static str {
        "/workbench"
    }
    fn staff_labels(&self) -> Value {
        json!({})
    }
    fn valid_employee(&self, name: &str) -> bool {
        !name.is_empty()
    }
    fn authorize(&self, _: &Value, _: bool) -> web::Http<bool> {
        Ok(false)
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
    fn employee<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> Operation<'a, Arc<dyn Employee>> {
        Box::pin(async { Err(web::fail(StatusCode::UNAUTHORIZED, "测试应用")) })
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
        let request = Request::get("/api/registration/choices")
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
