//! 节点认证、会话和 Passkey 的校验能力。
pub mod login {
    //! 组织管理员登录模型、二维码认证、会话守卫及签名工具。 / Organize administrator login models, QR authentication, session guards, and signing utilities.

    mod guards {
        //! 校验已签发管理员会话，并向业务处理提供认证上下文。 / Validate an issued administrator session and provide authentication context to business handlers.

        #![allow(clippy::result_large_err)]

        use onpsql::db::SqlConnection;
        use axum::http::{HeaderMap, StatusCode};
        use chrono::{Duration, Utc};
        use std::sync::Arc;
        use std::sync::atomic::{AtomicI64, Ordering};

        use crate::authentication::repo;
        use crate::*;

        use super::model::AdminAuthContext;

        /// 本地会话不授予当前资格；HTTP中间件及广播前复核最终块人员绑定、岗位与辖区。 / The local session does not grant the current qualification; HTTP middleware and pre-broadcast review of the final block personnel binding, position and jurisdiction.
        pub(crate) fn admin_session(
            state: &AppState,
            headers: &HeaderMap,
        ) -> Result<super::model::AdminSession, axum::response::Response> {
            read_admin_session(state, headers, historical_admin().is_some())
        }

        pub(super) fn read_admin_session(
            state: &AppState, headers: &HeaderMap, historical: bool,
        ) -> Result<super::model::AdminSession, axum::response::Response> {
            let token = bearer_token(headers)
                .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 1002, "admin auth required"))?;
            if token.starts_with(crate::governance::HISTORICAL_TOKEN) != historical {
                return Err(api_error(StatusCode::UNAUTHORIZED, 1002, "invalid access token"));
            }
            let now = Utc::now();
            let idle_timeout_minutes = std::env::var("ONSTATE_ADMIN_IDLE_TIMEOUT_MINUTES")
                .ok()
                .and_then(|value| value.parse::<i64>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(10);
            static LAST_CLEANUP: AtomicI64 = AtomicI64::new(0);
            let last = LAST_CLEANUP.load(Ordering::Relaxed);
            let cleanup = now.timestamp() - last > 60
                && LAST_CLEANUP
                    .compare_exchange(last, now.timestamp(), Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok();
            let (pool, route) = if state.db.store.is_routed() {
                let unauthorized = || api_error(StatusCode::UNAUTHORIZED, 1002, "invalid access token");
                let cid = crate::onauth::token_subject(&token).map_err(|_| unauthorized())?;
                let module = crate::onauth::subject_module(cid).map_err(|_| unauthorized())?;
                let pool = state.db.store.existing(cid, module).map_err(|_| unauthorized())?;
                (pool, Some(cid.to_owned()))
            } else {
                (state.db.store.isolated_pool().ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 1002, "缺少会话库"))?, None)
            };
            let result = pool.with_client(move |conn| {
                if cleanup {
                    repo::cleanup_admin_sessions_conn(conn, now, idle_timeout_minutes)?;
                }
                let Some(mut session) = repo::get_admin_session_conn(conn, &token)? else {
                    return Err("http:unauthorized:invalid access token".to_string());
                };
                if (session.workspace.workspace_kind == crate::workspace::WorkspaceKind::Private)
                    != token.starts_with(crate::PRIVATE_APPLICATION_TOKEN)
                    || route.as_ref().is_some_and(|cid| cid != &session.institution_cid_number)
                    || session.historical_ballot.is_some() != historical {
                    return Err("http:unauthorized:invalid access token".into());
                }
                let expired = now > session.expires_at
                    || (crate::chain_runtime::is_subordinate_registry(&session.institution_code)
                        && now > session.last_active_at + Duration::minutes(idle_timeout_minutes));
                if expired {
                    conn.write_rows(
                        onpsql::db::sql::auth::ADMIN_SESSION_DELETE,
                        &[&repo::admin_session_token_hash(&token)],
                    )
                    .map_err(|error| error.to_string())?;
                    return Err("http:unauthorized:access token expired".to_string());
                }
                // 节点归属只控制宿主初始化状态，不把其缓存操作者作为人员授权真源。 / Node attribution only controls the initialization state of the host, and does not use its cache operator as a personnel authorized true source.
                if repo::get_active_node_binding_conn(conn)?.is_none() {
                    conn.write_rows(
                        onpsql::db::sql::auth::ADMIN_SESSION_DELETE,
                        &[&repo::admin_session_token_hash(&token)],
                    )
                    .map_err(|error| error.to_string())?;
                    return Err("http:unauthorized:invalid access token".to_string());
                }
                session.last_active_at = now;
                repo::touch_admin_session_conn(conn, &session)?;
                Ok(session)
            });
            result.map_err(|error| match error.as_str() {
                "http:unauthorized:invalid access token" => {
                    api_error(StatusCode::UNAUTHORIZED, 1002, "invalid access token")
                }
                "http:unauthorized:access token expired" => {
                    api_error(StatusCode::UNAUTHORIZED, 1002, "access token expired")
                }
                _ => api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    &format!("admin session failed: {error}"),
                ),
            })
        }

        /// 设置初始化、会话检查等入口使用有效会话，不要求已有凭证。 / Set initialization, session check and other entrances to use valid sessions, and existing credentials are not required.
        pub fn require_admin_session(
            state: &AppState,
            headers: &HeaderMap,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            admin_session(state, headers).map(|session| session_context(&session))
        }

        /// 本地就绪门不消费Passkey；完整HTTP入口先经中间件复核链上任职，处理函数保留原业务范围。 / The local readiness door does not consume Passkey; the complete HTTP entrance is served on the middleware review chain first, and the processing function retains the original business scope.
        pub fn require_admin_any(
            state: &AppState,
            headers: &HeaderMap,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            if let Some(token) = bearer_token(headers) {
                if let Ok(Some(context)) = VERIFIED_ADMIN.try_with(|(verified, context, view)| {
                    (verified.as_str() == token.as_str() && view.is_some()).then(|| context.clone())
                }) {
                    return Ok(context);
                }
            }
            let session = admin_session(state, headers)?;
            if session.setup_required {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    2003,
                    "passkey setup required",
                ));
            }
            Ok(session_context(&session))
        }

        pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<String> {
            let auth = headers.get("authorization")?.to_str().ok()?.trim();
            let token = auth.strip_prefix("Bearer ")?;
            if token.trim().is_empty() {
                return None;
            }
            Some(token.trim().to_string())
        }

        tokio::task_local! {
            static VERIFIED_ADMIN: (String, AdminAuthContext, Option<Arc<crate::chain_runtime::FinalizedChainView>>);
            pub(super) static HISTORICAL_ADMIN: crate::governance::HistoricalBallot;
        }

        pub(crate) fn historical_admin() -> Option<crate::governance::HistoricalBallot> {
            HISTORICAL_ADMIN.try_with(Clone::clone).ok()
        }

        pub(super) async fn verify_historical_identity(
            state: &AppState, session: &super::model::AdminSession,
            ballot: &crate::governance::HistoricalBallot,
        ) -> Result<(), axum::response::Response> {
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(assignment_error)?;
            let wallet = crate::parse_account_id_bytes(&session.account_id).ok_or_else(revoked)?;
            let person = crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
                .await.map_err(|error| assignment_error(error.to_string()))?;
            if ballot.institution_cid != session.institution_cid_number
                || ballot.institution_code() != Some(session.institution_code.as_str())
                || ballot.genesis_hash != format!("0x{}", hex::encode(view.genesis()))
                || person.as_deref() != Some(session.person_cid.as_bytes())
                || !super::wallet::valid_epoch(&state.db, &view, &session.context()).await.map_err(assignment_error)? {
                return Err(revoked());
            }
            Ok(())
        }

        pub(super) async fn with_verified_admin<T>(
            token: String,
            ctx: AdminAuthContext,
            view: Option<Arc<crate::chain_runtime::FinalizedChainView>>,
            request: impl std::future::Future<Output = T>,
        ) -> T {
            VERIFIED_ADMIN.scope((token, ctx, view), request).await
        }

        pub fn verified_finalized_view(headers: &HeaderMap) -> Option<Arc<crate::chain_runtime::FinalizedChainView>> {
            let token = bearer_token(headers)?;
            VERIFIED_ADMIN.try_with(|(verified, _, view)| {
                if verified.as_str() == token.as_str() { view.clone() } else { None }
            }).ok().flatten()
        }

        fn session_context(session: &super::model::AdminSession) -> AdminAuthContext {
            VERIFIED_ADMIN.try_with(|(token, ctx, _)| {
                (token == &session.token).then(|| ctx.clone())
            }).ok().flatten().unwrap_or_else(|| session.context())
        }

        async fn current_roles_at(
            state: &AppState,
            ctx: &AdminAuthContext,
            view: &crate::chain_runtime::FinalizedChainView,
        ) -> Result<Vec<super::model::AdminRole>, String> {
            let identity = crate::chain_runtime::identity_from_binding_parts(
                &ctx.institution_code, Some(&ctx.institution_cid_number),
            )?;
            let snapshot = crate::institutions::registration_snapshot_at(&ctx.institution_cid_number, view).await?;
            if (snapshot.owner == crate::chain_runtime::EntityPallet::Private) != ctx.private_application {
                return Ok(Vec::new());
            }
            let assignments = crate::institutions::active_assignments_from_snapshot(
                &identity, &snapshot, view, Some(&ctx.account_id),
            ).await?;
            if !super::wallet::valid_epoch(&state.db, view, ctx).await?
            {
                return Ok(Vec::new());
            }
            let mut local = crate::local_roles::memberships(&state.db, &ctx.institution_cid_number, &ctx.person_cid)?;
            if !assignments.iter().any(|a| ctx.matches_assignment(a)) {
                return Ok(local);
            }
            let chain_roles: Result<Vec<_>, String> = assignments.into_iter().filter(|assignment| ctx.matches_assignment(assignment))
                .map(|assignment| {
                    let (province, city, town) = crate::chain_runtime::role_scope(
                        &snapshot.institution.institution_code,
                        &ctx.institution_cid_number,
                        &assignment.role_code,
                        &snapshot.institution.town_code,
                    )?;
                    Ok(super::model::AdminRole { code: assignment.role_code, province, city, town })
                }).collect();
            local.extend(chain_roles?);
            Ok(local)
        }

        fn assignment_error(error: String) -> axum::response::Response {
            tracing::warn!(%error, "read current assignment failed");
            api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "current assignment unavailable")
        }

        fn revoked() -> axum::response::Response {
            api_error(StatusCode::UNAUTHORIZED, 1002, "current person assignment changed")
        }

        #[cfg(test)]
        fn fixture_context(state: &AppState, ctx: &AdminAuthContext) -> Option<Result<AdminAuthContext, axum::response::Response>> {
            let fixture = state.db.role_snapshot.lock().ok()?.clone()?;
            Some(if (&ctx.account_id, &ctx.person_cid, &ctx.wallet_epoch, &ctx.institution_cid_number, &ctx.institution_code)
                == (&fixture.account_id, &fixture.person_cid, &fixture.wallet_epoch, &fixture.institution_cid_number, &fixture.institution_code) && !fixture.roles.is_empty() {
                Ok(fixture)
            } else {
                Err(revoked())
            })
        }

        /// 机构会话的授权范围只从当前最终块的任职派生。 / Derive institutional authority from current finalized assignments.
        pub async fn current_context(
            state: &AppState,
            ctx: &AdminAuthContext,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            current_context_with_view(state, ctx).await.map(|(context, _)| context)
        }

        pub(super) async fn current_context_with_view(
            state: &AppState,
            ctx: &AdminAuthContext,
        ) -> Result<(AdminAuthContext, Option<crate::chain_runtime::FinalizedChainView>), axum::response::Response> {
            #[cfg(test)]
            if let Some(fixture) = fixture_context(state, ctx) {
                return fixture.map(|context| (context, None));
            }
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(assignment_error)?;
            let roles = current_roles_at(state, ctx, &view).await.map_err(assignment_error)?;
            if roles.is_empty() {
                return Err(revoked());
            }
            Ok((ctx.clone().with_roles(roles), Some(view)))
        }

        pub(crate) async fn current_chain_context(
            state: &AppState, ctx: &AdminAuthContext,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let current = current_context(state, ctx).await?;
            let roles: Vec<_> = current.roles.iter().filter(|role| !crate::local_roles::is_local(&role.code)).cloned().collect();
            if roles.is_empty() { return Err(revoked()); }
            Ok(current.with_roles(roles))
        }

        pub(crate) async fn validate_current_assignment(
            state: &AppState,
            ctx: &AdminAuthContext,
        ) -> Result<(), axum::response::Response> {
            current_context(state, ctx).await.map(|_| ())
        }

        /// 从完整满足操作权限的有效岗位中选择，明确指定的岗位必须独立满足条件。 / Select an eligible role, requiring a specified role to qualify on its own.
        pub async fn permission_context(
            state: &AppState,
            ctx: &AdminAuthContext,
            module: Option<&[u8]>,
            action: Option<u32>,
            requested: Option<&str>,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let allows = |p: &entitybase::RoleBusinessPermission<Vec<u8>, Vec<u8>, Vec<u8>>| {
                p.role_subject.cid_number == ctx.institution_cid_number.as_bytes()
                    && p.operation == entitybase::RolePermissionOperation::Propose
                    && module.is_none_or(|m| p.business_action_id.module_tag == m)
                    && action.is_none_or(|a| p.business_action_id.action_code == a)
            };
            let select = |current: &AdminAuthContext, codes: &[String]| {
                let roles: Vec<_> = current.roles.iter().filter(|role| {
                    requested.is_none_or(|code| code == role.code)
                        && (ctx.roles.is_empty() || ctx.roles.iter().any(|candidate| candidate.code == role.code))
                        && codes.contains(&role.code)
                }).cloned().collect();
                if roles.is_empty() {
                    Err(api_error(StatusCode::FORBIDDEN, 1003, "当前岗位没有该业务发起权限"))
                } else {
                    Ok(current.clone().with_roles(roles))
                }
            };
            #[cfg(test)]
            if let Some(fixture) = fixture_context(state, ctx) {
                let current = fixture?;
                let codes: Vec<_> = state.db.role_permissions.lock()
                    .map_err(|_| assignment_error("test permissions unavailable".into()))?
                    .iter().filter(|p| allows(p))
                    .map(|p| String::from_utf8_lossy(&p.role_subject.role_code).into_owned())
                    .collect();
                return select(&current, &codes);
            }
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(assignment_error)?;
            let roles = current_roles_at(state, ctx, &view).await.map_err(assignment_error)?;
            if roles.is_empty() {
                return Err(revoked());
            }
            let snapshot = crate::institutions::registration_snapshot_at(&ctx.institution_cid_number, &view)
                .await.map_err(assignment_error)?;
            let codes: Vec<_> = snapshot.permissions.iter().filter(|(_, permissions)| {
                permissions.iter().any(|p| allows(p) && (module.is_some() || p.business_action_id.module_tag == snapshot.module_tag()))
            }).map(|(role, _)| String::from_utf8_lossy(role).into_owned()).collect();
            select(&ctx.clone().with_roles(roles), &codes)
        }

        pub async fn select_permission_role(
            state: &AppState,
            ctx: &AdminAuthContext,
            module: Option<&[u8]>,
            action: Option<u32>,
            requested: Option<&str>,
        ) -> Result<AdminAuthContext, axum::response::Response> {
            let current = permission_context(state, ctx, module, action, requested).await?;
            current.roles.first().and_then(|role| current.for_role(&role.code))
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前岗位没有该业务发起权限"))
        }

        pub async fn validate_selected_permission(
            state: &AppState,
            ctx: &AdminAuthContext,
            module: Option<&[u8]>,
            action: Option<u32>,
        ) -> Result<(), axum::response::Response> {
            select_permission_role(state, ctx, module, action, None).await.map(|_| ())
        }
    }
    mod handler {
        //! 处理管理员会话检查、登出和节点机构绑定确认。 / Handle administrator session check, logout and node mechanism binding confirmation.

        use axum::{
            extract::{Request, State},
            http::{HeaderMap, StatusCode},
            middleware,
            response::{IntoResponse, Response},
            Json,
        };
        use chrono::Utc;
        use std::{sync::Arc, time::Instant};

        use crate::authentication::repo;
        use crate::*;

        use onpsql::db::SqlConnection;
        use super::guards::{admin_session, bearer_token};
        use super::model::*;
        use super::onchain_gate;

        pub(crate) async fn require_admin_session_middleware(
            State(state): State<AppState>,
            mut request: Request,
            next: middleware::Next,
        ) -> Response {
            let read = crate::modules::RegistryRead::start(&mut request, state.modules.local_description().is_some());
            let work = authorize_request(state, request, next, read.as_ref());
            let Some(read) = read.as_ref() else { return work.await };
            let started = Instant::now();
            match tokio::time::timeout(crate::modules::RegistryRead::TIMEOUT, work).await {
                Ok(response) => {
                    read.phase("request", Some(started.elapsed()), if response.status().is_success() { "ok" } else { "error" });
                    read.response(response)
                }
                Err(_) => {
                    read.phase("request", Some(started.elapsed()), "timeout");
                    read.timeout()
                }
            }
        }

        async fn authorize_request(
            state: AppState,
            request: Request,
            next: middleware::Next,
            read: Option<&crate::modules::RegistryRead>,
        ) -> Response {
            if super::guards::bearer_token(request.headers())
                .is_some_and(|token| token.starts_with(crate::governance::HISTORICAL_TOKEN)) {
                let session = match super::guards::read_admin_session(&state, request.headers(), true) {
                    Ok(session) => session,
                    Err(response) => return response,
                };
                let Some(ballot) = session.historical_ballot.as_ref() else {
                    return api_error(StatusCode::FORBIDDEN, 1003, "历史票据会话无效");
                };
                if !ballot.allows_route(&state.modules, request.method(), request.uri().path()) {
                    return api_error(StatusCode::FORBIDDEN, 1003, "历史票据会话仅用于原提案");
                }
                return state.db.institution(&session.institution_cid_number, async {
                    if let Err(response) = super::guards::verify_historical_identity(&state, &session, ballot).await {
                        return response;
                    }
                    super::guards::HISTORICAL_ADMIN.scope(ballot.clone(), next.run(request)).await
                }).await.unwrap_or_else(|_| api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "历史票据数据库不可用"));
            }
            // 准确列出首次设置通路，不能用业务就绪门把尚未有凭证的管理员锁死。 / Accurately list the first setting path, and do not use the business readiness door to lock the administrator who does not have a certificate.
            let bootstrap = matches!(
                (request.method().as_str(), request.uri().path()),
                ("POST", "/api/node/auth/passkey/register/begin")
                    | ("POST", "/api/node/auth/passkey/register/finish")
                    | ("GET" | "HEAD", "/api/node/auth/passkey/status")
            );
            let started = Instant::now();
            let context = if let Some(read) = read {
                read.phase("session", None, "started");
                let state = state.clone();
                let headers = request.headers().clone();
                match tokio::task::spawn_blocking(move || super::guards::require_admin_any(&state, &headers)).await {
                    Ok(context) => context,
                    Err(_) => Err(api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "admin session unavailable")),
                }
            } else if bootstrap {
                super::guards::require_admin_session(&state, request.headers())
            } else {
                super::guards::require_admin_any(&state, request.headers())
            };
            if let Some(read) = read {
                read.phase("session", Some(started.elapsed()), if context.is_ok() { "ok" } else { "error" });
            }
            let context = match context {
                Ok(ctx) => ctx,
                Err(resp) => return resp,
            };
            let cid = context.institution_cid_number.clone();
            if context.private_application
                && crate::http::institution_cid_from_route(&request).is_some_and(|target| target != cid)
            {
                return api_error(StatusCode::FORBIDDEN, 1003, "工作台仅可办理本机构业务");
            }
            match state.db.institution(&cid, async {
                if request.uri().path() == "/api/node/chain/submit" {
                    return next.run(request).await;
                }
                let started = Instant::now();
                if let Some(read) = read {
                    read.phase("assignment", None, "started");
                }
                let current = super::guards::current_context_with_view(&state, &context).await;
                if let Some(read) = read {
                    read.phase("assignment", Some(started.elapsed()), if current.is_ok() { "ok" } else { "error" });
                }
                let (mut context, view) = match current {
                    Ok(current) => current,
                    Err(response) => return response,
                };
                let path = request.uri().path();
                if context.roles.iter().all(|role| crate::local_roles::is_local(&role.code)) {
                    let read = matches!(*request.method(), axum::http::Method::GET | axum::http::Method::HEAD);
                    let allowed = bootstrap
                        || path.starts_with("/api/node/auth/")
                        || (read && (path == "/api/onstate/host/local-roles"));
                    let profile = read && (path == "/api/node/institutions/own"
                        || path.strip_prefix("/api/node/institutions/") == Some(context.institution_cid_number.as_str()))
                        && crate::local_roles::permissions(&state.db, &context)
                            .is_ok_and(|permissions| crate::local_roles::profile_allowed(&permissions));
                    if !allowed && !profile {
                        return api_error(StatusCode::FORBIDDEN, 1003, "链下岗位未获准访问此功能");
                    }
                }
                let started = Instant::now();
                if let Some(read) = read {
                    read.phase("permission", None, "started");
                }
                let permitted = state.modules.authorize_admin_request(&state, context, request.method(), path).await;
                if let Some(read) = read {
                    read.phase("permission", Some(started.elapsed()), if permitted.is_ok() { "ok" } else { "error" });
                }
                context = match permitted {
                    Ok(context) => context,
                    Err(response) => return response,
                };
                let Some(token) = bearer_token(request.headers()) else {
                    return api_error(StatusCode::UNAUTHORIZED, 1002, "admin auth required");
                };
                let started = Instant::now();
                if let Some(read) = read {
                    read.phase("handler", None, "started");
                }
                let response = super::guards::with_verified_admin(token, context, read.and(view).map(Arc::new), next.run(request)).await;
                if let Some(read) = read {
                    read.phase("handler", Some(started.elapsed()), if response.status().is_success() { "ok" } else { "error" });
                }
                response
            }).await {
                Ok(response) => response,
                Err(error) => api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, &error),
            }
        }

        pub(crate) async fn admin_auth_check(
            State(state): State<AppState>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            let session = match admin_session(&state, &headers) {
                Ok(session) => session,
                Err(response) => return response,
            };
            let cid = session.institution_cid_number.clone();
            match state.db.institution(&cid, async {
                let (ctx, view) = match super::guards::current_context_with_view(&state, &session.context()).await {
                    Ok(ctx) => ctx,
                    Err(response) => return response,
                };
                let role_codes = ctx.role_codes();
                let local_permissions = if role_codes.iter().any(|code| crate::local_roles::is_local(code)) {
                    crate::local_roles::permissions(&state.db, &ctx).unwrap_or_default()
                } else { Vec::new() };
                let scope_province_names = ctx.province_names();
                let occupy_roles = state.modules.admin_profile_roles(&state, &ctx).await;
                let (family_name, given_name) = if let Some(view) = &view {
                    crate::authentication::header_person_name(&state.db, view, &ctx.person_cid).await
                } else {
                    Default::default()
                };
                let institution_cid = ctx.institution_cid_number.clone();
                let short_name = state.db.with_client(move |conn| {
                    crate::authentication::repo::resolve_binding_candidate_metadata_conn(conn, &institution_cid)
                        .map(|metadata| metadata.and_then(|row| row.2))
                }).unwrap_or_else(|_| {
                    tracing::warn!("session header institution name unavailable");
                    None
                });
                // A registry started after sign-in can publish the original workspace without replacing the session.
                let (capabilities, workspace) = if view.is_some()
                    && (crate::chain_runtime::is_tier1_registry(&ctx.institution_code)
                        || crate::chain_runtime::is_subordinate_registry(&ctx.institution_code))
                    && role_codes.iter().any(|role| !crate::local_roles::is_local(role))
                {
                    let capabilities = crate::modules::capability::capabilities_for(&state.modules, &ctx.institution_code);
                    let workspace = crate::workspace::build_institution_workspace(
                        &state.modules, &ctx.institution_code,
                        short_name.as_deref().or(session.short_name.as_deref()),
                        capabilities, session.workspace.workspace_modules.clone(),
                    );
                    (capabilities, workspace)
                } else {
                    (session.capabilities, session.workspace.clone())
                };
                ([(axum::http::header::CACHE_CONTROL, "no-store")], Json(ApiResponse {
                    code: 0,
                    message: "ok".to_string(),
                    data: AdminAuthOutput {
                        setup_required: session.setup_required,
                        ok: true,
                        wallet_epoch: ctx.wallet_epoch,
                        person_cid: ctx.person_cid,
                        role_codes,
                        local_permissions,
                        occupy_roles,
                        scope_province_names,
                        account_id: ctx.account_id,
                        institution_cid_number: ctx.institution_cid_number,
                        institution_code: ctx.institution_code,
                        admin_level: ctx.admin_level,
                        capabilities,
                        workspace,
                        family_name,
                        given_name,
                        scope_province_name: ctx.scope_province_name,
                        scope_city_name: ctx.scope_city_name,
                        scope_town_name: ctx.scope_town_name,
                        short_name,
                    },
                }))
                .into_response()
            }).await {
                Ok(response) => response,
                Err(error) => api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, &error),
            }
        }

        /// 主动登出:从结构化会话表删除当前 session。 / Active logout: Delete the current session from the structured session table.
        pub(crate) async fn admin_logout(
            State(state): State<AppState>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            let token = match bearer_token(&headers) {
                Some(t) => t,
                None => return api_error(StatusCode::BAD_REQUEST, 1001, "missing token"),
            };
            let delete = async {
                if !state.db.store.is_routed() {
                    return repo::delete_admin_session(&state.db, &token);
                }
                let cid = crate::onauth::token_subject(&token)?;
                let module = crate::onauth::subject_module(cid)?;
                state.db.store.existing(cid, module)?.with_client(|conn| {
                    conn.write_rows(onpsql::db::sql::auth::ADMIN_SESSION_DELETE,
                        &[&repo::admin_session_token_hash(&token)]).map_err(|e| e.to_string())?;
                    Ok::<(),String>(())
                })?;
                Ok(())
            };
            if let Err(err) = delete.await {
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, &format!("delete session failed: {err}"));
            }
            Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: "logged out",
            })
            .into_response()
        }

        pub(crate) async fn admin_auth_confirm_node_binding(
            State(state): State<AppState>,
            Json(input): Json<NodeBindingConfirmInput>,
        ) -> impl IntoResponse {
            let now = Utc::now();
            if state.db.store.is_routed() && crate::onauth::subject_module(&input.candidate_id)
                .and_then(|module| state.db.store.existing(&input.candidate_id, module)).is_err() {
                return api_error(StatusCode::FORBIDDEN, 1003, "缺少绑定主体");
            }
            let (access_token, expires_at, admin) =
                match state.db.institution(&input.candidate_id, onchain_gate::confirm_node_binding_after_onchain_gate(
                    &state,
                    input.binding_challenge_id.as_str(),
                    input.candidate_id.as_str(),
                    now,
                )).await
                {
                    Ok(Ok(v)) => v,
                    Ok(Err(err)) => return onchain_gate::gate_error_response(err),
                    Err(_) => return api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "主体数据库不可用"),
                };
            Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: AdminVerifyOutput {
                    access_token,
                    expires_at: expires_at.timestamp(),
                    admin,
                },
            })
            .into_response()
        }
    }
    pub(crate) mod model {
        //! 定义登录挑战、签名请求、管理员会话和接口响应模型。 / Define login challenges, signing requests, administrator sessions, and API response models.

        use chrono::{DateTime, Utc};
        use serde::{Deserialize, Serialize};

        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminSession {
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub(crate) wallet_epoch: String,
            pub(crate) person_cid: String,
            /// 明文只来自本次请求，Serde不写入数据库；定位键另存原SHA-256。 / The plaintext only comes from this request, and Serde does not write to the database; the location key saves the original SHA-256.
            #[serde(skip)]
            pub(crate) token: String,
            pub(crate) account_id: String,
            pub(crate) institution_code: String,
            /// 本次所选准确机构；受保护请求和广播前复核人员绑定及有效任职。 / The accurate institution selected this time; the protected request and the pre-broadcast review personnel bind and serve effectively.
            pub(crate) institution_cid_number: String,
            pub(crate) admin_level: Option<String>,
            pub(crate) family_name: String,
            pub(crate) given_name: String,
            pub(crate) short_name: Option<String>,
            pub(crate) capabilities: crate::modules::capability::CapabilitySet,
            pub(crate) workspace: crate::workspace::InstitutionWorkspace,
            /// 首次密钥设置未完成时，只允许初始化通路；不保存凭证副本。 / When the first key setting is not completed, only the initialization path is allowed; the copy of the certificate is not saved.
            pub(crate) setup_required: bool,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub(crate) historical_ballot: Option<crate::governance::HistoricalBallot>,
            #[serde(default, skip_serializing_if = "std::ops::Not::not")]
            pub(crate) historical_vote_used: bool,
            #[serde(with = "chrono::serde::ts_milliseconds")]
            pub(crate) expires_at: DateTime<Utc>,
            #[serde(with = "chrono::serde::ts_milliseconds")]
            pub(crate) last_active_at: DateTime<Utc>,
        }

        impl AdminSession {
            pub(crate) fn new(
                token: String,
                now: DateTime<Utc>,
                admin: AdminIdentifyOutput,
            ) -> Self {
                Self {
                    token,
                    expires_at: now + chrono::Duration::hours(8),
                    last_active_at: now,
                    wallet_epoch: admin.wallet_epoch,
                    person_cid: admin.person_cid,
                    account_id: admin.account_id,
                    institution_code: admin.institution_code,
                    institution_cid_number: admin.institution_cid_number,
                    admin_level: admin.admin_level,
                    family_name: admin.family_name,
                    given_name: admin.given_name,
                    short_name: admin.short_name,
                    capabilities: admin.capabilities,
                    workspace: admin.workspace,
                    setup_required: admin.setup_required,
                    historical_ballot: None,
                    historical_vote_used: false,
                }
            }

            pub(crate) fn context(&self) -> AdminAuthContext {
                AdminAuthContext {
                    private_application: self.workspace.workspace_kind == crate::workspace::WorkspaceKind::Private,
                    wallet_epoch: self.wallet_epoch.clone(),
                    person_cid: self.person_cid.clone(),
                    roles: Vec::new(),
                    account_id: self.account_id.clone(),
                    institution_code: self.institution_code.clone(),
                    institution_cid_number: self.institution_cid_number.clone(),
                    admin_level: self.admin_level.clone(),
                    family_name: self.family_name.clone(),
                    given_name: self.given_name.clone(),
                    scope_province_name: None,
                    scope_city_name: None,
                    scope_town_name: None,
                    short_name: self.short_name.clone(),
                }
            }

            pub(crate) fn identify(&self, ctx: &AdminAuthContext) -> AdminIdentifyOutput {
                AdminIdentifyOutput {
                    wallet_epoch: self.wallet_epoch.clone(),
                    person_cid: self.person_cid.clone(),
                    role_codes: ctx.role_codes(),
                    account_id: self.account_id.clone(),
                    institution_code: self.institution_code.clone(),
                    institution_cid_number: self.institution_cid_number.clone(),
                    admin_level: self.admin_level.clone(),
                    family_name: self.family_name.clone(),
                    given_name: self.given_name.clone(),
                    scope_province_names: ctx.province_names(),
                    scope_province_name: ctx.scope_province_name.clone(),
                    scope_city_name: ctx.scope_city_name.clone(),
                    scope_town_name: ctx.scope_town_name.clone(),
                    short_name: self.short_name.clone(),
                    capabilities: self.capabilities,
                    workspace: self.workspace.clone(),
                    setup_required: self.setup_required,
                }
            }
        }

        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub struct AdminInstitutionCandidate {
            pub candidate_id: String,
            pub person_cid: String,
            pub role_code: String,
            pub role_name: String,
            pub institution_code: String,
            pub admin_level: Option<String>,
            pub institution_cid_number: Option<String>,
            pub full_name: Option<String>,
            pub short_name: Option<String>,
            pub full_name_zh: Option<String>,
            pub short_name_zh: Option<String>,
            pub full_name_en: Option<String>,
            pub short_name_en: Option<String>,
            pub scope_province_name: Option<String>,
            pub scope_city_name: Option<String>,
            pub scope_town_name: Option<String>,
        }

        pub use onpsql::institution::authentication::NodeInstitutionBinding;

        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct NodeBindingChallenge {
            pub(crate) module: Option<String>,
            pub(crate) binding_challenge_id: String,
            pub(crate) account_id: String,
            pub(crate) candidates: Vec<AdminInstitutionCandidate>,
            #[serde(with = "chrono::serde::ts_milliseconds")]
            pub(crate) expires_at: DateTime<Utc>,
            pub(crate) consumed: bool,
        }

        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct AdminAuthContext {
            #[serde(skip)]
            pub private_application: bool,
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub wallet_epoch: String,
            pub person_cid: String,
            pub roles: Vec<AdminRole>,
            pub account_id: String,
            /// 当前会话绑定的准确机构 CID；机构码只负责分类，不能代替机构唯一身份。 / The exact institution CID bound to this session; the institution code classifies institutions and cannot replace their unique identity.
            pub institution_cid_number: String,
            /// 所属机构码(3/4 字符文本,前端据此渲染工作台入口与能力)。 / Belonging agency code (3/4 character text, the front-end renders the workbench entrance and ability according to it).
            pub institution_code: String,
            /// 行政层级标签(NATIONAL/PROVINCE/CITY/TOWN);私权法人/非法人无层级为 None。 / Administrative hierarchy label (NATIONAL/PROVINCE/CITY/TOWN); private legal person/unincorporated person has no hierarchy of None.
            pub admin_level: Option<String>,
            pub family_name: String,
            pub given_name: String,
            pub scope_province_name: Option<String>,
            /// 市级及以下机构有值：登记的市（用于列表按市过滤、生成时强制锁定）。 / Institutions at the municipal level and below have value: registered cities (used to filter the list by city, forced pinned when generating).
            pub scope_city_name: Option<String>,
            /// 镇级机构有值：登记的镇（用于列表按镇过滤、生成时强制锁定）。 / Town-level institutions have values: registered towns (used to filter the list by town and force pinned when generating).
            pub scope_town_name: Option<String>,
            /// 当前管理员所属机构简称,字段名与 subjects.short_name 保持唯一命名。 / The abbreviation of the current administrator's institution, the field name and subjects.short_name are uniquely named.
            pub short_name: Option<String>,
        }

        #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct AdminRole {
            pub code: String,
            pub province: Option<String>,
            pub city: Option<String>,
            pub town: Option<String>,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminAuthOutput {
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub(crate) wallet_epoch: String,
            pub(crate) person_cid: String,
            pub(crate) role_codes: Vec<String>,
            pub(crate) local_permissions: Vec<String>,
            pub(crate) occupy_roles: Vec<AdminRole>,
            pub(crate) scope_province_names: Vec<String>,
            pub(crate) setup_required: bool,
            pub(crate) ok: bool,
            pub(crate) account_id: String,
            pub(crate) institution_cid_number: String,
            pub(crate) institution_code: String,
            pub(crate) admin_level: Option<String>,
            /// 机构能力位(后端单源,前端据此渲染工作台入口)。 / Institutional capability position (back-end single source, front-end rendering workbench entrance according to it).
            pub(crate) capabilities: crate::modules::capability::CapabilitySet,
            /// 当前机构工作台清单,用于前端按机构类型挂载 UI。 / The current institutional workbench list is used for the front-end to mount UI by institutional type.
            pub(crate) workspace: crate::workspace::InstitutionWorkspace,
            pub(crate) family_name: String,
            pub(crate) given_name: String,
            pub(crate) scope_province_name: Option<String>,
            pub(crate) scope_city_name: Option<String>,
            pub(crate) scope_town_name: Option<String>,
            pub(crate) short_name: Option<String>,
        }

        #[derive(Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminIdentifyOutput {
            /// 机构会话的本地钱包安全标识。链上换绑后原会话、凭证和一次性授权均失效。
            pub(crate) wallet_epoch: String,
            pub(crate) person_cid: String,
            pub(crate) role_codes: Vec<String>,
            pub(crate) scope_province_names: Vec<String>,
            pub(crate) setup_required: bool,
            pub(crate) account_id: String,
            /// 扫码登录成功后由节点激活绑定派生，禁止浏览器自报。 / Derive this from the node's activation binding after successful QR login; the browser must not supply its own value.
            pub(crate) institution_cid_number: String,
            pub(crate) institution_code: String,
            pub(crate) admin_level: Option<String>,
            /// 机构能力位(后端单源,前端据此渲染工作台入口)。 / Institutional capability position (back-end single source, front-end rendering workbench entrance according to it).
            pub(crate) capabilities: crate::modules::capability::CapabilitySet,
            /// 当前机构工作台清单,用于前端按机构类型挂载 UI。 / The current institutional workbench list is used for the front-end to mount UI by institutional type.
            pub(crate) workspace: crate::workspace::InstitutionWorkspace,
            pub(crate) family_name: String,
            pub(crate) given_name: String,
            pub(crate) scope_province_name: Option<String>,
            pub(crate) scope_city_name: Option<String>,
            pub(crate) scope_town_name: Option<String>,
            pub(crate) short_name: Option<String>,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct NodeBindingConfirmInput {
            pub(crate) binding_challenge_id: String,
            pub(crate) candidate_id: String,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct NodeBindingRequiredOutput {
            pub(crate) binding_challenge_id: String,
            pub(crate) account_id: String,
            pub(crate) candidates: Vec<AdminInstitutionCandidate>,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct AdminVerifyOutput {
            pub(crate) access_token: String,
            pub(crate) expires_at: i64,
            pub(crate) admin: AdminIdentifyOutput,
        }

        impl AdminAuthContext {
            pub fn role_codes(&self) -> Vec<String> {
                self.roles.iter().map(|role| role.code.clone()).collect()
            }

            pub fn province_names(&self) -> Vec<String> {
                let mut names: Vec<_> = self.roles.iter()
                    .filter_map(|role| role.province.clone()).collect();
                names.sort();
                names.dedup();
                names
            }

            pub fn with_roles(mut self, mut roles: Vec<AdminRole>) -> Self {
                roles.sort_by(|a, b| a.code.cmp(&b.code));
                roles.dedup_by(|a, b| a.code == b.code);
                self.roles = roles;
                let provinces = self.province_names();
                self.scope_province_name = (provinces.len() == 1).then(|| provinces[0].clone());
                self.scope_city_name = self.roles.iter().find_map(|role| role.city.clone());
                self.scope_town_name = self.roles.iter().find_map(|role| role.town.clone());
                self
            }

            pub fn for_role(&self, code: &str) -> Option<Self> {
                let role = self.roles.iter().find(|role| role.code == code)?.clone();
                Some(self.clone().with_roles(vec![role]))
            }

            pub fn role(&self) -> Option<&AdminRole> {
                match self.roles.as_slice() {
                    [role] => Some(role),
                    _ => None,
                }
            }

            pub(crate) fn matches_assignment(
                &self,
                a: &crate::institutions::InstitutionAssignmentView,
            ) -> bool {
                self.account_id == a.account_id
                    && self.person_cid == a.person_cid
            }
        }
    }
    mod wallet {
        use onpsql::db::SqlConnection;
        use super::model::AdminAuthContext;
        use crate::{chain_identity, chain_runtime::FinalizedChainView, Db};

        pub(super) async fn valid_epoch(
            db: &Db,
            view: &FinalizedChainView,
            context: &AdminAuthContext,
        ) -> Result<bool, String> {
            Ok(observe(db, view, &context.person_cid, Some(&context.wallet_epoch)).await?
                .is_some())
        }

        pub(super) async fn current_epoch(
            db: &Db,
            view: &FinalizedChainView,
            cid: &str,
        ) -> Result<String, String> {
            observe(db, view, cid, None).await?.ok_or("institution wallet epoch missing".into())
        }

        fn new_epoch() -> String {
            // 旧链修订是 u64。本地随机标识使用 u128 的高位范围，旧凭证不会命中。
            (uuid::Uuid::new_v4().as_u128() | (1u128 << 127)).to_string()
        }

        async fn observe(
            db: &Db,
            view: &FinalizedChainView,
            cid: &str,
            expected_epoch: Option<&str>,
        ) -> Result<Option<String>, String> {
            observe_at(
                db, view.client.genesis_hash().0, (view.block_number, view.block_hash.0),
                cid, expected_epoch,
                |height, hash| chain_identity::personal_binding_changed_since(view, height, hash, cid),
            ).await
        }

        async fn observe_at<F>(
            db: &Db,
            genesis: [u8; 32],
            (height, hash): (u32, [u8; 32]),
            cid: &str,
            expected_epoch: Option<&str>,
            verify_history: impl Fn(u32, [u8; 32]) -> F,
        ) -> Result<Option<String>, String>
        where
            F: std::future::Future<Output = Result<bool, String>>,
        {
            let height = i64::from(height);
            for _ in 0..4 {
                let previous = db.with_client(|conn| {
                    conn.read_optional(
                        onpsql::db::sql::auth::OBSERVE_AT_SELECT,
                        &[&&genesis[..], &cid],
                    ).map_err(|error| error.to_string())
                })?;
                let Some(previous) = previous else {
                    if expected_epoch.is_some() {
                        return Ok(None);
                    }
                    let epoch = new_epoch();
                    let inserted = db.with_client(|conn| conn.write_rows(
                        onpsql::db::sql::auth::OBSERVE_AT_INSERT,
                        &[&&genesis[..], &cid, &epoch, &height, &&hash[..]],
                    ).map_err(|error| error.to_string()))?;
                    if inserted == 1 {
                        return Ok(Some(epoch));
                    }
                    continue;
                };
                let epoch: String = previous.get(0);
                if expected_epoch.is_some_and(|expected| expected != epoch) {
                    return Ok(None);
                }
                let old_height = previous.get::<_, i64>(1);
                let old_hash = previous.get::<_, Vec<u8>>(2);
                let changed = verify_history(
                    u32::try_from(old_height).map_err(|error| error.to_string())?,
                    old_hash.as_slice().try_into().map_err(|_| "invalid wallet checkpoint")?,
                ).await?;
                if old_height == height {
                    return Ok(Some(epoch));
                }
                let next = if changed { new_epoch() } else { epoch.clone() };
                let updated = db.with_client(|conn| {
                    let mut tx = conn.begin().map_err(|error| error.to_string())?;
                    let updated = tx.write_rows(
                        onpsql::db::sql::auth::OBSERVE_AT_UPDATE,
                        &[&&genesis[..], &cid, &epoch, &old_height, &old_hash, &next, &height, &&hash[..]],
                    ).map_err(|error| error.to_string())?;
                    if updated == 1 && changed {
                        tx.write_rows(onpsql::db::sql::auth::OBSERVE_AT_DELETE, &[&epoch])
                            .map_err(|error| error.to_string())?;
                    }
                    tx.commit().map_err(|error| error.to_string())?;
                    Ok(updated)
                })?;
                if updated == 1 {
                    return Ok((expected_epoch.is_none() || !changed).then_some(next));
                }
            }
            Err("wallet session checkpoint changed concurrently".into())
        }
        #[cfg(test)]
        mod tests {
            auth_tests!(wallet_checkpoint);
        }
    }

    pub(crate) mod onchain_gate {
        //! 验证人员当前绑定和真实有效任职，再选择本次机构岗位并签发会话。 / Verify the current binding and real and effective position of the personnel, and then select the position of this institution and issue the session.
        use onpsql::db::SqlConnection;
        use super::model::{
            AdminIdentifyOutput, AdminInstitutionCandidate, AdminSession, NodeBindingChallenge,
            NodeBindingRequiredOutput, NodeInstitutionBinding,
        };
        use crate::{authentication::repo, chain_runtime, *};
        use chrono::{DateTime, Duration, Utc};
        use uuid::Uuid;
        pub(crate) enum GateError {
            NoUser,
            NoAssignment,
            ChainUnavailable(String),
            Membership(chain_runtime::MembershipError),
            BindingInvalid(String),
            BindingExpired,
            BindingMismatch,
            AuthorizationScopeUnavailable(String),
            Db(String),
        }
        fn classify_state_error(message: String) -> GateError {
            match message.strip_prefix(repo::SCOPE_ERROR_PREFIX) {
                Some(s) => GateError::AuthorizationScopeUnavailable(s.into()),
                None => GateError::Db(message),
            }
        }
        pub(crate) enum GateOutcome {
            Session {
                access_token: String,
                expires_at: DateTime<Utc>,
                admin: Box<AdminIdentifyOutput>,
            },
            BindingRequired(NodeBindingRequiredOutput),
        }
        pub(crate) fn gate_error_response(error: GateError) -> axum::response::Response {
            use axum::http::StatusCode;
            match error {
                GateError::NoUser => api_error(
                    StatusCode::FORBIDDEN,
                    2002,
                    "该二维码没有链上用户，请更换账户后重试。",
                ),
                GateError::NoAssignment => {
                    api_error(StatusCode::FORBIDDEN, 2002, "该用户没有任职，请更换用户登录")
                }
                GateError::BindingMismatch => api_error(StatusCode::FORBIDDEN, 2003, "所选机构或模块与当前有效岗位不匹配，请重新选择机构"),
                GateError::ChainUnavailable(e) => {
                    tracing::warn!(error=%e,"read current person assignments failed");
                    // 连接、最终块和元数据准备任一失败都不能断言节点未启动。
                    api_error(StatusCode::BAD_GATEWAY, 5002, "暂无法读取链上状态，请稍后重试")
                }
                GateError::Membership(error) => {
                    tracing::warn!(?error, "login membership verification failed");
                    let status = match error {
                        chain_runtime::MembershipError::RuntimeUnsupported => StatusCode::CONFLICT,
                        chain_runtime::MembershipError::IndexPending | chain_runtime::MembershipError::Local(_) => StatusCode::SERVICE_UNAVAILABLE,
                        chain_runtime::MembershipError::Query(_) => StatusCode::BAD_GATEWAY,
                    };
                    api_error(status, 5002, &error.to_string())
                }
                GateError::BindingInvalid(e) => api_error(StatusCode::BAD_REQUEST, 1001, &e),
                GateError::BindingExpired => {
                    api_error(StatusCode::GONE, 1007, "role selection challenge expired")
                }
                GateError::AuthorizationScopeUnavailable(e) => {
                    api_error(StatusCode::UNPROCESSABLE_ENTITY, 2005, &e)
                }
                GateError::Db(e) => {
                    tracing::error!(error=%e,"login state failed");
                    api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "login state error")
                }
            }
        }
        pub(crate) fn candidate_from_membership_conn(
            conn: &mut postgres::Client,
            m: &chain_runtime::ActiveMembership,
        ) -> Result<AdminInstitutionCandidate, String> {
            let code = chain_runtime::institution_code_label(&m.institution_code);
            let mut candidate = AdminInstitutionCandidate {
                candidate_id: m.cid_number.clone(),
                person_cid: m.person_cid.clone(),
                role_code: m.role_code.clone(),
                role_name: m.role_name.clone(),
                institution_code: code.clone(),
                admin_level: chain_runtime::admin_level_label_for(&code),
                institution_cid_number: Some(m.cid_number.clone()),
                full_name: None,
                short_name: None,
                full_name_zh: None,
                short_name_zh: None,
                full_name_en: None,
                short_name_en: None,
                scope_province_name: None,
                scope_city_name: None,
                scope_town_name: None,
            };
            let (p, c, t) = chain_runtime::role_scope(
                &m.institution_code,
                &m.cid_number,
                &m.role_code,
                &m.town_code,
            )?;
            candidate.scope_province_name = p;
            candidate.scope_city_name = c;
            candidate.scope_town_name = t;
            // 本地资料仅补机构名称，不能覆盖链上任职、人员或授权辖区。 / Local records may supply only the institution name; they cannot override on-chain appointments, people, or authorized jurisdiction.
            repo::hydrate_candidate_institution_metadata_conn(conn, &mut candidate)?;
            candidate.short_name = Some(m.short_name.clone());
            Ok(candidate)
        }
        pub(super) async fn validate_login_identity(
            state: &AppState, account: &str, module: Option<&str>,
        ) -> Result<(String, Vec<chain_runtime::ActiveMembership>), GateError> {
            let normalized = chain_runtime::normalize_account_id(account).ok_or(GateError::NoUser)?;
            let wallet = super::parse_account_id_bytes(&normalized).ok_or(GateError::NoUser)?;
            let view = chain_runtime::FinalizedChainView::connect().await.map_err(GateError::ChainUnavailable)?;
            let person = crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
                .await.map_err(|e| GateError::Membership(e.into()))?.ok_or(GateError::NoUser)?;
            let person = String::from_utf8(person).map_err(|e| GateError::BindingInvalid(e.to_string()))?;
            let mut memberships = chain_runtime::find_active_memberships_at(&view, wallet, &person)
                .await.map_err(GateError::Membership)?;
            // 与候选和会话签发使用同一最终块的链上及本地有效岗位。
            memberships.extend(crate::local_roles::login_memberships(&state.db, &person, &view, module)
                .await.map_err(GateError::Db)?);
            Ok((normalized, require_memberships(Some(memberships))?))
        }

        // 无绑定用户与无有效任职分别拒绝，不能混为同一种登录错误。 / Reject an unbound user and a user without an active appointment separately; do not conflate them into one login error.
        fn require_memberships(
            memberships: Option<Vec<chain_runtime::ActiveMembership>>,
        ) -> Result<Vec<chain_runtime::ActiveMembership>, GateError> {
            let memberships = memberships.ok_or(GateError::NoUser)?;
            if memberships.is_empty() {
                return Err(GateError::NoAssignment);
            }
            Ok(memberships)
        }
        pub(crate) async fn issue_historical_ballot(
            state: &AppState, wallet: &str, person: &str, ballot: crate::governance::HistoricalBallot,
            now: DateTime<Utc>,
        ) -> Result<(String, DateTime<Utc>, AdminIdentifyOutput), axum::response::Response> {
            let denied = || api_error(StatusCode::FORBIDDEN, 1003, "历史票据要求已绑定节点和本人的 Passkey");
            let unavailable = |error: String| api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, &error);
            let code = ballot.institution_code().ok_or_else(denied)?;
            let view = chain_runtime::FinalizedChainView::connect().await.map_err(unavailable)?;
            let wallet_epoch = super::wallet::current_epoch(&state.db, &view, person).await.map_err(unavailable)?;
            let caps = crate::modules::capability::EMPTY;
            let admin = AdminIdentifyOutput {
                wallet_epoch, person_cid: person.into(), account_id: wallet.into(),
                institution_code: code.into(), institution_cid_number: ballot.institution_cid.clone(),
                role_codes: Vec::new(), scope_province_names: Vec::new(), setup_required: false,
                capabilities: caps, admin_level: None, family_name: String::new(), given_name: String::new(),
                scope_province_name: None, scope_city_name: None, scope_town_name: None, short_name: None,
                workspace: crate::workspace::build_login_workspace(
                    &state.modules, code, None, caps, chain_runtime::EntityPallet::Public,
                ),
            };
            let token = format!("{}{}.{}", crate::governance::HISTORICAL_TOKEN, ballot.institution_cid, Uuid::new_v4());
            let mut session = AdminSession::new(token.clone(), now, admin.clone());
            session.expires_at = now + Duration::minutes(10);
            super::guards::verify_historical_identity(state, &session, &ballot).await?;
            session.historical_ballot = Some(ballot);
            let issued = state.db.with_client(|conn| {
                let mut tx = conn.begin().map_err(|error| error.to_string())?;
                repo::lock_node_binding_conn(&mut tx)?;
                if repo::get_active_node_binding_conn(&mut tx)?.is_none()
                    || !crate::authentication::passkey::has_credential(&mut tx, &session.context())?
                    || tx.read_optional(onpsql::db::sql::auth::ISSUE_SESSION_FOR_CANDIDATE_SELECT,
                        &[&session.wallet_epoch, &session.person_cid]).map_err(|e| e.to_string())?.is_none() {
                    return Ok(false);
                }
                repo::insert_admin_session_conn(&mut tx, &session)?;
                tx.commit().map_err(|error| error.to_string())?;
                Ok(true)
            }).map_err(unavailable)?;
            if !issued { return Err(denied()); }
            Ok((token, session.expires_at, admin))
        }

        pub(crate) async fn issue_session_after_onchain_gate(
            state: &AppState,
            account: &str,
            selected: &str,
            now: DateTime<Utc>,
            private_application: bool,
            module: Option<&str>,
        ) -> Result<GateOutcome, GateError> {
            let account = chain_runtime::normalize_account_id(account).ok_or(GateError::NoAssignment)?;
            let wallet = super::parse_account_id_bytes(&account).ok_or(GateError::NoAssignment)?;
            let view = chain_runtime::FinalizedChainView::connect().await.map_err(GateError::ChainUnavailable)?;
            let person = crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
                .await.map_err(|e| GateError::Membership(e.into()))?.ok_or(GateError::NoUser)?;
            let person = String::from_utf8(person).map_err(|e| GateError::BindingInvalid(e.to_string()))?;
            let mut memberships = chain_runtime::find_active_memberships_at(&view, wallet, &person)
                .await.map_err(GateError::Membership)?;
            memberships.extend(crate::local_roles::login_memberships(&state.db, &person, &view, module).await
                .map_err(GateError::Db)?);
            let membership = memberships.iter()
                .find(|membership| membership.cid_number == selected)
                .ok_or(GateError::BindingMismatch)?;
            if !membership.permits_module(&state.modules, module)
                || (membership.owner == chain_runtime::EntityPallet::Private) != private_application {
                return Err(GateError::BindingMismatch);
            }
            let candidate = state.db
                .with_client(|conn| candidate_from_membership_conn(conn, membership))
                .map_err(classify_state_error)?;
            if private_application || repo::active_node_binding(&state.db).map_err(GateError::Db)?.is_some() {
                let (access_token, expires_at, admin) =
                    issue_session_for_candidate(state, &account, &candidate, now, private_application).await?;
                return Ok(GateOutcome::Session {
                    access_token,
                    expires_at,
                    admin: Box::new(admin),
                });
            }
            let candidates = vec![candidate];
            let id = Uuid::new_v4().to_string();
            let challenge = NodeBindingChallenge {
                module: module.map(str::to_owned),
                binding_challenge_id: id.clone(),
                account_id: account.clone(),
                candidates: candidates.clone(),
                expires_at: now + Duration::minutes(10),
                consumed: false,
            };
            state
                .db
                .with_client(|conn| repo::insert_node_binding_challenge_conn(conn, &challenge))
                .map_err(GateError::Db)?;
            Ok(GateOutcome::BindingRequired(NodeBindingRequiredOutput {
                binding_challenge_id: id,
                account_id: account,
                candidates,
            }))
        }
        pub(super) async fn confirm_node_binding_after_onchain_gate(
            state: &AppState,
            id: &str,
            selected: &str,
            now: DateTime<Utc>,
        ) -> Result<(String, DateTime<Utc>, AdminIdentifyOutput), GateError> {
            let challenge = state
                .db
                .with_client(|c| repo::get_node_binding_challenge_conn(c, id))
                .map_err(GateError::Db)?
                .ok_or_else(|| GateError::BindingInvalid("role selection challenge missing".into()))?;
            if challenge.consumed {
                return Err(GateError::BindingInvalid("role selection consumed".into()));
            }
            if now > challenge.expires_at {
                return Err(GateError::BindingExpired);
            }
            if !challenge
                .candidates
                .iter()
                .any(|c| c.candidate_id == selected)
            {
                return Err(GateError::BindingMismatch);
            }
            let (_, memberships) = validate_login_identity(state, &challenge.account_id, challenge.module.as_deref()).await?;
            let membership = memberships
                .iter()
                .find(|m| m.cid_number == selected)
                .ok_or(GateError::BindingMismatch)?;
            if !membership.permits_module(&state.modules, challenge.module.as_deref()) {
                return Err(GateError::NoAssignment);
            }
            let candidate = state
                .db
                .with_client(|c| candidate_from_membership_conn(c, membership))
                .map_err(classify_state_error)?;
            if membership.owner == chain_runtime::EntityPallet::Private {
                return Err(GateError::BindingMismatch);
            }
            state
                .db
                .with_client(|conn| {
                    let mut tx = conn.begin().map_err(|e| e.to_string())?;
                    repo::lock_node_binding_conn(&mut tx)?;
                    let fresh = repo::get_node_binding_challenge_conn(&mut tx, id)?
                        .ok_or("role selection missing")?;
                    if fresh.consumed || Utc::now() > fresh.expires_at {
                        return Err("role selection expired or consumed".into());
                    }
                    // 只有首次初始化创建节点归属；选择其它任职不会更换现有节点绑定。 / Only the first initialization creates node affiliation; selecting other positions will not replace the existing node binding.
                    if repo::get_active_node_binding_conn(&mut tx)?.is_none() {
                        repo::upsert_active_node_binding_conn(
                            &mut tx,
                            &NodeInstitutionBinding {
                                binding_id: Uuid::new_v4().to_string(),
                                candidate_id: candidate.candidate_id.clone(),
                                institution_code: candidate.institution_code.clone(),
                                institution_cid_number: candidate
                                    .institution_cid_number
                                    .clone()
                                    .ok_or("institution missing")?,
                                bound_account_id: challenge.account_id.clone(),
                                bound_at: now,
                                status: "ACTIVE".into(),
                            },
                        )?;
                    }
                    repo::consume_node_binding_challenge_conn(&mut tx, &challenge)?;
                    tx.commit().map_err(|e| e.to_string())
                })
                .map_err(GateError::Db)?;
            issue_session_for_candidate(state, &challenge.account_id, &candidate, now, false).await
        }
        fn initialize_private_workspace(
            db: &Db,
            cid: &str,
            code: &str,
            new_binding: Option<NodeInstitutionBinding>,
            projection: Option<&crate::institutions::ChainInstitution>,
        ) -> Result<(), String> {
            db.with_client(|conn| {
                let mut tx = conn.begin().map_err(|error| error.to_string())?;
                repo::lock_node_binding_conn(&mut tx)?;
                // 复核当前库的绑定。首次写入和投影共用事务，任一步失败均回滚。
                let binding = match repo::get_active_node_binding_conn(&mut tx)? {
                    Some(binding) => binding,
                    None => {
                        let binding = new_binding.ok_or("当前钱包无法初始化私权机构工作台")?;
                        repo::upsert_active_node_binding_conn(&mut tx, &binding)?;
                        binding
                    }
                };
                if binding.institution_cid_number != cid || binding.institution_code != code {
                    return Err("私权工作库绑定与当前机构不一致".into());
                }
                // 持锁复查，避免并发登录重写已保存的机构档案。
                if let Some((stored, _)) = Db::get_institution_with_accounts_conn(&mut tx, cid)? {
                    if stored.category != crate::cid::InstitutionCategory::PrivateInstitution
                        || stored.institution_code != code {
                        return Err("私权工作库机构投影与当前机构不一致".into());
                    }
                } else {
                    let chain = projection.filter(|chain| {
                        chain.is_private && chain.cid_number == cid && chain.institution_code == code
                    }).ok_or("缺少当前私权机构的链上投影")?;
                    let (province_code, city_code) = crate::institutions::r5_province_city(cid)?;
                    let scope = crate::institutions::NodeScope { province_code, city_code };
                    if !crate::institutions::apply_institution_projection_conn(&mut tx, chain, &scope)? {
                        return Err("私权机构投影未写入".into());
                    }
                }
                tx.commit().map_err(|error| error.to_string())
            })
        }

        async fn issue_session_for_candidate(
            state: &AppState,
            account: &str,
            candidate: &AdminInstitutionCandidate,
            now: DateTime<Utc>,
            private_application: bool,
        ) -> Result<(String, DateTime<Utc>, AdminIdentifyOutput), GateError> {
            let cid = candidate
                .institution_cid_number
                .as_deref()
                .ok_or(GateError::BindingMismatch)?;
            let identity =
                chain_runtime::identity_from_binding_parts(&candidate.institution_code, Some(cid))
                    .map_err(GateError::BindingInvalid)?;
            let view = chain_runtime::FinalizedChainView::connect()
                .await
                .map_err(GateError::ChainUnavailable)?;
            let snapshot = crate::institutions::registration_snapshot_at(cid, &view)
                .await.map_err(|e| GateError::Membership(e.into()))?;
            if (snapshot.owner == chain_runtime::EntityPallet::Private) != private_application {
                return Err(GateError::BindingMismatch);
            }
            let rows = crate::institutions::active_assignments_from_snapshot(&identity, &snapshot, &view, Some(account))
                .await.map_err(|e| GateError::Membership(e.into()))?;
            let wallet = super::parse_account_id_bytes(account).ok_or(GateError::NoAssignment)?;
            if crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
                .await.map_err(|e| GateError::Membership(e.into()))?.as_deref() != Some(candidate.person_cid.as_bytes())
            { return Err(GateError::NoAssignment); }
            let assignments = rows.iter().filter(|assignment| assignment.person_cid == candidate.person_cid);
            let onchain_assignment = assignments.clone().next();
            let local_roles = crate::local_roles::memberships(&state.db, cid, &candidate.person_cid).map_err(GateError::Db)?;
            if onchain_assignment.is_none() && local_roles.is_empty() { return Err(GateError::NoAssignment); }
            let mut role_codes: Vec<_> = local_roles.into_iter().map(|role| role.code).collect();
            let mut scope_province_names = Vec::new();
            let mut scope_city_name = None;
            let mut scope_town_name = None;
            for row in assignments {
                let (province, city, town) = chain_runtime::role_scope(
                    &snapshot.institution.institution_code, cid, &row.role_code, &snapshot.institution.town_code,
                ).map_err(GateError::AuthorizationScopeUnavailable)?;
                role_codes.push(row.role_code.clone());
                scope_province_names.extend(province);
                scope_city_name = scope_city_name.or(city);
                scope_town_name = scope_town_name.or(town);
            }
            role_codes.sort();
            role_codes.dedup();
            scope_province_names.sort();
            scope_province_names.dedup();
            let scope_province_name = (scope_province_names.len() == 1).then(|| scope_province_names[0].clone());
            let token = if private_application {
                format!("{}{cid}.{}", crate::PRIVATE_APPLICATION_TOKEN, Uuid::new_v4())
            } else {
                format!("{cid}.{}", Uuid::new_v4())
            };
            let expires = now + Duration::hours(8);
            let caps = if onchain_assignment.is_some() {
                crate::modules::capability::capabilities_for(&state.modules, &candidate.institution_code)
            } else { crate::modules::capability::EMPTY };
            let workspace = crate::workspace::build_login_workspace(
                &state.modules,
                &candidate.institution_code,
                candidate.short_name.as_deref(),
                caps,
                snapshot.owner,
            );
            let public_binding = if private_application {
                if !state.db.store.is_routed() {
                    return Err(GateError::BindingMismatch);
                }
                None
            } else {
                Some(repo::active_node_binding(&state.db).map_err(GateError::Db)?
                    .ok_or(GateError::BindingMismatch)?)
            };
            let may_initialize_private = private_application
                && crate::institutions::application_manager(cid, account, &view)
                    .await.map_err(|e| GateError::Membership(e.into()))?;
            let mut identify = state.db.institution(cid, async {
                if private_application {
                    // 仅缺行时读取已核验的最终块，网络读取在数据库事务之外。
                    let projection = if state.db.get_institution_with_accounts(cid).map_err(GateError::Db)?.is_none() {
                        let detail = chain_runtime::institution_lookup_at(cid, Some(view.block_hash.0)).await
                            .map_err(GateError::ChainUnavailable)?
                            .ok_or_else(|| GateError::ChainUnavailable("当前最终块缺少私权机构资料".into()))?;
                        let mut chain = crate::institutions::chain_institution_from_lookup(cid, detail)
                            .map_err(GateError::ChainUnavailable)?;
                        // 私权非法人分支和公权分支共用 CID 类别，归属取已核验的链上命名空间。
                        chain.is_private = snapshot.owner == chain_runtime::EntityPallet::Private;
                        Some(chain)
                    } else { None };
                    let binding = may_initialize_private.then(|| NodeInstitutionBinding {
                        binding_id: Uuid::new_v4().to_string(),
                        candidate_id: candidate.candidate_id.clone(),
                        institution_code: candidate.institution_code.clone(),
                        institution_cid_number: cid.into(),
                        bound_account_id: account.into(),
                        bound_at: now,
                        status: "ACTIVE".into(),
                    });
                    initialize_private_workspace(&state.db, cid, &candidate.institution_code, binding, projection.as_ref())
                        .map_err(GateError::Db)?;
                } else if state.db.store.is_routed() {
                    state.db.with_client(|conn| {
                        let mut tx = conn.begin().map_err(|error| error.to_string())?;
                        repo::lock_node_binding_conn(&mut tx)?;
                        if repo::get_active_node_binding_conn(&mut tx)?.is_none() {
                            let mut binding = public_binding.ok_or("节点绑定不可用")?;
                            binding.institution_cid_number = cid.into();
                            binding.institution_code = candidate.institution_code.clone();
                            repo::upsert_active_node_binding_conn(&mut tx, &binding)?;
                        }
                        tx.commit().map_err(|error| error.to_string())
                    }).map_err(GateError::Db)?;
                }
                let mut identify = AdminIdentifyOutput {
                    wallet_epoch: super::wallet::current_epoch(&state.db, &view, &candidate.person_cid)
                        .await.map_err(|e| GateError::Membership(e.into()))?,
                    person_cid: candidate.person_cid.clone(),
                    role_codes,
                    account_id: account.into(),
                    institution_cid_number: cid.into(),
                    institution_code: candidate.institution_code.clone(),
                    admin_level: candidate.admin_level.clone(),
                    family_name: onchain_assignment.map(|assignment| assignment.family_name.clone()).unwrap_or_default(),
                    given_name: onchain_assignment.map(|assignment| assignment.given_name.clone()).unwrap_or_default(),
                    scope_province_names,
                    scope_province_name,
                    scope_city_name,
                    scope_town_name,
                    short_name: candidate.short_name.clone(),
                    capabilities: caps,
                    workspace,
                    setup_required: false,
                };
                state
                    .db
                    .with_client(|conn| {
                        let mut tx = conn.begin().map_err(|e| e.to_string())?;
                        repo::lock_node_binding_conn(&mut tx)?;
                        if repo::get_active_node_binding_conn(&mut tx)?.is_none() {
                            return Err("node binding missing".into());
                        }
                        if tx.read_optional(
                            onpsql::db::sql::auth::ISSUE_SESSION_FOR_CANDIDATE_SELECT,
                            &[&identify.wallet_epoch, &identify.person_cid],
                        ).map_err(|error| error.to_string())?.is_none() {
                            return Err("institution wallet binding changed during sign-in".into());
                        }
                        identify.setup_required = !crate::authentication::passkey::has_credential(
                            &mut tx,
                            &AdminSession::new(
                                token.clone(),
                                now,
                                identify.clone(),
                            )
                            .context(),
                        )?;
                        repo::insert_admin_session_conn(
                            &mut tx,
                            &AdminSession::new(
                                token.clone(),
                                now,
                                identify.clone(),
                            ),
                        )?;
                        tx.commit().map_err(|e| e.to_string())
                    })
                    .map_err(GateError::Db)?;
                Ok::<_, GateError>(identify)
            }).await.map_err(GateError::Db)??;
            identify.workspace.workspace_modules = state
                .modules
                .workspace_modules(cid, &crate::modules::session_headers(&token))
                .await;
            state.db.institution(cid, async {
                state.db.with_client(|conn| repo::update_session_workspace_conn(conn, &token, &identify.workspace))
            }).await.map_err(GateError::Db)?.map_err(GateError::Db)?;
            Ok((token, expires, identify))
        }
        pub async fn revoke_stale_admin_sessions_loop(db: Db) {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(45));
            loop {
                ticker.tick().await;
                if let Err(e) = revoke_stale_admin_sessions_once(&db).await {
                    tracing::warn!(error=%e,"recheck institution role sessions failed");
                }
            }
        }
        pub(crate) async fn revoke_stale_admin_sessions_once(db: &Db) -> Result<(), String> {
            let sessions = db.with_client(|conn| {
                conn.read_rows(onpsql::db::sql::auth::REVOKE_STALE_ADMIN_SESSIONS_ONCE_SELECT, &[])
                    .map_err(|error| error.to_string())
            })?;
            if sessions.is_empty() {
                return Ok(());
            }
            let view = chain_runtime::FinalizedChainView::connect().await?;
            for row in sessions {
                let value: serde_json::Value = row.get(1);
                let session: AdminSession = serde_json::from_value(value)
                    .map_err(|error| error.to_string())?;
                if session.historical_ballot.is_some() {
                    continue;
                }
                let identity = chain_runtime::identity_from_binding_parts(
                    &session.institution_code, Some(&session.institution_cid_number),
                )?;
                let active = crate::institutions::fetch_active_assignments_at(
                    &identity, &view, Some(&session.account_id),
                ).await?;
                if (!active.iter().any(|assignment| session.context().matches_assignment(assignment))
                    && crate::local_roles::memberships(db, &session.institution_cid_number, &session.person_cid)?.is_empty())
                    || !super::wallet::valid_epoch(db, &view, &session.context()).await?
                {
                    let hash: String = row.get(0);
                    db.with_client(|conn| {
                        conn.write_rows(onpsql::db::sql::auth::ADMIN_SESSION_DELETE, &[&hash])
                            .map_err(|error| error.to_string())?;
                        Ok(())
                    })?;
                }
            }
            Ok(())
        }

        #[cfg(test)]
        mod login_tests {
            auth_tests!(login_errors);
        }
    }
    mod signature {
        //! 解析账户公钥、验证岗位人员登录签名并清理过期挑战。 / Parse account public keys, verify login signatures by role holders, and clear expired challenges.

        use hex::FromHex;
        use schnorrkel::{signing_context, PublicKey as Sr25519PublicKey, Signature as Sr25519Signature};

        /// 校验岗位人员使用的签名钱包对原始字节的 sr25519 / ML-DSA 签名。 / Verify the role holder's signing wallet's sr25519 or ML-DSA signature over the raw bytes.
        ///
        /// 登录、机构接收证明和既有治理动作共用底层验签，消息域由调用方固定。 / Login, institution acceptance proofs, and existing governance actions share low-level signature verification; callers fix the message domain.
        /// - 扫码登录由 onauth 传入管道分隔的登录原文。 / OnAuth supplies the pipe-delimited login message.
        ///   (`QR_V1|k|id|system|expires|principal`,与冷端 `signature_message.dart` 同源); / (`QR_V1|k|id|system|expires|principal`, same source as the cold end `signature_message.dart`);
        /// - 治理动作:`action_sign::verify_account_signature` 传 / - Governance action: `action_sign::verify_account_signature` transmission
        ///   `signing_message(OP_SIGN_ONSTATE_CONFIRM, payload)` 的 32 字节摘要。 / The 32-byte summary of `signing_message(OP_SIGN_ONSTATE_CONFIRM, payload)`.
        pub fn verify_admin_signature_bytes(
            account_id: &str,
            message: &[u8],
            signature_text: &str,
        ) -> bool {
            // 当前绑定钱包首次登录也可携带ML-DSA公钥信封；签名原文不变。 / The currently bound wallet may include an ML-DSA public-key envelope on its first login; the signed text remains unchanged.
            if let Ok(wire) = hex::decode(signature_text.trim_start_matches("0x")) {
                if let Ok((public, signature)) = runtime::mldsa::decode_pq_signature(&wire) {
                    if let Some(account) = parse_account_id_bytes(account_id) {
                        return runtime::mldsa::verify_account_signature(
                            &account, &public, message, &signature,
                        );
                    }
                    return false;
                }
            }
            let Some(public_key_bytes) = parse_sr25519_public_key_bytes(account_id) else {
                return false;
            };
            let normalized_sig = strip_0x_prefix(signature_text);
            let sig_bytes = match Vec::from_hex(normalized_sig) {
                Ok(v) if v.len() == 64 => v,
                _ => return false,
            };
            let sig_arr: [u8; 64] = match sig_bytes.as_slice().try_into() {
                Ok(v) => v,
                Err(_) => return false,
            };
            let public_key = match Sr25519PublicKey::from_bytes(&public_key_bytes) {
                Ok(v) => v,
                Err(_) => return false,
            };
            let signature = match Sr25519Signature::from_bytes(&sig_arr) {
                Ok(v) => v,
                Err(_) => return false,
            };
            let ctx = signing_context(b"substrate");
            public_key.verify(ctx.bytes(message), &signature).is_ok()
        }

        /// 解析 sr25519 签名公钥，返回小写 `0x` 加 64 位十六进制。 / Parse an sr25519 signing public key and return lowercase 0x followed by 64 hexadecimal digits.
        pub(crate) fn parse_sr25519_public_key(public_key: &str) -> Option<String> {
            let public_key = public_key.trim();
            if public_key.len() != 66 || !public_key.starts_with("0x") {
                return None;
            }
            let raw = &public_key[2..];
            if raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                return Some(public_key.to_string());
            }
            None
        }

        pub(crate) fn parse_sr25519_public_key_bytes(public_key: &str) -> Option<[u8; 32]> {
            let public_key = parse_sr25519_public_key(public_key)?;
            let bytes = Vec::from_hex(strip_0x_prefix(&public_key)).ok()?;
            bytes.as_slice().try_into().ok()
        }

        /// 把规范账户 ID 解码为当前 runtime 使用的 32 字节账户值。 / Decode the standard account ID into the 32-byte account value used by the current runtime.
        pub fn parse_account_id_bytes(account_id: &str) -> Option<[u8; 32]> {
            let account_id = crate::crypto::pubkey::normalize_account_id(account_id)?;
            let bytes = Vec::from_hex(&account_id[2..]).ok()?;
            bytes.as_slice().try_into().ok()
        }

        /// 去掉 0x/0X 前缀，仅用于 hex::decode 前的临时处理，不用于存储。 / Remove the 0x/0X prefix, which is only used for temporary processing before hex::decode, not for storage.
        fn strip_0x_prefix(value: &str) -> &str {
            value
                .trim()
                .strip_prefix("0x")
                .or_else(|| value.trim().strip_prefix("0X"))
                .unwrap_or(value.trim())
        }


    }

    pub(crate) use guards::{
        admin_session, bearer_token, current_context, validate_current_assignment, historical_admin,
    };
    #[cfg(any(test, feature = "test-support"))]
    pub async fn with_test_admin<T>(
        token: &str,
        context: AdminAuthContext,
        request: impl std::future::Future<Output = T>,
    ) -> T {
        guards::with_verified_admin(token.to_owned(), context, None, request).await
    }

    pub(crate) use guards::current_chain_context;
    pub use guards::{
        current_context as refresh_admin_context, permission_context,
        require_admin_any, require_admin_session, select_permission_role, validate_selected_permission,
        verified_finalized_view,
    };
    pub(crate) use handler::{
        admin_auth_check, admin_auth_confirm_node_binding, admin_logout,
        require_admin_session_middleware,
    };
    pub use model::{AdminAuthContext, AdminRole, NodeInstitutionBinding};
    pub(crate) use model::{
        AdminInstitutionCandidate, AdminSession, NodeBindingChallenge,
    };
    pub use onchain_gate::revoke_stale_admin_sessions_loop;
    pub use signature::parse_account_id_bytes;
    pub use signature::verify_admin_signature_bytes;


}

pub mod passkey {
    //! 执行WebAuthn注册与断言流程，签发一次性管理员授权令牌。 / Perform the WebAuthn registration and assertions process and issue a one-time administrator authorization token.

    #![allow(clippy::result_large_err)]

    /// 两个 HTTPS 宿主只转发浏览器请求，由节点完成 WebAuthn。
    pub fn router() -> axum::Router<crate::AppState> {
        routes().into_iter().fold(axum::Router::new(), |router, route| {
            router.route(&route.description.path, route.handler)
        })
    }

    pub(crate) fn routes() -> [crate::modules::model::ModuleRoute; 5] {
        use axum::routing::{get, post};
        use crate::modules::model::ModuleRoute;

        [
            ModuleRoute::new(
                "auth",
                "/api/node/auth/passkey/register/begin",
                &["POST"],
                post(forward),
            ),
            ModuleRoute::new(
                "auth",
                "/api/node/auth/passkey/register/finish",
                &["POST"],
                post(forward),
            ),
            ModuleRoute::new(
                "auth",
                "/api/node/auth/passkey/assert/begin",
                &["POST"],
                post(forward),
            ),
            ModuleRoute::new(
                "auth",
                "/api/node/auth/passkey/assert/finish",
                &["POST"],
                post(forward),
            ),
            ModuleRoute::new(
                "auth",
                "/api/node/auth/passkey/status",
                &["GET"],
                get(forward),
            ),
        ]
    }

    use onpsql::db::SqlConnection;
    mod store {
        // Passkey凭证绑定真实人员和identity绑定；仪式及一次性断言同时锁定当前机构岗位。 / Passkey credentials bind real personnel and identity binding; rituals and one-time assertions pinned the current institutional position at the same time.

        fn credential_scope(subject: &AdminAuthContext) -> std::borrow::Cow<'_, str> {
            if subject.private_application {
                format!("{}:{}", crate::PRIVATE_APPLICATION_ORIGIN, subject.wallet_epoch).into()
            } else {
                subject.wallet_epoch.as_str().into()
            }
        }

        use crate::authentication::login::AdminAuthContext;
        use chrono::{DateTime, Utc};
        use onpsql::institution::passkey::{self, PasskeySubject};
        use postgres::GenericClient;
        #[cfg(any(feature = "node-passkey", test))]
        use webauthn_rs::prelude::Passkey;

        fn scoped<T>(context: &AdminAuthContext, call: impl FnOnce(PasskeySubject<'_>) -> T) -> T {
            let epoch = credential_scope(context);
            call(PasskeySubject {
                epoch: &epoch,
                person_cid: &context.person_cid,
                account_id: &context.account_id,
                institution_cid_number: &context.institution_cid_number,
            })
        }

        #[cfg(any(feature = "node-passkey", test))]
        pub(in super::super) fn insert_credential_conn(conn: &mut impl GenericClient, id: &str,
            subject: &AdminAuthContext, passkey: &Passkey) -> Result<(), String> {
            scoped(subject, |subject| passkey::insert_credential_conn(conn, id, subject, passkey))
        }
        #[cfg(any(feature = "node-passkey", test))]
        pub(in super::super) fn list_credentials_conn(conn: &mut impl GenericClient,
            subject: &AdminAuthContext) -> Result<Vec<Passkey>, String> {
            scoped(subject, |subject| passkey::list_credentials_conn(conn, subject))?
                .into_iter().map(|value| serde_json::from_value(value).map_err(|error| error.to_string())).collect()
        }
        #[cfg(any(feature = "node-passkey", test))]
        pub(in super::super) fn update_credential_conn(conn: &mut impl GenericClient, id: &str,
            subject: &AdminAuthContext, passkey: &Passkey) -> Result<(), String> {
            scoped(subject, |subject| passkey::update_credential_conn(conn, id, subject, passkey))
        }
        #[cfg(any(feature = "node-passkey", test))]
        pub(in super::super) fn insert_ceremony_conn(conn: &mut impl GenericClient, id: &str,
            subject: &AdminAuthContext, kind: &str, state: &serde_json::Value, expires: DateTime<Utc>) -> Result<(), String> {
            scoped(subject, |subject| passkey::insert_ceremony_conn(conn, id, subject, kind, state, expires))
        }
        #[cfg(any(feature = "node-passkey", test))]
        pub(in super::super) fn take_ceremony_conn(conn: &mut impl GenericClient, id: &str,
            subject: &AdminAuthContext, kind: &str, now: DateTime<Utc>) -> Result<Option<serde_json::Value>, String> {
            scoped(subject, |subject| passkey::take_ceremony_conn(conn, id, subject, kind, now))
        }
        #[cfg(any(feature = "node-passkey", test))]
        pub(in super::super) fn insert_assertion_conn(conn: &mut impl GenericClient, id: &str,
            subject: &AdminAuthContext, expires: DateTime<Utc>) -> Result<(), String> {
            scoped(subject, |subject| passkey::insert_assertion_conn(conn, id, subject, expires))
        }
        pub(super) fn has_credential_conn(conn: &mut impl GenericClient,
            subject: &AdminAuthContext) -> Result<bool, String> {
            scoped(subject, |subject| passkey::has_credential_conn(conn, subject))
        }
        pub(super) fn consume_assertion_conn(conn: &mut impl GenericClient, id: &str,
            subject: &AdminAuthContext, now: DateTime<Utc>) -> Result<bool, String> {
            scoped(subject, |subject| passkey::consume_assertion_conn(conn, id, subject, now))
        }

        #[cfg(any(feature = "node-passkey", test))]
        pub(in super::super) use passkey::cleanup_passkey_state_conn;
    }

    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use chrono::Utc;
    use crate::authentication::login::admin_session;
    use crate::{api_error, AppState};

    const LIMIT: usize = 2 * 1024 * 1024;
    const NODE_AUTHORITY: &str = "x-node-passkey";

    #[derive(Clone)]
    struct NodePasskey {
        port: u16,
        authority: String,
        client: reqwest::Client,
    }

    impl NodePasskey {
        fn connect(port: u16, authority: String, certificate: &[u8]) -> Result<Self, String> {
            let certificate = reqwest::Certificate::from_der(certificate)
                .map_err(|_| "节点 Passkey 公开证书无效")?;
            let client = reqwest::Client::builder().https_only(true).no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .tls_certs_only([certificate])
                .timeout(std::time::Duration::from_secs(20))
                .build().map_err(|_| "无法构造节点 Passkey 客户端")?;
            Ok(Self { port, authority, client })
        }

        fn configured() -> Option<&'static Self> {
            static CLIENT: std::sync::OnceLock<Option<NodePasskey>> = std::sync::OnceLock::new();
            CLIENT.get_or_init(|| {
                let port = std::env::var("NODE_PASSKEY_PORT").ok()?.parse().ok()?;
                let authority = std::env::var("NODE_PASSKEY_AUTHORITY").ok()?;
                let certificate = hex::decode(std::env::var("ONCHAIN_LOCAL_RPC_CERTIFICATE").ok()?).ok()?;
                Self::connect(port, authority, &certificate).ok()
            }).as_ref()
        }
    }

    async fn forward(request: axum::extract::Request) -> Response {
        use axum::{body::{Body, to_bytes}, http::header};

        if crate::authentication::login::bearer_token(request.headers()).is_none() {
            return api_error(StatusCode::UNAUTHORIZED, 1002, "admin auth required");
        }
        let unavailable = || api_error(StatusCode::SERVICE_UNAVAILABLE, 5003, "节点 Passkey 服务不可用");
        #[cfg(test)]
        let fixture = request.extensions().get::<NodePasskey>().cloned();
        #[cfg(not(test))]
        let fixture: Option<NodePasskey> = None;
        let Some(node) = fixture.or_else(|| NodePasskey::configured().cloned()) else {
            return unavailable();
        };
        let (parts, body) = request.into_parts();
        let Ok(body) = to_bytes(body, LIMIT).await else {
            return api_error(StatusCode::PAYLOAD_TOO_LARGE, 1001, "Passkey 请求过大");
        };
        let platform = crate::platform_url();
        let origin = match parts.headers.get(header::ORIGIN).map(|value| value.to_str()).transpose() {
            Ok(origin) => origin.unwrap_or_else(|| platform.trim_end_matches('/')),
            Err(_) => return api_error(StatusCode::FORBIDDEN, 1003, "Passkey 来源无效"),
        };
        let mut request = node.client.request(parts.method, format!("https://127.0.0.1:{}{}", node.port, parts.uri.path()))
            .header(NODE_AUTHORITY, node.authority)
            .header(header::ORIGIN, origin);
        for name in [header::AUTHORIZATION.as_str(), header::CONTENT_TYPE.as_str(), PASSKEY_ASSERTION_HEADER] {
            if let Some(value) = parts.headers.get(name) {
                request = request.header(name, value);
            }
        }
        let Ok(response) = request.body(body).send().await else { return unavailable() };
        let status = response.status();
        let content_type = response.headers().get(header::CONTENT_TYPE).cloned();
        let Ok(body) = response.bytes().await else { return unavailable() };
        let mut output = (status, Body::from(body)).into_response();
        if let Some(content_type) = content_type {
            output.headers_mut().insert(header::CONTENT_TYPE, content_type);
        }
        output.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
        output
    }

    /// X-Passkey-Assertion 头:携一次性断言令牌,Passkey / PasskeyColdSign 档提交时消费。 / X-Passkey-Assertion header: carry a one-time assertions token, Passkey / PasskeyColdSign file is consumed when submitted.
    pub(crate) const PASSKEY_ASSERTION_HEADER: &str = "x-passkey-assertion";

    /// 仅登录签发和密钥初始化读取凭证事实；业务读取直接使用会话阶段。 / Only log in to issue and initialize to read the certificate fact; business reading directly uses the session stage.
    pub(crate) fn has_credential(
        conn: &mut impl postgres::GenericClient,
        ctx: &crate::authentication::login::AdminAuthContext,
    ) -> Result<bool, String> {
        store::has_credential_conn(conn, ctx)
    }

    /// passkey 断言已成功消费的凭证。 / Passkey assertions credentials that have been successfully consumed.
    ///
    /// 字段私有且本模块不提供任何公开构造函数,全仓唯一产出点是 / The field is private and this module does not provide any public constructors. The only output point of the whole warehouse is
    /// [`require_passkey_assertion`]。凡是要求"链上写必须先过 passkey"的下游入口 / [`require_passkey_assertion`]. Any downstream entrance that requires "on-chain writing must passkey first"
    /// (如冷签会话创建)都把它作为必填参数,于是"忘记做 passkey 就发链交易" / (Such as cold signature session creation) is used as a required parameter, so "forget to do passkey and send chain transactions"
    /// 变成编译期错误,而不是靠每个 handler 自觉调用——那正是本轮审计发现 / It becomes a compilation error, instead of relying on each handler to call consciously - that's what this round of audit found.
    /// 8 个冷签会话创建点里有 4 个漏做 passkey 的根因。 / There are 4 root causes of missing passkey in the 8 cold signature session creation points.
    #[derive(Debug)]
    pub struct PasskeyProof {
        pub(crate) wallet_epoch: String,
        pub(crate) person_cid: String,
        pub(crate) institution_cid_number: String,
        pub(crate) institution_code: String,
        account_id: String,
        binding: crate::authentication::login::NodeInstitutionBinding,
    }
    impl PasskeyProof {
        pub fn binding_id(&self) -> &str {
            &self.binding.binding_id
        }
        pub(crate) fn matches_binding(
            &self,
            account: &str,
            binding: &crate::authentication::login::NodeInstitutionBinding,
        ) -> bool {
            self.account_id == account && self.binding.binding_id == binding.binding_id
        }
    }

    fn proof_id_prefix(kind: &str, session: &crate::authentication::login::AdminSession) -> String {
        match session.historical_ballot {
            Some(_) => format!("pk-{kind}-ballot-{}-", crate::authentication::repo::admin_session_token_hash(&session.token)),
            None => format!("pk-{kind}-"),
        }
    }

    fn proof_id_matches(kind: &str, session: &crate::authentication::login::AdminSession, id: &str) -> bool {
        id.strip_prefix(&proof_id_prefix(kind, session)).is_some_and(|suffix| uuid::Uuid::parse_str(suffix).is_ok())
    }

    /// Passkey / PasskeyColdSign 档 step-up:消费 `X-Passkey-Assertion` 头的一次性断言令牌。 / Passkey / PasskeyColdSign file step-up: A one-time assertions token that consumes the `X-Passkey-Assertion` header.
    ///
    /// 业务请求必须携带节点签发且尚未使用的一次性令牌。
    ///
    /// 成功时返回 [`PasskeyProof`],作为下游链上写入口的通行凭证。 / Return [`PasskeyProof`] when successful, as a pass certificate for writing the entrance on the downstream chain.
    pub fn require_passkey_assertion(
        state: &AppState,
        headers: &HeaderMap,
        account_id: &str,
    ) -> Result<PasskeyProof, Response> {
        // 一次性令牌只有节点成功验证 WebAuthn 断言后才能签发。
        let session = admin_session(state, headers)?;
        if session.account_id != account_id {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                2003,
                "Passkey account differs from session",
            ));
        }
        let assertion_id = headers
            .get(PASSKEY_ASSERTION_HEADER)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 2003, "passkey assertion required"))?
            .to_string();
        let historical = session.historical_ballot.is_some();
        if (historical && !proof_id_matches("assert", &session, &assertion_id))
            || (!historical && assertion_id.starts_with("pk-assert-ballot-")) {
            return Err(api_error(StatusCode::FORBIDDEN, 2003, "Passkey 断言不属于本会话"));
        }
        let account_id = account_id.to_string();
        // 即使业务路由已经进入公民付，断言也只能在签发会话所属的工作台消费一次。
        let cid = &session.institution_cid_number;
        let pool = if let Some(pool) = state.db.store.isolated_pool() {
            pool
        } else {
            crate::onauth::subject_module(cid).and_then(|module| state.db.store.existing(cid, module))
                .map_err(|_| api_error(StatusCode::FORBIDDEN, 2003, "机构会话数据库不可用"))?
        };
        let proof = pool.with_client(move |conn| {
                let mut tx = conn.begin().map_err(|e| e.to_string())?;
                crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
                let Some(binding) = crate::authentication::repo::get_active_node_binding_conn(&mut tx)?
                else {
                    return Ok(None);
                };
                if !store::consume_assertion_conn(
                    &mut tx,
                    assertion_id.as_str(),
                    &session.context(),
                    Utc::now(),
                )? {
                    return Ok(None);
                }
                if historical && tx.write_rows(
                    onpsql::db::sql::auth::CLAIM_HISTORICAL_BALLOT_UPDATE,
                    &[&crate::authentication::repo::admin_session_token_hash(&session.token), &Utc::now().timestamp_millis()],
                ).map_err(|e| e.to_string())? != 1 {
                    return Ok(None);
                }
                tx.commit().map_err(|e| e.to_string())?;
                Ok(Some(PasskeyProof {
                    wallet_epoch: session.wallet_epoch,
                    person_cid: session.person_cid,
                    institution_cid_number: session.institution_cid_number,
                    institution_code: session.institution_code,
                    account_id,
                    binding,
                }))
            })
            .map_err(|err| {
                tracing::error!(error = %err, "passkey assertion check failed");
                api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    "passkey assertion check failed",
                )
            })?;
        proof.ok_or_else(|| {
            api_error(
                StatusCode::FORBIDDEN,
                2003,
                "passkey assertion invalid or expired",
            )
        })
    }

    #[cfg(feature = "node-passkey")]
    pub use engine::node_router;

    #[cfg(any(feature = "node-passkey", test))]
    mod engine {
        use super::*;
        use axum::extract::State;
        use axum::Json;
        use chrono::Duration;
        use serde::{Deserialize, Serialize};
        use uuid::Uuid;
        use webauthn_rs::prelude::{
            PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential,
            Url, Webauthn, WebauthnBuilder,
        };

        use crate::authentication::login::{bearer_token, require_admin_any, require_admin_session};
        use crate::response::ApiResponse;

        /// 本机 TLS 入口仅接受当前节点启动的宿主，并再次验证浏览器来源、会话和机构。
        pub fn node_router(state: AppState, authority: String) -> axum::Router {
            use axum::{extract::{DefaultBodyLimit, Request}, http::header, middleware, routing::{get, post}};
            let handlers = [post(register_begin), post(register_finish), post(assert_begin),
                post(assert_finish), get(passkey_status)];
            let router = super::routes().into_iter().zip(handlers).fold(axum::Router::new(),
                |router, (route, handler)| router.route(&route.description.path, handler));
            crate::institution_routes(router, state.clone())
                .layer(DefaultBodyLimit::max(LIMIT))
                .layer(middleware::from_fn(move |request: Request, next: middleware::Next| {
                    let authority = authority.clone();
                    async move {
                        let headers = request.headers();
                        if headers.get(NODE_AUTHORITY).and_then(|value| value.to_str().ok()) != Some(authority.as_str()) {
                            return api_error(StatusCode::FORBIDDEN, 1003, "节点 Passkey 调用未授权");
                        }
                        use crate::ApplicationAudience;
                        let audience = bearer_token(headers).as_deref().and_then(ApplicationAudience::from_token);
                        let platform = crate::platform_url();
                        let expected = match audience {
                            Some(ApplicationAudience::Private) => crate::PRIVATE_APPLICATION_ORIGIN,
                            Some(ApplicationAudience::Personal) => return api_error(StatusCode::FORBIDDEN, 1003, "个人会话不可办理机构 Passkey"),
                            None => platform.trim_end_matches('/'),
                        };
                        if headers.get(header::ORIGIN).and_then(|value| value.to_str().ok()) != Some(expected) {
                            return api_error(StatusCode::FORBIDDEN, 1003, "Passkey 来源不匹配");
                        }
                        next.run(request).await
                    }
                }))
                .with_state(state)
        }

        const CEREMONY_TTL_SECONDS: i64 = 300;
        const ASSERTION_TTL_SECONDS: i64 = 120;

        /// 人员 Passkey 的用户句柄绑定 CID、钱包账户和本地钱包安全标识。
        const PASSKEY_USER_NS: Uuid = Uuid::from_bytes([
            0x6f, 0x6e, 0x63, 0x68, 0x69, 0x6e, 0x61, 0x70, 0x61, 0x73, 0x6b, 0x65, 0x79, 0x75, 0x69, 0x64,
        ]);

        /// 按指定 RP ID / Origin 构造 WebAuthn；测试与固定入口共用真实校验。 / Construct WebAuthn according to the specified RP ID / Origin; test and fixed entrance share real verification.
        fn build_webauthn_from(rp_id: &str, origin: &str) -> Result<Webauthn, String> {
            let rp_origin =
                Url::parse(origin.trim()).map_err(|e| format!("invalid passkey origin: {e}"))?;
            WebauthnBuilder::new(rp_id.trim(), &rp_origin)
                .map_err(|e| format!("webauthn rp config invalid: {e}"))?
                .rp_name("onstate")
                .build()
                .map_err(|e| format!("webauthn build failed: {e}"))
        }

        fn build_webauthn(ctx: &crate::authentication::login::AdminAuthContext) -> Result<Webauthn, String> {
            if ctx.private_application {
                let origin = Url::parse(crate::PRIVATE_APPLICATION_ORIGIN).map_err(|error| error.to_string())?;
                return build_webauthn_from(origin.host_str().ok_or("私权工作台 RP 无效")?, origin.as_str());
            }
            build_webauthn_from(crate::PLATFORM_HOST, &crate::platform_url())
        }

        fn person_user_uuid(ctx: &crate::authentication::login::AdminAuthContext) -> Uuid {
            Uuid::new_v5(
                &PASSKEY_USER_NS,
                format!(
                    "{}|{}|{}",
                    ctx.person_cid, ctx.account_id, ctx.wallet_epoch
                )
                .as_bytes(),
            )
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct PasskeyBeginOutput<T: Serialize> {
            ceremony_id: String,
            challenge: T,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct PasskeyRegisterFinishInput {
            ceremony_id: String,
            credential: RegisterPublicKeyCredential,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct PasskeyAssertFinishInput {
            ceremony_id: String,
            credential: PublicKeyCredential,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct PasskeyAssertionOutput {
            assertion_id: String,
            expires_at: i64,
        }

        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct PasskeyStatusOutput {
            registered: bool,
        }

        fn passkey_config_error() -> Response {
            api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                5003,
                "passkey not configured",
            )
        }

        fn passkey_error(err: String) -> Response {
            if let Some(rest) = err.strip_prefix("http:forbidden:") {
                return api_error(StatusCode::FORBIDDEN, 2003, rest);
            }
            if let Some(rest) = err.strip_prefix("http:bad_request:") {
                return api_error(StatusCode::BAD_REQUEST, 1001, rest);
            }
            tracing::error!(error = %err, "passkey operation failed");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                5001,
                "passkey operation failed",
            )
        }

        /// 开始注册:为登录管理员生成 passkey 注册挑战。 / Start registration: Generate a passkey registration challenge for the login administrator.
        pub(crate) async fn register_begin(
            State(state): State<AppState>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            let ctx = match require_admin_session(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let webauthn = match build_webauthn(&ctx) {
                Ok(v) => v,
                Err(err) => {
                    tracing::error!(error = %err, "passkey config invalid");
                    return passkey_config_error();
                }
            };
            let account_id = ctx.account_id.clone();
            let user_uuid = person_user_uuid(&ctx);
            let now = Utc::now();
            let result = state.db.with_client(move |conn| {
                store::cleanup_passkey_state_conn(conn, now)?;
                let existing = store::list_credentials_conn(conn, &ctx)?;
                let exclude = existing
                    .iter()
                    .map(|p| p.cred_id().clone())
                    .collect::<Vec<_>>();
                let (ccr, reg_state) = webauthn
                    .start_passkey_registration(
                        user_uuid,
                        account_id.as_str(),
                        account_id.as_str(),
                        if exclude.is_empty() {
                            None
                        } else {
                            Some(exclude)
                        },
                    )
                    .map_err(|e| format!("start passkey registration failed: {e}"))?;
                let ceremony_id = format!("pk-reg-{}", Uuid::new_v4());
                let state_json = serde_json::to_value(&reg_state)
                    .map_err(|e| format!("encode reg state failed: {e}"))?;
                store::insert_ceremony_conn(
                    conn,
                    ceremony_id.as_str(),
                    &ctx,
                    "REG",
                    &state_json,
                    now + Duration::seconds(CEREMONY_TTL_SECONDS),
                )?;
                Ok((ceremony_id, ccr))
            });
            match result {
                Ok((ceremony_id, challenge)) => Json(ApiResponse {
                    code: 0,
                    message: "ok".to_string(),
                    data: PasskeyBeginOutput {
                        ceremony_id,
                        challenge,
                    },
                })
                .into_response(),
                Err(err) => passkey_error(err),
            }
        }

        /// 完成注册:校验认证器响应并落库 passkey 凭证。 / Complete registration by validating the authenticator response and storing the passkey credential.
        pub(crate) async fn register_finish(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(input): Json<PasskeyRegisterFinishInput>,
        ) -> impl IntoResponse {
            let ctx = match require_admin_session(&state, &headers) {
                Ok(ctx) => ctx,
                Err(response) => return response,
            };
            let webauthn = match build_webauthn(&ctx) {
                Ok(value) => value,
                Err(error) => {
                    tracing::error!(error = %error, "passkey config invalid");
                    return passkey_config_error();
                }
            };
            let token = bearer_token(&headers).unwrap_or_default();
            let assertion = headers
                .get(PASSKEY_ASSERTION_HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);
            let result = state.db.with_client(move |conn| {
                let mut tx = conn.begin().map_err(|error| error.to_string())?;
                crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
                let hash = crate::authentication::repo::admin_session_token_hash(&token);
                if tx
                    .read_optional(
                        onpsql::db::sql::auth::REGISTER_FINISH_SELECT,
                        &[&hash],
                    )
                    .map_err(|error| error.to_string())?
                    .is_none()
                {
                    return Err("http:forbidden:login session is no longer valid".into());
                }
                // 等待绑定及会话锁后再判断期限，不能使用锁前时间接受过期注册或断言。 / Wait for the binding and session lock to judge the period. You can't use the pre-lock time to accept expired registrations or assertions.
                let now = Utc::now();
                let session = crate::authentication::repo::get_admin_session_conn(&mut tx, &token)?
                    .ok_or("http:forbidden:login session is no longer valid")?;
                let _binding = crate::authentication::repo::get_active_node_binding_conn(&mut tx)?
                    .ok_or("http:forbidden:node binding missing")?;
                if session.account_id != ctx.account_id
                    || session.person_cid != ctx.person_cid
                    || session.institution_cid_number != ctx.institution_cid_number
                    || session.wallet_epoch != ctx.wallet_epoch
                    || now > session.expires_at
                {
                    return Err("http:forbidden:login session is no longer valid".into());
                }
                let existing = has_credential(&mut tx, &ctx)?;
                if existing {
                    // 已有密钥的新增/更新是本地安全写，必须消费已有凭证的一次断言。 / The addition/update of the existing key is a local secure write, and an assertion of the existing credentials must be consumed.
                    let assertion = assertion
                        .as_deref()
                        .ok_or("http:forbidden:passkey assertion required")?;
                    if !store::consume_assertion_conn(&mut tx, assertion, &ctx, now)? {
                        return Err("http:forbidden:passkey assertion invalid or expired".into());
                    }
                } else if !session.setup_required {
                    return Err("http:forbidden:passkey setup state invalid".into());
                }
                let state_json = store::take_ceremony_conn(&mut tx, &input.ceremony_id, &ctx, "REG", now)?
                    .ok_or("http:forbidden:passkey ceremony invalid or expired")?;
                let reg_state: PasskeyRegistration = serde_json::from_value(state_json)
                    .map_err(|error| format!("decode reg state failed: {error}"))?;
                let passkey = webauthn
                    .finish_passkey_registration(&input.credential, &reg_state)
                    .map_err(|error| {
                        format!("http:bad_request:passkey registration verify failed: {error}")
                    })?;
                store::insert_credential_conn(
                    &mut tx,
                    &hex::encode(passkey.cred_id().as_ref()),
                    &ctx,
                    &passkey,
                )?;
                crate::authentication::repo::complete_passkey_setup_conn(&mut tx, &ctx)?;
                tx.commit().map_err(|error| error.to_string())?;
                Ok(())
            });
            match result {
                Ok(()) => Json(ApiResponse {
                    code: 0,
                    message: "ok".into(),
                    data: "passkey registered",
                })
                .into_response(),
                Err(error) => passkey_error(error),
            }
        }

        /// 开始断言：已完成设置的会话取得一次性Passkey挑战。 / Start assertions: The session that has been set up will get a one-time Passkey challenge.

        pub(crate) async fn assert_begin(
            State(state): State<AppState>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            let ctx = match require_admin_any(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let session = match admin_session(&state, &headers) {
                Ok(session) => session,
                Err(response) => return response,
            };
            if session.historical_vote_used {
                return api_error(StatusCode::FORBIDDEN, 2003, "原票据会话已用于签名准备");
            }
            let webauthn = match build_webauthn(&ctx) {
                Ok(v) => v,
                Err(err) => {
                    tracing::error!(error = %err, "passkey config invalid");
                    return passkey_config_error();
                }
            };
            let now = Utc::now();
            let result = state.db.with_client(move |conn| {
                store::cleanup_passkey_state_conn(conn, now)?;
                let passkeys = store::list_credentials_conn(conn, &ctx)?;
                if passkeys.is_empty() {
                    return Err("http:forbidden:no passkey registered".to_string());
                }
                let (rcr, auth_state) = webauthn
                    .start_passkey_authentication(&passkeys)
                    .map_err(|e| format!("start passkey authentication failed: {e}"))?;
                let ceremony_id = format!("{}{}", proof_id_prefix("auth", &session), Uuid::new_v4());
                let state_json = serde_json::to_value(&auth_state)
                    .map_err(|e| format!("encode auth state failed: {e}"))?;
                store::insert_ceremony_conn(
                    conn,
                    ceremony_id.as_str(),
                    &ctx,
                    "AUTH",
                    &state_json,
                    now + Duration::seconds(CEREMONY_TTL_SECONDS),
                )?;
                Ok((ceremony_id, rcr))
            });
            match result {
                Ok((ceremony_id, challenge)) => Json(ApiResponse {
                    code: 0,
                    message: "ok".to_string(),
                    data: PasskeyBeginOutput {
                        ceremony_id,
                        challenge,
                    },
                })
                .into_response(),
                Err(err) => passkey_error(err),
            }
        }

        /// 完成断言:校验认证器响应,更新凭证 counter,签发一次性断言令牌。 / Complete assertions: check the authenticator response, update the voucher counter, and issue a one-time assertions token.
        pub(crate) async fn assert_finish(
            State(state): State<AppState>,
            headers: HeaderMap,
            Json(input): Json<PasskeyAssertFinishInput>,
        ) -> impl IntoResponse {
            let ctx = match require_admin_any(&state, &headers) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let session = match admin_session(&state, &headers) {
                Ok(session) => session,
                Err(response) => return response,
            };
            if session.historical_vote_used {
                return api_error(StatusCode::FORBIDDEN, 2003, "原票据会话已用于签名准备");
            }
            let webauthn = match build_webauthn(&ctx) {
                Ok(v) => v,
                Err(err) => {
                    tracing::error!(error = %err, "passkey config invalid");
                    return passkey_config_error();
                }
            };
            if (session.historical_ballot.is_some() && !proof_id_matches("auth", &session, &input.ceremony_id))
                || (session.historical_ballot.is_none() && input.ceremony_id.starts_with("pk-auth-ballot-")) {
                return api_error(StatusCode::FORBIDDEN, 2003, "Passkey 挑战不属于本会话");
            }
            let now = Utc::now();
            let result = state.db.with_client(move |conn| {
                let Some(state_json) =
                    store::take_ceremony_conn(conn, input.ceremony_id.as_str(), &ctx, "AUTH", now)?
                else {
                    return Err("http:forbidden:passkey ceremony invalid or expired".to_string());
                };
                let auth_state: PasskeyAuthentication = serde_json::from_value(state_json)
                    .map_err(|e| format!("decode auth state failed: {e}"))?;
                let auth_result = webauthn
                    .finish_passkey_authentication(&input.credential, &auth_state)
                    .map_err(|e| format!("http:forbidden:passkey authentication verify failed: {e}"))?;
                // counter 递增 / backup 状态变化时回写匹配凭证(webauthn-rs 已做 counter 回退安全校验)。 / Counter increment / backup write back the matching credentials when the status changes (webauthn-rs has done the counter return security check).
                if auth_result.needs_update() {
                    let mut passkeys = store::list_credentials_conn(conn, &ctx)?;
                    for passkey in passkeys.iter_mut() {
                        if passkey.update_credential(&auth_result) == Some(true) {
                            let credential_id = hex::encode(passkey.cred_id().as_ref());
                            store::update_credential_conn(conn, credential_id.as_str(), &ctx, passkey)?;
                        }
                    }
                }
                let assertion_id = format!("{}{}", proof_id_prefix("assert", &session), Uuid::new_v4());
                let expires_at = now + Duration::seconds(ASSERTION_TTL_SECONDS);
                store::insert_assertion_conn(conn, assertion_id.as_str(), &ctx, expires_at)?;
                Ok((assertion_id, expires_at.timestamp()))
            });
            match result {
                Ok((assertion_id, expires_at)) => Json(ApiResponse {
                    code: 0,
                    message: "ok".to_string(),
                    data: PasskeyAssertionOutput {
                        assertion_id,
                        expires_at,
                    },
                })
                .into_response(),
                Err(err) => passkey_error(err),
            }
        }

        /// 查询当前管理员是否已注册 passkey(操作列红点 / 登录默认跳转用)。 / Query whether the current administrator has registered passkey (operation column red dot / login default jump).
        pub(crate) async fn passkey_status(
            State(state): State<AppState>,
            headers: HeaderMap,
        ) -> impl IntoResponse {
            match admin_session(&state, &headers) {
                Ok(session) => Json(ApiResponse {
                    code: 0,
                    message: "ok".into(),
                    data: PasskeyStatusOutput {
                        registered: !session.setup_required,
                    },
                })
                .into_response(),
                Err(response) => response,
            }
        }

        #[cfg(test)]
        #[allow(clippy::expect_used, clippy::unwrap_used)]
        mod tests {
            auth_tests!(authentication_passkey);
        }
    }
}

pub mod personal {
    use axum::{
        extract::{Request, State},
        http::{HeaderMap, StatusCode},
        middleware::Next,
        response::Response,
    };
    use chrono::{DateTime, Duration, Utc};
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use crate::{
        api_error,
        authentication::{
            login::{bearer_token, require_admin_any, AdminAuthContext},
            repo::admin_session_token_hash,
        },
        chain_identity, chain_runtime, AppState, Db,
    };

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct PersonalIdentity {
        pub cid: String,
        pub wallet: String,
        pub main_wallet: String,
        pub genesis_hash: String,
    }

    #[derive(Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct PersonalSession {
        kind: SessionKind,
        identity: PersonalIdentity,
        checked: PersonalCheckpoint,
        #[serde(with = "chrono::serde::ts_milliseconds")]
        expires_at: DateTime<Utc>,
    }

    #[derive(Clone, Copy, Serialize, Deserialize)]
    struct PersonalCheckpoint {
        height: u32,
        hash: [u8; 32],
    }

    enum PersonalHistory {
        Chain(chain_runtime::FinalizedChainView),
        #[cfg(test)]
        Fixture,
    }

    pub struct VerifiedPersonalWallet {
        pub identity: PersonalIdentity,
        checkpoint: PersonalCheckpoint,
        history: PersonalHistory,
    }

    impl VerifiedPersonalWallet {
        pub async fn chain_memberships(&self) -> Result<Vec<chain_runtime::ActiveMembership>, chain_runtime::MembershipError> {
            match &self.history {
                PersonalHistory::Chain(view) => {
                    let account = super::login::parse_account_id_bytes(&self.identity.wallet)
                        .ok_or("invalid signer account")?;
                    chain_runtime::find_active_memberships_at(view, account, &self.identity.cid).await
                }
                #[cfg(test)]
                PersonalHistory::Fixture => Ok(Vec::new()),
            }
        }

        pub(crate) async fn memberships(&self, db: &Db, module: Option<&str>) -> Result<Vec<chain_runtime::ActiveMembership>, chain_runtime::MembershipError> {
            match &self.history {
                PersonalHistory::Chain(view) => {
                    let mut memberships = self.chain_memberships().await?;
                    memberships.extend(crate::local_roles::login_memberships(db, &self.identity.cid, view, module).await.map_err(chain_runtime::MembershipError::Local)?);
                    Ok(memberships)
                }
                #[cfg(test)]
                PersonalHistory::Fixture => Ok(Vec::new()),
            }
        }

        async fn changed_since(&self, checkpoint: PersonalCheckpoint) -> Result<bool, String> {
            match &self.history {
                PersonalHistory::Chain(view) => chain_identity::personal_binding_changed_since(
                    view, checkpoint.height, checkpoint.hash, &self.identity.cid,
                ).await,
                #[cfg(test)]
                PersonalHistory::Fixture => PERSONAL_BINDING.with(|fixture| {
                    let fixture = fixture.borrow();
                    if fixture.history_unavailable { return Err("fixture history missing".into()) }
                    Ok(fixture.binding_events.iter().any(|height| {
                        *height > checkpoint.height && *height <= self.checkpoint.height
                    }))
                }),
            }
        }
    }

    #[derive(Deserialize, Serialize)]
    #[serde(rename_all = "snake_case")]
    enum SessionKind {
        Personal,
    }

    #[derive(Clone)]
    pub enum RecipientSession {
        Personal(PersonalIdentity),
        Institution(AdminAuthContext),
    }

    #[cfg(test)]
    struct PersonalBindingFixture {
        cid: String,
        genesis_hash: [u8; 32],
        main: [u8; 32],
        backups: [[u8; 32]; 2],
        height: u32,
        binding_events: Vec<u32>,
        history_unavailable: bool,
    }

    #[cfg(test)]
    tokio::task_local! {
        static PERSONAL_BINDING: std::cell::RefCell<PersonalBindingFixture>;
    }

    pub async fn verify_wallet(wallet: &str) -> Result<VerifiedPersonalWallet, Response> {
        let wallet = super::login::parse_account_id_bytes(wallet)
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "无效的钱包账户"))?;
        #[cfg(test)]
        if let Ok(result) = PERSONAL_BINDING.try_with(|fixture| {
            let fixture = fixture.borrow();
            if !chain_identity::is_current_cid_wallet(wallet, fixture.main, Some(fixture.backups)) {
                return Err(api_error(StatusCode::FORBIDDEN, 2002, "该账户没有有效的个人身份CID号，请确认。"));
            }
            Ok(VerifiedPersonalWallet {
                identity: PersonalIdentity {
                    cid: fixture.cid.clone(),
                    wallet: format!("0x{}", hex::encode(wallet)),
                    main_wallet: format!("0x{}", hex::encode(fixture.main)),
                    genesis_hash: format!("0x{}", hex::encode(fixture.genesis_hash)),
                },
                checkpoint: PersonalCheckpoint { height: fixture.height, hash: [0; 32] },
                history: PersonalHistory::Fixture,
            })
        }) {
            return result;
        }

        let view = chain_runtime::FinalizedChainView::connect().await.map_err(chain_error)?;
        let (cid, main_wallet) = chain_identity::read_personal_wallet_at(&view.storage(), wallet)
            .await
            .map_err(chain_error)?
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 2002, "该账户没有有效的个人身份CID号，请确认。"))?;
        Ok(VerifiedPersonalWallet {
            identity: PersonalIdentity {
                cid,
                wallet: format!("0x{}", hex::encode(wallet)),
                main_wallet: format!("0x{}", hex::encode(main_wallet)),
                genesis_hash: format!("0x{}", hex::encode(view.client.genesis_hash().0)),
            },
            checkpoint: PersonalCheckpoint { height: view.block_number, hash: view.block_hash.0 },
            history: PersonalHistory::Chain(view),
        })
    }

    fn chain_error(error: String) -> Response {
        tracing::warn!(%error, "could not verify personal wallet on finalized chain");
        api_error(StatusCode::BAD_GATEWAY, 5002, "暂无法核验链上个人身份")
    }

    fn storage_error(error: String) -> Response {
        tracing::error!(%error, "personal session storage failed");
        api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "个人会话读取或保存失败")
    }

    pub(crate) fn issue(
        db: &Db,
        binding: VerifiedPersonalWallet,
        now: DateTime<Utc>,
        challenge_id: &str,
        browser_session: String,
    ) -> Result<(String, i64), Response> {
        let expires_at = now + Duration::hours(8);
        let token = format!("{}{}.{}", crate::PERSONAL_APPLICATION_TOKEN, binding.identity.cid, Uuid::new_v4());
        let token_hash = admin_session_token_hash(&token);
        let result = crate::onauth::QrLoginResultRecord {
            personal: true,
            session_id: browser_session,
            access_token: token.clone(),
            expires_at,
            account_id: binding.identity.wallet.clone(),
            institution_code: String::new(),
            created_at: now,
        };
        let payload = serde_json::to_value(PersonalSession {
            kind: SessionKind::Personal,
            identity: binding.identity,
            checked: binding.checkpoint,
            expires_at,
        }).map_err(|error| storage_error(error.to_string()))?;
        db.with_client(|conn| onpsql::institution::authentication::issue_personal_session(
            conn, &token_hash, &payload, challenge_id, &result,
        )).map_err(storage_error)?;
        Ok((token, expires_at.timestamp()))
    }

    async fn find(db: &Db, token: &str) -> Result<Option<VerifiedPersonalWallet>, Response> {
        if !token.starts_with(crate::PERSONAL_APPLICATION_TOKEN) {
            return Ok(None);
        }
        let token_hash = admin_session_token_hash(token);
        let pool = personal_pool(db, token).map_err(storage_error)?;
        let session = pool.with_client(|conn| {
            onpsql::institution::authentication::read_personal_session::<PersonalSession>(conn, &token_hash)
        }).map_err(storage_error)?;
        let Some(session) = session else { return Ok(None) };
        if session.expires_at <= Utc::now() {
            return Err(api_error(StatusCode::UNAUTHORIZED, 2002, "个人会话已过期"));
        }
        let current = match verify_wallet(&session.identity.wallet).await {
            Err(response) if response.status() == StatusCode::FORBIDDEN => {
                // 登录前识别失败是403；已有会话确认解绑后必须撤销并返回401。
                // 已确认解绑的登录钱包即使日后重新绑定，也不能复用旧令牌。
                delete(db, token).map_err(storage_error)?;
                return Err(api_error(StatusCode::UNAUTHORIZED, 2002, "个人钱包绑定已变更，请重新登录"));
            }
            result => result?,
        };
        if current.identity != session.identity
            || current.changed_since(session.checked).await.map_err(chain_error)?
        {
            delete(db, token).map_err(storage_error)?;
            return Err(api_error(StatusCode::UNAUTHORIZED, 2002, "个人钱包绑定已变更，请重新登录"));
        }
        let checkpoint = serde_json::to_value(current.checkpoint).map_err(|error| storage_error(error.to_string()))?;
        let updated = pool.with_client(|conn| onpsql::institution::authentication::advance_personal_checkpoint(
            conn, &token_hash, &checkpoint, i64::from(current.checkpoint.height),
        )).map_err(storage_error)?;
        Ok(updated.then_some(current))
    }

    fn personal_pool(db: &Db, token: &str) -> Result<onpsql::Pool, String> {
        if let Some(pool) = db.store.isolated_pool() { return Ok(pool); }
        db.store.existing(crate::onauth::token_subject(token)?, onpsql::institution::Application::Personal)
    }

    fn delete(db: &Db, token: &str) -> Result<(), String> {
        let token_hash = admin_session_token_hash(token);
        personal_pool(db, token)?.with_client(|conn| onpsql::institution::authentication::revoke_personal_session(conn, &token_hash))
    }

    pub(crate) async fn require_personal(state: &AppState, headers: &HeaderMap) -> Result<PersonalIdentity, Response> {
        require_verified_personal(state, headers).await.map(|current| current.identity)
    }

    async fn require_verified_personal(state: &AppState, headers: &HeaderMap) -> Result<VerifiedPersonalWallet, Response> {
        let token = bearer_token(headers)
            .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 2002, "请先登录个人工作台"))?;
        find(&state.db, &token).await?
            .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 2002, "请先登录个人工作台"))
    }

    pub(crate) async fn require_recipient_session(
        State(state): State<AppState>,
        mut request: Request,
        next: Next,
    ) -> Response {
        let Some(token) = bearer_token(request.headers()) else {
            return api_error(StatusCode::UNAUTHORIZED, 2002, "请先登录收款后台");
        };
        let (cid, session) = match find(&state.db, &token).await {
            Ok(Some(current)) => (current.identity.cid.clone(), RecipientSession::Personal(current.identity)),
            Ok(None) => {
                let admin = match require_admin_any(&state, request.headers()) {
                    Ok(admin) => admin,
                    Err(response) => return response,
                };
                let cid = admin.institution_cid_number.clone();
                let context = match state.db.institution(&cid, super::login::current_context(&state, &admin)).await {
                    Ok(Ok(context)) => context,
                    Ok(Err(response)) => return response,
                    Err(_) => return api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "机构认证不可用"),
                };
                (cid, RecipientSession::Institution(context))
            }
            Err(response) => return response,
        };
        // 认证在原工作台完成。公民付只在已核验收款主体自己的模块库办理业务。
        request.extensions_mut().insert(session);
        state.db.store.scope(&cid, onpsql::institution::Application::CitizenPay, next.run(request))
            .await.unwrap_or_else(|_| api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "公民付数据库不可用"))
    }

    /// 复核钱包绑定并返回个人工作台可展示的当前会话资料。
    pub async fn session_details(state: &AppState, headers: &HeaderMap)
        -> Result<(PersonalIdentity, String, String), Response>
    {
        let current = require_verified_personal(state, headers).await?;
        let (family_name, given_name) = match &current.history {
            PersonalHistory::Chain(view) => {
                crate::authentication::header_person_name(&state.db, view, &current.identity.cid).await
            }
            #[cfg(test)]
            PersonalHistory::Fixture => Default::default(),
        };
        Ok((current.identity, family_name, given_name))
    }

    /// 只撤销个人应用发出的会话。
    pub fn logout(state: &AppState, headers: &HeaderMap) -> Result<(), Response> {
        let token = bearer_token(headers)
            .filter(|token| token.starts_with(crate::PERSONAL_APPLICATION_TOKEN))
            .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, 2002, "缺少个人会话凭证"))?;
        delete(&state.db, &token).map_err(storage_error)
    }

    #[cfg(test)]
    mod tests {
        auth_tests!(authentication_personal_login);
    }

}
