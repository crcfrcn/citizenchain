// Moved auth regression tests, mounted beside their original implementation scopes.

macro_rules! auth_tests {
    (authentication_header_name) => {
        use super::select_header_name;

        #[test]
        fn header_prefers_finalized_candidate_name_and_uses_cid_record_for_voting_only() {
            let candidate = (" 链 ".to_string(), " 姓名 ".to_string());
            assert_eq!(select_header_name(candidate, || panic!("candidate should not read the local record"))
                .unwrap(), ("链".into(), "姓名".into()));
            let name = || Ok(Some((" 本地 ".to_string(), " 档案 ".to_string())));
            assert_eq!(select_header_name(Default::default(), name).unwrap(), ("本地".into(), "档案".into()));
        }

        #[test]
        fn header_requires_complete_names_and_preserves_lookup_failure() {
            assert_eq!(select_header_name(Default::default(), || Ok(None)).unwrap(), Default::default());
            let incomplete = ("有姓".into(), String::new());
            assert_eq!(select_header_name(incomplete, || panic!("incomplete candidate must not use the local record"))
                .unwrap(), Default::default());
            assert_eq!(select_header_name(Default::default(), || Ok(Some(("有姓".into(), " ".into()))))
                .unwrap(), Default::default());
            assert!(select_header_name(Default::default(), || Err("lookup unavailable".into())).is_err());
        }
    };

    (authentication_personal_login) => {
        use super::*;
        use axum::{body::{to_bytes, Body}, http::Request, Router};
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        use serde_json::{json, Value};
        use sp_core::{sr25519, Pair};
        use tower::ServiceExt;

        async fn personal_request(
            app: &Router,
            path: &str,
            input: Option<Value>,
            token: Option<&str>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder().uri(path).header("origin", crate::PERSONAL_APPLICATION_ORIGIN);
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            let request = match input {
                Some(payload) => request.method("POST").header("content-type", "application/json")
                    .body(Body::from(payload.to_string())),
                None => request.body(Body::empty()),
            }.unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let body = to_bytes(response.into_body(), 16_384).await.unwrap();
            (status, serde_json::from_slice(&body).unwrap())
        }

        #[tokio::test]
        #[ignore = "使用独立 onpsql_test PostgreSQL 验收真实扫码路由"]
        async fn three_wallets_use_their_own_qr_signatures_and_an_unbound_session_is_revoked() {
            verify_personal_login(crate::testing::person_cid(), None).await;
        }

        #[tokio::test]
        #[ignore = "使用独立 PostgreSQL 实例验收机构会话分库"]
        async fn citizenpay_recipient_keeps_verified_institution_scope_for_handler() {
            use crate::authentication::login::{AdminRole, AdminSession, NodeInstitutionBinding};
            use axum::{Extension, middleware, routing::get};
            let url = std::env::var("ONPSQL_TEST_ROUTED_DATABASE_URL").unwrap();
            let config = url.parse::<postgres::Config>().unwrap();
            assert_eq!(config.get_dbname(), Some("onpsql_test_recipient"));
            let store = onpsql::Store::open(&url).unwrap();
            let db = Db::from_pool(store.clone()).unwrap();
            let cid = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false),
            );
            let now = Utc::now();
            let session = AdminSession {
                wallet_epoch: "1".into(), person_cid: crate::testing::person_cid(),
                token: format!("{cid}.{}", uuid::Uuid::new_v4()), account_id: format!("0x{}", "11".repeat(32)),
                institution_code: "CREG".into(), institution_cid_number: cid.clone(),
                admin_level: Some("CITY".into()), family_name: String::new(), given_name: String::new(),
                short_name: None, capabilities: crate::modules::capability::EMPTY,
                workspace: crate::workspace::InstitutionWorkspace {
                    workspace_kind: crate::workspace::WorkspaceKind::Public,
                    workspace_title: "fixture".into(), workspace_sections: vec![], workspace_modules: vec![],
                },
                setup_required: false, historical_ballot: None, historical_vote_used: false, expires_at: now + chrono::Duration::minutes(5), last_active_at: now,
            };
            let binding = NodeInstitutionBinding {
                binding_id: "fixture-recipient-binding".into(), candidate_id: "fixture-recipient-candidate".into(),
                institution_code: session.institution_code.clone(), institution_cid_number: cid.clone(),
                bound_account_id: session.account_id.clone(), bound_at: now, status: "ACTIVE".into(),
            };
            let institution = store.subject(&cid, onpsql::institution::Application::Registry).unwrap();
            let database_name = |conn: &mut postgres::Client| {
                conn.query_one("SELECT current_database()", &[]).map(|row| row.get::<_, String>(0))
                    .map_err(|error| error.to_string())
            };
            assert_eq!(institution.with_client(database_name).unwrap(), format!("{cid}_registry"));
            let expected = format!("{cid}_citizenpay");
            institution.with_client(|conn| {
                crate::authentication::repo::upsert_active_node_binding_conn(conn, &binding)?;
                crate::authentication::repo::insert_admin_session_conn(conn, &session)
            }).unwrap();
            let context = session.context().with_roles(vec![AdminRole {
                code: "REGISTRAR".into(), province: None, city: None, town: None,
            }]);
            *db.role_snapshot.lock().unwrap() = Some(context);
            let state = AppState {
                db: db.clone(), rate_limiter: std::sync::Arc::new(crate::LocalRateLimiter::new()),
                modules: std::sync::Arc::new(crate::modules::ModuleCatalog::new(None)),
            };
            let handler = move |Extension(session): Extension<RecipientSession>| {
                let db = db.clone();
                let expected = expected.clone();
                let cid = cid.clone();
                async move {
                    assert!(matches!(session, RecipientSession::Institution(ctx) if ctx.institution_cid_number == cid));
                    assert_eq!(db.with_client(database_name).unwrap(), expected);
                    axum::Json(json!({"database":"institution"}))
                }
            };
            let app = Router::new().route("/api/onstate/citizenpay/context", get(handler))
                .route_layer(middleware::from_fn_with_state(state.clone(), require_recipient_session));
            let (status, body) = personal_request(&app, "/api/onstate/citizenpay/context", None, Some(&session.token)).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body["database"], "institution");
            state.db.role_snapshot.lock().unwrap().as_mut().unwrap().wallet_epoch = "changed".into();
            let (status, _) = personal_request(&app, "/api/onstate/citizenpay/context", None, Some(&session.token)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        }

        #[tokio::test]
        #[ignore = "由控制台交付候选 Wasm 执行记录、隔离 WSS 和 PostgreSQL"]
        async fn personal_login_replays_candidate_runtime_rebindings() {
            use codec::DecodeAll;
            let _ = tracing_subscriber::fmt().with_test_writer().try_init();
            let proof = std::path::PathBuf::from(std::env::var_os("ONSTATE_BINDING_PROOF").unwrap());
            let metadata = std::fs::read(proof.join("metadata.scale")).unwrap();
            let metadata = subxt::Metadata::decode_all(&mut metadata.as_slice()).unwrap();
            let identity = metadata.pallet_by_index(10).unwrap();
            assert!(identity.storage().unwrap().entry_by_name("BindingRevisionByCid").is_none());
            let chain: Value = serde_json::from_slice(&std::fs::read(proof.join("chain.json")).unwrap()).unwrap();
            let cid = chain["cid"].as_str().unwrap();
            for height in [2, 3] {
                let events = std::fs::read(proof.join(format!("block-{height}.events.scale"))).unwrap();
                assert!(chain_identity::personal_binding_events_changed(events.clone(), metadata.clone(), cid).unwrap());
                assert!(!chain_identity::personal_binding_events_changed(events.clone(), metadata.clone(), "another CID").unwrap());
                let mut trailing = events;
                trailing.push(0);
                assert!(chain_identity::personal_binding_events_changed(trailing, metadata.clone(), cid).is_err());
            }
            assert!(chain_identity::personal_binding_events_changed(vec![1], metadata, cid).is_err());
            verify_personal_login(cid.to_owned(), Some(&proof.join("head"))).await;
        }

        async fn verify_personal_login(cid: String, replay_head: Option<&std::path::Path>) {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let state = AppState {
                db: sandbox.db.clone(),
                rate_limiter: std::sync::Arc::new(crate::LocalRateLimiter::new()),
                modules: std::sync::Arc::new(crate::modules::ModuleCatalog::new(None)),
            };
            // 只验节点公开会话接口，不把个人应用的后端文件编译进公共库。
            let routes = Router::new()
                .route("/api/onapp/personal/auth/check", axum::routing::get(
                    |axum::extract::State(app): axum::extract::State<AppState>, headers: HeaderMap| async move {
                        session_details(&app, &headers).await.map(axum::Json)
                    }))
                .route("/api/onapp/personal/auth/logout", axum::routing::post(
                    |axum::extract::State(app): axum::extract::State<AppState>, headers: HeaderMap| async move {
                        logout(&app, &headers).map(|()| axum::Json(json!({})))
                    }))
                .merge(crate::onauth::qr_router());
            let app = crate::application_routes(routes, state, crate::ApplicationAudience::Personal);
            let wallets = [1, 2, 3, 4].map(|seed| sr25519::Pair::from_seed(&[seed; 32]));
            let accounts = wallets.each_ref().map(|wallet| wallet.public().0);
            let fixture = PersonalBindingFixture {
                cid: cid.clone(),
                genesis_hash: [0x45; 32],
                main: accounts[0],
                backups: [accounts[1], accounts[2]],
                height: 1,
                binding_events: Vec::new(),
                history_unavailable: false,
            };
            let scope_hash = format!("0x{}", hex::encode([0x45u8; 32]));
            let payment_account = |cid: &str| format!("0x{}", hex::encode(
                genesis::accounts::derive_personal_pay_account(cid.as_bytes(), genesis::core_const::CC58_FORMAT).unwrap()
            ));
            let recipient = payment_account(&cid);
            if replay_head.is_none() {
                sandbox.db.with_client(|conn| {
                    conn.execute(onpsql::db::sql::receipts::RECORD_BLOCK_INSERT,
                        &[&scope_hash, &cid, &"previous-payment", &recipient, &1i64, &"fixture-block",
                          &json!({"recipient":recipient,"amountFen":"1250"})])
                        .map_err(|error| error.to_string())?;
                    Ok(())
                }).unwrap();
            }
            let account = |index: usize| format!("0x{}", hex::encode(accounts[index]));
            let start = |index: usize, session: &str| {
                let code = json!({"p":"QR_V1","k":5,"b":{"n":account(index)}});
                json!({"identityQr":code.to_string(),"origin":crate::PERSONAL_APPLICATION_ORIGIN,
                    "sessionId":session})
            };
            let set_head = |height: u32, missing_history: bool| {
                if let Some(path) = replay_head {
                    std::fs::write(path, format!("{height} {}", u8::from(missing_history))).unwrap();
                } else {
                    PERSONAL_BINDING.with(|binding| {
                        let mut binding = binding.borrow_mut();
                        if binding.height != height {
                            binding.backups[0] = if height == 2 { accounts[3] } else { accounts[1] };
                            binding.height = height;
                            binding.binding_events.push(height);
                        }
                        binding.history_unavailable = missing_history;
                    });
                }
            };
            let scenario = async {
                set_head(1, false);
                const START: &str = "/api/node/auth/qr/sign-request";
                const COMPLETE: &str = "/api/node/auth/qr/complete";
                const CHECK: &str = "/api/onapp/personal/auth/check";
                assert_eq!(personal_request(&app, START, Some(start(3, "unbound-test")), None).await.0,
                    StatusCode::FORBIDDEN, "尚未绑定的钱包不能发起扫码");

                let old = Request::builder().uri(START).method("POST")
                    .header("origin", "https://onstate.crcfrcn.com")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({
                        "identityQr": json!({"p":"QR_V1","k":5,"b":{"n":account(0)}}).to_string(),
                        "origin": "https://onstate.crcfrcn.com", "sessionId": "former-personal-entry"
                    }).to_string())).unwrap();
                let old = app.clone().oneshot(old).await.unwrap();
                assert_eq!(old.status(), StatusCode::FORBIDDEN, "旧登录入口不能签发个人会话");

                let mut tokens = Vec::new();
                for index in 0..3 {
                    let session = format!("personal-login-{index}");
                    let (status, challenge) = personal_request(&app, START, Some(start(index, &session)), None).await;
                    assert_eq!(status, StatusCode::OK, "{challenge}");
                    assert_eq!(challenge["data"]["candidates"].as_array().unwrap().len(), 1);
                    assert_eq!(challenge["data"]["candidates"][0]["cid"], cid);
                    assert_eq!(challenge["data"]["candidates"][0]["kind"], "personal");
                    let challenge_id = challenge["data"]["challengeId"].as_str().unwrap();
                    let expires_at = challenge["data"]["expiresAt"].as_i64().unwrap();
                    let qr: Value = serde_json::from_str(challenge["data"]["loginQrPayload"].as_str().unwrap()).unwrap();
                    assert_eq!(URL_SAFE_NO_PAD.decode(qr["b"]["u"].as_str().unwrap()).unwrap(), accounts[index]);
                    assert_eq!(URL_SAFE_NO_PAD.decode(qr["b"]["d"].as_str().unwrap()).unwrap(), crate::PERSONAL_APPLICATION_ORIGIN.as_bytes());
                    let response = |declared, signer: usize, system| {
                        let expected = account(declared);
                        let message = crate::qr::build_signature_message(crate::qr::QrKind::SignResponse,
                            challenge_id, Some(system), Some(expires_at), &expected);
                        let signature = wallets[signer].sign(message.as_bytes());
                        json!({"challengeId":challenge_id,"sessionId":session,"candidateCid":cid,"accountId":expected,
                            "signature":format!("0x{}",hex::encode(signature.0))})
                    };
                    let other = (index + 1) % 3;
                    assert_eq!(personal_request(&app, COMPLETE, Some(response(other, other, crate::PERSONAL_APPLICATION_ORIGIN)), None).await.0,
                        StatusCode::FORBIDDEN);
                    assert_eq!(personal_request(&app, COMPLETE, Some(response(index, other, crate::PERSONAL_APPLICATION_ORIGIN)), None).await.0,
                        StatusCode::UNPROCESSABLE_ENTITY);

                    assert_eq!(personal_request(&app, COMPLETE, Some(response(index, index, "onstate")), None).await.0,
                        StatusCode::UNPROCESSABLE_ENTITY, "旧入口的签名原文不能用于个人应用");
                    let (status, logged_in) = personal_request(&app, COMPLETE, Some(response(index, index, crate::PERSONAL_APPLICATION_ORIGIN)), None).await;
                    assert_eq!(status, StatusCode::OK, "{logged_in}");
                    assert_eq!(logged_in["data"]["status"], "SUCCESS");
                    let profile = &logged_in["data"]["personal"];
                    assert_eq!(profile["cid"], cid);
                    assert_eq!(profile["wallet"], account(index));
                    assert_eq!(profile["mainWallet"], account(0));
                    assert!(profile.get("bindingRevision").is_none());
                    let token = logged_in["data"]["accessToken"].as_str().unwrap().to_owned();
                    let (status, check) = personal_request(&app, CHECK, None, Some(&token)).await;
                    assert_eq!(status, StatusCode::OK, "{check}");
                    let (checked_identity, family_name, given_name): (Value, String, String) =
                        serde_json::from_value(check).unwrap();
                    if replay_head.is_none() {
                        assert!(family_name.is_empty() && given_name.is_empty());
                    }
                    assert_eq!(checked_identity, *profile);
                    assert!(!tokens.contains(&token));
                    tokens.push(token);
                }

                assert_eq!(personal_request(&app, "/api/onapp/personal/auth/logout", Some(json!({})), Some(&tokens[2])).await.0,
                    StatusCode::OK, "退出必须撤销个人应用会话");
                assert_eq!(personal_request(&app, CHECK, None, Some(&tokens[2])).await.0,
                    StatusCode::UNAUTHORIZED, "退出后的令牌不能继续访问个人工作台");

                set_head(2, false);
                assert_eq!(personal_request(&app, CHECK, None, Some(&tokens[1])).await.0,
                    StatusCode::UNAUTHORIZED, "解绑钱包的原会话应立即失效");
                assert_eq!(personal_request(&app, START, Some(start(1, "removed-wallet")), None).await.0,
                    StatusCode::FORBIDDEN, "解绑钱包不能发起新的扫码");
                assert_eq!(personal_request(&app, START, Some(start(3, "replacement-wallet")), None).await.0,
                    StatusCode::OK);
                set_head(3, false);
                assert_eq!(personal_request(&app, CHECK, None, Some(&tokens[1])).await.0,
                    StatusCode::UNAUTHORIZED, "原令牌已删除，不能因钱包重新绑定而恢复");
                set_head(3, true);
                assert_eq!(personal_request(&app, CHECK, None, Some(&tokens[0])).await.0,
                    StatusCode::BAD_GATEWAY, "缺失历史必须拒绝请求");
                set_head(3, false);
                assert_eq!(personal_request(&app, CHECK, None, Some(&tokens[0])).await.0,
                    StatusCode::UNAUTHORIZED, "中间未访问的原会话也不能在名单恢复后复活");
                assert_eq!(payment_account(&cid), recipient);
                if replay_head.is_none() {
                    sandbox.db.with_client(|conn| {
                        let receipts = conn.query(onpsql::db::sql::receipts::LIST_SELECT,
                            &[&scope_hash, &cid, &3i64, &None::<i64>, &"", &Some(&recipient), &"", &10i64])
                            .map_err(|error| error.to_string())?;
                        assert_eq!(receipts.len(), 1);
                        assert_eq!(receipts[0].get::<_, String>("payment_id"), "previous-payment");
                        assert_eq!(receipts[0].get::<_, Value>("receipt_data")["recipient"], recipient);
                        Ok(())
                    }).unwrap();
                }
            };
            if replay_head.is_some() {
                scenario.await;
            } else {
                PERSONAL_BINDING.scope(std::cell::RefCell::new(fixture), scenario).await;
            }
        }
    };
    (authentication_action_sign) => {
        // 验证操作签名原文包含执行者CID且字段顺序固定。 / The original text of the verification operation signature contains the executor CID and the field order is fixed.

        use super::*;

        #[test]
        fn canonical_operation_payload_includes_actor_cid_number_in_fixed_order() {
            let text = signed_payload_text(OperationPayload {
                domain: "onstate_admin_governance",
                qr_proto: "QR_V1",
                action_id: "action-1",
                action_type: "INSTITUTION_CREATE_ACCOUNT",
                account_id: "0x1111111111111111111111111111111111111111111111111111111111111111",
                actor_cid_number: "LN001-FRG0G-000000001-2026",
                actor_province_name: "北京市",
                target: "target",
                request_hash: "0xaa",
                before_hash: "0xbb",
                after_hash: "0xcc",
                expires_at: 123,
            });
            assert_eq!(
                    text,
                    "{\"domain\":\"onstate_admin_governance\",\"qr_proto\":\"QR_V1\",\"action_id\":\"action-1\",\"action_type\":\"INSTITUTION_CREATE_ACCOUNT\",\"account_id\":\"0x1111111111111111111111111111111111111111111111111111111111111111\",\"actor_cid_number\":\"LN001-FRG0G-000000001-2026\",\"actor_province_name\":\"北京市\",\"target\":\"target\",\"request_hash\":\"0xaa\",\"before_hash\":\"0xbb\",\"after_hash\":\"0xcc\",\"expires_at\":123}"
                );
        }
    };

    (authentication_actions_action_tests) => {
        // 验证安全授权并发消费防重放及Passkey解绑事务原子性。 / Verify the atomicity of security authorization concurrent consumption anti-replay and Passkey unbinding transactions.

        use super::*;
        use crate::authentication::login::{AdminSession, NodeInstitutionBinding};

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn concurrent_security_grant_consumers_cannot_replay_one_grant() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let actor = format!("0x{}", "11".repeat(32));
            let now = Utc::now();
            let institution = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
            );
            let binding = NodeInstitutionBinding {
                binding_id: "binding-test".into(),
                candidate_id: "candidate-test".into(),
                institution_code: "CREG".into(),
                institution_cid_number: institution.clone(),
                bound_account_id: actor.clone(),
                bound_at: now,
                status: "ACTIVE".into(),
            };
            let ctx = AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: crate::testing::person_cid(),
                roles: vec![crate::authentication::login::AdminRole { code: "REGISTRAR".into(), province: Some("贵州省".into()), city: Some("绥阳市".into()), town: None }],
                account_id: actor.clone(),
                institution_cid_number: institution.clone(),
                institution_code: "CREG".into(),
                admin_level: Some("CITY".into()),
                family_name: "测".into(),
                given_name: "试".into(),
                scope_province_name: Some("贵州省".into()),
                scope_city_name: Some("绥阳市".into()),
                scope_town_name: None,
                short_name: None,
            };
            let payload = json!({"target":"subject-a"});
            let grant = AdminSecurityGrant {
                grant_id: "grant-test".into(),
                action_type: "INSTITUTION_CREATE_ACCOUNT".into(),
                actor_account_id: actor.clone(),
                person_cid: crate::testing::person_cid(),
                role_code: "REGISTRAR".into(),
                wallet_epoch: "1".into(),
                actor_institution_code: "CREG".into(),
                actor_cid_number: institution,
                actor_province_name: "贵州省".into(),
                actor_city_name: Some("绥阳市".into()),
                auth_type: AdminOperationAuth::PasskeyColdSign,
                target: "subject-a".into(),
                payload_hash: hash_json(&payload),
                issued_at: now,
                expires_at: now + Duration::minutes(2),
                consumed: false,
            };
            sandbox
                .db
                .with_client(|conn| {
                    repo::upsert_active_node_binding_conn(conn, &binding)?;
                    repo::insert_admin_session_conn(conn,&AdminSession {token:"grant-session".into(),expires_at:now+Duration::hours(1),last_active_at:now,wallet_epoch:ctx.wallet_epoch.clone(),person_cid:ctx.person_cid.clone(),setup_required:false,historical_ballot:None,historical_vote_used:false,account_id:ctx.account_id.clone(),institution_cid_number:ctx.institution_cid_number.clone(),institution_code:ctx.institution_code.clone(),admin_level:ctx.admin_level.clone(),capabilities:crate::modules::capability::EMPTY,workspace:crate::modules::model::InstitutionWorkspace{workspace_kind:crate::modules::model::WorkspaceKind::Registry,workspace_title:"fixture".into(),workspace_sections:vec![],workspace_modules:vec![]},family_name:ctx.family_name.clone(),given_name:ctx.given_name.clone(),short_name:ctx.short_name.clone()})?;
                    repo::insert_security_grant_conn(conn, &grant)?;
                    for token in ["assert-a", "assert-b"] {
                        conn.execute(
                            "INSERT INTO assertion(assertion_id,account_id,expires_at,person_cid,wallet_epoch,institution_cid) VALUES($1,$2,$3,$4,$5,$6)",
                            &[&token,&actor,&(now+Duration::minutes(2)),&ctx.person_cid,&ctx.wallet_epoch,&ctx.institution_cid_number],
                        )
                        .unwrap();
                    }
                    Ok(())
                })
                .unwrap();
            let state = AppState {
                db: sandbox.db.clone(),
                rate_limiter: std::sync::Arc::new(LocalRateLimiter::new()),
                modules: std::sync::Arc::new(crate::modules::ModuleCatalog::new(crate::local_module())),
            };
            let barrier = std::sync::Barrier::new(2);
            let successes = std::thread::scope(|scope| {
                let handles = ["assert-a", "assert-b"]
                    .into_iter()
                    .map(|token| {
                        let state = &state;
                        let ctx = &ctx;
                        let payload = &payload;
                        let barrier = &barrier;
                        scope.spawn(move || {
                            let mut headers = HeaderMap::new();
                            headers.insert("authorization", "Bearer grant-session".parse().unwrap());
                            headers.insert("x-passkey-assertion", token.parse().unwrap());
                            headers.insert(ADMIN_SECURITY_GRANT_HEADER, "grant-test".parse().unwrap());
                            barrier.wait();
                            consume_admin_security_grant(
                                state,
                                &headers,
                                ctx,
                                AdminActionType::InstitutionCreateAccount,
                                "subject-a",
                                Some(payload),
                            )
                            .is_ok()
                        })
                    })
                    .collect::<Vec<_>>();
                handles
                    .into_iter()
                    .map(|handle| handle.join().unwrap())
                    .filter(|success| *success)
                    .count()
            });
            assert_eq!(successes, 1);
        }

        #[tokio::test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        async fn unbind_requires_passkey_and_its_binding_sessions_and_challenge_are_atomic() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let actor = format!("0x{}", "11".repeat(32));
            let now = Utc::now();
            let institution = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
            );
            let binding = NodeInstitutionBinding {
                binding_id: "binding-test".into(),
                candidate_id: "candidate-test".into(),
                institution_code: "CREG".into(),
                institution_cid_number: institution.clone(),
                bound_account_id: actor.clone(),
                bound_at: now,
                status: "ACTIVE".into(),
            };
            let challenge = sandbox
                .db
                .with_client(|conn| {
                    repo::upsert_active_node_binding_conn(conn, &binding)?;
                    repo::insert_admin_session_conn(
                        conn,
                        &AdminSession {
                            wallet_epoch: "1".into(),
                            person_cid: crate::testing::person_cid(),
                            token: "test-session".into(),
                            account_id: actor.clone(),
                            institution_code: "CREG".into(),
                            expires_at: now + Duration::hours(1),
                            last_active_at: now,
                            institution_cid_number: institution.clone(),
                            admin_level: Some("CITY".into()),
                            family_name: "测".into(),
                            given_name: "试".into(),
                            short_name: None,
                            capabilities: crate::modules::capability::EMPTY,
                            workspace: crate::modules::model::InstitutionWorkspace {
                                workspace_kind: crate::modules::model::WorkspaceKind::Registry,
                                workspace_title: "fixture".into(),
                                workspace_sections: vec![],
                                workspace_modules: vec![],
                            },
                            setup_required: false, historical_ballot: None, historical_vote_used: false,
                        },
                    )?;
                    let preview =
                        preview_node_binding_unbind_conn(conn, &AdminActionType::NodeBindingUnbind)?;
                    let challenge = AdminActionChallenge {
                        action_id: "unbind-test".into(),
                        action_type: "NODE_BINDING_UNBIND".into(),
                        actor_account_id: actor.clone(),
                        person_cid: crate::testing::person_cid(),
                        role_code: "REGISTRAR".into(),
                        wallet_epoch: "1".into(),
                        actor_institution_code: "CREG".into(),
                        actor_cid_number: institution.clone(),
                        actor_province_name: "贵州省".into(),
                        actor_city_name: Some("绥阳市".into()),
                        auth_type: AdminOperationAuth::Passkey,
                        target: preview.target,
                        payload_text: String::new(),
                        payload_hash: "request-hash".into(),
                        before_hash: preview.before_hash,
                        after_hash: preview.after_hash,
                        request_payload: json!({}),
                        issued_at: now,
                        expires_at: now + Duration::minutes(2),
                        consumed: false,
                    };
                    repo::upsert_action_challenge_conn(conn, &challenge)?;
                    Ok(challenge)
                })
                .unwrap();
            let state = AppState {
                db: sandbox.db.clone(),
                rate_limiter: std::sync::Arc::new(LocalRateLimiter::new()),
                modules: std::sync::Arc::new(crate::modules::ModuleCatalog::new(crate::local_module())),
            };
            let mut headers = HeaderMap::new();
            headers.insert("authorization", "Bearer test-session".parse().unwrap());
            let mut expired = challenge.clone();
            expired.expires_at = Utc::now() - Duration::seconds(1);
            sandbox
                .db
                .with_client(|conn| repo::upsert_action_challenge_conn(conn, &expired))
                .unwrap();
            let expired_response = commit_admin_action(
                State(state.clone()),
                headers.clone(),
                Json(CommitAdminActionInput {
                    action_id: challenge.action_id.clone(),
                    account_id: None,
                    signature: None,
                    payload_hash: Some(challenge.payload_hash.clone()),
                }),
            )
            .await
            .into_response();
            assert!(matches!(
                expired_response.status(),
                StatusCode::NOT_FOUND | StatusCode::UNPROCESSABLE_ENTITY
            ));
            sandbox
                .db
                .with_client(|conn| repo::upsert_action_challenge_conn(conn, &challenge))
                .unwrap();
            let response = commit_admin_action(
                State(state),
                headers,
                Json(CommitAdminActionInput {
                    action_id: challenge.action_id.clone(),
                    account_id: None,
                    signature: None,
                    payload_hash: Some(challenge.payload_hash.clone()),
                }),
            )
            .await
            .into_response();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            sandbox
                .db
                .with_client(|conn| {
                    let mut tx = conn.transaction().unwrap();
                    repo::lock_node_binding_conn(&mut tx)?;
                    apply_node_binding_unbind_conn(&mut tx)?;
                    let mut consumed = challenge.clone();
                    consumed.consumed = true;
                    repo::upsert_action_challenge_conn(&mut tx, &consumed)?;
                    drop(tx); // 模拟正式提交前失败，绑定、会话与挑战必须一起回滚。 / Simulate a failure before commit; the binding, session, and challenge must all roll back together.
                    assert!(repo::get_active_node_binding_conn(conn)?.is_some());
                    assert!(repo::get_admin_session_conn(conn, "test-session")?.is_some());
                    assert!(
                        !repo::get_action_challenge_conn(conn, &challenge.action_id, &actor)?
                            .unwrap()
                            .consumed
                    );
                    let mut tx = conn.transaction().unwrap();
                    repo::lock_node_binding_conn(&mut tx)?;
                    apply_node_binding_unbind_conn(&mut tx)?;
                    repo::upsert_action_challenge_conn(&mut tx, &consumed)?;
                    tx.commit().unwrap();
                    assert!(repo::get_active_node_binding_conn(conn)?.is_none());
                    assert!(repo::get_admin_session_conn(conn, "test-session")?.is_none());
                    assert!(
                        repo::get_action_challenge_conn(conn, &challenge.action_id, &actor)?
                            .unwrap()
                            .consumed
                    );
                    assert!(apply_node_binding_unbind_conn(conn).is_err());
                    Ok(())
                })
                .unwrap();
        }
    };

    (authentication_operation_auth) => {
        // 验证动作序列化、分派和机构角色的认证边界。 / Verify the authentication boundaries of action serialization, distribution and institutional roles.

        use super::*;

        #[test]
        fn public_action_names_match_json_and_dispatch_for_every_variant() {
            for action in ALL_ACTIONS {
                let json = serde_json::to_value(&action).unwrap();
                assert_eq!(json.as_str(), Some(action.as_str()));
                assert_eq!(
                    serde_json::from_value::<AdminActionType>(json).unwrap(),
                    action
                );
                assert_eq!(parse_action_type(action.as_str()).unwrap(), action);
            }
            assert!(serde_json::from_str::<AdminActionType>("\"CREATE_CITY_REGISTRY\"").is_err());
            assert!(serde_json::from_str::<AdminActionType>("\"DELETE_CITY_REGISTRY\"").is_err());
        }

        #[test]
        fn module_action_json_and_dispatch_share_valid_names_and_rejections() {
            for name in ["MODULE_ACTION_1".to_string(), "A".repeat(128)] {
                let action = AdminActionType::Module(name.clone());
                assert_eq!(parse_action_type(&name).unwrap(), action);
                assert_eq!(
                    serde_json::from_value::<AdminActionType>(serde_json::json!(name)).unwrap(),
                    action
                );
                assert_eq!(
                    serde_json::to_value(&action).unwrap(),
                    serde_json::json!(name)
                );
            }
            for name in [
                "CREATE_CITY_REGISTRY".to_string(),
                "DELETE_CITY_REGISTRY".to_string(),
                String::new(),
                "lowercase".to_string(),
                "HAS SPACE".to_string(),
                "A".repeat(129),
            ] {
                assert!(parse_action_type(&name).is_err(), "{name}");
                assert!(
                    serde_json::from_value::<AdminActionType>(serde_json::json!(name)).is_err(),
                    "{name}"
                );
            }
            assert!(serde_json::from_value::<AdminActionType>(serde_json::json!(7)).is_err());
        }

        #[test]
        fn ordinary_institution_cannot_prepare_registry_business() {
            let admin = AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: crate::testing::person_cid(),
                roles: vec![crate::authentication::login::AdminRole { code: "REGISTRAR".into(), province: Some("贵州省".into()), city: Some("绥阳市".into()), town: None }],
                account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: "own-institution".into(),
                institution_code: "SFLP".into(),
                admin_level: None,
                family_name: "测".into(),
                given_name: "试".into(),
                scope_province_name: Some("贵州省".into()),
                scope_city_name: Some("绥阳市".into()),
                scope_town_name: None,
                short_name: None,
            };
            for action in [
                AdminActionType::InstitutionCreate,
                AdminActionType::CitizenOnchainPush,
                AdminActionType::InstitutionUpdate,
                AdminActionType::InstitutionUploadDocument,
                AdminActionType::InstitutionDeleteDocument,
            ] {
                assert!(ensure_action_role_allowed(&crate::modules::ModuleCatalog::new(None), &admin, &action).is_err());
            }
            assert!(ensure_action_role_allowed(&crate::modules::ModuleCatalog::new(None), &admin, &AdminActionType::NodeBindingUnbind).is_ok());
        }

        #[test]
        fn passkey_prepare_is_limited_to_local_governance() {
            assert!(AdminActionType::NodeBindingUnbind.can_prepare());
            assert!(!AdminActionType::InstitutionUploadDocument.can_prepare());
            assert!(!AdminActionType::InstitutionDeleteDocument.can_prepare());
            assert!(!AdminActionType::CitizenOnchainPush.can_prepare());
        }

        #[test]
        fn operation_auth_has_exactly_three_tiers() {
            // 三档铁律:Session / Passkey / PasskeyColdSign。新增第四档必须显式改本测试与所有 / Three-speed iron rule: Session / Passkey / PasskeyColdSign. The new fourth gear must be explicitly revised to the test and all
            // 穷尽 match;三档之外的操作一律拒绝。 / Exhaust the match; all operations other than the third gear are rejected.
            let all = [
                AdminOperationAuth::Session,
                AdminOperationAuth::Passkey,
                AdminOperationAuth::PasskeyColdSign,
            ];
            assert_eq!(all.len(), 3);
            for tier in all {
                // 穷尽 match,无 `_ =>` 兜底;新增变体漏标 → 编译失败。 / Use an exhaustive match with no _ => fallback; omitting a newly added variant causes compilation failure.
                let _label = match tier {
                    AdminOperationAuth::Session => "SESSION",
                    AdminOperationAuth::Passkey => "PASSKEY",
                    AdminOperationAuth::PasskeyColdSign => "PASSKEY_COLD_SIGN",
                };
            }
        }

        #[test]
        fn citizen_onchain_push_uses_one_passkey_and_round_trips() {
            // 最终链签已是管理员唯一钱包签名，操作创建阶段只额外消费一次 Passkey。 / The final chain sign is already the administrator's only wallet signature, and only one additional Passkey is consumed in the operation creation stage.
            let action = AdminActionType::CitizenOnchainPush;
            assert_eq!(action.auth_type(), AdminOperationAuth::Passkey);
            assert!(!action.is_governance());
            let parsed = parse_action_type(action.as_str()).expect("citizen action parses");
            assert_eq!(parsed, action);
        }

        #[test]
        fn legislation_actions_are_cold_sign_and_round_trip() {
            // 立法与表决动作全部产链上交易,归 PasskeyColdSign;且不属注册局治理能力边界。 / All legislative and voting actions are traded on the production chain and belong to PasskeyColdSign; and do not belong to the boundary of the governance capacity of the registry.
            let actions = [
                AdminActionType::ProposeEnactLaw,
                AdminActionType::ProposeAmendLaw,
                AdminActionType::ProposeRepealLaw,
                AdminActionType::CastRepresentativeVote,
                AdminActionType::CastReferendumVote,
                AdminActionType::ExecutiveSign,
                AdminActionType::OverrideSign,
                AdminActionType::GuardVote,
                AdminActionType::ProposePersonnel,
                AdminActionType::ProposeBudget,
            ];
            for action in actions {
                assert_eq!(action.auth_type(), AdminOperationAuth::PasskeyColdSign);
                // as_str ↔ parse_action_type 逐字往返一致。 / as_str ↔ parse_action_type is consistent word by word.
                let parsed = parse_action_type(action.as_str()).expect("legislation action parses");
                assert_eq!(parsed, action);
            }
        }

        /// 全部动作类型的登记表：新增变体时本 `match` 编译失败，强制在此登记档位。 / Registration form of all action types: When a new variant is added, the compilation of this `match` fails, and the file is forced to be registered here.
        ///
        /// 这是**编译期**约束,比运行期断言强:`auth_type()` 用 `|` 按组归档,新增变体很容易 / This is a **compilation** constraint, which is stronger than runtime assertions: `auth_type()` is archived by group with `|`, and it is easy to add variants.
        /// 被顺手并进错误的组而无人察觉;本表逐个列举,形态不同,两处同时错的概率极低。 / No one noticed the wrong group; this table lists them one by one. The form is different, and the probability of two mistakes at the same time is extremely low.
        fn expected_tier(action: &AdminActionType) -> AdminOperationAuth {
            use AdminActionType as A;
            use AdminOperationAuth::{Passkey, PasskeyColdSign};
            match action {
                // 本地写:只改 onstate 本地库,不产生 extrinsic。 / Local writing: only change the local library of onstate and do not generate extrinsic.
                A::InstitutionUploadDocument => Passkey,
                A::InstitutionDeleteDocument => Passkey,
                A::NodeBindingUnbind => Passkey,
                A::CitizenOnchainPush => Passkey,
                // 链上写:产生链上交易/凭证、改 Active 集合或高危治理。 / On-chain writing: generate on-chain transactions/vouchers, change Active collection or high-risk governance.
                A::InstitutionCreate => PasskeyColdSign,
                A::InstitutionUpdate => Passkey,
                A::InstitutionCreateAccount => PasskeyColdSign,
                A::InstitutionDeleteAccount => PasskeyColdSign,
                A::ProposeEnactLaw => PasskeyColdSign,
                A::ProposeAmendLaw => PasskeyColdSign,
                A::ProposeRepealLaw => PasskeyColdSign,
                A::CastRepresentativeVote => PasskeyColdSign,
                A::CastReferendumVote => PasskeyColdSign,
                A::ExecutiveSign => PasskeyColdSign,
                A::OverrideSign => PasskeyColdSign,
                A::GuardVote => PasskeyColdSign,
                A::ProposePersonnel => PasskeyColdSign,
                A::ProposeBudget => PasskeyColdSign,
                A::Module(_) => PasskeyColdSign,
            }
        }

        /// 固定内建动作逐项核对；开放模块动作由独立回归核对归属和鉴权档。 / Fixed built-in actions are checked item by item; open module actions are checked by independent regression testing for attribution and authentication files.
        const ALL_ACTIONS: [AdminActionType; 18] = [
            AdminActionType::InstitutionCreate,
            AdminActionType::InstitutionUpdate,
            AdminActionType::InstitutionCreateAccount,
            AdminActionType::InstitutionDeleteAccount,
            AdminActionType::InstitutionUploadDocument,
            AdminActionType::InstitutionDeleteDocument,
            AdminActionType::NodeBindingUnbind,
            AdminActionType::ProposeEnactLaw,
            AdminActionType::ProposeAmendLaw,
            AdminActionType::ProposeRepealLaw,
            AdminActionType::CastRepresentativeVote,
            AdminActionType::CastReferendumVote,
            AdminActionType::ExecutiveSign,
            AdminActionType::OverrideSign,
            AdminActionType::GuardVote,
            AdminActionType::ProposePersonnel,
            AdminActionType::ProposeBudget,
            AdminActionType::CitizenOnchainPush,
        ];

        #[test]
        fn all_actions_list_covers_every_variant() {
            // ALL_ACTIONS 是手写数组,漏写不会编译失败。用 expected_tier 的穷尽 match 反查: / ALL_ACTIONS is a handwritten array, and omission will not fail to compile. Reverse check with the exhausted match of expected_tier:
            // 每个变体都能在表中找到,且表内无重复 —— 二者共同保证遍历完整。 / Each variant can be found in the table, and there is no duplication in the table - both of them ensure the completeness of the traversal.
            let mut seen = std::collections::BTreeSet::new();
            for action in ALL_ACTIONS {
                assert!(
                    seen.insert(action.as_str().to_string()),
                    "ALL_ACTIONS 存在重复项: {}",
                    action.as_str()
                );
                // 触发 expected_tier 的穷尽 match,新增变体未登记则此处编译失败。 / Trigger the exhaustion match of expected_tier, and the compilation fails here if the new variant is not registered.
                let _ = expected_tier(&action);
            }
            assert_eq!(
                seen.len(),
                ALL_ACTIONS.len(),
                "ALL_ACTIONS 长度与去重后不符"
            );
        }

        #[test]
        fn every_action_tier_matches_the_registry() {
            // 档位是三档鉴权的入口判据:链上写被误归为本地写 = 该动作不再需要冷签, / The gear is the entry judgment of the three-speed authentication: the writing on the chain is mistakenly classified as a local writing = the action no longer needs a cold signature,
            // 等于凭 passkey 就能发链交易。逐变体钉死,不依赖 auth_type() 的分组写法。 / It is equivalent to sending chain transactions with passkey. The variant is nailed and does not rely on the grouping of auth_type().
            for action in ALL_ACTIONS {
                assert_eq!(
                    action.auth_type(),
                    expected_tier(&action),
                    "{} 的鉴权档与登记表不符",
                    action.as_str()
                );
            }
        }

        #[test]
        fn no_write_action_falls_back_to_session_tier() {
            // Session 档只用于只读查询。任何写动作落到 Session 即完全绕过 passkey, / Session files are only used for read-only queries. Any writing action that falls into Session will completely bypass the passkey,
            // 是最严重的降档失败模式,单独立一条断言。 / It is the most serious downgrade failure mode, with an independent assertion.
            for action in ALL_ACTIONS {
                assert_ne!(
                    action.auth_type(),
                    AdminOperationAuth::Session,
                    "{} 落到只读档 Session,写动作绝不允许",
                    action.as_str()
                );
            }
        }

        #[test]
        fn governance_and_signing_actions_must_require_cold_sign() {
            // 独立于登记表的第二道锁:按动作语义(提案/表决/签署)推导,不看 auth_type() 的实现。 / The second lock independent of the registration form: derived according to the action semantics (proposal/veting/signing), without looking at the realization of auth_type().
            // 这些动作一律产生链上交易,必须 PasskeyColdSign。命名前缀新增同类动作时同样受约束。 / These actions all generate on-chain transactions and must PasskeyColdSign. It is also constrained when adding similar actions to the naming prefix.
            for action in ALL_ACTIONS {
                let name = action.as_str();
                let is_governance_write = name.starts_with("PROPOSE_")
                    || name.starts_with("CAST_")
                    || name.ends_with("_SIGN")
                    || name == "GUARD_VOTE";
                if is_governance_write {
                    assert_eq!(
                        action.auth_type(),
                        AdminOperationAuth::PasskeyColdSign,
                        "{name} 产生链上交易,必须走冷签档"
                    );
                }
            }
        }

        #[test]
        fn tier_membership_counts_are_pinned() {
            // 计数锁:动作在档间迁移时,上面的逐变体断言会红;而**新增**动作若被 / Count lock: When the action migrates between gears, the variant assertions above will be red; and if the **new** action is
            // 顺手归入本地写档,逐变体断言可能连同登记表一起被改而静默通过。 / By the way, it is classified into the local file, and the variant assertions may be modified together with the registration form and passed silently.
            // 把两档的成员数钉死,迫使任何档位人数变化都成为显式决策。 / Nail the number of members of the two gears, forcing any change in the number of gears to become an explicit decision.
            let passkey = ALL_ACTIONS
                .iter()
                .filter(|a| a.auth_type() == AdminOperationAuth::Passkey)
                .count();
            let cold_sign = ALL_ACTIONS
                .iter()
                .filter(|a| a.auth_type() == AdminOperationAuth::PasskeyColdSign)
                .count();
            assert_eq!(passkey, 5, "本地写(Passkey)档动作数变化,必须显式确认");
            assert_eq!(
                cold_sign, 13,
                "链上写(PasskeyColdSign)档动作数变化,必须显式确认"
            );
            assert_eq!(passkey + cold_sign, ALL_ACTIONS.len());
        }

        #[test]
        fn action_type_string_mapping_round_trips_for_every_variant() {
            // as_str() 与 parse_action_type() 是前后端共享的线格式。任一方向漏改, / as_str() and parse_action_type() are front-end and back-end shared line formats. Missing change in any direction,
            // 前端发来的动作名会被解析成另一个动作 —— 可能连带换掉鉴权档。 / The action name sent by the front end will be parsed into another action - it may be replaced with the authentication file.
            for action in ALL_ACTIONS {
                let text = action.as_str();
                let parsed = parse_action_type(text)
                    .unwrap_or_else(|_| panic!("{text} 无法被 parse_action_type 解析"));
                assert_eq!(parsed, action, "{text} 往返后变成了另一个动作");
            }
        }

        #[test]
        fn malformed_action_type_is_rejected() {
            // fail-closed:未登记的动作名必须拒绝,不得回退到任意默认动作或默认档位。 / Fail-closed: Unregistered action names must be rejected and must not be returned to any default action or default gear.
            for bad in ["", "institution_create", "INSTITUTION_CREATE "] {
                assert!(
                    parse_action_type(bad).is_err(),
                    "非法动作名 {bad:?} 被接受了"
                );
            }
        }
        #[test]
        fn module_action_cannot_bypass_owner_or_cold_signature() {
            let action = parse_action_type("EXAMPLE_OPERATION").unwrap();
            assert!(matches!(action, AdminActionType::Module(_)));
            assert!(action.requires_module());
            assert_eq!(action.auth_type(), AdminOperationAuth::PasskeyColdSign);
            assert!(crate::modules::ModuleCatalog::new(None)
                .owner_of_action(action.as_str())
                .is_none());
            assert_eq!(
                serde_json::to_value(&action).unwrap(),
                serde_json::json!("EXAMPLE_OPERATION")
            );
            assert_eq!(
                serde_json::from_value::<AdminActionType>(serde_json::json!("EXAMPLE_OPERATION")).unwrap(),
                action
            );
        }
    };

    (authentication_passkey) => {
        // 通过真实WebAuthn和HTTP验证首位凭证注册及强制设置流程。 / Verify the registration and mandatory setting process of the first credentials through real WebAuthn and HTTP.

        use super::*;

        #[test]
        fn historical_passkey_proof_is_scoped_to_the_exact_wallet_login() {
            let now = Utc::now();
            let mut first: crate::authentication::login::AdminSession = serde_json::from_value(serde_json::json!({
                "walletEpoch":"1", "personCid":crate::testing::person_cid(), "accountId":format!("0x{}", "11".repeat(32)),
                "institutionCode":"NRC", "institutionCidNumber":"fixture", "familyName":"", "givenName":"",
                "capabilities":crate::modules::capability::EMPTY, "setupRequired":false,
                "workspace":{"workspace_kind":"public","workspace_title":"fixture","workspace_sections":[],"workspace_modules":[]},
                "expiresAt":(now + Duration::minutes(10)).timestamp_millis(), "lastActiveAt":now.timestamp_millis(),
                "historicalBallot":{"module":"nrc","proposalId":"7","institutionCid":"fixture","role":"COMMITTEE_MEMBER","genesisHash":"fixture"}
            })).unwrap();
            first.token = "ballot.fixture.11111111-1111-1111-1111-111111111111".into();
            let mut other = first.clone();
            other.token = "ballot.fixture.22222222-2222-2222-2222-222222222222".into();
            let id = format!("{}{}", proof_id_prefix("assert", &first), uuid::Uuid::new_v4());
            assert!(proof_id_matches("assert", &first, &id));
            assert!(!proof_id_matches("assert", &other, &id));
            assert!(!proof_id_matches("auth", &first, &id));
            other.historical_ballot = None;
            assert!(!proof_id_matches("assert", &other, &id));
        }

        #[test]
        #[ignore = "使用本轮独立 onpsql_test PostgreSQL 验证并发消费"]
        fn historical_ballot_preparation_is_claimed_once_in_postgres() {
            use crate::authentication::repo;
            use onpsql::db::{SqlConnection, sql::auth::CLAIM_HISTORICAL_BALLOT_UPDATE};
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (_, _, regular) = crate::testing::session_fixture(&sandbox.db, false);
            let mut historical = regular.clone();
            historical.token = "ballot.fixture.11111111-1111-1111-1111-111111111111".into();
            historical.historical_ballot = Some(crate::governance::HistoricalBallot {
                module: "nrc".into(), proposal_id: "7".into(), institution_cid: "fixture".into(),
                role: "COMMITTEE_MEMBER".into(), genesis_hash: "fixture".into(), approve: None,
            });
            sandbox.db.with_client(|conn| repo::insert_admin_session_conn(conn, &historical)).unwrap();
            let now = Utc::now().timestamp_millis();
            let claim = |token: &str| sandbox.db.with_client(|conn|
                conn.write_rows(CLAIM_HISTORICAL_BALLOT_UPDATE, &[&repo::admin_session_token_hash(token), &now])
                    .map_err(|error| error.to_string())).unwrap();
            assert_eq!(claim(&regular.token), 0);
            let updates = std::thread::scope(|scope| {
                let first = scope.spawn(|| claim(&historical.token));
                let second = scope.spawn(|| claim(&historical.token));
                first.join().unwrap() + second.join().unwrap()
            });
            assert_eq!(updates, 1);
            assert_eq!(claim(&historical.token), 0);
            assert!(sandbox.db.with_client(|conn| repo::get_admin_session_conn(conn, &historical.token))
                .unwrap().unwrap().historical_vote_used);
        }

        struct NodePasskeyFixture {
            proxy: NodePasskey,
            handle: axum_server::Handle<std::net::SocketAddr>,
            task: Option<std::thread::JoinHandle<()>>,
        }

        impl NodePasskeyFixture {
            fn new(state: crate::AppState) -> Self {
                let _ = rustls::crypto::ring::default_provider().install_default();
                let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                listener.set_nonblocking(true).unwrap();
                let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
                let authority = uuid::Uuid::new_v4().to_string();
                let proxy = NodePasskey::connect(listener.local_addr().unwrap().port(), authority.clone(), cert.cert.der()).unwrap();
                let handle = axum_server::Handle::new();
                let running = handle.clone();
                let task = std::thread::spawn(move || {
                    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                    runtime.block_on(async move {
                        let tls = axum_server::tls_rustls::RustlsConfig::from_der(
                            vec![cert.cert.der().to_vec()], cert.key_pair.serialize_der(),
                        ).await.unwrap();
                        axum_server::from_tcp_rustls(listener, tls).unwrap().handle(running)
                            .serve(node_router(state, authority).into_make_service()).await.unwrap();
                    });
                });
                Self { proxy, handle, task: Some(task) }
            }

            fn attach(&self, app: axum::Router) -> axum::Router {
                app.layer(axum::Extension(self.proxy.clone()))
            }
        }

        impl Drop for NodePasskeyFixture {
            fn drop(&mut self) {
                self.handle.shutdown();
                self.task.take().unwrap().join().unwrap();
            }
        }

        #[test]
        #[ignore = "需塔塔提供独占 PostgreSQL 集群，测试创建独立机构数据库"]
        fn private_register_finish_uses_node_and_routed_institution_database() {
            use crate::authentication::{login::{AdminRole, NodeInstitutionBinding}, repo};
            use webauthn_authenticator_rs::{softpasskey::SoftPasskey, WebauthnAuthenticator};

            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (_, _, mut session) = crate::testing::session_fixture(&sandbox.db, true);
            let url = std::env::var("ONPSQL_TEST_DATABASE_URL").unwrap();
            let store = onpsql::Store::open(&url).unwrap();
            let state = crate::application_state(store.clone()).unwrap();
            session.token = format!("{}GZ018-SFGYR-201206100-2026.{}", crate::PRIVATE_APPLICATION_TOKEN, uuid::Uuid::new_v4());
            session.wallet_epoch = "170141183460469231731687303715884105729".into();
            session.institution_cid_number = "GZ018-SFGYR-201206100-2026".into();
            session.institution_code = "SFGYR".into();
            session.workspace.workspace_kind = crate::workspace::WorkspaceKind::Private;
            let cid = session.institution_cid_number.clone();
            let pool = store.subject(&cid, onpsql::institution::Application::Private).unwrap();
            let binding = NodeInstitutionBinding {
                binding_id: "private-binding".into(),
                candidate_id: "private-candidate".into(),
                institution_code: session.institution_code.clone(),
                institution_cid_number: cid.clone(),
                bound_account_id: session.account_id.clone(),
                bound_at: session.last_active_at,
                status: "ACTIVE".into(),
            };
            pool.with_client(|conn| {
                repo::upsert_active_node_binding_conn(conn, &binding)?;
                repo::insert_admin_session_conn(conn, &session)
            }).unwrap();
            *state.db.role_snapshot.lock().unwrap() = Some(session.context().with_roles(vec![AdminRole {
                code: "LR".into(), province: None, city: None, town: None,
            }]));

            let node = NodePasskeyFixture::new(state.clone());
            let audience = crate::ApplicationAudience::Private;
            let routes = crate::onauth::qr_router()
                .merge(crate::admin_session_routes())
                .merge(crate::authentication::passkey::router());
            let app = node.attach(crate::application_routes(routes, state, audience));
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let endpoint = format!("https://127.0.0.1:{}/api/node/auth/passkey/register/begin", node.proxy.port);
            let request = || node.proxy.client.post(&endpoint).bearer_auth(&session.token)
                .header("origin", "https://onstate.crcfrcn.com")
                .json(&serde_json::json!({}));
            let untrusted = runtime.block_on(async { request().send().await }).unwrap();
            assert_eq!(untrusted.status(), StatusCode::FORBIDDEN);
            let foreign = runtime.block_on(async {
                request().header(NODE_AUTHORITY, &node.proxy.authority).send().await
            }).unwrap();
            assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
            let (status, begin) = runtime.block_on(call_token(app.clone(),
                "/api/node/auth/passkey/register/begin", Some(serde_json::json!({})), None, &session.token));
            assert_eq!(status, StatusCode::OK, "{begin}");
            let origin = Url::parse(crate::PRIVATE_APPLICATION_ORIGIN).unwrap();
            let credential = WebauthnAuthenticator::new(SoftPasskey::new(true)).do_registration(origin,
                serde_json::from_value(begin["data"]["challenge"].clone()).unwrap()).unwrap();
            let payload = serde_json::json!({"ceremonyId": begin["data"]["ceremonyId"], "credential": credential});
            let (status, finish) = runtime.block_on(call_token(app.clone(),
                "/api/node/auth/passkey/register/finish", Some(payload.clone()), None, &session.token));
            assert_eq!(status, StatusCode::OK, "{finish}");
            let replay = runtime.block_on(call_token(app,
                "/api/node/auth/passkey/register/finish", Some(payload), None, &session.token));
            assert_eq!(replay.0, StatusCode::FORBIDDEN);
            assert_eq!(pool.with_client(|conn| conn.query_one("SELECT current_database()", &[])
                .map(|row| row.get::<_,String>(0)).map_err(|err| err.to_string())).unwrap(), format!("{cid}_private"));
            assert!(!pool.with_client(|conn| repo::get_admin_session_conn(conn, &session.token))
                .unwrap().unwrap().setup_required);
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn concurrent_first_registration_cannot_create_two_credentials_without_stepup() {
            use webauthn_authenticator_rs::{softpasskey::SoftPasskey, WebauthnAuthenticator};
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (state, _, session) = crate::testing::session_fixture(&sandbox.db, true);
            let other = crate::authentication::login::AdminSession {
                token: "other-session".into(),
                ..session.clone()
            };
            sandbox
                .db
                .with_client(|conn| crate::authentication::repo::insert_admin_session_conn(conn, &other))
                .unwrap();
            let node = NodePasskeyFixture::new(state.clone());
            let app = node.attach(crate::build_routes(state));
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap();
            let origin = Url::parse("https://onstate.crcfrcn.com").unwrap();
            let mut requests = Vec::new();
            for token in [&session.token, &other.token] {
                let (status, begin) = runtime.block_on(call_token(
                    app.clone(),
                    "/api/node/auth/passkey/register/begin",
                    Some(serde_json::json!({})),
                    None,
                    token,
                ));
                assert_eq!(status, StatusCode::OK);
                let mut authenticator = WebauthnAuthenticator::new(SoftPasskey::new(true));
                let credential = authenticator
                    .do_registration(
                        origin.clone(),
                        serde_json::from_value(begin["data"]["challenge"].clone()).unwrap(),
                    )
                    .unwrap();
                requests.push((
                    token.clone(),
                    serde_json::json!({"ceremonyId":begin["data"]["ceremonyId"],"credential":credential}),
                ));
            }
            let barrier = std::sync::Barrier::new(2);
            let statuses = std::thread::scope(|scope| {
                let handles = requests
                    .into_iter()
                    .map(|(token, body)| {
                        let app = app.clone();
                        let barrier = &barrier;
                        scope.spawn(move || {
                            let runtime = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                                .unwrap();
                            barrier.wait();
                            runtime
                                .block_on(call_token(
                                    app,
                                    "/api/node/auth/passkey/register/finish",
                                    Some(body),
                                    None,
                                    &token,
                                ))
                        })
                    })
                    .collect::<Vec<_>>();
                handles
                    .into_iter()
                    .map(|handle| handle.join().unwrap())
                    .collect::<Vec<_>>()
            });
            assert_eq!(
                statuses
                    .iter()
                    .filter(|(status, _)| *status == StatusCode::OK)
                    .count(),
                1,
                "{statuses:?}"
            );
            assert_eq!(
                statuses
                    .iter()
                    .filter(|(status, _)| *status == StatusCode::FORBIDDEN)
                    .count(),
                1
            );
            sandbox
                .db
                .with_client(|conn| {
                    let count: i64 = conn
                        .query_one("SELECT COUNT(*) FROM credential", &[])
                        .unwrap()
                        .get(0);
                    assert_eq!(count, 1);
                    for token in [&session.token, &other.token] {
                        assert!(
                            !crate::authentication::repo::get_admin_session_conn(conn, token)?
                                .unwrap()
                                .setup_required
                        );
                    }
                    Ok(())
                })
                .unwrap();
        }

        use axum::{
            body::{to_bytes, Body},
            http::{Request, StatusCode},
        };
        use tower::ServiceExt;
        async fn call_token(
            app: axum::Router,
            path: &str,
            payload: Option<serde_json::Value>,
            assertion: Option<&str>,
            token: &str,
        ) -> (StatusCode, serde_json::Value) {
            let mut request = Request::builder()
                .method(if payload.is_some() { "POST" } else { "GET" })
                .uri(path)
                .header("authorization", format!("Bearer {token}"));
            if let Some(assertion) = assertion {
                request = request.header(PASSKEY_ASSERTION_HEADER, assertion);
            }
            if token.starts_with(crate::PRIVATE_APPLICATION_TOKEN) {
                request = request.header("origin", crate::PRIVATE_APPLICATION_ORIGIN);
            }
            let body = payload
                .map(|payload| payload.to_string())
                .unwrap_or_default();
            let response = app
                .oneshot(
                    request
                        .header("content-type", "application/json")
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            (
                status,
                serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap())
                    .unwrap(),
            )
        }

        async fn call(
            app: axum::Router,
            path: &str,
            payload: Option<serde_json::Value>,
            assertion: Option<&str>,
        ) -> (StatusCode, serde_json::Value) {
            call_token(app, path, payload, assertion, "fixture-session").await
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn mandatory_setup_and_credential_update_follow_real_http_and_webauthn() {
            use webauthn_authenticator_rs::{softpasskey::SoftPasskey, WebauthnAuthenticator};

            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (state, _, session) = crate::testing::session_fixture(&sandbox.db, true);
            let node = NodePasskeyFixture::new(state.clone());
            let app = node.attach(crate::build_routes(state));
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let (status, check) = call(app.clone(), "/api/node/auth/check", None, None).await;
                assert_eq!(status, StatusCode::OK);
                assert_eq!(check["data"]["setupRequired"], true);
                let (status, rejected) = call(app.clone(), "/api/onstate/registry/cid/meta", None, None).await;
                assert_eq!(status, StatusCode::FORBIDDEN);
                assert_eq!(rejected["errorCode"], "ONSTATE_PASSKEY_SETUP_REQUIRED");
                let origin = Url::parse("https://onstate.crcfrcn.com").unwrap();
                let mut authenticator = WebauthnAuthenticator::new(SoftPasskey::new(true));
                let (status, begin) = call(app.clone(), "/api/node/auth/passkey/register/begin", Some(serde_json::json!({})), None).await;
                assert_eq!(status, StatusCode::OK);
                let registration = authenticator.do_registration(origin.clone(), serde_json::from_value(begin["data"]["challenge"].clone()).unwrap()).unwrap();
                let body = serde_json::json!({"ceremonyId":begin["data"]["ceremonyId"],"credential":registration});
                assert_eq!(call(app.clone(), "/api/node/auth/passkey/register/finish", Some(body), None).await.0, StatusCode::OK);
                assert_eq!(call(app.clone(), "/api/onstate/registry/cid/meta", None, None).await.0, StatusCode::OK);
                assert!(!sandbox.db.with_client(|conn| Ok(crate::authentication::repo::get_admin_session_conn(conn, &session.token)?.unwrap().setup_required)).unwrap());

                // 已有凭证再注册：无旧密钥断言必须拒绝，不能复用首次初始化特例。 / Re-registration with existing credentials: assertions without old keys must be rejected, and the first initialization exception cannot be reused.
                let (_, begin) = call(app.clone(), "/api/node/auth/passkey/register/begin", Some(serde_json::json!({})), None).await;
                let registration = authenticator.do_registration(origin.clone(), serde_json::from_value(begin["data"]["challenge"].clone()).unwrap()).unwrap();
                let body = serde_json::json!({"ceremonyId":begin["data"]["ceremonyId"],"credential":registration});
                assert_eq!(call(app.clone(), "/api/node/auth/passkey/register/finish", Some(body.clone()), None).await.0, StatusCode::FORBIDDEN);
                let (_, assertion_begin) = call(app.clone(), "/api/node/auth/passkey/assert/begin", Some(serde_json::json!({})), None).await;
                let credential = authenticator.do_authentication(origin, serde_json::from_value(assertion_begin["data"]["challenge"].clone()).unwrap()).unwrap();
                let (status, assertion_finish) = call(app.clone(), "/api/node/auth/passkey/assert/finish", Some(serde_json::json!({"ceremonyId":assertion_begin["data"]["ceremonyId"],"credential":credential})), None).await;
                assert_eq!(status, StatusCode::OK);
                let assertion = assertion_finish["data"]["assertionId"].as_str().unwrap();
                let mut invalid = body.clone();
                invalid["credential"]["response"]["clientDataJSON"] = serde_json::json!("e30");
                assert_eq!(call(app.clone(), "/api/node/auth/passkey/register/finish", Some(invalid), Some(assertion)).await.0, StatusCode::BAD_REQUEST);
                // 校验失败应回滚断言与ceremony消费；正确重试只写入一次。 / If the verification fails, you should roll back assertions and ceremony consumption; try to retry correctly and write only once.
                assert_eq!(call(app.clone(), "/api/node/auth/passkey/register/finish", Some(body.clone()), Some(assertion)).await.0, StatusCode::OK);
                assert_eq!(call(app, "/api/node/auth/passkey/register/finish", Some(body), Some(assertion)).await.0, StatusCode::FORBIDDEN);
                let count: i64 = sandbox.db.with_client(|conn| Ok(conn.query_one("SELECT COUNT(*) FROM credential", &[]).unwrap().get(0))).unwrap();
                assert_eq!(count, 2);
            });
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn assertion_is_bound_to_account_expiry_and_single_consumption() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (_, _, session) = crate::testing::session_fixture(&sandbox.db, false);
            let actor = session.context();
            let other = crate::authentication::login::AdminAuthContext {
                private_application: false,
                roles: vec![crate::authentication::login::AdminRole { code: "OTHER".into(), province: None, city: None, town: None }],
                ..actor.clone()
            };
            let now = Utc::now();
            sandbox
                .db
                .with_client(|conn| {
                    store::insert_assertion_conn(conn, "live", &actor, now + Duration::seconds(120))?;
                    store::insert_assertion_conn(conn, "expired", &actor, now - Duration::seconds(1))?;
                    assert!(!store::consume_assertion_conn(
                        conn, "missing", &actor, now
                    )?);
                    // 岗位权限独立复核，数据库断言按人员、钱包和机构作用域消费。
                    store::insert_assertion_conn(conn, "other-role", &actor, now + Duration::seconds(120))?;
                    assert!(store::consume_assertion_conn(conn, "other-role", &other, now)?);
                    for dimension in ["person", "binding", "institution", "wallet"] {
                        let mut changed = actor.clone();
                        match dimension {
                            "person" => changed.person_cid = crate::testing::person_for("CTZN", "other"),
                            "binding" => changed.wallet_epoch = "2".into(),
                            "institution" => changed.institution_cid_number = "other".into(),
                            _ => changed.account_id = format!("0x{}", "22".repeat(32)),
                        }
                        assert!(
                            !store::consume_assertion_conn(conn, "live", &changed, now)?,
                            "{dimension}"
                        );
                    }

                    assert!(!store::consume_assertion_conn(
                        conn, "expired", &actor, now
                    )?);
                    assert!(store::consume_assertion_conn(conn, "live", &actor, now)?);
                    assert!(!store::consume_assertion_conn(conn, "live", &actor, now)?);
                    store::insert_assertion_conn(
                        conn,
                        "transaction",
                        &actor,
                        now + Duration::seconds(120),
                    )?;
                    {
                        let mut tx = conn.transaction().map_err(|e| e.to_string())?;
                        assert!(store::consume_assertion_conn(
                            &mut tx,
                            "transaction",
                            &actor,
                            now
                        )?);
                        assert!(!store::consume_assertion_conn(
                            &mut tx,
                            "transaction",
                            &actor,
                            now
                        )?);
                        // 上层治理失败回滚后，断言必须仍可由后续合法事务消费。 / After an enclosing governance failure rolls back, the Passkey assertion must remain consumable by a later valid transaction.
                        tx.rollback().map_err(|e| e.to_string())?;
                    }
                    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
                    assert!(store::consume_assertion_conn(
                        &mut tx,
                        "transaction",
                        &actor,
                        now
                    )?);
                    tx.commit().map_err(|e| e.to_string())?;
                    assert!(!store::consume_assertion_conn(
                        conn,
                        "transaction",
                        &actor,
                        now
                    )?);
                    Ok(())
                })
                .unwrap();
        }

        fn user_fixture() -> crate::authentication::login::AdminAuthContext {
            crate::authentication::login::AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: crate::testing::person_cid(),
                roles: vec![crate::authentication::login::AdminRole { code: "R1".into(), province: None, city: None, town: None }],
                account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: "institution".into(),
                institution_code: "CREG".into(),
                admin_level: None,
                family_name: String::new(),
                given_name: String::new(),
                scope_province_name: None,
                scope_city_name: None,
                scope_town_name: None,
                short_name: None,
            }
        }
        #[test]
        fn person_user_uuid_tracks_person_binding_but_can_serve_multiple_roles() {
            let a = user_fixture();
            assert_eq!(person_user_uuid(&a), person_user_uuid(&a));
            let mut b = a.clone();
            b.roles[0].code = "R2".into();
            b.institution_cid_number = "another".into();
            assert_eq!(person_user_uuid(&a), person_user_uuid(&b));
            for change in ["person", "binding", "account"] {
                let mut b = a.clone();
                match change {
                    "person" => b.person_cid = crate::testing::person_for("CTZN", "other"),
                    "binding" => b.wallet_epoch = "2".into(),
                    _ => b.account_id = format!("0x{}", "22".repeat(32)),
                };
                assert_ne!(person_user_uuid(&a), person_user_uuid(&b));
            }
        }

        #[test]
        fn build_webauthn_config_validation() {
            // 直接调内层函数,不碰进程级 env(避免与并行测试争用)。 / Directly adjust the inner function without touching the process-level env (avoid competition with parallel testing).
            assert!(
                build_webauthn_from("localhost", "not a url").is_err(),
                "非法 origin 必须 fail-closed"
            );
            assert!(
                build_webauthn_from("onstate.crcfrcn.com", "https://onstate.crcfrcn.com").is_ok(),
                "onstate.crcfrcn.com HTTPS 默认配置必须合法"
            );
        }

        #[test]
        fn private_application_passkey_rejects_the_previous_origin() {
            use webauthn_authenticator_rs::{softpasskey::SoftPasskey, WebauthnAuthenticator};
            use webauthn_rs::prelude::Url;

            let mut subject = user_fixture();
            subject.institution_code = "UNIN".into();
            subject.private_application = true;
            let verifier = build_webauthn(&subject).unwrap();
            let origin = Url::parse(crate::PRIVATE_APPLICATION_ORIGIN).unwrap();
            let mut authenticator = WebauthnAuthenticator::new(SoftPasskey::new(true));
            let (request, state) = verifier
                .start_passkey_registration(person_user_uuid(&subject), "fixture", "fixture", None)
                .unwrap();
            let registration = authenticator.do_registration(origin.clone(), request).unwrap();
            let passkey = verifier.finish_passkey_registration(&registration, &state).unwrap();
            let (request, state) = verifier.start_passkey_authentication(&[passkey]).unwrap();
            let assertion = authenticator.do_authentication(origin, request).unwrap();
            assert!(verifier.finish_passkey_authentication(&assertion, &state).is_ok());
            let old = build_webauthn_from("onstate.crcfrcn.com", &crate::platform_url()).unwrap();
            assert!(old.finish_passkey_authentication(&assertion, &state).is_err());
        }

        #[test]
        fn passkey_register_and_authenticate_round_trip() {
            use webauthn_authenticator_rs::softpasskey::SoftPasskey;
            use webauthn_authenticator_rs::WebauthnAuthenticator;
            use webauthn_rs::prelude::Url;

            let webauthn = build_webauthn_from("onstate.crcfrcn.com", "https://onstate.crcfrcn.com")
                .expect("build");
            let origin = Url::parse("https://onstate.crcfrcn.com").unwrap();
            // falsify_uv=true:软认证器提供 UserVerification(配置要求 UV)。 / falsify_uv=true: The soft authenticator provides UserVerification (configuration requirements UV).
            let mut authenticator = WebauthnAuthenticator::new(SoftPasskey::new(true));

            // 注册往返:server 出挑战 → 软认证器签 → server 验证落凭证。 / Registration round-trip: server challenge → soft authenticator sign → server verification certificate.
            let user_id = person_user_uuid(&user_fixture());
            let (ccr, reg_state) = webauthn
                .start_passkey_registration(user_id, "0xtestadmin", "0xtestadmin", None)
                .expect("start registration");
            let reg = authenticator
                .do_registration(origin.clone(), ccr)
                .expect("authenticator register");
            let passkey = webauthn
                .finish_passkey_registration(&reg, &reg_state)
                .expect("finish registration");

            // 断言往返:server 出挑战 → 软认证器签 → server 验证 → 命中注册凭证。 / Assertions round trip: server challenge → soft authenticator sign → server verification → hit registration credentials.
            let (rcr, auth_state) = webauthn
                .start_passkey_authentication(std::slice::from_ref(&passkey))
                .expect("start authentication");
            let auth = authenticator
                .do_authentication(origin, rcr)
                .expect("authenticator authenticate");
            let result = webauthn
                .finish_passkey_authentication(&auth, &auth_state)
                .expect("finish authentication");
            assert_eq!(
                result.cred_id(),
                passkey.cred_id(),
                "断言结果必须命中注册的凭证"
            );
        }
    };

    (authentication_repo) => {
        use chrono::Duration;
        // 验证会话上下文复用、设置完成事务和所选人员岗位约束。 / Verify the context reuse of the session, set the completion of transactions and the job constraints of the selected person.

        use super::*;

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn ready_session_reads_verified_context_without_admin_lookup_or_chain() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (state, headers, session) = crate::testing::session_fixture(&sandbox.db, false);
            let ctx = crate::authentication::login::require_admin_any(&state, &headers).unwrap();
            assert!(ctx.roles.is_empty());
            assert_eq!(ctx.scope_province_name, None);
            assert_eq!(ctx.institution_cid_number, session.institution_cid_number);
            let issued = AdminSession::new(
                "new-session".into(),
                session.last_active_at,
                session.identify(&ctx),
            );
            assert_eq!(
                issued.context().scope_province_name,
                ctx.scope_province_name
            );
            assert_eq!(
                issued.expires_at,
                issued.last_active_at + Duration::hours(8)
            );
            let stored = serde_json::to_value(&issued).unwrap();
            assert!(!stored.as_object().unwrap().contains_key("token"));
            assert_eq!(stored["setupRequired"], false);
            delete_admin_session(&sandbox.db, &session.token).unwrap();
            assert_eq!(
                crate::authentication::login::require_admin_any(&state, &headers)
                    .unwrap_err()
                    .status(),
                axum::http::StatusCode::UNAUTHORIZED
            );
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn setup_gate_and_activity_update_preserve_atomic_completion() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (state, headers, mut old) = crate::testing::session_fixture(&sandbox.db, true);
            assert!(crate::authentication::login::require_admin_session(&state, &headers).is_ok());
            assert_eq!(
                crate::authentication::login::require_admin_any(&state, &headers)
                    .unwrap_err()
                    .status(),
                axum::http::StatusCode::FORBIDDEN
            );
            sandbox
                .db
                .with_client(|conn| {
                    {
                        let mut tx = conn.transaction().map_err(|error| error.to_string())?;
                        complete_passkey_setup_conn(&mut tx, &old.context())?;
                        // 未提交则设置阶段不能开放。 / If it is not submitted, the setting stage cannot be opened.
                    }
                    assert!(
                        get_admin_session_conn(conn, &old.token)?
                            .unwrap()
                            .setup_required
                    );
                    complete_passkey_setup_conn(conn, &old.context())?;
                    old.last_active_at = Utc::now();
                    touch_admin_session_conn(conn, &old)?;
                    let current = get_admin_session_conn(conn, &old.token)?.unwrap();
                    assert!(!current.setup_required);
                    assert_eq!(current.institution_cid_number, old.institution_cid_number);
                    Ok(())
                })
                .unwrap();
            assert!(crate::authentication::login::require_admin_any(&state, &headers).is_ok());
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn old_or_expired_session_cannot_bypass_setup() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (state, headers, mut session) = crate::testing::session_fixture(&sandbox.db, false);
            session.expires_at = Utc::now() - Duration::seconds(1);
            sandbox
                .db
                .with_client(|conn| insert_admin_session_conn(conn, &session))
                .unwrap();
            assert_eq!(
                crate::authentication::login::require_admin_any(&state, &headers)
                    .unwrap_err()
                    .status(),
                axum::http::StatusCode::UNAUTHORIZED
            );
            sandbox
                .db
                .with_client(|conn| {
                    let mut payload = serde_json::to_value(&session).unwrap();
                    payload.as_object_mut().unwrap().remove("setupRequired");
                    conn.execute(
                        "INSERT INTO session(token_hash,payload_json) VALUES($1,$2)",
                        &[&admin_session_token_hash(&session.token), &payload],
                    )
                    .unwrap();
                    assert!(get_admin_session_conn(conn, &session.token)?.is_none());
                    Ok(())
                })
                .unwrap();
        }

        #[test]
        fn private_cid_has_scope_and_person_cid_does_not() {
            use genesis::cid::number::cid_scope_codes;
            let (province, city) = cid_scope_codes(b"GZ018-SFGYR-201206100-2026").unwrap();
            assert_eq!(&province, b"GZ");
            assert_eq!(&city, b"018");
            assert!(cid_scope_codes(crate::testing::person_cid().as_bytes()).is_err());
        }

        fn login_membership(cid: &str) -> crate::chain_runtime::ActiveMembership {
            crate::chain_runtime::ActiveMembership {
                short_name: "测试机构".into(),
                owner: crate::chain_runtime::EntityPallet::Public,
                institution_code: *b"FRG\0",
                cid_number: cid.into(),
                person_cid: crate::testing::person_cid(),
                role_code: "REGISTRAR".into(),
                role_name: "登记员".into(),
                town_code: vec![],
            }
        }

        fn login_binding(member: &crate::chain_runtime::ActiveMembership) -> NodeInstitutionBinding {
            NodeInstitutionBinding {
                binding_id: uuid::Uuid::new_v4().to_string(),
                candidate_id: member.candidate_id(),
                institution_code: "FRG".into(),
                institution_cid_number: member.cid_number.clone(),
                // 本次登录使用另一账户，机构归属不能被误写为只允许首次绑定操作者。 / This login uses another account, and the affiliation of the institution cannot be mistakenly written as only the first binding operator is allowed.
                bound_account_id: format!("0x{}", "11".repeat(32)),
                bound_at: Utc::now(),
                status: "ACTIVE".into(),
            }
        }

        fn create_test_login(
            db: &crate::Db,
            memberships: &[crate::chain_runtime::ActiveMembership],
        ) -> axum::response::Response {
            crate::onauth::create_login_request(
                db,
                format!("0x{}", "22".repeat(32)),
                memberships,
                crate::platform_url(),
                crate::PLATFORM_HOST.into(),
                "login-test-session".into(),
            )
        }

        fn login_response_body(response: axum::response::Response) -> serde_json::Value {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                serde_json::from_slice(
                    &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                        .await
                        .unwrap(),
                )
                .unwrap()
            })
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn login_candidates_keep_public_and_private_branches_in_their_own_audience() {
            use crate::chain_runtime::EntityPallet;

            let sandbox = crate::institutions::IsolatedTestDb::new();
            let branch = |digits: &str, owner| {
                let check = genesis::cid::number::checksum_char_m1(&format!("GZ018UNIN{digits}2026"), false);
                crate::chain_runtime::ActiveMembership {
                    short_name: "测试机构".into(),
                    owner,
                    institution_code: *b"UNIN",
                    ..login_membership(&format!("GZ018-UNIN{check}-{digits}-2026"))
                }
            };
            let public = branch("000123456", EntityPallet::Public);
            let private = branch("000123457", EntityPallet::Private);
            let distinct_role = crate::chain_runtime::ActiveMembership {
                role_code: "OTHER_ROLE".into(),
                ..private.clone()
            };
            let memberships = [public.clone(), private.clone(), distinct_role];

            let private_request = crate::onauth::create_login_request(
                &sandbox.db, format!("0x{}", "22".repeat(32)), &memberships,
                crate::PRIVATE_APPLICATION_ORIGIN.into(), "private.crcfrcn.com".into(), "private-branch".into(),
            );
            let public_request = create_test_login(&sandbox.db, &memberships);
            for (response, member, system) in [
                (private_request, private, crate::PRIVATE_APPLICATION_ORIGIN),
                (public_request, public, "onstate"),
            ] {
                assert_eq!(response.status(), axum::http::StatusCode::OK);
                let output = login_response_body(response);
                let candidates = output["data"]["candidates"].as_array().unwrap();
                assert_eq!(candidates.len(), 1);
                assert_eq!(candidates[0]["cid"], member.cid_number);
                let qr: serde_json::Value = serde_json::from_str(output["data"]["loginQrPayload"].as_str().unwrap()).unwrap();
                use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
                let payload = URL_SAFE_NO_PAD.decode(qr["b"]["d"].as_str().unwrap()).unwrap();
                assert_eq!(payload, system.as_bytes());
            }
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn login_accepts_each_current_assignment_without_changing_host_binding() {
            use axum::http::StatusCode;
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let member = login_membership("ZS001-FRG07-249474503-2026");
            let binding = login_binding(&member);
            sandbox
                .db
                .with_client(|conn| upsert_active_node_binding_conn(conn, &binding))
                .unwrap();
            let foreign = login_membership("ZS001-FRG07-249474504-2026");
            let wrong_code = crate::chain_runtime::ActiveMembership {
                institution_code: *b"CREG",
                ..member.clone()
            };
            for (memberships, expected) in [
                (vec![], StatusCode::FORBIDDEN),
                (vec![foreign.clone()], StatusCode::OK),
                (vec![wrong_code], StatusCode::OK),
                (vec![member.clone()], StatusCode::OK),
                (vec![foreign, member.clone()], StatusCode::OK),
            ] {
                sandbox
                    .db
                    .with_client(|conn| {
                        conn.execute("DELETE FROM login", &[]).unwrap();
                        Ok(())
                    })
                    .unwrap();
                let response = create_test_login(&sandbox.db, &memberships);
                assert_eq!(response.status(), expected);
                let body = login_response_body(response);
                let count: i64 = sandbox
                    .db
                    .with_client(|conn| {
                        Ok(conn
                            .query_one("SELECT COUNT(*) FROM login", &[])
                            .unwrap()
                            .get(0))
                    })
                    .unwrap();
                if expected == StatusCode::FORBIDDEN {
                    assert_eq!(count, 0);
                    assert_eq!(body["code"], 2002);
                    assert!(body.get("data").is_none());
                } else {
                    assert_eq!(count, 1);
                    assert!(body["data"]["loginQrPayload"].is_string());
                    let challenge = sandbox
                        .db
                        .with_client(|conn| {
                            onpsql::institution::authentication::get_login_sign_request_conn::<crate::onauth::LoginSignRequest>(
                                conn, body["data"]["challengeId"].as_str().unwrap(),
                            )
                        })
                        .unwrap()
                        .unwrap();
                    assert_eq!(challenge.account_id, format!("0x{}", "22".repeat(32)));
                    assert_eq!(
                        challenge.expires_at.timestamp_millis() - challenge.issued_at.timestamp_millis(),
                        genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64 * 1_000
                    );
                    assert!(!challenge.consumed);
                }
            }
            for mut broken in [
                NodeInstitutionBinding {
                    institution_code: "CREG".into(),
                    ..binding.clone()
                },
                NodeInstitutionBinding {
                    institution_cid_number: "another-institution".into(),
                    ..binding.clone()
                },
                NodeInstitutionBinding {
                    candidate_id: "another-candidate".into(),
                    ..binding
                },
            ] {
                broken.binding_id = uuid::Uuid::new_v4().to_string();
                sandbox
                    .db
                    .with_client(|conn| {
                        conn.execute("DELETE FROM login", &[]).unwrap();
                        upsert_active_node_binding_conn(conn, &broken)
                    })
                    .unwrap();
                assert_eq!(
                    create_test_login(&sandbox.db, &[member.clone()]).status(),
                    StatusCode::OK
                );
                assert_eq!(
                    sandbox
                        .db
                        .with_client(|conn| Ok(conn
                            .query_one("SELECT COUNT(*) FROM login", &[])
                            .unwrap()
                            .get::<_, i64>(0)))
                        .unwrap(),
                    1
                );
            }
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn first_binding_login_remains_available_and_failed_storage_returns_no_qr() {
            use axum::http::StatusCode;
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let member = login_membership("ZS001-FRG07-249474503-2026");
            assert_eq!(
                create_test_login(&sandbox.db, &[]).status(),
                StatusCode::FORBIDDEN
            );
            assert_eq!(
                create_test_login(&sandbox.db, &[member.clone()]).status(),
                StatusCode::OK
            );
            let mut representative = member.clone();
            representative.role_code = "LR".into();
            let challenge = login_response_body(create_test_login(
                &sandbox.db, &[member.clone(), representative],
            ));
            let candidates = challenge["data"]["candidates"].as_array().unwrap();
            assert_eq!(candidates.len(), 1);
            assert_eq!(candidates[0]["cid"], member.cid_number);
            assert_eq!(candidates[0]["kind"], "institution");
            assert!(candidates[0].get("roleCode").is_none());
            assert!(sandbox
                .db
                .with_client(get_active_node_binding_conn)
                .unwrap()
                .is_none());
            assert_eq!(
                sandbox
                    .db
                    .with_client(|conn| Ok(conn
                        .query_one("SELECT COUNT(*) FROM session", &[])
                        .unwrap()
                        .get::<_, i64>(0)))
                    .unwrap(),
                0
            );
            sandbox.db.with_client(|conn| {
                conn.batch_execute("DELETE FROM login; ALTER TABLE login ADD CONSTRAINT reject_login_test CHECK(false)").unwrap();
                Ok(())
            }).unwrap();
            let response = create_test_login(&sandbox.db, &[member]);
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
            assert!(login_response_body(response).get("data").is_none());
            assert_eq!(
                sandbox
                    .db
                    .with_client(|conn| Ok(conn
                        .query_one("SELECT COUNT(*) FROM login", &[])
                        .unwrap()
                        .get::<_, i64>(0)))
                    .unwrap(),
                0
            );
            sandbox
                .db
                .with_client(|conn| {
                    conn.batch_execute(
                        "ALTER TABLE login DROP CONSTRAINT reject_login_test; DROP TABLE binding",
                    )
                    .unwrap();
                    Ok(())
                })
                .unwrap();
            let response = create_test_login(
                &sandbox.db,
                &[login_membership("ZS001-FRG07-249474503-2026")],
            );
            assert_eq!(response.status(), StatusCode::OK);
            assert!(login_response_body(response)["data"]["challengeId"].is_string());
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn login_waits_for_host_lock_without_treating_host_as_authorization() {
            use axum::http::StatusCode;
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let member = login_membership("ZS001-FRG07-249474503-2026");
            sandbox
                .db
                .with_client(|conn| upsert_active_node_binding_conn(conn, &login_binding(&member)))
                .unwrap();
            sandbox
                .db
                .with_client(|conn| {
                    let mut tx = conn.transaction().unwrap();
                    lock_node_binding_conn(&mut tx)?;
                    let barrier = std::sync::Barrier::new(2);
                    std::thread::scope(|scope| {
                        let (sender, receiver) = std::sync::mpsc::channel();
                        let barrier_ref = &barrier;
                        let db = sandbox.db.clone();
                        let worker = scope.spawn(move || {
                            barrier_ref.wait();
                            sender
                                .send(create_test_login(&db, &[member]).status())
                                .unwrap();
                        });
                        barrier.wait();
                        // 持有锁时不得提前生成或返回挑战；随后切换到该账户不属于的机构。 / Do not generate or return challenges in advance when holding a lock; then switch to an institution that does not belong to the account.
                        assert!(matches!(
                            receiver.recv_timeout(std::time::Duration::from_millis(150)),
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                        ));
                        let changed = login_membership("ZS001-FRG07-249474504-2026");
                        upsert_active_node_binding_conn(&mut tx, &login_binding(&changed))?;
                        tx.commit().unwrap();
                        assert_eq!(
                            receiver
                                .recv_timeout(std::time::Duration::from_secs(5))
                                .unwrap(),
                            StatusCode::OK
                        );
                        worker.join().unwrap();
                        Ok(())
                    })
                })
                .unwrap();
            assert_eq!(
                sandbox
                    .db
                    .with_client(|conn| Ok(conn
                        .query_one("SELECT COUNT(*) FROM login", &[])
                        .unwrap()
                        .get::<_, i64>(0)))
                    .unwrap(),
                1
            );
        }

        #[test]
        fn person_institution_and_binding_are_mandatory_session_fields() {
            let now = Utc::now().timestamp_millis();
            let raw = serde_json::json!({"walletEpoch":"1","personCid":crate::testing::person_cid(),"accountId":format!("0x{}","11".repeat(32)),"institutionCode":"FRG","institutionCidNumber":"original","adminLevel":null,"familyName":"","givenName":"","shortName":null,"capabilities":crate::modules::capability::EMPTY,"workspace":{"workspace_kind":"registry","workspace_title":"fixture","workspace_sections":[],"workspace_modules":[]},"setupRequired":false,"expiresAt":now+60000,"lastActiveAt":now});
            assert!(serde_json::from_value::<AdminSession>(raw.clone()).is_ok());
            for field in ["personCid", "institutionCidNumber", "walletEpoch"] {
                let mut missing = raw.clone();
                missing.as_object_mut().unwrap().remove(field);
                assert!(serde_json::from_value::<AdminSession>(missing).is_err());
            }
            let mut retired = raw;
            retired["walletRevision"] = "0".into();
            assert!(serde_json::from_value::<AdminSession>(retired).is_err());
        }

        #[tokio::test]
        #[ignore = "使用独立onpsql_test数据库和显式权威快照验证真实Router"]
        async fn protected_http_rejects_changed_binding_and_refreshes_roles() {
            use tower::ServiceExt;
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (state, _, session) = crate::testing::session_fixture(&sandbox.db, false);
            let official_role = entitybase::roles::FEDERAL_REGISTRY_COMMISSIONER.role_code;
            let mut current = sandbox.db.role_snapshot.lock().unwrap().clone().unwrap();
            current.roles[0] = crate::authentication::login::AdminRole {
                code: official_role.into(), province: None, city: None, town: None,
            };
            *sandbox.db.role_snapshot.lock().unwrap() = Some(current.clone());
            for permission in sandbox.db.role_permissions.lock().unwrap().iter_mut() {
                if permission.business_action_id.module_tag == b"ins-reg" {
                    permission.role_subject.role_code = official_role.as_bytes().to_vec();
                }
            }
            let institution = session.institution_cid_number.clone();
            sandbox.db.with_client(move |conn| {
                conn.execute(
                    "INSERT INTO subject(cid_number,record_kind,province_code,full_name,short_name,created_at,updated_at)
                     VALUES($1,'PUBLIC','ZS','测试机构全称','当前简称',now(),now()),
                           ('unrelated-institution','PUBLIC','ZS','其他机构全称','其他简称',now(),now())",
                    &[&institution],
                ).map(|_| ()).map_err(|error| error.to_string())
            }).unwrap();
            let app = crate::build_routes(state.clone());
            let call = |token: &str| {
                axum::http::Request::builder()
                    .uri("/api/node/auth/check")
                    .header("authorization", format!("Bearer {token}"))
                    .body(axum::body::Body::empty())
                    .unwrap()
            };
            let verified = app.clone().oneshot(call(&session.token)).await.unwrap();
            assert_eq!(verified.status(), axum::http::StatusCode::OK);
            assert_eq!(verified.headers()[axum::http::header::CACHE_CONTROL], "no-store");
            let profile: serde_json::Value = serde_json::from_slice(
                &axum::body::to_bytes(verified.into_body(), 4096).await.unwrap(),
            ).unwrap();
            assert_eq!(profile["data"]["shortName"], "当前简称");
            assert_eq!(profile["data"]["familyName"], "");
            assert_eq!(profile["data"]["givenName"], "");
            assert_eq!(profile["data"]["occupyRoles"], serde_json::json!([]));
            let original = current;

            for mutation in ["version", "wallet", "institution", "last-role"] {
                let mut actual = original.clone();
                match mutation {
                    "version" => actual.wallet_epoch = "2".into(),
                    "wallet" => actual.account_id = format!("0x{}", "22".repeat(32)),
                    "last-role" => actual.roles.clear(),
                    _ => actual.institution_cid_number = "another-institution".into(),
                }
                *sandbox.db.role_snapshot.lock().unwrap() = Some(actual);
                assert_eq!(
                    app.clone()
                        .oneshot(call(&session.token))
                        .await
                        .unwrap()
                        .status(),
                    axum::http::StatusCode::UNAUTHORIZED,
                    "{mutation}"
                );
            }
            let mut changed = original.clone();
            changed.roles.push(crate::authentication::login::AdminRole {
                code: "LR".into(), province: None, city: None, town: None,
            });
            *sandbox.db.role_snapshot.lock().unwrap() = Some(changed.clone());
            sandbox.db.role_permissions.lock().unwrap().push(entitybase::RoleBusinessPermission {
                role_subject: entitybase::RoleSubject {
                    cid_number: session.institution_cid_number.as_bytes().to_vec(),
                    role_code: b"LR".to_vec(),
                },
                business_action_id: entitybase::BusinessActionId {
                    module_tag: b"pub-mgmt".to_vec(), action_code: 99,
                },
                operation: entitybase::RolePermissionOperation::Propose,
            });
            let legal = crate::authentication::login::select_permission_role(
                &state, &session.context(), Some(b"pub-mgmt"), Some(99), None,
            ).await.unwrap();
            assert_eq!(legal.role().unwrap().code, "LR");
            let registration = crate::authentication::login::select_permission_role(
                &state, &session.context(), Some(b"ins-reg"), Some(0), None,
            ).await.unwrap();
            assert_eq!(registration.role().unwrap().code, official_role);
            assert!(crate::authentication::login::select_permission_role(
                &state, &session.context(), Some(b"ins-reg"), Some(0), Some("LR"),
            ).await.is_err());
            let response = app.clone().oneshot(call(&session.token)).await.unwrap();
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            let response: serde_json::Value = serde_json::from_slice(
                &axum::body::to_bytes(response.into_body(), 4096).await.unwrap(),
            ).unwrap();
            assert_eq!(response["data"]["roleCodes"].as_array().unwrap().len(), 2);
            changed.roles.retain(|role| role.code == "LR");
            *sandbox.db.role_snapshot.lock().unwrap() = Some(changed);
            assert_eq!(app.clone().oneshot(call(&session.token)).await.unwrap().status(), axum::http::StatusCode::OK);

            let mut current = session.clone();
            current.token = "returned-wallet-session".into();
            current.wallet_epoch = "2".into();
            *sandbox.db.role_snapshot.lock().unwrap() = Some(current.context().with_roles(original.roles));
            sandbox
                .db
                .with_client(|conn| insert_admin_session_conn(conn, &current))
                .unwrap();
            assert_eq!(
                app.oneshot(call(&current.token)).await.unwrap().status(),
                axum::http::StatusCode::OK
            );
        }
    };

    (authentication_security_model) => {
        // 敏感动作必须保留完整人员绑定、机构和所选岗位；旧形状不能恢复。 / Sensitive actions must retain the complete personnel binding, institution and selected position; the old shape cannot be restored.
        use super::*;
        #[test]
        fn challenge_requires_each_identity_and_role_field() {
            let now = Utc::now();
            let challenge = AdminActionChallenge {
                action_id: "action-1".into(),
                action_type: "INSTITUTION_CREATE_ACCOUNT".into(),
                actor_account_id: format!("0x{}", "11".repeat(32)),
                person_cid: crate::testing::person_cid(),
                role_code: "R1".into(),
                wallet_epoch: "1".into(),
                actor_institution_code: "FRG".into(),
                actor_cid_number: "institution".into(),
                actor_province_name: "广东省".into(),
                actor_city_name: None,
                auth_type: AdminOperationAuth::PasskeyColdSign,
                target: "target".into(),
                payload_text: "{}".into(),
                payload_hash: "0xaa".into(),
                before_hash: "0xbb".into(),
                after_hash: "0xcc".into(),
                request_payload: serde_json::json!({}),
                issued_at: now,
                expires_at: now,
                consumed: false,
            };
            let value = serde_json::to_value(challenge).unwrap();
            assert!(serde_json::from_value::<AdminActionChallenge>(value.clone()).is_ok());
            for field in ["personCid", "roleCode", "walletEpoch", "actorCidNumber"] {
                let mut invalid = value.clone();
                invalid.as_object_mut().unwrap().remove(field);
                assert!(
                    serde_json::from_value::<AdminActionChallenge>(invalid).is_err(),
                    "{field}"
                );
            }
        }
    };

    (wallet_checkpoint) => {
        use onpsql::db::SqlConnection;
        use super::*;

        #[tokio::test]
        #[ignore = "由控制台为机构会话提供隔离 PostgreSQL"]
        async fn institutional_wallet_checkpoint_rotates_epoch_on_hidden_rebinding() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let db = &sandbox.db;
            let cid = crate::testing::person_cid();
            let genesis = [19; 32];
            let from = (1, [1; 32]);
            let unchanged = |_, _| std::future::ready(Ok(false));
            let epoch = observe_at(db, genesis, from, &cid, None, unchanged).await.unwrap().unwrap();
            let token_hash = "42".repeat(32);
            let payload = serde_json::json!({"accountId":format!("0x{}", "11".repeat(32)),
                "personCid":cid,"institutionCode":"CREG","institutionCidNumber":"NX013-CREGN-937676656-2026",
                "walletEpoch":epoch,"expiresAt":2_000_000_000_000i64,"lastActiveAt":1});
            db.with_client(|conn| conn.write_rows(
                onpsql::db::sql::auth::INSTITUTIONAL_WALLET_CHECKPOINT_ROTATES_EPOCH_ON_HIDDEN_REBINDING_INSERT, &[&token_hash,&payload],
            ).map_err(|error| error.to_string())).unwrap();
            let old = Some(epoch.as_str());
            assert_eq!(
                observe_at(db, genesis, (2, [2; 32]), &cid, old, unchanged).await.unwrap(),
                Some(epoch.clone()),
            );
            let history_unavailable = |_, _| std::future::ready(Err("historical block unavailable".into()));
            assert!(observe_at(db, genesis, (4, [4; 32]), &cid, old, history_unavailable).await.is_err());
            let has_token = || db.with_client(|conn| conn.read_one(
                onpsql::db::sql::auth::INSTITUTIONAL_WALLET_CHECKPOINT_ROTATES_EPOCH_ON_HIDDEN_REBINDING_SELECT, &[&token_hash],
            ).map(|row| row.get::<_, bool>(0)).map_err(|error| error.to_string())).unwrap();
            assert!(has_token());
            let rebound_and_restored = |height, hash| {
                assert_eq!((height, hash), (2, [2; 32]));
                std::future::ready(Ok(true))
            };
            assert_eq!(
                observe_at(db, genesis, (4, [4; 32]), &cid, old, rebound_and_restored).await.unwrap(),
                None,
            );
            assert!(!has_token());
            assert_eq!(observe_at(db, genesis, (4, [4; 32]), &cid, old, unchanged).await.unwrap(), None);
            let fresh = observe_at(db, genesis, (4, [4; 32]), &cid, None, unchanged).await.unwrap().unwrap();
            assert_ne!(fresh, epoch);
            assert!(observe_at(db, [20; 32], (4, [4; 32]), &cid, Some(&fresh), unchanged).await.unwrap().is_none());
        }
    };

    (login_errors) => {
        use super::*;

        #[test]
        #[ignore = "需要独占 PostgreSQL 19.0 和已配置证书的本机回环 WSS，只读最终块"]
        fn private_login_projects_own_subject_and_enables_workspace_reads() {
            // 调试构建同时轮询两次真实登录及路由，请求 Future 需要独立的测试线程栈。
            std::thread::Builder::new().stack_size(16 * 1024 * 1024)
                .spawn(verify_private_login_projection).expect("启动私权登录回归线程")
                .join().expect("私权登录回归失败");
        }

        fn verify_private_login_projection() {
            use axum::{body::{to_bytes, Body}, http::Request};
            use onpsql::{institution::Application, Cluster, Store};
            use std::{net::{Ipv4Addr, TcpListener}, path::PathBuf, sync::Arc};
            use tower::ServiceExt;

            struct Scratch(PathBuf);
            impl Drop for Scratch {
                fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
            }

            let chain_url = reqwest::Url::parse(&crate::chain_url::chain_ws_url().expect("缺少只读本机 WSS 测试入口")).unwrap();
            assert_eq!(chain_url.scheme(), "wss");
            assert_eq!(chain_url.host_str(), Some("127.0.0.1"));
            assert!(std::env::var_os("ONCHAIN_LOCAL_RPC_CERTIFICATE").is_some());
            let bin = PathBuf::from(std::env::var_os("ONPSQL_TEST_PG_BIN").expect("塔塔控制台交付 PostgreSQL"));
            let scratch = Scratch(std::env::temp_dir().canonicalize().unwrap().join(format!("private-projection-{}", Uuid::new_v4().as_simple())));
            std::fs::create_dir(&scratch.0).unwrap();
            let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
            let cluster = Cluster::start(onpsql::db::embedded::Config { bin, data: scratch.0.join("pgdata"), archive: None, port }).unwrap();
            let store = Store::open(&cluster.maintenance_url()).unwrap();
            let db = Db::from_pool(store.clone()).unwrap();
            let cid = genesis::genesis::CITIZENCHAIN_FOUNDATION.cid_number;
            let pool = store.subject(cid, Application::Private).unwrap();
            let registry = store.subject(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID, Application::Registry).unwrap();
            assert_eq!(pool.with_client(|conn| conn.query_one("SHOW server_version_num", &[])
                .map(|row| row.get::<_, String>(0)).map_err(|error| error.to_string())).unwrap(), "190000");

            let state = AppState {
                db, rate_limiter: Arc::new(crate::LocalRateLimiter::new()),
                modules: Arc::new(crate::modules::ModuleCatalog::new(None)),
            };
            let inspect = |conn: &mut postgres::Client| {
                Ok((repo::get_active_node_binding_conn(conn)?, Db::get_institution_with_accounts_conn(conn, cid)?.map(|(row, _)| row)))
            };
            assert!(pool.with_client(inspect).unwrap().0.is_none());
            assert!(pool.with_client(inspect).unwrap().1.is_none());
            // 隔离库主动拒绝 PRIVATE 行，确认登录事务不会留下单独提交的绑定。
            pool.with_client(|conn| conn.batch_execute("ALTER TABLE subject ADD CONSTRAINT fixture_reject_private CHECK (record_kind <> 'PRIVATE')")
                .map_err(|error| error.to_string())).unwrap();

            tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(async {
                let chain = chain_runtime::institution_lookup(cid).await.unwrap().unwrap();
                let representative = chain.legal_representative.unwrap();
                let person_cid = String::from_utf8(representative.cid_number).unwrap();
                let account = format!("0x{}", hex::encode(representative.account_id.unwrap()));
                // 从已验签的登录入口继续，链上只核验实际钱包和任职，数据库仅为独占实例。
                let login = || async {
                    state.db.institution(cid, issue_session_after_onchain_gate(&state, &account, cid, Utc::now(), true, None))
                        .await.map_err(GateError::Db)?
                };
                assert!(matches!(login().await, Err(GateError::Db(_))));
                let (binding, projection) = pool.with_client(inspect).unwrap();
                assert!(binding.is_none() && projection.is_none());
                pool.with_client(|conn| conn.batch_execute("ALTER TABLE subject DROP CONSTRAINT fixture_reject_private")
                    .map_err(|error| error.to_string())).unwrap();

                match login().await {
                    Ok(GateOutcome::Session { .. }) => {},
                    Err(GateError::Db(error)) => panic!("首次私权登录写入失败：{error}"),
                    Err(error) => panic!("首次私权登录失败：HTTP {}", gate_error_response(error).status()),
                    _ => panic!("首次私权登录未签发会话"),
                }
                let (binding, projection) = pool.with_client(inspect).unwrap();
                let original_binding = binding.unwrap().binding_id;
                let original = projection.unwrap();
                assert_eq!(original.cid_number, cid);
                assert_eq!(original.institution_code, "SFGY");
                assert_eq!(original.category, crate::cid::InstitutionCategory::PrivateInstitution);
                assert!(original.legal_representative.is_some());

                // 模拟已有档案的原创建时间，再登录不得覆盖；随后只在隔离库制造缺行。
                pool.with_client(|conn| {
                    conn.execute("UPDATE subject SET created_at = '2000-01-01 00:00:00+00' WHERE cid_number=$1", &[&cid])
                        .map(|_| ()).map_err(|error| error.to_string())
                }).unwrap();
                let saved_at = pool.with_client(inspect).unwrap().1.unwrap().created_at;
                assert!(matches!(login().await, Ok(GateOutcome::Session { .. })));
                assert_eq!(pool.with_client(inspect).unwrap().1.unwrap().created_at, saved_at);
                pool.with_client(|conn| conn.execute("DELETE FROM subject WHERE cid_number=$1", &[&cid])
                    .map(|_| ()).map_err(|error| error.to_string())).unwrap();
                let (left, right) = tokio::join!(login(), login());
                assert!(matches!(right, Ok(GateOutcome::Session { .. })));
                let Ok(GateOutcome::Session { access_token, .. }) = left else { panic!("已有绑定重新登录失败") };
                let (binding, projection) = pool.with_client(inspect).unwrap();
                assert_eq!(binding.unwrap().binding_id, original_binding);
                assert_eq!(projection.unwrap().full_name, original.full_name);
                pool.with_client(|conn| {
                    assert_eq!(conn.query_one("SELECT count(*) FROM subject WHERE cid_number=$1", &[&cid]).unwrap().get::<_, i64>(0), 1);
                    // 用隔离夹具模拟设置完成，下面四个 GET 走实际会话及链上读接口。
                    let session = repo::get_admin_session_conn(conn, &access_token)?.expect("测试会话缺失");
                    repo::complete_passkey_setup_conn(conn, &session.context())
                }).unwrap();
                assert!(registry.with_client(|conn| Db::get_institution_with_accounts_conn(conn, cid)).unwrap().is_none());

                use crate::InstitutionOperation::*;
                let endpoints = [
                    ("/api/node/institutions/own", Own, "institution"),
                    ("/api/node/institutions/{cid_number}/governance", Governance, "roles"),
                    ("/api/node/institutions/{cid_number}/funds", Funds, "accounts"),
                    ("/api/node/institutions/{cid_number}/funds/proposals", FundsProposals, "items"),
                ];
                let person_lookup = "/api/node/institutions/{cid_number}/appointment/person";
                let router = endpoints.iter().fold(axum::Router::new(), |router, (path, operation, _)|
                    router.route(path, crate::institution_operation(*operation)))
                    .route(person_lookup, crate::institution_operation(AppointmentPerson));
                let router = crate::application_routes(crate::institution_routes(router, state.clone()), state.clone(), crate::ApplicationAudience::Private);
                for (path, _, field) in endpoints {
                    let uri = path.replace("{cid_number}", cid);
                    let response = router.clone().oneshot(Request::builder().uri(uri)
                        .header("origin", crate::PRIVATE_APPLICATION_ORIGIN)
                        .header("authorization", format!("Bearer {access_token}"))
                        .body(Body::empty()).unwrap()).await.unwrap();
                    let status = response.status();
                    let payload: serde_json::Value = serde_json::from_slice(&to_bytes(response.into_body(), 1_048_576).await.unwrap()).unwrap();
                    assert_eq!(status.as_u16(), 200, "{path}: {:?}", payload.get("message"));
                    assert_eq!(payload["code"], 0, "{path}");
                    assert!(payload["data"].get(field).is_some(), "{path} 缺少 {field}");
                    if field == "institution" {
                        assert_eq!(payload["data"][field]["cidNumber"], cid);
                    } else {
                        assert!(payload["data"][field].is_array(), "{path}");
                    }
                    println!("{path}: HTTP 200");
                }
                let foreign = format!("/api/node/institutions/{}/governance",
                    genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID);
                let response = router.clone().oneshot(Request::builder().uri(foreign)
                    .header("origin", crate::PRIVATE_APPLICATION_ORIGIN)
                    .header("authorization", format!("Bearer {access_token}"))
                    .body(Body::empty()).unwrap()).await.unwrap();
                assert_eq!(response.status().as_u16(), 403);
                let own = person_lookup.replace("{cid_number}", cid);
                let uri = format!("{own}?purpose=assignment&roleCode=LR&wallet={account}");
                let response = router.clone().oneshot(Request::builder().uri(uri)
                    .header("origin", crate::PRIVATE_APPLICATION_ORIGIN)
                    .header("authorization", format!("Bearer {access_token}"))
                    .body(Body::empty()).unwrap()).await.unwrap();
                let status = response.status();
                let payload: serde_json::Value = serde_json::from_slice(&to_bytes(response.into_body(), 1_048_576).await.unwrap()).unwrap();
                assert_eq!(status.as_u16(), 200, "{:?}", payload.get("message"));
                assert_eq!(payload["data"]["personCid"].as_str(), Some(person_cid.as_str()));
                assert!(payload["data"]["familyName"].is_string() && payload["data"]["givenName"].is_string());
                let foreign = person_lookup.replace("{cid_number}", genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID);
                for uri in [
                    format!("{foreign}?purpose=configuration&personCid={person_cid}"),
                    format!("{foreign}?purpose=assignment&roleCode=LR&wallet={account}"),
                    format!("{own}?purpose=configuration&roleCode=LR&wallet={account}"),
                ] {
                    let response = router.clone().oneshot(Request::builder().uri(uri)
                        .header("origin", crate::PRIVATE_APPLICATION_ORIGIN)
                        .header("authorization", format!("Bearer {access_token}"))
                        .body(Body::empty()).unwrap()).await.unwrap();
                    assert_eq!(response.status().as_u16(), 403);
                }
            });
        }

        #[tokio::test]
        async fn membership_failures_keep_distinct_status_and_message() {
            use chain_runtime::MembershipError;
            let response = gate_error_response(GateError::ChainUnavailable("fixture".into()));
            assert_eq!(response.status(), axum::http::StatusCode::BAD_GATEWAY);
            let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["message"], "暂无法读取链上状态，请稍后重试");
            assert_eq!(body["errorCode"], "ONSTATE_LOGIN_CHAIN_UNAVAILABLE");
            // 错误响应金标只使用合成内部原因，不包含真实用户或数据库内容。
            for (error, status, code, message) in [
                (MembershipError::RuntimeUnsupported, 409, "ONSTATE_LOGIN_RUNTIME_UNSUPPORTED", "当前链上Runtime缺少任职索引，请升级Runtime"),
                (MembershipError::IndexPending, 503, "ONSTATE_LOGIN_INDEX_PENDING", "人员任职索引初始化中，请稍后重试"),
                (MembershipError::Query("fixture".into()), 502, "ONSTATE_LOGIN_MEMBERSHIP_UNAVAILABLE", "暂无法核验链上任职，请稍后重试"),
                (MembershipError::Local("fixture".into()), 503, "ONSTATE_LOGIN_LOCAL_ROLE_UNAVAILABLE", "暂无法读取本机任职，请稍后重试"),
            ] {
                let response = gate_error_response(GateError::Membership(error));
                assert_eq!(response.status().as_u16(), status);
                let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
                let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(body["errorCode"], code); assert_eq!(body["message"], message);
                assert!(body.get("data").is_none_or(|data| data.is_null()));
            }
        }
        #[tokio::test]
        async fn absent_identity_and_missing_assignment_have_distinct_errors() {
            let absent = require_memberships(None).err().unwrap();
            assert!(matches!(absent, GateError::NoUser));
            let response = gate_error_response(absent);
            assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
            let body = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["message"], "该二维码没有链上用户，请更换账户后重试。");
            assert_eq!(body["errorCode"], "ONSTATE_LOGIN_USER_NOT_ONCHAIN");
            let no_job = require_memberships(Some(Vec::new())).err().unwrap();
            assert!(matches!(no_job, GateError::NoAssignment));
            let response = gate_error_response(no_job);
            let body = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["message"], "该用户没有任职，请更换用户登录");
            assert_eq!(body["errorCode"], "ONSTATE_LOGIN_NO_ASSIGNMENT");
            let response = gate_error_response(GateError::BindingMismatch);
            let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["code"], 2003);
            assert_eq!(body["message"], "所选机构或模块与当前有效岗位不匹配，请重新选择机构");
        }
    };
}
