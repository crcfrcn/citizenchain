// Moved http regression tests, mounted beside their original implementation scopes.

macro_rules! http_tests {
    (communication_routes_route_tests) => {
        // 通过真实路由和HTTPS验证能力装载、权限及业务模块替换。 / Loading, permission and business module replacement through real routing and HTTPS verification capabilities.

        use super::*;
        use tower::ServiceExt;

        #[test]
        fn module_appointments_are_not_platform_routes() {
            let routes = platform_routes();
            assert!(routes.iter().all(|route| !route.description.path.starts_with("/api/admin/courtyard/")));
            assert!(routes.iter().any(|route| route.description.path == "/api/admin/institution/appointment/prepare"));
            assert!(routes.iter().any(|route| route.description.path == "/api/admin/chain/submit"));
        }

        #[tokio::test]
        #[ignore = "使用塔塔交付的独立 PostgreSQL 实例"]
        async fn federal_index_is_pinned_even_inside_a_city_session() {
            use onpsql::institution::Application;
            use axum::{body::{Body, to_bytes}, http::Request};
            let url = std::env::var("ONPSQL_TEST_ROUTED_DATABASE_URL").unwrap();
            assert_eq!(url.parse::<postgres::Config>().unwrap().get_dbname(), Some("onpsql_test_recipient"));
            let store = onpsql::Store::open(&url).unwrap();
            let state = crate::application_state(store.clone()).unwrap();
            let city = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
            let federal = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
            let expected = format!("{federal}_registry");
            let name = |db: &crate::Db| db.with_client(|conn| conn.query_one("SELECT current_database()", &[])
                .map(|row| row.get::<_, String>(0)).map_err(|e| e.to_string())).unwrap();
            let direct = state.db.public_index().unwrap();
            let probe = modules::model::ModuleRoute::new("app", "/api/app/test-index", &["GET"],
                get(move |State(state): State<AppState>| async move { name(&state.db) }));
            let router = assemble_routes(state.clone(), vec![probe]);
            store.scope(&city, Application::Registry, async {
                assert_eq!(name(&state.db), format!("{city}_registry"));
                assert_eq!(name(&direct), expected);
                let reply = router.oneshot(Request::builder().uri("/api/app/test-index")
                    .header("x-institution-cid", &city).body(Body::empty()).unwrap()).await.unwrap();
                assert_eq!(reply.status(), StatusCode::OK);
                assert_eq!(to_bytes(reply.into_body(), 100).await.unwrap().as_ref(), expected.as_bytes());
                assert_eq!(name(&state.db), format!("{city}_registry"));
            }).await.unwrap();
            assert!(store.subjects(Application::Public).unwrap().is_empty());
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
            let mut requests = vec![("POST".to_string(), "/api/admin/chain/submit".to_string())];
            for route in declared.into_iter().filter(|r| r.group == "admin") {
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
                        .uri("/api/not-installed/operation")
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
                        .uri("/api/health")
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
                ("POST", "/api/example/module-test/one", StatusCode::SERVICE_UNAVAILABLE),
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
            let request = axum::http::Request::builder()
                .method("POST")
                .uri("/api/example/module-test/one?value=kept")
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
            assert_eq!(body["uri"], "/api/example/module-test/one?value=kept");
            assert_eq!(body["body"], "original-body");
            assert_eq!(body["authorization"], "Bearer fixture-session");
            assert_eq!(body["passkey"], "fixture-proof");
            assert_eq!(body["grant"], "fixture-grant");
            let too_large = router
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/example/module-test/one")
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
                        .uri("/api/example/module-test/one")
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
                        .uri("/api/example/module-test/two")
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
                let bytes = axum::body::to_bytes(asset.into_body(), 4096).await.unwrap();
                assert_eq!(url, format!("/modules/example/{filename}?v={}", hex::encode(Sha256::digest(&bytes))));
                let header = std::str::from_utf8(&bytes).unwrap().lines().next().unwrap();
                assert!(header.contains("1.0.1"));
            }
            fixture.catalog.stop_all().unwrap();
            let unplugged = host(Arc::new(modules::ModuleCatalog::new(None)));
            let missing = unplugged
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/example/module-test/one")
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
            assert!(funds.iter().all(|r|r.description.group=="admin"));
            assert_eq!(funds.iter().filter(|r|r.description.methods==["GET"]).count(),2);
            assert!(!routes.iter().any(|r|r.description.path=="/api/institutions/{cid_number}/funds/submit"));
        }
    };
}
