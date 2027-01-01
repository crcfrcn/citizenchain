#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;

#[test]
fn presidential_and_system_flows_reject_crossed_modes_targets_and_roles() {
    use appointments::Flow::{Presidential, System};
    for (mode, own) in [(None, true), (Some(0), false), (Some(1), true), (Some(1), false)] {
        assert!(!Presidential.accepts(mode, own));
        assert!(!System.accepts(mode, own));
    }
    assert!(Presidential.accepts(None, false));
    assert!(System.accepts(Some(0), true));
    assert!(!Presidential.accepts(Some(0), true));
    assert!(!System.accepts(None, false));
    let administrator = std::str::from_utf8(entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR).unwrap();
    assert!(Presidential.allows_role("LR") && Presidential.allows_role("PRESIDENT"));
    assert!(System.allows_role("LR") && System.allows_role(administrator));
    assert!(!Presidential.allows_role(administrator));
    assert!(!System.allows_role("PRESIDENT"));
    let system = serde_json::json!(0);
    let historical = serde_json::json!(1);
    assert!(appointments::bound_call_matches(None, &[30, 2]));
    assert!(appointments::bound_call_matches(Some(&system), &[15, 0]));
    assert!(appointments::bound_call_matches(Some(&historical), &[15, 1]));
    assert!(!appointments::bound_call_matches(None, &[15, 0]));
    assert!(!appointments::bound_call_matches(Some(&system), &[30, 2]));
    assert!(!appointments::bound_call_matches(Some(&system), &[15, 1]));
}

#[test]
fn manifest_owns_presidential_routes_and_signature_purpose() {
    let module = Courtyard.describe();
    assert_eq!(module.id, "courtyard");
    assert_eq!(module.frontend_workspace.as_deref(), Some("CourtyardWorkspace"));
    assert_eq!(module.workspaces.keys().map(String::as_str).collect::<Vec<_>>(), ["PRS"]);
    assert_eq!(module.purposes, [appointments::PURPOSE, appointments::configuration::PURPOSE]);
    let fixture: Vec<serde_json::Value> = serde_json::from_str(include_str!("routes.json")).unwrap();
    let expected = fixture.into_iter().map(|row| {
        assert_eq!(row["owner"], "courtyard");
        assert_eq!(row["group"], "institution");
        let path = row["path"].as_str().unwrap().to_owned();
        let methods = row["methods"].as_array().unwrap().iter()
            .map(|method| method.as_str().unwrap().to_ascii_uppercase()).collect();
        (path, methods)
    }).collect::<std::collections::BTreeMap<String, Vec<String>>>();
    let actual = module.routes.into_iter().map(|route| {
        assert_eq!(route.group, "institution");
        (route.path, route.methods)
    }).collect::<std::collections::BTreeMap<_,_>>();
    assert_eq!(actual, expected);
}

#[tokio::test]
#[ignore = "由塔塔交付 PostgreSQL 19.0 独占 Unix 套接字测试实例"]
async fn courtyard_approval_and_receipt_are_immutable() {
    let url = std::env::var("ONPSQL_TEST_COURTYARD_URL").unwrap();
    let config: postgres::Config = url.parse().unwrap();
    assert_eq!(config.get_dbname(), Some("onpsql_test_courtyard"));
    assert!(matches!(config.get_hosts(), [postgres::config::Host::Unix(path)]
        if path.starts_with("/tmp") || path.starts_with("/private/tmp")));
    let store = onpsql::Store::open(&url).unwrap();
    let state = nodeon::application_state(store.clone()).unwrap();
    let cid = std::str::from_utf8(entitybase::institution::presidential_office_cid()).unwrap();
    let application = onpsql::institution::Application::Courtyard;
    store.scope(cid, application, async {
        use nodeon::chain_submit::FinalizedChainSubmit;
        use nodeon::transactions::session::SessionLease;
        use onpsql::institution::appointment;
        use serde_json::json;

        let decision = uuid::Uuid::new_v4().to_string();
        let request = "fixture-request";
        let body = json!({"target":"fixture-target","action":"appoint"});
        let tampered = json!({"target":"fixture-target","action":"remove"});
        // 同一人兼任时，两个岗位批准仍分别保存。
        let one = json!([{"roleCode":"LR","personCid":"fixture-person"}]);
        let two = json!([one[0],{"roleCode":"PRESIDENT","personCid":"fixture-person"}]);
        let account = format!("0x{}", "11".repeat(32));
        let finalized_hash = "fixture-finalized";
        state.db.with_client(|conn| {
            assert!(appointment::save(conn, &decision, &body, &one, None)?);
            let first = appointment::find(conn, &decision)?.unwrap();
            assert_eq!(first.approval_list, one);
            assert!(first.request_id.is_none());
            assert!(!appointment::save(conn, &decision, &body, &json!([]), None)?);
            assert!(!appointment::save(conn, &decision, &tampered, &two, Some(request))?);
            assert!(appointment::save(conn, &decision, &body, &two, Some(request))?);
            assert!(!appointment::save(conn, &decision, &body, &two, Some("different"))?);
            assert!(appointment::matches_submission(conn, &decision, request, &body, &two)?);
            assert!(!appointment::matches_submission(conn, &decision, request, &body, &one)?);
            assert!(!appointment::matches_submission(conn, &decision, "different", &body, &two)?);
            assert!(!appointment::record_failure(conn, &decision, "different", "fixture-failure")?);
            assert!(appointment::list(conn)?[0].unsubmitted_session_unavailable);

            // 只在独占数据库中准备绑定、期满会话与交易锚点，不发起链上签名或提交。
            conn.execute(
                "INSERT INTO binding(binding_id,candidate_id,institution_code,institution_cid,bound_account,bound_at,state_code)
                 VALUES('fixture-binding','fixture-candidate','PRS',$1,$2,now(),'ACTIVE')",
                &[&cid, &account],
            ).unwrap();
            let context = json!({
                "origin_binding_id":"fixture-binding",
                "module":{"decisionId":decision,"body":body,"approvals":two},
            });
            conn.execute(
                "INSERT INTO signing(request_id,sign_purpose,account_id,call_data,nonce_value,signing_hash,context_json,expires_at)
                 VALUES($1,$2,$3,'00',0,'fixture-signing-hash',$4,now()-interval '1 minute')",
                &[&request, &appointments::PURPOSE, &account, &context],
            ).unwrap();
            assert!(appointment::list(conn)?[0].unsubmitted_session_unavailable);
            for key in ["submitted_tx_hash", "finalized_tx_hash"] {
                let mut anchored = context.clone();
                anchored[key] = json!(finalized_hash);
                conn.execute("UPDATE signing SET context_json=$2 WHERE request_id=$1", &[&request, &anchored]).unwrap();
                assert!(!appointment::list(conn)?[0].unsubmitted_session_unavailable);
            }

            let failed = uuid::Uuid::new_v4().to_string();
            assert!(appointment::save(conn, &failed, &body, &one, Some("failed-request"))?);
            assert!(appointment::record_failure(conn, &failed, "failed-request", "fixture-failure")?);
            assert!(appointment::record_failure(conn, &failed, "failed-request", "fixture-failure")?);
            assert!(!appointment::record_failure(conn, &failed, "failed-request", "other-failure")?);
            assert!(!appointment::matches_submission(conn, &failed, "failed-request", &body, &one)?);
            let rows = appointment::list(conn)?;
            assert_eq!(rows.iter().find(|row| row.record.request_id.as_deref() == Some("failed-request"))
                .unwrap().failure_reason.as_deref(), Some("fixture-failure"));
            let mut tx = conn.transaction().unwrap();
            assert!(!appointment::complete(&mut tx, &failed, "failed-request", finalized_hash, 42)?);
            assert!(!appointment::complete(&mut tx, &decision, "different", finalized_hash, 42)?);
            tx.rollback().unwrap();
            Ok(())
        }).unwrap();

        let session = state.db.find_chain_sign_session(request).unwrap().unwrap();
        let lease = SessionLease::acquire(&state.db, request).unwrap().unwrap();
        let wrong = FinalizedChainSubmit { tx_hash: "wrong-hash".into(), block_number: 41, block_hash: [0; 32] };
        // 未匹配会话最终锚点时，宿主在写入决定回执之后拒绝消费会话，整笔事务回滚。
        assert!(appointments::commit_receipt(&state.db, &session, &lease, &wrong).is_err());
        assert!(state.db.find_chain_sign_session(request).unwrap().unwrap().consumed_at.is_none());
        state.db.with_client(|conn| {
            assert!(appointment::find(conn, &decision)?.unwrap().receipt_hash.is_none());
            Ok(())
        }).unwrap();

        let finalized = FinalizedChainSubmit { tx_hash: finalized_hash.into(), block_number: 42, block_hash: [1; 32] };
        assert!(appointments::commit_receipt(&state.db, &session, &lease, &finalized).unwrap().is_none());
        assert!(state.db.find_chain_sign_session(request).unwrap().unwrap().consumed_at.is_some());
        state.db.with_client(|conn| {
            let receipt = appointment::find(conn, &decision)?.unwrap();
            assert_eq!(receipt.receipt_hash.as_deref(), Some(finalized_hash));
            assert_eq!(receipt.receipt_block, Some(42));
            let mut tx = conn.transaction().unwrap();
            assert!(!appointment::complete(&mut tx, &decision, request, "another-hash", 43)?);
            tx.rollback().unwrap();
            Ok(())
        }).unwrap();
    }).await.unwrap();
}

#[test]
fn external_appointment_keeps_vacant_fixed_administrator_without_expanding_roles() {
    use nodeon::institutions::GovernanceRole;
    let fixture: serde_json::Value = serde_json::from_str(include_str!("appointment-flow.json")).unwrap();
    let roles = fixture["federalRoleCatalog"].as_array().unwrap().iter().map(|row| GovernanceRole {
        role_code: row["code"].as_str().unwrap().into(),
        role_name: row["name"].as_str().unwrap().into(),
        term_required: false,
        seats: 4,
        seat_pending: false,
        active: row["active"].as_bool().unwrap(),
        fixed: true,
        assignment_locked: true,
        catalog_only: row["catalogOnly"].as_bool().unwrap(),
        min_assignments: 0,
        max_assignments: 4,
        permissions: vec![],
        assignments: vec![],
    }).collect::<Vec<_>>();
    let external = appointments::appointment_role_choices(&roles, false);
    assert_eq!(external.iter().map(|r| r.role_code.as_str()).collect::<Vec<_>>(), ["LR", std::str::from_utf8(entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR).unwrap()]);
    // Runtime 快照会合成系统管理员定义；该标志与是否有人任职无关。
    assert!(external[1].assignments.is_empty());
    let mut inactive = roles.clone();
    inactive[1].active = false;
    assert_eq!(appointments::appointment_role_choices(&inactive, false).len(), 1);
    let own = appointments::appointment_role_choices(&roles, true);
    assert_eq!(own.iter().map(|r| r.role_code.as_str()).collect::<Vec<_>>(), ["LR", std::str::from_utf8(entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR).unwrap(), "ACCOUNT_ADMINISTRATOR"]);
}

#[tokio::test]
#[ignore = "显式交付本机回环 WSS 与公开证书；只读核对联邦注册局固定岗位"]
async fn live_federal_registry_fixed_administrator_is_selectable() {
    let endpoint = nodeon::chain_url::chain_ws_url().unwrap();
    assert!(endpoint.starts_with("wss://127.0.0.1:"));
    assert!(std::env::var_os("ONCHAIN_LOCAL_RPC_CERTIFICATE").is_some());
    let view = nodeon::chain_runtime::FinalizedChainView::connect().await.unwrap();
    let roles = appointments::target_roles(&view, genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID, false, onstate::access::admin_policy().specialized_roles)
        .await.unwrap();
    assert_eq!(roles.iter().map(|r| r.role_code.as_str()).collect::<Vec<_>>(), ["LR", std::str::from_utf8(entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR).unwrap()]);
    let administrator = &roles[1];
    assert!(administrator.assignment_locked && administrator.max_assignments > 0);
    println!("最终块 {}：系统管理员仅目录项={}，任职数 {}", view.block_height(), administrator.catalog_only, administrator.assignments.len());
}
