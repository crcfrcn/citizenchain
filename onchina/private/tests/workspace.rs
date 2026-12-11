// 私权工作台回归测试。
macro_rules! private_workspace_tests {
    (module) => {
        // 验证私权模块真实能力、工作台、业务路由和认证。 / Verify the real ability, workbench, business routing and authentication of the private rights module.

        use super::*;
        use onchina::modules::model::ModuleBusiness;

        #[test]
        fn actual_module_preserves_owned_capabilities_and_workspaces() {
            onchina::modules::test_support::assert_actual_module(&Module::default());
        }

        #[test]
        fn unknown_institution_never_gets_a_business_workspace() {
            assert!(declaration("").is_none());
            assert!(declaration("UNKNOWN").is_none());
            assert!(declaration("PMUL").is_none());
        }

        #[test]
        fn module_routes_match_owner_golden() {
            let expected: serde_json::Value = serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/routes.json"))).unwrap();
            let description = Module::default().describe();
            let mut actual: Vec<_> = description
                .routes
                .iter()
                .map(|route| {
                    (
                        route.group.clone(),
                        route.path.clone(),
                        route
                            .methods
                            .iter()
                            .map(|method| method.to_lowercase())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            let mut expected: Vec<_> = expected
                .as_array()
                .unwrap()
                .iter()
                .map(|route| {
                    (
                        route["group"].as_str().unwrap().to_string(),
                        route["path"].as_str().unwrap().to_string(),
                        route["methods"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|method| method.as_str().unwrap().to_string())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            actual.sort();
            expected.sort();
            assert_eq!(actual, expected);
        }

        #[tokio::test]
        async fn real_owned_router_preserves_authentication_and_missing_api_status() {
            use tower::ServiceExt;
            let module = std::sync::Arc::new(Module::default());
            let declared = module.describe().routes;
            let router = onchina::testing::router_for(module);
            for route in declared.iter().filter(|route| route.group == "admin") {
                let mut path = route.path.clone();
                while let Some(start) = path.find('{') {
                    let end = path[start..].find('}').unwrap() + start;
                    path.replace_range(start..=end, "example");
                }
                for method in &route.methods {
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
                        axum::http::StatusCode::UNAUTHORIZED,
                        "{method} {path}"
                    );
                }
            }
            let missing = router
                .oneshot(
                    axum::http::Request::builder()
                        .uri("/api/not-installed/operation")
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(missing.status(), axum::http::StatusCode::NOT_FOUND);
            let bytes = axum::body::to_bytes(missing.into_body(), 4096)
                .await
                .unwrap();
            // 原内部模块未匹配路由返回空404；公共宿主另核验JSON错误。 / The original internal module does not match the route and returns an empty 404; the public host checks the JSON error separately.
            assert!(bytes.is_empty());
        }


        #[tokio::test]
        async fn retired_membership_routes_are_not_registered() {
            use tower::ServiceExt;
            let router = onchina::testing::router_for(std::sync::Arc::new(Module::default()));
            for (method, path) in [
                ("GET", "/api/membership/platform-prices"),
                ("POST", "/api/membership/platform-prices/propose"),
            ] {
                let response = router.clone().oneshot(
                    axum::http::Request::builder().method(method).uri(path)
                        .body(axum::body::Body::empty()).unwrap()
                ).await.unwrap();
                assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);
            }
        }
    };

    (sections) => {
        // 验证私权机构工作台归属及注册局工作台隔离。 / Verify the ownership of the workbench of the private authority and the isolation of the workbench of the registry.

        use onchina::workspace::build_institution_workspace;
        use onchina::workspace::model::WorkspaceKind;

        #[test]
        fn private_legal_institution_gets_own_private_workspace() {
            let catalog = onchina::modules::test_support::fixture_catalog();
            let workspace = build_institution_workspace(
                &catalog,
                "SFGQ",
                Some("示例私权机构"),
                onchina::modules::capability::capabilities_for(&catalog, "SFGQ"),
                Vec::new(),
            );
            assert_eq!(workspace.workspace_kind, WorkspaceKind::Private);
            assert!(workspace.workspace_modules.is_empty());
        }

        #[test]
        fn registry_and_private_workspaces_never_share_kind() {
            let catalog = onchina::modules::test_support::fixture_catalog();
            let registry = build_institution_workspace(
                &catalog,
                "FRG",
                None,
                onchina::modules::capability::capabilities_for(&catalog, "FRG"),
                Vec::new(),
            );
            let private = build_institution_workspace(
                &catalog,
                "SFGQ",
                None,
                onchina::modules::capability::capabilities_for(&catalog, "SFGQ"),
                Vec::new(),
            );
            assert_eq!(registry.workspace_kind, WorkspaceKind::Registry);
            assert_eq!(private.workspace_kind, WorkspaceKind::Private);
        }
    };
}
