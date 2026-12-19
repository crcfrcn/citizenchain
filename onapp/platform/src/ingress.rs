//! 链上应用共用 443 入口。TLS 仍由对应模块终止，入口只按清单中的域名转发。
use crate::modules::Module;
use std::{
    collections::HashMap,
    io::{self, BufRead, Cursor, Read},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Semaphore, mpsc, watch},
    task::JoinSet,
};

const MAX_HELLO: usize = 64 * 1024;
const START_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    module: String,
    address: Option<SocketAddr>,
}

struct Route {
    module: String,
    address: watch::Sender<Option<SocketAddr>>,
    requested: AtomicBool,
    streams: Semaphore,
}

fn routes(modules: Vec<Module>) -> Result<HashMap<String, Arc<Route>>, String> {
    let mut routes = HashMap::new();
    for module in modules {
        let url = reqwest::Url::parse(&module.url).map_err(|error| error.to_string())?;
        let host = url.host_str().filter(|host| !host.ends_with('.'))
            .ok_or("链上应用域名无效")?;
        if url.scheme() != "https" || url.port_or_known_default() != Some(443)
            || !url.username().is_empty() || url.password().is_some()
            || url.path() != "/" || url.query().is_some() || url.fragment().is_some()
        {
            return Err("链上应用入口必须使用 HTTPS 443 域名".into());
        }
        let route = Route {
            module: module.id,
            address: watch::channel(None).0,
            requested: AtomicBool::new(false),
            streams: Semaphore::new(128),
        };
        if routes.insert(host.to_owned(), Arc::new(route)).is_some() {
            return Err("链上应用域名重复".into());
        }
    }
    Ok(routes)
}

fn current_update(routes: &HashMap<String, Arc<Route>>, input: &[u8]) -> Result<(), String> {
    let update: Update = serde_json::from_slice(input).map_err(|_| "模块路由更新格式无效")?;
    if update.address.is_some_and(|address| address.ip() != Ipv4Addr::LOCALHOST || address.port() < 1024) {
        return Err("模块路由必须使用本机回环端口".into());
    }
    let route = routes.values().find(|route| route.module == update.module)
        .ok_or("模块路由未登记")?;
    route.address.send_replace(update.address);
    route.requested.store(false, Ordering::Release);
    Ok(())
}

fn updates() -> mpsc::Receiver<Vec<u8>> {
    let (send, receive) = mpsc::channel(32);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = Vec::new();
            match (&mut input).take(1025).read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if line.len() <= 1024 && line.ends_with(b"\n") => {
                    if send.blocking_send(line).is_err() {
                        break;
                    }
                }
                Ok(_) => break,
            }
        }
    });
    receive
}

async fn hello(stream: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut acceptor = rustls::server::Acceptor::default();
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    while bytes.len() < MAX_HELLO {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        let mut input = Cursor::new(&chunk[..read]);
        while input.position() < read as u64 {
            if acceptor.read_tls(&mut input)? == 0 {
                break;
            }
            match acceptor.accept() {
                Ok(Some(accepted)) => {
                    let name = accepted.client_hello().server_name().map(str::to_ascii_lowercase)
                        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
                    return Ok((name, bytes));
                }
                Ok(None) => {}
                Err(_) => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

async fn backend(route: &Route) -> Result<SocketAddr, String> {
    let mut address = route.address.subscribe();
    if let Some(current) = *address.borrow_and_update() {
        return Ok(current);
    }
    if !route.requested.swap(true, Ordering::AcqRel) {
        println!("{}", serde_json::json!({"onapp_start": route.module}));
    }
    match tokio::time::timeout(START_TIMEOUT, address.wait_for(Option::is_some)).await {
        Ok(Ok(address)) => address.ok_or_else(|| "模块未就绪".to_string()),
        _ => {
            route.requested.store(false, Ordering::Release);
            Err("模块未就绪".into())
        }
    }
}

async fn forward(
    mut stream: TcpStream,
    routes: Arc<HashMap<String, Arc<Route>>>,
    handshakes: tokio::sync::OwnedSemaphorePermit,
) -> io::Result<()> {
    let (name, bytes) = tokio::time::timeout(Duration::from_secs(5), hello(&mut stream)).await??;
    let route = routes.get(&name).ok_or(io::ErrorKind::NotFound)?;
    let _permit = route.streams.try_acquire().map_err(|_| io::ErrorKind::WouldBlock)?;
    drop(handshakes);
    let address = backend(route).await.map_err(io::Error::other)?;
    let mut upstream = match tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(address)).await {
        Ok(Ok(upstream)) => upstream,
        _ => {
            route.address.send_if_modified(|current| {
                if *current == Some(address) {
                    *current = None;
                    true
                } else {
                    false
                }
            });
            let address = backend(route).await.map_err(io::Error::other)?;
            tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(address)).await??
        }
    };
    upstream.write_all(&bytes).await?;
    tokio::io::copy_bidirectional(&mut stream, &mut upstream).await?;
    Ok(())
}

pub(crate) async fn serve(modules: Vec<Module>) -> Result<(), String> {
    let routes = Arc::new(routes(modules)?);
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 443))
        .await.map_err(|error| format!("无法监听链上应用 443: {error}"))?;
    let dns = async {
        let node = onstate::lan_address(53)?;
        let SocketAddr::V4(node) = node else { return Err("局域网 DNS 地址无效".to_string()); };
        crate::dns::serve(routes.keys().cloned().collect(), *node.ip())
            .await.map_err(|error| format!("局域网 DNS 启动失败: {error}"))
    };
    tokio::pin!(dns);
    let mut dns_running = true;
    let (mut updates, mut tasks) = (updates(), JoinSet::new());
    let handshakes = Arc::new(Semaphore::new(128));
    println!(r#"{{"onapp_ready":".platform"}}"#);
    loop {
        tokio::select! {
            result = &mut dns, if dns_running => {
                dns_running = false;
                if let Err(error) = result {
                    eprintln!("[链上应用] {error}");
                }
            }
            update = updates.recv() => {
                let Some(update) = update else { break; };
                if let Err(error) = current_update(&routes, &update) {
                    eprintln!("[链上应用] {error}");
                }
            }
            Some(_) = tasks.join_next(), if !tasks.is_empty() => {}
            result = listener.accept() => {
                let (stream, peer) = result.map_err(|error| error.to_string())?;
                if !matches!(peer.ip(), std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_loopback() || ip.is_link_local()) {
                    continue;
                }
                if let Ok(permit) = handshakes.clone().try_acquire_owned() {
                    let routes = routes.clone();
                    tasks.spawn(async move { let _ = forward(stream, routes, permit).await; });
                }
            }
        }
    }
    tasks.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_listener_forwards_two_tls_names_to_separate_backends() {
        use axum::{Router, routing::get};
        let _ = rustls::crypto::ring::default_provider().install_default();
        let modules = vec![
            Module { id: "tuyufood".into(), name: "餐饮".into(), icon: "tuyufood.png".into(),
                url: "https://food.tuyu.love".into() },
            Module { id: "tuyuhotel".into(), name: "酒店".into(), icon: "tuyuhotel.png".into(),
                url: "https://hotel.tuyu.love".into() },
        ];
        let routes = Arc::new(routes(modules).unwrap());
        let proxy = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let gateway = proxy.local_addr().unwrap();
        let mut client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5));
        let mut upstreams = Vec::new();
        for (module, host) in [("tuyufood", "food.tuyu.love"), ("tuyuhotel", "hotel.tuyu.love")] {
            let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            socket.set_nonblocking(true).unwrap();
            let address = socket.local_addr().unwrap();
            let material = rcgen::generate_simple_self_signed(vec![host.to_owned()]).unwrap();
            let pem = material.cert.pem();
            let tls = axum_server::tls_rustls::RustlsConfig::from_pem(
                pem.as_bytes().to_vec(), material.key_pair.serialize_pem().into_bytes(),
            ).await.unwrap();
            upstreams.push(tokio::spawn(axum_server::from_tcp_rustls(socket, tls).unwrap()
                .serve(Router::new().route("/", get(move || async move { module })).into_make_service())));
            client = client.resolve(host, gateway)
                .add_root_certificate(reqwest::Certificate::from_pem(pem.as_bytes()).unwrap());
            current_update(&routes, serde_json::json!({"module":module, "address":address})
                .to_string().as_bytes()).unwrap();
        }
        let proxy_task = tokio::spawn(async move {
            let permits = Arc::new(Semaphore::new(8));
            loop {
                let (stream, _) = proxy.accept().await.unwrap();
                let permit = permits.clone().acquire_owned().await.unwrap();
                let routes = routes.clone();
                tokio::spawn(forward(stream, routes, permit));
            }
        });
        let client = client.build().unwrap();
        for (host, expected) in [("food.tuyu.love", "tuyufood"), ("hotel.tuyu.love", "tuyuhotel")] {
            assert_eq!(client.get(format!("https://{host}:{}/", gateway.port())).send().await.unwrap()
                .text().await.unwrap(), expected);
        }
        proxy_task.abort();
        for task in upstreams {
            task.abort();
        }
    }

    #[test]
    fn route_updates_only_change_the_declared_module() {
        let modules = serde_json::from_str(r#"[
          {"id":"tuyufood","name":"餐饮","icon":"tuyufood.png","url":"https://food.tuyu.love"},
          {"id":"tuyuhotel","name":"酒店","icon":"tuyuhotel.png","url":"https://hotel.tuyu.love"}
        ]"#).unwrap();
        let routes = routes(modules).unwrap();
        current_update(&routes, br#"{"module":"tuyufood","address":"127.0.0.1:18281"}"#).unwrap();
        assert_eq!(*routes["food.tuyu.love"].address.borrow(), Some("127.0.0.1:18281".parse().unwrap()));
        assert!(routes["hotel.tuyu.love"].address.borrow().is_none());
        assert!(current_update(&routes, br#"{"module":"tuyufood","address":"192.168.0.5:1234"}"#).is_err());
        current_update(&routes, br#"{"module":"tuyufood","address":null}"#).unwrap();
        assert!(routes["food.tuyu.love"].address.borrow().is_none());
    }
}
