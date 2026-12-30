// Moved http regression tests, mounted beside their original implementation scopes.

macro_rules! http_tests {
    (communication_routes_route_tests) => {
        // 通过真实路由和HTTPS验证能力装载、权限及业务模块替换。 / Loading, permission and business module replacement through real routing and HTTPS verification capabilities.

        use super::*;
        use tower::ServiceExt;

        #[tokio::test]
        async fn registry_read_diagnostics_only_cover_cities_and_binding_gets() {
            let request = |method: &str, uri: &str| {
                axum::http::Request::builder()
                    .method(method)
                    .uri(uri)
                    .body(axum::body::Body::empty())
                    .unwrap()
            };
            for path in [
                "/api/onstate/registry/cid/china/cities?provinceName=HN",
                "/api/onstate/registry/citizens/fixture-cid/binding",
            ] {
                let mut req = request("GET", path);
                let read = crate::modules::RegistryRead::start(&mut req, false).unwrap();
                let host_id = req.headers().get("x-registry-trace").unwrap().clone();
                let module = crate::modules::RegistryRead::start(&mut req, true).unwrap();
                assert_eq!(req.headers().get("x-registry-trace"), Some(&host_id));
                module.phase("session", Some(std::time::Duration::from_millis(1)), "ok");
                let response = module.response(read.timeout());
                assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
                assert_eq!(response.headers()["x-registry-trace"], host_id);
                assert_eq!(response.headers()["server-timing"], "registry-session;dur=1");
                let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
                let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(body["traceId"].as_str(), host_id.to_str().ok());
            }
            for (method, path) in [
                ("POST", "/api/onstate/registry/citizens/fixture-cid/binding"),
                ("GET", "/api/onstate/registry/citizens/fixture-cid/edit"),
                ("GET", "/api/onstate/registry/cid/china/towns"),
            ] {
                assert!(crate::modules::RegistryRead::start(&mut request(method, path), false).is_none());
            }
        }

        #[test]
        fn module_appointments_are_not_platform_routes() {
            let routes = platform_routes();
            assert!(routes.iter().all(|route| !route.description.path.starts_with("/api/onstate/courtyard/")));
            assert!(routes.iter().any(|route| route.description.path == "/api/node/institutions/appointment/prepare"));
            assert!(routes.iter().any(|route| route.description.path == "/api/node/chain/submit"));
        }


        #[tokio::test]
        async fn institution_scope_uses_matched_route_and_rejects_retired_paths() {
            let state = AppState {
                db: Db::empty_for_route_test(),
                rate_limiter: Arc::new(LocalRateLimiter::new()),
                modules: Arc::new(modules::ModuleCatalog::new(local_module())),
            };
            let retired = build_routes(state);
            let guarded = |request: axum::extract::Request| async move {
                match institution_cid_from_route(&request) {
                    None => StatusCode::NO_CONTENT,
                    Some("current-cid") => StatusCode::OK,
                    Some(_) => StatusCode::FORBIDDEN,
                }
            };
            let router = Router::new()
                .route("/api/node/institutions/own", get(guarded))
                .route("/api/node/institutions/governance/prepare", post(guarded))
                .route("/api/node/institutions/appointment/prepare", post(guarded))
                .route("/api/node/institutions/configuration/prepare", post(guarded))
                .route("/api/node/institutions/legal-representative/photo/{photo_id}", get(guarded))
                .route("/api/node/institutions/{cid_number}/accounts", get(guarded))
                .route("/api/node/institutions/{cid_number}/funds/sign/prepare", post(guarded));
            for (method, path, expected) in [
                ("GET", "/api/node/institutions/own", StatusCode::NO_CONTENT),
                ("POST", "/api/node/institutions/governance/prepare", StatusCode::NO_CONTENT),
                ("POST", "/api/node/institutions/appointment/prepare", StatusCode::NO_CONTENT),
                ("POST", "/api/node/institutions/configuration/prepare", StatusCode::NO_CONTENT),
                ("GET", "/api/node/institutions/legal-representative/photo/id", StatusCode::NO_CONTENT),
                ("GET", "/api/node/institutions/current-cid/accounts", StatusCode::OK),
                ("GET", "/api/node/institutions/other-cid/accounts", StatusCode::FORBIDDEN),
                ("POST", "/api/node/institutions/other-cid/funds/sign/prepare", StatusCode::FORBIDDEN),
                ("GET", "/api/node/institutions/appointment/prepare", StatusCode::METHOD_NOT_ALLOWED),
            ] {
                let response = router.clone().oneshot(axum::http::Request::builder()
                    .method(method).uri(path).body(axum::body::Body::empty()).unwrap()).await.unwrap();
                assert_eq!(response.status(), expected, "{method} {path}");
            }
            for (method, path) in [
                ("GET", "/api/admin/auth/check"),
                ("GET", "/api/institutions/own"),
                ("POST", "/api/institutions/appointment/prepare"),
                ("POST", "/api/onstate/host/client-diagnostics/module-load"),
            ] {
                let response = retired.clone().oneshot(axum::http::Request::builder()
                    .method(method).uri(path).body(axum::body::Body::empty()).unwrap()).await.unwrap();
                assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {path}");
                assert!(response.headers().get(axum::http::header::LOCATION).is_none());
            }
        }

        #[test]
        fn actual_module_preserves_capabilities_and_route_declarations() {
            if let Some(module) = local_module() {
                modules::test_support::assert_actual_module(module.as_ref());
            } else {
                assert_eq!(modules::ModuleCatalog::new(None).assets().len(), 0);
            }
        }

        #[tokio::test]
        async fn real_router_builds_and_protects_parameterized_business_routes() {
            let state = AppState {
                db: Db::empty_for_route_test(),
                rate_limiter: Arc::new(LocalRateLimiter::new()),
                modules: Arc::new(modules::ModuleCatalog::new(local_module())),
            };
            let declared = state
                .modules
                .local
                .as_ref()
                .map(|m| m.describe().routes)
                .unwrap_or_else(|| {
                    platform_routes()
                        .into_iter()
                        .map(|route| route.description)
                        .collect()
                });
            let router = build_routes(state);
            let mut requests = vec![("POST".to_string(), "/api/node/chain/submit".to_string())];
            for route in declared.into_iter().filter(|r| r.group == "institution") {
                let mut path = route.path.clone();
                while let Some(start) = path.find('{') {
                    let end = path[start..].find('}').unwrap() + start;
                    path.replace_range(start..=end, "example");
                }
                for method in route.methods {
                    requests.push((method, path.clone()));
                }
            }
            for (method, path) in requests {
                let response = router
                    .clone()
                    .oneshot(
                        axum::http::Request::builder()
                            .method(method.as_str())
                            .uri(&path)
                            .body(axum::body::Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    response.status(),
                    StatusCode::UNAUTHORIZED,
                    "{method} {path}"
                );
            }
            let missing = router
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .uri("/api/onstate/not-installed/operation")
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(missing.status(), StatusCode::NOT_FOUND);
            let missing_body = axum::body::to_bytes(missing.into_body(), 4096)
                .await
                .unwrap();
            let missing_json: serde_json::Value = serde_json::from_slice(&missing_body).unwrap();
            assert_eq!(missing_json["code"], 1004);
            assert!(missing_json["message"]
                .as_str()
                .unwrap()
                .contains("unavailable"));
            let response = router
                .oneshot(
                    axum::http::Request::builder()
                        .method("DELETE")
                        .uri("/api/onstate/host/health")
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        }
        #[tokio::test]
        async fn host_forwards_over_real_https_and_restart_replaces_only_module_software() {
            let mut fixture = modules::test_support::https_fixture("example").await;
            let host = |catalog| {
                build_routes(AppState {
                    db: Db::empty_for_route_test(),
                    rate_limiter: Arc::new(LocalRateLimiter::new()),
                    modules: catalog,
                })
            };
            let activate = fixture.defer_activation();
            let router = host(fixture.catalog.clone());
            for (method, path, expected) in [
                ("POST", "/api/onstate/example/module-test/one", StatusCode::SERVICE_UNAVAILABLE),
                ("GET", "/modules/example/module.js", StatusCode::NOT_FOUND),
            ] {
                let response = router.clone().oneshot(
                    axum::http::Request::builder().method(method).uri(path)
                        .body(axum::body::Body::empty()).unwrap()
                ).await.unwrap();
                assert_eq!(response.status(), expected);
            }
            assert!(fixture.catalog.assets().is_empty());
            activate();
            assert_eq!(fixture.catalog.assets()[0].id, "example");
            let previous_assets = fixture.catalog.assets().pop().unwrap();
            let request = axum::http::Request::builder()
                .method("POST")
                .uri("/api/onstate/example/module-test/one?value=kept")
                .header("authorization", "Bearer fixture-session")
                .header("x-passkey-assertion", "fixture-proof")
                .header("x-cid-security-grant", "fixture-grant")
                .body(axum::body::Body::from("original-body"))
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::CREATED);
            assert_eq!(response.headers()["x-module-version"], "1.0.0");
            let bytes = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["method"], "POST");
            assert_eq!(body["uri"], "/api/onstate/example/module-test/one?value=kept");
            assert_eq!(body["body"], "original-body");
            assert_eq!(body["authorization"], "Bearer fixture-session");
            assert_eq!(body["passkey"], "fixture-proof");
            assert_eq!(body["grant"], "fixture-grant");
            let too_large = router
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/onstate/example/module-test/one")
                        .body(axum::body::Body::from(vec![0u8; 1025]))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(too_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
            fixture.catalog.stop_all().unwrap();
            let stopped = router
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/onstate/example/module-test/one")
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(stopped.status(), StatusCode::SERVICE_UNAVAILABLE);
            fixture.restart("1.0.1", false).await;
            let restarted = host(fixture.catalog.clone());
            let response = restarted
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/onstate/example/module-test/two")
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.headers()["x-module-version"], "1.0.1");
            use sha2::{Digest, Sha256};
            let published = fixture.catalog.assets().pop().unwrap();
            for (filename, url) in [("module.js", published.script), ("module.css", published.stylesheet)] {
                let asset = restarted
                    .clone()
                    .oneshot(
                        axum::http::Request::builder()
                            .uri(url.as_str())
                            .body(axum::body::Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(asset.status(), StatusCode::OK);
                assert_eq!(asset.headers()["cache-control"], "public, max-age=31536000, immutable");
                let bytes = axum::body::to_bytes(asset.into_body(), 4096).await.unwrap();
                assert_eq!(url, format!("/modules/example/{filename}?v={}", hex::encode(Sha256::digest(&bytes))));
                let header = std::str::from_utf8(&bytes).unwrap().lines().next().unwrap();
                assert!(header.contains("1.0.1"));
            }
            for previous in [previous_assets.script, previous_assets.stylesheet] {
                let response = restarted
                    .clone()
                    .oneshot(
                        axum::http::Request::builder()
                            .uri(previous.as_str())
                            .body(axum::body::Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::CONFLICT);
                assert_eq!(response.headers()["cache-control"], "no-store");
            }
            fixture.catalog.stop_all().unwrap();
            let unplugged = host(Arc::new(modules::ModuleCatalog::new(None)));
            let missing = unplugged
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/onstate/example/module-test/one")
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(missing.status(), StatusCode::NOT_FOUND);
            assert!(missing.headers()["content-type"]
                .to_str()
                .unwrap()
                .contains("application/json"));
        }

        #[tokio::test]
        async fn account_errors_keep_real_binding_and_authentication_semantics_without_retired_admin_codes()
        {
            for (status, code, message, expected) in [
                (
                    StatusCode::FORBIDDEN,
                    2002,
                    "node binding required",
                    "ONSTATE_LOGIN_NODE_BINDING_REQUIRED",
                ),
                (
                    StatusCode::FORBIDDEN,
                    1003,
                    "必须使用当前所选机构和岗位",
                    "ONSTATE_AUTH_FORBIDDEN",
                ),
                (
                    StatusCode::FORBIDDEN,
                    1003,
                    "机构超出当前岗位作用域",
                    "ONSTATE_AUTH_FORBIDDEN",
                ),
                (
                    StatusCode::BAD_REQUEST,
                    1001,
                    "passkey setup required",
                    "ONSTATE_PASSKEY_SETUP_REQUIRED",
                ),
                (
                    StatusCode::FORBIDDEN,
                    2002,
                    "security grant required",
                    "ONSTATE_ADMIN_SECURITY_GRANT_REQUIRED",
                ),
                (
                    StatusCode::UNAUTHORIZED,
                    1002,
                    "missing bearer token",
                    "ONSTATE_AUTH_MISSING_TOKEN",
                ),
                (
                    StatusCode::FORBIDDEN,
                    2002,
                    "admin account_id already exists as federal admin",
                    "ONSTATE_AUTH_FORBIDDEN",
                ),
                (
                    StatusCode::FORBIDDEN,
                    2002,
                    "admin account_id already exists as city admin",
                    "ONSTATE_AUTH_FORBIDDEN",
                ),
                (
                    StatusCode::FORBIDDEN,
                    2002,
                    "city admin city limit reached",
                    "ONSTATE_AUTH_FORBIDDEN",
                ),
                (
                    StatusCode::FORBIDDEN,
                    2002,
                    "not an on-chain admin",
                    "ONSTATE_AUTH_FORBIDDEN",
                ),
            ] {
                let response = api_error(status, code, message);
                assert_eq!(response.status(), status);
                let bytes = axum::body::to_bytes(response.into_body(), 4096)
                    .await
                    .unwrap();
                let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(body["code"], code);
                assert_eq!(body["errorCode"], expected);
                assert_eq!(body["message"], message);
                assert!(!body["traceId"].as_str().unwrap().is_empty());
            }
        }

        #[test]
        fn funds_routes_remain_platform_owned_and_use_the_original_submit_endpoint() {
            let routes=platform_routes();
            let funds=routes.iter().filter(|r|r.description.path.contains("/funds")).collect::<Vec<_>>();
            assert_eq!(funds.len(),5);
            assert!(funds.iter().all(|r|r.description.group=="institution"));
            assert_eq!(funds.iter().filter(|r|r.description.methods==["GET"]).count(),2);
            assert!(!routes.iter().any(|r|r.description.path=="/api/node/institutions/{cid_number}/funds/submit"));
        }
    };

    (private_session) => {
        #[tokio::test]
        async fn private_application_session_stays_within_origin_and_workbench_routes() {
            use tower::ServiceExt;

            let policy = modules::AdminPolicy {
                specialized_roles: None,
                appointment_policy: |_, _| None,
                allows_application_route: |_, method, path| method == "GET" && matches!(path, "/api/onstate/citizenpay/receipts" | "/api/onstate/citizenpay/context"),
                external_configuration: None,
                can_review_external_governance: |_, _| false,
                can_update_registered_names: |_, _| false,
                visible_scope: |ctx| crate::authorization::rules::VisibleScope::own(&ctx.institution_cid_number),
                authorize_registrar: |_| unreachable!("read-only HTTP test"),
                authorize_request: |_, ctx, _, _| Box::pin(async move { Ok(ctx) }),
                profile_roles: |_, _| Box::pin(async { Vec::new() }),
            };
            let state = AppState::with_modules(
                Db::from_pool(onpsql::Store::empty()).unwrap(),
                Arc::new(modules::ModuleCatalog::new(None).with_admin_policy(policy)),
            );
            let app = Router::new()
                .fallback(|| async { StatusCode::NO_CONTENT })
                .layer(middleware::from_fn_with_state(state, public_application_scope));
            let private = crate::PRIVATE_APPLICATION_ORIGIN;
            let registry = "https://onstate.crcfrcn.com";
            for (origin, token, method, path, expected) in [
                (private, "private-app.fixture", "GET", "/api/onstate/citizenpay/receipts", StatusCode::NO_CONTENT),
                (registry, "fixture", "POST", "/api/onstate/registry/private/sole", StatusCode::NO_CONTENT),
                (registry, "private-app.fixture", "GET", "/api/node/auth/check", StatusCode::FORBIDDEN),
                (private, "private-app.fixture", "POST", "/api/onstate/registry/private/sole", StatusCode::FORBIDDEN),
                (private, "private-app.fixture", "POST", "/api/node/auth/node-binding/confirm", StatusCode::FORBIDDEN),
                (private, "fixture", "GET", "/api/onstate/citizenpay/receipts", StatusCode::FORBIDDEN),
                (crate::PERSONAL_APPLICATION_ORIGIN, "personal-app.fixture", "GET", "/api/onstate/citizenpay/receipts", StatusCode::NO_CONTENT),
                (crate::PERSONAL_APPLICATION_ORIGIN, "personal-app.fixture", "POST", "/api/onstate/citizenpay/orgout/submit", StatusCode::FORBIDDEN),
                (crate::PERSONAL_APPLICATION_ORIGIN, "private-app.fixture", "GET", "/api/onstate/citizenpay/context", StatusCode::FORBIDDEN),
                (private, "personal-app.fixture", "GET", "/api/onstate/citizenpay/context", StatusCode::FORBIDDEN),
                (registry, "personal-app.fixture", "GET", "/api/onapp/personal/auth/check", StatusCode::FORBIDDEN),
            ] {
                let request = axum::extract::Request::builder()
                    .method(method).uri(path).header("origin", origin)
                    .header("authorization", format!("Bearer {token}"))
                    .body(axum::body::Body::empty()).unwrap();
                assert_eq!(app.clone().oneshot(request).await.unwrap().status(), expected, "{method} {path}");
            }
        }
    };

    (platform_https) => {
        use super::*;
        use rustls::{ClientConfig, ClientConnection, RootCertStore, pki_types::ServerName};

        #[test]
        fn desktop_passkey_listener_starts_on_plain_thread_and_releases_port() {
            std::thread::spawn(|| {
                assert!(tokio::runtime::Handle::try_current().is_err());
                nodedesktop::tls::prepare_desktop_rpc_tls().unwrap();
                let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
                listener.set_nonblocking(true).unwrap();
                let address = listener.local_addr().unwrap();
                let tls = axum_server::tls_rustls::RustlsConfig::from_config(nodedesktop::tls::desktop_tls_config().unwrap());
                let server = passkey_listener(listener, tls).unwrap();
                assert!(std::net::TcpListener::bind(address).is_err());
                drop(server);
                assert!(std::net::TcpListener::bind(address).is_ok());
            }).join().unwrap();
        }

        fn client_hello(host: &'static str) -> Vec<u8> {
            let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions().expect("TLS versions")
                .with_root_certificates(RootCertStore::empty())
                .with_no_client_auth();
            let mut client = ClientConnection::new(Arc::new(config), ServerName::try_from(host).expect("host"))
                .expect("client hello");
            let mut message = Vec::new();
            client.write_tls(&mut message).expect("hello bytes");
            message
        }

        #[tokio::test]
        async fn shared_https_routes_each_domain_and_rejects_unknown_domains() {
            let routes = SharedRoutes::default();
            let mut upstreams = JoinSet::new();
            for (host, marker) in [("onstate.crcfrcn.com", b's'), ("food.tuyulove.com", b'f')] {
                let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("module listener");
                let address = listener.local_addr().expect("module address");
                routes.lock().expect("routes").insert(host.into(), Arc::new(Route {
                    owner: host.into(),
                    address: watch::channel(Some(address)).0,
                    activate: None,
                    requested: AtomicBool::new(false),
                    streams: Semaphore::new(1),
                }));
                upstreams.spawn(async move {
                    let (mut connection, _) = listener.accept().await.expect("module connection");
                    let (actual, _) = hello(&mut connection).await.expect("forwarded ClientHello");
                    assert_eq!(actual, host);
                    connection.write_u8(marker).await.expect("module response");
                });
            }
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("test ingress");
            let address = listener.local_addr().expect("test ingress address");
            let (stop, stopped) = oneshot::channel();
            let ingress = tokio::spawn(serve_https(listener, routes, stopped));
            for (host, marker) in [("food.tuyulove.com", b'f'), ("onstate.crcfrcn.com", b's')] {
                let mut connection = TcpStream::connect(address).await.expect("ingress connection");
                connection.write_all(&client_hello(host)).await.expect("client hello");
                assert_eq!(connection.read_u8().await.expect("routed response"), marker);
            }
            let mut unknown = TcpStream::connect(address).await.expect("unknown connection");
            unknown.write_all(&client_hello("unknown.example")).await.expect("unknown hello");
            assert_eq!(unknown.read(&mut [0]).await.expect("unknown route closed"), 0);
            while let Some(result) = upstreams.join_next().await {
                result.expect("upstream assertions");
            }
            stop.send(()).expect("stop ingress");
            ingress.await.expect("ingress task").expect("ingress shutdown");
        }
    };

    (platform_dns) => {
        use super::*;
        use hickory_proto::{op::Query, rr::Name};
        use serde::Deserialize;

        #[derive(Deserialize)]
        struct DnsGold {
            domains: Vec<String>,
            outside: Vec<String>,
            ttl: u32,
        }

        fn query(host: &str, kind: RecordType) -> Vec<u8> {
            let mut request = Message::new();
            request.set_id(79).set_recursion_desired(true)
                .add_query(Query::query(Name::from_ascii(host).unwrap(), kind));
            request.to_vec().unwrap()
        }

        #[tokio::test]
        async fn udp_and_tcp_serve_only_the_nine_registered_domains() {
            let gold: DnsGold = serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dns.json"))).unwrap();
            assert_eq!(gold.domains.len(), 9);
            assert!(gold.domains.iter().any(|host|host=="offbank.crcfrcn.com"));
            assert!(gold.outside.iter().any(|host|host=="offbanks.crcfrcn.com"));
            let port = if std::env::var_os("CITIZENCHAIN_TEST_BIND_DNS_53").is_some() { DNS_PORT } else { 0 };
            let (udp, tcp) = bind_dns(port).await.expect("node DNS listener");
            let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, udp.local_addr().unwrap().port());
            assert_eq!(tcp.local_addr().unwrap().port(), address.port());
            let routes = SharedRoutes::default();
            let task = tokio::spawn(serve_dns(udp, tcp, routes.clone()));

            tokio::time::timeout(Duration::from_secs(5), async {
                let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
                client.connect(address).await.unwrap();
                let mut packet = [0; MAX_DNS_QUERY];
                let first = &gold.domains[0];
                client.send(&query(first, RecordType::A)).await.unwrap();
                let count = client.recv(&mut packet).await.unwrap();
                let reply = Message::from_vec(&packet[..count]).unwrap();
                assert_eq!(reply.response_code(), ResponseCode::Refused);

                for host in &gold.domains {
                    routes.lock().unwrap().insert(host.clone(), Arc::new(Route {
                        owner: host.clone(),
                        address: watch::channel(None).0,
                        activate: None,
                        requested: AtomicBool::new(false),
                        streams: Semaphore::new(1),
                    }));
                }
                for host in &gold.domains {
                    client.send(&query(&host.to_uppercase(), RecordType::A)).await.unwrap();
                    let count = client.recv(&mut packet).await.unwrap();
                    let reply = Message::from_vec(&packet[..count]).unwrap();
                    assert_eq!(reply.response_code(), ResponseCode::NoError);
                    assert_eq!(reply.id(), 79);
                    assert!(reply.authoritative());
                    assert!(!reply.recursion_available());
                    let [record] = reply.answers() else { panic!("expected one address for {host}") };
                    assert_eq!(record.ttl(), gold.ttl);
                    assert_eq!(record.data(), &RData::A(A(Ipv4Addr::LOCALHOST)));
                }
                for host in &gold.outside {
                    client.send(&query(host, RecordType::A)).await.unwrap();
                    let count = client.recv(&mut packet).await.unwrap();
                    let reply = Message::from_vec(&packet[..count]).unwrap();
                    assert_eq!(reply.response_code(), ResponseCode::Refused);
                    assert!(reply.answers().is_empty());
                }

                let mut stream = TcpStream::connect(address).await.unwrap();
                let request = query("onstate.crcfrcn.com", RecordType::A);
                stream.write_u16(request.len().try_into().unwrap()).await.unwrap();
                stream.write_all(&request).await.unwrap();
                let count = usize::from(stream.read_u16().await.unwrap());
                stream.read_exact(&mut packet[..count]).await.unwrap();
                let reply = Message::from_vec(&packet[..count]).unwrap();
                assert_eq!(reply.answers()[0].data(), &RData::A(A(Ipv4Addr::LOCALHOST)));

                client.send(&query(first, RecordType::AAAA)).await.unwrap();
                let count = client.recv(&mut packet).await.unwrap();
                let reply = Message::from_vec(&packet[..count]).unwrap();
                assert_eq!(reply.response_code(), ResponseCode::NoError);
                assert!(reply.authoritative());
                assert!(reply.answers().is_empty());
            }).await.expect("DNS responses before timeout");
            task.abort();
            assert!(task.await.unwrap_err().is_cancelled());
        }

        #[tokio::test]
        async fn bind_reports_the_failing_transport_and_releases_the_other_socket() {
            let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
            let port = udp.local_addr().unwrap().port();
            assert!(bind_dns(port).await.unwrap_err().starts_with("UDP "));
            drop(udp);

            let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
            let port = tcp.local_addr().unwrap().port();
            assert!(bind_dns(port).await.unwrap_err().starts_with("TCP "));
            let _udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).await.unwrap();
        }
    };
}
