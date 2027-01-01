//! 清算行网络身份。岗位签名密钥仅归 keystore，网络私钥不返回 WebView。
use base64::{engine::general_purpose::STANDARD, Engine};
use nodedesktop::security;
use rustls::{
    pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer, ServerName},
    server::{ParsedCertificate, WebPkiClientVerifier},
    sign::{CertifiedKey, SingleCertAndKey},
    RootCertStore, ServerConfig,
};
use serde::{Deserialize, Serialize};
use std::{
    net::SocketAddr,
    path::Path,
    sync::{Arc, Mutex, Weak},
};
use zeroize::Zeroizing;

const FILE: &str = "offbank-https.json";
type Secret = Zeroizing<Vec<u8>>;
type Result<T> = std::result::Result<T, String>;
static CHANGE: Mutex<()> = Mutex::new(());
static LIVE: Mutex<Option<Weak<crate::Endpoint>>> = Mutex::new(None);
static PREVIEW: Mutex<Option<Preview>> = Mutex::new(None);

struct Preview {
    profile: Profile,
    key: Secret,
    started: std::time::Instant,
}

/// 待接管记录与现用配置共用一次原子写入，私钥沿用系统凭据存储。
#[derive(Serialize, Deserialize)]
struct Pending {
    profile: Profile,
    tx_hash: String,
    genesis_hash: String,
    peer: String,
    registration: [u8; 32],
    cursor: u32,
    expires_at: u64,
    confirmed_at: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateStatus {
    cid: String,
    tx_hash: String,
    state: UpdateState,
    reason: Option<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum UpdateState {
    Waiting,
    Applying,
    Applied,
    Failed,
}

#[derive(Default)]
struct Saved {
    active: Option<Profile>,
    pending: Option<Pending>,
    result: Option<UpdateStatus>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Active,
    Probe,
    Inactive,
}

/// 仅保存公有证书链及系统保护的密文或钥匙串引用。
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Credential {
    chain: Vec<String>,
    protected: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub cid: String,
    pub domain: String,
    pub port: u16,
    pub listen: SocketAddr,
    pub enabled: bool,
    server: Credential,
    client: Option<Credential>,
    roots: Vec<String>,
    #[serde(skip)]
    mode: Mode,
    #[serde(skip)]
    active_client: std::sync::OnceLock<CertifiedKey>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    domain: String,
    port: u16,
    listen: SocketAddr,
    enabled: bool,
    client: bool,
    trusted: bool,
    running: bool,
    funds: bool,
    keychain: bool,
    certificate_present: bool,
    private_key_present: bool,
    update: Option<UpdateStatus>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub cid: String,
    pub domain: String,
    pub port: u16,
    pub listen: SocketAddr,
    pub enabled: bool,
    // 文本仅在本机 IPC 内传入，配置中只持久化证书与系统凭据引用。
    pub certificate: Option<String>,
    pub private_key: Option<String>,
    pub action: Action,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Start,
    Stop,
    Reload,
    Server,
    Register,
    Preview,
    Restore,
    Keychain,
    Client,
    Trust,
}

/// 私钥导入只接受原生文件选择器返回的路径。证书仅保留解析后的 DER。
fn certificates(bytes: &[u8]) -> Result<Vec<String>> {
    if bytes
        .windows(b"PRIVATE KEY-----".len())
        .any(|s| s == b"PRIVATE KEY-----")
    {
        return Err("证书文件不得包含私钥".into());
    }
    let mut chain = Vec::new();
    for item in CertificateDer::pem_slice_iter(bytes) {
        let der = item.map_err(|_| "证书格式错误")?;
        chain.push(STANDARD.encode(der.as_ref()));
    }
    if chain.is_empty() || chain.len() > 16 {
        return Err("证书链长度无效".into());
    }
    Ok(chain)
}

fn decode(chain: &[String]) -> Result<Vec<CertificateDer<'static>>> {
    use x509_parser::prelude::{FromDer, X509Certificate};
    chain
        .iter()
        .map(|text| {
            let bytes = STANDARD.decode(text).map_err(|_| "证书编码错误")?;
            let (rest, cert) = X509Certificate::from_der(&bytes).map_err(|_| "证书不可读")?;
            if !rest.is_empty() || !cert.validity().is_valid() {
                return Err("证书未生效或已过期".into());
            }
            Ok(CertificateDer::from(bytes))
        })
        .collect()
}

fn identity(chain: &[String], pem: &[u8], domain: Option<&str>) -> Result<CertifiedKey> {
    use x509_parser::prelude::{FromDer, X509Certificate};
    let certs = decode(chain)?;
    let leaf = certs.first().ok_or("缺少身份证书")?;
    let (_, cert) = X509Certificate::from_der(leaf.as_ref()).map_err(|_| "证书不可读")?;
    if cert.is_ca() || cert.subject() == cert.issuer() {
        return Err("不能使用 CA 或自签证书作为网络身份".into());
    }
    if let Some(usage) = cert.extended_key_usage().map_err(|_| "证书用途无效")? {
        let permitted = if domain.is_some() {
            usage.value.server_auth
        } else {
            usage.value.client_auth
        };
        if !permitted && !usage.value.any {
            return Err("证书用途不匹配".into());
        }
    }
    if let Some(host) = domain {
        let server = ServerName::try_from(host).map_err(|_| "域名无效")?;
        let parsed = ParsedCertificate::try_from(leaf).map_err(|_| "证书解析失败")?;
        rustls::client::verify_server_name(&parsed, &server).map_err(|_| "证书不匹配公网域名")?;
    }
    let mut keys = PrivateKeyDer::pem_slice_iter(pem);
    let key = Zeroizing::new(keys.next().ok_or("缺少 PEM 私钥")?.map_err(|_| "私钥格式错误")?);
    if let Some(extra) = keys.next() {
        if let Ok(extra) = extra {
            drop(Zeroizing::new(extra));
        }
        return Err("只能导入一把私钥".into());
    }
    let signing = rustls::crypto::ring::sign::any_supported_type(&key).map_err(|_| "无法加载 TLS 私钥")?;
    let pair = CertifiedKey::new(certs, signing);
    pair.keys_match().map_err(|_| "私钥与证书不匹配")?;
    Ok(pair)
}

#[cfg(target_os = "macos")]
mod vault {
    use super::*;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    const SERVICE: &str = "citizenchain.offbank.tls";
    // 公网源站身份由系统钥匙串独立保管，不与经营工作台共用。
    pub(super) const ORIGIN_SERVICE: &str = "com.cloudflare.offbanks.tls";

    pub(super) fn seal(name: &str, key: &[u8]) -> Result<String> {
        let account = format!("{}-{}", name, hex::encode(rand::random::<[u8; 16]>()));
        set_generic_password(SERVICE, &account, key).map_err(|_| "钥匙串写入失败")?;
        Ok(account)
    }

    pub(super) fn open(name: &str, value: &str, domain: Option<&str>) -> Result<Secret> {
        if value == "cloudflare" {
            let host = domain.ok_or("源站私钥不得用于银行间客户端")?;
            let encoded = Zeroizing::new(
                get_generic_password(ORIGIN_SERVICE, host)
                    .map_err(|_| "未找到该域名的源站钥匙串项目")?,
            );
            return STANDARD
                .decode(encoded.as_slice())
                .map(Zeroizing::new)
                .map_err(|_| "源站钥匙串格式错误".into());
        }
        if !value.starts_with(&format!("{name}-")) {
            return Err("钥匙串身份不符".into());
        }
        get_generic_password(SERVICE, value)
            .map(Zeroizing::new)
            .map_err(|_| "网络钥匙串不可用".into())
    }

    pub(super) fn retire(value: &str) {
        // 仅回收本模块创建的版本。外部既有钥匙串项目不归本模块删除。
        if value != "cloudflare" && delete_generic_password(SERVICE, value).is_err() {
            log::warn!("旧网络身份未能从钥匙串移除");
        }
    }
}

#[cfg(target_os = "windows")]
mod vault {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    use zeroize::Zeroize;

    fn protect(name: &str, input: &[u8], encrypt: bool) -> Result<Secret> {
        if input.is_empty() || input.len() > 131072 {
            return Err("DPAPI 凭据长度无效".into());
        }
        let blob = |s: &[u8]| CRYPT_INTEGER_BLOB {
            cbData: s.len() as u32,
            pbData: s.as_ptr().cast_mut(),
        };
        let data = blob(input);
        let scope = blob(name.as_bytes());
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        // 输入在调用期间保持有效。采用当前用户 DPAPI，输出由系统分配且必须用 LocalFree 释放。
        unsafe {
            let ok = if encrypt {
                CryptProtectData(
                    &data,
                    null(),
                    &scope,
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &data,
                    null_mut(),
                    &scope,
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            };
            if ok == 0 || output.pbData.is_null() {
                return Err("当前用户 DPAPI 身份不可用".into());
            }
            let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let result = Zeroizing::new(bytes.to_vec());
            bytes.zeroize();
            LocalFree(output.pbData.cast());
            Ok(result)
        }
    }
    pub(super) fn seal(name: &str, key: &[u8]) -> Result<String> {
        Ok(STANDARD.encode(protect(name, key, true)?.as_slice()))
    }
    pub(super) fn open(name: &str, value: &str, _: Option<&str>) -> Result<Secret> {
        protect(name, &STANDARD.decode(value).map_err(|_| "密文错误")?, false)
    }
    pub(super) fn retire(_: &str) {}
}

#[cfg(target_os = "linux")]
mod vault {
    use super::*;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    // systemd 用户凭据仅通过管道输入输出。系统不支持时禁止退回明文存储。
    fn transform(name: &str, data: &[u8], action: &str) -> Result<Secret> {
        if data.is_empty() || data.len() > 131072 {
            return Err("系统凭据长度无效".into());
        }
        let mut child = Command::new("/usr/bin/systemd-creds")
            .args([
                "--user",
                "--no-ask-password",
                &format!("--name={name}"),
                action,
                "-",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "需要支持用户凭据的 systemd-creds")?;
        let written = child.stdin.take().ok_or("凭据输入不可用")?.write_all(data);
        let result = child.wait_with_output().map_err(|_| "系统凭据服务失败")?;
        let bytes = Zeroizing::new(result.stdout);
        if written.is_err() || !result.status.success() || bytes.is_empty() {
            return Err("systemd 用户凭据不可用".into());
        }
        Ok(bytes)
    }
    pub(super) fn seal(name: &str, key: &[u8]) -> Result<String> {
        Ok(STANDARD.encode(transform(name, key, "encrypt")?.as_slice()))
    }
    pub(super) fn open(name: &str, value: &str, _: Option<&str>) -> Result<Secret> {
        transform(name, &STANDARD.decode(value).map_err(|_| "密文错误")?, "decrypt")
    }
    pub(super) fn retire(_: &str) {}
}

impl Saved {
    fn load(dir: &Path) -> Result<Self> {
        let Some(text) = security::read_text(&dir.join(FILE))? else {
            return Ok(Self::default());
        };
        let mut values: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&text).map_err(|_| "清算行 HTTPS 设置损坏")?;
        let parse_error = |_| "清算行 HTTPS 设置损坏";
        let pending = values.remove("pending").map(serde_json::from_value).transpose().map_err(parse_error)?;
        let result = values.remove("update_result").map(serde_json::from_value).transpose().map_err(parse_error)?;
        let active = if values.is_empty() {
            None
        } else {
            let profile: Profile = serde_json::from_value(values.into()).map_err(parse_error)?;
            profile.authority()?;
            Some(profile)
        };
        Ok(Self {active, pending, result})
    }

    fn write(&self, dir: &Path) -> Result<()> {
        let mut values = match &self.active {
            Some(active) => serde_json::to_value(active).map_err(|_| "设置编码失败")?
                .as_object().cloned().ok_or("设置编码失败")?,
            None => serde_json::Map::new(),
        };
        if let Some(pending) = &self.pending {
            values.insert("pending".into(), serde_json::to_value(pending).map_err(|_| "设置编码失败")?);
        }
        if let Some(result) = &self.result {
            values.insert("update_result".into(), serde_json::to_value(result).map_err(|_| "设置编码失败")?);
        }
        security::write_secret_text_atomic(&dir.join(FILE), &serde_json::Value::Object(values).to_string())
    }
}

impl Profile {
    pub fn load(dir: &Path) -> Result<Option<Self>> {
        Ok(Saved::load(dir)?.active)
    }

    #[cfg(test)]
    fn persist(&self, dir: &Path, imported: bool) -> Result<()> {
        self.authority()?;
        // 即便证书已过期也应允许停用，导入和启用时必须先验证完整配置。
        if self.enabled || imported {
            self.server_config()?;
        }
        self.write(dir)
    }

    pub fn write(&self, dir: &Path) -> Result<()> {
        let mut saved = Saved::load(dir)?;
        if saved.pending.is_some() { return Err("端点修改尚待接管".into()); }
        saved.active = Some(self.clone());
        saved.result = None;
        saved.write(dir)
    }

    // 服务端换证不改变银行间身份，信任根或客户端变化必须重新核验。
    pub fn same_business(&self, other: &Self) -> bool {
        self.cid == other.cid && self.domain == other.domain && self.port == other.port
            && self.listen == other.listen && self.roots == other.roots && self.client == other.client
    }

    /// 预检私钥只在内存中，未取得链上最终确认前只开放身份探测。
    pub fn probe_only(&self) -> bool { self.mode != Mode::Active || self.server.protected.is_empty() }

    pub(crate) fn matches_probe(&self, candidate: &Self) -> bool {
        self.mode == Mode::Probe && self.same_business(candidate)
            && self.server == candidate.server
    }

    pub fn authority(&self) -> Result<String> {
        validate(&self.cid, &self.domain, self.port, self.listen)
    }

    fn key(&self, client: bool) -> Result<Secret> {
        let (value, host) = if client {
            (
                &self.client.as_ref().ok_or("未导入银行间客户端证书")?.protected,
                None,
            )
        } else {
            (&self.server.protected, Some(self.domain.as_str()))
        };
        vault::open(&label(&self.cid, client), value, host)
    }

    fn trust(&self) -> Result<RootCertStore> {
        use x509_parser::prelude::{FromDer, X509Certificate};
        let mut roots = RootCertStore::empty();
        for der in decode(&self.roots)? {
            let (_, ca) = X509Certificate::from_der(der.as_ref()).map_err(|_| "无效的信任根")?;
            if !ca.is_ca() {
                return Err("请选择 CA 证书".into());
            }
            roots.add(der).map_err(|_| "无法加载信任根")?;
        }
        Ok(roots)
    }

    // 每次启动或换证都读取固定源站文件，不使用配置中缓存的过期证书。
    pub fn prepare(&mut self) -> Result<(Arc<ServerConfig>, bool)> {
        if self.server.protected != "cloudflare" {return self.server_config();}
        self.prepare_origin(origin_chain, |profile|profile.key(false))
    }

    fn prepare_origin(&mut self, read: impl FnOnce() -> Result<Vec<String>>,
        unlock: impl FnOnce(&Self) -> Result<Secret>) -> Result<(Arc<ServerConfig>,bool)> {
        origin_address(&self.domain, self.port, self.listen)?;
        self.server.chain = read()?;
        let key = unlock(self)?;
        self.build_server(&key)
    }

    pub fn server_config(&self) -> Result<(Arc<ServerConfig>, bool)> {
        // 保留旧配置供本机停用和换证，但绝不以管理域名启动资金监听。
        funding_endpoint(&self.domain,self.port,self.listen)?;
        let key = self.key(false)?;
        self.build_server(&key)
    }

    pub fn outer_gateway(&self) -> bool {
        self.mode != Mode::Inactive && crate::relay::is_default(&self.domain,self.port)
            && (self.server.protected=="cloudflare"
                || std::env::var_os("CITIZENCHAIN_OFFBANK_RELAY_GATEWAY").is_some_and(|value|value=="1"))
    }

    pub fn tls_leaf(&self) -> Result<CertificateDer<'static>> {
        decode(&self.server.chain)?.into_iter().next().ok_or("缺少服务端证书".into())
    }

    // 内层身份属于本机，边缘 TLS 证书不参与资金握手。
    pub fn relay_server(&self) -> Result<(Arc<ServerConfig>,CertificateDer<'static>)> {
        let cert=rcgen::generate_simple_self_signed(vec![self.domain.clone()]).map_err(|_|"清算行证书生成失败")?;
        let der=cert.cert.der().clone();
        let key=Zeroizing::new(rustls::pki_types::PrivateKeyDer::Pkcs8(
            rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der())));
        let signing=rustls::crypto::ring::sign::any_supported_type(&key)
            .map_err(|_|"无法加载内层 TLS 私钥")?;
        let pair=CertifiedKey::new(vec![der.clone()],signing);
        pair.keys_match().map_err(|_|"内层 TLS 证书与私钥不符")?;
        let (tls,_)=self.server_pair(pair)?;
        Ok((tls,der))
    }

    fn build_server(&self, key: &[u8]) -> Result<(Arc<ServerConfig>, bool)> {
        self.server_pair(identity(&self.server.chain,key,Some(&self.domain))?)
    }

    fn server_pair(&self,server:CertifiedKey) -> Result<(Arc<ServerConfig>, bool)> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let builder = ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|_| "TLS 版本不可用")?;
        let roots = self.trust()?;
        let trusted = !roots.is_empty();
        let builder = if trusted {
            let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider)
                .allow_unauthenticated()
                .build()
                .map_err(|_| "客户端信任根无效")?;
            builder.with_client_cert_verifier(verifier)
        } else {
            // 未配置客户端 CA 时仅关闭双向证书身份，钱包仍须通过资金就绪校验。
            builder.with_no_client_auth()
        };
        if self.client.is_some() && self.active_client.get().is_none() {
            self.active_client
                .set(self.client_key()?)
                .map_err(|_| "客户端身份重复初始化")?;
        }
        let config = builder.with_cert_resolver(Arc::new(SingleCertAndKey::from(server)));
        Ok((Arc::new(config), trusted))
    }

    fn client_key(&self) -> Result<CertifiedKey> {
        let client = self.client.as_ref().ok_or("未配置银行间客户端身份")?;
        let key = self.key(true)?;
        let pair = identity(&client.chain, &key, None)?;
        let chain = &pair.cert;
        if public_key(&decode(&self.server.chain)?)? == public_key(chain)? {
            return Err("银行间客户端与源站必须使用不同密钥".into());
        }
        let verifier = WebPkiClientVerifier::builder_with_provider(
            Arc::new(self.trust()?),
            Arc::new(rustls::crypto::ring::default_provider()),
        )
        .build()
        .map_err(|_| "无效的客户端信任根")?;
        verifier
            .verify_client_cert(&chain[0], &chain[1..], rustls::pki_types::UnixTime::now())
            .map_err(|_| "银行间客户端证书不受信任")?;
        Ok(pair)
    }

    pub(crate) fn can_deliver(&self) -> bool {
        self.active_client.get().is_some() && self.client.as_ref().is_some_and(|c| decode(&c.chain).is_ok())
    }

    /// 回查使用银行已启用的网络客户端身份，按正常 HTTPS 规则验证回查主机。
    pub(crate) fn merchant(&self) -> Result<rustls::ClientConfig> {
        let client = self.active_client.get().ok_or("银行回查客户端身份未启用")?.clone();
        let roots = self.trust()?;
        if roots.is_empty() {
            return Err("银行回查缺少服务端信任根".into());
        }
        Ok(rustls::ClientConfig::builder_with_provider(
            Arc::new(rustls::crypto::ring::default_provider()),
        )
        .with_safe_default_protocol_versions()
        .map_err(|_| "TLS 版本不可用")?
        .with_root_certificates(roots)
        .with_client_cert_resolver(Arc::new(SingleCertAndKey::from(client))))
    }

    // 默认入口的证书锚来自已登记 PeerId 对本次挑战的签名，客户端身份沿用银行间 mTLS。
    pub(crate) fn interbank_relay(&self, leaf:CertificateDer<'static>) -> Result<rustls::ClientConfig> {
        if !self.can_deliver() {return Err("银行间客户端身份不可用".into());}
        let client=self.active_client.get().ok_or("银行间客户端身份未启用")?.clone();
        let mut roots=RootCertStore::empty();
        roots.add(leaf).map_err(|_|"银行证书无效")?;
        Ok(rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions().map_err(|_|"TLS 版本不可用")?
            .with_root_certificates(roots)
            .with_client_cert_resolver(Arc::new(SingleCertAndKey::from(client))))
    }

    pub(crate) fn interbank(&self, server: &str) -> Result<rustls::ClientConfig> {
        if !self.can_deliver() {
            return Err("银行间客户端身份不可用".into());
        }
        let client = self.active_client.get().ok_or("银行间客户端身份未启用")?.clone();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(
            Arc::new(self.trust()?),
            provider.clone(),
        )
        .build()
        .map_err(|_| "银行间服务端信任根无效")?;
        let peer = PeerVerifier {
            verifier,
            pin: server.to_owned(),
        };
        Ok(rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| "TLS 版本不可用")?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(peer))
            .with_client_cert_resolver(Arc::new(SingleCertAndKey::from(client))))
    }
}

// 在 rustls 的完整证书链、域名和握手签名验证上增加登记指纹检查。
// 在发送任何跨行请求正文之前完成，不能只检查 HTTP 响应。
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
#[derive(Debug)]
struct PeerVerifier {
    verifier: Arc<rustls::client::WebPkiServerVerifier>,
    pin: String,
}

impl ServerCertVerifier for PeerVerifier {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        rest: &[CertificateDer<'_>],
        host: &ServerName<'_>,
        ocsp: &[u8],
        now: rustls::pki_types::UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let proof = self.verifier.verify_server_cert(cert, rest, host, ocsp, now)?;
        if hex::encode(sp_io::hashing::sha2_256(cert.as_ref())) != self.pin {
            return Err(rustls::Error::General("对端服务证书不符".into()));
        }
        Ok(proof)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.verifier.verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.verifier.verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.verifier.supported_verify_schemes()
    }
}

pub const MANAGEMENT_HOST: &str = "offbank.crcfrcn.com";
use onapp_offbank::operations::settlement::FUNDING_HOST;

fn funding_endpoint(domain: &str, port: u16, listen: SocketAddr) -> Result<()> {
    if domain.eq_ignore_ascii_case(MANAGEMENT_HOST) ||
       (domain == FUNDING_HOST && (port != 443 || listen != SocketAddr::from(([127,0,0,1],8443)))) {
        return Err("管理与资金端点必须隔离，请使用独立资金域名及回环监听".into());
    }
    Ok(())
}

pub(crate) fn validate(cid: &str, domain: &str, port: u16, listen: SocketAddr) -> Result<String> {
    let normalized = genesis::cid::number::validate_cid_number_format(cid).map_err(|_| "无效机构 CID")?;
    if normalized != cid || listen.port() == 0 || listen.ip().is_multicast() {
        return Err("机构或监听地址无效".into());
    }
    crate::health::authority(domain, port).ok_or_else(|| "公网域名或端口无效".into())
}

fn label(cid: &str, client: bool) -> String {
    format!("offbank-{}-{cid}", if client { "client" } else { "server" })
}

/// 命令只在本机节点进程传递。启动回执必须晚于真实绑定，停止回执必须晚于释放端口。
pub struct Change {
    pub profile: Profile,
    pub config: Option<(Arc<ServerConfig>, bool)>,
    pub save: bool,
    pub reply: std::sync::mpsc::Sender<Result<()>>,
}

type Sender = futures::channel::mpsc::UnboundedSender<Change>;
static CONTROL: Mutex<Option<(std::path::PathBuf, Sender)>> = Mutex::new(None);

pub fn attach(dir: &Path) -> Result<futures::channel::mpsc::UnboundedReceiver<Change>> {
    let mut slot = CONTROL.lock().map_err(|_| "清算行控制锁异常")?;
    if slot.as_ref().is_some_and(|(_,tx)| !tx.is_closed()) {
        return Err("清算行控制任务已启动".into());
    }
    let (tx, rx) = futures::channel::mpsc::unbounded();
    *slot = Some((dir.to_owned(), tx));
    Ok(rx)
}

fn apply(dir: &Path, mut profile: Profile, imported: bool, save: bool) -> Result<()> {
    profile.authority()?;
    let config = if profile.enabled || imported || profile.outer_gateway() {
        Some(profile.prepare()?)
    } else { None };
    apply_config(dir, profile, config, save)
}

fn apply_config(dir: &Path, profile: Profile, config: Option<(Arc<ServerConfig>, bool)>, save: bool) -> Result<()> {
    let tx = CONTROL.lock().map_err(|_| "清算行控制锁异常")?.as_ref()
        .filter(|(base,_)| base == dir).map(|(_,tx)|tx.clone()).ok_or("本机节点未运行")?;
    let (reply, result) = std::sync::mpsc::channel();
    tx.unbounded_send(Change {profile, config, save, reply}).map_err(|_| "本机节点已停止")?;
    result.recv().map_err(|_| "清算行控制任务已退出")?
}

fn live() -> Result<Option<Arc<crate::Endpoint>>> {
    Ok(LIVE.lock().map_err(|_| "服务状态不可用")?.as_ref().and_then(Weak::upgrade))
}

fn restore_active(dir: &Path, saved: &Saved, candidate: &Profile) -> Result<()> {
    if let Some(active) = &saved.active {
        apply(dir, active.clone(), false, false)
    } else {
        let mut inactive = candidate.clone();
        inactive.enabled = false;
        inactive.mode = Mode::Inactive;
        apply_config(dir, inactive, None, false)
    }
}

fn restore_preview(dir: &Path, cid: &str) -> Result<Status> {
    let mut slot = PREVIEW.lock().map_err(|_| "端点测试不可用")?;
    if let Some(preview) = slot.as_ref() {
        if preview.profile.cid != cid { return Err("端点测试机构不符".into()); }
        restore_active(dir, &Saved::load(dir)?, &preview.profile)?;
        slot.take();
    }
    status(dir, cid)
}

fn expire_preview(dir: &Path, cid: &str, started: std::time::Instant) -> Result<()> {
    let _guard = CHANGE.lock().map_err(|_| "清算行修改锁异常")?;
    let current = PREVIEW.lock().map_err(|_| "端点测试不可用")?.as_ref()
        .is_some_and(|candidate| candidate.profile.cid == cid && candidate.started == started);
    if current { restore_preview(dir, cid)?; }
    Ok(())
}

/// 只在交易验签后、首次广播前保存候选。磁盘上的现用配置始终可供重启加载。
pub(crate) fn record_update(
    dir: &Path, identity: &crate::health::Identity, domain: &str, port: u16,
    registration: [u8; 32], tx_hash: String, cursor: u32, expires_at: u64,
) -> Result<()> {
    let _guard = CHANGE.lock().map_err(|_| "清算行修改锁异常")?;
    let mut saved = Saved::load(dir)?;
    if saved.pending.is_some() { return Err("端点修改尚待接管".into()); }
    let mut slot = PREVIEW.lock().map_err(|_| "端点测试不可用")?;
    let preview = slot.as_ref().filter(|p| p.profile.cid == identity.offbank_cid &&
        p.profile.domain == domain && p.profile.port == port).ok_or("请重新进行端点自测")?;
    let mut profile = preview.profile.clone();
    profile.mode = Mode::Active;
    let reference = vault::seal(&label(&profile.cid, false), &preview.key)?;
    profile.server.protected.clone_from(&reference);
    saved.pending = Some(Pending {profile, tx_hash, genesis_hash: identity.genesis_hash.clone(), peer: identity.peer_id.clone(),
        registration, cursor, expires_at, confirmed_at:None});
    if let Err(error) = saved.write(dir) {
        vault::retire(&reference);
        return Err(error);
    }
    slot.take();
    Ok(())
}

fn pending_status(pending: &Pending, state: UpdateState, reason: Option<String>) -> UpdateStatus {
    UpdateStatus {cid:pending.profile.cid.clone(), tx_hash:pending.tx_hash.clone(), state, reason}
}

fn retire_server(profile: &Profile) {
    if profile.server.protected.starts_with(&format!("{}-", label(&profile.cid, false))) {
        vault::retire(&profile.server.protected);
    }
}

fn reject_update(dir: &Path, mut saved: Saved, reason: String) -> Result<()> {
    let pending = saved.pending.take().ok_or("缺少待接管端点")?;
    restore_active(dir, &saved, &pending.profile)?;
    saved.result = Some(pending_status(&pending, UpdateState::Failed, Some(reason)));
    saved.write(dir)?;
    retire_server(&pending.profile);
    Ok(())
}

fn commit_update(saved: &Saved, endpoint: &crate::Endpoint,
    persist: impl FnOnce(&Saved) -> Result<()>,
) -> Result<()> {
    let pending = saved.pending.as_ref().filter(|p|p.confirmed_at.is_some()).ok_or("待接管交易尚未最终确认")?;
    let promoted = Arc::new(pending.profile.clone());
    let next = Saved {active:Some((*promoted).clone()), pending:None,
        result:Some(pending_status(pending,UpdateState::Applied,None))};
    // 同一个已通过探测的监听器直接解除预检限制，避免重新加载证书或重启中继。
    endpoint.commit_probe(promoted, || persist(&next))
}

/// 恢复任务由原生节点启动。预检和回滚沿用原 HTTPS 控制任务，接管只认实际运行的身份。
pub fn recover_update(dir: &Path, genesis: [u8;32], peer: &str) -> Result<()> {
    let Ok(_guard) = CHANGE.try_lock() else { return Ok(()); };
    let mut saved = Saved::load(dir)?;
    let Some(pending) = saved.pending.as_ref() else {
        // 若进程在落盘后结束，启动时的暂时绑定失败也可以自动重试。
        if let Some(active) = saved.active.as_ref().filter(|p|p.enabled) {
            let committed = saved.result.as_ref().is_some_and(|r|r.cid==active.cid && r.state==UpdateState::Applied);
            if committed && live()?.is_none() { apply(dir,active.clone(),false,false)?; }
        }
        return Ok(());
    };
    if pending.genesis_hash != hex::encode(genesis) || pending.peer != peer {
        return Err("待接管记录与本节点不符".into());
    }
    if pending.confirmed_at.is_none() {
        // 广播后等待最终性期间恢复旧监听，重启也只加载现用配置。
        if live()?.map(|endpoint|endpoint.profile()).transpose()?.is_some_and(|p|p.probe_only()) {
            restore_active(dir, &saved, &pending.profile)?;
        }
        let pending = saved.pending.as_mut().ok_or("缺少待接管端点")?;
        match crate::commands::endpoint_result(&pending.tx_hash, pending.cursor, pending.expires_at,
            &pending.profile.cid, &pending.profile.domain, pending.profile.port)? {
            crate::commands::EndpointResult::Waiting(cursor) => {
                if cursor != pending.cursor { pending.cursor = cursor; saved.write(dir)?; }
                return Ok(());
            }
            crate::commands::EndpointResult::Failed(reason) => return reject_update(dir,saved,reason),
            crate::commands::EndpointResult::Confirmed(height) => { pending.confirmed_at = Some(height); saved.write(dir)?; }
        }
    }
    let pending = saved.pending.as_ref().ok_or("缺少待接管端点")?;
    if crate::commands::finalized_height()? < pending.confirmed_at.ok_or("未取得最终确认")? {
        return Ok(());
    }
    let profile = &pending.profile;
    let identity = crate::health::Identity::new(genesis, &profile.cid, peer)?;
    let route = || crate::health::route_registration(&identity, &profile.domain, profile.port);
    if route()? != Some(pending.registration) {
        return reject_update(dir,saved,"登记节点或端点已变更".into());
    }
    let mut trial = profile.clone();
    trial.mode = Mode::Probe;
    let result = (||{
        apply(dir,trial,true,false)?;
        if !crate::health::run_endpoint_connectivity_test(&profile.domain,profile.port,&identity).all_ok {
            return Err("新端点尚未接通".into());
        }
        if route()? != Some(pending.registration) { return Err("登记节点或端点已变更".into()); }
        let endpoint = live()?.ok_or("新端点尚未监听")?;
        commit_update(&saved,&endpoint,|next|next.write(dir))
    })();
    if let Err(error) = result {
        restore_active(dir,&saved,profile)?;
        return Err(error);
    }
    if let Some(active) = saved.active.as_ref() { retire_server(active); }
    Ok(())
}

pub fn listening(endpoint: Option<&Arc<crate::Endpoint>>) {
    if let Ok(mut slot) = LIVE.lock() {
        *slot = endpoint.map(Arc::downgrade);
    }
}

fn local_certificate(host:&str)->Result<(String,Zeroizing<String>)>{
    use rcgen::{BasicConstraints,CertificateParams,DnType,ExtendedKeyUsagePurpose,IsCa,KeyPair};
    let error=|_|"清算行本机证书生成失败".to_string();
    let issuer_key=KeyPair::generate().map_err(error)?;
    let mut issuer=CertificateParams::new(Vec::new()).map_err(error)?;
    issuer.distinguished_name.push(DnType::CommonName,"Offbank local issuer");
    issuer.is_ca=IsCa::Ca(BasicConstraints::Unconstrained);
    let issuer=issuer.self_signed(&issuer_key).map_err(error)?;
    let private=KeyPair::generate().map_err(error)?;
    let mut leaf=CertificateParams::new(vec![host.to_owned()]).map_err(error)?;
    leaf.distinguished_name.push(DnType::CommonName,host);
    leaf.extended_key_usages.push(ExtendedKeyUsagePurpose::ServerAuth);
    let leaf=leaf.signed_by(&private,&issuer,&issuer_key).map_err(error)?;
    Ok((format!("{}{}",leaf.pem(),issuer.pem()),Zeroizing::new(private.serialize_pem())))
}

fn registration_chain(profile: Option<&Profile>) -> Result<Vec<String>> {
    match profile {
        Some(p) if p.server.protected != "cloudflare" => {
            decode(&p.server.chain)?;
            Ok(p.server.chain.clone())
        }
        _ => origin_chain(),
    }
}

fn registration_key(profile: Option<&Profile>) -> Result<Secret> {
    match profile {
        Some(p) => p.key(false),
        None => vault::open("", "cloudflare", Some(FUNDING_HOST)),
    }
}

pub fn status(dir: &Path, cid: &str) -> Result<Status> {
    let config = Saved::load(dir)?;
    let profile = config.active.as_ref();
    let saved = profile.filter(|p| p.cid == cid || cid.is_empty());
    // 未选机构时只公开本机凭据存在状态。选中其他机构时不复用原机构凭据。
    let can_read = saved.is_some() || profile.is_none();
    let certificate_present = can_read && registration_chain(saved).is_ok_and(|chain| !chain.is_empty());
    let private_key_present = can_read && registration_key(saved).is_ok_and(|key| !key.is_empty());
    let saved = saved.filter(|_| !cid.is_empty());
    let live = live()?.filter(|ep|ep.identity.offbank_cid==cid);
    let live_active = live.as_ref().and_then(|ep|ep.profile().ok()).zip(saved)
        .is_some_and(|(live,saved)| !live.probe_only() && live.same_business(saved)
            && live.server.protected==saved.server.protected);
    Ok(Status {
        domain: saved.as_ref().map(|p| p.domain.clone()).unwrap_or_default(),
        port: saved.as_ref().map_or(443, |p| p.port),
        listen: saved
            .as_ref()
            .map_or_else(|| SocketAddr::from(([127, 0, 0, 1], 8443)), |p| p.listen),
        enabled: saved.as_ref().is_some_and(|p| p.enabled),
        client: saved.as_ref().is_some_and(|p| p.client.is_some()),
        trusted: saved.as_ref().is_some_and(|p| !p.roots.is_empty()),
        running: live.is_some(),
        funds: live.is_some_and(|ep| ep.funds().is_some()),
        keychain: cfg!(target_os = "macos"),
        certificate_present,
        private_key_present,
        update: config.pending.as_ref().filter(|p|p.profile.cid==cid).map(|p|
            pending_status(p,if p.confirmed_at.is_some() {UpdateState::Applying} else {UpdateState::Waiting},None)
        ).or_else(|| config.result.filter(|r|r.cid==cid).map(|mut r|{
            if r.state==UpdateState::Applied && !live_active { r.state=UpdateState::Applying; }
            r
        })),
    })
}

/// 原生导入时只读用户选择的受限普通文件，拒绝符号链接和共享权限。
fn read_private(path: &Path) -> std::io::Result<zeroize::Zeroizing<Vec<u8>>> {
    use std::io::{ErrorKind, Read};
    let denied = || std::io::Error::from(ErrorKind::PermissionDenied);
    if !path.is_absolute() || !path.symlink_metadata()?.is_file() {
        return Err(denied());
    }
    let file = std::fs::File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() == 0 || info.len() > 65536 {
        return Err(denied());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let actual = path.symlink_metadata()?;
        if info.mode() & 0o077 != 0
            || !actual.is_file()
            || (actual.dev(), actual.ino()) != (info.dev(), info.ino())
        {
            return Err(denied());
        }
    }
    let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(65537));
    file.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != info.len() {
        return Err(denied());
    }
    Ok(bytes)
}

fn pick(app: &tauri::AppHandle, title: &str) -> Result<std::path::PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .file()
        .set_title(title)
        .blocking_pick_file()
        .ok_or("已取消")?
        .into_path()
        .map_err(|_| "请选择本机文件".into())
}

fn select_chain(app: &tauri::AppHandle, title: &str) -> Result<Vec<String>> {
    read_chain(&pick(app, title)?)
}

fn origin_address(domain: &str, port: u16, listen: SocketAddr) -> Result<()> {
    if domain != FUNDING_HOST {return Err("源站域名不符".into());}
    funding_endpoint(domain, port, listen)
}

#[cfg(target_os="macos")]
fn origin_chain() -> Result<Vec<String>> {
    let home = std::env::home_dir().ok_or("系统用户目录不可用")?;
    let dir = home.join("Library/Application Support/offbanks");
    let path = dir.join("server.pem");
    if dir.is_symlink() || path.is_symlink() || !path.is_file() {
        return Err("未找到有效的清算银行源站证书".into());
    }
    read_chain(&path)
}

#[cfg(not(target_os="macos"))]
fn origin_chain() -> Result<Vec<String>> { Err("本平台不支持钥匙串关联".into()) }

fn read_chain(path: &Path) -> Result<Vec<String>> {
    use std::io::Read;
    let mut input = Zeroizing::new(Vec::with_capacity(262145));
    std::fs::File::open(path)
        .map_err(|_| "证书不可读")?
        .take(262145)
        .read_to_end(&mut input)
        .map_err(|_| "证书读取失败")?;
    if input.len() > 262144 {
        return Err("证书链过长".into());
    }
    certificates(&input)
}

/// 系统密钥和配置分开更新，写入新配置前先验证新身份；失败时保留原配置。
pub fn configure(app: &tauri::AppHandle, dir: &Path, mut input: Settings) -> Result<Status> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    let _guard = CHANGE.try_lock().map_err(|_| "正在修改清算行设置")?;
    let mut entered_key = input.private_key.take().map(Zeroizing::new);
    let mut entered_cert = input.certificate.take();
    if input.action == Action::Restore {
        if entered_key.is_some() || entered_cert.is_some() { return Err("结束预检无需提供凭据".into()); }
        return restore_preview(dir, &input.cid);
    }
    if Saved::load(dir)?.pending.is_some() { return Err("端点修改尚待接管".into()); }
    let preview = input.action == Action::Preview;
    if PREVIEW.lock().map_err(|_| "端点测试不可用")?.is_some() {
        if !preview { return Err("请先结束端点测试".into()); }
        restore_preview(dir, &input.cid)?;
    }
    if preview {
        let registered = crate::health::fetch_offbank_node(&input.cid)?.ok_or("清算行未登记")?;
        if registered.rpc_domain == input.domain && registered.rpc_port == input.port {
            return Err("请先修改域名或端口".into());
        }
        input.action = Action::Register;
    }
    if !matches!(input.action, Action::Server | Action::Register) && (entered_key.is_some() || entered_cert.is_some()) {
        return Err("仅服务端证书导入允许文本凭据".into());
    }
    let mut old = Profile::load(dir)?;
    if input.action == Action::Register {
        validate(&input.cid, &input.domain, input.port, input.listen)?;
        funding_endpoint(&input.domain, input.port, input.listen)?;
        if old.as_ref().is_some_and(|p| p.cid != input.cid) {
            return Err("本节点已有另一家清算行的配置".into());
        }
        input.enabled = true;
        if entered_cert.is_none() && entered_key.is_none() {
            if !preview && old.as_ref().is_some_and(|p| {
                p.domain == input.domain && p.port == input.port && p.listen == input.listen
            }) {
                let current = status(dir, &input.cid)?;
                if current.running && current.certificate_present && current.private_key_present {
                    return Ok(current);
                }
                input.action = Action::Start;
            } else if !preview && old.is_none() && cfg!(target_os = "macos") && origin_address(&input.domain,input.port,input.listen).is_ok()
                && registration_chain(None).is_ok() && registration_key(None).is_ok() {
                // 未上传文件时，两个预置来源都可读才走已有源站关联。
                registration_chain(None).map_err(|_| "请上传 HTTPS 证书")?;
                registration_key(None).map_err(|_| "请上传 HTTPS 私钥")?;
                input.action = Action::Keychain;
            } else if crate::relay::is_default(&input.domain,input.port)
                && old.as_ref().is_none_or(|p| p.domain != input.domain) {
                // 默认行的资金凭据只在本机生成。复用系统密钥存储和现有生效流程。
                let (chain,key)=local_certificate(&input.domain)?;
                entered_cert=Some(chain);
                entered_key=Some(key);
            }
        }
    }
    match input.action {
        Action::Keychain => {
            if !cfg!(target_os="macos") || old.is_some() {return Err("无法重复关联源站".into());}
            origin_address(&input.domain,input.port,input.listen)?;
            input.enabled = true;
        }
        Action::Start | Action::Stop | Action::Reload => {
            let saved = old.as_ref().ok_or("请先关联机构")?;
            input.domain = saved.domain.clone();
            input.port = saved.port;
            input.listen = saved.listen;
            if input.action == Action::Reload && !saved.enabled {return Err("请先启动 HTTPS".into());}
            input.enabled = input.action != Action::Stop;
        }
        _ => {}
    }
    let host = validate(&input.cid, &input.domain, input.port, input.listen)?;
    if input.enabled || input.action != Action::Stop {
        funding_endpoint(&input.domain,input.port,input.listen)?;
    }
    if old.as_ref().is_some_and(|p| p.cid != input.cid) {
        return Err("本节点已有另一家清算行的配置".into());
    }
    let action = match input.action {
        Action::Start => "启动 HTTPS",
        Action::Stop => "停止 HTTPS",
        Action::Reload => "重新加载证书",
        Action::Server | Action::Register => "导入服务端证书与私钥",
        Action::Client => "导入银行间客户端证书与私钥",
        Action::Trust => "更换客户端信任根",
        Action::Keychain => "关联本机 Cloudflare 源站钥匙串项目",
        Action::Preview | Action::Restore => return Err("端点测试操作无效".into()),
    };
    let enabled = if input.enabled { "启用" } else { "停用" };
    if !app
        .dialog()
        .message(format!(
            "{action}\n{}\nhttps://{host}\n监听 {}\n确认后立即{enabled}",
            input.cid, input.listen
        ))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Err("已取消".into());
    }
    let client = input.action == Action::Client;
    let mut replaced = None;
    let mut created = None;
    let mut preview_key = None;
    let mut profile = match input.action {
        Action::Start | Action::Stop | Action::Reload | Action::Trust => {
            let mut p = old.take().ok_or("请先导入服务端证书")?;
            if input.action == Action::Trust {
                p.roots = select_chain(app, "选择客户端 CA 证书链")?;
            }
            p
        }
        Action::Server | Action::Register | Action::Keychain | Action::Client => {
            if client && old.as_ref().is_none_or(|p| p.roots.is_empty()) {
                return Err("请先导入服务端证书和客户端信任根".into());
            }
            let chain = if let Some(certificate) = entered_cert {
                if certificate.len() > 262144 { return Err("证书链过长".into()); }
                certificates(certificate.as_bytes())?
            } else if input.action == Action::Register {
                registration_chain(old.as_ref()).map_err(|_| "请上传 HTTPS 证书")?
            } else if input.action == Action::Keychain { Vec::new() } else { select_chain(
                app,
                if client {
                    "选择银行间客户端证书"
                } else {
                    "选择服务端证书"
                },
            )? };
            let protected = if input.action == Action::Keychain {
                if !cfg!(target_os = "macos") {
                    return Err("本平台不支持钥匙串关联".into());
                }
                "cloudflare".to_owned()
            } else {
                let key = if let Some(private) = entered_key {
                    if private.len() > 131072 { return Err("私钥过长".into()); }
                    if let Some(encoded) = private.strip_prefix("pem-base64:") {
                        Zeroizing::new(STANDARD.decode(encoded).map_err(|_| "私钥文本编码无效")?)
                    } else { Zeroizing::new(private.as_bytes().to_vec()) }
                } else if input.action == Action::Register {
                    registration_key(old.as_ref()).map_err(|_| "请上传 HTTPS 私钥")?
                } else {
                    read_private(&pick(app, "选择对应的 PEM 私钥")?)
                        .map_err(|_| "请检查私钥格式和文件访问权限")?
                };
                identity(&chain, &key, (!client).then_some(input.domain.as_str()))?;
                if key
                    .windows(b"BEGIN CERTIFICATE".len())
                    .any(|s| s == b"BEGIN CERTIFICATE")
                {
                    return Err("请单独选择私钥文件".into());
                }
                if preview {
                    preview_key = Some(key);
                    String::new()
                } else {
                    let reference = vault::seal(&label(&input.cid, client), &key)?;
                    created = Some(reference.clone());
                    reference
                }
            };
            let credential = Credential { chain, protected };
            if client {
                let mut p = old.take().ok_or("请先导入服务端证书")?;
                replaced = p.client.replace(credential);
                p
            } else if let Some(mut p) = old.take() {
                replaced = Some(std::mem::replace(&mut p.server, credential));
                p
            } else {
                Profile {
                    cid: input.cid.clone(),
                    domain: input.domain.clone(),
                    port: input.port,
                    listen: input.listen,
                    enabled: input.enabled,
                    server: credential,
                    client: None,
                    roots: vec![],
                    mode: Mode::Active,
                    active_client: Default::default(),
                }
            }
        }
        Action::Preview | Action::Restore => return Err("端点测试操作无效".into()),
    };
    profile.enabled = input.enabled;
    profile.domain = input.domain;
    profile.port = input.port;
    profile.listen = input.listen;
    if let Some(key) = preview_key {
        profile.mode = Mode::Probe;
        let config = profile.build_server(&key)?;
        let mut slot = PREVIEW.lock().map_err(|_| "端点测试不可用")?;
        apply_config(dir, profile.clone(), Some(config), false)?;
        let started = std::time::Instant::now();
        *slot = Some(Preview {profile, key, started});
        let cid = input.cid.clone();
        let base = dir.to_owned();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS)).await;
            let _ = tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = expire_preview(&base, &cid, started) {
                    log::warn!("清算行端点预检回收失败：{error}");
                }
            }).await;
        });
        let mut status = status(dir, &input.cid)?;
        status.certificate_present = true;
        status.private_key_present = true;
        return Ok(status);
    }
    if let Err(e) = apply(dir, profile, input.action != Action::Stop, true) {
        if let Some(value) = created {
            vault::retire(&value);
        }
        return Err(e);
    }
    if let Some(value) = replaced {
        if value
            .protected
            .starts_with(&format!("{}-", label(&input.cid, client)))
        {
            vault::retire(&value.protected);
        }
    }
    status(dir, &input.cid)
}

fn public_key(certs: &[CertificateDer<'static>]) -> Result<Vec<u8>> {
    use x509_parser::prelude::{FromDer, X509Certificate};
    let (_, cert) =
        X509Certificate::from_der(certs.first().ok_or("缺少证书")?.as_ref()).map_err(|_| "证书解析失败")?;
    Ok(cert.public_key().raw.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::{BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair};

    #[test]
    fn default_identity_generated_locally_and_usable_without_origin_import() {
        let (certificate,key)=local_certificate(crate::relay::HOST).unwrap();
        let chain=certificates(certificate.as_bytes()).unwrap();
        assert_eq!(chain.len(),2);
        assert!(identity(&chain,key.as_bytes(),Some(crate::relay::HOST)).is_ok());
        assert!(identity(&chain,key.as_bytes(),Some("other.example")).is_err());
    }

    fn pem(key: &KeyPair) -> Secret {
        let der = Zeroizing::new(key.serialize_der());
        let encoded = Zeroizing::new(STANDARD.encode(der.as_slice()));
        let mut bytes = Zeroizing::new(Vec::with_capacity(encoded.len() + 128));
        bytes.extend_from_slice(b"-----BEGIN PRIVATE KEY-----\n");
        for line in encoded.as_bytes().chunks(64) {
            bytes.extend_from_slice(line);
            bytes.push(b'\n');
        }
        bytes.extend_from_slice(b"-----END PRIVATE KEY-----\n");
        bytes
    }

    #[test]
    fn auto_origin_uses_fresh_certificate_and_keychain_only() {
        let mut ca = CertificateParams::default();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca.distinguished_name.push(DnType::CommonName, "fixture root");
        let signing = KeyPair::generate().unwrap();
        let issuer = ca.self_signed(&signing).unwrap();
        let key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(vec![FUNDING_HOST.into()]).unwrap()
            .signed_by(&key,&issuer,&signing).unwrap();
        let dir = std::env::temp_dir().join(format!("offbank-cert-{}",rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("server.pem");
        std::fs::write(&path,leaf.pem()).unwrap();
        let mut p = Profile {
            cid:genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap(),
            domain:FUNDING_HOST.into(),port:443,listen:"127.0.0.1:8443".parse().unwrap(),enabled:true,
            server:Credential {chain:vec!["invalid".into()],protected:"cloudflare".into()},
            client:None,roots:vec![],mode:Mode::Active,active_client:Default::default()
        };
        let read = || read_chain(&path);
        assert!(!p.prepare_origin(read,|profile|{
            assert_eq!(profile.domain,"offbanks.crcfrcn.com");
            assert_eq!(profile.server.protected,"cloudflare");
            Ok(pem(&key))
        }).unwrap().1);
        assert!(p.prepare_origin(read,|_|Err("模拟钥匙串拒绝".into())).is_err());
        assert!(p.prepare_origin(read,|_|Ok(pem(&signing))).is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(p.prepare_origin(read,|_|panic!("证书缺失不得读取私钥")).is_err());
        std::fs::remove_dir(&dir).unwrap();
        p.domain=MANAGEMENT_HOST.into();
        assert!(p.prepare_origin(||panic!("拒绝管理域名"),|_|panic!()).is_err());
    }

    #[test]
    fn identity_and_pin_require_name_key_time_and_purpose() {
        let mut ca = CertificateParams::default();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca.distinguished_name = rcgen::DistinguishedName::new();
        ca.distinguished_name.push(DnType::CommonName, "fixture issuer");
        let signing = KeyPair::generate().unwrap();
        let issuer = ca.self_signed(&signing).unwrap();
        let key = KeyPair::generate().unwrap();
        let host = "offbank.example";
        let leaf = |expired: bool, purpose| {
            let mut params = CertificateParams::new(vec![host.to_owned()]).unwrap();
            params.extended_key_usages = vec![purpose];
            if expired {
                params.not_after = rcgen::date_time_ymd(2001, 1, 1);
            }
            let cert = params.signed_by(&key, &issuer, &signing).unwrap();
            vec![STANDARD.encode(cert.der().as_ref())]
        };
        let server = leaf(false, ExtendedKeyUsagePurpose::ServerAuth);
        let expired = leaf(true, ExtendedKeyUsagePurpose::ServerAuth);
        let client = leaf(false, ExtendedKeyUsagePurpose::ClientAuth);
        let secret = pem(&key);
        assert!(identity(&server, &secret, Some(host)).is_ok());
        assert!(identity(&server, &secret, None).is_err());
        assert!(identity(&client, &secret, None).is_ok());
        assert!(identity(&client, &secret, Some(host)).is_err());
        assert!(identity(&server, &secret, Some("other.example")).is_err());
        assert!(identity(&expired, &secret, Some(host)).is_err());
        assert!(identity(&server, &pem(&signing), Some(host)).is_err());
        assert!(identity(&server, &[], Some(host)).is_err());
        let mut profile = Profile {
            cid: genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap(),
            domain: host.to_owned(),
            port: 443,
            listen: SocketAddr::from(([127, 0, 0, 1], 8443)),
            enabled: true,
            server: Credential {
                chain: server.clone(),
                protected: String::new(),
            },
            client: None,
            roots: vec![],
            mode: Mode::Active,
            active_client: Default::default(),
        };
        assert!(!profile.build_server(&secret).unwrap().1);
        profile.roots = server.clone();
        assert!(profile.build_server(&secret).is_err());
        profile.roots = vec![STANDARD.encode(issuer.der().as_ref())];
        assert!(profile.build_server(&secret).unwrap().1);
        assert!(!profile.can_deliver());
        assert!(profile.merchant().is_err());
        assert!(profile.active_client.set(identity(&client, &secret, None).unwrap()).is_ok());
        assert!(profile.merchant().is_ok());
        let mut roots = RootCertStore::empty();
        roots.add(issuer.der().clone()).unwrap();
        let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(
            roots.into(),
            Arc::new(rustls::crypto::ring::default_provider()),
        )
        .build()
        .unwrap();
        let certs = decode(&server).unwrap();
        let mut peer = PeerVerifier {
            verifier,
            pin: hex::encode(sp_io::hashing::sha2_256(certs[0].as_ref())),
        };
        let check = |verifier: &PeerVerifier, name: &str| {
            verifier
                .verify_server_cert(
                    &certs[0],
                    &[],
                    &ServerName::try_from(name).unwrap(),
                    &[],
                    rustls::pki_types::UnixTime::now(),
                )
                .is_ok()
        };
        assert!(check(&peer, host));
        assert!(!check(&peer, "other.example"));
        peer.pin = "aa".repeat(32);
        assert!(!check(&peer, host));
    }

    #[test]
    fn unconfigured_endpoint_stays_probe_only_and_missing_keys_fail_closed() {
        let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
        let profile = Profile {
            cid,
            domain: "offbank.example".into(),
            port: 443,
            listen: SocketAddr::from(([127, 0, 0, 1], 8443)),
            enabled: true,
            server: Credential {
                chain: vec![],
                protected: String::new(),
            },
            client: None,
            roots: vec![],
            mode: Mode::Active,
            active_client: Default::default(),
        };
        assert!(profile.trust().unwrap().is_empty());
        assert!(!profile.can_deliver());
        assert!(profile.interbank("invalid").is_err());
        assert!(profile.authority().is_ok());
        assert!(certificates(b"not a certificate").is_err());
        let text = serde_json::to_string(&profile).unwrap();
        assert!(!text.contains("active_client"));
        assert!(serde_json::from_str::<Profile>(&text).is_ok());
    }

    #[test]
    fn endpoint_recovery_keeps_original_and_pending_until_live_commit() {
        let dir = std::env::temp_dir().join(format!("offbank-endpoint-{}",rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let pair = libp2p_identity::Keypair::generate_ed25519();
        let peer = pair.public().to_peer_id().to_string();
        let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
        let original = Profile {
            cid:cid.clone(),domain:"old.example".into(),port:443,
            listen:"127.0.0.1:8443".parse().unwrap(),enabled:true,
            server:Credential {chain:vec![],protected:"old-reference".into()},
            client:None,roots:vec![],mode:Mode::Active,active_client:Default::default(),
        };
        original.write(&dir).unwrap();
        let mut next = original.clone();
        next.domain = "new.example".into();
        next.port = 9443;
        next.server.protected = "new-reference".into();
        let mut saved = Saved::load(&dir).unwrap();
        saved.pending = Some(Pending {
            profile:next.clone(),tx_hash:format!("0x{}","11".repeat(32)),
            genesis_hash:hex::encode([1u8;32]),peer:peer.clone(),registration:[2;32],
            cursor:8,expires_at:600,confirmed_at:None,
        });
        saved.write(&dir).unwrap();

        // 首次重启只加载现用配置，候选仍带原交易和凭据引用。
        let mut after_restart = Saved::load(&dir).unwrap();
        assert_eq!(Profile::load(&dir).unwrap().unwrap().domain,"old.example");
        let pending = after_restart.pending.as_mut().unwrap();
        assert_eq!(pending.profile.port,9443);
        assert_eq!(pending.profile.server.protected,"new-reference");
        assert!(pending.confirmed_at.is_none());

        let mut probe = next.clone();
        probe.mode = Mode::Probe;
        let endpoint = crate::Endpoint {
            identity:crate::health::Identity::new([1;32],&cid,&peer).unwrap(),
            tls:Arc::new(crate::NetworkIdentity(std::sync::RwLock::new(Arc::new(probe)))),
            active:std::sync::RwLock::new(None),running:std::sync::RwLock::new(true),
        };
        assert!(commit_update(&after_restart,&endpoint,|_|panic!("最终确认前禁止写盘")).is_err());
        after_restart.pending.as_mut().unwrap().confirmed_at = Some(9);
        after_restart.write(&dir).unwrap();
        let confirmed = Saved::load(&dir).unwrap();
        assert_eq!(confirmed.pending.as_ref().unwrap().confirmed_at,Some(9));

        // 实际监听不匹配，或磁盘保存失败，均保留旧配置和再次接管所需的记录。
        endpoint.replace_profile(Arc::new(original.clone())).unwrap();
        assert!(commit_update(&confirmed,&endpoint,|_|panic!("未接通新端点时禁止写盘")).is_err());
        let mut probe = next.clone();
        probe.mode = Mode::Probe;
        endpoint.replace_profile(Arc::new(probe)).unwrap();
        assert!(commit_update(&confirmed,&endpoint,|_|Err("模拟写盘失败".into())).is_err());
        assert!(endpoint.profile().unwrap().probe_only());
        let failed = Saved::load(&dir).unwrap();
        assert_eq!(failed.active.as_ref().unwrap().server.protected,"old-reference");
        assert_eq!(failed.pending.as_ref().unwrap().profile.server.protected,"new-reference");
        assert!(failed.result.is_none());

        commit_update(&failed,&endpoint,|state|state.write(&dir)).unwrap();
        let applied = Saved::load(&dir).unwrap();
        assert_eq!(applied.active.unwrap().port,9443);
        assert!(applied.pending.is_none());
        assert!(applied.result.unwrap().state==UpdateState::Applied);
        assert!(!endpoint.profile().unwrap().probe_only());
        std::fs::remove_file(dir.join(FILE)).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn failed_validation_keeps_previous_profile() {
        let dir = std::env::temp_dir().join(format!("offbank-profile-{}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        #[cfg(unix)]
        let dir = dir.canonicalize().unwrap();
        let mut profile = Profile {
            cid: genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap(),
            domain: "offbank.example".into(),
            port: 443,
            listen: SocketAddr::from(([127, 0, 0, 1], 8443)),
            enabled: false,
            server: Credential {
                chain: vec![],
                protected: String::new(),
            },
            client: None,
            roots: vec![],
            mode: Mode::Active,
            active_client: Default::default(),
        };
        profile.persist(&dir, false).unwrap();
        profile.enabled = true;
        profile.port = 80;
        assert!(profile.persist(&dir, true).is_err());
        let original = Profile::load(&dir).unwrap().unwrap();
        assert!(!original.enabled);
        assert_eq!(original.port, 443);
        std::fs::remove_file(dir.join(FILE)).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn registration_reports_local_certificate_without_exposing_credentials() {
        let dir = std::env::temp_dir().join(format!("offbank-status-{}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        #[cfg(unix)]
        let dir = dir.canonicalize().unwrap();
        let key = KeyPair::generate().unwrap();
        let certificate = CertificateParams::new(vec![FUNDING_HOST.into()]).unwrap()
            .self_signed(&key).unwrap();
        let profile = Profile {
            cid: genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap(),
            domain: FUNDING_HOST.into(),
            port: 443,
            listen: "127.0.0.1:8443".parse().unwrap(),
            enabled: false,
            server: Credential {
                chain: certificates(certificate.pem().as_bytes()).unwrap(),
                protected: "!".into(),
            },
            client: None,
            roots: vec![],
            mode: Mode::Active,
            active_client: Default::default(),
        };
        profile.write(&dir).unwrap();
        for cid in ["", profile.cid.as_str()] {
            let public = serde_json::to_value(status(&dir, cid).unwrap()).unwrap();
            assert_eq!(public["certificatePresent"], true);
            assert_eq!(public["privateKeyPresent"], false);
            assert!(public.get("chain").is_none());
            assert!(public.get("protected").is_none());
            assert!(public.get("privateKey").is_none());
        }
        let other = status(&dir, "other").unwrap();
        assert!(!other.certificate_present && !other.private_key_present);
        std::fs::remove_file(dir.join(FILE)).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn ipc_rejects_private_fields() {
        let request = serde_json::json!({
            "cid":"fixture", "domain":"offbank.example", "port":443,
            "listen":"127.0.0.1:8443", "enabled":true, "action":"server",
        });
        assert!(serde_json::from_value::<Settings>(request.clone()).is_ok());
        let mut registration = request.clone();
        registration["action"] = serde_json::json!("register");
        assert!(matches!(serde_json::from_value::<Settings>(registration).unwrap().action, Action::Register));
        for (name, action) in [("preview", Action::Preview), ("restore", Action::Restore)] {
            let mut settings = request.clone();
            settings["action"] = serde_json::json!(name);
            assert!(serde_json::from_value::<Settings>(settings).unwrap().action == action);
        }
        let mut former_commit = request.clone();
        former_commit["action"] = serde_json::json!("commit");
        assert!(serde_json::from_value::<Settings>(former_commit).is_err());
        for field in ["password", "key", "path", "protected"] {
            let mut invalid = request.clone();
            invalid[field] = serde_json::json!("invalid");
            assert!(serde_json::from_value::<Settings>(invalid).is_err());
        }
    }

    #[test]
    #[ignore = "仅在获准的各平台独立用户凭据环境运行"]
    fn native_vault_round_trip() {
        let key = pem(&KeyPair::generate().unwrap());
        let name = label("fixture", false);
        let sealed = vault::seal(&name, &key).unwrap();
        let opened = vault::open(&name, &sealed, None);
        let wrong = vault::open(&label("fixture", true), &sealed, None);
        vault::retire(&sealed);
        assert!(opened.is_ok_and(|result| result.as_slice() == key.as_slice()));
        assert!(wrong.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn offbank_tls_key_rejects_shared_permissions_and_links() {
        use std::io::Write;
        use std::os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt};
        let dir = std::env::temp_dir().join(format!("offbank-test-{}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("fixture");
        let link = dir.join("link");
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&file)
            .unwrap();
        assert!(super::read_private(&file).is_err());
        f.write_all(b"ordinary fixture").unwrap();
        drop(f);
        assert!(super::read_private(&file).is_ok());
        symlink(&file, &link).unwrap();
        assert!(super::read_private(&link).is_err());
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(super::read_private(&file).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn offbank_management_cannot_become_a_funding_origin() {
    assert_eq!(MANAGEMENT_HOST,"offbank.crcfrcn.com");
    assert_eq!(FUNDING_HOST,"offbanks.crcfrcn.com");
    #[cfg(target_os = "macos")]
    assert_eq!(vault::ORIGIN_SERVICE,"com.cloudflare.offbanks.tls");
    let local = "127.0.0.1:8443".parse().unwrap();
    assert!(funding_endpoint(FUNDING_HOST,443,local).is_ok());
    assert!(funding_endpoint(MANAGEMENT_HOST,443,local).is_err());
    assert!(funding_endpoint(FUNDING_HOST,443,"0.0.0.0:8443".parse().unwrap()).is_err());
    assert!(funding_endpoint(FUNDING_HOST,443,"127.0.0.1:443".parse().unwrap()).is_err());
}
