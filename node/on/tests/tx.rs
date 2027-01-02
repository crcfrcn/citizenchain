// Moved tx regression tests, mounted beside their original implementation scopes.

macro_rules! tx_tests {
    (transactions_handler) => {
        // 验证交易恢复阶段及首次提交和安全重提的同一授权。 / Verify the same authorization in the transaction recovery stage and the first submission and security re-up.

        use super::*;

        use super::test_support::chain_session_with_context;

        fn required_resume_phase(session: &ChainSignSession) -> ChainResumePhase {
            match chain_resume_phase(session) {
                Ok(phase) => phase,
                Err(error) => panic!("valid recovery fixture should decode: {error}"),
            }
        }

        #[test]
        fn retry_phase_is_projection_only_after_finalized_marker() {
            let fresh = chain_session_with_context(serde_json::json!({}));
            assert_eq!(required_resume_phase(&fresh), ChainResumePhase::Submit);

            let submitted = chain_session_with_context(serde_json::json!({
                "submitted_tx_hash": format!("0x{}", "11".repeat(32)),
                "submitted_block_number": 8,
                "submitted_block_hash": format!("0x{}", "22".repeat(32)),
            }));
            assert!(matches!(
                required_resume_phase(&submitted),
                ChainResumePhase::Recover(_)
            ));
            let submitted_with_cursor = chain_session_with_context(serde_json::json!({
                "submitted_tx_hash": format!("0x{}", "11".repeat(32)),
                "submitted_block_number": 8,
                "submitted_block_hash": format!("0x{}", "22".repeat(32)),
                "recovery_block_number": 7,
                "recovery_block_hash": format!("0x{}", "44".repeat(32)),
            }));
            match required_resume_phase(&submitted_with_cursor) {
                ChainResumePhase::Recover(attempt) => {
                    assert_eq!(attempt.recovery_block_number, Some(7));
                    assert_eq!(attempt.recovery_block_hash, Some([0x44; 32]));
                }
                other => panic!("expected recovery phase, got {other:?}"),
            }

            let finalized = chain_session_with_context(serde_json::json!({
                "submitted_tx_hash": format!("0x{}", "11".repeat(32)),
                "submitted_block_number": 8,
                "submitted_block_hash": format!("0x{}", "22".repeat(32)),
                "finalized_tx_hash": format!("0x{}", "11".repeat(32)),
                "finalized_block_number": 9,
                "finalized_block_hash": format!("0x{}", "33".repeat(32)),
            }));
            assert!(matches!(
                required_resume_phase(&finalized),
                ChainResumePhase::Project(_)
            ));

            let damaged = chain_session_with_context(serde_json::json!({"submitted_tx_hash": "0x11"}));
            assert!(chain_resume_phase(&damaged).is_err());

            let damaged_cursor = chain_session_with_context(serde_json::json!({
                "submitted_tx_hash": format!("0x{}", "11".repeat(32)),
                "submitted_block_number": 8,
                "submitted_block_hash": format!("0x{}", "22".repeat(32)),
                "recovery_block_number": 7,
            }));
            assert!(chain_resume_phase(&damaged_cursor).is_err());
        }

        #[test]
        fn builtin_appointment_rejects_context_owned_by_business_modules() {
            let mut session = chain_session_with_context(serde_json::json!({
                "cid_number": "fixture-target",
                "actor_role_code": "LR",
                "module": null,
                "submitted_tx_hash": format!("0x{}", "11".repeat(32)),
                "submitted_block_number": 8,
                "submitted_block_hash": format!("0x{}", "22".repeat(32))
            }));
            session.purpose = crate::institutions::PURPOSE_INSTITUTION_APPOINTMENT.into();
            assert!(validate_builtin_appointment_context(&session).is_ok());
            session.context["fixture_decision"] = serde_json::json!("protected");
            assert!(validate_builtin_appointment_context(&session).is_err());
            session.context = serde_json::json!({"cid_number":"fixture-target","module":{"decisionId":"fixture"}});
            assert!(validate_builtin_appointment_context(&session).is_err());
            session.purpose = "fixture_module_appointment".into();
            assert!(validate_builtin_appointment_context(&session).is_ok());
        }

        // 两个提交阶段都调用同一所属模块回调；未登记业务和卸载模块必须拒绝。 / Both submission stages call the same module callback; unregistered business and uninstalled modules must be rejected.
        #[tokio::test]
        async fn first_submit_and_safe_resubmit_share_registered_authorization() {
            use crate::modules::model::{ModuleBusiness, ModuleDescription, ModuleRoute};
            use std::sync::atomic::{AtomicUsize, Ordering};
            struct CheckedModule {
                calls: Arc<AtomicUsize>,
            }
            #[async_trait::async_trait]
            impl ModuleBusiness for CheckedModule {
                fn describe(&self) -> ModuleDescription {
                    let mut description = crate::modules::test_support::fixture_description();
                    description.purposes = vec!["FIXTURE_SUBMIT".into()];
                    description
                }
                fn routes(&self) -> Vec<ModuleRoute> {
                    Vec::new()
                }
                async fn recheck_submit(
                    &self,
                    _state: &AppState,
                    ctx: &AdminAuthContext,
                    _session: &ChainSignSession,
                ) -> Result<(), axum::response::Response> {
                    self.calls.fetch_add(1, Ordering::SeqCst);
                    if ctx.account_id == "revoked" {
                        return Err(api_error(StatusCode::FORBIDDEN, 1003, "permission denied"));
                    }
                    Ok(())
                }
            }
            let calls = Arc::new(AtomicUsize::new(0));
            let state = AppState {
                db: Db::empty_for_route_test(),
                rate_limiter: Arc::new(LocalRateLimiter::new()),
                modules: Arc::new(crate::modules::ModuleCatalog::new(Some(Arc::new(
                    CheckedModule {
                        calls: calls.clone(),
                    },
                )))),
            };
            let mut ctx = AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: crate::testing::person_cid(),
                roles: vec![crate::authentication::login::AdminRole { code: "REGISTRAR".into(), province: None, city: None, town: None }],
                account_id: "active".into(),
                institution_cid_number: "fixture".into(),
                institution_code: "FRG".into(),
                admin_level: None,
                family_name: String::new(),
                given_name: String::new(),
                scope_province_name: None,
                scope_city_name: None,
                scope_town_name: None,
                short_name: None,
            };
            for context in [
                serde_json::json!({}),
                serde_json::json!({"submitted_tx_hash":format!("0x{}","11".repeat(32)),"submitted_block_number":8,"submitted_block_hash":format!("0x{}","22".repeat(32))}),
            ] {
                let mut session = chain_session_with_context(context);
                session.purpose = "FIXTURE_SUBMIT".into();
                assert!(
                    recheck_business_submit_authorization(&state, &ctx, &session)
                        .await
                        .is_ok()
                );
                ctx.account_id = "revoked".into();
                assert_eq!(
                    recheck_business_submit_authorization(&state, &ctx, &session)
                        .await
                        .unwrap_err()
                        .status(),
                    StatusCode::FORBIDDEN
                );
                ctx.account_id = "active".into();
            }
            assert_eq!(calls.load(Ordering::SeqCst), 4);
            // The account, person, wallet epoch and institution stay valid after revocation.
            // The other ordinary business role must not authorize the original signed call.
            use codec::Encode;
            let original_role = crate::authentication::login::AdminRole {
                code: "LR".into(), province: None, city: None, town: None,
            };
            let remaining_role = crate::authentication::login::AdminRole {
                code: "SYSTEM_ADINISTRATOR".into(), province: None, city: None, town: None,
            };
            let signed_actor = ctx.clone().with_roles(vec![original_role, remaining_role.clone()]);
            let mut signed = chain_session_with_context(serde_json::json!({
                "origin_role_code": "LR", "origin_person_cid": ctx.person_cid,
                "origin_wallet_epoch": ctx.wallet_epoch, "origin_institution_cid": ctx.institution_cid_number,
            }));
            signed.purpose = "FIXTURE_SUBMIT".into();
            signed.call_data = vec![30, 1];
            signed.call_data.extend((b"target".as_slice(), [b"name".as_slice(); 6],
                ctx.institution_cid_number.as_bytes(), b"LR".as_slice()).encode());
            *state.db.role_snapshot.lock().unwrap() = Some(signed_actor.clone());
            assert!(recheck_chain_submit_authorization(&state, &signed_actor, &signed).await.is_ok());
            *state.db.role_snapshot.lock().unwrap() = Some(ctx.clone().with_roles(vec![remaining_role]));
            assert_eq!(recheck_chain_submit_authorization(&state, &signed_actor, &signed)
                .await.unwrap_err().status(), StatusCode::FORBIDDEN);
            signed.context["submitted_tx_hash"] = serde_json::json!(format!("0x{}", "11".repeat(32)));
            signed.context["submitted_block_number"] = serde_json::json!(8);
            signed.context["submitted_block_hash"] = serde_json::json!(format!("0x{}", "22".repeat(32)));
            assert!(matches!(required_resume_phase(&signed), ChainResumePhase::Recover(_)));
            assert_eq!(recheck_chain_submit_authorization(&state, &signed_actor, &signed)
                .await.unwrap_err().status(), StatusCode::FORBIDDEN);
            assert_eq!(calls.load(Ordering::SeqCst), 5);

            // 用当前 31:1 金标经过与广播相同的机构、岗位和账户校验。
            let fixtures: serde_json::Value = serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"), "/../../runtime/genesis/gold/call.json"
            ))).unwrap();
            let fixture = &fixtures["institution_names"][1];
            let source = fixture["fields"]["source"].as_str().unwrap();
            let role = fixture["fields"]["role"].as_str().unwrap();
            let mut registrar = ctx.clone().with_roles(vec![crate::authentication::login::AdminRole {
                code: role.into(), province: None, city: None, town: None,
            }]);
            registrar.institution_cid_number = source.into();
            let mut update = chain_session_with_context(serde_json::json!({
                "origin_role_code": role, "origin_person_cid": registrar.person_cid,
                "origin_wallet_epoch": registrar.wallet_epoch, "origin_institution_cid": source,
            }));
            update.purpose = "FIXTURE_SUBMIT".into();
            let raw = fixture["expected_call_data_hex"].as_str().unwrap();
            update.call_data = hex::decode(raw.trim_start_matches("0x")).unwrap();
            *state.db.role_snapshot.lock().unwrap() = Some(registrar.clone());
            assert!(recheck_chain_submit_authorization(&state, &registrar, &update).await.is_ok());
            assert_eq!(recheck_chain_submit_authorization(&state, &ctx, &update)
                .await.unwrap_err().status(), StatusCode::FORBIDDEN);
            update.context["origin_role_code"] = serde_json::json!("LR");
            assert_eq!(recheck_chain_submit_authorization(&state, &registrar, &update)
                .await.unwrap_err().status(), StatusCode::FORBIDDEN);

            let mut unknown = chain_session_with_context(serde_json::json!({}));
            unknown.purpose = "MISSING_MODULE".into();
            assert_eq!(
                recheck_business_submit_authorization(&state, &ctx, &unknown)
                    .await
                    .unwrap_err()
                    .status(),
                StatusCode::SERVICE_UNAVAILABLE
            );
            let host = AppState {
                modules: Arc::new(crate::modules::ModuleCatalog::new(None)),
                ..state
            };
            assert_eq!(
                recheck_business_submit_authorization(&host, &ctx, &unknown)
                    .await
                    .unwrap_err()
                    .status(),
                StatusCode::SERVICE_UNAVAILABLE
            );
            let mut builtin = chain_session_with_context(serde_json::json!({}));
            builtin.purpose = crate::institutions::PURPOSE_INSTITUTION_GOVERNANCE.into();
            builtin.call_data = vec![30, 4];
            *host.db.role_snapshot.lock().unwrap() = Some(ctx.clone());
            assert_eq!(
                recheck_business_submit_authorization(&host, &ctx, &builtin)
                    .await
                    .unwrap_err()
                    .status(),
                StatusCode::FORBIDDEN
            );
            let permission = entitybase::RoleBusinessPermission {
                role_subject: entitybase::RoleSubject {
                    cid_number: ctx.institution_cid_number.as_bytes().to_vec(),
                    role_code: ctx.role().unwrap().code.as_bytes().to_vec(),
                },
                business_action_id: entitybase::BusinessActionId {
                    module_tag: b"pub-mgmt".to_vec(),
                    action_code: 3,
                },
                operation: entitybase::RolePermissionOperation::Propose,
            };
            host.db.role_permissions.lock().unwrap().push(permission);
            assert!(recheck_business_submit_authorization(&host, &ctx, &builtin)
                .await
                .is_ok());
            builtin.call_data = vec![30, 8];
            assert_eq!(
                recheck_business_submit_authorization(&host, &ctx, &builtin)
                    .await
                    .unwrap_err()
                    .status(),
                StatusCode::GONE
            );
            builtin.call_data = vec![30, 4];
            host.db.role_permissions.lock().unwrap()[0]
                .role_subject
                .role_code = b"OTHER".to_vec();
            assert_eq!(
                recheck_business_submit_authorization(&host, &ctx, &builtin)
                    .await
                    .unwrap_err()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }

        #[tokio::test]
        #[ignore = "需要独立 onpsql_test PostgreSQL"]
        async fn chain_submit_route_rejects_revoked_role_and_only_projects_finalized_receipt() {
            use axum::{Router, body::{Body, to_bytes}, http::Request, routing::post};
            use codec::Encode;
            use crate::modules::model::{ModuleBusiness, ModuleDescription, ModuleRoute};
            use tower::ServiceExt;

            struct RegistryNames;
            impl ModuleBusiness for RegistryNames {
                fn describe(&self) -> ModuleDescription {
                    let mut description = crate::modules::test_support::fixture_description();
                    description.id = "registry".into();
                    description.purposes = vec!["institution_names".into()];
                    description
                }

                fn routes(&self) -> Vec<ModuleRoute> {
                    Vec::new()
                }
            }

            let sandbox = crate::institutions::IsolatedTestDb::new();
            let (mut state, headers, admin) = crate::testing::session_fixture(&sandbox.db, false);
            state.modules = Arc::new(crate::modules::ModuleCatalog::new(Some(Arc::new(RegistryNames))));
            let current = admin.context().with_roles(vec![crate::authentication::login::AdminRole {
                code: "SYSTEM_ADINISTRATOR".into(), province: None, city: None, town: None,
            }]);
            *state.db.role_snapshot.lock().unwrap() = Some(current);
            let router = Router::new().route("/api/node/chain/submit", post(submit_chain_sign))
                .with_state(state);
            let finalized = chain_submit::FinalizedChainSubmit {
                tx_hash: format!("0x{}", "33".repeat(32)), block_number: 9, block_hash: [0x44; 32],
            };
            let completed_hash = finalized.tx_hash.clone();
            let account = admin.account_id.clone();
            let institution = admin.institution_cid_number.clone();
            let target = "NX013-CREGN-937676656-2026";

            chain_submit::ROUTE_TEST_CHAIN.scope(finalized, async {
                for (request_id, submitted_hash, expected_status) in [
                    ("fresh", None, StatusCode::FORBIDDEN),
                    ("retry", Some(format!("0x{}", "22".repeat(32))), StatusCode::FORBIDDEN),
                    ("recover", Some(completed_hash.clone()), StatusCode::OK),
                    ("project", Some(completed_hash.clone()), StatusCode::OK),
                ] {
                    let mut context = serde_json::json!({
                        "origin_binding_id": "fixture-binding", "origin_institution_code": "FRG",
                        "origin_institution_cid": institution, "origin_person_cid": admin.person_cid,
                        "origin_wallet_epoch": admin.wallet_epoch, "origin_role_code": "LR",
                        "actor_role_code": "LR", "cid_number": target,
                    });
                    if let Some(hash) = submitted_hash {
                        context["submitted_tx_hash"] = serde_json::json!(hash);
                        context["submitted_block_number"] = serde_json::json!(8);
                        context["submitted_block_hash"] = serde_json::json!(format!("0x{}", "11".repeat(32)));
                    }
                    if request_id == "project" {
                        context["finalized_tx_hash"] = serde_json::json!(completed_hash);
                        context["finalized_block_number"] = serde_json::json!(9);
                        context["finalized_block_hash"] = serde_json::json!(format!("0x{}", "44".repeat(32)));
                    }
                    let mut session = chain_session_with_context(context);
                    session.request_id = request_id.into();
                    session.purpose = "institution_names".into();
                    session.account_id = account.clone();
                    session.call_data = vec![30, 1];
                    session.call_data.extend((
                        target.as_bytes(), [b"Updated institution name".as_slice(); 6],
                        institution.as_bytes(), b"LR".as_slice(),
                    ).encode());
                    sandbox.db.with_client(|conn| {
                        conn.write_rows(
                            "INSERT INTO signing(request_id,sign_purpose,account_id,call_data,nonce_value,signing_hash,context_json,expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
                            &[&session.request_id,&session.purpose,&session.account_id,&hex::encode(&session.call_data),
                                &i64::from(session.nonce),&session.signing_hash,&session.context,&session.expires_at],
                        ).map_err(|error| error.to_string())?;
                        Ok(())
                    }).unwrap();
                    let post = || Request::post("/api/node/chain/submit")
                        .header("authorization", headers["authorization"].clone())
                        .header("content-type", "application/json")
                        .body(Body::from(serde_json::json!({
                            "requestId":request_id, "accountId":account, "signature":"unused-offline-fixture",
                        }).to_string())).unwrap();
                    let response = router.clone().oneshot(post()).await.unwrap();
                    let status = response.status();
                    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
                    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(status, expected_status, "{request_id}: {body}");
                    if status == StatusCode::FORBIDDEN {
                        assert_eq!(body["message"], "原办理岗位已失效");
                    } else {
                        assert_eq!(body["data"]["txHash"], completed_hash);
                        assert_eq!(body["data"]["blockNumber"], 9);
                        assert_eq!(router.clone().oneshot(post()).await.unwrap().status(), StatusCode::NOT_FOUND);
                    }
                    let kept = sandbox.db.find_chain_sign_session(request_id).unwrap();
                    assert_eq!(kept.is_some(), request_id == "retry");
                    if let Some(kept) = kept {
                        assert_eq!(kept.context["submitted_tx_hash"], format!("0x{}", "22".repeat(32)));
                        assert!(kept.context["finalized_tx_hash"].is_null());
                    }
                }
            }).await;
        }

        #[tokio::test]
        async fn stale_signing_revision_is_rejected_before_any_business_or_chain_call() {
            let state = AppState {
                db: Db::empty_for_route_test(),
                rate_limiter: Arc::new(LocalRateLimiter::new()),
                modules: Arc::new(crate::modules::ModuleCatalog::new(None)),
            };
            let ctx = AdminAuthContext {
                private_application: false,
                wallet_epoch: "2".into(),
                person_cid: crate::testing::person_cid(),
                roles: vec![crate::authentication::login::AdminRole { code: "REGISTRAR".into(), province: None, city: None, town: None }],
                account_id: "same-address".into(),
                institution_cid_number: "original".into(),
                institution_code: "FRG".into(),
                admin_level: None,
                family_name: String::new(),
                given_name: String::new(),
                scope_province_name: None,
                scope_city_name: None,
                scope_town_name: None,
                short_name: None,
            };
            for context in [
                serde_json::json!({}),
                serde_json::json!({"origin_wallet_epoch":"0","origin_person_cid":"different"}),
                serde_json::json!({"origin_wallet_epoch":"2","origin_role_code":"OTHER"}),
            ] {
                let session = chain_session_with_context(context);
                assert_eq!(
                    recheck_chain_submit_authorization(&state, &ctx, &session)
                        .await
                        .unwrap_err()
                        .status(),
                    StatusCode::CONFLICT
                );
            }
        }

        #[test]
        fn institution_write_allowlist_requires_exact_current_encoding_and_actor() {
            use codec::Encode;
            for pallet in [30, 31] {
                // 未知调用与空治理载荷均被拒绝。 / Reject unknown coordinates and empty governance payloads.
                assert!(validate_institution_write(&[pallet, 10, 0]).is_err());
                let empty = entitybase::InstitutionGovernanceAction {
                    role_mutations: vec![],
                    assignment_changes: vec![],
                    legal_representative_change: None,
                };
                let mut call = vec![pallet, 4];
                call.extend((b"CID".to_vec(), empty, b"ACTOR".to_vec(), b"ROLE".to_vec()).encode());
                assert!(validate_institution_write(&call).is_err());
            }
            assert_eq!(validate_institution_write(&[48, 4, 0]).unwrap(), None);
        }

        #[test]
        fn registration_writes_validate_both_current_call_layouts() {
            use codec::Encode;

            let fixtures: serde_json::Value = serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"), "/../../runtime/genesis/gold/call.json"
            ))).unwrap();
            for (index, actor_field, role_field) in [(0, "actor_cid_number", "actor_role_code"), (1, "source", "role")] {
                let fixture = &fixtures["institution_names"][index];
                let raw = fixture["expected_call_data_hex"].as_str().unwrap();
                let call = hex::decode(raw.trim_start_matches("0x")).unwrap();
                let fields = &fixture["fields"];
                let actor = fields[actor_field].as_str().unwrap().as_bytes().to_vec();
                let role = fields[role_field].as_str().unwrap().as_bytes().to_vec();
                assert_eq!(validate_institution_write(&call).unwrap(), Some((actor, role)));
                assert!(validate_institution_write(&[call.as_slice(), &[0]].concat()).is_err());
                assert!(validate_institution_write(&call[..call.len() - 1]).is_err());
            }

            let mut old_private_call = vec![31, 1];
            old_private_call.extend((b"target".as_slice(), [b"name".as_slice(); 6],
                b"registry".as_slice(), b"LR".as_slice()).encode());
            assert!(validate_institution_write(&old_private_call).is_err());
        }

        #[test]
        fn presidential_configuration_claims_the_presidential_office_as_signing_actor() {
            let fixtures: serde_json::Value = serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"), "/../../runtime/genesis/gold/call.json"
            ))).unwrap();
            let raw = fixtures["presidential_configuration_approval"]["expected_call_data_hex"].as_str().unwrap();
            let mut call = hex::decode(raw.trim_start_matches("0x")).unwrap();
            assert_eq!(
                validate_institution_write(&call).unwrap(),
                Some((entitybase::institution::presidential_office_cid().to_vec(), b"LR".to_vec())),
            );
            call.push(0);
            assert!(validate_institution_write(&call).is_err());
        }



        #[test]
        fn governance_receipt_distinguishes_unknown_pending_and_terminal_outcomes() {
            let mut session = chain_session_with_context(serde_json::json!({}));
            session.purpose = crate::governance::purpose("nrc").into();
            assert_eq!(governance_receipt(None)["status"], "unknown");
            assert_eq!(governance_receipt(Some(&session))["status"], "awaiting_submission");

            let tx_hash = format!("0x{}", "11".repeat(32));
            let block_hash = format!("0x{}", "22".repeat(32));
            session.context = serde_json::json!({
                "submitted_tx_hash": tx_hash, "submitted_block_number": 8, "submitted_block_hash": block_hash
            });
            assert_eq!(governance_receipt(Some(&session))["status"], "pending");
            for terminal in ["not_broadcast", "pool_rejected", "finalized_failed"] {
                session.context["governance_terminal"] = serde_json::json!(terminal);
                let result = governance_receipt(Some(&session));
                assert_eq!(result["status"], terminal);
                assert_eq!(result["txHash"], tx_hash);
            }
            session.context = serde_json::json!({
                "finalized_tx_hash": tx_hash, "finalized_block_number": 9, "finalized_block_hash": block_hash
            });
            assert_eq!(governance_receipt(Some(&session))["status"], "pending");
            session.consumed_at = Some(Utc::now());
            assert_eq!(governance_receipt(Some(&session))["status"], "finalized");
        }

        #[tokio::test]
        async fn legacy_vote_uses_only_its_original_terminal_receipt() {
            let hash = format!("0x{}", "11".repeat(32));
            let mut session = chain_session_with_context(serde_json::json!({
                "governance_terminal":"finalized_failed", "submitted_tx_hash":hash,
            }));
            let receipt = recover_legacy_vote_receipt(&session, &hash).await.unwrap().unwrap();
            assert_eq!(receipt["status"], "failed");
            assert_eq!(receipt["txHash"], hash);
            assert!(recover_legacy_vote_receipt(&session, &format!("0x{}", "22".repeat(32)))
                .await.unwrap().is_none());
            session.context["governance_terminal"] = serde_json::json!("pool_rejected");
            let receipt = recover_legacy_vote_receipt(&session, &hash).await.unwrap().unwrap();
            assert_eq!(receipt["status"], "pool_rejected");
        }

        #[test]
        fn funds_completed_receipt_is_read_only_and_bound_to_original_person_and_institution() {
            let modules = crate::modules::ModuleCatalog::new(None);
            let ctx=AdminAuthContext {private_application:false,wallet_epoch:"1".into(),person_cid:crate::testing::person_cid(),roles: vec![crate::authentication::login::AdminRole { code: "TREASURY".into(), province: None, city: None, town: None }],account_id:format!("0x{}","11".repeat(32)),institution_cid_number:"institution".into(),institution_code:"SFLP".into(),admin_level:None,family_name:String::new(),given_name:String::new(),scope_province_name:None,scope_city_name:None,scope_town_name:None,short_name:None};
            let mut session=chain_session_with_context(serde_json::json!({
                "origin_person_cid":ctx.person_cid,"origin_institution_cid":"institution","cid_number":"institution",
                "finalized_tx_hash":format!("0x{}","aa".repeat(32)),"finalized_block_number":99,"finalized_block_hash":format!("0x{}","bb".repeat(32))
            }));
            session.purpose=crate::institutions::PURPOSE_FUNDS_TRANSFER.into();
            let input=ChainSubmitInput {request_id:session.request_id.clone(),account_id:session.account_id.clone(),signature:"original".into()};
            assert!(completed_receipt(&modules, &session, &ctx, &input).is_err());
            session.consumed_at=Some(Utc::now());
            let receipt=completed_receipt(&modules, &session, &ctx, &input).unwrap();
            assert_eq!(receipt.tx_hash,format!("0x{}","aa".repeat(32))); assert_eq!(receipt.block_number,Some(99));
            for _ in 0..2 { assert!(completed_receipt(&modules, &session, &ctx, &input).is_ok()); }
            let mut other=ctx.clone();other.institution_cid_number="other".into();assert!(completed_receipt(&modules, &session, &other, &input).is_err());
            other=ctx.clone();other.person_cid="other".into();assert!(completed_receipt(&modules, &session, &other, &input).is_err());
            session.context["finalized_tx_hash"]=serde_json::json!("damaged");assert!(completed_receipt(&modules, &session, &ctx, &input).is_err());
        }
        #[test]
        fn persisted_module_receipt_uses_its_declared_purpose() {
            use crate::modules::test_support::{reserve_signing_description, signing_catalog};
            let ctx = crate::testing::governance_receipt_actor();
            let mut session = chain_session_with_context(serde_json::json!({
                "origin_person_cid": ctx.person_cid, "origin_institution_cid": ctx.institution_cid_number,
                "cid_number": ctx.institution_cid_number, "finalized_tx_hash": format!("0x{}", "aa".repeat(32)),
                "finalized_block_number": 99, "finalized_block_hash": format!("0x{}", "bb".repeat(32))
            }));
            session.account_id = ctx.account_id.clone();
            session.purpose = crate::governance::purpose("nrc").into();
            session.consumed_at = Some(Utc::now());
            let input = ChainSubmitInput {
                request_id: session.request_id.clone(), account_id: session.account_id.clone(),
                signature: "original".into(),
            };
            let declared = reserve_signing_description("nrc", "NRC");
            let modules = signing_catalog(declared.clone());
            assert_eq!(completed_receipt(&modules, &session, &ctx, &input).unwrap().block_number, Some(99));
            let mut disabled = declared;
            disabled.signing = Some(crate::modules::model::SigningDeclaration::default());
            assert!(completed_receipt(&signing_catalog(disabled), &session, &ctx, &input).is_err());
            assert!(completed_receipt(&signing_catalog(reserve_signing_description("prc", "PRC")),
                &session, &ctx, &input).is_err());
        }

        #[test]
        fn the_three_funds_purposes_keep_the_existing_receipt_recovery_path() {
            for purpose in [crate::institutions::PURPOSE_FUNDS_TRANSFER,crate::institutions::PURPOSE_FUNDS_FUND,crate::institutions::PURPOSE_FUNDS_SIGN] {
                assert!(funds_purpose(purpose));assert!(builtin_purposes().contains(&purpose));
            }
            assert!(!funds_purpose("INSTITUTION_ACCOUNT_CREATE")); assert!(!funds_purpose("unknown"));
        }
    };

    (transactions_submit) => {
        // 验证签名材料、调用尾随拒绝及提交不确定时的恢复锚点。 / Verify the signature material, call the tailing rejection, and submit the recovery anchor when it is uncertain.

        use codec::Encode;

        /// 材料构建离线自洽:同输入同产物,call 解码回等值,>256B 审阅载荷仍完整保留。 / Material construction offline self-consistent: the same input as the same artifacts, call decode back equal value, >256B review load is still fully retained.
        #[test]
        fn signing_material_roundtrip_and_hash_rule() {
            let call = runtime::RuntimeCall::System(frame_system::Call::remark {
                remark: vec![7u8; 8],
            });
            let call_data = call.encode();
            let genesis = [9u8; 32];
            let m = runtime::Transaction::build_signing_material(&call_data, &genesis, 5, 1, 1).expect("material");
            assert_eq!(m.call.encode(), call_data);
            // 小载荷也签署账户绑定的 V5 摘要，QR 保留完整审阅材料。 / The small load also signed the V5 summary of the account binding, and the QR kept the complete review materials.
            assert!(m.payload.len() <= 256);
            assert_eq!(
                m.signing_message(&[1; 32]),
                runtime::extrinsic::review_message(&[1; 32], &m.payload)
            );

            let big_call = runtime::RuntimeCall::System(frame_system::Call::remark {
                remark: vec![7u8; 400],
            });
            let big = runtime::Transaction::build_signing_material(&big_call.encode(), &genesis, 5, 1, 1)
                .expect("material");
            // 大载荷:QR 仍必须拿到完整审阅 payload；只有实际签名输入是 32 字节 blake2_256。 / Large load: QR must still get a complete review payload; only the actual signature input is 32-byte blake2_256.
            assert!(big.payload.len() > 256);
            assert_eq!(big.signing_message(&[1; 32]).len(), 32);
            assert_ne!(
                big.payload.as_slice(),
                big.signing_message(&[1; 32]).as_slice()
            );
        }

        #[test]
        fn tail_data_in_call_is_rejected() {
            let call = runtime::RuntimeCall::System(frame_system::Call::remark { remark: vec![] });
            let mut data = call.encode();
            data.push(0xff);
            assert!(runtime::Transaction::decode_runtime_call(&data).is_err());
        }

        #[test]
        fn locally_rejected_submit_has_no_hash_but_uncertainty_retains_it() {
            let rejected = super::ChainSubmitError::from("local signature rejected".to_string());
            assert_eq!(rejected.submitted_tx_hash(), None);

            let uncertain = super::ChainSubmitError::submitted_unconfirmed(
                "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
                "subscription dropped".to_string(),
            );
            assert_eq!(
                uncertain.submitted_tx_hash(),
                Some("0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            );
        }

        #[test]
        fn submission_preserves_explicit_pool_rejection_reason() {
            use subxt::{
                error::RpcError,
                ext::subxt_rpcs::{Error as RpcClientError, UserError},
            };
            let hash = format!("0x{}", "aa".repeat(32));
            let rpc_error = |code, data| {
                let error: UserError = serde_json::from_value(serde_json::json!({
                    "code": code,
                    "message": "Invalid Transaction",
                    "data": data,
                })).expect("RPC error");
                subxt::Error::Rpc(RpcError::ClientError(RpcClientError::User(error)))
            };

            let rejected = super::ChainSubmitError::from_submit_rpc(
                &hash, rpc_error(1010, Some("Insufficient balance")),
            );
            assert!(rejected.pool_rejected());
            assert_eq!(rejected.submitted_tx_hash(), Some(hash.as_str()));
            assert!(rejected.to_string().contains("Insufficient balance"));

            let without_data = super::ChainSubmitError::from_submit_rpc(
                &hash, rpc_error(1010, None),
            );
            assert!(without_data.pool_rejected());
            assert!(without_data.to_string().contains("Invalid Transaction"));

            for error in [
                subxt::Error::Rpc(RpcError::SubscriptionDropped),
                rpc_error(1013, Some("Already imported")),
            ] {
                let uncertain = super::ChainSubmitError::from_submit_rpc(&hash, error);
                assert!(!uncertain.pool_rejected());
                assert_eq!(uncertain.submitted_tx_hash(), Some(hash.as_str()));
            }
        }

    };

    (transactions_support) => {
        // 通用交易会话测试辅助，只在测试模式链接。 / General trading session test assistance, only linked in test mode.
        use super::*;
        use chrono::Duration;
        pub async fn recover_session_with_finalized_fixture(
            state: &AppState, id: &str, expected_hash: &str, success: Option<bool>,
        ) -> Result<bool, String> {
            let mut scanned = false;
            recover_chain_session_with(state, id, async |attempt| {
                assert_eq!(attempt.tx_hash, expected_hash);
                scanned = true;
                match success {
                    Some(false) => Err(chain_submit::FINALIZED_EXECUTION_FAILED.into()),
                    Some(true) => Ok(chain_submit::FinalizedRecoveryScan::Found(chain_submit::FinalizedChainSubmit {
                        tx_hash: expected_hash.into(),
                        block_number: attempt.from_block_number + 1,
                        block_hash: [0x55; 32],
                    })),
                    None => Ok(chain_submit::FinalizedRecoveryScan::Exhausted),
                }
            }).await?;
            Ok(scanned)
        }

        pub fn chain_session_with_context(context: serde_json::Value) -> ChainSignSession {
            ChainSignSession {
                request_id: "request-1".to_string(),
                purpose: builtin_purposes()[0].to_string(),
                account_id: "0x1111111111111111111111111111111111111111111111111111111111111111"
                    .to_string(),
                call_data: vec![],
                nonce: 3,
                signing_hash: "aa".repeat(32),
                context,
                expires_at: Utc::now() + Duration::minutes(10),
                consumed_at: None,
            }
        }
    };
}
