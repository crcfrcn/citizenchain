//! 结算必须合并地址、校验签名域并等待最终事件。
use crate::ledger::{Event, tests::*};
use sp_core::H256;

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn one_batch_survives_disconnect_and_only_settles_once() {
    isolated(|store, l| {
        deposit(l, 100);
        let key = H256::repeat_byte(2);
        l.reserve_item(head(1), &user(), key, item(20)).unwrap();
        l.reserve_item(head(1), &user(), key, item(20)).unwrap();
        assert!(l.reserve_item(head(1), &user(), key, item(19)).is_err());
        l.reserve_item(head(1), &user(), H256::repeat_byte(3), item(30))
            .unwrap();
        // 清算收入四分，最低链上费十分。仅需六分自有资金。
        assert!(l.prepare_batch(head(1), 10, 5).is_err());
        let batch = l.prepare_batch(head(1), 10, 6).unwrap().unwrap();
        assert!(l.prepare_batch(head(1), 10, 5).is_err());
        assert_eq!(batch.items.len(), 1);
        assert_eq!((batch.items[0].amount, batch.items[0].fee), (50, 4));
        assert_eq!(l.total(head(1)).unwrap(), 100);
        assert_eq!(
            open(store, l.offbank.clone())
                .prepare_batch(head(1), 10, offbank::solvency::MIN_CAPITAL)
                .unwrap()
                .unwrap()
                .hash,
            batch.hash
        );
        let block = FinalBlock::signed(l, &batch);
        l.submitted(head(1), batch.seq, batch.hash, block.hash())
            .unwrap();
        let restarted = open(store, l.offbank.clone());
        assert!(
            restarted
                .prepare_batch(head(1), 10, offbank::solvency::MIN_CAPITAL)
                .unwrap()
                .is_none()
        );
        let settled = |hash| Event::OffbankBatchSettled {
            offbank_cid: l.offbank.clone(),
            batch_seq: 1,
            batch_hash: hash,
            submitter: user(),
            item_count: 1,
            total_debit: 54,
        };
        assert!(
            restarted
                .finalize(head(2), head(1).hash, &[settled(H256::zero())])
                .is_err()
        );
        // 单独的结算事件不能代替原交易与实际本金。
        assert!(
            restarted
                .finalize(head(2), head(1).hash, &[settled(batch.hash)])
                .is_err()
        );
        let wrong = FinalBlock::signed(l, &batch);
        assert!(wrong.apply(&restarted, 2, totals(1, 1, 46)).is_err());
        assert_eq!(restarted.head().unwrap(), head(1));
        for _ in 0..2 {
            block.apply(&restarted, 2, totals(1, 1, 46)).unwrap();
        }
        assert_eq!(restarted.total(head(2)).unwrap(), 46);
    })
}

#[test]
fn digest_binds_genesis_role_items_and_debits() {
    let offbank = offbank(b"GZ018");
    let source = offbank::Debit { source: user(), amount: 10, fee: 2 };
    let sign_with = |role: &[u8], entry, chain, debit: &offbank::Debit| {
        offbank::batch_item::batch_signing_hash::<runtime::Runtime>(
            H256::repeat_byte(chain),
            &offbank,
            &role.to_vec().try_into().unwrap(),
            &user(),
            1,
            &H256::repeat_byte(3),
            &[entry],
            offbank::batch_item::debit_hash(core::slice::from_ref(debit)),
        )
    };
    let sign = |role: &[u8], entry, chain| sign_with(role,entry,chain,&source);
    let canonical = sign(b"A", item(10), 2);
    assert_ne!(canonical, sign(b"B", item(10), 2));
    assert_ne!(canonical, sign(b"A", item(11), 2));
    assert_ne!(canonical, sign(b"A", item(10), 3));
    let mut changed = item(10);
    changed.fee += 1;
    assert_ne!(canonical, sign(b"A", changed, 2));
    let mut changed = item(10);
    changed.recipient_account_id = user();
    assert_ne!(canonical, sign(b"A", changed, 2));
    let mut changed = source.clone();
    changed.source = sp_runtime::AccountId32::new([42;32]);
    assert_ne!(canonical,sign_with(b"A",item(10),2,&changed));
    changed = source;
    changed.amount += 1;
    assert_ne!(canonical,sign_with(b"A",item(10),2,&changed));
}

#[test]
fn settlement_limit_reserves_extrinsic_headroom() {
    use frame_support::traits::Get;
    use offbank::weights::WeightInfo;
    type Weights = <runtime::Runtime as offbank::Config>::WeightInfo;
    let count = super::batch_limit() as u32;
    let limits = <<runtime::Runtime as frame_system::Config>::BlockWeights as Get<
        frame_system::limits::BlockWeights,
    >>::get();
    let budget = limits
        .get(frame_support::dispatch::DispatchClass::Normal)
        .max_extrinsic
        .unwrap_or(limits.max_block);
    let max_debits = offbank::batch_item::MAX_DEBITS;
    assert!(count > 0 && Weights::settle(count,max_debits).saturating_mul(2).all_lte(budget));
    assert!(!Weights::settle(count + 1,max_debits).saturating_mul(2).all_lte(budget));
    println!("保守批次上限 {count}，单笔证明上限 {}", budget.proof_size());
}

#[test]
fn worst_case_delivery_fits_before_reservation() {
    use codec::MaxEncodedLen;
    let rows = super::delivery_limit();
    assert!(rows > 0 && rows <= 128);
    let line = offbank::Item::max_encoded_len() + offbank::batch_item::AllocationIndex::max_encoded_len()
        + offbank::batch_item::Allocation::max_encoded_len();
    assert!(2048 + 2 * (rows * line + runtime::mldsa::SIGNATURE_ENVELOPE_BYTES) <= super::DELIVERY_BYTES);
}
