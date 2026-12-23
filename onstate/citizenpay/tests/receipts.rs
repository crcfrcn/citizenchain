use citizenpay::{Payment, RecipientSubject};

#[test]
fn a_personal_receipt_must_match_the_cid_and_credited_address() {
    let cid = "CN220-NATP5-198805200-2026";
    let address = crate::access::personal_pay_account(cid.as_bytes()).unwrap();
    let mut payment = Payment {
        payer_account_id: [1; 32],
        recipient_account_id: address,
        recipient_subject: RecipientSubject::Person(cid.as_bytes().to_vec().try_into().unwrap()),
        amount: 500,
        block_number: 13,
        fee: 10,
    };
    assert_eq!(super::personal_owner(&payment).unwrap(), Some(cid));
    let receipt = super::receipt([3; 32], 7, payment.clone()).unwrap();
    assert_eq!(receipt.recipient, crate::chain::hex_id(&address));
    assert_eq!(receipt.status, "paid");
    assert_eq!(receipt.event_index, 7);
    assert_eq!(receipt.source, "payment");
    assert_eq!(receipt.payment_id, crate::chain::hex_id(&[3; 32]));

    assert_eq!(receipt.fee.as_deref(), Some("10"));
    let mut zero = payment.clone();
    zero.amount = 0;
    assert!(super::receipt([3; 32], 7, zero).is_err());
    payment.recipient_account_id = [2; 32];
    assert!(super::personal_owner(&payment).is_err());
    payment.recipient_account_id = address;
    payment.recipient_subject =
        RecipientSubject::Person(b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap());
    assert!(super::personal_owner(&payment).is_err());
}

#[test]
fn old_receipt_cursor_restarts_and_current_cursor_resumes() {
    assert_eq!(super::next_height(None).unwrap(), 0);
    assert_eq!(super::next_height(Some((10, 1))).unwrap(), 0);
    assert_eq!(super::next_height(Some((10, 4))).unwrap(), 0);
    assert_eq!(super::next_height(Some((10, 5))).unwrap(), 0);
    assert!(super::next_height(Some((u32::MAX, super::INDEX_VERSION))).is_err());
    assert_eq!(
        super::next_height(Some((10, super::INDEX_VERSION))).unwrap(),
        11
    );
    assert!(super::next_height(Some((10, super::INDEX_VERSION + 1))).is_err());
}

#[test]
fn runtime_exposes_the_personal_receipt_storage_and_event() {
    use codec::{Decode, Encode};
    let raw = runtime::Runtime::metadata().encode();
    let metadata = subxt::Metadata::decode(&mut raw.as_slice()).unwrap();
    assert!(super::chain::receipts_available(&metadata));
    assert!(super::chain::pay_available(&metadata));
    assert!(super::chain::transfers_available(&metadata));
    assert!(super::chain::personal_index_available(&metadata));
}

#[test]
fn subject_index_never_persists_another_payees_receipt() {
    let mut rows = vec![
        ("first".to_owned(), transfer(2).credit([1; 32], [2; 32], 1)),
        ("second".to_owned(), transfer(3).credit([1; 32], [2; 32], 1)),
    ];
    super::retain_owner(&mut rows, "second");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1.event_index, 3);
    super::retain_owner(&mut rows, "first");
    assert!(rows.is_empty());
}

fn transfer(index: u32) -> super::Transfer {
    super::Transfer { index, tx: 3, from: [4; 32], to: [5; 32], amount: 500 }
}

#[test]
fn only_final_success_and_positive_non_self_transfers_qualify() {
    let results = std::collections::BTreeMap::from([(1, true), (2, false)]);
    assert!(super::successful(&results, 1).unwrap());
    assert!(!super::successful(&results, 2).unwrap());
    assert!(super::successful(&results, 3).is_err());
    let t = transfer(7);
    assert!(t.is_principal());
    assert!(!super::Transfer { amount: 0, ..t }.is_principal());
    assert!(!super::Transfer { from: t.to, ..t }.is_principal());
}

#[test]
fn final_transfer_identity_and_amount_golden() {
    use codec::Encode;
    let t = transfer(7);
    let mut bytes = (t.from, t.to, u128::MAX).encode();
    let actual = super::Transfer::decode(t.index, t.tx, &bytes).unwrap();
    assert_eq!(actual, super::Transfer { amount: u128::MAX, ..t });
    assert!(super::Transfer::decode(7, 3, &bytes[..79]).is_err());
    bytes.push(0);
    assert!(super::Transfer::decode(7, 3, &bytes).is_err());
    let row = actual.credit([1; 32], [2; 32], 42);
    // 固定域、创世哈希、最终块哈希、全块事件序号的小端编码。
    assert_eq!(row.payment_id, "0xc2930b98a916e436bea2b7d0e4016c190b57ca9069f5635f1f902714f16d488d");
    let json = serde_json::to_value(&row).unwrap();
    assert_eq!(json["amount"], "340282366920938463463374607431768211455");
    assert_eq!(json["source"], "settlement");
    assert_eq!(json["eventIndex"], 7);
    assert_eq!(json["blockHeight"], 42);
    assert_eq!(json["payer"], crate::chain::hex_id(&t.from));
    assert_eq!(json["recipient"], crate::chain::hex_id(&t.to));
    assert!(json["fee"].is_null());
    assert_eq!(row.payment_id, actual.credit([1; 32], [2; 32], 42).payment_id);
    assert_ne!(row.payment_id, transfer(8).credit([1; 32], [2; 32], 42).payment_id);
    assert_ne!(row.payment_id, actual.credit([3; 32], [2; 32], 42).payment_id);
    assert_ne!(row.payment_id, actual.credit([1; 32], [3; 32], 42).payment_id);
    let cursor = format!("42:{}", row.payment_id);
    assert_eq!(super::page_cursor(Some(&cursor)).unwrap(), Some((42, row.payment_id.as_str())));
    assert!(super::page_cursor(Some("42:0x12")).is_err());
    assert!(super::page_cursor(Some(&format!("{cursor}:extra"))).is_err());
}

#[test]
fn payment_matches_only_one_transfer_in_its_execution() {
    let t = transfer(7);
    let mut remaining = std::collections::BTreeMap::from([(7, t), (8, transfer(8))]);
    let mut payment = Payment {
        payer_account_id: t.from, recipient_account_id: t.to,
        recipient_subject: RecipientSubject::Institution(b"GD018-SFGF0-201206100-2026".to_vec().try_into().unwrap()),
        block_number: 42, amount: 501, fee: 10,
    };
    assert!(super::take_principal(&mut remaining, t.tx, &payment).is_err());
    payment.amount = t.amount;
    assert!(super::take_principal(&mut remaining, 4, &payment).is_err());
    payment.payer_account_id = [8; 32];
    assert!(super::take_principal(&mut remaining, t.tx, &payment).is_err());
    payment.payer_account_id = t.from;
    assert_eq!(super::take_principal(&mut remaining, t.tx, &payment).unwrap(), 7);
    assert_eq!(super::take_principal(&mut remaining, t.tx, &payment).unwrap(), 8);
    assert!(super::take_principal(&mut remaining, t.tx, &payment).is_err());
    assert!(remaining.is_empty());
}

#[test]
fn only_verified_merchant_credits_are_visible() {
    use super::merchant_owner;
    let cid = b"CN220-NATP5-198805200-2026";
    let account = crate::access::personal_pay_account(cid).unwrap();
    assert_eq!(merchant_owner(account, Some(cid.to_vec()), None).unwrap().unwrap().as_bytes(), cid);
    assert!(merchant_owner([0; 32], Some(cid.to_vec()), None).is_err());
    assert!(merchant_owner(account, Some(cid.to_vec()), Some("company".into())).is_err());
    assert_eq!(merchant_owner(account, None, None).unwrap(), None);
    assert_eq!(merchant_owner(account, None, Some("bank".into())).unwrap().as_deref(), Some("bank"));
    assert_eq!(merchant_owner(account, None, Some("company".into())).unwrap().as_deref(), Some("company"));
}

#[test]
fn runtime_metadata_decodes_real_transfer_fields_and_global_event_positions() {
    use codec::{Decode, Encode};
    use subxt::events::{Events, Phase};
    let raw = runtime::Runtime::metadata().encode();
    let metadata = subxt::Metadata::decode(&mut raw.as_slice()).unwrap();
    let pallet = metadata.pallet_by_name("Balances").unwrap();
    let variant = pallet.event_variants().unwrap().iter().find(|v| v.name == "Transfer").unwrap();
    let entry = (Phase::ApplyExtrinsic(3), pallet.index(), variant.index,
        [4u8; 32], [5u8; 32], 500u128, Vec::<[u8; 32]>::new());
    let events = Events::<subxt::PolkadotConfig>::decode_from(vec![entry.clone(), entry].encode(), metadata);
    let mut ids = std::collections::BTreeSet::new();
    for event in events.iter() {
        let event = event.unwrap();
        assert_eq!((event.pallet_name(), event.variant_name()), ("Balances", "Transfer"));
        let Phase::ApplyExtrinsic(tx) = event.phase() else { panic!("缺少交易位置") };
        let t = super::Transfer::decode(event.index(), tx, event.field_bytes()).unwrap();
        assert_eq!(t, transfer(ids.len() as u32));
        assert!(ids.insert(t.credit([1; 32], [2; 32], 42).payment_id));
    }
    assert_eq!(ids.len(), 2);
}

#[test]
fn settlement_credits_only_the_final_merchant_transfer() {
    use codec::Encode;
    // 仅交付最终转账事件，不提供 19:4 调用、用户明细、清算收入或链上费用。
    let raw = ([4u8; 32], [5u8; 32], 700_000u128).encode();
    let paid = super::Transfer::decode(7, 3, &raw).unwrap();
    assert!(super::successful(&std::collections::BTreeMap::from([(3, true)]), paid.tx).unwrap());
    assert!(paid.is_principal());
    assert_eq!(
        super::merchant_owner(paid.to, None, Some("merchant".into()))
            .unwrap()
            .as_deref(),
        Some("merchant")
    );
    let credit = paid.credit([1; 32], [2; 32], 42);
    assert_eq!(credit.amount, "700000");
    assert_eq!(credit.source, "settlement");
    assert!(credit.fee.is_none());
    assert_eq!(
        credit.payment_id,
        paid.credit([1; 32], [2; 32], 42).payment_id
    );
}

#[test]
fn withdrawal_never_credits_a_merchant_or_removes_another_transfer() {
    use codec::Encode;
    let t = transfer(5);
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = std::collections::BTreeMap::from([(5, t), (6, transfer(6))]);
    let raw = (1u128, t.from, t.from, t.to, t.amount, 10u128).encode();
    assert!(super::exclude_withdrawal(&mut rows, &mut seen, t.to, 4, &raw).is_err());
    assert!(super::exclude_withdrawal(&mut rows, &mut seen, t.to, 3, &raw[..60]).is_err());
    super::exclude_withdrawal(&mut rows, &mut seen, t.to, 3, &raw).unwrap();
    assert!(super::exclude_withdrawal(&mut rows, &mut seen, t.to, 3, &raw).is_err());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.get(&5), Some(&t));
}

#[test]
fn same_owner_principal_survives_but_ambiguous_fee_and_withdrawal_do_not() {
    use codec::Encode;
    let cid = "GD018-SFGF0-201206100-2026";
    let from = genesis::accounts::AccountKind::InstitutionClearing { cid_number: cid.as_bytes() }
        .derive(genesis::core_const::CC58_FORMAT);
    let to = genesis::accounts::AccountKind::InstitutionPay { cid_number: cid.as_bytes() }
        .derive(genesis::core_const::CC58_FORMAT);
    let owner = super::merchant_owner(to, None, Some(cid.to_owned())).unwrap().unwrap();
    assert_eq!(owner, cid);
    assert_ne!(from, to);
    assert!(super::verify_credit(cid, &owner, false).is_ok());
    assert!(super::verify_credit(cid, &owner, true).is_err());
    assert!(super::verify_credit("external", &owner, false).is_ok());
    let credit = super::Transfer { from, to, ..transfer(7) };
    let withdrawal = super::Transfer { index: 8, tx: 4, ..credit };
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = std::collections::BTreeMap::from([(7, credit), (8, withdrawal)]);
    let raw = (1u128, from, from, to, credit.amount, 10u128).encode();
    super::exclude_withdrawal(&mut rows, &mut seen, to, 4, &raw).unwrap();
    assert!(super::exclude_withdrawal(&mut rows, &mut seen, to, 4, &raw).is_err());
    assert_eq!(rows.into_values().collect::<Vec<_>>(), vec![credit]);
    // 与独立到账金标共用全块位置，主体相同不能改变编号。
    let row = credit.credit([1; 32], [2; 32], 42);
    assert_eq!(row.payment_id, "0xc2930b98a916e436bea2b7d0e4016c190b57ca9069f5635f1f902714f16d488d");
    assert_eq!(row.amount, "500");
    assert!(row.fee.is_none());
}

#[test]
fn first_page_and_continuation_require_the_same_finality_checks() {
    let hash = crate::chain::hex_id(&[7; 32]);
    let anchor = super::Anchor {
        genesis_hash: crate::chain::hex_id(&[1; 32]), block_hash: hash.clone(), block_height: 30,
    };
    let mut page: super::Page = serde_json::from_str("{}").unwrap();
    assert_eq!(super::page_height(30, &page, None).unwrap(), 30);
    assert!(super::check_anchor(anchor.clone(), 30, &hash).is_ok());
    assert!(super::check_anchor(anchor.clone(), 30, &crate::chain::hex_id(&[8; 32])).is_err());
    assert!(super::check_anchor(anchor, 31, &hash).is_err());
    assert!(super::page_height(30, &page, Some(30)).is_err());
    page.block_height = Some(30);
    page.block_hash = Some(hash);
    assert!(super::page_height(30, &page, None).is_err());
    assert!(super::page_height(29, &page, Some(28)).is_err());
    assert!(super::page_height(31, &page, Some(31)).is_err());
    assert_eq!(super::page_height(31, &page, Some(30)).unwrap(), 30);
    page.block_hash = Some("bad".into());
    assert!(super::page_height(30, &page, Some(29)).is_err());
}

#[test]
#[ignore = "由控制台交付独占的本机 PostgreSQL 19.0 公民付测试现场"]
fn citizenpay_index_rescan_restart_conflict_and_concurrent_writers() {
    use onpsql::db::sql::receipts::{CHECKPOINT_SELECT, LIST_SELECT, RECORD_BLOCK_INSERT_2};
    let work = std::env::var("WORK").unwrap();
    let socket = std::path::Path::new(&work).join("socket");
    assert!(socket.is_absolute() && socket.is_dir());
    let url = format!("host={} user=postgres dbname=onpsql_test_pay", socket.display());
    assert!(onpsql::database_url_targets_local_host_only(&url).unwrap());
    let connect = |init| onpsql::Pool::connect(url.parse().unwrap(), init).unwrap();
    let chain = super::chain::hex_id(&[1; 32]);
    let anchor = |height: u32| super::Anchor {
        block_height: height, genesis_hash: chain.clone(),
        block_hash: super::chain::hex_id(&[height as u8; 32]),
    };
    let item = |index| ("owner".into(), transfer(index).credit([1; 32], [1; 32], 1));
    let db = connect(true);
    let write = |db: &onpsql::Pool, height, rows| db.with_client(|c| super::record_block(c, anchor(height), rows));
    let checkpoint = |db: &onpsql::Pool| db.with_client(|c| {
        let row = c.query_one(CHECKPOINT_SELECT, &[&chain]).unwrap();
        Ok((row.get::<_, i64>(0), row.get::<_, String>(1), row.get::<_, i32>(2)))
    }).unwrap();
    let count = |db: &onpsql::Pool| db.with_client(|c| {
        Ok(c.query(LIST_SELECT, &[&chain, &"owner", &1i64, &None::<i64>, &None::<String>,
            &item(7).1.recipient, &"", &10i64]).unwrap().len())
    }).unwrap();
    assert!(write(&db, 0, vec![]).unwrap());
    assert!(write(&db, 1, vec![item(7)]).unwrap());
    assert_eq!(count(&db), 1);
    drop(db);
    let db = connect(false);
    assert_eq!(checkpoint(&db), (1, anchor(1).block_hash, super::INDEX_VERSION));
    assert!(!write(&db, 1, vec![item(7)]).unwrap());
    assert!(!write(&db, 3, vec![]).unwrap());
    assert!(write(&db, 1, vec![]).is_err());
    let mut wrong = item(7);
    wrong.1.amount = "999".into();
    assert!(write(&db, 1, vec![wrong]).unwrap_err().contains("冲突"));
    let mut fork = anchor(1);
    fork.block_hash = anchor(2).block_hash;
    assert!(db.with_client(|c| super::record_block(c, fork, vec![item(7)])).unwrap_err().contains("冲突"));
    assert_eq!(checkpoint(&db), (1, anchor(1).block_hash, super::INDEX_VERSION));
    // 模拟第五版游标触发从零重扫。冲突前写入的另一条到账也必须回滚。
    db.with_client(|c| {
        c.execute(RECORD_BLOCK_INSERT_2, &[&chain, &1i64, &anchor(1).block_hash, &5i32]).unwrap();
        Ok(())
    }).unwrap();
    assert!(write(&db, 0, vec![]).unwrap());
    let mut changed = item(7);
    changed.1.amount = "501".into();
    assert!(write(&db, 1, vec![item(8), changed]).unwrap_err().contains("冲突"));
    assert_eq!(checkpoint(&db), (0, anchor(0).block_hash, super::INDEX_VERSION));
    assert_eq!(count(&db), 1);
    let other = connect(false);
    let gate = std::sync::Barrier::new(2);
    let run = |pool: &onpsql::Pool| {
        gate.wait();
        write(pool, 1, vec![item(7), item(8)]).unwrap()
    };
    std::thread::scope(|scope| {
        let second = scope.spawn(|| run(&other));
        assert_ne!(run(&db), second.join().unwrap());
    });
    assert_eq!(count(&db), 2);
    assert_eq!(checkpoint(&db), (1, anchor(1).block_hash, super::INDEX_VERSION));
}

#[test]
fn withdrawal_and_fee_fields_match_runtime_metadata() {
    use codec::{Decode, DecodeAll, Encode};
    use subxt::events::{Events, Phase};
    let raw = runtime::Runtime::metadata().encode();
    let metadata = subxt::Metadata::decode(&mut raw.as_slice()).unwrap();
    let t = transfer(1);
    let mut bytes = codec::Compact(3u32).encode();
    // 按实际元数据取得事件编号，夹具不含调用原文或用户流水。
    for (pallet, name, fields) in [
        ("Balances", "Transfer", (t.from, t.to, t.amount).encode()),
        ("Multisig", "TransferExecuted", (9u128, t.from, t.from, t.to, t.amount, 10u128).encode()),
        ("Onchain", "FeePaid", (t.from, 10u128).encode()),
    ] {
        let module = metadata.pallet_by_name(pallet).unwrap();
        let event = module.event_variants().unwrap().iter().find(|v| v.name == name).unwrap();
        bytes.extend((Phase::ApplyExtrinsic(t.tx), module.index(), event.index).encode());
        bytes.extend(fields);
        bytes.extend(Vec::<[u8; 32]>::new().encode());
    }
    let events = Events::<subxt::PolkadotConfig>::decode_from(bytes, metadata);
    let mut iter = events.iter();
    let paid = iter.next().unwrap().unwrap();
    let mut rows = std::collections::BTreeMap::from([(paid.index(),
        super::Transfer::decode(paid.index(), t.tx, paid.field_bytes()).unwrap())]);
    let withdrawal = iter.next().unwrap().unwrap();
    super::exclude_withdrawal(&mut rows, &mut Default::default(), t.to, t.tx, withdrawal.field_bytes()).unwrap();
    assert!(rows.is_empty());
    let fee = iter.next().unwrap().unwrap();
    assert_eq!(<([u8; 32], u128)>::decode_all(&mut fee.field_bytes()).unwrap(), (t.from, 10));
    assert!(iter.next().is_none());
}

#[test]
fn worker_checks_its_address_and_cid_before_validating_business_fields() {
    use codec::Encode;
    use super::Payee;
    assert!(Payee::bound(None).is_err());
    assert!(Payee::bound(Some("")).is_err());
    let person = Payee::bound(Some("CN220-CTZN2-198805200-2026")).unwrap();
    let company = Payee::bound(Some("LN001-NRC0G-944805165-2026")).unwrap();
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../runtime/genesis/gold/account.json"
    )).unwrap();
    for (subject, kind) in [(&person, "PersonalPay"), (&company, "InstitutionPay")] {
        let vector = golden["vectors"].as_array().unwrap().iter().find(|row|
            row["kind"] == kind && row["cid_number"] == subject.cid).unwrap();
        assert_eq!(vector["account_id"], crate::chain::hex_id(&subject.account));
    }
    // 其他主体的零金额异常不影响本主体；指向本主体的错误回执必须被拒绝。
    let mut bad = Payment {
        payer_account_id: [8; 32], recipient_account_id: company.account, amount: 0, fee: 10,
        block_number: 12, recipient_subject: RecipientSubject::Institution(company.cid.as_bytes().to_vec().try_into().unwrap()),
    };
    assert!(!person.accepts(&bad).unwrap());
    assert!(company.accepts(&bad).unwrap());
    assert!(super::receipt([1; 32], 1, bad.clone()).is_err());
    bad.recipient_account_id = person.account;
    assert!(person.accepts(&bad).is_err());
    assert!(company.accepts(&bad).is_err());
    let raw = (7u128, [1u8; 32], [1u8; 32], company.account, 500u128, 10u128).encode();
    let mut rows = std::collections::BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    super::exclude_withdrawal(&mut rows, &mut seen, person.account, 1, &raw).unwrap();
    assert!(seen.is_empty());
    assert!(super::exclude_withdrawal(&mut rows, &mut seen, company.account, 1, &raw).is_err());
}

#[test]
#[ignore = "仅在本轮独占 PostgreSQL 19.0 的主体分库运行"]
fn citizenpay_subject_databases_keep_independent_receipts_and_empty_block_cursors() {
    use onpsql::institution::Application::CitizenPay;
    use nodeon::sql::receipts::{CHECKPOINT_SELECT, LIST_SELECT};
    let work = std::env::var("WORK").unwrap();
    let socket = std::path::Path::new(&work).join("socket");
    assert!(socket.is_absolute() && socket.is_dir());
    let url = format!("host={} user=postgres dbname=onpsql_test_pay", socket.display());
    let owner_ids = ["CN220-CTZN2-198805200-2026", "CN220-NATP5-198805200-2026",
        "LN001-NRC0G-944805165-2026", "GZ018-SFGYR-201206100-2026"];
    let store = onpsql::Store::open(&url).unwrap();
    let pools = owner_ids.map(|id| store.subject(id, CitizenPay).unwrap());
    let genesis = [1; 32];
    let chain = super::chain::hex_id(&genesis);
    let anchor = |height| super::Anchor {
        genesis_hash: chain.clone(), block_height: height,
        block_hash: super::chain::hex_id(&[height as u8; 32]),
    };
    let rows = || owner_ids.iter().enumerate().map(|(i, cid)| {
        let subject = super::Payee::bound(Some(cid)).unwrap();
        let t = super::Transfer { to: subject.account, ..transfer(i as u32 + 1) };
        (cid.to_string(), t.credit(genesis, [1; 32], 1))
    }).collect::<Vec<_>>();
    for (pool, owner) in pools.iter().zip(owner_ids) {
        let mut selected = rows();
        super::retain_owner(&mut selected, owner);
        assert_eq!(selected.len(), 1);
        pool.with_client(|c| {
            assert_eq!(c.query_one("SELECT current_database()", &[]).unwrap().get::<_,String>(0),
                format!("{owner}_citizenpay"));
            assert!(super::record_block(c, anchor(0), vec![])?);
            assert!(super::record_block(c, anchor(1), selected)?);
            Ok(())
        }).unwrap();
    }
    // 第一个主体重放冲突时，第二个主体的空块仍须独立提交。
    assert!(pools[0].with_client(|c| super::record_block(c, anchor(1), vec![])).is_err());
    assert!(pools[1].with_client(|c| super::record_block(c, anchor(2), vec![])).unwrap());
    drop(pools);
    drop(store);
    let reopened = onpsql::Store::open(&url).unwrap();
    for (i, owner) in owner_ids.iter().enumerate() {
        let pool = reopened.existing(owner, CitizenPay).unwrap();
        pool.with_client(|c| {
            let head = c.query_one(CHECKPOINT_SELECT, &[&chain]).unwrap();
            assert_eq!(head.get::<_,i64>(0), if i == 1 { 2 } else { 1 });
            assert_eq!(head.get::<_,i32>(2), super::INDEX_VERSION);
            assert_eq!(c.query_one("SELECT count(*) FROM payreceipt", &[]).unwrap().get::<_,i64>(0), 1);
            for (cid, row) in rows() {
                let found = c.query(LIST_SELECT, &[&chain, &cid, &2i64, &None::<i64>,
                    &None::<String>, &row.recipient, &"", &10i64]).unwrap();
                assert_eq!(found.len(), usize::from(cid == *owner));
                if let Some(actual) = found.first() {
                    assert_eq!(actual.get::<_,String>("payment_id"), row.payment_id);
                }
            }
            Ok(())
        }).unwrap();
    }
}
