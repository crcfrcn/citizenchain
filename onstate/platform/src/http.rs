use onpsql::db::SqlConnection;
// HTTP routes and response contracts.

use crate::*;
use axum::extract::State;

#[cfg(test)]
include!("../tests/http.rs");

pub mod response {
    //! HTTP API 通用响应 / 错误 / 健康检查输出包装。 / HTTP API general response / error / health check output packaging.

    use serde::Serialize;

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ApiResponse<T: Serialize> {
        pub code: u32,
        pub message: String,
        pub data: T,
    }

    #[derive(Serialize)]
    // CitizenApp 与管理端共用的既有分页合同保持 snake_case。 / CitizenApp maintains snake_case in the existing paging contract shared with the management end.
    pub struct PageResult<T: Serialize> {
        pub items: Vec<T>,
        pub page_size: usize,
        pub next_cursor: Option<String>,
        pub has_more: bool,
        /// 目录型列表使用的版本游标。普通分页接口保持 None,序列化时省略。 / The version cursor used in the directory list. The ordinary paging interface remains None, and it is omitted when serializing.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub manifest_version: Option<String>,
        /// 目录型列表使用的状态标记。OK 表示当前响应来自已同步/已校验投影。 / The status tag used in the directory-type list. OK means that the current response comes from the synchronized/checked projection.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub catalog_status: Option<String>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct ApiError {
        pub(crate) code: u32,
        /// 稳定业务错误码给前端判断逻辑使用;message 只给用户展示。 / Stabilize the business error code for the front-end to judge the logical use; message is only displayed to the user.
        pub(crate) error_code: &'static str,
        pub(crate) message: String,
        pub(crate) trace_id: String,
    }

    mod health {
        //! 平台健康响应保留原字段，追加当前可用模块与本进程软件版本。 / The platform health response retains the original field, and adds the current available modules and the software version of this process.
        use serde::Serialize;
        #[derive(Serialize)]
        pub(crate) struct HealthData {
            pub(crate) service: &'static str,
            pub(crate) status: &'static str,
            pub(crate) checked_at: i64,
            pub(crate) modules: Vec<crate::modules::ModuleAsset>,
            pub(crate) module_id: Option<String>,
            pub(crate) module_version: Option<String>,
        }
    }
    pub(crate) use health::*;

    /// 提案 ID 和年内序号在 JSON 边界使用十进制字符串，避免 JavaScript 丢失精度。 / Proposal ID and annual serial number use decimal strings at the JSON boundary to avoid JavaScript loss of accuracy.
    pub fn serialize_decimal<S: serde::Serializer, T: core::fmt::Display>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    /// 十进制字符串解析为目标无符号整数；拒绝越界。 / Decimal strings are parsed as unsigned integers for the target; refuse to cross the boundary.
    pub fn deserialize_decimal<'de, D, T>(deserializer: D) -> Result<T, D::Error>
    where D: serde::Deserializer<'de>, T: core::str::FromStr, T::Err: core::fmt::Display {
        let text = <String as serde::Deserialize>::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}
// 生成平台业务错误响应并保留状态、错误码和追踪字段。 / Generate platform business error responses and keep the status, error code and tracking fields.

pub fn api_error(status: StatusCode, code: u32, message: &str) -> axum::response::Response {
    (
        status,
        Json(ApiError {
            code,
            error_code: onstate_error_code(status, message),
            message: message.to_string(),
            trace_id: Uuid::new_v4().to_string(),
        }),
    )
        .into_response()
}

fn onstate_error_code(status: StatusCode, message: &str) -> &'static str {
    // HTTP 状态表达协议层含义,稳定 error_code 表达业务语义;前端不得解析 message。 / The HTTP state expresses the meaning of the protocol layer, and the stable error_code expresses the business semantics; the front-end must not parse the message.
    match message {
        "passkey setup required" => "ONSTATE_PASSKEY_SETUP_REQUIRED",
        "missing bearer token" => "ONSTATE_AUTH_MISSING_TOKEN",
        "invalid access token" => "ONSTATE_AUTH_INVALID_ACCESS_TOKEN",
        "access token expired" => "ONSTATE_AUTH_ACCESS_TOKEN_EXPIRED",
        "admin disabled" => "ONSTATE_AUTH_ADMIN_DISABLED",
        "permission denied" => "ONSTATE_AUTH_PERMISSION_DENIED",
        "origin is required" => "ONSTATE_LOGIN_ORIGIN_REQUIRED",
        "session_id is required" => "ONSTATE_LOGIN_SESSION_REQUIRED",
        "domain is required" => "ONSTATE_LOGIN_DOMAIN_REQUIRED",
        "challenge_id, account_id, signature are required" => "ONSTATE_LOGIN_REQUEST_INVALID",
        "challenge_id and session_id are required" => "ONSTATE_LOGIN_RESULT_PARAM_REQUIRED",
        "sign request not found" => "ONSTATE_LOGIN_CHALLENGE_NOT_FOUND",
        "sign request already consumed" => "ONSTATE_LOGIN_CHALLENGE_CONSUMED",
        "sign request session mismatch" => "ONSTATE_LOGIN_SESSION_MISMATCH",
        "sign request expired" => "ONSTATE_LOGIN_CHALLENGE_EXPIRED",
        "account_id must match targeted account_id" => "ONSTATE_LOGIN_SIGNER_MISMATCH",
        "login signature verify failed" => "ONSTATE_LOGIN_SIGNATURE_VERIFY_FAILED",
        "该二维码没有链上用户，请更换账户后重试。" => "ONSTATE_LOGIN_USER_NOT_ONCHAIN",
        "chain unreachable" => "ONSTATE_LOGIN_CHAIN_UNREACHABLE",
        "desktop governance institution is not supported by OnState" => {
            "ONSTATE_LOGIN_DESKTOP_GOVERNANCE_UNSUPPORTED"
        }
        "personal multisig is not supported by OnState" => {
            "ONSTATE_LOGIN_PERSONAL_MULTISIG_UNSUPPORTED"
        }
        "node binding required" => "ONSTATE_LOGIN_NODE_BINDING_REQUIRED",
        "node binding missing" => "ONSTATE_LOGIN_NODE_BINDING_MISSING",
        "node binding invalid" => "ONSTATE_LOGIN_NODE_BINDING_INVALID",
        "node binding query failed" => "ONSTATE_LOGIN_NODE_BINDING_QUERY_FAILED",
        "node binding already inactive" => "ONSTATE_LOGIN_NODE_BINDING_ALREADY_INACTIVE",
        "node binding challenge not found" => "ONSTATE_LOGIN_NODE_BINDING_CHALLENGE_NOT_FOUND",
        "node binding challenge already consumed" => {
            "ONSTATE_LOGIN_NODE_BINDING_CHALLENGE_CONSUMED"
        }
        "node binding challenge expired" => "ONSTATE_LOGIN_NODE_BINDING_CHALLENGE_EXPIRED",
        "binding_challenge_id and candidate_id are required" => {
            "ONSTATE_LOGIN_NODE_BINDING_REQUEST_INVALID"
        }
        "selected institution candidate not found" => {
            "ONSTATE_LOGIN_NODE_BINDING_CANDIDATE_NOT_FOUND"
        }
        "admin no longer belongs to selected institution" => {
            "ONSTATE_LOGIN_NODE_BINDING_ADMIN_MISMATCH"
        }
        "login state error" => "ONSTATE_LOGIN_STATE_ERROR",
        _ if message.starts_with("authorization scope unavailable") => {
            "ONSTATE_LOGIN_SCOPE_UNAVAILABLE"
        }
        "challenge account_id mismatch" => "ONSTATE_BIND_ACCOUNT_ID_MISMATCH",
        "signature verify failed" => "ONSTATE_BIND_SIGNATURE_VERIFY_FAILED",
        "当前注册局缺少机构主账户绑定" => "ONSTATE_REGISTRY_MAIN_ACCOUNT_MISSING",
        "security grant required" => "ONSTATE_ADMIN_SECURITY_GRANT_REQUIRED",
        _ if message.starts_with("insert qr sign request failed") => {
            "ONSTATE_LOGIN_CHALLENGE_CREATE_FAILED"
        }
        _ if message.starts_with("identity_qr must be a complete QR_V1 account_id_code") => {
            "ONSTATE_LOGIN_WALLET_CODE_INVALID"
        }
        _ if message.starts_with("complete qr login failed") => "ONSTATE_LOGIN_COMPLETE_FAILED",
        _ if message.starts_with("persist qr login result failed") => {
            "ONSTATE_LOGIN_RESULT_SAVE_FAILED"
        }
        _ if message.starts_with("query qr login result failed") => {
            "ONSTATE_LOGIN_RESULT_QUERY_FAILED"
        }
        _ if status == StatusCode::UNAUTHORIZED => "ONSTATE_AUTH_UNAUTHORIZED",
        _ if status == StatusCode::FORBIDDEN => "ONSTATE_AUTH_FORBIDDEN",
        _ if status == StatusCode::BAD_REQUEST => "ONSTATE_REQUEST_INVALID",
        _ if status == StatusCode::NOT_FOUND => "ONSTATE_RESOURCE_NOT_FOUND",
        _ if status == StatusCode::CONFLICT => "ONSTATE_RESOURCE_CONFLICT",
        _ if status == StatusCode::GONE => "ONSTATE_RESOURCE_EXPIRED",
        _ if status == StatusCode::UNPROCESSABLE_ENTITY => "ONSTATE_BUSINESS_VALIDATION_FAILED",
        _ if status == StatusCode::TOO_MANY_REQUESTS => "ONSTATE_RATE_LIMITED",
        _ if status == StatusCode::SERVICE_UNAVAILABLE => "ONSTATE_SERVICE_UNAVAILABLE",
        _ => "ONSTATE_INTERNAL_ERROR",
    }
}

#[derive(Clone, Copy)]
pub struct DbPageCursor {
    pub created_at: DateTime<Utc>,
    pub id: i64,
}

fn encode_db_page_cursor(created_at: DateTime<Utc>, id: i64) -> String {
    let raw = format!("{}|{}", created_at.timestamp_micros(), id);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
}

pub fn decode_db_page_cursor(cursor: Option<&str>) -> Result<Option<DbPageCursor>, String> {
    let Some(raw_cursor) = cursor.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(raw_cursor)
        .map_err(|_| "invalid page cursor".to_string())?;
    let text = String::from_utf8(decoded).map_err(|_| "invalid page cursor".to_string())?;
    let mut parts = text.splitn(2, '|');
    let ts_micros = parts
        .next()
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or_else(|| "invalid page cursor".to_string())?;
    let id = parts
        .next()
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or_else(|| "invalid page cursor".to_string())?;
    let created_at = DateTime::<Utc>::from_timestamp_micros(ts_micros)
        .ok_or_else(|| "invalid page cursor".to_string())?;
    Ok(Some(DbPageCursor { created_at, id }))
}

pub fn page_from_rows<T: Serialize>(
    mut rows: Vec<(T, DateTime<Utc>, i64)>,
    page_size: usize,
) -> PageResult<T> {
    let has_more = rows.len() > page_size;
    if has_more {
        rows.truncate(page_size);
    }
    let next_cursor = if has_more {
        rows.last()
            .map(|(_, created_at, id)| encode_db_page_cursor(*created_at, *id))
    } else {
        None
    };
    PageResult {
        items: rows.into_iter().map(|(row, _, _)| row).collect(),
        page_size,
        next_cursor,
        has_more,
        manifest_version: None,
        catalog_status: None,
    }
}

pub(crate) fn offset_page_from_window<T: Serialize>(
    mut rows: Vec<T>,
    offset: usize,
    page_size: usize,
) -> PageResult<T> {
    let has_more = rows.len() > page_size;
    if has_more {
        rows.truncate(page_size);
    }
    let next_offset = offset.saturating_add(rows.len());
    PageResult {
        items: rows,
        page_size,
        next_cursor: has_more.then(|| next_offset.to_string()),
        has_more,
        manifest_version: None,
        catalog_status: None,
    }
}

pub(crate) async fn health(State(state): State<AppState>) -> impl IntoResponse {
    let db_ok = state
        .db
        .with_client(|conn| {
            conn.read_one(onpsql::db::sql::health::HEALTH_SELECT, &[])
                .map(|_| ())
                .map_err(|e| format!("health query failed: {e}"))
        })
        .is_ok();
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: response::HealthData {
            service: "onstate",
            status: if db_ok { "UP" } else { "DEGRADED" },
            checked_at: Utc::now().timestamp(),
            modules: state.modules.assets(),
            module_id: state.modules.local_description().map(|m| m.id.clone()),
            module_version: state.modules.local_description().map(|m| m.version.clone()),
        },
    })
}

// 装配公共及业务模块路由，并处理缺失API和前端资源。 / Assemble public and business module routing, and handle missing APIs and front-end resources.

pub(crate) fn platform_routes() -> Vec<modules::model::ModuleRoute> {
    vec![
        modules::model::ModuleRoute::new("admin", "/api/admin/institution/local-roles",
            &["GET"], get(crate::local_roles::list)),
        modules::model::ModuleRoute::new("admin", "/api/admin/institution/local-roles/review",
            &["POST"], post(crate::local_roles::review)),
        modules::model::ModuleRoute::new("admin", "/api/admin/institution/local-roles/sign",
            &["POST"], post(crate::local_roles::sign)),
        modules::model::ModuleRoute::new("admin", "/api/admin/institution/local-roles/apply",
            &["POST"], post(crate::local_roles::apply)),
        modules::model::ModuleRoute::new(
            "auth",
            "/api/admin/auth/check",
            &["GET"],
            get(authentication::login::admin_auth_check),
        ),
        modules::model::ModuleRoute::new(
            "auth",
            "/api/admin/auth/logout",
            &["POST"],
            post(authentication::login::admin_logout),
        ),
        modules::model::ModuleRoute::new(
            "auth",
            "/api/admin/auth/qr/sign-request",
            &["POST"],
            post(authentication::login::admin_auth_qr_sign_request),
        ),
        modules::model::ModuleRoute::new(
            "auth",
            "/api/admin/auth/qr/complete",
            &["POST"],
            post(authentication::login::admin_auth_qr_complete),
        ),
        modules::model::ModuleRoute::new(
            "auth",
            "/api/admin/auth/qr/result",
            &["GET"],
            get(authentication::login::admin_auth_qr_result),
        ),
        modules::model::ModuleRoute::new(
            "auth",
            "/api/admin/auth/node-binding/confirm",
            &["POST"],
            post(authentication::login::admin_auth_confirm_node_binding),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/actions/prepare",
            &["POST"],
            post(authentication::actions::prepare_admin_action),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/actions/commit",
            &["POST"],
            post(authentication::actions::commit_admin_action),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/auth/passkey/register/begin",
            &["POST"],
            post(authentication::passkey::register_begin),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/auth/passkey/register/finish",
            &["POST"],
            post(authentication::passkey::register_finish),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/auth/passkey/assert/begin",
            &["POST"],
            post(authentication::passkey::assert_begin),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/auth/passkey/assert/finish",
            &["POST"],
            post(authentication::passkey::assert_finish),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/auth/passkey/status",
            &["GET"],
            get(authentication::passkey::passkey_status),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/own-institution",
            &["GET"],
            get(institutions::get_own_institution),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/governance",
            &["GET"],
            get(institutions::get_governance_state),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/institution/governance/prepare",
            &["POST"],
            post(institutions::prepare_institution_governance),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/institution/appointment/prepare",
            &["POST"],
            post(institutions::prepare_institution_appointment),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/institution/configuration/prepare",
            &["POST"],
            post(institutions::prepare_institution_configuration),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/institution/presidential-configuration/prepare",
            &["POST"],
            post(institutions::prepare_presidential_configuration),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/legal-representative/photo/{photo_id}",
            &["GET"],
            get(institutions::read_legal_representative_photo),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/account/create",
            &["POST"],
            post(institutions::create_account),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}",
            &["GET", "PATCH"],
            get(institutions::get_institution)
                // 详情页只更新机构资料;私权类型由创建时身份编码锁定,不可在此改。 / The details page only updates the institutional information; the type of private rights is pinned by the identity code at the time of creation, which cannot be changed here.
                .patch(institutions::update_institution),
        ),
        modules::model::ModuleRoute::new("admin", "/api/institutions/{cid_number}/names/prepare", &["POST"], post(institutions::prepare_institution_names)),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/accounts",
            &["GET"],
            get(institutions::list_accounts),
        ),
        modules::model::ModuleRoute::new("admin", "/api/institutions/{cid_number}/account-operations", &["GET"], get(institutions::list_account_operations)),
        modules::model::ModuleRoute::new("admin", "/api/institutions/{cid_number}/funds", &["GET"], get(institutions::get_funds)),
        modules::model::ModuleRoute::new("admin", "/api/institutions/{cid_number}/funds/quote", &["POST"], post(institutions::quote_funds)),
        modules::model::ModuleRoute::new("admin", "/api/institutions/{cid_number}/funds/prepare", &["POST"], post(institutions::prepare_funds)),
        modules::model::ModuleRoute::new("admin", "/api/institutions/{cid_number}/funds/proposals", &["GET"], get(institutions::get_funds_proposals)),
        modules::model::ModuleRoute::new("admin", "/api/institutions/{cid_number}/funds/sign/prepare", &["POST"], post(institutions::prepare_funds_sign)),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/account/{account_name}",
            &["DELETE"],
            delete(institutions::delete_account),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/docs",
            &["GET", "POST"],
            get(documents::handler::list_documents)
                .post(documents::handler::upload_document)
                .layer(documents::upload_body_limit()),
        )
        .body_limit(documents::MAX_REQUEST_BYTES),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/docs/{doc_id}/download",
            &["GET"],
            get(documents::handler::download_document),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/docs/{doc_id}",
            &["DELETE"],
            delete(documents::handler::delete_document),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/chain/submit",
            &["POST"],
            post(transactions::handler::submit_chain_sign),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/cid/meta",
            &["GET"],
            get(crate::cid::admin::admin_cid_meta),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/cid/china/cities",
            &["GET"],
            get(crate::cid::china::admin::admin_china_cities),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/admin/cid/china/towns",
            &["GET"],
            get(crate::cid::china::admin::admin_china_towns),
        ),
        modules::model::ModuleRoute::new("public", "/api/health", &["GET"], get(health)),
        modules::model::ModuleRoute::new(
            "public",
            "/api/client-diagnostics/module-load",
            &["POST"],
            post(crate::security::module_diagnostics::record)
                .layer(axum::extract::DefaultBodyLimit::max(2048)),
        ),
        modules::model::ModuleRoute::new(
            "public",
            "/api/public/cid/labels",
            &["GET"],
            get(crate::cid::admin::public_cid_labels),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/accounts/{account_id}/transactions",
            &["GET"],
            get(indexer::api::account_transactions),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/institutions/search",
            &["GET"],
            get(citizenapp::chain_multisig_info::app_search_institutions),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/institutions/{cid_number}",
            &["GET"],
            get(citizenapp::chain_multisig_info::app_get_institution),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/institutions/{cid_number}/accounts",
            &["GET"],
            get(citizenapp::chain_multisig_info::app_list_accounts),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/public-institutions",
            &["GET"],
            get(citizenapp::public_institution::list_public_institutions),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/public-institutions/version",
            &["GET"],
            get(citizenapp::public_institution::public_institutions_version),
        ),
    ]
}

/// 公共路由、模块真实路由或宿主转发路由在同一入口组装，保留原中间件顺序。 / Public routing, module real routing or host forwarding routing are assembled at the same entrance, retaining the original middleware order.
pub(crate) fn build_routes(state: AppState) -> Router {
    let host = state.modules.local.is_none();
    let mut public = Router::new();
    let mut auth = Router::new();
    let mut admin = Router::new();
    let mut recipient = Router::new();
    let mut app = Router::new();
    let mut routes = if host {
        platform_routes()
    } else {
        platform_routes()
            .into_iter()
            .filter(|r| {
                matches!(
                    r.description.path.as_str(),
                    "/api/health"
                        | "/api/admin/actions/prepare"
                        | "/api/admin/actions/commit"
                        | "/api/admin/chain/submit"
                )
            })
            .collect()
    };
    if let Some(local) = &state.modules.local {
        routes.extend(local.routes());
    }
    for route in routes {
        let router = match route.description.group.as_str() {
            "auth" => &mut auth,
            "admin" => &mut admin,
            "recipient" => &mut recipient,
            "app" => &mut app,
            _ => &mut public,
        };
        *router = std::mem::take(router).route(&route.description.path, route.handler);
    }
    if host {
        for (owner, route) in state.modules.routes() {
            let methods = route
                .methods
                .iter()
                .map(|method| match method.as_str() {
                    "GET" => axum::routing::MethodFilter::GET.or(axum::routing::MethodFilter::HEAD),
                    "POST" => axum::routing::MethodFilter::POST,
                    "PATCH" => axum::routing::MethodFilter::PATCH,
                    "PUT" => axum::routing::MethodFilter::PUT,
                    "DELETE" => axum::routing::MethodFilter::DELETE,
                    "HEAD" => axum::routing::MethodFilter::HEAD,
                    "OPTIONS" => axum::routing::MethodFilter::OPTIONS,
                    _ => panic!("unsupported module route method"),
                })
                .reduce(axum::routing::MethodFilter::or)
                .expect("validated module route requires a method");
            let limit = route.body_limit;
            let handler = axum::routing::on(
                methods,
                move |axum::extract::State(state): axum::extract::State<AppState>,
                      request: axum::extract::Request| {
                    let owner = owner.clone();
                    async move { modules::forward_request(&state, &owner, request, limit).await }
                },
            );
            let router = match route.group.as_str() {
                "auth" => &mut auth,
                "admin" => &mut admin,
            "recipient" => &mut recipient,
                "app" => &mut app,
                _ => &mut public,
            };
            *router = std::mem::take(router).route(&route.path, handler);
        }
    } else {
        public = public.route("/internal/workspace", get(modules::internal_workspace));
    }
    admin = admin.route_layer(middleware::from_fn_with_state(
        state.clone(),
        authentication::login::require_admin_session_middleware,
    ));
    if recipient.has_routes() {
        recipient = recipient.route_layer(middleware::from_fn_with_state(
            state.clone(),
            authentication::personal::require_recipient_session,
        ));
    }
    let mut router = Router::new()
        .merge(recipient)
        .merge(public)
        .merge(auth)
        .merge(admin)
        .merge(app);
    if host {
        for id in state.modules.frontend_ids() {
            let catalog = state.modules.clone();
            let module = id.clone();
            let service = Router::new().fallback(move |request: axum::extract::Request| {
                use tower::ServiceExt;
                let directory = catalog.frontend_directory(&module);
                async move {
                    let Some(directory) = directory else { return StatusCode::NOT_FOUND.into_response(); };
                    match tower_http::services::ServeDir::new(directory).oneshot(request).await {
                        Ok(response) => response.into_response(),
                        Err(never) => match never {},
                    }
                }
            }).layer(middleware::from_fn(crate::security_http::static_cache_headers));
            router = router.nest_service(&format!("/modules/{id}"), service);
        }
        router = router
            .layer(middleware::from_fn(public_application_scope))
            .layer(middleware::from_fn_with_state(
                state.clone(),
                global_rate_limit_middleware,
            ))
            .layer(build_cors_layer());
        let frontend_dist = std::env::var("ONSTATE_FRONTEND_DIST")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../onstate/platform/frontend/dist").to_string());
        let frontend_index = format!("{frontend_dist}/index.html");
        let frontend_service = Router::new()
            .fallback_service(
                tower_http::services::ServeDir::new(&frontend_dist)
                    .not_found_service(tower_http::services::ServeFile::new(frontend_index)),
            )
            .layer(middleware::from_fn(
                crate::security_http::static_cache_headers,
            ))
            .layer(middleware::from_fn(missing_api_or_frontend));
        router = router.fallback_service(frontend_service);
    }
    router.with_state(state)
}

/// 供链上应用在自身 HTTPS 宿主中挂载节点通用认证和机构操作。
pub fn application_state(store: onpsql::Store) -> Result<AppState, String> {
    Ok(AppState {
        db: Db::from_pool(store)?,
        rate_limiter: Arc::new(LocalRateLimiter::new()),
        modules: Arc::new(modules::ModuleCatalog::new(None)),
    })
}

/// 两个业务入口共用二维码与 Passkey 处理，不读取公共平台业务路由。
pub fn application_auth(audience: crate::ApplicationAudience) -> Router<AppState> {
    let router = Router::new()
        .route("/api/admin/auth/qr/sign-request", post(authentication::login::admin_auth_qr_sign_request))
        .route("/api/admin/auth/qr/complete", post(authentication::login::admin_auth_qr_complete))
        .route("/api/admin/auth/qr/result", get(authentication::login::admin_auth_qr_result));
    if audience == crate::ApplicationAudience::Private {
        router
            .route("/api/admin/auth/check", get(authentication::login::admin_auth_check))
            .route("/api/admin/auth/logout", post(authentication::login::admin_logout))
            .route("/api/admin/auth/passkey/register/begin", post(authentication::passkey::register_begin))
            .route("/api/admin/auth/passkey/register/finish", post(authentication::passkey::register_finish))
            .route("/api/admin/auth/passkey/assert/begin", post(authentication::passkey::assert_begin))
            .route("/api/admin/auth/passkey/assert/finish", post(authentication::passkey::assert_finish))
            .route("/api/admin/auth/passkey/status", get(authentication::passkey::passkey_status))
    } else {
        router
    }
}

/// 复用机构操作本身，由私权工作台声明业务入口和允许的方法。
#[derive(Clone, Copy)]
pub enum InstitutionOperation {
    Own, Governance, PrepareGovernance, PrepareAppointment, PrepareConfiguration,
    Photo, Detail, CreateAccount, Accounts, AccountOperations, DeleteAccount,
    Funds, FundsQuote, FundsPrepare, FundsProposals, FundsSign, PrepareAction, CommitAction, Submit,
}

pub fn institution_operation(operation: InstitutionOperation) -> axum::routing::MethodRouter<AppState> {
    use InstitutionOperation::*;
    match operation {
        Own => get(institutions::get_own_institution),
        Governance => get(institutions::get_governance_state),
        PrepareGovernance => post(institutions::prepare_institution_governance),
        PrepareAppointment => post(institutions::prepare_institution_appointment),
        PrepareConfiguration => post(institutions::prepare_institution_configuration),
        Photo => get(institutions::read_legal_representative_photo),
        Detail => get(institutions::get_institution),
        CreateAccount => post(institutions::create_account),
        Accounts => get(institutions::list_accounts),
        AccountOperations => get(institutions::list_account_operations),
        DeleteAccount => delete(institutions::delete_account),
        Funds => get(institutions::get_funds),
        FundsQuote => post(institutions::quote_funds),
        FundsPrepare => post(institutions::prepare_funds),
        FundsProposals => get(institutions::get_funds_proposals),
        FundsSign => post(institutions::prepare_funds_sign),
        PrepareAction => post(authentication::actions::prepare_admin_action),
        CommitAction => post(authentication::actions::commit_admin_action),
        Submit => post(transactions::handler::submit_chain_sign),
    }
}

pub fn institution_routes(router: Router<AppState>, state: AppState) -> Router<AppState> {
    router.route_layer(middleware::from_fn_with_state(
        state, authentication::login::require_admin_session_middleware,
    ))
}

pub fn application_routes(
    router: Router<AppState>, state: AppState, audience: crate::ApplicationAudience,
) -> Router {
    router.layer(middleware::from_fn(move |request: axum::extract::Request, next: middleware::Next| {
        async move {
            let origin = request.headers().get("origin").and_then(|value| value.to_str().ok());
            if origin != Some(audience.origin()) {
                return api_error(StatusCode::FORBIDDEN, 1003, "应用来源不匹配");
            }
            application_scope(request, next).await
        }
    }))
        .layer(middleware::from_fn_with_state(state.clone(), global_rate_limit_middleware))
        .with_state(state)
}

pub fn institution_labels() -> axum::routing::MethodRouter<AppState> {
    get(crate::cid::admin::public_cid_labels)
}

async fn public_application_scope(request: axum::extract::Request, next: middleware::Next) -> axum::response::Response {
    let audience = request.headers().get("origin").and_then(|value| value.to_str().ok())
        .and_then(crate::ApplicationAudience::from_origin);
    if audience.is_some_and(|audience| !audience.allows_citizenpay(request.method().as_str(), request.uri().path())) {
        return api_error(StatusCode::FORBIDDEN, 1003, "应用业务须进入本应用");
    }
    application_scope(request, next).await
}

async fn application_scope(
    request: axum::extract::Request,
    next: middleware::Next,
) -> axum::response::Response {
    use crate::ApplicationAudience;
    let origin = request.headers().get("origin").and_then(|value| value.to_str().ok());
    let audience = origin.and_then(ApplicationAudience::from_origin);
    let token = request.headers().get("authorization").and_then(|value| value.to_str().ok());
    let token_audience = token.and_then(|value| value.strip_prefix("Bearer "))
        .and_then(ApplicationAudience::from_token);
    let path = request.uri().path();
    if (token.is_some() && audience != token_audience)
        || (audience != Some(ApplicationAudience::Personal) && path.starts_with("/api/personal/auth/")) {
        return api_error(StatusCode::FORBIDDEN, 1003, "应用会话超出允许范围");
    }
    next.run(request).await
}

#[cfg(test)]
#[tokio::test]
async fn private_application_session_stays_within_origin_and_workbench_routes() {
    use tower::ServiceExt;

    let app = Router::new()
        .fallback(|| async { StatusCode::NO_CONTENT })
        .layer(middleware::from_fn(public_application_scope));
    let private = crate::PRIVATE_APPLICATION_ORIGIN;
    let registry = "https://onchina.crcfrcn.com:1988";
    for (origin, token, method, path, expected) in [
        (private, "private-app.fixture", "GET", "/api/citizenpay/receipts", StatusCode::NO_CONTENT),
        (registry, "fixture", "POST", "/api/private/sole", StatusCode::NO_CONTENT),
        (registry, "private-app.fixture", "GET", "/api/admin/auth/check", StatusCode::FORBIDDEN),
        (private, "private-app.fixture", "POST", "/api/private/sole", StatusCode::FORBIDDEN),
        (private, "private-app.fixture", "POST", "/api/admin/auth/node-binding/confirm", StatusCode::FORBIDDEN),
        (private, "fixture", "GET", "/api/citizenpay/receipts", StatusCode::FORBIDDEN),
        (crate::PERSONAL_APPLICATION_ORIGIN, "personal-app.fixture", "GET", "/api/citizenpay/receipts", StatusCode::NO_CONTENT),
        (crate::PERSONAL_APPLICATION_ORIGIN, "personal-app.fixture", "POST", "/api/citizenpay/orgout/submit", StatusCode::FORBIDDEN),
        (crate::PERSONAL_APPLICATION_ORIGIN, "private-app.fixture", "GET", "/api/citizenpay/context", StatusCode::FORBIDDEN),
        (private, "personal-app.fixture", "GET", "/api/citizenpay/context", StatusCode::FORBIDDEN),
        (registry, "personal-app.fixture", "GET", "/api/personal/auth/check", StatusCode::FORBIDDEN),
    ] {
        let request = axum::extract::Request::builder()
            .method(method).uri(path).header("origin", origin)
            .header("authorization", format!("Bearer {token}"))
            .body(axum::body::Body::empty()).unwrap();
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), expected, "{method} {path}");
    }
}

// 已移出的模块没有业务路由；API缺失必须返回原错误格式，不能回成SPA的HTML。 / There is no business route for the removed module; the API must return to the original error format if it is missing, and cannot be returned to the HTML of SPA.
async fn missing_api_or_frontend(
    request: axum::extract::Request,
    next: middleware::Next,
) -> axum::response::Response {
    if request.uri().path().starts_with("/api/") {
        return api_error(
            StatusCode::NOT_FOUND,
            1004,
            "endpoint or module unavailable",
        );
    }
    next.run(request).await
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod route_tests {
    http_tests!(communication_routes_route_tests);
}
