//! 按公开接口金标校验员工请求边界，通用 Frappe API 不向分机开放。
#![allow(clippy::unwrap_used)]

use serde_json::Value;
use tuyufood::staff::{Action, Call, classify};

#[test]
fn staff_module_contract_matches_golden() {
    let gold: Value = serde_json::from_str(include_str!("staff.json")).unwrap();
    for (key, expected) in [("allowed", true), ("denied", false)] {
        for input in gold[key].as_array().unwrap() {
            let call: Call = serde_json::from_value(input.clone()).unwrap();
            assert_eq!(
                classify(&call).is_some(),
                expected,
                "{} {}",
                call.method,
                call.path
            );
            if call.path.ends_with(".make_invoice") {
                assert_eq!(classify(&call), Some(Action::Payment));
            }
        }
    }
}

#[tokio::test]
async fn staff_calls_use_employee_cookie_and_server_menu_prices() {
    use axum::{
        Json, Router,
        http::{HeaderMap, StatusCode, header},
        routing::{get, post},
    };
    use serde_json::json;
    use std::net::{Ipv4Addr, TcpListener};
    let _ = rustls::crypto::ring::default_provider().install_default();
    let host = "food.example.invalid";
    let cert = rcgen::generate_simple_self_signed(vec![host.to_string()]).unwrap();
    let pem = cert.cert.pem();
    let config = axum_server::tls_rustls::RustlsConfig::from_pem(
        pem.as_bytes().to_vec(),
        cert.key_pair.serialize_pem().into_bytes(),
    )
    .await
    .unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    fn employee(headers: &HeaderMap) {
        assert_eq!(headers[header::COOKIE], "sid=fixture-staff");
        assert_eq!(headers[header::ORIGIN], "https://food.example.invalid");
    }
    let app=Router::new()
        .route("/api/method/login",post(|| async {[(header::SET_COOKIE,"sid=fixture-staff; Secure; HttpOnly")]}))
        .route("/api/method/frappe.auth.get_logged_user",get(|headers:HeaderMap|async move{
            employee(&headers); Json(json!({"message":"operator@example.invalid"}))
        }))
        .route("/api/method/ury.ury_pos.api.getPosProfile",get(|headers:HeaderMap|async move{
            employee(&headers);Json(json!({"message":{"pos_profile":"front","branch":"local","cashier":"operator","owner":"operator","waiter":"operator"}}))
        }))
        .route("/api/resource/{doctype}/{name}",get(|axum::extract::Path((doctype,name)):axum::extract::Path<(String,String)>|async move {
            match (doctype.as_str(),name.as_str()) {
                ("POS Profile","front") => Json(json!({"data":{"customer":"walk-in","payments":[{"mode_of_payment":"Cash","default":1}]}})),
                ("POS Invoice","fixture-order") => Json(json!({"data":{"branch":"local","customer":"walk-in","restaurant_table":null}})),
                _ => panic!("收到未声明的资源"),
            }
        }))
        .route("/api/method/ury.ury_pos.api.get_select_field_options",get(||async{
            Json(json!({"message":[{"name":"Dine In"},{"name":"Take Away"},{"name":"Delivery"}]}))
        }))
        .route("/api/method/ury.ury_pos.api.getRestaurantMenu",get(||async{
            Json(json!({"message":{"items":[{"item":"plate","item_name":"Plate","rate":15}]}}))
        }))
        .route("/api/method/ury.ury.doctype.ury_order.ury_order.sync_order",post(|headers:HeaderMap,Json(body):Json<Value>|async move{
            employee(&headers);
            assert_eq!(body["items"][0]["rate"],15);
            assert_eq!(body["cashier"],"operator");
            assert_eq!(body["customer"],"walk-in");
            Json(json!({"message":{"name":"fixture-order"}}))
        }))
        .route("/api/method/ury.ury.doctype.ury_order.ury_order.make_invoice",post(|headers:HeaderMap,Json(body):Json<Value>|async move{
            employee(&headers);
            assert_eq!(body["customer"],"walk-in");
            assert!(body.get("additionalDiscount").is_none());
            Json(json!({"message":{"status":"Paid"}}))
        }));
    let handle = axum_server::Handle::new();
    let server = tokio::spawn(
        axum_server::from_tcp_rustls(listener, config)
            .unwrap()
            .handle(handle.clone())
            .serve(app.into_make_service()),
    );
    assert_eq!(handle.listening().await, Some(address));
    let client = reqwest::Client::builder()
        .no_proxy()
        .resolve(host, address)
        .add_root_certificate(reqwest::Certificate::from_pem(pem.as_bytes()).unwrap())
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let origin = reqwest::Url::parse(&format!("https://{host}:{}", address.port())).unwrap();
    assert!(
        tuyufood::staff::Employee::login(
            client.clone(),
            origin.clone(),
            format!("https://{host}"),
            "Administrator",
            "fixture"
        )
        .await
        .is_err()
    );
    let session = tuyufood::staff::Employee::login(
        client,
        origin,
        format!("https://{host}"),
        "operator@example.invalid",
        "fixture",
    )
    .await
    .unwrap();
    for (rpc, body, message) in [
        (
            "sync_order",
            json!({"cashier":"spoof","customer":"spoof","items":[{"item":"plate","qty":1,"rate":0.1}]}),
            json!({"name":"fixture-order"}),
        ),
        (
            "make_invoice",
            json!({"invoice":"fixture-order","customer":"spoof","payments":[{"amount":15}],"additionalDiscount":100}),
            json!({"status":"Paid"}),
        ),
    ] {
        let call=serde_json::from_value(json!({"path":format!("/api/method/ury.ury.doctype.ury_order.ury_order.{rpc}"),"method":"POST","body":body})).unwrap();
        let reply = session.perform(call).await.unwrap();
        assert_eq!(reply.status, StatusCode::OK.as_u16());
        assert_eq!(
            serde_json::from_str::<Value>(&reply.body).unwrap()["message"],
            message
        );
    }
    handle.graceful_shutdown(Some(std::time::Duration::from_secs(1)));
    server.await.unwrap().unwrap();
}

/// 在锁定的 Frappe/URY 站点中以分店收银员身份走员工桥接。
pub(super) async fn exercise_native_ury(
    runtime: &tuyufood::Runtime,
    cid: &str,
    host: &str,
    origin: reqwest::Url,
    client: reqwest::Client,
) -> String {
    use serde_json::json;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let password = format!("Aa!{}9", uuid::Uuid::new_v4().simple());
    let settings = json!({"password":password});
    let sites = runtime.data.join(cid).join("bench/sites");
    let resources = runtime.resources.clone();
    let host_name = host.to_owned();
    let guest_token = tokio::task::spawn_blocking(move || {
        let python = resources.join("python");
        let paths = ["frappe", "erpnext", "hrms", "ury"]
            .map(|name| resources.join("bench/apps").join(name));
        let mut subprocess = Command::new(python.join("bin/python3"))
            .args(["-B", "-c", include_str!("seed.py")])
            .current_dir(sites)
            .env("PYTHONPATH", std::env::join_paths(paths).unwrap())
            .env("PYTHONNOUSERSITE", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("TUYU_POSTGRES_ONLY", "1")
            .env("TUYU_FRAPPE_SITE", host_name)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = subprocess.stdin.take().unwrap();
        input.write_all(settings.to_string().as_bytes()).unwrap();
        drop(input);
        let output = subprocess.wait_with_output().unwrap();
        assert!(output.status.success(), "原版餐饮员工夹具准备失败");
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("ONAPP-FIXTURE:"))
            .expect("原版 URY 桌码生成")
            .to_owned()
    })
    .await
    .unwrap();
    let employee = tuyufood::staff::Employee::login(
        client,
        origin,
        format!("https://{host}"),
        "e2e_p0_p1_cashier@example.com",
        &password,
    )
    .await
    .unwrap();
    async fn perform(
        employee: &tuyufood::staff::Employee,
        path: &str,
        method: &str,
        query: Value,
        body: Value,
    ) -> Value {
        let call =
            serde_json::from_value(json!({"path":path,"method":method,"query":query,"body":body}))
                .unwrap();
        let reply = employee.perform(call).await.unwrap();
        assert_eq!(reply.status, 200, "原版餐饮拒绝 {}", path);
        serde_json::from_str::<Value>(&reply.body).unwrap()["message"].clone()
    }
    let profile = perform(
        &employee,
        "/api/method/ury.ury_pos.api.getPosProfile",
        "GET",
        json!({}),
        Value::Null,
    )
    .await;
    assert_eq!(profile["waiter"], "e2e_p0_p1_cashier@example.com");
    let menu = perform(
        &employee,
        "/api/method/ury.ury_pos.api.getRestaurantMenu",
        "GET",
        json!({"order_type":"Take Away"}),
        Value::Null,
    )
    .await;
    assert_eq!(menu["items"][0]["item"], "Onapp fixture product");
    let order=perform(&employee,"/api/method/ury.ury.doctype.ury_order.ury_order.sync_order","POST",json!({}),
        json!({"items":[{"item":"Onapp fixture product","qty":1}],"no_of_pax":1,"order_type":"Delivery",
            "mode_of_payment":"","last_invoice":null,"invoice":null})).await;
    let id = order["name"].as_str().expect("餐饮创建订单后返回原单号");
    let items = perform(
        &employee,
        "/api/method/ury.ury_pos.api.getPosInvoiceItems",
        "GET",
        json!({"invoice":id}),
        Value::Null,
    )
    .await;
    assert_eq!(items[0][0]["qty"].as_f64(), Some(1.0));
    let amount = order["rounded_total"]
        .as_f64()
        .or_else(|| order["grand_total"].as_f64())
        .expect("原版订单金额");
    perform(
        &employee,
        "/api/method/ury.ury.doctype.ury_order.ury_order.make_invoice",
        "POST",
        json!({}),
        json!({"invoice":id,"payments":[{"mode_of_payment":"Cash","amount":amount}]}),
    )
    .await;
    let paid = perform(
        &employee,
        "/api/method/ury.ury_pos.api.getPosInvoice",
        "GET",
        json!({"status":"Recently Paid","limit":"10","limit_start":"0"}),
        Value::Null,
    )
    .await;
    assert!(
        paid["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == id && row["order_type"] == "Delivery")
    );
    guest_token
}
