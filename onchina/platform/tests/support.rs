//! 公共真实Router测试构造，调用原生产分发器。 / Public real Router test structure, call the original production distributor.
use super::*;
#[cfg(test)]
use axum::http::HeaderMap;
pub fn router_for(module: Arc<dyn modules::model::ModuleBusiness>) -> Router {
    build_routes(AppState {
        db: Db::empty_for_route_test(),
        rate_limiter: Arc::new(LocalRateLimiter::new()),
        modules: Arc::new(modules::ModuleCatalog::new(Some(module))),
    })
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
        "bindingRevision":"1","personCid":person_cid(),"roleCode":"REGISTRAR","accountId":actor,"institutionCode":"FRG","candidateId":"fixture-candidate",
        "institutionCidNumber":institution,"adminLevel":"NATIONAL","familyName":"测","givenName":"试",
        "scopeProvinceName":"贵州省","scopeCityName":null,"scopeTownName":null,"cidShortName":"联邦注册局",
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
    *db.role_snapshot.lock().unwrap() = Some(session.context());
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
                role_code: session.role_code.as_bytes().to_vec(),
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
pub fn person_cid() -> String {
    person_for("CTZN", "onchina-person-fixture")
}
pub fn person_for(kind: &str, tag: &str) -> String {
    primitives::cid::generator::generate_cid_number(
        primitives::cid::generator::GenerateCidNumberInput {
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
