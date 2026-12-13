//! 复用已登记的宿主交易签名、审阅和编码夹具。 / Host transaction signing, review, and encoding fixtures.

mod material {
    use crate as runtime;
    use crate::transaction::*;
    use codec::Encode;
    use sp_core::H256;

    #[test]
    fn signing_material_keeps_full_review_and_binds_v5_account() {
        let call = runtime::RuntimeCall::System(frame_system::Call::remark {
            remark: vec![7u8; 8],
        });
        let call_data = call.encode();
        let genesis = [9u8; 32];
        let m = build_signing_material(&call_data, &genesis, 5, 1, 1).expect("material");
        assert_eq!(m.call.encode(), call_data);
        // 完整审阅材料不受长度分界改变；实际签名始终绑定账户。 / Complete review material is unaffected by length thresholds; actual signing always binds the account.
        assert!(m.payload.len() <= 256);
        assert_eq!(
            m.signing_message(&[1; 32]),
            mldsa::review_message(&[1; 32], &m.payload)
        );
        assert_ne!(m.signing_message(&[1; 32]), m.signing_message(&[2; 32]));

        let big_call = runtime::RuntimeCall::System(frame_system::Call::remark {
            remark: vec![7u8; 400],
        });
        let big = build_signing_material(&big_call.encode(), &genesis, 5, 1, 1).expect("material");
        // 大载荷仍完整审阅，两种算法均签署同一账户绑定摘要。 / The large payload is still fully reviewed, and both algorithms sign the same account binding summary.
        assert!(big.payload.len() > 256);
        assert_eq!(big.signing_message(&[1; 32]).len(), 32);
        assert_ne!(big.payload, big.signing_message(&[1; 32]));
    }

    #[test]
    fn tail_data_in_call_is_rejected() {
        let call = runtime::RuntimeCall::System(frame_system::Call::remark { remark: vec![] });
        let mut data = call.encode();
        data.push(0xff);
        assert!(decode_runtime_call(&data).is_err());
    }

    /// 覆盖原长度分界两侧，保证统一V5摘要不丢失完整审阅材料。 / Cover both sides of the original length boundary to ensure that the unified V5 summary does not lose the complete review materials.
    #[test]
    fn exact_payload_boundary_and_large_review_bytes_are_preserved() {
        for size in [256usize, 257] {
            let material = (0..512)
                .map(|length| {
                    let call = runtime::RuntimeCall::System(frame_system::Call::remark {
                        remark: vec![0x5a; length],
                    });
                    build_signing_material_from_call(call, H256::repeat_byte(7), 0, 91, 17)
                })
                .find(|material| material.payload.len() == size)
                .expect("真实载荷可覆盖边界");
            assert_eq!(
                material.signing_message(&[3; 32]),
                mldsa::review_message(&[3; 32], &material.payload)
            );
            assert_eq!(material.payload.len(), size);
        }
    }

    #[test]
    fn nonce_versions_and_genesis_are_bound_to_the_real_payload() {
        let call = runtime::RuntimeCall::System(frame_system::Call::remark {
            remark: b"binding".to_vec(),
        });
        let base = build_signing_material_from_call(call.clone(), H256::repeat_byte(1), 0, 31, 7);
        for material in [
            build_signing_material_from_call(call.clone(), H256::repeat_byte(2), 0, 31, 7),
            build_signing_material_from_call(call.clone(), H256::repeat_byte(1), 1, 31, 7),
            build_signing_material_from_call(call.clone(), H256::repeat_byte(1), 0, 32, 7),
            build_signing_material_from_call(call, H256::repeat_byte(1), 0, 31, 8),
        ] {
            assert_ne!(base.payload, material.payload);
        }
        for nonce in [0, 63, 64, 16_383, 16_384, u32::MAX] {
            assert_eq!(
                build_tx_extension(nonce).7.encode(),
                codec::Compact(nonce).encode()
            );
        }
    }

    #[test]
    fn malformed_or_truncated_runtime_call_never_becomes_signing_material() {
        for input in [vec![], vec![0], vec![0xff, 0xff], vec![0, 0, 0xff]] {
            assert!(build_signing_material(&input, &[1; 32], 0, 1, 1).is_err());
        }
    }
}

mod signature {
    use crate as runtime;
    use crate::transaction::*;
    use sp_core::H256;

    #[test]
    fn public_key_requires_prefixed_lowercase_hex() {
        let valid = format!("0x{}", "ab".repeat(32));
        assert!(parse_sr25519_public_key(&valid).is_ok());
        assert!(parse_sr25519_public_key(&"ab".repeat(32)).is_err());
        assert!(parse_sr25519_public_key(&format!("0x{}", "AB".repeat(32))).is_err());
    }

    #[test]
    fn real_signatures_reject_wrong_key_modified_payload_and_corruption() {
        use sp_core::{sr25519, Pair};
        let signer = sr25519::Pair::from_seed(&[1; 32]);
        let other = sr25519::Pair::from_seed(&[2; 32]);
        for length in [0, 400] {
            let call = runtime::RuntimeCall::System(frame_system::Call::remark {
                remark: vec![3; length],
            });
            let material = build_signing_material_from_call(call, H256::repeat_byte(9), 2, 11, 7);
            let signature = sign_material_with_pair(&material, &signer);
            assert!(verify_signature(&material, &signature, &signer.public()));
            assert!(!verify_signature(&material, &signature, &other.public()));
            let mut modified = material;
            modified.payload.push(1);
            assert!(!verify_signature(&modified, &signature, &signer.public()));
        }
    }

    #[test]
    fn key_and_signature_boundaries_are_checked_without_panics() {
        for text in [
            "".to_string(),
            "0x".to_string(),
            format!("0X{}", "ab".repeat(32)),
            format!("0x{}", "é".repeat(32)),
            format!("0x{}", "g0".repeat(32)),
        ] {
            assert!(parse_sr25519_public_key(&text).is_err());
        }
        for bytes in [0usize, 63, 65] {
            assert!(parse_sr25519_signature_hex(&"ab".repeat(bytes)).is_err());
        }
        assert!(parse_sr25519_signature_hex(&"ab".repeat(64)).is_ok());
        assert!(parse_sr25519_signature_hex(&format!("0x{}", "ab".repeat(64))).is_ok());
        assert!(parse_sr25519_signature_hex(&"é".repeat(64)).is_err());
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}

mod extrinsic {
    use crate as runtime;
    use crate::transaction::*;
    use codec::Encode;
    use sp_core::H256;
    use sp_runtime::generic::Era;

    /// V5账户认证之外的十二项业务扩展编码保持。 / Retain the encodings of the twelve business extensions outside V5 account authentication.
    #[test]
    fn v5_keeps_all_existing_business_extension_bytes() {
        let business = (
            frame_system::AuthorizeCall::<runtime::Runtime>::new(),
            frame_system::CheckNonZeroSender::<runtime::Runtime>::new(),
            runtime::CheckNonStakeSender,
            frame_system::CheckSpecVersion::<runtime::Runtime>::new(),
            frame_system::CheckTxVersion::<runtime::Runtime>::new(),
            frame_system::CheckGenesis::<runtime::Runtime>::new(),
            frame_system::CheckEra::<runtime::Runtime>::from(Era::Immortal),
            frame_system::CheckNonce::<runtime::Runtime>::from(5),
            frame_system::CheckWeight::<runtime::Runtime>::new(),
            pallet_transaction_payment::ChargeTransactionPayment::<runtime::Runtime>::from(0),
            frame_metadata_hash_extension::CheckMetadataHash::<runtime::Runtime>::new(false),
            frame_system::WeightReclaim::<runtime::Runtime>::new(),
        );
        assert_eq!(build_tx_extension(5).encode(), business.encode());
        let call = runtime::RuntimeCall::System(frame_system::Call::remark { remark: vec![7; 8] });
        let additional = (
            (),
            (),
            (),
            1u32,
            1u32,
            H256::repeat_byte(9),
            H256::repeat_byte(9),
            (),
            (),
            (),
            None::<[u8; 32]>,
            (),
        );
        let review = (call.clone(), business, additional).encode();
        let material = build_signing_material_from_call(call, H256::repeat_byte(9), 5, 1, 1);
        assert_eq!(material.payload, review);
        assert_eq!(
            material.signing_message(&[4; 32]),
            mldsa::review_message(&[4; 32], &review)
        );
    }

    #[test]
    fn signed_extrinsic_roundtrips_using_the_runtime_decoder() {
        use codec::Decode;
        use sp_core::{sr25519, Pair};
        let pair = sr25519::Pair::from_seed(&[4; 32]);
        for length in [1, 400] {
            let call = runtime::RuntimeCall::System(frame_system::Call::remark {
                remark: vec![7; length],
            });
            let material =
                build_signing_material_from_call(call, H256::repeat_byte(3), u32::MAX, 19, 5);
            let signature = sign_material_with_pair(&material, &pair);
            assert!(verify_signature(&material, &signature, &pair.public()));
            let extrinsic = assemble_signed_extrinsic(material, pair.public(), signature);
            let text = signed_extrinsic_hex(&extrinsic);
            let bytes = hex::decode(text.strip_prefix("0x").expect("规范前缀")).expect("合法hex");
            let mut input = bytes.as_slice();
            let decoded =
                runtime::UncheckedExtrinsic::decode(&mut input).expect("真实Runtime可解码");
            assert!(input.is_empty());
            assert_eq!(decoded.encode(), bytes);
            let mut body = bytes.as_slice();
            let _ = codec::Compact::<u32>::decode(&mut body).unwrap();
            assert_eq!(&body[..2], &[0x45, 1]);
            let proof = mldsa::Proof::decode(&mut &body[2..]).unwrap();
            assert!(
                matches!(proof, mldsa::Proof::Sr25519 { account, .. } if account == pair.public().0)
            );
        }
    }
}
