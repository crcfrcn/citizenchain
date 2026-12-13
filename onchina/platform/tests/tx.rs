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
            builtin.call_data = vec![30, 8];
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
            builtin.call_data = vec![30, 11];
            assert_eq!(
                recheck_business_submit_authorization(&host, &ctx, &builtin)
                    .await
                    .unwrap_err()
                    .status(),
                StatusCode::GONE
            );
            builtin.call_data = vec![30, 8];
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
        async fn stale_signing_revision_is_rejected_before_any_business_or_chain_call() {
            let state = AppState {
                db: Db::empty_for_route_test(),
                rate_limiter: Arc::new(LocalRateLimiter::new()),
                modules: Arc::new(crate::modules::ModuleCatalog::new(None)),
            };
            let ctx = AdminAuthContext {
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
                // 退役钱包操作call 10始终拒绝，空治理动作也不能通过写入门。 / The retired wallet operation call 10 has always been rejected, and the empty governance action cannot be written through the introduction.
                assert!(validate_institution_write(&[pallet, 10, 0]).is_err());
                let empty = entitybase::InstitutionGovernanceAction {
                    role_mutations: vec![],
                    assignment_changes: vec![],
                    legal_representative_change: None,
                };
                let mut call = vec![pallet, 8];
                call.extend((b"CID".to_vec(), empty, b"ACTOR".to_vec(), b"ROLE".to_vec()).encode());
                assert!(validate_institution_write(&call).is_err());
                let action = entitybase::InstitutionRoleRegistration {
                    assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                        role_code: b"R1".to_vec(),
                        assignments: vec![],
                    }],
                };
                let mut call = vec![pallet, 9];
                call.extend(
                    (
                        b"CID".to_vec(),
                        action,
                        b"ACTOR".to_vec(),
                        b"ROLE".to_vec(),
                        [0u8; 32],
                    )
                        .encode(),
                );
                assert_eq!(
                    validate_institution_write(&call).unwrap(),
                    Some((b"ACTOR".to_vec(), b"ROLE".to_vec()))
                );
                call.push(0);
                assert!(validate_institution_write(&call).is_err());
            }
            assert_eq!(validate_institution_write(&[48, 9, 0]).unwrap(), None);
        }

        #[test]
        fn legacy_policy_write_rejects_even_formerly_valid_payloads() {
            use codec::Encode;
            let action = entitybase::InstitutionPolicyAction {
                permission_changes: vec![],
                threshold: Some(2),
            };
            for pallet in [30, 31] {
                let mut call = vec![pallet, 11];
                call.extend((
                    b"institution".to_vec(),
                    &action,
                    b"R_GOV".to_vec(),
                    [7u8; 32],
                ).encode());
                assert!(validate_institution_write(&call).is_err());
            }
        }

        #[test]
        fn funds_completed_receipt_is_read_only_and_bound_to_original_person_and_institution() {
            let ctx=AdminAuthContext {wallet_epoch:"1".into(),person_cid:crate::testing::person_cid(),roles: vec![crate::authentication::login::AdminRole { code: "TREASURY".into(), province: None, city: None, town: None }],account_id:format!("0x{}","11".repeat(32)),institution_cid_number:"institution".into(),institution_code:"SFLP".into(),admin_level:None,family_name:String::new(),given_name:String::new(),scope_province_name:None,scope_city_name:None,scope_town_name:None,short_name:None};
            let mut session=chain_session_with_context(serde_json::json!({
                "origin_person_cid":ctx.person_cid,"origin_institution_cid":"institution","cid_number":"institution",
                "finalized_tx_hash":format!("0x{}","aa".repeat(32)),"finalized_block_number":99,"finalized_block_hash":format!("0x{}","bb".repeat(32))
            }));
            session.purpose=crate::institutions::PURPOSE_FUNDS_TRANSFER.into();
            let input=ChainSubmitInput {request_id:session.request_id.clone(),account_id:session.account_id.clone(),signature:"original".into()};
            assert!(funds_receipt(&session,&ctx,&input).is_err());
            session.consumed_at=Some(Utc::now());
            let receipt=funds_receipt(&session,&ctx,&input).unwrap();
            assert_eq!(receipt.tx_hash,format!("0x{}","aa".repeat(32))); assert_eq!(receipt.block_number,Some(99));
            for _ in 0..2 { assert!(funds_receipt(&session,&ctx,&input).is_ok()); }
            let mut other=ctx.clone();other.institution_cid_number="other".into();assert!(funds_receipt(&session,&other,&input).is_err());
            other=ctx.clone();other.person_cid="other".into();assert!(funds_receipt(&session,&other,&input).is_err());
            session.context["finalized_tx_hash"]=serde_json::json!("damaged");assert!(funds_receipt(&session,&ctx,&input).is_err());
        }
        #[test]
        fn only_the_four_funds_purposes_use_the_receipt_recovery_path() {
            for purpose in [crate::institutions::PURPOSE_FUNDS_TRANSFER,crate::institutions::PURPOSE_FUNDS_FUND,crate::institutions::PURPOSE_FUNDS_VOTE] {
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
            let m = chain_signing::build_signing_material(&call_data, &genesis, 5, 1, 1).expect("material");
            assert_eq!(m.call.encode(), call_data);
            // 小载荷也签署账户绑定的 V5 摘要，QR 保留完整审阅材料。 / The small load also signed the V5 summary of the account binding, and the QR kept the complete review materials.
            assert!(m.payload.len() <= 256);
            assert_eq!(
                m.signing_message(&[1; 32]),
                chain_signing::mldsa::review_message(&[1; 32], &m.payload)
            );

            let big_call = runtime::RuntimeCall::System(frame_system::Call::remark {
                remark: vec![7u8; 400],
            });
            let big = chain_signing::build_signing_material(&big_call.encode(), &genesis, 5, 1, 1)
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
            assert!(chain_signing::decode_runtime_call(&data).is_err());
        }

        #[test]
        fn locally_rejected_submit_has_no_hash_but_uncertainty_retains_it() {
            let rejected = super::ChainSubmitError::from("dry-run rejected".to_string());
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
        fn identity_submission_preserves_explicit_pool_rejection_reason() {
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
                super::SubmissionCheck::Identity, &hash, rpc_error(1010, Some("Insufficient balance")),
            );
            assert!(rejected.identity_pool_rejected());
            assert_eq!(rejected.submitted_tx_hash(), Some(hash.as_str()));
            assert!(rejected.to_string().contains("Insufficient balance"));

            let without_data = super::ChainSubmitError::from_submit_rpc(
                super::SubmissionCheck::Identity, &hash, rpc_error(1010, None),
            );
            assert!(without_data.identity_pool_rejected());
            assert!(without_data.to_string().contains("Invalid Transaction"));

            for (policy, error) in [
                (super::SubmissionCheck::Identity, subxt::Error::Rpc(RpcError::SubscriptionDropped)),
                (super::SubmissionCheck::Identity, rpc_error(1013, Some("Already imported"))),
                (super::SubmissionCheck::DryRun, rpc_error(1010, Some("Insufficient balance"))),
            ] {
                let uncertain = super::ChainSubmitError::from_submit_rpc(policy, &hash, error);
                assert!(!uncertain.identity_pool_rejected());
                assert_eq!(uncertain.submitted_tx_hash(), Some(hash.as_str()));
            }
        }

        #[test]
        fn direct_submission_checks_require_matching_purpose_and_call() {
            use crate::transactions::handler::test_support::chain_session_with_context;

            let mut session = chain_session_with_context(serde_json::json!({}));
            for call in [0, 1, 12] {
                session.purpose = "CITIZEN_IDENTITY_PUSH".into();
                session.call_data = vec![10, call];
                assert_eq!(super::SubmissionCheck::for_session(&session).rpc_method(), None);
                session.purpose = "CITIZEN_ADMIN_REBIND".into();
                assert_eq!(super::SubmissionCheck::for_session(&session).rpc_method(), Some("system_dryRun"));
            }
            session.purpose = "CITIZEN_IDENTITY_PUSH".into();
            for call in [vec![10, 2], vec![10, 7], vec![23, 3], vec![10], vec![]] {
                session.call_data = call;
                assert_eq!(super::SubmissionCheck::for_session(&session).rpc_method(), Some("system_dryRun"));
            }
            for (purpose, call) in [
                (crate::institutions::PURPOSE_INSTITUTION_APPOINTMENT, 13),
                (crate::institutions::PURPOSE_INSTITUTION_CONFIGURATION, 14),
            ] {
                session.purpose = purpose.into();
                for pallet in [30, 31] {
                    session.call_data = vec![pallet, call];
                    assert_eq!(super::SubmissionCheck::for_session(&session).rpc_method(), None);
                    session.call_data = vec![pallet, 12];
                    assert_eq!(super::SubmissionCheck::for_session(&session).rpc_method(), Some("system_dryRun"));
                }
            }
            assert_eq!(super::SubmissionCheck::DryRun.rpc_method(), Some("system_dryRun"));
        }
    };

    (transactions_support) => {
        // 通用交易会话测试辅助，只在测试模式链接。 / General trading session test assistance, only linked in test mode.
        use super::*;
        use chrono::Duration;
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
