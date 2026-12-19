//! 站点会话仅向固定回环站点发送员工自己的登录凭据和会话。
use reqwest::{Client, Method, Url, header};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub path: String,
    pub method: String,
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    pub body: Option<Value>,
}

pub struct Reply {
    pub status: u16,
    pub body: String,
}

#[derive(Clone)]
pub struct Session {
    client: Client,
    origin: Url,
    public_origin: String,
    sid: String,
}

pub fn valid_employee(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 140
        && !name.chars().any(char::is_control)
        && !["administrator", "guest"]
            .iter()
            .any(|user| name.eq_ignore_ascii_case(user))
}

impl Session {
    pub async fn login(
        client: Client,
        origin: Url,
        public_origin: String,
        name: &str,
        password: &str,
    ) -> Result<Self, String> {
        if !valid_employee(name) {
            return Err("请使用独立员工账号".into());
        }
        let sid = crate::login_as(&client, &origin, name, password).await?;
        let session = Self {
            client,
            origin,
            public_origin,
            sid,
        };
        let reply = session
            .send(
                Method::GET,
                "/api/method/frappe.auth.get_logged_user",
                &BTreeMap::new(),
                None,
            )
            .await?;
        let user = serde_json::from_str::<Value>(&reply.body).ok();
        if reply.status != 200
            || !user
                .as_ref()
                .and_then(|value| value["message"].as_str())
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
        {
            return Err("员工账号与配对授权不符".into());
        }
        Ok(session)
    }

    pub async fn send(
        &self,
        method: Method,
        path: &str,
        query: &BTreeMap<String, String>,
        body: Option<&Value>,
    ) -> Result<Reply, &'static str> {
        let mut url = self.origin.clone();
        url.set_path(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let mut req = self
            .client
            .request(method, url)
            .header(header::COOKIE, &self.sid)
            .header(header::ORIGIN, &self.public_origin)
            .header(header::ACCEPT, "application/json");
        if let Some(body) = body {
            req = req.json(body);
        }
        let mut response = req.send().await.map_err(|_| "应用主机响应中断")?;
        let status = response.status();
        if !status.is_success() {
            let status = match status.as_u16() {
                401 | 403 => 403,
                400 | 404 | 409 | 417 | 422 => 422,
                _ => 502,
            };
            return Ok(Reply {
                status,
                body: json!({"message":"原应用拒绝或无法完成请求"}).to_string(),
            });
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "业务回执读取失败")? {
            if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
                return Err("业务回执过大");
            }
            bytes.extend_from_slice(&chunk);
        }
        let body = String::from_utf8(bytes).map_err(|_| "业务回执编码无效")?;
        Ok(Reply {
            status: status.as_u16(),
            body,
        })
    }
}
