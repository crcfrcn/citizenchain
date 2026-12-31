//! 检查清算行DNS及端点连接，汇总明确的健康结果。

use codec::DecodeAll;
use nodedesktop::constants::RPC_RESPONSE_LIMIT_SMALL;
use serde::Serialize;
use serde_json::Value;
use sp_runtime::AccountId32;
use std::net::ToSocketAddrs;
use std::time::Duration;

const DNS_RESOLVE_TIMEOUT: Duration = Duration::from_secs(3);

const REMOTE_RPC_TIMEOUT: Duration = Duration::from_secs(5);

/// 探测只传递随机挑战。机构、链和节点身份始终来自本机，不能由请求指定。
pub const IDENTITY_PATH: &str = "/offbank/identity";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Identity {
    pub genesis_hash: String,
    pub offbank_cid: String,
    pub peer_id: String,
}

#[derive(Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Proof {
    identity: Identity,
    public_key: String,
    signature: String,
}

impl Identity {
    pub fn new(genesis: [u8;32], cid: &str, peer: &str) -> Result<Self,String> {
        let cid = genesis::cid::number::validate_cid_number_format(cid).map_err(|_| "清算行 CID 无效")?;
        if peer.len() > 64 || peer.parse::<libp2p_identity::PeerId>().is_err() { return Err("节点身份无效".into()); }
        Ok(Self { genesis_hash: hex::encode(genesis), offbank_cid: cid, peer_id: peer.to_owned() })
    }

    // 独立用途的原文绑定外部 HTTPS 主机和挑战，绝不代签任意内容或资金交易。
    fn message(&self, host: &str, nonce: [u8;32]) -> Vec<u8> {
        use codec::Encode;
        (b"offbank/identity/v1", self.genesis_hash.as_str(), self.offbank_cid.as_str(),
            self.peer_id.as_str(), host, nonce).encode()
    }

    pub fn prove(&self, host: &str, body: &Value,
        sign: impl FnOnce(Vec<u8>) -> Option<(Vec<u8>,Vec<u8>)>) -> Option<Value> {
        let (domain,port)=match host.split_once(':') {
            Some((name,port))=>(name,port.parse::<u16>().ok()?),
            None=>(host,443),
        };
        if body.as_object()?.len()!=1 || authority(domain,port).as_deref()!=Some(host) {return None;}
        let challenge = body.get("challenge")?.as_str()?;
        let nonce: [u8;32] = hex::decode(challenge).ok()?.try_into().ok()?;
        if challenge != hex::encode(nonce) {return None;}
        let (key, signature) = sign(self.message(host,nonce))?;
        serde_json::to_value(Proof {identity:self.clone(), public_key:hex::encode(key),
            signature:hex::encode(signature)}).ok()
    }

    fn verify(&self, host:&str, nonce:[u8;32], proof:&Proof) -> bool {
        if self != &proof.identity {return false;}
        let Ok(bytes) = hex::decode(&proof.public_key) else {return false};
        let Ok(key) = libp2p_identity::PublicKey::try_decode_protobuf(&bytes) else {return false};
        let Ok(signature) = hex::decode(&proof.signature) else {return false};
        key.to_peer_id().to_string() == self.peer_id && key.verify(&self.message(host,nonce), &signature)
    }
}

pub(crate) fn authority(domain:&str, port:u16) -> Option<String> {
    if !offbank::valid_offbank_port(port) || domain.len()>128 ||
        !domain.split('.').all(|label| !label.is_empty() && label.len()<=63 &&
            !label.starts_with('-') && !label.ends_with('-') &&
            label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b==b'-')) {
        return None;
    }
    Some(if port==443 { domain.to_owned() } else { format!("{domain}:{port}") })
}

fn verify_direct(host:&str, nonce:[u8;32], expected:&Identity, registration:Option<[u8;32]>) -> Option<bool> {
    use std::io::Read;
    let client=reqwest::blocking::Client::builder().https_only(true).no_proxy()
        .redirect(reqwest::redirect::Policy::none()).tls_info(true)
        .timeout(REMOTE_RPC_TIMEOUT).build().ok()?;
    let response=client.post(format!("https://{host}{}",crate::relay::LEAF_PATH))
        .json(&serde_json::json!({"challenge":hex::encode(nonce),"registrationId":registration.map(hex::encode)})).send().ok()?;
    if response.status()!=reqwest::StatusCode::OK {return None;}
    let tls=response.extensions().get::<reqwest::tls::TlsInfo>()?.peer_certificate()?.to_vec();
    let limit=RPC_RESPONSE_LIMIT_SMALL.min(34816) as u64;
    let mut raw=Vec::new();
    response.take(limit+1).read_to_end(&mut raw).ok()?;
    if raw.len() as u64>limit {return None;}
    let proof=serde_json::from_slice(&raw).ok()?;
    Some(crate::relay::verify(expected,host,"server",registration,nonce,proof).is_ok_and(|leaf|leaf.as_ref()==tls))
}

/// 登记前和更新端点共用同一自测。HTTPS 证明可达，节点签名证明由指定 PeerId 回答。
pub(crate) fn run_endpoint_connectivity_test(domain:&str, port:u16, expected:&Identity) -> ConnectivityTestReport {
    if domain.eq_ignore_ascii_case(crate::tls::MANAGEMENT_HOST) ||
        (domain==onapp_offbank::operations::settlement::FUNDING_HOST && port!=443) {
        return finalize(vec![skip_check("HTTPS 地址","请使用清算行公网资金端点")]);
    }
    let Some(host)=authority(domain,port) else {
        return finalize(vec![skip_check("HTTPS 地址","域名或端口无效")]);
    };
    let dns=run_dns_check(domain);
    let nonce=rand::random::<[u8;32]>();
    let verified=(||{
        if !dns.ok {return None;}
        let registration=route_registration(expected,domain,port).ok()?;
        if !crate::relay::is_default(domain,port) {
            return verify_direct(&host,nonce,expected,registration);
        }
        let (pipe,leaf)=crate::relay::connect(expected,registration).ok()?;
        let mut tls=crate::relay::tls_connect(pipe,leaf,None).ok()?;
        let answer=crate::relay::post(&mut tls,&host,IDENTITY_PATH,
            &serde_json::json!({"challenge":hex::encode(nonce)})).ok()?;
        let proof:Proof=serde_json::from_value(answer).ok()?;
        Some(expected.verify(&host,nonce,&proof))
    })();
    finalize(vec![dns,
        ConnectivityCheck {label:"HTTPS 连接",ok:verified.is_some(),
            detail:verified.is_none().then(||"无法建立资金 TLS 连接".into())},
        ConnectivityCheck {label:"节点身份",ok:verified==Some(true),
            detail:(verified!=Some(true)).then(||"链、机构、PeerId 或证书不符".into())}])

}

fn run_dns_check(domain: &str) -> ConnectivityCheck {
    if domain.is_empty() {
        return ConnectivityCheck {
            label: "DNS 解析",
            ok: false,
            detail: Some("域名为空".to_string()),
        };
    }

    let target = format!("{domain}:443");
    let (tx, rx) = std::sync::mpsc::channel::<Result<usize, String>>();
    std::thread::spawn(move || {
        let r = match (target.as_str()).to_socket_addrs() {
            Ok(addrs) => Ok(addrs.count()),
            Err(e) => Err(format!("DNS 解析失败:{e}")),
        };
        let _ = tx.send(r);
    });

    match rx.recv_timeout(DNS_RESOLVE_TIMEOUT) {
        Ok(Ok(count)) if count > 0 => ConnectivityCheck {
            label: "DNS 解析",
            ok: true,
            detail: None,
        },
        Ok(Ok(_)) => ConnectivityCheck {
            label: "DNS 解析",
            ok: false,
            detail: Some("DNS 解析返回空地址列表".to_string()),
        },
        Ok(Err(e)) => ConnectivityCheck {
            label: "DNS 解析",
            ok: false,
            detail: Some(e),
        },
        Err(_) => ConnectivityCheck {
            label: "DNS 解析",
            ok: false,
            detail: Some(format!(
                "DNS 解析超时(>{}秒)",
                DNS_RESOLVE_TIMEOUT.as_secs()
            )),
        },
    }
}

fn skip_check(label: &'static str, detail: &str) -> ConnectivityCheck {
    ConnectivityCheck {
        label,
        ok: false,
        detail: Some(detail.to_string()),
    }
}

fn finalize(checks: Vec<ConnectivityCheck>) -> ConnectivityTestReport {
    let all_ok = checks.iter().all(|c| c.ok);
    ConnectivityTestReport { all_ok, checks }
}
#[cfg(test)]
#[path = "../tests/health.rs"]
mod tests;

/// 链上 `OffbankNodes[cid_number]` 解码后的对前端形态。 / The front-end form after decoding `OffbankNodes[cid_number]` on the chain.
///
/// 字段为字符串/u32 友好类型,前端无需做 Bytes/CC58 自行处理。 / The field is a string/u32 friendly type, and the front-end does not need to handle Bytes/CC58 by itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OffbankNodeOnChainInfo {
    pub cid_number: String,
    /// libp2p PeerId 字符串("12D3KooW..." 形式)。 / Libp2p PeerId string ("12D3KooW..." Form).
    pub peer_id: String,
    pub rpc_domain: String,
    pub rpc_port: u16,
    /// 链上注册区块高度。 / Register the block height on the chain.
    pub registered_at: u64,
    /// 登记签名账户 ID（小写 `0x` + 64 位十六进制）。 / Register a signed account ID (case `0x` + 64-digit hexadecimal).
    pub registrar_account_id: String,
}

/// 连通性自测的逐项结果。每项要么 ok=true,要么带 detail 解释失败原因。 / The results of the connection self-test. Each item is either ok=true, or with detail to explain the reason for failure.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityCheck {
    pub label: &'static str,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// 4 重自测汇总报告。`all_ok` 任一项失败即 false,前端据此置灰提交按钮。 / 4 Re-self-test summary report. `all_ok` If any failure is false, the front-end will gray up the submission button accordingly.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityTestReport {
    pub all_ok: bool,
    pub checks: Vec<ConnectivityCheck>,
}

fn offbank_cid(cid: &str) -> Result<offbank::InstitutionCidNumber, String> {
    if cid.is_empty() {
        return Err("清算行 CID 长度无效".into());
    }
    cid.as_bytes()
        .to_vec()
        .try_into()
        .map_err(|_| "清算行 CID 长度越界".into())
}

pub fn offbank_nodes_key(cid_number: &str) -> Result<String, String> {
    let key =
        offbank::OffbankNodes::<runtime::Runtime>::hashed_key_for(offbank_cid(cid_number)?);
    Ok(format!("0x{}", hex::encode(key)))
}

pub(crate) fn fetch_offbank_node(cid_number:&str)->Result<Option<OffbankNodeOnChainInfo>,String>{
    let at=nodeclient::query::fetch_finalized_head()?;
    fetch_node_at(cid_number,&at)
}

/// 公网身份和登记代次只由同一最终块决定。
pub fn route_registration(identity:&Identity,domain:&str,port:u16)->Result<Option<[u8;32]>,String>{
    let at=nodeclient::query::fetch_finalized_head()?;
    let Some(node)=fetch_node_at(&identity.offbank_cid,&at)? else{return Ok(None);};
    if node.peer_id!=identity.peer_id || node.rpc_domain!=domain || node.rpc_port!=port {return Ok(None);}
    let key=offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(offbank_cid(&identity.offbank_cid)?);
    let value=nodeclient::query::fetch_storage_at(&format!("0x{}",hex::encode(key)),&at)?
        .ok_or("最终清算行缺少登记编号")?;
    let bytes=hex::decode(value.strip_prefix("0x").ok_or("登记编号编码无效")?)
        .map_err(|_|"登记编号编码无效")?;
    <[u8;32]>::decode_all(&mut bytes.as_slice()).map(Some).map_err(|_|"登记编号长度无效".into())
}

fn fetch_node_at(cid_number:&str,at:&str)->Result<Option<OffbankNodeOnChainInfo>,String>{
    let key = offbank_nodes_key(cid_number)?;
    // (最终确认块读取):节点声明属于业务读取,按 finalized 口径,禁止 best。 / (Final confirmation block reading): The node declaration belongs to business reading, and best is prohibited according to the finalized caliber.
    match nodeclient::query::fetch_storage_at(&key,at)? {
        None => Ok(None),
        Some(hex_data) => {
            let clean = hex_data.strip_prefix("0x").unwrap_or(&hex_data);
            let bytes = hex::decode(clean).map_err(|e| format!("storage hex 解码失败:{e}"))?;
            let info =
                offbank::OffbankNodeInfo::<AccountId32, u32>::decode_all(&mut &bytes[..])
                    .map_err(|e| format!("OffbankNodeInfo SCALE 解码失败:{e}"))?;

            let peer_id = String::from_utf8(info.peer_id.into_inner())
                .map_err(|_| "PeerId 编码非 UTF-8".to_string())?;
            let rpc_domain = String::from_utf8(info.rpc_domain.into_inner())
                .map_err(|_| "RPC 域名编码非 UTF-8".to_string())?;

            let registered_by_bytes: [u8; 32] = info.registrar_account_id.into();
            let registrar_account_id = format!("0x{}", hex::encode(registered_by_bytes));

            Ok(Some(OffbankNodeOnChainInfo {
                cid_number: cid_number.to_string(),
                peer_id,
                rpc_domain,
                rpc_port: info.rpc_port,
                registered_at: info.registered_at as u64,
                registrar_account_id,
            }))
        }
    }
}

#[cfg(test)]
#[path = "../tests/endpoint.rs"]
mod endpoint_tests;
