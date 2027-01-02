//! 机构管理的资料、账户、岗位和治理仅面向当前机构。

use axum::{
    extract::Request,
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use nodeon::{AppState, api_error};

fn private_application_path_code(code: &str) -> bool {
    genesis::cid::code::institution_code_from_str(code)
        .is_some_and(|code| genesis::cid::code::is_private_legal_code(&code)
            || genesis::cid::code::is_unincorporated_code(&code))
}

/// 私权工作台的本地业务入口和通用认证路由。
pub fn allows(method: &str, path: &str) -> bool {
    if nodeon::onauth::allows(method, path) { return true; }
    match (method, path) {
        ("POST", "/api/node/auth/logout" | "/api/node/auth/passkey/register/begin" |
            "/api/node/auth/passkey/register/finish" | "/api/node/auth/passkey/assert/begin" |
            "/api/node/auth/passkey/assert/finish" | "/api/node/institutions/configuration/prepare" |
            "/api/node/institutions/appointment/prepare" | "/api/node/institutions/governance/prepare" |
            "/api/node/chain/submit" | "/api/node/actions/prepare" | "/api/node/actions/commit")
        | ("GET", "/api/node/auth/check" |
            "/api/node/auth/passkey/status" | "/api/node/institutions/own" |
            "/api/node/cid/labels") => return true,
        _ => {}
    }
    if let Some(id) = path.strip_prefix("/api/node/institutions/legal-representative/photo/") {
        return method == "GET" && uuid::Uuid::parse_str(id).is_ok();
    }
    let Some(path) = path.strip_prefix("/api/node/institutions/") else { return false };
    let parts: Vec<_> = path.split('/').collect();
    let Some(cid) = parts.first() else { return false };
    if !genesis::cid::number::parse_cid_number_parts(cid).is_ok_and(|parts|
        private_application_path_code(&parts.institution_code_text)) {
        return false;
    }
    match (method, &parts[1..]) {
        ("GET", [] | ["governance"] | ["appointment", "person"] | ["accounts"] | ["account-operations"] |
            ["staff"] | ["staff", "roles"] |
            ["funds"] | ["funds", "proposals"])
        | ("POST", ["account", "create"] | ["funds", "quote"] | ["funds", "prepare"] |
            ["funds", "sign", "prepare"] | ["staff", "assign"] | ["staff", "revoke"]) => true,
        ("DELETE", ["account", name]) => !name.is_empty(),
        _ => false,
    }
}

/// 路由与机构可见范围由私权模块声明，复用的是共用机构操作。
pub(super) fn routes() -> axum::Router<AppState> {
    use nodeon::{institution_operation, InstitutionOperation::*};
    [
        ("/api/node/institutions/own", Own),
        ("/api/node/institutions/{cid_number}/governance", Governance),
        ("/api/node/institutions/{cid_number}/appointment/person", AppointmentPerson),
        ("/api/node/institutions/governance/prepare", PrepareGovernance),
        ("/api/node/institutions/appointment/prepare", PrepareAppointment),
        ("/api/node/institutions/configuration/prepare", PrepareConfiguration),
        ("/api/node/institutions/legal-representative/photo/{photo_id}", Photo),
        ("/api/node/institutions/{cid_number}", Detail),
        ("/api/node/institutions/{cid_number}/account/create", CreateAccount),
        ("/api/node/institutions/{cid_number}/accounts", Accounts),
        ("/api/node/institutions/{cid_number}/account-operations", AccountOperations),
        ("/api/node/institutions/{cid_number}/account/{account_name}", DeleteAccount),
        ("/api/node/institutions/{cid_number}/funds", Funds),
        ("/api/node/institutions/{cid_number}/funds/quote", FundsQuote),
        ("/api/node/institutions/{cid_number}/funds/prepare", FundsPrepare),
        ("/api/node/institutions/{cid_number}/funds/proposals", FundsProposals),
        ("/api/node/institutions/{cid_number}/funds/sign/prepare", FundsSign),
        ("/api/node/actions/prepare", PrepareAction),
        ("/api/node/actions/commit", CommitAction),
        ("/api/node/chain/submit", Submit),
    ].into_iter().fold(axum::Router::new(), |router, (path, operation)| {
        router.route(path, institution_operation(operation))
    })
}

pub(super) async fn own_institution(request: Request, next: Next) -> Response {
    if !allows(request.method().as_str(), request.uri().path()) {
        return api_error(StatusCode::NOT_FOUND, 1004, "机构管理接口不存在");
    }
    next.run(request).await
}
