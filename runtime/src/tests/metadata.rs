//! Runtime 元数据及协议金标。 / Runtime metadata and protocol vectors.

use super::*;
use codec::{DecodeAll, Encode};
use entitybase::{
    InstitutionGovernanceAction, InstitutionPolicyAction, InstitutionRoleMutation,
    InstitutionRoleStatus, RolePermissionChange, RolePermissionSpec,
};
use serde_json::{json, Value};

const CID: &str = "LN001-NRC0G-944805165-2026";
const PEOPLE: [&str; 2] = ["CN220-CTZN2-198805200-2026", "CN951-CTZN1-539598435-2026"];

fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("genesis/gold")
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

const INSTITUTION_NAMES: [(&str, &str); 6] = [
    ("full_name", "合成机构全称"),
    ("short_name", "合成机构"),
    ("full_name_zh", "合成机构中文全称"),
    ("short_name_zh", "合成机构中文简称"),
    ("full_name_en", "Synthetic Institution Full Name"),
    ("short_name_en", "Synthetic Inst."),
];

fn initial_admin_people() -> Vec<Vec<u8>> {
    PEOPLE.into_iter().chain(["CN221-CTZN2-198805200-2026"])
        .map(|person| person.as_bytes().to_vec()).collect()
}

fn registry_registration_target(private: bool) -> String {
    let (code, profit) = if private { ("SFLP", true) } else { ("CGOV", false) };
    let checksum = genesis::cid::number::checksum_char_m1(&format!("LN001{code}9448051652026"), profit);
    format!("LN001-{code}{checksum}-944805165-2026")
}

fn registry_registration_actor(private: bool) -> (String, &'static [u8]) {
    use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
    if private {
        (
            genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.into(),
            ROLE_CODE_SYSTEM_ADMINISTRATOR,
        )
    } else {
        let checksum = genesis::cid::number::checksum_char_m1("LN001CREG0000000012026", false);
        (format!("LN001-CREG{checksum}-000000001-2026"), ROLE_CODE_LEGAL_REPRESENTATIVE)
    }
}

fn institution_call(name: &str) -> RuntimeCall {
    if matches!(name, "self_registration" | "self_registration_minimum") {
        let count = if name == "self_registration_minimum" {
            entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS
        } else {
            4
        };
        let cid_number = test_cid_number(&real_cid_number("self-registration-golden-partnership", "SFLP", "1"));
        let trade = entitybase::institution_name::TradeName::unregistered(
            entitybase::institution_name::TradeArea::City, "样本商号".as_bytes(),
        ).unwrap();
        let names = trade.full_names(&cid_number).unwrap().map(|name| name.try_into().unwrap());
        return RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
            cid_number,
            registration: privateentity::self_registration::Registration {
                trade_name: Some(trade),
                recipient: [0x32; 32],
                names,
                parent_cid: None,
                representative: entitybase::LegalRepresentative {
                    family_name: "李".as_bytes().to_vec().try_into().unwrap(),
                    given_name: "明".as_bytes().to_vec().try_into().unwrap(),
                    person_cid: PEOPLE[0].as_bytes().to_vec().try_into().unwrap(),
                },
                expires_at: 2_000_000_000,
                administrators: initial_admin_people().into_iter().chain([b"CN222-CTZN2-198805200-2026".to_vec()]).take(count).enumerate().map(|(index, person)| {
                    privateentity::self_registration::Administrator {
                        cid: person.try_into().unwrap(), wallet: AccountId::new([0xa1 + index as u8; 32]),
                        signature: vec![0xc1 + index as u8; 64].try_into().unwrap(),
                    }
                }).collect::<Vec<_>>().try_into().unwrap(),
            },
        });
    }
    let private = name.contains("private");
    let base = if private {
        "LN001-CCOR0-944805165-2026"
    } else {
        "LN001-CGOV0-944805165-2026"
    };
    let cid = if name.starts_with("configure_")
        || name.contains("_policy")
        || name.starts_with("add_")
        || name.starts_with("update_")
    {
        base
    } else {
        CID
    };
    let (governance_cid, governance_role) = if private {
        (genesis::genesis::CITIZENCHAIN_FOUNDATION.cid_number,
            b"GENESIS_PROGRAMMER".as_slice())
    } else {
        use genesis::cid::{code::{institution_code_from_cid_number, NJD}, country::country_sf::COUNTRY_SF};
        let court = COUNTRY_SF.iter().find(|item| institution_code_from_cid_number(item.cid_number) == Some(NJD)).unwrap();
        (court.cid_number, b"CHIEF_JUSTICE".as_slice())
    };
    let action = InstitutionGovernanceAction {
        role_mutations: vec![],
        assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
            role_code: governance_role.to_vec(),
            assignments: vec![entitybase::InstitutionAssignmentTarget {
                person_cid: PEOPLE[0].as_bytes().to_vec(), term_start: 0, term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                assignment_source_ref: vec![], assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            }],
        }],
        legal_representative_change: None,
    };
    let policy = InstitutionPolicyAction {
        permission_changes: vec![RolePermissionChange {
            role_code: b"R_POLICY".to_vec(),
            permissions: vec![permission(b"multisig")],
        }],
        threshold: Some(2),
    };
    macro_rules! update {
        (publicentity, $actor:expr, $role:expr) => {{
                publicentity::Call::<Runtime>::update_institution {
                    cid_number: registry_registration_target(false).into_bytes().try_into().unwrap(),
                    full_name: INSTITUTION_NAMES[0]
                        .1
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .unwrap(),
                    short_name: INSTITUTION_NAMES[1]
                        .1
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .unwrap(),
                    full_name_zh: INSTITUTION_NAMES[2]
                        .1
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .unwrap(),
                    short_name_zh: INSTITUTION_NAMES[3]
                        .1
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .unwrap(),
                    full_name_en: INSTITUTION_NAMES[4]
                        .1
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .unwrap(),
                    short_name_en: INSTITUTION_NAMES[5]
                        .1
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .unwrap(),
                    actor_cid_number: $actor.into_bytes(),
                    actor_role_code: $role.to_vec(),
                }
        }};
        (privateentity, $actor:expr, $role:expr) => {{
            privateentity::Call::<Runtime>::update_institution {
                cid_number: registry_registration_target(true).as_bytes().to_vec().try_into().unwrap(),
                source: $actor.as_bytes().to_vec().try_into().unwrap(),
                role: $role.to_vec().try_into().unwrap(),
                change: privateentity::RegistrationChange {
                    registrar: $actor.into_bytes().try_into().unwrap(),
                    area: *b"GD001",
                    names: Some(INSTITUTION_NAMES.map(|(_, name)| name.as_bytes().to_vec().try_into().unwrap())),
                    trade: None,
                    signer: AccountId::new([0x31; 32]),
                    signer_binding: [0x34; 32],
                    role: b"LR".to_vec().try_into().unwrap(),
                    expected: [0x32; 32],
                    expires_at: 2_000_000_000,
                },
                signature: vec![0x33; 64].try_into().unwrap(),
            }
        }};
    }
    macro_rules! build {
        ($module:ident, $variant:ident) => {{
            let call = if matches!(
                name,
                "register_public_institution" | "register_private_institution" | "register_private_institution_registered_trade"
            ) {
                let (actor, role) = registry_registration_actor(private);
                let target = registry_registration_target(private);
                let institution = genesis::cid::number::parse_cid_number_parts(&target).unwrap().institution;
                assert!(entitybase::roles::registry_role_in_scope(actor.as_bytes(), role, target.as_bytes(), institution));
                let trade = private.then(|| {
                    use entitybase::institution_name::{TradeArea, TradeName, TradeProof};
                    let mut trade = TradeName::unregistered(TradeArea::City, "样本商号".as_bytes()).unwrap();
                    if name == "register_private_institution_registered_trade" {
                        trade = TradeName::unregistered(TradeArea::City, "途遇科技".as_bytes()).unwrap();
                        trade.proof = Some(TradeProof {
                            root: "途遇".as_bytes().to_vec().try_into().unwrap(),
                            holder: [0x41; 32], certificate: [0x42; 32], evidence: [0x43; 32],
                        });
                    }
                    trade
                });
                let names = trade.as_ref().map(|trade| trade.full_names(target.as_bytes()).unwrap())
                    .unwrap_or_else(|| INSTITUTION_NAMES.map(|(_, name)| name.as_bytes().to_vec()));
                $module::Call::<Runtime>::register_institution {
                    cid_number: target.into_bytes().try_into().unwrap(),
                    registration: entitybase::institution_governance::NewInstitutionRegistration {
                        trade_name: trade,
                        payment: Some(entitybase::registration::RegistrationPayment {
                            wallet: [0x31; 32], recipient: [0x32; 32], expires_at: 2_000_000_000,
                            signature: vec![0x33; 64].try_into().unwrap(),
                        }),
                        initial: if name == "register_public_institution" {
                            entitybase::registration::InitialInstitutionRoles {
                                system_administrators: initial_admin_people(),
                                account_administrators: initial_admin_people(),
                                roles: vec![InstitutionRoleMutation::Create {
                                    role_name: b"Payment operator".to_vec(),
                                    term_required: false,
                                    seats: 2,
                                    permissions: vec![permission(b"citizenpay")],
                                    assignments: vec![],
                                }],
                            }
                        } else {
                            entitybase::registration::InitialInstitutionRoles {
                                system_administrators: initial_admin_people(),
                                account_administrators: initial_admin_people(),
                                ..Default::default()
                            }
                        },
                        names,
                        town_code: vec![],
                        parent_cid: None,
                        representative: entitybase::LegalRepresentative {
                            family_name: "李".as_bytes().to_vec(),
                            given_name: "明".as_bytes().to_vec(),
                            person_cid: PEOPLE[0].as_bytes().to_vec(),
                        },
                    },
                    actor_cid_number: actor.into_bytes().try_into().unwrap(),
                    actor_role_code: role.to_vec().try_into().unwrap(),
                }
            } else if name.starts_with("update_") {
                let (actor, role) = registry_registration_actor(private);
                update!($module, actor, role)
            } else if name.starts_with("configure_") {
                let is_policy = name.ends_with("_policy");
                $module::Call::<Runtime>::configure_institution {
                    cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
                    role_code: b"LR".to_vec().try_into().unwrap(),
                    request: entitybase::institution_governance::ConfigurationRequest {
                        change: entitybase::institution_governance::InstitutionConfiguration {
                            role_mutations: if is_policy {
                                vec![]
                            } else {
                                vec![InstitutionRoleMutation::Configure {
                                    role_code: b"R_POLICY".to_vec(), term_required: true,
                                    seats: 2, role_status: InstitutionRoleStatus::Active,
                                }]
                            },
                            assignment_changes: vec![],
                            policy: is_policy.then_some(policy),
                        },
                        expected: [9; 32],
                        expires_at: 2_000_000_000,
                    },
                    approvals: vec![],
                }
            } else if name.starts_with("add_") {
                $module::Call::<Runtime>::add_institution_account {
                    cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
                    account_names: vec!["业务账户".as_bytes().to_vec().try_into().unwrap()]
                        .try_into()
                        .unwrap(),
                    request_id: None,
                }
            } else {
                $module::Call::<Runtime>::institution_governance {
                    cid_number: governance_cid.as_bytes().to_vec().try_into().unwrap(),
                    action,
                    actor_cid_number: governance_cid.as_bytes().to_vec(),
                    proposer_role_code: governance_role.to_vec().try_into().unwrap(),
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

pub(super) fn call_for(name: &str) -> RuntimeCall {
    match name {
        "cast_referendum" => RuntimeCall::CitizenVote(citizenvote::Call::cast_referendum {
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
        | "register_private_institution_registered_trade"
        | "update_public_institution_info"
        | "update_private_institution_info"
        | "propose_public_institution_governance"
        | "propose_private_institution_governance"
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
    assert_eq!(value["cases"].as_array().unwrap().len(), 7);
    assert_eq!(value["institution_extensions"].as_array().unwrap().len(), 6);
    value["institution_names"] = Value::Array(
        [
            ("update_public_institution_info", 30),
            ("update_private_institution_info", 31),
        ]
        .into_iter()
        .map(|(name, pallet)| {
            let mut fields: serde_json::Map<String, Value> = INSTITUTION_NAMES
                .into_iter()
                .map(|(key, value)| (key.into(), json!(value)))
                .collect();
            let private = pallet == 31;
            let (actor, role) = registry_registration_actor(private);
            if private {
                return json!({"name": name, "pallet_index": pallet, "call_index": 1, "fields": {
                    "cid_number": registry_registration_target(true),
                    "source": actor,
                    "role": std::str::from_utf8(role).unwrap(),
                    "change": {
                        "registrar": actor, "area": "GD001",
                        "names": INSTITUTION_NAMES.map(|(_, name)| name),
                        "trade": null, "signer": hex([0x31; 32]), "signer_binding": hex([0x34; 32]), "role": "LR",
                        "expected": hex([0x32; 32]), "expires_at": 2_000_000_000u64
                    },
                    "signature": hex([0x33; 64])
                }});
            }
            fields.insert("cid_number".into(), json!(registry_registration_target(false)));
            fields.insert("actor_cid_number".into(), json!(actor));
            fields.insert("actor_role_code".into(), json!(std::str::from_utf8(role).unwrap()));
            json!({"name": name, "pallet_index": pallet, "call_index": 1, "fields": fields})
        })
        .collect(),
    );
    value["institution_registrations"] = Value::Array(
        [
            ("register_public_institution", 30),
            ("register_private_institution", 31),
            ("register_private_institution_registered_trade", 31),
        ]
        .into_iter()
        .map(|(name, pallet)| {
            let mut fields: serde_json::Map<String, Value> = INSTITUTION_NAMES
                .into_iter()
                .map(|(key, value)| (key.into(), json!(value)))
                .collect();
            if pallet == 31 {
                let registered = name == "register_private_institution_registered_trade";
                let trade_name = if registered { "途遇科技" } else { "样本商号" };
                fields.insert("trade_name".into(), json!(trade_name));
                fields.insert("trade_name_mode".into(), json!(if registered { "注册商号" } else { "非注册商号" }));
                if registered {
                    fields.insert("protected_trade_name".into(), json!("途遇"));
                }
                let trade = entitybase::institution_name::TradeName::unregistered(
                    entitybase::institution_name::TradeArea::City, trade_name.as_bytes(),
                ).unwrap();
                let names = trade.full_names(registry_registration_target(true).as_bytes()).unwrap();
                for ((key, _), value) in INSTITUTION_NAMES.into_iter().zip(names) {
                    fields.insert(key.into(), json!(String::from_utf8(value).unwrap()));
                }
            }
            fields.insert("cid_number".into(), json!(registry_registration_target(pallet == 31)));
            let (actor, role) = registry_registration_actor(pallet == 31);
            fields.insert("actor_cid_number".into(), json!(actor));
            fields.insert("actor_role_code".into(), json!(std::str::from_utf8(role).unwrap()));
            fields.insert("representative_family_name".into(), json!("李"));
            fields.insert("representative_given_name".into(), json!("明"));
            fields.insert("representative_person_cid".into(), json!(PEOPLE[0]));
            json!({"name": name, "pallet_index": pallet, "call_index": 0, "fields": fields})
        })
        .collect(),
    );
    let change_genesis = sp_core::H256::repeat_byte(0x11);
    let private_change = institution_call("update_private_institution_info");
    let RuntimeCall::PrivateEntity(privateentity::Call::update_institution { cid_number, source, change, .. }) = &private_change
        else { unreachable!("private registration fixture") };
    value["institution_registration_approval"] = json!({
        "genesis_hash": hex(change_genesis),
        "expected_digest_hex": hex(change.authorization(&change_genesis, cid_number, source)),
    });
    let actor = registry_registration_actor(true);
    let old_arguments = (
        registry_registration_target(true).into_bytes(),
        INSTITUTION_NAMES.map(|(_, name)| name.as_bytes().to_vec()),
        actor.0.as_bytes().to_vec(), actor.1.to_vec(),
    );
    let old_call = [&[31, 1][..], &old_arguments.encode()].concat();
    assert!(RuntimeCall::decode_all(&mut old_call.as_slice()).is_err());

    let source: identity::CidNumberBound = actor.0.into_bytes().try_into().unwrap();
    let role = actor.1.to_vec().try_into().unwrap();
    let residence = identity::ResidenceChange {
        cid: PEOPLE[0].as_bytes().to_vec().try_into().unwrap(),
        signer: AccountId::new([0x31; 32]),
        registrar: genesis::cid::official::city_registry_cid(b"GD001").unwrap().into_bytes().try_into().unwrap(),
        area: *b"GD001",
        town: Some(*b"001"),
        expected: [0x32; 32],
        expires_at: 2_000_000_000,
    };
    let approval = residence.authorization(&change_genesis, &source);
    let residence_call = RuntimeCall::Identity(identity::Call::change_residence {
        source, role, change: residence, signature: vec![0x33; 64].try_into().unwrap(),
    }).encode();
    assert_eq!(&residence_call[..2], &[10, 13]);
    assert_eq!(RuntimeCall::decode_all(&mut residence_call.as_slice()).unwrap().encode(), residence_call);
    value["change_residence"] = json!({
        "pallet_index": 10, "call_index": 13,
        "expected_call_data_hex": hex(&residence_call), "expected_byte_length": residence_call.len(),
        "expected_payload_hex": hex(approval),
    });
    for (name, approval) in [
        ("self_registration", "self_registration_approval"),
        ("self_registration_minimum", "self_registration_approval_minimum"),
    ] {
        let call = institution_call(name);
        let bytes = call.encode();
        assert_eq!(&bytes[..2], &[31, 7]);
        assert_eq!(RuntimeCall::decode_all(&mut bytes.as_slice()).unwrap().encode(), bytes);
        value[name] = json!({
            "pallet_index": 31, "call_index": 7,
            "expected_call_data_hex": hex(&bytes), "expected_byte_length": bytes.len(),
        });
        let RuntimeCall::PrivateEntity(privateentity::Call::self_registration { cid_number, registration }) = call
            else { unreachable!("self-registration fixture") };
        use privateentity::self_registration::{approval_message, approval_payload};
        let payload = approval_payload(&[0x11u8; 32], &cid_number, &AccountId::new([0xa1; 32]), &registration);
        let digest = approval_message(&payload, 0);
        value[approval] = json!({
            "expected_payload_hex": hex(&[payload.as_slice(), &0u32.to_le_bytes()].concat()),
            "expected_digest_hex": hex(&digest),
        });
    }
    use entitybase::institution_governance::{
        configuration_message, ConfigurationRequest, ConfigurationSigner, InstitutionConfiguration,
    };
    let genesis: [u8; 32] =
        hex::decode("18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd")
            .unwrap()
            .try_into()
            .unwrap();
    let cid = b"LN001-CGOV0-944805165-2026".as_slice();
    let role = b"R_POLICY".to_vec();
    let request = ConfigurationRequest {
        change: InstitutionConfiguration {
            role_mutations: vec![InstitutionRoleMutation::Configure {
                role_code: role.clone(),
                term_required: true,
                seats: 2,
                role_status: InstitutionRoleStatus::Active,
            }],
            assignment_changes: vec![],
            policy: Some(InstitutionPolicyAction {
                permission_changes: vec![RolePermissionChange {
                    role_code: role.clone(),
                    permissions: vec![permission(b"multisig")],
                }],
                threshold: Some(2),
            }),
        },
        expected: [9; 32],
        expires_at: 2_000_000_000,
    };
    let signer = ConfigurationSigner {
        role: b"LR".to_vec(),
        person: PEOPLE[0].as_bytes().to_vec(),
    };
    value["institution_configuration_approval"] = json!({
        "expected_payload_hex": hex(&(genesis, cid, &request, &signer).encode()),
        "expected_digest_hex": hex(&configuration_message(&genesis, cid, &request, &signer)),
    });
    {
        use entitybase::institution_governance::{
            appointment_message, AppointmentRequest, CommissionerAppointment, GovernmentOfficeAction,
            GovernmentOfficeChange, InstitutionAppointment,
        };
        let bureau = genesis::cid::country::country_zf::COUNTRY_ZF.iter().find(|entry| {
            genesis::cid::code::institution_code_from_cid_number(entry.cid_number) == Some(*b"FIB\0")
        }).unwrap();
        let target = test_cid_number(bureau.cid_number.as_bytes());
        let request = AppointmentRequest {
            change: InstitutionAppointment::GovernmentOffice {
                change: GovernmentOfficeChange {
                    role: b"DIRECTOR".to_vec(),
                    previous: None,
                    member: Some(CommissionerAppointment {
                        person: PEOPLE[0].as_bytes().to_vec(),
                        term_start: 0,
                        term_end: 0,
                    }),
                },
                action: GovernmentOfficeAction::Apply,
            },
            expected: [9; 32],
            expires_at: 2_000_000_000,
        };
        let signer = ConfigurationSigner {
            role: b"PRESIDENT".to_vec(),
            person: PEOPLE[0].as_bytes().to_vec(),
        };
        value["institution_appointment_approval"] = json!({
            "expected_payload_hex": hex((genesis, &target, &request, &signer).encode()),
            "expected_digest_hex": hex(appointment_message(
                &genesis, &target, &request, &signer.role, &signer.person,
            )),
        });
    }
    let target_cid = genesis::cid::country::country_cb::COUNTRY_CB[1].cid_number;
    let target = test_cid_number(target_cid.as_bytes());
    let members = (0..7).map(|index| real_cid_number(&format!("reserve-appointment-gold-{index}"), "CTZN", "0")).collect();
    let request = entitybase::institution_governance::AppointmentRequest {
        change: entitybase::institution_governance::InstitutionAppointment::ReserveMembers(members),
        expected: [8; 32],
        expires_at: 2_000_000_000,
    };
    let call = RuntimeCall::PublicEntity(publicentity::Call::appoint_institution {
        cid_number: target.clone(),
        actor_cid_number: target.clone(),
        actor_role_code: b"LR".to_vec().try_into().unwrap(),
        request: request.clone(),
        approvals: vec![
            entitybase::institution_governance::RoleApproval {
                role: b"LR".to_vec(), signer: AccountId::new([1; 32]), signature: vec![0; 64],
            },
            entitybase::institution_governance::RoleApproval {
                role: b"SYSTEM_ADINISTRATOR".to_vec(), signer: AccountId::new([2; 32]), signature: vec![0; 64],
            },
            entitybase::institution_governance::RoleApproval {
                role: b"SYSTEM_ADINISTRATOR".to_vec(), signer: AccountId::new([3; 32]), signature: vec![0; 64],
            },
        ],
    }).encode();
    assert_eq!(RuntimeCall::decode_all(&mut call.as_slice()).unwrap().encode(), call);
    value["reserve_appointment_approval"] = json!({
        "cid_number": target_cid,
        "expected_call_data_hex": hex(call),
        "expected_payload_hex": hex((genesis, &target, &request, &signer).encode()),
        "expected_digest_hex": hex(entitybase::institution_governance::appointment_message(
            &genesis, &target, &request, &signer.role, &signer.person,
        )),
    });
    {
        use ::manage::{GrandpaKeyChange, GrandpaKeyChangeKind, GrandpaKeyProofPayload};
        use entitybase::appointments::{system_appointment_message, SystemAppointment, SystemAppointmentRequest};
        use entitybase::configuration::{ConfigurationSigner, GovernanceMode, RoleApproval};
        use GovernanceMode::{AllAdministrators, LrAdministrators};
        let cid = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let lr = entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE;
        let admin = entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
        let approvals = |mode| (0..if mode == LrAdministrators { 3 } else { 4 })
            .map(|i| RoleApproval { role: if i == 0 && mode == LrAdministrators { lr } else { admin }.to_vec(),
                signer: AccountId::new([i + 1; 32]), signature: vec![0; 64] }).collect::<Vec<_>>();
        let signer = |mode| ConfigurationSigner { role: if mode == LrAdministrators { lr } else { admin }.to_vec(), person: PEOPLE[0].as_bytes().to_vec() };
        let request = SystemAppointmentRequest { change: SystemAppointment::AccountAdministrators(
            (0..3).map(|index| real_cid_number(&format!("manage-gold-{index}"), "CTZN", "0")).collect()),
            expected: [8;32], expires_at: 2_000_000_000 };
        let mut rows = Vec::new();
        for mode in [LrAdministrators, AllAdministrators] {
            let pairs = (cid.clone(), signer(mode).role.try_into().unwrap(), request.clone(), approvals(mode));
            let call = if mode == LrAdministrators {
                ::manage::Call::lr_administrators { cid: pairs.0, role: pairs.1, request: pairs.2, approvals: pairs.3 }
            } else {
                ::manage::Call::all_administrators { cid: pairs.0, role: pairs.1, request: pairs.2, approvals: pairs.3 }
            };
            let signer = signer(mode);
            let bytes = RuntimeCall::Manage(call).encode();
            assert_eq!(RuntimeCall::decode_all(&mut bytes.as_slice()).unwrap().encode(), bytes);
            rows.push(json!({"call_index": bytes[1], "expected_call_data_hex": hex(bytes),
                "expected_payload_hex": hex((genesis, mode, &cid, &request, &signer).encode()),
                "expected_digest_hex": hex(system_appointment_message(&genesis, mode, &cid, &request, &signer))}));
        }
        for (mode, kind) in [(LrAdministrators, GrandpaKeyChangeKind::RoutineRotation), (AllAdministrators, GrandpaKeyChangeKind::EmergencyRecovery)] {
            let proof = GrandpaKeyProofPayload { genesis_hash: genesis, actor_cid_number: cid.clone(), actor_role_code: signer(mode).role.try_into().unwrap(),
                initiator_account_id: AccountId::new([1;32]), old_public_key: [9;32], new_public_key: [10;32], current_set_id: 1, proof_nonce: 7,
                proof_expires_at: 1234u32, change_kind: kind };
            let change = GrandpaKeyChange { mode, expected: [8;32], new_public_key: proof.new_public_key, proof_nonce: proof.proof_nonce, proof_expires_at: proof.proof_expires_at };
            let call = if kind == GrandpaKeyChangeKind::RoutineRotation {
                ::manage::Call::grandpakey_change { cid: cid.clone(), role: proof.actor_role_code.clone(), change, old_signature: [0;64], new_signature: [0;64], approvals: approvals(mode) }
            } else {
                ::manage::Call::emergency_grandpakey_change { cid: cid.clone(), role: proof.actor_role_code.clone(), change, new_signature: [0;64], approvals: approvals(mode) }
            };
            let signer = signer(mode);
            let bytes = RuntimeCall::Manage(call).encode();
            assert_eq!(RuntimeCall::decode_all(&mut bytes.as_slice()).unwrap().encode(), bytes);
            rows.push(json!({"call_index": bytes[1], "expected_call_data_hex": hex(bytes),
                "expected_payload_hex": hex((&proof, mode, [8u8;32], &signer).encode()),
                "expected_digest_hex": hex(::manage::grandpakey::approval_signing_digest(&proof, &mode, &[8;32], &signer))}));
        }
        value["Manage"] = json!(rows);
    }
    let mut names = std::collections::BTreeSet::new();
    for group in [
        "cases",
        "institution_extensions",
        "institution_names",
        "institution_registrations",
    ] {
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
    let institution = CID.as_bytes().to_vec().try_into().unwrap();
    let payment = entitybase::payment::InstitutionPayment {
        institution, kind: entitybase::payment::InstitutionPaymentKind::Native,
        source: AccountId::new([17; 32]), recipient: AccountId::new([18; 32]),
        amount: 500, remark: Default::default(),
    };
    let payout = citizenpay::OrgPayout {
        source_account_id: AccountId::new([19; 32]), recipient_account_id: AccountId::new([18; 32]),
        amount: 500, max_fee: 10, valid_until_ms: 2_000_000_000_000,
    };
    let institution = CID.as_bytes().to_vec().try_into().unwrap();
    let actor = citizenpay::OrgPayoutActor { cid: institution, role: b"ACCOUNT_ADMINISTRATOR".to_vec().try_into().unwrap() };
    let calls = [
        ("start_institution_payment", RuntimeCall::Multisig(multisig::Call::start_payment {payment: payment.clone()})),
        ("sign_institution_payment", RuntimeCall::Multisig(multisig::Call::sign_payment {payment, payment_id: 7})),
        ("citizenpay_orgout", RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_orgout {actor: actor.clone(), payout: payout.clone()})),
        ("sign_org_payout", RuntimeCall::CitizenPay(citizenpay::Call::sign_org_payout {institution: actor.cid, payout_id: 7, payout})),
    ];
    value["institution_payments"] = json!(calls.into_iter().map(|(name, call)| {
        let bytes = call.encode();
        assert_eq!(RuntimeCall::decode_all(&mut bytes.as_slice()).unwrap().encode(), bytes);
        json!({"name": name, "pallet_index": bytes[0], "call_index": bytes[1], "expected_byte_length": bytes.len(), "expected_call_data_hex": hex(bytes)})
    }).collect::<Vec<_>>());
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
    value.as_object_mut().unwrap().remove("frozen_institution_voters");
    use voteengine::types::{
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
        <Runtime as voteengine::Config>::MaxSnapshotVoters,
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

}

fn encode_binary(value: &mut Value) {
    use genesis::sign::{binary_domain_prefix, role_access_payload};
    assert_eq!(value["domain"].as_str(), Some("GMB"));
    let tags: std::collections::BTreeSet<_> = value["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["op_tag"].as_str().unwrap())
        .collect();
    assert_eq!(value["vectors"].as_array().unwrap().len(), 1);
    assert_eq!(tags, ["0x18"].into_iter().collect());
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
            _ => panic!("unregistered binary fixture"),
        };
        row["prefix_hex"] = json!(hex::encode(binary_domain_prefix(tag)));
        row["total_len"] = json!(payload.len());
        row["payload_hex"] = json!(hex::encode(payload));
    }
}

#[test]
fn citizen_vote_uses_new_referendum_call_and_retires_joint_selector() {
    let mut encoded = call_for("cast_referendum").encode();
    assert_eq!(&encoded[..2], &[22, 4]);
    assert!(matches!(
        RuntimeCall::decode_all(&mut encoded.as_slice()).unwrap(),
        RuntimeCall::CitizenVote(citizenvote::Call::cast_referendum {
            proposal_id: 99,
            approve: true,
        })
    ));
    encoded[..2].copy_from_slice(&[21, 1]);
    assert!(RuntimeCall::decode_all(&mut encoded.as_slice()).is_err());
}

#[test]
fn proposal_publication_storage_matches_gold() {
    use voteengine::ProposalPublication;

    let last_vote_end = 7_201u32;
    let states = [
        ProposalPublication::Institution { last_vote_end, announcement_end: None },
        ProposalPublication::Institution {
            last_vote_end,
            announcement_end: Some(last_vote_end + 21_600),
        },
        ProposalPublication::CitizenReferendum,
    ];
    let names = ["institution_voting", "institution_announced", "citizen_referendum"];
    let fixture: Value = serde_json::from_str(include_str!("../gold/proposal_publication.json")).unwrap();
    let id = fixture["proposal_id"].as_str().unwrap().parse::<u128>().unwrap();
    let key = voteengine::ProposalPublications::<Runtime>::hashed_key_for(id);
    assert_eq!(fixture["storage_key_hex"], hex(&key));
    let metadata = Runtime::metadata_ir();
    let storage = metadata.pallets.iter().find(|pallet| pallet.index == 9).unwrap().storage.as_ref().unwrap();
    assert_eq!(storage.prefix, "VoteEngine");
    assert!(storage.entries.iter().any(|entry| entry.name == "ProposalPublications"));
    let encoded: Vec<_> = states.into_iter().zip(names).map(|(state, name)| {
        let bytes = state.encode();
        assert_eq!(ProposalPublication::<u32>::decode_all(&mut &bytes[..]).unwrap(), state);
        json!({"state": name, "value_hex": hex(bytes)})
    }).collect();
    assert_eq!(fixture["cases"], json!(encoded));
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
            "roles.json",
            "scale.json"
        ]
    );
    let regenerate = std::env::var("RUNTIME_GOLDEN_UPDATE").as_deref() == Ok("1");
    for (name, generate) in [
        ("call.json", encode_calls as fn(&mut Value)),
        ("permission.json", encode_permissions),
        ("binary.json", encode_binary),
    ] {
        let path = fixture_path(name);
        let before: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut actual = before.clone();
        match name {
            "call.json" => actual["generated_by"] = json!("runtime/src/tests/metadata.rs: runtime_fixture_contracts; exchange_call_golden_contracts; runtime/genesis/tests/fees.rs: crosschain_fee_fixture_contracts"),
            "permission.json" => actual["generated_by"] = json!("runtime/src/tests/metadata.rs: runtime_fixture_contracts"),
            _ => {}
        }
        generate(&mut actual);
        if regenerate && actual != before {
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
fn citizenpay_calls_match_shared_review_vectors() {
    use citizenpay::{Call, RecipientSubject};
    let scale_info::TypeDef::Variant(calls) =
        <Call<Runtime> as scale_info::TypeInfo>::type_info().type_def
    else {
        panic!("CitizenPay calls must have variant metadata");
    };
    assert_eq!(calls.variants.len(), 4);
    let payer = AccountId::new([0x11; 32]);
    let authorization = [0x33; 32];
    let fixture: Value =
        serde_json::from_str(include_str!("../../genesis/gold/call.json")).unwrap();
    let rows = fixture["citizenpay"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for row in rows {
        let cid = row["recipient_cid"].as_str().unwrap().as_bytes();
        let raw_recipient = if row["recipient_kind"] == "person" {
            genesis::accounts::derive_personal_pay_account(
                cid,
                genesis::core_const::CC58_FORMAT,
            )
            .unwrap()
        } else {
            genesis::accounts::AccountKind::InstitutionPay { cid_number: cid }
                .derive(genesis::core_const::CC58_FORMAT)
        };
        let recipient = AccountId::new(raw_recipient);
        let subject = if row["recipient_kind"] == "person" {
            RecipientSubject::Person(cid.to_vec().try_into().unwrap())
        } else {
            RecipientSubject::Institution(cid.to_vec().try_into().unwrap())
        };
        let payer_cid = row["payer_cid"]
            .as_str()
            .map(|cid| cid.as_bytes().to_vec().try_into().unwrap());
        if let Some(cid) = &payer_cid {
            assert_eq!(
                hex(&citizenpay::cid_payment_id(cid, authorization)),
                row["cid_payment_id_hex"]
            );
        }
        assert_eq!(row["call_index"], 0);
        let call = Call::pay_once {
            payer_account_id: payer.clone(),
            recipient_account_id: recipient,
            recipient_subject: subject,
            amount: 10_000,
            authorization_id: authorization,
            valid_until_ms: 1_800_000_000_000,
            actor: None,
            payer_cid,
        };
        let raw = RuntimeCall::CitizenPay(call).encode();
        assert_eq!(&raw[..2], &[23, row["call_index"].as_u64().unwrap() as u8]);
        assert_eq!(hex(&raw), row["expected_call_data_hex"]);
        assert_eq!(
            RuntimeCall::decode_all(&mut raw.as_slice())
                .unwrap()
                .encode(),
            raw
        );
    }
}

mod layout {
    // 核对模块编号、交易和存储约定。 / Verify pallet indices, calls and storage contracts.

    use super::*;

    #[test]
    fn vote_engine_metadata_and_storage_share_the_registered_name() {
        use codec::Encode;

        let metadata = serde_json::to_value(Runtime::metadata().1).expect("真实Runtime元数据");
        let metadata = &metadata["V14"];
        let pallet = metadata["pallets"]
            .as_array()
            .expect("pallets")
            .iter()
            .find(|pallet| pallet["name"] == "VoteEngine")
            .expect("链上必须注册 VoteEngine");
        assert_eq!(pallet["index"], 9);
        assert_eq!(pallet["storage"]["prefix"], "VoteEngine");
        let types = metadata["types"]["types"].as_array().expect("types");
        let call = &types
            .iter()
            .find(|ty| ty["id"] == pallet["calls"]["ty"])
            .expect("VoteEngine调用类型")["type"];
        assert_eq!(call["path"][0], "voteengine");
        let calls = call["def"]["variant"]["variants"]
            .as_array()
            .expect("calls");
        assert_eq!(
            calls
                .iter()
                .map(|call| (
                    call["name"].as_str().expect("call name"),
                    call["index"].as_u64().expect("call index"),
                ))
                .collect::<Vec<_>>(),
            [
                ("finalize_proposal", 3),
                ("retry_passed_proposal", 4),
                ("cancel_passed_proposal", 5),
            ]
        );

        // 固定既有链上调用字节；不使用更名后的类型自行生成期望值。 / Fixed the existing on-chain call bytes; do not use the renamed type to generate the expected value by itself.
        assert_eq!(
            RuntimeCall::VoteEngine(voteengine::Call::finalize_proposal { proposal_id: 42 }).encode(),
            [9, 3, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            RuntimeCall::VoteEngine(voteengine::Call::retry_passed_proposal { proposal_id: 42 })
                .encode(),
            [9, 4, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            RuntimeCall::VoteEngine(voteengine::Call::cancel_passed_proposal {
                proposal_id: 42,
                reason: Default::default(),
            })
            .encode(),
            [9, 5, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );

        // RPC 查询键使用新 pallet 前缀和原有表名及 Blake2_128Concat 编码。 / RPC keys use the new pallet prefix with the existing table names and Blake2_128Concat encoding.
        for (name, actual) in [
            (
                "Proposals",
                voteengine::Proposals::<Runtime>::hashed_key_for(42u128),
            ),
            (
                "ProposalVotePlans",
                voteengine::ProposalVotePlans::<Runtime>::hashed_key_for(42u128),
            ),
        ] {
            let mut expected = sp_io::hashing::twox_128(b"VoteEngine").to_vec();
            expected.extend_from_slice(&sp_io::hashing::twox_128(name.as_bytes()));
            expected.extend_from_slice(&sp_io::hashing::blake2_128(&42u128.to_le_bytes()));
            expected.extend_from_slice(&42u128.to_le_bytes());
            assert_eq!(actual, expected, "{name}");
        }
    }

    #[test]
    fn first_party_metadata_keeps_registered_indices_and_signed_calls() {
        use scale_info::{TypeDef, TypeInfo};

        let mut actual: Vec<_> = Runtime::metadata_ir()
            .pallets
            .iter()
            .map(|pallet| (pallet.index, pallet.name))
            .collect();
        actual.sort_unstable();
        assert_eq!(
            actual,
            [
                (0, "System"),
                (1, "Timestamp"),
                (2, "Balances"),
                (3, "TransactionPayment"),
                (4, "Onchain"),
                (5, "PrbBankIssue"),
                (6, "FullnodeIssue"),
                (7, "Personal"),
                (8, "ResolutionIssue"),
                (9, "VoteEngine"),
                (10, "Identity"),
                (11, "CitizenIssue"),
                (12, "Upgrade"),
                (13, "Destroy"),
                (14, "Grandpa"),
                (15, "Manage"),
                (16, "Difficulty"),
                (17, "Multisig"),
                (18, "Genesis"),
                (19, "Offbank"),
                (20, "InternalVote"),
                (21, "JointVote"),
                (22, "CitizenVote"),
                (23, "CitizenPay"),
                (24, "Assets"),
                (25, "Legislation"),
                (26, "LegislateVote"),
                (27, "Utility"),
                (28, "CrossChain"),
                (29, "AssetConversion"),
                (30, "PublicEntity"),
                (31, "PrivateEntity"),
                (32, "Election"),
                (35, "Revive"),
                    (37, "PoolAssets"),
            ]
        );

        let metadata = Runtime::metadata_ir();
        let voting_storage = ["CitizenVote", "LegislateVote"];
        for name in crate::migrations::history::renamed_pallets()
            .into_iter()
            .map(|(_, name)| name)
            .chain(voting_storage)
        {
            let pallet = metadata
                .pallets
                .iter()
                .find(|pallet| pallet.name == name)
                .unwrap();
            if let Some(storage) = &pallet.storage {
                assert_eq!(storage.prefix, name);
            }
        }

        for (definition, expected) in [
            (legislatevote::Call::<Runtime>::type_info(), vec![
                (1, "cast_representative_vote"),
                (2, "cast_referendum_vote"),
                (3, "executive_sign"),
                (4, "override_sign"),
                (5, "guard_vote"),
            ]),
            (multisig::Call::<Runtime>::type_info(), vec![(0, "start_payment"), (1, "sign_payment")]),
            (citizenpay::Call::<Runtime>::type_info(), vec![(0, "pay_once"), (1, "citizenpay_perout"),
                (2, "citizenpay_orgout"), (3, "sign_org_payout")]),
        ] {
            let TypeDef::Variant(calls) = definition.type_def else { panic!("交易入口必须为枚举") };
            assert_eq!(calls.variants.iter().map(|call| (call.index, call.name)).collect::<Vec<_>>(), expected);
        }

        for (definition, name, index) in [
            (
                identity::Call::<Runtime>::type_info(),
                "registrar_rebind_cid",
                7,
            ),
            (jointvote::Call::<Runtime>::type_info(), "cast_role_vote", 0),
        ] {
            let TypeDef::Variant(calls) = definition.type_def else {
                panic!("调用必须是枚举")
            };
            assert_eq!(
                calls
                    .variants
                    .iter()
                    .find(|call| call.name == name)
                    .unwrap()
                    .index,
                index
            );
        }
    }

    #[test]
    fn personal_metadata_exposes_eight_ordered_calls() {
        use scale_info::{TypeDef, TypeInfo};

        let TypeDef::Variant(calls) = personal::Call::<Runtime>::type_info().type_def else {
            panic!("个人多签调用必须是枚举");
        };
        let actual: Vec<_> = calls
            .variants
            .iter()
            .map(|call| (call.index, call.name))
            .collect();
        assert_eq!(
            actual,
            [
                (0, "create"),
                (1, "change_members"),
                (2, "transfer"),
                (3, "close"),
                (4, "confirm"),
                (5, "finalize_expired"),
                (6, "retry_execution"),
                (7, "cancel_execution"),
            ]
        );
    }

    #[test]
    fn manage_metadata_keeps_pallet_15_and_call_coordinates() {
        use scale_info::{TypeDef, TypeInfo};

        let metadata = Runtime::metadata_ir();
        let pallet = metadata
            .pallets
            .iter()
            .find(|pallet| pallet.index == 15)
            .unwrap();
        assert_eq!(pallet.name, "Manage");
        assert_eq!(pallet.storage.as_ref().unwrap().prefix, "Manage");
        let TypeDef::Variant(calls) = ::manage::Call::<Runtime>::type_info().type_def else {
            panic!("换钥调用需要枚举元数据");
        };
        let actual: Vec<_> = calls
            .variants
            .iter()
            .map(|call| (call.index, call.name))
            .collect();
        assert_eq!(
            actual,
            [
                (0, "lr_administrators"),
                (1, "all_administrators"),
                (2, "grandpakey_change"),
                (3, "emergency_grandpakey_change"),
            ]
        );
    }

    #[test]
    fn entity_metadata_preserves_pallet_and_call_indices() {
        use scale_info::{TypeDef, TypeInfo};

        let metadata = Runtime::metadata_ir();
        for (name, index) in [("PublicEntity", 30), ("PrivateEntity", 31)] {
            let pallet = metadata
                .pallets
                .iter()
                .find(|pallet| pallet.name == name)
                .unwrap();
            assert_eq!(pallet.index, index);
            assert_eq!(pallet.storage.as_ref().unwrap().prefix, name);
            for (name, value) in [("MaxPolicyRoles", 64u32), ("MaxPolicyPermissions", 256u32)] {
                let constant = pallet
                    .constants
                    .iter()
                    .find(|constant| constant.name == name)
                    .unwrap();
                assert_eq!(constant.value, codec::Encode::encode(&value));
            }
        }
        let crosschain: Vec<_> = metadata
            .pallets
            .iter()
            .filter(|pallet| pallet.index == 28)
            .collect();
        assert_eq!(crosschain.len(), 1);
        assert_eq!(crosschain[0].name, "CrossChain");
        assert_eq!(crosschain[0].storage.as_ref().unwrap().prefix, "CrossChain");
        for (index, name) in [(29, "AssetConversion"), (37, "PoolAssets")] {
            let pallet = metadata.pallets.iter().find(|p| p.index == index).unwrap();
            assert_eq!(pallet.name, name);
            assert_eq!(pallet.storage.as_ref().unwrap().prefix, name);
        }
        for (call, private) in [
            (publicentity::Call::<Runtime>::type_info(), false),
            (privateentity::Call::<Runtime>::type_info(), true),
        ] {
            let TypeDef::Variant(def) = call.type_def else {
                panic!("机构调用必须是枚举")
            };
            let mut expected = vec![
                "register_institution", "update_institution", "appoint_institution",
                "configure_institution", "institution_governance", "add_institution_account",
                "close_institution_account",
            ];
            if private {
                expected.push("self_registration");
            } else {
                expected.push("presidential_institution");
            }
            let actual: Vec<_> = def.variants.iter()
                .map(|variant| (variant.index, variant.name)).collect();
            assert_eq!(actual, expected.into_iter().enumerate()
                .map(|(index, name)| (index as u8, name)).collect::<Vec<_>>());
            assert_eq!(def.variants[2].fields.last().unwrap().name, Some("approvals"));
            let registration = def
                .variants
                .iter()
                .find(|variant| variant.index == 0)
                .unwrap();
            assert_eq!(registration.name, "register_institution");
            assert_eq!(
                registration
                    .fields
                    .iter()
                    .map(|field| field.name.unwrap())
                    .collect::<Vec<_>>(),
                [
                    "cid_number",
                    "registration",
                    "actor_cid_number",
                    "actor_role_code"
                ]
            );
            let configuration = def
                .variants
                .iter()
                .find(|variant| variant.index == 3)
                .unwrap();
            assert_eq!(configuration.name, "configure_institution");
            assert_eq!(
                configuration
                    .fields
                    .iter()
                    .map(|field| field.name.unwrap())
                    .collect::<Vec<_>>(),
                ["cid_number", "role_code", "request", "approvals"]
            );
        }
    }



    #[test]
    fn private_account_keys_and_proposal_encoding_are_stable() {
        use codec::DecodeAll;
        type Cid = privateentity::CidNumberOf<Runtime>;
        type Name = privateentity::AccountNameOf<Runtime>;
        let cid = Cid::truncate_from(b"private-fixture".to_vec());
        let name = Name::truncate_from(b"fixture-account".to_vec());
        let address = AccountId::new([17; 32]);
        let expected_key = |storage: &[u8], parts: &[Vec<u8>]| {
            let mut key = frame_support::storage::storage_prefix(b"PrivateEntity", storage).to_vec();
            for part in parts {
                key.extend_from_slice(&sp_io::hashing::blake2_128(part));
                key.extend_from_slice(part);
            }
            key
        };
        assert_eq!(
            privateentity::InstitutionAccounts::<Runtime>::hashed_key_for(&cid, &name),
            expected_key(b"InstitutionAccounts", &[cid.encode(), name.encode()])
        );
        assert_eq!(
            privateentity::AccountRegisteredCid::<Runtime>::hashed_key_for(&address),
            expected_key(b"AccountRegisteredCid", &[address.encode()])
        );
        let call = RuntimeCall::PrivateEntity(privateentity::Call::add_institution_account {
            cid_number: cid, request_id: Some(12), account_names: vec![name].try_into().unwrap(),
        });
        let encoded = call.encode();
        assert_eq!(&encoded[..2], &[31, 5]);
        assert_eq!(RuntimeCall::decode_all(&mut encoded.as_slice()).unwrap().encode(), encoded);

    }

    #[test]
    fn relocated_public_entity_records_keep_storage_key_and_scale_encoding() {
        use codec::{DecodeAll, Encode};
        use entitybase::institution_governance::GovernmentOfficeChange;

        let cid = publicentity::CidNumberOf::<Runtime>::truncate_from(b"fixture-institution".to_vec());
        let role = publicentity::RoleCodeOf::truncate_from(b"BUREAU_DIRECTOR".to_vec());
        let mut storage_key =
            frame_support::storage::storage_prefix(b"PublicEntity", b"GovernmentOfficeCases").to_vec();
        for key in [cid.encode(), role.encode()] {
            storage_key.extend_from_slice(&sp_io::hashing::blake2_128(&key));
            storage_key.extend_from_slice(&key);
        }
        assert_eq!(
            publicentity::GovernmentOfficeCases::<Runtime>::hashed_key_for(&cid, &role),
            storage_key
        );

        let original = (
            Some(b"former-person".to_vec()),
            2u8,
            1u8,
            vec![b"rejected-person".to_vec()],
            Some(GovernmentOfficeChange {
                role: role.to_vec(),
                previous: None,
                member: None,
            }),
            Some(42u128),
        )
            .encode();
        let case =
            publicentity::appointments::OfficeCase::decode_all(&mut original.as_slice()).unwrap();
        assert_eq!(case.encode(), original);


    }

    #[test]
    fn citizen_election_reserves_index_32_without_business_entries() {
        let metadata = Runtime::metadata_ir();
        let pallet = metadata
            .pallets
            .iter()
            .find(|pallet| pallet.name == "Election")
            .expect("公民选举占位模块必须注册到 Runtime");

        assert_eq!(pallet.index, 32);
        assert!(pallet.calls.is_none());
        assert!(pallet.event.is_none());
        assert!(pallet.storage.is_none());
    }

    // 簇 1:Runtime 整体自检(4 个用例) / Cluster 1: Runtime Overall Self-Examination (4 Use Cases)

    /// 当前Runtime公开metadata直接导出给SDK测试；不手工改写call9布局。 / At present, Runtime public metadata is directly exported to SDK for testing; do not manually rewrite the call9 layout.
    #[test]
    fn export_self_rebind_runtime_metadata() {
        let metadata = Runtime::metadata_at_version(15).expect("Runtime supports metadata v15");
        assert_eq!(&metadata[..5], b"meta\x0f");
        if let Some(path) = std::env::var_os("CITIZENSDK_METADATA_OUTPUT") {
            std::fs::write(path, format!("0x{}\n", hex::encode(metadata.as_slice())))
                .expect("write current SDK metadata fixture");
        }
    }
}

#[test]
fn citizenpay_metadata_exposes_only_payments_and_controlled_payouts() {
    use scale_info::{TypeDef, TypeInfo};

    let metadata = Runtime::metadata_ir();
    let pallet = metadata.pallets.iter().find(|entry| entry.index == 23).unwrap();
    let storage = pallet.storage.as_ref().unwrap();
    assert_eq!(storage.prefix, "CitizenPay");
    let mut names = storage.entries.iter().map(|entry| entry.name).collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(names, [
        "NextOrgPayoutId", "OrgPayoutByNumber", "OrgPayoutCount", "OrgPayoutReceipts",
        "OrgPayoutRequests", "Payments", "PaymentsByRecipientSubject",
        "Payouts", "PersonalRecipientsByAccount", "RetiredInstitutionPayers",
    ]);

    let TypeDef::Variant(events) = citizenpay::Event::<Runtime>::type_info().type_def else {
        panic!("公民付事件必须为枚举");
    };
    assert_eq!(events.variants.iter().map(|e| (e.index, e.name)).collect::<Vec<_>>(), [
        (1, "PaymentUpdated"), (4, "PayoutExecuted"), (5, "OrgPayoutRequested"),
        (6, "OrgPayoutExecuted"), (7, "OrgPayoutSigned"),
    ]);
    let fields = &events.variants[0].fields;
    assert_eq!(fields.iter().map(|f| f.name).collect::<Vec<_>>(), [Some("payment_id"), Some("fee")]);
    let TypeDef::Composite(receipt) = citizenpay::Payment::<AccountId>::type_info().type_def else {
        panic!("公民付回执必须为结构体");
    };
    assert_eq!(receipt.fields.iter().map(|f| f.name.unwrap()).collect::<Vec<_>>(), [
        "payer_account_id", "recipient_account_id", "amount", "fee", "block_number", "recipient_subject",
    ]);
}

#[test]
fn offbank_metadata_pins_offbank_and_wallet_scope() {
    use scale_info::{TypeDef, TypeInfo};
    let TypeDef::Variant(calls) = offbank::Call::<Runtime>::type_info().type_def else { panic!() };
    let expected: [(&str, &[&str]); 13] = [
        ("open", &["offbank_cid", "amount"]),
        ("deposit", &["offbank_cid", "amount"]),
        ("withdraw", &["offbank_cid", "amount", "approval"]),
        ("close", &["offbank_cid", "approval"]),
        ("settle", &["actor_cid_number", "actor_role_code", "institution_account_id", "batch_seq", "batch_hash", "batch", "debits", "proofs", "batch_signature"]),
        ("fee_rate", &["actor_cid_number", "actor_role_code", "institution_account_id", "new_rate_bp"]),
        ("max_fee", &["new_max"]),
        ("register_offbank", &["actor_cid_number", "actor_role_code", "peer_id", "rpc_domain", "rpc_port", "amount", "expected", "expires_at", "approvals"]),
        ("update_offbank", &["actor_cid_number", "actor_role_code", "new_domain", "new_port", "expected", "expires_at", "approvals"]),
        ("unregister_offbank", &["actor_cid_number", "actor_role_code", "amount", "expected", "expires_at", "approvals"]),
        ("revoke", &["offbank_cid", "registration_id", "authorization_id"]),
        ("confirm_closing", &["agreement", "bank", "peer"]),
        ("seal_closing", &["bank", "role", "registration", "seq"]),
    ];
    assert_eq!(calls.variants.len(), expected.len());
    for (index, (name, fields)) in expected.into_iter().enumerate() {
        let call = &calls.variants[index];
        assert_eq!((call.index, call.name), (index as u8, name));
        assert_eq!(call.fields.iter().map(|field| field.name.unwrap()).collect::<Vec<_>>(), fields);
    }
    let TypeDef::Variant(events) = offbank::Event::<Runtime>::type_info().type_def else { panic!() };
    let TypeDef::Variant(kinds) = entitybase::payment::InstitutionPaymentKind::type_info().type_def else {panic!()};
    assert_eq!(kinds.variants.iter().map(|v|(v.index,v.name)).collect::<Vec<_>>(),
        [(0,"Native"),(1,"SafetyFund"),(4,"SweepNamedAccount"),(5,"OffbankWithdrawal")]);
    let exit = events.variants.iter().find(|e|e.name=="OffbankUnregistered").unwrap();
    assert_eq!(exit.fields.iter().map(|f|f.name.unwrap()).collect::<Vec<_>>(),
        ["cid_number","unregistered_by","source","recipient","amount"]);
    let registered = events.variants.iter().find(|e|e.name=="OffbankRegistered").unwrap();
    assert_eq!(registered.fields.iter().map(|f|f.name.unwrap()).collect::<Vec<_>>(),
        ["cid_number","peer_id","rpc_domain","rpc_port","registrar_account_id","amount"]);
    let revoked = events.variants.iter().find(|e|e.name=="AuthorizationRevoked").unwrap();
    assert_eq!(revoked.fields.iter().map(|f|f.name.unwrap()).collect::<Vec<_>>(),
        ["offbank_cid", "user", "authorization_id"]);
    let TypeDef::Composite(account) = offbank::Account::type_info().type_def else { panic!() };
    assert_eq!(account.fields.iter().map(|field| field.name.unwrap()).collect::<Vec<_>>(), ["deposit_id", "withdraw_id"]);
    let metadata = Runtime::metadata_ir();
    let pallet = metadata.pallets.iter().find(|p| p.index == 19).unwrap();
    let entries = &pallet.storage.as_ref().unwrap().entries;
    assert_eq!(entries.iter().map(|e| e.name).collect::<Vec<_>>(), [
        "Accounts", "WalletFunds", "UsedPayments", "Mandates", "ClearingPeers", "ClosingBatches",
        "ClosingSeals", "ManualClosing", "ClosingDebit", "OffbankAccountCount",
        "OffbankTotalDeposits", "ReserveFunds", "ReserveCapital", "L2FeeRateBp",
        "L2FeeRateProposed", "MaxL2FeeRateBp", "LastOffbankBatchSeq",
        "OffbankNodes", "RegistrationId", "NodePeerToInstitution",
    ]);
}

/// 重命名覆盖全部改名表；中断、目标冲突及重复执行不能改变原余额。
#[test]
fn offbank_storage_move_preserves_keys_and_values() {
    use crate::migrations::{MoveOffbankStorage, OFFBANK_SOURCE};
    use frame_support::{storage::storage_prefix, weights::Weight};
    sp_io::TestExternalities::default().execute_with(|| {
        let tables: &[(&[u8], &[u8])] = &[
            (b"Accounts", b"Accounts"), (b"BankAccountCount", b"OffbankAccountCount"),
            (b"BankTotalDeposits", b"OffbankTotalDeposits"), (b"ClearingBankNodes", b"OffbankNodes"),
            (b"LastClearingBatchSeq", b"LastOffbankBatchSeq"),
        ];
        let pairs: Vec<_> = tables.iter().map(|(a,b)| {
            let source = [storage_prefix(OFFBANK_SOURCE, a).as_slice(), &[1,2,3]].concat();
            let target = [storage_prefix(b"Offbank", b).as_slice(), &[1,2,3]].concat();
            assert_eq!(crate::guard_migration_target(&source).unwrap().as_ref(), Some(&target));
            sp_io::storage::set(&source, &123u128.encode());
            (source,target)
        }).collect();
        assert!(MoveOffbankStorage::migrate(Weight::zero()).is_err());
        sp_io::storage::set(&pairs[0].1, &[9]);
        assert!(MoveOffbankStorage::migrate(Weight::MAX).is_err());
        assert_eq!(sp_io::storage::get(&pairs[0].1).unwrap().as_ref(), &[9]);
        sp_io::storage::clear(&pairs[0].1);
        for _ in 0..2 { MoveOffbankStorage::migrate(Weight::MAX).unwrap(); }
        for (source,target) in pairs {
            assert!(!sp_io::storage::exists(&source));
            assert_eq!(sp_io::storage::get(&target).unwrap().as_ref(), &123u128.encode()[..]);
        }
    });
}

#[test]
fn offbank_mapping_rejects_short_and_unknown_keys_in_both_builds() {
    use crate::migrations::{offbank_migration_target, OFFBANK_SOURCE};
    let key = frame_support::storage::storage_prefix(OFFBANK_SOURCE, b"Unknown");
    for invalid in [&key[..31], &key[..]] {
        assert!(offbank_migration_target(invalid).is_none());
        assert!(crate::guard_migration_target(invalid).is_err());
    }
}
