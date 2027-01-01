//! 交易认证、签名与交易扩展回归。 / Transaction authentication, signing, and extensions.

mod material {
    use crate as runtime;
    use crate::Transaction;
    use codec::Encode;
    use sp_core::H256;

    #[test]
    fn signing_material_keeps_full_review_and_binds_v5_account() {
        let call = runtime::RuntimeCall::System(frame_system::Call::remark {
            remark: vec![7u8; 8],
        });
        let call_data = call.encode();
        let genesis = [9u8; 32];
        let m =
            Transaction::build_signing_material(&call_data, &genesis, 5, 1, 1).expect("material");
        assert_eq!(m.call.encode(), call_data);
        // 完整审阅材料不受长度分界改变；实际签名始终绑定账户。 / Complete review material is unaffected by length thresholds; actual signing always binds the account.
        assert!(m.payload.len() <= 256);
        assert_eq!(
            m.signing_message(&[1; 32]),
            crate::extrinsic::review_message(&[1; 32], &m.payload)
        );
        assert_ne!(m.signing_message(&[1; 32]), m.signing_message(&[2; 32]));

        let big_call = runtime::RuntimeCall::System(frame_system::Call::remark {
            remark: vec![7u8; 400],
        });
        let big = Transaction::build_signing_material(&big_call.encode(), &genesis, 5, 1, 1)
            .expect("material");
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
        assert!(Transaction::decode_runtime_call(&data).is_err());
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
                    Transaction::build_signing_material_from_call(
                        call,
                        H256::repeat_byte(7),
                        0,
                        91,
                        17,
                    )
                })
                .find(|material| material.payload.len() == size)
                .expect("真实载荷可覆盖边界");
            assert_eq!(
                material.signing_message(&[3; 32]),
                crate::extrinsic::review_message(&[3; 32], &material.payload)
            );
            assert_eq!(material.payload.len(), size);
        }
    }

    #[test]
    fn nonce_versions_and_genesis_are_bound_to_the_real_payload() {
        let call = runtime::RuntimeCall::System(frame_system::Call::remark {
            remark: b"binding".to_vec(),
        });
        let base = Transaction::build_signing_material_from_call(
            call.clone(),
            H256::repeat_byte(1),
            0,
            31,
            7,
        );
        for material in [
            Transaction::build_signing_material_from_call(
                call.clone(),
                H256::repeat_byte(2),
                0,
                31,
                7,
            ),
            Transaction::build_signing_material_from_call(
                call.clone(),
                H256::repeat_byte(1),
                1,
                31,
                7,
            ),
            Transaction::build_signing_material_from_call(
                call.clone(),
                H256::repeat_byte(1),
                0,
                32,
                7,
            ),
            Transaction::build_signing_material_from_call(call, H256::repeat_byte(1), 0, 31, 8),
        ] {
            assert_ne!(base.payload, material.payload);
        }
        for nonce in [0, 63, 64, 16_383, 16_384, u32::MAX] {
            assert_eq!(
                Transaction::build_tx_extension(nonce).7.encode(),
                codec::Compact(nonce).encode()
            );
        }
    }

    #[test]
    fn malformed_or_truncated_runtime_call_never_becomes_signing_material() {
        for input in [vec![], vec![0], vec![0xff, 0xff], vec![0, 0, 0xff]] {
            assert!(Transaction::build_signing_material(&input, &[1; 32], 0, 1, 1).is_err());
        }
    }
}

mod signature {
    use crate as runtime;
    use crate::Transaction;
    use sp_core::H256;

    #[test]
    fn public_key_requires_prefixed_lowercase_hex() {
        let valid = format!("0x{}", "ab".repeat(32));
        assert!(Transaction::parse_sr25519_public_key(&valid).is_ok());
        assert!(Transaction::parse_sr25519_public_key(&"ab".repeat(32)).is_err());
        assert!(Transaction::parse_sr25519_public_key(&format!("0x{}", "AB".repeat(32))).is_err());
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
            let material =
                Transaction::build_signing_material_from_call(call, H256::repeat_byte(9), 2, 11, 7);
            let signature = Transaction::sign_material_with_pair(&material, &signer);
            assert!(Transaction::verify_signature(
                &material,
                &signature,
                &signer.public()
            ));
            assert!(!Transaction::verify_signature(
                &material,
                &signature,
                &other.public()
            ));
            let mut modified = material;
            modified.payload.push(1);
            assert!(!Transaction::verify_signature(
                &modified,
                &signature,
                &signer.public()
            ));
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
            assert!(Transaction::parse_sr25519_public_key(&text).is_err());
        }
        for bytes in [0usize, 63, 65] {
            assert!(Transaction::parse_sr25519_signature_hex(&"ab".repeat(bytes)).is_err());
        }
        assert!(Transaction::parse_sr25519_signature_hex(&"ab".repeat(64)).is_ok());
        assert!(
            Transaction::parse_sr25519_signature_hex(&format!("0x{}", "ab".repeat(64))).is_ok()
        );
        assert!(Transaction::parse_sr25519_signature_hex(&"é".repeat(64)).is_err());
        assert_eq!(
            Transaction::sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}

mod extrinsic {
    use crate as runtime;
    use crate::Transaction;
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
        assert_eq!(
            Transaction::build_tx_extension(5).encode(),
            business.encode()
        );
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
        let material =
            Transaction::build_signing_material_from_call(call, H256::repeat_byte(9), 5, 1, 1);
        assert_eq!(material.payload, review);
        assert_eq!(
            material.signing_message(&[4; 32]),
            crate::extrinsic::review_message(&[4; 32], &review)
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
            let genesis = H256::repeat_byte(3);
            let material = Transaction::build_signing_material_from_call(
                call.clone(),
                genesis,
                u32::MAX,
                19,
                5,
            );
            let encoded_extensions = material.tx_ext.encode();
            let encoded_call = material.call.encode();
            let signature = Transaction::sign_material_with_pair(&material, &pair);
            assert!(Transaction::verify_signature(
                &material,
                &signature,
                &pair.public()
            ));
            let expected = crate::extrinsic::encode_transaction(
                &crate::extrinsic::Proof::Sr25519 {
                    account: pair.public().0,
                    signature: signature.0,
                },
                &encoded_extensions,
                &encoded_call,
            );
            let child = [0x37; 32];
            for first in [true, false] {
                let baseline = crate::extrinsic::sign_transaction(
                    &child,
                    &material.payload,
                    !first,
                    &encoded_extensions,
                    &encoded_call,
                )
                .expect("reference V5 transaction");
                assert_eq!(
                    Transaction::build_pq_signed_extrinsic(
                        call.clone(),
                        genesis,
                        u32::MAX,
                        19,
                        5,
                        &child,
                        first,
                    )
                    .encode(),
                    baseline
                );
            }
            let extrinsic =
                Transaction::assemble_signed_extrinsic(material, pair.public(), signature);
            let text = Transaction::signed_extrinsic_hex(&extrinsic);
            let bytes = hex::decode(text.strip_prefix("0x").expect("规范前缀")).expect("合法hex");
            assert_eq!(bytes, expected);
            let mut input = bytes.as_slice();
            let decoded =
                runtime::UncheckedExtrinsic::decode(&mut input).expect("真实Runtime可解码");
            assert!(input.is_empty());
            assert_eq!(decoded.encode(), bytes);
            let mut body = bytes.as_slice();
            let _ = codec::Compact::<u32>::decode(&mut body).unwrap();
            assert_eq!(&body[..2], &[0x45, 1]);
            let proof = crate::extrinsic::Proof::decode(&mut &body[2..]).unwrap();
            assert!(
                matches!(proof, crate::extrinsic::Proof::Sr25519 { account, .. } if account == pair.public().0)
            );
        }
    }
}

use super::*;

mod encoding {
    // 交易准入与调用过滤 / Transaction admission and call filtering

    use super::*;

    #[test]
    fn runtime_call_filter_blocks_disabled_and_low_level_calls() {
        // 过滤器包含链上迁移状态，按FRAME真实调用环境验证原有禁用矩阵。 / The filter contains the migration status on the chain, and the original disable matrix is verified according to the REAL CALL environment of FRAME.
        sp_io::TestExternalities::default().execute_with(|| {
            let stake =
                AccountId::new(genesis::cid::country::country_ch::COUNTRY_CH[0].stake_account);
            let dst = AccountId::new([9u8; 32]);

            let blocked_by_id = RuntimeCall::Balances(pallet_balances::Call::force_transfer {
                source: sp_runtime::MultiAddress::Id(stake),
                dest: sp_runtime::MultiAddress::Id(dst.clone()),
                value: 1,
            });
            assert!(!RuntimeCallFilter::contains(&blocked_by_id));

            let stake_raw = genesis::cid::country::country_ch::COUNTRY_CH[0].stake_account;
            let blocked_by_32 = RuntimeCall::Balances(pallet_balances::Call::force_transfer {
                source: sp_runtime::MultiAddress::Address32(stake_raw),
                dest: sp_runtime::MultiAddress::Id(dst.clone()),
                value: 1,
            });
            assert!(!RuntimeCallFilter::contains(&blocked_by_32));

            let blocked_by_raw = RuntimeCall::Balances(pallet_balances::Call::force_transfer {
                source: sp_runtime::MultiAddress::Raw(stake_raw.to_vec()),
                dest: sp_runtime::MultiAddress::Id(dst.clone()),
                value: 1,
            });
            assert!(!RuntimeCallFilter::contains(&blocked_by_raw));

            let blocked_from_regular_account =
                RuntimeCall::Balances(pallet_balances::Call::force_transfer {
                    source: sp_runtime::MultiAddress::Id(AccountId::new([8u8; 32])),
                    dest: sp_runtime::MultiAddress::Id(dst),
                    value: 1,
                });
            assert!(!RuntimeCallFilter::contains(&blocked_from_regular_account));

            let blocked_force_unreserve =
                RuntimeCall::Balances(pallet_balances::Call::force_unreserve {
                    who: sp_runtime::MultiAddress::Id(AccountId::new(
                        genesis::cid::country::country_ch::COUNTRY_CH[0].stake_account,
                    )),
                    amount: 1,
                });
            assert!(!RuntimeCallFilter::contains(&blocked_force_unreserve));

            let blocked_force_set_balance =
                RuntimeCall::Balances(pallet_balances::Call::force_set_balance {
                    who: sp_runtime::MultiAddress::Id(AccountId::new(
                        genesis::cid::country::country_ch::COUNTRY_CH[0].stake_account,
                    )),
                    new_free: 1,
                });
            assert!(!RuntimeCallFilter::contains(&blocked_force_set_balance));

            let blocked_transfer_allow_death =
                RuntimeCall::Balances(pallet_balances::Call::transfer_allow_death {
                    dest: sp_runtime::MultiAddress::Id(AccountId::new([7u8; 32])),
                    value: 1,
                });
            assert!(!RuntimeCallFilter::contains(&blocked_transfer_allow_death));

            let blocked_transfer_keep_alive =
                RuntimeCall::Balances(pallet_balances::Call::transfer_keep_alive {
                    dest: sp_runtime::MultiAddress::Id(AccountId::new([7u8; 32])),
                    value: 1,
                });
            assert!(!RuntimeCallFilter::contains(&blocked_transfer_keep_alive));

            let blocked_transfer_all = RuntimeCall::Balances(pallet_balances::Call::transfer_all {
                dest: sp_runtime::MultiAddress::Id(AccountId::new([7u8; 32])),
                keep_alive: true,
            });
            assert!(!RuntimeCallFilter::contains(&blocked_transfer_all));

            let blocked_burn = RuntimeCall::Balances(pallet_balances::Call::burn {
                value: 1,
                keep_alive: true,
            });
            assert!(!RuntimeCallFilter::contains(&blocked_burn));

            let remark =
                frame_support::BoundedVec::<u8, frame_support::traits::ConstU32<99>>::try_from(
                    b"ordinary transfer remark".to_vec(),
                )
                .expect("remark should fit");
            let allowed_onchain_transfer =
                RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                    beneficiary_account_id: AccountId::new([7u8; 32]),
                    amount: 1,
                    remark,
                });
            assert!(RuntimeCallFilter::contains(&allowed_onchain_transfer));
        });
    }

    // 使用真实机构名册及钱包验签接线。此处独立测试联署，不授予夹具机构清算资格。
    #[test]
    fn offbank_registration_and_endpoint_use_live_system_roles() {
        use offbank::offbank_check::CidAccountQuery;
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
        use offbank::batch_item::{registration_payload,endpoint_payload,approval_message,management_digest};
        new_test_ext().execute_with(|| {
            let cid=test_cid_number(entitybase::institution::presidential_office_cid());
            let pairs=(0..5).map(|_|sr25519::Pair::generate().0).collect::<Vec<_>>();
            let wallets=pairs.iter().map(|p|AccountId::new(p.public().0)).collect::<Vec<_>>();
            let people=wallets.iter().map(fixture_candidate).collect::<Vec<_>>();
            fixture_public_role_people(&cid,LR,&wallets[..1]);
            fixture_public_role_people(&cid,ADMIN,&wallets[1..]);
            publicentity::Institutions::<Runtime>::mutate(&cid,|record|{
                record.as_mut().unwrap().legal_representative=Some(entitybase::LegalRepresentative{
                    family_name:b"Fixture".to_vec().try_into().unwrap(),given_name:b"Test".to_vec().try_into().unwrap(),
                    person_cid:people[0].clone()});
            });
            let state=crate::Manage::governance_state(&cid).unwrap();
            let expiry=Timestamp::get()/1000+genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS;
            let peer=b"12D3KooW12345678901234567890123456789012345678";
            let info=offbank::OffbankNodeInfo{
                peer_id:peer.to_vec().try_into().unwrap(),rpc_domain:b"offbank.example".to_vec().try_into().unwrap(),
                rpc_port:9944,registered_at:1u64,registrar_account_id:wallets[0].clone(),
            };
            let check=|update:bool, initiator:usize, indices:&[usize], tamper:bool|{
                let role=if initiator==0 {LR} else {ADMIN};
                let mut data=if update {
                    endpoint_payload(System::block_hash(0),&cid,role,&wallets[initiator],
                        &info,[3;32],b"new.example",9443,state.hash,expiry,1u32)
                } else {
                    registration_payload(System::block_hash(0),&cid,role,&wallets[initiator],
                        peer,b"offbank.example",9944,offbank::solvency::MIN_CAPITAL,state.hash,expiry,1u32)
                };
                let approvals=indices.iter().map(|&i|{
                    let seat=state.signers.iter().find(|s|s.person==people[i].as_slice()).unwrap();
                    let digest=management_digest(&approval_message(&data,seat));
                    offbank::RoleApproval{role:seat.role.clone(),signer:wallets[i].clone(),signature:pairs[i].sign(&digest).0.to_vec()}
                }).collect::<Vec<_>>();
                if tamper {data[0]^=1;}
                assert!(!MultisigCidAccountQuery::management_approved(&cid,&wallets[initiator],role,state.hash,Timestamp::get()/1000,&data,&approvals));
                assert!(!MultisigCidAccountQuery::management_approved(&cid,&wallets[initiator],role,[0;32],expiry,&data,&approvals));
                MultisigCidAccountQuery::management_approved(&cid,&wallets[initiator],role,state.hash,expiry,&data,&approvals)
            };
            for update in [false,true] {
                assert!(check(update,0,&[0,1,2],false));
                assert!(check(update,1,&[1,2,3,4],false));
                assert!(!check(update,0,&[0,1],false));
                assert!(!check(update,1,&[1,2,3],false));
                assert!(!check(update,0,&[0,1,1],false));
                assert!(!check(update,0,&[1,2,3,4],false));
                assert!(!check(update,0,&[0,1,2],true));
            }
        });
    }

    #[test]
    fn offbank_calls_match_indices_and_filter() {
        use codec::Encode;
        sp_io::TestExternalities::default().execute_with(|| {
            let register_offbank = &genesis::cid::country::country_ch::COUNTRY_CH[0];
            let actor_cid_number: offbank::InstitutionCidNumber = register_offbank
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("offbank CID fits");
            let actor_role_code: offbank::ActorRoleCode = entitybase::roles::ROLE_CODE_DIRECTOR
                .to_vec()
                .try_into()
                .expect("director role fits");
            let peer_id: offbank::OffbankPeerId = b"12D3KooW12345678901234567890123456789012345678"
                .to_vec()
                .try_into()
                .expect("test PeerId fits");
            let rpc_domain: frame_support::BoundedVec<u8, sp_core::ConstU32<128>> = b"offbank.example"
                .to_vec()
                .try_into()
                .expect("test RPC domain fits");

            let approval = offbank::Approval {
                deposit_id: 0, withdraw_id: 0, max_fee: 0, expires_at: 10,
                actor_role_code: actor_role_code.clone(), signer: AccountId::new([1; 32]), debits: Default::default(), signature: vec![0; 64].try_into().unwrap(),
            };
            let calls = [
                ("open", RuntimeCall::Offbank(offbank::Call::open { offbank_cid: actor_cid_number.clone(), amount: 0 })),
                ("deposit", RuntimeCall::Offbank(offbank::Call::deposit { offbank_cid: actor_cid_number.clone(), amount: 1 })),
                ("withdraw", RuntimeCall::Offbank(offbank::Call::withdraw { offbank_cid: actor_cid_number.clone(), amount: 1, approval: approval.clone() })),
                ("close", RuntimeCall::Offbank(offbank::Call::close { offbank_cid: actor_cid_number.clone(), approval })),
                (
                    "settle",
                    RuntimeCall::Offbank(offbank::pallet::Call::settle {
                        actor_cid_number: actor_cid_number.clone(),
                        actor_role_code: actor_role_code.clone(),
                        institution_account_id: AccountId::new(register_offbank.main_account),
                        batch_seq: 1, batch_hash: Default::default(),
                        batch: Default::default(),
                        debits: Default::default(),
                        proofs: Default::default(),
                        batch_signature: Default::default(),
                    }),
                ),
                (
                    "fee_rate",
                    RuntimeCall::Offbank(offbank::pallet::Call::fee_rate {
                        actor_cid_number: actor_cid_number.clone(),
                        actor_role_code: actor_role_code.clone(),
                        institution_account_id: AccountId::new(register_offbank.main_account),
                        new_rate_bp: 1,
                    }),
                ),
                (
                    "max_fee",
                    RuntimeCall::Offbank(offbank::pallet::Call::max_fee { new_max: 1 }),
                ),
                (
                    "register_offbank",
                    RuntimeCall::Offbank(offbank::pallet::Call::register_offbank {
                        amount: offbank::solvency::MIN_CAPITAL,
                        expected: [1;32],
                        expires_at: 600,
                        approvals: Vec::new(),
                        actor_cid_number: actor_cid_number.clone(),
                        actor_role_code: actor_role_code.clone(),
                        peer_id,
                        rpc_domain: rpc_domain.clone(),
                        rpc_port: 9_944,
                    }),
                ),
                (
                    "update_offbank",
                    RuntimeCall::Offbank(offbank::pallet::Call::update_offbank {
                        actor_cid_number: actor_cid_number.clone(),
                        actor_role_code: actor_role_code.clone(),
                        new_domain: rpc_domain,
                        new_port: 9_945,
                        expected: [7; 32],
                        expires_at: 600,
                        approvals: vec![],
                    }),
                ),
                (
                    "unregister_offbank",
                    RuntimeCall::Offbank(offbank::pallet::Call::unregister_offbank {
                        amount: offbank::solvency::MIN_CAPITAL,expected:[1;32],expires_at:600,approvals:vec![],
                        actor_cid_number: actor_cid_number.clone(),
                        actor_role_code: actor_role_code.clone(),
                    }),
                ),
                (
                    "revoke",
                    RuntimeCall::Offbank(offbank::pallet::Call::revoke {
                        offbank_cid: actor_cid_number.clone(),
                        registration_id: [2;32],
                        authorization_id: [3;32],
                    }),
                ),
                (
                    "confirm_closing",
                    RuntimeCall::Offbank(offbank::Call::confirm_closing {
                        agreement: offbank::ClosingAgreement {
                            bank: actor_cid_number.clone(), peer: Default::default(),
                            bank_registration: [2;32], peer_registration: [3;32],
                            bank_seq: 0, peer_seq: 0, cutoff: 1, batch_hash: None,
                        },
                        bank: offbank::ClosingSignature { role: actor_role_code.clone(),
                            signer: AccountId::new([2;32]), signature: Default::default() },
                        peer: offbank::ClosingSignature { role: actor_role_code.clone(),
                            signer: AccountId::new([3;32]), signature: Default::default() },
                    }),
                ),
                (
                    "seal_closing",
                    RuntimeCall::Offbank(offbank::Call::seal_closing {
                        bank: actor_cid_number, role: actor_role_code, registration: [2;32], seq: 0,
                    }),
                ),
            ];

            let scale_info::TypeDef::Variant(info) = <offbank::Call<Runtime> as scale_info::TypeInfo>::type_info().type_def else { panic!() };
            assert_eq!(info.variants.len(), calls.len());
            for (index, (name, call)) in calls.into_iter().enumerate() {
                assert_eq!(info.variants[index].name, name);
                assert_eq!(&call.encode()[..2], &[19, index as u8]);
                if index == 7 || index == 9 {
                    let payer = sp_runtime::AccountId32::new([91;32]);
                    let route = <crate::configs::RuntimeFeeRouter as onchain::CallFeeRoute<_,_,_>>::fee_route(&payer,&call);
                    assert!(matches!(route, genesis::core_const::FeeRoute::Onchain{
                        payer_account_id, fee_amount, timing:genesis::core_const::FeeTiming::Outer
                    } if payer_account_id==payer && fee_amount==genesis::core_const::calculate_onchain_fee(offbank::solvency::MIN_CAPITAL)));
                }
                assert!(RuntimeCallFilter::contains(&call));
            }
        });
    }

    #[test]
    fn runtime_call_filter_has_no_wildcard_arm() {
        // `RuntimeCallFilter` 必须逐 pallet 显式归类,禁止 `_ =>` 兜底分支。 / `RuntimeCallFilter` must classify each pallet explicitly; an `_ =>` fallback branch is prohibited.
        // 有了通配分支,新增 pallet 的 extrinsic 会默认放行、不触发编译期 / With the all-in-line branch, the extrinsic of the new pallet will be released by default and will not trigger the compilation period.
        // non-exhaustive 错误,等于把未审查的调用悄悄暴露给外部。 / Non-exhaustive errors are equivalent to quietly exposing unreviewed calls to the outside.
        // 编译器只能保证"删掉某个 pallet 分支会报错",拦不住有人把 `_` 加回来, / The compiler can only guarantee that "deleting a pallet branch will report an error" and can't stop someone from adding `_` back.
        // 故在此做源码级钉死(与 fee_route 同一策略)。 / Therefore, the source code level is nailed here (the same strategy as fee_route).
        let source = include_str!("../extrinsic.rs");
        let start = source
            .find("impl Contains<RuntimeCall> for RuntimeCallFilter")
            .expect("RuntimeCallFilter 实现必须存在");
        let body = &source[start..];
        let end = body
            .find("\n}\n")
            .expect("RuntimeCallFilter 实现必须有结束大括号");
        let body = &body[..end];
        assert!(
            !body.contains("_ =>"),
            "RuntimeCallFilter 不得出现 `_ =>` 通配分支;新增 pallet 必须显式归类为放行或拒绝"
        );
    }
}

mod pq_crypto {
    //! 验证真实ML-DSA身份、跨消息验签、公共二维码传输和原生接口。 / Verify real ML-DSA identity, cross-messay signature verification, public QR code transmission and native interface.

    use codec::{Decode, Encode};
    use crate::mldsa::{account_id, public_key, sign, verify}; use crate::extrinsic::{transaction_message, Proof};

    #[test]
    fn same_seed_same_identity_and_cross_message_rejection() {
        let public = public_key(&[7; 32]);
        assert_eq!(public, public_key(&[7; 32]));
        assert_ne!(public, public_key(&[8; 32]));
        let account = account_id(&public);
        let message = transaction_message(&account, b"call+nonce+genesis+version");
        let signature = sign(&[7; 32], &message).unwrap();
        assert!(verify(&public, &message, &signature));
        assert!(!verify(&public, b"different transaction", &signature));
        assert!(!verify(&public_key(&[8; 32]), &message, &signature));
        assert_ne!(
            message,
            transaction_message(&[9; 32], b"call+nonce+genesis+version")
        );
        let proof = Proof::First {
            account,
            public,
            signature,
        };
        assert_eq!(Proof::decode(&mut &proof.encode()[..]).unwrap(), proof);
    }

    #[test]
    fn qr_transport_reorders_deduplicates_and_rejects_conflicts() {
        let text = "😀PQ-signature:".repeat(900);
        use qr_protocol::transport::{Decoder, Encoder, MAX_MESSAGE_BYTES};
        let mut encoder = Encoder::new(&text).unwrap();
        let frames = (0..text.len().div_ceil(400) + 1).map(|_| encoder.next_frame().unwrap()).collect::<Vec<_>>();
        assert!(frames.len() > 1);
        assert!(frames.iter().all(|frame| frame.len() <= 2048));
        let mut receiver = Decoder::default();
        assert!(receiver.receive(&frames[0]).unwrap().text.is_none());
        let mut other = Encoder::new(&"other message".repeat(1000)).unwrap();
        assert!(receiver.receive(&other.next_frame().unwrap()).is_err());
        let mut reversed = frames.clone(); reversed.reverse(); reversed.push(frames[0].clone());
        let mut result = None;
        for frame in &reversed { if let Some(value) = receiver.receive(frame).unwrap().text { result = Some(value); } }
        assert_eq!(result, Some(text));
        let mut corrupt = frames[0].clone(); let last = corrupt.pop().unwrap(); corrupt.push(if last == 'A' { 'B' } else { 'A' });
        assert!(Decoder::default().receive(&corrupt).is_err());
        assert!(Encoder::new(&"x".repeat(MAX_MESSAGE_BYTES + 1)).is_err());
    }

    #[test]
    fn development_and_operation_derivation_rules_are_explicit() {
        use crate::extrinsic::AccountAlgorithm;
        assert_eq!(
            AccountAlgorithm::from_option(2).unwrap(),
            AccountAlgorithm::Mldsa65
        );
        if crate::extrinsic::legacy_derivation_allowed() {
            assert_eq!(AccountAlgorithm::default(), AccountAlgorithm::Sr25519);
            assert_eq!(
                AccountAlgorithm::from_option(1).unwrap(),
                AccountAlgorithm::Sr25519
            );
        } else {
            assert_eq!(AccountAlgorithm::default(), AccountAlgorithm::Mldsa65);
            assert!(AccountAlgorithm::from_option(1).is_err());
        }
    }

    #[test]
    fn sr_and_ml_use_the_same_account_bound_v5_implication() {
        let review = b"call+nonce+genesis+runtime+business-checks";
        let message = crate::extrinsic::review_message(&[7; 32], review);
        assert_eq!(
            message,
            crate::extrinsic::transaction_message(&[7; 32], &[vec![1], review.to_vec()].concat())
        );
        assert_ne!(message, crate::extrinsic::review_message(&[8; 32], review));
        assert_ne!(message, crate::extrinsic::review_message(&[7; 32], b"changed-call"));
        let proof = Proof::Sr25519 {
            account: [7; 32],
            signature: [9; 64],
        };
        assert_eq!(Proof::decode(&mut &proof.encode()[..]).unwrap(), proof);
    }
}

mod pq_runtime {
    //! 运行时交易与阶段切换的专属测试，入口和夹具均归本模块。 / The exclusive test of runtime trading and stage switching, entrance and fixtures belong to this module.
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use codec::{Decode, Encode};
    use frame_support::traits::Currency;
    use crate::{
        AccountId, TransactionAddress, Balances, CheckNonStakeSender, Executive, Runtime,
        RuntimeCall, RuntimeGenesisConfig, System, TxExtension, UncheckedExtrinsic,
    };
    use sp_core::{sr25519, Pair};
    use sp_runtime::{generic, BuildStorage};
    use sp_runtime::{
        generic::Preamble,
        traits::{ExtensionVariant, PipelineAtVers, TransactionExtension},
        transaction_validity::TransactionSource,
    };

    // 保留原交易测试的初始化条件，夹具不再依赖外部测试模块。 / Keep the initialization conditions of the original transaction test, and fixtures no longer rely on external test modules.
    fn new_test_ext() -> sp_io::TestExternalities {
        let storage = RuntimeGenesisConfig::default()
            .build_storage()
            .expect("运行时交易测试的创世存储构造失败");
        let mut ext = sp_io::TestExternalities::new(storage);
        ext.execute_with(|| {
            System::set_block_number(1);
            pallet_timestamp::Pallet::<Runtime>::set_timestamp(1_782_950_400_000);
        });
        ext
    }

    fn extra(nonce: u32) -> TxExtension {
        (
            frame_system::AuthorizeCall::new(),
            frame_system::CheckNonZeroSender::new(),
            CheckNonStakeSender,
            frame_system::CheckSpecVersion::new(),
            frame_system::CheckTxVersion::new(),
            frame_system::CheckGenesis::new(),
            frame_system::CheckEra::from(generic::Era::Immortal),
            frame_system::CheckNonce::from(nonce),
            frame_system::CheckWeight::new(),
            pallet_transaction_payment::ChargeTransactionPayment::from(0),
            frame_metadata_hash_extension::CheckMetadataHash::new(false),
            (Default::default(), frame_system::WeightReclaim::new()),
        )
    }

    fn pq_transaction(child: &[u8; 32], nonce: u32, first: bool, corrupt: bool) -> UncheckedExtrinsic {
        let public = crate::mldsa::public_key(child);
        let account = crate::mldsa::account_id(&public);
        let call = RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
            beneficiary_account_id: AccountId::new([0x69; 32]),
            amount: 1,
            remark: Vec::new().try_into().unwrap(),
        });
        let ext = extra(nonce);
        let implicit = ext.implicit().unwrap();
        let review = (call.clone(), ext.clone(), implicit).encode();
        let mut implication = vec![crate::extrinsic::EXTENSION_VERSION];
        implication.extend_from_slice(&review);
        let mut signature =
            crate::mldsa::sign(child, &crate::extrinsic::transaction_message(&account, &implication)).unwrap();
        if corrupt {
            signature.0[10] ^= 1;
        }
        let proof = if first {
            crate::extrinsic::Proof::First {
                account,
                public,
                signature,
            }
        } else {
            crate::extrinsic::Proof::Stored { account, signature }
        };
        generic::UncheckedExtrinsic::from_parts(
            call,
            Preamble::General(ExtensionVariant::Other(PipelineAtVers::<1, _>::new((
                crate::extrinsic::Authenticate::from(proof),
                ext,
            )))),
        )
        .into()
    }

    #[test]
    fn offbank_envelopes_bind_account_and_chain_phase() {
        new_test_ext().execute_with(|| {
            let digest = [8;32];
            let verify = <Runtime as offbank::OperatorVerifier>::verify;
            let sr = sr25519::Pair::from_seed(&[17;32]);
            let account = AccountId::new(sr.public().0);
            let signature = sr.sign(&digest).0;
            assert!(verify(&account,&digest,&signature));
            let (pk,sig) = crate::mldsa::sign_with_public(&[18;32],&digest).unwrap();
            let pq = AccountId::new(crate::mldsa::account_id(&pk));
            let proof = crate::mldsa::encode_pq_signature(&pk,&sig);
            assert_eq!(proof.len(),offbank::MAX_OPERATOR_PROOF as usize);
            assert!(verify(&pq,&digest,&proof));
            assert!(!verify(&account,&digest,&proof));
            assert!(!verify(&pq,&[9;32],&proof));
            assert!(!verify(&pq,&digest,&sig.0));
            assert!(!verify(&pq,&digest,&proof[1..]));
            crate::extrinsic::PqPublicKey::insert(&account,pk.clone());
            assert!(!verify(&account,&digest,&signature));
            crate::extrinsic::PqPublicKey::remove(&account);
            crate::extrinsic::PqPublicKey::insert(&pq,pk);
            genesis::chain::Phase::<Runtime>::put(genesis::chain::ChainPhase::Operation);
            assert!(!verify(&account,&digest,&signature));
            assert!(verify(&pq,&digest,&proof));
        });
    }

    #[test]
    fn pq_first_use_is_read_only_in_pool_persists_once_and_survives_phase_switch() {
        new_test_ext().execute_with(|| {
            let seed = [0x45; 32];
            let public = crate::mldsa::public_key(&seed);
            let account = AccountId::new(crate::mldsa::account_id(&public));
            let _ = Balances::make_free_balance_be(&account, 100_000);
            let _ = Balances::make_free_balance_be(&AccountId::new([0x69; 32]), 1000);
            let unfunded_seed = [0x47; 32];
            let unfunded = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&unfunded_seed)));
            assert_eq!(
                Executive::validate_transaction(TransactionSource::External,
                    pq_transaction(&unfunded_seed, 0, true, false), System::block_hash(0)),
                Err(sp_runtime::transaction_validity::InvalidTransaction::Custom(
                    crate::extrinsic::SENDER_BALANCE_ZERO).into())
            );
            assert!(
                Executive::apply_extrinsic(pq_transaction(&unfunded_seed, 0, true, false)).is_err()
            );
            assert!(!crate::extrinsic::PqPublicKey::contains_key(&unfunded));
            let first = pq_transaction(&seed, 0, true, false);
            assert!(Executive::validate_transaction(
                TransactionSource::External,
                first.clone(),
                System::block_hash(0)
            )
            .is_ok());
            assert!(!crate::extrinsic::PqPublicKey::contains_key(&account));
            assert!(Executive::apply_extrinsic(pq_transaction(&seed, 0, true, true)).is_err());
            assert!(!crate::extrinsic::PqPublicKey::contains_key(&account));
            assert_eq!(Executive::apply_extrinsic(first.clone()), Ok(Ok(())));
            assert_eq!(
                crate::extrinsic::PqPublicKey::get(&account),
                Some(public.clone())
            );
            assert_eq!(System::account_nonce(&account), 1);
            assert!(Executive::apply_extrinsic(first).is_err());
            let known = pq_transaction(&seed, 1, false, false);
            assert!(
                known.encode().len() + crate::mldsa::PUBLIC_KEY_BYTES
                    == pq_transaction(&seed, 1, true, false).encode().len()
            );
            assert_eq!(Executive::apply_extrinsic(known), Ok(Ok(())));
            genesis::chain::Phase::<Runtime>::put(genesis::chain::ChainPhase::Operation);
            assert_eq!(
                Executive::apply_extrinsic(pq_transaction(&seed, 2, false, false)),
                Ok(Ok(()))
            );
            let unknown_seed = [0x46; 32];
            let unknown = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&unknown_seed)));
            let _ = Balances::make_free_balance_be(&unknown, 100_000);
            assert!(
                Executive::apply_extrinsic(pq_transaction(&unknown_seed, 0, false, false)).is_err()
            );
            assert_eq!(
                Executive::apply_extrinsic(pq_transaction(&unknown_seed, 0, true, false)),
                Ok(Ok(()))
            );
            assert_eq!(crate::extrinsic::PqPublicKey::get(&account), Some(public));
        });
    }

    #[test]
    fn sr_uses_only_v5_and_is_rejected_in_operation() {
        new_test_ext().execute_with(|| {
            let pair = sr25519::Pair::from_seed(&[0x51; 32]);
            let account = AccountId::new(pair.public().0);
            let _ = Balances::make_free_balance_be(&account, 100_000);
            let call = RuntimeCall::System(frame_system::Call::remark { remark: vec![1] });
            let transaction =
                crate::Transaction::build_signed_extrinsic_local(call, System::block_hash(0), 0, &pair);
            let encoded = transaction.encode();
            let mut body = encoded.as_slice();
            let _ = codec::Compact::<u32>::decode(&mut body).unwrap();
            assert_eq!(&body[..2], &[0x45, 1]);
            assert_eq!(
                <UncheckedExtrinsic as sp_runtime::traits::ExtrinsicMetadata>::VERSIONS,
                &[5]
            );
            assert!(Executive::validate_transaction(
                TransactionSource::External,
                transaction.clone(),
                System::block_hash(0)
            )
            .is_ok());
            genesis::chain::Phase::<Runtime>::put(genesis::chain::ChainPhase::Operation);
            assert!(Executive::apply_extrinsic(transaction).is_err());
            assert!(!crate::extrinsic::PqPublicKey::contains_key(account));
        });
    }

    #[test]
    fn no_outer_signature_or_unregistered_native_pipeline_is_accepted() {
        use sp_runtime::traits::Checkable;
        new_test_ext().execute_with(|| {
            let pair = sr25519::Pair::from_seed(&[0x51; 32]);
            let call = RuntimeCall::System(frame_system::Call::remark { remark: vec![1] });
            let malformed: UncheckedExtrinsic = generic::UncheckedExtrinsic::from_parts(
                call.clone(),
                Preamble::Signed(
                    TransactionAddress::Id(AccountId::new(pair.public().0)),
                    pair.sign(b"reject").into(),
                    extra(0),
                ),
            )
            .into();
            assert!(malformed
                .check(&frame_system::ChainContext::<Runtime>::default())
                .is_err());
            let missing: UncheckedExtrinsic = generic::UncheckedExtrinsic::from_parts(
                call,
                Preamble::General(ExtensionVariant::V0(extra(0))),
            )
            .into();
            assert!(missing
                .check(&frame_system::ChainContext::<Runtime>::default())
                .is_err());
        });
    }

    #[test]
    fn default_metadata_api_exposes_the_exact_v16_v5_contract() {
        let actual = crate::apis::api::dispatch("Metadata_metadata", &[]).expect("metadata API must exist");
        let expected = Runtime::metadata_at_version(16).expect("V16 must exist").encode();
        assert_eq!(actual, expected);
    }

    #[test]
    fn sr_v5_transfer_keeps_the_original_amount_fee_nonce_and_key_storage() {
        new_test_ext().execute_with(|| {
            let pair = sr25519::Pair::from_seed(&[0x51; 32]);
            let source = AccountId::new(pair.public().0); let recipient = AccountId::new([0x69; 32]);
            let _ = Balances::make_free_balance_be(&source, 100_000);
            let _ = Balances::make_free_balance_be(&recipient, 1_000);
            let call = RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                beneficiary_account_id: recipient.clone(), amount: 1, remark: Vec::new().try_into().unwrap(),
            });
            let transaction = crate::Transaction::build_signed_extrinsic_local(call, System::block_hash(0), 0, &pair);
            assert_eq!(Executive::apply_extrinsic(transaction.clone()), Ok(Ok(())));
            assert_eq!(Balances::free_balance(&source), 100_000 - 1 - genesis::core_const::calculate_onchain_fee(1));
            assert_eq!(Balances::free_balance(&recipient), 1_001);
            assert_eq!(System::account_nonce(&source), 1);
            assert!(!crate::extrinsic::PqPublicKey::contains_key(&source));
            assert!(Executive::apply_extrinsic(transaction).is_err());
        });
    }

    #[test]
    fn ethereum_general_transport_keeps_the_sdk_validation_path() {
        use sp_runtime::traits::Checkable;
        use sp_runtime::transaction_validity::{InvalidTransaction, TransactionValidityError};
        // 仅构造不可通过Ethereum解码的公开负例；确认抵达SDK检查而非普通原生认证闸门。 / Only construct a public negative instance that cannot be decoded through Ethereum; confirm that it reaches the SDK inspection instead of the ordinary native authentication gate.
        let call = RuntimeCall::decode(&mut &[35u8, 0, 4, 0][..]).unwrap();
        let transaction: UncheckedExtrinsic = generic::UncheckedExtrinsic::from_parts(call,
            Preamble::General(ExtensionVariant::V0(extra(0)))).into();
        assert!(matches!(transaction.check(&frame_system::ChainContext::<Runtime>::default()),
            Err(TransactionValidityError::Invalid(InvalidTransaction::Call))));
    }

}
