//! 机构链下人员、模块岗位和员工授权。钱包身份及管理资格使用现有链上只读核验。

use std::{collections::BTreeMap, sync::Arc};

use axum::{
    Extension, Form, Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
};
use nodeon::{
    ApiResponse, AppState, Db, api_error, require_admin_any,
    authentication::login::AdminAuthContext,
    chain_identity::read_citizen_identity_in_view,
    chain_runtime::FinalizedChainView,
};

/// 按模块列出上游原名及其是否可作为机构员工岗位分配。
pub type Catalog = BTreeMap<&'static str, (&'static str, &'static [(&'static str, bool)])>;
pub type Offboarding = Arc<dyn Fn(String, String) + Send + Sync>;
type Roles = Vec<(String, bool)>;
type SiteCatalog = BTreeMap<&'static str, (&'static str, Roles, bool)>;
type People = BTreeMap<String, Vec<(String, String)>>;

fn available_roles(
    module: &str,
    declared: &[(&str, bool)],
    site_roles: impl FnOnce() -> Result<Roles, String>,
) -> Result<Roles, String> {
    match module {
        "tuyufood" | "tuyuhotel" | "tuyufactory" => site_roles(),
        "tuyuticket" | "tuyutour" => Ok(declared.iter().map(|&(role, assignable)| (role.into(), assignable)).collect()),
        _ => Err("未知员工岗位来源".into()),
    }
}

fn institution_roles(db: &Db, cid: &str, module: &str, declared: &[(&str, bool)]) -> Result<Roles, String> {
    available_roles(module, declared, || Ok(db.store().frappe_roles(cid, module)?.into_iter().map(|role| {
        let assignable = role.assignable(declared);
        (role.name, assignable)
    }).collect()))
}

pub(super) fn routes(catalog: Catalog) -> Router<AppState> {
    Router::new()
        .route("/api/node/institutions/{cid_number}/staff", get(people))
        .route("/api/node/institutions/{cid_number}/staff/roles", get(roles))
        .route("/api/node/institutions/{cid_number}/staff/assign", post(assign))
        .route("/api/node/institutions/{cid_number}/staff/revoke", post(revoke))
        .layer(Extension(catalog))
}

async fn manager(state: &AppState, headers: &HeaderMap, institution: &str)
    -> Result<(AdminAuthContext, FinalizedChainView), Response>
{
    let actor = require_admin_any(state, headers)?;
    let denied = || api_error(StatusCode::FORBIDDEN, 1003, "当前账户没有本机构人员管理权限");
    if !actor.private_application || actor.institution_cid_number != institution {
        return Err(denied());
    }
    let view = FinalizedChainView::connect().await.map_err(|_| unavailable())?;
    if !nodeon::institutions::application_manager(institution, &actor.account_id, &view)
        .await.map_err(|_| unavailable())?
    {
        return Err(denied());
    }
    Ok((actor, view))
}

fn invalid(message: &str) -> Response {
    api_error(StatusCode::BAD_REQUEST, 1001, message)
}

fn unavailable() -> Response {
    api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "人员管理暂不可用")
}

fn initialize(db: &Db) -> Result<(), String> {
    db.with_client(|conn| {
        let ready: bool = conn.query_one("SELECT to_regclass('staff.assignment') IS NOT NULL", &[])
            .map_err(|error| error.to_string())?.get(0);
        if ready {
            return Ok(());
        }
        let mut tx = conn.transaction().map_err(|error| error.to_string())?;
        tx.query_one("SELECT pg_advisory_xact_lock(736814239)", &[]).map_err(|error| error.to_string())?;
        tx.batch_execute(
            "CREATE TABLE IF NOT EXISTS staff.person (person_cid TEXT PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS staff.assignment (
                assignment_id TEXT PRIMARY KEY,
                person_cid TEXT NOT NULL REFERENCES staff.person (person_cid),
                module_id TEXT NOT NULL, role_id TEXT NOT NULL,
                assigned_by TEXT NOT NULL, assigned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                revoked_by TEXT, revoked_at TIMESTAMPTZ
             );
             CREATE UNIQUE INDEX IF NOT EXISTS active_assignment
               ON staff.assignment (person_cid, module_id, role_id) WHERE revoked_at IS NULL;",
        ).map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())
    })
}

async fn roles(
    State(state): State<AppState>, Path(institution): Path<String>,
    headers: HeaderMap, Extension(catalog): Extension<Catalog>,
) -> Result<Json<ApiResponse<SiteCatalog>>, Response> {
    manager(&state, &headers, &institution).await?;
    let data = catalog.into_iter().map(|(module, (title, roles))| {
        let (entries, ready) = match institution_roles(&state.db, &institution, module, roles) {
            Ok(entries) => (entries, true),
            Err(_) => (roles.iter().map(|&(role, _)| (role.into(), false)).collect(), false),
        };
        (module, (title, entries, ready))
    }).collect();
    Ok(Json(ApiResponse { code: 0, message: "ok".into(), data }))
}

async fn people(
    State(state): State<AppState>, Path(institution): Path<String>, headers: HeaderMap,
) -> Result<Json<ApiResponse<People>>, Response> {
    manager(&state, &headers, &institution).await?;
    initialize(&state.db).map_err(|_| unavailable())?;
    let data = state.db.with_client(|conn| {
        let rows = conn.query(
            "SELECT p.person_cid, a.module_id, a.role_id FROM staff.person p
             LEFT JOIN staff.assignment a ON a.person_cid=p.person_cid AND a.revoked_at IS NULL
             ORDER BY p.person_cid, a.module_id, a.role_id", &[],
        ).map_err(|error| error.to_string())?;
        let mut data = People::new();
        for row in rows {
            let assignments = data.entry(row.get(0)).or_default();
            if let Some(module) = row.get::<_, Option<String>>(1) {
                assignments.push((module, row.get(2)));
            }
        }
        Ok(data)
    }).map_err(|_| unavailable())?;
    Ok(Json(ApiResponse { code: 0, message: "ok".into(), data }))
}

fn assignment(input: &BTreeMap<String, String>) -> Result<(String, &str, &str), Response> {
    let field = |name| input.get(name).map(String::as_str).filter(|value| !value.is_empty())
        .ok_or_else(|| invalid("任职信息不完整"));
    if input.len() != 3 {
        return Err(invalid("任职信息无效"));
    }
    let person = field("personCid")?;
    let canonical = nodeon::cid::canonical_person_search_cid(person)
        .filter(|value| value == person).ok_or_else(|| invalid("请输入有效的个人 CID"))?;
    Ok((canonical, field("moduleId")?, field("roleId")?))
}

async fn assign(
    State(state): State<AppState>, Path(institution): Path<String>, headers: HeaderMap,
    Extension(catalog): Extension<Catalog>, Form(input): Form<BTreeMap<String, String>>,
) -> Result<Json<ApiResponse<bool>>, Response> {
    let (actor, view) = manager(&state, &headers, &institution).await?;
    let (person, module, role) = assignment(&input)?;
    let (_, roles) = catalog.get(module).ok_or_else(|| invalid("未知员工岗位模块"))?;
    let assignable = institution_roles(&state.db, &institution, module, roles)
        .map_err(|_| unavailable())?.iter().any(|(name, assignable)| name == role && *assignable);
    if !assignable {
        return Err(invalid("该岗位不可任职"));
    }
    let identity = read_citizen_identity_in_view(&person, &view).await.map_err(|_| unavailable())?;
    if identity.active_binding().is_none() {
        return Err(invalid("该人员没有有效的链上钱包绑定"));
    }
    initialize(&state.db).map_err(|_| unavailable())?;
    state.db.with_client(|conn| {
        let mut tx = conn.transaction().map_err(|error| error.to_string())?;
        tx.execute("INSERT INTO staff.person (person_cid) VALUES ($1) ON CONFLICT DO NOTHING", &[&person])
            .map_err(|error| error.to_string())?;
        tx.execute(
            "INSERT INTO staff.assignment (assignment_id, person_cid, module_id, role_id, assigned_by)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (person_cid,module_id,role_id) WHERE revoked_at IS NULL DO NOTHING",
            &[&uuid::Uuid::new_v4().to_string(), &person, &module, &role, &actor.person_cid],
        ).map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())
    }).map_err(|_| unavailable())?;
    Ok(Json(ApiResponse { code: 0, message: "ok".into(), data: true }))
}

async fn revoke(
    State(state): State<AppState>, Path(institution): Path<String>, headers: HeaderMap,
    Extension(catalog): Extension<Catalog>, offboarding: Option<Extension<Offboarding>>,
    Form(input): Form<BTreeMap<String, String>>,
) -> Result<Json<ApiResponse<bool>>, Response> {
    let (actor, _) = manager(&state, &headers, &institution).await?;
    let (person, module, role) = assignment(&input)?;
    if !catalog.contains_key(module) { return Err(invalid("未知员工岗位模块")); }
    initialize(&state.db).map_err(|_| unavailable())?;
    let changed = state.db.with_client(|conn| conn.execute(
        "UPDATE staff.assignment SET revoked_at=now(), revoked_by=$4
         WHERE person_cid=$1 AND module_id=$2 AND role_id=$3 AND revoked_at IS NULL",
        &[&person, &module, &role, &actor.person_cid],
    ).map_err(|error| error.to_string())).map_err(|_| unavailable())?;
    // 任职写入提交后再处理上游停用。退出旧会话始终以任职记录为准。
    if changed != 0 && module == "tuyutour" {
        if let Some(Extension(offboarding)) = offboarding {
            offboarding(institution, person);
        }
    }
    Ok(Json(ApiResponse { code: 0, message: "ok".into(), data: true }))
}

/// 模块宿主须使用已定位的本机构工作库。每次授予岗位有新标识，撤职后重授也不会恢复旧会话。
pub fn authorization(db: &Db, institution: &str, person: &str, module: &str)
    -> Result<Vec<(String, String)>, String>
{
    if db.worker_subject() != Some(institution) {
        return Err("员工授权的机构范围不符".into());
    }
    db.with_client(|conn| {
        if !conn.query_one("SELECT to_regclass('staff.assignment') IS NOT NULL", &[])
            .map_err(|error| error.to_string())?.get::<_, bool>(0)
        {
            return Ok(Vec::new());
        }
        conn.query(
            "SELECT role_id, assignment_id FROM staff.assignment
             WHERE person_cid=$1 AND module_id=$2 AND revoked_at IS NULL ORDER BY role_id",
            &[&person, &module],
        ).map(|rows| rows.iter().map(|row| (row.get(0), row.get(1))).collect())
            .map_err(|error| error.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_business_roles_do_not_require_a_frappe_site() {
        for (module, protected, usable) in [("tuyuticket", "SUPERADMIN", "VIEWER"), ("tuyutour", "owner", "editor")] {
            let roles = available_roles(module, &[(protected, false), (usable, true)], || {
                panic!("固定岗位不应读取 Frappe 站点")
            }).unwrap();
            assert_eq!(roles, [(protected.to_owned(), false), (usable.to_owned(), true)]);
        }
    }

    #[test]
    fn dynamic_roles_require_the_current_site_and_unknown_modules_fail_closed() {
        for module in ["tuyufood", "tuyuhotel", "tuyufactory"] {
            assert!(available_roles(module, &[("staff", true)], || Err("站点未就绪".into())).is_err());
        }
        assert!(available_roles("unknown", &[("staff", true)], || Ok(Vec::new())).is_err());
    }
}
