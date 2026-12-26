// 司法模块回归测试。
macro_rules! judicial_tests {
    (module) => {
        // 验证司法模块真实声明、路由、工作台及权限边界。 / Verify the true statement, routing, workbench and authority boundaries of the judicial module.

        use super::*;
        use nodeon::modules::model::ModuleBusiness;

        #[test]
        fn actual_module_preserves_owned_capabilities_and_workspaces() {
            nodeon::modules::test_support::assert_actual_module(&Module::default());
        }

        #[test]
        fn unknown_institution_never_gets_a_business_workspace() {
            assert!(declaration("").is_none());
            assert!(declaration("UNKNOWN").is_none());
            assert!(declaration("PMUL").is_none());
        }

        #[test]
        fn unopened_judicial_business_has_no_routes_or_submit_purposes() {
            let description = Module::default().describe();
            assert!(description.routes.is_empty());
            assert!(description.purposes.is_empty());
            assert!(description.actions.is_empty());
            assert_eq!(
                description.frontend_workspace.as_deref(),
                Some("JudicialWorkspace")
            );
        }

        #[tokio::test]
        async fn real_owned_router_preserves_authentication_and_missing_api_status() {
            use tower::ServiceExt;
            let module = std::sync::Arc::new(Module::default());
            let declared = module.describe().routes;
            let router = nodeon::testing::router_for(module);
            for route in declared.iter().filter(|route| route.group == "institution") {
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
                        .uri("/api/onstate/not-installed/operation")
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
    };

    (sections) => {
        // 司法工作台只覆盖现有能力、分区和禁用条件。 / The judicial workbench only covers existing capabilities, subdivisions and disabled conditions.
        use super::*;
        use nodeon::modules::capability::{CapabilitySet, EMPTY};
        use nodeon::modules::model::WorkspaceSectionKind;

        #[test]
        fn sections_preserve_order_and_unopened_actions_stay_disabled() {
            let sections = judicial_sections(EMPTY);
            assert_eq!(
                sections
                    .iter()
                    .map(|section| section.workspace_section)
                    .collect::<Vec<_>>(),
                vec![
                    WorkspaceSectionKind::Operations,
                    WorkspaceSectionKind::Display,
                    WorkspaceSectionKind::Records
                ]
            );
            assert!(sections[0]
                .workspace_actions
                .iter()
                .all(|action| !action.enabled));
            assert_eq!(
                sections[2].workspace_actions[0].action,
                "view_operation_records"
            );
            assert!(!sections[2].workspace_actions[0].enabled);
        }

        #[test]
        fn independent_capability_bits_only_enable_their_own_actions() {
            let sections = judicial_sections(CapabilitySet {
                can_sign_legislation: true,
                ..EMPTY
            });
            assert!(
                sections[0]
                    .workspace_actions
                    .iter()
                    .find(|action| action.action == "sign_legislation")
                    .unwrap()
                    .enabled
            );
            assert_eq!(sections[0].workspace_actions.len(), 1);
            assert_eq!(sections[1].workspace_actions.len(), 1);
            assert_eq!(sections[1].workspace_actions[0].action, "view_institution_profile");
            assert!(sections[1].workspace_actions[0].enabled);
            assert!(!sections[2].workspace_actions[0].enabled);
        }
    };
}
