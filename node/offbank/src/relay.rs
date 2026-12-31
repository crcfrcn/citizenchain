//! 默认接入只按链与机构分流，内层 TLS 记录原样转交目标节点。
use crate::health::{route_registration, Identity};
use codec::Encode;
use rustls::pki_types::CertificateDer;
use rustls_platform_verifier::BuilderVerifierExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::TcpStream,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};
use tungstenite::{client::IntoClientRequest, stream::MaybeTlsStream, Message, WebSocket};

pub const HOST: &str = onapp_offbank::operations::settlement::FUNDING_HOST;
pub const PATH: &str = "/offbank/connect";
pub const LEAF_PATH: &str = "/offbank/verify";
const LIMIT: usize = 65536;
const STEP: Duration = Duration::from_secs(8);
const WAIT: Duration = Duration::from_secs(20);
pub type Client = WebSocket<MaybeTlsStream<TcpStream>>;

pub fn is_default(domain: &str, port: u16) -> bool {
    domain == HOST && port == 443
}

pub fn config() -> tungstenite::protocol::WebSocketConfig {
    tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(LIMIT))
        .max_frame_size(Some(LIMIT))
}

pub fn open() -> Result<Client, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_platform_verifier()
        .map_err(|e| e.to_string())?
        .with_no_client_auth();
    let request = format!("wss://{HOST}{PATH}")
        .into_client_request()
        .map_err(|e| e.to_string())?;
    use std::net::ToSocketAddrs;
    let addresses = (HOST, 443)
        .to_socket_addrs()
        .map_err(|_| "默认入口无法解析")?;
    let socket = addresses
        .take(8)
        .find_map(|addr| TcpStream::connect_timeout(&addr, STEP).ok())
        .ok_or("默认入口无法连接")?;
    socket
        .set_read_timeout(Some(STEP))
        .map_err(|e| e.to_string())?;
    socket
        .set_write_timeout(Some(STEP))
        .map_err(|e| e.to_string())?;
    tungstenite::client_tls_with_config(
        request,
        socket,
        Some(config()),
        Some(tungstenite::Connector::Rustls(Arc::new(tls))),
    )
    .map(|(ws, _)| ws)
    .map_err(|e| e.to_string())
}

pub fn client_timeout(ws: &Client, duration: Duration) -> io::Result<()> {
    match ws.get_ref() {
        MaybeTlsStream::Rustls(stream) => stream.sock.set_read_timeout(Some(duration)),
        _ => Err(io::Error::other("默认入口必须使用 TLS")),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub identity: Identity,
    pub mode: Mode,
    pub registration_id: Option<[u8; 32]>,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Node,
    ProbeNode,
    Probe,
    Client,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub leaf: String,
    pub key: String,
    pub signature: String,
}

fn message(
    identity: &Identity,
    authority: &str,
    purpose: &str,
    registration: Option<[u8; 32]>,
    nonce: [u8; 32],
    leaf: &[u8],
) -> Vec<u8> {
    (
        b"offbank/transport/v2",
        purpose,
        &identity.genesis_hash,
        &identity.offbank_cid,
        &identity.peer_id,
        authority,
        registration,
        nonce,
        sp_io::hashing::sha2_256(leaf),
    )
        .encode()
}

pub fn prove(
    identity: &Identity,
    authority: &str,
    purpose: &str,
    registration: Option<[u8; 32]>,
    nonce: [u8; 32],
    leaf: &[u8],
    sign: impl FnOnce(Vec<u8>) -> Option<(Vec<u8>, Vec<u8>)>,
) -> Option<Proof> {
    let (key, signature) = sign(message(
        identity,
        authority,
        purpose,
        registration,
        nonce,
        leaf,
    ))?;
    Some(Proof {
        leaf: hex::encode(leaf),
        key: hex::encode(key),
        signature: hex::encode(signature),
    })
}

pub fn verify(
    identity: &Identity,
    authority: &str,
    purpose: &str,
    registration: Option<[u8; 32]>,
    nonce: [u8; 32],
    proof: Proof,
) -> Result<CertificateDer<'static>, String> {
    if proof.leaf.len() > 32768 || proof.key.len() > 512 || proof.signature.len() > 512 {
        return Err("清算行身份证明过大".into());
    }
    let certificate = hex::decode(proof.leaf).map_err(|_| "清算行证书编码无效")?;
    let bits = hex::decode(proof.key).map_err(|_| "清算行公钥无效")?;
    let key =
        libp2p_identity::PublicKey::try_decode_protobuf(&bits).map_err(|_| "清算行公钥无效")?;
    let signature = hex::decode(proof.signature).map_err(|_| "清算行签名无效")?;
    if key.to_peer_id().to_string() != identity.peer_id
        || !key.verify(
            &message(
                identity,
                authority,
                purpose,
                registration,
                nonce,
                &certificate,
            ),
            &signature,
        )
    {
        return Err("清算行节点身份不符".into());
    }
    Ok(CertificateDer::from(certificate))
}

pub fn send<T: Serialize>(ws: &mut WebSocket<impl Read + Write>, value: &T) -> Result<(), String> {
    ws.send(Message::Text(
        serde_json::to_string(value)
            .map_err(|e| e.to_string())?
            .into(),
    ))
    .map_err(|e| e.to_string())
}
pub fn receive<T: serde::de::DeserializeOwned>(
    ws: &mut WebSocket<impl Read + Write>,
) -> Result<T, String> {
    loop {
        match ws.read().map_err(|e| e.to_string())? {
            Message::Text(body) => {
                return serde_json::from_str(&body).map_err(|_| "接入消息无效".into())
            }
            Message::Ping(_) | Message::Pong(_) => ws.flush().map_err(|e| e.to_string())?,
            _ => return Err("接入消息类型无效".into()),
        }
    }
}

pub fn nonce() -> [u8; 32] {
    rand::random()
}

fn registered(identity: &Identity) -> Result<Option<[u8; 32]>, String> {
    route_registration(identity, HOST, 443)
}

pub struct Prefix<S> {
    head: io::Cursor<Vec<u8>>,
    pub stream: S,
}
impl<S> Prefix<S> {
    pub fn new(head: Vec<u8>, stream: S) -> Self {
        Self {
            head: io::Cursor::new(head),
            stream,
        }
    }
}
impl<S: Read> Read for Prefix<S> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.head.read(out)?;
        if n > 0 {
            Ok(n)
        } else {
            self.stream.read(out)
        }
    }
}
impl<S: Write> Write for Prefix<S> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.stream.write(data)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}
pub type GatewaySocket =
    WebSocket<Prefix<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>>;
type Slot = (String, String, String, Option<[u8; 32]>);
type Waiting = (u64, mpsc::SyncSender<GatewaySocket>);

#[derive(Default)]
pub struct Gateway {
    slots: Mutex<HashMap<Slot, Waiting>>,
    jobs: std::sync::atomic::AtomicUsize,
}

impl Gateway {
    /// 转发任务独立于普通 HTTPS 请求槽位，保持现有商户入口的并发预算。
    pub fn spawn(
        self: &Arc<Self>,
        ws: GatewaySocket,
        genesis: [u8; 32],
        connection: Arc<TcpStream>,
    ) -> Option<()> {
        self.jobs
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < 192).then_some(n + 1)
            })
            .ok()?;
        let gateway = self.clone();
        tokio::task::spawn_blocking(move || {
            let _connection = connection;
            let _ = gateway.serve(ws, genesis, registered);
            gateway.jobs.fetch_sub(1, Ordering::AcqRel);
        });
        Some(())
    }

    fn serve(
        &self,
        mut ws: GatewaySocket,
        genesis: [u8; 32],
        authorized: impl Fn(&Identity) -> Result<Option<[u8; 32]>, String>,
    ) -> Result<(), String> {
        let route: Route = receive(&mut ws)?;
        let id = Identity::new(
            genesis,
            &route.identity.offbank_cid,
            &route.identity.peer_id,
        )?;
        if id != route.identity {
            return Err("接入链不符".into());
        }
        let probe = matches!(route.mode, Mode::ProbeNode | Mode::Probe);
        let registration = route.registration_id;
        if probe != registration.is_none() || (!probe && authorized(&id)? != registration) {
            return Err("清算行接入登记代次不符".into());
        }
        let slot = (
            id.genesis_hash.clone(),
            id.offbank_cid.clone(),
            id.peer_id.clone(),
            registration,
        );
        if matches!(route.mode, Mode::Client | Mode::Probe) {
            let until = std::time::Instant::now() + Duration::from_secs(2);
            loop {
                let candidate = self.slots.lock().map_err(|_| "接入暂不可用")?.remove(&slot);
                if let Some((_, tx)) = candidate {
                    return tx.try_send(ws).map_err(|_| "清算行连接已关闭".into());
                }
                if std::time::Instant::now() >= until {
                    return Err("清算行未连接".into());
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        let challenge = nonce();
        send(&mut ws, &challenge)?;
        let proof: Proof = receive(&mut ws)?;
        if !proof.leaf.is_empty() {
            return Err("接入登记只接受节点签名".into());
        }
        let purpose = if probe { "relay-probe" } else { "relay-node" };
        verify(&id, HOST, purpose, registration, challenge, proof)?;
        let (tx, rx) = mpsc::sync_channel(1);
        let lease = rand::random();
        {
            let mut slots = self.slots.lock().map_err(|_| "接入暂不可用")?;
            if slots.len() >= 512 || slots.contains_key(&slot) {
                return Err("清算行接入正在使用".into());
            }
            slots.insert(slot.clone(), (lease, tx));
        }
        let client = rx.recv_timeout(WAIT);
        if let Ok(mut slots) = self.slots.lock() {
            if slots.get(&slot).is_some_and(|(tag, _)| *tag == lease) {
                slots.remove(&slot);
            }
        }
        if let Ok(client) = client {
            if !probe && authorized(&id)? != registration {
                return Err("清算行登记已变化".into());
            }
            send(&mut ws, &true)?;
            copy(ws, client, || {
                probe || authorized(&id).is_ok_and(|current| current == registration)
            })?;
        }
        Ok(())
    }
}

fn retry(e: &tungstenite::Error) -> bool {
    matches!(e,tungstenite::Error::Io(e) if matches!(e.kind(),io::ErrorKind::TimedOut|io::ErrorKind::WouldBlock|io::ErrorKind::Interrupted))
}

fn copy(
    mut node: GatewaySocket,
    mut client: GatewaySocket,
    still_registered: impl Fn() -> bool,
) -> Result<(), String> {
    for ws in [&mut node, &mut client] {
        ws.get_mut()
            .stream
            .sock
            .set_read_timeout(Some(Duration::from_millis(30)))
            .map_err(|e| e.to_string())?;
    }
    let start = std::time::Instant::now();
    let mut checked = start;
    while start.elapsed() < Duration::from_secs(25) {
        if checked.elapsed() >= Duration::from_secs(1) {
            if !still_registered() {
                return Err("清算行登记已变化".into());
            }
            checked = std::time::Instant::now();
        }
        forward(&mut node, &mut client)?;
        forward(&mut client, &mut node)?;
    }
    Ok(())
}

fn forward(source: &mut GatewaySocket, target: &mut GatewaySocket) -> Result<(), String> {
    match source.read() {
        Ok(Message::Text(text)) => target
            .send(Message::Text(text))
            .map_err(|e| e.to_string())?,
        Ok(Message::Binary(bytes)) => target
            .send(Message::Binary(bytes))
            .map_err(|e| e.to_string())?,
        Ok(Message::Ping(_) | Message::Pong(_)) => source.flush().map_err(|e| e.to_string())?,
        Err(ref e) if retry(e) => {}
        _ => {
            let _ = target.close(None);
            return Err("清算行流已关闭".into());
        }
    }
    Ok(())
}

/// 一个请求一条内层 TLS 流。WebSocket 帧边界不进入 HTTPS。
pub struct Pipe<S: Read + Write> {
    ws: WebSocket<S>,
    pending: std::io::Cursor<tungstenite::Bytes>,
}
impl<S: Read + Write> Pipe<S> {
    pub fn new(ws: WebSocket<S>) -> Self {
        Self {
            ws,
            pending: std::io::Cursor::new(tungstenite::Bytes::new()),
        }
    }
}
impl<S: Read + Write> Read for Pipe<S> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            let n = self.pending.read(out)?;
            if n > 0 {
                return Ok(n);
            }
            match self.ws.read().map_err(io::Error::other)? {
                Message::Binary(bytes) => self.pending = std::io::Cursor::new(bytes),
                Message::Close(_) => return Ok(0),
                Message::Ping(_) | Message::Pong(_) => self.ws.flush().map_err(io::Error::other)?,
                _ => return Err(io::Error::other("资金通道只接受 TLS 数据")),
            }
        }
    }
}
impl<S: Read + Write> Write for Pipe<S> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let count = data.len().min(LIMIT);
        if count > 0 {
            self.ws
                .send(Message::Binary(data[..count].to_vec().into()))
                .map_err(io::Error::other)?;
        }
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.ws.flush().map_err(io::Error::other)
    }
}

pub type Sign = dyn Fn(Vec<u8>) -> Option<(Vec<u8>, Vec<u8>)> + Send + Sync;
fn wait_for_client(
    mut ws: Client,
    identity: &Identity,
    registration: Option<[u8; 32]>,
    leaf: &[u8],
    sign: &Sign,
) -> Result<Pipe<MaybeTlsStream<TcpStream>>, String> {
    let probe = registration.is_none();
    let mode = if probe { Mode::ProbeNode } else { Mode::Node };
    send(
        &mut ws,
        &Route {
            identity: identity.clone(),
            mode,
            registration_id: registration,
        },
    )?;
    let challenge = receive(&mut ws)?;
    let purpose = if probe { "relay-probe" } else { "relay-node" };
    send(
        &mut ws,
        &prove(identity, HOST, purpose, registration, challenge, &[], sign)
            .ok_or("节点签名不可用")?,
    )?;
    client_timeout(&ws, WAIT + STEP).map_err(|e| e.to_string())?;
    if !receive::<bool>(&mut ws)? {
        return Err("接入未完成".into());
    }
    client_timeout(&ws, STEP).map_err(|e| e.to_string())?;
    let challenge = receive(&mut ws)?;
    send(
        &mut ws,
        &prove(
            identity,
            HOST,
            "server",
            registration,
            challenge,
            leaf,
            sign,
        )
        .ok_or("节点签名不可用")?,
    )?;
    Ok(Pipe::new(ws))
}

pub fn connect(
    identity: &Identity,
    registration: Option<[u8; 32]>,
) -> Result<(Pipe<MaybeTlsStream<TcpStream>>, CertificateDer<'static>), String> {
    dial(open()?, identity, registration)
}
fn dial(
    mut ws: Client,
    identity: &Identity,
    registration: Option<[u8; 32]>,
) -> Result<(Pipe<MaybeTlsStream<TcpStream>>, CertificateDer<'static>), String> {
    send(
        &mut ws,
        &Route {
            identity: identity.clone(),
            mode: if registration.is_none() {
                Mode::Probe
            } else {
                Mode::Client
            },
            registration_id: registration,
        },
    )?;
    let challenge = nonce();
    send(&mut ws, &challenge)?;
    let cert = verify(
        identity,
        HOST,
        "server",
        registration,
        challenge,
        receive(&mut ws)?,
    )?;
    Ok((Pipe::new(ws), cert))
}

/// 运行任务随 HTTPS 设置切换退出，未登记时仅提供身份自测。
pub fn run_node(
    identity: Identity,
    leaf: CertificateDer<'static>,
    stop: Arc<AtomicBool>,
    sign: Arc<Sign>,
    serve: impl Fn(Pipe<MaybeTlsStream<TcpStream>>, Option<[u8; 32]>) + Send + Sync,
) {
    while !stop.load(Ordering::Acquire) {
        if let Ok(registration) = registered(&identity) {
            if let Ok(pipe) = open()
                .and_then(|ws| wait_for_client(ws, &identity, registration, leaf.as_ref(), &*sign))
            {
                if !stop.load(Ordering::Acquire)
                    && registered(&identity).is_ok_and(|current| current == registration)
                {
                    serve(pipe, registration);
                    continue;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
#[path = "../tests/relay.rs"]
mod tests;

pub fn upgrade(
    stream: Prefix<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>,
) -> Result<GatewaySocket, String> {
    tungstenite::accept_hdr_with_config(
        stream,
        |request: &tungstenite::handshake::server::Request, response| {
            if request.uri().path() != PATH
                || request.uri().query().is_some()
                || ["cookie", "authorization", "offbank-proof"]
                    .iter()
                    .any(|key| request.headers().contains_key(*key))
                || !matches!(
                    request
                        .headers()
                        .get("host")
                        .and_then(|host| host.to_str().ok()),
                    Some("offbanks.crcfrcn.com" | "offbanks.crcfrcn.com:443")
                )
            {
                return Err(tungstenite::http::Response::builder()
                    .status(400)
                    .body(Some("接入地址无效".into()))
                    .unwrap());
            }
            Ok(response)
        },
        Some(config()),
    )
    .map_err(|e| e.to_string())
}

pub fn tls_connect<S: Read + Write>(
    pipe: S,
    leaf: CertificateDer<'static>,
    config: Option<rustls::ClientConfig>,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, S>, String> {
    let config = match config {
        Some(config) => config,
        None => {
            let mut roots = rustls::RootCertStore::empty();
            roots.add(leaf.clone()).map_err(|_| "清算行证书无效")?;
            rustls::ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(roots)
            .with_no_client_auth()
        }
    };
    let host = rustls::pki_types::ServerName::try_from(HOST).map_err(|_| "默认入口无效")?;
    let mut conn =
        rustls::ClientConnection::new(Arc::new(config), host).map_err(|e| e.to_string())?;
    let mut pipe = pipe;
    while conn.is_handshaking() {
        conn.complete_io(&mut pipe).map_err(|e| e.to_string())?;
    }
    if conn.peer_certificates().and_then(|chain| chain.first()) != Some(&leaf) {
        return Err("清算行证书与身份不一致".into());
    }
    Ok(rustls::StreamOwned::new(conn, pipe))
}

pub fn post(
    stream: &mut (impl Read + Write),
    host: &str,
    path: &str,
    body: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let body = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    if body.len() > LIMIT {
        return Err("资金请求过大".into());
    }
    write!(stream,"POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",body.len()).map_err(|e|e.to_string())?;
    stream
        .write_all(&body)
        .and_then(|_| stream.flush())
        .map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    stream
        .take((LIMIT + 8193) as u64)
        .read_to_end(&mut response)
        .map_err(|e| e.to_string())?;
    let end = response
        .windows(4)
        .position(|p| p == b"\r\n\r\n")
        .ok_or("清算行响应无效")?;
    if end > 8192 || response.len() - end - 4 > LIMIT || !response.starts_with(b"HTTP/1.1 200 ") {
        return Err("清算行响应无效".into());
    }
    serde_json::from_slice(&response[end + 4..]).map_err(|_| "清算行响应无效".into())
}

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    sp_io::hashing::sha2_256(bytes)
}
