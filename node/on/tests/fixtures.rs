macro_rules! database_fixtures {
    (isolated) => {
        // 隔离数据库辅助，仅供显式测试模式。 / Isolated database assistance, only for explicit test mode.
        /// 只供显式启用的集成回归：独立 schema 和连接池，不接受生产库名或远端地址。 / Integrated regression testing that is only explicitly enabled: independent schema and connection pool, production library name or remote address are not accepted.
        pub struct IsolatedTestDb {
            pub db: Db,
            config: postgres::Config,
            schema: String,
        }

        // PostgreSQL优先使用hostaddr连接，必须同时检查主机声明和实际地址，且不能省略目标。 / PostgreSQL gives priority to using hostaddr connection. The host declaration and the actual address must be checked at the same time, and the target cannot be omitted.
        fn validate_test_database(config: &postgres::Config) -> Result<(), &'static str> {
            if !config
                .get_dbname()
                .is_some_and(|name| name.starts_with("onpsql_test"))
            {
                return Err("仅允许 onpsql_test 前缀数据库");
            }
            if (config.get_hosts().is_empty() && config.get_hostaddrs().is_empty())
                || !config.get_hosts().iter().all(|host| match host {
                    postgres::config::Host::Tcp(host) => {
                        matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1")
                    }
                    #[cfg(unix)]
                    postgres::config::Host::Unix(_) => true,
                })
                || !config
                    .get_hostaddrs()
                    .iter()
                    .all(|address| address.is_loopback())
            {
                return Err("测试数据库必须显式指向本机");
            }
            Ok(())
        }

        #[allow(clippy::expect_used, clippy::unwrap_used)]
        impl IsolatedTestDb {
            pub fn new() -> Self {
                // 同步 postgres 自建 Tokio runtime，隔离初始化不得嵌套调用者的异步 runtime。 / Synchronize postgres self-built Tokio runtime, isolate the initialization and do not nest the asynchronous runtime of the caller.
                std::thread::spawn(Self::create)
                    .join()
                    .expect("隔离数据库初始化线程失败")
            }

            fn create() -> Self {
                let url =
                    std::env::var("ONPSQL_TEST_DATABASE_URL").expect("控制台必须显式提供隔离测试数据库");
                let config: postgres::Config = url.parse().expect("测试数据库配置无效");
                validate_test_database(&config).expect("隔离测试数据库目标无效");
                let schema = format!("onpsql_{}", uuid::Uuid::new_v4().as_simple());
                let mut admin = config
                    .connect(postgres::NoTls)
                    .expect("无法连接隔离测试数据库");
                admin
                    .batch_execute(&format!("CREATE SCHEMA {schema}"))
                    .expect("无法创建测试 schema");
                let mut scoped = config.clone();
                scoped.options(&format!("-c search_path={schema}"));
                Self {
                    db: Db::from_pool(onpsql::Store::isolated(scoped).expect("隔离测试 schema 初始化失败")).unwrap(),
                    config,
                    schema,
                }
            }
        }

        impl Drop for IsolatedTestDb {
            fn drop(&mut self) {
                let config = self.config.clone();
                let schema = self.schema.clone();
                let db = std::mem::replace(&mut self.db, Db::empty_for_route_test());
                // 清理同样放在独立线程，仅删除本测试拥有的 UUID schema。 / Clean up is also placed in an independent thread, and only the UUID schema owned by this test is deleted.
                let result = std::thread::spawn(move || {
                    // postgres::Client 析构也会 block_on，所有本测试连接必须在线程内关闭。 / postgres::Client deconstruction will also block_on, and all test connections must be closed in the thread.
                    drop(db);
                    let mut connection = config.connect(postgres::NoTls).expect("测试清理连接失败");
                    connection
                        .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
                        .expect("测试 schema 清理失败");
                })
                .join();
                assert!(result.is_ok(), "隔离数据库清理线程失败");
            }
        }

        // 空路由状态工厂正文也只归测试目录。 / The empty routing state factory body is also only in the test directory.
        impl Db {
            /// 路由单测不创建数据库；任何误入持久化的请求都会明确失败。 / The routing single test does not create a database; any persistent request that is mistakenly entered will clearly fail.
            pub fn empty_for_route_test() -> Self {
                Self::from_pool(onpsql::Store::empty()).expect("空路由夹具")
            }
        }

        #[cfg(test)]
        mod database_target_tests {
            use super::validate_test_database;

            // 只解析合成配置，不连接网络或数据库。 / Only parse the synthetic configuration, do not connect to the network or database.
            #[test]
            fn accepts_explicit_loopback_targets() {
                for target in [
                    "host=localhost",
                    "host=127.0.0.1",
                    "host=::1",
                    "host=localhost hostaddr=127.0.0.1",
                    "hostaddr=::1",
                    "hostaddr=127.0.0.1,::1",
                ] {
                    let config = format!("{target} dbname=onpsql_test_config")
                        .parse()
                        .expect("合成配置有效");
                    assert_eq!(validate_test_database(&config), Ok(()), "{target}");
                }
            }

            #[cfg(unix)]
            #[test]
            fn accepts_explicit_unix_socket() {
                let config = "host=/tmp/onpsql_test_socket dbname=onpsql_test_config"
                    .parse()
                    .expect("合成配置有效");
                assert_eq!(validate_test_database(&config), Ok(()));
            }

            #[test]
            fn rejects_remote_or_missing_targets() {
                for target in [
                    "",
                    "host=database.invalid",
                    "hostaddr=203.0.113.10",
                    "host=localhost hostaddr=203.0.113.10",
                    "host=127.0.0.1,203.0.113.10",
                    "hostaddr=127.0.0.1,203.0.113.10",
                ] {
                    let config = format!("{target} dbname=onpsql_test_config")
                        .parse()
                        .expect("合成配置有效");
                    assert!(validate_test_database(&config).is_err(), "{target}");
                }
            }

            #[test]
            fn rejects_production_or_missing_database() {
                for target in ["host=localhost", "host=localhost dbname=postgres"] {
                    let config = target.parse().expect("合成配置有效");
                    assert!(validate_test_database(&config).is_err(), "{target}");
                }
            }
        }
    };
}

macro_rules! module_fixtures {
    (shared) => {
        // 提供业务模块声明及真实HTTPS服务的公共测试夹具。 / Provide public test fixtures for business module declarations and real HTTPS services.

        /// 每个业务金标只有其所属tests中的一份，公共测试按需组合。 / Each business golden fixture has only one of its tests, and the public test is combined on demand.

        pub fn fixture_cases() -> Vec<serde_json::Value> {
            let mut values = serde_json::from_str::<Vec<serde_json::Value>>(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/capabilities.json")))
                .unwrap();
            for text in [
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../onstate/registry/tests/capabilities.json")),
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../onstate/legislation/tests/capabilities.json")),
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../onstate/judicial/tests/capabilities.json")),
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../onstate/citizenpay/tests/capabilities.json")),
            ] {
                values.extend(serde_json::from_str::<Vec<serde_json::Value>>(text).unwrap());
            }
            values
        }
        use super::*;
        pub fn fixture_description() -> ModuleDescription {
            let fixture: serde_json::Value = serde_json::json!({"capabilityCases": fixture_cases()});
            let mut capabilities = BTreeMap::new();
            let mut workspaces = BTreeMap::new();
            for case in fixture["capabilityCases"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|case| case["owner"].is_string())
            {
                let mut value = serde_json::to_value(capability::EMPTY).unwrap();
                for flag in case["flags"].as_array().unwrap() {
                    value[flag.as_str().unwrap()] = serde_json::Value::Bool(true);
                }
                let code = case["code"].as_str().unwrap().to_string();
                capabilities.insert(code.clone(), serde_json::from_value(value).unwrap());
                if !case["kind"].is_null() {
                    workspaces.insert(
                        code,
                        WorkspaceDeclaration {
                            kind: serde_json::from_value(case["kind"].clone()).unwrap(),
                            sections: serde_json::from_value(case["sections"].clone()).unwrap(),
                        },
                    );
                }
            }
            ModuleDescription {
                id: "fixture".into(),
                version: "1.0.0".into(),
                interface_version: model::MODULE_INTERFACE_VERSION,
                frontend_source: "frontend/Fixture.tsx".into(),
                frontend_exports: vec!["Fixture".into()],
                frontend_workspace: None,
                instance_workspace: false,
                routes: Vec::new(),
                purposes: Vec::new(),
                signing: None,
                actions: Vec::new(),
                capabilities,
                workspaces,
            }
        }
        struct FixtureModule;
        #[async_trait::async_trait]
        impl ModuleBusiness for FixtureModule {
            fn describe(&self) -> ModuleDescription {
                fixture_description()
            }
            fn routes(&self) -> Vec<ModuleRoute> {
                Vec::new()
            }
        }
        pub fn fixture_catalog() -> ModuleCatalog {
            ModuleCatalog::new(Some(Arc::new(FixtureModule)))
        }

        pub fn reserve_signing_description(id: &str, code: &str) -> ModuleDescription {
            let mut module = fixture_description();
            module.id = id.into();
            module.capabilities.retain(|key, _| key == code);
            module.workspaces.retain(|key, _| key == code);
            module.purposes = vec![crate::governance::purpose(id).into()];
            // 旧版模块描述快照独立于当前工作台路由装配。
            module.routes = [
                ("GET", "proposals"), ("GET", "options"), ("POST", "prepare"),
                ("POST", "recover"), ("POST", "grandpa"), ("GET", "receipt"),
            ].into_iter().map(|(method, endpoint)| RouteDescription {
                group: "institution".into(),
                path: format!("/api/onstate/{id}/governance/{endpoint}"),
                methods: vec![method.into()],
                body_limit: if endpoint == "prepare" { crate::MAX_REQUEST_BYTES } else { 2 * 1024 * 1024 },
            }).collect();
            module
        }

        pub fn signing_catalog(description: ModuleDescription) -> ModuleCatalog {
            let mut catalog = ModuleCatalog::new(None);
            catalog.local_description = Some(description);
            catalog
        }

        // 真实HTTPS/父管道测试夹具：临时证书和输入只归本用例，不连接数据库或链。 / Real HTTPS/parent pipeline test fixtures: Temporary certificates and inputs only belong to this use case and do not connect to the database or chain.
        pub struct HttpsFixture {
            pub catalog: Arc<ModuleCatalog>,
            pub address: std::net::SocketAddr,
            pub ca: String,
            directory: PathBuf,
            pub id: String,
        }
        impl HttpsFixture {
            pub async fn restart(&mut self, version: &str, slow: bool) {
                self.catalog.stop_all().unwrap();
                // 直接复用当前测试程序；每次子进程仍有独立输入、父管道和退出回收。 / Directly reuse the current test program; each sub-process still has independent input, parent pipeline and exit recovery.
                // 标准stderr直接交给测试日志，不隐藏子进程的启动诊断。 / The standard stderr is directly delivered to the test log and does not hide the startup diagnosis of the sub-process.
                let mut child = ModuleProcess(
                    Command::new(std::env::current_exe().unwrap())
                        .args(["--ignored", "--exact", "modules::tests::https_child"])
                        .env("ONSTATE_HTTPS_CHILD_TEST", "1")
                        .env("ONSTATE_PARENT_PIPE", "1")
                        .env("ONSTATE_TEST_MODULE_ID", &self.id)
                        .env("ONSTATE_TEST_BIND", self.address.to_string())
                        .env("ONSTATE_TEST_VERSION", version)
                        .env("ONSTATE_TEST_TLS_DIRECTORY", &self.directory)
                        .env("ONSTATE_TEST_SLOW_WORKSPACE", if slow { "1" } else { "0" })
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::inherit())
                        .spawn()
                        .unwrap(),
                );
                let client = reqwest::Client::builder()
                    .no_proxy()
                    .https_only(true)
                    .redirect(reqwest::redirect::Policy::none())
                    .add_root_certificate(reqwest::Certificate::from_pem(self.ca.as_bytes()).unwrap())
                    .resolve("onstate.crcfrcn.com", self.address)
                    .connect_timeout(Duration::from_secs(1))
                    .build()
                    .unwrap();
                let endpoint = format!("https://onstate.crcfrcn.com:{}", self.address.port());
                let start = Instant::now();
                loop {
                    assert!(
                        child.try_wait().unwrap().is_none(),
                        "HTTPS test child exited"
                    );
                    // 只报告本夹具健康请求的失败；原重试、超时、证书与主机名校验不变。 / Only report the failure of this fixtures health request; the original retry, timeout, certificate and host name verification remain unchanged.
                    if let Ok(response) = client
                        .get(format!("{endpoint}/api/node/modules/health"))
                        .timeout(Duration::from_millis(250))
                        .send()
                        .await
                        .inspect_err(|error| eprintln!("HTTPS test health request failed: {error:?}"))
                    {
                        let status = response.status();
                        if let Ok(value) = response
                            .json::<serde_json::Value>()
                            .await
                            .inspect_err(|error| {
                                eprintln!("HTTPS test health JSON failed ({status}): {error:?}")
                            })
                        {
                            if value
                                .pointer("/data/module_version")
                                .and_then(|v| v.as_str())
                                == Some(version)
                            {
                                break;
                            }
                            eprintln!("HTTPS test health version mismatch ({status}): expected {version}, received {:?}", value.pointer("/data/module_version").and_then(|v| v.as_str()));
                        }
                    }
                    assert!(
                        start.elapsed() < Duration::from_secs(10),
                        "HTTPS test child readiness"
                    );
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                let route = RouteDescription {
                    group: "public".into(),
                    path: format!("/api/onstate/{}/module-test/{{id}}", self.id),
                    methods: vec!["POST".into()],
                    body_limit: 1024,
                };
                let description = ModuleDescription {
                    id: self.id.clone(),
                    version: version.into(),
                    interface_version: model::MODULE_INTERFACE_VERSION,
                    frontend_source: "frontend/Workspace.tsx".into(),
                    frontend_exports: vec!["Workspace".into()],
                    frontend_workspace: None,
                    instance_workspace: true,
                    routes: vec![route],
                    purposes: Vec::new(),
                    signing: None,
                    actions: Vec::new(),
                    capabilities: BTreeMap::new(),
                    workspaces: BTreeMap::new(),
                };
                validate_description(&description).unwrap();
                let frontend = self.directory.join("frontend");
                std::fs::create_dir_all(&frontend).unwrap();
                let marker = format!(
                    "/*onstate:{}*/\n",
                    serde_json::json!({"id":&self.id,"version":version,"interface_version":model::MODULE_INTERFACE_VERSION})
                );
                for name in ["module.js", "module.css"] {
                    std::fs::write(frontend.join(name), &marker).unwrap();
                }
                let asset_hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(marker.as_bytes()));
                let frontend = Frontend {
                    directory: frontend,
                    script_hash: asset_hash.clone(),
                    stylesheet_hash: asset_hash,
                };
                self.catalog = Arc::new(ModuleCatalog::new(None));
                self.catalog.install_descriptions(BTreeMap::from([(self.id.clone(), description.clone())])).unwrap();
                self.catalog
                    .remotes
                    .lock()
                    .unwrap()
                    .push(Arc::new(RemoteModule {
                        description,
                        client,
                        endpoint,
                        frontend,
                        child: Mutex::new(child),
                    }));
            }
        }
        impl HttpsFixture {
            pub fn defer_activation(&self) -> impl FnOnce() + use<> {
                let catalog = self.catalog.clone();
                let remotes = std::mem::take(&mut *catalog.remotes.lock().unwrap());
                move || *catalog.remotes.lock().unwrap() = remotes
            }
        }
        impl Drop for HttpsFixture {
            fn drop(&mut self) {
                let result = self.catalog.stop_all().and_then(|_| {
                    std::fs::remove_dir_all(&self.directory).map_err(|error| error.to_string())
                });
                if !std::thread::panicking() {
                    result.expect("test process and temporary directory cleanup");
                }
            }
        }
        pub async fn https_fixture(id: &str) -> HttpsFixture {
            assert!(valid_id(id));
            let _ = rustls::crypto::ring::default_provider().install_default();
            let directory =
                std::env::temp_dir().canonicalize().unwrap().join(format!("onstate-module-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&directory).unwrap();
            // 目录一创建就交给守卫，证书生成或启动失败同样清理自己的现场。 / As soon as the directory is created, it will be handed over to the guard. If the certificate is generated or startup fails, it will also clean up your own workspace.
            let mut fixture = HttpsFixture {
                catalog: Arc::new(ModuleCatalog::new(None)),
                address: (Ipv4Addr::LOCALHOST, 0).into(),
                ca: String::new(),
                directory,
                id: id.into(),
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&fixture.directory, std::fs::Permissions::from_mode(0o700))
                    .unwrap();
            }
            let ca_key = rcgen::KeyPair::generate().unwrap();
            let mut ca_params = rcgen::CertificateParams::default();
            // 沿用rcgen官方CA签发示例，名称与密钥标识明确区分颁发者和服务器。 / Using the rcgen official CA issuance example, the name and key identification clearly distinguish between the issuer and the server.
            ca_params
                .distinguished_name
                .push(rcgen::DnType::CommonName, "OnState test CA");
            ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
            ca_params.key_usages = vec![
                rcgen::KeyUsagePurpose::DigitalSignature,
                rcgen::KeyUsagePurpose::KeyCertSign,
                rcgen::KeyUsagePurpose::CrlSign,
            ];
            let ca = ca_params.self_signed(&ca_key).unwrap();
            let key = rcgen::KeyPair::generate().unwrap();
            let mut params = rcgen::CertificateParams::new(vec!["onstate.crcfrcn.com".into()]).unwrap();
            params
                .distinguished_name
                .push(rcgen::DnType::CommonName, "onstate.crcfrcn.com");
            params.use_authority_key_identifier_extension = true;
            params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
            params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
            let certificate = params.signed_by(&key, &ca, &ca_key).unwrap();
            std::fs::write(fixture.directory.join("server.crt"), certificate.pem()).unwrap();
            std::fs::write(fixture.directory.join("server.key"), key.serialize_pem()).unwrap();
            let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            fixture.address = socket.local_addr().unwrap();
            drop(socket);
            fixture.ca = ca.pem();
            fixture.restart("1.0.0", false).await;
            fixture
        }

        pub fn assert_actual_module(module: &dyn ModuleBusiness) {
            let description = module.describe();
            validate_description(&description).unwrap();
            assert_eq!(
                description.routes,
                module
                    .routes()
                    .into_iter()
                    .map(|route| route.description)
                    .collect::<Vec<_>>()
            );
            let fixture: serde_json::Value = serde_json::json!({"capabilityCases": fixture_cases()});
            let expected = fixture_description();
            for case in fixture["capabilityCases"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|case| case["owner"].as_str() == Some(description.id.as_str()))
            {
                let code = case["code"].as_str().unwrap();
                assert_eq!(
                    serde_json::to_value(description.capabilities.get(code).unwrap()).unwrap(),
                    serde_json::to_value(expected.capabilities[code]).unwrap(),
                    "{code}"
                );
                let workspace = description.workspaces.get(code).unwrap();
                assert_eq!(serde_json::to_value(workspace.kind).unwrap(), case["kind"]);
                assert_eq!(
                    serde_json::to_value(&workspace.sections).unwrap(),
                    case["sections"],
                    "{code} sections"
                );
            }
        }
    };
}

pub mod testing {
    //! 公共真实Router测试构造，调用原生产分发器。 / Public real Router test structure, call the original production distributor.
    use super::*;
    #[cfg(test)]
    use axum::http::HeaderMap;
    pub fn router_for(module: Arc<dyn modules::model::ModuleBusiness>) -> Router {
        build_routes(state_for(Db::empty_for_route_test(), module))
    }

    pub fn host_state(db: Db) -> AppState {
        AppState {
            db,
            rate_limiter: Arc::new(LocalRateLimiter::new()),
            modules: Arc::new(modules::ModuleCatalog::new(None)),
        }
    }

    pub fn state_for(db: Db, module: Arc<dyn modules::model::ModuleBusiness>) -> AppState {
        AppState {
            db,
            rate_limiter: Arc::new(LocalRateLimiter::new()),
            modules: Arc::new(modules::ModuleCatalog::new(Some(module))),
        }
    }

    /// 真实隔离库内签发一份登录快照；不建本地管理员行，显式注入当前人员岗位权威快照；本地行不授予资格。 / A login snapshot is issued in the real quarantine library; do not build a local administrator line, and explicitly inject the authoritative snapshot of the current personnel position; the local bank does not grant qualifications.
    #[cfg(test)]
    pub(crate) fn session_fixture(
        db: &Db,
        setup_required: bool,
    ) -> (AppState, HeaderMap, authentication::login::AdminSession) {
        use authentication::login::{AdminSession, NodeInstitutionBinding};
        let now = chrono::Utc::now();
        let actor = format!("0x{}", "11".repeat(32));
        let institution = "ZS001-FRG07-249474503-2026";
        let binding = NodeInstitutionBinding {
            binding_id: "fixture-binding".into(),
            candidate_id: "fixture-candidate".into(),
            institution_code: "FRG".into(),
            institution_cid_number: institution.into(),
            bound_account_id: actor.clone(),
            bound_at: now,
            status: "ACTIVE".into(),
        };
        let session: AdminSession = serde_json::from_value(serde_json::json!({
            "walletEpoch":"1","personCid":person_cid(),"accountId":actor,"institutionCode":"FRG",
            "institutionCidNumber":institution,"adminLevel":"NATIONAL","familyName":"测","givenName":"试",
            "shortName":"联邦注册局",
            "capabilities":modules::capability::EMPTY,
            "workspace":{"workspace_kind":"registry","workspace_title":"fixture","workspace_sections":[],"workspace_modules":[]},
            "setupRequired":setup_required,"expiresAt":(now+chrono::Duration::hours(1)).timestamp_millis(),"lastActiveAt":now.timestamp_millis()
        })).unwrap();
        let session = AdminSession {
            token: "fixture-session".into(),
            ..session
        };
        db.with_client(|conn| {
            authentication::repo::upsert_active_node_binding_conn(conn, &binding)?;
            authentication::repo::insert_admin_session_conn(conn, &session)
        })
        .unwrap();
        *db.role_snapshot.lock().unwrap() = Some(session.context().with_roles(vec![crate::authentication::login::AdminRole {
            code: "REGISTRAR".into(), province: Some("贵州省".into()), city: None, town: None,
        }]));
        *db.role_permissions.lock().unwrap() = [
            (b"ins-reg".to_vec(), 0),
            (b"pub-mgmt".to_vec(), 3),
            (b"cit-id".to_vec(), 0),
        ]
        .into_iter()
        .map(
            |(module_tag, action_code)| entitybase::RoleBusinessPermission {
                role_subject: entitybase::RoleSubject {
                    cid_number: session.institution_cid_number.as_bytes().to_vec(),
                    role_code: b"REGISTRAR".to_vec(),
                },
                business_action_id: entitybase::BusinessActionId {
                    module_tag,
                    action_code,
                },
                operation: entitybase::RolePermissionOperation::Propose,
            },
        )
        .collect();

        let mut headers = HeaderMap::new();
        headers.insert("authorization", "Bearer fixture-session".parse().unwrap());
        (
            AppState {
                db: db.clone(),
                rate_limiter: Arc::new(LocalRateLimiter::new()),
                modules: Arc::new(modules::ModuleCatalog::new(None)),
            },
            headers,
            session,
        )
    }

    /// 平台自身回归选择公共宿主，不编入正式软件。 / The platform's own regression testing selects the public host and does not compile into the official software.
    #[cfg(test)]
    pub(super) fn local_module() -> Option<Arc<dyn modules::model::ModuleBusiness>> {
        None
    }

    /// 仅测试使用的规范人员CID；不写入或推导生产身份。 / Only test and use the standard personnel CID; do not write or deduce the production identity.
    #[cfg(test)]
    pub(crate) fn governance_receipt_actor() -> crate::authentication::login::AdminAuthContext {
        crate::authentication::login::AdminAuthContext {
            private_application: false, wallet_epoch: "1".into(), person_cid: person_cid(),
            roles: vec![], account_id: format!("0x{}", "11".repeat(32)),
            institution_cid_number: genesis::cid::country::country_cb::COUNTRY_CB[0].cid_number.into(),
            institution_code: "NRC".into(), admin_level: None, family_name: String::new(),
            given_name: String::new(), scope_province_name: None, scope_city_name: None,
            scope_town_name: None, short_name: None,
        }
    }

    pub fn person_cid() -> String {
        person_for("CTZN", "onstate-person-fixture")
    }
    pub fn person_for(kind: &str, tag: &str) -> String {
        genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: tag,
                p1: "1",
                province_code: "GD",
                province_name: "广东省",
                city_code: "001",
                city_name: "荔湾市",
                year: 2026,
                institution: kind,
            },
        )
        .expect("valid synthetic person CID")
    }
}
