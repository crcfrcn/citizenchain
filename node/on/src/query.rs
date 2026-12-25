//! 节点链连接、最终块状态和主体身份查询。

#[cfg(test)]
include!("../tests/query.rs");

pub mod chain_url {
    //! 链节点连接只使用显式 ONCHAIN_WS_URL 的 WSS 入口；HTTPS 查询从同一地址转换，不回退明文。 / The chain node connection only uses the WSS entrance of the explicit ONCHAIN_WS_URL; HTTPS queries are converted from the same address without returning the plaintext.

    use std::sync::Arc;
    use subxt::backend::rpc::RpcClient;
    use subxt::{OnlineClient, PolkadotConfig};

    #[cfg(feature = "node-passkey")]
    static NODE_RPC: std::sync::Mutex<Option<(String, Vec<u8>)>> = std::sync::Mutex::new(None);

    /// 节点主进程直接交付本机 WSS 地址和证书，不改整个进程的环境变量。
    #[cfg(feature = "node-passkey")]
    pub fn configure_node_rpc(url: String, certificate: Vec<u8>) -> Result<(), String> {
        let parsed = reqwest::Url::parse(&url).map_err(|_| "本机链 RPC 地址无效")?;
        if parsed.scheme() != "wss" || parsed.host_str() != Some("127.0.0.1") || certificate.is_empty() {
            return Err("本机链 RPC 必须使用回环 WSS 与证书".into());
        }
        *NODE_RPC.lock().map_err(|_| "本机链 RPC 设置不可用")? = Some((url, certificate));
        Ok(())
    }

    /// 桌面父进程只交付公开证书DER；生产服务没有此变量，继续验证系统信任链。 / The desktop parent process only delivers the public certificate DER; the production service does not have this variable, and continues to verify the system trust chain.
    fn desktop_rpc_certificate(url: &str) -> Result<Option<Vec<u8>>, String> {
        #[cfg(feature = "node-passkey")]
        if let Some((address, certificate)) = NODE_RPC.lock().map_err(|_| "本机链 RPC 设置不可用")?.as_ref() {
            let mut https = reqwest::Url::parse(address).map_err(|_| "本机链 RPC 地址无效")?;
            https.set_scheme("https").map_err(|_| "本机链 RPC HTTPS 地址无效")?;
            return if address == url || https.as_str() == url { Ok(Some(certificate.clone())) }
                else { Err("本机链 RPC 地址不匹配".into()) };
        }
        let value = match std::env::var("ONCHAIN_LOCAL_RPC_CERTIFICATE") {
            Ok(value) => value,
            Err(std::env::VarError::NotPresent) => return Ok(None),
            Err(_) => return Err("本机链 RPC 公开证书配置无效".into()),
        };
        decode_desktop_rpc_certificate(&value, url).map(Some)
    }

    fn decode_desktop_rpc_certificate(value: &str, url: &str) -> Result<Vec<u8>, String> {
        let parsed = reqwest::Url::parse(url).map_err(|_| "本机链 RPC 地址无效".to_string())?;
        if parsed.host_str() != Some("127.0.0.1") || !matches!(parsed.scheme(), "https" | "wss") {
            return Err("本机链 RPC 证书只允许回环地址".into());
        }
        hex::decode(value).map_err(|_| "本机链 RPC 公开证书无效".into())
    }

    pub fn chain_ws_url() -> Result<String, String> {
        #[cfg(feature = "node-passkey")]
        if let Some((url, _)) = NODE_RPC.lock().map_err(|_| "本机链 RPC 设置不可用")?.as_ref() {
            return Ok(url.clone());
        }
        let value = std::env::var("ONCHAIN_WS_URL").map_err(|_| "ONCHAIN_WS_URL 未配置".to_string())?;
        let url =
            reqwest::Url::parse(value.trim()).map_err(|_| "ONCHAIN_WS_URL WSS 地址无效".to_string())?;
        if url.scheme() != "wss"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err("ONCHAIN_WS_URL 只允许完整 WSS 地址".to_string());
        }
        Ok(url.to_string())
    }

    // 经营工作台只连接父进程指定的回环节点。地址和公开证书在进程内只能绑定一次。
    static LOCAL: std::sync::OnceLock<(String, reqwest::blocking::Client)> = std::sync::OnceLock::new();

    pub fn bind_local(address: &str, certificate: &[u8]) -> Result<(), String> {
        let raw = address.strip_prefix("wss://127.0.0.1:").ok_or("须使用本机回环 WSS")?;
        let number = raw.strip_suffix('/').unwrap_or(raw);
        let port = number.parse::<u16>().map_err(|_| "节点端口错误")?;
        if port == 0 || number != port.to_string() || certificate.is_empty() {
            return Err("节点地址或证书无效".into());
        }
        let trusted = reqwest::Certificate::from_der(certificate).map_err(|_| "节点证书无效")?;
        let client = reqwest::blocking::Client::builder().no_proxy().https_only(true)
            .redirect(reqwest::redirect::Policy::none()).tls_certs_only([trusted])
            .timeout(std::time::Duration::from_secs(15)).build().map_err(|_| "节点证书绑定失败")?;
        LOCAL.set((format!("https://127.0.0.1:{port}/"),client)).map_err(|_|"已绑定本机节点".to_owned())
    }

    /// 仅供阻塞工作线程调用，无证书、重定向及超限响应均拒绝。
    pub fn local_rpc(method: &str, params: serde_json::Value) -> Result<serde_json::Value,String> {
        use std::io::Read;
        let (address,client) = LOCAL.get().ok_or("未绑定本机节点")?;
        let limit = if matches!(method,"chain_getBlock"|"state_getStorage") { 4*1024*1024 } else { 1024*1024 };
        let response = client.post(address).json(&serde_json::json!({
            "id":1,"jsonrpc":"2.0","method":method,"params":params
        })).send().map_err(|_| "本机节点请求失败")?;
        if !response.status().is_success() { return Err("本机节点响应异常".into()); }
        let mut data = Vec::new();
        response.take(limit+1).read_to_end(&mut data).map_err(|_|"节点响应中断")?;
        if data.len() as u64 > limit { return Err("节点响应超限".into()); }
        let value:serde_json::Value = serde_json::from_slice(&data).map_err(|_|"节点响应无效")?;
        if value["id"]!=1 || value["jsonrpc"]!="2.0" || value.get("error").is_some() {
            return Err("本机节点拒绝请求".into());
        }
        value.get("result").cloned().ok_or_else(||"缺少节点结果".into())
    }

    pub(crate) fn chain_http_url() -> Result<String, String> {
        let mut url =
            reqwest::Url::parse(&chain_ws_url()?).map_err(|_| "链 TLS 地址无效".to_string())?;
        url.set_scheme("https")
            .map_err(|_| "链 HTTPS 转换失败".to_string())?;
        Ok(url.to_string())
    }

    // 中文注释：远端使用系统信任根；桌面本机地址只信任父进程交付的公开证书。 / Chinese annotation: The remote end uses the system trust root; the desktop local address only trusts the public certificate delivered by the parent process.
    pub(crate) fn rpc_http_client() -> Result<reqwest::Client, String> {
        build_rpc_http_client(desktop_rpc_certificate(&chain_http_url()?)?)
    }

    fn build_rpc_http_client(certificate: Option<Vec<u8>>) -> Result<reqwest::Client, String> {
        let mut builder = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none());
        if let Some(certificate) = certificate {
            let trusted = reqwest::Certificate::from_der(&certificate)
                .map_err(|_| "本机链 RPC 公开证书无效".to_string())?;
            builder = builder.no_proxy().tls_certs_only([trusted]);
        }
        builder
            .build()
            .map_err(|e| format!("build TLS RPC client failed: {e}"))
    }

    /// 所有链WSS调用共用此入口；桌面连接只信任父进程交付的本次公开证书。 / All chain WSS calls share this entrance; desktop connections only trust this public certificate delivered by the parent process.
    pub async fn rpc_client(ws_url: &str) -> Result<RpcClient, String> {
        let Some(certificate) = desktop_rpc_certificate(ws_url)? else {
            return RpcClient::from_insecure_url(ws_url)
                .await
                .map_err(|error| format!("连接链 WSS 失败: {error}"));
        };
        let client = desktop_websocket_builder(certificate)?
            .build(ws_url)
            .await
            .map_err(|error| format!("连接本机链 WSS 失败: {error}"))?;
        Ok(RpcClient::new(client))
    }

    // jsonrpsee 0.24的此预算包含初次连接；1允许连接原地址，但不进行第二次重定向连接。 / This budget of jsonrpsee 0.24 includes the initial connection; 1 allows the connection to the original address, but does not make the second redirection connection.
    fn desktop_websocket_builder(
        certificate: Vec<u8>,
    ) -> Result<subxt::ext::jsonrpsee::ws_client::WsClientBuilder, String> {
        Ok(subxt::ext::jsonrpsee::ws_client::WsClientBuilder::new()
            .with_custom_cert_store(trusted_websocket_config(certificate)?)
            .max_redirections(1))
    }

    fn trusted_websocket_config(certificate: Vec<u8>) -> Result<rustls::ClientConfig, String> {
        let mut roots = rustls::RootCertStore::empty();
        roots
            .add(rustls::pki_types::CertificateDer::from(certificate))
            .map_err(|_| "本机链 RPC 公开证书无效".to_string())?;
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|error| format!("创建本机链 WSS 信任配置失败: {error}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
        Ok(config)
    }

    pub async fn online_client(ws_url: &str) -> Result<OnlineClient<PolkadotConfig>, String> {
        OnlineClient::<PolkadotConfig>::from_rpc_client(rpc_client(ws_url).await?)
            .await
            .map_err(|error| format!("连接链客户端失败: {error}"))
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        chain_tests!(chain_url);
    }
}

pub mod chain_runtime {
    //! 读取可信公民链Runtime、机构和治理状态，提供强类型链数据适配。 / Read the trusted CitizenChain Runtime, institution and governance status to provide strong type chain data adaptation.

    use codec::{Decode, DecodeAll, Encode};
    use serde::{Deserialize, Serialize};
    use std::{collections::BTreeMap, hash::Hasher, sync::OnceLock};
    use subxt::backend::legacy::LegacyRpcMethods;
    use subxt::{dynamic, OnlineClient, PolkadotConfig};
    use twox_hash::XxHash64;

    use crate::authentication::login::parse_account_id_bytes;

    // 机构操作(登记/创建/治理/自定义账户关闭)统一为「任职管理员使用签名钱包直接冷签一笔普通 extrinsic」, / Institutional operation (registration/creation/governance/custom account closure) is unified as "the administrator uses the signature wallet to directly sign an ordinary extrinsic",
    // 由链端在 origin 处按机构 CID、岗位码和人员CID当前绑定三者鉴权，OnState 后端不签发链上凭证, / The chain end is at origin according to the current binding of the institution CID, job code and personnel CID. The OnState back-end does not issue on-chain certificates.
    // 也不持有任何平台签名钥。 / It does not hold any platform signature key.
    static CHAIN_GENESIS_HASH: OnceLock<[u8; 32]> = OnceLock::new();
    const TRUSTED_PRODUCTION_CHAINS: &[TrustedProductionChain] = &[
        // 正式链创世哈希在这里做源码级白名单绑定；新增正式链时只允许在此处追加。 / The official chain creation hash does the source code-level whitelist binding here; when adding the official chain, it is only allowed to be added here.
        // TrustedProductionChain { name: "mainnet", genesis_hash_hex: "0x<正式链创世哈希>" }, / TrustedProductionChain { name: "mainnet", genesis_hash_hex: "0x<official chain creation hash>" },
    ];

    #[derive(Debug, Clone, Copy)]
    struct TrustedProductionChain {
        name: &'static str,
        genesis_hash_hex: &'static str,
    }

    fn is_production_mode() -> bool {
        std::env::var("ONSTATE_ENV")
            .ok()
            .map(|v| v.eq_ignore_ascii_case("prod") || v.eq_ignore_ascii_case("production"))
            .unwrap_or(false)
    }

    pub fn normalize_account_id(account_id: &str) -> Option<String> {
        crate::crypto::pubkey::normalize_account_id(account_id)
    }

    /// 返回已经通过启动校验缓存的链创世哈希。 / Return the chain creation hash that has passed the activation verification cache.
    pub(crate) fn cached_chain_genesis_hash_hex() -> Option<String> {
        CHAIN_GENESIS_HASH
            .get()
            .map(|hash| format!("0x{}", hex::encode(hash)))
    }

    fn trusted_production_chain_by_hash(
        hash: &[u8; 32],
    ) -> Result<Option<TrustedProductionChain>, String> {
        for chain in TRUSTED_PRODUCTION_CHAINS {
            let parsed = parse_hex_hash32(chain.genesis_hash_hex).map_err(|_| {
                format!(
                    "trusted production chain `{}` has invalid genesis hash literal",
                    chain.name
                )
            })?;
            if &parsed == hash {
                return Ok(Some(*chain));
            }
        }
        Ok(None)
    }

    async fn fetch_chain_genesis_hash_from_rpc() -> Result<[u8; 32], String> {
        if let Ok(http_url) = super::chain_url::chain_http_url() {
            return fetch_chain_genesis_hash_via_http(http_url.as_str()).await;
        }
        let ws_url = super::chain_url::chain_ws_url()?;
        fetch_chain_genesis_hash_via_ws(ws_url.as_str()).await
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ChainGetBlockHashResponse {
        result: Option<String>,
        error: Option<serde_json::Value>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ChainRpcValueResponse {
        id: u64,
        result: Option<serde_json::Value>,
        error: Option<serde_json::Value>,
    }

    #[derive(Debug, Clone)]
    pub(crate) struct ChainFinalizedAnchor {
        pub(crate) block_hash: String,
        pub(crate) block_number: i64,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ChainHeaderResponse {
        result: Option<ChainHeader>,
        error: Option<serde_json::Value>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ChainHeader {
        number: String,
    }

    async fn fetch_chain_genesis_hash_via_http(http_url: &str) -> Result<[u8; 32], String> {
        let client = super::chain_url::rpc_http_client()?;
        let response = client
            .post(http_url)
            .json(&serde_json::json!({
                "id": 1,
                "jsonrpc": "2.0",
                "method": "chain_getBlockHash",
                "params": [0]
            }))
            .send()
            .await
            .map_err(|e| format!("connect chain http rpc for genesis hash failed: {e}"))?;
        let status = response.status();
        let payload: ChainGetBlockHashResponse = response
            .json()
            .await
            .map_err(|e| format!("decode chain http rpc genesis hash response failed: {e}"))?;
        if !status.is_success() {
            return Err(format!("chain http rpc returned status {status}"));
        }
        if let Some(error) = payload.error {
            return Err(format!("chain http rpc returned error: {error}"));
        }
        let Some(hash_hex) = payload.result else {
            return Err("chain http rpc missing result for genesis hash".to_string());
        };
        parse_hex_hash32(hash_hex.as_str())
    }

    async fn fetch_chain_genesis_hash_via_ws(ws_url: &str) -> Result<[u8; 32], String> {
        let client = super::chain_url::online_client(ws_url)
            .await
            .map_err(|e| format!("connect chain websocket for genesis hash failed: {e}"))?;
        Ok(client.genesis_hash().0)
    }

    async fn fetch_finalized_head_via_http(
        client: &reqwest::Client,
        http_url: &str,
    ) -> Result<String, String> {
        let response = client
            .post(http_url)
            .json(&serde_json::json!({
                "id": 1,
                "jsonrpc": "2.0",
                "method": "chain_getFinalizedHead",
                "params": []
            }))
            .send()
            .await
            .map_err(|e| format!("connect chain http rpc for finalized head failed: {e}"))?;
        let status = response.status();
        let payload: ChainGetBlockHashResponse = response
            .json()
            .await
            .map_err(|e| format!("decode chain http rpc finalized head response failed: {e}"))?;
        if !status.is_success() {
            return Err(format!("chain http rpc returned status {status}"));
        }
        if let Some(error) = payload.error {
            return Err(format!("chain http rpc returned error: {error}"));
        }
        payload
            .result
            .ok_or_else(|| "chain http rpc missing finalized head result".to_string())
    }

    async fn fetch_header_via_http(
        client: &reqwest::Client,
        http_url: &str,
        block_hash: &str,
    ) -> Result<ChainHeader, String> {
        let response = client
            .post(http_url)
            .json(&serde_json::json!({
                "id": 1,
                "jsonrpc": "2.0",
                "method": "chain_getHeader",
                "params": [block_hash]
            }))
            .send()
            .await
            .map_err(|e| format!("connect chain http rpc for header failed: {e}"))?;
        let status = response.status();
        let payload: ChainHeaderResponse = response
            .json()
            .await
            .map_err(|e| format!("decode chain http rpc header response failed: {e}"))?;
        if !status.is_success() {
            return Err(format!("chain http rpc returned status {status}"));
        }
        if let Some(error) = payload.error {
            return Err(format!("chain http rpc returned error: {error}"));
        }
        payload
            .result
            .ok_or_else(|| "chain http rpc missing header result".to_string())
    }

    fn parse_header_number(raw: &str) -> Result<i64, String> {
        let hex = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .ok_or_else(|| "chain header number must be hex".to_string())?;
        i64::from_str_radix(hex, 16).map_err(|e| format!("parse chain header number failed: {e}"))
    }

    /// 读取当前 finalized head 作为链投影版本锚点。 / Read the current finalized head as the anchor point of the chain projection version.
    pub(crate) async fn fetch_finalized_anchor() -> Result<ChainFinalizedAnchor, String> {
        let http_url = super::chain_url::chain_http_url()?;
        let client = super::chain_url::rpc_http_client()?;
        let block_hash = fetch_finalized_head_via_http(&client, http_url.as_str()).await?;
        let header = fetch_header_via_http(&client, http_url.as_str(), block_hash.as_str()).await?;
        let block_number = parse_header_number(header.number.as_str())?;
        Ok(ChainFinalizedAnchor {
            block_hash,
            block_number,
        })
    }

    fn twox_128(input: &[u8]) -> [u8; 16] {
        let mut h0 = XxHash64::with_seed(0);
        h0.write(input);
        let r0 = h0.finish();

        let mut h1 = XxHash64::with_seed(1);
        h1.write(input);
        let r1 = h1.finish();

        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&r0.to_le_bytes());
        out[8..].copy_from_slice(&r1.to_le_bytes());
        out
    }

    fn system_account_storage_key(account_id: &[u8; 32]) -> String {
        let pallet_hash = twox_128(b"System");
        let storage_hash = twox_128(b"Account");
        let account_hash = sp_crypto_hashing::blake2_128(account_id);
        let mut key = Vec::with_capacity(16 + 16 + 16 + 32);
        key.extend_from_slice(&pallet_hash);
        key.extend_from_slice(&storage_hash);
        key.extend_from_slice(&account_hash);
        key.extend_from_slice(account_id);
        format!("0x{}", hex::encode(key))
    }

    fn decode_account_free_balance_fen(storage_hex: &str) -> Result<Option<String>, String> {
        let clean = storage_hex
            .strip_prefix("0x")
            .or_else(|| storage_hex.strip_prefix("0X"))
            .unwrap_or(storage_hex);
        let data = hex::decode(clean).map_err(|e| format!("decode System.Account hex failed: {e}"))?;
        if data.len() < 32 {
            return Ok(None);
        }
        // System.Account AccountInfo 前 16 字节为 nonce/consumers/providers/sufficients, / System.Account AccountInfo The first 16 bytes are nonce/consumers/providers/sufficients,
        // AccountData.free 是随后 16 字节 little-endian u128,单位为分。 / AccountData.free is the subsequent 16-byte little-endian u128, and the unit is points.
        let mut free = [0_u8; 16];
        free.copy_from_slice(&data[16..32]);
        Ok(Some(u128::from_le_bytes(free).to_string()))
    }

    /// 批量读取账户 finalized free 余额，返回 key 为规范 `account_id`。 / Read the account finalized free balance in bulk, and return the key to standardize `account_id`.
    ///
    /// 管理员卡片只展示链上真实余额;查询失败或账户不存在时返回 None, / The administrator card only shows the real balance on the chain; when the query fails or the account does not exist, it returns None,
    /// 由 UI 保留“余额”标签但不渲染余额值。0 余额是有效值,必须返回 Some("0")。 / The UI keeps the "balance" label but does not render the balance value. 0 balance is a valid value and must return Some("0").
    pub async fn fetch_account_balances_onchain(
        account_ids: &[String],
    ) -> Result<BTreeMap<String, Option<String>>, String> {
        let mut result = BTreeMap::new();
        let mut unique_accounts: BTreeMap<String, [u8; 32]> = BTreeMap::new();
        for account_id in account_ids {
            let Some(account_id) = normalize_account_id(account_id) else {
                continue;
            };
            result.entry(account_id.clone()).or_insert(None);
            if let Some(account_bytes) = parse_account_id_bytes(&account_id) {
                unique_accounts.insert(account_id, account_bytes);
            }
        }
        if unique_accounts.is_empty() {
            return Ok(result);
        }

        let http_url = super::chain_url::chain_http_url()?;
        let client = super::chain_url::rpc_http_client()?;
        let finalized_hash = fetch_finalized_head_via_http(&client, http_url.as_str()).await?;
        let mut id_to_account = BTreeMap::new();
        let requests = unique_accounts
            .iter()
            .enumerate()
            .map(|(index, (account_key, account_id))| {
                let id = (index + 1) as u64;
                id_to_account.insert(id, account_key.clone());
                serde_json::json!({
                    "id": id,
                    "jsonrpc": "2.0",
                    "method": "state_getStorage",
                    "params": [system_account_storage_key(account_id), finalized_hash.clone()]
                })
            })
            .collect::<Vec<_>>();
        let response = client
            .post(http_url.as_str())
            .json(&requests)
            .send()
            .await
            .map_err(|e| format!("connect chain http rpc for account balances failed: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("chain http rpc returned status {status}"));
        }
        let payload = response
            .json::<Vec<ChainRpcValueResponse>>()
            .await
            .map_err(|e| format!("decode chain http rpc account balance response failed: {e}"))?;

        for item in payload {
            let Some(account_id) = id_to_account.get(&item.id) else {
                continue;
            };
            if item.error.is_some() {
                result.insert(account_id.clone(), None);
                continue;
            }
            let balance = match item.result {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(storage_hex)) => {
                    decode_account_free_balance_fen(storage_hex.as_str()).unwrap_or(None)
                }
                Some(_) => None,
            };
            result.insert(account_id.clone(), balance);
        }
        Ok(result)
    }

    /// 启动时从区块链 RPC 获取创世哈希并缓存。 / Get the creation hash from the blockchain RPC and cache it at startup.
    /// 调用一次后，之后的 resolve_chain_genesis_hash() 直接返回缓存值。 / After calling once, the subsequent resolve_chain_genesis_hash() directly returns the cache value.
    pub(crate) async fn init_genesis_hash_from_chain() -> Result<(), String> {
        if CHAIN_GENESIS_HASH.get().is_some() {
            return Ok(());
        }
        if is_production_mode() {
            if TRUSTED_PRODUCTION_CHAINS.is_empty() {
                return Err(
                    "production trusted chain whitelist is empty: add chain genesis hashes to TRUSTED_PRODUCTION_CHAINS"
                        .to_string(),
                );
            }
            let hash_bytes = fetch_chain_genesis_hash_from_rpc().await?;
            let Some(chain) = trusted_production_chain_by_hash(&hash_bytes)? else {
                return Err(format!(
                    "connected chain genesis hash 0x{} is not in TRUSTED_PRODUCTION_CHAINS",
                    hex::encode(hash_bytes)
                ));
            };
            let _ = CHAIN_GENESIS_HASH.set(hash_bytes);
            tracing::info!(
                trusted_chain = chain.name,
                genesis_hash = %format!("0x{}", hex::encode(hash_bytes)),
                "validated production chain genesis hash from RPC"
            );
            return Ok(());
        }

        // 开发环境允许本地显式覆盖，否则启动时自动从链上获取。 / The development environment allows local explicit overwriting, otherwise it will be automatically obtained from the chain at startup.
        if let Ok(raw) = std::env::var("ONCHAIN_GENESIS_HASH") {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let parsed = parse_hex_hash32(trimmed)
                    .map_err(|_| "ONCHAIN_GENESIS_HASH must be 32-byte hex".to_string())?;
                let _ = CHAIN_GENESIS_HASH.set(parsed);
                tracing::info!(
                    genesis_hash = %format!("0x{}", hex::encode(parsed)),
                    "loaded development genesis hash from environment"
                );
                return Ok(());
            }
        }
        let hash_bytes = fetch_chain_genesis_hash_from_rpc().await?;
        let _ = CHAIN_GENESIS_HASH.set(hash_bytes);
        tracing::info!(
            genesis_hash = %format!("0x{}", hex::encode(hash_bytes)),
            "fetched development chain genesis hash from RPC"
        );
        Ok(())
    }

    fn parse_hex_hash32(raw: &str) -> Result<[u8; 32], String> {
        let trimmed = raw.trim();
        let no_prefix = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        if no_prefix.len() != 64 || !no_prefix.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("invalid hash hex".to_string());
        }
        let bytes = hex::decode(no_prefix).map_err(|_| "invalid hash hex".to_string())?;
        let arr: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| "invalid hash length".to_string())?;
        Ok(arr)
    }

    // 链上管理员集合读取(去中心化鉴权) / On-chain administrator collection reading (decentralized authentication)
    //
    const FRG_CODE: [u8; 4] = *b"FRG\0";
    pub(crate) const PERSONAL_MULTISIG_LOGIN_UNSUPPORTED: &str =
        "personal multisig is not supported by OnState";

    /// 授权查询的所有数据均固定在同一个最终块。 / All the data of the authorized query is fixed in the same final block.
    pub struct FinalizedChainView {
        pub(crate) rpc: LegacyRpcMethods<PolkadotConfig>,
        pub(crate) client: OnlineClient<PolkadotConfig>,
        pub(crate) block_hash: subxt::utils::H256,
        pub(crate) block_number: u32,
    }

    /// 固定区块的存储与实际执行元数据必须同行，禁止用候选模块名定位运行链。 / The storage of the fixed block must be accompanied by the actual execution metadata, and it is forbidden to locate the running chain with the candidate module name.
    pub struct ChainStorage {
        storage: subxt::storage::Storage<PolkadotConfig, OnlineClient<PolkadotConfig>>,
        metadata: subxt::Metadata,
    }
    impl ChainStorage {
        pub(crate) fn new(client: &OnlineClient<PolkadotConfig>, hash: subxt::utils::H256) -> Self {
            Self { storage: client.storage().at(hash), metadata: client.metadata() }
        }
        pub(crate) fn pallet_name(&self, index: u8) -> Result<String, String> {
            runtime_pallet_name(&self.metadata, index)
        }
    }
    impl std::ops::Deref for ChainStorage {
        type Target = subxt::storage::Storage<PolkadotConfig, OnlineClient<PolkadotConfig>>;
        fn deref(&self) -> &Self::Target { &self.storage }
    }

    /// 模块编号是链调用合同；名称只从本次执行元数据获取，缺失时明确失败。 / The module number is the chain call contract; the name is only obtained from the metadata of this execution, and it is a clear failure when it is missing.
    fn runtime_pallet_name(metadata: &subxt::Metadata, index: u8) -> Result<String, String> {
        metadata.pallet_by_index(index).map(|pallet| pallet.name().to_owned())
            .ok_or_else(|| format!("runtime metadata missing pallet index {index}"))
    }

    /// 状态由父块上的Runtime执行产生，升级块不能提前使用新Runtime的物理命名空间。 / The status is generated by the Runtime execution on the parent block, and the upgrade block cannot use the physical namespace of the new Runtime in advance.
    pub(crate) async fn pin_state_metadata(
        client: &OnlineClient<PolkadotConfig>,
        rpc: &LegacyRpcMethods<PolkadotConfig>,
        hash: subxt::utils::H256,
    ) -> Result<(), String> {
        let header = rpc.chain_get_header(Some(hash)).await.map_err(|e| e.to_string())?
            .ok_or("state header missing")?;
        let writer = if header.number == 0 { hash } else { header.parent_hash };
        let bytes = rpc.state_get_metadata(Some(writer)).await.map_err(|e| e.to_string())?.into_raw();
        let mut input = bytes.as_slice();
        let metadata = subxt::Metadata::decode(&mut input).map_err(|e| e.to_string())?;
        if !input.is_empty() { return Err("runtime metadata has trailing bytes".into()); }
        client.set_metadata(metadata);
        Ok(())
    }

    impl FinalizedChainView {
        pub async fn connect() -> Result<Self, String> {
            Self::connect_at(None).await
        }

        pub(crate) async fn connect_at(block_hash: Option<[u8; 32]>) -> Result<Self, String> {
            let ws_url = super::chain_url::chain_ws_url()?;
            let rpc_client = super::chain_url::rpc_client(ws_url.as_str())
                .await
                .map_err(|e| format!("connect chain rpc for finalized admin view failed: {e}"))?;
            let rpc = LegacyRpcMethods::<PolkadotConfig>::new(rpc_client.clone());
            let client = OnlineClient::<PolkadotConfig>::from_rpc_client(rpc_client)
                .await
                .map_err(|e| format!("connect chain client for finalized admin view failed: {e}"))?;
            let block_hash = match block_hash {
                Some(hash) => subxt::utils::H256(hash),
                None => rpc
                    .chain_get_finalized_head()
                    .await
                    .map_err(|e| format!("fetch finalized head for admin view failed: {e}"))?,
            };
            let block_number = rpc
                .chain_get_header(Some(block_hash))
                .await
                .map_err(|e| format!("fetch finalized header for admin view failed: {e}"))?
                .ok_or_else(|| "finalized header for admin view is missing".to_string())?
                .number;
            pin_state_metadata(&client, &rpc, block_hash).await?;
            Ok(Self {
                rpc,
                client,
                block_hash,
                block_number,
            })
        }

        /// 只读查询固定到当前授权使用的最终块。
        pub async fn raw_storage(&self, key: &[u8]) -> Result<Option<Vec<u8>>, String> {
            self.rpc.state_get_storage(key, Some(self.block_hash)).await.map_err(|error| error.to_string())
        }

        pub fn block_height(&self) -> u32 {
            self.block_number
        }

        pub fn hash(&self) -> [u8; 32] {
            self.block_hash.0
        }

        pub fn genesis(&self) -> [u8; 32] {
            self.client.genesis_hash().0
        }

        pub fn metadata(&self) -> subxt::Metadata {
            self.client.metadata()
        }

        /// Resolve a canonical historical block under this verified finalized head.
        pub async fn at_height(&self, height: u32) -> Result<Self, String> {
            if height > self.block_number {
                return Err("requested block is not finalized".into());
            }
            let hash = self.rpc.chain_get_block_hash(Some(height.into())).await
                .map_err(|e| e.to_string())?.ok_or("finalized block unavailable")?;
            let view = Self::connect_at(Some(hash.0)).await?;
            if view.genesis() != self.genesis() || view.block_height() != height {
                return Err("finalized history does not match the selected chain".into());
            }
            Ok(view)
        }

        /// 区块体使用同一最终块视图固定的父块执行元数据。
        pub async fn extrinsics(&self) -> Result<subxt::blocks::Extrinsics<PolkadotConfig, OnlineClient<PolkadotConfig>>, String> {
            self.client.blocks().at(self.block_hash).await.map_err(|error| error.to_string())?
                .extrinsics().await.map_err(|error| error.to_string())
        }

        pub async fn events(&self) -> Result<subxt::events::Events<PolkadotConfig>, String> {
            self.client.events().at(self.block_hash).await.map_err(|e| e.to_string())
        }

            pub fn storage(&self) -> ChainStorage {
            ChainStorage::new(&self.client, self.block_hash)
        }

        /// 岗位任期按同一 finalized 区块的链时间判定，禁止使用 OnState 主机本地时钟。 / The term of office is determined according to the chain time of the same finalized block, and the use of OnState host local clock is prohibited.
        pub(crate) async fn current_day(&self) -> Result<u32, String> {
            let value = self
                .storage()
                .fetch(&dynamic::storage("Timestamp", "Now", Vec::new()))
                .await
                .map_err(|e| format!("fetch finalized Timestamp.Now for admin view failed: {e}"))?;
            let millis = match value {
                Some(value) => {
                    let mut encoded = value.encoded();
                    let millis = u64::decode(&mut encoded)
                        .map_err(|e| format!("decode finalized Timestamp.Now failed: {e}"))?;
                    if !encoded.is_empty() {
                        return Err("finalized Timestamp.Now has trailing bytes".to_string());
                    }
                    millis
                }
                None if self.block_number == 0 => 0,
                None => return Err("finalized Timestamp.Now missing outside genesis".to_string()),
            };
            u32::try_from(millis / 86_400_000)
                .map_err(|_| "finalized chain day is outside u32 range".to_string())
        }
    }

    /// 实体的真实存储命名空间，不是独立钱包或人员名单。 / The real storage namespace of the entity is not an independent wallet or a list of people.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum EntityPallet {
        Public,
        Private,
    }
    impl EntityPallet {
        pub(crate) fn pallet_name(self, metadata: &subxt::Metadata) -> Result<String, String> {
            runtime_pallet_name(metadata, match self { Self::Public => 30, Self::Private => 31 })
        }
        pub(crate) fn module_tag(self) -> &'static [u8] {
            match self {
                Self::Public => b"pub-mgmt",
                Self::Private => b"pri-mgmt",
            }
        }
    }
    pub struct NodeInstitutionIdentity {
        pub entity_pallets: Vec<EntityPallet>,
        pub cid_number: String,
    }
    #[derive(Debug, Clone)]
    pub(crate) struct ActiveMembership {
        pub(crate) short_name: String,
        pub(crate) owner: EntityPallet,
        pub(crate) institution_code: [u8; 4],
        pub(crate) cid_number: String,
        pub(crate) person_cid: String,
        pub(crate) role_code: String,
        pub(crate) role_name: String,
        pub(crate) town_code: Vec<u8>,
    }
    impl ActiveMembership {
        pub(crate) fn permits_module(&self, catalog: &crate::modules::ModuleCatalog, module: Option<&str>) -> bool {
            module.is_none_or(|id| {
                !id.is_empty() && self.owner == EntityPallet::Public
                    && catalog.workspace_ids(&institution_code_label(&self.institution_code)).iter().any(|item| item == id)
            })
        }

        pub(crate) fn matches_login_audience(&self, audience: Option<crate::ApplicationAudience>) -> bool {
            matches!(
                (self.owner, audience),
                (EntityPallet::Public, None)
                    | (EntityPallet::Private, Some(crate::ApplicationAudience::Private))
            )
        }

        pub fn candidate_id(&self) -> String {
            format!("{}:{}", self.cid_number, self.role_code)
        }
    }
    fn console_entity_pallets(code: &[u8; 4]) -> Result<Vec<EntityPallet>, String> {
        use genesis::cid::code::*;
        if let Some(reason) = console_login_block_reason(code) {
            return Err(reason.into());
        }
        if is_fixed_governance_code(code) || is_public_legal_code(code) {
            Ok(vec![EntityPallet::Public])
        } else if is_private_legal_code(code) {
            Ok(vec![EntityPallet::Private])
        } else if is_unincorporated_code(code) {
            Ok(vec![EntityPallet::Public, EntityPallet::Private])
        } else {
            Err("unsupported institution code".into())
        }
    }

    fn console_login_block_reason(code: &[u8; 4]) -> Option<&'static str> {
        use genesis::cid::code::is_personal_code;

        if is_personal_code(code) {
            return Some(PERSONAL_MULTISIG_LOGIN_UNSUPPORTED);
        }
        None
    }

    pub fn identity_from_binding_parts(
        institution_code: &str,
        institution_cid_number: Option<&str>,
    ) -> Result<NodeInstitutionIdentity, String> {
        let code = genesis::cid::code::institution_code_from_str(institution_code)
            .ok_or_else(|| "binding institution_code is invalid".to_string())?;
        let entity_pallets = console_entity_pallets(&code)?;
        let cid_number = institution_cid_number
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .ok_or_else(|| "binding institution_cid_number is required".to_string())?;
        if genesis::cid::code::institution_code_from_cid_number(&cid_number) != Some(code) {
            return Err("binding institution_cid_number does not match institution_code".to_string());
        }
        Ok(NodeInstitutionIdentity {
            entity_pallets,
            cid_number,
        })
    }

    /// 机构码字节转 3/4 字符文本(供会话/DTO 存储)。 / Organization code byte to 3/4 character text (for session/DTO storage).
    pub(crate) fn institution_code_label(code: &[u8; 4]) -> String {
        genesis::cid::code::institution_code_text(code)
            .unwrap_or("")
            .to_string()
    }

    /// 机构码行政层级标签(NATIONAL/PROVINCE/CITY/TOWN);私权法人/非法人无层级返回 None。 / Agency code administrative hierarchy label (NATIONAL/PROVINCE/CITY/TOWN); private legal person/unincorporated person no hierarchy return None.
    pub(crate) fn admin_level_label(code: &[u8; 4]) -> Option<String> {
        use genesis::cid::code::AdminLevel;
        genesis::cid::code::admin_level(code).map(|level| {
            match level {
                AdminLevel::National => "NATIONAL",
                AdminLevel::Province => "PROVINCE",
                AdminLevel::City => "CITY",
                AdminLevel::Town => "TOWN",
            }
            .to_string()
        })
    }

    /// 由机构码文本派生行政层级标签(供 DTO 构造)。无法解析或无层级返回 None。 / Administrative hierarchical labels derived from the institution code text (for DTO construction). Unable to parse or return None without hierarchy.
    pub(crate) fn admin_level_label_for(institution_code: &str) -> Option<String> {
        let bytes = genesis::cid::code::institution_code_from_str(institution_code)?;
        admin_level_label(&bytes)
    }

    /// Tier1 创世注册局机构码(本期 = 联邦注册局)。控制台注册局码单源,谓词与 SQL bind 共用, / Tier1 Genesis Registry Agency Code (current issue = Federal Registry). Console registration code single source, predicate shared with SQL bind,
    /// 取代散落各处的 `"FRG"` 字面(谓词单点除外)。 / Replace the ""FRG"" letter scattered everywhere (except for the single point of the predicate).
    pub const TIER1_REGISTRY_CODE: &str = "FRG";

    /// Tier2 下级注册局机构码(本期 = 市注册局),由 Tier1 供给。控制台注册局码单源, / Tier2 subordinate registry code (current period = municipal registry), provided by Tier1. Console registration code single source,
    /// 取代散落各处的 `"CREG"` 字面。 / Replace the word "CREG" scattered everywhere.
    pub(crate) const TIER2_REGISTRY_CODE: &str = "CREG";

    /// 控制台注册局分层单点谓词:Tier1 = 创世注册局(本期 = 联邦注册局 FRG)。 / Console registry hierarchical single-point predicate: Tier1 = Genesis Registry (this period = Federal Registry FRG).
    ///
    /// 取代散落各处的 `institution_code == "FRG"` 字面。FRG 的 `admin_level` 虽为 / Replace the scattered `institution_code == "FRG"` literal. Although the `admin_level` of FRG is
    /// `National`(链端铁律不可改),但其管理员按省分区(每节点单省),故控制台据此谓词 / `National` (the iron rule of the chain end cannot be changed), but its administrator is divided according to the province (each node is a single province), so the console is based on this predicate
    /// 单点矫正为省级分层 / 治理边界,而非全国。 / Single-point correction is a provincial stratification/governance boundary, not the whole country.
    pub fn is_tier1_registry(institution_code: &str) -> bool {
        institution_code == TIER1_REGISTRY_CODE
    }

    /// 控制台注册局分层单点谓词:Tier2 = 下级注册局(本期 = 市注册局 CREG),由 Tier1 供给。 / Console registry hierarchical single-point predicate: Tier2 = subordinate registry (this period = municipal registry CREG), supplied by Tier1.
    ///
    /// 取代散落各处的 `institution_code == "CREG"` 字面。 / Replace the literal `institution_code == "CREG"` scattered everywhere.
    pub fn is_subordinate_registry(institution_code: &str) -> bool {
        institution_code == TIER2_REGISTRY_CODE
    }

    /// 省名 → 链上省码([u8;2]),单源 `genesis::cid::code::PROVINCE_CODE_INFOS`。 / Province name → on-chain province code ([u8;2]), single source `genesis::cid::code::PROVINCE_CODE_INFOS`.
    ///
    /// 此为链上 `ProvinceCode`(FRG 省级组 storage 键),与 china.sqlite 行政区编码 / This is the on-chain `ProvinceCode` (FRG provincial group storage key), and china.sqlite administrative code
    /// (`crate::cid::china::province_code_by_name`)是两套不同口径,勿混用。 / (`crate::cid::china::province_code_by_name`) are two sets of different calibers, do not mix them.
    pub fn chain_province_code_by_name(province_name: &str) -> Option<[u8; 2]> {
        let trimmed = province_name.trim();
        genesis::cid::code::PROVINCE_CODE_INFOS
            .iter()
            .find(|info| info.province_name == trimmed)
            .map(|info| info.province_code)
    }

    /// 解出 `Blake2_128Concat<CidNumber>` storage key 中的 CID。 / Solve the CID in `Blake2_128Concat<CidNumber>` storage key.
    pub struct OnChainInstitution {
        pub full_name: Vec<u8>,
        pub short_name: Vec<u8>,
        pub full_name_zh: Vec<u8>,
        pub short_name_zh: Vec<u8>,
        pub full_name_en: Vec<u8>,
        pub short_name_en: Vec<u8>,
        pub town_code: Vec<u8>,
        pub legal_representative: Option<OnChainLegalRepresentative>,
        pub institution_code: [u8; 4],
    }

    /// 链上法定代表人公开信息；人的姓名字段全仓只使用姓、名。 / The legal representative on the chain discloses information; only the surname and first name are used in the person's name field.
    pub struct OnChainLegalRepresentative {
        pub family_name: Vec<u8>,
        pub given_name: Vec<u8>,
        pub cid_number: Vec<u8>,
        pub account_id: Option<[u8; 32]>,
    }

    /// 链上公权机构账户投影。真源为 `PublicEntity::InstitutionAccounts`。 / Projection of the account of the public authority on the chain. The real source is `PublicEntity::InstitutionAccounts`.
    pub struct OnChainInstitutionAccount {
        pub cid_number: Vec<u8>,
        pub account_name: Vec<u8>,
        pub account_id: [u8; 32],
    }

    /// 与 publicentity `InstitutionInfo` 字段序一致的最小解码结构。 / The minimum decoding structure consistent with the publicentity `InstitutionInfo` field order.
    #[derive(codec::Decode)]
    struct RawInstitutionInfo {
        full_name: Vec<u8>,
        short_name: Vec<u8>,
        full_name_zh: Vec<u8>,
        short_name_zh: Vec<u8>,
        full_name_en: Vec<u8>,
        short_name_en: Vec<u8>,
        town_code: Vec<u8>,
        legal_representative: Option<RawLegalRepresentative>,
        institution_code: [u8; 4],
        _created_at: u32,
    }

    type RawLegalRepresentative = entitybase::LegalRepresentative<Vec<u8>, Vec<u8>>;
    async fn project_legal_representative(
        storage: &ChainStorage,
        value: Option<RawLegalRepresentative>,
    ) -> Result<Option<OnChainLegalRepresentative>, String> {
        let Some(value) = value else { return Ok(None) };
        let person =
            std::str::from_utf8(&value.person_cid).map_err(|_| "invalid representative person CID")?;
        let account_id = crate::chain_identity::read_active_cid_account_id_at(storage, person).await?;
        Ok(Some(OnChainLegalRepresentative {
            family_name: value.family_name,
            given_name: value.given_name,
            cid_number: value.person_cid,
            account_id,
        }))
    }

    /// 与 publicentity `InstitutionAccountInfo<AccountId, Balance, BlockNumber>` 字段序一致。 / Consistent with the field order of publicentity `InstitutionAccountInfo<AccountId, Balance, BlockNumber>`.
    #[derive(codec::Decode)]
    struct RawInstitutionAccountInfo {
        address: [u8; 32],
        _initial_balance: u128,
        _created_at: u32,
    }

    /// 按唯一 CID 读取链上机构；依次查询公权、私权两个实体命名空间，禁止本地猜测归属。 / Read the institution on the chain according to the unique CID; query the two entity namespaces of public rights and private rights in turn, and prohibit local speculation of attribution.
    pub async fn institution_lookup(cid_number: &str) -> Result<Option<OnChainInstitution>, String> {
        institution_lookup_at(cid_number, None).await
    }

    pub async fn institution_lookup_at(
        cid_number: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<Option<OnChainInstitution>, String> {
        let finalized = FinalizedChainView::connect_at(block_hash).await?;
        let storage = finalized.storage();
        let mut institution = None;
        for owner in [EntityPallet::Public, EntityPallet::Private] {
            let pallet = owner.pallet_name(&finalized.client.metadata())?;
            let query = dynamic::storage(
                pallet.clone(),
                "Institutions",
                vec![dynamic::Value::from_bytes(cid_number.as_bytes())],
            );
            let Some(value) = storage
                .fetch(&query)
                .await
                .map_err(|e| format!("fetch {pallet} institution failed: {e}"))?
            else {
                continue;
            };
            let mut raw = value.encoded();
            let info = RawInstitutionInfo::decode_all(&mut raw)
                .map_err(|e| format!("decode {pallet} institution info failed: {e}"))?;
            if institution.is_some() {
                return Err("institution exists in both namespaces".into());
            }
            institution = Some(OnChainInstitution {
                full_name: info.full_name,
                short_name: info.short_name,
                full_name_zh: info.full_name_zh,
                short_name_zh: info.short_name_zh,
                full_name_en: info.full_name_en,
                short_name_en: info.short_name_en,
                town_code: info.town_code,
                legal_representative: project_legal_representative(&storage, info.legal_representative)
                    .await?,
                institution_code: info.institution_code,
            });
        }
        Ok(institution)
    }

    const INSTITUTION_REGISTRAR_STORAGE: &str = "InstitutionRegistrarByCid";

    pub async fn institution_registrar_at(
        cid: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<Option<String>, String> {
        let view = FinalizedChainView::connect_at(block_hash).await?;
        institution_registrar_in_view(cid, &view).await
    }

    async fn institution_registrar_in_view(
        cid: &str,
        view: &FinalizedChainView,
    ) -> Result<Option<String>, String> {
        let storage = view.storage();
        let mut registrar = None;
        for index in [30, 31] {
            let metadata = view.client.metadata();
            let pallet = metadata.pallet_by_index(index).ok_or("institution pallet missing")?;
            if pallet.storage().and_then(|storage| storage.entry_by_name(INSTITUTION_REGISTRAR_STORAGE)).is_none() {
                continue;
            }
            let key = dynamic::storage(
                pallet.name(),
                INSTITUTION_REGISTRAR_STORAGE,
                vec![dynamic::Value::from_bytes(cid.as_bytes())],
            );
            if let Some(value) = storage.fetch(&key).await.map_err(|error| error.to_string())? {
                let decoded = Vec::<u8>::decode_all(&mut value.encoded())
                    .map_err(|error| error.to_string())?;
                let decoded = String::from_utf8(decoded).map_err(|error| error.to_string())?;
                if registrar.replace(decoded).is_some() {
                    return Err("institution registrar exists in both namespaces".into());
                }
            }
        }
        Ok(registrar)
    }

    pub async fn require_institution_registrar(
        ctx: &crate::authentication::login::AdminAuthContext,
        cid: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<(), axum::response::Response> {
        crate::authorization::rules::ensure_registry_admin(ctx)?;
        if !is_tier1_registry(&ctx.institution_code) {
            let scope = genesis::cid::number::cid_scope_codes(ctx.institution_cid_number.as_bytes()).ok();
            if scope.is_none() || scope != genesis::cid::number::cid_scope_codes(cid.as_bytes()).ok() {
                return Err(crate::api_error(axum::http::StatusCode::FORBIDDEN, 1003, "机构不在本市"));
            }
        }
        let unavailable = |error: String| {
            tracing::warn!(%error, "institution registrar lookup failed");
            crate::api_error(axum::http::StatusCode::BAD_GATEWAY, 5002, "登记注册局链上查询失败")
        };
        let view = FinalizedChainView::connect_at(block_hash).await.map_err(unavailable)?;
        let actor = &ctx.institution_cid_number;
        if !is_tier1_registry(&ctx.institution_code)
            && institution_registrar_in_view(actor, &view).await.map_err(unavailable)?.as_deref()
                != Some(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID)
        {
            return Err(crate::api_error(axum::http::StatusCode::FORBIDDEN, 1003, "市注册局登记归属无效"));
        }
        let registrar = institution_registrar_in_view(cid, &view).await.map_err(unavailable)?;
        if registrar.as_deref() != Some(actor.as_str()) {
            return Err(crate::api_error(axum::http::StatusCode::FORBIDDEN, 1003, "只有登记注册局可以办理该机构"));
        }
        Ok(())
    }

    /// Public registry directory snapshot. No representative, wallet or local archive fields.
    #[derive(Clone)]
    pub struct InstitutionDirectoryEntry {
        pub cid: String,
        pub code: String,
        pub is_private: bool,
        pub names: [String; 6],
        pub registrar: Option<String>,
    }

    fn directory_cid_key(key: &[u8]) -> Result<String, String> {
        let mut suffix = key.get(48..).ok_or("institution directory key too short")?;
        let bytes = Vec::<u8>::decode_all(&mut suffix).map_err(|error| error.to_string())?;
        String::from_utf8(bytes).map_err(|error| error.to_string())
    }

    pub async fn institution_registration_available(index: u8) -> Result<bool, String> {
        let view = FinalizedChainView::connect().await?;
        let metadata = view.client.metadata();
        let pallet = metadata.pallet_by_index(index).ok_or("institution pallet missing")?;
        Ok(metadata.runtime_api_trait_by_name("InstitutionApi").is_some()
            && pallet.call_variant_by_index(0).is_some_and(|call| call.name == "register_institution"))
    }

    pub async fn read_finalized_registration_accounts(
        cid: &str, code: &[u8; 4], block_hash: [u8; 32],
    ) -> Result<Vec<OnChainInstitutionAccount>, String> {
        let view = FinalizedChainView::connect_at(Some(block_hash)).await?;
        institution_accounts_lookup_at(code, cid, &view).await
    }

    /// Exact CID lookup uses the live finalized record independently of the name index.
    pub async fn read_institution_directory_entry(cid: &str) -> Result<Option<InstitutionDirectoryEntry>, String> {
        let view = FinalizedChainView::connect().await?;
        let metadata = view.client.metadata();
        let storage = view.storage();
        let registrar = institution_registrar_at(cid, Some(view.block_hash.0)).await?;
        let mut found = None;
        for index in [30, 31] {
            let pallet = metadata.pallet_by_index(index).ok_or("institution pallet missing")?;
            let query = dynamic::storage(pallet.name(), "Institutions", vec![dynamic::Value::from_bytes(cid.as_bytes())]);
            if let Some(value) = storage.fetch(&query).await.map_err(|error| error.to_string())? {
                let raw = RawInstitutionInfo::decode_all(&mut value.encoded()).map_err(|error| error.to_string())?;
                if found.is_some() { return Err("institution exists in both namespaces".into()); }
                found = Some(directory_entry(cid.to_owned(), index == 31, raw, registrar.clone()));
            }
        }
        Ok(found)
    }

    fn directory_entry(cid: String, is_private: bool, info: RawInstitutionInfo, registrar: Option<String>) -> InstitutionDirectoryEntry {
        let names = [info.full_name, info.short_name, info.full_name_zh,
                     info.short_name_zh, info.full_name_en, info.short_name_en]
            .map(|name| String::from_utf8_lossy(&name).into_owned());
        InstitutionDirectoryEntry {
            cid, names, is_private, registrar,
            code: String::from_utf8_lossy(&info.institution_code).trim_end_matches(char::from(0)).to_owned(),
        }
    }

    pub async fn read_institution_directory() -> Result<Vec<InstitutionDirectoryEntry>, String> {
        read_institution_directory_at(&FinalizedChainView::connect().await?, true).await
    }

    pub async fn read_institution_names_at(
        block_hash: [u8; 32],
    ) -> Result<Vec<InstitutionDirectoryEntry>, String> {
        read_institution_directory_at(
            &FinalizedChainView::connect_at(Some(block_hash)).await?,
            false,
        )
        .await
    }

    async fn read_institution_directory_at(
        view: &FinalizedChainView,
        include_registrar: bool,
    ) -> Result<Vec<InstitutionDirectoryEntry>, String> {
        let storage = view.storage();
        let mut directory = Vec::new();
        for index in [30, 31] {
            let metadata = view.client.metadata();
            let pallet = metadata.pallet_by_index(index).ok_or("institution pallet missing")?;
            let mut registrars = std::collections::HashMap::new();
            if include_registrar
                && pallet
                    .storage()
                    .and_then(|storage| storage.entry_by_name(INSTITUTION_REGISTRAR_STORAGE))
                    .is_some()
            {
                let query = dynamic::storage(
                    pallet.name(),
                    INSTITUTION_REGISTRAR_STORAGE,
                    Vec::<dynamic::Value>::new(),
                );
                let mut entries = storage
                    .iter(query)
                    .await
                    .map_err(|error| error.to_string())?;
                while let Some(entry) = entries.next().await {
                    let entry = entry.map_err(|error| error.to_string())?;
                    let cid = directory_cid_key(&entry.key_bytes)?;
                    let registrar = Vec::<u8>::decode_all(&mut entry.value.encoded())
                        .map_err(|error| error.to_string())?;
                    registrars.insert(cid, String::from_utf8(registrar).map_err(|error| error.to_string())?);
                }
            }
            let query = dynamic::storage(pallet.name(), "Institutions", Vec::<dynamic::Value>::new());
            let mut entries = storage.iter(query).await.map_err(|error| error.to_string())?;
            while let Some(entry) = entries.next().await {
                let entry = entry.map_err(|error| error.to_string())?;
                let cid = directory_cid_key(&entry.key_bytes)?;
                let info = RawInstitutionInfo::decode_all(&mut entry.value.encoded())
                    .map_err(|error| error.to_string())?;
                let registrar = registrars.remove(&cid);
                directory.push(directory_entry(cid, index == 31, info, registrar));
            }
        }
        Ok(directory)
    }

    pub enum InstitutionNameConflicts {
        Legacy,
        Building,
        Checked(Vec<entitybase::institution_name::Field>),
    }

    pub async fn institution_name_conflicts_at(
        names: &[(entitybase::institution_name::Field, &str)],
        scope: entitybase::institution_name::Scope,
        block_hash: Option<[u8; 32]>,
    ) -> Result<InstitutionNameConflicts, String> {
        use entitybase::institution_name::{IndexProgress, conflict_keys};
        let view = FinalizedChainView::connect_at(block_hash).await?;
        let storage = view.storage();
        let pallets = [storage.pallet_name(30)?, storage.pallet_name(31)?];
        let metadata = view.client.metadata();
        let mut all_ready = true;
        for pallet in &pallets {
            if metadata
                .pallet_by_name(pallet)
                .and_then(|pallet| pallet.storage())
                .and_then(|storage| storage.entry_by_name("InstitutionNameIndex"))
                .is_none()
            {
                return Ok(InstitutionNameConflicts::Legacy);
            }
            let address = dynamic::storage(
                pallet.clone(),
                "InstitutionNameIndex",
                Vec::<dynamic::Value>::new(),
            );
            let progress = storage
                .fetch(&address)
                .await
                .map_err(|error| error.to_string())?;
            all_ready &= progress
                .as_ref()
                .map(|value| {
                    IndexProgress::<Vec<u8>>::decode_all(&mut value.encoded())
                        .map(|progress| progress.ready)
                })
                .transpose()
                .map_err(|error| error.to_string())?
                .unwrap_or(false);
        }
        if !all_ready {
            return Ok(InstitutionNameConflicts::Building);
        }
        let mut conflicts = Vec::new();
        for &(field, name) in names {
            'keys: for key in conflict_keys(field, name, scope).into_iter().flatten() {
                for pallet in &pallets {
                    let address = dynamic::storage(
                        pallet.clone(),
                        "InstitutionNameCounts",
                        vec![dynamic::Value::from_bytes(key)],
                    );
                    let exists = storage
                        .fetch(&address)
                        .await
                        .map_err(|error| error.to_string())?
                        .as_ref()
                        .map(|value| u32::decode_all(&mut value.encoded()).map(|count| count != 0))
                        .transpose()
                        .map_err(|error| error.to_string())?
                        .unwrap_or(false);
                    if exists {
                        conflicts.push(field);
                        break 'keys;
                    }
                }
            }
        }
        Ok(InstitutionNameConflicts::Checked(conflicts))
    }

    /// 全量遍历链上 `PublicEntity::Institutions`(部署验收对账用), / `PublicEntity::Institutions` (for deployment, acceptance and reconciliation) on the full traversal chain,
    /// 每条回调 `(cid_number 字节, 机构信息)`,返回遍历总数。 / Each callback `(cid_number byte, institutional information)` returns the total number of traversals.
    pub async fn for_each_chain_institution(
        f: impl FnMut(Vec<u8>, OnChainInstitution),
    ) -> Result<usize, String> {
        let finalized = FinalizedChainView::connect().await?;
        for_each_chain_institution_at(&finalized, f).await
    }

    pub(crate) async fn for_each_chain_institution_at(
        finalized: &FinalizedChainView,
        mut f: impl FnMut(Vec<u8>, OnChainInstitution),
    ) -> Result<usize, String> {
        let storage = finalized.storage();
        let query = dynamic::storage(finalized.storage().pallet_name(30)?, "Institutions", Vec::<dynamic::Value>::new());
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate institutions failed: {e}"))?;
        let mut count = 0usize;
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read institution entry failed: {e}"))?;
            // 键 = 32 前缀 + 16 blake2_128 + SCALE(BoundedVec<u8>);取尾段解出号字节。 / Key = 32 prefix + 16 blake2_128 + SCALE(BoundedVec<u8>); take the last paragraph to solve the number byte.
            let suffix = kv
                .key_bytes
                .get(48..)
                .ok_or("institution storage key too short")?;
            let mut cursor = suffix;
            let cid: Vec<u8> = codec::Decode::decode(&mut cursor)
                .map_err(|e| format!("decode institution key failed: {e}"))?;
            let mut raw = kv.value.encoded();
            let info = RawInstitutionInfo::decode_all(&mut raw)
                .map_err(|e| format!("decode institution info failed: {e}"))?;
            f(
                cid,
                OnChainInstitution {
                    full_name: info.full_name,
                    short_name: info.short_name,
                    full_name_zh: info.full_name_zh,
                    short_name_zh: info.short_name_zh,
                    full_name_en: info.full_name_en,
                    short_name_en: info.short_name_en,
                    town_code: info.town_code,
                    legal_representative: project_legal_representative(
                        &storage,
                        info.legal_representative,
                    )
                    .await?,
                    institution_code: info.institution_code,
                },
            );
            count += 1;
        }
        Ok(count)
    }

    /// 全量遍历链上 `PublicEntity::InstitutionAccounts`。 / Full traversal of `PublicEntity::InstitutionAccounts` on the chain.
    ///
    /// 只读取链上 storage,不按本地行政区或模板派生账户;本地 PostgreSQL 仅作为投影缓存。 / Read on-chain storage only; do not derive accounts from local administrative regions or templates. Local PostgreSQL is only a projection cache.
    pub(crate) async fn for_each_chain_institution_account_at(
        finalized: &FinalizedChainView,
        mut f: impl FnMut(OnChainInstitutionAccount),
    ) -> Result<usize, String> {
        let storage = finalized.storage();
        let query = dynamic::storage(
            storage.pallet_name(30)?,
            "InstitutionAccounts",
            Vec::<dynamic::Value>::new(),
        );
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate institution accounts failed: {e}"))?;
        let mut count = 0usize;
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read institution account entry failed: {e}"))?;
            // 键 = 32 前缀 + 16 blake2_128 + SCALE(cid) + 16 blake2_128 + SCALE(account_name)。 / Key = 32 prefix + 16 blake2_128 + SCALE(cid) + 16 blake2_128 + SCALE(account_name).
            let mut suffix = kv
                .key_bytes
                .get(48..)
                .ok_or("institution account storage key too short")?;
            let cid_number: Vec<u8> = codec::Decode::decode(&mut suffix)
                .map_err(|e| format!("decode institution account cid key failed: {e}"))?;
            if suffix.len() < 16 {
                return Err("institution account key missing account_name hash suffix".to_string());
            }
            suffix = &suffix[16..];
            let account_name: Vec<u8> = codec::Decode::decode(&mut suffix)
                .map_err(|e| format!("decode institution account name key failed: {e}"))?;
            let mut raw = kv.value.encoded();
            let info = RawInstitutionAccountInfo::decode(&mut raw)
                .map_err(|e| format!("decode institution account info failed: {e}"))?;
            f(OnChainInstitutionAccount {
                cid_number,
                account_name,
                account_id: info.address,
            });
            count += 1;
        }
        Ok(count)
    }

    /// 按机构 CID 前缀读取该机构在链上的全部账户(协议 + 自定义)。 / Read all the accounts of the institution on the chain according to the CID prefix of the institution (protocol + customization).
    ///
    /// 真源 = `PublicEntity/PrivateEntity::InstitutionAccounts` DoubleMap,首键 = cid_number。 / True source = `PublicEntity/PrivateEntity::InstitutionAccounts` DoubleMap, first key = cid_number.
    /// 按机构码选 pallet(私法人 → PrivateEntity / 其余 → PublicEntity),对首键做前缀迭代; / Select pallet (private legal person → PrivateEntity / rest → PublicEntity) according to the institutional code, and iterate the prefix of the first key;
    /// 键解码沿用 `for_each_chain_institution_account`:48 头(32 存储前缀 + 16 blake2_128(cid)) / Key decoding follows `for_each_chain_institution_account`: 48 heads (32 storage prefix + 16 blake2_128(cid))
    /// → decode cid → 跳过 16 blake2_128(account_name) → decode account_name。 / → decode cid → skip 16 blake2_128(account_name) → decode account_name.
    pub async fn institution_accounts_lookup(
        institution_code: &[u8; 4],
        cid_number: &str,
    ) -> Result<Vec<OnChainInstitutionAccount>, String> {
        let finalized = FinalizedChainView::connect().await?;
        institution_accounts_lookup_at(institution_code, cid_number, &finalized).await
    }

    const HISTORIC_PAY_ACCOUNT_NAME: &[u8] = "费用账户".as_bytes();

    /// The historical name is a paying account only if its address matches the CID.
    pub fn is_registered_pay_account(cid: &[u8], name: &[u8], address: &[u8]) -> bool {
        (name == genesis::accounts::RESERVED_NAME_PAY || name == HISTORIC_PAY_ACCOUNT_NAME)
            && genesis::accounts::is_institution_pay_account(
                cid, address, genesis::core_const::CC58_FORMAT,
            )
    }

    fn registered_account_kind<'a>(
        cid: &'a [u8], name: &'a [u8], address: &[u8],
    ) -> Option<genesis::accounts::AccountKind<'a>> {
        if name == HISTORIC_PAY_ACCOUNT_NAME && is_registered_pay_account(cid, name, address) {
            return Some(genesis::accounts::AccountKind::InstitutionPay { cid_number: cid });
        }
        genesis::accounts::institution_kind_by_name(cid, name)
    }

    pub async fn institution_accounts_lookup_at(
        institution_code: &[u8; 4],
        cid_number: &str,
        finalized: &FinalizedChainView,
    ) -> Result<Vec<OnChainInstitutionAccount>, String> {
        let snapshot = crate::institutions::registration_snapshot_at(cid_number, finalized).await?;
        if snapshot.institution.institution_code != *institution_code {
            return Err("institution code mismatch".into());
        }
        let pallet = snapshot.owner.pallet_name(&finalized.client.metadata())?;
        let storage = finalized.storage();
        // 前缀迭代:首键锁定本机构 cid,只返回该机构名下账户。 / Prefix iteration: the first key pinned the institution cid, and only returns the account under the name of the institution.
        let query = dynamic::storage(
            &pallet,
            "InstitutionAccounts",
            vec![dynamic::Value::from_bytes(cid_number.as_bytes())],
        );
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate institution accounts failed: {e}"))?;
        let mut out = Vec::new();
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read institution account entry failed: {e}"))?;
            // 键 = 32 存储前缀 + 16 blake2_128(cid) + SCALE(cid) + 16 blake2_128(name) + SCALE(name)。 / Key = 32 storage prefix + 16 blake2_128(cid) + SCALE(cid) + 16 blake2_128(name) + SCALE(name).
            let mut suffix = kv
                .key_bytes
                .get(48..)
                .ok_or("institution account storage key too short")?;
            let cid: Vec<u8> = codec::Decode::decode(&mut suffix)
                .map_err(|e| format!("decode institution account cid key failed: {e}"))?;
            if suffix.len() < 16 {
                return Err("institution account key missing account_name hash suffix".to_string());
            }
            suffix = &suffix[16..];
            let account_name: Vec<u8> = codec::Decode::decode(&mut suffix)
                .map_err(|e| format!("decode institution account name key failed: {e}"))?;
            let mut raw = kv.value.encoded();
            let info = RawInstitutionAccountInfo::decode(&mut raw)
                .map_err(|e| format!("decode institution account info failed: {e}"))?;
            core::str::from_utf8(&account_name).map_err(|_| "invalid account name UTF-8")?;
            let kind = registered_account_kind(&cid, &account_name, &info.address)
                .ok_or("invalid institution account name in chain registration")?;
            if cid.as_slice() != cid_number.as_bytes()
                || kind.derive(genesis::core_const::CC58_FORMAT) != info.address
                || kind.institution_protocol_kind().is_some_and(|kind| {
                    !entitybase::accounts::allowed_protocol_account_kinds(*institution_code, &cid)
                        .is_some_and(|allowed| allowed.contains(&kind))
                }) {
                return Err("invalid institution account derivation or kind".into());
            }
            let reverse_query = dynamic::storage(&pallet, "AccountRegisteredCid",
                vec![dynamic::Value::from_bytes(info.address)]);
            let reverse = storage.fetch(&reverse_query).await.map_err(|error| error.to_string())?
                .ok_or("institution account reverse index missing")?;
            let (owner, name) = <(Vec<u8>, Vec<u8>)>::decode_all(&mut reverse.encoded())
                .map_err(|error| error.to_string())?;
            if owner != cid || name != account_name {
                return Err("inconsistent institution account indexes".into());
            }
            out.push(OnChainInstitutionAccount {
                cid_number: cid,
                account_name,
                account_id: info.address,
            });
        }
        Ok(out)
    }

    /// 链上公民竞选身份专属公开档案(投票身份为 None)。 / Exclusive public file of on-chain citizen election status (voting identity is None).
    pub struct OnChainCandidate {
        pub family_name: Vec<u8>,
        pub given_name: Vec<u8>,
        pub citizen_sex: u8,
        pub birth_date: u32,
        pub birth_province_code: String,
        pub birth_city_code: String,
        pub birth_town_code: String,
    }

    /// 链上单个公民的完整投影数据(供 registry::projection 映射为 ChainCitizen)。 / The complete projection data of a single citizen on the chain (for registry::projection mapping to ChainCitizen).
    pub struct OnChainCitizenDetail {
        pub cid_number: String,
        /// 居住省/市/镇码(= 归属地);优先取 VotingIdentity,回落 CidRegistry(镇为空)。 / Residence province/city/town code (= place of residence); priority is given to VotingIdentity, and back to CidRegistry (town is empty).
        pub residence_province_code: String,
        pub residence_city_code: String,
        pub residence_town_code: String,
        /// 绑定链账户的 raw 32 字节(未绑定为 None)。 / The raw 32 bytes of the binding chain account (not bound as None).
        pub account_id: Option<[u8; 32]>,
        pub binding_block_number: u32,
        pub binding_block_hash: [u8; 32],
        /// citizen_status == Normal / CidRecord.status == Active。
        pub status_normal: bool,
        pub passport_valid_from: Option<u32>,
        pub passport_valid_until: Option<u32>,
        pub candidate: Option<OnChainCandidate>,
    }

    fn on_chain_bytes_to_string(bytes: Vec<u8>) -> String {
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// 读链上单个公民完整身份；底层统一走同一 finalized 区块的六读闭环快照。 / Read the complete identity of a single citizen on the chain; the bottom of the six-read closed-loop snapshot of the same finalized block.
    /// `None` = 该 CID 未占号；residence/status 优先取 VotingIdentity，回落 CidRegistry。 / `None` = The CID is not occupied; residence/status takes VotingIdentity first and goes back to CidRegistry.
    pub async fn read_chain_citizen_detail(
        cid_number: &str,
    ) -> Result<Option<OnChainCitizenDetail>, String> {
        read_chain_citizen_detail_at(cid_number, None).await
    }

    /// 在指定 finalized 区块读取单个公民；indexer 用事件所在块，普通查询用最新 finalized。 / Read a single citizen in the specified finalized block; indexer uses the block where the event is located, and general queries use the latest finalized.
    pub async fn read_chain_citizen_detail_at(
        cid_number: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<Option<OnChainCitizenDetail>, String> {
        use crate::chain_identity::{read_citizen_identity_at, FinalizedCidStatus};

        let snapshot = read_citizen_identity_at(cid_number, block_hash).await?;
        if snapshot.cid_status == FinalizedCidStatus::Missing {
            return Ok(None);
        }
        let candidate = snapshot.candidate.map(|candidate| OnChainCandidate {
            family_name: candidate.family_name,
            given_name: candidate.given_name,
            citizen_sex: candidate.citizen_sex,
            birth_date: candidate.birth_date,
            birth_province_code: on_chain_bytes_to_string(candidate.birth_province_code),
            birth_city_code: on_chain_bytes_to_string(candidate.birth_city_code),
            birth_town_code: on_chain_bytes_to_string(candidate.birth_town_code),
        });

        // residence + status:优先 VotingIdentity,回落 CidRegistry(status: 0=Normal/Active)。 / Residence + status: priority VotingIdentity, back to CidRegistry(status: 0=Normal/Active).
        let (province, city, town, status_normal, valid_from, valid_until) = match &snapshot.voting {
            Some(v) => (
                v.residence_province_code.clone(),
                v.residence_city_code.clone(),
                v.residence_town_code.clone(),
                snapshot.cid_status == FinalizedCidStatus::Active && v.citizen_status == 0,
                Some(v.passport_valid_from),
                Some(v.passport_valid_until),
            ),
            None => (
                snapshot.residence_province_code.clone(),
                snapshot.residence_city_code.clone(),
                Vec::new(),
                snapshot.cid_status == FinalizedCidStatus::Active,
                None,
                None,
            ),
        };

        Ok(Some(OnChainCitizenDetail {
            cid_number: cid_number.to_string(),
            residence_province_code: on_chain_bytes_to_string(province),
            residence_city_code: on_chain_bytes_to_string(city),
            residence_town_code: on_chain_bytes_to_string(town),
            // Revoked 记录可能仍保留链上映射供审计，但本地不得把它展示成有效当前账户。 / The Revoked record may still retain the mapping on the chain for audit, but it may not be displayed locally as a valid current account.
            account_id: (snapshot.cid_status == FinalizedCidStatus::Active)
                .then_some(snapshot.account_id)
                .flatten(),
            binding_block_number: snapshot.finalized_block_number,
            binding_block_hash: snapshot.finalized_block_hash,
            status_normal,
            passport_valid_from: valid_from,
            passport_valid_until: valid_until,
            candidate,
        }))
    }

    /// 前缀扫描链上 `Identity::CidRegistry`,回调 residence 落在指定 (省,市) 的公民 CID。 / Scan the prefix `Identity::CidRegistry` on the chain, and call back residence to the citizen CID of the designated (provincial, city).
    /// 供联邦 drill-in 按市枚举本市公民(链上无按市索引,故过滤全表 residence)。 / For federal drill-in to list the citizens of the city by city (there is no city index on the chain, so the full list residence is filtered).
    pub async fn for_each_chain_citizen_cid_in_scope(
        province_code: &str,
        city_code: &str,
        f: impl FnMut(String),
    ) -> Result<usize, String> {
        for_each_chain_citizen_cid_in_scope_at(province_code, city_code, None, f).await
    }

    pub async fn for_each_chain_citizen_cid_in_scope_at(
        province_code: &str,
        city_code: &str,
        block_hash: Option<[u8; 32]>,
        mut f: impl FnMut(String),
    ) -> Result<usize, String> {
        #[derive(Decode)]
        struct RawCidRecord {
            _registrar_cid_number: Vec<u8>,
            _commitment: [u8; 32],
            province: Vec<u8>,
            city: Vec<u8>,
            _status: u8,
            _registered_at: u32,
            _revoked_at: Option<u32>,
        }
        let finalized = FinalizedChainView::connect_at(block_hash).await?;
        let storage = finalized.storage();
        let query = dynamic::storage(storage.pallet_name(10)?, "CidRegistry", Vec::<dynamic::Value>::new());
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate CidRegistry failed: {e}"))?;
        let mut count = 0usize;
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read CidRegistry entry failed: {e}"))?;
            // 键 = 32 前缀 + 16 blake2_128 + SCALE(cid);取尾段解出号字节。 / Key = 32 prefix + 16 blake2_128 + SCALE(cid); take the last paragraph to solve the number byte.
            let mut cursor = kv
                .key_bytes
                .get(48..)
                .ok_or("entity storage key too short")?;
            let cid: Vec<u8> = codec::Decode::decode(&mut cursor)
                .map_err(|e| format!("decode CidRegistry key failed: {e}"))?;
            let mut raw = kv.value.encoded();
            let record = RawCidRecord::decode(&mut raw)
                .map_err(|e| format!("decode CidRegistry record failed: {e}"))?;
            let cid_str = String::from_utf8(cid).map_err(|_| "citizen CID is not UTF-8")?;
            let voting = crate::chain_identity::read_voting_identity_at(&storage, &cid_str).await?;
            let (province, city) = match voting {
                Some(voting) => (voting.residence_province_code, voting.residence_city_code),
                None => (record.province, record.city),
            };
            if on_chain_bytes_to_string(province) == province_code
                && on_chain_bytes_to_string(city) == city_code
            {
                f(cid_str);
                count += 1;
            }
        }
        Ok(count)
    }

    /// 前缀扫描链上 `PrivateEntity::Institutions`,回调每个私权机构 CID 字符串。 / The prefix scans `PrivateEntity::Institutions` on the chain and calls back the CID string of each private authority.
    /// 归属市由 CID 市码决定,过滤在调用方(或投影层按作用域再判)。 / The belonging city is determined by the CID city code, and the filtering is on the caller (or the projection layer is judged according to the scope).
    pub async fn for_each_chain_private_institution_cid(
        f: impl FnMut(String),
    ) -> Result<usize, String> {
        for_each_chain_private_institution_cid_at(None, f).await
    }

    pub async fn for_each_chain_private_institution_cid_at(
        block_hash: Option<[u8; 32]>,
        mut f: impl FnMut(String),
    ) -> Result<usize, String> {
        let finalized = FinalizedChainView::connect_at(block_hash).await?;
        let storage = finalized.storage();
        let query = dynamic::storage(
            storage.pallet_name(31)?,
            "Institutions",
            Vec::<dynamic::Value>::new(),
        );
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate private institutions failed: {e}"))?;
        let mut count = 0usize;
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read private institution entry failed: {e}"))?;
            let mut cursor = kv
                .key_bytes
                .get(48..)
                .ok_or("entity storage key too short")?;
            let cid: Vec<u8> = codec::Decode::decode(&mut cursor)
                .map_err(|e| format!("decode private institution key failed: {e}"))?;
            let cid_str = String::from_utf8(cid).map_err(|_| "institution CID is not UTF-8")?;
            f(cid_str);
            count += 1;
        }
        Ok(count)
    }

    /// 钱包先解析identity，再从实体岗位任职枚举候选；一人可有多个机构和岗位。 / The wallet first analyzes identity, and then enumerates candidates from physical positions; one person can have multiple institutions and positions.
    // 全键重算可同时拒绝尾字节、错误人员及不规范的SCALE索引键。
    fn indexed_assignment_key(key: &[u8], pallet: &str, person: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
        let mut suffix = key.get(48..).ok_or("person assignment index key malformed")?;
        let indexed_person = Vec::<u8>::decode(&mut suffix).map_err(|e| e.to_string())?;
        let mut suffix = suffix.get(16..).ok_or("person assignment reference malformed")?;
        let reference = <(Vec<u8>, Vec<u8>)>::decode_all(&mut suffix).map_err(|e| e.to_string())?;
        if indexed_person != person { return Err("person assignment index owner mismatch".into()); }
        let encoded_person = indexed_person.encode(); let encoded_reference = reference.encode();
        let expected = [twox_128(pallet.as_bytes()).as_slice(), twox_128(b"PersonAssignments").as_slice(),
            sp_crypto_hashing::blake2_128(&encoded_person).as_slice(), &encoded_person,
            sp_crypto_hashing::blake2_128(&encoded_reference).as_slice(), &encoded_reference].concat();
        if expected != key { return Err("person assignment index key mismatch".into()); }
        Ok(reference)
    }

    /// 任职查询失败不等于节点离线，也不能作为“没有任职”的依据。
    #[derive(Debug, PartialEq, Eq)]
    pub(crate) enum MembershipError {
        RuntimeUnsupported,
        IndexPending,
        Query(String),
        Local(String),
    }
    impl From<String> for MembershipError {
        fn from(value: String) -> Self { Self::Query(value) }
    }
    impl From<&str> for MembershipError {
        fn from(value: &str) -> Self { Self::Query(value.into()) }
    }
    impl std::fmt::Display for MembershipError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(match self {
                Self::RuntimeUnsupported => "当前链上Runtime缺少任职索引，请升级Runtime",
                Self::IndexPending => "人员任职索引初始化中，请稍后重试",
                Self::Query(_) => "暂无法核验链上任职，请稍后重试",
                Self::Local(_) => "暂无法读取本机任职，请稍后重试",
            })
        }
    }

    /// 先检查本次最终块实际执行元数据，不猜测存储名，也不回退全链扫描。
    fn require_assignment_index(metadata: &subxt::Metadata, pallet: &str) -> Result<(), MembershipError> {
        let storage = metadata.pallet_by_name(pallet).and_then(|p| p.storage())
            .ok_or(MembershipError::RuntimeUnsupported)?;
        for name in ["AssignmentIndexReady", "PersonAssignments", "InstitutionRoleAssignments"] {
            if storage.entry_by_name(name).is_none() { return Err(MembershipError::RuntimeUnsupported); }
        }
        Ok(())
    }

    /// 从已验证扫码账户的同一最终块读取机构任职。 / Read institutional assignments at the same finalized block as the scanned wallet.
    pub(crate) async fn find_active_memberships_at(
        view: &FinalizedChainView,
        account: [u8; 32],
        person: &str,
    ) -> Result<Vec<ActiveMembership>, MembershipError> {
        // 按人员CID定点枚举反向索引，再核对任职原记录；不遍历全链任职。
        if crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), account).await?.as_deref() != Some(person.as_bytes()) {
            return Err("person assignment signer binding mismatch".into());
        }
        let mut candidates = BTreeMap::new();
        for owner in [EntityPallet::Public, EntityPallet::Private] {
            if !crate::institutions::person_allowed(person.as_bytes(), owner) { continue; }
            let pallet = owner.pallet_name(&view.client.metadata())?;
            require_assignment_index(&view.client.metadata(), &pallet)?;
            let ready = view.storage().fetch(&dynamic::storage(pallet.clone(), "AssignmentIndexReady", Vec::<dynamic::Value>::new()))
                .await.map_err(|e| e.to_string())?;
            let ready = ready.map(|row| bool::decode_all(&mut row.encoded()).map_err(|e| e.to_string())).transpose()?.unwrap_or(false);
            if !ready {
                return Err(MembershipError::IndexPending);
            }
            let mut iter = view.storage().iter(dynamic::storage(pallet.clone(), "PersonAssignments",
                vec![dynamic::Value::from_bytes(person.as_bytes())]))
                .await.map_err(|e| e.to_string())?;
            while let Some(row) = iter.next().await {
                let row = row.map_err(|e| e.to_string())?;
                if !row.value.encoded().is_empty() { return Err("person assignment index marker malformed".into()); }
                let (cid, role) = indexed_assignment_key(&row.key_bytes, &pallet, person.as_bytes())?;
                let raw = view.storage().fetch(&dynamic::storage(pallet.clone(), "InstitutionRoleAssignments",
                    vec![dynamic::Value::from_bytes(&cid), dynamic::Value::from_bytes(&role)]))
                    .await.map_err(|e| e.to_string())?.ok_or("person assignment index source missing")?;
                let rows = Vec::<entitybase::InstitutionAssignment<Vec<u8>, Vec<u8>, Vec<u8>>>::decode_all(&mut raw.encoded())
                    .map_err(|e| e.to_string())?;
                if rows.iter().any(|a| a.cid_number != cid || a.role_code != role)
                    || !rows.iter().any(|a| a.person_cid == person.as_bytes() && a.assignment_status == entitybase::InstitutionAssignmentStatus::Active) {
                    return Err("person assignment index does not match source".into());
                }
                let cid = String::from_utf8(cid).map_err(|_| "institution CID malformed")?;
                let entry = candidates.entry(cid).or_insert_with(|| (owner, BTreeMap::new()));
                if entry.0 != owner { return Err("institution exists in both namespaces".into()); }
                if entry.1.insert(role, rows).is_some() { return Err("duplicate person assignment reference".into()); }
            }
        }
        let mut result = Vec::new();
        let day = view.current_day().await?;
        for (cid, (owner, roles)) in candidates {
            let code = genesis::cid::code::institution_code_from_cid_number(&cid).ok_or("invalid institution code")?;
            if console_login_block_reason(&code).is_some() { continue; }
            let (actual_owner, institution) = crate::institutions::login_institution_at(&cid, view).await?;
            if actual_owner != owner { return Err("assignment namespace mismatch".into()); }
            let name = crate::institutions::institution_login_name(&institution);
            for (role_code, rows) in roles {
                let role = crate::institutions::login_role_at(&cid, &role_code, owner, view).await?;
                if rows.iter().any(|a| a.person_cid == person.as_bytes() && crate::institutions::effective(&role, a, day)) {
                    result.push(ActiveMembership {
                        short_name: name.clone(), owner, institution_code: code, cid_number: cid.clone(),
                        person_cid: person.to_owned(), role_code: String::from_utf8(role_code).map_err(|_| "role code is not UTF-8")?,
                        role_name: String::from_utf8(role.role_name).map_err(|_| "role name is not UTF-8")?,
                        town_code: institution.town_code.clone(),
                    });
                }
            }
        }
        result.sort_by_key(|m| m.candidate_id());
        result.dedup_by_key(|m| m.candidate_id());
        Ok(result)
    }

    /// 仅返回持有有效清算登记岗位的机构，沿用同一最终块上的钱包反查。
    pub async fn offbank_memberships(account: [u8; 32]) -> Result<([u8; 32], Vec<String>), String> {
        let view = FinalizedChainView::connect().await?;
        let block = view.block_hash.0;
        let Some(person) = crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), account).await?
        else { return Ok((block, Vec::new())); };
        let person = std::str::from_utf8(&person).map_err(|_| "人员 CID 无效")?;
        let mut cids: Vec<_> = find_active_memberships_at(&view, account, person).await
            .map_err(|e| e.to_string())?.into_iter()
            .filter(|row| row.owner == EntityPallet::Private &&
                [entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE,
                 entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR].contains(&row.role_code.as_bytes()))
            .map(|row| row.cid_number).collect();
        cids.sort_unstable();
        cids.dedup();
        Ok((block, cids))
    }

    pub async fn finalized_block_hash() -> Result<[u8; 32], String> {
        Ok(FinalizedChainView::connect().await?.block_hash.0)
    }

    /// 当前岗位授权辖区只从机构CID、稳定岗位码和同块机构镇码派生。 / The current post authorization jurisdiction is only derived from the institutional CID, stable post code and the same institutional town code.
    pub(crate) fn role_scope(
        code: &[u8; 4],
        cid: &str,
        _role: &str,
        town: &[u8],
    ) -> Result<(Option<String>, Option<String>, Option<String>), String> {
        if *code == FRG_CODE {
            return Ok((None, None, None));
        }
        let (province, city) = genesis::cid::number::cid_scope_codes(cid.as_bytes())?;
        let (p, c, t) = crate::cid::china::area_display_names(
            std::str::from_utf8(&province).map_err(|_| "province invalid")?,
            Some(std::str::from_utf8(&city).map_err(|_| "city invalid")?),
            Some(std::str::from_utf8(town).map_err(|_| "town invalid")?),
        );
        Ok((
            (!p.is_empty()).then_some(p),
            (!c.is_empty()).then_some(c),
            (!t.is_empty()).then_some(t),
        ))
    }

    #[cfg(test)]
    mod tests {
        chain_tests!(chain_runtime);

        #[test]
        fn person_assignment_index_key_matches_pallet_gold_and_rejects_tampering() {
            use super::*;
            let person = b"ZS001-CTZN0-000000001-2026";
            let suffix = "9e7c41184909a9ef4dc92957c6185102b754b8d1f31a9835ee7a8bb195dc639685a533030312d43545a4e302d3030303030303030312d32303236cb04aec159e439248c2a3438c164e4a0685a533030312d46524730372d3234393437343530332d323032365053595354454d5f41444d494e4953545241544f52";
            for (pallet, prefix) in [("PublicEntity", "9486a2a105ce8d81520ca297db10327e8"), ("PrivateEntity", "8c2af005d5ef53afe0f670ec471ad47b8")] {
                let key = hex::decode(format!("{prefix}{suffix}")).unwrap();
                assert_eq!(indexed_assignment_key(&key, pallet, person).unwrap(), (b"ZS001-FRG07-249474503-2026".to_vec(), b"SYSTEM_ADMINISTRATOR".to_vec()));
                assert!(indexed_assignment_key(&key, pallet, b"different-person").is_err());
                let mut corrupt = key.clone(); corrupt[32] ^= 1;
                assert!(indexed_assignment_key(&corrupt, pallet, person).is_err());
                let mut trailing = key.clone(); trailing.push(0);
                assert!(indexed_assignment_key(&trailing, pallet, person).is_err());
                assert!(indexed_assignment_key(&key[..47], pallet, person).is_err());
            }
        }

        #[test]
        fn historic_pay_label_is_read_using_the_registered_cid_and_address() {
            use super::*;
            use genesis::accounts::AccountKind;
            let cid = b"test-institution";
            let cc58 = genesis::core_const::CC58_FORMAT;
            let pay = AccountKind::InstitutionPay { cid_number: cid }.derive(cc58);
            let custom = AccountKind::InstitutionNamed {
                cid_number: cid, account_name: HISTORIC_PAY_ACCOUNT_NAME,
            }.derive(cc58);
            assert!(is_registered_pay_account(cid, HISTORIC_PAY_ACCOUNT_NAME, &pay));
            assert!(is_registered_pay_account(cid, genesis::accounts::RESERVED_NAME_PAY, &pay));
            assert!(!is_registered_pay_account(b"other-institution", HISTORIC_PAY_ACCOUNT_NAME, &pay));
            assert!(!is_registered_pay_account(cid, HISTORIC_PAY_ACCOUNT_NAME, &custom));
            assert!(!is_registered_pay_account(cid, b"arbitrary-name", &pay));
            assert!(matches!(
                registered_account_kind(cid, HISTORIC_PAY_ACCOUNT_NAME, &pay),
                Some(AccountKind::InstitutionPay { .. })
            ));
            assert!(matches!(
                registered_account_kind(cid, HISTORIC_PAY_ACCOUNT_NAME, &custom),
                Some(AccountKind::InstitutionNamed { .. })
            ));
        }
    }

    // 资金治理读取始终固定finalized；仅解释所属模块公开的SCALE存储，不保存影子资金账。
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct FundsProposal {
        pub proposal_id: String,
        pub kind: String,
        pub status: u8,
        pub end_block: u32,
        pub source_account_id: String,
        pub beneficiary_account_id: String,
        pub amount_fen: String,
        pub remark: String,
        pub signed: u32,
        pub required: u32,
        pub can_sign: bool,
    }
    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct FundsPage {
        pub items: Vec<FundsProposal>,
        pub next_cursor: Option<String>,
        pub block_hash: String,
    }

    async fn funds_value<T: DecodeAll>(view: &FinalizedChainView, pallet: &str, item: &str, keys: Vec<dynamic::Value>) -> Result<Option<T>, String> {
        view.storage().fetch(&dynamic::storage(pallet, item, keys)).await.map_err(|e| e.to_string())?
            .map(|value| T::decode_all(&mut value.encoded()).map_err(|e| format!("decode {pallet}.{item}: {e}"))).transpose()
    }
    async fn funds_runtime_value<K, T: DecodeAll>(view: &FinalizedChainView, pallet: &str, item: &str, keys: Vec<dynamic::Value>, _getter: fn(K) -> T) -> Result<Option<T>, String> {
        funds_value(view, pallet, item, keys).await
    }
    fn funds_hex(account: &runtime::AccountId) -> String { format!("0x{}", hex::encode(<runtime::AccountId as AsRef<[u8]>>::as_ref(account))) }

    /// 在调用方固定的最终区块读取账户链上余额；未建账的账户余额为零。 / Read the account balance at the caller's finalized block.
    pub async fn account_free_balance_at(view: &FinalizedChainView, account: &[u8; 32]) -> Result<u128, String> {
        let info = funds_runtime_value::<runtime::AccountId, _>(view, "System", "Account", vec![dynamic::Value::from_bytes(account)], runtime::System::account).await?;
        Ok(info.map(|value| value.data.free).unwrap_or(0))
    }

    pub(crate) async fn funds_balances(view: &FinalizedChainView, accounts: &[[u8; 32]]) -> Result<BTreeMap<String, u128>, String> {
        let mut balances = BTreeMap::new();
        for account in accounts {
            balances.insert(format!("0x{}", hex::encode(account)), account_free_balance_at(view, account).await?);
        }
        Ok(balances)
    }

    pub(crate) fn funds_minimum_balance(view: &FinalizedChainView) -> Result<u128, String> {
        let constant = view.client.constants().at(&dynamic::constant("Balances", "ExistentialDeposit"))
            .map_err(|error| error.to_string())?;
        u128::decode_all(&mut constant.encoded()).map_err(|error| error.to_string())
    }

    pub(crate) type AccountOperation = entitybase::accounts::AccountOperation<Vec<Vec<u8>>, runtime::AccountId>;
    pub(crate) type AccountOperationRequest = entitybase::accounts::AccountOperationRequest<
        entitybase::payment::PaymentCid, AccountOperation, u32,
    >;

    pub(crate) async fn account_operations(
        view: &FinalizedChainView, cid: &str, owner: EntityPallet, cursor: Option<u128>,
    ) -> Result<(Vec<(u128, AccountOperationRequest)>, Option<u128>), String> {
        let pallet = owner.pallet_name(&view.client.metadata())?;
        let cid = dynamic::Value::from_bytes(cid.as_bytes());
        let next = funds_value::<u128>(view, &pallet, "NextAccountOperationId", vec![cid.clone()])
            .await?.unwrap_or_default();
        let end = cursor.unwrap_or(next);
        if end > next { return Err("账户联署分页无效".into()); }
        let start = end.saturating_sub(20);
        let mut rows = Vec::new();
        for id in (start..end).rev() {
            let request = funds_value::<AccountOperationRequest>(view, &pallet, "AccountOperationRequests",
                vec![cid.clone(), dynamic::Value::u128(id)])
                .await?.ok_or("账户联署索引缺失")?;
            rows.push((id, request));
        }
        Ok((rows, (start != 0).then_some(start)))
    }

    /// 用原付款同一最终块核对经营登记、提款来源和包括执行费的最低余额。
    pub(crate) async fn clearing_quote(
        view: &FinalizedChainView,
        cid: &str,
        source: &[u8; 32],
        balance: u128,
        debit: u128,
    ) -> Result<([u8; 32], u128), String> {
        let derived = genesis::accounts::AccountKind::InstitutionClearing {
            cid_number: cid.as_bytes(),
        }
        .derive(genesis::core_const::CC58_FORMAT);
        if &derived != source {
            return Err("清算账户归属无效".into());
        }
        let keys = || vec![dynamic::Value::from_bytes(cid.as_bytes())];
        let registration_id = funds_runtime_value::<entitybase::payment::PaymentCid, _>(
            view,
            "Offbank",
            "RegistrationId",
            keys(),
            runtime::Offbank::registration_id,
        )
        .await?
        .flatten()
        .ok_or("清算行未登记")?;
        let liability = funds_runtime_value::<entitybase::payment::PaymentCid, _>(
            view,
            "Offbank",
            "OffbankTotalDeposits",
            keys(),
            runtime::Offbank::offbank_total_deposits,
        )
        .await?
        .unwrap_or_default();
        if !runtime::configs::can_withdraw_offbank(balance, liability, debit) {
            return Err("须保留全部用户负债及一百万元".into());
        }
        Ok((
            registration_id,
            liability
                .checked_add(runtime::configs::MIN_CAPITAL)
                .ok_or("保留金额越界")?,
        ))
    }

    pub fn institution_payment_call(
        payment: &entitybase::payment::InstitutionPayment<runtime::AccountId>,
        id: Option<u128>,
    ) -> (u16, Vec<u8>) {
        let index = if id.is_some() { 1 } else { 0 };
        let mut call = vec![17, index];
        if let Some(id) = id { id.encode_to(&mut call); }
        payment.encode_to(&mut call);
        (u16::from_be_bytes([17, index]), call)
    }

    pub async fn institution_payment(
        view: &FinalizedChainView, cid: &str, id: u128,
    ) -> Result<Option<runtime::InstitutionPaymentRequest<runtime::AccountId, u32>>, String> {
        let request = funds_value::<runtime::InstitutionPaymentRequest<runtime::AccountId, u32>>(
            view, "Multisig", "TransferRequests",
            vec![dynamic::Value::from_bytes(cid.as_bytes()), dynamic::Value::u128(id)],
        ).await?;
        if request.as_ref().is_some_and(|row| row.payment.institution.as_slice() != cid.as_bytes()) {
            return Err("付款记录的机构归属不一致".into());
        }
        Ok(request)
    }

    pub async fn can_sign_institution_payment(
        view: &FinalizedChainView, cid: &str, id: u128, wallet: [u8; 32],
    ) -> Result<bool, String> {
        let payload = (cid.as_bytes(), id, runtime::AccountId::new(wallet)).encode();
        let raw = view.rpc.state_call("InstitutionApi_can_sign_payment", Some(&payload), Some(view.block_hash))
            .await.map_err(|e| e.to_string())?;
        bool::decode_all(&mut raw.as_slice()).map_err(|e| e.to_string())
    }

    pub async fn can_sign_org_payout(
        view: &FinalizedChainView, cid: &str, id: u128, wallet: [u8; 32],
    ) -> Result<bool, String> {
        let payload = (cid.as_bytes(), id, runtime::AccountId::new(wallet)).encode();
        let raw = view.rpc.state_call("InstitutionApi_can_sign_org_payout", Some(&payload), Some(view.block_hash))
            .await.map_err(|error| error.to_string())?;
        bool::decode_all(&mut raw.as_slice()).map_err(|error| error.to_string())
    }

    pub(crate) async fn funds_page(
        view: &FinalizedChainView, cid: &str, signer: Option<([u8; 32], &str)>, cursor: Option<&str>,
    ) -> Result<FundsPage, String> {
        let count = funds_value::<u64>(view, "Multisig", "TransferCount",
            vec![dynamic::Value::from_bytes(cid.as_bytes())]).await?.unwrap_or(0);
        let start = match cursor {
            Some(cursor) => cursor.parse::<u64>().ok().filter(|start| *start <= count).ok_or("分页游标无效")?,
            None => count,
        };
        let mut items = Vec::new();
        for number in ((start.saturating_sub(20) + 1)..=start).rev() {
            let id = funds_value::<u128>(view, "Multisig", "TransferByNumber",
                vec![dynamic::Value::from_bytes(cid.as_bytes()), dynamic::Value::u128(number.into())])
                .await?.ok_or("付款索引缺失")?;
            let request = institution_payment(view, cid, id).await?.ok_or("付款记录缺失")?;
            let status = if request.executed_at.is_some() { 3 } else if view.block_number >= request.expires_at { 2 } else { 0 };
            let can_sign = match signer {
                Some((wallet, person)) if status == 0 && !request.signers.iter().any(|cid| cid.as_slice() == person.as_bytes()) =>
                    can_sign_institution_payment(view, cid, id, wallet).await?,
                _ => false,
            };
            let payment = request.payment;
            let kind = match payment.kind {
                entitybase::payment::InstitutionPaymentKind::Native => "transfer",
                entitybase::payment::InstitutionPaymentKind::OffbankWithdrawal { .. } => "withdrawal",
                entitybase::payment::InstitutionPaymentKind::SafetyFund => "fund",
                entitybase::payment::InstitutionPaymentKind::SweepNamedAccount { .. } => "close",
            };
            items.push(FundsProposal {
                proposal_id: id.to_string(), kind: kind.into(), status, end_block: request.expires_at,
                source_account_id: funds_hex(&payment.source), beneficiary_account_id: funds_hex(&payment.recipient),
                amount_fen: payment.amount.to_string(), remark: String::from_utf8_lossy(&payment.remark).into_owned(),
                signed: request.signers.len() as u32, required: request.required, can_sign,
            });
        }
        Ok(FundsPage { items, next_cursor: (start > 20).then(|| (start - 20).to_string()),
            block_hash: format!("0x{}", hex::encode(view.block_hash.0)) })
    }

}

pub mod chain_identity {
    //! 在同一最终块严格读取CID登记、账户绑定及投票和参选身份。 / Strictly read the CID registration, account binding, voting and candidate identity in the same final block.

    use codec::Decode;
    use subxt::backend::legacy::LegacyRpcMethods;
    use subxt::dynamic;
    use subxt::{OnlineClient, PolkadotConfig};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum FinalizedCidStatus {
        Missing,
        Active,
        Revoked,
    }

    impl FinalizedCidStatus {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Missing => "MISSING",
                Self::Active => "ACTIVE",
                Self::Revoked => "REVOKED",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FinalizedVotingIdentity {
        pub passport_valid_from: u32,
        pub passport_valid_until: u32,
        pub citizen_status: u8,
        pub residence_province_code: Vec<u8>,
        pub residence_city_code: Vec<u8>,
        pub residence_town_code: Vec<u8>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FinalizedCandidateIdentity {
        pub birth_province_code: Vec<u8>,
        pub birth_city_code: Vec<u8>,
        pub birth_town_code: Vec<u8>,
        pub family_name: Vec<u8>,
        pub given_name: Vec<u8>,
        pub citizen_sex: u8,
        pub birth_date: u32,
    }

    /// 同一个 finalized 区块中的完整 CID 公开身份快照。 / A snapshot of the complete CID public identity in the same finalized block.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FinalizedCitizenIdentity {
        pub genesis_hash: [u8; 32],
        pub finalized_block_hash: [u8; 32],
        pub finalized_block_number: u32,
        pub chain_now_seconds: u64,
        pub cid_status: FinalizedCidStatus,
        pub registrar_cid_number: Option<Vec<u8>>,
        pub commitment: Option<[u8; 32]>,
        pub residence_province_code: Vec<u8>,
        pub residence_city_code: Vec<u8>,
        pub account_id: Option<[u8; 32]>,
        pub backups: Option<[[u8; 32]; 2]>,
        /// 该 CID 当前身份版本；每次身份写入单调 +1，尚无身份时为 0。 / The current identity version of the CID; each time the identity is written monotonous +1, it is 0 when there is no identity.
        pub identity_version: u64,
        pub supports_real_name: bool,
        pub real_name: Option<[u8; 32]>,
        pub voting: Option<FinalizedVotingIdentity>,
        pub candidate: Option<FinalizedCandidateIdentity>,
    }

    impl FinalizedCitizenIdentity {
        pub fn account_at_slot(&self, slot: u8) -> Option<[u8; 32]> {
            match slot {
                0 => self.account_id,
                1 | 2 => self.backups.map(|accounts| accounts[usize::from(slot - 1)]),
                _ => None,
            }
        }

        pub fn is_unoccupied(&self) -> bool {
            self.cid_status == FinalizedCidStatus::Missing
        }

        pub fn active_binding(&self) -> Option<[u8; 32]> {
            (self.cid_status == FinalizedCidStatus::Active).then_some(self.account_id).flatten()
        }

        pub fn identity_stage(&self) -> identity::IdentityStage {
            identity::IdentityStage::from_records(
                self.real_name.is_some(), self.voting.is_some(), self.candidate.is_some(),
            )
        }

        pub fn identity_level(&self) -> Option<&'static str> {
            use identity::IdentityStage;
            if self.cid_status != FinalizedCidStatus::Active {
                return None;
            }
            Some(match self.identity_stage() {
                IdentityStage::Anonymous => "ANONYMOUS",
                IdentityStage::RealName => "REAL_NAME",
                IdentityStage::Voting => "VOTING",
                IdentityStage::Candidate => "CANDIDATE",
            })
        }

        pub fn wallet_accounts(&self) -> [Option<[u8; 32]>; 3] {
            [self.account_id, self.account_at_slot(1), self.account_at_slot(2)]
        }
    }

    #[derive(Decode)]
    struct RawCidRecord {
        registrar_cid_number: Vec<u8>,
        commitment: [u8; 32],
        residence_province_code: Vec<u8>,
        residence_city_code: Vec<u8>,
        status: u8,
        _registered_at: u32,
        _revoked_at: Option<u32>,
    }

    #[derive(Decode)]
    struct RawVotingIdentity {
        passport_valid_from: u32,
        passport_valid_until: u32,
        citizen_status: u8,
        residence_province_code: Vec<u8>,
        residence_city_code: Vec<u8>,
        residence_town_code: Vec<u8>,
        _updated_at: u32,
    }

    #[derive(Decode)]
    struct RawCandidateIdentity {
        birth_province_code: Vec<u8>,
        birth_city_code: Vec<u8>,
        birth_town_code: Vec<u8>,
        family_name: Vec<u8>,
        given_name: Vec<u8>,
        citizen_sex: u8,
        birth_date: u32,
        _updated_at: u32,
    }

    fn decode_all<T: Decode>(encoded: &[u8], field: &str) -> Result<T, String> {
        let mut input = encoded;
        let value = T::decode(&mut input).map_err(|e| format!("decode {field} failed: {e}"))?;
        if !input.is_empty() {
            return Err(format!(
                "decode {field} left {} trailing bytes",
                input.len()
            ));
        }
        Ok(value)
    }

    /// 从同一最终块读取当前主钱包，并复查人员登记及钱包正反索引。
    pub async fn read_active_cid_account_id_at(
        storage: &crate::chain_runtime::ChainStorage,
        cid_number: &str,
    ) -> Result<Option<[u8; 32]>, String> {
        let Some(value) = storage.fetch(&dynamic::storage(
            storage.pallet_name(10)?, "AccountIdByCid",
            vec![dynamic::Value::from_bytes(cid_number.as_bytes())],
        )).await.map_err(|error| error.to_string())? else { return Ok(None) };
        let account = decode_all::<[u8; 32]>(value.encoded(), "AccountIdByCid")?;
        Ok(read_personal_wallet_at(storage, account).await?
            .and_then(|(cid, main)| (cid == cid_number && main == account).then_some(main)))
    }

    /// 主钱包和当前登记的两个副钱包均属于同一个 CID。
    pub(crate) fn is_current_cid_wallet(
        wallet: [u8; 32],
        main: [u8; 32],
        backups: Option<[[u8; 32]; 2]>,
    ) -> bool {
        wallet == main || backups.is_some_and(|accounts| {
            accounts[0] != accounts[1] && !accounts.contains(&main) && accounts.contains(&wallet)
        })
    }

    #[derive(Debug, PartialEq, Eq)]
    pub struct PersonalWallets {
        pub main: [u8; 32],
        pub backups: Option<[[u8; 32]; 2]>,
    }

    /// 在同一最终块核对人员登记和主、副钱包的正反索引。 / Verify the personal registration and all wallet links at one finalized block.
    pub async fn read_personal_wallet_at(
        storage: &crate::chain_runtime::ChainStorage,
        wallet: [u8; 32],
    ) -> Result<Option<(String, [u8; 32])>, String> {
        Ok(read_personal_wallets_at(storage, wallet).await?
            .map(|(cid, wallets)| (cid, wallets.main)))
    }

    pub async fn read_personal_wallets_at(
        storage: &crate::chain_runtime::ChainStorage,
        wallet: [u8; 32],
    ) -> Result<Option<(String, PersonalWallets)>, String> {
        let pallet = storage.pallet_name(10)?;
        let address = |entry, bytes: &[u8]| {
            dynamic::storage(pallet.clone(), entry, vec![dynamic::Value::from_bytes(bytes)])
        };
        let Some(reverse) = storage.fetch(&address("CidByAccountId", &wallet))
            .await.map_err(|error| error.to_string())? else { return Ok(None) };
        let cid = decode_all::<Vec<u8>>(reverse.encoded(), "CidByAccountId")?;
        let cid_text = std::str::from_utf8(&cid).map_err(|error| error.to_string())?;
        if !genesis::cid::number::parse_cid_number_parts(cid_text).is_ok_and(|parts|
            matches!(&parts.institution, b"CTZN" | b"NATP"))
            || !read_cid_record(storage, cid_text).await?.is_some_and(|record| record.status == 0 && record._revoked_at.is_none())
        {
            return Ok(None);
        }

        let Some(main) = storage.fetch(&address("AccountIdByCid", &cid))
            .await.map_err(|error| error.to_string())? else { return Ok(None) };
        let main = decode_all::<[u8; 32]>(main.encoded(), "AccountIdByCid")?;
        let backups = storage.fetch(&address("BackupAccountsByCid", &cid))
            .await.map_err(|error| error.to_string())?
            .map(|row| decode_all::<[[u8; 32]; 2]>(row.encoded(), "BackupAccountsByCid"))
            .transpose()?;
        if backups.is_some_and(|accounts| accounts[0] == accounts[1] || accounts.contains(&main))
            || !is_current_cid_wallet(wallet, main, backups)
        {
            return Ok(None);
        }
        for member in std::iter::once(main).chain(backups.into_iter().flatten()) {
            if member == wallet { continue }
            let Some(found) = storage.fetch(&address("CidByAccountId", &member))
                .await.map_err(|error| error.to_string())? else { return Ok(None) };
            if decode_all::<Vec<u8>>(found.encoded(), "CidByAccountId")? != cid {
                return Ok(None);
            }
        }
        Ok(Some((cid_text.to_owned(), PersonalWallets { main, backups })))
    }

    fn personal_binding_event_cid(variant: &str, mut fields: &[u8]) -> Result<Option<Vec<u8>>, String> {
        match variant {
            "CitizenIdentityRevoked" => {
                <[u8; 32]>::decode(&mut fields).map_err(|error| error.to_string())?;
            }
            "CidAccountIdRebound" | "CidRevoked" | "CidBackupsBound" | "CidOccupied" | "CidSelfOccupied" => {}
            _ => return Ok(None),
        }
        Vec::<u8>::decode(&mut fields).map(Some).map_err(|error| error.to_string())
    }

    pub(crate) fn personal_binding_events_changed(
        bytes: Vec<u8>,
        metadata: subxt::Metadata,
        cid: &str,
    ) -> Result<bool, String> {
        let mut records = bytes.as_slice();
        let codec::Compact(event_count) = codec::Compact::<u32>::decode(&mut records)
            .map_err(|error| error.to_string())?;
        let payload_len = records.len();
        let events = subxt::events::Events::<subxt::PolkadotConfig>::decode_from(bytes, metadata);
        let (mut count, mut consumed, mut changed) = (0u32, 0usize, false);
        for event in events.iter() {
            let event = event.map_err(|error| error.to_string())?;
            count += 1;
            consumed += event.bytes().len();
            if event.pallet_index() == 10
                && personal_binding_event_cid(event.variant_name(), event.field_bytes())?
                    .as_deref() == Some(cid.as_bytes())
            {
                changed = true;
            }
        }
        if count != event_count || consumed != payload_len {
            return Err("personal binding history events are malformed".into());
        }
        Ok(changed)
    }

    /// 逐块核对上次验到的最终块与当前块。即使钱包解绑后又绑回，换绑事件仍撤销原会话。
    pub(crate) async fn personal_binding_changed_since(
        view: &crate::chain_runtime::FinalizedChainView,
        height: u32,
        hash: [u8; 32],
        cid: &str,
    ) -> Result<bool, String> {
        if height > view.block_number {
            return Err("personal session checkpoint is ahead of the finalized chain".into());
        }
        if height == view.block_number {
            return if hash == view.block_hash.0 { Ok(false) } else { Err("personal session checkpoint mismatch".into()) };
        }
        let mut parent = subxt::utils::H256(hash);
        let mut decoding: Option<((u32, u32), subxt::Metadata)> = None;
        for number in (height + 1)..=view.block_number {
            let block_hash = view.rpc.chain_get_block_hash(Some(number.into())).await
                .map_err(|error| error.to_string())?.ok_or("personal binding history missing")?;
            let header = view.rpc.chain_get_header(Some(block_hash)).await
                .map_err(|error| error.to_string())?.ok_or("personal binding history header missing")?;
            if header.number != number || header.parent_hash != parent {
                return Err("personal binding history is discontinuous".into());
            }
            // 用父块上的 Runtime 解码执行事件。同一次回验内复用同版本元数据。
            let version = view.rpc.state_get_runtime_version(Some(parent)).await
                .map_err(|error| error.to_string())?;
            let version = (version.spec_version, version.transaction_version);
            let metadata = match &decoding {
                Some((cached, metadata)) if *cached == version => metadata.clone(),
                _ => {
                    let raw = view.rpc.state_get_metadata(Some(parent)).await
                        .map_err(|error| error.to_string())?.into_raw();
                    let metadata = decode_all::<subxt::Metadata>(&raw, "personal binding history metadata")?;
                    decoding = Some((version, metadata.clone()));
                    metadata
                }
            };
            let bytes = view.rpc.state_get_storage(
                &[
                    sp_crypto_hashing::twox_128(b"System"),
                    sp_crypto_hashing::twox_128(b"Events"),
                ].concat(),
                Some(block_hash),
            ).await.map_err(|error| error.to_string())?
                .ok_or("personal binding history events missing")?;
            if personal_binding_events_changed(bytes, metadata, cid)? {
                return Ok(true);
            }
            parent = block_hash;
        }
        if parent.0 != view.block_hash.0 {
            return Err("personal binding history does not reach the finalized head".into());
        }
        Ok(false)
    }

    /// 钱包必须同时出现在当前绑定集合及该 CID 的反向索引。
    pub(crate) async fn read_active_cid_number_by_account_id_at(
        storage: &crate::chain_runtime::ChainStorage,
        account: [u8; 32],
    ) -> Result<Option<Vec<u8>>, String> {
        Ok(read_personal_wallet_at(storage, account).await?.map(|(cid, _)| cid.into_bytes()))
    }

    /// 在调用方固定的最终区块读取链上竞选身份的姓、名；没有记录时返回空值。 / Read the on-chain candidate name at the caller's finalized block.
    pub async fn read_candidate_name_at(
        storage: &crate::chain_runtime::ChainStorage,
        cid: &str,
    ) -> Result<(String, String), String> {
        let Some(row) = storage.fetch(&dynamic::storage(
            storage.pallet_name(10)?, "CandidateIdentityByCid",
            vec![dynamic::Value::from_bytes(cid.as_bytes())],
        )).await.map_err(|error| error.to_string())? else { return Ok(Default::default()) };
        let candidate = decode_all::<RawCandidateIdentity>(row.encoded(), "CandidateIdentityByCid")?;
        Ok((
            String::from_utf8_lossy(&candidate.family_name).into_owned(),
            String::from_utf8_lossy(&candidate.given_name).into_owned(),
        ))
    }

    /// 读取最新 finalized CID 身份快照。 / Read the latest finalized CID identity snapshot.
    async fn read_cid_record(
        storage: &crate::chain_runtime::ChainStorage,
        cid_number: &str,
    ) -> Result<Option<RawCidRecord>, String> {
        Ok(match storage
            .fetch(&dynamic::storage(storage.pallet_name(10)?, "CidRegistry", vec![dynamic::Value::from_bytes(cid_number.as_bytes())]))
            .await
            .map_err(|e| format!("fetch CidRegistry {cid_number} failed: {e}"))?
        {
            Some(value) => Some(decode_all::<RawCidRecord>(
                value.encoded(),
                &format!("CidRegistry {cid_number}"),
            )?),
            None => None,
        })
    }

    pub struct FinalizedCitizenDirectory {
        pub registrars: std::collections::HashMap<String, Option<String>>,
        pub identity_levels: std::collections::HashMap<String, &'static str>,
    }

    pub async fn read_finalized_citizen_directory(
        cid_numbers: &[&str],
    ) -> Result<FinalizedCitizenDirectory, String> {
        let view = crate::chain_runtime::FinalizedChainView::connect().await?;
        let storage = view.storage();
        let pallet = storage.pallet_name(10)?;
        let supports_real_name = view.metadata().pallet_by_name(&pallet)
            .and_then(|pallet| pallet.storage())
            .and_then(|entries| entries.entry_by_name("RealNameIdentityByCid"))
            .is_some();
        let mut names = std::collections::HashMap::new();
        let mut directory = FinalizedCitizenDirectory {
            registrars: std::collections::HashMap::new(),
            identity_levels: std::collections::HashMap::new(),
        };
        for cid in cid_numbers {
            let record = read_cid_record(&storage, cid).await?;
            if let Some(record) = &record {
                let key = || vec![dynamic::Value::from_bytes(cid.as_bytes())];
                let level = if record.status == 1 {
                    "REVOKED"
                } else if record.status != 0 {
                    return Err(format!("unknown CID status {}", record.status));
                } else if storage.fetch(&dynamic::storage(pallet.as_str(), "CandidateIdentityByCid", key())).await
                    .map_err(|error| error.to_string())?.is_some() {
                    "CANDIDATE"
                } else if storage.fetch(&dynamic::storage(pallet.as_str(), "VotingIdentityByCid", key())).await
                    .map_err(|error| error.to_string())?.is_some() {
                    "VOTING"
                } else if supports_real_name && storage.fetch(
                    &dynamic::storage(pallet.as_str(), "RealNameIdentityByCid", key())
                ).await.map_err(|error| error.to_string())?.is_some() {
                    "REAL_NAME"
                } else {
                    "ANONYMOUS"
                };
                directory.identity_levels.insert((*cid).to_owned(), level);
            }
            let registrar = match record {
                Some(record) if !record.registrar_cid_number.is_empty()
                    && record.registrar_cid_number != b"SELF" =>
                {
                    let registrar = String::from_utf8(record.registrar_cid_number)
                        .map_err(|e| format!("invalid registrar CID: {e}"))?;
                    let name = if let Some(name) = names.get(&registrar) {
                        String::clone(name)
                    } else {
                        let name = match finalized_registrar_name(&registrar, view.block_hash.0).await {
                            Ok(name) => name,
                            Err(error) => {
                                tracing::warn!(%error, "resolve citizen registrar name failed");
                                registrar.clone()
                            }
                        };
                        names.insert(registrar, name.clone());
                        name
                    };
                    Some(name)
                }
                _ => None,
            };
            directory.registrars.insert((*cid).to_owned(), registrar);
        }
        Ok(directory)
    }

    pub async fn finalized_registrar_name(cid: &str, block_hash: [u8; 32]) -> Result<String, String> {
        let Some(inst) = crate::chain_runtime::institution_lookup_at(cid, Some(block_hash)).await? else {
            return Ok(cid.to_owned());
        };
        if crate::chain_runtime::is_tier1_registry(
            std::str::from_utf8(&inst.institution_code).unwrap_or_default(),
        ) {
            return Ok("联邦注册局".to_owned());
        }
        for name in [inst.full_name_zh, inst.full_name] {
            if let Ok(name) = String::from_utf8(name) {
                if !name.is_empty() {
                    return Ok(name);
                }
            }
        }
        Ok(cid.to_owned())
    }

    pub async fn read_finalized_citizen_identity(
        cid_number: &str,
    ) -> Result<FinalizedCitizenIdentity, String> {
        read_citizen_identity_at(cid_number, None).await
    }

    /// 在指定 finalized 区块读取 CID 身份快照；`None` 时先解析最新 finalized head。 / Read the CID identity snapshot in the specified finalized block; parse the latest finalized head first when `None`.
    pub async fn read_citizen_identity_at(
        cid_number: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<FinalizedCitizenIdentity, String> {
        let ws_url = super::chain_url::chain_ws_url()?;
        let rpc_client = super::chain_url::rpc_client(ws_url.as_str())
            .await
            .map_err(|e| format!("connect chain rpc for CID identity failed: {e}"))?;
        let rpc = LegacyRpcMethods::<PolkadotConfig>::new(rpc_client.clone());
        let client = OnlineClient::<PolkadotConfig>::from_rpc_client(rpc_client)
            .await
            .map_err(|e| format!("connect chain client for CID identity failed: {e}"))?;
        let finalized_hash = match block_hash {
            Some(hash) => subxt::utils::H256(hash),
            None => rpc
                .chain_get_finalized_head()
                .await
                .map_err(|e| format!("fetch finalized head for CID identity failed: {e}"))?,
        };
        let finalized_header = rpc
            .chain_get_header(Some(finalized_hash))
            .await
            .map_err(|e| format!("fetch finalized CID identity header failed: {e}"))?
            .ok_or_else(|| "finalized CID identity header missing".to_string())?;
        crate::chain_runtime::pin_state_metadata(&client, &rpc, finalized_hash).await?;
        let storage = crate::chain_runtime::ChainStorage::new(&client, finalized_hash);
        let cid_key = || vec![dynamic::Value::from_bytes(cid_number.as_bytes())];

        let chain_now_millis = storage
            .fetch(&dynamic::storage("Timestamp", "Now", Vec::new()))
            .await
            .map_err(|e| format!("fetch finalized Timestamp.Now failed: {e}"))?
            .map(|value| decode_all::<u64>(value.encoded(), "finalized Timestamp.Now"))
            .transpose()?;
        // 创世块没有 timestamp inherent，Timestamp.Now 缺失是 Substrate 的正常状态； / The creation block has no timestamp inherent, and the absence of Timestamp.Now is the normal state of Substrate;
        // 非创世 finalized 区块必须存在时间戳，否则授权有效期无法安全判定。 / The non-Genesis finalized block must have a timestamp, otherwise the validity of the authorization cannot be safely determined.
        let chain_now_millis = finalized_chain_now_millis(finalized_header.number, chain_now_millis)?;

        let cid_record = read_cid_record(&storage, cid_number).await?;
        let account_id = match storage
            .fetch(&dynamic::storage(storage.pallet_name(10)?, "AccountIdByCid", cid_key()))
            .await
            .map_err(|e| format!("fetch AccountIdByCid {cid_number} failed: {e}"))?
        {
            Some(value) => Some(decode_all::<[u8; 32]>(
                value.encoded(),
                &format!("AccountIdByCid {cid_number}"),
            )?),
            None => None,
        };
        let backups = storage
            .fetch(&dynamic::storage(storage.pallet_name(10)?, "BackupAccountsByCid", cid_key()))
            .await
            .map_err(|error| format!("fetch BackupAccountsByCid {cid_number} failed: {error}"))?
            .map(|value| decode_all::<[[u8; 32]; 2]>(value.encoded(), "BackupAccountsByCid"))
            .transpose()?;
        if let Some([first, second]) = backups {
            let main = account_id.ok_or_else(|| "backup binding has no main account".to_string())?;
            if main == first || main == second || first == second {
                return Err("duplicate CID wallet account".to_string());
            }
            for backup in [first, second] {
                let reverse = storage.fetch(&dynamic::storage(
                    storage.pallet_name(10)?, "CidByAccountId", vec![dynamic::Value::from_bytes(backup)],
                )).await.map_err(|error| error.to_string())?
                    .ok_or_else(|| "backup reverse binding missing".to_string())?;
                if decode_all::<Vec<u8>>(reverse.encoded(), "CidByAccountId")? != cid_number.as_bytes() {
                    return Err("backup reverse binding mismatch".to_string());
                }
            }
        }
        // 身份版本：ValueQuery，键不存在即 0（尚未建立任何身份）。 / Identity version: ValueQuery, the key does not exist, that is, 0 (no identity has been established).
        let identity_version = match storage
            .fetch(&dynamic::storage(
                storage.pallet_name(10)?,
                "VotingEligibilityVersionCount",
                cid_key(),
            ))
            .await
            .map_err(|e| format!("fetch VotingEligibilityVersionCount {cid_number} failed: {e}"))?
        {
            Some(value) => decode_all::<u64>(
                value.encoded(),
                &format!("VotingEligibilityVersionCount {cid_number}"),
            )?,
            None => 0,
        };
        let pallet_name = storage.pallet_name(10)?;
        let supports_real_name = client.metadata().pallet_by_name(&pallet_name)
            .and_then(|pallet| pallet.storage())
            .and_then(|entries| entries.entry_by_name("RealNameIdentityByCid"))
            .is_some();
        let real_name = if supports_real_name {
            storage.fetch(&dynamic::storage(pallet_name, "RealNameIdentityByCid", cid_key()))
                .await
                .map_err(|error| format!("fetch RealNameIdentityByCid failed: {error}"))?
                .map(|value| decode_all::<[u8; 32]>(value.encoded(), "RealNameIdentityByCid"))
                .transpose()?
        } else {
            None
        };
        let voting = read_voting_identity_at(&storage, cid_number).await?;
        let candidate = match storage
            .fetch(&dynamic::storage(
                storage.pallet_name(10)?,
                "CandidateIdentityByCid",
                cid_key(),
            ))
            .await
            .map_err(|e| format!("fetch CandidateIdentityByCid {cid_number} failed: {e}"))?
        {
            Some(value) => {
                let raw: RawCandidateIdentity = decode_all(
                    value.encoded(),
                    &format!("CandidateIdentityByCid {cid_number}"),
                )?;
                Some(FinalizedCandidateIdentity {
                    birth_province_code: raw.birth_province_code,
                    birth_city_code: raw.birth_city_code,
                    birth_town_code: raw.birth_town_code,
                    family_name: raw.family_name,
                    given_name: raw.given_name,
                    citizen_sex: raw.citizen_sex,
                    birth_date: raw.birth_date,
                })
            }
            None => None,
        };

        let (cid_status, registrar_cid_number, commitment, province, city) = match cid_record {
            None => (
                FinalizedCidStatus::Missing,
                None,
                None,
                Vec::new(),
                Vec::new(),
            ),
            Some(record) => {
                let status = match record.status {
                    0 => FinalizedCidStatus::Active,
                    1 => FinalizedCidStatus::Revoked,
                    other => {
                        return Err(format!(
                            "CidRegistry {cid_number} has unknown status {other}"
                        ));
                    }
                };
                (
                    status,
                    Some(record.registrar_cid_number),
                    Some(record.commitment),
                    record.residence_province_code,
                    record.residence_city_code,
                )
            }
        };

        validate_binding_closure(
            &storage,
            cid_number,
            cid_status,
            account_id,
            voting.is_some(),
            candidate.is_some(),
        )
        .await?;

        Ok(FinalizedCitizenIdentity {
            genesis_hash: client.genesis_hash().0,
            finalized_block_hash: finalized_hash.0,
            finalized_block_number: finalized_header.number,
            chain_now_seconds: chain_now_millis / 1000,
            cid_status,
            registrar_cid_number,
            commitment,
            identity_version,
            residence_province_code: province,
            residence_city_code: city,
            account_id,
            backups,
            supports_real_name,
            real_name,
            voting,
            candidate,
        })
    }

    fn finalized_chain_now_millis(
        finalized_block_number: u32,
        chain_now_millis: Option<u64>,
    ) -> Result<u64, String> {
        match (finalized_block_number, chain_now_millis) {
            (_, Some(value)) => Ok(value),
            (0, None) => Ok(0),
            (_, None) => Err("finalized Timestamp.Now missing outside genesis".to_string()),
        }
    }

    /// 在调用方已经固定的 storage 视图读取投票身份，供全量地域枚举与完整快照共用。 / Read the voting identity in the storage view that has been fixed by the caller, so that the full geographical enumeration can be shared with the complete snapshot.
    pub(crate) async fn read_voting_identity_at(
        storage: &crate::chain_runtime::ChainStorage,
        cid_number: &str,
    ) -> Result<Option<FinalizedVotingIdentity>, String> {
        let voting = match storage
            .fetch(&dynamic::storage(
                storage.pallet_name(10)?,
                "VotingIdentityByCid",
                vec![dynamic::Value::from_bytes(cid_number.as_bytes())],
            ))
            .await
            .map_err(|e| format!("fetch VotingIdentityByCid {cid_number} failed: {e}"))?
        {
            Some(value) => {
                let raw: RawVotingIdentity = decode_all(
                    value.encoded(),
                    &format!("VotingIdentityByCid {cid_number}"),
                )?;
                Some(FinalizedVotingIdentity {
                    passport_valid_from: raw.passport_valid_from,
                    passport_valid_until: raw.passport_valid_until,
                    citizen_status: raw.citizen_status,
                    residence_province_code: raw.residence_province_code,
                    residence_city_code: raw.residence_city_code,
                    residence_town_code: raw.residence_town_code,
                })
            }
            None => None,
        };
        Ok(voting)
    }

    async fn validate_binding_closure(
        storage: &crate::chain_runtime::ChainStorage,
        cid_number: &str,
        cid_status: FinalizedCidStatus,
        account_id: Option<[u8; 32]>,
        has_voting: bool,
        has_candidate: bool,
    ) -> Result<(), String> {
        if cid_status == FinalizedCidStatus::Missing {
            if account_id.is_some() || has_voting || has_candidate {
                return Err(format!(
                    "CID {cid_number} missing registry record but identity storage still exists"
                ));
            }
            return Ok(());
        }
        let account_id =
            account_id.ok_or_else(|| format!("CID {cid_number} account binding missing"))?;
        let reverse = storage
            .fetch(&dynamic::storage(
                storage.pallet_name(10)?,
                "CidByAccountId",
                vec![dynamic::Value::from_bytes(account_id)],
            ))
            .await
            .map_err(|e| format!("fetch CidByAccountId for {cid_number} failed: {e}"))?
            .ok_or_else(|| format!("CID {cid_number} reverse account binding missing"))
            .and_then(|value| {
                decode_all::<Vec<u8>>(value.encoded(), &format!("CidByAccountId for {cid_number}"))
            })?;
        if reverse.as_slice() != cid_number.as_bytes() {
            return Err(format!("CID {cid_number} reverse account binding mismatch"));
        }
        if has_candidate && !has_voting {
            return Err(format!(
                "CID {cid_number} candidate identity exists without voting identity"
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        chain_tests!(chain_identity);
    }
}
