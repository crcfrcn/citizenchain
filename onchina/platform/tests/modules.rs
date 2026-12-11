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
        fn subordinate_registry_can_browse_federal_institution() {
            let federal = capabilities_for("FRG");
            let city = capabilities_for("CREG");

            // CREG 保留正常机构浏览；具体写权仍由对应业务和岗位授权核验。 / CREG reserves normal institutional browsing; the specific writing right is still authorized and verified by the corresponding business and position.
            assert!(city.view_federal_registry);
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
            if std::env::var_os("ONCHINA_HTTPS_CHILD_TEST").is_none() {
                return;
            }
            let _ = rustls::crypto::ring::default_provider().install_default();
            let directory = PathBuf::from(std::env::var_os("ONCHINA_TEST_TLS_DIRECTORY").unwrap());
            let id = std::env::var("ONCHINA_TEST_MODULE_ID").unwrap();
            let health_id = id.clone();
            let workspace_id = id.clone();
            let route = format!("/api/{id}/module-test/{{id}}");
            let version = std::env::var("ONCHINA_TEST_VERSION").unwrap();
            let health_version = version.clone();
            let slow = std::env::var("ONCHINA_TEST_SLOW_WORKSPACE").unwrap() == "1";
            let app = axum::Router::new()
                    .route("/api/health", axum::routing::get(move || {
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
                    .route("/internal/workspace", axum::routing::get(move || {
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
            let parent = crate::parent_shutdown();
            tokio::spawn(async move {
                crate::shutdown_signal(parent).await;
                close.graceful_shutdown(Some(Duration::from_millis(100)));
            });
            // 明确TCP地址类型，避免axum-server同时支持Unix地址时无法推断。 / Clarify the TCP address type to avoid inference when axum-server supports Unix address at the same time.
            axum_server::bind_rustls(
                std::env::var("ONCHINA_TEST_BIND")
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
                .resolve("onchina.crcfrcn.com", fixture.address)
                .timeout(Duration::from_secs(2))
                .build()
                .unwrap();
            assert!(untrusted
                .get(format!(
                    "https://onchina.crcfrcn.com:{}/api/health",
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
                    "https://wrong.invalid:{}/api/health",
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
                group: "admin".into(),
                path: "/api/example/{id}".into(),
                methods: vec!["GET".into()],
                body_limit: 2 * 1024 * 1024,
            };
            assert!(route_keys(&[route.clone()]).is_ok());
            assert!(route_keys(&[route.clone(), route]).is_err());
        }
        #[test]
        fn implicit_head_and_parameter_names_cannot_bypass_conflicts() {
            let get = RouteDescription {
                group: "admin".into(),
                path: "/api/example/{id}".into(),
                methods: vec!["GET".into()],
                body_limit: 1,
            };
            let head = RouteDescription {
                methods: vec!["HEAD".into()],
                path: "/api/example/{cid_number}".into(),
                ..get.clone()
            };
            assert!(route_keys(&[get.clone(), head]).is_err());
            let invalid = RouteDescription {
                path: "/api/example/{*all}".into(),
                ..get.clone()
            };
            assert!(route_keys(&[invalid]).is_err());
            let too_large = RouteDescription {
                body_limit: crate::documents::MAX_REQUEST_BYTES + 1,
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
        fn identifiers_reject_paths() {
            for id in ["registry", "legislation", "private", "judicial"] {
                assert!(valid_id(id));
            }
            for id in ["", "../registry", "/tmp/module", "Registry", "a-b"] {
                assert!(!valid_id(id));
            }
        }

        #[cfg(unix)]
        fn write_module_fixture(package: &Path, version: &str, script: &str, stylesheet: &str) {
            use std::os::unix::fs::PermissionsExt;

            std::fs::create_dir_all(package.join("frontend")).unwrap();
            let mut description = test_support::fixture_description();
            description.version = version.into();
            description.capabilities.clear();
            description.workspaces.clear();
            let executable = package.join("onchina-fixture");
            std::fs::write(
                &executable,
                format!(
                    "#!/bin/sh\ncat <<'ONCHINA_TEST'\n{}\nONCHINA_TEST\n",
                    serde_json::to_string(&description).unwrap()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
            let header = format!(
                "/*onchina:{}*/\n",
                serde_json::json!({"id":"fixture","version":version,"interface_version":model::MODULE_INTERFACE_VERSION})
            );
            for (name, content) in [("module.js", script), ("module.css", stylesheet)] {
                std::fs::write(package.join("frontend").join(name), format!("{header}{content}")).unwrap();
            }
        }

        /// 首次随包初始化必须完整校验并原子提交；已有活动目录不能被新版本覆盖。 / The first package initialization must be fully checked and submitted atomically; the existing active directory cannot be overwritten by the new version.
        #[cfg(unix)]
        #[test]
        fn bundled_modules_initialize_once_and_failed_copy_leaves_no_active_root() {
            let root = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("onchina-bundle-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&root).unwrap();
            let bundle = root.join("bundle");
            let package = bundle.join("fixture");
            write_module_fixture(&package, "1.0.0", "", "");
            let active = root.join("active");
            initialize_modules(&active, Some(&bundle)).unwrap();
            assert!(active.join("fixture/onchina-fixture").is_file());
            std::fs::write(
                active.join("fixture/frontend/module.js"),
                "independent update",
            )
            .unwrap();
            initialize_modules(&active, Some(&bundle)).unwrap();
            assert_eq!(
                std::fs::read_to_string(active.join("fixture/frontend/module.js")).unwrap(),
                "independent update"
            );
            // 来源校验失败必须清理本次临时根，不能发布可装载的半包。 / If the source verification fails, the temporary root must be cleaned up, and the loadable half package cannot be released.
            std::fs::remove_file(package.join("frontend/module.css")).unwrap();
            let failed = root.join("failed");
            assert!(initialize_modules(&failed, Some(&bundle)).is_err());
            assert!(!failed.exists());
            assert!(!root.join(".failed-initializing").exists());
            assert!(!std::fs::read_dir(&root).unwrap().any(|e| e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".onchina-modules-")));
            assert!(initialize_modules(Path::new("relative"), Some(&bundle)).is_err());
            std::os::unix::fs::symlink(&bundle, root.join("linked")).unwrap();
            assert!(initialize_modules(&root.join("other"), Some(&root.join("linked"))).is_err());
            assert!(initialize_modules(&root.join("linked/nested"), Some(&bundle)).is_err());
            assert!(!bundle.join("nested").exists());
            std::fs::remove_dir_all(root).unwrap();
        }

        #[cfg(unix)]
        #[test]
        fn module_selection_prefers_the_bundle_on_ties_and_hashes_the_served_files() {
            let root = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("onchina-bundle-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&root).unwrap();
            let active = root.join("active");
            let bundle = root.join("bundle");
            let installed = active.join("fixture");
            let packaged = bundle.join("fixture");
            write_module_fixture(&installed, "1.0.0", "// installed", "/* installed */");
            write_module_fixture(&packaged, "1.0.0", "// bundled", "/* installed */");
            let old = ModuleCatalog::prepare_one(&installed).unwrap();
            let read_selected = || {
                module_sources(&active, Some(&bundle)).unwrap()
                    .remove(std::ffi::OsStr::new("fixture")).unwrap().prepare().unwrap()
            };
            let selected = read_selected();
            assert_eq!(selected.executable, packaged.join("onchina-fixture"));
            assert_eq!(selected.frontend.directory, packaged.join("frontend"));
            let asset = |module: &PreparedModule| {
                module_asset(&module.description, &module.frontend.script_hash, &module.frontend.stylesheet_hash)
            };
            let old_assets = asset(&old);
            let bundle_assets = asset(&selected);
            assert_eq!(bundle_assets.version, "1.0.0");
            assert_ne!(old_assets.script, bundle_assets.script);
            assert_eq!(old_assets.stylesheet, bundle_assets.stylesheet);
            let content = std::fs::read(selected.frontend.directory.join("module.js")).unwrap();
            assert_eq!(bundle_assets.script, format!("/modules/fixture/module.js?v={}", hex::encode(Sha256::digest(content))));

            write_module_fixture(&packaged, "1.0.0", "// bundled", "/* bundled */");
            let updated = asset(&read_selected());
            assert_eq!(updated.script, bundle_assets.script);
            assert_ne!(updated.stylesheet, bundle_assets.stylesheet);

            write_module_fixture(&installed, "1.10.0", "// newer install", "");
            write_module_fixture(&packaged, "1.9.0", "// older bundle", "");
            assert_eq!(read_selected().frontend.directory, installed.join("frontend"));

            write_module_fixture(&packaged, "2.0.0", "// newer bundle", "");
            assert_eq!(read_selected().frontend.directory, packaged.join("frontend"));

            // A broken candidate must not hide a complete independent module.
            std::fs::remove_file(packaged.join("frontend/module.css")).unwrap();
            assert_eq!(read_selected().frontend.directory, installed.join("frontend"));
            std::fs::remove_dir_all(root).unwrap();
        }

        #[test]
        #[ignore = "isolated child for national default-path verification"]
        fn national_defaults_child() {
            let expected = private::country_dir(&private::data_root().unwrap(),primitives::core_const::CHAIN_ID).unwrap();
            assert_eq!(module_directory().unwrap(),expected.join("modules"));
            assert_eq!(crate::tls::tls_dir().unwrap(),expected.join("onchina-tls"));
            assert_eq!(crate::database_embedded::pg_data_dir().unwrap(),expected.join("pgdata"));
            std::env::set_var("ONCHINA_MODULE_DIR",expected.join("custom-modules"));
            std::env::set_var("ONCHINA_TLS_DIR",expected.join("custom-tls"));
            std::env::set_var("ONCHINA_PG_DATA_DIR",expected.join("custom-pg"));
            assert_eq!(module_directory().unwrap(),expected.join("custom-modules"));
            assert_eq!(crate::tls::tls_dir().unwrap(),expected.join("custom-tls"));
            assert_eq!(crate::database_embedded::pg_data_dir().unwrap(),expected.join("custom-pg"));
        }

        #[test]
        fn standalone_defaults_and_explicit_overrides_are_national_in_both_profiles() {
            let root = std::env::current_dir().unwrap().join("target/national-default-path-test");
            std::fs::create_dir_all(&root).unwrap();
            let root = root.canonicalize().unwrap();
            for profile in ["production","development"] {
                assert!(std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["national_defaults_child","--ignored"])
                    .env("HOME",&root).env("APPDATA",&root).env("XDG_DATA_HOME",&root)
                    .env("CITIZENCHAIN_DATA_PROFILE",profile)
                    .env_remove("ONCHINA_MODULE_DIR").env_remove("ONCHINA_TLS_DIR").env_remove("ONCHINA_PG_DATA_DIR")
                    .status().unwrap().success());
            }
            assert!(!root.join("gmb").exists());
            assert!(!root.join("gmb.dev").exists());
            std::fs::remove_dir_all(root).unwrap();
        }

        #[test]
        fn installed_module_root_never_follows_another_country_junction() {
            let root=std::env::current_dir().unwrap().join("target").join(format!("module-leaf-link-{}",std::process::id()));
            let other=root.join("other-modules");std::fs::create_dir_all(&other).unwrap();
            std::fs::write(other.join("marker"),b"foreign module fixture").unwrap();
            let alias=root.join("national-modules");
            #[cfg(unix)] std::os::unix::fs::symlink(&other,&alias).unwrap();
            #[cfg(windows)] assert!(std::process::Command::new("cmd").args(["/C","mklink","/J"]).arg(&alias).arg(&other).status().unwrap().success());
            assert!(initialize_modules(&alias,None).is_err());
            assert_eq!(std::fs::read(other.join("marker")).unwrap(),b"foreign module fixture");
            std::fs::remove_dir_all(root).unwrap();
        }
    };
}
