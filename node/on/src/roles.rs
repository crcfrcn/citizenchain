//! 通过本节点绑定读取会话岗位和资料访问授权。

use crate::{authentication::{login::{AdminAuthContext, AdminRole}, repo}, Db};
use onpsql::institution::roles as storage;

const VIEW_PROFILE: &str = "VIEW_INSTITUTION_PROFILE";

pub(crate) fn is_local(code: &str) -> bool {
    code.starts_with("LOCAL_")
}

pub fn memberships(
    db: &Db,
    institution: &str,
    person: &str,
) -> Result<Vec<AdminRole>, String> {
    db.with_client(|conn| {
        let Some(binding) = repo::get_active_node_binding_conn(conn)? else { return Ok(vec![]) };
        if binding.institution_cid_number != institution { return Ok(vec![]) }
        Ok(storage::member_roles(conn, &binding.binding_id, institution, person)?
            .into_iter().map(|code| AdminRole { code, province: None, city: None, town: None }).collect())
    })
}

pub(crate) async fn login_memberships(
    db: &Db, person: &str, view: &crate::chain_runtime::FinalizedChainView,
    module: Option<&str>,
) -> Result<Vec<crate::chain_runtime::ActiveMembership>, String> {
    if !db.store.is_routed() { return bound_memberships(db, person, view).await; }
    use onpsql::institution::Application;
    let applications = match module {
        Some(id) => vec![Application::from_module(id)?],
        None => vec![Application::Registry, Application::Public, Application::Private,
                     Application::Legislation, Application::Judicial, Application::Courtyard],
    };
    let mut result = Vec::new();
    for module in applications {
        for cid in db.store.subjects(module)? {
            let worker = db.worker_database(&cid, module)?;
            result.extend(bound_memberships(&worker, person, view).await?);
        }
    }
    Ok(result)
}

async fn bound_memberships(
    db: &Db, person: &str, view: &crate::chain_runtime::FinalizedChainView,
) -> Result<Vec<crate::chain_runtime::ActiveMembership>, String> {
    let Some(binding) = repo::active_node_binding(db)? else {
        return Ok(vec![]);
    };
    let Some(institution_code) =
        genesis::cid::code::institution_code_from_str(&binding.institution_code)
    else {
        return Err("invalid bound institution code".into());
    };
    let roles = memberships(db, &binding.institution_cid_number, person)?;
    if roles.is_empty() {
        return Ok(Vec::new());
    }
    let (owner, institution) = crate::institutions::login_institution_at(&binding.institution_cid_number, view).await?;
    Ok(roles.into_iter()
        .map(|role| crate::chain_runtime::ActiveMembership {
            short_name: crate::institutions::institution_login_name(&institution),
            owner,
            institution_code,
            cid_number: binding.institution_cid_number.clone(),
            person_cid: person.to_owned(),
            role_name: role.code.clone(),
            role_code: role.code,
            town_code: institution.town_code.clone(),
        })
        .collect())
}

pub fn permissions(db: &Db, ctx: &AdminAuthContext) -> Result<Vec<String>, String> {
    db.with_client(|conn| {
        let Some(binding) = repo::get_active_node_binding_conn(conn)? else { return Ok(vec![]) };
        if binding.institution_cid_number != ctx.institution_cid_number { return Ok(vec![]) }
        let roles: Vec<_> = ctx.roles.iter().filter(|r| is_local(&r.code)).map(|r| r.code.as_str()).collect();
        storage::permissions(conn, &binding.binding_id, &ctx.institution_cid_number, &roles, &ctx.person_cid)
    })
}

pub(crate) fn profile_allowed(permissions: &[String]) -> bool {
    permissions.iter().any(|p| p == VIEW_PROFILE)
}
