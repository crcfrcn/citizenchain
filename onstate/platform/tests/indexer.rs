// Moved indexer regression tests, mounted beside their original implementation scopes.

macro_rules! indexer_tests {
    (indexer_db) => {
        use onpsql::institution::wallet_index::WALLET_INDEX_KEY;
        // 验证区块记录、索引进度和链锚点一起提交或回滚。 / Verify that block records, indexing progress, and the chain anchor are committed or rolled back together.

        use super::*;
        #[test]
        #[ignore = "由控制台交付本机 onstate_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn block_rows_progress_and_chain_anchor_commit_or_roll_back_together() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let record = |block, index| TxRecordInsert {
                block_number: block,
                extrinsic_index: Some(0),
                event_index: index,
                tx_type: "transfer",
                sender_account_id: None,
                recipient_account_id: None,
                amount_fen: 1,
                fee_fen: None,
                block_timestamp: None,
            };
            sandbox
                .db
                .with_client(|conn| {
                    ensure_indexer_chain(conn, "genesis-a")?;
                    insert_block_records(
                        conn,
                        1,
                        "genesis-a",
                        "block-1",
                        "genesis-a",
                        &[record(1, 0)],
                    )?;
                    insert_block_records(
                        conn,
                        1,
                        "genesis-a",
                        "block-1",
                        "genesis-a",
                        &[record(1, 0)],
                    )?;
                    assert!(insert_block_records(
                        conn,
                        2,
                        "genesis-a",
                        "block-2",
                        "block-1",
                        &[record(2, 0), record(2, 0)]
                    )
                    .is_err());
                    assert!(insert_block_records(conn, 3, "genesis-a", "block-3", "block-1", &[]).is_err());
                    assert!(insert_block_records(conn, 2, "genesis-b", "block-2", "block-1", &[]).is_err());
                    assert!(
                        insert_block_records(conn, 2, "genesis-a", "block-2", "wrong-parent", &[]).is_err()
                    );
                    assert_eq!(read_last_indexed_block(conn)?, 1);
                    assert_eq!(
                        conn.query_one("SELECT COUNT(*) FROM \"transaction\"", &[])
                            .unwrap()
                            .get::<_, i64>(0),
                        1
                    );
                    let anchor = conn
                        .query_one(
                            "SELECT block_hash,block_number FROM projection WHERE projection_key=$1",
                            &[&WALLET_INDEX_KEY],
                        )
                        .unwrap();
                    assert_eq!(anchor.get::<_, String>(0), "block-1");
                    assert_eq!(anchor.get::<_, Option<i64>>(1), Some(1));
                    assert!(ensure_indexer_chain(conn, "genesis-b").is_err());
                    conn.execute(
                        "DELETE FROM projection WHERE projection_key=$1",
                        &[&WALLET_INDEX_KEY],
                    )
                    .unwrap();
                    assert!(ensure_indexer_chain(conn, "genesis-a").is_err());
                    assert!(query_tx_records(
                        conn,
                        "genesis-a",
                        &format!("0x{}", "11".repeat(32)),
                        None,
                        None,
                        10
                    )
                    .is_err());
                    Ok(())
                })
                .unwrap();
        }
    };

    (indexer_event_parser) => {
        // 按当前Runtime真实事件字段类型构造索引回归，保留原业务断言。 / Construct index regression testing according to the current Runtime real event field type, and retain the original business assertions.
        use super::*;
        use codec::{Decode, Encode};

        /// 索引器必须解码当前 Runtime 的真实元数据与 EventRecord，禁止仅伪造字段名测试。 / The indexer must decode the real metadata and EventRecord of the current Runtime, and it is forbidden to forge only the field name test.
        fn runtime_event(
            pallet: &str,
            variant: &str,
            fields: impl Encode,
        ) -> subxt::events::Events<PolkadotConfig> {
            let bytes = runtime::Runtime::metadata().encode();
            let metadata = subxt::Metadata::decode(&mut bytes.as_slice()).unwrap();
            let module = metadata.pallet_by_name(pallet).unwrap();
            let event = module
                .event_variants()
                .unwrap()
                .iter()
                .find(|event| event.name == variant)
                .unwrap();
            let mut encoded = vec![module.index(), event.index];
            encoded.extend(fields.encode());
            let event = runtime::RuntimeEvent::decode(&mut encoded.as_slice()).unwrap();
            let record = (
                Phase::ApplyExtrinsic(3),
                event,
                Vec::<subxt::utils::H256>::new(),
            );
            subxt::events::Events::decode_from(vec![record].encode(), metadata)
        }

        #[test]
        fn personal_transfer_projects_the_funding_account_and_execution_fee() {
            let funding = [0x22u8; 32];
            let beneficiary = [0x11u8; 32];
            let events = runtime_event(
                "Personal", "TransferExecuted",
                (1u128 << 127, funding, beneficiary, 123u128, 2u128),
            );
            let rows = parse_block_events(&events, 7, None).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].tx_type, "proposal_transfer");
            assert_eq!(rows[0].sender_account_id, Some(account_id_text(&funding)));
            assert_eq!(rows[0].recipient_account_id, Some(account_id_text(&beneficiary)));
            assert_eq!(rows[0].amount_fen, 123);
            assert_eq!(rows[0].fee_fen, Some(2));
        }

        #[test]
        fn runtime_issuance_and_personal_events_project_real_fields() {
            let account = [0x11u8; 32];
            let other = [0x22u8; 32];
            for (events, kind, recipient) in [
                (
                    runtime_event(
                        "FullnodeIssue",
                        "FullnodeIssuanceIssued",
                        (7u32, other, account, 123u128),
                    ),
                    "block_reward",
                    account,
                ),
                (
                    runtime_event(
                        "PrbBankIssue",
                        "ProvincialBankInterestMinted",
                        (2026u32, account, 123u128),
                    ),
                    "bank_interest",
                    account,
                ),
                (
                    runtime_event(
                        "CitizenIssue",
                        "CertificationRewardIssued",
                        (
                            account,
                            format!(
                                "CN000-CTZN{}-100000000-2026",
                                genesis::cid::number::checksum_char_m1("CN000CTZN1000000002026", true)
                            )
                            .into_bytes(),
                            123u128,
                        ),
                    ),
                    "lightnode_reward",
                    account,
                ),
                (
                    runtime_event(
                        "Multisig",
                        "TransferExecuted",
                        (1u128, other, other, account, 123u128, 2u128),
                    ),
                    "proposal_transfer",
                    account,
                ),
                (
                    runtime_event(
                        "Personal",
                        "PersonalCreated",
                        (1u128, account, other, 3u32, 2u32, 123u128, 2u128),
                    ),
                    "institution_multisig_create",
                    account,
                ),
                (
                    runtime_event(
                        "Personal",
                        "PersonalClosed",
                        (1u128, other, account, 3u32, 2u32, 123u128, 2u128),
                    ),
                    "institution_multisig_close",
                    account,
                ),
            ] {
                let records = parse_block_events(&events, 7, Some(1_700_000_000_000)).unwrap();
                assert_eq!(records.len(), 1);
                let record = &records[0];
                assert_eq!(record.tx_type, kind);
                assert_eq!(
                    record.recipient_account_id.as_deref(),
                    Some(account_id_text(&recipient).as_str())
                );
                assert_eq!(record.amount_fen, 123);
                assert_eq!(record.extrinsic_index, Some(3));
                assert_eq!(record.event_index, 0);
            }
        }

        #[test]
        fn empty_event_vectors_and_invalid_count_prefixes_follow_scale_decode() {
            let metadata =
                subxt::Metadata::decode(&mut runtime::Runtime::metadata().encode().as_slice()).unwrap();
            for bytes in [Vec::new(), vec![0u8]] {
                let events = subxt::events::Events::decode_from(bytes, metadata.clone());
                assert!(parse_block_events(&events, 7, None).unwrap().is_empty());
                assert_eq!(
                    collect_entity_projection_cids(&events).unwrap(),
                    (Vec::<String>::new(), Vec::<String>::new())
                );
            }
            for bytes in [vec![1u8], vec![2u8], vec![3u8], vec![0xffu8, 0xffu8]] {
                let events = subxt::events::Events::decode_from(bytes, metadata.clone());
                assert!(
                    matches!(parse_block_events(&events, 7, None), Err(error) if error.starts_with("decode event count failed:"))
                );
                assert!(
                    matches!(collect_entity_projection_cids(&events), Err(error) if error.starts_with("decode event count failed:"))
                );
            }
        }

        #[test]
        fn overflow_corrupt_and_truncated_events_stop_the_batch() {
            let events = runtime_event(
                "PrbBankIssue",
                "ProvincialBankInterestMinted",
                (2026u32, [0x11u8; 32], i64::MAX as u128 + 1),
            );
            assert!(parse_block_events(&events, 7, None).is_err());
            let metadata =
                subxt::Metadata::decode(&mut runtime::Runtime::metadata().encode().as_slice()).unwrap();
            for bytes in [vec![4u8], vec![4u8, 0u8, 0u8], vec![0xffu8], vec![0u8, 1u8]] {
                let corrupt = subxt::events::Events::decode_from(bytes, metadata.clone());
                assert!(parse_block_events(&corrupt, 7, None).is_err());
                assert!(collect_entity_projection_cids(&corrupt).is_err());
            }
            let unknown = runtime_event(
                "PrbBankIssue",
                "ProvincialBankYearSettled",
                (2026u32, 43u32, 123u128),
            );
            assert!(parse_block_events(&unknown, 7, None).unwrap().is_empty());
            assert!(parse_block_events(&unknown, 7, Some(u64::MAX)).is_err());
        }

        #[test]
        fn private_entity_events_refresh_the_real_institution_after_runtime_rename() {
            let cid = b"GZ018-SFGYR-201206100-2026".to_vec();
            let events = runtime_event(
                "PrivateEntity",
                "InstitutionCreated",
                (cid.clone(), [0x11u8; 32], 2u32, 0u128, 0u128),
            );
            let (persons, institutions) = collect_entity_projection_cids(&events).unwrap();
            assert!(persons.is_empty());
            assert_eq!(institutions, vec![String::from_utf8(cid).unwrap()]);
        }
    };
}
