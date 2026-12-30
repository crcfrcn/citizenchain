//! 链上会话选择机构，Voyant 自己处理工作台、账号及预订业务。
use crate::{runtime::Site, tuyuwork};
use axum::{body::Body, extract::Request, http::StatusCode, response::Response};
use frappehost::host::{Http, fail, forward};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::Instant};

pub use crate::runtime::Runtime;
pub const WORKBENCH: &str = "/bookings";

type Tenants = BTreeMap<String, Arc<Mutex<Option<Arc<Site>>>>>;

pub struct Host {
    pub runtime: Runtime,
    store: onpsql::Store,
    sites: Mutex<Tenants>,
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

    pub(crate) async fn site(&self, cid: &str) -> Http<Arc<Site>> {
        let entry = self
            .sites
            .lock()
            .await
            .entry(cid.to_owned())
            .or_default()
            .clone();
        let mut active = entry.lock().await;
        if let Some(site) = active.as_ref() {
            if site.active().await {
                return Ok(site.clone());
            }
        }
        let site = self
            .runtime
            .open(self.store.clone(), cid)
            .await
            .map(Arc::new)
            .map_err(|error| fail(StatusCode::SERVICE_UNAVAILABLE, error))?;
        *active = Some(site.clone());
        Ok(site)
    }

    pub async fn admin(&self, cid: &str, session: &str, request: Request) -> Http<Response> {
        if [
            "/api/auth/sign-in/email",
            "/api/auth/sign-up/email",
            "/api/tuyu-admin/consume",
        ]
        .contains(&request.uri().path())
        {
            return Err(fail(StatusCode::NOT_FOUND, "请使用链上应用登录入口"));
        }
        let site = self.site(cid).await?;
        let cookie = self.cookie(cid, session, &site).await?;
        forward(
            &site.client,
            &site.origin,
            &site.public,
            Some(&cookie),
            request,
        )
        .await
    }

    async fn cookie(&self, cid: &str, session: &str, site: &Site) -> Http<String> {
        {
            let mut sessions = self.sessions.lock().await;
            let now = Instant::now();
            sessions.retain(|_, (_, expires, _)| *expires > now);
            if let Some((owner, _, value)) = sessions.get(session) {
                if owner == cid {
                    return Ok(value.clone());
                }
            }
        }
        let value = site.admin().await?;
        self.sessions.lock().await.insert(
            session.into(),
            (
                cid.into(),
                Instant::now() + Duration::from_secs(900),
                value.clone(),
            ),
        );
        Ok(value)
    }

    pub async fn logout(&self, session: &str) {
        let record = self.sessions.lock().await.remove(session);
        if let Some((cid, _, cookie)) = record {
            if let Ok(site) = self.site(&cid).await {
                if let Ok(request) = Request::post("/api/auth/sign-out").body(Body::empty()) {
                    let _ = forward(
                        &site.client,
                        &site.origin,
                        &site.public,
                        Some(&cookie),
                        request,
                    )
                    .await;
                }
            }
        }
    }

    pub async fn employee(&self, cid: &str, name: &str, password: &str) -> Http<tuyuwork::Employee> {
        if !tuyuwork::valid_employee(name) {
            return Err(fail(StatusCode::FORBIDDEN, "请使用本人 Voyant 账号"));
        }
        let site = self.site(cid).await?;
        let cookie = site.login(name, password).await?;
        Ok(tuyuwork::Employee::new(site, cookie))
    }
}

pub fn labels() -> Value {
    json!({"account":"Voyant 员工账号","basic":"旅行团订单"})
}
