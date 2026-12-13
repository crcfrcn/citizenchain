//! 从现行Runtime和共享类型编码跨端金标，保留历史拒绝样本及全部调用场景。 / From the current Runtime and shared type coding cross-end golden fixtures, keep the historical rejection sample and all call scenarios.

use super::*;
use codec::{DecodeAll, Encode};
use entitybase::{
    InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionAssignmentTarget,
    InstitutionGovernanceAction, InstitutionPolicyAction, InstitutionRoleMutation,
    InstitutionRoleRegistration, InstitutionRoleStatus, RolePermissionChange, RolePermissionSpec,
};
use serde_json::{json, Value};

const CID: &str = "LN001-NRC0G-944805165-2026";
const PEOPLE: [&str; 2] = ["CN220-CTZN2-198805200-2026", "CN951-CTZN1-539598435-2026"];

fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("primitives/tests/fixtures")
        .join(name)
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    format!("0x{}", hex::encode(bytes))
}

fn permission(module: &[u8]) -> RolePermissionSpec {
    RolePermissionSpec {
        business_action_id: entitybase::BusinessActionId {
            module_tag: module.to_vec(),
            action_code: 0,
        },
        operation: entitybase::RolePermissionOperation::Propose,
    }
}

fn role_mutation(registration: bool) -> InstitutionRoleMutation {
    InstitutionRoleMutation::Create {
        role_name: "财务岗".as_bytes().to_vec(),
        term_required: false,
        seats: 2,
        permissions: vec![permission(b"res-iss")],
        assignments: PEOPLE
            .iter()
            .map(|person| InstitutionAssignmentTarget {
                person_cid: person.as_bytes().to_vec(),
                term_start: 0,
                term_end: 0,
                assignment_source: if registration {
                    InstitutionAssignmentSource::Registry
                } else {
                    InstitutionAssignmentSource::InstitutionGovernance
                },
                assignment_source_ref: vec![],
                assignment_status: InstitutionAssignmentStatus::Active,
            })
            .collect(),
    }
}

const INSTITUTION_NAMES: [(&str, &str); 6] = [
    ("full_name", "合成机构全称"), ("short_name", "合成机构"),
    ("full_name_zh", "合成机构中文全称"), ("short_name_zh", "合成机构中文简称"),
    ("full_name_en", "Synthetic Institution Full Name"), ("short_name_en", "Synthetic Inst."),
];

fn institution_call(name: &str) -> RuntimeCall {
    let private = name.contains("private");
    let base = if private {
        "LN001-CCOR0-944805165-2026"
    } else {
        "LN001-CGOV0-944805165-2026"
    };
    let cid =
        if name.starts_with("configure_") || name.contains("_policy") || name.starts_with("add_") || name.starts_with("update_") {
            base
        } else {
            CID
        };
    let action = InstitutionGovernanceAction {
        role_mutations: vec![if name.starts_with("configure_") {
            InstitutionRoleMutation::Configure {
                role_code: b"R_POLICY".to_vec(),
                term_required: true,
                seats: 2,
                role_status: InstitutionRoleStatus::Active,
            }
        } else {
            role_mutation(false)
        }],
        assignment_changes: vec![],
        legal_representative_change: None,
    };
    let policy = InstitutionPolicyAction {
        permission_changes: vec![RolePermissionChange {
            role_code: b"R_POLICY".to_vec(),
            permissions: vec![permission(b"multisig")],
        }],
        threshold: Some(2),
    };
    let InstitutionRoleMutation::Create { assignments, .. } = role_mutation(true) else {
        unreachable!("registration fixture uses appointment targets");
    };
    let registration = InstitutionRoleRegistration {
        assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
            role_code: b"R_EXISTING".to_vec(),
            assignments,
        }],
    };
    macro_rules! build {
        ($module:ident, $variant:ident) => {{
            let call = if matches!(name, "register_public_institution" | "register_private_institution") {
                $module::Call::<Runtime>::register_institution {
                    cid_number: base.as_bytes().to_vec().try_into().unwrap(),
                    registration: entitybase::institution_governance::NewInstitutionRegistration {
                        names: INSTITUTION_NAMES.map(|(_, name)| name.as_bytes().to_vec()),
                        town_code: vec![], parent_cid: None,
                        representative: entitybase::LegalRepresentative {
                            family_name: "李".as_bytes().to_vec(),
                            given_name: "明".as_bytes().to_vec(),
                            person_cid: PEOPLE[0].as_bytes().to_vec(),
                        },
                    },
                    actor_cid_number: b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap(),
                    actor_role_code: b"RCHAIR".to_vec().try_into().unwrap(),
                }
            } else if name.starts_with("update_") {
                $module::Call::<Runtime>::update_institution_info {
                    cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
                    full_name: INSTITUTION_NAMES[0].1.as_bytes().to_vec().try_into().unwrap(),
                    short_name: INSTITUTION_NAMES[1].1.as_bytes().to_vec().try_into().unwrap(),
                    full_name_zh: INSTITUTION_NAMES[2].1.as_bytes().to_vec().try_into().unwrap(),
                    short_name_zh: INSTITUTION_NAMES[3].1.as_bytes().to_vec().try_into().unwrap(),
                    full_name_en: INSTITUTION_NAMES[4].1.as_bytes().to_vec().try_into().unwrap(),
                    short_name_en: INSTITUTION_NAMES[5].1.as_bytes().to_vec().try_into().unwrap(),
                    actor_cid_number: b"ZS001-FRG07-249474503-2026".to_vec(),
                    actor_role_code: b"RCHAIR".to_vec(),
                }
            } else if name.starts_with("register_") {
                $module::Call::<Runtime>::register_institution_roles {
                    cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
                    action: registration,
                    actor_cid_number: b"ZS001-FRG07-249474503-2026".to_vec(),
                    actor_role_code: b"RCHAIR".to_vec(),
                    expected_state_hash: [0xab; 32],
                }
            } else if name.starts_with("configure_") {
                let is_policy = name.ends_with("_policy");
                $module::Call::<Runtime>::configure_institution {
                    cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
                    role_code: b"LR".to_vec().try_into().unwrap(),
                    request: entitybase::institution_governance::ConfigurationRequest {
                        change: entitybase::institution_governance::InstitutionConfiguration {
                            role_mutations: if is_policy { vec![] } else { action.role_mutations },
                            assignment_changes: vec![],
                            policy: is_policy.then_some(policy),
                            payout: None,
                        },
                        expected: [9; 32],
                        expires_at: 2_000_000_000,
                    },
                    approvals: vec![],
                }
            } else if name.starts_with("add_") {
                $module::Call::<Runtime>::propose_add_institution_account {
                    cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
                    account_names: vec!["业务账户".as_bytes().to_vec().try_into().unwrap()]
                        .try_into()
                        .unwrap(),
                    proposer_role_code: b"R_GOV".to_vec().try_into().unwrap(),
                }
            } else {
                $module::Call::<Runtime>::propose_institution_governance {
                    cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
                    action,
                    actor_cid_number: cid.as_bytes().to_vec(),
                    proposer_role_code: b"RCHAIR".to_vec().try_into().unwrap(),
                }
            };
            RuntimeCall::$variant(call)
        }};
    }
    if private {
        build!(privateentity, PrivateEntity)
    } else {
        build!(publicentity, PublicEntity)
    }
}

fn call_for(name: &str) -> RuntimeCall {
    match name {
        "cast_referendum" => RuntimeCall::JointVote(jointvote::Call::cast_referendum {
            proposal_id: 99,
            approve: true,
        }),
        "propose_issuance" => {
            RuntimeCall::ResolutionIssue(resolutionissue::Call::propose_issuance {
                actor_cid_number: CID.as_bytes().to_vec().try_into().unwrap(),
                proposer_role_code: b"COMMITTEE_MEMBER".to_vec().try_into().unwrap(),
                reason: "紧急救灾".as_bytes().to_vec().try_into().unwrap(),
                total_amount: 50_000_000,
                allocations: [0xa1, 0xa2]
                    .into_iter()
                    .map(|byte| resolutionissue::proposal::RecipientAmount {
                        recipient_account_id: AccountId::from([byte; 32]),
                        amount: 0,
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            })
        }
        "batch" | "batch_all" | "force_batch" => {
            let calls = (0..8)
                .map(|_| {
                    RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                        beneficiary_account_id: AccountId::from([0xaa; 32]),
                        amount: 10_500,
                        remark: "转账".as_bytes().to_vec().try_into().unwrap(),
                    })
                })
                .collect();
            RuntimeCall::Utility(match name {
                "batch" => pallet_utility::Call::batch { calls },
                "batch_all" => pallet_utility::Call::batch_all { calls },
                _ => pallet_utility::Call::force_batch { calls },
            })
        }
        "register_public_institution"
        | "register_private_institution"
        | "update_public_institution_info"
        | "update_private_institution_info"
        | "propose_public_institution_governance"
        | "register_public_institution_roles"
        | "propose_private_institution_governance"
        | "register_private_institution_roles"
        | "configure_public_institution_policy"
        | "configure_public_institution_role"
        | "add_public_institution_account"
        | "configure_private_institution_policy"
        | "configure_private_institution_role"
        | "add_private_institution_account" => institution_call(name),
        _ => panic!("未登记的调用金标场景：{name}"),
    }
}

fn encode_calls(value: &mut Value) {
    assert_eq!(value["cases"].as_array().unwrap().len(), 9);
    assert_eq!(value["institution_extensions"].as_array().unwrap().len(), 6);
    value["institution_names"] = Value::Array([("update_public_institution_info", 30), ("update_private_institution_info", 31)]
        .into_iter().map(|(name, pallet)| {
            let mut fields: serde_json::Map<String, Value> = INSTITUTION_NAMES.into_iter()
                .map(|(key, value)| (key.into(), json!(value))).collect();
            fields.insert("cid_number".into(), json!(if pallet == 30 { "LN001-CGOV0-944805165-2026" } else { "LN001-CCOR0-944805165-2026" }));
            fields.insert("actor_cid_number".into(), json!("ZS001-FRG07-249474503-2026"));
            fields.insert("actor_role_code".into(), json!("RCHAIR"));
            json!({"name": name, "pallet_index": pallet, "call_index": 6, "fields": fields})
        }).collect());
    value["institution_registrations"] = Value::Array(
        [("register_public_institution", 30), ("register_private_institution", 31)]
            .into_iter().map(|(name, pallet)| {
                let mut fields: serde_json::Map<String, Value> = INSTITUTION_NAMES.into_iter()
                    .map(|(key, value)| (key.into(), json!(value))).collect();
                fields.insert("cid_number".into(), json!(if pallet == 30 { "LN001-CGOV0-944805165-2026" } else { "LN001-CCOR0-944805165-2026" }));
                fields.insert("actor_cid_number".into(), json!("ZS001-FRG07-249474503-2026"));
                fields.insert("actor_role_code".into(), json!("RCHAIR"));
                fields.insert("representative_family_name".into(), json!("李"));
                fields.insert("representative_given_name".into(), json!("明"));
                fields.insert("representative_person_cid".into(), json!(PEOPLE[0]));
                json!({"name": name, "pallet_index": pallet, "call_index": 12, "fields": fields})
            }).collect()
    );
    use entitybase::institution_governance::{
        configuration_message, ConfigurationRequest, ConfigurationSigner, InstitutionConfiguration,
        InstitutionPayoutPolicy,
    };
    let genesis: [u8; 32] = hex::decode("18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd")
        .unwrap().try_into().unwrap();
    let cid = b"LN001-CGOV0-944805165-2026".as_slice();
    let role = b"R_POLICY".to_vec();
    let request = ConfigurationRequest {
        change: InstitutionConfiguration {
            role_mutations: vec![InstitutionRoleMutation::Configure {
                role_code: role.clone(), term_required: true, seats: 2,
                role_status: InstitutionRoleStatus::Active,
            }],
            assignment_changes: vec![],
            policy: Some(InstitutionPolicyAction {
                permission_changes: vec![RolePermissionChange {
                    role_code: role.clone(), permissions: vec![permission(b"multisig")],
                }],
                threshold: Some(2),
            }),
            payout: Some(InstitutionPayoutPolicy { roles: vec![role], threshold: 2 }),
        },
        expected: [9; 32],
        expires_at: 2_000_000_000,
    };
    let signer = ConfigurationSigner { role: b"LR".to_vec(), person: PEOPLE[0].as_bytes().to_vec() };
    value["institution_configuration_approval"] = json!({
        "expected_payload_hex": hex(&(genesis, cid, &request, &signer).encode()),
        "expected_digest_hex": hex(&configuration_message(&genesis, cid, &request, &signer)),
    });
    let mut names = std::collections::BTreeSet::new();
    for group in ["cases", "institution_extensions", "institution_names", "institution_registrations"] {
        for row in value[group].as_array_mut().unwrap() {
            assert!(names.insert(row["name"].as_str().unwrap().to_owned()));
            let bytes = call_for(row["name"].as_str().unwrap()).encode();
            assert_eq!(u64::from(bytes[0]), row["pallet_index"].as_u64().unwrap());
            assert_eq!(u64::from(bytes[1]), row["call_index"].as_u64().unwrap());
            assert_eq!(
                RuntimeCall::decode_all(&mut bytes.as_slice())
                    .unwrap()
                    .encode(),
                bytes
            );
            row["expected_call_data_hex"] = json!(hex(&bytes));
            row["expected_byte_length"] = json!(bytes.len());
        }
    }
    for row in value["rejected_calls"].as_array().unwrap() {
        let raw = row["expected_call_data_hex"]
            .as_str()
            .unwrap()
            .trim_start_matches("0x");
        assert!(
            RuntimeCall::decode_all(&mut hex::decode(raw).unwrap().as_slice()).is_err(),
            "retired call layout accepted"
        );
    }
}

fn encode_permissions(value: &mut Value) {
    use engingcore::types::{
        AuthorizationSubject, BusinessActionId, CidNumber, InstitutionVoteTicket, RoleCode,
        RoleSubject, VotePlanOf, VotingEngineKind,
    };
    let subject = |cid: &str, role: &[u8]| RoleSubject::<CidNumber, RoleCode> {
        cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
        role_code: role.to_vec().try_into().unwrap(),
    };
    let role = subject(CID, b"COMMITTEE_MEMBER");
    let action = BusinessActionId {
        module_tag: b"res-iss".to_vec().try_into().unwrap(),
        action_code: 0,
    };
    let permission = entitybase::RoleBusinessPermission {
        role_subject: role.clone(),
        business_action_id: action.clone(),
        operation: entitybase::RolePermissionOperation::Propose,
    };
    let personal = AuthorizationSubject::<CidNumber, RoleCode, AccountId>::PersonalMultisig(
        AccountId::from([7; 32]),
    );
    let plan = VotePlanOf::<AccountId> {
        business_action_id: action.clone(),
        proposal_owner: b"res-iss".to_vec().try_into().unwrap(),
        proposer_subject: AuthorizationSubject::Institution(role.clone()),
        voter_subjects: vec![
            AuthorizationSubject::Institution(role.clone()),
            AuthorizationSubject::Institution(subject(
                "ZS001-PRC0E-016974075-2026",
                b"COMMITTEE_MEMBER",
            )),
            AuthorizationSubject::Institution(subject("ZS001-PRB08-233384677-2026", b"DIRECTOR")),
        ]
        .try_into()
        .unwrap(),
        voting_engine: VotingEngineKind::Joint,
        business_object_hash: [0xab; 32],
    };
    let bytes = [
        role.encode(),
        action.encode(),
        permission.encode(),
        personal.encode(),
        plan.encode(),
    ];
    assert_eq!(value["cases"].as_array().unwrap().len(), bytes.len());
    for (row, encoded) in value["cases"].as_array_mut().unwrap().iter_mut().zip(bytes) {
        row["encoded_hex"] = json!(hex::encode(encoded));
    }
    let voters: frame_support::BoundedVec<
        CidNumber,
        <Runtime as engingcore::Config>::MaxSnapshotVoters,
    > = PEOPLE
        .iter()
        .map(|person| person.as_bytes().to_vec().try_into().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let ticket = InstitutionVoteTicket {
        role_subject: role,
        person_cid: voters[0].clone(),
    };
    value["role_voters"] = json!({"cid_number":CID,"role_code":"COMMITTEE_MEMBER", "person_cids":PEOPLE,
        "voters_hex":hex(voters.encode()), "original_ticket_hex":hex(ticket.encode())});
    for key in ["self_call_hex", "registry_call_hex"] {
        let raw = value["rejected_legacy"][key]
            .as_str()
            .unwrap()
            .trim_start_matches("0x");
        let bytes = hex::decode(raw).unwrap();
        assert!(
            RuntimeCall::decode_all(&mut bytes.as_slice()).is_err(),
            "retired call accepted: {key}"
        );
    }
    let raw = value["rejected_legacy"]["governance_action_hex"]
        .as_str()
        .unwrap()
        .trim_start_matches("0x");
    assert!(
        InstitutionGovernanceAction::decode_all(&mut hex::decode(raw).unwrap().as_slice()).is_err()
    );
}

fn encode_binary(value: &mut Value) {
    use primitives::sign::{binary_domain_prefix, clearing_decrypt_payload, role_access_payload};
    assert_eq!(value["domain"].as_str(), Some("GMB"));
    let tags: std::collections::BTreeSet<_> = value["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["op_tag"].as_str().unwrap())
        .collect();
    assert_eq!(value["vectors"].as_array().unwrap().len(), 2);
    assert_eq!(tags, ["0x18", "0x19"].into_iter().collect());
    for row in value["vectors"].as_array_mut().unwrap() {
        let input = &row["sample_inputs"];
        let cid = input["cid_number"].as_str().unwrap().as_bytes();
        let public: [u8; 32] = hex::decode(input["pubkey_hex"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let nonce: [u8; 16] = hex::decode(input["nonce_hex"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let timestamp = input["timestamp"].as_u64().unwrap();
        let tag = u8::from_str_radix(row["op_tag"].as_str().unwrap().trim_start_matches("0x"), 16)
            .unwrap();
        let payload = match tag {
            0x18 => {
                let code: [u8; 4] = hex::decode(input["institution_code_hex"].as_str().unwrap())
                    .unwrap()
                    .try_into()
                    .unwrap();
                role_access_payload(
                    cid,
                    &code,
                    input["kind"].as_u64().unwrap() as u8,
                    &public,
                    timestamp,
                    &nonce,
                )
                .unwrap()
            }
            0x19 => clearing_decrypt_payload(cid, &public, timestamp, &nonce).unwrap(),
            _ => panic!("unregistered binary fixture"),
        };
        row["prefix_hex"] = json!(hex::encode(binary_domain_prefix(tag)));
        row["total_len"] = json!(payload.len());
        row["payload_hex"] = json!(hex::encode(payload));
    }
}

#[test]
fn runtime_fixture_contracts() {
    let mut names: Vec<_> = std::fs::read_dir(fixture_path(""))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "account.json",
            "binary.json",
            "call.json",
            "domain.json",
            "permission.json",
            "scale.json"
        ]
    );
    for (name, generate) in [
        ("call.json", encode_calls as fn(&mut Value)),
        ("permission.json", encode_permissions),
        ("binary.json", encode_binary),
    ] {
        let path = fixture_path(name);
        let before: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut actual = before.clone();
        generate(&mut actual);
        if std::env::var("RUNTIME_GOLDEN_UPDATE").as_deref() == Ok("1") {
            std::fs::write(&path, serde_json::to_string_pretty(&actual).unwrap() + "\n").unwrap();
        } else {
            assert_eq!(
                actual, before,
                "canonical fixture differs from actual Runtime types: {name}"
            );
        }
    }
}

/// 独立SCALE字节金标固定29号上游调用，不改既有钱包组。 / Independent SCALE vectors pin upstream index-29 calls without changing existing wallet groups.
#[test]
fn exchange_call_golden_contracts() {
    use crate::configs::ExchangeAsset;
    let pair = || {
        (
            Box::new(ExchangeAsset::Native),
            Box::new(ExchangeAsset::WithId(42)),
        )
    };
    let recipient = AccountId::new([0xab; 32]);
    let (a, b) = pair();
    let calls = [
        pallet_asset_conversion::Call::create_pool {
            asset1: a,
            asset2: b,
        },
        {
            let (a, b) = pair();
            pallet_asset_conversion::Call::add_liquidity {
                asset1: a,
                asset2: b,
                amount1_desired: 10_000,
                amount2_desired: 20_000,
                amount1_min: 9_000,
                amount2_min: 18_000,
                mint_to: recipient.clone(),
            }
        },
        {
            let (a, b) = pair();
            pallet_asset_conversion::Call::remove_liquidity {
                asset1: a,
                asset2: b,
                lp_token_burn: 1_000,
                amount1_min_receive: 1,
                amount2_min_receive: 1,
                withdraw_to: recipient.clone(),
            }
        },
        {
            let (a, b) = pair();
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![a, b],
                amount_in: 10_000,
                amount_out_min: 1,
                send_to: recipient.clone(),
                keep_alive: true,
            }
        },
        {
            let (a, b) = pair();
            pallet_asset_conversion::Call::swap_tokens_for_exact_tokens {
                path: vec![b, a],
                amount_out: 1_000,
                amount_in_max: 10_000,
                send_to: recipient,
                keep_alive: true,
            }
        },
        {
            let (a, b) = pair();
            pallet_asset_conversion::Call::touch {
                asset1: a,
                asset2: b,
            }
        },
    ];
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(fixture_path("call.json")).unwrap()).unwrap();
    let rows = fixture["exchange"].as_array().unwrap();
    assert_eq!(rows.len(), calls.len());
    for (call, row) in calls.into_iter().zip(rows) {
        let call = RuntimeCall::AssetConversion(call);
        let raw = call.encode();
        assert_eq!(hex(&raw), row["expected_call_data_hex"]);
        assert_eq!(
            raw.len(),
            row["expected_byte_length"].as_u64().unwrap() as usize
        );
        assert_eq!(raw[0] as u64, row["pallet_index"]);
        assert_eq!(raw[1] as u64, row["call_index"]);
        assert_eq!(
            RuntimeCall::decode_all(&mut raw.as_slice())
                .unwrap()
                .encode(),
            raw
        );
    }
}

#[test]
fn direct_institution_registration_weights_cover_benchmarks_and_fit_normal_dispatch() {
    use frame_support::{dispatch::GetDispatchInfo, weights::Weight};

    let fixture: Value = serde_json::from_str(include_str!("institution-registration-weights.json"))
        .expect("valid registration benchmark fixture");
    let number = |value: &Value, field: &str| {
        value[field].as_u64().expect("numeric benchmark field")
    };
    let db = <Runtime as frame_system::Config>::DbWeight::get();
    let blocks = crate::configs::RuntimeBlockWeights::get();
    for (pallet, action) in [
        ("publicentity", "register_public_institution"),
        ("privateentity", "register_private_institution"),
    ] {
        let call = call_for(action);
        let dispatch = call.get_dispatch_info();
        let bounds = &fixture[pallet]["charged"];
        let guard = &fixture["registration_guard_surcharge"][pallet];
        let expected = Weight::from_parts(number(bounds, "ref_time_ps"), number(bounds, "proof_bytes"))
            .saturating_add(db.reads_writes(number(bounds, "reads"), number(bounds, "writes")))
            .saturating_add(Weight::from_parts(number(guard, "ref_time_ps"), number(guard, "proof_bytes")))
            .saturating_add(db.reads_writes(number(guard, "reads"), number(guard, "writes")));

        let profiles = fixture[pallet]["profiles"].as_array().expect("benchmark profiles");
        assert_eq!(profiles.len(), 3, "FRG, CREG and branch profiles for {pallet}");
        for sample in profiles {
            assert!(number(bounds, "ref_time_ps") >= number(sample, "ref_time_ps"));
            assert!(number(bounds, "proof_bytes") >= number(sample, "estimated_proof_bytes"));
            assert!(number(bounds, "reads") >= number(sample, "reads"));
            assert!(number(bounds, "writes") >= number(sample, "writes"));
        }
        assert_eq!(dispatch.call_weight, expected, "{action}");
        assert!(
            dispatch.total_weight().all_lte(blocks.get(dispatch.class).max_extrinsic.expect("normal limit")),
            "{action} must fit the normal dispatch class"
        );
    }
}

#[test]
fn citizenpay_calls_match_shared_review_vectors() {
    use citizenpay::{Call, InstitutionActor, Interval, Party, RecipientSubject};
    let scale_info::TypeDef::Variant(calls) = <Call<Runtime> as scale_info::TypeInfo>::type_info().type_def else {
        panic!("CitizenPay calls must have variant metadata");
    };
    assert!(calls.variants.iter().all(|call| !(3..=5).contains(&call.index)));
    let payer = AccountId::new([0x11; 32]);
    let authorization = [0x33; 32];
    let actor = Some(InstitutionActor {
        cid: b"LN001-NRC0G-944805165-2026".to_vec().try_into().unwrap(),
        role: b"RCHAIR".to_vec().try_into().unwrap(),
    });
    let fixture: Value = serde_json::from_str(include_str!("../primitives/tests/fixtures/call.json")).unwrap();
    let rows = fixture["citizenpay"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    for row in rows {
        let cid = row["recipient_cid"].as_str().unwrap().as_bytes();
        let raw_recipient = if row["recipient_kind"] == "person" {
            primitives::account_derive::derive_personal_pay_account(cid, primitives::core_const::CC58_FORMAT).unwrap()
        } else {
            primitives::account_derive::AccountKind::InstitutionPay { cid_number: cid }
                .derive(primitives::core_const::CC58_FORMAT)
        };
        let recipient = AccountId::new(raw_recipient);
        let subject = if row["recipient_kind"] == "person" {
            RecipientSubject::Person(cid.to_vec().try_into().unwrap())
        } else {
            RecipientSubject::Institution(cid.to_vec().try_into().unwrap())
        };
        let payer_cid = row["payer_cid"].as_str().map(|cid| cid.as_bytes().to_vec().try_into().unwrap());
        if let Some(cid) = &payer_cid {
            assert_eq!(hex(&citizenpay::cid_payment_id(cid, authorization)), row["cid_payment_id_hex"]);
        }
        let call = match row["call_index"].as_u64().unwrap() {
            0 => Call::pay_once {
                payer_account_id: payer.clone(), recipient_account_id: recipient, recipient_subject: subject, amount: 10_000,
                authorization_id: authorization, valid_until_ms: 1_800_000_000_000, actor: None, payer_cid,
            },
            1 => Call::start_recurring {
                payer_account_id: payer.clone(), recipient_account_id: recipient, recipient_subject: subject, amount: 10_000,
                interval: Interval::Yearly, authorization_id: authorization, valid_until_ms: 1_800_000_000_000,
                actor: if row["recipient_kind"] == "institution" { actor.clone() } else { None },
            },
            2 => Call::terminate {
                agreement_id: citizenpay::agreement_id(&payer, authorization), payer_account_id: payer.clone(),
                recipient_account_id: recipient, party: Party::Recipient, actor: actor.clone(),
            },
            _ => panic!("unexpected CitizenPay vector"),
        };
        let raw = RuntimeCall::CitizenPay(call).encode();
        assert_eq!(&raw[..2], &[23, row["call_index"].as_u64().unwrap() as u8]);
        assert_eq!(hex(&raw), row["expected_call_data_hex"]);
        assert_eq!(RuntimeCall::decode_all(&mut raw.as_slice()).unwrap().encode(), raw);
    }
}
