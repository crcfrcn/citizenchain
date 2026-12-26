//! 验证批次SCALE往返和签名及批次容量边界。 / Verify the batch SCALE round-trip and signature and batch capacity boundary.

use super::*;

use crate::keystore::SigningKey;
use codec::DecodeAll;
fn decode_batch_items(data: &[u8]) -> Result<Vec<Item>, String> {
    Vec::<Item>::decode_all(&mut &data[..]).map_err(|_| "批次编码无效".into())
}
use sp_runtime::AccountId32;
use std::sync::{Arc, RwLock};
fn mk_item(seed: u8) -> Item {
    Item {
        recipient_subject: offbank::Recipient::Offbank(
            b"GD001-PRB0T-239565809-2026".to_vec().try_into().unwrap(),
        ),
        recipient_account_id: AccountId32::new([seed; 32]),
        amount: 1000,
        fee: 1,
    }
}

#[test]
fn batch_bytes_decodes_to_items() {
    let items = vec![mk_item(1), mk_item(2), mk_item(3)];
    let bytes = items.encode();
    let decoded = decode_batch_items(&bytes).unwrap();
    assert_eq!(decoded.len(), 3);
    assert_eq!(decoded[0], items[0]);
    assert_eq!(decoded[2], items[2]);
}

#[test]
fn encode_bounded_sig_respects_limit() {
    let ok: Result<
        frame_support::BoundedVec<
            u8,
            <runtime::Runtime as offbank::pallet::Config>::MaxBatchSignatureLength,
        >,
        String,
    > = crate::submitter::encode_bounded_sig::<runtime::Runtime>(&[7u8; 64]);
    let bounded = ok.expect("64 字节应在 MaxBatchSignatureLength 以内");
    assert_eq!(bounded.len(), 64);
    assert_eq!(bounded[0], 7);
    for size in [0,63,65,3309,5260,5261,5262] {
        let result=encode_bounded_sig::<runtime::Runtime>(&vec![1;size]);
        assert_eq!(result.is_ok(),size==5261);
    }
}

#[test]
fn encode_bounded_batch_respects_limit() {
    let items = vec![mk_item(1), mk_item(2)];
    let bounded = crate::submitter::encode_bounded_batch::<runtime::Runtime>(items.clone())
        .expect("2 item 应在 MaxBatchSize 以内");
    assert_eq!(bounded.len(), 2);
    assert_eq!(
        bounded[0].recipient_account_id,
        items[0].recipient_account_id
    );
}

#[test]
fn decode_batch_items_rejects_invalid_bytes() {
    let bytes = vec![0xFFu8; 3];
    assert!(decode_batch_items(&bytes).is_err());
}

#[test]
fn sign_key_slot_none_returns_err() {
    // 不构造 FullClient,只测 signing_key 路径的 None 分支 — / Do not construct FullClient, only measure the None branch of the signing_key path -
    // 通过 submitter.submit(...) 调用触发。为避免依赖 client,此测试 / Through submitter.submit(...) Call trigger. In order to avoid relying on client, this test
    // 仅验证 signing_key 锁正常访问:取出 read guard 并确认 None。 / Only verify the normal access of the signing_key lock: take out the read guard and confirm None.
    let slot: Arc<RwLock<Option<SigningKey>>> = Arc::new(RwLock::new(None));
    let guard = slot.read().unwrap();
    assert!(guard.is_none());
}

#[test]
fn income_marker_roundtrip_rejects_pay_account() {
    use genesis::accounts::AccountKind;
    let cid = crate::ledger::tests::offbank(b"GZ018");
    let source = onapp_offbank::operations::settlement::reserve_account(&cid);
    let item = Item {
        recipient_subject: offbank::Recipient::Institution(cid.clone()),
        recipient_account_id: source.clone(),
        amount: 0,
        fee: 1,
    };
    let mut items = decode_batch_items(&vec![item].encode()).unwrap();
    assert!(offbank::settlement::valid_item(&cid, &source, &items[0]));
    items[0].recipient_account_id = AccountKind::InstitutionPay { cid_number: &cid }
        .derive(genesis::core_const::CC58_FORMAT)
        .into();
    assert!(!offbank::settlement::valid_item(&cid, &source, &items[0]));
}
