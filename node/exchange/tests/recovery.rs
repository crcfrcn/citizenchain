//! 使用真实SDK签名与Runtime事件编码验证日志、恢复和精准调度；RPC仅为隔离传输边界。 / Real SDK signatures and runtime events exercise journaling, recovery and targeted scheduling through an isolated RPC boundary.
use super::*;
use crate::chain::testing;
use sp_core::Pair;
use std::sync::atomic::AtomicU64;

static NEXT: AtomicU64 = AtomicU64::new(1);
struct Fixture {
    root: PathBuf,
    genesis: H256,
    zero: crosschain::proof::ChainHeader,
    one: crosschain::proof::ChainHeader,
    request: Prepared,
    encoded: String,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
impl Fixture {
    fn new(swap: bool) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "citizenchain-crosschain-journal-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let zero = crosschain::proof::ChainHeader::new(
            0,
            H256::from_low_u64_be(id),
            H256::repeat_byte(7),
            H256::zero(),
            Default::default(),
        );
        let genesis = zero.hash();
        let one = crosschain::proof::ChainHeader::new(
            1,
            H256::repeat_byte(8),
            H256::repeat_byte(9),
            genesis,
            Default::default(),
        );
        let pair = sp_core::sr25519::Pair::from_seed(&[71; 32]);
        let account = H256::from(pair.public().0);
        let call = if swap {
            runtime::RuntimeCall::AssetConversion(
                runtime::pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                    path: vec![
                        Box::new(runtime::configs::ExchangeAsset::Native),
                        Box::new(runtime::configs::ExchangeAsset::WithId(7)),
                    ],
                    amount_in: 1000,
                    amount_out_min: 1,
                    send_to: AccountId32::new(pair.public().0),
                    keep_alive: true,
                },
            )
        } else {
            runtime::RuntimeCall::CrossChain(crosschain::Call::send {
                destination: H256::repeat_byte(2),
                asset_origin: genesis,
                recipient: AccountId32::new([3; 32]),
                amount: 1000,
                expires_at: 100_000,
            })
        };
        let m = runtime::Transaction::build_signing_material_from_call(call.clone(), genesis, 0, 1, 1);
        let request = Prepared {
            genesis,
            account,
            nonce: 0,
            spec_version: 1,
            transaction_version: 1,
            call_hex: format!("0x{}", hex::encode(call.encode())),
            review: review(&call).unwrap(),
            payload_hex: format!("0x{}", hex::encode(&m.payload)),
            signing_message: format!(
                "0x{}",
                hex::encode(m.signing_message(account.as_fixed_bytes()))
            ),
            fee: if swap { "0" } else { "10" }.into(),
            pq_registered: false,
        };
        let signature = runtime::Transaction::sign_material_with_pair(&m, &pair);
        let encoded = assemble(&request, &format!("0x{}", hex::encode(signature.0))).unwrap();
        Self {
            root,
            genesis,
            zero,
            one,
            request,
            encoded,
        }
    }
    fn service(&self) -> Arc<Service> {
        Service::new(self.root.join("journal.json"), self.genesis).unwrap()
    }
}
fn events(success: bool) -> String {
    let event = if success {
        runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicSuccess {
            dispatch_info: Default::default(),
        })
    } else {
        runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicFailed {
            dispatch_error: sp_runtime::DispatchError::Other("isolated failure"),
            dispatch_info: Default::default(),
        })
    };
    let records: Vec<frame_system::EventRecord<runtime::RuntimeEvent, H256>> =
        vec![frame_system::EventRecord {
            phase: frame_system::Phase::ApplyExtrinsic(0),
            event,
            topics: vec![],
        }];
    format!("0x{}", hex::encode(records.encode()))
}

#[test]
fn exact_signed_bytes_are_durable_before_broadcast_and_deduplicated() {
    let f = Fixture::new(false);
    let service = f.service();
    let hash = service.track(&f.request, &f.encoded, 0).unwrap();
    let disk: Journal = serde_json::from_slice(&std::fs::read(&service.path).unwrap()).unwrap();
    assert_eq!(disk.jobs.len(), 1);
    assert_eq!(
        disk.jobs.values().next().unwrap().pending.encoded,
        f.encoded
    );
    assert_eq!(service.track(&f.request, &f.encoded, 0).unwrap(), hash);
    assert_eq!(service.existing(&f.request).unwrap(), Some(hash));
    assert_eq!(service.journal.lock().unwrap().jobs.len(), 1);
    assert!(service
        .track(&f.request, &(f.encoded.clone() + "00"), 0)
        .is_err());
    service.stop();
}

#[test]
fn persistence_failure_rejects_handoff_without_broadcast() {
    let f = Fixture::new(false);
    let service = f.service();
    std::fs::create_dir(&service.path).unwrap();
    testing::with_rpc(
        |_, _, _| panic!("handoff must not broadcast"),
        || {
            assert!(service.track(&f.request, &f.encoded, 0).is_err());
            assert!(service.journal.lock().unwrap().jobs.is_empty());
        },
    );
    service.stop();
}

#[test]
fn direct_submission_recovers_original_finalized_hash_after_reply_is_lost() {
    let f = Fixture::new(false);
    let genesis = f.genesis;
    let zero = f.zero.clone();
    let one = f.one.clone();
    let head = one.hash();
    let hash = signed_hash(&f.encoded).unwrap();
    let metadata = format!("0x{}", hex::encode(Vec::<u8>::from(runtime::Runtime::metadata())));
    let original = f.encoded.clone();
    let endpoint = Endpoint { url: "https://isolated-0".into(), genesis };
    testing::with_rpc(
        move |_, method, params| match method {
            "author_submitExtrinsic" => {
                assert_eq!(params[0], json!(original));
                Err("isolated transport closed after accepting the transaction".into())
            }
            "chain_getFinalizedHead" | "chain_getBlockHash" => Ok(json!(head)),
            "chain_getHeader" => Ok(json!(if params[0] == json!(genesis) { zero.clone() } else { one.clone() })),
            "chain_getBlock" => Ok(json!({"block":{"extrinsics":[original]}})),
            "state_getMetadata" => Ok(json!(metadata)),
            "state_getStorage" => Ok(json!(events(true))),
            _ => panic!("unexpected RPC {method}"),
        },
        || {
            let receipt = endpoint.submit_encoded(&f.encoded, 0).unwrap();
            assert_eq!(receipt["txHash"], json!(hash));
            assert_eq!(receipt["finalizedBlock"], json!(head));
            assert_eq!(endpoint.recover_recent(&f.encoded, 1).unwrap(), Some(receipt));
        },
    );
}

#[test]
fn explicit_pool_rejection_ends_the_original_job_without_resigning() {
    let f = Fixture::new(false);
    let service = f.service();
    let hash = service.track(&f.request, &f.encoded, 0).unwrap();
    service.journal.lock().unwrap().jobs.values_mut().next().unwrap().pending.next_submit = 0;
    let genesis = f.genesis;
    let zero = f.zero.clone();
    let original = f.encoded.clone();
    testing::with_rpc(
        move |_, method, params| match method {
            "chain_getBlockHash" | "chain_getFinalizedHead" => Ok(json!(genesis)),
            "chain_getHeader" => Ok(json!(zero)),
            "author_submitExtrinsic" => {
                assert_eq!(params[0], json!(original));
                Err(format!("RPC 返回错误: {}", json!({
                    "code": 1010, "message": "Invalid Transaction", "data": "Transaction is outdated"
                })))
            }
            _ => panic!("unexpected RPC {method}"),
        },
        || service.tick(),
    );
    let result = service.result(&hash).unwrap().unwrap();
    assert_eq!(result["state"], "failed");
    assert_eq!(result["txHash"], hash);
    assert!(result["error"].as_str().unwrap().contains("Transaction is outdated"));
    service.stop();
}

#[test]
fn restart_replays_only_the_original_bytes_and_transient_rpc_failure_stays_pending() {
    let f = Fixture::new(false);
    let first = f.service();
    first.track(&f.request, &f.encoded, 0).unwrap();
    first.stop();
    drop(first);
    let service = f.service();
    service
        .journal
        .lock()
        .unwrap()
        .jobs
        .values_mut()
        .next()
        .unwrap()
        .pending
        .next_submit = 0;
    let zero = f.zero.clone();
    let genesis = f.genesis;
    let expected_url = service.local_url.clone();
    let expected = f.encoded.clone();
    let observed = Arc::new(Mutex::new(Vec::new()));
    let out = observed.clone();
    let path = service.path.clone();
    testing::with_rpc(
        move |url, method, params| {
            assert_eq!(url, expected_url);
            match method {
                "chain_getBlockHash" => Ok(json!(genesis)),
                "chain_getHeader" => Ok(json!(zero)),
                "chain_getFinalizedHead" => Ok(json!(genesis)),
                "author_submitExtrinsic" => {
                    assert_eq!(params[0].as_str(), Some(expected.as_str()));
                    let disk: Journal =
                        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                    assert_eq!(disk.jobs.values().next().unwrap().pending.encoded, expected);
                    out.lock()
                        .unwrap()
                        .push(params[0].as_str().unwrap().to_string());
                    Err("isolated transport timeout after submission".into())
                }
                _ => panic!("unexpected method {method}"),
            }
        },
        || service.tick(),
    );
    assert_eq!(observed.lock().unwrap().as_slice(), [f.encoded.clone()]);
    let state = service.journal.lock().unwrap();
    let job = state.jobs.values().next().unwrap();
    assert!(job.outcome.is_none());
    assert!(job
        .last_error
        .as_ref()
        .unwrap()
        .contains("transport timeout"));
    assert_eq!(job.request.nonce, 0);
    drop(state);
    service.stop();
}

fn confirmed_case(success: bool, broken_metadata: bool) {
    let f = Fixture::new(true);
    let service = f.service();
    let hash = service.track(&f.request, &f.encoded, 0).unwrap();
    let zero = f.zero.clone();
    let one = f.one.clone();
    let genesis = f.genesis;
    let head = one.hash();
    let encoded = f.encoded.clone();
    let expected_url = service.local_url.clone();
    let metadata: Vec<u8> = runtime::Runtime::metadata().into();
    let events = events(success);
    let methods = Arc::new(Mutex::new(Vec::new()));
    let calls = methods.clone();
    testing::with_rpc(
        move |url, method, params| {
            assert_eq!(
                url, expected_url,
                "swap must not contact an issuer or recipient network"
            );
            calls.lock().unwrap().push(method.to_string());
            match method {
                "chain_getBlockHash" => Ok(json!(if params[0].as_u64() == Some(0) {
                    genesis
                } else {
                    head
                })),
                "chain_getHeader" => Ok(json!(if params[0] == json!(genesis) {
                    zero.clone()
                } else {
                    one.clone()
                })),
                "chain_getFinalizedHead" => Ok(json!(head)),
                "chain_getBlock" => Ok(json!({"block":{"extrinsics":[encoded]}})),
                "state_getMetadata" => {
                    if broken_metadata {
                        Err("isolated metadata unavailable".into())
                    } else {
                        Ok(json!(format!("0x{}", hex::encode(&metadata))))
                    }
                }
                "state_getStorage" => {
                    assert_eq!(
                        params[0],
                        json!(format!(
                            "0x{}",
                            hex::encode(crosschain::proof::storage_key(b"System", b"Events"))
                        ))
                    );
                    Ok(json!(events))
                }
                _ => panic!("unexpected swap method {method}"),
            }
        },
        || service.tick(),
    );
    let state = service.journal.lock().unwrap();
    let job = state.jobs.values().next().unwrap();
    assert!(state.protocols.is_empty());
    if broken_metadata {
        assert!(job.outcome.is_none());
        assert!(job.last_error.as_ref().unwrap().contains("metadata"));
    } else {
        assert_eq!(job.outcome.as_ref().unwrap().success, success);
        assert!(!job.outcome.as_ref().unwrap().refunded);
    }
    drop(state);
    assert!(!methods
        .lock()
        .unwrap()
        .iter()
        .any(|m| m == "author_submitExtrinsic"));
    if !broken_metadata {
        assert_eq!(
            service.result(&hash).unwrap().unwrap()["state"],
            if success { "finalized" } else { "failed" }
        );
    }
    service.stop();
}
#[test]
fn same_wallet_swap_waits_for_final_receipt_without_transfer_delivery() {
    confirmed_case(true, false);
}
#[test]
fn source_execution_failure_is_terminal_without_fabricated_refund() {
    confirmed_case(false, false);
}
#[test]
fn missing_metadata_is_not_misreported_as_execution_failure() {
    confirmed_case(true, true);
}

#[test]
fn journal_wrong_genesis_or_modified_transaction_hash_fails_closed() {
    let f = Fixture::new(false);
    let service = f.service();
    service.track(&f.request, &f.encoded, 0).unwrap();
    service.stop();
    drop(service);
    assert!(Service::new(f.root.join("journal.json"), H256::repeat_byte(99)).is_err());
    let path = f.root.join("journal.json");
    let mut state: Journal = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    state.jobs.values_mut().next().unwrap().pending.hash = format!("{:#x}", H256::repeat_byte(9));
    std::fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    assert!(Service::new(path, f.genesis).is_err());
}

#[test]
fn stop_guard_closes_even_a_never_polled_worker() {
    let f = Fixture::new(false);
    let service = f.service();
    let future = service.clone().run();
    drop(future);
    assert!(service.is_stopped());
    assert!(Service::get(f.genesis).is_err());
}

#[test]
fn precise_routes_only_include_source_destination_and_required_issuer() {
    let a = H256::repeat_byte(1);
    let b = H256::repeat_byte(2);
    let c = H256::repeat_byte(3);
    assert_eq!(
        crate::transfer::tasks::route_pairs(a, b, a),
        vec![(b, a), (a, b)]
    );
    let third = crate::transfer::tasks::route_pairs(a, b, c);
    assert_eq!(third, vec![(b, a), (c, a), (a, c), (b, c), (c, b)]);
    assert!(third
        .iter()
        .all(|(x, y)| [a, b, c].contains(x) && [a, b, c].contains(y)));
    assert!(crate::transfer::tasks::route_pairs(a, a, a).is_empty());
}

#[test]
fn proof_worker_rejects_all_user_money_calls() {
    let f = Fixture::new(true);
    let call = decode_request(&f.request).unwrap();
    assert!(protocol_slot(f.genesis, &call).is_err());
    let f = Fixture::new(false);
    let call = decode_request(&f.request).unwrap();
    assert!(protocol_slot(f.genesis, &call).is_err());
}

#[test]
fn cold_session_cannot_replace_the_prepared_nonce_or_payload() {
    let f = Fixture::new(false);
    let hash = format!(
        "0x{}",
        hex::encode(sp_crypto_hashing::sha2_256(
            &hex_bytes(&f.request.payload_hex).unwrap()
        ))
    );
    assert!(validate_cold_context(&f.request, f.request.nonce, &hash).is_ok());
    assert!(validate_cold_context(&f.request, f.request.nonce + 1, &hash).is_err());
    assert!(validate_cold_context(
        &f.request,
        f.request.nonce,
        &format!("0x{}", hex::encode([0u8; 32]))
    )
    .is_err());
}

#[test]
fn sparse_finality_proofs_advance_across_bounded_header_rounds() {
    use std::cell::{Cell, RefCell};
    let f = Fixture::new(false);
    let service = f.service();
    let state = crosschain::proof::ClientState {
        header: f.zero.clone(),
        authorities: crosschain::proof::data::authorities(1),
        set_id: 0,
        pending: None,
        rule: genesis::core_const::FinalityRule::Standard,
    };
    let headers = crosschain::proof::data::headers(&state.header, 96, H256::repeat_byte(4));
    let tip = headers.last().unwrap().hash();
    let reads = std::rc::Rc::new(Cell::new(0usize));
    let submitted = std::rc::Rc::new(RefCell::new(Vec::new()));
    let source = Endpoint {
        url: "https://sparse-source".into(),
        genesis: f.genesis,
    };
    let target = Endpoint {
        url: "https://sparse-target".into(),
        genesis: H256::repeat_byte(5),
    };
    let rpc_source = source.clone();
    let rpc_target = target.clone();
    let rpc_state = state.clone();
    let one = f.one.clone();
    let rpc_reads = reads.clone();
    let rpc_submitted = submitted.clone();
    testing::with_rpc(
        move |url, method, params| {
            if url == rpc_source.url {
                return Ok(match method {
                    "chain_getFinalizedHead" => json!(tip),
                    "chain_getBlockHash" => {
                        json!(headers[params[0].as_u64().unwrap() as usize - 1].hash())
                    }
                    "chain_getHeader" => {
                        let h: H256 = serde_json::from_value(params[0].clone()).unwrap();
                        rpc_reads.set(rpc_reads.get() + 1);
                        json!(headers.iter().find(|v| v.hash() == h).unwrap())
                    }
                    "chain_getBlock" => {
                        let h: H256 = serde_json::from_value(params[0].clone()).unwrap();
                        let just = (h == tip).then(|| {
                            sp_runtime::Justifications::from((
                                crosschain::proof::GRANDPA_ENGINE_ID,
                                crosschain::proof::data::justification(
                                    headers.last().unwrap(),
                                    1,
                                    0,
                                )
                                .into_inner(),
                            ))
                        });
                        json!({"justifications":just})
                    }
                    "state_getReadProof" => json!({"proof":[]}),
                    _ => return Err(format!("unexpected source RPC {method}")),
                });
            }
            assert_eq!(url, rpc_target.url);
            Ok(match method {
                "chain_getFinalizedHead" => json!(one.hash()),
                "chain_getHeader" => json!(one),
                "state_getStorage" => json!(format!("0x{}", hex::encode(rpc_state.encode()))),
                "author_submitExtrinsic" => {
                    let raw = params[0].as_str().unwrap();
                    let ext = runtime::UncheckedExtrinsic::decode_all(
                        &mut hex_bytes(raw).unwrap().as_slice(),
                    )
                    .unwrap();
                    if let runtime::RuntimeCall::CrossChain(crosschain::Call::submit_headers {
                        headers,
                        ..
                    }) = ext.0.function
                    {
                        rpc_submitted.borrow_mut().push(headers.len());
                    } else {
                        panic!("expected headers only")
                    };
                    json!(signed_hash(raw).unwrap())
                }
                _ => return Err(format!("unexpected target RPC {method}")),
            })
        },
        || {
            for round in 0..3 {
                reads.set(0);
                let result = with_step(service.clone(), || {
                    crate::transfer::delivery::sync(&source, &target)
                });
                if round < 2 {
                    assert_eq!(result.unwrap(), state.header.hash());
                } else {
                    assert!(result.unwrap_err().contains("等待证明交易最终确认"));
                }
                assert!(reads.get() <= 33, "one round must not refetch old headers");
            }
            assert_eq!(*submitted.borrow(), vec![96]);
        },
    );
    service.stop();
}

#[test]
fn finalized_source_expiry_fails_an_unexecuted_send_without_claiming_a_refund() {
    let f = Fixture::new(false);
    let service = f.service();
    let hash = service.track(&f.request, &f.encoded, 0).unwrap();
    let zero = f.zero.clone();
    let one = f.one.clone();
    let genesis = f.genesis;
    let head = one.hash();
    let expected_url = service.local_url.clone();
    testing::with_rpc(
        move |url, method, params| {
            assert_eq!(
                url, expected_url,
                "unexecuted send must not contact another chain"
            );
            Ok(match method {
                "chain_getBlockHash" => json!(if params[0].as_u64() == Some(0) {
                    genesis
                } else {
                    head
                }),
                "chain_getHeader" => json!(if params[0] == json!(genesis) {
                    zero.clone()
                } else {
                    one.clone()
                }),
                "chain_getFinalizedHead" => json!(head),
                "chain_getBlock" => json!({"block":{"extrinsics":[]}}),
                "state_getStorage" => {
                    if params[0]
                        == json!(format!(
                            "0x{}",
                            hex::encode(crosschain::proof::storage_key(b"Timestamp", b"Now"))
                        ))
                    {
                        json!(format!("0x{}", hex::encode(100_000u64.encode())))
                    } else {
                        Value::Null
                    }
                }
                "state_getRuntimeVersion" => json!({"specVersion":1,"transactionVersion":1}),
                _ => panic!("expired unexecuted send must not broadcast: {method}"),
            })
        },
        || service.tick(),
    );
    let result = service.result(&hash).unwrap().unwrap();
    assert_eq!(result["state"], "failed");
    assert_eq!(result["refunded"], false);
    assert!(result["error"]
        .as_str()
        .unwrap()
        .contains("未在已核对区块执行"));
    service.stop();
}
