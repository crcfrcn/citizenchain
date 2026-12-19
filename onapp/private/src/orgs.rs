//! 私权机构的机构资料、账户、岗位和治理仅面向当前机构。

use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use onstate::{AppState, api_error, authentication::login::require_admin_session};

fn private_application_path_code(code: &str) -> bool {
    genesis::cid::code::institution_code_from_str(code)
        .is_some_and(|code| genesis::cid::code::is_private_legal_code(&code)
            || genesis::cid::code::is_unincorporated_code(&code))
}

/// 私权工作台的本地业务入口和通用认证路由。
pub fn allows(method: &str, path: &str) -> bool {
    match (method, path) {
        ("POST", "/api/admin/auth/qr/sign-request" | "/api/admin/auth/qr/complete" |
            "/api/admin/auth/logout" | "/api/admin/auth/passkey/register/begin" |
            "/api/admin/auth/passkey/register/finish" | "/api/admin/auth/passkey/assert/begin" |
            "/api/admin/auth/passkey/assert/finish" | "/api/admin/institution/configuration/prepare" |
            "/api/admin/institution/appointment/prepare" | "/api/admin/institution/governance/prepare" |
            "/api/admin/chain/submit" | "/api/admin/actions/prepare" | "/api/admin/actions/commit")
        | ("GET", "/api/admin/auth/qr/result" | "/api/admin/auth/check" |
            "/api/admin/auth/passkey/status" | "/api/admin/own-institution" |
            "/api/public/cid/labels") => return true,
        _ => {}
    }
    if let Some(id) = path.strip_prefix("/api/institutions/legal-representative/photo/") {
        return method == "GET" && uuid::Uuid::parse_str(id).is_ok();
    }
    let Some(path) = path.strip_prefix("/api/institutions/") else { return false };
    let parts: Vec<_> = path.split('/').collect();
    let Some(cid) = parts.first() else { return false };
    if !genesis::cid::number::parse_cid_number_parts(cid).is_ok_and(|parts|
        private_application_path_code(&parts.institution_code_text)) {
        return false;
    }
    match (method, &parts[1..]) {
        ("GET", [] | ["governance"] | ["accounts"] | ["account-operations"] |
            ["funds"] | ["funds", "proposals"])
        | ("POST", ["account", "create"] | ["funds", "quote"] | ["funds", "prepare"] |
            ["funds", "sign", "prepare"]) => true,
        ("DELETE", ["account", name]) => !name.is_empty(),
        _ => false,
    }
}

/// 路由与机构可见范围由私权模块声明，复用的是共用机构操作。
pub(super) fn routes() -> axum::Router<AppState> {
    use onstate::{institution_operation, InstitutionOperation::*};
    [
        ("/api/admin/own-institution", Own),
        ("/api/institutions/{cid_number}/governance", Governance),
        ("/api/admin/institution/governance/prepare", PrepareGovernance),
        ("/api/admin/institution/appointment/prepare", PrepareAppointment),
        ("/api/admin/institution/configuration/prepare", PrepareConfiguration),
        ("/api/institutions/legal-representative/photo/{photo_id}", Photo),
        ("/api/institutions/{cid_number}", Detail),
        ("/api/institutions/{cid_number}/account/create", CreateAccount),
        ("/api/institutions/{cid_number}/accounts", Accounts),
        ("/api/institutions/{cid_number}/account-operations", AccountOperations),
        ("/api/institutions/{cid_number}/account/{account_name}", DeleteAccount),
        ("/api/institutions/{cid_number}/funds", Funds),
        ("/api/institutions/{cid_number}/funds/quote", FundsQuote),
        ("/api/institutions/{cid_number}/funds/prepare", FundsPrepare),
        ("/api/institutions/{cid_number}/funds/proposals", FundsProposals),
        ("/api/institutions/{cid_number}/funds/sign/prepare", FundsSign),
        ("/api/admin/actions/prepare", PrepareAction),
        ("/api/admin/actions/commit", CommitAction),
        ("/api/admin/chain/submit", Submit),
    ].into_iter().fold(axum::Router::new(), |router, (path, operation)| {
        router.route(path, institution_operation(operation))
    })
}

fn requested_institution(path: &str) -> Option<&str> {
    let path = path.strip_prefix("/api/institutions/")?;
    let cid = path.split('/').next()?;
    (cid != "legal-representative").then_some(cid)
}

pub(super) async fn own_institution(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if !allows(request.method().as_str(), request.uri().path()) {
        return api_error(StatusCode::NOT_FOUND, 1004, "私权机构接口不存在");
    }
    if let Some(cid) = requested_institution(request.uri().path()) {
        let context = match require_admin_session(&state, request.headers()) {
            Ok(context) => context,
            Err(response) => return response,
        };
        if !context.private_application || context.institution_cid_number != cid {
            return api_error(StatusCode::FORBIDDEN, 1003, "只允许访问当前私权机构");
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_scope_applies_to_accounts_and_governance() {
        for path in ["/api/institutions/cid-a", "/api/institutions/cid-a/accounts",
            "/api/institutions/cid-a/governance", "/api/institutions/cid-a/funds/sign/prepare"] {
            assert_eq!(requested_institution(path), Some("cid-a"));
        }
        assert_eq!(requested_institution("/api/institutions/legal-representative/photo/photo"), None);
        assert_eq!(requested_institution("/api/admin/auth/check"), None);
    }
}
