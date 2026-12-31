// 节点桌面、链库初始化及清算行 RPC 的回归用例。

macro_rules! node_tests {
    (desktop) => {
        #[test]
        fn node_product_version_is_identical_in_cli_ui_and_tauri() {
            use sc_cli::SubstrateCli;
            let version = nodecontrol::rpc::NODE_VERSION;
            assert_eq!(<crate::cli::Cli as SubstrateCli>::impl_version(), version);
            // 官方测试上下文避免重复嵌入macOS系统plist，版本仍读取同一真实配置。 / The official test context avoids repeated embedding of macOS system plist, and the version still reads the same real configuration.
            let context: tauri::Context<tauri::Wry> =
                tauri::generate_context!("tauri.conf.json", test = true);
            assert_eq!(context.package_info().version.to_string(), version);
        }

        // 绑定仅使用同一最终快照；仅主绑定与无效状态必须区分。 / Bindings use one finalized snapshot; main-only and invalid states must be distinguished.
        #[test]
        fn identity_binding_uses_finalized_snapshot_and_rejects_invalid_facts() {
            use codec::Encode;
            use std::collections::BTreeMap;
            let cid: identity::CidNumberBound = b"CN220-CTZN2-198805201-2026".to_vec().try_into().unwrap();
            let account = runtime::AccountId::new([7; 32]);
            let info = sp_blockchain::Info::<runtime::opaque::Block> {
                best_hash: runtime::Hash::repeat_byte(10),
                best_number: 10,
                genesis_hash: runtime::Hash::zero(),
                finalized_hash: runtime::Hash::repeat_byte(9),
                finalized_number: 9,
                finalized_state: Some((runtime::Hash::repeat_byte(9), 9)),
                number_leaves: 1,
                block_gap: None,
            };
            let registry = identity::CidRecord::<u32> {
                registrar_cid_number: cid.clone(),
                commitment: [0; 32],
                residence_province_code: Default::default(),
                residence_city_code: Default::default(),
                status: identity::CidRecordStatus::Active,
                registered_at: 1,
                revoked_at: None,
            };
            let registry_key = identity::CidRegistry::<runtime::Runtime>::hashed_key_for(&cid);
            let forward_key = identity::AccountIdByCid::<runtime::Runtime>::hashed_key_for(&cid);
            let reverse_key = identity::CidByAccountId::<runtime::Runtime>::hashed_key_for(&account);
            let backup_key = identity::BackupAccountsByCid::<runtime::Runtime>::hashed_key_for(&cid);
            let backups = [runtime::AccountId::new([8; 32]), runtime::AccountId::new([9; 32])];
            let first_reverse = identity::CidByAccountId::<runtime::Runtime>::hashed_key_for(&backups[0]);
            let second_reverse = identity::CidByAccountId::<runtime::Runtime>::hashed_key_for(&backups[1]);
            let mut data = BTreeMap::from([
                (registry_key.clone(), registry.encode()),
                (forward_key.clone(), account.encode()),
                (reverse_key.clone(), cid.encode()),
                (backup_key.clone(), backups.encode()),
                (first_reverse.clone(), cid.encode()),
                (second_reverse, cid.encode()),
            ]);
            let mut calls = 0;
            let value =
                crate::rpc::identity_binding(&cid, &account, info.genesis_hash, &info, |at, key| {
                    assert_eq!(at, info.finalized_hash);
                    assert_ne!(at, info.best_hash);
                    calls += 1;
                    Ok(data.get(&key).cloned())
                })
                .unwrap()
                .unwrap();
            assert_eq!(calls, 6);
            assert_eq!(
                value,
                serde_json::json!({"block":format!("0x{}","09".repeat(32)),"cid_number":std::str::from_utf8(cid.as_slice()).unwrap(),"account_id":format!("0x{}","07".repeat(32)),"accounts":[format!("0x{}","07".repeat(32)),format!("0x{}","08".repeat(32)),format!("0x{}","09".repeat(32))]})
            );
            for backup in &backups {
                assert!(crate::rpc::identity_binding(&cid, backup, info.genesis_hash, &info, |_at, key| Ok(data.get(&key).cloned())).unwrap().is_some());
            }
            let saved_backups = data.remove(&backup_key).unwrap();
            let mut calls = 0;
            let main_only =
                crate::rpc::identity_binding(&cid, &account, info.genesis_hash, &info, |at, key| {
                    assert_eq!(at, info.finalized_hash);
                    calls += 1;
                    Ok(data.get(&key).cloned())
                })
                .unwrap()
                .unwrap();
            assert_eq!(calls, 4);
            assert_eq!(main_only["accounts"], serde_json::json!([format!("0x{}", "07".repeat(32)), null, null]));
            assert!(crate::rpc::identity_binding(&cid, &backups[0], info.genesis_hash, &info, |_at, key| {
                Ok(data.get(&key).cloned())
            }).is_err());
            data.insert(backup_key.clone(), saved_backups);
            for key in [
                first_reverse,
                forward_key.clone(),
                reverse_key.clone(),
            ] {
                let saved = data.remove(&key).unwrap();
                assert!(crate::rpc::identity_binding(
                    &cid,
                    &account,
                    info.genesis_hash,
                    &info,
                    |_at, key| Ok(data.get(&key).cloned())
                )
                .is_err());
                data.insert(key, saved);
            }
            for (key, bytes) in [
                (
                    forward_key.clone(),
                    runtime::AccountId::new([8; 32]).encode(),
                ),
                (backup_key, account.encode()),
                (reverse_key, b"CN220-CTZN2-198805202-2026".to_vec().encode()),
            ] {
                let saved = data.insert(key.clone(), bytes).unwrap();
                assert!(crate::rpc::identity_binding(
                    &cid,
                    &account,
                    info.genesis_hash,
                    &info,
                    |_at, key| Ok(data.get(&key).cloned())
                )
                .is_err());
                data.insert(key, saved);
            }
            let error = crate::rpc::identity_binding(
                &cid,
                &account,
                runtime::Hash::repeat_byte(1),
                &info,
                |_, _| panic!("错误创世链不得读取存储"),
            )
            .unwrap_err();
            assert_eq!(error.code(), -32013);
            let error = crate::rpc::identity_binding(&cid, &account, info.genesis_hash, &info, |_, _| {
                Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32010, "offline", None::<()>,
                ))
            })
            .unwrap_err();
            assert_eq!(error.code(), -32010);
            let mut broken = registry.encode();
            broken.push(0);
            data.insert(registry_key.clone(), broken);
            assert!(
                crate::rpc::identity_binding(&cid, &account, info.genesis_hash, &info, |_at, key| Ok(
                    data.get(&key).cloned()
                ))
                .is_err()
            );
            let mut revoked = registry;
            revoked.status = identity::CidRecordStatus::Revoked;
            revoked.revoked_at = Some(2);
            data.insert(registry_key.clone(), revoked.encode());
            assert!(
                crate::rpc::identity_binding(&cid, &account, info.genesis_hash, &info, |_at, key| Ok(
                    data.get(&key).cloned()
                ))
                .is_err()
            );
            data.remove(&registry_key);
            assert!(
                crate::rpc::identity_binding(&cid, &account, info.genesis_hash, &info, |_at, key| Ok(
                    data.get(&key).cloned()
                ))
                .unwrap()
                .is_none()
            );
        }
    };

    (initialization) => {
        use super::*;
        #[test]
        fn genesis_copy_never_follows_another_country_directory() {
            let root = PathBuf::from(std::env::var_os("CITIZENCHAIN_WORK_DIR").unwrap())
                .join(format!("genesis-link-test-{}", std::process::id()));
            let source = root.join("source");
            let other = root.join("other");
            fs::create_dir_all(&source).unwrap();
            fs::create_dir_all(&other).unwrap();
            fs::write(other.join("key"), b"other-country secret fixture").unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(&other, source.join("linked")).unwrap();
            #[cfg(windows)]
            assert!(std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(source.join("linked"))
                .arg(&other)
                .status()
                .unwrap()
                .success());
            let target = root.join("target");
            assert!(copy_dir_recursive(&source, &target).is_err());
            assert!(!target.join("linked/key").exists());
            assert_eq!(
                fs::read(other.join("key")).unwrap(),
                b"other-country secret fixture"
            );
            fs::remove_dir_all(root).unwrap();
        }
    };

    (offbank_rpc) => {
        #[test]
        fn offbank_live_start_stop_reload_and_conflict() {
            let _ = rustls::crypto::ring::default_provider().install_default();
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let pair = libp2p_identity::Keypair::generate_ed25519();
            let peer = pair.public().to_peer_id().to_string();
            let dir = std::env::temp_dir().join(format!("offbank-live-{peer}"));
            std::fs::create_dir(&dir).unwrap();
            let dir = dir.canonicalize().unwrap();
            let mut control = nodeoffbank::Control::probe(&dir,[1;32],peer).unwrap();
            let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
            let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = occupied.local_addr().unwrap();
            let profile = |enabled| serde_json::from_value::<nodeoffbank::tls::Profile>(json!({
                "cid":cid,"domain":"offbank.example","port":443,"listen":addr,"enabled":enabled,
                "server":{"chain":[],"protected":"fixture"},"client":null,"roots":[]
            })).unwrap();
            let config = || {
                let cert=rcgen::generate_simple_self_signed(vec!["offbank.example".into()]).unwrap();
                Arc::new(ServerConfig::builder().with_no_client_auth().with_single_cert(
                    vec![cert.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into()).unwrap())
            };
            let mut server = BankServer::default();
            let signer:Arc<nodeoffbank::relay::Sign>=Arc::new(|_|None);
            let tls = config();
            rt.block_on(async {
                assert!(server.update(&mut control,profile(true),Some((tls.clone(),false)),true,&signer).await.is_err());
                assert!(nodeoffbank::tls::Profile::load(&dir).unwrap().is_none());
                drop(occupied);
                for _ in 0..100 {
                    server.update(&mut control,profile(true),Some((tls.clone(),false)),true,&signer).await.unwrap();
                    let original = server.endpoint.clone().unwrap();
                    assert!(original.funds().is_none());
                    assert!(std::net::TcpListener::bind(addr).is_err());
                    server.update(&mut control,profile(true),Some((tls.clone(),false)),true,&signer).await.unwrap();
                    assert!(Arc::ptr_eq(&original,server.endpoint.as_ref().unwrap()));
                    server.update(&mut control,profile(false),None,true,&signer).await.unwrap();
                    assert!(server.listener.socket.is_none() && server.listener.jobs.is_empty());
                    assert!(original.funds().is_none());
                    assert!(std::net::TcpListener::bind(addr).is_ok());
                }
                assert!(!nodeoffbank::tls::Profile::load(&dir).unwrap().unwrap().enabled);
                server.update(&mut control,profile(true),Some((tls.clone(),false)),true,&signer).await.unwrap();
                assert!(server.update(&mut control,profile(true),None,true,&signer).await.is_err());
                assert!(Arc::ptr_eq(&server.config.as_ref().unwrap().0,&tls));
                let replacement = config();
                server.update(&mut control,profile(true),Some((replacement.clone(),false)),true,&signer).await.unwrap();
                assert!(Arc::ptr_eq(&server.config.as_ref().unwrap().0,&replacement));
                server.update(&mut control,profile(false),None,true,&signer).await.unwrap();
            });
            // 复用同一节点身份，实际穿过控制队列和 HTTPS 监听循环，不连接公网或真实账本。
            let (send, receive) = futures::channel::mpsc::unbounded();
            control.changes = receive;
            let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
            let client = reqwest::Client::builder().no_proxy().https_only(true)
                .add_root_certificate(reqwest::Certificate::from_der(cert.cert.der()).unwrap())
                .timeout(Duration::from_secs(5)).build().unwrap();
            let tls = Arc::new(ServerConfig::builder().with_no_client_auth().with_single_cert(
                vec![cert.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into()).unwrap());
            rt.block_on(async {
                let worker = tokio::spawn(run(control,move|raw|Some((pair.public().encode_protobuf(),pair.sign(&raw).ok()?))));
                let change = |enabled| {
                    let mut p=profile(enabled);
                    p.domain="127.0.0.1".into();
                    p.port=addr.port();
                    let (reply, rx)=std::sync::mpsc::channel();
                    send.unbounded_send(nodeoffbank::tls::Change{profile:p,config:enabled.then(||(tls.clone(),false)),reply}).unwrap();
                    tokio::task::spawn_blocking(move||rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap())
                };
                for _ in 0..2 {
                    change(true).await.unwrap();
                    let res=client.post(format!("https://{addr}/offbank/identity"))
                        .json(&json!({"challenge":"11".repeat(32)})).send().await.unwrap();
                    assert_eq!(res.status(),200);
                    assert!(!res.headers().contains_key("set-cookie"));
                    let body:Value=res.json().await.unwrap();
                    assert_eq!(body["identity"]["offbankCid"],cid);
                    let request=client.post(format!("https://{addr}/session")).json(&json!({})).send().await.unwrap();
                    assert_eq!(request.status(),401);
                    let stale=tokio::net::TcpStream::connect(addr).await.unwrap();
                    change(false).await.unwrap();
                    assert!(tokio::net::TcpStream::connect(addr).await.is_err());
                    drop(stale);
                }
                drop(send);
                worker.await.unwrap().unwrap();
            });
            std::fs::remove_file(dir.join("offbank-https.json")).unwrap();
            std::fs::remove_dir(dir).unwrap();
        }

        #[test]
        fn offbank_probe_only_denies_every_financial_route() {
            let rt=tokio::runtime::Builder::new_current_thread().build().unwrap();
            let id=nodeoffbank::health::Identity {
                genesis_hash:"11".repeat(32),offbank_cid:"fixture".into(),peer_id:"fixture".into()
            };
            let deny=|path:&str,body:Value| {
                let request=Request {path:path.into(),host:"offbank.example".into(),body,token:None,flow:None,proof:None,body_hash:[0;32],registration:None};
                assert!(dispatch(&id,None,|_|panic!("不得调用节点签名器"),request,None,rt.handle()).is_none());
            };
            for path in ["/session","/offbank/batch","/offbank/batch/lookup"] {deny(path,json!({}));}
            for method in ["queryBalance","queryAccount","queryFeeRate","challenge","prepareWithdraw",
                "prepareClose","pay","authorize","cancel","charge","receipt"] {
                deny("/",json!({"jsonrpc":"2.0","method":format!("offbank_{method}"),"params":[],"id":1}));
            }
            for method in ["system_properties","system_localPeerId"] {
                deny("/",json!({"jsonrpc":"2.0","method":method,"params":[],"id":1}));
            }
            for extra in ["Cookie: x=y\r\n","Authorization: Bearer fixture\r\n"] {
                let raw=format!("POST /offbank/identity HTTP/1.1\r\nHost: offbank.example\r\nContent-Type: application/json\r\nContent-Length: 2\r\n{extra}\r\n{{}}");
                assert!(read_request(&mut raw.as_bytes(),"offbank.example:9443").is_err());
            }
        }

        #[test]
        fn offbank_https_probe_without_ledger_or_client_identity() {
            let _=rustls::crypto::ring::default_provider().install_default();
            let cert=rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
            let tls=Arc::new(ServerConfig::builder().with_no_client_auth().with_single_cert(
                vec![cert.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into()).unwrap());
            let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let host=listener.local_addr().unwrap().to_string();
            let pair=libp2p_identity::Keypair::generate_ed25519();
            let id=nodeoffbank::health::Identity {
                genesis_hash:"22".repeat(32),offbank_cid:"fixture".into(),peer_id:pair.public().to_peer_id().to_string()
            };
            let expected=serde_json::to_value(&id).unwrap();
            let expected_host=host.clone();
            let worker=std::thread::spawn(move||{
                let rt=tokio::runtime::Builder::new_current_thread().build().unwrap();
                let (stream,_)=listener.accept().unwrap();
                let guard=Arc::new(stream.try_clone().unwrap());
                serve(stream,tls,&expected_host,None,guard,|req,peer|dispatch(&id,None,|raw|Some((pair.public().encode_protobuf(),
                    pair.sign(&raw).unwrap())),req,peer,rt.handle())).unwrap();
            });
            let client=reqwest::blocking::Client::builder().no_proxy().https_only(true)
                .timeout(Duration::from_secs(6)).add_root_certificate(reqwest::Certificate::from_der(cert.cert.der()).unwrap())
                .build().unwrap();
            let reply=client.post(format!("https://{host}/offbank/identity"))
                .json(&json!({"challenge":"11".repeat(32)})).send().unwrap();
            assert_eq!(reply.status(),200);
            assert!(!reply.headers().contains_key("set-cookie"));
            let body:Value=reply.json().unwrap();
            assert_eq!(body["identity"],expected);
            assert_eq!(body["signature"].as_str().unwrap().len(),128);
            worker.join().unwrap();
        }

        #[test]
        fn offbank_root_get_only_checks_reachability() {
            let read = |line:&str, host:&str, headers:&str| {
                let raw=format!("{line} HTTP/1.1\r\nHost: {host}\r\n{headers}\r\n");
                read_request(&mut raw.as_bytes(),"offbank.example")
            };
            assert!(matches!(read("GET /","offbank.example:443",""),Ok(None)));
            assert!(matches!(read("GET /","offbank.example","Content-Length: 0\r\n"),Ok(None)));
            assert!(matches!(read("GET /","other.example",""),Err(HttpError::BadRequest)));
            assert!(matches!(read("GET /","offbank.example","Content-Length: 1\r\n"),Err(HttpError::BadRequest)));
            assert!(matches!(read("GET /","offbank.example","Host: other.example\r\n"),Err(HttpError::BadRequest)));
            assert!(matches!(read("GET /","offbank.example","Transfer-Encoding: chunked\r\n"),Err(HttpError::BadRequest)));
            assert!(matches!(read("GET /missing","offbank.example",""),Err(HttpError::NotFound)));
            assert!(matches!(read("PUT /","offbank.example",""),Err(HttpError::Method("GET, POST"))));
            assert!(matches!(read("GET /session","offbank.example",""),Err(HttpError::Method("POST"))));
            assert!(matches!(read("POST /","offbank.example",""),Err(HttpError::BadRequest)));
        }

        #[test]
        fn offbank_https_default_port() {
            assert_eq!(offbank_host("offbank.example"), offbank_host("offbank.example:443"));
            assert_ne!(offbank_host("offbank.example:8443"), offbank_host("offbank.example:443"));
            assert_ne!(offbank_host("offbank.example:8443:443"), offbank_host("offbank.example:8443"));
            assert_ne!(offbank_host("other.example"), offbank_host("offbank.example:443"));
            for (host, origin, accepted) in [
                ("offbank.example", "offbank.example:443", true),
                ("offbank.example:443", "offbank.example", true),
                ("offbank.example:8443", "offbank.example", false),
                ("offbank.example", "other.example:443", false),
            ] {
                let raw = format!("POST / HTTP/1.1\r\nHost: {host}\r\nOrigin: https://{origin}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}");
                assert_eq!(matches!(read_request(&mut raw.as_bytes(),host),Ok(Some(_))), accepted);
            }
        }

        #[test]
        fn offbank_http_rejects_ambiguous_framing_and_untrusted_origins() {
            let request=|extra:&str|{
                let raw=format!("POST /session HTTP/1.1\r\nHost: offbank.example:9443\r\nContent-Type: application/json\r\nContent-Length: 2\r\n{extra}\r\n{{}}");
                read_request(&mut raw.as_bytes(),"offbank.example:9443").ok().flatten()
            };
            assert!(request("").is_some());
            let header=format!("Offbank-Registration: {}\r\n","21".repeat(32));
            assert_eq!(request(&header).unwrap().registration,Some([0x21;32]));
            assert!(request("Offbank-Registration: bad\r\n").is_none());
            assert!(request(&format!("{header}{header}")).is_none());
            for path in ["/offbank/batch","/offbank/batch/lookup","/offbank/batch?override=1","/offbank/other"] {
                let raw=format!("POST {path} HTTP/1.1\r\nHost: offbank.example:9443\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}");
                assert_eq!(read_request(&mut raw.as_bytes(),"offbank.example:9443").ok().flatten().is_some(), matches!(path,"/offbank/batch"|"/offbank/batch/lookup"));
            }
            for extra in ["Content-Length: 2\r\n","Transfer-Encoding: chunked\r\n","Origin: https://other.example\r\n","Authorization: Basic abc\r\n","Host: bad\r\n"]{
                assert!(request(extra).is_none());
            }
        }

        #[test]
        fn offbank_login_envelope_preserves_system_and_deadline() {
            use base64::Engine;
            let fixture:Value=serde_json::from_str(include_str!("../../runtime/genesis/gold/domain.json")).unwrap();
            let row=&fixture["offbank_login"];
            let body=nodeon::qr::login_request_body(row["system"].as_str().unwrap(),row["wallet"].as_str().unwrap()).unwrap();
            let end=row["expires_at_ms"].as_i64().unwrap()/1000;
            let qr=json!(nodeon::qr::SignRequestEnvelope::new(row["login_id"].as_str().unwrap().into(),end-600,end,body));
            assert_eq!(qr["k"],1);
            assert_eq!(qr["b"]["a"],1);
            assert_eq!(qr["e"],end);
            assert_eq!(qr["i"],row["login_id"]);
            assert_eq!(base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(qr["b"]["d"].as_str().unwrap()).unwrap(),row["system"].as_str().unwrap().as_bytes());
        }

        #[test]
        fn offbank_tls_only_exposes_authenticated_peer_and_private_cookie() {
            let _ = rustls::crypto::ring::default_provider().install_default();
            let server = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
            let client = rcgen::generate_simple_self_signed(vec!["client.invalid".into()]).unwrap();
            let mut roots=rustls::RootCertStore::empty();
            roots.add(client.cert.der().clone()).unwrap();
            let verifier=rustls::server::WebPkiClientVerifier::builder(roots.into())
                .allow_unauthenticated().build().unwrap();
            let tls=Arc::new(ServerConfig::builder().with_client_cert_verifier(verifier)
                .with_single_cert(vec![server.cert.der().clone()],
                    rustls::pki_types::PrivatePkcs8KeyDer::from(server.key_pair.serialize_der()).into()).unwrap());
            let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let origin=format!("https://{}",listener.local_addr().unwrap());
            let expected=client.cert.der().clone();
            let expected_host=listener.local_addr().unwrap().to_string();
            let worker=std::thread::spawn(move||{
                for authenticated in [false,true] {
                    let (stream,_)=listener.accept().unwrap();
                    let guard=Arc::new(stream.try_clone().unwrap());
                    serve(stream,tls.clone(),&expected_host,None,guard,|req,peer|{
                        if authenticated {
                            assert_eq!(peer,Some(expected.as_ref()));
                            assert_eq!(req.path,"/");
                            assert_eq!(req.body["method"],"offbank_receipt");
                        } else {
                            assert!(peer.is_none());
                            assert_eq!(req.path,"/session");
                            assert_eq!(req.flow.as_deref(),Some("isolation"));
                        }
                        Some((json!({"ok":true}),None))
                    }).unwrap();
                }
            });
            for authenticated in [false,true] {
                let mut builder=reqwest::blocking::Client::builder().no_proxy().https_only(true)
                    .timeout(Duration::from_secs(6)).add_root_certificate(reqwest::Certificate::from_der(server.cert.der()).unwrap());
                if authenticated {
                    use base64::Engine;
                    let pem=format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
                        base64::engine::general_purpose::STANDARD.encode(client.cert.der()),
                        base64::engine::general_purpose::STANDARD.encode(client.key_pair.serialize_der()));
                    builder=builder.identity(reqwest::Identity::from_pem(pem.as_bytes()).unwrap());
                }
                let transport=builder.build().unwrap();
                let reply=if authenticated {
                    transport.post(&origin).json(&json!({"method":"offbank_receipt"}))
                } else {
                    transport.post(format!("{origin}/session")).header("cookie","__Host-offbank-flow=isolation").json(&json!({}))
                }.send().unwrap();
                assert_eq!(reply.status(),200);
            }
            worker.join().unwrap();
        }
    };
}
