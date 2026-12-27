#[allow(unused_macros)]
macro_rules! module_capability_tests {
    (cases) => {
        // 验证各类机构工作台能力和注册局上下级权限范围。 / Verify the ability of various institutions on the workbench and the scope of authority at the top and bottom of the registry.

        fn capabilities_for(code: &str) -> super::CapabilitySet {
            super::capabilities_for(&crate::modules::test_support::fixture_catalog(), code)
        }

        #[test]
        fn tier1_registry_keeps_subordinate_registry_business_superset() {
            let federal = capabilities_for("FRG");
            let city = capabilities_for("CREG");

            // FRG 是 CREG 的省级上游,注册局工作台业务能力必须覆盖 CREG。 / FRG is the provincial upstream of CREG, and the business capacity of the registry workbench must cover CREG.
            assert!(federal.can_view_citizens && city.can_view_citizens);
            assert!(federal.can_view_institutions && city.can_view_institutions);
            assert!(federal.can_view_private && city.can_view_private);
            assert!(federal.can_view_education && city.can_view_education);
            assert!(federal.can_manage_institutions && city.can_manage_institutions);
            assert!(federal.can_register_institutions && city.can_register_institutions);
            assert!(federal.can_business_write && city.can_business_write);
            assert!(federal.view_city_registry && city.view_city_registry);
        }

        #[test]
        fn only_federal_registry_has_the_federal_workspace_view() {
            let federal = capabilities_for("FRG");
            let city = capabilities_for("CREG");

            // CREG 保留正常机构浏览；具体写权仍由对应业务和岗位授权核验。 / CREG reserves normal institutional browsing; the specific writing right is still authorized and verified by the corresponding business and position.
            assert!(!city.view_federal_registry);
            assert!(federal.view_federal_registry);
        }

        #[test]
        fn national_judicial_yuan_has_no_registry_business() {
            let judicial = capabilities_for("NJD");

            // NJD 可进入司法院工作台，不获得注册局业务能力。 / NJD can enter the workbench of the judicial court without obtaining the business capacity of the registry.
            assert!(!judicial.can_view_citizens);
            assert!(!judicial.can_view_institutions);
            assert!(!judicial.view_city_registry);
            assert!(!judicial.view_federal_registry);
        }

        #[test]
        fn legislative_institutions_get_role_based_legislation_capabilities() {
            // 发起机构（国家众议会）：发起 + 代表机构表决。 / Initiating body (National House of Representatives): initiate + vote on behalf of the body.
            let house = capabilities_for("NRP");
            assert!(house.can_view_legislation);
            assert!(house.can_propose_legislation);
            assert!(house.cast_representative_vote);

            // 参议会:只表决,无发起权(权力分离硬约束)。 / Senate: only voting, no initiating power (separation of power hard constraint).
            let senate = capabilities_for("NSN");
            assert!(senate.cast_representative_vote);
            assert!(!senate.can_propose_legislation);

            // 市教委会：只提案，不参加代表机构表决（由市立法会表决）。 / Municipal Education Committee: only propose, do not participate in the voting of the representative body (voted by the Municipal Legislative Council).
            let city_education = capabilities_for("CEDU");
            assert!(city_education.can_propose_legislation);
            assert!(!city_education.cast_representative_vote);

            // 本轮任免/预算/签署位均未接入。 / This round of appointment and dismissal/budget/signing position has not been accessed.
            assert!(!house.can_propose_personnel);
            assert!(!house.can_propose_budget);
            assert!(!house.can_sign_legislation);
        }

        #[test]
        fn ownerless_cases_exercise_real_base_capabilities() {
            let empty = crate::modules::ModuleCatalog::new(None);
            let fixture = crate::modules::test_support::fixture_catalog();
            let golden: serde_json::Value =
                serde_json::json!({"capabilityCases": crate::modules::test_support::fixture_cases()});
            for case in golden["capabilityCases"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|case| case["owner"].is_null())
            {
                let code = case["code"].as_str().unwrap();
                // 无所属模块的夹具不得遮住真实base_capabilities分支。 / Fixtings without a module must not cover the real base_capabilities branch.
                assert!(
                    fixture.capabilities(code).is_none(),
                    "{code} must not be injected by fixture"
                );
                assert!(fixture.workspace(code).is_none());
                let expected = serde_json::to_value(super::EMPTY).unwrap();
                assert_eq!(
                    serde_json::to_value(super::capabilities_for(&empty, code)).unwrap(),
                    expected,
                    "{code}"
                );
                assert_eq!(
                    serde_json::to_value(super::capabilities_for(&fixture, code)).unwrap(),
                    expected,
                    "{code}"
                );
            }
            let ordinary = super::capabilities_for(&empty, "SFGQ");
            assert!(!ordinary.can_business_write && !ordinary.can_view_citizens);
        }


        #[test]
        fn reserve_module_login_checks_fixed_cid_and_module_ownership() {
            use crate::chain_runtime::{ActiveMembership, EntityPallet};
            use genesis::cid::code::{NRC, PRB, PRC};

            let catalog = crate::modules::test_support::fixture_catalog();
            let institutions = entitybase::institution::fixed_institutions();
            for code in [NRC, PRC, PRB] {
                let instances: Vec<_> = institutions.iter().filter(|entry| entry.code == code).collect();
                assert!(!instances.is_empty());
                for instance in instances {
                    let member = ActiveMembership {
                        owner: EntityPallet::Public,
                        institution_code: code,
                        cid_number: instance.cid_number.into(),
                        short_name: String::new(),
                        role_code: String::new(),
                        role_name: String::new(),
                        person_cid: String::new(),
                        town_code: Vec::new(),
                    };
                    // 独立模块归属由实际产物金标核验；此夹具汇总各机构声明。
                    assert!(member.permits_module(&catalog, Some("fixture")));
                    assert!(!member.permits_module(&catalog, Some("courtyard")));
                    let other = institutions.iter().find(|entry| entry.code != code).expect("另一类别");
                    let wrong_cid = ActiveMembership { cid_number: other.cid_number.into(), ..member };
                    assert!(!wrong_cid.permits_module(&catalog, Some("fixture")));
                    assert!(!wrong_cid.permits_module(&catalog, None));
                }
            }
        }

        #[test]
        fn institution_workspace_has_profile_without_personnel_list_capabilities() {
            for code in ["NRC", "PRC", "PRB", "NJD", "CGOV", "CEDU", "SFGY", "UNIN"] {
                let capabilities = capabilities_for(code);
                let serialized = serde_json::to_value(capabilities).unwrap();
                for removed in ["canViewOwnAdmins", "canViewFederalRegistryAdmins", "canViewCityRegistryAdmins", "canCrudCityRegistryAdmins"] {
                    assert!(serialized.get(removed).is_none(), "{code}: {removed}");
                }
                let sections = crate::workspace::manifest::own_institution_sections(capabilities);
                assert!(sections[0].workspace_actions.is_empty());
                assert_eq!(sections[1].workspace_actions.len(), 1);
                assert_eq!(sections[1].workspace_actions[0].action, "view_institution_profile");
                assert!(sections[1].workspace_actions[0].enabled);
            }
        }
    };
}

#[allow(unused_macros)]
macro_rules! module_process_tests {
    (cases) => {
        // 通过真实HTTPS验证模块超时、独立重启及证书信任边界。 / Verify module timeout, independent restart and certificate trust boundary through real HTTPS.

        use super::*;
        #[tokio::test]
        #[ignore = "仅供HTTPS进程回归通过精确名称拉起"]
        async fn https_child() {
            if std::env::var_os("ONSTATE_HTTPS_CHILD_TEST").is_none() {
                return;
            }
            let _ = rustls::crypto::ring::default_provider().install_default();
            let directory = PathBuf::from(std::env::var_os("ONSTATE_TEST_TLS_DIRECTORY").unwrap());
            let id = std::env::var("ONSTATE_TEST_MODULE_ID").unwrap();
            let health_id = id.clone();
            let workspace_id = id.clone();
            let route = format!("/api/onstate/{id}/module-test/{{id}}");
            let version = std::env::var("ONSTATE_TEST_VERSION").unwrap();
            let health_version = version.clone();
            let slow = std::env::var("ONSTATE_TEST_SLOW_WORKSPACE").unwrap() == "1";
            let app = axum::Router::new()
                    .route("/api/node/modules/health", axum::routing::get(move || {
                        let version = health_version.clone();
                        let id = health_id.clone();
                        async move { Json(serde_json::json!({"code":0,"data":{"status":"UP","module_id":id,"module_version":version}})) }
                    }))
                    .route(&route, axum::routing::post(move |request: Request| {
                        let version = version.clone();
                        async move {
                            let (parts, body) = request.into_parts();
                            let body = axum::body::to_bytes(body, 1024).await.unwrap();
                            let response = serde_json::json!({"version":version,"method":parts.method.as_str(),"uri":parts.uri.to_string(),
                                "authorization":parts.headers.get("authorization").and_then(|v|v.to_str().ok()),
                                "passkey":parts.headers.get("x-passkey-assertion").and_then(|v|v.to_str().ok()),
                                "grant":parts.headers.get("x-cid-security-grant").and_then(|v|v.to_str().ok()),
                                "body":String::from_utf8(body.to_vec()).unwrap()});
                            (StatusCode::CREATED, [("x-module-version", version)], Json(response))
                        }
                    }))
                    .route("/api/node/modules/workspace", axum::routing::get(move || {
                        let id = workspace_id.clone();
                        async move {
                        if slow { tokio::time::sleep(Duration::from_secs(60)).await; }
                        Json(serde_json::json!({"code":0,"data":[id]}))
                        }
                    }));
            let config = axum_server::tls_rustls::RustlsConfig::from_pem_file(
                directory.join("server.crt"),
                directory.join("server.key"),
            )
            .await
            .unwrap();
            let handle = axum_server::Handle::new();
            let close = handle.clone();
            let parent = crate::parent_shutdown(None);
            tokio::spawn(async move {
                crate::shutdown_signal(parent).await;
                close.graceful_shutdown(Some(Duration::from_millis(100)));
            });
            // 明确TCP地址类型，避免axum-server同时支持Unix地址时无法推断。 / Clarify the TCP address type to avoid inference when axum-server supports Unix address at the same time.
            axum_server::bind_rustls(
                std::env::var("ONSTATE_TEST_BIND")
                    .unwrap()
                    .parse::<std::net::SocketAddr>()
                    .unwrap(),
                config,
            )
            .handle(handle)
            .serve(app.into_make_service())
            .await
            .unwrap();
        }

        #[tokio::test]
        async fn https_workspace_timeout_and_restart_preserve_process_ownership() {
            let mut fixture = super::test_support::https_fixture("example").await;
            let old = fixture.catalog.remote("example").unwrap();
            let old_pid = old.child.lock().unwrap().id();
            assert_eq!(
                fixture
                    .catalog
                    .workspace_modules("test-cid", &HeaderMap::new())
                    .await,
                vec!["example"]
            );
            fixture.restart("1.0.1", true).await;
            assert!(old.child.lock().unwrap().try_wait().unwrap().is_some());
            assert_ne!(
                old_pid,
                fixture
                    .catalog
                    .remote("example")
                    .unwrap()
                    .child
                    .lock()
                    .unwrap()
                    .id()
            );
            assert_eq!(fixture.catalog.assets()[0].version, "1.0.1");
            let started = Instant::now();
            assert!(fixture
                .catalog
                .workspace_modules("test-cid", &HeaderMap::new())
                .await
                .is_empty());
            assert!(started.elapsed() < Duration::from_secs(9));
            fixture.catalog.stop_all().unwrap();
            fixture.catalog.stop_all().unwrap();
            assert!(fixture.catalog.assets().is_empty());
            let stopped = fixture.catalog.remote("example");
            assert!(stopped.is_none());
        }

        #[tokio::test]
        async fn slow_workspace_modules_do_not_serialize_or_hide_healthy_modules() {
            let mut first = super::test_support::https_fixture("slowone").await;
            let mut second = super::test_support::https_fixture("slowtwo").await;
            let ready = super::test_support::https_fixture("ready").await;
            first.restart("1.0.1", true).await;
            second.restart("1.0.1", true).await;
            let catalog = ModuleCatalog::new(None);
            for fixture in [&first, &second, &ready] {
                catalog
                    .remotes
                    .lock()
                    .unwrap()
                    .push(fixture.catalog.remote(&fixture.id).unwrap());
            }
            let start = Instant::now();
            assert_eq!(
                catalog
                    .workspace_modules("test-cid", &HeaderMap::new())
                    .await,
                vec!["ready"]
            );
            // 两个5秒超时若串行会超过10秒；允许调度余量，仍须保留健康模块。 / If two 5-second timeouts are serialized, it will exceed 10 seconds; if the scheduling margin is allowed, the health module must still be retained.
            assert!(start.elapsed() < Duration::from_secs(9));
            catalog.stop_all().unwrap();
        }

        #[tokio::test]
        async fn module_https_requires_certificate_trust_and_hostname() {
            let fixture = super::test_support::https_fixture("example").await;
            let untrusted = reqwest::Client::builder()
                .no_proxy()
                .https_only(true)
                .resolve("onstate.crcfrcn.com", fixture.address)
                .timeout(Duration::from_secs(2))
                .build()
                .unwrap();
            assert!(untrusted
                .get(format!(
                    "https://onstate.crcfrcn.com:{}/api/node/modules/health",
                    fixture.address.port()
                ))
                .send()
                .await
                .is_err());
            let wrong_host = reqwest::Client::builder()
                .no_proxy()
                .https_only(true)
                .resolve("wrong.invalid", fixture.address)
                .add_root_certificate(reqwest::Certificate::from_pem(fixture.ca.as_bytes()).unwrap())
                .timeout(Duration::from_secs(2))
                .build()
                .unwrap();
            assert!(wrong_host
                .get(format!(
                    "https://wrong.invalid:{}/api/node/modules/health",
                    fixture.address.port()
                ))
                .send()
                .await
                .is_err());
            fixture.catalog.stop_all().unwrap();
        }

        #[test]
        fn route_conflicts_include_method_and_path() {
            let route = RouteDescription {
                group: "institution".into(),
                path: "/api/onstate/example/{id}".into(),
                methods: vec!["GET".into()],
                body_limit: 2 * 1024 * 1024,
            };
            assert!(route_keys(&[route.clone()]).is_ok());
            for path in ["/api/admin/courtyard/decisions", "/api/courtyard/decisions",
                "/api/onstate/courtyard/admin/decisions", "/api/onstate/courtyard/"] {
                assert!(route_keys(&[RouteDescription { path: path.into(), ..route.clone() }]).is_err(), "{path}");
            }
            assert!(route_keys(&[RouteDescription { group: "admin".into(), ..route.clone() }]).is_err());
            assert!(route_keys(&[route.clone(), route]).is_err());
        }
        #[test]
        fn implicit_head_and_parameter_names_cannot_bypass_conflicts() {
            let get = RouteDescription {
                group: "institution".into(),
                path: "/api/onstate/example/{id}".into(),
                methods: vec!["GET".into()],
                body_limit: 1,
            };
            let head = RouteDescription {
                methods: vec!["HEAD".into()],
                path: "/api/onstate/example/{cid_number}".into(),
                ..get.clone()
            };
            assert!(route_keys(&[get.clone(), head]).is_err());
            let invalid = RouteDescription {
                path: "/api/onstate/example/{*all}".into(),
                ..get.clone()
            };
            assert!(route_keys(&[invalid]).is_err());
            let too_large = RouteDescription {
                body_limit: crate::MAX_REQUEST_BYTES + 1,
                ..get
            };
            assert!(route_keys(&[too_large]).is_err());
        }
        #[test]
        fn incompatible_metadata_and_core_action_replacement_are_rejected() {
            let mut description = ModuleDescription {
                id: "example".into(),
                version: "1.0.0".into(),
                interface_version: model::MODULE_INTERFACE_VERSION,
                frontend_source: "frontend/Workspace.tsx".into(),
                frontend_exports: vec!["Workspace".into()],
                frontend_workspace: Some("Workspace".into()),
                instance_workspace: false,
                routes: Vec::new(),
                purposes: Vec::new(),
                signing: None,
                actions: Vec::new(),
                capabilities: BTreeMap::new(),
                workspaces: BTreeMap::new(),
            };
            assert!(validate_description(&description).is_ok());
            let mut legacy = description.clone();
            legacy.interface_version = 1;
            assert!(
                validate_description(&legacy).is_err(),
                "旧私有CA模块必须在启动之前拒绝"
            );
            description.interface_version += 1;
            assert!(validate_description(&description).is_err());
            description.interface_version -= 1;
            description.frontend_workspace = Some("Missing".into());
            assert!(validate_description(&description).is_err());
            description.frontend_workspace = None;
            description.actions.push("NODE_BINDING_UNBIND".into());
            assert!(validate_description(&description).is_err());
            description.actions = vec!["EXAMPLE_OPERATION".into()];
            assert!(validate_description(&description).is_ok());
            description
                .capabilities
                .insert("FRG".into(), capability::EMPTY);
            assert!(validate_description(&description).is_err());
            description.capabilities.clear();
            description.frontend_source = "../frontend/Workspace.tsx".into();
            assert!(validate_description(&description).is_err());
        }
        #[test]
        fn legacy_signing_description_and_explicit_module_policy_use_the_same_wire_contract() {
            use test_support::{reserve_signing_description, signing_catalog};
            let legacy = reserve_signing_description("nrc", "NRC");
            assert!(validate_description(&legacy).is_ok());
            let wire = serde_json::to_value(&legacy).unwrap();
            assert!(wire.get("signing").is_none());
            let catalog = signing_catalog(serde_json::from_value(wire).unwrap());
            assert!(catalog.retains_signing_receipt(crate::governance::purpose("nrc")));
            assert!(catalog.historical_ballot("nrc", "NRC").is_some());
            assert!(catalog.historical_ballot("nrc", "PRC").is_none());
            assert!(catalog.historical_ballot("prc", "NRC").is_none());

            let mut explicit = describe_module("nrc", "1.0.0", "frontend/Workspace.tsx", &["Workspace"],
                Vec::new(), vec![crate::governance::purpose("nrc").into()],
                vec![], |code| (code == "NRC").then_some((capability::EMPTY, WorkspaceKind::Public, vec![])));
            assert!(explicit.signing.is_none(), "通用构造器把签名声明交给模块");
            explicit.routes = legacy.routes.clone();
            explicit.signing = crate::governance::legacy_signing_declaration(&legacy);
            let wire = serde_json::to_value(explicit).unwrap();
            let scope = &wire["signing"];
            assert_eq!(scope, &serde_json::json!({
                "receipt_purposes": ["NRC_WORKSPACE_GOVERNANCE"],
                "historical_ballot": {
                    "purpose": "NRC_WORKSPACE_GOVERNANCE",
                    "routes": [
                        {"method": "POST", "path": "/api/onstate/nrc/governance/prepare"},
                        {"method": "POST", "path": "/api/onstate/nrc/governance/recover"},
                        {"method": "GET", "path": "/api/onstate/nrc/governance/receipt"}
                    ]
                }
            }));
            let explicit: ModuleDescription = serde_json::from_value(wire).unwrap();
            assert!(validate_description(&explicit).is_ok());
        }

        #[test]
        fn signing_declaration_rejects_foreign_purpose_and_non_ballot_routes() {
            use test_support::{reserve_signing_description, signing_catalog};
            let base = reserve_signing_description("nrc", "NRC");
            let signing = crate::governance::legacy_signing_declaration(&base).unwrap();
            let mut foreign = base.clone();
            let mut wrong_purpose = signing.clone();
            wrong_purpose.receipt_purposes.push(crate::governance::purpose("prc").into());
            foreign.signing = Some(wrong_purpose);
            assert!(validate_description(&foreign).is_err());

            for (method, path) in [
                ("POST", "/api/onstate/prc/governance/prepare"),
                ("POST", "/api/onstate/nrc/governance/grandpa"),
                ("GET", "/api/node/institutions/own"),
                ("GET", "/api/onstate/nrc/governance/prepare"),
                ("GET", "/api/onstate/nrc/governance/receipt?requestId=x"),
            ] {
                let mut invalid = base.clone();
                let mut policy = signing.clone();
                policy.historical_ballot.as_mut().unwrap().routes.push(model::HistoricalBallotRoute {
                    method: method.into(), path: path.into(),
                });
                invalid.signing = Some(policy);
                assert!(validate_description(&invalid).is_err(), "{method} {path}");
            }
            let mut missing = base.clone();
            missing.signing = Some(signing);
            missing.routes.retain(|route| !route.path.ends_with("/receipt"));
            assert!(validate_description(&missing).is_err());

            let mut disabled = base;
            disabled.signing = Some(model::SigningDeclaration::default());
            assert!(validate_description(&disabled).is_ok());
            let disabled = signing_catalog(disabled);
            assert!(!disabled.retains_signing_receipt(crate::governance::purpose("nrc")));
            assert!(disabled.historical_ballot("nrc", "NRC").is_none());
        }

        #[test]
        fn identifiers_reject_paths() {
            for id in ["registry", "legislation", "judicial"] {
                assert!(valid_id(id));
            }
            for id in ["", "../registry", "/tmp/module", "Registry", "a-b"] {
                assert!(!valid_id(id));
            }
        }

    };

    (composition) => {
        use super::*;

        /// 两个真实HTTPS实例共享机构类型时，页面能力和入口同时保留。 / When two real HTTPS instances share the institutional type, the page capacity and entrance are retained at the same time.
        #[tokio::test]
        async fn same_institution_keeps_multiple_modules_and_instance_features() {
            let first = test_support::https_fixture("first").await;
            let second = test_support::https_fixture("second").await;
            let catalog = ModuleCatalog::new(None);
            for (fixture, caps) in [
                (
                    &first,
                    capability::CapabilitySet {
                        can_view_citizens: true,
                        ..capability::EMPTY
                    },
                ),
                (
                    &second,
                    capability::CapabilitySet {
                        can_view_education: true,
                        ..capability::EMPTY
                    },
                ),
            ] {
                let mut remotes = fixture.catalog.remotes.lock().unwrap();
                let remote = Arc::get_mut(&mut remotes[0]).unwrap();
                remote.description.capabilities.insert("FRG".into(), caps);
                remote.description.workspaces.insert(
                    "FRG".into(),
                    WorkspaceDeclaration {
                        kind: WorkspaceKind::Registry,
                        sections: Vec::new(),
                    },
                );
                catalog.remotes.lock().unwrap().push(remotes[0].clone());
            }
            let caps = catalog.capabilities("FRG").unwrap();
            assert!(caps.can_view_citizens && caps.can_view_education);
            assert!(!caps.can_register_institutions && !caps.can_propose_legislation);
            assert!(catalog.capabilities("NJD").is_none());
            assert_eq!(catalog.workspace_ids("FRG"), vec!["first", "second"]);
            let membership = crate::chain_runtime::ActiveMembership {
                owner: crate::chain_runtime::EntityPallet::Public,
                institution_code: *b"FRG\0", cid_number: "fixture".into(), short_name: "测试注册局".into(),
                person_cid: crate::testing::person_cid(), role_code: "REGISTRAR".into(),
                role_name: "登记员".into(), town_code: vec![],
            };
            assert!(membership.permits_module(&catalog, Some("first")));
            assert!(membership.permits_module(&catalog, Some("second")));
            assert!(!membership.permits_module(&catalog, Some("judicial")));
            assert!(catalog.workspace_ids("NJD").is_empty());
            let workspace = crate::workspace::build_institution_workspace(
                &catalog,
                "FRG",
                Some("测试机构"),
                caps,
                vec!["first".into(), "instance_feature".into()],
            );
            assert_eq!(
                workspace.workspace_modules,
                vec!["first", "instance_feature", "second"]
            );
            assert_eq!(workspace.workspace_kind, WorkspaceKind::Registry);
            catalog.stop_all().unwrap();
        }
    };
}
