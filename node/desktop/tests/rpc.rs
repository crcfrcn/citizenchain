//! 验证本机RPC安全地址及创世哈希规范。 / Verify the local RPC security address and Genesis hash specification.

use crate::rpc::build_local_rpc_client;
use crate::rpc::current_rpc_port;
use crate::rpc::local_rpc_http_url;
use crate::rpc::normalize_genesis_hash;

#[test]
fn desktop_rpc_url_uses_own_loopback_identity() {
    crate::tls::prepare_desktop_rpc_tls().unwrap();
    assert_eq!(
        local_rpc_http_url().unwrap(),
        format!("https://127.0.0.1:{}", current_rpc_port())
    );
    assert!(build_local_rpc_client(&[1, 2, 3]).is_err());
}

#[test]
fn normalize_genesis_hash_accepts_valid_hash() {
    let hash = format!("0x{}", "Aa".repeat(32));
    let normalized = normalize_genesis_hash(&hash).unwrap();
    assert_eq!(normalized, format!("0x{}", "aa".repeat(32)));
}

#[test]
fn normalize_genesis_hash_rejects_missing_prefix() {
    let hash = "aa".repeat(32);
    assert!(normalize_genesis_hash(&hash).is_err());
}

#[test]
fn normalize_genesis_hash_rejects_wrong_length() {
    assert!(normalize_genesis_hash("0x1234").is_err());
}

#[test]
fn normalize_genesis_hash_rejects_non_hex() {
    let hash = format!("0x{}zz", "aa".repeat(31));
    assert!(normalize_genesis_hash(&hash).is_err());
}

/// 真实TLS回归使用外部交付的独立端口，不接触正式节点。 / Real TLS regression requires an isolated port and never accesses the live node.
#[test]
#[ignore = "需显式提供非9944的CITIZENCHAIN_RPC_PORT"]
fn rpc_post_url_reuses_session_only_for_exact_local_url() {
    use std::{
        net::TcpListener,
        time::{Duration, Instant},
    };
    crate::tls::prepare_desktop_rpc_tls().unwrap();
    let port = current_rpc_port();
    assert_ne!(port, 9944);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = listener.local_addr().unwrap().port();
    drop(listener);
    let endpoint = |port| sc_rpc_server::RpcEndpoint {
        listen_addr: ([127, 0, 0, 1], port).into(),
        batch_config: jsonrpsee::server::BatchRequestConfig::Unlimited,
        max_connections: 10,
        max_payload_in_mb: 1,
        max_payload_out_mb: 1,
        max_subscriptions_per_connection: 5,
        max_buffer_capacity_per_connection: 16,
        rate_limit: None,
        rate_limit_trust_proxy_headers: false,
        rate_limit_whitelisted_ips: vec![],
        cors: None,
        rpc_methods: sc_rpc_server::RpcMethods::Safe,
        is_optional: false,
        retry_random_port: false,
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut module = jsonrpsee::RpcModule::new(());
    module
        .register_method("system_health", |_, _, _| serde_json::json!({"peers":0}))
        .unwrap();
    let tls = crate::tls::desktop_rpc_tls().unwrap();
    let server = rt.spawn(tls.run(vec![endpoint(port), endpoint(other)], module));
    let request = |url: &str| {
        crate::rpc::rpc_post_url(
            url,
            "system_health",
            serde_json::json!([]),
            Duration::from_secs(2),
            1024,
        )
    };
    let local = local_rpc_http_url().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match request(&local) {
            Ok(value) => {
                assert_eq!(value, serde_json::json!({"peers":0}));
                break;
            }
            Err(error) => {
                assert!(Instant::now() < deadline, "本机会话客户端失败：{error}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    assert!(
        request(&(local.clone() + "/")).is_ok(),
        "标准URL解析后的相同根地址应复用本机客户端"
    );
    // 即使对端持有同一测试证书，异端口/异主机/异路径也不能继承本机会话信任。 / Even the same test certificate must not extend session trust across ports, hosts or paths.
    for url in [
        format!("https://127.0.0.1:{other}"),
        format!("https://localhost:{port}"),
        format!("{local}/other"),
        format!("{local}/?other=1"),
    ] {
        assert!(request(&url).is_err(), "错误继承会话信任：{url}");
    }
    assert!(request(&format!("http://127.0.0.1:{port}")).is_err());
    server.abort();
    rt.block_on(async {
        let _ = server.await;
    });
}
