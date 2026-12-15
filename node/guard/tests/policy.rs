//! 以真实metadata和交易事件验证固定费用及受保护账户政策。 / Verify fixed fees and protected account policies with real metadata and transaction events.

use super::*;

use crate::guard::runtime_policy::check_block;
use crate::guard::runtime_policy::check_max_rate;
use crate::guard::runtime_policy::check_rate_value;
use crate::guard::runtime_policy::decode_events;
use crate::guard::runtime_policy::offchain_fee;
use crate::guard::runtime_policy::OFFCHAIN_MAX_RATE_UNITS;
use frame_system::EventRecord;
use runtime::RuntimeEvent;
use sp_core::{sr25519, Pair as _};
use sp_runtime::AccountId32;

fn local_metadata() -> Vec<u8> {
    let raw=runtime::Runtime::metadata_at_version(16).expect("V16 metadata exists").to_vec();
    let mut metadata=nodeclient::codec::decode_runtime_metadata(&raw).unwrap();
    let RuntimeMetadata::V16(meta)=&mut metadata else {panic!("V16");};
    meta.pallets.retain(|p|p.name!="Utility");
    for pallet in &mut meta.pallets {pallet.constants.retain(|c|c.name!="TransferFeeTiming");}
    RuntimeMetadataPrefixed(frame_metadata::META_RESERVED,metadata).encode()
}

fn unit_code_updated_metadata() -> Vec<u8> {
    let metadata = local_metadata();
    let mut input = metadata.as_slice();
    let mut prefixed = RuntimeMetadataPrefixed::decode(&mut input).expect("metadata decodes");
    assert!(input.is_empty());
    let (types, event_type) = match &mut prefixed.1 {
        RuntimeMetadata::V14(meta) => (
            &mut meta.types,
            meta.pallets
                .iter()
                .find(|pallet| pallet.name == "System")
                .unwrap()
                .event
                .as_ref()
                .unwrap()
                .ty
                .id,
        ),
        RuntimeMetadata::V15(meta) => (
            &mut meta.types,
            meta.pallets
                .iter()
                .find(|pallet| pallet.name == "System")
                .unwrap()
                .event
                .as_ref()
                .unwrap()
                .ty
                .id,
        ),
        RuntimeMetadata::V16(meta) => (
            &mut meta.types,
            meta.pallets
                .iter()
                .find(|pallet| pallet.name == "System")
                .unwrap()
                .event
                .as_ref()
                .unwrap()
                .ty
                .id,
        ),
        _ => panic!("unsupported metadata version"),
    };
    let event = types
        .types
        .iter_mut()
        .find(|entry| entry.id == event_type)
        .expect("System event type exists");
    let scale_info::TypeDef::Variant(variants) = &mut event.ty.type_def else {
        panic!("System events are variants");
    };
    let code_updated = variants
        .variants
        .iter_mut()
        .find(|variant| variant.name == "CodeUpdated")
        .expect("CodeUpdated exists");
    assert_eq!(code_updated.fields.len(), 1);
    code_updated.fields.clear();
    prefixed.encode()
}

fn signed_transfer(amount: u128, remark: &[u8]) -> (Vec<sp_runtime::OpaqueExtrinsic>, AccountId32) {
    let pair = sr25519::Pair::from_seed(&[7u8; 32]);
    let payer_account_id = runtime::transaction::account_id_from_public(pair.public());
    let call = RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
        beneficiary_account_id: AccountId32::new([8u8; 32]),
        amount,
        remark: remark.to_vec().try_into().expect("remark fits"),
    });
    let xt =
        runtime::transaction::build_signed_extrinsic_local(call, sp_core::H256::repeat_byte(1), 0, &pair);
    (vec![xt.into()], payer_account_id)
}

#[test]
fn node_fixed_fee_values_are_exact() {
    assert_eq!(primitives::fee_policy::calculate_onchain_fee(1), 10);
    assert_eq!(primitives::fee_policy::calculate_onchain_fee(50_000), 50);
    assert_eq!(primitives::fee_policy::FLAT_FEE, 100);
    assert_eq!(primitives::fee_policy::OFFCHAIN_MIN_FEE, 1);
    assert_eq!(offchain_fee(50_000, OFFCHAIN_MAX_RATE_UNITS), 50);
}

#[test]
fn ordinary_remark_fee_and_historical_blocks_use_the_parent_metadata() {
    for legacy in [false, true] {
        let mut metadata = nodeclient::codec::decode_runtime_metadata(&local_metadata()).unwrap();
        let RuntimeMetadata::V16(meta) = &mut metadata else {
            panic!("V16 required")
        };
        if legacy {
            meta.pallets
                .iter_mut()
                .find(|p| p.name == "Onchain")
                .unwrap()
                .constants
                .iter_mut()
                .find(|c| c.name == "FLAT_FEE")
                .unwrap()
                .name = "VoteFlatFee".into();
        }
        let metadata = RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode();
        for remark in [
            vec![],
            b"a".to_vec(),
            "中".as_bytes().to_vec(),
            b" ".to_vec(),
            b"\n".to_vec(),
            vec![b'a'; 99],
        ] {
            let (body, payer) = signed_transfer(50_000, &remark);
            let expected = 50
                + if !legacy && !remark.is_empty() {
                    primitives::fee_policy::FLAT_FEE
                } else {
                    0
                };
            for actual in [expected - 1, expected, expected + 1] {
                let events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![EventRecord {
                    phase: Phase::ApplyExtrinsic(0),
                    topics: vec![],
                    event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
                        account_id: payer.clone(),
                        fee: actual,
                    }),
                }];
                let key = storage_key::events();
                assert_eq!(
                    check_block(&body, |at| (at == key).then(|| events.encode()), &metadata)
                        .is_ok(),
                    actual == expected
                );
                if actual == expected {
                    for (account_id, fee) in [
                        (payer.clone(), expected),
                        (payer.clone(), expected + 1),
                        (AccountId32::new([0x99; 32]), expected),
                    ] {
                        let extra = EventRecord {
                            phase: Phase::ApplyExtrinsic(0),
                            topics: vec![],
                            event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
                                account_id,
                                fee,
                            }),
                        };
                        let mut duplicated = vec![events[0].clone(), extra];
                        for _ in 0..2 {
                            assert!(check_block(
                                &body,
                                |at| (at == key).then(|| duplicated.encode()),
                                &metadata,
                            )
                            .is_err());
                            duplicated.reverse();
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn voting_keeps_legal_business_execution_fee_events() {
    let internal = RuntimeCall::InternalVote(internalvote::Call::cast {
        proposal_id: 7,
        ticket_claim: internalvote::InternalVoteTicketClaim::InstitutionRole(
            b"LR".to_vec().try_into().unwrap(),
        ),
        approve: true,
    });
    for execution_fee in [50, 150] {
        let call = internal.clone();
        let pair = sr25519::Pair::from_seed(&[7; 32]);
        let payer = runtime::transaction::account_id_from_public(pair.public());
        let body = vec![runtime::transaction::build_signed_extrinsic_local(
            call,
            sp_core::H256::repeat_byte(1),
            0,
            &pair,
        )
        .into()];
        let mut events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = [
            (payer, primitives::fee_policy::FLAT_FEE),
            (AccountId32::new([0x99; 32]), execution_fee),
        ]
        .into_iter()
        .map(|(account_id, fee)| EventRecord {
            phase: Phase::ApplyExtrinsic(0),
            topics: vec![],
            event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { account_id, fee }),
        })
        .collect();
        let key = storage_key::events();
        let metadata = local_metadata();
        for _ in 0..2 {
            assert!(
                check_block(&body, |at| (at == key).then(|| events.encode()), &metadata).is_ok()
            );
            events.reverse();
        }
    }
}

#[test]
fn personal_minimum_fee_keeps_retry_execution_fees_separate() {
    let pair = sr25519::Pair::from_seed(&[7; 32]);
    let payer = runtime::transaction::account_id_from_public(pair.public());
    let funding = AccountId32::new([0x99; 32]);
    let fee = primitives::fee_policy::ONCHAIN_MIN_FEE;
    let key = storage_key::events();
    let metadata = local_metadata();
    let RuntimeMetadata::V16(schema) = nodeclient::codec::decode_runtime_metadata(&metadata).unwrap()
    else { panic!("V16") };
    let pallet = schema.pallets.iter().find(|pallet| pallet.name == "Personal").unwrap();
    let event_type = schema.types.resolve(pallet.event.as_ref().unwrap().ty.id).unwrap();
    let scale_info::TypeDef::Variant(events) = &event_type.type_def else { panic!("事件枚举") };
    let transfer_index = events.variants.iter().find(|event| event.name == "TransferExecuted").unwrap().index;
    let encoded = (pallet.index, transfer_index, 1u128 << 127, funding.clone(), payer.clone(), 15_000u128, 15u128).encode();
    let settled = RuntimeEvent::decode(&mut encoded.as_slice()).unwrap();


    // SCALE 编号、审阅字节及布尔值与当前 Runtime 元数据一致。 / SCALE indices, review bytes and booleans match current runtime metadata.
    for (call_index, review, can_settle) in [
        (4, &[4, 2, 0][..], false),
        (4, &[4, 2, 1][..], false),
        (6, &[4, 2][..], true),
    ] {
        let mut encoded = vec![7, call_index];
        encoded.extend((1u128 << 127).encode());
        encoded.extend_from_slice(review);
        let call = RuntimeCall::decode(&mut encoded.as_slice()).unwrap();
        let body = vec![runtime::transaction::build_signed_extrinsic_local(
            call, sp_core::H256::repeat_byte(1), 0, &pair,
        ).into()];
        let check = |charges: &[(AccountId32, u128)], settled_transfer: bool| {
            let mut events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = charges.iter()
                .map(|(account_id, fee)| EventRecord {
                    phase: Phase::ApplyExtrinsic(0),
                    topics: vec![],
                    event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
                        account_id: account_id.clone(), fee: *fee,
                    }),
                }).collect();
            if settled_transfer {
                events.push(EventRecord {
                    phase: Phase::ApplyExtrinsic(0),
                    topics: vec![],
                    event: settled.clone(),
                });
            }
            check_block(&body, |at| (at == key).then(|| events.encode()), &metadata)
        };
        assert!(check(&[(payer.clone(), fee)], false).is_ok());
        assert!(check(&[(payer.clone(), primitives::fee_policy::FLAT_FEE)], false).is_err());
        assert!(check(&[(funding.clone(), fee)], false).is_err());
        assert_eq!(check(&[(payer.clone(), fee), (funding.clone(), 15)], true).is_ok(), can_settle);
        assert!(check(&[(payer.clone(), fee), (funding.clone(), 15)], false).is_err());
        assert!(check(&[(payer.clone(), fee)], true).is_err());
        assert!(check(&[(payer.clone(), fee), (funding.clone(), 16)], true).is_err());
        assert!(check(&[(funding.clone(), 15), (payer.clone(), fee)], true).is_err());
    }
}

#[test]
fn shared_fee_metadata_rejects_wrong_values_missing_duplicate_and_policy_rollback() {
    let mut metadata = nodeclient::codec::decode_runtime_metadata(&local_metadata()).unwrap();
    assert_eq!(remark_fee_enabled(&metadata, None).unwrap(), true);
    assert_eq!(remark_fee_enabled(&metadata, Some(true)).unwrap(), true);
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        panic!("V16 required")
    };
    let constants = &mut meta
        .pallets
        .iter_mut()
        .find(|p| p.name == "Onchain")
        .unwrap()
        .constants;
    let index = constants.iter().position(|c| c.name == "FLAT_FEE").unwrap();
    constants[index].name = "VoteFlatFee".into();
    assert_eq!(remark_fee_enabled(&metadata, Some(false)).unwrap(), false);
    assert!(remark_fee_enabled(&metadata, Some(true)).is_err());
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        unreachable!()
    };
    let constants = &mut meta
        .pallets
        .iter_mut()
        .find(|p| p.name == "Onchain")
        .unwrap()
        .constants;
    constants[index].name = "FLAT_FEE".into();
    constants[index].value = 99u128.encode();
    assert!(remark_fee_enabled(&metadata, None).is_err());
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        unreachable!()
    };
    let constants = &mut meta
        .pallets
        .iter_mut()
        .find(|p| p.name == "Onchain")
        .unwrap()
        .constants;
    constants[index].value = primitives::fee_policy::FLAT_FEE.encode();
    let mut duplicate = constants[index].clone();
    duplicate.name = "VoteFlatFee".into();
    constants.push(duplicate);
    assert!(remark_fee_enabled(&metadata, None).is_err());
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        unreachable!()
    };
    let constants = &mut meta
        .pallets
        .iter_mut()
        .find(|p| p.name == "Onchain")
        .unwrap()
        .constants;
    constants.pop();
    constants.remove(index);
    assert!(remark_fee_enabled(&metadata, None).is_err());
}

#[test]
fn rates_above_zero_point_one_percent_are_rejected() {
    assert!(check_rate_value(0).is_ok());
    assert!(check_rate_value(10).is_ok());
    assert!(check_rate_value(11).is_err());
    assert!(check_max_rate(Some(11u32.encode())).is_err());
}

#[test]
fn actual_onchain_fee_event_must_match_fixed_formula() {
    let (body, payer_account_id) = signed_transfer(50_000, b"fee-test");
    let metadata = local_metadata();
    let good_events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![EventRecord {
        phase: Phase::ApplyExtrinsic(0),
        event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
            account_id: payer_account_id.clone(),
            fee: 150,
        }),
        topics: Vec::new(),
    }];
    let events_key = crate::guard::runtime_policy::storage_key::events();
    assert!(check_block(
        &body,
        |key| { (key == events_key.as_slice()).then(|| good_events.encode()) },
        &metadata
    )
    .is_ok());

    let bad_events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![EventRecord {
        phase: Phase::ApplyExtrinsic(0),
        event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
            account_id: payer_account_id,
            fee: 49,
        }),
        topics: Vec::new(),
    }];
    assert!(check_block(
        &body,
        |key| { (key == events_key.as_slice()).then(|| bad_events.encode()) },
        &metadata
    )
    .is_err());
}

#[test]
fn actual_offchain_settlement_uses_recipient_rate_and_one_fen_minimum() {
    let bank: Vec<u8> = b"ZS001-PRB08-233384677-2026".to_vec();
    let metadata = local_metadata();
    let events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![EventRecord {
        phase: Phase::ApplyExtrinsic(0),
        event: RuntimeEvent::Offchain(offchain::pallet::Event::PaymentSettled {
            tx_id: sp_core::H256::repeat_byte(4),
            payer_account_id: AccountId32::new([5u8; 32]),
            payer_bank_cid: b"GD001-PRB0T-239565809-2026".to_vec().try_into().unwrap(),
            recipient_account_id: AccountId32::new([7u8; 32]),
            recipient_bank_cid: bank.clone().try_into().unwrap(),
            transfer_amount: 1,
            fee_amount: 1,
        }),
        topics: Vec::new(),
    }];
    let events_key = crate::guard::runtime_policy::storage_key::events();
    let rate_key = crate::guard::runtime_policy::storage_key::rate(&bank);
    assert!(check_block(
        &[],
        |key| {
            if key == events_key.as_slice() {
                Some(events.encode())
            } else if key == rate_key.as_slice() {
                Some(10u32.encode())
            } else {
                None
            }
        },
        &metadata
    )
    .is_ok());

    let wrong_events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![EventRecord {
        phase: Phase::ApplyExtrinsic(0),
        event: RuntimeEvent::Offchain(offchain::pallet::Event::PaymentSettled {
            tx_id: sp_core::H256::repeat_byte(4),
            payer_account_id: AccountId32::new([5u8; 32]),
            payer_bank_cid: b"GD001-PRB0T-239565809-2026".to_vec().try_into().unwrap(),
            recipient_account_id: AccountId32::new([7u8; 32]),
            recipient_bank_cid: bank.try_into().unwrap(),
            transfer_amount: 1,
            fee_amount: 2,
        }),
        topics: Vec::new(),
    }];
    assert!(check_block(
        &[],
        |key| {
            if key == events_key.as_slice() {
                Some(wrong_events.encode())
            } else if key == rate_key.as_slice() {
                Some(10u32.encode())
            } else {
                None
            }
        },
        &metadata
    )
    .is_err());
}

#[test]
fn upgrade_block_events_use_parent_runtime_schema_without_skipping_fee_checks() {
    let metadata = local_metadata();
    let old_metadata = unit_code_updated_metadata();
    let (body, payer) = signed_transfer(50_000, b"fee-test");
    let events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![
        EventRecord {
            phase: Phase::ApplyExtrinsic(0),
            event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
                account_id: payer,
                fee: 150,
            }),
            topics: Vec::new(),
        },
        EventRecord {
            phase: Phase::ApplyExtrinsic(1),
            event: RuntimeEvent::System(frame_system::Event::CodeUpdated {
                hash: sp_core::H256::repeat_byte(0xA5),
            }),
            topics: Vec::new(),
        },
    ];
    let mut old_encoding = events.encode();
    let hash = [0xA5; 32];
    let offset = old_encoding
        .windows(hash.len())
        .position(|window| window == hash)
        .expect("CodeUpdated hash appears exactly once");
    old_encoding.drain(offset..offset + hash.len());
    let events_key = crate::guard::runtime_policy::storage_key::events();
    let old_read = |key: &[u8]| (key == events_key.as_slice()).then(|| old_encoding.clone());
    assert_eq!(decode_events(&old_read, &old_metadata).unwrap().len(), 1);
    assert!(decode_events(&old_read, &metadata).is_err());
    assert!(check_block(&body, old_read, &old_metadata).is_ok());

    let mut wrong = events.clone();
    wrong[0].event = RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
        account_id: AccountId32::new([0; 32]),
        fee: 49,
    });
    let mut wrong_old_encoding = wrong.encode();
    let offset = wrong_old_encoding
        .windows(hash.len())
        .position(|window| window == hash)
        .expect("CodeUpdated hash appears exactly once");
    wrong_old_encoding.drain(offset..offset + hash.len());
    assert!(check_block(
        &body,
        |key| (key == events_key.as_slice()).then(|| wrong_old_encoding.clone()),
        &old_metadata,
    )
    .is_err());

    let new_encoding = events.encode();
    assert_eq!(
        decode_events(
            &|key| (key == events_key.as_slice()).then(|| new_encoding.clone()),
            &metadata,
        )
        .unwrap()
        .len(),
        1
    );
    let truncated = &old_encoding[..old_encoding.len() - 1];
    assert!(decode_events(
        &|key| (key == events_key.as_slice()).then(|| truncated.to_vec()),
        &old_metadata,
    )
    .is_err());
    let mut trailing = old_encoding;
    trailing.push(0);
    assert!(decode_events(
        &|key| (key == events_key.as_slice()).then(|| trailing.clone()),
        &old_metadata,
    )
    .is_err());
}

#[test]
fn both_ml_proofs_keep_the_actual_fixed_transfer_fee_guard() {
    let child = [9; 32];
    let payer = AccountId32::new(runtime::transaction::mldsa::account_id(
        &runtime::transaction::mldsa::public_key(&child),
    ));
    let metadata = local_metadata();
    for first in [true, false] {
        let call = RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
            beneficiary_account_id: AccountId32::new([8; 32]),
            amount: 50_000,
            remark: Vec::new().try_into().unwrap(),
        });
        let xt = runtime::transaction::build_pq_signed_extrinsic(
            call,
            sp_core::H256::repeat_byte(1),
            0,
            runtime::VERSION.spec_version,
            runtime::VERSION.transaction_version,
            &child,
            first,
        );
        let events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![EventRecord {
            phase: Phase::ApplyExtrinsic(0),
            topics: vec![],
            event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
                account_id: payer.clone(),
                fee: 50,
            }),
        }];
        let key = storage_key::events();
        let body = vec![xt.into()];
        let result = check_block(&body, |at| (at == key).then(|| events.encode()), &metadata);
        assert!(result.is_ok(), "{result:?}");
        assert!(check_block(
            &body,
            |at| (at == key)
                .then(|| Vec::<EventRecord<RuntimeEvent, sp_core::H256>>::new().encode()),
            &metadata
        )
        .is_err());
    }
}

fn legacy_metadata() -> [Vec<u8>; 2] {
    use frame_metadata::{v14, v15};
    use scale_info::meta_type;
    type Legacy = sp_runtime::generic::UncheckedExtrinsic<
        runtime::TransactionAddress,
        RuntimeCall,
        runtime::Signature,
        runtime::TxExtension,
    >;
    // 旧Runtime的地址/签名合同与现行V5构造器的()/Proof不同，必须独立声明。 / The address/signature contract of the old Runtime is different from the ()/Proof of the current V5 constructor and must be declared independently.
    let pallets = vec![
        v14::PalletMetadata {
            name: "System",
            storage: Some(v14::PalletStorageMetadata {
                prefix: "System",
                entries: vec![v14::StorageEntryMetadata {
                    name: "Events",
                    modifier: v14::StorageEntryModifier::Default,
                    ty: v14::StorageEntryType::Plain(meta_type::<
                        Vec<EventRecord<RuntimeEvent, sp_core::H256>>,
                    >()),
                    default: vec![0],
                    docs: vec![],
                }],
            }),
            calls: None,
            event: None,
            constants: vec![],
            error: None,
            index: 0,
        },
        v14::PalletMetadata {
            name: "OnchainTransaction",
            storage: None,
            calls: Some(v14::PalletCallMetadata {
                ty: meta_type::<onchain::pallet::Call<runtime::Runtime>>(),
            }),
            event: Some(v14::PalletEventMetadata {
                ty: meta_type::<onchain::pallet::Event<runtime::Runtime>>(),
            }),
            constants: vec![v14::PalletConstantMetadata {
                name: "VoteFlatFee",
                ty: meta_type::<u128>(),
                value: primitives::fee_policy::FLAT_FEE.encode(),
                docs: vec![],
            }],
            error: None,
            index: 4,
        },
    ];
    let extensions: Vec<_> =
        <runtime::TxExtension as sp_runtime::traits::TransactionExtension<RuntimeCall>>::metadata()
            .into_iter()
            .map(|ext| v14::SignedExtensionMetadata {
                identifier: ext.identifier,
                ty: ext.ty,
                additional_signed: ext.implicit,
            })
            .collect();
    let mut old14 = v14::RuntimeMetadataV14::new(
        pallets.clone(),
        v14::ExtrinsicMetadata {
            ty: meta_type::<Legacy>(),
            version: 4,
            signed_extensions: extensions.clone(),
        },
        meta_type::<runtime::Runtime>(),
    );
    let mut old15 = v15::RuntimeMetadataV15::new(
        pallets
            .into_iter()
            .map(|p| v15::PalletMetadata {
                name: p.name,
                storage: p.storage,
                calls: p.calls,
                event: p.event,
                constants: p.constants,
                error: p.error,
                index: p.index,
                docs: vec![],
            })
            .collect(),
        v15::ExtrinsicMetadata {
            version: 4,
            address_ty: meta_type::<runtime::TransactionAddress>(),
            call_ty: meta_type::<RuntimeCall>(),
            signature_ty: meta_type::<runtime::Signature>(),
            extra_ty: meta_type::<runtime::TxExtension>(),
            signed_extensions: extensions
                .into_iter()
                .map(|ext| v15::SignedExtensionMetadata {
                    identifier: ext.identifier,
                    ty: ext.ty,
                    additional_signed: ext.additional_signed,
                })
                .collect(),
        },
        meta_type::<runtime::Runtime>(),
        vec![],
        v15::OuterEnums {
            call_enum_ty: meta_type::<RuntimeCall>(),
            event_enum_ty: meta_type::<RuntimeEvent>(),
            error_enum_ty: meta_type::<runtime::RuntimeError>(),
        },
        v15::CustomMetadata {
            map: BTreeMap::new(),
        },
    );
    for types in [&mut old14.types, &mut old15.types] {
        for ty in &mut types.types {
            if matches!(
                ty.ty.path.segments.last().map(String::as_str),
                Some("RuntimeCall" | "RuntimeEvent")
            ) {
                if let scale_info::TypeDef::Variant(variants) = &mut ty.ty.type_def {
                    for variant in &mut variants.variants {
                        if variant.name == "Onchain" {
                            variant.name = "OnchainTransaction".into();
                        }
                        if variant.name == "Offchain" {
                            variant.name = "OffchainTransaction".into();
                        }
                    }
                }
            }
        }
    }
    [
        RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, RuntimeMetadata::V14(old14))
            .encode(),
        RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, RuntimeMetadata::V15(old15))
            .encode(),
    ]
}

#[test]
fn historical_v4_uses_parent_metadata_and_keeps_every_fee_constraint() {
    let pair = sr25519::Pair::from_seed(&[7; 32]);
    let payer = runtime::transaction::account_id_from_public(pair.public());
    let call = RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
        beneficiary_account_id: AccountId32::new([8; 32]),
        amount: 50_000,
        remark: b"historical-v4".to_vec().try_into().unwrap(),
    });
    let material = runtime::transaction::build_signing_material_from_call(
        call,
        sp_core::H256::repeat_byte(1),
        0,
        3,
        2,
    );
    let signature = runtime::transaction::sign_material_with_pair(&material, &pair);
    let call_bytes = material.call.encode();
    let legacy = sp_runtime::generic::UncheckedExtrinsic::<
        runtime::TransactionAddress,
        RuntimeCall,
        runtime::Signature,
        runtime::TxExtension,
    >::new_signed(
        material.call,
        sp_runtime::MultiAddress::Id(payer.clone()),
        signature.into(),
        material.tx_ext,
    );
    let opaque = sp_runtime::OpaqueExtrinsic::try_from_encoded_extrinsic(&legacy.encode()).unwrap();
    assert_eq!(opaque.inner()[0], 0x84);
    // 合成旧Runtime的不同pallet索引，证明不能借用当前Rust枚举解释历史字节。 / Synthesize the different pallet indexes of the old Runtime to prove that the current Rust enumeration cannot be borrowed to explain the historical bytes.
    let mut raw = opaque.inner().to_vec();
    let call_offset = raw.len() - call_bytes.len();
    assert_eq!(&raw[call_offset..], call_bytes);
    assert_eq!(raw[call_offset], 4);
    raw[call_offset] = 254;
    let opaque = sp_runtime::OpaqueExtrinsic::from_blob(raw);
    assert!(UncheckedExtrinsic::decode_unprefixed(opaque.inner()).is_err());
    let timestamp: UncheckedExtrinsic = sp_runtime::generic::UncheckedExtrinsic::new_bare(
        RuntimeCall::Timestamp(pallet_timestamp::Call::set { now: 1 }),
    )
    .into();
    let body = vec![timestamp.into(), opaque];
    let key = storage_key::events();
    for metadata in legacy_metadata() {
        let mut prefixed = RuntimeMetadataPrefixed::decode(&mut metadata.as_slice()).unwrap();
        let types = match &mut prefixed.1 {
            RuntimeMetadata::V14(meta) => {
                meta.extrinsic.version = 4;
                meta.pallets
                    .iter_mut()
                    .find(|pallet| pallet.name == "OnchainTransaction")
                    .unwrap()
                    .index = 254;
                &mut meta.types
            }
            RuntimeMetadata::V15(meta) => {
                meta.extrinsic.version = 4;
                meta.pallets
                    .iter_mut()
                    .find(|pallet| pallet.name == "OnchainTransaction")
                    .unwrap()
                    .index = 254;
                &mut meta.types
            }
            _ => panic!("legacy metadata required"),
        };
        for ty in &mut types.types {
            if matches!(
                ty.ty.path.segments.last().map(String::as_str),
                Some("RuntimeCall" | "RuntimeEvent")
            ) {
                let scale_info::TypeDef::Variant(variants) = &mut ty.ty.type_def else {
                    panic!("outer enum required")
                };
                variants
                    .variants
                    .iter_mut()
                    .find(|variant| variant.name == "OnchainTransaction")
                    .unwrap()
                    .index = 254;
            }
        }
        let metadata = prefixed.encode();
        let event = |account_id, fee, index| {
            let mut encoded = vec![EventRecord {
                phase: Phase::ApplyExtrinsic(index),
                topics: Vec::<sp_core::H256>::new(),
                event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { account_id, fee }),
            }]
            .encode();
            assert_eq!(encoded[6], 4);
            encoded[6] = 254;
            encoded
        };
        let good = event(payer.clone(), 50, 1);
        check_block(&body, |at| (at == key).then(|| good.clone()), &metadata)
            .expect("历史V4须按父schema验证费用");
        for wrong in [
            event(payer.clone(), 49, 1),
            event(AccountId32::new([0; 32]), 50, 1),
            event(payer.clone(), 50, 0),
            Vec::<EventRecord<RuntimeEvent, sp_core::H256>>::new().encode(),
        ] {
            assert!(
                check_block(&body, |at| (at == key).then(|| wrong.clone()), &metadata).is_err()
            );
        }
    }
}

#[test]
fn transaction_envelopes_and_metadata_fail_closed() {
    let metadata = local_metadata();
    let (body, _) = signed_transfer(50_000, b"fee-test");
    let raw = body[0].inner();
    assert_eq!(&raw[..2], &[0x45, 1]);
    assert!(decode_body(&body, &metadata).is_ok());
    let mut trailing = raw.to_vec();
    trailing.push(0);
    let mut unknown_extension = raw.to_vec();
    unknown_extension[1] = 255;
    let mut bad_format = raw.to_vec();
    bad_format[0] = 0x46;
    let mut bad_kind = raw.to_vec();
    bad_kind[0] = 0xc5;
    for invalid in [
        Vec::new(),
        raw[..1].to_vec(),
        raw[..raw.len() - 1].to_vec(),
        trailing,
        unknown_extension,
        bad_format,
        bad_kind,
    ] {
        assert!(decode_body(
            &[sp_runtime::OpaqueExtrinsic::from_blob(invalid)],
            &metadata
        )
        .is_err());
    }
    let mut trailing_metadata = metadata.clone();
    trailing_metadata.push(0);
    for invalid in [
        Vec::new(),
        metadata[..metadata.len() - 1].to_vec(),
        trailing_metadata,
    ] {
        assert!(decode_body(&body, &invalid).is_err());
    }
    let mut prefixed = RuntimeMetadataPrefixed::decode(&mut metadata.as_slice()).unwrap();
    let RuntimeMetadata::V16(meta) = &mut prefixed.1 else {
        panic!("V16 required")
    };
    meta.extrinsic
        .transaction_extensions_by_version
        .insert(1, vec![codec::Compact(u32::MAX)]);
    assert!(decode_body(&body, &prefixed.encode()).is_err());
}

#[test]
fn protected_call_cannot_omit_payer_or_use_undeclared_authentication() {
    let metadata = local_metadata();
    let call = RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
        beneficiary_account_id: AccountId32::new([8; 32]),
        amount: 50_000,
        remark: Vec::new().try_into().unwrap(),
    });
    let bare: UncheckedExtrinsic = sp_runtime::generic::UncheckedExtrinsic::new_bare(call).into();
    assert!(decode_body(&[bare.into()], &metadata).is_err());
    let (body, _) = signed_transfer(50_000, b"fee-test");
    let mut prefixed = RuntimeMetadataPrefixed::decode(&mut metadata.as_slice()).unwrap();
    let RuntimeMetadata::V16(meta) = &mut prefixed.1 else {
        panic!("V16 required")
    };
    let auth = meta
        .extrinsic
        .transaction_extensions
        .iter_mut()
        .find(|ext| ext.identifier == "AccountAuth")
        .unwrap();
    auth.identifier = "UnknownAuth".into();
    assert!(decode_body(&body, &prefixed.encode()).is_err());
    let mut legacy = runtime::Runtime::metadata();
    let RuntimeMetadata::V14(meta) = &mut legacy.1 else {
        panic!("V14 required")
    };
    meta.types.types[meta.extrinsic.ty.id as usize]
        .ty
        .type_params
        .retain(|param| param.name != "Call");
    assert!(decode_body(&body, &legacy.encode()).is_err());
}

#[test]
fn duplicate_current_and_historical_fee_pallets_are_rejected() {
    let mut metadata = nodeclient::codec::decode_runtime_metadata(&local_metadata()).unwrap();
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        panic!("V16 required")
    };
    let mut duplicate = meta
        .pallets
        .iter()
        .find(|p| p.name == "Onchain")
        .unwrap()
        .clone();
    duplicate.name = "OnchainTransaction".into();
    meta.pallets.push(duplicate);
    assert!(remark_fee_enabled(&metadata, None).is_err());
}

#[test]
fn historical_settlement_uses_only_metadata_storage_prefix_and_keeps_rate_limits() {
    let mut metadata = nodeclient::codec::decode_runtime_metadata(&local_metadata()).unwrap();
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        panic!("V16 required")
    };
    let pallet = meta
        .pallets
        .iter_mut()
        .find(|p| p.name == "Offchain")
        .unwrap();
    pallet.name = "OffchainTransaction".into();
    pallet.storage.as_mut().unwrap().prefix = "OffchainTransaction".into();
    let metadata = RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode();
    let cid = b"fixture-bank";
    let old = storage_key::rate_in(b"OffchainTransaction", cid);
    assert_eq!(settlement_rate_key(&metadata, cid).unwrap(), old);
    assert_ne!(old, storage_key::rate(cid));
    let state = BTreeMap::from([(old.clone(), 11u32.encode())]);
    assert!(check_imported_state(state.iter()).is_err());
    assert!(
        check_transition(&BTreeMap::from([(old, Some(11u32.encode()))]), |k| state
            .get(k)
            .cloned())
        .is_err()
    );
}


#[test]
fn execution_fees_follow_real_official_batch_results_and_reject_tampered_fee() {
    use sp_runtime::{BuildStorage,traits::Dispatchable};
    for (atomic,all_failed) in [(false,false),(true,false),(false,true)] {
        let storage=runtime::RuntimeGenesisConfig::default().build_storage().unwrap();
        sp_io::TestExternalities::new(storage).execute_with(|| {
            let pair=sr25519::Pair::from_seed(&[77;32]);
            let payer=runtime::transaction::account_id_from_public(pair.public());
            let recipient=AccountId32::new([201;32]); let absent=AccountId32::new([202;32]);
            runtime::System::set_block_number(1);
            runtime::Balances::force_set_balance(runtime::RuntimeOrigin::root(),payer.clone().into(),50_000).unwrap();
            runtime::Balances::force_set_balance(runtime::RuntimeOrigin::root(),recipient.clone().into(),111).unwrap();
            runtime::System::reset_events();runtime::System::note_finished_initialize();
            let make=|to,amount|RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark{beneficiary_account_id:to,amount,remark:Default::default()});
            let calls=if all_failed {vec![make(absent.clone(),1),make(absent,1)]} else {vec![make(recipient.clone(),100),make(absent,1),make(recipient,10_500)]};
            let encoded=(27u8,if atomic {2u8}else{4u8},calls).encode();
            let call=RuntimeCall::decode(&mut encoded.as_slice()).unwrap();
            let body:Vec<sp_runtime::OpaqueExtrinsic>=vec![runtime::transaction::build_signed_extrinsic_local(call.clone(),sp_core::H256::repeat_byte(1),0,&pair).into()];
            let info=Default::default();
            let result=call.dispatch(runtime::RuntimeOrigin::signed(payer));
            runtime::System::note_applied_extrinsic(&result,info);
            let metadata=runtime::Runtime::metadata_at_version(16).unwrap();
            let raw=runtime::System::events().encode();
            check_block(&body,|key|(key==storage_key::events()).then(||raw.clone()),metadata.as_slice()).unwrap();
            let result=transfer_outcome(&body[0],&raw,metadata.as_slice(),0).unwrap();
            assert_eq!(result.fees,if all_failed {vec![0,0]} else if atomic {vec![0,0,0]}else{vec![10,0,11]});
            assert_eq!(result.state,if all_failed {"failed"} else if atomic {"rolled_back"}else{"partial"});
            if !atomic && !all_failed {
                let mut changed=runtime::System::events();
                for event in &mut changed {if let RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid{fee,..})=&mut event.event {*fee+=1;break;}}
                assert!(check_block(&body,|key|(key==storage_key::events()).then(||changed.encode()),metadata.as_slice()).is_err());
            }
        });
    }
}

/// 使用真实V5签名及父metadata，兑换不得额外产生转账扣费。 / Real V5 signatures and parent metadata must show no extra transfer charge for exchanges.
#[test]
fn exchange_guard_accepts_same_wallet_and_rejects_extra_transfer_fee() {
    let pair = sr25519::Pair::from_seed(&[7; 32]);
    let payer = runtime::transaction::account_id_from_public(pair.public());
    let call = |to| {
        RuntimeCall::AssetConversion(
            runtime::pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![
                    Box::new(runtime::configs::ExchangeAsset::Native),
                    Box::new(runtime::configs::ExchangeAsset::WithId(42)),
                ],
                amount_in: 10_000,
                amount_out_min: 1,
                send_to: to,
                keep_alive: true,
            },
        )
    };
    let metadata = local_metadata();
    let body = vec![runtime::transaction::build_signed_extrinsic_local(
        call(payer.clone()),
        sp_core::H256::repeat_byte(1),
        0,
        &pair,
    )
    .into()];
    assert!(check_block(&body, |_| None, &metadata).is_ok());
    for fee in [0, 10, 100] {
        let events: Vec<EventRecord<RuntimeEvent, sp_core::H256>> = vec![EventRecord {
            phase: Phase::ApplyExtrinsic(0),
            topics: vec![],
            event: RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
                account_id: payer.clone(),
                fee,
            }),
        }];
        assert!(check_block(
            &body,
            |key| (key == storage_key::events()).then(|| events.encode()),
            &metadata
        )
        .is_err());
    }
    let forged = vec![runtime::transaction::build_signed_extrinsic_local(
        call(AccountId32::new([8; 32])),
        sp_core::H256::repeat_byte(1),
        0,
        &pair,
    )
    .into()];
    assert!(check_block(&forged, |_| None, &metadata).is_err());
}

#[test]
fn exchange_guard_checks_indices_and_upstream_fee_constants() {
    use crate::guard::runtime_policy::check_exchange_metadata;
    let raw = local_metadata();
    assert!(check_exchange_metadata(&raw).is_ok());
    for (constant, bytes) in [
        ("LPFee", 3_000u32.encode()),
        ("PoolSetupFee", 1u128.encode()),
        ("LiquidityWithdrawalFee", 1u32.encode()),
    ] {
        let mut metadata = nodeclient::codec::decode_runtime_metadata(&raw).unwrap();
        let RuntimeMetadata::V16(meta) = &mut metadata else {
            panic!("V16");
        };
        let p = meta
            .pallets
            .iter_mut()
            .find(|p| p.name == "AssetConversion")
            .unwrap();
        p.constants
            .iter_mut()
            .find(|c| c.name == constant)
            .unwrap()
            .value = bytes;
        assert!(check_exchange_metadata(
            &RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode()
        )
        .is_err());
    }
    let mut metadata = nodeclient::codec::decode_runtime_metadata(&raw).unwrap();
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        panic!("V16");
    };
    meta.pallets
        .iter_mut()
        .find(|p| p.name == "AssetConversion")
        .unwrap()
        .index = 38;
    assert!(check_exchange_metadata(
        &RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode()
    )
    .is_err());
    let mut metadata = nodeclient::codec::decode_runtime_metadata(&raw).unwrap();
    let RuntimeMetadata::V16(meta) = &mut metadata else {
        panic!("V16");
    };
    meta.pallets
        .retain(|p| !matches!(p.name.as_str(), "AssetConversion" | "PoolAssets"));
    assert!(check_exchange_metadata(
        &RuntimeMetadataPrefixed(frame_metadata::META_RESERVED, metadata).encode()
    )
    .is_ok());
}


/// 实际WASM候选必须包含兑换接口及准确费用常量，不能用旧夹具代替。 / The actual WASM candidate must expose exchange APIs and exact fee constants rather than an outdated fixture.
#[test]
fn exchange_wasm_metadata_and_empty_quote_match_native_contract() {
    use std::borrow::Cow;
    let code = runtime::WASM_BINARY.expect("WASM_FILE must embed the current Runtime fixture");
    let backend: sp_state_machine::InMemoryBackend<BlakeTwo256> = Default::default();
    let mut overlay = OverlayedChanges::default();
    let fetcher = sp_core::traits::WrappedRuntimeCode(Cow::Borrowed(code));
    let runtime_code = sp_core::traits::RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_crypto_hashing::blake2_256(code).to_vec(),
    };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let raw = call_candidate(
        &backend,
        &mut overlay,
        &executor,
        &runtime_code,
        Default::default(),
        "Metadata_metadata",
        &[],
    )
    .unwrap();
    let metadata: sp_core::OpaqueMetadata = decode_exact(&raw, "WASM metadata").unwrap();
    check_exchange_metadata(&metadata).unwrap();
    let metadata = nodeclient::codec::decode_runtime_metadata(&metadata).unwrap();
    let RuntimeMetadata::V16(metadata) = metadata else {
        panic!("Metadata_metadata must return the existing V16 contract");
    };
    assert!(metadata
        .pallets
        .iter()
        .any(|p| p.index == 29 && p.name == "AssetConversion"));
    assert!(metadata
        .pallets
        .iter()
        .any(|p| p.index == 37 && p.name == "PoolAssets"));
    for (method, args) in [
        (
            "AssetConversionApi_get_reserves",
            (
                runtime::configs::ExchangeAsset::Native,
                runtime::configs::ExchangeAsset::WithId(42),
            )
                .encode(),
        ),
        (
            "AssetConversionApi_quote_price_exact_tokens_for_tokens",
            (
                runtime::configs::ExchangeAsset::Native,
                runtime::configs::ExchangeAsset::WithId(42),
                1_000u128,
                true,
            )
                .encode(),
        ),
        (
            "AssetConversionApi_quote_price_tokens_for_exact_tokens",
            (
                runtime::configs::ExchangeAsset::WithId(42),
                runtime::configs::ExchangeAsset::Native,
                1_000u128,
                true,
            )
                .encode(),
        ),
    ] {
        let result = call_candidate(
            &backend,
            &mut overlay,
            &executor,
            &runtime_code,
            Default::default(),
            method,
            &args,
        )
        .unwrap();
        assert_eq!(
            result,
            vec![0],
            "unregistered empty pool must return None: {method}"
        );
    }
    // 同一WASM还必须提供发送链本币报价，查询不需要付款账户。 / The same WASM must expose native fee quotes without a payer.
    let local=sp_core::H256::from(primitives::genesis::GENESIS_HASH);
    overlay.set_storage(frame_system::BlockHash::<runtime::Runtime>::hashed_key_for(0u32),Some(local.encode()));
    let raw=call_candidate(&backend,&mut overlay,&executor,&runtime_code,Default::default(),"CrossChainFeeApi_quote_fee",&(local,100_000u128).encode()).unwrap();
    assert_eq!(decode_exact::<Result<u128,sp_runtime::DispatchError>>(&raw,"WASM fee quote").unwrap(),Ok(100));

}

/// 金额按发行精度计入发送链本币费，失败和协议证明不得收费。 / Sender-native fees use issuer precision; failed transfers and protocol proofs are free.
#[test]
fn crosschain_guard_checks_native_fee_precision_failure_and_duplicate_charges() {
    let pair=sr25519::Pair::from_seed(&[53;32]);let payer=runtime::transaction::account_id_from_public(pair.public());
    let local=sp_core::H256::repeat_byte(1);let foreign=sp_core::H256::repeat_byte(2);
    let metadata=runtime::Runtime::metadata_at_version(16).unwrap();
    let make=|issuer,amount|RuntimeCall::CrossChain(runtime::crosschain::Call::send{destination:foreign,asset_origin:issuer,recipient:AccountId32::new([54;32]),amount,expires_at:u64::MAX});
    let body=|call|vec![runtime::transaction::build_signed_extrinsic_local(call,local,0,&pair).into()];
    let paid=|fee|EventRecord::<RuntimeEvent,sp_core::H256>{phase:Phase::ApplyExtrinsic(0),topics:vec![],event:RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid{account_id:payer.clone(),fee})};
    let terminal=|success|EventRecord::<RuntimeEvent,sp_core::H256>{phase:Phase::ApplyExtrinsic(0),topics:vec![],event:RuntimeEvent::System(if success{frame_system::Event::ExtrinsicSuccess{dispatch_info:Default::default()}}else{frame_system::Event::ExtrinsicFailed{dispatch_error:sp_runtime::DispatchError::Other("fixture failure"),dispatch_info:Default::default()}})};
    let mut state=BTreeMap::from([
        (frame_system::BlockHash::<runtime::Runtime>::hashed_key_for(0u32),local.encode()),
        (runtime::crosschain::Peers::<runtime::Runtime>::hashed_key_for(foreign),runtime::crosschain::Descriptor{version:1,country:*b"US",decimals:18}.encode()),
        (runtime::crosschain::VerifiedRegistrations::<runtime::Runtime>::hashed_key_for(foreign),sp_core::H256::repeat_byte(3).encode()),
    ]);
    for (issuer,amount) in [(local,100_000),(foreign,1_000_000_000_000_000_000_000)] {
        let call=body(make(issuer,amount));
        for (events,valid) in [(vec![paid(100),terminal(true)],true),(vec![paid(10),terminal(true)],false),(vec![paid(100),paid(100),terminal(true)],false),(vec![terminal(false)],true),(vec![paid(100),terminal(false)],false)] {
            state.insert(storage_key::events(),events.encode());
            assert_eq!(check_block(&call,|k|state.get(k).cloned(),metadata.as_slice()).is_ok(),valid);
        }
    }
    // 使用真实跨链调用的失败结果验证零金额历史交易也不会被强制收费。 / Failed zero-amount calls are not forced to pay.
    state.insert(storage_key::events(),vec![terminal(false)].encode());
    assert!(check_block(&body(make(local,0)),|k|state.get(k).cloned(),metadata.as_slice()).is_ok());
}

/// 实际WASM中执行真实签名换币，核对两种余额、储备和零额外转账费。 / Execute a real signed swap in WASM and verify both balances, reserves, and no extra transfer fee.
#[test]
fn exchange_wasm_signed_swap_preserves_fee_exemption() {
    use sp_runtime::{BuildStorage,traits::Header as _};
    use std::borrow::Cow;
    let pair=sr25519::Pair::from_seed(&[92;32]);let who=runtime::transaction::account_id_from_public(pair.public());
    let local=sp_core::H256::from(primitives::genesis::GENESIS_HASH);let issuer=sp_core::H256::repeat_byte(7);
    let storage=runtime::RuntimeGenesisConfig::default().build_storage().unwrap();
    let mut ext=sp_state_machine::TestExternalities::<BlakeTwo256>::new(storage);
    let before=ext.execute_with(||{
        runtime::System::set_block_number(1);frame_system::BlockHash::<runtime::Runtime>::insert(0u32,local);
        runtime::Balances::force_set_balance(runtime::RuntimeOrigin::root(),who.clone().into(),20_000_000).unwrap();
        runtime::Assets::force_create(runtime::RuntimeOrigin::root(),42.into(),who.clone().into(),true,1).unwrap();
        runtime::Assets::mint(runtime::RuntimeOrigin::signed(who.clone()),42.into(),who.clone().into(),40_000_000).unwrap();
        runtime::crosschain::ForeignOrigins::<runtime::Runtime>::insert(42,issuer);
        runtime::crosschain::ForeignAssets::<runtime::Runtime>::insert(issuer,42);
        runtime::crosschain::VerifiedRegistrations::<runtime::Runtime>::insert(issuer,sp_core::H256::repeat_byte(8));
        let native=runtime::configs::ExchangeAsset::Native;let foreign=runtime::configs::ExchangeAsset::WithId(42);
        runtime::AssetConversion::create_pool(runtime::RuntimeOrigin::signed(who.clone()),Box::new(native.clone()),Box::new(foreign.clone())).unwrap();
        runtime::AssetConversion::add_liquidity(runtime::RuntimeOrigin::signed(who.clone()),Box::new(native),Box::new(foreign),1_000_000,2_000_000,0,0,who.clone()).unwrap();
        (runtime::Balances::free_balance(&who),runtime::Assets::balance(42,&who))
    });
    let backend=ext.as_backend();let mut overlay=OverlayedChanges::default();
    let code=runtime::WASM_BINARY.expect("current WASM_FILE required");
    let fetcher=sp_core::traits::WrappedRuntimeCode(Cow::Borrowed(code));
    let runtime_code=sp_core::traits::RuntimeCode{code_fetcher:&fetcher,heap_pages:None,hash:sp_crypto_hashing::blake2_256(code).to_vec()};
    let executor=sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
    let header=runtime::Header::new(2,Default::default(),Default::default(),local,Default::default());
    call_candidate(&backend,&mut overlay,&executor,&runtime_code,local,"Core_initialize_block",&header.encode()).unwrap();
    let native=runtime::configs::ExchangeAsset::Native;let foreign=runtime::configs::ExchangeAsset::WithId(42);
    let raw=call_candidate(&backend,&mut overlay,&executor,&runtime_code,local,"AssetConversionApi_quote_price_exact_tokens_for_tokens",&(native.clone(),foreign.clone(),10_000u128,true).encode()).unwrap();
    let quote=decode_exact::<Option<u128>>(&raw,"populated pool quote").unwrap().unwrap();
    let call=RuntimeCall::AssetConversion(runtime::pallet_asset_conversion::Call::swap_exact_tokens_for_tokens{path:vec![Box::new(native.clone()),Box::new(foreign.clone())],amount_in:10_000,amount_out_min:quote,send_to:who.clone(),keep_alive:true});
    let tx=runtime::transaction::build_signed_extrinsic_local(call,local,0,&pair);
    let raw=call_candidate(&backend,&mut overlay,&executor,&runtime_code,local,"BlockBuilder_apply_extrinsic",&tx.encode()).unwrap();
    decode_exact::<sp_runtime::ApplyExtrinsicResult>(&raw,"signed swap outcome").unwrap().unwrap().unwrap();
    let account=overlay.storage(&frame_system::Account::<runtime::Runtime>::hashed_key_for(&who)).unwrap().unwrap().to_vec();
    assert_eq!(nodeclient::codec::decode_account(&account).unwrap().data.free,before.0-10_000);
    let raw=call_candidate(&backend,&mut overlay,&executor,&runtime_code,local,"AssetConversionApi_get_reserves",&(native,foreign).encode()).unwrap();
    assert_eq!(decode_exact::<Option<(u128,u128)>>(&raw,"pool reserves").unwrap(),Some((1_010_000,2_000_000-quote)));
    // 固定SDK Account存储首字段为balance，与三链接入账本验收相同。 / In the pinned SDK Account storage starts with balance, as in the three-chain ledger checks.
    let asset=42u32.encode();let account=who.encode();let mut key=runtime::crosschain::proof::storage_key(b"Assets",b"Account");
    key.extend(sp_crypto_hashing::blake2_128(&asset));key.extend(asset);key.extend(sp_crypto_hashing::blake2_128(&account));key.extend(account);
    let raw=overlay.storage(&key).unwrap().unwrap();assert_eq!(u128::decode(&mut &raw[..]).unwrap(),before.1+quote);
    let events=overlay.storage(&storage_key::events()).unwrap().unwrap().to_vec();
    let raw=call_candidate(&backend,&mut overlay,&executor,&runtime_code,local,"Metadata_metadata",&[]).unwrap();
    let metadata:sp_core::OpaqueMetadata=decode_exact(&raw,"WASM metadata").unwrap();
    check_block(&[tx.into()],|k|(k==storage_key::events()).then(||events.clone()),&metadata).unwrap();
}
