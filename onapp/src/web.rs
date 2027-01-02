//! 模块 HTTPS、统一登录、自主登记挂载及机构站点代理。

use crate::{modules::Config, self_registration, session::*};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{
        HeaderMap, Method, StatusCode,
        header::{self, COOKIE, HOST, ORIGIN, SET_COOKIE},
    },
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use crate::session::merchant::{MerchantLogin, FLOW_COOKIE as FLOW, SESSION_COOKIE as TOKEN};
use serde::Deserialize;
use serde_json::json;
use std::{collections::BTreeMap, net::TcpListener, path::Path as FsPath, sync::Arc, time::Duration};
use tokio::sync::{Mutex, oneshot, watch};
use tower_http::services::ServeDir;
use uuid::Uuid;

const INSTANCE: &str = "x-onapp-instance";
const TUYUWORK_PAGE: &str = "/tuyuwork";
const TUYUWORK_API: &str = "/api/onapp/tuyuwork";
pub type HttpError = (StatusCode, Json<serde_json::Value>);
pub(crate) type Http<T> = Result<T, HttpError>;

pub(crate) fn fail(code: StatusCode, message: impl Into<String>) -> HttpError {
    (code, Json(json!({"message": message.into()})))
}


pub(crate) fn invalid(error: String) -> HttpError {
    fail(StatusCode::BAD_REQUEST, error)
}

#[derive(Clone)]
pub(crate) struct App {
    config: Arc<Config>,
    pub(crate) auth: Auth,
    pub(crate) module: Arc<dyn crate::modules::Backend>,
    web_tickets: Arc<Mutex<BTreeMap<String, tuyuwork::WebTicket>>>,
    instance: String,
}

impl App {
    pub(crate) fn new(
        config: Config,
        auth: Auth,
        module: Arc<dyn crate::modules::Backend>,
    ) -> Self {
        Self {
            config: Arc::new(config),
            auth,
            module,
            web_tickets: Arc::default(),
            instance: Uuid::new_v4().simple().to_string(),
        }
    }
}

pub(crate) async fn serve(
    config: Config,
    store: onpsql::Store,
    parent: oneshot::Receiver<()>,
) -> Result<(), String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (stop, mut stopping) = watch::channel(false);
    tokio::spawn(async move {
        let _ = parent.await;
        let _ = stop.send(true);
    });
    let managed = config.listen.port() == 0;
    let mut enrollment = None;
    let certificate = if managed {
        let host = config.origin.host_str().ok_or("链上应用缺少域名")?;
        let directory = config.certificate.parent().ok_or("模块证书目录无效")?;
        let data = config.data.parent().ok_or("链上应用数据目录无效")?;
        let manager = service_certificate(host, directory, data)?;
        let certificate = manager.prepare(stopping.clone()).await?;
        enrollment = Some(manager);
        certificate
    } else {
        axum_server::tls_rustls::RustlsConfig::from_pem_file(&config.certificate, &config.key)
            .await.map_err(|_| "模块 HTTPS 证书或私钥无效")?
    };
    let listener = TcpListener::bind(config.listen)
        .map_err(|error| format!("模块 HTTPS 监听 {} 不可用: {error}", config.listen))?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let origin = config.origin.clone();
    let view = nodeon::chain_runtime::FinalizedChainView::connect().await?;
    let auth = Auth {
        store,
        genesis: view.genesis(),
        module_id: Arc::from(config.module.id.as_str()),
        origin: Arc::from(origin.origin().ascii_serialization()),
    };
    let module = crate::modules::backend(&config, &auth.store)?;
    module.verify()?;
    let state = App::new(config, auth, module);
    let id = state.config.module.id.clone();
    let handle = axum_server::Handle::new();
    let renewal_config = certificate.clone();
    let renewal_cancel = stopping.clone();
    let renewal = async move {
        match enrollment {
            Some(manager) => manager.maintain(renewal_config, renewal_cancel).await,
            None => std::future::pending::<Result<(), String>>().await,
        }
    };
    let mut shutdown = stopping.clone();
    let server = axum_server::from_tcp_rustls(listener, certificate.clone())
        .map_err(|e| e.to_string())?
        .handle(handle.clone())
        .serve(router(state.clone()).into_make_service());
    tokio::pin!(server);
    let check = async {
        handle.listening().await.ok_or("模块 HTTPS 未监听")?;
        // 给回环宿主用真实域名进行 TLS 核验，转发表发布在就绪回执之后。
        let mut url = origin.join("/api/onapp/host/health").map_err(|error| error.to_string())?;
        let mut client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(4));
        let host = origin.host_str().ok_or("链上应用缺少域名")?;
        if managed {
            url.set_port(Some(address.port())).map_err(|_| "模块回环端口无效")?;
            client = client.resolve(host, address);
        }
        let client = client.build().map_err(|error| error.to_string())?;
        let mut request = client.get(url);
        if managed {
            let authority = origin.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
            request = request.header(HOST, authority);
        }
        let response = request.send().await
            .map_err(|_| "模块 HTTPS 未通过域名与证书核验".to_string())?;
        let instance = response
            .headers()
            .get(INSTANCE)
            .and_then(|value| value.to_str().ok());
        if response.status() != StatusCode::NO_CONTENT || instance != Some(state.instance.as_str())
        {
            return Err("模块网址没有指向本次启动的宿主".into());
        }
        Ok::<_, String>(())
    };
    tokio::select! {
        result=&mut server => return result.map_err(|e|e.to_string()),
        _=shutdown.wait_for(|stopped| *stopped) => return Ok(()),
        result=check => result?,
    }
    println!("{}", json!({"onapp_ready":id,"address":managed.then_some(address)}));
    tokio::select! {
        result=&mut server => result.map_err(|e|e.to_string()),
        _=stopping.wait_for(|stopped| *stopped) => {
            handle.graceful_shutdown(Some(Duration::from_secs(6)));
            (&mut server).await.map_err(|e|e.to_string())
        }
        result=renewal => {
            handle.graceful_shutdown(Some(Duration::from_secs(6)));
            (&mut server).await.map_err(|e|e.to_string())?;
            result
        }
    }
}

pub(crate) fn router(state: App) -> Router {
    // 清算行独立页面及会话只暴露本模块路由，不能继承注册、员工和其他应用接口。
    if state.module.isolated_workspace() {
        return Router::new()
            .route("/",get(page)).route("/login",get(page)).route(crate::modules::WORKSPACE,get(page))
            .route("/api/onapp/host/health",get(|State(app):State<App>|async move {
                ([(INSTANCE,app.instance)],StatusCode::NO_CONTENT)
            }))
            .nest_service("/onapp-assets/assets",ServeDir::new(state.config.assets.join("assets")))
            .fallback(|State(app):State<App>,request:Request|async move {
                app.module.application_api(request).await.into_response()
            })
            .layer(middleware::from_fn_with_state(state.clone(),public_host))
            .with_state(state);
    }
    let router = Router::new()
        .route("/", get(page))
        .route("/login", get(page))
        .route("/register", get(page))
        .route(
            "/api/onapp/host/health",
            get(|State(app): State<App>| async move {
                ([(INSTANCE, app.instance)], StatusCode::NO_CONTENT)
            }),
        )
        .route("/api/onapp/host/boot", get(boot))
        .route("/api/onapp/host/logout", post(logout))
        .route("/api/onapp/registration/check-trade-name", get(check_trade_name))
        .route("/api/onapp/registration/cities", get(cities))
        .route("/api/onapp/registration/choices", get(choices))
        .route("/api/onapp/registration/city-registry", get(registry))
        .route("/api/onapp/registration/representative", get(representative))
        .route("/api/onapp/registration/administrator", get(administrator))
        .route("/api/onapp/registration/approval", post(approval))
        .route("/api/onapp/registration/prepare", post(prepare).layer(DefaultBodyLimit::max(2 * 1024 * 1024)))
        .route("/api/onapp/registration/submit", post(submit))
        .route("/api/onapp/registration/status/{id}", get(status))
        .nest_service(
            "/onapp-assets/assets",
            ServeDir::new(state.config.assets.join("assets")),
        )
        // 内层工作台路由自行提取参数，外层代理不捕获通配路径。
        .fallback(proxy);
    let router = if state.module.tuyuwork_enabled() {
        router.route(TUYUWORK_PAGE, get(page)).nest(TUYUWORK_API, tuyuwork::router())
    } else {
        router
    };
    #[cfg(feature = "personal")]
    let router = if state.config.module.id == crate::personal::ID {
        crate::personal::registration_routes(router)
    } else {
        router
    };
    let router = if crate::modules::is_workspace(&state.config.module.id) {
        router.route(crate::modules::WORKSPACE, get(page))
            .route(crate::modules::CITIZENPAY_MANIFEST, get(citizenpay_manifest))
    } else {
        let router = router.merge(MerchantLogin::new(&state.auth, state.module.clone()).routes());
        if state.module.business_entry().is_some() {
            router.route(crate::modules::BUSINESS, get(business))
        } else {
            router
        }
    };
    router.layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn(private_replies))
        .layer(middleware::from_fn_with_state(state.clone(), public_host))
        .with_state(state)
}

async fn business(State(app): State<App>, headers: HeaderMap) -> Http<Response> {
    let Some(token) = cookie(&headers, TOKEN) else {
        return Ok(Redirect::to("/login").into_response());
    };
    let Some(access) = app.auth.access(token).map_err(invalid)? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let (binding, entry) = match app.module.business_session(&access.cid, &access.digest).await {
        Err((StatusCode::UNAUTHORIZED, _)) => {
            app.auth.logout(token).map_err(invalid)?;
            return Ok(([(SET_COOKIE, set_cookie(TOKEN, "", 0))], Redirect::to("/login")).into_response());
        }
        result => result?,
    };
    let nonce = Uuid::new_v4().simple();
    // 原生页面有整页跳转和 SPA 导航两种退出方式，统一由外层结束宿主会话。
    let script = r#"
      const frame = document.querySelector('iframe');
      const loginPaths = new Set(['/login', '/kamra/login', '/ury/login', '/pos/login']);
      let leaving = false;
      async function leave() {
        try {
          const response = await fetch('/api/onapp/host/logout', {
            method: 'POST', redirect: 'error', headers: {'x-onapp-workbench': frame.dataset.workbench},
          });
          if ([204, 401, 409].includes(response.status)) {
            location.replace('/login');
            return;
          }
        } catch {}
        setTimeout(leave, 2000);
      }
      function returnToLogin() {
        if (leaving) return;
        try {
          if (frame.contentWindow.location.origin !== location.origin ||
              !loginPaths.has(frame.contentWindow.location.pathname)) return;
        } catch {
          return;
        }
        leaving = true;
        clearInterval(watchFrame);
        leave();
      }
      const watchFrame = setInterval(returnToLogin, 500);
      frame.addEventListener('load', returnToLogin);
      returnToLogin();
    "#;
    let page = format!(r#"<!doctype html><html lang="zh"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>工作台</title><style>html,body,iframe{{width:100%;height:100%;margin:0;border:0;display:block}}</style><iframe title="工作台" src="{entry}" data-workbench="{binding}"></iframe><script nonce="{nonce}">{script}</script></html>"#);
    let policy = format!("default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; connect-src 'self'; frame-src 'self'; frame-ancestors 'self'");
    Ok(([
        (header::CACHE_CONTROL, header::HeaderValue::from_static("no-store")),
        (header::CONTENT_SECURITY_POLICY, policy.parse().map_err(|_| invalid("工作台安全策略无效".into()))?),
    ], Html(page)).into_response())
}

async fn citizenpay_manifest(State(app): State<App>, request: Request) -> Http<Response> {
    app.module.application_api(request).await
}

// 顾客域名先交给应用自己的入口。共用登录与管理员路由只在模块主机域名运行。
async fn public_host(State(app): State<App>, request: Request, next: Next) -> Response {
    // 清算行管理台只接受节点的局域网 TLS 透传，不能通过公网反向代理登录。
    if app.module.isolated_workspace() && request.headers().keys().any(|name|{
        matches!(name.as_str(),"forwarded"|"cf-connecting-ip"|"cf-ray"|"x-real-ip")
            || name.as_str().starts_with("x-forwarded-")
    }) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let authority = request
        .headers()
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .or_else(|| request.uri().authority().map(|value| value.as_str()));
    let Some(authority) = authority else {
        return fail(StatusCode::BAD_REQUEST, "缺少应用访问域名").into_response();
    };
    let Ok(authority) = authority.parse::<axum::http::uri::Authority>() else {
        return fail(StatusCode::BAD_REQUEST, "应用访问域名无效").into_response();
    };
    let Ok(origin) = reqwest::Url::parse(&format!("https://{authority}/")) else {
        return fail(StatusCode::BAD_REQUEST, "应用访问域名无效").into_response();
    };
    if !origin.username().is_empty() || origin.password().is_some() {
        return fail(StatusCode::BAD_REQUEST, "应用访问域名无效").into_response();
    }
    if origin.origin() == app.config.origin.origin() {
        let path = request.uri().path();
        if !app.module.tuyuwork_enabled()
            && (matches!(path, TUYUWORK_PAGE | "/tuyuwork/") || is_tuyuwork_api(path))
        {
            return StatusCode::NOT_FOUND.into_response();
        }
        if app.config.module.id == "personal"
            && (path == "/register" || path.starts_with("/api/onapp/registration/"))
        {
            return StatusCode::NOT_FOUND.into_response();
        }
        return next.run(request).await;
    }
    app.module.public(origin, request).await.into_response()
}

fn is_tuyuwork_api(path: &str) -> bool {
    path.strip_prefix(TUYUWORK_API)
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('/'))
}

async fn private_replies(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let private = path.starts_with("/api/onapp/host/")
        || path.starts_with("/api/onapp/registration/")
        || path.starts_with("/api/onapp/personal/registration/")
        || is_tuyuwork_api(path)
        || nodeon::onauth::allows(request.method().as_str(), path);
    let mut response = next.run(request).await;
    if private {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
    }
    response
}

fn cookie<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|part| part.trim().split_once('='))
        .find_map(|(name, value)| (name == key).then_some(value))
}

fn set_cookie(name: &str, value: &str, seconds: u32) -> String {
    format!("{name}={value}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={seconds}")
}

pub(crate) fn same_origin(app: &App, headers: &HeaderMap) -> Http<()> {
    if headers.get(ORIGIN).and_then(|v| v.to_str().ok()) != Some(app.auth.origin.as_ref()) {
        return Err(fail(StatusCode::FORBIDDEN, "请求来源不是当前模块"));
    }
    Ok(())
}

pub(crate) async fn tuyuwork_manager(app: &App, headers: &HeaderMap) -> Http<Access> {
    let token =
        cookie(headers, TOKEN).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "请先登录机构主机"))?;
    app.auth
        .tuyuwork_manager(token)
        .await
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "机构主机会话或管理岗位已失效"))
}

pub(crate) fn flow(headers: &HeaderMap) -> Http<&str> {
    cookie(headers, FLOW).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "请先打开模块登录页"))
}

fn scope(app: &App, headers: &HeaderMap) -> Http<self_registration::Scope> {
    app.auth.scope(flow(headers)?).map_err(invalid)
}

async fn page(State(app): State<App>, headers: HeaderMap) -> Http<Response> {
    let html = tokio::fs::read_to_string(app.config.assets.join("index.html"))
        .await
        .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "缺少模块页面"))?;
    let mut response = Html(html).into_response();
    if cookie(&headers, FLOW)
        .and_then(|v| Uuid::parse_str(v).ok())
        .is_none()
    {
        let value = set_cookie(FLOW, &Uuid::new_v4().simple().to_string(), 86400);
        response.headers_mut().insert(
            SET_COOKIE,
            value
                .parse()
                .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "设置会话失败"))?,
        );
    }
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        "no-store"
            .parse()
            .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "缓存标记错误"))?,
    );
    Ok(response)
}

async fn boot(State(app): State<App>, headers: HeaderMap) -> Http<Json<serde_json::Value>> {
    let scope = scope(&app, &headers)?;
    let mut signed = false;
    if let Some(token) = cookie(&headers, TOKEN)
        && let Some(access) = app.auth.access(token).map_err(invalid)?
    {
        if app.module.business_entry().is_none() {
            signed = true;
        } else {
            match app.module.business_session(&access.cid, &access.digest).await {
                Ok(_) => signed = true,
                Err((StatusCode::UNAUTHORIZED, _)) => app.auth.logout(token).map_err(invalid)?,
                Err(error) => return Err(error),
            };
        }
    }
    Ok(Json(
        json!({"moduleId":scope.module_id,"name":app.config.module.name,"signed":signed,
            "workbench":app.module.workbench(),"tuyuwork":app.module.tuyuwork_enabled()}),
    ))
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> Http<Response> {
    same_origin(&app, &headers)?;
    if app.module.business_entry().is_some() {
        let binding = headers.get("x-onapp-workbench").and_then(|value| value.to_str().ok())
            .and_then(|value| Uuid::parse_str(value).ok()).ok_or_else(|| invalid("工作台会话标记无效".into()))?;
        let token = cookie(&headers, TOKEN).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "业务会话已结束"))?;
        let access = app.auth.access(token).map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "业务会话暂不可用"))?
            .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "业务会话已结束"))?;
        match app.module.business_session(&access.cid, &access.digest).await {
            Ok((current, _)) if current != binding =>
                return Err(fail(StatusCode::CONFLICT, "工作台会话已变化")),
            Ok(_) | Err((StatusCode::UNAUTHORIZED, _)) => {}
            Err(error) => return Err(error),
        };
        app.auth.logout(token).map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "暂时无法结束业务会话"))?;
        app.module.logout(&access.digest).await;
        return Ok(([(SET_COOKIE, set_cookie(TOKEN, "", 0))], StatusCode::NO_CONTENT).into_response());
    }
    end_session(&app, &headers).await
}

async fn end_session(app: &App, headers: &HeaderMap) -> Http<Response> {
    if let Some(token) = cookie(headers, TOKEN) {
        if let Some(access) = app.auth.access(token).map_err(invalid)? {
            app.module.logout(&access.digest).await;
        }
        app.auth.logout(token).map_err(invalid)?;
    }
    Ok(([(SET_COOKIE, set_cookie(TOKEN, "", 0))], Redirect::to("/")).into_response())
}

#[derive(Deserialize)]
struct City {
    province: String,
    city: String,
}
#[derive(Deserialize)]
struct Province {
    province: String,
}
#[derive(Deserialize)]
struct RegistrationWallet {
    wallet: String,
}

async fn choices(State(app): State<App>, headers: HeaderMap) -> Http<Json<serde_json::Value>> {
    scope(&app, &headers)?;
    Ok(Json(
        json!({
            "kinds":self_registration::kinds(),
            "provinces":self_registration::provinces(),
            "minimumAdministrators":entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS,
        }),
    ))
}

async fn cities(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<Province>,
) -> Http<Json<Vec<self_registration::Choice>>> {
    scope(&app, &headers)?;
    Ok(Json(self_registration::cities(&input.province)))
}

async fn registry(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<City>,
) -> Http<Json<serde_json::Value>> {
    let scope = scope(&app, &headers)?;
    Ok(Json(
        (self_registration::SelfRegistration {
            ports: &app.auth,
            scope: &scope,
        })
        .city_registration_quote(&input.province, &input.city)
        .await
        .map_err(invalid)?,
    ))
}

async fn representative(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<RegistrationWallet>,
) -> Http<Json<self_registration::PersonChoice>> {
    let scope = scope(&app, &headers)?;
    Ok(Json(
        (self_registration::SelfRegistration {
            ports: &app.auth,
            scope: &scope,
        })
        .registration_person(&input.wallet)
        .await
        .map_err(invalid)?,
    ))
}

async fn administrator(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<RegistrationWallet>,
) -> Http<Json<self_registration::PersonChoice>> {
    let scope = scope(&app, &headers)?;
    Ok(Json(
        (self_registration::SelfRegistration {
            ports: &app.auth,
            scope: &scope,
        })
        .registration_person(&input.wallet)
        .await
        .map_err(invalid)?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TradeNameQuery {
    name: String,
}

async fn check_trade_name(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<TradeNameQuery>,
) -> Http<Json<serde_json::Value>> {
    let scope = scope(&app, &headers)?;
    let service = self_registration::SelfRegistration { ports: &app.auth, scope: &scope };
    entitybase::institution_name::normalize_trade_name(input.name.as_bytes()).map_err(|error| invalid(error.into()))?;
    let root = service.check_trade_name(&input.name).await.map_err(|error| {
        eprintln!("self registration trade name lookup failed: {error}");
        invalid(if error == "当前链上版本尚不支持商号查询" {
            error.as_str()
        } else {
            "商号查询失败，请稍后重试"
        }.into())
    })?;
    Ok(Json(match root {
        Some(root) => json!({ "exists": true, "root": root }),
        None => json!({ "exists": false }),
    }))
}

async fn approval(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<self_registration::ApprovalRequest>,
) -> Http<Json<self_registration::Approval>> {
    same_origin(&app, &headers)?;
    let scope = scope(&app, &headers)?;
    Ok(Json(self_registration::SelfRegistration { ports: &app.auth, scope: &scope }
        .approval(input).await.map_err(invalid)?))
}

async fn prepare(
    State(app): State<App>,
    headers: HeaderMap,
    Json(draft): Json<self_registration::PrepareRequest>,
) -> Http<Json<self_registration::Prepared>> {
    same_origin(&app, &headers)?;
    let scope = scope(&app, &headers)?;
    Ok(Json(
        (self_registration::SelfRegistration {
            ports: &app.auth,
            scope: &scope,
        })
        .prepare(draft)
        .await
        .map_err(invalid)?,
    ))
}

/// 自主登记只接收原请求号和钱包回执，交由登记流程核验。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RegistrationSubmission {
    request_id: String,
    response: String,
}

async fn submit(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<RegistrationSubmission>,
) -> Http<Json<self_registration::Status>> {
    same_origin(&app, &headers)?;
    let scope = scope(&app, &headers)?;
    Ok(Json(
        (self_registration::SelfRegistration {
            ports: &app.auth,
            scope: &scope,
        })
        .submit(&input.request_id, &input.response)
        .await
        .map_err(invalid)?,
    ))
}

async fn status(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Http<Json<self_registration::Status>> {
    let scope = scope(&app, &headers)?;
    Ok(Json(
        (self_registration::SelfRegistration {
            ports: &app.auth,
            scope: &scope,
        })
        .status(&id)
        .await
        .map_err(invalid)?,
    ))
}

async fn proxy(State(app): State<App>, request: Request) -> Http<Response> {
    let path = request.uri().path();
    if path.starts_with("/api/onapp/registration/")
        || path.starts_with("/api/onapp/host/")
        || is_tuyuwork_api(path)
    {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    if path.starts_with("/api/node/auth/qr/") && !nodeon::onauth::allows(request.method().as_str(), path) {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }

    if !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        same_origin(&app, request.headers())?;
    }
    if crate::modules::is_workspace(&app.config.module.id) {
        return app.module.application_api(request).await;
    }
    if cookie(request.headers(), tuyuwork::WEB_COOKIE).is_some() {
        return tuyuwork::web_page(&app, request).await;
    }
    let business = app.module.business_entry().is_some();
    if *request.method() == Method::POST && app.module.upstream_logout(request.uri().path()) {
        if business {
            // 原生前端收到 JSON 后自行切到登录路由，外层才携带工作台绑定结束会话。
            return Ok(Json(json!({"message":"Logged Out"})).into_response());
        }
        return logout(State(app), request.into_parts().0.headers).await;
    }
    if *request.method() == Method::GET
        && (business || app.module.upstream_path(path))
        && app.module.upstream_logout(path)
    {
        let headers = request.headers();
        let same_site = headers.get("sec-fetch-site").is_some_and(|value| value == "same-origin");
        let same_referrer = headers.get(header::REFERER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| reqwest::Url::parse(value).ok())
            .is_some_and(|url| url.origin() == app.config.origin.origin());
        if !same_site && !same_referrer {
            return Err(fail(StatusCode::FORBIDDEN, "请从应用管理页退出"));
        }
        if business { return Ok(Redirect::to("/login").into_response()); }
        return end_session(&app, headers).await;
    }
    let Some(token) = cookie(request.headers(), TOKEN) else {
        return Ok(Redirect::to("/login").into_response());
    };
    let Some(access) = app.auth.access(token).map_err(invalid)? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let return_to_login = (app.module.upstream_path(path) && *request.method() == Method::GET)
        .then(|| token.to_owned());
    match app.module.admin(&access.cid, &access.digest, request).await {
        Err((StatusCode::UNAUTHORIZED, _)) if return_to_login.is_some() => {
            app.module.logout(&access.digest).await;
            if let Some(token) = return_to_login {
                app.auth.logout(&token).map_err(invalid)?;
            }
            Ok(([(SET_COOKIE, set_cookie(TOKEN, "", 0))], Redirect::to("/login")).into_response())
        }
        outcome => outcome,
    }
}

use nodeon::tls::{
    ServiceCertificate, authorize_certificate_directory, certificate_authorization_configured,
    tls_dir,
};

const APPLICATION_ZONES: [&str; 2] = ["tuyulove.com", "crcfrcn.com"];

pub(crate) fn authorize_certificate(data: &FsPath, zone: &str) -> Result<(), String> {
    if !data.is_absolute() || !APPLICATION_ZONES.contains(&zone) {
        return Err("应用办证区域或数据目录无效".into());
    }
    authorize_certificate_directory(&data.join("dns").join(zone))
}

pub(crate) fn service_certificate(
    host: &str,
    directory: &FsPath,
    data: &FsPath,
) -> Result<ServiceCertificate, String> {
    let zone = APPLICATION_ZONES
        .into_iter()
        .find(|zone| {
            host.strip_suffix(zone)
                .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.'))
        })
        .ok_or("应用域名没有节点办证区域")?;
    rustls::pki_types::ServerName::try_from(host).map_err(|_| "应用域名声明无效")?;
    let provisioned = data.join("dns").join(zone);
    let authorization =
        if zone == "crcfrcn.com" && !certificate_authorization_configured(&provisioned)? {
            tls_dir()?
        } else {
            provisioned
        };
    ServiceCertificate::new(host, directory, &authorization)
}

mod tuyuwork {
    //! 链上应用共用的设备配对、钱包验签和员工网页会话。

    use crate::web::{App, Http, fail, invalid, same_origin, tuyuwork_manager};
    use axum::{
        Form, Json, Router,
        extract::{Path, Request, State},
        http::{HeaderMap, StatusCode, header},
        response::{IntoResponse, Redirect, Response},
        routing::{get, post},
    };
    use nodeon::qr;
    use onpsql::institution::{TuyuWorkDevice, TuyuWorkStore};
    use serde::Deserialize;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use uuid::Uuid;

    const SESSION: i64 = 900;
    const CHALLENGE: i64 = 120;
    const TICKET: i64 = 30;

    const INSTITUTION: &str = "x-tuyuwork-institution";
    pub(super) const WEB_COOKIE: &str = "__Host-tuyuwork-session";

    pub(super) struct WebTicket {
        institution: String,
        token: String,
        entry: String,
        until: i64,
    }

    pub(crate) fn router() -> Router<App> {
        Router::new()
            .route("/devices", get(devices).post(invite))
            .route("/devices/{grant}/revoke", post(revoke))
            .route("/challenge", post(challenge))
            .route("/session", post(login))
            .route("/web", post(web))
            .route("/logout", post(logout))
    }

    fn now() -> i64 {
        chrono::Utc::now().timestamp()
    }
    fn digest(value: &[u8]) -> String {
        hex::encode(Sha256::digest(value))
    }
    fn session_key(cid: &str, token: &str) -> String {
        // 伪造另一个机构的 Cookie 时，不能结束原机构的员工网页会话。
        digest(format!("{cid}.{token}").as_bytes())
    }
    fn random() -> String {
        Uuid::new_v4().simple().to_string()
    }
    fn id(value: &str) -> Http<()> {
        Uuid::parse_str(value)
            .map(|_| ())
            .map_err(|_| invalid("设备或请求编号无效".into()))
    }

    fn store(app: &App, cid: &str) -> Http<TuyuWorkStore> {
        app.auth
            .store
            .tuyuwork(
                cid,
                &app.auth.module_id,
                &format!("0x{}", hex::encode(app.auth.genesis)),
            )
            .map_err(|_| fail(StatusCode::UNAUTHORIZED, "机构应用或员工会话无效"))
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Invite {
        person_cid: String,
    }

    async fn devices(State(app): State<App>, headers: HeaderMap) -> Http<Json<Value>> {
        let access = tuyuwork_manager(&app, &headers).await?;
        let devices = store(&app, &access.cid)?.devices().map_err(invalid)?;
        Ok(Json(json!({"devices":devices})))
    }

    async fn invite(
        State(app): State<App>,
        headers: HeaderMap,
        Json(input): Json<Invite>,
    ) -> Http<Json<Value>> {
        same_origin(&app, &headers)?;
        let access = tuyuwork_manager(&app, &headers).await?;
        let cid = nodeon::cid::canonical_person_search_cid(&input.person_cid)
            .ok_or_else(|| invalid("员工 CID 无效".into()))?;
        if app.module.staff_access(&access.cid, &cid)?.is_empty() {
            return Err(fail(StatusCode::FORBIDDEN, "该人员没有当前模块岗位"));
        }
        let device = TuyuWorkDevice {
            grant_id: random(),
            person_cid: cid,
            paired: false,
        };
        let code = format!("{}{}", random(), random());
        let expiry = now() + 600;
        store(&app, &access.cid)?
            .invite(&device, &digest(code.as_bytes()), expiry)
            .map_err(invalid)?;
        Ok(Json(
            json!({"origin":app.auth.origin.as_ref(),"moduleId":app.auth.module_id.as_ref(),"institutionCid":access.cid,
            "grantId":device.grant_id,"inviteCode":code,"expiresAt":expiry}),
        ))
    }

    async fn revoke(
        State(app): State<App>,
        headers: HeaderMap,
        Path(grant): Path<String>,
    ) -> Http<StatusCode> {
        same_origin(&app, &headers)?;
        let access = tuyuwork_manager(&app, &headers).await?;
        id(&grant)?;
        store(&app, &access.cid)?
            .revoke(&grant, now())
            .map_err(invalid)?;
        Ok(StatusCode::NO_CONTENT)
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Start {
        institution_cid: String,
        grant_id: String,
        device_id: String,
        wallet_code: String,
        invite_code: Option<String>,
    }

    async fn challenge(State(app): State<App>, Json(input): Json<Start>) -> Http<Json<Value>> {
        id(&input.grant_id)?;
        id(&input.device_id)?;
        let wallet = qr::parse_account_id_code(&input.wallet_code)
            .map_err(|error| invalid(error.to_string()))?;
        let request = Uuid::new_v4().to_string();
        let start = now();
        let invite = input
            .invite_code
            .as_deref()
            .map(|value| digest(value.as_bytes()));
        let challenge = store(&app, &input.institution_cid)?
            .challenge(
                &input.grant_id,
                &input.device_id,
                invite.as_deref(),
                &wallet,
                &request,
                start,
                start + CHALLENGE,
            )
            .map_err(|_| fail(StatusCode::UNAUTHORIZED, "配对码或设备无效"))?;
        app.auth
            .tuyuwork_wallet(&challenge.person_cid, &wallet)
            .await
            .map_err(|_| fail(StatusCode::UNAUTHORIZED, "钱包与员工链上身份不符"))?;
        if app.module.staff_access(&input.institution_cid, &challenge.person_cid)?.is_empty() {
            return Err(fail(StatusCode::FORBIDDEN, "员工没有当前模块岗位"));
        }
        Ok(Json(
            json!({"requestId":request,"accountId":wallet,"expiresAt":challenge.expires}),
        ))
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Login {
        institution_cid: String,
        grant_id: String,
        device_id: String,
        request_id: String,
        signature: String,
    }

    async fn login(State(app): State<App>, Json(input): Json<Login>) -> Http<Json<Value>> {
        id(&input.grant_id)?;
        id(&input.device_id)?;
        id(&input.request_id)?;
        let tuyuwork = store(&app, &input.institution_cid)?;
        if !matches!(
            input.signature.strip_prefix("0x").map(str::len),
            Some(128 | 10522)
        ) {
            return Err(invalid("员工钱包签名长度无效".into()));
        }
        let challenge = tuyuwork
            .consume(&input.grant_id, &input.device_id, &input.request_id, now())
            .map_err(invalid)?
            .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "员工签名请求已失效"))?;
        let message = signing_message(&app.auth.origin, &app.auth.module_id, &input, &challenge);
        if !nodeon::authentication::login::verify_admin_signature_bytes(
            &challenge.wallet,
            message.as_bytes(),
            &input.signature,
        ) {
            return Err(fail(StatusCode::UNAUTHORIZED, "员工钱包签名与配对请求不符"));
        }
        app.auth
            .tuyuwork_wallet(&challenge.person_cid, &challenge.wallet)
            .await
            .map_err(|_| fail(StatusCode::UNAUTHORIZED, "员工钱包任职身份已变化"))?;
        if app.module.staff_access(&input.institution_cid, &challenge.person_cid)?.is_empty() {
            return Err(fail(StatusCode::FORBIDDEN, "员工没有当前模块岗位"));
        }
        let token = format!("{}{}", random(), random());
        let key = session_key(&input.institution_cid, &token);
        let time = now();
        let expires = time + SESSION;
        if !tuyuwork
            .activate(
                &input.grant_id,
                &input.device_id,
                &challenge.wallet,
                &key,
                time,
                expires,
            )
            .map_err(invalid)?
        {
            return Err(fail(StatusCode::UNAUTHORIZED, "配对授权已失效"));
        }
        issue_web(&app, &tuyuwork, input.institution_cid, token, expires).await
    }

    async fn issue_web(
        app: &App,
        tuyuwork: &TuyuWorkStore,
        institution: String,
        token: String,
        expires: i64,
    ) -> Http<Json<Value>> {
        let key = session_key(&institution, &token);
        let device = tuyuwork.session(&key, now()).map_err(invalid)?
            .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "配对授权已失效"))?;
        let entry = match app.module.staff_web(&institution, &device.person_cid, &key).await {
            Ok(entry) => entry,
            Err(error) => {
                tuyuwork.sign_out(&key).map_err(invalid)?;
                return Err(error);
            }
        };
        if tuyuwork.session(&key, now()).map_err(invalid)?.is_none() {
            app.module.logout(&key).await;
            return Err(fail(StatusCode::UNAUTHORIZED, "配对授权已失效"));
        }
        let ticket = format!("{}{}", random(), random());
        let now = now();
        let mut tickets = app.web_tickets.lock().await;
        tickets.retain(|_, ticket| ticket.until > now);
        tickets.insert(digest(ticket.as_bytes()), WebTicket {
            institution,
            token: token.clone(),
            entry,
            until: now + TICKET,
        });
        Ok(Json(json!({"token":token,"ticket":ticket,"expiresAt":expires})))
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Redemption {
        ticket: String,
    }

    fn valid_secret(secret: &str) -> bool {
        secret.len() == 64 && secret.bytes().all(|byte| byte.is_ascii_hexdigit())
    }

    async fn web(State(app): State<App>, headers: HeaderMap, Form(input): Form<Redemption>) -> Http<Response> {
        if headers.contains_key(header::ORIGIN) {
            same_origin(&app, &headers)?;
        }
        let denied = || fail(StatusCode::UNAUTHORIZED, "员工网页凭证已失效");
        if !valid_secret(&input.ticket) {
            return Err(denied());
        }
        let ticket = app.web_tickets.lock().await.remove(&digest(input.ticket.as_bytes()))
            .filter(|ticket| ticket.until > now())
            .ok_or_else(denied)?;
        let auth = store(&app, &ticket.institution)?;
        let key = session_key(&ticket.institution, &ticket.token);
        if auth.session(&key, now()).map_err(invalid)?.is_none() {
            return Err(denied());
        }
        match app.module.business_session(&ticket.institution, &key).await {
            Ok(_) => {}
            Err((StatusCode::UNAUTHORIZED, _)) => {
                auth.sign_out(&key).map_err(invalid)?;
                app.module.logout(&key).await;
                return Err(denied());
            }
            Err(error) => return Err(error),
        }
        let token = format!("{}.{}", ticket.institution, ticket.token);
        Ok(([(header::SET_COOKIE, super::set_cookie(WEB_COOKIE, &token, SESSION as u32))],
            Redirect::to(&ticket.entry)).into_response())
    }

    pub(super) async fn web_page(app: &App, request: Request) -> Http<Response> {
        let denied = || fail(StatusCode::UNAUTHORIZED, "请重新扫码登录员工网页");
        let path = request.uri().path();
        if !app.module.upstream_path(path) {
            return Err(fail(StatusCode::NOT_FOUND, "此路径不属于员工网页"));
        }
        let (cid, token) = super::cookie(request.headers(), WEB_COOKIE)
            .and_then(|value| value.split_once('.'))
            .filter(|(_, token)| valid_secret(token))
            .ok_or_else(denied)?;
        let auth = store(app, cid)?;
        let key = session_key(cid, token);
        let time = now();
        if auth.session(&key, time).map_err(invalid)?.is_none() {
            app.module.logout(&key).await;
            return Ok(web_exit());
        }
        if app.module.upstream_logout(path) {
            let headers = request.headers();
            if *request.method() == axum::http::Method::GET
                && !headers.get("sec-fetch-site").is_some_and(|value| value == "same-origin")
                && !headers.get(header::REFERER)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| reqwest::Url::parse(value).ok())
                    .is_some_and(|url| url.origin() == app.config.origin.origin())
            {
                return Err(fail(StatusCode::FORBIDDEN, "请从员工网页退出"));
            }
            auth.sign_out(&key).map_err(invalid)?;
            app.module.logout(&key).await;
            return Ok(web_exit());
        }
        let cid = cid.to_owned();
        match app.module.admin(&cid, &key, request).await {
            Err((StatusCode::UNAUTHORIZED, _)) => {
                auth.sign_out(&key).map_err(invalid)?;
                app.module.logout(&key).await;
                Ok(web_exit())
            }
            response => response,
        }
    }

    fn web_exit() -> Response {
        ([(header::SET_COOKIE, super::set_cookie(WEB_COOKIE, "", 0))],
            Redirect::to("/login")).into_response()
    }

    // 登录挑战是普通业务授权。独立域把签名绑定到本机构、本设备和原请求。
    fn signing_message(
        origin: &str,
        module: &str,
        input: &Login,
        challenge: &onpsql::institution::TuyuWorkChallenge,
    ) -> String {
        format!(
            "TUYUWORK|1|{origin}|{module}|{}|{}|{}|{}|{}|{}",
            input.institution_cid,
            input.grant_id,
            input.device_id,
            input.request_id,
            challenge.expires,
            challenge.wallet
        )
    }

    fn employee(app: &App, headers: &HeaderMap) -> Http<(TuyuWorkStore, String)> {
        let denied = || fail(StatusCode::UNAUTHORIZED, "员工会话已失效");
        let cid = headers
            .get(INSTITUTION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(denied)?;
        let token = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .filter(|v| valid_secret(v))
            .ok_or_else(denied)?;
        let tuyuwork = store(app, cid)?;
        let key = session_key(cid, token);
        tuyuwork.session(&key, now()).map_err(invalid)?.ok_or_else(denied)?;
        Ok((tuyuwork, key))
    }

    async fn logout(State(app): State<App>, headers: HeaderMap) -> Http<StatusCode> {
        let (tuyuwork, key) = employee(&app, &headers)?;
        tuyuwork.sign_out(&key).map_err(invalid)?;
        app.module.logout(&key).await;
        Ok(StatusCode::NO_CONTENT)
    }

    #[cfg(test)]
    tuyuwork_host_tests!(tuyuwork);
}
