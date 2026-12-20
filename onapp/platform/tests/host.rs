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
async fn personal_application_serves_login_and_rejects_registration_and_staff() {
    let scratch = Scratch::new();
    let _ = fixture(&scratch.0);
    let modules = json!([{
        "id": "personal", "name": "个人应用", "icon": "personal.png",
        "url": onstate::PERSONAL_APPLICATION_ORIGIN,
    }]);
    fs::write(scratch.0.join("modules.json"), modules.to_string()).unwrap();
    let config = Config::load(&scratch.0, &scratch.0, "personal").unwrap();
    let store = Store::empty();
    let backend = modules::backend(&config, &store).unwrap();
    let auth = Auth { store, genesis: [3; 32], module_id: Arc::from("personal"),
        origin: Arc::from(onstate::PERSONAL_APPLICATION_ORIGIN) };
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
            .header(header::ORIGIN, onstate::PERSONAL_APPLICATION_ORIGIN)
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
