//! 维护本机RPC端口并生成带固定回环身份的安全地址。 / Maintain the local RPC port and generate a secure address with a fixed loop identity.

use serde_json::Value;
use std::env;
use std::error::Error;
use std::io::Read;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;
use std::time::Instant;

pub(crate) const DEFAULT_LOCAL_RPC_PORT: u16 = 9944;

const LOCAL_RPC_PORT_ENV: &str = "CITIZENCHAIN_RPC_PORT";

const RPC_CONNECT_TIMEOUT_MS: u64 = 2500;

/// 各模块 RPC 请求统一超时，避免分散定义导致不一致。 / The RPC request of each module is uniformly timed out to avoid inconsistency caused by distributed definitions.
pub const RPC_REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

const GENESIS_HASH_TIMEOUT: Duration = Duration::from_secs(3);

const GENESIS_HASH_MAX_BYTES: u64 = 1024;

const RPC_READY_POLL_INTERVAL: Duration = Duration::from_secs(2);

static LOCAL_RPC_HTTP_CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();

static REMOTE_RPC_HTTP_CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();

static RPC_HTTP_CLIENT_INIT_LOCK: Mutex<()> = Mutex::new(());

static CACHED_GENESIS_HASH: OnceLock<Mutex<Option<String>>> = OnceLock::new();

static LOCAL_RPC_PORT: OnceLock<Mutex<u16>> = OnceLock::new();

fn initial_rpc_port() -> u16 {
    match env::var(LOCAL_RPC_PORT_ENV)
        .ok()
        .and_then(|raw| raw.trim().parse::<u16>().ok())
        .filter(|port| *port > 0)
    {
        Some(port) if port != DEFAULT_LOCAL_RPC_PORT => {
            eprintln!(
                "[安全告警] RPC 端口被环境变量 {LOCAL_RPC_PORT_ENV} 覆盖为 {port}（默认 {DEFAULT_LOCAL_RPC_PORT}）"
            );
            port
        }
        Some(port) => port,
        None => DEFAULT_LOCAL_RPC_PORT,
    }
}

/// 独立宿主只能在子进程内绑定一次本机回环入口。证书来自父进程，不能由浏览器指定。
static HOST_RPC: OnceLock<(u16,reqwest::blocking::Client)> = OnceLock::new();

pub fn bind_host_rpc(address:&str, certificate:&[u8])->Result<(),String>{
    let raw=address.strip_prefix("wss://127.0.0.1:").ok_or("宿主必须使用节点回环 WSS 地址")?;
    let number=raw.strip_suffix('/').unwrap_or(raw);
    let port=number.parse::<u16>().map_err(|_|"节点端口无效")?;
    if port==0||port.to_string()!=number||certificate.is_empty()||crate::tls::desktop_rpc_certificate().is_some(){
        return Err("不允许覆盖节点身份".into());
    }
    let client=build_local_rpc_client(certificate)?;
    HOST_RPC.set((port,client)).map_err(|_|"宿主已绑定节点".to_string())
}

pub fn current_rpc_port() -> u16 {
    if let Some((port,_))=HOST_RPC.get(){return *port;}
    let mutex = LOCAL_RPC_PORT.get_or_init(|| Mutex::new(initial_rpc_port()));
    match mutex.lock() {
        Ok(guard) => *guard,
        Err(err) => *err.into_inner(),
    }
}

// 中文注释：桌面端只连接自己启动的回环 HTTPS RPC，端口与服务端共用同一状态。 / Chinese annotation: The desktop terminal only connects to the self-started loop HTTPS RPC, and the port shares the same state with the server.
pub fn local_rpc_http_url() -> Result<String, String> {
    if HOST_RPC.get().is_none(){
        crate::tls::desktop_rpc_certificate().ok_or_else(|| "桌面 RPC 证书尚未准备".to_string())?;
    }
    Ok(format!("https://127.0.0.1:{}", current_rpc_port()))
}

fn secure_rpc_url(value: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(value.trim()).map_err(|_| "RPC HTTPS 地址无效".to_string())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("RPC 只允许完整 HTTPS 地址".to_string());
    }
    Ok(url)
}

fn normalize_genesis_hash(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    let Some(hex_part) = value.strip_prefix("0x") else {
        return Err("chain_getBlockHash(0) 返回值格式无效，应为 0x + 64 位十六进制".to_string());
    };
    if hex_part.len() != 64 || !hex_part.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("chain_getBlockHash(0) 返回值格式无效，应为 0x + 64 位十六进制".to_string());
    }
    Ok(format!("0x{}", hex_part.to_ascii_lowercase()))
}

fn rpc_http_client() -> Result<&'static reqwest::blocking::Client, String> {
    if let Some((_,client))=HOST_RPC.get(){return Ok(client);}
    if let Some(client) = LOCAL_RPC_HTTP_CLIENT.get() {
        return Ok(client);
    }
    let _guard = RPC_HTTP_CLIENT_INIT_LOCK.lock().unwrap_or_else(|err| {
        eprintln!("RPC_HTTP_CLIENT_INIT_LOCK poisoned; continuing with recovered lock");
        err.into_inner()
    });
    if let Some(client) = LOCAL_RPC_HTTP_CLIENT.get() {
        return Ok(client);
    }
    let certificate =
        crate::tls::desktop_rpc_certificate().ok_or_else(|| "桌面 RPC 证书尚未准备".to_string())?;
    let client = build_local_rpc_client(certificate)?;
    let _ = LOCAL_RPC_HTTP_CLIENT.set(client);
    LOCAL_RPC_HTTP_CLIENT
        .get()
        .ok_or_else(|| "create RPC HTTP client failed: unset client".to_string())
}

/// 本机客户端只信任本次会话证书并直接连接回环地址，供真实TLS测试复用。 / The native client only trusts the session certificate and directly connects to the loop address for real TLS test reuse.
pub(crate) fn build_local_rpc_client(
    certificate: &[u8],
) -> Result<reqwest::blocking::Client, String> {
    let trusted = reqwest::Certificate::from_der(certificate)
        .map_err(|error| format!("桌面 RPC 证书无效: {error}"))?;
    reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_millis(RPC_CONNECT_TIMEOUT_MS))
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .tls_certs_only([trusted])
        .pool_max_idle_per_host(8)
        .pool_idle_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("create RPC HTTP client failed: {e}"))
}

/// 公网查询使用系统信任根，不能把仅用于 localhost 的会话证书加入远程客户端。 / The public network query uses the system trust root, and the session certificate that is only used for localhost cannot be added to the remote client.
fn remote_rpc_http_client() -> Result<&'static reqwest::blocking::Client, String> {
    if let Some(client) = REMOTE_RPC_HTTP_CLIENT.get() {
        return Ok(client);
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_millis(RPC_CONNECT_TIMEOUT_MS))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(8)
        .pool_idle_timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| format!("create remote RPC HTTP client failed: {error}"))?;
    let _ = REMOTE_RPC_HTTP_CLIENT.set(client);
    REMOTE_RPC_HTTP_CLIENT
        .get()
        .ok_or_else(|| "create remote RPC HTTP client failed: unset client".into())
}

fn local_rpc_send_error(
    method: &str,
    endpoint: &str,
    error: reqwest::Error,
    record: impl FnOnce(&Value) -> Result<(), String>,
) -> String {
    let mut causes = Vec::new();
    let mut source = error.source();
    while let Some(cause) = source {
        causes.push(cause.to_string());
        source = cause.source();
    }
    let details = serde_json::json!({
        "method": method,
        "endpoint": endpoint,
        "timeout": error.is_timeout(),
        "connect": error.is_connect(),
        "error": error.to_string(),
        "causes": causes,
    });
    if let Err(log_error) = record(&details) {
        log::warn!(target: "local-rpc", "写入本机 RPC 诊断日志失败: {log_error}");
    }
    format!("RPC 请求失败: {error}")
}

pub fn rpc_post(
    method: &str,
    params: Value,
    request_timeout: Duration,
    max_response_bytes: u64,
) -> Result<Value, String> {
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    });
    let client = rpc_http_client()?;
    let rpc_http_url = local_rpc_http_url()?;
    let response = client
        .post(rpc_http_url.as_str())
        .timeout(request_timeout)
        .json(&payload)
        .send()
        .map_err(|error| {
            local_rpc_send_error(
                method,
                &rpc_http_url,
                error,
                crate::security::append_rpc_diagnostic,
            )
        })?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!("RPC HTTP 状态异常: {}", response.status()));
    }
    if let Some(content_length) = response.content_length() {
        if content_length > max_response_bytes {
            return Err(format!(
                "RPC 响应体过大: {} bytes (limit {})",
                content_length, max_response_bytes
            ));
        }
    }

    let mut limited_reader = response.take(max_response_bytes.saturating_add(1));
    let mut body: Vec<u8> = Vec::new();
    limited_reader
        .read_to_end(&mut body)
        .map_err(|e| format!("RPC 读取失败: {e}"))?;
    if body.len() as u64 > max_response_bytes {
        return Err(format!("RPC 响应体超过限制: {} bytes", max_response_bytes));
    }

    let json: Value =
        serde_json::from_slice(&body).map_err(|e| format!("RPC JSON 解析失败: {e}"))?;
    if let Some(err) = json.get("error") {
        return Err(format!("RPC 返回错误: {err}"));
    }
    Ok(json.get("result").cloned().unwrap_or(Value::Null))
}

/// 向指定HTTPS地址发送JSON-RPC；当前本机地址使用会话证书，其它地址使用系统根。 / Send JSON-RPC over HTTPS using session trust for the current local URL and system roots elsewhere.
/// 禁止重定向，保留证书和主机名校验；不扩大本机会话信任范围。 / Retain certificate/hostname checks and prohibit redirects without broadening session trust.
pub fn rpc_post_url(
    url: &str,
    method: &str,
    params: Value,
    request_timeout: Duration,
    max_response_bytes: u64,
) -> Result<Value, String> {
    let url = secure_rpc_url(url)?;
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    });
    // 仅当前完整本机地址复用会话证书客户端；其它地址维持系统根证书。 / Reuse the session-certificate client only for the exact current local URL; other URLs retain system roots.
    let local_url = local_rpc_http_url()
        .ok()
        .and_then(|value| secure_rpc_url(&value).ok());
    let client = if local_url.as_ref() == Some(&url) {
        rpc_http_client()?
    } else {
        remote_rpc_http_client()?
    };
    let response = client
        .post(url.clone())
        .timeout(request_timeout)
        .json(&payload)
        .send()
        .map_err(|e| format!("RPC 请求失败 ({url}): {e}"))?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!("RPC HTTP 状态异常 ({url}): {}", response.status()));
    }
    if let Some(content_length) = response.content_length() {
        if content_length > max_response_bytes {
            return Err(format!(
                "RPC 响应体过大 ({url}): {} bytes (limit {})",
                content_length, max_response_bytes
            ));
        }
    }

    let mut limited_reader = response.take(max_response_bytes.saturating_add(1));
    let mut body: Vec<u8> = Vec::new();
    limited_reader
        .read_to_end(&mut body)
        .map_err(|e| format!("RPC 读取失败 ({url}): {e}"))?;
    if body.len() as u64 > max_response_bytes {
        return Err(format!(
            "RPC 响应体超过限制 ({url}): {} bytes",
            max_response_bytes
        ));
    }

    let json: Value =
        serde_json::from_slice(&body).map_err(|e| format!("RPC JSON 解析失败 ({url}): {e}"))?;
    if let Some(err) = json.get("error") {
        return Err(format!("RPC 返回错误 ({url}): {err}"));
    }
    Ok(json.get("result").cloned().unwrap_or(Value::Null))
}

/// 获取本地 RPC 节点的 genesis hash 并缓存。 / Get the genesis hash of the local RPC node and cache it.
/// 首次连接时从 `chain_getBlockHash(0)` 获取并存储，后续直接返回缓存。 / Obtain and store it from `chain_getBlockHash(0)` when connecting for the first time, and then return directly to the cache.
pub fn cached_genesis_hash() -> Result<String, String> {
    let mutex = CACHED_GENESIS_HASH.get_or_init(|| Mutex::new(None));
    let mut guard = mutex
        .lock()
        .map_err(|_| "genesis hash cache lock poisoned".to_string())?;
    if let Some(ref hash) = *guard {
        return Ok(hash.clone());
    }
    let hash_str = fetch_local_genesis_hash()?;
    *guard = Some(hash_str.clone());
    Ok(hash_str)
}

fn fetch_local_genesis_hash() -> Result<String, String> {
    let hash = rpc_post(
        "chain_getBlockHash",
        Value::Array(vec![Value::Number(0.into())]),
        GENESIS_HASH_TIMEOUT,
        GENESIS_HASH_MAX_BYTES,
    )?;
    let hash_str = hash
        .as_str()
        .ok_or_else(|| "chain_getBlockHash(0) 返回值不是字符串".to_string())?
        .to_string();
    normalize_genesis_hash(&hash_str)
}

/// 校验当前连接的 RPC 节点 genesis hash 是否与首次缓存的一致。 / Check whether the genesis hash of the currently connected RPC node is consistent with the first cache.
/// 如果尚无缓存，首次调用会自动缓存。 / If there is no cache, the first call will be automatically cached.
pub fn verify_genesis_hash() -> Result<(), String> {
    let expected = cached_genesis_hash()?;
    let current = rpc_post(
        "chain_getBlockHash",
        Value::Array(vec![Value::Number(0.into())]),
        GENESIS_HASH_TIMEOUT,
        GENESIS_HASH_MAX_BYTES,
    )?;
    let current_str = current
        .as_str()
        .ok_or_else(|| "chain_getBlockHash(0) 返回值不是字符串".to_string())?;
    let current_str = normalize_genesis_hash(current_str)?;
    if current_str != expected {
        return Err(format!(
            "RPC 节点 genesis hash 不匹配（期望 {expected}，实际 {current_str}），可能连接到了错误的链"
        ));
    }
    Ok(())
}

/// 等待本机链 RPC 真正可用。 / Wait for the local chain RPC to be really available.
///
/// 进程内节点线程存活不等于创世状态已经物化完成;大创世场景下 RPC 端口可能很久 / The survival of the node thread in the process does not mean that the creation state has been materialized; under the creation scenario, the RPC port may take a long time.
/// 才会监听。所有 UI 可用态和 OnState 启动前置检查都以本函数成功读到 / Only then will it be monitored. All UI available states and OnState startup pre-checks are successfully read by this function.
/// `chain_getBlockHash(0)` 为准。 / `chain_getBlockHash(0)` shall prevail.
pub fn wait_for_local_rpc_ready<F>(timeout: Duration, should_continue: F) -> Result<String, String>
where
    F: Fn() -> Result<(), String>,
{
    let started_at = Instant::now();
    loop {
        should_continue()?;
        let last_error = match fetch_local_genesis_hash() {
            Ok(hash) => {
                let mutex = CACHED_GENESIS_HASH.get_or_init(|| Mutex::new(None));
                if let Ok(mut guard) = mutex.lock() {
                    *guard = Some(hash.clone());
                }
                return Ok(hash);
            }
            Err(err) => err,
        };
        if started_at.elapsed() >= timeout {
            return Err(format!(
                "节点 RPC 在 {} 秒内未就绪: {last_error}",
                timeout.as_secs()
            ));
        }
        thread::sleep(RPC_READY_POLL_INTERVAL);
    }
}

/// 节点停止后清除 genesis hash 缓存，以便下次启动时重新校验。 / Clear the genesis hash cache after the node stops, so that it can be checked again the next time it starts.
pub fn clear_genesis_hash_cache() {
    if let Some(mutex) = CACHED_GENESIS_HASH.get() {
        if let Ok(mut guard) = mutex.lock() {
            *guard = None;
        }
    }
}
#[cfg(test)]
#[path = "../tests/rpc.rs"]
mod tests;
