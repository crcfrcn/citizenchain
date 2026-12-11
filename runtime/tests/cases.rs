//! 验证主Runtime模块集成、公开metadata和创世治理权限。 / Verify the main Runtime module integration, public metadata and Genesis governance permissions.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::*;

#[test]
fn engine_core_package_keeps_voting_engine_chain_contract() {
    use codec::Encode;

    let metadata = serde_json::to_value(Runtime::metadata().1).expect("真实Runtime元数据");
    let metadata = &metadata["V14"];
    let pallet = metadata["pallets"]
        .as_array()
        .expect("pallets")
        .iter()
        .find(|pallet| pallet["name"] == "VotingEngine")
        .expect("包名改变不能更改链上VotingEngine名称");
    assert_eq!(pallet["index"], 9);
    assert_eq!(pallet["storage"]["prefix"], "VotingEngine");
    let types = metadata["types"]["types"].as_array().expect("types");
    let call = &types
        .iter()
        .find(|ty| ty["id"] == pallet["calls"]["ty"])
        .expect("VotingEngine调用类型")["type"];
    assert_eq!(call["path"][0], "engingcore");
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
        RuntimeCall::VotingEngine(engingcore::Call::finalize_proposal { proposal_id: 42 }).encode(),
        [9, 3, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        RuntimeCall::VotingEngine(engingcore::Call::retry_passed_proposal { proposal_id: 42 })
            .encode(),
        [9, 4, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        RuntimeCall::VotingEngine(engingcore::Call::cancel_passed_proposal {
            proposal_id: 42,
            reason: Default::default(),
        })
        .encode(),
        [9, 5, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );

    // RPC查询键必须继续使用原pallet前缀、存储名称和Blake2_128Concat编码。 / The RPC query key must continue to use the original pallet prefix, storage name and Blake2_128Concat encoding.
    for (name, actual) in [
        (
            "Proposals",
            engingcore::Proposals::<Runtime>::hashed_key_for(42u128),
        ),
        (
            "ProposalVotePlans",
            engingcore::ProposalVotePlans::<Runtime>::hashed_key_for(42u128),
        ),
    ] {
        let mut expected = sp_io::hashing::twox_128(b"VotingEngine").to_vec();
        expected.extend_from_slice(&sp_io::hashing::twox_128(name.as_bytes()));
        expected.extend_from_slice(&sp_io::hashing::blake2_128(&42u128.to_le_bytes()));
        expected.extend_from_slice(&42u128.to_le_bytes());
        assert_eq!(actual, expected, "{name}");
    }
}

#[test]
fn square_subscription_metadata_uses_canonical_prices() {
    // 从真实 Runtime 的 Subscriptions 存储入口解析类型，防止测试自建同名替身。 / Parse the type from the Subscriptions storage entrance of the real Runtime to prevent the test of self-built doubles of the same name.
    let metadata = serde_json::to_value(Runtime::metadata().1).expect("Runtime metadata 可序列化");
    let metadata = &metadata["V14"];
    let pallet = metadata["pallets"]
        .as_array()
        .expect("pallets")
        .iter()
        .find(|pallet| pallet["name"] == "Square")
        .expect("Square");
    assert_eq!(pallet["index"], 34);
    assert_eq!(pallet["storage"]["prefix"], "Square");
    let entry = pallet["storage"]["entries"]
        .as_array()
        .expect("storage entries")
        .iter()
        .find(|entry| entry["name"] == "Subscriptions")
        .expect("Subscriptions");
    let types = metadata["types"]["types"].as_array().expect("types");
    let resolve =
        |id: &serde_json::Value| &types.iter().find(|ty| ty["id"] == *id).expect("type id")["type"];
    let state = resolve(&entry["ty"]["Map"]["value"]);
    let fields = state["def"]["composite"]["fields"]
        .as_array()
        .expect("SubscriptionState fields");
    assert_eq!(
        fields
            .iter()
            .map(|field| field["name"].as_str().expect("field name"))
            .collect::<Vec<_>>(),
        [
            "plan",
            "started_at",
            "last_charged_at",
            "charge_fen",
            "paid_until",
            "subscription_status",
            "price_fen",
            "suspend_reason"
        ]
    );
    for index in [3, 6] {
        assert_eq!(resolve(&fields[index]["type"])["def"]["primitive"], "u128");
    }
    let event = resolve(&pallet["event"]["ty"]);
    let reconsented = event["def"]["variant"]["variants"]
        .as_array()
        .expect("Square events")
        .iter()
        .find(|event| event["name"] == "SubscriptionReconsented")
        .expect("SubscriptionReconsented");
    assert_eq!(reconsented["fields"][2]["name"], "price_fen");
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
            (9, "VotingEngine"),
            (10, "Identity"),
            (11, "CitizenIssue"),
            (12, "Upgrade"),
            (13, "Destroy"),
            (14, "Grandpa"),
            (15, "GrandpaKey"),
            (16, "Difficulty"),
            (17, "Multisig"),
            (18, "Genesis"),
            (19, "Offchain"),
            (20, "InternalVote"),
            (21, "JointVote"),
            (22, "ElectionVote"),
            (24, "Assets"),
            (25, "Legislation"),
            (26, "LegislationVote"),
            (27, "Utility"),
            (28, "CrossChain"),
            (29, "AssetConversion"),
            (30, "PublicEntity"),
            (31, "PrivateEntity"),
            (32, "Election"),
            (33, "Address"),
            (34, "Square"),
            (35, "Revive"),
            (36, "Mldsa"),
            (37, "PoolAssets"),
        ]
    );

    let metadata = Runtime::metadata_ir();
    for (_, name, _) in crate::migrations::renamed_pallets() {
        let pallet = metadata
            .pallets
            .iter()
            .find(|pallet| pallet.name == name)
            .unwrap();
        if let Some(storage) = &pallet.storage {
            assert_eq!(storage.prefix, name);
        }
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
fn grandpa_key_metadata_keeps_pallet_15_and_call_coordinates() {
    use scale_info::{TypeDef, TypeInfo};

    let metadata = Runtime::metadata_ir();
    let pallet = metadata
        .pallets
        .iter()
        .find(|pallet| pallet.index == 15)
        .unwrap();
    assert_eq!(pallet.name, "GrandpaKey");
    assert_eq!(pallet.storage.as_ref().unwrap().prefix, "GrandpaKey");
    let TypeDef::Variant(calls) = grandpakey::Call::<Runtime>::type_info().type_def else {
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
            (0, "propose_emergency_grandpa_key_recovery"),
            (1, "schedule_grandpa_key_rotation"),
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
    for call in [
        publicentity::Call::<Runtime>::type_info(),
        privateentity::Call::<Runtime>::type_info(),
    ] {
        let TypeDef::Variant(def) = call.type_def else {
            panic!("机构调用必须是枚举")
        };
        let mut indices: Vec<_> = def.variants.iter().map(|variant| variant.index).collect();
        indices.sort_unstable();
        assert_eq!(indices, [1, 6, 7, 8, 9, 11, 12]);
        let registration = def
            .variants
            .iter()
            .find(|variant| variant.index == 12)
            .unwrap();
        assert_eq!(registration.name, "register_institution");
        assert_eq!(
            registration.fields.iter().map(|field| field.name.unwrap()).collect::<Vec<_>>(),
            ["cid_number", "registration", "actor_cid_number", "actor_role_code"]
        );
        let policy = def
            .variants
            .iter()
            .find(|variant| variant.index == 11)
            .unwrap();
        assert_eq!(policy.name, "propose_institution_policy");
        assert_eq!(
            policy
                .fields
                .iter()
                .map(|field| field.name.unwrap())
                .collect::<Vec<_>>(),
            [
                "cid_number",
                "action",
                "proposer_role_code",
                "expected_state_hash"
            ]
        );
        assert_eq!(
            def.variants
                .iter()
                .find(|variant| variant.index == 9)
                .unwrap()
                .name,
            "register_institution_roles"
        );
    }
}

#[test]
fn ordinary_policy_and_transfer_use_real_native_permissions_and_common_threshold() {
    use entitybase::{
        business_action::*, InstitutionCapabilityPolicy, RolePermissionOperation as Op,
    };
    use frame_support::traits::Hooks;
    use onchain::CallFeeRoute;
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(&real_cid_number("native-policy-runtime", "SFLP", "0"));
        privateentity::Institutions::<Runtime>::insert(
            &cid,
            privateentity::InstitutionInfo {
                full_name: b"Policy institution".to_vec().try_into().unwrap(),
                short_name: b"Policy".to_vec().try_into().unwrap(),
                full_name_zh: b"Policy institution".to_vec().try_into().unwrap(),
                short_name_zh: b"Policy".to_vec().try_into().unwrap(),
                full_name_en: b"Test Institution".to_vec().try_into().unwrap(),
                short_name_en: b"Test Institution".to_vec().try_into().unwrap(),
                town_code: Default::default(),
                legal_representative: None,
                institution_code: *b"SFLP",
                created_at: 1,
            },
        );
        assert_ok!(PrivateEntity::store_default_legal_representative_role(&cid));
        let wallets = (31..34)
            .map(|n| AccountId::new([n; 32]))
            .collect::<Vec<_>>();
        let people = wallets
            .iter()
            .map(|wallet| fixture_person(wallet, "CTZN"))
            .collect::<Vec<_>>();
        privateentity::InstitutionGovernanceThresholds::<Runtime>::insert(&cid, 2);
        let specifications = |tag: &[u8], action| {
            [Op::Propose, Op::Vote]
                .into_iter()
                .map(|operation| entitybase::RolePermissionSpec {
                    business_action_id: entitybase::BusinessActionId {
                        module_tag: tag.to_vec(),
                        action_code: action,
                    },
                    operation,
                })
                .collect::<Vec<_>>()
        };
        let mutations = [
            ("Governance", MODULE_PRIVATE_MANAGE, 3),
            ("Treasury", MODULE_MULTISIG, 0),
        ]
        .into_iter()
        .map(
            |(name, tag, action)| entitybase::InstitutionRoleMutation::Create {
                role_name: name.as_bytes().to_vec(),
                term_required: false,
                seats: 3,
                permissions: specifications(tag, action),
                assignments: people
                    .iter()
                    .map(|person| entitybase::InstitutionAssignmentTarget {
                        person_cid: person.to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source:
                            entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                        assignment_source_ref: b"runtime-policy-fixture".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    })
                    .collect(),
            },
        )
        .collect();
        assert_ok!(PrivateEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: *b"SFLP",
                cid_number: cid.to_vec(),
                proposal_id: 700,
                role_mutations: mutations,
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"runtime-policy-fixture".to_vec(),
            }
        ));
        let gov: privateentity::RoleCodeOf =
            entitybase::generate_dynamic_role_code(privateentity::MODULE_TAG, &cid, 0, 700)
                .try_into()
                .unwrap();
        let treasury: privateentity::RoleCodeOf =
            entitybase::generate_dynamic_role_code(privateentity::MODULE_TAG, &cid, 1, 700)
                .try_into()
                .unwrap();
        let mut accounts = Vec::new();
        for name in [
            primitives::account_derive::RESERVED_NAME_MAIN,
            primitives::account_derive::RESERVED_NAME_FEE,
        ] {
            let (account, _) = PrivateEntity::derive_institution_account(&cid, name).unwrap();
            let name: privateentity::pallet::AccountNameOf<Runtime> =
                name.to_vec().try_into().unwrap();
            privateentity::InstitutionAccounts::<Runtime>::insert(
                &cid,
                &name,
                privateentity::InstitutionAccountInfo {
                    account_id: account.clone(),
                    initial_balance: 0,
                    created_at: 1,
                },
            );
            privateentity::AccountRegisteredCid::<Runtime>::insert(
                &account,
                privateentity::RegisteredInstitution {
                    cid_number: cid.clone(),
                    account_name: name,
                },
            );
            accounts.push(account);
        }
        let main = accounts[0].clone();
        let fee = accounts[1].clone();
        assert_ok!(Balances::force_set_balance(
            RuntimeOrigin::root(),
            sp_runtime::MultiAddress::Id(main.clone()),
            10_000
        ));
        assert_ok!(Balances::force_set_balance(
            RuntimeOrigin::root(),
            sp_runtime::MultiAddress::Id(fee.clone()),
            1_000
        ));
        for wallet in &wallets {
            assert_ok!(Balances::force_set_balance(
                RuntimeOrigin::root(),
                sp_runtime::MultiAddress::Id(wallet.clone()),
                1_000
            ));
        }
        let native = entitybase::BusinessActionId {
            module_tag: MODULE_MULTISIG.to_vec(),
            action_code: 0,
        };
        for operation in [Op::Propose, Op::Vote] {
            assert!(RuntimeInstitutionCapabilityPolicy::allows(
                &cid, &native, operation
            ));
        }
        for tag in [
            MODULE_RUNTIME_UPGRADE,
            MODULE_RESOLUTION_ISSUANCE,
            MODULE_CITIZEN_IDENTITY,
        ] {
            assert!(!RuntimeInstitutionCapabilityPolicy::allows(
                &cid,
                &entitybase::BusinessActionId {
                    module_tag: tag.to_vec(),
                    action_code: 0
                },
                Op::Propose
            ));
        }
        for action_code in [1] {
            assert!(!RuntimeInstitutionCapabilityPolicy::allows(
                &cid,
                &entitybase::BusinessActionId {
                    module_tag: MODULE_MULTISIG.to_vec(),
                    action_code
                },
                Op::Propose
            ));
        }
        let action = entitybase::InstitutionPolicyAction {
            permission_changes: vec![],
            threshold: Some(3),
        };
        let state = PrivateEntity::registration_state_hash(&cid).unwrap();
        let policy = RuntimeCall::PrivateEntity(privateentity::Call::propose_institution_policy {
            cid_number: cid.clone(),
            action: action.clone(),
            proposer_role_code: gov.clone(),
            expected_state_hash: state,
        });
        assert_eq!(&codec::Encode::encode(&policy)[..2], &[31, 11]);
        let wrong_role =
            RuntimeCall::PrivateEntity(privateentity::Call::propose_institution_policy {
                cid_number: cid.clone(),
                action: action.clone(),
                proposer_role_code: treasury.clone(),
                expected_state_hash: state,
            });
        let wrong_entity =
            RuntimeCall::PublicEntity(publicentity::Call::propose_institution_policy {
                cid_number: cid.clone(),
                action: action.clone(),
                proposer_role_code: gov.clone(),
                expected_state_hash: state,
            });
        for invalid in [wrong_role, wrong_entity] {
            assert_eq!(
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                    &wallets[0],
                    &invalid
                ),
                primitives::fee_policy::FeeRoute::Reject
            );
        }
        assert_eq!(
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &wallets[0],
                &policy
            ),
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: fee.clone()
            }
        );
        assert_ok!(PrivateEntity::propose_institution_policy(
            RuntimeOrigin::signed(wallets[0].clone()),
            cid.clone(),
            action,
            gov.clone(),
            state
        ));
        let policy_id = VotingEngine::next_proposal_id() - 1;
        assert_eq!(
            internalvote::InternalThresholdSnapshot::<Runtime>::get(policy_id),
            Some(2)
        );
        assert_ok!(InternalVote::cast(
            RuntimeOrigin::signed(wallets[1].clone()),
            policy_id,
            internalvote::InternalVoteTicketClaim::InstitutionRole(gov.clone()),
            true
        ));
        assert_eq!(
            privateentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid),
            Some(2)
        );
        <VotingEngine as Hooks<u32>>::on_initialize(1);
        assert_eq!(
            VotingEngine::proposals(policy_id).unwrap().status,
            engingcore::STATUS_EXECUTED
        );
        assert_eq!(
            privateentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid),
            Some(3)
        );
        let destination = AccountId::new([99; 32]);
        assert_ok!(Multisig::propose_transfer(
            RuntimeOrigin::signed(wallets[0].clone()),
            Some(cid.clone()),
            Some(treasury.clone()),
            main.clone(),
            destination.clone(),
            500,
            Default::default()
        ));
        let transfer_id = VotingEngine::next_proposal_id() - 1;
        assert_eq!(
            internalvote::InternalThresholdSnapshot::<Runtime>::get(transfer_id),
            Some(3)
        );
        for wallet in wallets.iter().skip(1) {
            assert_ok!(InternalVote::cast(
                RuntimeOrigin::signed(wallet.clone()),
                transfer_id,
                internalvote::InternalVoteTicketClaim::InstitutionRole(treasury.clone()),
                true
            ));
        }
        assert_eq!(
            VotingEngine::proposals(transfer_id).unwrap().status,
            engingcore::STATUS_PASSED
        );
        assert_eq!(Balances::free_balance(&main), 10_000);
        <VotingEngine as Hooks<u32>>::on_initialize(1);
        assert_eq!(
            VotingEngine::proposals(transfer_id).unwrap().status,
            engingcore::STATUS_EXECUTED
        );
        assert_eq!(Balances::free_balance(&main), 9_500);
        assert_eq!(Balances::free_balance(&destination), 500);
        assert_eq!(Balances::free_balance(&fee), 990);
        let invalid = entitybase::InstitutionPolicyAction {
            permission_changes: vec![entitybase::RolePermissionChange {
                role_code: treasury.to_vec(),
                permissions: specifications(MODULE_RUNTIME_UPGRADE, 0),
            }],
            threshold: None,
        };
        assert_noop!(
            PrivateEntity::propose_institution_policy(
                RuntimeOrigin::signed(wallets[0].clone()),
                cid.clone(),
                invalid,
                gov.clone(),
                PrivateEntity::registration_state_hash(&cid).unwrap()
            ),
            privateentity::Error::<Runtime>::InstitutionCapabilityDenied
        );
        let sweep = entitybase::InstitutionPolicyAction {
            permission_changes: vec![entitybase::RolePermissionChange {
                role_code: treasury.to_vec(), permissions: specifications(MODULE_MULTISIG, 2),
            }], threshold: None,
        };
        let mut invalid_sweep = sweep.clone();
        invalid_sweep.permission_changes[0].permissions.retain(|spec| spec.operation == Op::Propose);
        assert_noop!(PrivateEntity::propose_institution_policy(RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), invalid_sweep, gov.clone(), PrivateEntity::registration_state_hash(&cid).unwrap()),privateentity::Error::<Runtime>::InvalidThreshold);
        assert_ok!(PrivateEntity::propose_institution_policy(RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), sweep, gov.clone(), PrivateEntity::registration_state_hash(&cid).unwrap()));
        let sweep_policy_id=VotingEngine::next_proposal_id()-1;
        for wallet in wallets.iter().skip(1) {
            assert_ok!(InternalVote::cast(RuntimeOrigin::signed(wallet.clone()),sweep_policy_id,internalvote::InternalVoteTicketClaim::InstitutionRole(gov.clone()),true));
        }
        <VotingEngine as Hooks<u32>>::on_initialize(2);
        assert_eq!(VotingEngine::proposals(sweep_policy_id).unwrap().status,engingcore::STATUS_EXECUTED);
        assert_ok!(Multisig::propose_sweep_to_main(RuntimeOrigin::signed(wallets[0].clone()),cid.clone(),treasury.clone(),fee.clone(),100));
        let sweep_id=VotingEngine::next_proposal_id()-1;
        assert_eq!(internalvote::InternalThresholdSnapshot::<Runtime>::get(sweep_id),Some(3));
        for wallet in wallets.iter().skip(1) {assert_ok!(InternalVote::cast(RuntimeOrigin::signed(wallet.clone()),sweep_id,internalvote::InternalVoteTicketClaim::InstitutionRole(treasury.clone()),true));}
        <VotingEngine as Hooks<u32>>::on_initialize(3);
        assert_eq!(VotingEngine::proposals(sweep_id).unwrap().status,engingcore::STATUS_EXECUTED);
        assert_eq!(Balances::free_balance(&main),9600);
        assert_eq!(Balances::free_balance(&fee),880);
    });
}

#[test]
fn policy_execution_and_maximum_creation_weights_fit_existing_runtime_budgets() {
    let budget = RuntimeBlockWeights::get().max_block;
    for weight in [
        <publicentity::InternalVoteExecutor<Runtime> as engingcore::InternalVoteResultCallback>::execution_weight(),
        <privateentity::InternalVoteExecutor<Runtime> as engingcore::InternalVoteResultCallback>::execution_weight(),
    ] {assert!(weight.all_lte(VotingMaintenanceBudget::get()));}
    let state=<publicentity::weights::SubstrateWeight<Runtime> as publicentity::weights::WeightInfo>::policy_state(64,256,1989,400);
    let creation=<publicentity::weights::SubstrateWeight<Runtime> as publicentity::weights::WeightInfo>::propose_institution_governance()
        .saturating_add(frame_support::weights::Weight::from_parts(state.ref_time()*3,state.proof_size()));
    assert!(creation.all_lte(budget));
    let normal = RuntimeBlockWeights::get()
        .get(frame_support::dispatch::DispatchClass::Normal)
        .max_total
        .unwrap();
    assert!(creation.all_lte(normal));
}

/// 原生实测使用SDK真实Trie证明；不把原生计时冒充WASM回归拟合。 / The native actual measurement uses SDK real Trie proof; do not pretend to be the native timing as WASM regression testing fitting.
#[cfg(feature = "runtime-benchmarks")]
#[test]
fn policy_maximum_native_measurements_fit_declared_time_and_proof() {
    use codec::Encode;
    use frame_support::traits::Hooks;
    for private in [false, true] {
        let mut ext = new_test_ext();
        let (caller, cid, role, action, state) = ext.execute_with(|| {
            if private {
                privateentity::benchmarks::policy_fixture::<Runtime>()
            } else {
                publicentity::benchmarks::policy_fixture::<Runtime>()
            }
        });
        let declared = ext.execute_with(|| {
            if private {
                PrivateEntity::policy_weight(&cid, &action)
            } else {
                PublicEntity::policy_weight(&cid, &action)
            }
        });
        ext.commit_all().unwrap();
        let started = std::time::Instant::now();
        let (result, proof) = ext.execute_and_prove(|| {
            if private {
                PrivateEntity::propose_institution_policy(
                    RuntimeOrigin::signed(caller.clone()),
                    cid.clone(),
                    action.clone(),
                    role.clone(),
                    state,
                )
            } else {
                PublicEntity::propose_institution_policy(
                    RuntimeOrigin::signed(caller.clone()),
                    cid.clone(),
                    action.clone(),
                    role.clone(),
                    state,
                )
            }
        });
        let nanos = started.elapsed().as_nanos();
        assert_ok!(result);
        let bytes = proof.encoded_size() as u64;
        assert!(nanos.saturating_mul(1000) <= u128::from(declared.ref_time()));
        assert!(bytes <= declared.proof_size());
        println!("policy_native private={private} operation=creation roles=64 permissions=256 assignments=1989 ns={nanos} proof={bytes} declared={declared:?}");
        let id = ext.execute_with(|| {
            let id = VotingEngine::next_proposal_id() - 1;
            assert_ok!(VotingEngine::set_status_and_emit(
                id,
                engingcore::STATUS_PASSED
            ));
            id
        });
        ext.commit_all().unwrap();
        let declared = if private {
            <privateentity::InternalVoteExecutor<Runtime> as engingcore::InternalVoteResultCallback>::execution_weight()
        } else {
            <publicentity::InternalVoteExecutor<Runtime> as engingcore::InternalVoteResultCallback>::execution_weight()
        };
        let started = std::time::Instant::now();
        let (_, proof) = ext.execute_and_prove(|| <VotingEngine as Hooks<u32>>::on_initialize(1));
        let nanos = started.elapsed().as_nanos();
        let bytes = proof.encoded_size() as u64;
        ext.execute_with(|| {
            assert_eq!(
                VotingEngine::proposals(id).unwrap().status,
                engingcore::STATUS_EXECUTED
            )
        });
        assert!(nanos.saturating_mul(1000) <= u128::from(declared.ref_time()));
        assert!(bytes <= declared.proof_size());
        println!("policy_native private={private} operation=execution roles=64 permissions=256 assignments=1989 ns={nanos} proof={bytes} declared={declared:?}");
    }
}

#[test]
fn framework_preserves_existing_seven_assignments_for_the_same_citizen() {
    let person = test_cid_number(
        primitives::cid::country::citizenchain::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes(),
    );
    let wallet = AccountId::new(foundation_fixture_wallet());
    let registrar = test_cid_number(
        primitives::governance_skeleton::federal_registry_institution()
            .cid_number
            .as_bytes(),
    );
    let mut config = RuntimeGenesisConfig::default();
    config.identity.initial_cid_bindings = vec![(person.clone(), wallet.clone(), registrar)];
    sp_io::TestExternalities::new(config.build_storage().unwrap()).execute_with(|| {
        // 创世正本保留五条；另外两条只在测试中构造已有运行态，不改生产来源实现。 / The original of Genesis retains five articles; the other two are only constructed in the existing running state in the test, and the production source is not changed.
        let nrc = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let frg = test_cid_number(
            primitives::governance_skeleton::federal_registry_institution()
                .cid_number
                .as_bytes(),
        );
        let province = primitives::cid::code::PROVINCE_CODE_INFOS
            .iter()
            .find(|province| province.province_name.contains("贵州"))
            .unwrap();
        let commissioner = primitives::governance_skeleton::province_commissioner_role_code(
            province.province_code,
        );
        fixture_public_role_people(
            &nrc,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &[wallet.clone()],
        );
        fixture_public_role_people(&frg, &commissioner, &[wallet.clone()]);
        let snapshot = codec::Encode::encode(&(
            publicentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(),
            privateentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(),
        ));
        let public = publicentity::InstitutionRoleAssignments::<Runtime>::iter()
            .flat_map(|(cid, role, rows)| {
                rows.into_iter()
                    .filter(|row| row.person_cid == person)
                    .map(move |_| (cid.clone(), role.clone()))
            })
            .collect::<Vec<_>>();
        let private = privateentity::InstitutionRoleAssignments::<Runtime>::iter()
            .flat_map(|(cid, role, rows)| {
                rows.into_iter()
                    .filter(|row| row.person_cid == person)
                    .map(move |_| (cid.clone(), role.clone()))
            })
            .collect::<Vec<_>>();
        assert_eq!((public.len(), private.len()), (4, 3));
        let actual = public
            .into_iter()
            .chain(private)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(actual.len(), 7);
        let action = entitybase::InstitutionPolicyAction {
            permission_changes: vec![],
            threshold: Some(2),
        };
        for (cid, role) in [
            (
                nrc,
                primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER.to_vec(),
            ),
            (frg, commissioner),
        ] {
            assert_noop!(
                PublicEntity::propose_institution_policy(
                    RuntimeOrigin::signed(wallet.clone()),
                    cid.clone(),
                    action.clone(),
                    role.try_into().unwrap(),
                    PublicEntity::registration_state_hash(&cid).unwrap()
                ),
                publicentity::Error::<Runtime>::InstitutionPolicyDenied
            );
        }
        let foundation = test_cid_number(
            primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION
                .cid_number
                .as_bytes(),
        );
        assert_noop!(
            PrivateEntity::propose_institution_policy(
                RuntimeOrigin::signed(wallet.clone()),
                foundation.clone(),
                action,
                primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE
                    .to_vec()
                    .try_into()
                    .unwrap(),
                PrivateEntity::registration_state_hash(&foundation).unwrap()
            ),
            privateentity::Error::<Runtime>::InstitutionPolicyDenied
        );
        assert_eq!(
            codec::Encode::encode(&(
                publicentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(),
                privateentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>()
            )),
            snapshot
        );
        assert_eq!(
            identity::AccountIdByCid::<Runtime>::get(&person),
            Some(wallet)
        );
    });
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

#[test]
fn fsc_genesis_governance_enables_fcsf_multisig_transfer() {
    use entitybase::{
        BusinessActionId, InstitutionRoleAuthorizationQuery, RolePermissionOperation, RoleSubject,
    };
    use primitives::account_derive::AccountKind;
    use primitives::cid::code::{institution_code_from_cid_number, FSC};
    use primitives::cid::country::{
        citizenchain::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER, country_zf::COUNTRY_ZF,
    };
    use primitives::institution_asset::{InstitutionAsset, InstitutionAssetAction};
    use primitives::institution_constraints::{ROLE_CODE_DIRECTOR, ROLE_CODE_LEGAL_REPRESENTATIVE};

    let person_cid = test_cid_number(LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes());
    let chengwei = AccountId::new(foundation_fixture_wallet());
    let mut cfg = RuntimeGenesisConfig::default();
    cfg.identity.initial_cid_bindings = vec![(
        person_cid.clone(),
        chengwei.clone(),
        test_cid_number(
            primitives::governance_skeleton::federal_registry_institution()
                .cid_number
                .as_bytes(),
        ),
    )];
    sp_io::TestExternalities::new(cfg.build_storage().unwrap()).execute_with(|| {
        fixture_candidate(&chengwei);
        let fsc = COUNTRY_ZF
            .iter()
            .find(|n| institution_code_from_cid_number(n.cid_number) == Some(FSC))
            .expect("FSC in COUNTRY_ZF");
        let cid: publicentity::pallet::CidNumberOf<Runtime> = fsc
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("FSC CID fits");

        // 1) 两岗任职:LR + 局长均由程伟创世任职(Active)。 / 1) Two positions: LR + Director are both served by Cheng Weichuangshi (Active).
        for role in [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_DIRECTOR] {
            let role_code: publicentity::RoleCodeOf =
                role.to_vec().try_into().expect("role code fits");
            let assignments =
                publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code);
            assert!(
                assignments.iter().any(|a| a.person_cid == person_cid
                    && a.assignment_status == publicentity::InstitutionAssignmentStatus::Active),
                "FSC 岗位应由程伟创世任职"
            );
        }

        // 2) 阈值 = 2(2 席严格过半)。 / 2) Threshmes = 2 (strictly more than half of the seats).
        assert_eq!(
            publicentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid),
            Some(2)
        );

        // 3) 法定代表人 = 程伟。 / 3) Legal representative = Cheng Wei.
        let info = publicentity::Institutions::<Runtime>::get(&cid).expect("FSC institution");
        assert_eq!(
            info.legal_representative
                .expect("FSC 法定代表人已任命")
                .person_cid,
            person_cid
        );

        // 4) 守卫:FCSF 只放行多签转账,拒其余动作。 / 4) Guard: FCSF only releases multiple transfers and rejects the rest of the actions.
        let fcsf = AccountId::new(
            AccountKind::InstitutionFederalCitizenSecurityFund {
                cid_number: fsc.cid_number.as_bytes(),
            }
            .derive(primitives::core_const::CC58_FORMAT),
        );
        assert!(RuntimeInstitutionAsset::can_spend(
            &fcsf,
            InstitutionAssetAction::MultisigTransferExecute
        ));
        assert!(!RuntimeInstitutionAsset::can_spend(
            &fcsf,
            InstitutionAssetAction::MultisigCloseExecute
        ));

        // 5) 授权:程伟以 LR/局长可 Propose 多签转账;两岗均为 Vote 主体。 / 5) Authorization: Cheng Wei can propose multiple transfers with LR/Director; both posts are the main body of Vote.
        let action = BusinessActionId {
            module_tag: multisig::MODULE_TAG.to_vec(),
            action_code: entitybase::business_action::ACTION_MULTISIG_TRANSFER,
        };
        for role in [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_DIRECTOR] {
            let subject = RoleSubject {
                cid_number: fsc.cid_number.as_bytes().to_vec(),
                role_code: role.to_vec(),
            };
            assert!(PublicEntity::is_authorized(
                &chengwei,
                &subject,
                &action,
                RolePermissionOperation::Propose
            ));
            assert!(PublicEntity::is_authorized(
                &chengwei,
                &subject,
                &action,
                RolePermissionOperation::Vote
            ));
        }
    });
}

#[test]
fn protected_genesis_institution_can_add_dynamic_role_without_mutating_fixed_roles() {
    use entitybase::{InstitutionRoleMutation, RolePermissionOperation};
    use frame_support::assert_ok;

    new_test_ext().execute_with(|| {
        let nrc = &primitives::cid::country::country_cb::COUNTRY_CB[0];
        let cid_number: publicentity::pallet::CidNumberOf<Runtime> = nrc
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NRC CID fits");
        fixture_public_role_people(
            &cid_number,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(nrc.cid_number)
                .iter()
                .copied()
                .map(AccountId::new)
                .collect::<Vec<_>>(),
        );
        let proposal_id = 9001;
        let dynamic_code = entitybase::generate_dynamic_role_code(
            publicentity::MODULE_TAG,
            cid_number.as_slice(),
            0,
            proposal_id,
        );
        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: primitives::cid::code::NRC,
                cid_number: cid_number.to_vec(),
                proposal_id,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "审计工作人员".as_bytes().to_vec(),
                    term_required: false,
                    seats: 1989,
                    permissions: vec![entitybase::RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: publicentity::MODULE_TAG.to_vec(),
                            action_code: u32::from(publicentity::pallet::ACTION_GOVERNANCE),
                        },
                        operation: RolePermissionOperation::Propose,
                    }],
                    assignments: vec![entitybase::InstitutionAssignmentTarget {
                        person_cid: fixture_person(
                            &AccountId::new(fixture_seat_wallets(nrc.cid_number)[0]),
                            "CTZN"
                        )
                        .to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source:
                            entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                        assignment_source_ref: b"proposal-9001".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    }],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-9001".to_vec(),
            }
        ));

        let dynamic_code: publicentity::RoleCodeOf =
            dynamic_code.try_into().expect("dynamic role code fits");
        assert!(publicentity::InstitutionRoles::<Runtime>::contains_key(
            &cid_number,
            &dynamic_code
        ));
        let fixed_code: publicentity::RoleCodeOf =
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("fixed role code fits");
        assert!(publicentity::InstitutionRoles::<Runtime>::contains_key(
            &cid_number,
            fixed_code
        ));

        let foundation = primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
        let foundation_cid: privateentity::pallet::CidNumberOf<Runtime> = foundation
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("foundation CID fits");
        let foundation_wallet = AccountId::new(foundation_fixture_wallet());
        let foundation_person = fixture_person(&foundation_wallet, "CTZN");
        for role in primitives::cid::country::citizenchain::CITIZENCHAIN_FIXED_ROLES {
            if primitives::institution_constraints::is_legal_representative_role(role.role_code) {
                continue;
            }
            let role_code = privateentity::RoleCodeOf::try_from(role.role_code.to_vec()).unwrap();
            let assignments: privateentity::institution::role::RoleAssignmentsOf<Runtime> =
                vec![entitybase::InstitutionAssignment {
                    cid_number: foundation_cid.clone(),
                    person_cid: foundation_person.clone(),
                    role_code: role_code.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                }]
                .try_into()
                .unwrap();
            privateentity::InstitutionRoleAssignments::<Runtime>::insert(
                &foundation_cid,
                &role_code,
                assignments,
            );
        }
        let foundation_proposal_id = 9002;
        let foundation_dynamic_code = entitybase::generate_dynamic_role_code(
            privateentity::MODULE_TAG,
            foundation_cid.as_slice(),
            0,
            foundation_proposal_id,
        );
        assert_ok!(PrivateEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: *b"SFGY",
                cid_number: foundation_cid.to_vec(),
                proposal_id: foundation_proposal_id,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "安全工作人员".as_bytes().to_vec(),
                    term_required: false,
                    seats: 1989,
                    permissions: vec![entitybase::RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: privateentity::MODULE_TAG.to_vec(),
                            action_code: u32::from(privateentity::pallet::ACTION_GOVERNANCE),
                        },
                        operation: RolePermissionOperation::Vote,
                    }],
                    assignments: vec![entitybase::InstitutionAssignmentTarget {
                        person_cid: foundation_person.to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source:
                            entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                        assignment_source_ref: b"proposal-9002".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    }],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-9002".to_vec(),
            }
        ));
        let foundation_dynamic_code: privateentity::RoleCodeOf = foundation_dynamic_code
            .try_into()
            .expect("foundation dynamic role code fits");
        assert!(privateentity::InstitutionRoles::<Runtime>::contains_key(
            &foundation_cid,
            foundation_dynamic_code
        ));
    });
}

#[test]
fn institution_transfer_route_uses_exact_fee_account() {
    use frame_support::BoundedVec;
    use onchain::CallFeeRoute;
    use primitives::cid::country::country_cb::COUNTRY_CB;

    new_test_ext().execute_with(|| {
        fixture_fixed_role_wallets(
            COUNTRY_CB[0].cid_number,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
        );
        let institution = AccountId::new(COUNTRY_CB[0].main_account);
        let fee_account = AccountId::new(COUNTRY_CB[0].fee_account);
        let beneficiary_account_id = AccountId::new([99u8; 32]);
        let call = RuntimeCall::Multisig(multisig::pallet::Call::propose_transfer {
            actor_cid_number: Some(
                COUNTRY_CB[0]
                    .cid_number
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .expect("NRC CID fits"),
            ),
            proposer_role_code: Some(
                primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                    .to_vec()
                    .try_into()
                    .expect("committee role fits"),
            ),
            funding_account_id: institution,
            beneficiary_account_id,
            amount: 10000,
            remark: BoundedVec::default(),
        });
        let signer = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
        let route = <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
            &signer, &call,
        );
        assert_eq!(
            route,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: fee_account,
            }
        );
    });
}

#[test]
fn nrc_he_fund_transfer_debits_he_and_pays_execution_fee_from_nrc_fee_account() {
    use entitybase::InstitutionMultisigQuery;
    use primitives::account_derive::RESERVED_NAME_HE;
    use primitives::cid::country::country_cb::NRC_HE_ACCOUNT;

    new_test_ext().execute_with(|| {
        fixture_fixed_role_wallets(
            COUNTRY_CB[0].cid_number,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
        );
        let nrc = &COUNTRY_CB[0];
        let cid: engingcore::types::CidNumber = nrc
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NRC CID fits");
        let role: engingcore::types::RoleCode =
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits");
        let he = AccountId::new(NRC_HE_ACCOUNT);
        let main = AccountId::new(nrc.main_account);
        let fee_account = AccountId::new(nrc.fee_account);
        let receiver = AccountId::new([99; 32]);
        let amount = 100_000;
        let _ = Balances::deposit_creating(&he, amount * 2);
        let _ = Balances::deposit_creating(&fee_account, amount);
        let he_before = Balances::free_balance(&he);
        let main_before = Balances::free_balance(&main);
        let fee_before = Balances::free_balance(&fee_account);
        let receiver_before = Balances::free_balance(&receiver);
        assert_eq!(
            RuntimeInstitutionQuery::lookup_institution_account(cid.as_slice(), RESERVED_NAME_HE),
            Some(he.clone())
        );

        assert_ok!(Multisig::propose_transfer(
            RuntimeOrigin::signed(AccountId::new(fixture_seat_wallets(nrc.cid_number)[0])),
            Some(cid),
            Some(role.clone()),
            he.clone(),
            receiver.clone(),
            amount,
            Default::default(),
        ));
        let pid = VotingEngine::next_proposal_id() - 1;
        assert_eq!(Balances::free_balance(&he), he_before);
        for admin in &fixture_seat_wallets(nrc.cid_number)
            [1..primitives::count_const::NRC_INTERNAL_THRESHOLD as usize]
        {
            assert_ok!(InternalVote::cast(
                RuntimeOrigin::signed(AccountId::new(*admin)),
                pid,
                internalvote::InternalVoteTicketClaim::InstitutionRole(role.clone()),
                true,
            ));
        }
        <VotingEngine as frame_support::traits::Hooks<BlockNumber>>::on_initialize(
            System::block_number(),
        );

        let fee = primitives::fee_policy::calculate_onchain_fee(amount);
        let nrc_share = fee * Balance::from(primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT) / 100;
        assert_eq!(
            VotingEngine::proposals(pid).unwrap().status,
            engingcore::STATUS_EXECUTED
        );
        assert_eq!(Balances::free_balance(&he), he_before - amount);
        assert_eq!(Balances::free_balance(&main), main_before);
        assert_eq!(Balances::free_balance(&receiver), receiver_before + amount);
        assert_eq!(
            Balances::free_balance(&fee_account),
            fee_before - fee + nrc_share
        );
    });
}

/// 使用真实 ML-DSA 交易验证机构代付、零余额拒绝及账户回收后的防重放。 / Use real ML-DSA transaction verification agency payment, zero balance rejection and account recovery to prevent replay.
#[test]
fn native_signed_transactions_require_balance_and_keep_nonce_after_reap() {
    use codec::{DecodeAll, Encode};
    use frame_support::{storage::with_transaction_unchecked, traits::fungible::Mutate};
    use pallet_revive::evm::runtime::EthExtra;
    use sp_runtime::{
        traits::{Header as _, TransactionExtension},
        transaction_validity::{InvalidTransaction, TransactionValidityError},
        TransactionOutcome,
    };

    new_test_ext().execute_with(|| {
        let child = [0x3b; 32];
        let public = mldsa::public_key(&child);
        let wallet = AccountId::new(mldsa::account_id(&public));
        let person = test_cid_number(&real_cid_number("runtime-nonce", "CTZN", "1"));
        assert_ok!(self_occupy(wallet.clone(), person.clone()));
        assert_eq!(Identity::person_account(&person), Some(wallet.clone()));
        assert_eq!(System::sufficients(&wallet), 0);
        assert!(!frame_system::Account::<Runtime>::contains_key(&wallet));

        let nrc = &COUNTRY_CB[0];
        let institution = test_cid_number(nrc.cid_number.as_bytes());
        let code = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER;
        let mut members: Vec<_> = fixture_seat_wallets(nrc.cid_number)
            .iter()
            .copied()
            .map(AccountId::new)
            .collect();
        members[0] = wallet.clone();
        fixture_public_role_people(&institution, code, &members);
        let main = AccountId::new(nrc.main_account);
        let fee = AccountId::new(nrc.fee_account);
        let _ = Balances::deposit_creating(&main, 20_000);
        let sponsor = RuntimeCall::Multisig(multisig::Call::propose_transfer {
            actor_cid_number: Some(institution),
            proposer_role_code: Some(code.to_vec().try_into().unwrap()),
            funding_account_id: main.clone(),
            beneficiary_account_id: AccountId::new([99; 32]),
            amount: 1_000,
            remark: Default::default(),
        });
        let header = Header::new(
            2,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        Executive::initialize_block(&header);
        let sign = |call: RuntimeCall, nonce, registered| {
            let mut checks: TxExtension = EthExtraImpl::get_eth_extension(nonce, 0);
            (checks.11).0 = Default::default();
            let implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
            let review = (call.clone(), checks.clone(), implicit).encode();
            let encoded = mldsa::sign_transaction(
                &child,
                &review,
                registered,
                &checks.encode(),
                &call.encode(),
            )
            .unwrap();
            UncheckedExtrinsic::decode_all(&mut encoded.as_slice()).unwrap()
        };
        let apply = |tx| {
            with_transaction_unchecked(|| {
                let result = Executive::apply_extrinsic(tx);
                if result.is_ok() {
                    TransactionOutcome::Commit(result)
                } else {
                    TransactionOutcome::Rollback(result)
                }
            })
        };

        let tx = sign(sponsor, 0, false);
        let remark = RuntimeCall::System(frame_system::Call::remark {
            remark: b"nonce".to_vec(),
        });
        let payment_error = TransactionValidityError::Invalid(InvalidTransaction::Payment);
        let fee_before = Balances::set_balance(&fee, 2_000);
        assert_eq!(Balances::free_balance(&wallet), 0);
        assert_eq!(apply(tx.clone()), Err(payment_error));
        assert_eq!(Balances::free_balance(&fee), fee_before);

        // 模拟旧机构已写入的引用，证明零余额限制独立于 CheckNonce 的账户存在检查。 / Simulate the reference written by the old institution to prove that the zero balance limit is independent of the account existence check of CheckNonce.
        System::inc_sufficients(&wallet);
        assert!(
            frame_system::CheckNonce::<Runtime>::validate_nonce_for_account(&wallet, 0).is_ok()
        );
        assert_eq!(apply(tx.clone()), Err(payment_error));
        assert_eq!(apply(sign(remark.clone(), 0, false)), Err(payment_error));
        assert_eq!(Balances::free_balance(&fee), fee_before);
        System::dec_sufficients(&wallet);

        Balances::set_balance(&wallet, EXISTENTIAL_DEPOSIT);
        Balances::set_balance(&fee, 0);
        assert_eq!(apply(tx.clone()), Err(payment_error));
        assert_eq!(System::account_nonce(&wallet), 0);
        assert!(mldsa::PqPublicKey::<Runtime>::get(&wallet).is_none());

        let fee_before = Balances::set_balance(&fee, 2_000);
        let main_before = Balances::free_balance(&main);
        assert!(matches!(apply(tx.clone()), Ok(Ok(_))));
        assert!(Balances::free_balance(&fee) < fee_before);
        assert_eq!(Balances::free_balance(&main), main_before);
        assert_eq!(Balances::free_balance(&wallet), EXISTENTIAL_DEPOSIT);
        assert_eq!(System::account_nonce(&wallet), 1);
        assert_eq!(mldsa::PqPublicKey::<Runtime>::get(&wallet), Some(public));

        Balances::set_balance(&wallet, 0);
        assert!(!frame_system::Account::<Runtime>::contains_key(&wallet));
        assert_eq!(Identity::person_account(&person), Some(wallet.clone()));
        assert_eq!(apply(tx.clone()), Err(payment_error));
        let _ = Balances::deposit_creating(&wallet, EXISTENTIAL_DEPOSIT);
        assert_eq!(System::account_nonce(&wallet), 1);
        assert_eq!(
            apply(tx),
            Err(TransactionValidityError::Invalid(InvalidTransaction::Stale))
        );
        assert!(matches!(apply(sign(remark, 1, true)), Ok(Ok(_))));
        assert_eq!(System::account_nonce(&wallet), 2);
    });
}

#[test]
fn institution_operation_debits_only_exact_fee_account_without_signer_fallback() {
    use frame_support::dispatch::GetDispatchInfo;
    use pallet_transaction_payment::OnChargeTransaction;
    use sp_runtime::transaction_validity::{InvalidTransaction, TransactionValidityError};

    type RuntimeCharge = <Runtime as pallet_transaction_payment::Config>::OnChargeTransaction;

    new_test_ext().execute_with(|| {
        fixture_fixed_role_wallets(
            COUNTRY_CB[0].cid_number,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
        );
        let actor_cid_number: publicentity::CidNumberOf<Runtime> = COUNTRY_CB[0]
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NRC CID fits");
        let signer = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
        let fee_account = AccountId::new(COUNTRY_CB[0].fee_account);
        let funding_account_id = AccountId::new(COUNTRY_CB[0].main_account);
        let call = RuntimeCall::Multisig(multisig::pallet::Call::propose_transfer {
            actor_cid_number: Some(actor_cid_number.clone()),
            proposer_role_code: Some(
                primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                    .to_vec()
                    .try_into()
                    .expect("committee role fits"),
            ),
            funding_account_id,
            beneficiary_account_id: AccountId::new([98u8; 32]),
            amount: 50_000,
            remark: Default::default(),
        });
        let dispatch_info = call.get_dispatch_info();

        let _ = Balances::deposit_creating(&signer, 1_000);
        let _ = Balances::deposit_creating(&fee_account, 1_000);
        let signer_before = Balances::free_balance(&signer);
        let fee_before = Balances::free_balance(&fee_account);

        let liquidity = <RuntimeCharge as OnChargeTransaction<Runtime>>::withdraw_fee(
            &signer,
            &call,
            &dispatch_info,
            primitives::fee_policy::ONCHAIN_MIN_FEE,
            primitives::fee_policy::TRANSACTION_TIP,
        )
        .expect("authorized institution operation must debit its exact fee account");
        assert!(liquidity.is_some());
        assert_eq!(Balances::free_balance(&signer), signer_before);
        assert_eq!(
            Balances::free_balance(&fee_account),
            fee_before - primitives::fee_policy::ONCHAIN_MIN_FEE
        );

        // 删除唯一费用账户映射后必须直接拒绝；即使管理员账户有钱也不允许改扣管理员。 / After deleting the unique fee account mapping, you must reject it directly; even if the administrator account has money, the administrator is not allowed to be deducted.
        let fee_name: publicentity::AccountNameOf<Runtime> =
            primitives::account_derive::RESERVED_NAME_FEE
                .to_vec()
                .try_into()
                .expect("fee account name fits");
        publicentity::InstitutionAccounts::<Runtime>::remove(&actor_cid_number, &fee_name);
        publicentity::AccountRegisteredCid::<Runtime>::remove(&fee_account);
        let signer_before_reject = Balances::free_balance(&signer);
        let error = <RuntimeCharge as OnChargeTransaction<Runtime>>::can_withdraw_fee(
            &signer,
            &call,
            &dispatch_info,
            primitives::fee_policy::ONCHAIN_MIN_FEE,
            primitives::fee_policy::TRANSACTION_TIP,
        )
        .expect_err("missing exact fee account must reject instead of falling back");
        assert!(matches!(
            error,
            TransactionValidityError::Invalid(InvalidTransaction::Call)
        ));
        assert_eq!(Balances::free_balance(&signer), signer_before_reject);
    });
}

/// 治理业务 pallet 的 `MODULE_TAG` 必须全局唯一。 / The `MODULE_TAG` of the governance business pallet must be globally unique.
///
/// 背景:投票引擎达终态后通过 `InternalVoteResultCallback` tuple 广播到 / Background: After the voting engine reaches the final state, it broadcasts through the `InternalVoteResultCallback` tuple to
/// 全部业务 Executor,各 Executor 靠 `ProposalData` 前缀的 MODULE_TAG 互斥 / All business Executor, each Executor relies on the MODULE_TAG prefix `ProposalData` mutually exclusive
/// 认领自己的提案。若两个模块碰撞,同一个提案可能被两个 Executor 同时执行, / Claim your own proposal. If two modules collide, the same proposal may be executed by two Executors at the same time.
/// 产生数据层异常。本测试在编译时固定捕获。 / Generate data layer anomalies. This test captures fixedly at the time of compilation.

/// benchmark 模式使用既有回调桩，必须返回 Ignored 且不执行生产发行。 / The benchmark mode uses the existing callback pile and must return Ignored without performing production distribution.
#[cfg(feature = "runtime-benchmarks")]
#[test]
fn joint_vote_benchmark_callback_ignores_execution_without_mutating_issuance() {
    new_test_ext().execute_with(|| {
        let proposal_id = 999_999u128;
        resolutionissue::pallet::VotingProposalCount::<Runtime>::put(1u32);
        let issued_before = resolutionissue::pallet::TotalIssued::<Runtime>::get();

        assert!(matches!(
            RuntimeJointVoteResultCallback::on_joint_vote_finalized(proposal_id, true),
            Ok(engingcore::ProposalExecutionOutcome::Ignored)
        ));
        assert_eq!(
            resolutionissue::pallet::VotingProposalCount::<Runtime>::get(),
            1u32
        );
        assert_eq!(
            resolutionissue::pallet::TotalIssued::<Runtime>::get(),
            issued_before
        );
        assert!(resolutionissue::pallet::Executed::<Runtime>::get(proposal_id).is_none());
    });
}

// 簇 2:装配集成测试(18 个用例) / Cluster 2: Assembly Integration Test (18 Use Cases)
#[cfg(not(feature = "runtime-benchmarks"))]
#[test]
fn joint_vote_callback_routes_to_resolution_issuance_and_executes() {
    use codec::Encode;
    new_test_ext().execute_with(|| {
        // 统一 ID：proposal_id 即投票引擎 ID，不再有双 ID 映射 / Unified ID: proposal_id is the voting engine ID, and there is no more dual ID mapping.
        let proposal_id = 99u128;
        let per_recipient_amount = 123u128;
        let allocations: Vec<resolutionissue::proposal::RecipientAmount<AccountId, Balance>> =
            COUNTRY_CB
                .iter()
                .skip(1)
                .map(|node| resolutionissue::proposal::RecipientAmount {
                    recipient_account_id: AccountId::new(node.main_account),
                    amount: per_recipient_amount,
                })
                .collect();
        let recipient_account_id = allocations
            .first()
            .expect("COUNTRY_CB has province_name recipients")
            .recipient_account_id
            .clone();
        let recipient_before = Balances::free_balance(&recipient_account_id);
        let total_amount = allocations
            .iter()
            .fold(0u128, |sum, item| sum.saturating_add(item.amount));

        // 测试中直接写入 ProposalData/Owner，生产路径必须走 create_*_with_data 原子入口。 / Write ProposalData/Owner directly in the test, and the production path must go through the create_*_with_data atomic entrance.
        let data = resolutionissue::proposal::IssuanceProposalData {
            actor_cid_number: COUNTRY_CB[0]
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("NRC CID fits"),
            proposer_role_code: primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits"),
            proposer_account_id: recipient_account_id.clone(),
            reason: b"runtime-integration".to_vec(),
            total_amount,
            allocations,
        };
        let mut encoded = Vec::from(resolutionissue::MODULE_TAG);
        encoded.extend_from_slice(&data.encode());
        let bounded_data: frame_support::BoundedVec<
            u8,
            <Runtime as engingcore::Config>::MaxProposalDataLen,
        > = encoded.try_into().expect("proposal data bound");
        let owner: frame_support::BoundedVec<u8, <Runtime as engingcore::Config>::MaxModuleTagLen> =
            resolutionissue::MODULE_TAG
                .to_vec()
                .try_into()
                .expect("module tag bound");
        engingcore::ProposalData::<Runtime>::insert(proposal_id, bounded_data);
        engingcore::ProposalOwner::<Runtime>::insert(proposal_id, owner);
        engingcore::Proposals::<Runtime>::insert(
            proposal_id,
            engingcore::Proposal {
                kind: engingcore::PROPOSAL_KIND_JOINT,
                stage: engingcore::STAGE_JOINT,
                status: engingcore::STATUS_PASSED,
                internal_code: None,
                actor_cid_number: Some(
                    COUNTRY_CB[0]
                        .cid_number
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .expect("NRC CID fits"),
                ),
                execution_account_id: None,
                subject_cid_numbers: Default::default(),
                start: 0u32,
                end: 100u32,
            },
        );

        resolutionissue::pallet::VotingProposalCount::<Runtime>::put(1u32);
        engingcore::CallbackExecutionScopes::<Runtime>::insert(proposal_id, ());
        assert_ok!(RuntimeJointVoteResultCallback::on_joint_vote_finalized(
            proposal_id,
            true
        ));
        engingcore::CallbackExecutionScopes::<Runtime>::remove(proposal_id);

        // 验证 VotingProposalCount 已递减 / Verify that VotingProposalCount has decreased
        assert_eq!(
            resolutionissue::pallet::VotingProposalCount::<Runtime>::get(),
            0u32
        );

        assert!(resolutionissue::pallet::Executed::<Runtime>::get(proposal_id).is_some());
        assert_eq!(
            resolutionissue::pallet::TotalIssued::<Runtime>::get(),
            total_amount
        );
        assert_eq!(
            Balances::free_balance(&recipient_account_id),
            recipient_before.saturating_add(per_recipient_amount)
        );
    });
}

#[test]
fn resolution_destro_internal_vote_flow_executes_destroy_and_reduces_issuance() {
    new_test_ext().execute_with(|| {
        fixture_fixed_role_wallets(
            COUNTRY_CB[0].cid_number,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
        );
        let nrc_institution_account = AccountId::new(COUNTRY_CB[0].main_account);
        let nrc_account = AccountId::new(COUNTRY_CB[0].main_account);
        let nrc_fee_account = AccountId::new(COUNTRY_CB[0].fee_account);
        let initial_balance: Balance = 1_000;
        let destroy_amount: Balance = 100;

        let _ = Balances::deposit_creating(&nrc_account, initial_balance);
        let _ = Balances::deposit_creating(&nrc_fee_account, initial_balance);
        let fee_before = Balances::free_balance(&nrc_fee_account);
        let issuance_before = Balances::total_issuance();

        assert_ok!(Destroy::propose_destroy(
            RuntimeOrigin::signed(AccountId::new(
                fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]
            )),
            COUNTRY_CB[0]
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("NRC CID fits"),
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits"),
            nrc_institution_account,
            destroy_amount,
        ));

        let pid = VotingEngine::next_proposal_id().saturating_sub(1);

        // 提案人 admins[0] 在 propose_destroy 时已自动计一票,从 admins[1] 起补足到阈值 13。 / The proponent admins[0] has automatically counted one vote at the time of propose_destroy, and it is replenished from admins [1] to the threshold of 13.
        for i in 1..13 {
            assert_ok!(InternalVote::cast(
                RuntimeOrigin::signed(AccountId::new(
                    fixture_seat_wallets(COUNTRY_CB[0].cid_number)[i]
                )),
                pid,
                internalvote::InternalVoteTicketClaim::InstitutionRole(
                    primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                        .to_vec()
                        .try_into()
                        .expect("committee role fits"),
                ),
                true,
            ));
        }
        // 投票判定与业务执行已解耦；当前区块维护钩子消费 PASSED 执行队列。 / Voting judgment and business execution have been decoupled; the current block maintenance hook consumption PASSED execution queue.
        let now = System::block_number();
        <VotingEngine as frame_support::traits::Hooks<BlockNumber>>::on_initialize(now);

        // 提案数据由 engingcore 延迟清理，执行后仍保留 / The proposal data is delayed by engingcore and will be retained after execution.
        assert!(VotingEngine::get_proposal_data(pid).is_some());

        assert_eq!(
            Balances::free_balance(&nrc_account),
            initial_balance - destroy_amount
        );
        let execution_fee = primitives::fee_policy::calculate_onchain_fee(destroy_amount);
        let nrc_fee_share =
            execution_fee * Balance::from(primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT) / 100;
        // 测试块没有可识别作者，安全基金账户也未在空测试创世中激活；对应份额按 / There is no identifiable author in the test block, and the safety fund account has not been activated in the empty test creation; the corresponding share is according to
        // 生产分账规则销毁。NRC 份额回到 NRC 自己的费用账户，不改变总发行量。 / Production division rules and destruction. The NRC share returns to the NRC's own fee account without changing the total circulation.
        assert_eq!(
            Balances::total_issuance(),
            issuance_before - destroy_amount - (execution_fee - nrc_fee_share),
        );
        assert_eq!(
            Balances::free_balance(&nrc_fee_account),
            fee_before - execution_fee + nrc_fee_share,
        );
    });
}

#[test]
fn runtime_fee_router_covers_free_onchain_vote_institution_and_reject_paths() {
    new_test_ext().execute_with(|| {
        fixture_fixed_role_wallets(
            COUNTRY_CB[0].cid_number,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
        );
        use onchain::CallFeeRoute;

        let who = AccountId::new([1u8; 32]);
        let recipient_account_id = AccountId::new([2u8; 32]);

        let system_call = RuntimeCall::System(frame_system::Call::remark {
            remark: b"x".to_vec(),
        });
        let free = <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
            &who,
            &system_call,
        );
        assert_eq!(free, primitives::fee_policy::FeeRoute::Free);

        let transfer_call = RuntimeCall::Balances(pallet_balances::Call::transfer_allow_death {
            dest: sp_runtime::MultiAddress::Id(recipient_account_id.clone()),
            value: 123,
        });
        let amount = <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
            &who,
            &transfer_call,
        );
        assert_eq!(amount, primitives::fee_policy::FeeRoute::Reject);

        let remark =
            frame_support::BoundedVec::<u8, frame_support::traits::ConstU32<99>>::try_from(
                b"ordinary transfer remark".to_vec(),
            )
            .expect("remark should fit");
        let transfer_with_remark_call =
            RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                beneficiary_account_id: recipient_account_id,
                amount: 456,
                remark,
            });
        let amount_with_remark = <RuntimeFeeRouter as CallFeeRoute<
            AccountId,
            RuntimeCall,
            Balance,
        >>::fee_route(&who, &transfer_with_remark_call);
        assert_eq!(
            amount_with_remark,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_transfer_fee(456, true),
                timing: primitives::fee_policy::FeeTiming::Execution,
                payer_account_id: who.clone(),
            }
        );

        let internal_vote_call = RuntimeCall::InternalVote(internalvote::pallet::Call::cast {
            proposal_id: 1,
            ticket_claim: internalvote::InternalVoteTicketClaim::Personal,
            approve: true,
        });
        let vote_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &who,
                &internal_vote_call,
            );
        assert_eq!(
            vote_kind,
            primitives::fee_policy::FeeRoute::Vote {
                payer_account_id: who.clone()
            }
        );

        let miner = AccountId::new([7u8; 32]);
        let fullnode_call =
            RuntimeCall::FullnodeIssue(fullnodeissue::pallet::Call::bind_reward_account {
                reward_account_id: AccountId::new([8u8; 32]),
            });
        let fullnode_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &miner,
                &fullnode_call,
            );
        assert_eq!(
            fullnode_kind,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: miner,
            }
        );

        let nrc_admin = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
        let nrc_institution_account = AccountId::new(COUNTRY_CB[0].main_account);
        let resolution_destro_call = RuntimeCall::Destroy(destroy::pallet::Call::propose_destroy {
            actor_cid_number: COUNTRY_CB[0]
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("NRC CID fits"),
            proposer_role_code: primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits"),
            institution_account_id: nrc_institution_account,
            amount: 456,
        });
        let resolution_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &nrc_admin,
                &resolution_destro_call,
            );
        assert_eq!(
            resolution_kind,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: AccountId::new(COUNTRY_CB[0].fee_account),
            }
        );
        let unauthorized =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &who,
                &resolution_destro_call,
            );
        assert_eq!(unauthorized, primitives::fee_policy::FeeRoute::Reject);


        let clearing_bank = &primitives::cid::country::country_ch::COUNTRY_CH[0];
        fixture_fixed_role_wallets(
            clearing_bank.cid_number,
            primitives::governance_skeleton::ROLE_CODE_DIRECTOR,
            &fixture_seat_wallets(clearing_bank.cid_number),
        );
        let clearing_admin = AccountId::new(fixture_seat_wallets(clearing_bank.cid_number)[0]);
        let offchain_call = RuntimeCall::Offchain(offchain::pallet::Call::submit_offchain_batch {
            actor_cid_number: clearing_bank
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("clearing bank CID fits"),
            actor_role_code: primitives::governance_skeleton::ROLE_CODE_DIRECTOR
                .to_vec()
                .try_into()
                .expect("director role fits"),
            institution_account_id: AccountId::new(clearing_bank.main_account),
            batch_seq: 1,
            batch: Default::default(),
            batch_signature: Default::default(),
        });
        let offchain_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &clearing_admin,
                &offchain_call,
            );
        assert_eq!(
            offchain_kind,
            primitives::fee_policy::FeeRoute::Offchain {
                fee_amount: 0,
                payer_account_id: primitives::fee_policy::OffchainFeePayer::BatchItemPayers,
            }
        );

        let unknown_balances_call =
            RuntimeCall::Balances(pallet_balances::Call::upgrade_accounts {
                who: vec![AccountId::new([9u8; 32])],
            });
        let unknown =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &who,
                &unknown_balances_call,
            );
        assert_eq!(unknown, primitives::fee_policy::FeeRoute::Reject);
    });
}

/// 联合提案的对方机构人员不能从发起机构的费用账户支付重试费用。 / The personnel of the other institution of the joint proposal cannot pay the retry fee from the fee account of the sponsoring institution.
#[test]
fn institution_retry_fee_requires_current_frozen_role_of_paying_institution() {
    use onchain::CallFeeRoute;
    use primitives::fee_policy::FeeRoute;

    new_test_ext().execute_with(|| {
        let nrc = &COUNTRY_CB[0];
        let prb = &primitives::cid::country::country_ch::COUNTRY_CH[0];
        let committee = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER;
        let director = primitives::governance_skeleton::ROLE_CODE_DIRECTOR;
        fixture_fixed_role_wallets(
            nrc.cid_number,
            committee,
            &fixture_seat_wallets(nrc.cid_number)[..2],
        );
        fixture_fixed_role_wallets(
            prb.cid_number,
            director,
            &fixture_seat_wallets(prb.cid_number)[..1],
        );
        let nrc_cid = test_cid_number(nrc.cid_number.as_bytes());
        let prb_cid = test_cid_number(prb.cid_number.as_bytes());
        let nrc_role = engingcore::RoleSubject {
            cid_number: nrc_cid.clone(),
            role_code: committee.to_vec().try_into().unwrap(),
        };
        let prb_role = engingcore::RoleSubject {
            cid_number: prb_cid,
            role_code: director.to_vec().try_into().unwrap(),
        };
        let nrc_wallet = AccountId::new(fixture_seat_wallets(nrc.cid_number)[0]);
        let prb_wallet = AccountId::new(fixture_seat_wallets(prb.cid_number)[0]);
        let nrc_subject = engingcore::AuthorizationSubject::Institution(nrc_role.clone());
        let prb_subject = engingcore::AuthorizationSubject::Institution(prb_role);
        let proposal_id = 41;
        let plan = engingcore::VotePlanOf::<AccountId>::try_new(
            engingcore::BusinessActionId {
                module_tag: b"fee-test".to_vec().try_into().unwrap(),
                action_code: 0,
            },
            b"fee-test".to_vec().try_into().unwrap(),
            nrc_subject.clone(),
            vec![nrc_subject.clone(), prb_subject.clone()],
            engingcore::VotingEngineKind::Joint,
            [0u8; 32],
        )
        .unwrap();
        engingcore::ProposalVotePlans::<Runtime>::insert(proposal_id, plan);
        engingcore::Proposals::<Runtime>::insert(
            proposal_id,
            engingcore::Proposal {
                kind: engingcore::PROPOSAL_KIND_JOINT,
                stage: engingcore::STAGE_INTERNAL,
                status: engingcore::STATUS_VOTING,
                internal_code: Some(primitives::cid::code::NRC),
                actor_cid_number: Some(nrc_cid.clone()),
                execution_account_id: None,
                subject_cid_numbers: Default::default(),
                start: 1,
                end: 2,
            },
        );
        assert_ok!(VotingEngine::snapshot_role_voters(
            proposal_id,
            nrc_subject,
            vec![fixture_person(&nrc_wallet, "CTZN").to_vec()],
        ));
        assert_ok!(VotingEngine::snapshot_role_voters(
            proposal_id,
            prb_subject,
            vec![fixture_person(&prb_wallet, "CTZN").to_vec()],
        ));
        let call =
            RuntimeCall::VotingEngine(engingcore::Call::retry_passed_proposal { proposal_id });
        let route = |wallet: &AccountId| {
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                wallet, &call,
            )
        };
        assert_eq!(route(&prb_wallet), FeeRoute::Reject);
        assert_eq!(
            route(&AccountId::new(fixture_seat_wallets(nrc.cid_number)[1])),
            FeeRoute::Reject
        );
        assert_eq!(
            route(&nrc_wallet),
            FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: AccountId::new(nrc.fee_account),
            },
        );
        publicentity::InstitutionRoleAssignments::<Runtime>::remove(&nrc_cid, nrc_role.role_code);
        assert_eq!(route(&nrc_wallet), FeeRoute::Reject);
    });
}

#[test]
fn runtime_fee_router_treats_proposals_as_operations_not_votes() {
    new_test_ext().execute_with(|| {
        fixture_fixed_role_wallets(
            COUNTRY_CB[0].cid_number,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
        );
        use onchain::CallFeeRoute;

        let (p1, _) = sr25519::Pair::generate();
        let (p2, _) = sr25519::Pair::generate();
        let signer1 = MultiSigner::from(p1.public());
        let who: AccountId = signer1.into_account();
        let admin2: AccountId = MultiSigner::from(p2.public()).into_account();

        let beneficiary_account_id = AccountId::new([78u8; 32]);
        let admins: personal::pallet::AdminsOf<Runtime> = vec![who.clone(), admin2.clone()]
            .into_iter()
            .map(|account_id| personal::Admin {
                account_id,
                family_name: personal::FamilyName::truncate_from("管理".as_bytes().to_vec()),
                given_name: personal::GivenName::truncate_from("员".as_bytes().to_vec()),
            })
            .collect::<Vec<_>>()
            .try_into()
            .expect("admins should fit");
        // 创建提案是普通操作，只有后续 cast 才是固定 1 元投票。 / Creating a proposal is an ordinary operation, and only the subsequent cast is a fixed 1 yuan vote.
        let account_name: personal::pallet::AccountNameOf<Runtime> = b"runtime-test-personal"
            .to_vec()
            .try_into()
            .expect("account_name should fit");

        let create_call = RuntimeCall::Personal(personal::pallet::Call::propose_create {
            account_name,
            admins: admins.clone(),
            regular_threshold: 2,
            amount: 1_000,
        });
        let create_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &who,
                &create_call,
            );
        assert_eq!(
            create_kind,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: who.clone(),
            }
        );

        let nrc_admin = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
        let close_call = RuntimeCall::PublicEntity(
            publicentity::pallet::Call::propose_close_public_institution {
                actor_cid_number: COUNTRY_CB[0]
                    .cid_number
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .expect("NRC CID fits"),
                proposer_role_code: primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                    .to_vec()
                    .try_into()
                    .expect("committee role fits"),
                institution_account_id: AccountId::new(COUNTRY_CB[0].main_account),
                beneficiary_account_id,
            },
        );
        let close_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &nrc_admin,
                &close_call,
            );
        assert_eq!(
            close_kind,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: AccountId::new(COUNTRY_CB[0].fee_account),
            }
        );

        let institution =
            AccountId::new(primitives::cid::country::country_cb::COUNTRY_CB[0].main_account);
        let transfer_call = RuntimeCall::Multisig(multisig::pallet::Call::propose_transfer {
            actor_cid_number: Some(
                COUNTRY_CB[0]
                    .cid_number
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .expect("NRC CID fits"),
            ),
            proposer_role_code: Some(
                primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                    .to_vec()
                    .try_into()
                    .expect("committee role fits"),
            ),
            funding_account_id: institution,
            beneficiary_account_id: AccountId::new([79u8; 32]),
            amount: 88_888,
            remark: frame_support::BoundedVec::default(),
        });
        let transfer_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &nrc_admin,
                &transfer_call,
            );
        assert_eq!(
            transfer_kind,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: AccountId::new(COUNTRY_CB[0].fee_account),
            }
        );
    });
}

#[test]
fn multisig_reserved_checker_rejects_stake_and_fee_accounts() {
    let stake = AccountId::new(primitives::cid::country::country_ch::COUNTRY_CH[0].stake_account);
    assert!(RuntimeReservedAccountGuard::is_reserved(&stake));

    let fee_account =
        AccountId::new(primitives::cid::country::country_ch::COUNTRY_CH[0].fee_account);
    assert!(RuntimeReservedAccountGuard::is_reserved(&fee_account));
}

#[test]
fn runtime_call_filter_blocks_disabled_and_low_level_calls() {
    // 过滤器包含链上迁移状态，按FRAME真实调用环境验证原有禁用矩阵。 / The filter contains the migration status on the chain, and the original disable matrix is verified according to the REAL CALL environment of FRAME.
    sp_io::TestExternalities::default().execute_with(|| {
        let stake =
            AccountId::new(primitives::cid::country::country_ch::COUNTRY_CH[0].stake_account);
        let dst = AccountId::new([9u8; 32]);

        let blocked_by_id = RuntimeCall::Balances(pallet_balances::Call::force_transfer {
            source: sp_runtime::MultiAddress::Id(stake),
            dest: sp_runtime::MultiAddress::Id(dst.clone()),
            value: 1,
        });
        assert!(!RuntimeCallFilter::contains(&blocked_by_id));

        let stake_raw = primitives::cid::country::country_ch::COUNTRY_CH[0].stake_account;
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
                    primitives::cid::country::country_ch::COUNTRY_CH[0].stake_account,
                )),
                amount: 1,
            });
        assert!(!RuntimeCallFilter::contains(&blocked_force_unreserve));

        let blocked_force_set_balance =
            RuntimeCall::Balances(pallet_balances::Call::force_set_balance {
                who: sp_runtime::MultiAddress::Id(AccountId::new(
                    primitives::cid::country::country_ch::COUNTRY_CH[0].stake_account,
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

#[test]
fn runtime_call_filter_blocks_every_offchain_transaction_call() {
    // 过滤器包含链上迁移状态，按FRAME真实调用环境验证原有禁用矩阵。 / The filter contains the migration status on the chain, and the original disable matrix is verified according to the REAL CALL environment of FRAME.
    sp_io::TestExternalities::default().execute_with(|| {
        let clearing_bank = &primitives::cid::country::country_ch::COUNTRY_CH[0];
        let actor_cid_number: offchain::InstitutionCidNumber = clearing_bank
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("clearing bank CID fits");
        let actor_role_code: offchain::ActorRoleCode =
            primitives::governance_skeleton::ROLE_CODE_DIRECTOR
                .to_vec()
                .try_into()
                .expect("director role fits");
        let peer_id: offchain::ClearingPeerId = b"12D3KooW12345678901234567890123456789012345678"
            .to_vec()
            .try_into()
            .expect("test PeerId fits");
        let rpc_domain: frame_support::BoundedVec<u8, sp_core::ConstU32<128>> = b"clearing.example"
            .to_vec()
            .try_into()
            .expect("test RPC domain fits");

        // Offchain 当前整体禁用；调用索引 30-34、40-41、50-52 / Offchain is currently disabled as a whole; call index 30-34, 40-41, 50-52
        // 必须全部经过同一 fail-closed 分支，不能只锁住批次提交入口。 / All must go through the same fail-closed branch, and the batch submission entrance cannot only be locked.
        let disabled_calls = [
            (
                "bind_clearing_bank",
                RuntimeCall::Offchain(offchain::pallet::Call::bind_clearing_bank {
                    bank_cid: actor_cid_number.clone(),
                }),
            ),
            (
                "deposit",
                RuntimeCall::Offchain(offchain::pallet::Call::deposit { amount: 1 }),
            ),
            (
                "withdraw",
                RuntimeCall::Offchain(offchain::pallet::Call::withdraw { amount: 1 }),
            ),
            (
                "switch_bank",
                RuntimeCall::Offchain(offchain::pallet::Call::switch_bank {
                    new_bank_cid: actor_cid_number.clone(),
                }),
            ),
            (
                "submit_offchain_batch",
                RuntimeCall::Offchain(offchain::pallet::Call::submit_offchain_batch {
                    actor_cid_number: actor_cid_number.clone(),
                    actor_role_code: actor_role_code.clone(),
                    institution_account_id: AccountId::new(clearing_bank.main_account),
                    batch_seq: 1,
                    batch: Default::default(),
                    batch_signature: Default::default(),
                }),
            ),
            (
                "propose_l2_fee_rate",
                RuntimeCall::Offchain(offchain::pallet::Call::propose_l2_fee_rate {
                    actor_cid_number: actor_cid_number.clone(),
                    actor_role_code: actor_role_code.clone(),
                    institution_account_id: AccountId::new(clearing_bank.main_account),
                    new_rate_bp: 1,
                }),
            ),
            (
                "set_max_l2_fee_rate",
                RuntimeCall::Offchain(offchain::pallet::Call::set_max_l2_fee_rate { new_max: 1 }),
            ),
            (
                "register_clearing_bank",
                RuntimeCall::Offchain(offchain::pallet::Call::register_clearing_bank {
                    actor_cid_number: actor_cid_number.clone(),
                    actor_role_code: actor_role_code.clone(),
                    peer_id,
                    rpc_domain: rpc_domain.clone(),
                    rpc_port: 9_944,
                }),
            ),
            (
                "update_clearing_bank_endpoint",
                RuntimeCall::Offchain(offchain::pallet::Call::update_clearing_bank_endpoint {
                    actor_cid_number: actor_cid_number.clone(),
                    actor_role_code: actor_role_code.clone(),
                    new_domain: rpc_domain,
                    new_port: 9_945,
                }),
            ),
            (
                "unregister_clearing_bank",
                RuntimeCall::Offchain(offchain::pallet::Call::unregister_clearing_bank {
                    actor_cid_number,
                    actor_role_code,
                }),
            ),
        ];

        for (call_name, call) in disabled_calls {
            assert!(
                !RuntimeCallFilter::contains(&call),
                "Offchain::{call_name} 在业务未启用时必须被 RuntimeCallFilter 拒绝"
            );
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
    let source = include_str!("../src/configs.rs");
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

#[cfg(not(feature = "runtime-benchmarks"))]
#[test]
fn joint_vote_callback_missing_proposal_and_runtime_upgrade_route() {
    new_test_ext().execute_with(|| {
        // 不存在的提案 ID 应返回错误 / The non-existent proposal ID should return an error
        assert!(RuntimeJointVoteResultCallback::on_joint_vote_finalized(999_999, true).is_err());

        // 测试中直接写入 engingcore 存储；生产路径必须走 create_*_with_data 原子入口。 / Write directly to the engingcore storage in the test; the production path must go through the create_*_with_data atomic entrance.
        let proposal_id = 7u128;
        let proposer = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
        let reason: upgrade::pallet::ReasonOf<Runtime> =
            b"upgrade".to_vec().try_into().expect("reason");
        let code: upgrade::pallet::CodeOf<Runtime> = vec![1u8, 2, 3].try_into().expect("code");
        let code_hash = <Runtime as frame_system::Config>::Hashing::hash(code.as_slice());

        let proposal = upgrade::pallet::Proposal::<Runtime> {
            actor_cid_number: COUNTRY_CB[0]
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("NRC CID fits"),
            actor_role_code: primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits"),
            proposer_account_id: proposer,
            reason,
            code_hash,
            expected_pow_params_hash: Default::default(),
            new_pow_params: Default::default(),
        };
        let mut encoded = Vec::from(upgrade::MODULE_TAG);
        encoded.extend_from_slice(&codec::Encode::encode(&proposal));
        let bounded_data: frame_support::BoundedVec<
            u8,
            <Runtime as engingcore::Config>::MaxProposalDataLen,
        > = encoded.try_into().expect("proposal data bound");
        let owner: frame_support::BoundedVec<u8, <Runtime as engingcore::Config>::MaxModuleTagLen> =
            upgrade::MODULE_TAG
                .to_vec()
                .try_into()
                .expect("module tag bound");
        engingcore::ProposalData::<Runtime>::insert(proposal_id, bounded_data);
        engingcore::ProposalOwner::<Runtime>::insert(proposal_id, owner);
        let code_vec = code.into_inner();
        let object_len = u32::try_from(code_vec.len()).expect("runtime code length fits u32");
        let object_hash = <Runtime as frame_system::Config>::Hashing::hash(&code_vec);
        let bounded_object: frame_support::BoundedVec<
            u8,
            <Runtime as engingcore::Config>::MaxProposalObjectLen,
        > = code_vec.try_into().expect("runtime code object bound");
        engingcore::ProposalObject::<Runtime>::insert(proposal_id, bounded_object);
        engingcore::ProposalObjectMeta::<Runtime>::insert(
            proposal_id,
            engingcore::ProposalObjectMetadata {
                kind: upgrade::pallet::PROPOSAL_OBJECT_KIND_RUNTIME_WASM,
                object_len,
                object_hash,
            },
        );
        engingcore::Proposals::<Runtime>::insert(
            proposal_id,
            engingcore::Proposal {
                kind: engingcore::PROPOSAL_KIND_JOINT,
                stage: engingcore::STAGE_JOINT,
                status: engingcore::STATUS_REJECTED,
                internal_code: None,
                actor_cid_number: Some(
                    COUNTRY_CB[0]
                        .cid_number
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .expect("NRC CID fits"),
                ),
                execution_account_id: None,
                subject_cid_numbers: Default::default(),
                start: 0u32,
                end: 100u32,
            },
        );

        // 回调拒绝后，业务摘要保持创建时快照，终态由 engingcore 统一维护。 / After the callback is rejected, the business summary maintains the snapshot at the time of creation, and the final state is maintained by engingcore.
        engingcore::CallbackExecutionScopes::<Runtime>::insert(proposal_id, ());
        let outcome = RuntimeJointVoteResultCallback::on_joint_vote_finalized(proposal_id, false)
            .expect("upgrade callback should succeed");
        engingcore::CallbackExecutionScopes::<Runtime>::remove(proposal_id);
        assert_eq!(outcome, engingcore::ProposalExecutionOutcome::Executed);
        let raw = engingcore::Pallet::<Runtime>::get_proposal_data(proposal_id)
            .expect("proposal data should exist");
        let tag = upgrade::MODULE_TAG;
        assert!(
            raw.len() >= tag.len() && &raw[..tag.len()] == tag,
            "MODULE_TAG mismatch"
        );
        let updated = upgrade::pallet::Proposal::<Runtime>::decode(&mut &raw[tag.len()..])
            .expect("should decode");
        assert_eq!(updated.code_hash, code_hash);
        assert_eq!(
            engingcore::Proposals::<Runtime>::get(proposal_id)
                .expect("engine proposal should exist")
                .status,
            engingcore::STATUS_REJECTED
        );
    });
}

// 公民身份上链统一由 identity 承载：注册局管理员提交交易，公民钱包签名确认。 / The identity on the chain of citizenship is unified and carried by identity: the administrator of the registry submits the transaction, and the CitizenWallet signs for confirmation.
#[test]
fn runtime_citizen_identity_frg_province_admin_registers_voting_identity() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) =
            setup_frg_citizen_identity_admin(b"HU");
        let signer_pair =
            sr25519::Pair::from_string("//citizen-wallet-1", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let citizen_cid_number: identity::CidNumberBound =
            real_cid_number("RUNTIME-0001", "CTZN", "1")
                .try_into()
                .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();
        // 占号先行:身份写入前置(占即绑用户钱包账户 + 用户占号签名)。 / Occupy the number first: the identity is written in front (occupy and bind the user's wallet account + user's account signature).
        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            actor_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&account_id),
            expires_at,
            sign_cid_occupy(&signer_pair, &citizen_cid_number, &account_id, expires_at,),
        ));
        let payload = build_voting_identity_payload(
            account_id.clone(),
            &real_cid_number("RUNTIME-0001", "CTZN", "1"),
            b"HU",
            b"4301",
            b"4301001",
        );
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(
                &signer_pair,
                &payload.cid_number.clone(),
                &payload,
            );

        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            actor_role_code,
            payload,
            identity_version,
            authorization_expires_at,
            signature,
        ));

        assert!(identity::VotingIdentityByCid::<Runtime>::contains_key(
            &citizen_cid_number
        ));
        assert_eq!(
            Identity::citizen_subject(&account_id),
            Some(identity::CitizenSubject {
                cid_number: citizen_cid_number,
                account_id,
            })
        );
        assert_eq!(identity::CountryVotingCount::<Runtime>::get(), 1);
    });
}

#[test]
fn registration_accepts_all_three_wallets_and_rewards_the_main_account() {
    use codec::Encode;

    for candidate in [false, true] {
        for slot in 0..3 {
            new_test_ext().execute_with(|| {
                let (_, registrar, actor_cid, actor_role) = setup_frg_citizen_identity_admin(b"HU");
                let main_pair = sr25519::Pair::from_seed(&[51; 32]);
                let backup_pair = sr25519::Pair::from_seed(&[52; 32]);
                let pq_seed = [53; 32];
                let main = AccountId::new(main_pair.public().0);
                let backup = AccountId::new(backup_pair.public().0);
                let pq = AccountId::new(mldsa::account_id(&mldsa::public_key(&pq_seed)));
                let cid = test_cid_number(&real_cid_number("IDENTITY-THREE-WALLETS", "CTZN", "1"));
                let accounts = [main.clone(), backup.clone(), pq.clone()];
                let expires_at = cid_authorization_expires_at();
                let binding = identity::CidOccupyAuthorization {
                    genesis_hash: System::block_hash(0),
                    cid_number: cid.clone(),
                    accounts: accounts.clone(),
                    expected_binding_revision: 0,
                    expires_at,
                };
                let sign = |message: &[u8], index| -> identity::SignatureOf<Runtime> {
                    let bytes = match index {
                        0 => main_pair.sign(message).0.to_vec(),
                        1 => backup_pair.sign(message).0.to_vec(),
                        _ => {
                            let (public, signature) = mldsa::sign_with_public(&pq_seed, message).unwrap();
                            mldsa::encode_pq_signature(&public, &signature)
                        }
                    };
                    bytes.try_into().expect("bounded signature")
                };
                let message = primitives::sign::signing_message(
                    primitives::sign::OP_SIGN_CID_OCCUPY, &binding.encode(),
                );
                assert_ok!(Identity::occupy_cid(
                    RuntimeOrigin::signed(registrar.clone()), actor_cid.clone(), actor_role.clone(),
                    cid.clone(), accounts, expires_at, [sign(&message, 0), sign(&message, 1), sign(&message, 2)],
                ));
                assert!(!mldsa::PqPublicKey::<Runtime>::contains_key(&pq));

                let voting = build_voting_identity_payload(main.clone(), &cid, b"HU", b"4301", b"4301001");
                let sign_registration = |payload: Vec<u8>| {
                    let authorization = [
                        System::block_hash(0).encode(),
                        payload,
                        0u64.encode(),
                        expires_at.encode(),
                    ].concat();
                    let message = primitives::sign::signing_message(
                        primitives::sign::OP_SIGN_CITIZEN_IDENTITY, &authorization,
                    );
                    sign(&message, slot)
                };
                if candidate {
                    let payload = identity::CandidateIdentityPayload {
                        voting,
                        birth_province_code: test_area_code(b"HU"),
                        birth_city_code: test_area_code(b"4301"),
                        birth_town_code: test_area_code(b"4301001"),
                        family_name: b"Runtime".to_vec().try_into().unwrap(),
                        given_name: b"Citizen".to_vec().try_into().unwrap(),
                        citizen_sex: identity::CitizenSex::Male,
                        birth_date: 20000101,
                    };
                    let signature = sign_registration(payload.encode());
                    assert_ok!(Identity::upgrade_to_candidate_identity(
                        RuntimeOrigin::signed(registrar), actor_cid, actor_role, payload,
                        0, expires_at, signature,
                    ));
                } else {
                    let signature = sign_registration(voting.encode());
                    if slot == 1 {
                        // The same signed request becomes invalid once its signer leaves the binding.
                        identity::CidByAccountId::<Runtime>::remove(&backup);
                        assert_noop!(
                            Identity::register_voting_identity(
                                RuntimeOrigin::signed(registrar.clone()), actor_cid.clone(),
                                actor_role.clone(), voting.clone(), 0, expires_at, signature.clone(),
                            ),
                            identity::Error::<Runtime>::InvalidCitizenSignature
                        );
                        identity::CidByAccountId::<Runtime>::insert(&backup, &cid);
                    }
                    assert_ok!(Identity::register_voting_identity(
                        RuntimeOrigin::signed(registrar), actor_cid, actor_role, voting,
                        0, expires_at, signature,
                    ));
                }
                assert!(citizenissue::PendingAccountRewarded::<Runtime>::contains_key(&main));
                assert!(!citizenissue::PendingAccountRewarded::<Runtime>::contains_key(&backup));
                assert!(!citizenissue::PendingAccountRewarded::<Runtime>::contains_key(&pq));
            });
        }
    }
}

#[test]
fn runtime_citizen_identity_frg_admin_cannot_register_other_province() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) =
            setup_frg_citizen_identity_admin(b"HU");
        let signer_pair =
            sr25519::Pair::from_string("//citizen-wallet-2", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let payload = build_voting_identity_payload(
            account_id,
            &real_cid_number("RUNTIME-0002", "CTZN", "1"),
            b"GD",
            b"4401",
            b"4401001",
        );
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(
                &signer_pair,
                &payload.cid_number.clone(),
                &payload,
            );

        assert_noop!(
            Identity::register_voting_identity(
                RuntimeOrigin::signed(registrar),
                actor_cid_number,
                actor_role_code,
                payload,
                identity_version,
                authorization_expires_at,
                signature,
            ),
            identity::Error::<Runtime>::UnauthorizedRegistrar
        );
    });
}

#[test]
fn runtime_citizen_identity_reader_reads_voting_and_candidate_identity() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) =
            setup_frg_citizen_identity_admin(b"HU");
        let signer_pair =
            sr25519::Pair::from_string("//citizen-wallet-3", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let citizen_cid_number: identity::CidNumberBound =
            real_cid_number("RUNTIME-0003", "CTZN", "1")
                .try_into()
                .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();
        // 占号先行:身份写入前置(占即绑用户钱包账户 + 用户占号签名)。 / Occupy the number first: the identity is written in front (occupy and bind the user's wallet account + user's account signature).
        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            actor_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&account_id),
            expires_at,
            sign_cid_occupy(&signer_pair, &citizen_cid_number, &account_id, expires_at,),
        ));
        let voting = build_voting_identity_payload(
            account_id.clone(),
            &real_cid_number("RUNTIME-0003", "CTZN", "1"),
            b"HU",
            b"4301",
            b"4301001",
        );
        let candidate = identity::CandidateIdentityPayload {
            voting,
            birth_province_code: test_area_code(b"HU"),
            birth_city_code: test_area_code(b"4301"),
            birth_town_code: test_area_code(b"4301001"),
            family_name: b"Runtime".to_vec().try_into().expect("family name fits"),
            given_name: b"Citizen".to_vec().try_into().expect("given name fits"),
            citizen_sex: identity::CitizenSex::Male,
            birth_date: 20000101,
        };
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(
                &signer_pair,
                &candidate.voting.cid_number.clone(),
                &candidate,
            );

        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            actor_role_code,
            candidate,
            identity_version,
            authorization_expires_at,
            signature,
        ));

        let town_scope = identity::PopulationScope::Town(
            test_area_code(b"HU"),
            test_area_code(b"4301"),
            test_area_code(b"4301001"),
        );
        assert!(RuntimeCitizenIdentityReader::voting_subject(&account_id, &town_scope).is_some());
        assert!(
            RuntimeCitizenIdentityReader::candidate_subject(&account_id, &town_scope).is_some()
        );
        assert_eq!(
            RuntimeCitizenIdentityReader::population_data(&town_scope)
                .expect("runtime population data should be ready")
                .eligible_total,
            1
        );
    });
}

#[test]
fn runtime_registrar_rebind_preserves_candidate_cid_and_enforces_residence_scope() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, hu_role_code) =
            setup_frg_citizen_identity_admin(b"HU");
        let current_pair =
            sr25519::Pair::from_string("//candidate-current-account", None).expect("current pair");
        let current_account_id = AccountId::new(current_pair.public().0);
        let new_pair =
            sr25519::Pair::from_string("//candidate-new-account", None).expect("new pair");
        let new_account_id = AccountId::new(new_pair.public().0);
        let citizen_cid_number: identity::CidNumberBound =
            real_cid_number("RUNTIME-REBIND-CANDIDATE", "CTZN", "1")
                .try_into()
                .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();

        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            hu_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&current_account_id),
            expires_at,
            sign_cid_occupy(
                &current_pair,
                &citizen_cid_number,
                &current_account_id,
                expires_at,
            ),
        ));
        let voting = build_voting_identity_payload(
            current_account_id.clone(),
            citizen_cid_number.as_slice(),
            b"HU",
            b"4301",
            b"4301001",
        );
        let candidate = identity::CandidateIdentityPayload {
            voting,
            birth_province_code: test_area_code(b"HU"),
            birth_city_code: test_area_code(b"4301"),
            birth_town_code: test_area_code(b"4301001"),
            family_name: b"Runtime".to_vec().try_into().expect("family name fits"),
            given_name: b"Rebind".to_vec().try_into().expect("given name fits"),
            citizen_sex: identity::CitizenSex::Female,
            birth_date: 20000101,
        };
        let (candidate_identity_version, candidate_expires_at, candidate_signature) =
            sign_citizen_identity_authorization(
                &current_pair,
                &candidate.voting.cid_number.clone(),
                &candidate,
            );
        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            hu_role_code.clone(),
            candidate,
            candidate_identity_version,
            candidate_expires_at,
            candidate_signature,
        ));
        let voting_identity_before =
            identity::VotingIdentityByCid::<Runtime>::get(&citizen_cid_number)
                .expect("voting identity exists");
        let candidate_identity_before =
            identity::CandidateIdentityByCid::<Runtime>::get(&citizen_cid_number)
                .expect("candidate identity exists");
        let new_account_signature = sign_cid_registrar_rebind(
            &new_pair,
            &citizen_cid_number,
            &current_account_id,
            &new_account_id,
            1,
            expires_at,
        );

        // 同一 FRG 管理员即使另持异省岗位，也不能越过目标公民居住省辖区。 / Even if the same FRG administrator holds a different provincial position, he cannot cross the jurisdiction of the target citizen's province.
        let (_, other_registrar, other_actor_cid_number, gd_role_code) =
            setup_frg_citizen_identity_admin(b"GD");
        assert_eq!(other_registrar, registrar);
        assert_noop!(
            Identity::registrar_rebind_cid(
                RuntimeOrigin::signed(other_registrar),
                other_actor_cid_number,
                gd_role_code,
                citizen_cid_number.clone(),
                identity::CidSlot::Main,
                new_account_id.clone(),
                1,
                expires_at,
                new_account_signature.clone(),
            ),
            identity::Error::<Runtime>::UnauthorizedRegistrar
        );
        assert_eq!(
            identity::AccountIdByCid::<Runtime>::get(&citizen_cid_number),
            Some(current_account_id.clone())
        );

        // 对应省 FRG 直接办理换绑；不创建换绑投票，也不要求当前账户签名。 / The corresponding provincial FRG directly handles the change of binding; no change of binding voting is created, and the signature of the current account is not required.
        assert_ok!(Identity::registrar_rebind_cid(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            hu_role_code,
            citizen_cid_number.clone(),
            identity::CidSlot::Main,
            new_account_id.clone(),
            1,
            expires_at,
            new_account_signature,
        ));
        assert_eq!(
            identity::AccountIdByCid::<Runtime>::get(&citizen_cid_number),
            Some(new_account_id.clone())
        );
        assert_eq!(
            identity::CidByAccountId::<Runtime>::get(&current_account_id),
            None
        );
        assert_eq!(
            identity::BindingRevisionByCid::<Runtime>::get(&citizen_cid_number),
            Some(2)
        );
        assert_eq!(
            identity::VotingIdentityByCid::<Runtime>::get(&citizen_cid_number),
            Some(voting_identity_before)
        );
        assert_eq!(
            identity::CandidateIdentityByCid::<Runtime>::get(&citizen_cid_number),
            Some(candidate_identity_before)
        );
        let town_scope = identity::PopulationScope::Town(
            test_area_code(b"HU"),
            test_area_code(b"4301"),
            test_area_code(b"4301001"),
        );
        assert!(
            RuntimeCitizenIdentityReader::voting_subject(&current_account_id, &town_scope)
                .is_none()
        );
        assert!(
            RuntimeCitizenIdentityReader::candidate_subject(&current_account_id, &town_scope)
                .is_none()
        );
        assert!(
            RuntimeCitizenIdentityReader::voting_subject(&new_account_id, &town_scope).is_some()
        );
        assert!(
            RuntimeCitizenIdentityReader::candidate_subject(&new_account_id, &town_scope).is_some()
        );
    });
}

fn set_runtime_square_platform_membership(cid_number: identity::CidNumberBound, paid_until: u64) {
    square::Subscriptions::<Runtime>::insert(
        (cid_number, square::IssuerKey::Platform),
        square::SubscriptionState {
            plan: square::SubscriptionPlan::Platform {
                membership_level: square::MembershipLevel::Freedom,
            },
            started_at: 1,
            last_charged_at: 1,
            charge_fen: 1,
            paid_until,
            subscription_status: square::SubscriptionStatus::Active,
            price_fen: 1,
            suspend_reason: None,
        },
    );
}

#[test]
fn runtime_square_post_normal_publish_requires_and_records_active_cid() {
    new_test_ext().execute_with(|| {
        let signer_account_id = AccountId::new([42u8; 32]);
        let cid_number = real_cid_number("SQUARE-ANON-NORMAL", "CTZN", "1");
        let bounded_cid_number: identity::CidNumberBound = cid_number
            .clone()
            .try_into()
            .expect("cid number should fit");
        assert_ok!(self_occupy(signer_account_id.clone(), bounded_cid_number.clone()));
        set_runtime_square_platform_membership(bounded_cid_number.clone(), 1_893_456_000_000);
        assert_ok!(Square::publish_post(
            RuntimeOrigin::signed(signer_account_id.clone()),
            b"sqp_runtime_normal".to_vec(),
            square::SquarePostType::Document,
            [3u8; 32],
            b"sqr_runtime_normal".to_vec(),
        ));

        let stored_post_id: square::PostIdOf<Runtime> = b"sqp_runtime_normal"
            .to_vec()
            .try_into()
            .expect("post id fits");
        let stored = square::SquarePosts::<Runtime>::get(stored_post_id)
            .expect("square post should be indexed");
        assert_eq!(stored.signer_account_id, signer_account_id);
        assert_eq!(stored.cid_number, bounded_cid_number);
        assert_eq!(stored.post_type, square::SquarePostType::Document);
        assert_eq!(stored.post_category, square::SquarePostCategory::Normal);
        assert_eq!(
            square::PublishedPostCountByCid::<Runtime>::get(stored.cid_number),
            1
        );
    });
}

#[test]
fn runtime_cid_registers_backups_that_have_not_sent_a_transaction() {
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(&real_cid_number("CID-PQ-BACKUPS", "CTZN", "1"));
        let main = AccountId::new([52; 32]);
        let first_seed = [53; 32];
        let second_seed = [54; 32];
        let first = AccountId::new(mldsa::account_id(&mldsa::public_key(&first_seed)));
        let second = AccountId::new(mldsa::account_id(&mldsa::public_key(&second_seed)));
        let accounts = [main.clone(), first.clone(), second.clone()];
        let expires_at = cid_authorization_expires_at();
        let authorization = identity::CidOccupyAuthorization {
            genesis_hash: System::block_hash(0),
            cid_number: cid.clone(),
            accounts: accounts.clone(),
            expected_binding_revision: 0,
            expires_at,
        };
        let message = primitives::sign::signing_message(
            primitives::sign::OP_SIGN_CID_OCCUPY,
            &codec::Encode::encode(&authorization),
        );
        let [first_signature, second_signature]: [identity::SignatureOf<Runtime>; 2] = [first_seed, second_seed].map(|seed| {
            let (public, signature) = mldsa::sign_with_public(&seed, &message).unwrap();
            mldsa::encode_pq_signature(&public, &signature).try_into().unwrap()
        });
        assert!(!mldsa::PqPublicKey::<Runtime>::contains_key(&first));
        assert!(!mldsa::PqPublicKey::<Runtime>::contains_key(&second));
        assert_noop!(
            Identity::self_occupy_cid(
                RuntimeOrigin::signed(main.clone()), cid.clone(), [first.clone(), second.clone()],
                expires_at, [second_signature.clone(), first_signature.clone()],
            ),
            identity::Error::<Runtime>::InvalidOccupySignature
        );
        assert_ok!(Identity::self_occupy_cid(
            RuntimeOrigin::signed(main), cid.clone(), [first, second], expires_at,
            [first_signature, second_signature],
        ));
        assert_eq!(Identity::binding_accounts(&cid), Some(accounts));
    });
}

#[test]
fn runtime_cid_backup_can_publish_and_pays_its_own_transaction_fee() {
    use onchain::CallFeeRoute;

    new_test_ext().execute_with(|| {
        let main = AccountId::new([43; 32]);
        let [_, first, second] = cid_accounts(&main);
        let cid = test_cid_number(&real_cid_number("SQUARE-BACKUP", "CTZN", "1"));
        assert_ok!(self_occupy(main, cid.clone()));
        set_runtime_square_platform_membership(cid.clone(), 1_893_456_000_000);
        for (backup, post_id) in [(first, b"sqp_backup_first".to_vec()), (second, b"sqp_backup_second".to_vec())] {
            let call = RuntimeCall::Square(square::pallet::Call::publish_post {
                post_id,
                post_type: square::SquarePostType::Document,
                content_hash: [7; 32],
                storage_receipt_id: b"sqr_backup".to_vec(),
            });
            assert_eq!(
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(&backup, &call),
                primitives::fee_policy::FeeRoute::Onchain {
                    fee_amount: primitives::fee_policy::ONCHAIN_MIN_FEE,
                    timing: primitives::fee_policy::FeeTiming::Outer,
                    payer_account_id: backup.clone(),
                },
            );
            let RuntimeCall::Square(square::pallet::Call::publish_post {
                post_id, post_type, content_hash, storage_receipt_id,
            }) = call else { unreachable!() };
            assert_ok!(Square::publish_post(
                RuntimeOrigin::signed(backup), post_id, post_type, content_hash, storage_receipt_id,
            ));
        }
        assert_eq!(square::PublishedPostCountByCid::<Runtime>::get(cid), 2);
    });
}

#[test]
fn runtime_square_post_derives_normal_category_for_voting_only_citizen() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) =
            setup_frg_citizen_identity_admin(b"HU");
        let signer_pair =
            sr25519::Pair::from_string("//square-voting-only", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let cid_number = real_cid_number("SQUARE-VOTER", "CTZN", "1");
        let citizen_cid_number: identity::CidNumberBound = cid_number
            .clone()
            .try_into()
            .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();
        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            actor_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&account_id),
            expires_at,
            sign_cid_occupy(&signer_pair, &citizen_cid_number, &account_id, expires_at,),
        ));
        let voting = build_voting_identity_payload(
            account_id.clone(),
            &cid_number,
            b"HU",
            b"4301",
            b"4301001",
        );
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(&signer_pair, &voting.cid_number.clone(), &voting);
        assert_ok!(Identity::register_voting_identity(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            actor_role_code,
            voting,
            identity_version,
            authorization_expires_at,
            signature,
        ));
        set_runtime_square_platform_membership(citizen_cid_number.clone(), 1_893_456_000_000);
        assert_ok!(Square::publish_post(
            RuntimeOrigin::signed(account_id),
            b"sqp_runtime_voting".to_vec(),
            square::SquarePostType::Article,
            [4u8; 32],
            b"sqr_runtime_voting".to_vec(),
        ));
        let post_id: square::PostIdOf<Runtime> = b"sqp_runtime_voting"
            .to_vec()
            .try_into()
            .expect("post id fits");
        let stored =
            square::SquarePosts::<Runtime>::get(post_id).expect("square post should be indexed");
        assert_eq!(stored.post_type, square::SquarePostType::Article);
        assert_eq!(stored.post_category, square::SquarePostCategory::Normal);
    });
}

#[test]
fn runtime_square_post_campaign_records_chain_cid_for_verified_account_id() {
    new_test_ext().execute_with(|| {
        let (_, registrar, actor_cid_number, actor_role_code) =
            setup_frg_citizen_identity_admin(b"HU");
        let signer_pair =
            sr25519::Pair::from_string("//square-citizen-wallet", None).expect("signer pair");
        let account_id = AccountId::new(signer_pair.public().0);
        let cid_number = real_cid_number("SQUARE-0001", "CTZN", "1");
        let citizen_cid_number: identity::CidNumberBound = cid_number
            .clone()
            .try_into()
            .expect("cid number should fit");
        let expires_at = cid_authorization_expires_at();

        assert_ok!(Identity::occupy_cid(
            RuntimeOrigin::signed(registrar.clone()),
            actor_cid_number.clone(),
            actor_role_code.clone(),
            citizen_cid_number.clone(),
            cid_accounts(&account_id),
            expires_at,
            sign_cid_occupy(&signer_pair, &citizen_cid_number, &account_id, expires_at,),
        ));
        let voting = build_voting_identity_payload(
            account_id.clone(),
            &cid_number,
            b"HU",
            b"4301",
            b"4301001",
        );
        let candidate = identity::CandidateIdentityPayload {
            voting,
            birth_province_code: test_area_code(b"HU"),
            birth_city_code: test_area_code(b"4301"),
            birth_town_code: test_area_code(b"4301001"),
            family_name: b"Square".to_vec().try_into().expect("family name fits"),
            given_name: b"Candidate".to_vec().try_into().expect("given name fits"),
            citizen_sex: identity::CitizenSex::Female,
            birth_date: 20000101,
        };
        let (identity_version, authorization_expires_at, signature) =
            sign_citizen_identity_authorization(
                &signer_pair,
                &candidate.voting.cid_number.clone(),
                &candidate,
            );

        assert_ok!(Identity::upgrade_to_candidate_identity(
            RuntimeOrigin::signed(registrar),
            actor_cid_number,
            actor_role_code,
            candidate,
            identity_version,
            authorization_expires_at,
            signature,
        ));
        set_runtime_square_platform_membership(citizen_cid_number.clone(), 1_893_456_000_000);
        assert_ok!(Square::publish_post(
            RuntimeOrigin::signed(account_id.clone()),
            b"sqp_runtime_campaign_ok".to_vec(),
            square::SquarePostType::Video,
            [5u8; 32],
            b"sqr_runtime_campaign_ok".to_vec(),
        ));

        let stored_post_id: square::PostIdOf<Runtime> = b"sqp_runtime_campaign_ok"
            .to_vec()
            .try_into()
            .expect("post id fits");
        let stored = square::SquarePosts::<Runtime>::get(stored_post_id)
            .expect("square post should be indexed");
        assert_eq!(stored.signer_account_id, account_id);
        assert_eq!(stored.cid_number.to_vec(), cid_number);
        assert_eq!(stored.post_type, square::SquarePostType::Video);
        assert_eq!(stored.post_category, square::SquarePostCategory::Campaign);
        assert_eq!(stored.storage_until, 1_893_456_000_000);
        assert_eq!(
            square::PublishedPostCountByCid::<Runtime>::get(stored.cid_number),
            1
        );
    });
}

#[test]
fn runtime_square_post_fee_kind_uses_onchain_minimum_fee() {
    new_test_ext().execute_with(|| {
        use onchain::CallFeeRoute;

        let who = AccountId::new([44u8; 32]);
        let call = RuntimeCall::Square(square::pallet::Call::publish_post {
            post_id: b"sqp_fee_kind".to_vec(),
            post_type: square::SquarePostType::Document,
            content_hash: [6u8; 32],
            storage_receipt_id: b"sqr_fee_kind".to_vec(),
        });
        let fee_kind =
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &who, &call,
            );
        assert_eq!(
            fee_kind,
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: who,
            }
        );
        assert_eq!(
            primitives::fee_policy::calculate_onchain_fee(0),
            primitives::fee_policy::ONCHAIN_MIN_FEE
        );
        assert_eq!(primitives::fee_policy::ONCHAIN_MIN_FEE, 10);
        // 广场发布费不得改变实际投票的统一费用。 / The square release fee shall not change the unified fee of the actual vote.
        assert_eq!(primitives::fee_policy::FLAT_FEE, YUAN);
    });
}

#[test]
fn nrc_member_authorization_requires_current_person_binding_and_assignment() {
    new_test_ext().execute_with(|| {
        let nrc = &COUNTRY_CB[0];
        let cid = test_cid_number(nrc.cid_number.as_bytes());
        let wallet = AccountId::new(fixture_seat_wallets(nrc.cid_number)[0]);
        let outsider = AccountId::new([101; 32]);
        let role = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER;
        assert!(!is_nrc_member(&wallet));
        fixture_public_role_people(&cid, role, &[wallet.clone()]);
        assert!(is_nrc_member(&wallet));
        assert!(!is_nrc_member(&outsider));
        identity::CidByAccountId::<Runtime>::remove(&wallet);
        assert!(!is_nrc_member(&wallet));
    });
}

// 机构自定义账户关闭已改为「机构在册管理员直接冷签 propose_close(不含凭证)」,由 pallet 在 / The closure of the institutional custom account has been changed to "the registered administrator of the institution directly coldly signs propose_close (excluding vouchers)", by pallet in
// origin 处以 `is_institution_admin` 鉴权;该授权属性的回归覆盖在 publicentity/privateentity / Origin is authorized by `is_institution_admin`; the regression testing of this authorization attribute covers publicentity/privateentity
// 的 `close_requires_matching_actor_cid_and_an_institution_admin` 等 pallet 级用例。原 / `close_requires_matching_actor_cid_and_an_institution_admin` and other pallet-level use cases. Basic
// 注册局审批凭证验签(`RuntimeCidInstitutionVerifier`)连同 OnChina 平台签名钥已整体删除。 / The registry approval certificate signature verification (`RuntimeCidInstitutionVerifier`) and the OnChina platform signature key have been deleted as a whole.
#[test]
fn city_registry_main_account_can_receive_before_qualifying_and_spend_afterwards() {
    use entitybase::InstitutionMultisigQuery;
    use primitives::account_derive::{RESERVED_NAME_FEE, RESERVED_NAME_MAIN};

    new_test_ext().execute_with(|| {
        let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
        let main = RuntimeInstitutionQuery::lookup_institution_account(&cid, RESERVED_NAME_MAIN)
            .expect("city registry genesis main account");
        let fee = RuntimeInstitutionQuery::lookup_institution_account(&cid, RESERVED_NAME_FEE)
            .expect("city registry genesis fee account");
        let payer = AccountId::new([173; 32]);
        let amount = EXISTENTIAL_DEPOSIT * 2;
        let _ = Balances::deposit_creating(&payer, amount * 4);
        let action = InstitutionAssetAction::MultisigTransferExecute;

        let before = Balances::free_balance(&main);
        assert_ok!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(payer.clone()),
            main.clone(),
            amount,
            Default::default(),
        ));
        assert_eq!(Balances::free_balance(&main), before + amount);
        assert!(!RuntimeInstitutionAsset::can_spend(&fee, action));
        assert!(RuntimeInstitutionAsset::can_spend(&fee, InstitutionAssetAction::OffchainFeeSweepExecute));
        assert_noop!(
            Multisig::propose_transfer(
                RuntimeOrigin::signed(payer.clone()),
                Some(cid.clone()),
                None,
                main.clone(),
                payer,
                amount,
                Default::default(),
            ),
            multisig::Error::<Runtime>::InstitutionSpendNotAllowed
        );

        identity::CityRegistryProgress::<Runtime>::mutate(&cid, |progress| {
            progress.registered = 1_001;
            progress.rank = Some(1);
        });
        assert!(RuntimeInstitutionAsset::can_spend(&main, action));
    });
}

// 簇 3:机构资金白名单允许矩阵(4 个用例) / Cluster 3: Institutional fund whitelist allows matrix (4 use cases)
#[test]
fn stake_account_is_completely_blocked() {
    let account = stake_account();
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::MultisigTransferExecute
    ));
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::MultisigCloseExecute
    ));
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::L2ClearingDebit
    ));
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::OffchainFeeSweepExecute
    ));
}

#[test]
fn reserved_multisig_only_allows_transfer_and_close() {
    let account = reserved_main_account();
    assert!(RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::MultisigTransferExecute
    ));
    assert!(RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::MultisigCloseExecute
    ));
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::L2ClearingDebit
    ));
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::OffchainFeeSweepExecute
    ));
}

#[test]
fn reserved_fee_account_only_allows_fee_sweep() {
    let account = reserved_fee_account();
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::MultisigTransferExecute
    ));
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::MultisigCloseExecute
    ));
    assert!(!RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::L2ClearingDebit
    ));
    assert!(RuntimeInstitutionAsset::can_spend(
        &account,
        InstitutionAssetAction::OffchainFeeSweepExecute
    ));
}

#[test]
fn ordinary_account_allows_all_actions() {
    // 普通账户不命中任何保留/清算谓词,一路放行;is_clearing_account 读 storage, / Ordinary account does not hit any reservation/clearing predicate, all the way to release; is_clearing_account read storage,
    // 需在 externalities 内运行。 / It needs to run in externalities.
    new_test_ext().execute_with(|| {
        let account = ordinary_account();
        assert!(RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::MultisigTransferExecute
        ));
        assert!(RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::MultisigCloseExecute
        ));
        assert!(RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::L2ClearingDebit
        ));
        assert!(RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::OffchainFeeSweepExecute
        ));
    });
}

// 簇 3b:清算账户资金白名单 + 防占号(Step 2) / Cluster 3b: Whitelist of clearing account funds + anti-occupy number (Step 2)
#[test]
fn clearing_account_only_allows_debit_and_withdraw() {
    new_test_ext().execute_with(|| {
        register_clearing_account();
        let account = clearing_account();
        // 放行:扫码清算扣款 + 用户提现。 / Release: Scan the code to clear the deduction + user to withdraw cash.
        assert!(RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::L2ClearingDebit
        ));
        assert!(RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::L3WithdrawOut
        ));
        // 拒绝(漏洞回归):管理员经多签转账 / 关闭 / 机构注资挪用用户存款准备金。 / Rejection (vulnerability regression testing): The administrator misappropriates the user's deposit reserve through multiple signature transfer / closure / institutional injection.
        assert!(!RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::MultisigTransferExecute
        ));
        assert!(!RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::MultisigCloseExecute
        ));
        assert!(!RuntimeInstitutionAsset::can_spend(
            &account,
            InstitutionAssetAction::InstitutionCreateFunding
        ));
    });
}

#[test]
fn clearing_account_is_reserved_against_squatting() {
    new_test_ext().execute_with(|| {
        register_clearing_account();
        // 清算账户地址被保留,任何自定义账户注册不得占用。 / The address of the liquidation account is retained, and any custom account registration shall not be occupied.
        assert!(RuntimeReservedAccountGuard::is_reserved(&clearing_account()));
        // 未登记的普通地址不被保留。 / Unregistered ordinary addresses will not be retained.
        assert!(!RuntimeReservedAccountGuard::is_reserved(
            &ordinary_account()
        ));
    });
}

// ── 创世直铸全量断言(注册与创世目录 验收)── / ── Genesis direct casting full assertions (registration and creation catalog acceptance)──

/// 创世直铸当前国家/省/市骨架:常量 296 + 模板派生 49,297 = 49,593,零交易; / Genesis directly casts the current national/provincial/city skeleton: constant 296 + template derivative 49,297 = 49,593, zero transaction;
/// 镇行政区公权机构不进创世,运行期由注册局按 town_code 注册上链。 / The public authority of the township administrative region shall not enter the creation, and the operation period shall be registered on the chain by the registration bureau according to the town_code.
/// 并抽查派生首条与链上登记逐字节一致、新补国家机构入链、NJD 创世管理员在位。 / And randomly check that the first derived article is consistent with the byte-by-byte registration on the chain, the new supplementary state institution enters the chain, and the NJD creation administrator is in office.
#[test]
fn genesis_public_institutions_full_mint_counts() {
    new_test_ext().execute_with(|| {
        let builtin_count = primitives::cid::country::country_cb::COUNTRY_CB.len()
            + primitives::cid::country::country_ch::COUNTRY_CH.len()
            + primitives::cid::country::country_zf::COUNTRY_ZF.len()
            + primitives::cid::country::country_jc::COUNTRY_JC.len()
            + primitives::cid::country::country_sf::COUNTRY_SF.len()
            + primitives::cid::country::country_lf::COUNTRY_LF.len()
            + primitives::cid::country::country_jy::COUNTRY_JY.len();
        let total = publicentity::Institutions::<Runtime>::iter().count();
        assert_eq!(
            total,
            builtin_count + primitives::cid::official_derive::public_institution_derived_count()
        );
        assert_eq!(builtin_count, 296);
        assert_eq!(total, EXPECTED_PUBLIC_INSTITUTIONS);

        // 49,593 / 99,232 是公权口径：每个机构都有主、费账户，NRC 另有安全基金与和账户， / 49,593 / 99,232 is the public authority caliber: each institution has a master and fee account, and NRC also has a safety fund and and account,
        // 43 家 PRB 各有质押账户，FSC 另有联邦公民安全基金账户。 / Each of the 43 PRBs has a pledge account, and the FSC also has a federal citizen safety fund account.
        let public_account_count =
            publicentity::InstitutionAccounts::<Runtime>::iter().count();
        assert_eq!(public_account_count, 99_232);

        // 私权创世公民链基金会另占一个机构及主、费两个协议账户；全创世合计为 / The CitizenChain Foundation accounts for another institution and two agreement accounts; the total of the whole creation is
        // 49,594 个机构、99,234 个机构协议账户，管理员个人钱包不计入机构协议账户。 / 49,594 institutions, 99,234 institution agreement accounts, the administrator's personal wallet is not included in the institution agreement account.
        let private_institution_count = privateentity::Institutions::<Runtime>::iter().count();
        let private_account_count =
            privateentity::InstitutionAccounts::<Runtime>::iter().count();
        assert_eq!(private_institution_count, 1);
        assert_eq!(private_account_count, 2);
        assert_eq!(total + private_institution_count, 49_594);
        assert_eq!(public_account_count + private_account_count, 99_234);

        // 抽查:派生枚举首条必须与链上登记逐字节一致。 / Random check: The first derived enumeration must be consistent with the byte-by-byte registration on the chain.
        let mut first: Option<(Vec<u8>, Vec<u8>, Vec<u8>)> = None;
        primitives::cid::official_derive::for_each_public_institution(|item| {
            let (cid, full, short) = (item.cid_number, item.full_name, item.short_name);
            if first.is_none() {
                first = Some((
                    cid.as_bytes().to_vec(),
                    full.as_bytes().to_vec(),
                    short.as_bytes().to_vec(),
                ));
            }
        });
        let (cid, full, short) = first.expect("derived set non-empty");
        let bounded: frame_support::BoundedVec<u8, _> = cid.try_into().expect("cid fits");
        let info = publicentity::Institutions::<Runtime>::get(&bounded).expect("derived minted");
        assert_eq!(info.full_name.to_vec(), full);
        assert_eq!(info.short_name.to_vec(), short);

        // 抽查:本任务新增的国家创世机构必须逐个入链,且机构码与 CID 段一致。 / Random inspection: The national creation institutions added to this task must be chained one by one, and the institution code must be consistent with the CID segment.
        let mut new_national_count = 0usize;
        for node in primitives::cid::country::country_zf::COUNTRY_ZF.iter().filter(|node| {
            matches!(
                primitives::cid::code::institution_code_from_cid_number(node.cid_number),
                Some(code)
                    if matches!(
                        primitives::cid::code::institution_code_text(&code),
                        Some("ARM" | "NAV" | "AIR" | "SPF" | "JOS" | "ARC" | "NVC" | "AFC" | "SFC" | "NGB" | "NGC" | "FDA")
                    )
            )
        }) {
            new_national_count += 1;
            let bounded: frame_support::BoundedVec<u8, _> = node
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("new genesis cid fits");
            let info =
                publicentity::Institutions::<Runtime>::get(&bounded).expect("new genesis minted");
            assert_eq!(info.full_name.to_vec(), node.full_name.as_bytes());
            assert_eq!(info.short_name.to_vec(), node.short_name.as_bytes());
            assert_eq!(
                info.institution_code,
                primitives::cid::code::institution_code_from_cid_number(node.cid_number)
                    .expect("new genesis cid code")
            );
            assert!(
                RuntimeReservedAccountGuard::is_reserved(&AccountId::new(node.main_account)),
                "{} 主账户必须进入制度保留地址表",
                node.short_name
            );
            assert!(
                RuntimeReservedAccountGuard::is_reserved(&AccountId::new(node.fee_account)),
                "{} 费用账户必须进入制度保留地址表",
                node.short_name
            );
        }
        assert_eq!(new_national_count, 12);

    });
}

/// 公民链基金会按非营利私权法人写入创世，一名人员可以同时任三个固定岗位。 / The CitizenChain Foundation is written into the creation as a non-profit private legal person, and one person can hold three fixed positions at the same time.
#[test]
fn genesis_citizenchain_foundation_is_complete_and_protected() {
    new_test_ext().execute_with(|| {
        let foundation = primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
        assert_eq!(foundation.full_name, "公民链技术发展基金会");
        assert_eq!(foundation.short_name, "公民链基金会");
        assert_eq!(
            foundation.full_name_en,
            "CitizenChain Technology Development Foundation"
        );
        assert_eq!(
            foundation.short_name_en,
            "CitizenChain Technology Foundation"
        );
        let cid: privateentity::pallet::CidNumberOf<Runtime> = foundation
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("foundation CID fits");
        let info = privateentity::Institutions::<Runtime>::get(&cid)
            .expect("citizenchain foundation genesis institution exists");
        assert_eq!(
            info.full_name.as_slice(),
            foundation.full_name.as_bytes()
        );
        assert_eq!(
            info.short_name.as_slice(),
            foundation.short_name.as_bytes()
        );
        // 默认测试播种未提供已核验人员，岗位仍必须完整，不能按历史钱包填补。 / The default test seeding does not provide verified personnel, and the position must still be complete and cannot be filled according to the historical wallet.
        assert!(info.legal_representative.is_none());
        for fixed_role in primitives::cid::country::citizenchain::CITIZENCHAIN_FIXED_ROLES {
            let role_code: privateentity::RoleCodeOf =
                fixed_role.role_code.to_vec().try_into().unwrap();
            let role = privateentity::InstitutionRoles::<Runtime>::get(&cid, &role_code)
                .expect("基金会固定岗位");
            assert_eq!(role.role_name.as_slice(), fixed_role.role_name);
            assert_eq!(role.seats, fixed_role.seats);
            assert_eq!(role.role_status, entitybase::InstitutionRoleStatus::Active);
            assert!(
                privateentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code)
                    .is_empty()
            );
            let permissions =
                privateentity::InstitutionRolePermissions::<Runtime>::get(&cid, &role_code);
            let expected = entitybase::fixed_role_permission_specs(
                *b"SFGY",
                cid.as_slice(),
                fixed_role.role_code,
            );
            assert_eq!(permissions.len(), expected.len());
            assert!(permissions.iter().zip(expected).all(|(actual, expected)| {
                actual.role_subject.cid_number == cid
                    && actual.role_subject.role_code == role_code
                    && actual.business_action_id.module_tag.as_slice() == expected.module_tag
                    && actual.business_action_id.action_code == expected.action_code
                    && actual.operation == expected.operation
            }));
        }
        assert_eq!(
            privateentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid),
            Some(2)
        );
        assert!(RuntimeReservedAccountGuard::is_reserved(&AccountId::new(
            foundation.main_account
        )));
        assert!(RuntimeReservedAccountGuard::is_reserved(&AccountId::new(
            foundation.fee_account
        )));
        assert!(!RuntimeInstitutionAsset::can_spend(
            &AccountId::new(foundation.fee_account),
            InstitutionAssetAction::MultisigTransferExecute
        ));
        assert!(RuntimeInstitutionAsset::can_spend(
            &AccountId::new(foundation.fee_account),
            InstitutionAssetAction::OffchainFeeSweepExecute
        ));
        assert_eq!(privateentity::Institutions::<Runtime>::iter().count(), 1);
    });
}

/// 六个国家级单例在 block#0 精确占用约定身份；三个成员机构保持完整的“尚未组成”状态。 / Six national single cases accurately occupy the agreed identity in block#0; the three member institutions maintain a complete "not yet formed" state.
#[test]
fn genesis_national_singletons_exist_and_member_bodies_are_unconstituted() {
    new_test_ext().execute_with(|| {
        for singleton in primitives::institution_constraints::singleton_institutions() {
            let cid: publicentity::pallet::CidNumberOf<Runtime> = singleton
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("singleton CID fits");
            let info = publicentity::Institutions::<Runtime>::get(&cid)
                .expect("national singleton exists at block zero");
            assert_eq!(info.institution_code, singleton.code);
            let main_name: publicentity::pallet::AccountNameOf<Runtime> =
                primitives::account_derive::RESERVED_NAME_MAIN
                    .to_vec()
                    .try_into()
                    .expect("main name fits");
            assert_eq!(
                publicentity::InstitutionAccounts::<Runtime>::get(&cid, main_name)
                    .map(|info| info.account_id),
                Some(AccountId::new(singleton.main_account))
            );
            assert!(publicentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid).is_none());
        }

        for spec in primitives::institution_constraints::member_composition_specs() {
            let cid: publicentity::pallet::CidNumberOf<Runtime> = spec
                .institution
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("member body CID fits");
            let role_code: publicentity::RoleCodeOf = spec
                .role_code
                .to_vec()
                .try_into()
                .expect("member role code fits");
            assert!(publicentity::InstitutionRoles::<Runtime>::get(&cid, &role_code).is_none());
            assert!(
                publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code)
                    .is_empty()
            );
        }
    });
}

/// 参议会首轮组成和后续改选都必须满足法定成员人数区间。 / The first round of composition and subsequent re-election of the Senate must meet the quorum of members.
#[test]
fn national_member_body_first_composition_and_permanent_range_are_enforced() {
    new_test_ext().execute_with(|| {
        let spec = primitives::institution_constraints::member_composition_specs()[0];
        let cid_number: publicentity::pallet::CidNumberOf<Runtime> = spec
            .institution
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("member body CID fits");
        let members = |count: u32| {
            (0..count)
                .map(|index| {
                    let mut raw = [0u8; 32];
                    raw[..4].copy_from_slice(&index.to_le_bytes());
                    AccountId::new(raw)
                })
                .collect::<Vec<_>>()
        };
        let result = |accounts: Vec<AccountId>| entitybase::InstitutionGovernanceResult {
            institution_code: spec.institution.code,
            cid_number: spec.institution.cid_number.as_bytes().to_vec(),
            proposal_id: 1,
            role_mutations: vec![],
            assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: spec.role_code.to_vec(),
                assignments: accounts
                    .into_iter()
                    .map(|account_id| entitybase::InstitutionAssignmentTarget {
                        person_cid: fixture_candidate(&account_id).to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source: entitybase::InstitutionAssignmentSource::PopularElection,
                        assignment_source_ref: b"national-election".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    })
                    .collect(),
            }],
            legal_representative_change: None,
            result_source_ref: b"national-election".to_vec(),
        };

        let established_admins = members(spec.min_members);
        let member_role_code: publicentity::RoleCodeOf = spec
            .role_code
            .to_vec()
            .try_into()
            .expect("member role code fits");
        publicentity::InstitutionRoles::<Runtime>::insert(
            &cid_number,
            &member_role_code,
            entitybase::InstitutionRole {
                cid_number: cid_number.clone(),
                role_code: member_role_code.clone(),
                role_name: spec
                    .role_name
                    .to_vec()
                    .try_into()
                    .expect("member role name fits"),
                term_required: false,
                seats: spec.max_members,
                role_status: entitybase::InstitutionRoleStatus::Active,
            },
        );

        let incomplete = result(members(spec.min_members - 1));
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(incomplete),
            publicentity::Error::<Runtime>::RequiredMemberCountOutOfRange
        );
        assert_ok!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                established_admins.clone(),
            ))
        );
        publicentity::InstitutionGovernanceThresholds::<Runtime>::insert(
            &cid_number,
            spec.min_members / 2 + 1,
        );
        let vote_plan = engingcore::VotePlanOf::<AccountId>::try_new(
            engingcore::BusinessActionId {
                module_tag: b"test".to_vec().try_into().expect("owner fits"),
                action_code: 0,
            },
            b"test".to_vec().try_into().expect("owner fits"),
            engingcore::AuthorizationSubject::Institution(engingcore::RoleSubject {
                cid_number: cid_number.clone(),
                role_code: member_role_code.clone(),
            }),
            vec![engingcore::AuthorizationSubject::Institution(
                engingcore::RoleSubject {
                    cid_number: cid_number.clone(),
                    role_code: member_role_code.clone(),
                },
            )],
            engingcore::VotingEngineKind::Internal,
            [0u8; 32],
        )
        .expect("valid singleton vote plan");
        let proposal_id = internalvote::Pallet::<Runtime>::do_create_institution_proposal(
            members(1)[0].clone(),
            spec.institution.code,
            spec.institution.cid_number.as_bytes().to_vec(),
            None,
            vec![spec.institution.cid_number.as_bytes().to_vec()],
            &vote_plan,
        )
        .expect("composed singleton can create internal proposal");
        assert_eq!(
            internalvote::InternalThresholdSnapshot::<Runtime>::get(proposal_id),
            Some(spec.min_members / 2 + 1)
        );

        let incomplete = result(members(spec.min_members - 1));
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(incomplete),
            publicentity::Error::<Runtime>::RequiredMemberCountOutOfRange
        );
        assert_eq!(
            publicentity::InstitutionRoleAssignments::<Runtime>::get(cid_number, member_role_code)
                .len() as u32,
            spec.min_members
        );
    });
}

/// 拒绝单独解除现任法定代表人，保留三项公开资料及对应任职。 / Reject clearing an incumbent representative and preserve all public identity fields and the appointment.
#[test]
fn institution_governance_rejects_clearing_legal_representative_atomically() {
    new_test_ext().execute_with(|| {
        let cid_number = COUNTRY_CB[0].cid_number.as_bytes().to_vec();
        let institution_code =
            primitives::cid::code::institution_code_from_cid_number(COUNTRY_CB[0].cid_number)
                .expect("COUNTRY_CB CID must contain institution code");
        let cid: publicentity::CidNumberOf<Runtime> =
            cid_number.clone().try_into().expect("CID fits");
        let representative_account_id =
            AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
        let person_cid = fixture_candidate(&representative_account_id);
        fixture_public_role_people(
            &cid,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number)
                .iter()
                .copied()
                .map(AccountId::new)
                .collect::<Vec<_>>(),
        );
        let result =
            |legal_representative_change, assignments| entitybase::InstitutionGovernanceResult {
                institution_code,
                cid_number: cid_number.clone(),
                proposal_id: 2,
                role_mutations: vec![],
                assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                    role_code: primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE
                        .to_vec(),
                    assignments,
                }],
                legal_representative_change,
                result_source_ref: b"legal-representative-governance".to_vec(),
            };
        let representative_assignment = entitybase::InstitutionAssignmentTarget {
            person_cid: fixture_candidate(&representative_account_id.clone()).to_vec(),
            term_start: 0,
            term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
            assignment_source_ref: b"legal-representative-governance".to_vec(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        };

        assert_ok!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                Some(entitybase::InstitutionLegalRepresentativeChange::Set {
                    family_name: "法定".as_bytes().to_vec(),
                    given_name: "代表人".as_bytes().to_vec(),
                    person_cid: person_cid.to_vec(),
                },),
                vec![representative_assignment],
            ))
        );
        let stored =
            publicentity::Institutions::<Runtime>::get(&cid).expect("genesis institution exists");
        let stored_representative = stored
            .legal_representative
            .expect("legal representative should be stored");
        assert_eq!(stored_representative.person_cid, person_cid);

        let legal_role: publicentity::RoleCodeOf =
            primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE
                .to_vec()
                .try_into()
                .unwrap();
        let original_assignments =
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &legal_role);
        assert_eq!(original_assignments.len(), 1);
        assert_eq!(original_assignments[0].person_cid, person_cid);
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                Some(entitybase::InstitutionLegalRepresentativeChange::Clear),
                vec![],
            )),
            publicentity::Error::<Runtime>::EmptyLegalRepresentativeCidNumber
        );
        assert_eq!(
            publicentity::Institutions::<Runtime>::get(&cid)
                .expect("genesis institution still exists")
                .legal_representative,
            Some(stored_representative)
        );
        assert_eq!(
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &legal_role),
            original_assignments
        );

        let second_account = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[1]);
        let second_assignment = entitybase::InstitutionAssignmentTarget {
            person_cid: fixture_candidate(&second_account).to_vec(),
            term_start: 0,
            term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
            assignment_source_ref: b"legal-representative-governance".to_vec(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        };
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                Some(entitybase::InstitutionLegalRepresentativeChange::Set {
                    family_name: "重复法定".as_bytes().to_vec(),
                    given_name: "代表人".as_bytes().to_vec(),
                    person_cid: person_cid.to_vec(),
                },),
                vec![
                    entitybase::InstitutionAssignmentTarget {
                        person_cid: person_cid.to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source:
                            entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                        assignment_source_ref: b"legal-representative-governance".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    },
                    second_assignment,
                ],
            )),
            publicentity::Error::<Runtime>::FixedRoleSeatsMismatch
        );
    });
}

/// 立法院、监察院及总统府可按既有治理规则完成首次岗位配置。 / The Legislative Yuan, the Supervisory Court and the Presidential Office can complete the first job allocation according to the existing governance rules.
#[test]
fn national_singletons_without_member_ranges_can_be_composed_once() {
    new_test_ext().execute_with(|| {
        for singleton in primitives::institution_constraints::singleton_institutions()
            .into_iter()
            .filter(|item| {
                matches!(
                    item.code,
                    primitives::cid::code::NLG
                        | primitives::cid::code::NSP
                        | primitives::cid::code::PRS
                )
            })
        {
            let cid_number: publicentity::pallet::CidNumberOf<Runtime> = singleton
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("singleton CID fits");
            let admins = vec![AccountId::new([91u8; 32]), AccountId::new([92u8; 32])];
            let result = entitybase::InstitutionGovernanceResult {
                institution_code: singleton.code,
                cid_number: singleton.cid_number.as_bytes().to_vec(),
                proposal_id: 100,
                role_mutations: vec![entitybase::InstitutionRoleMutation::Create {
                    role_name: "运行期成员".as_bytes().to_vec(),
                    term_required: false,
                    seats: 1989,
                    permissions: vec![entitybase::RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: publicentity::MODULE_TAG.to_vec(),
                            action_code: u32::from(publicentity::pallet::ACTION_GOVERNANCE),
                        },
                        operation: entitybase::RolePermissionOperation::Propose,
                    }],
                    assignments: admins
                        .iter()
                        .cloned()
                        .map(|account_id| entitybase::InstitutionAssignmentTarget {
                            person_cid: fixture_candidate(&account_id).to_vec(),
                            term_start: 0,
                            term_end: 0,
                            assignment_source:
                                entitybase::InstitutionAssignmentSource::NominationAppointment,
                            assignment_source_ref: b"first-composition".to_vec(),
                            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                        })
                        .collect(),
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"first-composition".to_vec(),
            };

            assert_ok!(
                publicentity::Pallet::<Runtime>::apply_institution_governance_result(result)
            );
            assert_eq!(
                publicentity::InstitutionRoleAssignments::<Runtime>::iter_prefix(&cid_number)
                    .map(|(_, rows)| rows.len())
                    .sum::<usize>(),
                admins.len()
            );
            publicentity::InstitutionGovernanceThresholds::<Runtime>::insert(&cid_number, 2);
        }
    });
}

/// 创世规格保存固定岗位定义、法定人数和空缺；未登记的历史钱包不生成任职。 / The Genesis specification preserves fixed job definitions, quorum and vacancies; unregistered historical wallets do not generate positions.
#[test]
fn genesis_fixed_institution_roles_and_assignments_are_complete() {
    use primitives::{cid::code::FRG, governance_skeleton::*};
    new_test_ext().execute_with(|| {
        let institutions = fixed_institutions();
        assert_eq!(institutions.len(), 89);
        for institution in institutions {
            let cid = test_cid_number(institution.cid_number.as_bytes());
            let lr = publicentity::RoleCodeOf::try_from(b"LR".to_vec()).unwrap();
            assert_eq!(
                publicentity::InstitutionRoles::<Runtime>::get(&cid, lr)
                    .unwrap()
                    .seats,
                1
            );
            let expected = if institution.code == FRG {
                frg_province_groups()
                    .into_iter()
                    .map(|(province, seats)| (province_commissioner_role_code(province), seats))
                    .collect::<Vec<_>>()
            } else {
                fixed_role_specs(institution.code)
                    .into_iter()
                    .map(|role| (role.role_code.to_vec(), role.seats))
                    .collect()
            };
            for (code, seats) in expected {
                let role_code = publicentity::RoleCodeOf::try_from(code).unwrap();
                assert_eq!(
                    publicentity::InstitutionRoles::<Runtime>::get(&cid, &role_code)
                        .unwrap()
                        .seats,
                    seats
                );
                assert!(
                    publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code)
                        .is_empty()
                );
            }
        }
    });
}

/// 固定权限由创世写入；储委会委员可发起并投票划转，协议升级和决议发行仍由省储行仅投票。 / The fixed authority is written by Genesis; members of the Reserve Committee can initiate and vote for transfer, and the upgrade of the agreement and the issuance of resolutions are still voted only by the Provincial Reserve Bank.
#[test]
fn genesis_fixed_role_permissions_match_the_shared_catalog() {
    use entitybase::{
        business_action::{
            ACTION_FEE_SWEEP_TO_MAIN, ACTION_RESOLUTION_ISSUANCE, ACTION_RUNTIME_UPGRADE,
            MODULE_MULTISIG, MODULE_RESOLUTION_ISSUANCE, MODULE_RUNTIME_UPGRADE,
        },
        RolePermissionOperation,
    };

    new_test_ext().execute_with(|| {
        let role_code = |raw: &[u8]| -> publicentity::RoleCodeOf {
            raw.to_vec().try_into().expect("fixed role code fits")
        };
        let cid = |raw: &str| -> publicentity::pallet::CidNumberOf<Runtime> {
            raw.as_bytes().to_vec().try_into().expect("fixed cid fits")
        };
        let has = |permissions: &publicentity::RolePermissionsOf<Runtime>,
                   module_tag: &[u8],
                   action_code: u32,
                   operation: RolePermissionOperation| {
            permissions.iter().any(|permission| {
                permission.business_action_id.module_tag.as_slice() == module_tag
                    && permission.business_action_id.action_code == action_code
                    && permission.operation == operation
            })
        };

        for node in primitives::cid::country::country_cb::COUNTRY_CB.iter() {
            let cid_number = cid(node.cid_number);
            let code = role_code(primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER);
            let permissions =
                publicentity::InstitutionRolePermissions::<Runtime>::get(&cid_number, &code);
            for operation in [
                RolePermissionOperation::Propose,
                RolePermissionOperation::Vote,
            ] {
                assert!(has(
                    &permissions,
                    MODULE_MULTISIG,
                    ACTION_FEE_SWEEP_TO_MAIN,
                    operation
                ));
            }
            assert!(has(
                &permissions,
                MODULE_RUNTIME_UPGRADE,
                ACTION_RUNTIME_UPGRADE,
                RolePermissionOperation::Propose,
            ));
            assert!(has(
                &permissions,
                MODULE_RUNTIME_UPGRADE,
                ACTION_RUNTIME_UPGRADE,
                RolePermissionOperation::Vote,
            ));
        }

        let prb = &primitives::cid::country::country_ch::COUNTRY_CH[0];
        let prb_cid = cid(prb.cid_number);
        let director = role_code(primitives::governance_skeleton::ROLE_CODE_DIRECTOR);
        let permissions =
            publicentity::InstitutionRolePermissions::<Runtime>::get(&prb_cid, &director);
        assert!(has(
            &permissions,
            MODULE_RUNTIME_UPGRADE,
            ACTION_RUNTIME_UPGRADE,
            RolePermissionOperation::Vote,
        ));
        assert!(!has(
            &permissions,
            MODULE_RUNTIME_UPGRADE,
            ACTION_RUNTIME_UPGRADE,
            RolePermissionOperation::Propose,
        ));
        assert!(has(
            &permissions,
            MODULE_RESOLUTION_ISSUANCE,
            ACTION_RESOLUTION_ISSUANCE,
            RolePermissionOperation::Vote,
        ));
        assert!(!has(
            &permissions,
            MODULE_RESOLUTION_ISSUANCE,
            ACTION_RESOLUTION_ISSUANCE,
            RolePermissionOperation::Propose,
        ));

        let nrc = &primitives::cid::country::country_cb::COUNTRY_CB[0];
        let nrc_cid = cid(nrc.cid_number);
        let lr = role_code(primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE);
        assert!(publicentity::InstitutionRolePermissions::<Runtime>::contains_key(&nrc_cid, &lr));
        assert!(publicentity::InstitutionRolePermissions::<Runtime>::get(&nrc_cid, lr).is_empty());
    });
}

#[test]
fn prc_sweep_upgrade_adds_only_missing_permissions_for_all_fixed_provinces() {
    use entitybase::business_action::{ACTION_FEE_SWEEP_TO_MAIN, MODULE_MULTISIG};
    use entitybase::RolePermissionOperation::{Propose, Vote};
    use frame_support::traits::OnRuntimeUpgrade;
    use primitives::cid::code::{institution_code_from_cid_number, PRC};
    type Migrations = <Runtime as frame_system::Config>::SingleBlockMigrations;

    new_test_ext().execute_with(|| {
        let role_code: publicentity::RoleCodeOf =
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("committee role fits");
        let is_sweep = |permission: &publicentity::institution::role::RolePermissionOf<Runtime>| {
            permission.business_action_id.module_tag.as_slice() == MODULE_MULTISIG
                && permission.business_action_id.action_code == ACTION_FEE_SWEEP_TO_MAIN
        };
        let old_rows: Vec<_> = COUNTRY_CB
            .iter()
            .filter(|institution| {
                institution_code_from_cid_number(institution.cid_number) == Some(PRC)
            })
            .enumerate()
            .map(|(index, institution)| {
                let cid: publicentity::pallet::CidNumberOf<Runtime> = institution
                    .cid_number
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .expect("PRC CID fits");
                let mut permissions =
                    publicentity::InstitutionRolePermissions::<Runtime>::get(&cid, &role_code);
                // 第一省只缺 Vote，其余省两项均缺，覆盖已有部分权限的状态。 / The first province only lacks Vote, and the other two provinces are missing, covering the status of existing partial authority.
                permissions.retain(|permission| {
                    !is_sweep(permission) || (index == 0 && permission.operation == Propose)
                });
                publicentity::InstitutionRolePermissions::<Runtime>::insert(
                    &cid,
                    &role_code,
                    &permissions,
                );
                (cid, permissions)
            })
            .collect();
        assert_eq!(old_rows.len(), 43);

        let nrc_cid: publicentity::pallet::CidNumberOf<Runtime> = COUNTRY_CB[0]
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NRC CID fits");
        let nrc_before =
            publicentity::InstitutionRolePermissions::<Runtime>::get(&nrc_cid, &role_code);
        let (last_cid, last_permissions) = old_rows.last().unwrap();
        publicentity::InstitutionRolePermissions::<Runtime>::remove(last_cid, &role_code);
        Migrations::on_runtime_upgrade();
        let (first_cid, first_permissions) = &old_rows[0];
        assert_eq!(
            &publicentity::InstitutionRolePermissions::<Runtime>::get(first_cid, &role_code),
            first_permissions
        );
        publicentity::InstitutionRolePermissions::<Runtime>::insert(
            last_cid,
            &role_code,
            last_permissions,
        );

        #[cfg(feature = "try-runtime")]
        assert_ok!(Migrations::try_on_runtime_upgrade(true));
        #[cfg(not(feature = "try-runtime"))]
        Migrations::on_runtime_upgrade();
        let migrated_rows: Vec<_> = old_rows
            .iter()
            .map(|(cid, original)| {
                let permissions =
                    publicentity::InstitutionRolePermissions::<Runtime>::get(cid, &role_code);
                let added_count = 2 - original.iter().filter(|entry| is_sweep(entry)).count();
                assert_eq!(permissions.len(), original.len() + added_count);
                assert_eq!(&permissions[..original.len()], original.as_slice());
                for operation in [Propose, Vote] {
                    assert_eq!(
                        permissions
                            .iter()
                            .filter(|entry| is_sweep(entry)
                                && entry.operation == operation
                                && &entry.role_subject.cid_number == cid
                                && entry.role_subject.role_code == role_code)
                            .count(),
                        1
                    );
                }
                permissions
            })
            .collect();
        assert_eq!(
            publicentity::InstitutionRolePermissions::<Runtime>::get(&nrc_cid, &role_code),
            nrc_before
        );

        // SingleBlockMigrations 现在也会调度有界的 EVM 回填。必须先完成其游标处理，再断言整个迁移元组具有幂等性。
        // SingleBlockMigrations now also schedules the bounded EVM backfill.
        // Its cursor must finish before asserting tuple-wide idempotence.
        use frame_support::migrations::MultiStepMigrator;
        let mut steps = 0;
        while crate::evm_accounts::BackfillEvmAccounts::ongoing() {
            crate::evm_accounts::BackfillEvmAccounts::step();
            steps += 1;
            assert!(steps < 10_000, "migration cursor must advance");
        }
        let root_before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Migrations::on_runtime_upgrade();
        assert_eq!(
            sp_io::storage::root(sp_runtime::StateVersion::V1),
            root_before
        );
        for ((cid, _), expected) in old_rows.iter().zip(migrated_rows) {
            assert_eq!(
                publicentity::InstitutionRolePermissions::<Runtime>::get(cid, &role_code),
                expected
            );
        }
    });
}

#[test]
fn runtime_prc_sweep_accepts_exactly_111_fen_left_and_rejects_less() {
    assert_eq!(EXISTENTIAL_DEPOSIT, 111);
    for (amount, executes) in [(10, true), (11, false)] {
        new_test_ext().execute_with(|| {
            let prc = &COUNTRY_CB[1];
            fixture_fixed_role_wallets(
                prc.cid_number,
                primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
                &fixture_seat_wallets(prc.cid_number),
            );
            let cid: engingcore::types::CidNumber = prc
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("PRC CID fits");
            let role: engingcore::types::RoleCode =
                primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                    .to_vec()
                    .try_into()
                    .expect("committee role fits");
            let main = AccountId::new(prc.main_account);
            let fee_account = AccountId::new(prc.fee_account);
            let initial_fee = 131;
            let _ = Balances::deposit_creating(&main, EXISTENTIAL_DEPOSIT);
            assert_ok!(Balances::force_set_balance(
                RuntimeOrigin::root(),
                sp_runtime::MultiAddress::Id(fee_account.clone()),
                initial_fee,
            ));
            let main_before = Balances::free_balance(&main);
            assert_ok!(Multisig::propose_sweep_to_main(
                RuntimeOrigin::signed(AccountId::new(fixture_seat_wallets(prc.cid_number)[0])),
                cid,
                role.clone(),
                fee_account.clone(),
                amount,
            ));
            let pid = VotingEngine::next_proposal_id() - 1;
            for admin in &fixture_seat_wallets(prc.cid_number)
                [1..primitives::count_const::PRC_INTERNAL_THRESHOLD as usize]
            {
                assert_ok!(InternalVote::cast(
                    RuntimeOrigin::signed(AccountId::new(*admin)),
                    pid,
                    internalvote::InternalVoteTicketClaim::InstitutionRole(role.clone()),
                    true,
                ));
            }
            <VotingEngine as frame_support::traits::Hooks<BlockNumber>>::on_initialize(
                System::block_number(),
            );
            let (status, main_after, fee_after) = if executes {
                (engingcore::STATUS_EXECUTED, main_before + amount, 111)
            } else {
                assert!(engingcore::ProposalExecutionRetryStates::<Runtime>::contains_key(pid));
                (engingcore::STATUS_PASSED, main_before, initial_fee)
            };
            assert_eq!(VotingEngine::proposals(pid).unwrap().status, status);
            assert_eq!(Balances::free_balance(&main), main_after);
            assert_eq!(Balances::free_balance(&fee_account), fee_after);
        });
    }
}

/// runtime 必须把选举结果路由到 publicentity，并在写入前拒绝固定岗位席位漂移。 / Runtime must route the election results to publicity and refuse to drift fixed positions before writing.
#[test]
fn runtime_governance_result_router_enforces_fixed_role_seats() {
    new_test_ext().execute_with(|| {
        let njd = primitives::cid::country::country_sf::COUNTRY_SF
            .iter()
            .find(|node| {
                primitives::cid::code::institution_code_from_cid_number(node.cid_number)
                    == Some(primitives::cid::code::NJD)
            })
            .expect("NJD genesis node exists");
        let result_source_ref = 700u64.encode();
        let njd_cid_number: publicentity::pallet::CidNumberOf<Runtime> = njd
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NJD cid fits");
        let njd_admins = fixture_seat_wallets(njd.cid_number).into_iter().map(AccountId::new).collect::<Vec<_>>();
        let mut offset = 0;
        for role in primitives::governance_skeleton::fixed_role_specs(primitives::cid::code::NJD) {
            if role.role_code == b"LR" { continue; }
            let end = offset + role.seats as usize;
            fixture_public_role_people(&njd_cid_number, role.role_code, &njd_admins[offset..end]);
            offset = end;
        }
        let result = |accounts: Vec<AccountId>| {
            let assignments = accounts
                .into_iter()
                .map(|account_id| entitybase::InstitutionAssignmentTarget {
                    person_cid: fixture_candidate(&account_id).to_vec(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source:
                        entitybase::InstitutionAssignmentSource::MutualElection,
                    assignment_source_ref: result_source_ref.clone(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                })
                .collect();
            entitybase::InstitutionGovernanceResult {
                institution_code: primitives::cid::code::NJD,
                cid_number: njd.cid_number.as_bytes().to_vec(),
                proposal_id: 700,
                role_mutations: vec![],
                assignment_changes: vec![
                    entitybase::InstitutionRoleAssignmentChange {
                        role_code:
                            primitives::governance_skeleton::ROLE_CODE_CONSTITUTION_GUARD
                                .to_vec(),
                        assignments,
                    },
                ],
                legal_representative_change: None,
                result_source_ref: result_source_ref.clone(),
            }
        };

        let mut role_change = result(vec![]);
        role_change.role_mutations = vec![entitybase::InstitutionRoleMutation::Rename {
            role_code: primitives::governance_skeleton::ROLE_CODE_CONSTITUTION_GUARD.to_vec(),
            role_name: "修改固定岗位".as_bytes().to_vec(),
        }];
        assert_noop!(
            <RuntimeInstitutionGovernanceResultHandler as entitybase::InstitutionGovernanceResultHandler>::apply_institution_governance_result(
                role_change
            ),
            publicentity::Error::<Runtime>::FixedRoleDefinitionImmutable
        );

        assert_noop!(
            <RuntimeInstitutionGovernanceResultHandler as entitybase::InstitutionGovernanceResultHandler>::apply_institution_governance_result(
                result(vec![njd_admins[0].clone()])
            ),
            publicentity::Error::<Runtime>::FixedRoleSeatsMismatch
        );

        let mut replacement = njd_admins
            .iter()
            .take(primitives::governance_skeleton::NJD_CONSTITUTION_GUARD_SEATS as usize)
            .cloned()
            .collect::<Vec<_>>();
        replacement.rotate_left(1);
        assert_ok!(
            <RuntimeInstitutionGovernanceResultHandler as entitybase::InstitutionGovernanceResultHandler>::apply_institution_governance_result(
                result(replacement.clone())
            )
        );

        let role_code: publicentity::RoleCodeOf = primitives::governance_skeleton::ROLE_CODE_CONSTITUTION_GUARD
            .to_vec()
            .try_into()
            .expect("NJD role code fits");
        let stored = publicentity::InstitutionRoleAssignments::<Runtime>::get(
            njd_cid_number.clone(),
            role_code,
        );
        assert_eq!(
            stored
                .into_iter()
                .map(|assignment| identity::Pallet::<Runtime>::person_account(&assignment.person_cid).unwrap())
                .collect::<Vec<_>>(),
            replacement
        );
        assert_eq!(
            publicentity::InstitutionGovernanceThresholds::<Runtime>::get(njd_cid_number),
            Some(primitives::count_const::NJD_INTERNAL_THRESHOLD)
        );
    });
}

/// 第5步真实 Runtime/Executive 验收：测试密钥为公开 Alith，不使用生产账户。 / Step 5 Real Runtime/Executive Acceptance: The test key is public Alith, and the production account is not used.
#[path = "ethereum.rs"]
mod ethereum_execution;

// 通过官方 Runtime API 分发入口验收，不复制创世身份校验实现。 / Through the official Runtime API distribution entrance acceptance, do not copy the Genesis identity verification implementation.
fn chain_identity_api_genesis_hash() -> [u8; 32] {
    use codec::Decode;

    let encoded = crate::apis::api::dispatch("ChainIdentityApi_genesis_hash", &[])
        .expect("已注册链身份 Runtime API");
    assert_eq!(encoded.len(), 32, "API 保持既有 32 字节返回编码");
    <[u8; 32]>::decode(&mut &encoded[..]).expect("创世哈希 SCALE 编码有效")
}

#[test]
fn chain_identity_api_returns_actual_hash_without_writing_storage() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0u32,
            sp_core::H256::from(primitives::genesis::GENESIS_HASH),
        );
        let before = sp_io::storage::root(VERSION.state_version());
        // 当前状态根与冻结的创世根不同，合法的历史创世身份仍应通过。 / The current state root is different from the frozen creation root, and the legitimate historical creation identity should still be passed.
        assert_ne!(before, primitives::genesis::GENESIS_STATE_ROOT.to_vec());
        assert_eq!(
            chain_identity_api_genesis_hash(),
            primitives::genesis::GENESIS_HASH
        );
        assert_eq!(
            chain_identity_api_genesis_hash(),
            primitives::genesis::GENESIS_HASH
        );
        assert_eq!(sp_io::storage::root(VERSION.state_version()), before);
    });
}

#[test]
#[should_panic(expected = "创世区块哈希缺失")]
fn chain_identity_api_rejects_missing_genesis_hash() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::remove(0u32);
        chain_identity_api_genesis_hash();
    });
}

#[test]
#[should_panic(expected = "创世区块哈希不得为零")]
fn chain_identity_api_rejects_zero_genesis_hash() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::zero());
        chain_identity_api_genesis_hash();
    });
}

#[test]
#[should_panic(expected = "创世区块哈希与冻结身份不一致")]
fn chain_identity_api_rejects_wrong_genesis_hash() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::repeat_byte(0x42));
        chain_identity_api_genesis_hash();
    });
}

#[test]
#[should_panic(expected = "创世区块哈希与冻结身份不一致")]
fn chain_identity_api_rechecks_storage_on_every_query() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0u32,
            sp_core::H256::from(primitives::genesis::GENESIS_HASH),
        );
        assert_eq!(
            chain_identity_api_genesis_hash(),
            primitives::genesis::GENESIS_HASH
        );
        // 成功查询后改成错误身份，后续查询必须失败，不能复用常量或缓存结果。 / After the successful query, it will be changed to the wrong identity. The subsequent query must fail, and the constant or cache results cannot be reused.
        frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::repeat_byte(0x42));
        chain_identity_api_genesis_hash();
    });
}

#[test]
fn chain_identity_api_keeps_genesis_after_actual_block_hash_pruning() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0u32,
            sp_core::H256::from(primitives::genesis::GENESIS_HASH),
        );
        frame_system::BlockHash::<Runtime>::insert(1u32, sp_core::H256::repeat_byte(0x42));

        // 实际调用 System::finalize：窗口边界保留块 0，下一高度裁剪块 1。 / Actual call System::finalize: window boundary keeps block 0, and the next height crop block 1.
        System::set_block_number(BLOCK_HASH_COUNT + 1);
        let _ = System::finalize();
        assert!(frame_system::BlockHash::<Runtime>::contains_key(0u32));
        assert!(frame_system::BlockHash::<Runtime>::contains_key(1u32));
        assert_eq!(
            chain_identity_api_genesis_hash(),
            primitives::genesis::GENESIS_HASH
        );

        System::set_block_number(BLOCK_HASH_COUNT + 2);
        let _ = System::finalize();
        assert!(!frame_system::BlockHash::<Runtime>::contains_key(1u32));
        assert!(frame_system::BlockHash::<Runtime>::contains_key(0u32));
        assert_eq!(
            chain_identity_api_genesis_hash(),
            primitives::genesis::GENESIS_HASH
        );
    });
}

// 原创世配置回归通过genesis公开接口验收，主Runtime仅负责实际类型装配。 / The original configuration regression testing is accepted through the genesis open interface, and the main Runtime is only responsible for the actual type assembly.
#[cfg(feature = "std")]
// 创世夹具异常必须立即中止测试，断言式解包仅限本测试模块。 / Genesis fixtures anomalies must be stopped immediately, and assertions unpacking is limited to this test module.
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "genesis.rs"]
mod genesis;

#[test]
fn square_subscription_calldata_matches_owner_fixture_and_real_runtime_index() {
    use codec::Encode;
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../misc/square/tests/subscription_scale_vectors.json"
    ))
    .expect("所属模块固定金标");
    let metadata = Runtime::metadata_ir();
    let pallet = metadata
        .pallets
        .iter()
        .find(|p| p.name == "Square")
        .expect("实际SquarePost模块");
    assert_eq!(
        fixture["pallet_index"].as_u64(),
        Some(u64::from(pallet.index))
    );
    let vector = fixture["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "calldata_subscribe_platform_spark")
        .expect("完整调用固定字节");
    let call = RuntimeCall::Square(square::Call::subscribe {
        issuer: square::IssuerKey::Platform,
        plan: square::SubscriptionPlan::Platform {
            membership_level: square::MembershipLevel::Spark,
        },
        expected_price_fen: 5_999_900,
    });
    assert_eq!(hex::encode(call.encode()), vector["hex"].as_str().unwrap());
}

/// 基准专属主体必须通过实际Runtime的FRG岗位及辖区授权，不消费合成权限替身。 / The benchmark exclusive subject must be authorized by the FRG position and jurisdiction of the actual Runtime, and does not consume the synthetic authority double.
#[cfg(feature = "runtime-benchmarks")]
#[test]
fn address_benchmark_authority_uses_real_runtime_roles_and_scope() {
    use address::AddressUpdateAuthority;

    new_test_ext().execute_with(|| {
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        for action in 0..=4 {
            let actor = RuntimeAddressAuthority::benchmark_authority(action)
                .expect("真实Runtime必须准备地址基准主体");
            let cid = core::str::from_utf8(actor.actor_cid_number.as_slice())
                .expect("真实FRG CID必须是UTF-8");
            assert_eq!(
                primitives::cid::code::institution_code_from_cid_number(cid),
                Some(primitives::cid::code::FRG),
            );
            if action == 0 {
                assert!(RuntimeAddressAuthority::can_update_catalog(
                    &actor.caller,
                    actor.actor_cid_number.as_slice(),
                    actor.actor_role_code.as_slice(),
                    action,
                ));
            } else {
                assert!(RuntimeAddressAuthority::can_update_address(
                    &actor.caller,
                    actor.actor_cid_number.as_slice(),
                    actor.actor_role_code.as_slice(),
                    &actor.province_code,
                    &actor.city_code,
                    action,
                ));
                let other = primitives::cid::code::PROVINCE_CODE_INFOS
                    .iter()
                    .find(|entry| entry.province_code.as_slice() != actor.province_code.as_slice())
                    .expect("行政区真源必须提供另一真实省份");
                assert!(!RuntimeAddressAuthority::can_update_address(
                    &actor.caller,
                    actor.actor_cid_number.as_slice(),
                    actor.actor_role_code.as_slice(),
                    other.province_code.as_slice(),
                    &actor.city_code,
                    action,
                ));
            }
        }
        assert!(RuntimeAddressAuthority::benchmark_authority(5).is_none());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
    });
}

/// 空的临时基准状态只能经既有genesis公开入口补齐，随后仍须通过实际权限。 / The empty temporary benchmark status can only be supplemented by the existing genesis public entrance, and then it still needs to pass the actual authority.
#[cfg(feature = "runtime-benchmarks")]
#[test]
fn address_benchmark_authority_initializes_missing_runtime_state() {
    use address::AddressUpdateAuthority;

    let storage = frame_system::GenesisConfig::<Runtime>::default()
        .build_storage()
        .expect("系统初始存储必须可构建");
    sp_io::TestExternalities::new(storage).execute_with(|| {
        System::set_block_number(1);
        let actor = RuntimeAddressAuthority::benchmark_authority(3)
            .expect("空的基准状态必须经原初始化入口准备真实岗位");
        assert!(RuntimeAddressAuthority::can_update_address(
            &actor.caller,
            actor.actor_cid_number.as_slice(),
            actor.actor_role_code.as_slice(),
            &actor.province_code,
            &actor.city_code,
            3,
        ));
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(RuntimeAddressAuthority::benchmark_authority(5).is_none());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
    });
}

#[test]
fn creg_capability_requires_one_existing_public_entity() {
    use entitybase::{
        business_action::*, BusinessActionId, InstitutionCapabilityPolicy, RolePermissionOperation,
    };
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
        let action = BusinessActionId {
            module_tag: MODULE_CITIZEN_IDENTITY.to_vec(),
            action_code: ACTION_REGISTER_VOTING_IDENTITY,
        };
        assert!(RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Vote
        ));
        let info = publicentity::Institutions::<Runtime>::get(&cid).unwrap();
        privateentity::Institutions::<Runtime>::insert(&cid, info);
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
        publicentity::Institutions::<Runtime>::remove(&cid);
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
        privateentity::Institutions::<Runtime>::remove(&cid);
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(
            &cid,
            &action,
            RolePermissionOperation::Propose
        ));
    });
}

#[test]
fn creg_business_requires_binding_permission_effective_assignment_and_local_scope() {
    use address::AddressUpdateAuthority;
    use entitybase::{
        business_action::*, RoleBusinessPermission, RolePermissionOperation, RoleSubject,
    };
    use identity::CitizenIdentityAuthority;
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
        let who = AccountId::new([61; 32]);
        // 仅准备下游授权夹具；本步不实现或绕过管理员登记接口。 / Only prepare downstream authorized fixtures; this step does not implement or bypass the administrator registration interface.
        let role: publicentity::RoleCodeOf = entitybase::generate_dynamic_role_code(publicentity::MODULE_TAG, &cid, 0, 18).try_into().unwrap();
        let allowed = || RuntimeCitizenIdentityAuthority::can_manage_voting_identity(
            &who, &cid, &role, b"NX", b"013", identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY);
        assert!(!allowed());
        let person_cid = fixture_person(&who, "CTZN");
        assert!(!allowed(), "只有人员绑定不授予机构权限");
        publicentity::InstitutionRoles::<Runtime>::insert(&cid, &role, entitybase::InstitutionRole {
            cid_number: cid.clone(), role_code: role.clone(), role_name: "测试动态岗位".as_bytes().to_vec().try_into().unwrap(),
            term_required: true, seats: 1989, role_status: entitybase::InstitutionRoleStatus::Active,
        });
        let assignments: publicentity::institution::role::RoleAssignmentsOf<Runtime> = vec![entitybase::InstitutionAssignment {
            cid_number: cid.clone(), person_cid: fixture_person(&who.clone(), "CTZN"), role_code: role.clone(),
            term_start: 1, term_end: u32::MAX, assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
            assignment_source_ref: vec![18].try_into().unwrap(), assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        }].try_into().unwrap();
        publicentity::InstitutionRoleAssignments::<Runtime>::insert(&cid, &role, &assignments);
        assert!(!allowed(), "有效任职仍需具体业务权限");
        let permissions: publicentity::RolePermissionsOf<Runtime> = [
            (MODULE_CITIZEN_IDENTITY, ACTION_REGISTER_VOTING_IDENTITY),
            (MODULE_CITIZEN_IDENTITY, ACTION_OCCUPY_CID),
            (MODULE_CITIZEN_IDENTITY, ACTION_REGISTRAR_REBIND_CID),
            (MODULE_CITIZEN_IDENTITY, ACTION_REVOKE_CID),
            (MODULE_ADDRESS_REGISTRY, ACTION_SET_ADDRESS),
            (MODULE_INSTITUTION_REGISTRATION, ACTION_REGISTER_INSTITUTION),
        ].into_iter().map(|(module, action)| RoleBusinessPermission {
            role_subject: RoleSubject { cid_number: cid.clone(), role_code: role.clone() },
            business_action_id: entitybase::BusinessActionId { module_tag: module.to_vec().try_into().unwrap(), action_code: action },
            operation: RolePermissionOperation::Propose,
        }).collect::<Vec<_>>().try_into().unwrap();
        publicentity::InstitutionRolePermissions::<Runtime>::insert(&cid, &role, permissions);
        assert!(!allowed(), "没有竞选身份的人员不能使用公权岗位权限");
        fixture_candidate(&who);
        assert!(allowed());
        for (province, city) in [(b"GZ".as_slice(), b"013".as_slice()), (b"NX".as_slice(), b"014".as_slice())] {
            assert!(!RuntimeCitizenIdentityAuthority::can_manage_voting_identity(&who, &cid, &role, province, city, identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY));
            assert!(!RuntimeAddressAuthority::can_update_address(&who, &cid, &role, province, city, ACTION_SET_ADDRESS));
        }
        assert!(!RuntimeCitizenIdentityAuthority::can_manage_voting_identity(&who, &cid, &role, b"NX", b"013", identity::CitizenIdentityLevel::Candidate, ACTION_UPGRADE_CANDIDATE_IDENTITY));
        for action in [ACTION_OCCUPY_CID, ACTION_REGISTRAR_REBIND_CID, ACTION_REVOKE_CID] {
            assert!(RuntimeCitizenIdentityAuthority::can_manage_anonymous_cid(&who, &cid, &role, action));
        }
        assert!(RuntimeAddressAuthority::can_update_address(&who, &cid, &role, b"NX", b"013", ACTION_SET_ADDRESS));
        assert!(!RuntimeAddressAuthority::can_update_catalog(&who, &cid, &role, ACTION_SET_ADDRESS_CATALOG));
        assert!(!<RuntimeRegistryAuthority as entitybase::RegistryAuthority<AccountId>>::can_register_institution_origin(&who, &cid, &role, &cid, *b"CREG"));
        publicentity::InstitutionRoleAssignments::<Runtime>::mutate(&cid, &role, |rows| rows[0].term_end = 1);
        assert!(!allowed(), "过期任职不得继续办理");
        publicentity::InstitutionRoleAssignments::<Runtime>::insert(&cid, &role, &assignments);
        publicentity::InstitutionRoleAssignments::<Runtime>::mutate(&cid, &role, |rows| rows[0].assignment_status = entitybase::InstitutionAssignmentStatus::Ended);
        assert!(!allowed(), "已结束任职不得继续办理");
        publicentity::InstitutionRoleAssignments::<Runtime>::insert(&cid, &role, &assignments);
        publicentity::InstitutionRoles::<Runtime>::mutate(&cid, &role, |stored| stored.as_mut().unwrap().role_status = entitybase::InstitutionRoleStatus::Inactive);
        assert!(!allowed(), "停用岗位不得继续办理");
        publicentity::InstitutionRoles::<Runtime>::mutate(&cid, &role, |stored| stored.as_mut().unwrap().role_status = entitybase::InstitutionRoleStatus::Active);
        identity::CidRegistry::<Runtime>::remove(person_cid);
        assert!(!allowed(), "人员登记失效后原钱包不得继续授权");
    });
}

#[test]
fn frg_registration_initializes_creg_people_and_capacity() {
    use entitybase::{
        business_action::ACTION_INSTITUTION_GOVERNANCE, InstitutionRoleMutation,
        InstitutionRoleRegistration, RolePermissionOperation,
    };
    new_test_ext().execute_with(|| {
        let (_, signer, actor, role) = setup_frg_citizen_identity_admin(b"NX");
        let target = test_cid_number(b"NX013-CREGN-937676656-2026");
        let actions =
            |people: Vec<entitybase::InstitutionAssignmentTarget>| InstitutionRoleRegistration {
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "登记岗位".as_bytes().to_vec(),
                    term_required: false,
                    seats: 2,
                    permissions: [
                        RolePermissionOperation::Propose,
                        RolePermissionOperation::Vote,
                    ]
                    .into_iter()
                    .map(|operation| entitybase::RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: publicentity::MODULE_TAG.to_vec(),
                            action_code: ACTION_INSTITUTION_GOVERNANCE,
                        },
                        operation,
                    })
                    .collect(),
                    assignments: people,
                }],
                assignment_changes: vec![],
            };
        let people = [AccountId::new([91; 32]), AccountId::new([92; 32])];
        let targets = people
            .iter()
            .map(|wallet| entitybase::InstitutionAssignmentTarget {
                person_cid: fixture_candidate(wallet).to_vec(),
                term_start: 0,
                term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::Registry,
                assignment_source_ref: vec![],
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            })
            .collect::<Vec<_>>();
        let state = PublicEntity::registration_state_hash(&target).unwrap();
        let send = |targets| {
            PublicEntity::register_institution_roles(
                RuntimeOrigin::signed(signer.clone()),
                target.clone(),
                actions(targets),
                actor.to_vec(),
                role.to_vec(),
                state,
                Some(2),
            )
        };
        assert_noop!(
            send(targets.clone()),
            publicentity::Error::<Runtime>::RegistryAuthorityDenied
        );
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(
            &target,
            test_cid_number(actor.as_slice()),
        );
        assert_noop!(
            send(vec![targets[0].clone(), targets[0].clone()]),
            publicentity::Error::<Runtime>::DuplicateAssignment
        );
        assert_ok!(send(targets.clone()));
        assert_eq!(
            publicentity::InstitutionGovernanceThresholds::<Runtime>::get(&target),
            Some(2)
        );
        let created = publicentity::InstitutionRoles::<Runtime>::iter_prefix(&target)
            .find(|(_, role)| role.role_name.as_slice() == "登记岗位".as_bytes())
            .unwrap();
        assert_eq!(created.1.seats, 2);
        let assigned = publicentity::InstitutionRoleAssignments::<Runtime>::get(&target, created.0);
        assert_eq!(assigned.len(), 2);
        assert!(
            assigned
                .iter()
                .zip(targets)
                .all(|(actual, planned)| actual.person_cid.as_slice()
                    == planned.person_cid.as_slice())
        );
    });
}

#[test]
fn evm_account_creation_weights_cover_fee_rewards_and_background_payouts() {
    use frame_support::{traits::Get, weights::Weight};
    let mapping = crate::evm_accounts::EvmAccountMapping::get();
    macro_rules! budget {
        ($config:path, $interface:path, $base:ty, $method:ident, $count:expr) => {
            assert_eq!(
                <<Runtime as $config>::WeightInfo as $interface>::$method(),
                <$base as $interface>::$method()
                    .saturating_add(mapping.saturating_mul($count as u64)),
                stringify!($method),
            );
        };
    }
    budget!(
        pallet_transaction_payment::Config,
        pallet_transaction_payment::WeightInfo,
        pallet_transaction_payment::weights::SubstrateWeight<Runtime>,
        charge_transaction_payment,
        3
    );
    budget!(
        onchain::pallet::Config,
        onchain::weights::WeightInfo,
        onchain::weights::SubstrateWeight<Runtime>,
        transfer_with_remark,
        4
    );
    let ordinary = <<Runtime as onchain::pallet::Config>::WeightInfo as onchain::weights::WeightInfo>::transfer_with_remark();
    let payment = <<Runtime as pallet_transaction_payment::Config>::WeightInfo as pallet_transaction_payment::WeightInfo>::charge_transaction_payment();
    let old = <onchain::weights::SubstrateWeight<Runtime> as onchain::weights::WeightInfo>::transfer_with_remark()
        .saturating_add(<pallet_transaction_payment::weights::SubstrateWeight<Runtime> as pallet_transaction_payment::WeightInfo>::charge_transaction_payment());
    assert_eq!(
        ordinary.saturating_add(payment),
        old.saturating_add(mapping.saturating_mul(7)),
        "每笔执行期收费独立覆盖四个接收方，通用外层扩展保留其原有资源上界"
    );

    budget!(
        fullnodeissue::Config,
        fullnodeissue::weights::WeightInfo,
        fullnodeissue::weights::SubstrateWeight<Runtime>,
        on_finalize_reward,
        1
    );
    budget!(
        fullnodeissue::Config,
        fullnodeissue::weights::WeightInfo,
        fullnodeissue::weights::SubstrateWeight<Runtime>,
        bind_reward_account,
        0
    );
    budget!(
        fullnodeissue::Config,
        fullnodeissue::weights::WeightInfo,
        fullnodeissue::weights::SubstrateWeight<Runtime>,
        rebind_reward_account,
        0
    );
    budget!(
        citizenissue::Config,
        citizenissue::weights::WeightInfo,
        citizenissue::weights::SubstrateWeight<Runtime>,
        on_voting_identity_registered,
        1
    );
    budget!(
        prbbankissue::Config,
        prbbankissue::weights::WeightInfo,
        prbbankissue::weights::SubstrateWeight<Runtime>,
        on_finalize_settlement,
        primitives::cid::country::country_ch::COUNTRY_CH.len()
    );
    budget!(
        personal::Config,
        personal::weights::WeightInfo,
        personal::weights::SubstrateWeight<Runtime>,
        propose_close,
        4
    );
    assert_eq!(
        <<Runtime as personal::Config>::WeightInfo as personal::weights::WeightInfo>::propose_create(3),
        <personal::weights::SubstrateWeight<Runtime> as personal::weights::WeightInfo>::propose_create(3)
            .saturating_add(mapping.saturating_mul(4)),
    );
    for (method, actual, original) in [
        ("multisig transfer", <RuntimeMultisigWeights as multisig::weights::WeightInfo>::propose_transfer(),
            <multisig::weights::SubstrateWeight<Runtime> as multisig::weights::WeightInfo>::propose_transfer()
                .saturating_add(Weight::from_parts(10_000_000, 3_000))
                .saturating_add(<Runtime as frame_system::Config>::DbWeight::get().reads(1))),
        ("safety fund", <RuntimeMultisigWeights as multisig::weights::WeightInfo>::propose_safety_fund_transfer(),
            <multisig::weights::SubstrateWeight<Runtime> as multisig::weights::WeightInfo>::propose_safety_fund_transfer()),
        ("fee sweep", <RuntimeMultisigWeights as multisig::weights::WeightInfo>::propose_sweep_to_main(),
            <multisig::weights::SubstrateWeight<Runtime> as multisig::weights::WeightInfo>::propose_sweep_to_main()),
    ] {
        assert_eq!(actual, original.saturating_add(mapping.saturating_mul(4)), "{method}");
    }
    let original_joint = <upgrade::weights::SubstrateWeight<Runtime> as upgrade::weights::WeightInfo>::propose_runtime_upgrade()
        .max(<resolutionissue::weights::SubstrateWeight<Runtime> as resolutionissue::weights::WeightInfo>::propose_issuance());
    let allocation_budget = mapping.saturating_mul(ResolutionIssuanceMaxAllocations::get() as u64);
    assert_eq!(
        <RuntimeJointVoteResultCallback as engingcore::JointVoteResultCallback>::execution_weight(),
        Weight::from_parts(original_joint.ref_time(), 0).saturating_add(allocation_budget),
        "mapping proof budget must survive the existing callback proof reset",
    );
    budget!(
        square::Config,
        square::weights::WeightInfo,
        square::weights::SubstrateWeight<Runtime>,
        subscribe,
        1
    );
    budget!(
        square::Config,
        square::weights::WeightInfo,
        square::weights::SubstrateWeight<Runtime>,
        change_subscription_plan,
        1
    );
    budget!(
        square::Config,
        square::weights::WeightInfo,
        square::weights::SubstrateWeight<Runtime>,
        process_one_due,
        1
    );
    budget!(
        square::Config,
        square::weights::WeightInfo,
        square::weights::SubstrateWeight<Runtime>,
        renewal_success,
        1
    );
    budget!(
        square::Config,
        square::weights::WeightInfo,
        square::weights::SubstrateWeight<Runtime>,
        renewal_creator,
        1
    );
    budget!(
        square::Config,
        square::weights::WeightInfo,
        square::weights::SubstrateWeight<Runtime>,
        on_initialize_base,
        0
    );
    budget!(
        square::Config,
        square::weights::WeightInfo,
        square::weights::SubstrateWeight<Runtime>,
        publish_post,
        0
    );
}

/// 最终确认区块 107 的旧提案 0 原始键值；直接内嵌，禁止生成额外夹具文件。 / Finally confirm the original key value of the old proposal 0 of block 107; directly embedded, prohibiting the generation of additional fixtures files.
#[test]
fn proposal_id_upgrade_preserves_existing_proposal_and_migrates_constitution_encoding() {
    use codec::Encode;
    use frame_support::traits::{OnRuntimeUpgrade, StorageVersion};
    new_test_ext().execute_with(|| {
        let old_rows: Vec<(String, String)> = serde_json::from_str(r#"[["0x940b0e4fbd2321a3969f62ab78f429108acca8665c54f33eb487a1d7f3b59c25","0xea07"],["0x940b0e4fbd2321a3969f62ab78f42910ef71665d8dae6a883da700b7f4e11259","0x01000000"],["0x940b0e4fbd2321a3969f62ab78f429102f58f30b61a6ff2e8c744b01d7249e0c","0x0100000000000000"],["0x940b0e4fbd2321a3969f62ab78f4291088c2f7188c6fdd1dffae2fa0d171f440c804ce198ec337e3dc762bdd1a09aece0000000000000000","0x000003014e52430001684c4e3030312d4e524330472d3934343830353136352d32303236017c0c099ee4df10c5bd3f618ddf132b6d15390fa27d2c1369f70aeb6b5f3907e504684c4e3030312d4e524330472d3934343830353136352d3230323658000000781c0000"],["0x940b0e4fbd2321a3969f62ab78f42910ac1871b31bf1a157b8c41a711a1b7f5d05dcc4600dd6efb06e6cddee227c8945791c0000","0x040000000000000000"],["0x940b0e4fbd2321a3969f62ab78f42910113cc4a45cdac965b8536c3bb68b3105c804ce198ec337e3dc762bdd1a09aece0000000000000000","0x206d756c746973696700000000206d756c746973696700684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d4245520400684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d42455200f90f939f2c16af0b247be325c97200de7d28cb0912d607c305942861a4c2ef68"],["0x940b0e4fbd2321a3969f62ab78f42910be6e08c284900d6188163af99c8f32abc804ce198ec337e3dc762bdd1a09aece0000000000000000272eb39721706017a72568b4dbfa1bf500684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d424552","0x4c2837cdcbf8876af4cbea8bd2a2025cf978a10cd82d7c2abf1dc75ed753046702089083a3cc675ecd00992888ea5f07a1a33a75aae6028b8b9647e322cca4446d92f660e7847590e0ec2477292c08a2a636eb434e8e90d046f50aee9e46950c02b8178d5bd83863384a434978d60690a0d1878b378fef0e871d1c055e22a90677240a846236c82599cb3579b4a3f603bfa154c9e1fcc2148de7f87976fdcad5031853095cb03fa48f31d79664de8a6b6d5dcbb0a1df4c849d984aea94cb38b838c2ac72d5a5ded1bd353e3f8b9e12e4cc26b3a964abc86f3d36fedf7aa7801041e4af7f1dd82567cbef1c27e10fc17fc4c51db98856a3c13043ff85bfb2c96171b214e383f128cb490205848fa14d81461269b4a3f6e4ca9a1c7c931f5f1ec9675040647c9dc3b24a91068781d2bac726df955480d94a0c3e535b0f3cc661297beef25f0dc68a1e1e250d61ea431c3e9b17ad1a1da79a05dffe4649e086fa9c3800339746be531077a625d4cae0c9ed8a6d96822f1c1a1ab1d5230b1f3614a8420ce3e7c321eae667130725a2ed824d793944dcf940755a65f6e1ce88a4c1a95134b8ac7127c63ecc5023d68a5cee90383624a588a376def423ee0af888ba96642edb16bf528f3ff1495f1a78be229efe506538db8f122f1a676f59209711b7636c5cd20ac500c37a7204d8137101259edfa84499ce1b05b5e9a6a6adc17d040336450c6c0a2bf7e8efade878819d9d64a8358123ec2dc6af00420e96a3734706ac1e28c5926304e9277e015b48b947c7f4fac939374f1e906849bfd89cd43d41749f82ecf2d2efda27a1965c0de91224bd3c1ceda2dfbe349027b1e368a51a72"],["0x940b0e4fbd2321a3969f62ab78f42910d1eed86c0f3b72780c5e625e0afb9e1ec804ce198ec337e3dc762bdd1a09aece000000000000000034d0a423b5e137e95e7bc919c6e5d546684c4e3030312d4e524330472d3934343830353136352d32303236","0x13000000"],["0x940b0e4fbd2321a3969f62ab78f42910e54f94641d7d44c0c1ea4675a3af0d57c804ce198ec337e3dc762bdd1a09aece0000000000000000","0xb9026d756c746973696701684c4e3030312d4e524330472d3934343830353136352d323032367c0c099ee4df10c5bd3f618ddf132b6d15390fa27d2c1369f70aeb6b5f3907e5bdd95642f8ea916a02859dcb8d6cd563474bc03ceeeeeeeeeeeeeeeeeeeeeeeea086010000000000000000000000000064e6b58be696b07761736de79a84e4bba5e5a4aae585bce5aeb92837cdcbf8876af4cbea8bd2a2025cf978a10cd82d7c2abf1dc75ed753046702"],["0x940b0e4fbd2321a3969f62ab78f42910cb8f88266dcb33b7dc4054c2c56a9b12c804ce198ec337e3dc762bdd1a09aece0000000000000000","0x206d756c7469736967"],["0x940b0e4fbd2321a3969f62ab78f4291081b9aa7d67184f022ad57b3022119a34c804ce198ec337e3dc762bdd1a09aece0000000000000000","0x580000000166000000"],["0x940b0e4fbd2321a3969f62ab78f429101d0e4850dc45d8460af68508684ecb98bb1bdbcacd6ac9340000000000000000","0xc75400000000000000000000"],["0x940b0e4fbd2321a3969f62ab78f429106e5b6ee014398d36aaf08160d086afbd0f9a1987a75d08a737fd09a13db7e35200684c4e3030312d4e524330472d3934343830353136352d32303236","0x00"],["0x940b0e4fbd2321a3969f62ab78f42910c3b7e8ee9a87e612aff0da100757ddc0c804ce198ec337e3dc762bdd1a09aece0000000000000000","0xea0700000000"],["0x940b0e4fbd2321a3969f62ab78f429108c68a587d1a776a2be607a371f00993a0ceac3169ca8a02a4e524300bb1bdbcacd6ac9340000000000000000","0x"],["0x940b0e4fbd2321a3969f62ab78f42910b7a345e83b2ef8ae370992f95123a1a2fcc2ecb4f16cb890684c4e3030312d4e524330472d3934343830353136352d32303236bb1bdbcacd6ac9340000000000000000","0x"],["0x940b0e4fbd2321a3969f62ab78f4291022bcf5038ca8f3a8212dbf8e0e2ec224aa2fef6e3e773278206d756c7469736967bb1bdbcacd6ac9340000000000000000","0x"],["0x940b0e4fbd2321a3969f62ab78f42910885776b620ebedb3f2ef1522c9c3af21a204d8aae77d8e94ea07bb1bdbcacd6ac9340000000000000000","0x"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000238312960aab452b33cd5e380194c1aa01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d4245526c5cd20ac500c37a7204d8137101259edfa84499ce1b05b5e9a6a6adc17d0403","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece00000000000000004467409fd24db031db310e3f8e7c89cb01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d4245521853095cb03fa48f31d79664de8a6b6d5dcbb0a1df4c849d984aea94cb38b838","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece000000000000000048c098b9038a38d63a5318030b95449d01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d424552240a846236c82599cb3579b4a3f603bfa154c9e1fcc2148de7f87976fdcad503","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece000000000000000049bbb60cf6d57d556707fccd3668404901684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d4245525040647c9dc3b24a91068781d2bac726df955480d94a0c3e535b0f3cc661297b","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece00000000000000005f41013016e5db192dff1b1d476474de01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d424552e4af7f1dd82567cbef1c27e10fc17fc4c51db98856a3c13043ff85bfb2c96171","0x00"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece00000000000000008714e5f670127fafe96abb10f138211f01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d424552eef25f0dc68a1e1e250d61ea431c3e9b17ad1a1da79a05dffe4649e086fa9c38","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece000000000000000089a971a82676e62395892a2ce29580f401684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d4245522edb16bf528f3ff1495f1a78be229efe506538db8f122f1a676f59209711b763","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000924d852def22ce3da3002f6cb32fc97e01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d4245520ce3e7c321eae667130725a2ed824d793944dcf940755a65f6e1ce88a4c1a951","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000a6903b89ba63b7042c2bb96bd887b85501684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d424552089083a3cc675ecd00992888ea5f07a1a33a75aae6028b8b9647e322cca4446d","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000b7a7f6cfb70923f50dac63f298cc526f01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d42455200339746be531077a625d4cae0c9ed8a6d96822f1c1a1ab1d5230b1f3614a842","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000b9d75cc88465724491fd34e170ccfe4001684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d424552b8178d5bd83863384a434978d60690a0d1878b378fef0e871d1c055e22a90677","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000cbb10ef529157b52087708e36f53678201684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d42455234b8ac7127c63ecc5023d68a5cee90383624a588a376def423ee0af888ba9664","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000d6f0ab9f69e4ba1353b3d58964d95c1401684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d42455292f660e7847590e0ec2477292c08a2a636eb434e8e90d046f50aee9e46950c02","0x00"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000e3bf27f157da89a410e1b931356768a301684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d424552b214e383f128cb490205848fa14d81461269b4a3f6e4ca9a1c7c931f5f1ec967","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cde3c3fe6496d9716810203b024b48195ec804ce198ec337e3dc762bdd1a09aece0000000000000000f43fce72c9723a3f251ada340cce4bef01684c4e3030312d4e524330472d3934343830353136352d3230323640434f4d4d49545445455f4d454d4245522837cdcbf8876af4cbea8bd2a2025cf978a10cd82d7c2abf1dc75ed753046702","0x01"],["0xc2c566f58c1a6eb3a58088f5662cf9cda352da679dea4257d0e569b8f20f350ec804ce198ec337e3dc762bdd1a09aece0000000000000000","0x0d00000002000000"],["0xc2c566f58c1a6eb3a58088f5662cf9cd199451d5eede742a4124c82f7e6f1838c804ce198ec337e3dc762bdd1a09aece0000000000000000","0x0d000000"],["0xc2c566f58c1a6eb3a58088f5662cf9cdc4852d3215287c04cb1af4612942a2a0c804ce198ec337e3dc762bdd1a09aece0000000000000000","0x00"]]"#).unwrap();
        for (key, value) in &old_rows { sp_io::storage::set(&hex::decode(&key[2..]).unwrap(), &hex::decode(&value[2..]).unwrap()); }
        let law_key = legislation::LawVersions::<Runtime>::hashed_key_for(0u64, 1u32);
        let law_before = legislation::LawVersions::<Runtime>::get(0, 1).unwrap();
        let law_new = sp_io::storage::get(&law_key).unwrap();
        // 创世占位 ID 仍为 0；仅还原旧版尾部编码，正文全部采用真实创世配置。 / The place ID of Genesis is still 0; only the old version of the tail code is restored, and the text is all real Genesis configuration.
        let offset = law_new.len() - 32;
        let mut law_old = law_new[..offset].to_vec(); law_old.extend(0u64.encode()); law_old.extend_from_slice(&law_new[offset + 16..]);
        assert_eq!(law_old.len(), 226_673);
        assert_eq!(hex::encode(sp_io::hashing::sha2_256(&law_old)), "185dc5e62bd6832ae45c5349717b23336de24184d78a33034ad28115c6ad9602");
        sp_io::storage::set(&law_key, &law_old);
        let accounts_before = frame_system::Account::<Runtime>::iter().collect::<Vec<_>>();
        let issuance_before = Balances::total_issuance();
        StorageVersion::new(0).put::<engingcore::Pallet<Runtime>>();
        AddPrcFeeSweepPermissions::on_runtime_upgrade();
        assert_eq!(StorageVersion::get::<engingcore::Pallet<Runtime>>(), StorageVersion::new(1));
        assert_eq!(engingcore::NextProposalId::<Runtime>::get(), 1u128);
        assert_eq!(engingcore::CurrentProposalYear::<Runtime>::get(), 2026u32);
        assert_eq!(engingcore::YearProposalCounter::<Runtime>::get(), 1u64);
        let display = engingcore::ProposalDisplayId::<Runtime>::get(0u128).unwrap();
        assert_eq!((display.year, display.seq_in_year), (2026u32, 0u64));
        assert_eq!(engingcore::Proposals::<Runtime>::get(0u128).unwrap().status, engingcore::STATUS_EXECUTED);
        let raw_count = |pallet: &[u8], item: &[u8]| {
            let mut prefix = frame_support::storage::storage_prefix(pallet, item).to_vec();
            prefix.extend(sp_io::hashing::blake2_128(&0u128.encode()));
            prefix.extend(0u128.encode());
            let mut key = prefix.clone();
            let mut count = 0;
            while let Some(next) = sp_io::storage::next_key(&key) {
                if !next.starts_with(&prefix) { break; }
                count += 1;
                key = next;
            }
            count
        };
        assert_eq!(raw_count(b"InternalVote", b"InternalVotesByTicket"), 15);
        let tally = internalvote::InternalTallies::<Runtime>::get(0u128);
        assert_eq!((tally.yes, tally.no), (13, 2));
        assert_eq!(internalvote::InternalThresholdSnapshot::<Runtime>::get(0u128), Some(13));
        assert_eq!(engingcore::ProposalsByExpiry::<Runtime>::get(7289).as_slice(), &[0u128]);
        let cleanup = engingcore::ScheduledCleanups::<Runtime>::get(0u64).unwrap();
        assert_eq!((cleanup.cleanup_at, cleanup.proposal_id), (21703, 0u128));
        assert!(engingcore::ProposalsByYear::<Runtime>::contains_key(2026u32, 0u128));
        assert!(engingcore::ProposalsByCode::<Runtime>::contains_key(*b"NRC\0", 0u128));
        let cid: engingcore::types::CidNumber = b"LN001-NRC0G-944805165-2026".to_vec().try_into().unwrap();
        assert!(engingcore::ProposalsByCid::<Runtime>::contains_key(&cid, 0u128));
        let owner: frame_support::BoundedVec<u8, <Runtime as engingcore::Config>::MaxModuleTagLen> = b"multisig".to_vec().try_into().unwrap();
        assert!(engingcore::ProposalsByOwner::<Runtime>::contains_key(&owner, 0u128));
        assert_eq!(raw_count(b"VotingEngine", b"VoterSnapshot"), 1);
        assert_eq!(engingcore::RoleVoters::<Runtime>::iter_prefix(0u128).count(), 0);
        assert_eq!(engingcore::InstitutionTicketCountSnapshot::<Runtime>::iter_prefix(0u128).next().unwrap().1, 19);

        let migrated_law = sp_io::storage::get(&law_key).unwrap();
        assert_eq!(migrated_law.len(), 226_681);
        assert_eq!(hex::encode(sp_io::hashing::sha2_256(&migrated_law)), "3aa33246151c36fa538e1df3ee5f3fe488f0a39de283600be74cd3e7121529c1");
        assert_eq!(&migrated_law[..offset], &law_old[..offset]);
        assert_eq!(&migrated_law[offset..offset + 16], &0u128.encode());
        assert_eq!(&migrated_law[offset + 16..], &law_old[offset + 8..]);
        assert_eq!(migrated_law, law_new);
        assert_eq!(legislation::LawVersions::<Runtime>::get(0, 1).unwrap().encode(), law_before.encode());
        assert_eq!(frame_system::Account::<Runtime>::iter().collect::<Vec<_>>(), accounts_before);
        assert_eq!(Balances::total_issuance(), issuance_before);
        // 原始主记录、业务载荷、快照及投票值必须逐字节保留，并删除旧 ID 键。 / The original master record, service load, snapshot and vote value must be retained by byte, and the old ID key must be deleted.
        for name in ["Proposals", "ProposalData", "ProposalVotePlans", "ProposalOwner", "ProposalMeta"] {
            let prefix = frame_support::storage::storage_prefix(b"VotingEngine", name.as_bytes());
            let mut old_key = prefix.to_vec(); old_key.extend(sp_io::hashing::blake2_128(&0u64.encode())); old_key.extend(0u64.encode());
            let mut new_key = prefix.to_vec(); new_key.extend(sp_io::hashing::blake2_128(&0u128.encode())); new_key.extend(0u128.encode());
            let expected = old_rows.iter().find(|(k, _)| *k == format!("0x{}", hex::encode(&old_key))).unwrap();
            assert!(!sp_io::storage::exists(&old_key));
            assert_eq!(sp_io::storage::get(&new_key).unwrap().to_vec(), hex::decode(&expected.1[2..]).unwrap());
        }
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        AddPrcFeeSweepPermissions::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        assert_eq!(engingcore::Pallet::<Runtime>::allocate_proposal_id().unwrap(), 1u128);
        let display = engingcore::ProposalDisplayId::<Runtime>::get(1u128).unwrap();
        assert_eq!((display.year, display.seq_in_year), (2026u32, 1u64));
    });
}

#[test]
fn proposal_id_upgrade_rejects_invalid_old_layout_without_partial_writes() {
    use frame_support::traits::{OnRuntimeUpgrade, StorageVersion};
    new_test_ext().execute_with(|| {
        StorageVersion::new(0).put::<engingcore::Pallet<Runtime>>();
        sp_io::storage::set(
            &engingcore::CurrentProposalYear::<Runtime>::hashed_key(),
            &2026u16.to_le_bytes(),
        );
        sp_io::storage::set(
            &engingcore::NextProposalId::<Runtime>::hashed_key(),
            &[1, 2, 3],
        );
        let before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(
            std::panic::catch_unwind(|| AddPrcFeeSweepPermissions::on_runtime_upgrade()).is_err()
        );
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), before);
    });
}

#[test]
fn ordinary_transfer_remark_fee_keeps_multisig_creation_fee_unchanged() {
    use frame_support::dispatch::GetDispatchInfo;
    sp_io::TestExternalities::default().execute_with(|| {
        let who = AccountId::new([0x61; 32]);
        for amount in [1, 10_499, 10_500, 100_000, u128::MAX] {
            for remark in [
                vec![],
                b"a".to_vec(),
                "中".as_bytes().to_vec(),
                b" ".to_vec(),
                b"\n".to_vec(),
                vec![b'a'; 99],
            ] {
                let expected = primitives::fee_policy::calculate_onchain_fee(amount)
                    + if remark.is_empty() {
                        0
                    } else {
                        primitives::fee_policy::FLAT_FEE
                    };
                let call = RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                    beneficiary_account_id: AccountId::new([0x62; 32]),
                    amount,
                    remark: remark.clone().try_into().unwrap(),
                });
                assert_eq!(
                    onchain::charge_details::<Runtime, Balances, RuntimeFeeRouter>(
                        &who,
                        &call,
                        &call.get_dispatch_info(),
                        0,
                    )
                    .unwrap(),
                    Some((who.clone(), expected))
                );
                let multisig = RuntimeCall::Multisig(multisig::pallet::Call::propose_transfer {
                    actor_cid_number: None,
                    proposer_role_code: None,
                    funding_account_id: who.clone(),
                    beneficiary_account_id: AccountId::new([0x62; 32]),
                    amount,
                    remark: remark.try_into().unwrap(),
                });
                assert_eq!(
                    onchain::charge_details::<Runtime, Balances, RuntimeFeeRouter>(
                        &who,
                        &multisig,
                        &multisig.get_dispatch_info(),
                        0,
                    )
                    .unwrap(),
                    Some((who.clone(), primitives::fee_policy::ONCHAIN_MIN_FEE))
                );
            }
        }
    });
}

#[test]
fn multisig_execution_charger_uses_existing_payer_and_shared_remark_fee() {
    use primitives::fee_policy::OnchainFeeCharger;
    type Charger = <Runtime as multisig::pallet::Config>::OnchainFeeCharger;
    for (has_remark, expected) in [(false, 50), (true, 150)] {
        sp_io::TestExternalities::default().execute_with(|| {
            System::set_block_number(1);
            let payer = AccountId::new([0x61; 32]);
            assert_ok!(Balances::force_set_balance(
                RuntimeOrigin::root(),
                payer.clone().into(),
                10_000
            ));
            assert_eq!(
                Charger::charge(&payer, 50_000, has_remark).unwrap(),
                expected
            );
            assert_eq!(Balances::free_balance(&payer), 10_000 - expected);
            assert_eq!(
                System::events()
                    .iter()
                    .filter(|event| matches!(&event.event,
                RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { account_id, fee })
                    if account_id == &payer && *fee == expected))
                    .count(),
                1
            );
        });
    }
}

#[test]
fn official_utility_keeps_principal_and_each_fee_in_the_same_transaction() {
    for atomic in [true, false] {
        new_test_ext().execute_with(|| {
            let from = AccountId::new([220; 32]);
            let a = AccountId::new([221; 32]);
            let absent = AccountId::new([222; 32]);
            let c = AccountId::new([223; 32]);
            let _ = Balances::make_free_balance_be(&from, 100_000);
            let _ = Balances::make_free_balance_be(&a, EXISTENTIAL_DEPOSIT);
            let _ = Balances::make_free_balance_be(&c, EXISTENTIAL_DEPOSIT);
            let make = |to: AccountId, amount| {
                RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                    beneficiary_account_id: to,
                    amount,
                    remark: Default::default(),
                })
            };
            let calls = vec![
                make(a.clone(), 100),
                make(absent.clone(), 1),
                make(c.clone(), 200),
            ];
            let result = if atomic {
                Utility::batch_all(RuntimeOrigin::signed(from.clone()), calls)
            } else {
                Utility::force_batch(RuntimeOrigin::signed(from.clone()), calls)
            };
            assert_eq!(result.is_ok(), !atomic);
            assert_eq!(Balances::free_balance(&absent), 0);
            assert_eq!(
                Balances::free_balance(&from),
                if atomic { 100_000 } else { 99_680 }
            );
            assert_eq!(
                Balances::free_balance(&a),
                EXISTENTIAL_DEPOSIT + if atomic { 0 } else { 100 }
            );
            assert_eq!(
                Balances::free_balance(&c),
                EXISTENTIAL_DEPOSIT + if atomic { 0 } else { 200 }
            );
            let fees = System::events()
                .iter()
                .filter_map(|e| match &e.event {
                    RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { account_id, fee }) => {
                        Some((account_id.clone(), *fee))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                fees,
                if atomic {
                    vec![]
                } else {
                    vec![(from.clone(), 10), (from.clone(), 10)]
                }
            );
        });
    }
}

#[test]
fn ordinary_transfer_fee_failure_rolls_back_and_utility_filter_rejects_mixed_calls() {
    new_test_ext().execute_with(|| {
        let from = AccountId::new([224; 32]);
        let to = AccountId::new([225; 32]);
        let _ = Balances::make_free_balance_be(&from, EXISTENTIAL_DEPOSIT + 100);
        let before = Balances::free_balance(&from);
        assert!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(from.clone()),
            to.clone(),
            100,
            Default::default()
        )
        .is_err());
        assert_eq!(Balances::free_balance(&from), before);
        assert!(!System::events().iter().any(|e| matches!(
            e.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { .. })
        )));
        let invalid = RuntimeCall::Utility(pallet_utility::Call::force_batch {
            calls: vec![RuntimeCall::System(frame_system::Call::remark {
                remark: vec![],
            })],
        });
        assert!(!RuntimeCallFilter::contains(&invalid));
        let nested = RuntimeCall::Utility(pallet_utility::Call::batch_all {
            calls: vec![invalid],
        });
        assert!(!RuntimeCallFilter::contains(&nested));
        assert!(crate::configs::batch_calls_limit() > 0);
        assert!(core::mem::size_of::<RuntimeCall>() <= 1024);
    });
}

#[test]
fn batch_fee_rounding_matches_three_independent_successful_transfers() {
    let run = |batch| {
        new_test_ext().execute_with(|| {
            let payer = AccountId::new([226; 32]);
            let recipient = AccountId::new([227; 32]);
            let nrc =
                <RuntimeNrcAccountProvider as onchain::NrcAccountProvider<AccountId>>::nrc_account(
                )
                .unwrap();
            let safety = <RuntimeSafetyFundAccountProvider as onchain::SafetyFundAccountProvider<
                AccountId,
            >>::safety_fund_account();
            for (account, value) in [
                (&payer, 50_000),
                (&recipient, 111),
                (&nrc, 111),
                (&safety, 111),
            ] {
                drop(Balances::make_free_balance_be(account, value));
            }
            if batch {
                let calls = (0..3)
                    .map(|_| {
                        RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                            beneficiary_account_id: recipient.clone(),
                            amount: 10_500,
                            remark: Default::default(),
                        })
                    })
                    .collect();
                Utility::batch_all(RuntimeOrigin::signed(payer.clone()), calls).unwrap();
            } else {
                for _ in 0..3 {
                    Onchain::transfer_with_remark(
                        RuntimeOrigin::signed(payer.clone()),
                        recipient.clone(),
                        10_500,
                        Default::default(),
                    )
                    .unwrap();
                }
            }
            let result = (
                Balances::free_balance(&payer),
                Balances::free_balance(&recipient),
                Balances::free_balance(&nrc),
                Balances::free_balance(&safety),
            );
            assert_eq!(result, (18_467, 31_611, 114, 117));
            result
        })
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn successful_transfer_preserves_exact_ed_and_frozen_failure_costs_nothing() {
    use frame_support::traits::{LockableCurrency, WithdrawReasons};
    new_test_ext().execute_with(|| {
        let payer = AccountId::new([228; 32]);
        let recipient = AccountId::new([229; 32]);
        drop(Balances::make_free_balance_be(
            &payer,
            EXISTENTIAL_DEPOSIT + 110,
        ));
        drop(Balances::make_free_balance_be(
            &recipient,
            EXISTENTIAL_DEPOSIT,
        ));
        Onchain::transfer_with_remark(
            RuntimeOrigin::signed(payer.clone()),
            recipient.clone(),
            100,
            Default::default(),
        )
        .unwrap();
        assert_eq!(Balances::free_balance(&payer), EXISTENTIAL_DEPOSIT);
        drop(Balances::make_free_balance_be(&payer, 50_000));
        Balances::set_lock(*b"testlock", &payer, 50_000, WithdrawReasons::all());
        System::reset_events();
        assert!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(payer.clone()),
            recipient,
            100,
            Default::default()
        )
        .is_err());
        assert_eq!(Balances::free_balance(&payer), 50_000);
        assert!(!System::events().iter().any(|e| matches!(
            e.event,
            RuntimeEvent::Onchain(
                onchain::pallet::Event::FeePaid { .. }
                    | onchain::pallet::Event::FeeShareBurnt { .. }
            )
        )));
    });
}

// 兑换资金夹具只写隔离状态，使用现有24号外来资产及37号LP实例。 / Exchange fixtures use isolated state and the existing foreign/LP kernels.
pub(super) fn exchange_fixture() -> (AccountId, crate::configs::ExchangeAsset) {
    use frame_support::traits::fungibles::{Create, Mutate};
    let who = AccountId::new([81; 32]);
    let owner = AccountId::new([99; 32]);
    let issuer = Hash::repeat_byte(0x63);
    let _ = Balances::deposit_creating(&who, 20_000_000);
    assert_ok!(<Assets as Create<AccountId>>::create(42, owner, true, 1));
    assert_ok!(<Assets as Mutate<AccountId>>::mint_into(
        42, &who, 40_000_000
    ));
    crosschain::ForeignAssets::<Runtime>::insert(issuer, 42);
    crosschain::ForeignOrigins::<Runtime>::insert(42, issuer);
    crosschain::VerifiedRegistrations::<Runtime>::insert(issuer, Hash::repeat_byte(7));
    // 故意与外来资产使用相同数字，验证实例隔离。 / Deliberately reuse the numeric ID to verify instance isolation.
    pallet_asset_conversion::NextPoolAssetId::<Runtime>::put(42);
    let native = ExchangeAsset::Native;
    let foreign = ExchangeAsset::WithId(42);
    assert_ok!(AssetConversion::create_pool(
        RuntimeOrigin::signed(who.clone()),
        Box::new(native.clone()),
        Box::new(foreign.clone())
    ));
    assert_ok!(AssetConversion::add_liquidity(
        RuntimeOrigin::signed(who.clone()),
        Box::new(native),
        Box::new(foreign.clone()),
        1_000_000,
        2_000_000,
        0,
        0,
        who.clone()
    ));
    System::reset_events();
    (who, foreign)
}

#[test]
fn exchange_upstream_swaps_preserve_issuance_reserves_and_charge_no_transfer_fee() {
    use frame_support::traits::fungibles::Inspect;
    use onchain::CallFeeRoute;
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (who, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        let reserve = CrossChain::reserve(Hash::repeat_byte(9));
        let _ = Balances::deposit_creating(&reserve, 10_000);
        let native_supply = Balances::total_issuance();
        let foreign_supply = <Assets as Inspect<AccountId>>::total_issuance(42);
        let before = (
            Balances::free_balance(&who),
            <Assets as Inspect<AccountId>>::balance(42, &who),
        );
        let quoted = AssetConversion::quote_price_exact_tokens_for_tokens(
            native.clone(),
            foreign.clone(),
            10_000,
            true,
        )
        .unwrap();
        let without_lp = AssetConversion::quote_price_exact_tokens_for_tokens(
            native.clone(),
            foreign.clone(),
            10_000,
            false,
        )
        .unwrap();
        assert!(quoted < without_lp);
        let call = RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                amount_in: 10_000,
                amount_out_min: quoted,
                send_to: who.clone(),
                keep_alive: true,
            },
        );
        assert!(matches!(
            RuntimeFeeRouter::fee_route(&who, &call),
            primitives::fee_policy::FeeRoute::Free
        ));
        assert_ok!(call.dispatch(RuntimeOrigin::signed(who.clone())));
        assert_eq!(Balances::free_balance(&who), before.0 - 10_000);
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &who),
            before.1 + quoted
        );
        let amount_in = AssetConversion::quote_price_tokens_for_exact_tokens(
            foreign.clone(),
            native.clone(),
            5_000,
            true,
        )
        .unwrap();
        assert_ok!(RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_tokens_for_exact_tokens {
                path: vec![Box::new(foreign.clone()), Box::new(native.clone())],
                amount_out: 5_000,
                amount_in_max: amount_in,
                send_to: who.clone(),
                keep_alive: true,
            }
        )
        .dispatch(RuntimeOrigin::signed(who.clone())));
        assert_eq!(Balances::free_balance(&who), before.0 - 5_000);
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &who),
            before.1 + quoted - amount_in
        );
        assert_eq!(Balances::total_issuance(), native_supply);
        assert_eq!(
            <Assets as Inspect<AccountId>>::total_issuance(42),
            foreign_supply
        );
        assert_eq!(Balances::free_balance(&reserve), 10_000);
        assert!(!System::events().iter().any(|e| matches!(
            e.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { .. })
        )));
        assert_eq!(ExchangeLpFee::get(), sp_runtime::Permill::from_parts(1_000));
    });
}

#[test]
fn exchange_lp_instances_multiple_providers_and_partial_withdrawal_are_separate() {
    use frame_support::traits::fungibles::{Inspect, Mutate};
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (alice, foreign) = exchange_fixture();
        let bob = AccountId::new([82; 32]);
        let native = ExchangeAsset::Native;
        let _ = Balances::deposit_creating(&bob, 5_000_000);
        assert_ok!(<Assets as Mutate<AccountId>>::mint_into(
            42, &bob, 10_000_000
        ));
        let alice_lp = <PoolAssets as Inspect<AccountId>>::balance(42, &alice);
        let supply = <Assets as Inspect<AccountId>>::total_issuance(42);
        assert_ok!(
            RuntimeCall::AssetConversion(pallet_asset_conversion::Call::add_liquidity {
                asset1: Box::new(native.clone()),
                asset2: Box::new(foreign.clone()),
                amount1_desired: 1_000_000,
                amount2_desired: 2_000_000,
                amount1_min: 1_000_000,
                amount2_min: 2_000_000,
                mint_to: bob.clone(),
            })
            .dispatch(RuntimeOrigin::signed(bob.clone()))
        );
        let bob_lp = <PoolAssets as Inspect<AccountId>>::balance(42, &bob);
        assert!(bob_lp > 0);
        assert_eq!(
            <PoolAssets as Inspect<AccountId>>::balance(42, &alice),
            alice_lp
        );
        let before = (
            Balances::free_balance(&bob),
            <Assets as Inspect<AccountId>>::balance(42, &bob),
        );
        assert_ok!(
            RuntimeCall::AssetConversion(pallet_asset_conversion::Call::remove_liquidity {
                asset1: Box::new(native),
                asset2: Box::new(foreign),
                lp_token_burn: bob_lp / 4,
                amount1_min_receive: 1,
                amount2_min_receive: 1,
                withdraw_to: bob.clone(),
            })
            .dispatch(RuntimeOrigin::signed(bob.clone()))
        );
        assert_eq!(
            <PoolAssets as Inspect<AccountId>>::balance(42, &bob),
            bob_lp - bob_lp / 4
        );
        assert_eq!(
            <PoolAssets as Inspect<AccountId>>::balance(42, &alice),
            alice_lp
        );
        assert!(Balances::free_balance(&bob) > before.0);
        assert!(<Assets as Inspect<AccountId>>::balance(42, &bob) > before.1);
        assert_eq!(<Assets as Inspect<AccountId>>::total_issuance(42), supply);
        assert_ne!(
            <PoolAssets as Inspect<AccountId>>::total_issuance(42),
            supply
        );
    });
}

#[test]
fn exchange_failed_slippage_balance_and_frozen_asset_roll_back_money() {
    use frame_support::traits::fungibles::Inspect;
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (who, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        let snapshot = || {
            (
                Balances::free_balance(&who),
                <Assets as Inspect<AccountId>>::balance(42, &who),
                AssetConversion::get_reserves(native.clone(), foreign.clone()).ok(),
                <PoolAssets as Inspect<AccountId>>::total_issuance(42),
                Balances::total_issuance(),
            )
        };
        let before = snapshot();
        for (amount_in, min_out) in [(10_000, u128::MAX), (u128::MAX / 2, 1), (0, 1)] {
            assert!(RuntimeCall::AssetConversion(
                pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                    path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                    amount_in,
                    amount_out_min: min_out,
                    send_to: who.clone(),
                    keep_alive: true,
                }
            )
            .dispatch(RuntimeOrigin::signed(who.clone()))
            .is_err());
            assert_eq!(snapshot(), before);
        }
        assert_ok!(Assets::freeze_asset(
            RuntimeOrigin::signed(AccountId::new([99; 32])),
            42.into()
        ));
        let before = snapshot();
        assert!(RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                amount_in: 10_000,
                amount_out_min: 1,
                send_to: who.clone(),
                keep_alive: true,
            }
        )
        .dispatch(RuntimeOrigin::signed(who.clone()))
        .is_err());
        assert_eq!(snapshot(), before);
    });
}

#[test]
fn exchange_quote_api_matches_upstream_and_rejects_unknown_pairs() {
    new_test_ext().execute_with(|| {
        let (_, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        let reserves = |a: ExchangeAsset, b: ExchangeAsset| {
            let bytes =
                crate::apis::api::dispatch("AssetConversionApi_get_reserves", &(a, b).encode())
                    .unwrap();
            Option::<(Balance, Balance)>::decode(&mut bytes.as_slice()).unwrap()
        };
        assert_eq!(
            reserves(native.clone(), foreign.clone()),
            Some(AssetConversion::get_reserves(native.clone(), foreign.clone()).unwrap())
        );
        let bytes = crate::apis::api::dispatch(
            "AssetConversionApi_quote_price_exact_tokens_for_tokens",
            &(native.clone(), foreign.clone(), 10_000u128, true).encode(),
        )
        .unwrap();
        assert_eq!(
            Option::<Balance>::decode(&mut bytes.as_slice()).unwrap(),
            AssetConversion::quote_price_exact_tokens_for_tokens(
                native.clone(),
                foreign.clone(),
                10_000,
                true
            )
        );
        let bytes = crate::apis::api::dispatch(
            "AssetConversionApi_quote_price_tokens_for_exact_tokens",
            &(foreign.clone(), native.clone(), 5_000u128, true).encode(),
        )
        .unwrap();
        assert_eq!(
            Option::<Balance>::decode(&mut bytes.as_slice()).unwrap(),
            AssetConversion::quote_price_tokens_for_exact_tokens(
                foreign,
                native.clone(),
                5_000,
                true
            )
        );
        assert_eq!(reserves(native, ExchangeAsset::WithId(1234)), None);
    });
}

/// 走真实Executive及ML-DSA签名，验收同账户、无额外费用和失败原子性。 / Real signed Executive calls verify same-account exchange, no extra fee, and atomic failures.
#[test]
fn exchange_signed_executive_enforces_same_wallet_without_extra_fee() {
    use codec::DecodeAll;
    use frame_support::{
        storage::with_transaction_unchecked,
        traits::fungibles::{Inspect, Mutate},
    };
    use pallet_revive::evm::runtime::EthExtra;
    use sp_runtime::{
        traits::{Header as _, TransactionExtension},
        TransactionOutcome,
    };
    new_test_ext().execute_with(|| {
        let (_, foreign) = exchange_fixture();
        let child = [0x6b; 32];
        let wallet = AccountId::new(mldsa::account_id(&mldsa::public_key(&child)));
        let _ = Balances::deposit_creating(&wallet, 100_000);
        assert_ok!(<Assets as Mutate<AccountId>>::mint_into(
            42, &wallet, 100_000
        ));
        Executive::initialize_block(&Header::new(
            2,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        ));
        let sign = |call: RuntimeCall, nonce| {
            let mut checks: TxExtension = EthExtraImpl::get_eth_extension(nonce, 0);
            (checks.11).0 = Default::default();
            let implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
            let review = (call.clone(), checks.clone(), implicit).encode();
            let raw =
                mldsa::sign_transaction(&child, &review, false, &checks.encode(), &call.encode())
                    .unwrap();
            UncheckedExtrinsic::decode_all(&mut raw.as_slice()).unwrap()
        };
        let apply = |tx| {
            with_transaction_unchecked(|| {
                let result = Executive::apply_extrinsic(tx);
                if result.is_ok() {
                    TransactionOutcome::Commit(result)
                } else {
                    TransactionOutcome::Rollback(result)
                }
            })
        };
        let swap = |to, amount, min| {
            RuntimeCall::AssetConversion(
                pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                    path: vec![Box::new(ExchangeAsset::Native), Box::new(foreign.clone())],
                    amount_in: amount,
                    amount_out_min: min,
                    send_to: to,
                    keep_alive: true,
                },
            )
        };
        let native_before = Balances::free_balance(&wallet);
        let foreign_before = <Assets as Inspect<AccountId>>::balance(42, &wallet);
        let out = AssetConversion::quote_price_exact_tokens_for_tokens(
            ExchangeAsset::Native,
            foreign.clone(),
            10_000,
            true,
        )
        .unwrap();
        assert_ok!(apply(sign(swap(wallet.clone(), 10_000, out), 0)).unwrap());
        assert_eq!(Balances::free_balance(&wallet), native_before - 10_000);
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &wallet),
            foreign_before + out
        );
        assert_eq!(System::account_nonce(&wallet), 1);
        let snapshot = || {
            (
                Balances::free_balance(&wallet),
                <Assets as Inspect<AccountId>>::balance(42, &wallet),
                AssetConversion::get_reserves(ExchangeAsset::Native, foreign.clone()).unwrap(),
            )
        };
        let before = snapshot();
        assert!(apply(sign(swap(AccountId::new([82; 32]), 1_000, 1), 1)).is_err());
        assert_eq!(System::account_nonce(&wallet), 1);
        assert_eq!(snapshot(), before);
        assert!(apply(sign(swap(wallet.clone(), 10_000, u128::MAX), 1))
            .unwrap()
            .is_err());
        assert_eq!(System::account_nonce(&wallet), 2);
        assert_eq!(snapshot(), before);
        assert!(!System::events().iter().any(|e| matches!(
            e.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { .. })
        )));
        // 免费兑换不改变现有签名账户的非零本币余额规则。 / Fee-free conversion preserves existing native-balance eligibility.
        Balances::force_set_balance(RuntimeOrigin::root(), wallet.clone().into(), 0).unwrap();
        assert!(apply(sign(swap(wallet.clone(), 1_000, 1), 2)).is_err());
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &wallet),
            before.1
        );
    });
}

/// 复用上游最小余额和整数舍入，不能因极小交易或撤资损失余额。 / Preserve upstream minimum balances and integer rounding at small trades and withdrawal boundaries.
#[test]
fn exchange_minimum_balances_rounding_and_empty_pools_are_safe() {
    use frame_support::traits::fungibles::Inspect;
    use sp_runtime::traits::Dispatchable;
    new_test_ext().execute_with(|| {
        let (who, foreign) = exchange_fixture();
        let native = ExchangeAsset::Native;
        assert_eq!(
            AssetConversion::quote_price_exact_tokens_for_tokens(
                native.clone(),
                foreign.clone(),
                0,
                true
            ),
            None
        );
        // 原始最小单位与货币显示精度无关。 / Raw smallest units do not depend on display precision.
        let quoted = AssetConversion::quote_price_exact_tokens_for_tokens(
            native.clone(),
            foreign.clone(),
            1,
            true,
        )
        .unwrap();
        let before = <Assets as Inspect<AccountId>>::balance(42, &who);
        assert_ok!(RuntimeCall::AssetConversion(
            pallet_asset_conversion::Call::swap_exact_tokens_for_tokens {
                path: vec![Box::new(native.clone()), Box::new(foreign.clone())],
                amount_in: 1,
                amount_out_min: quoted,
                send_to: who.clone(),
                keep_alive: true
            }
        )
        .dispatch(RuntimeOrigin::signed(who.clone())));
        assert_eq!(
            <Assets as Inspect<AccountId>>::balance(42, &who),
            before + quoted
        );
        let lp = <PoolAssets as Inspect<AccountId>>::balance(42, &who);
        let snapshot = || {
            (
                Balances::free_balance(&who),
                <Assets as Inspect<AccountId>>::balance(42, &who),
                <PoolAssets as Inspect<AccountId>>::balance(42, &who),
                AssetConversion::get_reserves(native.clone(), foreign.clone()).unwrap(),
                Balances::total_issuance(),
            )
        };
        let before = snapshot();
        // 全额撤回会违反池账户本币最小余额，上游拒绝并保留LP。 / Full withdrawal would breach the pool's native minimum; upstream rejects it and preserves LP.
        assert!(
            RuntimeCall::AssetConversion(pallet_asset_conversion::Call::remove_liquidity {
                asset1: Box::new(native.clone()),
                asset2: Box::new(foreign.clone()),
                lp_token_burn: lp,
                amount1_min_receive: 0,
                amount2_min_receive: 0,
                withdraw_to: who.clone()
            })
            .dispatch(RuntimeOrigin::signed(who.clone()))
            .is_err()
        );
        assert_eq!(snapshot(), before);
        crosschain::ForeignOrigins::<Runtime>::remove(42);
        let bytes = crate::apis::api::dispatch(
            "AssetConversionApi_get_reserves",
            &(native, foreign).encode(),
        )
        .unwrap();
        assert_eq!(
            Option::<(Balance, Balance)>::decode(&mut bytes.as_slice()).unwrap(),
            None
        );
    });
}


/// 基准入口沿用上游登记及组件范围。 / Benchmark registration and component bounds reuse the upstream implementation.
#[cfg(feature = "runtime-benchmarks")]
#[test]
fn exchange_benchmark_registration_uses_upstream_methods() {
    use frame_benchmarking::Benchmarking;
    let entries = <AssetConversion as Benchmarking>::benchmarks(true);
    let mut names: Vec<_> = entries
        .iter()
        .map(|entry| String::from_utf8(entry.name.clone()).unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "add_liquidity",
            "create_pool",
            "get_reserves",
            "remove_liquidity",
            "swap_exact_tokens_for_tokens",
            "swap_tokens_for_exact_tokens",
            "touch"
        ]
    );
    for entry in entries
        .iter()
        .filter(|entry| entry.name.starts_with(b"swap"))
    {
        assert_eq!(entry.components.len(), 1);
        assert_eq!((entry.components[0].1, entry.components[0].2), (2, 2));
    }
}

/// 跨链费用API、外层路由和原链上公式必须完全一致，报价不扣款。 / Cross-chain API quotes and the outer route must match the existing fee formula without charging.
#[test]
fn crosschain_fee_api_reuses_native_transfer_policy_and_execution_timing() {
    use onchain::CallFeeRoute;
    new_test_ext().execute_with(|| {
        let local=Hash::from(primitives::genesis::GENESIS_HASH);
        frame_system::BlockHash::<Runtime>::insert(0u32,local);
        let who=AccountId::new([63;32]);let _=Balances::deposit_creating(&who,1_000_000);
        let before=Balances::free_balance(&who);
        let call=RuntimeCall::CrossChain(crosschain::Call::send{destination:Hash::repeat_byte(4),asset_origin:local,recipient:AccountId::new([64;32]),amount:100_000,expires_at:u64::MAX});
        assert_eq!(CrossChain::quote_fee(local,100_000).unwrap(),100);
        assert!(matches!(RuntimeFeeRouter::fee_route(&who,&call),primitives::fee_policy::FeeRoute::Onchain{fee_amount:100,timing:primitives::fee_policy::FeeTiming::Execution,..}));
        let bytes=crate::apis::api::dispatch("CrossChainFeeApi_quote_fee",&(local,100_000u128).encode()).unwrap();
        assert_eq!(Result::<u128,sp_runtime::DispatchError>::decode(&mut bytes.as_slice()).unwrap(),Ok(100));
        assert!(CrossChain::quote_fee(local,0).is_err());
        assert_eq!(Balances::free_balance(&who),before);
        assert!(!System::events().iter().any(|e|matches!(e.event,RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid{..}))));
    });
}

#[test]
fn all_registered_fee_accounts_only_allow_sweep_and_protected_accounts_stay_locked() {
    use primitives::institution_asset::{InstitutionAssetAction as A, InstitutionAsset};
    use primitives::account_derive::{RESERVED_NAME_FEE, RESERVED_NAME_CLEARING};
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(&real_cid_number("funds-protection", "SFLP", "0"));
        for (name, byte) in [(RESERVED_NAME_FEE,71u8),(RESERVED_NAME_CLEARING,72)] {
            let account = AccountId::new([byte;32]);
            privateentity::AccountRegisteredCid::<Runtime>::insert(&account,privateentity::RegisteredInstitution {cid_number:cid.clone(),account_name:name.to_vec().try_into().unwrap()});
            assert!(!RuntimeInstitutionAsset::can_spend(&account,A::MultisigTransferExecute));
            assert!(!RuntimeInstitutionAsset::can_spend(&account,A::MultisigCloseExecute));
            assert_eq!(RuntimeInstitutionAsset::can_spend(&account,A::OffchainFeeSweepExecute),name==RESERVED_NAME_FEE);
        }
        let account = AccountId::new([73;32]);
        publicentity::AccountRegisteredCid::<Runtime>::insert(&account,publicentity::RegisteredInstitution {cid_number:cid,account_name:RESERVED_NAME_FEE.to_vec().try_into().unwrap()});
        assert!(!RuntimeInstitutionAsset::can_spend(&account,A::MultisigTransferExecute));
        assert!(RuntimeInstitutionAsset::can_spend(&account,A::OffchainFeeSweepExecute));
        let stake=AccountId::new(primitives::cid::country::country_ch::COUNTRY_CH[0].stake_account);
        assert!(!RuntimeInstitutionAsset::can_spend(&stake,A::MultisigTransferExecute));
        assert!(!RuntimeInstitutionAsset::can_spend(&stake,A::OffchainFeeSweepExecute));
    });
}

#[test]
fn every_real_institution_can_configure_sweep_without_receiving_new_role_permissions() {
    use entitybase::{InstitutionCapabilityPolicy,RolePermissionOperation as Op};
    new_test_ext().execute_with(|| {
        let before=sp_io::storage::root(sp_runtime::StateVersion::V1);
        let action=entitybase::BusinessActionId {module_tag:b"multisig".to_vec(),action_code:2};
        let cids=publicentity::Institutions::<Runtime>::iter_keys().map(|cid|cid.to_vec()).chain(privateentity::Institutions::<Runtime>::iter_keys().map(|cid|cid.to_vec())).collect::<Vec<_>>();
        assert!(!cids.is_empty());
        for cid in cids {for op in [Op::Propose,Op::Vote] {assert!(RuntimeInstitutionCapabilityPolicy::allows(&cid,&action,op),"{}",String::from_utf8_lossy(&cid));}}
        assert!(!RuntimeInstitutionCapabilityPolicy::allows(b"not-an-institution",&action,Op::Propose));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1),before);
    });
}
