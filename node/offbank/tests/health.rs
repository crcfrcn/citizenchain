//! 验证DNS快速失败及多项连通性检查的结果汇总。 / Summary of the results of verifying DNS quick failure and multiple connection checks.

use crate::health::finalize;
use crate::health::run_dns_check;
use crate::health::ConnectivityCheck;

#[test]
fn empty_domain_dns_check_fails_fast() {
    let c = run_dns_check("");
    assert!(!c.ok);
    assert_eq!(c.label, "DNS 解析");
}

#[test]
fn finalize_marks_all_ok_when_every_check_passes() {
    let checks = vec![
        ConnectivityCheck {
            label: "a",
            ok: true,
            detail: None,
        },
        ConnectivityCheck {
            label: "b",
            ok: true,
            detail: None,
        },
    ];
    let r = finalize(checks);
    assert!(r.all_ok);
}

#[test]
fn finalize_flags_failure_when_any_fails() {
    let checks = vec![
        ConnectivityCheck {
            label: "a",
            ok: true,
            detail: None,
        },
        ConnectivityCheck {
            label: "b",
            ok: false,
            detail: Some("x".into()),
        },
    ];
    let r = finalize(checks);
    assert!(!r.all_ok);
}

#[test]
fn identity_binds_chain_institution_peer_host_and_fresh_challenge() {
    use super::{Identity,Proof};
    use serde_json::json;
    let key=libp2p_identity::Keypair::ed25519_from_bytes(rand::random::<[u8;32]>()).unwrap();
    let peer=key.public().to_peer_id().to_string();
    let cid=genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let id=Identity::new([1;32],&cid,&peer).unwrap();
    let host="offbank.example";
    let nonce=[5;32];
    let request=json!({"challenge":hex::encode(nonce)});
    let encoded=id.prove(host,&request,|message| {
        assert!(message.starts_with(b"offbank/identity/v1"));
        Some((key.public().encode_protobuf(),key.sign(&message).unwrap()))
    }).unwrap();
    // 此响应字段集合是身份探测的金标，不能夹带会话、余额、岗位或其他业务信息。
    assert_eq!(encoded["identity"],json!({"genesisHash":"01".repeat(32),"offbankCid":cid,"peerId":peer}));
    assert_eq!(encoded.as_object().unwrap().len(),3);
    let mut proof:Proof=serde_json::from_value(encoded).unwrap();
    assert!(id.verify(host,nonce,&proof));
    assert!(!id.verify(host,[6;32],&proof));
    assert!(!id.verify("other.example",nonce,&proof));
    for i in 0..3 {
        let mut wrong=id.clone();
        match i {
            0=>wrong.genesis_hash="02".repeat(32),
            1=>wrong.offbank_cid.push('0'),
            _=>wrong.peer_id.push('1'),
        }
        assert!(!wrong.verify(host,nonce,&proof));
    }
    let other=libp2p_identity::Keypair::ed25519_from_bytes(rand::random::<[u8;32]>()).unwrap();
    let fake=id.prove(host,&request,|msg|Some((other.public().encode_protobuf(),other.sign(&msg).unwrap()))).unwrap();
    assert!(!id.verify(host,nonce,&serde_json::from_value(fake).unwrap()));
    proof.signature.clear();
    assert!(!id.verify(host,nonce,&proof));
    for request in [json!({}),json!({"challenge":"aa"}),json!({"challenge":"FF".repeat(32)}),
        json!({"challenge":"01".repeat(32),"method":"offbank_pay"})] {
        assert!(id.prove(host,&request,|_|panic!("非法输入不得送签")).is_none());
    }
}

#[test]
fn identity_authority_never_accepts_scheme_userinfo_or_path() {
    assert_eq!(super::authority("offbank.example",443).as_deref(),Some("offbank.example"));
    assert_eq!(super::authority("offbank.example",8443).as_deref(),Some("offbank.example:8443"));
    for bad in ["","a..b","https://a","wss://a","x@a","a/","a?b","a:443","-a","a#b"] {
        assert!(super::authority(bad,443).is_none());
    }
    assert!(super::authority("offbank.example",80).is_none());
}

#[test]
fn https_settings_keep_public_port_and_local_socket_separate() {
    let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let listen = "127.0.0.1:8443".parse().unwrap();
    // 公网身份签名绑定复数资金域名，回环端口不能进入对外身份。
    let public = crate::tls::validate(&cid, onapp_offbank::operations::settlement::FUNDING_HOST, 443, listen).unwrap();
    assert_eq!(public, "offbanks.crcfrcn.com");
    assert_ne!(public, crate::tls::MANAGEMENT_HOST);
    assert_eq!(crate::tls::validate(&cid, "offbank.example", 443, listen).unwrap(), "offbank.example");
    assert_eq!(crate::tls::validate(&cid, "offbank.example", 9443, listen).unwrap(), "offbank.example:9443");
    assert!(crate::tls::validate(&cid, "offbank.example", 80, listen).is_err());
    assert!(crate::tls::validate(&cid, "offbank.example", 443, "127.0.0.1:0".parse().unwrap()).is_err());
}

#[test]
fn management_and_local_port_never_start_public_self_test() {
    let id = super::Identity {genesis_hash:"01".repeat(32),offbank_cid:"fixture".into(),peer_id:"fixture".into()};
    for (host,port) in [(crate::tls::MANAGEMENT_HOST,443),(onapp_offbank::operations::settlement::FUNDING_HOST,8443)] {
        let report=super::run_endpoint_connectivity_test(host,port,&id);
        assert!(!report.all_ok);
        assert_eq!(report.checks.len(),1);
    }
}
