//! 以独立路由和岗位金标核对工作台，所有签名只使用本轮随机测试身份。
use super::*;
use nodeon::institutions::InstitutionAssignmentView;
use sp_core::{sr25519, Pair};

#[test]
fn routes_are_management_only() {
    let gold: Vec<String> = serde_json::from_str(include_str!("routes.json")).unwrap();
    assert_eq!(gold, ROUTES);
    for path in ROUTES {
        assert!(request_allowed("POST", path, "offbank.crcfrcn.com", ORIGIN));
        for host in [
            "offbanks.crcfrcn.com",
            "offbank.crcfrcn.com.evil",
            "127.0.0.1",
            "private.crcfrcn.com",
        ] {
            assert!(!request_allowed("POST", path, host, ORIGIN));
        }
        assert!(!request_allowed(
            "POST",
            path,
            "offbank.crcfrcn.com",
            "https://offbanks.crcfrcn.com"
        ));
        assert!(!request_allowed("GET", path, "offbank.crcfrcn.com", ORIGIN));
    }
    for path in [
        "/",
        "/session",
        "/offbank/batch",
        "/offbank/batch/lookup",
        "/offbank/identity",
        "/api/onapp/tuyuwork",
        "/api/onapp/registration/submit",
        "/api/onstate/citizenpay/receipts",
    ] {
        assert!(!request_allowed(
            "POST",
            path,
            "offbank.crcfrcn.com",
            ORIGIN
        ));
    }
}
#[test]
fn qr_is_bound_to_origin_and_current_wallet() {
    let pair = sr25519::Pair::generate().0;
    let key = pair.public().0;
    let wallet = format!("0x{}", hex::encode(key));
    let id = Uuid::new_v4().to_string();
    let value: Value = serde_json::from_str(&challenge(&wallet, &id, 120).unwrap()).unwrap();
    assert_eq!(
        value["b"]["d"],
        qr_protocol::bytes_to_b64(b"https://offbank.crcfrcn.com")
    );
    assert_eq!(value["b"]["a"], 1);
    let reply = |origin: &str| {
        let message = format!("QR_V1|2|{id}|{origin}|120|{}", hex::encode(key));
        json!({"p":"QR_V1","k":2,"i":id,"e":120,"b":{
            "u":qr_protocol::public_key_b64(&key,"b.u").unwrap(),"s":qr_protocol::bytes_to_b64(&pair.sign(message.as_bytes()).0)}}).to_string()
    };
    assert!(verify(&wallet, &id, 120, 119, &reply(ORIGIN)).is_ok());
    assert!(verify(&wallet, &id, 120, 120, &reply(ORIGIN)).is_err());
    assert!(verify(&wallet, "other", 120, 119, &reply(ORIGIN)).is_err());
    assert!(verify(
        &wallet,
        &id,
        120,
        119,
        &reply("https://offbanks.crcfrcn.com")
    )
    .is_err());
    assert!(verify(
        &format!("0x{}", "00".repeat(32)),
        &id,
        120,
        119,
        &reply(ORIGIN)
    )
    .is_err());
    let code = json!({"p":"QR_V1","k":5,"b":{"n":wallet}});
    assert_eq!(account_code(&code.to_string()).unwrap(), wallet);
    assert!(account_code(&value.to_string()).is_err());
}
#[test]
fn role_gold_rejects_missing_assignment_and_foreign_wallet() {
    let gold: Vec<(String, bool, bool)> =
        serde_json::from_str(include_str!("capabilities.json")).unwrap();
    for (role_code, read, pay) in gold {
        let row = InstitutionAssignmentView {
            role_code,
            person_cid: "person".into(),
            account_id: "wallet".into(),
            family_name: String::new(),
            given_name: String::new(),
            role_name: "测试".into(),
            term_required: false,
            term_start: 0,
            term_end: 0,
            assignment_source: 0,
            assignment_source_label: String::new(),
            assignment_source_ref: String::new(),
        };
        let mut roles = vec![row];
        let actor = operations::actor(&roles, "company", "wallet");
        assert_eq!(actor.is_ok(), read);
        assert_eq!(actor.is_ok_and(|a| a.can_pay), pay);
        assert!(operations::actor(&roles, "company", "foreign").is_err());
        // 过期或撤销后，公共查询不再返回该任职。
        roles.clear();
        assert!(operations::actor(&roles, "company", "wallet").is_err());
    }
    assert!(nodeon::chain_submit::parse_hex32("unconfirmed").is_none());
}

#[test]
fn no_browser_supplied_principal_or_arbitrary_actions() {
    assert!(serde_json::from_value::<operations::Page>(json!({"wallet":"x"})).is_err());
    assert!(serde_json::from_value::<operations::Page>(json!({"cid":"other"})).is_err());
    assert!(serde_json::from_value::<crate::operations::settlement::PaymentInput>(
        json!({"amount":"100","recipient":"r","remark":"","source":"x"})
    )
    .is_err());
    let mut headers = HeaderMap::new();
    let key = Uuid::new_v4().simple().to_string();
    headers.insert(
        header::COOKIE,
        format!("{COOKIE}={key}; {COOKIE}={key}").parse().unwrap(),
    );
    assert!(cookie(&headers, COOKIE).is_none());
}

#[test]
fn child_rpc_uses_pinned_local_tls_only() {
    use nodeon::chain_url::bind_local;
    use std::io::{Read, Write};
    let _ = rustls::crypto::ring::default_provider().install_default();
    let server = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let cert = server.cert.der();
    for wrong in [
        "ws://127.0.0.1:9944/",
        "wss://192.168.0.1:9944",
        "wss://127.0.0.1:9944/other",
        "wss://127.0.0.1:9944@evil.invalid",
        "wss://127.0.0.1:0/",
    ] {
        assert!(bind_local(wrong, cert).is_err());
    }
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("wss://{}/", socket.local_addr().unwrap());
    bind_local(&addr, cert).unwrap();
    assert!(bind_local(&addr, cert).is_err());
    let tls = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(server.key_pair.serialize_der()).into(),
        )
        .unwrap();
    let worker = std::thread::spawn(move || {
        let (stream, _) = socket.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut io = rustls::StreamOwned::new(
            rustls::ServerConnection::new(Arc::new(tls)).unwrap(),
            stream,
        );
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut ch = [0];
            io.read_exact(&mut ch).unwrap();
            request.push(ch[0]);
            assert!(request.len() < 8192);
        }
        let headers = String::from_utf8(request).unwrap().to_lowercase();
        let length = headers
            .lines()
            .find_map(|l| l.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut buf = vec![0; length];
        io.read_exact(&mut buf).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&buf).unwrap()["method"],
            "chain_getBlockHash"
        );
        let body =
            json!({"id":1,"jsonrpc":"2.0","result":format!("0x{}","21".repeat(32))}).to_string();
        write!(io,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        io.flush().unwrap();
    });
    assert_eq!(
        nodeon::chain_url::local_rpc("chain_getBlockHash", json!([0])).unwrap(),
        format!("0x{}", "21".repeat(32))
    );
    worker.join().unwrap();
}

#[test]
#[ignore = "独立 PostgreSQL 19 测试现场"]
fn login_challenge_one_use_chain_module_and_logout() {
    let dir = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("offbank-app-{}", Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let cluster = onpsql::Cluster::start(onpsql::db::embedded::Config {
            bin: std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap().into(),
            data: dir.join("pgdata"),
            archive: None,
            port,
        })
        .unwrap();
        let store = Store::open(&cluster.maintenance_url()).unwrap();
        let cid = "GZ018-SFGYR-201206100-2026";
        assert!(store.application(cid, ID, "chain".into(), false).is_err());
        assert!(store.offbank_reader(cid).is_err());
        let _ledger = store.offbank(cid).unwrap();
        let db = store.application(cid, ID, "chain".into(), false).unwrap();
        db.initialize().unwrap();
        db.put_challenge("request", "flow", cid, "wallet", 100, 220)
            .unwrap();
        assert!(db.challenge("request", "different").is_err());
        assert!(store
            .application(cid, "private", "chain".into(), true)
            .unwrap()
            .challenge("request", "flow")
            .is_err());
        db.redeem_challenge("request", "flow", "session", 110, 200)
            .unwrap();
        assert!(db
            .redeem_challenge("request", "flow", "session2", 111, 200)
            .is_err());
        assert!(store
            .application(cid, ID, "other".into(), false)
            .unwrap()
            .session_actor("session", 112)
            .unwrap()
            .is_none());
        assert_eq!(
            db.session_actor("session", 112).unwrap(),
            Some((cid.into(), "wallet".into()))
        );
        assert!(db.session_actor("session", 200).unwrap().is_none());
        db.remove_session("session").unwrap();
        assert!(db.session_actor("session", 113).unwrap().is_none());
    }
    std::fs::remove_dir_all(dir).unwrap();
}


#[cfg(test)]
macro_rules! offbank_operation_tests {
    (records) => {
        #[cfg(test)]
        #[test]
        fn foreign_institution_is_rejected_before_query() {
            let snapshot = Snapshot {
                genesis: settlement::wire([1; 32]),
                chain: [1; 32],
                cid: "bank".into(),
                registration: settlement::wire([2; 32]),
                head: settlement::wire([3; 32]),
            };
            assert!(snapshot.actor("foreign", "wallet").is_err());
        }
    };
}


#[cfg(test)]
macro_rules! offbank_settlement_tests {
    () => {
        use super::*;

        fn payment_fixture() -> Payment {
            Payment {
                quote: Value::Null,
                call: vec![1, 2, 3],
                account: "wallet".into(),
                registration: [7; 32],
            }
        }

        #[test]
        fn approval_is_bound_to_every_original_field() {
            let pending = Pending {
                expires: 120,
                owner: "session".into(),
                id: "original".into(),
                payment: payment_fixture(),
                nonce: 4,
                payload_hash: "payload".into(),
                signing_hash: "signing".into(),
            };
            let mut signed = SignedCall {
                request_id: "original".into(),
                expected_payload_hash: "payload".into(),
                sign_nonce: 4,
                sign_block_number: 0,
                response_json: String::new(),
            };
            let matches =
                |payment: &Payment, signed: &SignedCall| pending.matches(payment, signed, "session", 119);
            let mut p = payment_fixture();
            assert!(matches(&p, &signed));
            assert!(!pending.matches(&p, &signed, "another", 119));
            assert!(!pending.matches(&p, &signed, "session", 120));
            p.registration = [8; 32];
            assert!(!matches(&p, &signed));
            p = payment_fixture();
            p.call.push(4);
            assert!(!matches(&p, &signed));
            p = payment_fixture();
            p.account = "another".into();
            assert!(!matches(&p, &signed));
            p = payment_fixture();
            signed.sign_nonce += 1;
            assert!(!matches(&p, &signed));
            signed.sign_nonce = 4;
            signed.sign_block_number = 1;
            assert!(!matches(&p, &signed));
            signed.sign_block_number = 0;
            signed.expected_payload_hash.clear();
            assert!(!matches(&p, &signed));
            signed.expected_payload_hash = "payload".into();
            signed.request_id.clear();
            assert!(!matches(&p, &signed));
        }

        #[test]
        fn recipient_accepts_only_current_network_and_canonical_address() {
            use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
            let account = AccountId32::new([0x11; 32]);
            let address = account
                .to_cc58check_with_version(Cc58AddressFormat::custom(genesis::core_const::CC58_FORMAT));
            assert_eq!(recipient(&address), Ok([0x11; 32]));
            assert!(recipient(&format!(" {address}")).is_err());
            assert!(recipient(&account.to_cc58check_with_version(Cc58AddressFormat::custom(42))).is_err());
            assert!(recipient("0x11").is_err());
        }

        #[test]
        fn lookup_reads_only_finalized_blocks_and_never_submits() {
            fn rpc(method: &str, _: Value) -> Result<Value, String> {
                match method {
                    "chain_getFinalizedHead" | "chain_getBlockHash" => Ok(json!(wire([2; 32]))),
                    "chain_getHeader" => Ok(json!({"number":"0x10"})),
                    "chain_getBlock" => Ok(json!({"block":{"extrinsics":[]}})),
                    _ => panic!("查单不允许调用 {method}"),
                }
            }
            assert_eq!(result(rpc, None, 0).unwrap(), json!({"cursor":16}));
            assert_eq!(
                result(rpc, Some(wire([9; 32])), 2).unwrap(),
                json!({"cursor":10,"state":"pending"})
            );
            assert!(result(rpc, Some(wire([9; 32])), 17).is_err());
            assert!(result(rpc, Some("not-a-hash".into()), 0).is_err());
        }

        #[test]
        fn invalid_settlement_cannot_be_used_as_evidence() {
            assert!(Execution::verify(H256::zero(), &[], &[]).is_err());
            assert!(Execution::verify(H256::zero(), &[0, 1, 2], &[]).is_err());
            assert!(!verify(&AccountId32::new([0; 32]), b"batch", &[]));
        }
    };
}
