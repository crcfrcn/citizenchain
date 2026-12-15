//! Runtime 元数据、模块索引和公开调用约定。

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
            (23, "CitizenPay"),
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
            (35, "Revive"),
            (36, "Mldsa"),
            (37, "PoolAssets"),
        ]
    );

    let metadata = Runtime::metadata_ir();
    for (_, name) in crate::migrations::history::renamed_pallets() {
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
fn personal_metadata_exposes_eight_ordered_calls() {
    use scale_info::{TypeDef, TypeInfo};

    let TypeDef::Variant(calls) = personal::Call::<Runtime>::type_info().type_def else {
        panic!("个人多签调用必须是枚举");
    };
    let actual: Vec<_> = calls.variants.iter().map(|call| (call.index, call.name)).collect();
    assert_eq!(actual, [
        (0, "create"),
        (1, "change_members"),
        (2, "transfer"),
        (3, "close"),
        (4, "confirm"),
        (5, "finalize_expired"),
        (6, "retry_execution"),
        (7, "cancel_execution"),
    ]);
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
    for (call, private) in [
        (publicentity::Call::<Runtime>::type_info(), false),
        (privateentity::Call::<Runtime>::type_info(), true),
    ] {
        let TypeDef::Variant(def) = call.type_def else {
            panic!("机构调用必须是枚举")
        };
        let mut indices: Vec<_> = def.variants.iter().map(|variant| variant.index).collect();
        indices.sort_unstable();
        let mut expected = vec![1, 6, 7, 8, 9, 12, 13, 14];
        if private {
            expected.push(15);
            let joint = def.variants.iter().find(|item| item.index == 15).unwrap();
            assert_eq!(joint.name, "appoint_institution_with_approvals");
            assert_eq!(joint.fields.last().unwrap().name, Some("approvals"));
        }
        assert_eq!(indices, expected);
        assert_eq!(def.variants.iter().find(|item| item.index == 13).unwrap().name, "appoint_institution");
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
        let configuration = def
            .variants
            .iter()
            .find(|variant| variant.index == 14)
            .unwrap();
        assert_eq!(configuration.name, "configure_institution");
        assert_eq!(
            configuration.fields.iter().map(|field| field.name.unwrap()).collect::<Vec<_>>(),
            ["cid_number", "role_code", "request", "approvals"]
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
