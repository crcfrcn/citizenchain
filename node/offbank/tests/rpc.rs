//! 账户键同时绑定银行与钱包。确认签名覆盖调用、序号、金额及有效期。
use super::*;
use crate::ledger::tests::*;
#[test]
fn double_key_separates_offbanks_and_wallets() {
    let first = offbank(b"GZ018");
    let second = offbank(b"GZ001");
    let key = offbank::Accounts::<runtime::Runtime>::hashed_key_for(&first, user());
    assert_ne!(
        key,
        offbank::Accounts::<runtime::Runtime>::hashed_key_for(&second, user())
    );
    assert_ne!(
        key,
        offbank::Accounts::<runtime::Runtime>::hashed_key_for(&first, AccountId32::new([0; 32]))
    );
    assert_eq!(
        &key[..32],
        &frame_support::storage::storage_prefix(b"Offbank", b"Accounts")
    );
    assert!(ensure_offbank(&first, std::str::from_utf8(&second).unwrap()).is_err());
    assert!(ensure_offbank(&first, std::str::from_utf8(&first).unwrap()).is_ok());
    assert_ne!(
        offbank::L2FeeRateBp::<runtime::Runtime>::hashed_key_for(first),
        offbank::L2FeeRateBp::<runtime::Runtime>::hashed_key_for(second)
    );
}
#[test]
fn approval_digest_is_bound_to_account_and_operation() {
    let sign = |n, city: &[u8], amount, proof: &offbank::Approval<u32>| {
        offbank::batch_item::approval_hash::<runtime::Runtime>(
            sp_core::H256::repeat_byte(1),
            n,
            &offbank(city),
            &user(),
            amount,
            proof,
        )
    };
    let original = proof(10, 1);
    let hash = sign(2, b"GZ018", Some(10), &original);
    assert_ne!(hash, sign(1, b"GZ018", Some(10), &original));
    assert_ne!(hash, sign(2, b"GZ018", Some(11), &original));
    assert_ne!(hash, sign(2, b"GZ001", Some(10), &original));
    assert_ne!(hash, sign(2, b"GZ018", None, &original));
    let mut modified = original;
    modified.expires_at += 1;
    assert_ne!(hash, sign(2, b"GZ018", Some(10), &modified));
    modified.expires_at -= 1;
    modified.debits = vec![offbank::Debit { source: user(), amount: 10, fee: 10 }].try_into().unwrap();
    let sourced = sign(2,b"GZ018",Some(10),&modified);
    modified.debits.get_mut(0).unwrap().source = AccountId32::new([19;32]);
    assert_ne!(sourced,sign(2,b"GZ018",Some(10),&modified));
}

#[test]
fn mandate_vectors_match_both_wallet_algorithms_and_reject_invalid_flag() {
    use qr_protocol::sign::{
        signing_message, OP_SIGN_CITIZENPAY_AUTHORIZE,
    };
    use sp_core::{sr25519, Pair};
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../../runtime/genesis/gold/domain.json")).unwrap();
    let pair = sr25519::Pair::from_seed(&[42; 32]);
    let pq = [17; 32];
    let public = runtime::mldsa::public_key(&pq);
    let login = &doc["offbank_login"];
    let raw = qr_protocol::sign::offbank_login_message(
        login["login_id"].as_str().unwrap(), login["system"].as_str().unwrap(),
        login["expires_at_ms"].as_u64().unwrap(), login["wallet"].as_str().unwrap(),
    ).unwrap();
    assert_eq!(hex::encode(&raw), login["message_hex"]);
    let signature = pair.sign(&raw);
    let pq_sig = runtime::mldsa::sign(&pq, &raw).unwrap();
    assert!(sr25519::Pair::verify(&signature, &raw, &pair.public()));
    assert!(runtime::mldsa::verify(&public, &raw, &pq_sig));
    let mut wrong = raw;
    *wrong.last_mut().unwrap() ^= 1;
    assert!(!sr25519::Pair::verify(&signature, &wrong, &pair.public()));
    assert!(!runtime::mldsa::verify(&public, &wrong, &pq_sig));
    let mut seen = 0;
    for row in doc["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .chain(doc["mandate_vectors"].as_array().unwrap())
        .chain(doc["payment_vectors"].as_array().unwrap())
    {
        let tag = match row["op_tag"].as_str().unwrap() {
            "0x27" => OP_SIGN_CITIZENPAY_AUTHORIZE,
            "0x29" => qr_protocol::sign::OP_SIGN_OFFBANK_PAY,
            _ => continue,
        };
        let bytes = hex::decode(row["scale_payload_hex"].as_str().unwrap()).unwrap();
        let mut changed = bytes.clone();
        let digest = if tag == OP_SIGN_CITIZENPAY_AUTHORIZE {
            let a = Authorization::parse(&bytes).unwrap();
            let pos = bytes.len() - 66;
            changed[pos] = 2;
            assert!(Authorization::parse(&changed).is_err());
            changed[pos] = u8::from(!a.immediate);
            assert_ne!(Authorization::parse(&changed).unwrap().immediate,a.immediate);
            assert!(Authorization::parse(&[bytes.clone(), vec![1]].concat()).is_err());
            a.digest()
        } else {
            use qr_protocol::sign::mandate::OffbankPay;
            let mut pay = OffbankPay::parse(&bytes).unwrap();
            assert_eq!(pay.offbank_cid != pay.recipient_offbank_cid, row["name"] == "cross_offbank");
            assert!(OffbankPay::parse(&[bytes.clone(), vec![0]].concat()).is_err());
            assert!(OffbankPay::parse(&bytes[..32]).is_err());
            let result = pay.digest();
            pay.amount = u128::MAX;
            assert!(!pay.valid());
            pay.amount = 1;
            pay.request_id = [0; 32];
            assert!(!pay.valid());
            changed[bytes.len() - 41] ^= 1;
            result
        };
        assert_eq!(hex::encode(digest), row["message_hex"]);
        let signature = pair.sign(&digest);
        let pq_sig = runtime::mldsa::sign(&pq, &digest).unwrap();
        assert!(sr25519::Pair::verify(&signature, digest, &pair.public()));
        assert!(runtime::mldsa::verify(&public, &digest, &pq_sig));
        for wrong in [
            signing_message(tag, &changed),
            signing_message(if tag == 39 { 40 } else { 39 }, &bytes),
        ] {
            assert!(!sr25519::Pair::verify(&signature, wrong, &pair.public()));
            assert!(!runtime::mldsa::verify(&public, &wrong, &pq_sig));
        }
        if tag == qr_protocol::sign::OP_SIGN_OFFBANK_PAY {
            let pay = qr_protocol::sign::mandate::OffbankPay::parse(&bytes).unwrap();
            let mut wrong_amount = pay.clone();
            wrong_amount.amount += 1;
            let mut wrong_offbank = pay.clone();
            wrong_offbank.recipient_offbank_cid[12] = if pay.recipient_offbank_cid[12] == b'0' { b'1' } else { b'0' };
            for changed in [wrong_amount, wrong_offbank] {
                assert!(changed.valid());
                let wrong = changed.digest();
                assert!(!sr25519::Pair::verify(&signature, wrong, &pair.public()));
                assert!(!runtime::mldsa::verify(&public, &wrong, &pq_sig));
            }
        }
        seen += 1;
    }
    assert_eq!(seen, 5);
}

#[test]
fn trusted_https_rejects_redirect_wrong_request_and_expired_replies() {
    let query = serde_json::json!({"operation":"charge","requestId":"test-payment"});
    for mode in 0..6 {
        let result = mock_https(&query, mode);
        assert_eq!(result.is_ok(), mode == 0, "模式 {mode}: {:?}", result.err());
    }
    assert!(remote(
        "http://127.0.0.1/",
        &query,
        reqwest::blocking::Client::builder()
    )
    .is_err());
}

fn mock_https(
    query: &serde_json::Value,
    mode: u8,
) -> Result<Confirmation, String> {
    use std::io::{Read, Write};
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let tls = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.cert.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into(),
        )
        .unwrap();
    let root = reqwest::Certificate::from_der(cert.cert.der()).unwrap();
    let tls = Arc::new(tls);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}/merchant", listener.local_addr().unwrap());
    let server = tls.clone();
    let expected = (*query).clone();
    let worker = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(4)))
            .unwrap();
        let mut socket =
            rustls::StreamOwned::new(rustls::ServerConnection::new(server).unwrap(), stream);
        let mut data = vec![0; 8192];
        let mut n = 0;
        loop {
            let Ok(size) = socket.read(&mut data[n..]) else {
                return;
            };
            if size == 0 {
                return;
            }
            n += size;
            if let Some(split) = data[..n].windows(4).position(|s| s == b"\r\n\r\n") {
                if serde_json::from_slice::<serde_json::Value>(&data[split + 4..n])
                    .as_ref()
                    .ok()
                    == Some(&expected)
                {
                    break;
                }
            }
        }
        let response = Confirmation {
            request: if mode == 1 {
                serde_json::Value::Null
            } else {
                expected
            },
            accepted: mode != 2,
            valid_until_ms: if mode == 3 {
                1
            } else {
                now_ms().unwrap() + 30000
            },
        };
        let body = serde_json::to_string(&response).unwrap();
        let status = if mode == 4 {
            "302 Found\r\nLocation: https://127.0.0.1/other"
        } else {
            "200 OK"
        };
        write!(socket,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        socket.flush().unwrap();
    });
    let client = reqwest::blocking::Client::builder();
    let result = remote(
        &url,
        query,
        if mode == 5 {
            client
        } else {
            client.add_root_certificate(root)
        },
    );
    worker.join().unwrap();
    result
}

/// 隔离链事件、银行挑战、真实签名、TLS 资金确认、扣款及撤销。
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn signed_payment_over_https_and_cancel() {
    use crate::ledger::Event;
    use sp_core::{sr25519, Pair};
    isolated(|store, _| {
        let mut a = signed_terms();
        let signer = sr25519::Pair::from_seed(&[79; 32]);
        a.payer_account_id = signer.public().0;
        let wallet = AccountId32::from(a.payer_account_id);
        let l = open(store, a.offbank_cid.clone().try_into().unwrap());
        l.finalize(
            head(1),
            head(0).hash,
            &[
                Event::Opened {
                    offbank_cid: l.offbank.clone(),
                    user: wallet.clone(),
                },
                Event::Deposited {
                    offbank_cid: l.offbank.clone(),
                    user: wallet.clone(),
                    amount: 10000,
                    deposit_id: 1,
                },
            ],
        )
        .unwrap();
        let now = now_ms().unwrap();
        a.authorization_id=l.challenge(head(1),&wallet,33,now).unwrap();
        a.valid_until_ms=now+600000;
        a.immediate=true;
        let proof=signer.sign(&a.digest());
        assert!(sr25519::Pair::verify(&proof,a.digest(),&signer.public()));
        for (id,sig) in [(&"a".repeat(64),Some(proof.0.as_slice())),(&"b".repeat(64),None)]{
            let query=serde_json::json!({"requestId":id,"digest":hex::encode(a.digest())});
            mock_https(&query,0).unwrap();
            let paid=l.apply(head(1),&a,sig,id,1,now).unwrap().unwrap();
            assert_eq!(l.lookup(&a,id).unwrap(),Some(paid));
        }
        l.finalize(head(2),head(1).hash,&[Event::AuthorizationRevoked {
            offbank_cid:l.offbank.clone(),user:wallet,authorization_id:a.authorization_id,
        }]).unwrap();
        assert!(l.apply(head(2),&a,None,&"c".repeat(64),1,now).is_err());
    });
}

#[test]
fn funds_wire_rejects_aliases_and_noncanonical_numbers() {
    assert!(wallet_id(&format!("0x{}", "ab".repeat(32))).is_ok());
    for bad in ["aa".repeat(32), format!("0x{}", "AB".repeat(32)), "0x00".into()] {
        assert!(wallet_id(&bad).is_err());
    }
    for bad in [json!({"kind":"entries","limit":2}),
        json!({"kind":"payment","requestId":"abc","role":"merchant"})] {
        assert!(serde_json::from_value::<Query>(bad).is_err());
    }
    for query in [json!({"kind":"payment","requestId":"ab".repeat(32)}),
        json!({"kind":"authorization","authorizationId":"ab".repeat(32)}),
        json!({"kind":"entries","type":null,"cursor":null,"limit":2}),
        json!({"kind":"authorizations","state":"active","cursor":null,"limit":2})] {
        assert!(serde_json::from_value::<Query>(query).is_ok());
    }
}

#[test]
fn offbank_login_uses_raw_signature_and_rotates_per_session() {
    use sp_core::{sr25519,Pair};
    let a=signed_terms();
    let system=format!("offbank/0x{}/{}",hex::encode(a.genesis_hash),String::from_utf8(a.offbank_cid).unwrap());
    let pair=sr25519::Pair::from_seed(&[37;32]);
    let public=runtime::mldsa::public_key(&[9;32]);
    let now=1800000000555;
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
    let rng=SystemRandom::new();
    let key=EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING,
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING,&rng).unwrap().as_ref(),&rng).unwrap();
    let device=key.public_key().as_ref().try_into().unwrap();
    let body=crate::relay::digest(b"fixture");
    let sign_device=|credential:&str,now:u64,nonce:u8| {
        let nonce=hex::encode([nonce;16]);
        let raw=format!("offbank/request/v1\n{credential}\n/session\n{}\n{now}\n{nonce}",hex::encode(body));
        format!("{now}.{nonce}.{}",hex::encode(key.sign(&rng,raw.as_bytes()).unwrap()))
    };
    for pq in [false,true] {
        let wallet=if pq {runtime::mldsa::account_id(&public)}else{pair.public().0};
        let mut s=Sessions::default();
        let (id,flow,end,_)=s.start(system.clone(),wallet,now,device).unwrap();
        let msg=qr_protocol::sign::offbank_login_message(&id,&system,end,&format!("0x{}",hex::encode(wallet))).unwrap();
        let proof=if pq {runtime::mldsa::encode_pq_signature(&public,&runtime::mldsa::sign(&[9;32],&msg).unwrap())}
            else{pair.sign(&msg).0.to_vec()};
        let registration=[7;32];
        let recovery=format!("offbank/resume/v1/0x{}/{}",hex::encode(wallet),hex::encode(registration));
        assert!(s.resume(wallet,device,registration,now,&body,&sign_device(&recovery,now,1)).is_none());
        assert!(s.stage(&id,"wrong",wallet,end,&proof,now,&body,&sign_device(&id,now,2)).is_none());
        assert!(s.stage(&id,&flow,wallet,end-1000,&proof,now,&body,&sign_device(&id,now,3)).is_none());
        assert!(s.stage(&id,&flow,wallet,end,&proof[..63],now,&body,&sign_device(&id,now,4)).is_none());
        s.stage(&id,&flow,wallet,end,&proof,now,&body,&sign_device(&id,now,5)).unwrap();
        assert!(s.active.is_empty(),"暂存授权不可发令牌");
        assert!(s.resume(wallet,device,[8;32],now,&body,&sign_device(&recovery,now,6)).is_none());
        let response=s.resume(wallet,device,registration,now,&body,&sign_device(&recovery,now,7)).unwrap();
        let token=response["token"].as_str().unwrap();
        assert!(s.resume(wallet,device,registration,now,&body,&sign_device(&recovery,now,7)).is_none());
        let recovered=s.resume(wallet,device,registration,now,&body,&sign_device(&recovery,now,8)).unwrap();
        assert!(s.rotate(token,now).is_none(),"恢复后旧令牌失效");
        let token=recovered["token"].as_str().unwrap();
        let next=s.rotate(token,now+300000).unwrap();
        assert!(s.rotate(token,now+300001).is_none());
        s.revoke(&wallet.into());
        assert!(s.rotate(next["token"].as_str().unwrap(),now+300002).is_none());
        assert!(s.resume(wallet,device,registration,now,&body,&sign_device(&recovery,now,9)).is_none());
        let short=s.issue(wallet,now,now+86400000,device);
        assert!(s.rotate(short["token"].as_str().unwrap(),now+900000).is_none());
    }
}

#[test]
fn offbank_device_proof_rejects_replay_and_changed_request() {
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
    let random=SystemRandom::new();
    let document=EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING,&random).unwrap();
    let key=EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING,document.as_ref(),&random).unwrap();
    let device:[u8;65]=key.public_key().as_ref().try_into().unwrap();
    let body=crate::relay::digest(b"fixture");
    let now=1800000000000u64;
    let nonce="f1".repeat(16);
    let original=format!("offbank/request/v1\nfixture-token\n/session\n{}\n{now}\n{nonce}",hex::encode(body));
    let signature=key.sign(&random,original.as_bytes()).unwrap();
    let proof=format!("{now}.{nonce}.{}",hex::encode(signature.as_ref()));
    let mut state=Sessions::default();
    assert!(state.use_device(&device,"other-token","/session",&body,&proof,now).is_none());
    assert!(state.use_device(&device,"fixture-token","/",&body,&proof,now).is_none());
    assert!(state.use_device(&device,"fixture-token","/session",&[0;32],&proof,now).is_none());
    assert!(state.use_device(&device,"fixture-token","/session",&body,&proof,now+30001).is_none());
    assert!(state.use_device(&device,"fixture-token","/session",&body,&proof,now).is_some());
    assert!(state.use_device(&device,"fixture-token","/session",&body,&proof,now).is_none());
}

#[test]
fn funds_rpc_golden_list_and_error_codes() {
    // 完整对照公开方法，不漏项也不接受额外方法。
    let source=include_str!("../src/rpc.rs");
    assert!(source.contains("#[rpc(server, namespace = \"offbank\")]"));
    let methods:Vec<_>=source.lines().filter_map(|l|l.trim().strip_prefix("#[method(name = \""))
        .filter_map(|l|l.split('"').next()).collect();
    assert_eq!(methods,["queryBalance","queryFeeRate","queryAccount","challenge","prepareWithdraw",
        "prepareClose","pay","authorize","reauthorize","charge","receipt"]);
    for (message,code) in [("余额不足",-32021),("首笔余额不足",-32022),("付款请求号冲突",-32028),
        ("本行已有未决确认",-32029),("正在销户",-32030),("费用超过授权",-32033),
        ("原请求待核对",-32035),("跨行暂不可用",-32036),("跨行未入账，款项已解冻",-32037)] {
        assert_eq!(rejected(message.into()).code(),code);
    }
}

/// 双向证书仅在本进程生成，客户端走正式发送函数，收款方直接调用隔离账本。
fn exchange_fixture(path:&str,request:Value,receive:impl FnOnce(Value)->Value+Send)->Value {
    use std::io::{Read,Write};
    let _=rustls::crypto::ring::default_provider().install_default();
    let cert=rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let client=rcgen::generate_simple_self_signed(vec!["offbank.invalid".into()]).unwrap();
    let mut roots=rustls::RootCertStore::empty();
    roots.add(client.cert.der().clone()).unwrap();
    let server=rustls::ServerConfig::builder()
        .with_client_cert_verifier(rustls::server::WebPkiClientVerifier::builder(roots.into()).build().unwrap())
        .with_single_cert(vec![cert.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into()).unwrap();
    let mut trusted=rustls::RootCertStore::empty();
    trusted.add(cert.cert.der().clone()).unwrap();
    let transport=rustls::ClientConfig::builder().with_root_certificates(trusted)
        .with_client_auth_cert(vec![client.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(client.key_pair.serialize_der()).into()).unwrap();
    let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url=format!("https://{}{path}",listener.local_addr().unwrap());
    let pin=hex::encode(sp_io::hashing::sha2_256(cert.cert.der()));
    let http=reqwest::blocking::Client::builder().tls_backend_preconfigured(transport).no_proxy()
        .https_only(true).tls_info(true).timeout(std::time::Duration::from_secs(8)).build().unwrap();
    std::thread::scope(|scope|{
        let worker=scope.spawn(move||{
            let (stream,_)=listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut tls=rustls::StreamOwned::new(rustls::ServerConnection::new(Arc::new(server)).unwrap(),stream);
            let mut bytes=vec![];
            while !bytes.ends_with(b"\r\n\r\n") {
                let mut c=[0];tls.read_exact(&mut c).unwrap();bytes.push(c[0]);
                assert!(bytes.len()<8192);
            }
            assert_eq!(tls.conn.peer_certificates().unwrap()[0],*client.cert.der());
            let text=std::str::from_utf8(&bytes).unwrap();
            assert!(text.starts_with(&format!("POST {path} HTTP/1.1")));
            let n:usize=text.lines().find_map(|line|line.to_lowercase().strip_prefix("content-length: ")?.parse().ok()).unwrap();
            let mut body=vec![0;n];tls.read_exact(&mut body).unwrap();
            let result=receive(serde_json::from_slice(&body).unwrap()).to_string();
            write!(tls,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{result}",result.len()).unwrap();
            tls.flush().unwrap();
        });
        let result=post_batch(&http,&url,&pin,&request);
        worker.join().unwrap();
        result.unwrap()
    })
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn two_offbanks_stage_recover_and_finalize_once(){
    cross_offbank_round_trip(false);
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn pq_offbank_stage_recover_and_finalize_once(){
    cross_offbank_round_trip(true);
}

fn cross_offbank_round_trip(use_pq: bool){
    use crate::ledger::{Event,Delivery,offbank_text};
    use onapp_offbank::operations::settlement::wire;
    use sp_core::{sr25519,Pair};
    use codec::Encode;
    isolated(|store,_|{
        let fixtures:Value=serde_json::from_str(include_str!("../../../runtime/genesis/gold/domain.json")).unwrap();
        let mut pay=qr_protocol::sign::mandate::OffbankPay::parse(&hex::decode(
            fixtures["payment_vectors"][0]["scale_payload_hex"].as_str().unwrap()).unwrap()).unwrap();
        let source=open(store,pay.offbank_cid.clone().try_into().unwrap());
        let target=open(store,pay.recipient_offbank_cid.clone().try_into().unwrap());
        deposit(&source,5000);
        deposit(&target,0);
        let now=1800000000000;
        pay.genesis_hash=source.genesis.0;
        pay.payer_account_id=user().into();
        pay.recipient_account_id=user().into();
        pay.max_fee=100;
        pay.valid_until_ms=now+600000;
        pay.expires_at_ms=pay.valid_until_ms+86_400_000;
        let mut cost=0;
        let mut received=0;
        for amount in [300,500] {
            pay.amount=amount;
            pay.request_id=source.challenge(head(1),&user(),35,now).unwrap();
            for _ in 0..2 {
                assert_eq!(source.transfer(head(1),&pay,&[7;64],1,now,Some(target.offbank.clone())).unwrap_err(),"原请求待核对");
            }
            cost+=amount+crate::ledger::fee(amount,1).unwrap();
            assert_eq!(source.balance(head(1),&user()).unwrap().frozen,amount+crate::ledger::fee(amount,1).unwrap());
            let id=hex::encode(pay.request_id);
            let (bank, notice)=source.payment_notice(Some(&id),now).unwrap().unwrap();
            assert_eq!(bank,target.offbank);
            let result=exchange_fixture("/offbank/payment",json!(&notice),|body|{
                let incoming:crate::ledger::PaymentNotice=serde_json::from_value(body).unwrap();
                target.accept_payment(head(1),&source.offbank,&pay,&incoming,now,0).unwrap();
                json!({"state":"received","noticeHash":wire(incoming.hash())})
            });
            assert_eq!(result["noticeHash"],wire(notice.hash()));
            assert!(target.payment_received(&source.offbank,&pay,&notice).unwrap());
            assert!(target.accept_payment(head(1),&source.offbank,&pay,&notice,pay.valid_until_ms+1,0).is_ok());
            let mut changed = notice.clone();
            changed.fee = "99".into();
            assert!(target.payment_received(&source.offbank,&pay,&changed).is_err());
            received+=amount;
            assert_eq!(target.balance(head(1),&user()).unwrap().available,received);
            assert_eq!(source.acknowledge_payment(&notice,&pay,now).unwrap().settlement,"pending");
            assert_eq!(source.acknowledge_payment(&notice,&pay,now).unwrap().settlement,"pending");
            let receipt = source.read(head(1), &crate::ledger::Reader::Wallet(pay.payer_account_id),
                crate::ledger::Query::Payment { request_id: id }).unwrap();
            assert_eq!(receipt["recipientCredited"],true);
            assert_eq!(source.balance(head(1),&user()).unwrap().frozen,0);
        }
        assert_eq!(source.balance(head(1),&user()).unwrap().available,5000-cost);
        target.reconcile(head(1),1,0,0).unwrap();
        assert_eq!(source.pending_hash().unwrap(), None);
        let batch=source.prepare_batch(head(1),1, offbank::solvency::MIN_CAPITAL).unwrap().unwrap();
        assert_eq!(batch.items.len(),1);
        assert_eq!(batch.items[0].amount,800);
        assert_eq!(batch.items[0].fee,cost-800);
        assert_eq!(batch.items[0].recipient_account_id,onapp_offbank::operations::settlement::reserve_account(&target.offbank));
        assert_eq!(batch.groups[&target.offbank].len(),2);
        let role=b"OFFBANK_OPERATOR".to_vec().try_into().unwrap();
        use crate::keystore::SigningKey;
        let key = if use_pq {
            SigningKey::from_child(2,zeroize::Zeroizing::new([29;32])).unwrap()
        } else {
            SigningKey::Sr(sr25519::Pair::from_seed(&[29;32]))
        };
        let signer = key.account();
        let slot = std::sync::RwLock::new(Some(key));
        let main=AccountId32::new([9;32]);
        let digest=offbank::batch_item::batch_signing_hash::<runtime::Runtime>(source.genesis,&source.offbank,
            &role,&main,batch.seq,&batch.hash,&batch.items,offbank::batch_item::debit_hash(&batch.debits));
        let signature=SigningKey::sign_batch(&slot,&digest).unwrap();
        let delivery=batch.delivery(&source,&target.offbank,&role,&main,&signer,&signature).unwrap();
        // 同一份跨行分配由另一种岗位账户签署也能被正确识别，不依赖本行密钥类型。
        let (public,pq_sig)=runtime::mldsa::sign_with_public(&[41;32],&digest).unwrap();
        let pq_account=AccountId32::new(runtime::mldsa::account_id(&public));
        let envelope=runtime::mldsa::encode_pq_signature(&public,&pq_sig);
        let mut pq=batch.delivery(&source,&target.offbank,&role,&main,&pq_account,&envelope).unwrap();
        assert_eq!(pq.verify(source.genesis,&target.offbank).unwrap().signer,pq_account);
        pq.signer=wire(signer.encode());
        assert!(pq.verify(source.genesis,&target.offbank).is_err());
        pq.signer=wire(pq_account.encode());
        pq.signature=wire(&envelope[1..]);
        assert!(pq.verify(source.genesis,&target.offbank).is_err());
        let mut altered=delivery.clone();
        altered.rows.push_str("00");
        assert!(target.stage(head(1),&altered).is_err());
        let mut altered=delivery.clone();
        altered.signature=wire([0;64]);
        assert!(target.stage(head(1),&altered).is_err());
        let raw=serde_json::to_vec(&vec![delivery.clone()]).unwrap();
        source.save_delivery(1,batch.hash,&raw).unwrap();
        let result=exchange_fixture("/offbank/batch",json!(&delivery),|request|{
            let packet:Delivery=serde_json::from_value(request).unwrap();
            json!({"batchSeq":"1","batchHash":packet.batch_hash,"state":target.stage(head(1),&packet).unwrap()})
        });
        assert_eq!(result["state"],"staged");
        assert_eq!(target.balance(head(1),&user()).unwrap().available,800);
        assert_eq!(target.stage(head(1),&delivery).unwrap(),"staged");
        let mut conflict=delivery.clone();
        conflict.batch_hash=wire([42;32]);
        assert!(target.stage(head(1),&conflict).is_err());
        let mut rows=batch.groups[&target.offbank].clone();
        rows[0].2+=1;
        conflict=delivery.clone();
        conflict.rows=wire(rows.encode());
        assert!(target.stage(head(1),&conflict).is_err());
        assert!(target.staged(&source.offbank,1,H256::zero()).is_err());
        let mut close=proof(0,0);close.deposit_id=0;
        assert!(target.freeze(head(1),&user(),None,&close,&[1;32]).is_err());
        let source=open(store,source.offbank.clone());
        let target=open(store,target.offbank.clone());
        assert_eq!(source.prepare_batch(head(1),1, offbank::solvency::MIN_CAPITAL).unwrap().unwrap().hash,batch.hash);
        let call=runtime::RuntimeCall::Offbank(offbank::Call::settle{
                actor_cid_number:source.offbank.clone(),actor_role_code:role,
                institution_account_id:main,batch_seq:1,batch_hash:batch.hash,
                batch:batch.items.clone().try_into().unwrap(),debits:batch.debits.clone(),proofs:batch.proofs.clone().try_into().unwrap(),batch_signature:signature.to_vec().try_into().unwrap()
            });
        let tx=SigningKey::with_key(&slot, |key| Ok(match key {
            SigningKey::Sr(pair)=> runtime::Transaction::build_signed_extrinsic_local(call,source.genesis,0,pair),
            SigningKey::Ml {child,..}=> runtime::Transaction::build_pq_signed_extrinsic(call,source.genesis,0,
                runtime::VERSION.spec_version,runtime::VERSION.transaction_version,child,true),
        })).unwrap();
        let encoded=tx.encode();
        source.submitted(head(1),1,batch.hash,H256::from(sp_io::hashing::blake2_256(&encoded))).unwrap();
        assert_eq!(source.pending_hash().unwrap(),Some(sp_io::hashing::blake2_256(&encoded).into()));
        let block=FinalBlock::from_tx(&source,&batch,tx,signer.clone());
        assert_eq!(source.balance(head(1),&user()).unwrap().frozen,0);
        assert_eq!(source.transfer(head(1),&pay,&[7;64],1,now,Some(target.offbank.clone())).unwrap().settlement,"pending");
        assert!(source.prepare_batch(head(1),1, offbank::solvency::MIN_CAPITAL).unwrap().is_none());
        let settled=|hash|Event::OffbankBatchSettled{offbank_cid:source.offbank.clone(),submitter:signer.clone(),
            batch_seq:1,batch_hash:hash,item_count:1,total_debit:cost};
        assert!(target.finalize(head(2),head(1).hash,&[settled(H256::zero())]).is_err());
        assert_eq!(target.head().unwrap(),head(1));
        block.apply(&source,2,totals(1,1,5000-cost)).unwrap();
        assert_eq!(target.head().unwrap(),head(1));
        assert_eq!(target.balance(head(1),&user()).unwrap().available,800);
        let query=Lookup{genesis_hash:wire(source.genesis),payer_offbank:offbank_text(&source.offbank).unwrap(),
            recipient_offbank:offbank_text(&target.offbank).unwrap(),batch_seq:"1".into(),batch_hash:wire(batch.hash)};
        let recovered=exchange_fixture("/offbank/batch/lookup",json!(query),|body|{
            let q:Lookup=serde_json::from_value(body).unwrap();
            json!(source.lookup_delivery(q.batch_seq.parse().unwrap(),q.batch_hash.parse().unwrap(),&q.recipient_offbank).unwrap())
        });
        assert_eq!(recovered,json!(delivery));
        let restored:Delivery=serde_json::from_value(recovered).unwrap();
        assert_eq!(target.stage(head(1),&restored).unwrap(),"staged");
        assert_eq!(target.staged(&source.offbank,1,batch.hash).unwrap().unwrap(),delivery);
        for _ in 0..2 {block.apply(&target,2,totals(1,0,800)).unwrap();}
        assert_eq!(target.stage(head(2),&delivery).unwrap(),"credited");
        assert_eq!(target.balance(head(2),&user()).unwrap().available,800);
        assert!(target.delivered(&delivery.verify(target.genesis,&target.offbank).unwrap()).unwrap());
        assert_eq!(source.transfer(head(2),&pay,&[7;64],1,now,Some(target.offbank.clone())).unwrap().settlement,"settled");
        source.reconcile(head(2),1,1,5000-cost).unwrap();
        target.reconcile(head(2),1,0,800).unwrap();
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn incoming_credit_can_pay_again_before_chain_finality() {
    use crate::ledger::{Event, offbank_text};
    use onapp_offbank::operations::settlement::wire;
    use codec::Encode;

    isolated(|store, _| {
        let fixtures: Value = serde_json::from_str(include_str!("../../../runtime/genesis/gold/domain.json")).unwrap();
        let mut pay = qr_protocol::sign::mandate::OffbankPay::parse(&hex::decode(
            fixtures["payment_vectors"][0]["scale_payload_hex"].as_str().unwrap()
        ).unwrap()).unwrap();
        let source = open(store,pay.offbank_cid.clone().try_into().unwrap());
        let target = open(store,pay.recipient_offbank_cid.clone().try_into().unwrap());
        let merchant = AccountId32::new([32;32]);
        deposit(&target,0);
        target.finalize(head(2),head(1).hash,&[Event::Opened {
            user:merchant.clone(),offbank_cid:target.offbank.clone(),
        }]).unwrap();
        let now = 1_800_000_000_000;
        pay.genesis_hash = target.genesis.0;
        pay.payer_account_id = user().into();
        pay.recipient_account_id = user().into();
        pay.amount = 800;
        pay.max_fee = 100;
        pay.valid_until_ms = now + 600_000;
        pay.expires_at_ms = pay.valid_until_ms + 86_400_000;
        let notice = crate::ledger::PaymentNotice {
            payer_offbank: offbank_text(&source.offbank).unwrap(),
            request_id: hex::encode(pay.request_id), mandate: false,
            payload: wire(pay.encode()), signature: wire([7;64]), fee: "1".into(),
        };
        target.accept_payment(head(2),&source.offbank,&pay,&notice,now,0).unwrap();
        pay.offbank_cid = target.offbank.to_vec();
        pay.recipient_account_id = merchant.clone().into();
        pay.amount = 300;
        pay.request_id = target.challenge(head(2),&user(),35,now).unwrap();
        assert_eq!(target.pay(head(2),&pay,1,now).unwrap().settlement,"internal");
        assert_eq!(target.balance(head(2),&merchant).unwrap().available,300);
        target.reconcile(head(2),2,0,0).unwrap();
        assert!(target.deregister(head(2),head(3),0).is_err());
        assert_eq!(target.balance(head(2),&merchant).unwrap().available,300);
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn cross_mandate_credits_once_and_checks_the_signed_cap_on_both_banks() {
    use crate::Event;
    use crate::ledger::Reader;
    use codec::Encode;

    isolated(|store, _| {
        let fixtures: Value = serde_json::from_str(
            include_str!("../../../runtime/genesis/gold/domain.json")).unwrap();
        let vector = qr_protocol::sign::mandate::OffbankPay::parse(&hex::decode(
            fixtures["payment_vectors"][0]["scale_payload_hex"].as_str().unwrap()).unwrap()).unwrap();
        let source = open(store, vector.offbank_cid.try_into().unwrap());
        let target = open(store, vector.recipient_offbank_cid.try_into().unwrap());
        deposit(&source, 2000);
        deposit(&target, 0);
        let recipient = AccountId32::new([32; 32]);
        target.finalize(head(2), head(1).hash, &[Event::Opened {
            user: recipient.clone(), offbank_cid: target.offbank.clone(),
        }]).unwrap();
        let now = 1_800_000_000_000;
        let mut grant = signed_terms();
        grant.offbank_cid = source.offbank.to_vec();
        grant.recipient_offbank_cid = target.offbank.to_vec();
        grant.recipient_subject = (1, b"CN295-CTZN2-562181171-2026".to_vec());
        grant.recipient_account_id = recipient.clone().into();
        grant.amount = 500;
        grant.max_fee = 10;
        grant.total_limit = 510;
        grant.authorization_id = source.challenge(head(1), &user(), 33, now).unwrap();
        grant.valid_until_ms = now + 600_000;
        let request = "ab".repeat(32);
        assert!(source.apply(head(1), &grant, Some(&[7;64]), &request, 1, now).unwrap().is_none());
        let (_, notice) = source.payment_notice(Some(&request), now).unwrap().unwrap();
        let (pay, digest) = notice.payment().unwrap();
        assert_eq!(digest, grant.digest());
        assert_eq!(notice.payload, wire(grant.encode()));
        target.accept_payment(head(2), &source.offbank, &pay, &notice, now, 0).unwrap();
        target.accept_payment(head(2), &source.offbank, &pay, &notice, now, 0).unwrap();
        assert_eq!(target.balance(head(2), &recipient).unwrap().available, 500);
        assert_eq!(source.acknowledge_payment(&notice, &pay, now).unwrap().settlement, "pending");
        assert_eq!(source.read(head(1),&Reader::Wallet(user().into()),Query::Payment {
            request_id:request.clone(),
        }).unwrap()["requestId"], request);

        let mut over = notice.clone();
        over.request_id = "cd".repeat(32);
        let (pay, _) = over.payment().unwrap();
        assert!(target.accept_payment(head(2), &source.offbank, &pay, &over, now, 0).is_err());
        assert!(source.apply(head(1), &grant, None, &over.request_id, 1, now).is_err());
        assert_eq!(target.balance(head(2), &recipient).unwrap().available, 500);
        assert!(source.prepare_ready_batch(head(1),10,offbank::solvency::MIN_CAPITAL,
            false, |_| crate::ledger::BatchCheck::Reject).unwrap().is_none());
        let (mut replacement, _) = notice.payment().unwrap();
        replacement.valid_until_ms = now + 60_000;
        replacement.expires_at_ms = now + 3_600_000;
        let mut wrong = replacement.clone();
        wrong.amount += 1;
        assert!(source.reauthorize(head(1), &wrong, &[8;64]).is_err());
        source.reauthorize(head(1), &replacement, &[8;64]).unwrap();
        let batch = source.prepare_batch(head(1), 10, offbank::solvency::MIN_CAPITAL)
            .unwrap().unwrap();
        assert_eq!(batch.proofs.len(), 1);
        assert!(!batch.proofs[0].mandate);
        assert_eq!(batch.proofs[0].payload.as_slice(), replacement.encode());
        assert_eq!(target.balance(head(2), &recipient).unwrap().available, 500);
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn durable_refusal_releases_only_the_original_reservation() {
    isolated(|store, _| {
        let data: Value = serde_json::from_str(
            include_str!("../../../runtime/genesis/gold/domain.json")).unwrap();
        let mut pay = qr_protocol::sign::mandate::OffbankPay::parse(&hex::decode(
            data["payment_vectors"][0]["scale_payload_hex"].as_str().unwrap()).unwrap()).unwrap();
        let source = open(store, pay.offbank_cid.clone().try_into().unwrap());
        let target = open(store, pay.recipient_offbank_cid.clone().try_into().unwrap());
        deposit(&source, 2000);
        deposit(&target, 0);
        let now = 1_800_000_000_000;
        pay.genesis_hash = source.genesis.0;
        pay.payer_account_id = user().into();
        pay.recipient_account_id = user().into();
        pay.valid_until_ms = now + 60_000;
        pay.expires_at_ms = now + 120_000;
        pay.request_id = source.challenge(head(1), &user(), 35, now).unwrap();
        assert!(source.transfer(head(1),&pay,&[7;64],1,now,Some(target.offbank.clone())).is_err());
        let (_, notice) = source.payment_notice(None, now).unwrap().unwrap();
        assert!(target.refuse_payment(&source.offbank, &pay, &notice).unwrap());
        assert!(target.refuse_payment(&source.offbank, &pay, &notice).unwrap());
        assert!(target.accept_payment(head(1), &source.offbank, &pay, &notice, now, 0).is_err());
        source.release_payment(&notice, &pay).unwrap();
        source.release_payment(&notice, &pay).unwrap();
        assert!(source.acknowledge_payment(&notice, &pay, now).is_err());
        assert_eq!(source.balance(head(1), &user()).unwrap().available, 2000);
        assert_eq!(target.balance(head(1), &user()).unwrap().available, 0);
    });
}

#[test]
fn peer_certificates_are_directional_and_fail_closed() {
    let server = "ab".repeat(32);
    let client = "cd".repeat(32);
    let entry = json!({"peer":{"server":server,"client":client}}).to_string();
    let pins = peer_pins(&entry, "peer").unwrap();
    assert_eq!(pins.server, server);
    assert_eq!(pins.client, client);
    assert!(peer_pins(&entry, "other").is_err());
    for invalid in [
        json!(server), json!({"server":server}), json!({"client":client}),
        json!({"server":server,"client":server}),
        json!({"server":server,"client":"invalid"}),
        json!({"server":server,"client":client,"other":1}),
    ] {
        assert!(peer_pins(&json!({"peer":invalid}).to_string(), "peer").is_err());
    }
}
