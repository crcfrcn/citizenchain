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
fn rejects_empty_or_overlong_unlock_input() {
    for input in ["".to_owned(),"\n".to_owned(),"a".repeat(4097)] {
        assert!(Access::read(input.as_bytes()).is_err());
    }
    assert!(Access::read("fixture\n".as_bytes()).is_ok());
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
    let access=|| Access::read("fixture".as_bytes()).unwrap();
    let candidate=|| {
        let child=Zeroizing::new(rand::random::<[u8;32]>());
        (SigningKey::from_child(2,child.clone()).unwrap(),2,child,Zeroizing::new("fixture".into()))
    };
    let (first,record)=store.candidate(candidate()).unwrap();
    let first=RwLock::new(Some(first));
    let first_account=SigningKey::with_key(&first,|key|Ok(key.account())).unwrap();
    assert!(store.record().unwrap().is_none());
    store.install(record,first_account.clone().into(),100,||Ok(99),
        |d|SigningKey::sign_batch(&first,d)).unwrap();
    let (next,record)=store.candidate(candidate()).unwrap();
    let next_account=next.account();
    store.stage(first_account.clone().into(),record,100).unwrap();
    assert_eq!(store.apply(access(), |_|Ok(())).unwrap().unwrap().account(),first_account);
    let next=RwLock::new(Some(next));
    store.promote(first_account.into(),next_account.clone().into(),||Ok(99),
        |d|SigningKey::sign_batch(&next,d)).unwrap();
    store.finish_retirement(&next_account,|d|SigningKey::sign_batch(&next,d)).unwrap();
    assert_eq!(store.apply(access(), |_|Ok(())).unwrap().unwrap().account(),next_account);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn offbank_handover_retains_old_record_until_current_wallet_signs() {
    let dir=std::env::temp_dir().canonicalize().unwrap().join(format!("offbank-handover-{}",rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir,std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let store=OffbankKeystore{base:&dir,genesis:H256::repeat_byte(1),cid:"fixture",role:"fixture",registration:[2;32]};
    let old=mk_signing_key(21);
    let next=mk_signing_key(22);
    let prior:[u8;32]=old.account().into();
    let nominee:[u8;32]=next.account().into();
    let fixture=|signer|Record{binding:Binding{genesis:[1;32],cid:"fixture".into(),role:"fixture".into(),
        registration:[2;32],algorithm:1,signer},protected:"合成记录".into(),transition:None};
    let staged=|| {
        let mut record=fixture(prior);
        record.transition=Some(Transition::Staged{next:Box::new(fixture(nominee)),expires:103});
        store.write(&record).unwrap();
    };
    staged();
    assert!(store.promote(prior,nominee,||Ok(103),|_|panic!("过期不得签署")).is_err());
    assert_eq!(store.record().unwrap().unwrap().binding.signer,prior);
    store.discard_staged().unwrap();
    assert_eq!(store.record().unwrap().unwrap().binding.signer,prior);
    assert_eq!(store.record().unwrap().unwrap().pending(101),None);

    staged();
    // 模拟锁内签署前未过期，但签名后时钟到期，不能把候选写为当前凭据。
    let now=std::cell::Cell::new(102);
    let next_signer=RwLock::new(Some(next));
    assert!(store.promote(prior,nominee,||Ok(now.get()),|d|{
        now.set(103);
        SigningKey::sign_batch(&next_signer,d)
    }).is_err());
    assert_eq!(store.record().unwrap().unwrap().binding.signer,prior);

    // 没有确认签名的中断提交，重开同一记录仍读取原钱包。
    let mut incomplete=fixture(nominee);
    incomplete.transition=Some(Transition::Retiring{previous:Box::new(fixture(prior)),confirmation:None});
    store.write(&incomplete).unwrap();
    assert_eq!(store.record().unwrap().unwrap().binding.signer,prior);
    staged();
    assert!(store.promote(prior,nominee,||Ok(102),|_|Err("模拟接管失败".into())).is_err());
    assert_eq!(store.record().unwrap().unwrap().binding.signer,prior);
    store.promote(prior,nominee,||Ok(102),|d|SigningKey::sign_batch(&next_signer,d)).unwrap();
    assert!(store.record().unwrap().unwrap().retiring());
    let confirmed=store.record().unwrap().unwrap();
    let text=serde_json::to_value(&confirmed).unwrap();
    let mut tampered=text.clone();
    tampered["transition"]["Retiring"]["confirmation"]["signature"][0]=serde_json::json!(256);
    // 无法解码的记录拒绝恢复；可解码但错误的确认必须回到原钱包。
    security::write_secret_text_atomic(&dir.join(FILE),&tampered.to_string()).unwrap();
    assert!(store.record().is_err());
    let first=text["transition"]["Retiring"]["confirmation"]["signature"][0].as_u64().unwrap();
    tampered["transition"]["Retiring"]["confirmation"]["signature"][0]=serde_json::json!(first ^ 1);
    security::write_secret_text_atomic(&dir.join(FILE),&tampered.to_string()).unwrap();
    assert_eq!(store.record().unwrap().unwrap().binding.signer,prior);
    store.write(&confirmed).unwrap();
    assert!(store.finish_retirement(&old.account(),|_|panic!("旧钱包不得请求回收")).is_err());
    let old=RwLock::new(Some(old));
    assert!(store.finish_retirement(&sp_runtime::AccountId32::new(nominee),|d|SigningKey::sign_batch(&old,d)).is_err());
    assert!(store.record().unwrap().unwrap().retiring());
    store.finish_retirement(&sp_runtime::AccountId32::new(nominee),|d|SigningKey::sign_batch(&next_signer,d)).unwrap();
    assert!(!store.record().unwrap().unwrap().retiring());
    assert_eq!(store.record().unwrap().unwrap().binding.signer,nominee);
    std::fs::remove_dir_all(dir).unwrap();
}


#[test]
fn offbank_first_setup_does_not_write_before_local_confirmation() {
    let dir=std::env::temp_dir().canonicalize().unwrap().join(format!("offbank-first-{}",rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir,std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let store=OffbankKeystore{base:&dir,genesis:H256::repeat_byte(1),cid:"fixture",role:"fixture",registration:[2;32]};
    let signer=mk_signing_key(25);
    let address:[u8;32]=signer.account().into();
    let staged=|| Record{binding:Binding{genesis:[1;32],cid:"fixture".into(),role:"fixture".into(),
        registration:[2;32],algorithm:1,signer:address},protected:"合成记录".into(),transition:None};
    assert!(store.install(staged(),address,50,||Ok(49),|_|Err("模拟接管签名失败".into())).is_err());
    assert!(store.record().unwrap().is_none());
    let key=RwLock::new(Some(signer));
    store.install(staged(),address,50,||Ok(49),|d|SigningKey::sign_batch(&key,d)).unwrap();
    assert_eq!(store.record().unwrap().unwrap().binding.signer,address);
    std::fs::remove_dir_all(dir).unwrap();
}
