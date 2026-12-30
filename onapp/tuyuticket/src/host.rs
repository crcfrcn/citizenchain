//! 管理员从链上应用会话进入原版后台，票务令牌留在机构宿主。
use crate::{runtime::Site, tuyuwork};
use axum::{
    body::Body,
    extract::Request,
    http::{Method, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use frappehost::host::{Http, fail};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio::{
    sync::{Mutex, OnceCell},
    time::Instant,
};
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

pub use crate::runtime::Runtime;
pub const WORKBENCH: &str = "/manage/events";

pub struct Host {
    pub runtime: Runtime,
    store: onpsql::Store,
    sites: Mutex<BTreeMap<String, Arc<OnceCell<Arc<Site>>>>>,
    sessions: Mutex<BTreeMap<String, (String, Instant, String)>>,
}

impl Host {
    pub fn new(runtime: Runtime, store: onpsql::Store) -> Self {
        Self {
            runtime,
            store,
            sites: Mutex::default(),
            sessions: Mutex::default(),
        }
    }

    pub fn verify(&self) -> Result<(), String> {
        self.runtime.verify()
    }

    async fn site(&self, cid: &str) -> Http<Arc<Site>> {
        let cell = self
            .sites
            .lock()
            .await
            .entry(cid.to_owned())
            .or_default()
            .clone();
        cell.get_or_try_init(|| async {
            self.runtime
                .open(self.store.clone(), cid)
                .await
                .map(Arc::new)
                .map_err(|error| fail(StatusCode::SERVICE_UNAVAILABLE, error))
        })
        .await
        .cloned()
    }

    pub async fn employee(&self, cid: &str, name: &str, password: &str) -> Http<tuyuwork::Employee> {
        if !tuyuwork::valid_employee(name) {
            return Err(fail(StatusCode::FORBIDDEN, "请使用本人票务账号"));
        }
        tuyuwork::Employee::login(self.site(cid).await?, name, password).await
    }

    pub async fn logout(&self, session: &str) {
        let old = self.sessions.lock().await.remove(session);
        if let Some((cid, _, token)) = old {
            if let Ok(site) = self.site(&cid).await {
                if let Ok(request) = Request::post("/api/auth/logout").body(Body::empty()) {
                    let _ = site.api(request, Some(&token)).await;
                }
            }
        }
    }

    pub async fn admin(&self, cid: &str, session: &str, request: Request) -> Http<Response> {
        let path = request.uri().path();
        if path == "/auth/login" {
            return Ok(Redirect::to("/login").into_response());
        }
        if path.starts_with("/api/") {
            if [
                "/api/auth/login",
                "/api/auth/register",
                "/api/auth/refresh",
                "/api/tuyu-admin/consume",
            ]
            .contains(&path)
            {
                return Err(fail(StatusCode::NOT_FOUND, "请使用链上应用登录入口"));
            }
            let site = self.site(cid).await?;
            let token = self.token(cid, session, &site).await?;
            return site.api(request, Some(&token)).await;
        }
        if !matches!(*request.method(), Method::GET | Method::HEAD) {
            return Err(fail(
                StatusCode::METHOD_NOT_ALLOWED,
                "票务工作台资源仅供读取",
            ));
        }
        if let Some(file) = path.strip_prefix("/storage/") {
            let cid = onpsql::institution::institution_cid(cid)
                .map_err(|error| fail(StatusCode::BAD_REQUEST, error))?;
            let local = self.runtime.data.join(cid).join("storage/app/public");
            let path = format!("/{file}")
                .parse()
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "票务文件路径无效"))?;
            let mut request = request;
            *request.uri_mut() = path;
            let response = ServeDir::new(local)
                .oneshot(request)
                .await
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "票务文件无法读取"))?;
            return Ok(response.into_response());
        }
        let files = self.runtime.resources.join("frontend");
        let service = ServeDir::new(&files);
        if path.starts_with("/manage") || path.starts_with("/profile") || path == "/welcome" {
            let response = service
                .not_found_service(ServeFile::new(files.join("index.html")))
                .oneshot(request)
                .await
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "票务工作台无法读取"))?;
            let mut response = response.into_response();
            // SPA 的深层页面直接使用同一入口文件。
            if response.status() == StatusCode::NOT_FOUND {
                *response.status_mut() = StatusCode::OK;
            }
            return Ok(response);
        }
        Ok(service
            .oneshot(request)
            .await
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "票务资源无法读取"))?
            .into_response())
    }

    async fn token(&self, cid: &str, session: &str, site: &Site) -> Http<String> {
        {
            let mut sessions = self.sessions.lock().await;
            let now = Instant::now();
            sessions.retain(|_, (_, deadline, _)| *deadline > now);
            if let Some((owner, _, token)) = sessions.get(session) {
                if owner == cid {
                    return Ok(token.clone());
                }
            }
        }
        let token = site.admin_token().await?;
        self.sessions.lock().await.insert(
            session.into(),
            (
                cid.into(),
                Instant::now() + Duration::from_secs(900),
                token.clone(),
            ),
        );
        Ok(token)
    }
}

pub fn labels() -> Value {
    json!({"account":"Hi.Events 员工账号","basic":"验票"})
}
