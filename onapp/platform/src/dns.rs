//! 仅回答安装清单中的链上应用域名，由局域网 DNS 按域转发。
use hickory_proto::{
    op::{Message, MessageType, OpCode, ResponseCode},
    rr::{DNSClass, RData, Record, RecordType, rdata::A},
};
use std::{collections::HashSet, io, net::{Ipv4Addr, SocketAddr, SocketAddrV4}, sync::Arc, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::{TcpListener, TcpStream, UdpSocket}, task::JoinSet};

const MAX_QUERY: usize = 4096;

fn answer(packet: &[u8], domains: &HashSet<String>, node: Ipv4Addr) -> Option<Vec<u8>> {
    let message = Message::from_vec(packet).ok()?;
    if message.message_type() != MessageType::Query || message.op_code() != OpCode::Query {
        return None;
    }
    let [query] = message.queries() else { return None };
    let name = query.name().to_ascii().trim_end_matches('.').to_ascii_lowercase();
    let known = query.query_class() == DNSClass::IN && domains.contains(&name);
    let mut response = Message::new();
    response.set_id(message.id())
        .set_message_type(MessageType::Response)
        .set_recursion_desired(message.recursion_desired())
        .set_authoritative(known)
        .add_query(query.clone());
    if !known {
        response.set_response_code(ResponseCode::Refused);
    } else if query.query_type() == RecordType::A {
        response.add_answer(Record::from_rdata(query.name().clone(), 30, RData::A(A(node))));
    }
    response.to_vec().ok()
}

fn local_peer(peer: SocketAddr) -> bool {
    matches!(peer.ip(), std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_loopback() || ip.is_link_local())
}

async fn tcp_reply(mut stream: TcpStream, domains: Arc<HashSet<String>>, node: Ipv4Addr) -> io::Result<()> {
    let size = usize::from(stream.read_u16().await?);
    if size > MAX_QUERY {
        return Ok(());
    }
    let mut packet = vec![0; size];
    stream.read_exact(&mut packet).await?;
    if let Some(response) = answer(&packet, &domains, node) {
        stream.write_u16(response.len() as u16).await?;
        stream.write_all(&response).await?;
    }
    Ok(())
}

pub(crate) async fn serve(domains: HashSet<String>, node: Ipv4Addr) -> io::Result<()> {
    let bind = SocketAddrV4::new(node, 53);
    let udp = UdpSocket::bind(bind).await?;
    let tcp = TcpListener::bind(bind).await?;
    let domains = Arc::new(domains);
    let mut packet = [0; MAX_QUERY];
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            received = udp.recv_from(&mut packet) => {
                let (length, peer) = received?;
                if local_peer(peer) {
                    if let Some(response) = answer(&packet[..length], &domains, node) {
                        let _ = udp.send_to(&response, peer).await;
                    }
                }
            }
            accepted = tcp.accept() => {
                let (stream, peer) = accepted?;
                if local_peer(peer) && clients.len() < 32 {
                    let domains = domains.clone();
                    clients.spawn(async move {
                        let _ = tokio::time::timeout(Duration::from_secs(3), tcp_reply(stream, domains, node)).await;
                    });
                }
            }
            Some(_) = clients.join_next(), if !clients.is_empty() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::{op::Query, rr::Name};

    #[test]
    fn fixed_domain_uses_node_address_and_other_domains_are_refused() {
        let domains = HashSet::from(["food.tuyu.love".into()]);
        let node = Ipv4Addr::new(192, 168, 1, 7);
        for (host, expected) in [("Food.Tuyu.Love.", ResponseCode::NoError), ("example.com.", ResponseCode::Refused)] {
            let mut request = Message::new();
            request.set_id(7).add_query(Query::query(Name::from_ascii(host).unwrap(), RecordType::A));
            let response = Message::from_vec(&answer(&request.to_vec().unwrap(), &domains, node).unwrap()).unwrap();
            assert_eq!(response.id(), 7);
            assert_eq!(response.response_code(), expected);
            assert_eq!(response.answers().first().map(|record| record.data()),
                (expected == ResponseCode::NoError).then_some(&RData::A(A(node))));
        }
    }
}
