//! 验证清算批次真实签名及未加载密钥拒绝。

use super::*;

use crate::keystore::SigningKey;
use sp_core::Pair;
use std::sync::Arc;
use std::sync::RwLock;

fn mk_signing_key(seed_byte: u8) -> SigningKey {
    let seed = [seed_byte; 32];
    let pair = <sr25519::Pair as Pair>::from_seed(&seed);
    SigningKey::Sr(pair)
}

#[test]
fn sign_produces_verifiable_signature() {
    let key = mk_signing_key(42);
    let public = sr25519::Public::from_raw(key.account().into());
    let slot: Arc<RwLock<Option<SigningKey>>> = Arc::new(RwLock::new(Some(key)));

    // 任意字节消息即可验证签/验回环(此处不构造真实批次签名域,见 offbank::batch_item::batch_signing_hash)。 / Any byte message can verify the signature/check loop (the real batch signature domain is not constructed here, see offbank::batch_item::batch_signing_hash).
    let msg = b"batch-signer-roundtrip-fixture";
    let sig_bytes = SigningKey::sign_batch(&slot, msg).expect("sign ok");

    let sig = sr25519::Signature::from_raw(sig_bytes.try_into().unwrap());
    assert!(
        <sr25519::Pair as Pair>::verify(&sig, msg, &public),
        "签名必须对同一密钥的公钥验签通过"
    );
}

#[test]
fn sign_without_key_loaded_errs() {
    let slot: Arc<RwLock<Option<SigningKey>>> = Arc::new(RwLock::new(None));
    let err = SigningKey::sign_batch(&slot, b"x").expect_err("key is None so must err");
    assert!(err.contains("未加载"), "错误信息应包含'未加载',实际:{err}");
}

#[test]
fn different_messages_produce_different_signatures() {
    let key = mk_signing_key(7);
    let slot: Arc<RwLock<Option<SigningKey>>> = Arc::new(RwLock::new(Some(key)));

    let sig1 = SigningKey::sign_batch(&slot, b"msg-a").unwrap();
    let sig2 = SigningKey::sign_batch(&slot, b"msg-b").unwrap();
    assert_ne!(
        sig1, sig2,
        "不同消息必须产生不同签名(sr25519 本身带随机项,同消息也不同,因此两条也不同)"
    );
}

#[test]
fn signature_does_not_verify_against_wrong_key() {
    let key_a = mk_signing_key(1);
    let key_b = mk_signing_key(2);
    let wrong_pub = sr25519::Public::from_raw(key_b.account().into());
    let slot: Arc<RwLock<Option<SigningKey>>> = Arc::new(RwLock::new(Some(key_a)));

    let sig_bytes = SigningKey::sign_batch(&slot, b"msg").unwrap();
    let sig = sr25519::Signature::from_raw(sig_bytes.try_into().unwrap());
    assert!(
        !<sr25519::Pair as Pair>::verify(&sig, b"msg", &wrong_pub),
        "用 A 的私钥签的消息不能被 B 的公钥验过"
    );
}

#[test]
fn hot_swap_key_takes_effect() {
    let key_a = mk_signing_key(10);
    let pub_a = sr25519::Public::from_raw(key_a.account().into());
    let slot: Arc<RwLock<Option<SigningKey>>> = Arc::new(RwLock::new(Some(key_a)));

    let sig1 = SigningKey::sign_batch(&slot, b"same-msg").unwrap();
    assert!(<sr25519::Pair as Pair>::verify(
        &sr25519::Signature::from_raw(sig1.try_into().unwrap()),
        b"same-msg",
        &pub_a
    ));

    // 热替换到新密钥 / Hot replacement to the new key
    let key_b = mk_signing_key(11);
    let pub_b = sr25519::Public::from_raw(key_b.account().into());
    *slot.write().unwrap() = Some(key_b);

    let sig2 = SigningKey::sign_batch(&slot, b"same-msg").unwrap();
    assert!(<sr25519::Pair as Pair>::verify(
        &sr25519::Signature::from_raw(sig2.try_into().unwrap()),
        b"same-msg",
        &pub_b
    ));
}

#[test]
fn complete_proofs_only_and_no_algorithm_fallback() {
    for key in [
        mk_signing_key(1),
        SigningKey::from_child(2, Zeroizing::new([7; 32])).unwrap(),
    ] {
        let signer = key.account();
        let slot = RwLock::new(Some(key));
        let digest = [37; 32];
        let mut proof = SigningKey::sign_batch(&slot, &digest).unwrap();
        assert!(verify(&signer, &digest, &proof));
        assert!(!verify(&signer, &[38; 32], &proof));
        assert!(!verify(&AccountId32::new([0; 32]), &digest, &proof));
        let byte = proof.len() - 1;
        proof[byte] ^= 1;
        assert!(!verify(&signer, &digest, &proof));
        proof.pop();
        assert!(!verify(&signer, &digest, &proof));
        slot.write().unwrap().take();
        assert!(SigningKey::sign_batch(&slot, &digest).is_err());
    }
    assert!(SigningKey::from_child(0, Zeroizing::new([1; 32])).is_err());
    assert!(SigningKey::from_child(3, Zeroizing::new([1; 32])).is_err());
}

#[test]
fn rejects_unknown_actions_empty_input_and_malformed_material() {
    for (action, data) in [
        (None, ""),
        (Some("invalid"), "fixture"),
        (Some("import-sr25519"), "fixture\n01"),
        (Some("rotate-ml-dsa-65"), "fixture\n"),
        (Some("remove"), "\n"),
    ] {
        assert!(Access::read(action, data.as_bytes()).is_err());
    }
}

#[test]
fn password_and_bound_scope_are_both_required() {
    let child = Zeroizing::new(rand::random::<[u8; 32]>());
    let mut scope = Binding {
        genesis: [1; 32],
        cid: "A".into(),
        role: "LR".into(),
        registration: [2; 32],
        algorithm: 2,
        signer: [3; 32],
    };
    let mut sealed = encrypt(&scope, "fixture", &child).unwrap();
    assert!(decrypt(&scope, "fixture", &sealed).is_ok_and(|restored| *restored == *child));
    assert!(decrypt(&scope, "wrong", &sealed).is_err());
    scope.role = "OTHER".into();
    assert!(decrypt(&scope, "fixture", &sealed).is_err());
    scope.role = "LR".into();
    sealed[30] ^= 1;
    assert!(decrypt(&scope, "fixture", &sealed).is_err());
    assert!(decrypt(&scope, "fixture", &sealed[..75]).is_err());
}

#[test]
#[ignore = "仅在获准的独立平台凭据环境执行"]
fn independent_system_storage_round_trip() {
    let dir = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("offbank-{}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    let store = OffbankKeystore {
        base: &dir,
        genesis: H256::repeat_byte(1),
        cid: "fixture",
        role: "LR",
        registration: [2; 32],
    };
    let access = |action| Access {
        password: Zeroizing::new("fixture".into()),
        action,
    };
    let import = Action::Import {
        algorithm: 2,
        child: Zeroizing::new(rand::random()),
    };
    assert!(store.apply(access(import), |_| Ok(())).unwrap().is_none());
    let first = store
        .apply(access(Action::Unlock), |_| Ok(()))
        .unwrap()
        .unwrap()
        .account();
    let rotate = || Action::Rotate {
        algorithm: 2,
        child: Zeroizing::new(rand::random()),
        next: Zeroizing::new("fixture".into()),
    };
    assert!(store.apply(access(rotate()), |_| Err("拒绝".into())).is_err());
    assert_eq!(
        store
            .apply(access(Action::Unlock), |_| Ok(()))
            .unwrap()
            .unwrap()
            .account(),
        first
    );
    assert!(store.apply(access(rotate()), |_| Ok(())).unwrap().is_none());
    assert_ne!(
        store
            .apply(access(Action::Unlock), |_| Ok(()))
            .unwrap()
            .unwrap()
            .account(),
        first
    );
    assert!(store
        .apply(access(Action::Remove), |_| panic!())
        .unwrap()
        .is_none());
    assert!(store.apply(access(Action::Unlock), |_| Ok(())).is_err());
    std::fs::remove_dir(dir).unwrap();
}
