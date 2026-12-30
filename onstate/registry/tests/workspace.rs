// Regression tests, expanded in their original module scopes.

macro_rules! registry_workspace_tests {
    (module) => {
        // 验证注册局模块真实能力、工作台、路由及认证边界。 / Verify the real capability, workbench, routing and authentication boundaries of the registry module.

        use super::*;
        use nodeon::modules::model::ModuleBusiness;

        #[test]
        fn actual_module_preserves_owned_capabilities_and_workspaces() {
            nodeon::modules::test_support::assert_actual_module(&Module::default());
        }

        #[test]
        fn federal_registry_view_is_only_published_for_the_federal_workspace() {
            assert!(declaration("FRG").unwrap().0.view_federal_registry);
            assert!(!declaration("CREG").unwrap().0.view_federal_registry);
            assert!(declaration("CREG").unwrap().0.view_city_registry);
        }

        #[tokio::test]
        async fn actual_registry_module_rejects_frozen_role_after_revocation() {
            use codec::Encode;
            use nodeon::authentication::login::{AdminAuthContext, AdminRole};
            use nodeon::transactions::handler::test_support::chain_session_with_context;

            let registry = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
            let ctx = AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: nodeon::testing::person_cid(),
                roles: vec![AdminRole { code: "SYSTEM_ADINISTRATOR".into(), province: None, city: None, town: None }],
                account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: registry.into(),
                institution_code: "FRG".into(),
                admin_level: None,
                family_name: String::new(),
                given_name: String::new(),
                scope_province_name: None,
                scope_city_name: None,
                scope_town_name: None,
                short_name: None,
            };
            let module = std::sync::Arc::new(Module::default());
            let state = nodeon::testing::state_for(nodeon::Db::empty_for_route_test(), module.clone());
            let target = "NX013-CREGN-937676656-2026";
            let mut session = chain_session_with_context(serde_json::json!({
                "cid_number": target, "origin_role_code": "LR", "origin_institution_cid": registry,
            }));
            session.purpose = institutions::registration::information::PURPOSE_INSTITUTION_NAMES.into();
            session.call_data = vec![30, 1];
            session.call_data.extend((target.as_bytes(), [b"Valid name".as_slice(); 6], registry.as_bytes(), b"LR".as_slice()).encode());

            assert_eq!(module.recheck_submit(&state, &ctx, &session).await.unwrap_err().status(),
                axum::http::StatusCode::FORBIDDEN);
            session.context["submitted_tx_hash"] = serde_json::json!(format!("0x{}", "22".repeat(32)));
            session.context["submitted_block_hash"] = serde_json::json!(format!("0x{}", "33".repeat(32)));
            session.context["submitted_block_number"] = serde_json::json!(7);
            assert_eq!(module.recheck_submit(&state, &ctx, &session).await.unwrap_err().status(),
                axum::http::StatusCode::FORBIDDEN);
        }

        #[test]
        fn unknown_institution_never_gets_a_business_workspace() {
            assert!(declaration("").is_none());
            assert!(declaration("UNKNOWN").is_none());
            assert!(declaration("PMUL").is_none());
        }

        #[tokio::test]
        #[ignore = "需要独占的 PostgreSQL 测试库"]
        async fn trade_name_proof_recovery_after_binding_change_stays_in_the_original_registry() {
            use nodeon::authentication::{login::NodeInstitutionBinding, repo};
            use nodeon::transactions::handler::test_support::{
                chain_session_with_context, recover_session_with_finalized_fixture,
            };
            let sandbox = nodeon::institutions::IsolatedTestDb::new();
            let owner = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
            let other = "NX013-CREGN-937676656-2026";
            let state = nodeon::testing::state_for(sandbox.db.worker_database(owner, onpsql::institution::Application::Registry).unwrap(),
                Arc::new(Module::default()));
            let wrong_state = nodeon::testing::state_for(sandbox.db.worker_database(other, onpsql::institution::Application::Registry).unwrap(),
                Arc::new(Module::default()));
            let hash = format!("0x{}", "11".repeat(32));
            let mut session = chain_session_with_context(serde_json::json!({
                "submitted_tx_hash": hash, "submitted_block_hash": format!("0x{}", "22".repeat(32)),
                "submitted_block_number": 8, "origin_binding_id": "original",
                "origin_institution_cid": owner, "origin_institution_code": "FRG",
                "cid_number": "target", "trade_proof_id": "certificate",
            }));
            session.purpose = institutions::registration::PURPOSE.into();
            let bind = |binding_id: &str, cid: &str, code: &str| {
                sandbox.db.with_client(|conn| {
                    repo::upsert_active_node_binding_conn(conn, &NodeInstitutionBinding {
                        binding_id: binding_id.into(), candidate_id: binding_id.into(),
                        institution_code: code.into(), institution_cid_number: cid.into(),
                        bound_account_id: session.account_id.clone(), bound_at: chrono::Utc::now(),
                        status: "ACTIVE".into(),
                    })
                }).unwrap();
            };
            sandbox.db.with_client(|conn| {
                let digest = [0u8; 32];
                onpsql::institution::trade_proof::insert(conn, onpsql::institution::trade_proof::StagedProof {
                    id: "certificate", registry: owner, actor: &session.account_id, name: "商号",
                    digest: &digest, filename: "certificate.pdf", bytes: b"%PDF-test",
                }).map_err(|error| error.to_string())?;
                onpsql::institution::trade_proof::bind_trade_name_proof(
                    conn, "certificate", owner, &session.account_id, "target", digest,
                )?;
                for id in [&session.request_id[..], "other-request", "successful-request"] {
                    conn.execute("INSERT INTO signing(request_id,sign_purpose,account_id,call_data,nonce_value,signing_hash,context_json,expires_at)
                        VALUES($1,$2,$3,'',3,$4,$5,$6)",
                        &[&id,&session.purpose,&session.account_id,&session.signing_hash,&session.context,&session.expires_at])
                        .map_err(|error| error.to_string())?;
                }
                Ok(())
            }).unwrap();

            bind("original", owner, "FRG");
            assert!(recover_session_with_finalized_fixture(&state, &session.request_id, &hash, None).await.unwrap());
            bind("same-registry-rebound", owner, "FRG");
            assert!(recover_session_with_finalized_fixture(&state, &session.request_id, &hash, None).await.unwrap());
            sandbox.db.with_client(repo::deactivate_active_node_binding_conn).unwrap();
            assert!(recover_session_with_finalized_fixture(&state, &session.request_id, &hash, None).await.unwrap());
            bind("other-registry", other, "CREG");
            assert!(!recover_session_with_finalized_fixture(&wrong_state, &session.request_id, &hash, Some(false)).await.unwrap());
            assert!(recover_session_with_finalized_fixture(&state, &session.request_id, &hash, None).await.unwrap());
            assert_eq!(state.db.with_client(|conn| onpsql::institution::trade_proof::prune_trade_name_proofs(conn)
                .map_err(|error| error.to_string())).unwrap(), 0);

            assert!(recover_session_with_finalized_fixture(&state, "successful-request", &hash, Some(true)).await.unwrap());
            let saved = state.db.find_chain_sign_session("successful-request").unwrap().unwrap();
            assert_eq!(saved.context["finalized_tx_hash"], hash);
            assert!(saved.consumed_at.is_none());
            assert!(!recover_session_with_finalized_fixture(&state, "successful-request", &hash, Some(false)).await.unwrap());

            // 成功会话继续占用证书。单独删除测试夹具可验证另一笔未明会话也会保护同一证书。
            state.db.with_client(|conn| {
                conn.execute("DELETE FROM signing WHERE request_id='successful-request'", &[])
                    .map_err(|error| error.to_string())?;
                Ok(())
            }).unwrap();
            assert!(recover_session_with_finalized_fixture(&state, &session.request_id, &hash, Some(false)).await.unwrap());
            assert!(!recover_session_with_finalized_fixture(&state, &session.request_id, &hash, Some(false)).await.unwrap());
            assert_eq!(state.db.with_client(|conn| onpsql::institution::trade_proof::prune_trade_name_proofs(conn)
                .map_err(|error| error.to_string())).unwrap(), 0);
            assert!(recover_session_with_finalized_fixture(&state, "other-request", &hash, Some(false)).await.unwrap());
            for id in [&session.request_id[..], "other-request"] {
                assert!(state.db.find_chain_sign_session(id).unwrap().is_none());
            }
            assert_eq!(state.db.with_client(|conn| onpsql::institution::trade_proof::prune_trade_name_proofs(conn)
                .map_err(|error| error.to_string())).unwrap(), 0);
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
}


#[cfg(test)]
macro_rules! registry_document_tests {
    (citizen_docs) => {
        use onpsql::db::SqlConnection;
        use super::*;
        use axum::{Extension, Router, body::to_bytes, http::Request};
        use nodeon::{institutions::IsolatedTestDb, modules::model::ModuleBusiness};
        use tower::ServiceExt;

        #[tokio::test]
        #[ignore = "由控制台提供隔离 PostgreSQL 和临时文件目录"]
        async fn citizen_photo_round_trip() {
            let sandbox = IsolatedTestDb::new();
            let root = PathBuf::from(std::env::var_os("CITIZENCHAIN_WORK_DIR").unwrap())
                .join(Uuid::new_v4().to_string());
            std::fs::create_dir(&root).unwrap();
            let cid = nodeon::testing::person_for("CTZN", "registry-photo-fixture");
            let institution = format!(
                "GD001-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GD001CREG0000000012026", false),
            );
            let institution_for_db = institution.clone();
            let (_, city_name, _) = nodeon::cid::china::area_name_by_codes("GD", Some("001"), None).unwrap();
            let person = nodeon::testing::person_cid();
            let account = format!("0x{}", "51".repeat(32));
            let token = "registry-photo-fixture-session";
            let cid_for_db = cid.clone();
            let account_for_db = account.clone();
            sandbox.db.with_client(move |conn| {
                let now = Utc::now();
                let institution = institution_for_db.as_str();
                let binding = authentication::login::NodeInstitutionBinding {
                    binding_id: "photo-fixture-binding".into(),
                    candidate_id: "photo-fixture-candidate".into(),
                    institution_code: "CREG".into(),
                    institution_cid_number: institution.into(),
                    bound_account_id: account_for_db.clone(),
                    bound_at: now,
                    status: "ACTIVE".into(),
                };
                authentication::repo::upsert_active_node_binding_conn(conn, &binding)?;
                let expires = now + chrono::Duration::minutes(10);
                let session = serde_json::json!({
                    "walletEpoch":"1","personCid":person,"accountId":account_for_db,
                    "institutionCode":"CREG","institutionCidNumber":institution,"adminLevel":"CITY",
                    "familyName":"测","givenName":"试","capabilities":modules::capability::EMPTY,
                    "workspace":{"workspace_kind":"registry","workspace_title":"fixture",
                        "workspace_sections":[],"workspace_modules":[]},
                    "setupRequired":false,"expiresAt":expires.timestamp_millis(),
                    "lastActiveAt":now.timestamp_millis()
                });
                let token_hash = hex::encode(Sha256::digest(token.as_bytes()));
                conn.write_rows(nodeon::sql::registry_documents::CITIZEN_PHOTO_ROUND_TRIP_INSERT,
                    &[&token_hash, &session]).map_err(|e| e.to_string())?;
                for assertion in ["photo-upload", "photo-delete", "photo-write-failure"] {
                    conn.write_rows(
                        nodeon::sql::registry_documents::CITIZEN_PHOTO_ROUND_TRIP_INSERT_2,
                        &[&assertion,&person,&account_for_db,&institution,&expires],
                    ).map_err(|e| e.to_string())?;
                }
                conn.write_rows(
                    nodeon::sql::registry_documents::CITIZEN_PHOTO_ROUND_TRIP_INSERT_3,
                    &[&cid_for_db,&account_for_db],
                ).map_err(|e| e.to_string())?;
                Ok(())
            }).unwrap();

            // 调用实际登记的资料路由，隔离会话与断言代替外部链登录。 / Exercise the registered document routes with an isolated session and assertion in place of external chain login.
            let module = Arc::new(crate::module::Module::default());
            let mut router = Router::new();
            for route in module.routes().into_iter().filter(|route| {
                route.description.path.starts_with("/api/onstate/registry/citizens/{cid_number}/documents")
            }) {
                router = router.route(&route.description.path, route.handler);
            }
            let router = router.layer(Extension(root.clone()))
                .with_state(nodeon::testing::state_for(sandbox.db.clone(), module));
            use crate::citizens::chain_identity::TEST_CITIZEN_REGISTRAR;
            use nodeon::chain_identity::{FinalizedCidStatus, FinalizedCitizenIdentity};
            let snapshot = FinalizedCitizenIdentity {
                genesis_hash: [0; 32],
                finalized_block_hash: [0; 32],
                finalized_block_number: 1,
                chain_now_seconds: 0,
                cid_status: FinalizedCidStatus::Active,
                registrar_cid_number: Some(institution.as_bytes().to_vec()),
                commitment: None,
                residence_province_code: b"GD".to_vec(),
                residence_city_code: b"001".to_vec(),
                account_id: None,
                backups: None,
                identity_version: 0,
                supports_real_name: true,
                real_name: None,
                voting: None,
                candidate: None,
            };
            let context = authentication::login::AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: nodeon::testing::person_cid(),
                account_id: account,
                institution_cid_number: institution,
                institution_code: "CREG".into(),
                admin_level: Some("CITY".into()),
                roles: vec![authentication::login::AdminRole {
                    code: "CITY_REGISTRY_COMMISSIONER".into(),
                    province: Some("广东省".into()),
                    city: city_name.map(str::to_owned),
                    town: None,
                }],
                family_name: "测".into(),
                given_name: "试".into(),
                scope_province_name: Some("广东省".into()),
                scope_city_name: city_name.map(str::to_owned),
                scope_town_name: None,
                short_name: None,
            };
            let scenario = TEST_CITIZEN_REGISTRAR.scope((cid.clone(), snapshot.clone()), async {
                let path = format!("/api/onstate/registry/citizens/{cid}/documents");
                let photo = hex::decode(concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010804000000b51c0c02",
                    "0000000b4944415478da63fcff1f0003030200ee7e6cf70000000049454e44ae426082",
                )).unwrap();
                let upload = |field: &str, assertion: Option<&str>| {
                    let mut builder = Request::builder().method("POST").uri(&path)
                        .header("authorization", format!("Bearer {token}"))
                        .header("content-type", "multipart/form-data; boundary=photo-fixture");
                    if let Some(assertion) = assertion {
                        builder = builder.header("x-passkey-assertion", assertion);
                    }
                    let mut body = b"--photo-fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"photo.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
                    body.extend_from_slice(&photo);
                    body.extend_from_slice(format!(
                        "\r\n--photo-fixture\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n证件照片\r\n--photo-fixture--\r\n"
                    ).as_bytes());
                    builder.body(Body::from(body)).unwrap()
                };
                for (field, assertion, status) in [
                    ("documentType", Some("photo-upload"), StatusCode::BAD_REQUEST),
                    ("document_type", None, StatusCode::FORBIDDEN),
                ] {
                    let response = router.clone().oneshot(upload(field, assertion)).await.unwrap();
                    assert_eq!(response.status(), status);
                    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
                }
                let response = router.clone().oneshot(upload("document_type", Some("photo-upload"))).await.unwrap();
                let status = response.status();
                let uploaded: serde_json::Value = serde_json::from_slice(
                    &to_bytes(response.into_body(), 16_384).await.unwrap(),
                ).unwrap();
                assert_eq!(status, StatusCode::OK, "{uploaded}");
                let id = uploaded["data"]["id"].as_u64().unwrap();
                assert_eq!(uploaded["data"]["documentType"], "证件照片");
                assert_eq!(uploaded["data"]["fileName"], "photo.png");
                assert_eq!(uploaded["data"]["fileHash"], format!("0x{}", hex::encode(Sha256::digest(&photo))));
                let stored = sandbox.db.get_citizen_document("GD", &cid, id).unwrap().unwrap();
                let photo_path = std::path::Path::new(&stored.file_path);
                assert_eq!(photo_path.parent().unwrap(), root.join("citizen-documents").join(&cid));
                assert_eq!(std::fs::read(photo_path).unwrap(), photo);
                assert_eq!(router.clone().oneshot(upload("document_type", Some("photo-upload")))
                    .await.unwrap().status(), StatusCode::FORBIDDEN);

                let request = |method: &str, uri: &str, assertion: Option<&str>| {
                    let mut builder = Request::builder().method(method).uri(uri)
                        .header("authorization", format!("Bearer {token}"));
                    if let Some(assertion) = assertion {
                        builder = builder.header("x-passkey-assertion", assertion);
                    }
                    builder.body(Body::empty()).unwrap()
                };
                let mut foreign = snapshot.clone();
                foreign.registrar_cid_number = Some(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes().to_vec());
                let denied = TEST_CITIZEN_REGISTRAR.scope(
                    (cid.clone(), foreign),
                    router.clone().oneshot(request("GET", &path, None)),
                ).await.unwrap();
                assert_eq!(denied.status(), StatusCode::FORBIDDEN);
                let response = router.clone().oneshot(request("GET", &path, None)).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let listing: serde_json::Value = serde_json::from_slice(
                    &to_bytes(response.into_body(), 16_384).await.unwrap(),
                ).unwrap();
                let documents = listing["data"].as_array().unwrap();
                assert_eq!(documents.len(), 1);
                for field in ["id", "documentType", "fileName", "fileSize", "fileHash"] {
                    assert_eq!(documents[0][field], uploaded["data"][field]);
                }
                let download = format!("{path}/{id}/download");
                let response = router.clone().oneshot(request("GET", &download, None)).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                assert_eq!(to_bytes(response.into_body(), 4096).await.unwrap().as_ref(), photo.as_slice());

                let file = format!("{path}/{id}");
                let response = router.clone().oneshot(request("DELETE", &file, Some("photo-delete"))).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                assert!(!photo_path.exists());
                assert!(sandbox.db.list_citizen_documents("GD", &cid).unwrap().is_empty());
                assert_eq!(router.clone().oneshot(request("GET", &download, None))
                    .await.unwrap().status(), StatusCode::NOT_FOUND);

                sandbox.db.with_client(|conn| {
                    conn.execute_batch(nodeon::sql::registry_documents::CITIZEN_PHOTO_ROUND_TRIP_ALTER)
                        .map_err(|e| e.to_string())
                }).unwrap();
                let response = router.oneshot(upload("document_type", Some("photo-write-failure"))).await.unwrap();
                assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
                assert!(std::fs::read_dir(photo_path.parent().unwrap()).unwrap().next().is_none());
                assert!(sandbox.db.list_citizen_documents("GD", &cid).unwrap().is_empty());
                std::fs::remove_dir_all(root).unwrap();
            });
            authentication::login::with_test_admin(token, context, scenario).await;
        }
    };

    (document_types) => {
        #[cfg(test)]
        #[test]
        fn real_name_documents_depend_on_person_type_and_age() {
            assert_eq!(required_real_name_documents(false, false), ["护照相片", "出生证明"]);
            assert_eq!(required_real_name_documents(false, true), ["护照相片", "监护人护照"]);
            assert_eq!(required_real_name_documents(true, false), ["证件照片"]);
            assert_eq!(required_real_name_documents(true, true), ["证件照片"]);
        }
    };

    (institution_docs) => {
        // 机构档案上传的文件大小和 multipart 边界。

        use nodeon::{MAX_FILE_BYTES, MAX_REQUEST_BYTES, upload_body_limit, valid_file_size};

        #[test]
        fn file_limit_accepts_large_files_and_rejects_empty_or_oversize() {
            assert!(!valid_file_size(0));
            assert!(valid_file_size(2 * 1024 * 1024 + 1));
            assert!(valid_file_size(MAX_FILE_BYTES));
            assert!(!valid_file_size(MAX_FILE_BYTES + 1));
            assert!(MAX_REQUEST_BYTES > MAX_FILE_BYTES);
        }
        #[tokio::test]
        async fn multipart_accepts_large_boundary_and_rejects_oversize_or_broken_stream() {
            use axum::{
                extract::Multipart,
                http::{Request, StatusCode},
                routing::post,
                Router,
            };
            use tower::ServiceExt;
            async fn receive(mut body: Multipart) -> StatusCode {
                loop {
                    let field = match body.next_field().await {
                        Ok(Some(field)) => field,
                        Ok(None) => return StatusCode::OK,
                        Err(error) => return error.status(),
                    };
                    let bytes = match field.bytes().await {
                        Ok(bytes) => bytes,
                        Err(error) => return error.status(),
                    };
                    if !valid_file_size(bytes.len()) {
                        return StatusCode::PAYLOAD_TOO_LARGE;
                    }
                }
            }
            for (size, complete, expected) in [
                (2 * 1024 * 1024 + 1, true, StatusCode::OK),
                (MAX_FILE_BYTES, true, StatusCode::OK),
                (MAX_FILE_BYTES + 1, true, StatusCode::PAYLOAD_TOO_LARGE),
                (MAX_REQUEST_BYTES + 1, true, StatusCode::PAYLOAD_TOO_LARGE),
                (100, false, StatusCode::BAD_REQUEST),
            ] {
                let mut body = b"--boundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sample.bin\"\r\n\r\n".to_vec();
                body.resize(body.len() + size, b'x');
                if complete {
                    body.extend_from_slice(b"\r\n--boundary--\r\n");
                }
                let router = Router::new()
                    .route("/upload", post(receive))
                    .layer(upload_body_limit());
                let response = router
                    .oneshot(
                        Request::builder()
                            .uri("/upload")
                            .method("POST")
                            .header("content-type", "multipart/form-data; boundary=boundary")
                            .body(axum::body::Body::from(body))
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    response.status(),
                    expected,
                    "size={size} complete={complete}"
                );
            }
        }
    };
}


#[cfg(test)]
macro_rules! registry_address_tests {
    (address) => {
        use super::*;

        #[tokio::test]
        async fn https_replica_rebuilds_after_gap_and_center_rollback() {
            use axum::{
                routing::{get, post},
                Router,
            };
            use axum_server::tls_rustls::RustlsConfig;
            use std::{
                net::TcpListener,
                sync::{Arc, Mutex},
            };

            struct Fixture(PathBuf);
            impl Drop for Fixture {
                fn drop(&mut self) {
                    let _ = std::fs::remove_dir_all(&self.0);
                }
            }
            let fixture = Fixture(
                std::env::temp_dir()
                    .canonicalize()
                    .unwrap()
                    .join(uuid::Uuid::new_v4().to_string()),
            );
            std::fs::create_dir(&fixture.0).unwrap();
            let city = city();
            let mut center = database();
            for code in [1, 2] {
                commit(&mut center, record(&city, code), None, true).unwrap();
            }
            let center = Arc::new(Mutex::new(center));
            let valid = format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
            let (feed_db, feed_token) = (center.clone(), valid.clone());
            let (snapshot_db, snapshot_token) = (center.clone(), valid.clone());
            let write_db = center.clone();
            let write_city = city.key().unwrap();
            let write_token = format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
            let server_write_token = write_token.clone();
            let router = Router::new()
                .route(
                    "/api/onstate/registry/address/changes",
                    get(move |headers: HeaderMap, Query(query): Query<FeedQuery>| {
                        let (db, secret) = (feed_db.clone(), feed_token.clone());
                        async move {
                            if !token(&headers, &secret) {
                                return Err(Error::forbidden());
                            }
                            query.city.key()?;
                            feed(&db.lock().unwrap(), query.after).map(Json)
                        }
                    }),
                )
                .route(
                    "/api/onstate/registry/address/snapshot",
                    get(move |headers: HeaderMap, Query(query): Query<City>| {
                        let (db, secret) = (snapshot_db.clone(), snapshot_token.clone());
                        async move {
                            if !token(&headers, &secret) {
                                return Err(Error::forbidden());
                            }
                            query.key()?;
                            snapshot(&db.lock().unwrap()).map(Json)
                        }
                    }),
                )
                .route(
                    "/api/onstate/registry/address/replicas/edit",
                    post(move |headers: HeaderMap, Json(edit): Json<Edit>| {
                        let (db, city, secret) = (
                            write_db.clone(),
                            write_city.clone(),
                            server_write_token.clone(),
                        );
                        async move {
                            if !token(&headers, &secret) || edit.city.key()? != city {
                                return Err(Error::forbidden());
                            }
                            validate_edit(&edit)?;
                            commit(
                                &mut db.lock().unwrap(),
                                edit.change,
                                Some(edit.request_id),
                                true,
                            )
                            .map(Json)
                        }
                    }),
                );
            let _ = rustls::crypto::ring::default_provider().install_default();
            let ca_key = rcgen::KeyPair::generate().unwrap();
            let mut ca_params = rcgen::CertificateParams::default();
            ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
            let ca = ca_params.self_signed(&ca_key).unwrap();
            let key = rcgen::KeyPair::generate().unwrap();
            let leaf = rcgen::CertificateParams::new(vec!["127.0.0.1".into()])
                .unwrap()
                .signed_by(&key, &ca, &ca_key)
                .unwrap();
            let config =
                RustlsConfig::from_pem(leaf.pem().into_bytes(), key.serialize_pem().into_bytes())
                    .await
                    .unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let url = reqwest::Url::parse(&format!(
                "https://{}/api/onstate/registry/address/changes",
                listener.local_addr().unwrap()
            ))
            .unwrap();
            let server = tokio::spawn(
                axum_server::from_tcp_rustls(listener, config)
                    .unwrap()
                    .serve(router.into_make_service()),
            );
            let anchored = reqwest::Client::builder()
                .no_proxy()
                .add_root_certificate(reqwest::Certificate::from_pem(ca.pem().as_bytes()).unwrap())
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap();
            let invalid = (
                anchored.clone(),
                url.clone(),
                uuid::Uuid::new_v4().to_string(),
            );
            assert!(fetch(&invalid, &city, Some(0)).await.is_err());
            let remote = (anchored, url, valid);
            assert_eq!(
                sync_city(&fixture.0, &city, Some(&remote)).await.unwrap(),
                2
            );
            let mut edit_url = remote.1.clone();
            edit_url.set_path("/api/onstate/registry/address/replicas/edit");
            let edit = Edit {
                city: city.clone(),
                request_id: uuid::Uuid::new_v4(),
                change: record(&city, 3),
            };
            assert!(send_edit(&remote.0, edit_url.clone(), &remote.2, &edit)
                .await
                .is_err());
            assert_eq!(
                send_edit(&remote.0, edit_url.clone(), &write_token, &edit)
                    .await
                    .unwrap(),
                3
            );
            assert_eq!(
                send_edit(&remote.0, edit_url.clone(), &write_token, &edit)
                    .await
                    .unwrap(),
                3
            );
            let next = Edit {
                city: city.clone(),
                request_id: uuid::Uuid::new_v4(),
                change: record(&city, 4),
            };
            assert_eq!(
                send_edit(&remote.0, edit_url, &write_token, &next)
                    .await
                    .unwrap(),
                4
            );
            {
                let center = center.lock().unwrap();
                center
                    .execute("DELETE FROM change WHERE revision=3", [])
                    .unwrap();
            }
            assert_eq!(
                sync_city(&fixture.0, &city, Some(&remote)).await.unwrap(),
                4
            );
            {
                let mut center = center.lock().unwrap();
                *center = database();
                commit(&mut center, record(&city, 5), None, true).unwrap();
            }
            assert_eq!(
                sync_city(&fixture.0, &city, Some(&remote)).await.unwrap(),
                1
            );
            let local = open(&fixture.0, &city, false).unwrap();
            let codes = local
                .prepare("SELECT address_code FROM address")
                .unwrap()
                .query_map([], |row| row.get::<_, i64>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(codes, [5]);
            server.abort();
        }

        #[test]
        fn commissioner_scope_distinguishes_federal_and_city() {
            use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
            let local = City {
                province_code: "NX".into(),
                city_code: "013".into(),
            };
            let other = City {
                province_code: "GZ".into(),
                city_code: "027".into(),
            };
            let city_registrar = "NX013-CREGN-937676656-2026";
            assert!(may_write_city(city_registrar, &local));
            assert!(!may_write_city(city_registrar, &other));
            assert!(may_write_city(FEDERAL_REGISTRY_CID, &local));
            assert!(may_write_city(FEDERAL_REGISTRY_CID, &other));
        }

        fn city() -> City {
            let first = nodeon::cid::china::provinces()
                .iter()
                .find_map(|p| {
                    p.cities
                        .iter()
                        .find(|c| !c.towns.is_empty())
                        .map(|c| (p, c))
                })
                .unwrap();
            City {
                province_code: first.0.province_code.into(),
                city_code: first.1.city_code.into(),
            }
        }

        fn record(city: &City, code: u16) -> Change {
            let town = nodeon::cid::china::provinces()
                .iter()
                .find(|p| p.province_code == city.province_code)
                .unwrap()
                .cities
                .iter()
                .find(|c| c.city_code == city.city_code)
                .unwrap()
                .towns[0]
                .town_code;
            Change {
                address: Address {
                    town_code: town.into(),
                    address_code: code,
                    address_name: "中华路".into(),
                    address_number: "1".into(),
                    address_detail: "云端社区3栋".into(),
                    postal_code: "564500".into(),
                    record_version: 0,
                },
                previous: None,
                remove: false,
            }
        }
        fn database() -> Connection {
            let db = Connection::open_in_memory().unwrap();
            db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
            db.execute_batch(SCHEMA).unwrap();
            db
        }

        #[test]
        fn two_local_replicas_download_only_their_selected_city() {
            struct Fixture(PathBuf);
            impl Drop for Fixture {
                fn drop(&mut self) {
                    let _ = std::fs::remove_dir_all(&self.0);
                }
            }
            let fixture = Fixture(std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()));
            let city = City {
                province_code: "GZ".into(),
                city_code: "027".into(),
            };
            let other = City {
                province_code: "NX".into(),
                city_code: "013".into(),
            };
            let mut center = open(&fixture.0.join("center"), &city, true).unwrap();
            commit(
                &mut center,
                record(&city, 1),
                Some(uuid::Uuid::new_v4()),
                true,
            )
            .unwrap();
            let mut city_a = open(&fixture.0.join("node-a"), &city, true).unwrap();
            let mut city_b = open(&fixture.0.join("node-b"), &city, true).unwrap();
            let initial = feed(&center, 0).unwrap();
            apply_batch(&mut city_a, &city, &initial).unwrap();
            apply_batch(&mut city_b, &city, &initial).unwrap();

            commit(
                &mut center,
                record(&city, 2),
                Some(uuid::Uuid::new_v4()),
                true,
            )
            .unwrap();
            let change = feed(&center, revision(&city_b).unwrap()).unwrap();
            assert_eq!(change.entries.len(), 1);
            apply_batch(&mut city_b, &city, &change).unwrap();
            drop(center);
            drop(city_a);
            drop(city_b);
            let city_a = open(&fixture.0.join("node-a"), &city, false).unwrap();
            let city_b = open(&fixture.0.join("node-b"), &city, false).unwrap();
            assert_eq!(revision(&city_a).unwrap(), 1);
            assert_eq!(revision(&city_b).unwrap(), 2);
            assert!(open(&fixture.0.join("node-b"), &other, false).is_err());
        }

        #[test]
        fn duplicate_name_distinct_code_and_versioned_replay() {
            let city = city();
            let mut center = database();
            let mut local = database();
            let first = record(&city, 17);
            let second = record(&city, 42);
            let id = uuid::Uuid::new_v4();
            first.address.validate(&city).unwrap();
            assert_eq!(
                commit(&mut center, first.clone(), Some(id), true).unwrap(),
                1
            );
            assert_eq!(
                commit(&mut center, first.clone(), Some(id), true).unwrap(),
                1
            );
            assert_eq!(
                commit(&mut center, second, Some(uuid::Uuid::new_v4()), true).unwrap(),
                2
            );
            assert_eq!(revision(&local).unwrap(), 0);
            let first_copy = feed(&center, 0).unwrap();
            assert_eq!(apply_batch(&mut local, &city, &first_copy).unwrap(), 2);
            assert_eq!(apply_batch(&mut local, &city, &first_copy).unwrap(), 2);
            let mut edited = first.clone();
            edited.address.record_version = 1;
            edited.address.postal_code = "564501".into();
            let conflicting = edited.clone();
            assert_eq!(
                commit(&mut center, edited, Some(uuid::Uuid::new_v4()), true).unwrap(),
                3
            );
            assert_eq!(
                commit(&mut center, conflicting, Some(uuid::Uuid::new_v4()), true)
                    .unwrap_err()
                    .0,
                StatusCode::CONFLICT
            );
            let delta = feed(&center, 2).unwrap();
            assert_eq!(delta.entries.len(), 1);
            apply_batch(&mut local, &city, &delta).unwrap();
            let value: String = local
                .query_row(
                    "SELECT postal_code FROM address WHERE address_code=17",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(value, "564501");
            let count: i64 = local
                .query_row(
                    "SELECT count(*) FROM segment WHERE address_name='中华路'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 2);
        }

        #[test]
        fn code_boundaries_and_missing_revision_are_rejected_without_writes() {
            let city = city();
            for code in [0, 10000] {
                assert!(record(&city, code).address.validate(&city).is_err());
            }
            for code in [1, 9999] {
                assert!(record(&city, code).address.validate(&city).is_ok());
            }
            let mut local = database();
            let broken = Feed {
                entries: vec![
                    Entry {
                        revision: 1,
                        change: record(&city, 17),
                    },
                    Entry {
                        revision: 3,
                        change: record(&city, 42),
                    },
                ],
            };
            assert!(apply_batch(&mut local, &city, &broken).is_err());
            assert_eq!(revision(&local).unwrap(), 0);
            let count: i64 = local
                .query_row("SELECT count(*) FROM address", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0);
        }
    };
}

#[cfg(test)]
macro_rules! registry_scope_tests {
    () => {
        use super::ensure_registry_admin;
        use nodeon::authentication::login::AdminAuthContext;
        use nodeon::authorization::rules::VisibleScope;
        use onstate::access::{ensure_registry_business, get_visible_scope, registry_business_scope, registry_write_routes};

        fn ctx(
            institution_code: &str,
            admin_level: Option<&str>,
            province: Option<&str>,
            city: Option<&str>,
            town: Option<&str>,
        ) -> AdminAuthContext {
            AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: "fixture-person".into(),
                roles: vec![nodeon::authentication::login::AdminRole {
                    code: match institution_code {
                        "FRG" => "FEDERAL_REGISTRY_COMMISSIONER",
                        "CREG" => "CITY_REGISTRY_COMMISSIONER",
                        _ => "LR",
                    }
                    .into(),
                    province: province.map(str::to_string),
                    city: city.map(str::to_string),
                    town: town.map(str::to_string),
                }],
                account_id: "0x1111111111111111111111111111111111111111111111111111111111111111"
                    .to_string(),
                institution_cid_number: match institution_code {
                    "FRG" => genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID,
                    "CREG" => "NX013-CREGN-937676656-2026",
                    _ => "GZ018-SFGYR-201206100-2026",
                }
                .to_owned(),
                institution_code: institution_code.to_string(),
                admin_level: admin_level.map(str::to_string),
                family_name: "管理".to_string(),
                given_name: "员".to_string(),
                scope_province_name: province.map(str::to_string),
                scope_city_name: city.map(str::to_string),
                scope_town_name: town.map(str::to_string),
                short_name: None,
            }
        }


        #[test]
        fn registry_write_checks_match_only_current_routes() {
            let routes = registry_write_routes();
            for (method, path) in [
                ("PATCH", "/api/onstate/registry/institutions/CID"),
                ("POST", "/api/onstate/registry/institutions/CID/docs"),
                ("DELETE", "/api/onstate/registry/institutions/CID/docs/record"),
                ("POST", "/api/onstate/registry/institutions/legal-representative/photo"),
            ] {
                assert!(routes.requires_precheck(method, path), "{method} {path}");
            }
            for (method, path) in [
                ("GET", "/api/onstate/registry/institutions/CID/docs"),
                ("DELETE", "/api/onstate/registry/institutions/CID/docs/record/download"),
                ("POST", "/api/onstate/registry/institutions/CID/names/prepare"),
                ("PATCH", "/api/node/institutions/CID"),
                ("POST", "/api/institutions/legal-representative/photo"),
            ] {
                assert!(!routes.requires_precheck(method, path), "{method} {path}");
            }
        }

        #[test]
        fn federal_commissioner_has_national_scope() {
            let s = get_visible_scope(&ctx("FRG", Some("NATIONAL"), None, None, None));
            assert!(s.nationwide);
            assert!(s.includes_province("安徽省"));
            assert!(s.includes_province("广东省"));
        }

        #[test]
        fn federal_representative_does_not_inherit_commissioner_scope() {
            let mut auth = ctx("FRG", Some("NATIONAL"), None, None, None);
            auth.roles[0].code = "LR".into();
            let scope = get_visible_scope(&auth);
            assert!(!scope.can_write);
            assert!(scope.includes_institution(&auth.institution_cid_number, "", "", ""));
            assert!(!scope.includes_institution("other-institution", "", "", ""));
            assert!(ensure_registry_admin(&auth).is_err());
        }

        #[test]
        fn ordinary_registry_scope_uses_real_roles_and_exact_registry_identity() {
            for (code, province, city) in [
                ("FRG", None, None),
                ("CREG", Some("宁夏回族自治区"), Some("吴忠市")),
            ] {
                let mut auth = ctx(code, None, province, city, None);
                for role in [b"LR".as_slice(), b"SYSTEM_ADINISTRATOR"] {
                    auth.roles[0].code = core::str::from_utf8(role).unwrap().into();
                    assert!(ensure_registry_business(&auth).is_ok());
                    assert!(registry_business_scope(&auth).can_write);
                    assert!(!get_visible_scope(&auth).can_write);
                    assert!(ensure_registry_admin(&auth).is_err());
                }
                auth.roles[0].code = "LOCAL_LR".into();
                assert!(ensure_registry_business(&auth).is_err());
                auth.roles[0].code = "LR".into();
                auth.institution_code = "SFLP".into();
                assert!(ensure_registry_business(&auth).is_err());
            }
        }

        #[test]
        fn ordinary_institutions_are_isolated_by_cid_even_in_same_city() {
            for code in ["MFA", "PGV", "CGOV", "TGOV", "SFLP", "UNIN"] {
                let admin = ctx(code, Some("CITY"), Some("安徽省"), Some("合肥市"), None);
                let scope = get_visible_scope(&admin);
                assert!(!scope.can_write);
                assert!(!scope.includes_province("安徽省"));
                assert!(scope.includes_institution(&admin.institution_cid_number, "", "", ""));
                assert!(!scope.includes_institution("another-institution", "安徽省", "合肥市", ""));
            }
            assert!(!VisibleScope::own("").includes_institution("", "", "", ""));
        }
    };
}

macro_rules! registry_appointments_tests {
    () => {
        use super::*;

        #[test]
        fn appointment_lookup_checks_full_cid_or_one_wallet() {
            let cid = nodeon::testing::person_cid();
            let exact = PersonQuery { wallet: None, person_cid: Some(cid.clone()) };
            assert!(matches!(exact.lookup(), Ok(PersonLookup::Cid(actual)) if actual == cid));
            let short = PersonQuery { wallet: None, person_cid: cid.rsplit_once('-').map(|(stem, _)| stem.to_string()) };
            assert!(short.lookup().is_err());
            let wallet = format!("0x{}", "11".repeat(32));
            assert!(matches!(PersonQuery { wallet: Some(wallet.clone()), person_cid: None }.lookup(), Ok(PersonLookup::Wallet(_))));
            assert!(PersonQuery { wallet: Some(wallet), person_cid: Some(cid) }.lookup().is_err());
            assert!(PersonQuery { wallet: Some("invalid".into()), person_cid: None }.lookup().is_err());
        }

        #[test]
        fn decision_scope_and_call_follow_own_or_registered_target() {
            let city = "NX013-CREGN-937676656-2026";
            let other = "GZ003-CREGW-530317672-2026";
            assert!(in_scope(FEDERAL_REGISTRY_CID, FEDERAL_REGISTRY_CID, None));
            assert!(in_scope(FEDERAL_REGISTRY_CID, city, Some(FEDERAL_REGISTRY_CID)));
            assert!(!in_scope(FEDERAL_REGISTRY_CID, city, Some(other)));
            assert!(!in_scope(city, other, Some(city)));
            assert!(matches_call(Some(0), &[15, 0]));
            assert!(matches_call(None, &[30, 2]));
            assert!(matches_call(None, &[31, 2]));
            assert!(!matches_call(None, &[15, 0]));
            assert!(!matches_call(Some(1), &[15, 0]));

            let mut ctx = AdminAuthContext {
                private_application: false, wallet_epoch: "1".into(), person_cid: "fixture".into(),
                roles: ["FEDERAL_REGISTRY_COMMISSIONER", "SYSTEM_ADINISTRATOR"].into_iter()
                    .map(|code| nodeon::authentication::login::AdminRole {
                        code: code.into(), province: None, city: None, town: None,
                    }).collect(),
                account_id: "wallet".into(), institution_cid_number: FEDERAL_REGISTRY_CID.into(),
                institution_code: "FRG".into(), admin_level: None, family_name: String::new(),
                given_name: String::new(), scope_province_name: None, scope_city_name: None,
                scope_town_name: None, short_name: None,
            };
            let mut draft = Decision { cid_number: city.into(), change: json!({"kind":"administrator","person":"fixture"}),
                mode: None, expected_state_hash: None, expires_at: None };
            assert!(validate_decision(&ctx, city, &draft, "FEDERAL_REGISTRY_COMMISSIONER").is_ok());
            assert!(validate_decision(&ctx, city, &draft, "SYSTEM_ADINISTRATOR").is_err());
            assert!(validate_decision(&ctx, FEDERAL_REGISTRY_CID, &draft, "SYSTEM_ADINISTRATOR").is_err());
            draft.change = json!({"kind":"registryCommissioners","members":[]});
            assert!(validate_decision(&ctx, city, &draft, "FEDERAL_REGISTRY_COMMISSIONER").is_err());
            draft.cid_number = FEDERAL_REGISTRY_CID.into();
            draft.mode = Some(1);
            assert!(validate_decision(&ctx, FEDERAL_REGISTRY_CID, &draft, "SYSTEM_ADINISTRATOR").is_ok());
            assert!(validate_decision(&ctx, FEDERAL_REGISTRY_CID, &draft, "FEDERAL_REGISTRY_COMMISSIONER").is_err());
            ctx.roles.clear();
            assert!(validate_decision(&ctx, FEDERAL_REGISTRY_CID, &draft, "SYSTEM_ADINISTRATOR").is_err());
        }

        #[test]
        fn proof_duplicates_are_idempotent_and_registry_counts_distinct_people() {
            let mut proofs = Vec::new();
            let proof = Proof { role_code: "LR".into(), person_cid: "fixture".into(), account_id: "wallet".into(), signature: "fixture".into() };
            assert!(append_proof(&mut proofs, proof.clone(), false).is_ok());
            assert!(append_proof(&mut proofs, proof.clone(), false).is_ok());
            assert_eq!(proofs.len(), 1);
            let other_role = Proof { role_code: "SYSTEM_ADINISTRATOR".into(), ..proof };
            assert!(append_proof(&mut proofs, other_role.clone(), false).is_err());
            assert!(append_proof(&mut proofs, other_role, true).is_ok());
            assert_eq!(proofs.len(), 2);
        }
    };
}
