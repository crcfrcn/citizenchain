// 节点密钥解析、登记校验和换钥流程回归。 / Node key parsing, registration, and rotation regression.

macro_rules! test_key_proof {
    () => {
        // 验证密钥字节和CID编码的准确长度及非法输入拒绝。 / Verify the exact length of the key byte and CID encoding and the illegal input rejection.

        use super::*;

        #[test]
        fn key_bytes_accept_exact_width_and_reject_bad_hex_or_length() {
            assert_eq!(
                decode_hex_32(&format!("0x{}", "11".repeat(32)), "public").unwrap(),
                [17u8; 32]
            );
            for input in ["11".repeat(31), "11".repeat(33), "gg".repeat(32)] {
                assert!(decode_hex_32(&input, "public").is_err());
            }
        }

        #[test]
        fn cid_scale_obeys_empty_and_maximum_boundaries() {
            use codec::DecodeAll;
            let maximum = genesis::core_const::CID_NUMBER_MAX_BYTES as usize;
            assert!(cid_scale("").is_err());
            assert!(cid_scale(&"a".repeat(maximum + 1)).is_err());
            let encoded = cid_scale(&"a".repeat(maximum)).unwrap();
            assert_eq!(
                Vec::<u8>::decode_all(&mut encoded.as_slice()).unwrap(),
                vec![b'a'; maximum]
            );
        }
    };
}

macro_rules! test_key_local {
    () => {
        // 验证GRANDPA目录使用规范CID简称并拒绝重复名称字段。 / Verify that the GRANDPA directory uses the standard CID abbreviation and rejects duplicate name fields.

        use crate::key::local::load_institution_catalog;
        use crate::key::local::short_name_for_cid;
        use crate::key::local::StoredGrandpaMeta;
        use crate::key::local::CHAIN_SPEC_SRC;
        use genesis::cid::country::country_cb::COUNTRY_CB;
        use std::collections::HashSet;

        #[test]
        fn every_grandpa_cid_uses_runtime_short_name_without_duplicate_catalog_name() {
            let document: serde_json::Value = serde_json::from_str(CHAIN_SPEC_SRC).unwrap();
            let catalog = document["properties"]["institutionCatalog"].to_string();
            assert!(!catalog.contains(concat!("authority", "NodeLabel")));
            assert!(!catalog.contains("shortName"));
            let short_names = COUNTRY_CB
                .iter()
                .map(|entry| {
                    let actual = short_name_for_cid(entry.cid_number)
                        .expect("每个 NRC/PRC CID 都必须匹配一个权威节点");
                    assert_eq!(actual, entry.short_name);
                    actual
                })
                .collect::<HashSet<_>>();
            assert_eq!(short_names.len(), COUNTRY_CB.len());
            assert_eq!(load_institution_catalog().unwrap().len(), COUNTRY_CB.len());
        }

        #[test]
        fn old_duplicate_name_field_is_rejected_instead_of_silently_accepted() {
            let old_field = concat!("authority", "NodeLabel");
            let raw = format!(r#"{{"{old_field}":"旧名称","public_key":null}}"#);
            assert!(serde_json::from_str::<StoredGrandpaMeta>(&raw).is_err());
        }

        #[test]
        fn catalog_uses_cids_without_any_static_public_key_copy() {
            let rows: serde_json::Value = serde_json::from_str(CHAIN_SPEC_SRC).unwrap();
            let rows = rows
                .pointer("/properties/institutionCatalog")
                .unwrap()
                .as_array()
                .unwrap();
            assert_eq!(rows.len(), 44);
            for row in rows {
                assert!(row.get("grandpa_public_key").is_none());
                assert!(row.get("cidNumber").and_then(|v| v.as_str()).is_some());
            }
        }
        #[test]
        fn registered_public_key_requires_exact_chain_forward_and_reverse_indices() {
            use codec::Encode;
            use std::collections::BTreeMap;
            let public = [7u8; 32];
            let cid = COUNTRY_CB[0].cid_number;
            let reverse = nodedesktop::storage::to_hex(&nodedesktop::storage::blake2_map(
                b"Manage",
                b"GrandpaKeyOwnerByKey",
                &public.encode(),
            ));
            let forward = nodedesktop::storage::to_hex(&nodedesktop::storage::blake2_map(
                b"Manage",
                b"CurrentGrandpaKeys",
                &cid.as_bytes().to_vec().encode(),
            ));
            let mut rows = BTreeMap::from([
                (
                    reverse.clone(),
                    format!("0x{}", hex::encode(cid.as_bytes().to_vec().encode())),
                ),
                (
                    forward.clone(),
                    format!("0x{}", hex::encode(public.encode())),
                ),
            ]);
            let key = format!("0x{}", hex::encode(public));
            assert_eq!(
                super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).unwrap(),
                Some(cid.into())
            );
            rows.insert(forward.clone(), format!("0x{}", hex::encode([8u8; 32])));
            assert!(super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).is_err());
            rows.remove(&forward);
            assert!(super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).is_err());
            rows.clear();
            assert_eq!(
                super::registered_owner(&key, |k| Ok(rows.get(k).cloned())).unwrap(),
                None
            );
        }

        #[test]
        fn national_catalog_rejects_disabled_missing_duplicate_or_invalid_entries() {
            use crate::key::local::parse_institution_catalog_from_spec;
            let original: serde_json::Value = serde_json::from_str(CHAIN_SPEC_SRC).unwrap();
            assert!(parse_institution_catalog_from_spec("{broken").is_err());
            for (path, value) in [
                ("/id", serde_json::json!("citizenchain-ad")),
                ("/properties/enabled", serde_json::json!(false)),
                ("/properties/countryCode", serde_json::json!("AD")),
                ("/properties/institutionCatalog", serde_json::Value::Null),
                ("/properties/institutionCatalog", serde_json::json!([])),
                (
                    "/properties/institutionCatalog/0/peerId",
                    serde_json::json!("bad-peer"),
                ),
                (
                    "/properties/institutionCatalog/0/role",
                    serde_json::json!("invalid"),
                ),
            ] {
                let mut changed = original.clone();
                *changed.pointer_mut(path).unwrap() = value;
                assert!(
                    parse_institution_catalog_from_spec(&changed.to_string()).is_err(),
                    "{path}"
                );
            }
            let mut duplicate = original.clone();
            let rows = duplicate["properties"]["institutionCatalog"]
                .as_array_mut()
                .unwrap();
            rows.push(rows[0].clone());
            assert!(parse_institution_catalog_from_spec(&duplicate.to_string()).is_err());
            let mut extra = original;
            extra["properties"]["institutionCatalog"][0]["unknown"] = true.into();
            assert!(parse_institution_catalog_from_spec(&extra.to_string()).is_err());
        }
    };
}

macro_rules! test_key_request {
    () => {
        // 验证两类GRANDPA更换调用符合Runtime编码合同。 / Verify that the two types of GRANDPA replacement calls comply with the Runtime coding contract.

        use crate::key::proof::build_runtime_call;
        use codec::DecodeAll;

        #[test]
        fn grandpa_key_call_indices_follow_manage_and_preserve_both_proofs() {
            use entitybase::configuration::{GovernanceMode, RoleApproval};
            use sp_core::H256;
            use sp_runtime::AccountId32;
            use manage::{GrandpaKeyChange, GrandpaKeyChangeKind, GrandpaKeyProofPayload};
            let proof = GrandpaKeyProofPayload {
                genesis_hash: H256::repeat_byte(1),
                actor_cid_number: b"LN001-NRC0G-944805165-2026".to_vec().try_into().unwrap(),
                actor_role_code: b"LR".to_vec().try_into().unwrap(),
                initiator_account_id: AccountId32::new([2; 32]),
                old_public_key: [3; 32],
                new_public_key: [4; 32],
                current_set_id: 1,
                proof_nonce: 0,
                proof_expires_at: 60,
                change_kind: GrandpaKeyChangeKind::RoutineRotation,
            };
            let change = GrandpaKeyChange {
                mode: GovernanceMode::LrAdministrators,
                expected: [9; 32],
                new_public_key: proof.new_public_key,
                proof_nonce: 0,
                proof_expires_at: 60,
            };
            let approvals = [RoleApproval {
                role: b"LR".to_vec(),
                signer: proof.initiator_account_id.clone(),
                signature: vec![6; 64],
            }];
            let routine = build_runtime_call(&proof, &change, Some([7; 64]), [8; 64], &approvals);
            assert_eq!(&routine[..2], &[15, 2]);
            let runtime::RuntimeCall::Manage(manage::Call::grandpakey_change {
                old_signature,
                new_signature,
                approvals,
                ..
            }) = runtime::RuntimeCall::decode_all(&mut routine.as_slice()).unwrap()
            else {
                panic!("正常换钥调用编码错误")
            };
            assert_eq!(old_signature, [7; 64]);
            assert_eq!(new_signature, [8; 64]);
            let emergency = build_runtime_call(&proof, &change, None, [8; 64], &approvals);
            assert_eq!(&emergency[..2], &[15, 3]);
            assert!(matches!(
                runtime::RuntimeCall::decode_all(&mut emergency.as_slice()).unwrap(),
                runtime::RuntimeCall::Manage(manage::Call::emergency_grandpakey_change { .. })
            ));
        }

        #[test]
        fn settings_preserve_stopped_and_running_node_call_order() {
            use crate::key::settings::apply_change;
            use std::cell::RefCell;
            for (running, expected) in [
                (false, vec!["save"]),
                (true, vec!["save", "stop", "start", "verify"]),
            ] {
                let calls = RefCell::new(Vec::new());
                let call = |name| {
                    calls.borrow_mut().push(name);
                    Ok(())
                };
                apply_change(
                    running,
                    || call("save"),
                    || call("stop"),
                    || call("start"),
                    || call("verify"),
                    || call("restore"),
                )
                .unwrap();
                assert_eq!(*calls.borrow(), expected);
            }
        }

        #[test]
        fn settings_failures_restore_exact_original_restart_and_audit_semantics() {
            use crate::key::settings::apply_change;
            use std::cell::RefCell;
            for (failures, expected, rollback_failed) in [
                (vec!["save"], vec!["save", "restore"], false),
                (vec!["stop1"], vec!["save", "stop1", "restore"], false),
                (
                    vec!["start1"],
                    vec!["save", "stop1", "start1", "stop2", "restore", "start2"],
                    false,
                ),
                (
                    vec!["verify"],
                    vec![
                        "save", "stop1", "start1", "verify", "stop2", "restore", "start2",
                    ],
                    false,
                ),
                (
                    vec!["verify", "stop2"],
                    vec![
                        "save", "stop1", "start1", "verify", "stop2", "restore", "start2",
                    ],
                    false,
                ),
                (
                    vec!["verify", "restore"],
                    vec!["save", "stop1", "start1", "verify", "stop2", "restore"],
                    true,
                ),
                (
                    vec!["verify", "start2"],
                    vec![
                        "save", "stop1", "start1", "verify", "stop2", "restore", "start2",
                    ],
                    true,
                ),
            ] {
                let calls = RefCell::new(Vec::new());
                let mut starts = 0;
                let mut stops = 0;
                let call = |name: &str| {
                    calls.borrow_mut().push(name.to_owned());
                    if failures.contains(&name) {
                        Err(name.to_owned())
                    } else {
                        Ok(())
                    }
                };
                let error = apply_change(
                    true,
                    || call("save"),
                    || {
                        stops += 1;
                        call(&format!("stop{stops}"))
                    },
                    || {
                        starts += 1;
                        call(&format!("start{starts}"))
                    },
                    || call("verify"),
                    || call("restore"),
                )
                .unwrap_err();
                assert_eq!(*calls.borrow(), expected);
                assert_eq!(error.rollback_failed, rollback_failed);
                assert!(error.detail.contains(failures[0]));
                if failures.contains(&"restore") {
                    assert!(error.detail.contains("回滚旧配置失败：restore"));
                }
                if failures.contains(&"start2") {
                    assert!(error
                        .detail
                        .contains("恢复旧配置后重新启动节点失败：start2"));
                }
            }
        }

        #[test]
        fn rotation_keeps_finalized_authority_checks_and_submitted_expiry_boundaries() {
            use crate::key::rotation::{next_action, Action};
            assert_eq!(
                next_action(true, true, false, false, 61, 60),
                Action::Finalize
            );
            // A submitted rotation can outlive the signer session. The old key
            // is removed only when the original candidate becomes the sole active key.
            assert_eq!(next_action(true, true, false, true, u64::MAX, 60), Action::Finalize);
            for (matches, new_active, old_active) in [
                (false, true, false),
                (true, false, false),
                (true, true, true),
            ] {
                assert_eq!(
                    next_action(matches, new_active, old_active, false, 60, 60),
                    Action::Wait
                );
                assert_eq!(
                    next_action(matches, new_active, old_active, false, 61, 60),
                    Action::Discard
                );
                assert_eq!(
                    next_action(matches, new_active, old_active, true, u64::MAX, 60),
                    Action::Wait
                );
            }
            assert_eq!(
                next_action(false, false, true, false, u64::from(u32::MAX), u32::MAX),
                Action::Wait
            );
            assert_eq!(
                next_action(false, false, true, false, u64::from(u32::MAX) + 1, u32::MAX),
                Action::Discard
            );
        }
    };
}


// 保留工作台复用的换钥调用、轮换状态和本机设置回归入口。
mod request_and_rotation {
    test_key_request!();
}
