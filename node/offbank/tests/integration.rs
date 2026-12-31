//! 用 Runtime 生成的键对照声明前缀及编码顺序。
use codec::Encode;
#[test]
fn last_offbank_batch_seq_key_layout_stable() {
    let offbank = crate::ledger::tests::offbank(b"GZ018");
    let encoded = offbank.encode();
    let key = offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(&offbank);
    assert_eq!(
        &key[..32],
        &frame_support::storage::storage_prefix(b"Offbank", b"LastOffbankBatchSeq")
    );
    assert_eq!(&key[32..48], &sp_io::hashing::blake2_128(&encoded));
    assert_eq!(&key[48..], &encoded);
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn original_hash_survives_restart_and_blocks_duplicate_submission() {
    use crate::ledger::tests::*;
    use sp_core::H256;
    isolated(|store, l| {
        deposit(l, 100);
        l.reserve_item(head(1), &user(), H256::repeat_byte(2), item(20))
            .unwrap();
        let batch = l
            .prepare_batch(head(1), 10, offbank::solvency::MIN_CAPITAL)
            .unwrap()
            .unwrap();
        let raw = b"isolated-signed-batch";
        assert!(
            l.submitted(head(2), batch.seq, batch.hash, H256::repeat_byte(1))
                .is_err()
        );
        assert!(
            l.submitted(head(1), batch.seq, H256::zero(), H256::repeat_byte(1))
                .is_err()
        );
        assert_eq!(l.pending_hash().unwrap(), None);
        l.submitted(
            head(1),
            batch.seq,
            batch.hash,
            H256::from(sp_io::hashing::blake2_256(raw)),
        )
        .unwrap();
        let recovered = open(store, l.offbank.clone());
        assert!(
            recovered
                .prepare_batch(head(1), 10, offbank::solvency::MIN_CAPITAL)
                .unwrap()
                .is_none()
        );
        assert!(
            recovered
                .submitted(head(1), batch.seq, batch.hash, H256::zero())
                .is_err()
        );
        let saved = recovered.pending_hash().unwrap().unwrap();
        assert_ne!(saved, H256::from(sp_io::hashing::blake2_256(b"wrong")));
        assert_eq!(saved, H256::from(sp_io::hashing::blake2_256(raw)));
        recovered.reconcile(head(1), 1, 0, 100).unwrap();
    });
}

// 三笔资金、两个不同主体。分配金额一多一少时总额仍正确，必须逐地址拒绝。
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn exact_principal_fee_and_atomic_recovery() {
    use crate::ledger::tests::*;
    use runtime::{RuntimeEvent as E, configs::AccountEvent as A};
    use sp_core::H256;
    use sp_runtime::AccountId32;
    isolated(|store, l| {
        deposit(l, 200);
        let merchant = offbank::Recipient::Institution(
            b"GD002-SFGF1-123456789-2026".to_vec().try_into().unwrap(),
        );
        let person =
            offbank::Recipient::Person(b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap());
        for (id, amount, subject, to) in [
            (1, 20, merchant.clone(), 7),
            (2, 30, merchant, 7),
            (3, 40, person, 8),
        ] {
            l.reserve_item(
                head(1),
                &user(),
                H256::repeat_byte(id),
                offbank::Item {
                    recipient_subject: subject,
                    recipient_account_id: AccountId32::new([to; 32]),
                    amount,
                    fee: 2,
                },
            )
            .unwrap();
        }
        let batch = l.prepare_batch(head(1), 10, 4).unwrap().unwrap();
        assert_eq!(
            batch.hash.0,
            [
                213, 132, 93, 250, 88, 160, 240, 134, 37, 203, 188, 198, 102, 204, 10, 225, 220,
                100, 79, 38, 56, 92, 53, 21, 105, 100, 202, 218, 175, 223, 207, 156
            ]
        );
        assert_eq!(
            batch
                .items
                .iter()
                .map(|i| (i.amount, i.fee))
                .collect::<Vec<_>>(),
            [(50, 4), (40, 2)]
        );
        let mut block = FinalBlock::signed(l, &batch);
        l.submitted(head(1), 1, batch.hash, block.hash()).unwrap();
        let db = open(store, l.offbank.clone());
        let original = block.records.clone();
        let before = totals(1, 0, 200);
        let mut after = totals(1, 1, 104);
        after.balance = before.balance - 90 - 10;
        let checked = crate::block_executions(l.genesis, &original, &block.body).unwrap();
        crate::reconcile_block(&l.offbank, before, after, &original, &checked).unwrap();
        // 同一块另一个交易的入金只改变总账，不得拿来抵补本笔本金。
        let mut mixed = original.clone();
        let source = onapp_offbank::operations::settlement::reserve_account(&l.offbank);
        for event in [
            E::Balances(A::Transfer {
                from: user(),
                to: source,
                amount: 50,
            }),
            E::Offbank(offbank::Event::Deposited {
                offbank_cid: l.offbank.clone(),
                user: user(),
                amount: 50,
                deposit_id: 2,
            }),
        ] {
            mixed.push(crate::Record {
                phase: frame_system::Phase::ApplyExtrinsic(1),
                event,
                topics: vec![],
            });
        }
        let updated = crate::ChainState {
            balance: after.balance + 50,
            liability: after.liability + 50,
            ..after
        };
        crate::reconcile_block(&l.offbank, before, updated, &mixed, &checked).unwrap();
        assert!(crate::reconcile_block(&l.offbank, before, after, &mixed, &checked).is_err());
        let mut extra = after;
        extra.balance += 1;
        assert!(crate::reconcile_block(&l.offbank, before, extra, &original, &checked).is_err());
        for case in 0..13 {
            block.records = original.clone();
            match case {
                0 | 1 | 2 => {
                    if let E::Balances(A::Transfer { amount, .. }) = &mut block.records[0].event {
                        *amount = if case == 1 { 51 } else { 49 };
                    }
                    if case == 2 {
                        if let E::Balances(A::Transfer { amount, .. }) = &mut block.records[1].event
                        {
                            *amount = 41;
                        }
                    }
                }
                3 => {
                    block.records.remove(0);
                }
                4 => block.records.insert(0, original[0].clone()),
                5 => block.records[1].phase = frame_system::Phase::ApplyExtrinsic(1),
                6 => {
                    block.records.pop();
                }
                7 => {
                    if let E::Balances(A::Transfer { to, .. }) = &mut block.records[0].event {
                        *to = user();
                    }
                }
                8 => {
                    if let E::Balances(A::Transfer { from, .. }) = &mut block.records[0].event {
                        *from = user();
                    }
                }
                9 => {
                    if let E::Balances(A::Withdraw { amount, .. }) = &mut block.records[2].event {
                        *amount += 1;
                    }
                }
                10 => block.records.insert(2, original[2].clone()),
                11 => {
                    block.records[4].event = E::System(frame_system::Event::ExtrinsicFailed {
                        dispatch_error: sp_runtime::DispatchError::BadOrigin,
                        dispatch_info: Default::default(),
                    })
                }
                _ => {
                    if let E::Offbank(offbank::Event::OffbankBatchSettled {
                        submitter,
                        ..
                    }) = &mut block.records[3].event
                    {
                        *submitter = user();
                    }
                }
            }
            assert!(block.apply(&db, 2, after).is_err(), "错误用例 {case}");
            assert_eq!(db.head().unwrap(), head(1));
            assert_eq!(db.pending_hash().unwrap(), Some(block.hash()));
            assert_eq!(db.total(head(1)).unwrap(), 200);
        }
        // 原交易真实失败只保留原哈希，不因失败或未查到就二次广播。
        let failed = crate::Record {
            phase: frame_system::Phase::ApplyExtrinsic(0),
            event: E::System(frame_system::Event::ExtrinsicFailed {
                dispatch_error: sp_runtime::DispatchError::BadOrigin,
                dispatch_info: Default::default(),
            }),
            topics: vec![],
        };
        let empty = crate::Executions::new();
        assert!(crate::check_pending(block.hash(), &block.body, &[], &empty).is_err());
        assert!(crate::check_pending(block.hash(), &block.body, &[failed], &empty).is_ok());
        assert!(crate::check_pending(block.hash(), &block.body, &original, &empty).is_err());
        assert!(db.prepare_batch(head(1), 10, 4).unwrap().is_none());
        block.records = original;
        // 在核销 SQL 之后模拟同高度账差，批次、请求、余额及游标必须一起回滚。
        for wrong in [
            totals(1, 1, 105),
            totals(2, 1, 104),
            totals(1, 2, 104),
            crate::ChainState {
                balance: 103,
                ..after
            },
        ] {
            assert!(block.apply(&db, 2, wrong).is_err());
            assert_eq!(db.head().unwrap(), head(1));
            assert_eq!(db.total(head(1)).unwrap(), 200);
            assert_eq!(db.pending_hash().unwrap(), Some(block.hash()));
        }
        block.apply(&db, 2, after).unwrap();
        block.apply(&db, 2, after).unwrap();
        assert_eq!(db.total(head(2)).unwrap(), 104);
        assert_eq!(db.pending_hash().unwrap(), None);
        assert!(!db.has_pending().unwrap());
    })
}

#[test]
fn offbank_denial_never_opens_database() {
    use super::{authorized, check_access, SigningKey};
    use sp_core::{sr25519, Pair};
    use sp_runtime::AccountId32;
    use std::sync::RwLock;

    let registration=[1;32];
    let pair=sr25519::Pair::generate().0;
    let signer=AccountId32::from(pair.public());
    let slot=RwLock::new(None);
    let opened = std::cell::Cell::new(0);
    let attempt=|current, account:&AccountId32, allowed| {
        authorized(||check_access(current,registration,&slot,account,|| {
            if allowed {Ok(signer.clone())} else {Err("岗位未授权".into())}
        }), || {
            opened.set(opened.get()+1);
            // 此处代表实际账本入口，任一拒绝场景均不允许调用。
            assert_eq!(current,Some(registration));
            assert!(allowed && account==&signer && slot.read().unwrap().is_some());
            Ok(())
        })
    };
    assert!(attempt(Some(registration),&signer,true).is_err());
    *slot.write().unwrap()=Some(SigningKey::Sr(pair));
    assert!(attempt(None,&signer,true).is_err());
    assert!(attempt(Some(registration),&signer,false).is_err());
    assert!(attempt(Some(registration),&AccountId32::new([0;32]),true).is_err());
    assert_eq!(opened.get(),0);
    assert_eq!(attempt(Some(registration),&signer,true),Ok(()));
    // 注销、重新登记、岗位撤销及重新锁定分别关闭原资金权限。
    assert!(attempt(None,&signer,true).is_err());
    assert!(attempt(Some([2;32]),&signer,true).is_err());
    assert!(attempt(Some(registration),&signer,false).is_err());
    *slot.write().unwrap()=None;
    assert!(attempt(Some(registration),&signer,true).is_err());
    assert_eq!(opened.get(),1);
}

#[test]
fn first_stage_ledger_is_detected_independently_of_module_name() {
    let root = std::env::temp_dir().join(format!("offbank-ledger-check-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let stage = root.join("archived_step1");
    std::fs::create_dir(&stage).unwrap();
    assert!(!super::has_unverified_ledger(&root).unwrap());
    let file = stage.join("ledger.enc");
    std::fs::write(&file, b"fixture").unwrap();
    assert!(super::has_unverified_ledger(&root).unwrap());
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(stage).unwrap();
    std::fs::remove_dir(&root).unwrap();
    assert!(super::has_unverified_ledger(&root).is_err());
}


#[test]
fn offbank_handover_checks_time_only_after_waiting_for_old_key() {
    use std::sync::{RwLock, atomic::{AtomicU64,Ordering}, mpsc};
    let entry=RwLock::new(false);
    let old=RwLock::new(());
    let token=old.write().unwrap();
    let time=AtomicU64::new(99);
    std::thread::scope(|scope|{
        let (started,received)=mpsc::channel();
        let (entry, old, time)=(&entry,&old,&time);
        let task=scope.spawn(move||{
            started.send(()).unwrap();
            super::with_handover_locks(entry,Some(old),|published,_|{
                if time.load(Ordering::Acquire)>=100 {return Err("更换授权已过期".into());}
                *published=true;
                Ok(())
            })
        });
        received.recv().unwrap();
        time.store(100,Ordering::Release);
        drop(token);
        assert_eq!(task.join().unwrap().unwrap_err(),"更换授权已过期");
    });
    assert!(!*entry.read().unwrap());
}

#[test]
fn wallet_activation_does_not_require_merchant_ca_or_mark_funds_ready() {
    use super::*;
    let base=std::env::temp_dir().join(format!("offbank-wallet-{}",rand::random::<u64>()));
    let cid=genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
    let peer=libp2p_identity::Keypair::generate_ed25519().public().to_peer_id().to_string();
    let mut control=Control::probe(&base,[1;32],peer).unwrap();
    let profile:tls::Profile=serde_json::from_value(serde_json::json!({
        "cid":cid,"domain":"offbanks.crcfrcn.com","port":443,
        "listen":"127.0.0.1:8443","enabled":true,
        "server":{"chain":[],"protected":"fixture"},"client":null,"roots":[]
    })).unwrap();
    let endpoint=control.endpoint(Arc::new(profile)).unwrap();
    let (tx,rx)=std::sync::mpsc::channel();
    control.launch=Some(Box::new(move |registered|tx.send(registered).unwrap()));
    control.activate(&endpoint).unwrap();
    assert!(Arc::ptr_eq(&rx.try_recv().unwrap(),&endpoint));
    assert!(*endpoint.running.read().unwrap());
    assert!(endpoint.funds().is_none(),"未核验岗位及账本不得发布资金入口");
    assert!(!endpoint.profile().unwrap().can_deliver(),"无客户端 CA 时保留跨行拒绝");
}
