use super::*;

#[test]
fn proof_is_bound_to_chain_bank_peer_authority_purpose_challenge_and_leaf() {
    let pair = libp2p_identity::Keypair::generate_ed25519();
    let peer = pair.public().to_peer_id().to_string();
    let identity = Identity::new([7; 32], "GD001-SFGF3-665544817-2026", &peer).unwrap();
    let sign = |data: Vec<u8>| Some((pair.public().encode_protobuf(), pair.sign(&data).ok()?));
    let valid = || {
        prove(
            &identity,
            HOST,
            "server",
            Some([2; 32]),
            [8; 32],
            b"leaf",
            sign,
        )
        .unwrap()
    };
    assert_eq!(
        verify(&identity, HOST, "server", Some([2; 32]), [8; 32], valid())
            .unwrap()
            .as_ref(),
        b"leaf"
    );
    assert!(verify(
        &identity,
        HOST,
        "relay-node",
        Some([2; 32]),
        [8; 32],
        valid()
    )
    .is_err());
    assert!(verify(&identity, HOST, "server", Some([2; 32]), [9; 32], valid()).is_err());
    assert!(verify(
        &identity,
        "wrong.example",
        "server",
        Some([2; 32]),
        [8; 32],
        valid()
    )
    .is_err());
    let mut forged = valid();
    forged.leaf = hex::encode(b"other leaf");
    assert!(verify(&identity, HOST, "server", Some([2; 32]), [8; 32], forged).is_err());
    assert!(verify(&identity, HOST, "server", Some([3; 32]), [8; 32], valid()).is_err());
    assert!(verify(&identity, HOST, "server", None, [8; 32], valid()).is_err());
}

fn server() -> (Arc<rustls::ServerConfig>, CertificateDer<'static>) {
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    let cert = rcgen::generate_simple_self_signed(vec![HOST.to_owned()]).unwrap();
    let leaf = cert.cert.der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()));
    let tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![leaf.clone()], key)
    .unwrap();
    (Arc::new(tls), leaf)
}

fn edge(address: std::net::SocketAddr, leaf: CertificateDer<'static>) -> Client {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(leaf).unwrap();
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tcp = TcpStream::connect(address).unwrap();
    tcp.set_read_timeout(Some(STEP)).unwrap();
    tcp.set_write_timeout(Some(STEP)).unwrap();
    tungstenite::client_tls_with_config(
        format!("wss://{HOST}{PATH}"),
        tcp,
        Some(config()),
        Some(tungstenite::Connector::Rustls(Arc::new(tls))),
    )
    .unwrap()
    .0
}

#[test]
fn two_cids_share_one_wss_listener_with_independent_end_to_end_tls() {
    const FIRST: &str = "GD001-SFGF3-665544817-2026";
    const SECOND: &str = "GD001-SFGF9-204717965-2026";
    let pair_a = libp2p_identity::Keypair::generate_ed25519();
    let pair_b = libp2p_identity::Keypair::generate_ed25519();
    let first = Identity::new([7; 32], FIRST, &pair_a.public().to_peer_id().to_string()).unwrap();
    let second = Identity::new([7; 32], SECOND, &pair_b.public().to_peer_id().to_string()).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (outer, ca) = server();
    let gateway = Gateway::default();
    let (tls_a, cert_a) = server();
    let (tls_b, cert_b) = server();
    std::thread::scope(|scope| {
        let g = &gateway;
        let first_ref = &first;
        let second_ref = &second;
        scope.spawn(move || {
            std::thread::scope(|workers| {
                for _ in 0..5 {
                    let (tcp, _) = listener.accept().unwrap();
                    tcp.set_read_timeout(Some(STEP)).unwrap();
                    let outer = outer.clone();
                    workers.spawn(move || {
                        let stream = rustls::StreamOwned::new(
                            rustls::ServerConnection::new(outer).unwrap(),
                            tcp,
                        );
                        let ws = upgrade(Prefix::new(Vec::new(), stream)).unwrap();
                        let _ =
                            g.serve(ws, [7; 32], |identity| {
                                Ok((identity == first_ref || identity == second_ref)
                                    .then_some([2; 32]))
                            });
                    });
                }
            });
        });
        let serve = |id: &Identity,
                     pair: libp2p_identity::Keypair,
                     tls: Arc<rustls::ServerConfig>,
                     cert: CertificateDer<'static>| {
            let sign = move |data: Vec<u8>| {
                Some((pair.public().encode_protobuf(), pair.sign(&data).ok()?))
            };
            let pipe = wait_for_client(
                edge(address, ca.clone()),
                id,
                Some([2; 32]),
                cert.as_ref(),
                &sign,
            )
            .unwrap();
            let mut io =
                rustls::StreamOwned::new(rustls::ServerConnection::new(tls).unwrap(), pipe);
            let mut request = [0; 8];
            io.read_exact(&mut request).unwrap();
            assert_eq!(&request, b"pay-load");
            io.write_all(id.offbank_cid.as_bytes()).unwrap();
            io.flush().unwrap();
        };
        let expected_a = cert_a.clone();
        let expected_b = cert_b.clone();
        scope.spawn(move || serve(first_ref, pair_a, tls_a, cert_a));
        scope.spawn(move || serve(second_ref, pair_b, tls_b, cert_b));
        assert!(dial(edge(address, ca.clone()), &first, Some([1; 32])).is_err());
        for (id, expected) in [(&second, expected_b), (&first, expected_a)] {
            let (pipe, leaf) = dial(edge(address, ca.clone()), id, Some([2; 32])).unwrap();
            assert_eq!(leaf, expected);
            let mut tls = tls_connect(pipe, leaf, None).unwrap();
            tls.write_all(b"pay-load").unwrap();
            let mut returned = vec![0; id.offbank_cid.len()];
            tls.read_exact(&mut returned).unwrap();
            assert_eq!(returned, id.offbank_cid.as_bytes());
        }
    });
}

#[test]
fn offbank_transport_epoch_wire_golden() {
    let identity = Identity {
        genesis_hash: "21".repeat(32),
        offbank_cid: "GD001-SFGF3-665544817-2026".into(),
        peer_id: "fixture-peer".into(),
    };
    let raw = message(
        &identity,
        HOST,
        "server",
        Some([2; 32]),
        [3; 32],
        b"fixture-leaf",
    );
    assert_eq!(
        hex::encode(sp_io::hashing::sha2_256(&raw)),
        "09aca0cfe9ee0e0ea6329a076727ad4989626a67bb3b6762dd2b494887829a98"
    );
}
