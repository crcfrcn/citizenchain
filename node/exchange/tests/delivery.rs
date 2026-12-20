//! 迁入所属业务包的真实协议与签名回归。 / Real protocol and signature regressions migrated with their business owner.
use super::*;
use codec::Encode;
#[cfg(feature = "test-support")]
#[test]
fn endpoint_checks_actual_block_zero_instead_of_trusting_reported_hash() {
    let zero = ChainHeader::new(
        0,
        H256::repeat_byte(1),
        H256::repeat_byte(2),
        H256::zero(),
        Default::default(),
    );
    let mut nonzero = zero.clone();
    nonzero.set_number(1);
    let mut parent = zero.clone();
    parent.set_parent_hash(H256::repeat_byte(3));
    for (block, reported, valid) in [
        (zero.clone(), zero.hash(), true),
        (zero.clone(), H256::repeat_byte(4), false),
        (nonzero.clone(), nonzero.hash(), false),
        (parent.clone(), parent.hash(), false),
    ] {
        testing::with_rpc(
            move |_, method, _| match method {
                "chain_getBlockHash" => Ok(json!(reported)),
                "chain_getHeader" => Ok(json!(block)),
                _ => Err("unexpected RPC".into()),
            },
            || assert_eq!(Endpoint::new("https://isolated").is_ok(), valid),
        );
    }
}

#[test]
fn relay_reads_sdk_justifications_without_custom_json_encoding() {
    let proofs =
        sp_runtime::Justifications::from((crosschain::proof::GRANDPA_ENGINE_ID, vec![1, 2, 3]));
    assert_eq!(
        finality_proof(&serde_json::to_value(proofs).unwrap()).unwrap(),
        Some(vec![1, 2, 3])
    );
    assert_eq!(finality_proof(&Value::Null).unwrap(), None);
    assert!(finality_proof(&json!([["fake", "proof"]])).is_err());
}

#[test]
fn relay_checks_exact_finalized_extrinsic_result_using_runtime_metadata() {
    let metadata: Vec<u8> = runtime::Runtime::metadata().into();
    let events: Vec<frame_system::EventRecord<runtime::RuntimeEvent, H256>> = vec![
        frame_system::EventRecord {
            phase: frame_system::Phase::ApplyExtrinsic(2),
            event: runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicFailed {
                dispatch_error: sp_runtime::DispatchError::Other("test failure"),
                dispatch_info: Default::default(),
            }),
            topics: vec![],
        },
        frame_system::EventRecord {
            phase: frame_system::Phase::ApplyExtrinsic(3),
            event: runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicSuccess {
                dispatch_info: Default::default(),
            }),
            topics: vec![],
        },
    ];
    let encoded = events.encode();
    assert!(decode_dispatch_result(&metadata, &encoded, 3).is_ok());
    assert!(decode_dispatch_result(&metadata, &encoded, 2).is_err());
    assert!(decode_dispatch_result(&metadata, &encoded, 1).is_err());
    let mut trailing = encoded;
    trailing.push(0);
    assert!(decode_dispatch_result(&metadata, &trailing, 3).is_err());
}
fn checkpoint_state() -> ClientState {
    ClientState {
        header: ChainHeader::new(
            0,
            H256::zero(),
            H256::zero(),
            H256::zero(),
            Default::default(),
        ),
        authorities: crosschain::proof::data::authorities(1),
        set_id: 0,
        pending: None,
        rule: genesis::core_const::FinalityRule::Standard,
    }
}
#[test]
fn batch_uses_farthest_proof_instead_of_first_block() {
    let state = checkpoint_state();
    let headers = crosschain::proof::data::headers(&state.header, 1024, H256::repeat_byte(3));
    let mut batch = CheckpointBatch::new(&state);
    for h in &headers {
        assert!(!batch
            .push(
                h.clone(),
                Some(crosschain::proof::data::justification(h, 1, 0).into_inner())
            )
            .unwrap());
    }
    let (selected, proof) = batch.finish().unwrap().unwrap();
    assert_eq!(selected.len(), 1024);
    assert_eq!(
        *crosschain::proof::advance(&state, &selected, &proof)
            .unwrap()
            .header
            .number(),
        1024
    );
}
#[test]
fn batch_stops_at_rotation_and_waits_for_activation_proof() {
    use sp_consensus_grandpa::{ConsensusLog, ScheduledChange};
    use sp_runtime::DigestItem;
    let state = checkpoint_state();
    let mut previous = state.header.clone();
    let mut headers = Vec::new();
    for n in 1..=8 {
        let mut digest = sp_runtime::generic::Digest::default();
        if n == 2 {
            digest.push(DigestItem::Consensus(
                crosschain::proof::GRANDPA_ENGINE_ID,
                ConsensusLog::<u32>::ScheduledChange(ScheduledChange {
                    next_authorities: state.authorities.to_vec(),
                    delay: 3,
                })
                .encode(),
            ));
        }
        let h = ChainHeader::new(
            n,
            H256::zero(),
            H256::repeat_byte(3),
            previous.hash(),
            digest,
        );
        headers.push(h.clone());
        previous = h;
    }
    let mut batch = CheckpointBatch::new(&state);
    for h in &headers[..5] {
        let stop = batch
            .push(
                h.clone(),
                Some(crosschain::proof::data::justification(h, 1, 0).into_inner()),
            )
            .unwrap();
        assert_eq!(stop, *h.number() == 5);
    }
    let (selected, proof) = batch.finish().unwrap().unwrap();
    let next = crosschain::proof::advance(&state, &selected, &proof).unwrap();
    assert_eq!(next.set_id, 1);
    assert!(next.pending.is_none());
    let mut batch = CheckpointBatch::new(&state);
    for h in &headers[..5] {
        batch
            .push(
                h.clone(),
                (*h.number() != 5)
                    .then(|| crosschain::proof::data::justification(h, 1, 0).into_inner()),
            )
            .unwrap();
    }
    let (selected, proof) = batch.finish().unwrap().unwrap();
    let before = crosschain::proof::advance(&state, &selected, &proof).unwrap();
    assert_eq!(*before.header.number(), 4);
    let mut waiting = CheckpointBatch::new(&before);
    assert!(waiting.push(headers[4].clone(), None).unwrap());
    assert!(waiting.finish().unwrap().is_none());
    let mut batch = CheckpointBatch::new(&next);
    for h in &headers[5..] {
        batch
            .push(
                h.clone(),
                Some(crosschain::proof::data::justification(h, 1, 1).into_inner()),
            )
            .unwrap();
    }
    assert_eq!(batch.finish().unwrap().unwrap().0.len(), 3);
}
#[test]
fn batch_rejects_forged_checkpoint_and_noncontiguous_headers() {
    let state = checkpoint_state();
    let headers = crosschain::proof::data::headers(&state.header, 2, H256::repeat_byte(3));
    assert!(CheckpointBatch::new(&state)
        .push(headers[1].clone(), None)
        .is_err());
    let mut batch = CheckpointBatch::new(&state);
    batch.push(headers[0].clone(), Some(vec![0; 10])).unwrap();
    assert!(batch.finish().is_err());
}
#[test]
fn metadata_events_return_exact_packet_and_terminal_refund() {
    let id = crosschain::PacketId {
        source: H256::repeat_byte(7),
        nonce: 42,
    };
    let events: Vec<frame_system::EventRecord<runtime::RuntimeEvent, H256>> = vec![
        frame_system::EventRecord {
            phase: frame_system::Phase::ApplyExtrinsic(3),
            event: runtime::RuntimeEvent::CrossChain(crosschain::Event::Sent {
                id,
                target: H256::repeat_byte(8),
                fee: 10,
            }),
            topics: vec![],
        },
        frame_system::EventRecord {
            phase: frame_system::Phase::ApplyExtrinsic(4),
            event: runtime::RuntimeEvent::CrossChain(crosschain::Event::Settled {
                id,
                refunded: true,
            }),
            topics: vec![],
        },
    ];
    let metadata: Vec<u8> = runtime::Runtime::metadata().into();
    assert_eq!(
        sent_event(&metadata, &events.encode(), 3).unwrap(),
        Some(id)
    );
    assert!(sent_event(&metadata, &events.encode(), 4)
        .unwrap()
        .is_none());
    assert_eq!(
        packet_event(&metadata, &events.encode(), None, "Settled", Some(id)).unwrap(),
        Some((id, Some(true)))
    );
    assert!(packet_event(
        &metadata,
        &events.encode(),
        None,
        "Settled",
        Some(crosschain::PacketId {
            source: id.source,
            nonce: 41
        })
    )
    .unwrap()
    .is_none());
}

#[test]
fn selected_registry_identity_rejects_a_consistent_but_different_chain() {
    let zero = ChainHeader::new(
        0,
        H256::repeat_byte(1),
        H256::repeat_byte(2),
        H256::zero(),
        Default::default(),
    );
    let actual = zero.hash();
    testing::with_rpc(
        move |_, method, _| match method {
            "chain_getBlockHash" => Ok(json!(actual)),
            "chain_getHeader" => Ok(json!(zero)),
            _ => Err("unexpected RPC".into()),
        },
        || {
            assert!(Endpoint::expected("https://isolated", actual).is_ok());
            assert!(Endpoint::expected("https://isolated", H256::repeat_byte(42)).is_err());
        },
    );
}

#[test]
fn registry_rpc_resolution_never_probes_national_endpoints() {
    testing::with_rpc(
        |_, _, _| panic!("resolving registry must not issue RPC"),
        || {
            for entry in cc58::REGISTRY.iter() {
                if let Some(network) = crosschain::RegisteredNetwork::from_entry(entry) {
                    match entry.properties.rpc_url {
                        Some(url) if url.starts_with("https://") => {
                            assert_eq!(registered_rpc(network.genesis).unwrap(), url)
                        }
                        _ => assert!(registered_rpc(network.genesis).is_err()),
                    }
                }
            }
            assert!(registered_rpc(H256::repeat_byte(42)).is_err());
        },
    );
}
