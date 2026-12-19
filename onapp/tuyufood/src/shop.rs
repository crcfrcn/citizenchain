//! 顾客域名只通向已开通的机构站点。网页、桌码、菜单与订单沿用原版 Frappe/URY。

use crate::host::{Host, Http, fail, forward};
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;

const SCRIPT: &str = "/onapp-shop.js";
const RPC: &str = "/api/method/ury.ury.api.self_ordering.";
const BODY_LIMIT: usize = 64 * 1024;
const RESPONSE_LIMIT: usize = 512 * 1024;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Shop {
    pub origin: String,
    pub institution_cid: String,
    pub pages: Vec<String>,
}

impl Host {
    pub async fn public(&self, origin: reqwest::Url, mut request: Request) -> Http<Response> {
        let shop = resolve_shop(&self.frappe.runtime, &origin)?;
        let path = request.uri().path().to_owned();
        let method = request.method().clone();
        let operation = allowed(&shop, &method, &path)
            .ok_or_else(|| fail(StatusCode::NOT_FOUND, "店铺入口不存在"))?;
        let joined = origin
            .join(
                request
                    .uri()
                    .path_and_query()
                    .map_or("/", |value| value.as_str()),
            )
            .map_err(|_| fail(StatusCode::BAD_REQUEST, "店铺地址无效"))?;
        if joined.path() != path
            || joined.origin() != origin.origin()
            || joined
                .query_pairs()
                .any(|(key, _)| matches!(key.as_ref(), "cmd" | "sid"))
        {
            return Err(fail(StatusCode::BAD_REQUEST, "店铺请求无效"));
        }
        if path == SCRIPT {
            return Ok((
                [
                    (
                        header::CONTENT_TYPE,
                        "application/javascript; charset=utf-8",
                    ),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                include_str!("shop.js"),
            )
                .into_response());
        }

        let mut claim = None;
        if method == Method::POST {
            if request
                .headers()
                .get(header::ORIGIN)
                .and_then(|v| v.to_str().ok())
                != Some(origin.origin().ascii_serialization().as_str())
                || !request
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|value| value.split(';').next() == Some("application/json"))
            {
                return Err(fail(StatusCode::FORBIDDEN, "店铺请求来源无效"));
            }
            let (parts, body) = request.into_parts();
            let bytes = to_bytes(body, BODY_LIMIT)
                .await
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "店铺请求过大"))?;
            let payload: Value = serde_json::from_slice(&bytes)
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "顾客请求格式无效"))?;
            let session = payload
                .as_object()
                .filter(|obj| {
                    obj.keys().all(|key| {
                        key == "session" || (operation == Operation::Add && key == "items")
                    })
                })
                .and_then(|obj| obj.get("session"))
                .and_then(Value::as_str)
                .filter(|session| !session.is_empty() && session.len() <= 256)
                .ok_or_else(|| fail(StatusCode::BAD_REQUEST, "顾客会话无效"))?;
            let key = parts
                .headers
                .get("idempotency-key")
                .and_then(|value| value.to_str().ok())
                .filter(|key| uuid::Uuid::parse_str(key).is_ok())
                .ok_or_else(|| fail(StatusCode::BAD_REQUEST, "顾客请求缺少操作编号"))?;
            // 重投也需通过原版会话校验，过期会话既不能读回执也不能占用请求号。
            let (client, internal) = self.frappe.link(&shop.institution_cid).await?;
            let mut status = origin.clone();
            status.set_path(&format!("{RPC}get_order_status"));
            status.query_pairs_mut().append_pair("session", session);
            let status = Request::get(status.as_str())
                .body(Body::empty())
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "顾客会话无效"))?;
            if !forward(&client, &internal, &origin, None, status)
                .await?
                .status()
                .is_success()
            {
                return Err(fail(StatusCode::FORBIDDEN, "顾客点餐会话已失效"));
            }
            let store = self
                .frappe
                .store
                .guest(&shop.institution_cid)
                .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "店铺暂不可用"))?;
            let scope = digest(session.as_bytes());
            let mut hash = Sha256::new();
            hash.update(path.as_bytes());
            hash.update([0]);
            hash.update(&bytes);
            match store.claim(&scope, key, &format!("{:x}", hash.finalize())) {
                Ok(onpsql::institution::WriteReceipt::First) => {
                    claim = Some((store, scope, key.to_owned()))
                }
                Ok(onpsql::institution::WriteReceipt::Done(code, body)) => {
                    let status = StatusCode::from_u16(code)
                        .map_err(|_| fail(StatusCode::SERVICE_UNAVAILABLE, "店铺回执不可用"))?;
                    return Ok((
                        status,
                        [
                            (header::CONTENT_TYPE, "application/json"),
                            (header::CACHE_CONTROL, "no-store"),
                        ],
                        body,
                    )
                        .into_response());
                }
                Ok(onpsql::institution::WriteReceipt::Pending) => {
                    return Err(fail(StatusCode::CONFLICT, "原请求待确认，请先查看订单"));
                }
                Err(_) => return Err(fail(StatusCode::CONFLICT, "请求编号与原操作不符")),
            }
            request = Request::from_parts(parts, Body::from(bytes));
        }

        let (client, internal) = self.frappe.link(&shop.institution_cid).await?;
        let mut response = forward(&client, &internal, &origin, None, request).await?;
        if path.starts_with("/assets/") || path.starts_with("/files/") {
            return Ok(response);
        }
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
        if let Some((store, scope, key)) = claim {
            if response.status().is_server_error() {
                return Err(fail(
                    StatusCode::BAD_GATEWAY,
                    "顾客操作待确认，请先查看订单",
                ));
            }
            let (parts, body) = response.into_parts();
            let body = to_bytes(body, RESPONSE_LIMIT)
                .await
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "顾客回执过大"))?;
            let text = std::str::from_utf8(&body)
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "顾客回执无效"))?;
            if store
                .finish(&scope, &key, parts.status.as_u16(), text)
                .is_err()
            {
                return Err(fail(
                    StatusCode::BAD_GATEWAY,
                    "无法确认顾客回执，请先查看订单",
                ));
            }
            return Ok(Response::from_parts(parts, Body::from(body)));
        }
        if operation == Operation::OrderPage && response.status().is_success() {
            let (mut parts, body) = response.into_parts();
            let html = to_bytes(body, RESPONSE_LIMIT)
                .await
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "点餐页面过大"))?;
            let html = std::str::from_utf8(&html)
                .map_err(|_| fail(StatusCode::BAD_GATEWAY, "点餐页面格式无效"))?;
            let tag = "<script src=\"/onapp-shop.js\"></script>";
            let page = html.replacen("</head>", &format!("{tag}</head>"), 1);
            if !page.contains(tag) {
                return Err(fail(StatusCode::BAD_GATEWAY, "点餐页面缺少启动入口"));
            }
            parts.headers.remove(header::CONTENT_LENGTH);
            return Ok(Response::from_parts(parts, Body::from(page)));
        }
        Ok(response)
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn read_shops(runtime: &crate::Runtime) -> Http<Vec<Shop>> {
    let denied = || fail(StatusCode::NOT_FOUND, "店铺入口不存在");
    let root = runtime.data.parent().ok_or_else(denied)?;
    let directory = private::Directory::open(root, false).map_err(|_| denied())?;
    let shops = directory
        .open_file("shops.json")
        .map_err(|_| denied())?
        .ok_or_else(denied)?;
    let mut bytes = Vec::new();
    shops
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| denied())?;
    if bytes.len() > 256 * 1024 {
        return Err(denied());
    }
    serde_json::from_slice(&bytes).map_err(|_| denied())
}

fn resolve_shop(runtime: &crate::Runtime, origin: &reqwest::Url) -> Http<Shop> {
    let shops = read_shops(runtime)?;
    Ok(select_shop(&shops, origin)?.clone())
}

fn select_shop<'a>(shops: &'a [Shop], origin: &reqwest::Url) -> Http<&'a Shop> {
    let denied = || fail(StatusCode::NOT_FOUND, "店铺入口不存在");
    let domain = origin.origin().ascii_serialization();
    let mut matches = shops.iter().filter(|shop| shop.origin == domain);
    let shop = matches.next().ok_or_else(denied)?;
    if matches.next().is_some() {
        return Err(denied());
    }
    if shop.pages.iter().any(|page| !page_path(page)) {
        return Err(denied());
    }
    Ok(shop)
}

fn page_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.starts_with("//")
        && !path.split('/').filter(|part| !part.is_empty()).any(|part| {
            part == "."
                || part == ".."
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
        && ![
            "/api",
            "/assets",
            "/desk",
            "/app",
            "/login",
            "/register",
            "/staff",
            "/private",
            "/order",
        ]
        .iter()
        .any(|reserved| {
            path == *reserved
                || path
                    .strip_prefix(reserved)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
}

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    Page,
    OrderPage,
    Read,
    Add,
    Bill,
}

fn allowed(shop: &Shop, method: &Method, path: &str) -> Option<Operation> {
    let path_lower = path.to_ascii_lowercase();
    if path.contains(['\\', '\0'])
        || path.split('/').any(|part| part == "." || part == "..")
        || ["%2e", "%2f", "%5c", "%25", "%00"]
            .iter()
            .any(|key| path_lower.contains(key))
    {
        return None;
    }
    match (method, path.strip_prefix(RPC)) {
        (
            &Method::GET,
            Some(
                "get_ordering_context"
                | "get_customer_menu"
                | "get_customer_product"
                | "get_customer_order"
                | "get_order_status",
            ),
        ) => return Some(Operation::Read),
        (&Method::POST, Some("add_customer_items")) => return Some(Operation::Add),
        (&Method::POST, Some("request_bill")) => return Some(Operation::Bill),
        (_, Some(_)) => return None,
        _ => {}
    }
    if method != Method::GET && method != Method::HEAD {
        return None;
    }
    if path == "/order" || path == "/order/" || path == "/order/checkout" {
        return Some(if method == Method::HEAD {
            Operation::Page
        } else {
            Operation::OrderPage
        });
    }
    if path == SCRIPT
        || path.starts_with("/assets/")
        || path.starts_with("/files/")
        || shop.pages.iter().any(|page| page == path)
    {
        return Some(Operation::Page);
    }
    None
}

#[cfg(test)]
#[test]
fn shop_routes_limit_guest_access() {
    let fixture = Shop {
        origin: "https://shop.example.invalid".into(),
        institution_cid: "fixture".into(),
        pages: vec!["/".into(), "/menu".into()],
    };
    assert!(page_path("/menu"));
    assert!(!page_path("/desk/user"));
    assert!(allowed(&fixture, &Method::GET, "/menu").is_some());
    assert!(
        allowed(
            &fixture,
            &Method::POST,
            "/api/method/ury.ury.api.self_ordering.add_customer_items"
        ) == Some(Operation::Add)
    );
    assert!(
        allowed(
            &fixture,
            &Method::POST,
            "/api/method/ury.ury.api.self_ordering.generate_qr_token"
        )
        .is_none()
    );
    assert!(allowed(&fixture, &Method::GET, "/assets/%2e%2e/private").is_none());
}

#[cfg(test)]
#[test]
fn shop_origins_cannot_select_another_institution() {
    let mut shops = [
        Shop {
            origin: "https://first.example.invalid".into(),
            institution_cid: "first".into(),
            pages: vec!["/menu".into()],
        },
        Shop {
            origin: "https://second.example.invalid".into(),
            institution_cid: "second".into(),
            pages: vec!["/about".into()],
        },
    ];
    let first = reqwest::Url::parse(&shops[0].origin).unwrap();
    let second = reqwest::Url::parse(&shops[1].origin).unwrap();
    assert_eq!(
        select_shop(&shops, &first).unwrap().institution_cid,
        "first"
    );
    let scope = select_shop(&shops, &second).unwrap();
    assert_eq!(scope.institution_cid, "second");
    assert!(allowed(scope, &Method::GET, "/menu").is_none());
    shops[1].origin = shops[0].origin.clone();
    assert!(select_shop(&shops, &first).is_err());
    assert!(select_shop(&shops, &second).is_err());
}

impl Host {
    /// 桌码由原版 URY 签发，使用随站点交付的编码器呈现。
    pub(crate) async fn ordering(&self, cid: &str, key: &str, request: Request) -> Http<Response> {
        let shops = read_shops(&self.frappe.runtime)?;
        let origins: Vec<_> = shops
            .iter()
            .filter(|shop| shop.institution_cid == cid)
            .filter_map(|shop| reqwest::Url::parse(&shop.origin).ok())
            .filter(|url| {
                url.scheme() == "https" && url.origin() != self.frappe.runtime.origin.origin()
            })
            .filter(|url| select_shop(&shops, url).is_ok())
            .collect();
        if origins.is_empty() {
            return Err(fail(StatusCode::NOT_FOUND, "请先为本机构配置店铺地址"));
        }
        if request.method() == Method::GET {
            let options: String = origins
                .iter()
                .map(|url| {
                    let origin = escape(&url.origin().ascii_serialization());
                    format!("<option value=\"{origin}\">{origin}</option>")
                })
                .collect();
            return Ok(ordering_page(format!(
                "<form method=post><label>店铺 <select name=origin>{options}</select></label>                <label>原版自助点餐配置 <input name=profile maxlength=140 required></label>                <label>桌台 <input name=table maxlength=140 placeholder=\"留空生成自提码\"></label>                <button>生成点餐码</button></form>"
            )));
        }
        if request.method() != Method::POST {
            return Err(fail(
                StatusCode::METHOD_NOT_ALLOWED,
                "点餐码只支持查看和生成",
            ));
        }
        if request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            != Some("application/x-www-form-urlencoded")
        {
            return Err(fail(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "点餐码表单格式无效",
            ));
        }
        let bytes = to_bytes(request.into_body(), 4096)
            .await
            .map_err(|_| fail(StatusCode::BAD_REQUEST, "点餐码表单过大"))?;
        let mut form = reqwest::Url::parse("https://form.invalid/")
            .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "点餐码表单不可用"))?;
        form.set_query(Some(
            std::str::from_utf8(&bytes)
                .map_err(|_| fail(StatusCode::BAD_REQUEST, "点餐码表单无效"))?,
        ));
        let values: std::collections::BTreeMap<_, _> = form.query_pairs().into_owned().collect();
        let mut origin = origins
            .into_iter()
            .find(|url| {
                values
                    .get("origin")
                    .is_some_and(|value| url.origin().ascii_serialization() == *value)
            })
            .ok_or_else(|| fail(StatusCode::FORBIDDEN, "店铺地址不属于本机构"))?;
        let profile = values
            .get("profile")
            .map(|value| value.trim())
            .filter(|value| !value.is_empty() && value.len() <= 140 && !value.contains('|'))
            .ok_or_else(|| fail(StatusCode::BAD_REQUEST, "点餐配置名称无效"))?;
        let table = values
            .get("table")
            .map(|value| value.trim())
            .filter(|value| !value.is_empty());
        if table.is_some_and(|value| value.len() > 140 || value.contains('|')) {
            return Err(fail(StatusCode::BAD_REQUEST, "桌台名称无效"));
        }
        let upstream = Request::post(format!("{RPC}generate_qr_token"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({"profile":profile,"table":table}).to_string(),
            ))
            .map_err(|_| fail(StatusCode::BAD_REQUEST, "无法组装点餐码请求"))?;
        let response = self.frappe.admin(cid, key, upstream).await?;
        if !response.status().is_success() {
            return Err(fail(
                StatusCode::BAD_REQUEST,
                "URY 拒绝生成点餐码，请检查原配置和桌台",
            ));
        }
        let bytes = to_bytes(response.into_body(), 4096)
            .await
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "点餐码回执过大"))?;
        let reply: Value = serde_json::from_slice(&bytes)
            .map_err(|_| fail(StatusCode::BAD_GATEWAY, "点餐码回执无效"))?;
        let token = reply["message"]
            .as_str()
            .filter(|value| {
                !value.is_empty()
                    && value.len() <= 2048
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
            .ok_or_else(|| fail(StatusCode::BAD_GATEWAY, "点餐码回执无效"))?;
        origin.set_path("/order");
        origin.query_pairs_mut().append_pair("token", token);
        let qr = self.qr(origin.as_str()).await?;
        let url = escape(origin.as_str());
        Ok(ordering_page(format!(
            "<p><a href=\"{url}\">{url}</a></p>            <img width=\"320\" height=\"320\" alt=\"顾客点餐码\" src=\"data:image/svg+xml;base64,{qr}\">            <p><a href=\"/ordering\">生成新的点餐码</a></p>"
        )))
    }

    async fn qr(&self, url: &str) -> Http<String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let python = self
            .frappe
            .runtime
            .resources
            .join("python/bin")
            .join(format!("python3{}", std::env::consts::EXE_SUFFIX));
        let text = url.to_owned();
        tokio::task::spawn_blocking(move || {
            let error=||fail(StatusCode::SERVICE_UNAVAILABLE,"二维码编码器不可用");
            let mut child=Command::new(python).args(["-B","-c",
                "import sys,pyqrcode;pyqrcode.create(sys.stdin.read()).svg(sys.stdout.buffer, scale=4)"])
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_|error())?;
            let written=child.stdin.take().ok_or_else(error)
                .and_then(|mut input|input.write_all(text.as_bytes()).map_err(|_|error()));
            let output=child.wait_with_output().map_err(|_|error())?;
            written?;
            if !output.status.success() || output.stdout.len()>1024*1024 { return Err(error()); }
            Ok(STANDARD.encode(output.stdout))
        }).await.map_err(|_|fail(StatusCode::BAD_GATEWAY,"二维码编码任务失败"))?
    }
}

fn ordering_page(content: String) -> Response {
    let page = format!(
        "<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">    <title>顾客点餐码</title><main><h1>顾客点餐码</h1>{content}<p><a href=\"/desk/ury\">返回工作台</a></p></main></html>"
    );
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        axum::response::Html(page),
    )
        .into_response()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
