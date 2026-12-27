// Moved chain regression tests, mounted beside their original implementation scopes.

macro_rules! chain_tests {
    (chain_identity) => {
        // 验证CID有效绑定、修订及投票身份状态和严格SCALE解码。 / Verify the effective binding, revision and voting identity status of CID and strict SCALE decoding.

        use super::*;
        use codec::Encode;

        #[test]
        fn personal_wallet_membership_accepts_main_and_each_current_backup() {
            let [main, first, second, replacement] = [1, 2, 3, 4].map(|byte| [byte; 32]);
            for wallet in [main, first, second] {
                assert!(is_current_cid_wallet(wallet, main, Some([first, second])));
            }
            assert!(!is_current_cid_wallet(replacement, main, Some([first, second])));
            assert!(!is_current_cid_wallet(first, main, Some([replacement, second])));
            assert!(is_current_cid_wallet(replacement, main, Some([replacement, second])));
            assert!(!is_current_cid_wallet(first, main, Some([first, first])));
            assert!(!is_current_cid_wallet(first, main, Some([main, first])));
        }

        #[test]
        fn active_binding_requires_current_account() {
            let snapshot = FinalizedCitizenIdentity {
                genesis_hash: [0; 32],
                identity_version: 0,
                finalized_block_hash: [1; 32],
                finalized_block_number: 7,
                chain_now_seconds: 100,
                cid_status: FinalizedCidStatus::Active,
                registrar_cid_number: Some(b"CN001-CREG-0001".to_vec()),
                commitment: Some([2; 32]),
                residence_province_code: b"GD".to_vec(),
                residence_city_code: b"001".to_vec(),
                account_id: None,
                backups: None,
                supports_real_name: false,
                real_name: None,
                voting: None,
                candidate: None,
            };
            assert_eq!(snapshot.active_binding(), None);
        }

        #[test]
        fn revoked_cid_has_no_active_binding_even_when_audit_mapping_remains() {
            let snapshot = FinalizedCitizenIdentity {
                genesis_hash: [0; 32],
                identity_version: 0,
                finalized_block_hash: [1; 32],
                finalized_block_number: 7,
                chain_now_seconds: 100,
                cid_status: FinalizedCidStatus::Revoked,
                registrar_cid_number: Some(b"CN001-CREG-0001".to_vec()),
                commitment: Some([2; 32]),
                residence_province_code: b"GD".to_vec(),
                residence_city_code: b"001".to_vec(),
                account_id: Some([3; 32]),
                backups: None,
                supports_real_name: true,
                real_name: Some([8; 32]),
                voting: None,
                candidate: None,
            };
            assert_eq!(snapshot.active_binding(), None);
        }

        #[test]
        fn voting_identity_keeps_the_same_wallet_binding() {
            let snapshot = FinalizedCitizenIdentity {
                genesis_hash: [0; 32],
                identity_version: 0,
                finalized_block_hash: [1; 32],
                finalized_block_number: 7,
                chain_now_seconds: 100,
                cid_status: FinalizedCidStatus::Active,
                registrar_cid_number: Some(b"CN001-CREG-0001".to_vec()),
                commitment: Some([2; 32]),
                residence_province_code: b"GD".to_vec(),
                residence_city_code: b"001".to_vec(),
                account_id: Some([3; 32]),
                backups: None,
                supports_real_name: true,
                real_name: Some([8; 32]),
                voting: Some(FinalizedVotingIdentity {
                    passport_valid_from: 20260101,
                    passport_valid_until: 20360101,
                    citizen_status: 0,
                    residence_province_code: b"GD".to_vec(),
                    residence_city_code: b"001".to_vec(),
                    residence_town_code: b"001001".to_vec(),
                }),
                candidate: None,
            };
            assert_eq!(snapshot.account_at_slot(0), Some([3; 32]));
            assert_eq!(snapshot.account_at_slot(1), None);
        }

        #[test]
        fn finalized_storage_decode_rejects_trailing_layout_bytes() {
            let mut encoded_record = (
                b"CN001-CREG-0001".to_vec(),
                [0x44u8; 32],
                Vec::<u8>::new(),
                Vec::<u8>::new(),
                0u8,
                42u32,
                Option::<u32>::None,
            )
                .encode();
            let decoded: RawCidRecord = match decode_all(&encoded_record, "CidRegistry fixture") {
                Ok(value) => value,
                Err(error) => panic!("exact record should decode: {error}"),
            };
            assert_eq!(decoded.status, 0);
            encoded_record.push(0xff);
            assert!(decode_all::<RawCidRecord>(&encoded_record, "CidRegistry fixture").is_err());
        }

        #[test]
        fn timestamp_may_only_be_missing_at_genesis() {
            assert_eq!(finalized_chain_now_millis(0, None), Ok(0));
            assert_eq!(finalized_chain_now_millis(7, Some(12_000)), Ok(12_000));
            assert!(finalized_chain_now_millis(7, None).is_err());
        }
    };

    (chain_runtime) => {
        // 验证官方RPC字段、人员任职及平台链状态的解码合同。 / Verify the decoding contract of the official RPC field, personnel position and platform chain status.

        use super::{
            is_production_mode, parse_hex_hash32, trusted_production_chain_by_hash,
            ActiveMembership, FRG_CODE,
        };

        #[test]
        fn upstream_rpc_envelopes_keep_official_jsonrpc_fields() {
            // JSON-RPC 的 jsonrpc/id 属于上游封装，局部投影不得拒绝未使用的官方字段。 / The jsonrpc/id of JSON-RPC belongs to the upstream encapsulation, and the local projection must not reject unused official fields.
            let hash: super::ChainGetBlockHashResponse = serde_json::from_value(serde_json::json!({
                "jsonrpc":"2.0", "id":1, "result":"0x11"
            }))
            .unwrap();
            assert_eq!(hash.result.as_deref(), Some("0x11"));
            let value: super::ChainRpcValueResponse = serde_json::from_value(serde_json::json!({
                "jsonrpc":"2.0", "id":2, "result":null
            }))
            .unwrap();
            assert_eq!(value.id, 2);
            let header: super::ChainHeaderResponse = serde_json::from_value(serde_json::json!({
                "jsonrpc":"2.0", "id":3, "result":null
            }))
            .unwrap();
            assert!(header.result.is_none());
        }

        #[test]
        fn candidate_identifies_institution_and_selected_role() {
            let member = ActiveMembership {
                short_name: "测试机构".into(),
                owner: crate::chain_runtime::EntityPallet::Public,
                institution_code: FRG_CODE,
                cid_number: "institution".into(),
                person_cid: crate::testing::person_cid(),
                role_code: "ROLE_A".into(),
                role_name: "岗位A".into(),
                town_code: vec![],
            };
            let other = ActiveMembership {
                role_code: "ROLE_B".into(),
                ..member.clone()
            };
            let catalog = crate::modules::ModuleCatalog::new(None);
            assert!(member.permits_module(&catalog, None));
            assert!(!member.permits_module(&catalog, Some("judicial")));
            assert!(!member.permits_module(&catalog, Some("unknown")));
            assert_eq!(member.short_name, "测试机构");
            assert_ne!(member.candidate_id(), other.candidate_id());
            assert_eq!(member.candidate_id(), "institution:ROLE_A");
            assert_eq!(crate::chain_runtime::role_scope(&member.institution_code, &member.cid_number, &member.role_code, &member.town_code).unwrap(), (None, None, None));
        }

        #[test]
        fn finalized_entity_owner_selects_login_audience_and_workspace() {
            use crate::ApplicationAudience;
            use crate::chain_runtime::EntityPallet;
            use crate::workspace::WorkspaceKind;

            let golden: Vec<(String, String, WorkspaceKind)> = serde_json::from_str(
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../onapp/private/tests/capabilities.json")),
            ).unwrap();
            let modules = crate::modules::ModuleCatalog::new(None);
            for (code, owner, workspace_kind) in golden {
                let owner = match owner.as_str() {
                    "private" => EntityPallet::Private,
                    "public" => EntityPallet::Public,
                    _ => panic!("unexpected golden owner"),
                };
                let institution_code = genesis::cid::code::institution_code_from_str(&code).unwrap();
                assert!(super::console_entity_pallets(&institution_code).unwrap().contains(&owner));
                let member = ActiveMembership {
                    short_name: "测试机构".into(),
                    owner,
                    institution_code,
                    cid_number: format!("{code} fixture"),
                    person_cid: crate::testing::person_cid(),
                    role_code: "ROLE_A".into(),
                    role_name: "岗位A".into(),
                    town_code: vec![],
                };
                assert_eq!(member.matches_login_audience(Some(ApplicationAudience::Private)), owner == EntityPallet::Private);
                assert_eq!(member.matches_login_audience(None), owner == EntityPallet::Public);
                assert!(!member.matches_login_audience(Some(ApplicationAudience::Personal)));
                let workspace = crate::workspace::build_login_workspace(
                    &modules, &code, None, crate::modules::capability::EMPTY, member.owner,
                );
                assert_eq!(workspace.workspace_kind, workspace_kind);
            }
        }

        #[test]
        fn trade_registration_checks_the_selected_variant_in_the_storage_value_type() {
            use codec::{Decode, Encode};
            use entitybase::institution_name::TradeArea;
            use frame_support::__private::scale_info::TypeDef;
            use subxt::ext::frame_metadata::{RuntimeMetadata, RuntimeMetadataPrefixed};

            let current = runtime::Runtime::metadata().encode();
            let metadata = subxt::Metadata::decode(&mut current.as_slice()).unwrap();
            let headings = [TradeArea::None, TradeArea::ShortProvinceCity, TradeArea::ShortProvince, TradeArea::ShortCity];
            assert!(headings.iter().all(|area| super::trade_area_supported_in(&metadata, *area)));

            let mut raw = RuntimeMetadataPrefixed::decode(&mut current.as_slice()).unwrap();
            let types = match &mut raw.1 {
                RuntimeMetadata::V14(m) => &mut m.types,
                RuntimeMetadata::V15(m) => &mut m.types,
                RuntimeMetadata::V16(m) => &mut m.types,
                _ => panic!("unsupported test metadata"),
            };
            let trade_area = types.types.iter_mut().find(|entry| {
                entry.ty.path.segments.last().is_some_and(|name| name == "TradeArea")
            }).unwrap();
            let TypeDef::Variant(variants) = &mut trade_area.ty.type_def else {panic!("TradeArea is not an enum");};
            variants.variants.retain(|variant| variant.index <= 2);
            let metadata = subxt::Metadata::decode(&mut raw.encode().as_slice()).unwrap();
            assert!(super::trade_registration_supported_in(&metadata));
            assert!(headings.iter().all(|area| !super::trade_area_supported_in(&metadata, *area)));
            assert!(super::trade_area_supported_in(&metadata, TradeArea::City));
        }

        #[test]
        fn storage_names_are_resolved_from_executing_metadata_without_name_fallbacks() {
            use codec::{Decode, Encode};
            use subxt::ext::frame_metadata::{RuntimeMetadata, RuntimeMetadataPrefixed};
            let bytes = runtime::Runtime::metadata().encode();
            let mut raw = RuntimeMetadataPrefixed::decode(&mut bytes.as_slice()).unwrap();
            macro_rules! rename {
                ($pallets:expr) => {
                    for pallet in &mut $pallets {
                        pallet.name = match pallet.index {
                            10 => "ExecutedIdentity".into(),
                            30 => "ExecutedPublic".into(),
                            31 => "ExecutedPrivate".into(),
                            _ => continue,
                        };
                    }
                };
            }
            match &mut raw.1 {
                RuntimeMetadata::V14(metadata) => rename!(metadata.pallets),
                RuntimeMetadata::V15(metadata) => rename!(metadata.pallets),
                RuntimeMetadata::V16(metadata) => rename!(metadata.pallets),
                _ => panic!("unsupported test metadata"),
            }
            let metadata = subxt::Metadata::decode(&mut raw.encode().as_slice()).unwrap();
            for (index, expected) in [(10, "ExecutedIdentity"), (30, "ExecutedPublic"), (31, "ExecutedPrivate")] {
                assert_eq!(super::runtime_pallet_name(&metadata, index).unwrap(), expected);
            }
            assert!(super::runtime_pallet_name(&metadata, 255).is_err());
        }

        #[test]
        fn assignment_index_contract_rejects_missing_runtime_storage() {
            use super::{EntityPallet, MembershipError, require_assignment_index};
            use codec::{Decode, Encode};
            use subxt::ext::frame_metadata::{RuntimeMetadata, RuntimeMetadataPrefixed};
            let bytes = runtime::Runtime::metadata().encode();
            let metadata = subxt::Metadata::decode(&mut bytes.as_slice()).unwrap();
            for owner in [EntityPallet::Public, EntityPallet::Private] {
                let pallet = owner.pallet_name(&metadata).unwrap();
                assert_eq!(require_assignment_index(&metadata, &pallet), Ok(()));
            }
            // 逐项删除必需存储，模拟运行中Runtime缺项；不可静默当作无任职。
            for missing in ["AssignmentIndexReady", "PersonAssignments", "InstitutionRoleAssignments"] {
                let mut raw = RuntimeMetadataPrefixed::decode(&mut bytes.as_slice()).unwrap();
                macro_rules! remove {
                    ($pallets:expr) => {
                        for pallet in &mut $pallets {
                            if [30, 31].contains(&pallet.index) {
                                pallet.storage.as_mut().unwrap().entries.retain(|e| e.name != missing);
                            }
                        }
                    };
                }
                match &mut raw.1 {
                    RuntimeMetadata::V14(m) => remove!(m.pallets),
                    RuntimeMetadata::V15(m) => remove!(m.pallets),
                    RuntimeMetadata::V16(m) => remove!(m.pallets),
                    _ => panic!("unsupported test metadata"),
                }
                let metadata = subxt::Metadata::decode(&mut raw.encode().as_slice()).unwrap();
                for owner in [EntityPallet::Public, EntityPallet::Private] {
                    let pallet = owner.pallet_name(&metadata).unwrap();
                    assert_eq!(require_assignment_index(&metadata, &pallet), Err(MembershipError::RuntimeUnsupported));
                }
            }
        }

        #[test]
        fn institution_projection_rejects_wallet_layout_instead_of_reading_wallet_as_code() {
            use codec::{Decode, DecodeAll, Encode};
            // 原格式在永久CID后仍有32字节账户；即使账户字节恰好可当作机构码，也必须拒绝。 / The original format still has a 32-byte account after the permanent CID; even if the account byte can be used as an institution code, it must be rejected.
            let representative = (b"family".to_vec(), b"given".to_vec(),
                crate::testing::person_cid().into_bytes(), [b'A'; 32]);
            let bytes = (b"institution".to_vec(), b"short".to_vec(), b"zh full".to_vec(), b"zh short".to_vec(), b"en full".to_vec(), b"en short".to_vec(), Vec::<u8>::new(),
                Some(representative), *b"FSC\0", 0u32).encode();
            assert!(super::RawInstitutionInfo::decode(&mut bytes.as_slice()).is_ok());
            assert!(super::RawInstitutionInfo::decode_all(&mut bytes.as_slice()).is_err());
        }

        #[test]
        fn entity_namespaces_follow_runtime_and_personal_is_rejected() {
            use super::EntityPallet;
            use codec::{Decode, Encode};
            let bytes = runtime::Runtime::metadata().encode();
            let metadata = subxt::Metadata::decode(&mut bytes.as_slice()).unwrap();
            assert_eq!(EntityPallet::Public.pallet_name(&metadata).unwrap(), metadata.pallet_by_index(30).unwrap().name());
            assert_eq!(EntityPallet::Private.pallet_name(&metadata).unwrap(), metadata.pallet_by_index(31).unwrap().name());
            assert!(super::runtime_pallet_name(&metadata, 255).is_err());
            for code in [b"NJD\0", b"NRC\0", b"CREG"] {
                assert_eq!(
                    super::console_entity_pallets(code).unwrap(),
                    vec![EntityPallet::Public]
                );
            }
            assert_eq!(
                super::console_entity_pallets(b"SFGY").unwrap(),
                vec![EntityPallet::Private]
            );
            assert_eq!(
                super::console_entity_pallets(b"UNIN").unwrap(),
                vec![EntityPallet::Public, EntityPallet::Private]
            );
            assert_eq!(
                super::console_entity_pallets(b"PMUL").unwrap_err(),
                super::PERSONAL_MULTISIG_LOGIN_UNSUPPORTED
            );
        }

        #[test]
        fn representative_scale_has_person_identity_without_wallet() {
            use codec::{DecodeAll, Encode};
            let value = entitybase::LegalRepresentative {
                family_name: b"family".to_vec(),
                given_name: b"given".to_vec(),
                person_cid: crate::testing::person_cid().into_bytes(),
            };
            let bytes = value.encode();
            let decoded = super::RawLegalRepresentative::decode_all(&mut bytes.as_slice()).unwrap();
            assert_eq!(decoded.person_cid, value.person_cid);
            let mut trailing = bytes;
            trailing.push(0);
            assert!(super::RawLegalRepresentative::decode_all(&mut trailing.as_slice()).is_err());
        }

        #[test]
        fn parse_hex_hash32_accepts_prefixed_hash() {
            let parsed = parse_hex_hash32(&format!("0x{}", "11".repeat(32))).unwrap();
            assert_eq!(parsed, [0x11; 32]);
        }

        #[test]
        fn trusted_production_chain_lookup_returns_none_for_unknown_hash() {
            let result = trusted_production_chain_by_hash(&[0x22; 32]).unwrap();
            assert!(result.is_none());
        }

        #[test]
        fn production_mode_detects_prod_env() {
            let previous = std::env::var("ONSTATE_ENV").ok();
            std::env::set_var("ONSTATE_ENV", "prod");
            assert!(is_production_mode());
            if let Some(value) = previous {
                std::env::set_var("ONSTATE_ENV", value);
            } else {
                std::env::remove_var("ONSTATE_ENV");
            }
        }
    };

    (chain_url) => {
        // 验证桌面证书绑定、真实HTTPS和WSS的主机名及重定向边界。 / Verify the desktop certificate binding, the host name and redirection boundary of the real HTTPS and WSS.

        use super::{decode_desktop_rpc_certificate, trusted_websocket_config};

        #[test]
        fn desktop_chain_certificate_is_bound_to_loopback_and_valid_hex() {
            assert_eq!(
                decode_desktop_rpc_certificate("010203", "wss://127.0.0.1:9944/").unwrap(),
                vec![1, 2, 3]
            );
            for url in [
                "wss://example.com:9944/",
                "wss://localhost:9944/",
                "ws://127.0.0.1:9944/",
                "not-a-url",
            ] {
                assert!(decode_desktop_rpc_certificate("010203", url).is_err());
            }
            assert!(decode_desktop_rpc_certificate("xyz", "wss://127.0.0.1:9944/").is_err());
            let generated = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
            assert!(trusted_websocket_config(generated.cert.der().to_vec()).is_ok());
            assert!(trusted_websocket_config(vec![1, 2, 3]).is_err());
        }
        #[tokio::test]
        async fn rpc_https_uses_exact_certificate_and_validates_hostname() {
            use std::{
                io::{Read, Write},
                sync::Arc,
                time::{Duration, Instant},
            };
            let params = rcgen::CertificateParams::new(vec!["127.0.0.1".into()]).unwrap();
            let key = rcgen::KeyPair::generate().unwrap();
            let cert = params.self_signed(&key).unwrap();
            let certificate = cert.der().to_vec();
            let server = rustls::ServerConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![rustls::pki_types::CertificateDer::from(certificate.clone())],
                rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
            )
            .unwrap();
            let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            listener.set_nonblocking(true).unwrap();
            let thread = std::thread::spawn(move || {
                let until = Instant::now() + Duration::from_secs(10);
                let config = Arc::new(server);
                let mut accepted = 0;
                while accepted < 3 && Instant::now() < until {
                    match listener.accept() {
                        Ok((socket, _)) => {
                            accepted += 1;
                            // macOS接受的连接会继承非阻塞模式；同步TLS读写前恢复阻塞，仍保留原超时。 / The connection accepted by macOS will inherit the non-blocking mode; the blocking will be restored before synchronous TLS read and write, and the original timeout will be retained.
                            socket.set_nonblocking(false).unwrap();
                            socket
                                .set_read_timeout(Some(Duration::from_secs(2)))
                                .unwrap();
                            socket
                                .set_write_timeout(Some(Duration::from_secs(2)))
                                .unwrap();
                            let mut tls = rustls::StreamOwned::new(
                                rustls::ServerConnection::new(config.clone()).unwrap(),
                                socket,
                            );
                            let mut request = [0; 2048];
                            if tls.read(&mut request).is_ok() {
                                let _ = tls.write_all(
                                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                                );
                                let _ = tls.flush();
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(error) => panic!("test TLS listener failed: {error}"),
                    }
                }
            });
            let trusted = super::build_rpc_http_client(Some(certificate.clone())).unwrap();
            let url = format!("https://127.0.0.1:{port}");
            assert!(trusted
                .post(&url)
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .unwrap()
                .status()
                .is_success());
            let other = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
            let untrusted = super::build_rpc_http_client(Some(other.cert.der().to_vec())).unwrap();
            assert!(untrusted
                .post(&url)
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .is_err());
            assert!(trusted
                .post(format!("https://localhost:{port}"))
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .is_err());
            thread.join().unwrap();
        }

        #[tokio::test]
        async fn rpc_wss_attempts_the_original_peer_and_never_follows_redirects() {
            use std::{
                io::{Read, Write},
                sync::{
                    atomic::{AtomicUsize, Ordering},
                    Arc,
                },
                time::{Duration, Instant},
            };
            let generated = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
            let certificate = generated.cert.der().to_vec();
            let server = rustls::ServerConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![rustls::pki_types::CertificateDer::from(certificate.clone())],
                rustls::pki_types::PrivateKeyDer::Pkcs8(generated.key_pair.serialize_der().into()),
            )
            .unwrap();
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let redirect = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            listener.set_nonblocking(true).unwrap();
            redirect.set_nonblocking(true).unwrap();
            let port = listener.local_addr().unwrap().port();
            let redirect_port = redirect.local_addr().unwrap().port();
            let accepted = Arc::new(AtomicUsize::new(0));
            let server_accepted = accepted.clone();
            let thread = std::thread::spawn(move || {
                let config = Arc::new(server);
                let until = Instant::now() + Duration::from_secs(8);
                while server_accepted.load(Ordering::SeqCst) < 4 && Instant::now() < until {
                    match listener.accept() {
                        Ok((socket, _)) => {
                            let count = server_accepted.fetch_add(1, Ordering::SeqCst) + 1;
                            socket.set_nonblocking(false).unwrap();
                            socket
                                .set_read_timeout(Some(Duration::from_secs(2)))
                                .unwrap();
                            socket
                                .set_write_timeout(Some(Duration::from_secs(2)))
                                .unwrap();
                            let mut tls = rustls::StreamOwned::new(
                                rustls::ServerConnection::new(config.clone()).unwrap(),
                                socket,
                            );
                            let mut request = [0; 4096];
                            if let Ok(size) = tls.read(&mut request) {
                                assert!(String::from_utf8_lossy(&request[..size])
                                    .to_lowercase()
                                    .contains("upgrade"));
                                let response = if count == 2 {
                                    format!("HTTP/1.1 302 Found\r\nLocation: wss://127.0.0.1:{redirect_port}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                } else {
                                    "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                                };
                                let _ = tls.write_all(response.as_bytes());
                                let _ = tls.flush();
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("test WSS listener failed: {error}"),
                    }
                }
            });
            let url = format!("wss://127.0.0.1:{port}/");
            // 返回真实握手状态400，证明客户端已经建立可信TLS连接并发出Upgrade请求。 / Return the real handshake status 400, which proves that the client has established a trusted TLS connection and issued an Upgrade request.
            let first = super::desktop_websocket_builder(certificate.clone())
                .unwrap()
                .build(&url)
                .await
                .err()
                .unwrap()
                .to_string();
            assert!(first.contains("400"), "{first}");
            assert!(super::desktop_websocket_builder(certificate.clone())
                .unwrap()
                .build(&url)
                .await
                .is_err());
            assert_eq!(
                redirect.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            let other = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
            assert!(super::desktop_websocket_builder(other.cert.der().to_vec())
                .unwrap()
                .build(&url)
                .await
                .is_err());
            assert!(super::desktop_websocket_builder(certificate)
                .unwrap()
                .build(format!("wss://localhost:{port}/"))
                .await
                .is_err());
            thread.join().unwrap();
            assert_eq!(accepted.load(Ordering::SeqCst), 4);
        }
    };

    (assignment_and_pay) => {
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
    };
}
