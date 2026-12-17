//! 治理执行和投票回调 / Governance execution and vote callbacks

use super::*;

#[test]
fn legacy_institution_configuration_proposals_cannot_execute() {
    use codec::Encode as _;
    use engingcore::{InternalVoteResultCallback, ProposalExecutionOutcome};
    use entitybase::{InstitutionGovernanceAction, InstitutionGovernanceProposal, InstitutionRoleMutation};

    new_test_ext().execute_with(|| {
        let cid = real_cid_number("retired-institution-configuration", "SFLP", "0");
        let action = InstitutionGovernanceProposal {
            institution_code: *b"SFLP",
            cid_number: cid,
            action: InstitutionGovernanceAction {
                role_mutations: vec![InstitutionRoleMutation::Delete { role_code: b"R_OLD".to_vec() }],
                assignment_changes: vec![],
                legal_representative_change: None,
            },
        };
        let legacy_policy = entitybase::InstitutionPolicyAction {
            permission_changes: vec![],
            threshold: Some(2),
        };
        let tags = [publicentity::MODULE_TAG, privateentity::MODULE_TAG];
        for tag in tags {
            for (index, payload) in [(3, action.encode()), (5, legacy_policy.encode())] {
                let id = 100 + u128::from(index);
                let mut data = tag.to_vec();
                data.push(index);
                data.extend(payload);
                let data: frame_support::BoundedVec<u8, <Runtime as engingcore::Config>::MaxProposalDataLen> =
                    data.try_into().unwrap();
                engingcore::ProposalData::<Runtime>::insert(id, &data);
                engingcore::CallbackExecutionScopes::<Runtime>::insert(id, ());
                let outcome = if tag == publicentity::MODULE_TAG {
                    publicentity::InternalVoteExecutor::<Runtime>::on_internal_vote_finalized(id, true)
                } else {
                    privateentity::InternalVoteExecutor::<Runtime>::on_internal_vote_finalized(id, true)
                };
                engingcore::CallbackExecutionScopes::<Runtime>::remove(id);
                assert_eq!(outcome.unwrap(), ProposalExecutionOutcome::FatalFailed);
                assert_eq!(engingcore::ProposalData::<Runtime>::get(id), Some(data));
            }
        }
    });
}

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
            proposer_role_code: entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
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
            entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
        );
        let nrc_institution_account = AccountId::new(COUNTRY_CB[0].main_account);
        let nrc_account = AccountId::new(COUNTRY_CB[0].main_account);
        let nrc_pay_account = AccountId::new(COUNTRY_CB[0].pay_account);
        let initial_balance: Balance = 1_000;
        let destroy_amount: Balance = 100;

        let _ = Balances::deposit_creating(&nrc_account, initial_balance);
        let _ = Balances::deposit_creating(&nrc_pay_account, initial_balance);
        let fee_before = Balances::free_balance(&nrc_pay_account);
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
            entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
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
                    entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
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
        let execution_fee = genesis::core_const::calculate_onchain_fee(destroy_amount);
        let nrc_fee_share =
            execution_fee * Balance::from(genesis::core_const::ONCHAIN_FEE_NRC_PERCENT) / 100;
        // 测试块没有可识别作者，安全基金账户也未在空测试创世中激活；对应份额按 / There is no identifiable author in the test block, and the safety fund account has not been activated in the empty test creation; the corresponding share is according to
        // 生产分账规则销毁。NRC 份额回到 NRC 自己的公民付账户，不改变总发行量。 / Production division rules and destruction. The NRC share returns to the NRC's own Citizen Pay account without changing the total circulation.
        assert_eq!(
            Balances::total_issuance(),
            issuance_before - destroy_amount - (execution_fee - nrc_fee_share),
        );
        assert_eq!(
            Balances::free_balance(&nrc_pay_account),
            fee_before - execution_fee + nrc_fee_share,
        );
    });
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
            actor_role_code: entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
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

#[test]
fn nrc_member_authorization_requires_current_person_binding_and_assignment() {
    new_test_ext().execute_with(|| {
        let nrc = &COUNTRY_CB[0];
        let cid = test_cid_number(nrc.cid_number.as_bytes());
        let wallet = AccountId::new(fixture_seat_wallets(nrc.cid_number)[0]);
        let outsider = AccountId::new([101; 32]);
        let role = entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER;
        assert!(!is_nrc_member(&wallet));
        fixture_public_role_people(&cid, role, &[wallet.clone()]);
        assert!(is_nrc_member(&wallet));
        assert!(!is_nrc_member(&outsider));
        identity::CidByAccountId::<Runtime>::remove(&wallet);
        assert!(!is_nrc_member(&wallet));
    });
}

#[test]
fn genesis_and_operation_announce_different_finality_rules() {
    use frame_support::traits::Hooks;
    use genesis::core_const::FinalityRule;
    use sp_consensus_grandpa::AuthorityId;
    use sp_core::ed25519;
    new_test_ext().execute_with(|| {
        for (index, institution) in COUNTRY_CB.iter().enumerate() {
            let key = ed25519::Pair::from_seed(&[(index + 1) as u8; 32]).public().0;
            let cid = test_cid_number(institution.cid_number.as_bytes());
            ::manage::CurrentGrandpaKeys::<Runtime>::insert(&cid, key);
            ::manage::GrandpaKeyOwnerByKey::<Runtime>::insert(key, &cid);
        }
        let first = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let first_key = ::manage::CurrentGrandpaKeys::<Runtime>::get(&first).unwrap();
        let original: pallet_grandpa::BoundedAuthorityList<<Runtime as pallet_grandpa::Config>::MaxAuthorities> =
            vec![(AuthorityId::from(ed25519::Public::from_raw(first_key)), 1)].try_into().unwrap();
        pallet_grandpa::Authorities::<Runtime>::put(original);
        System::set_block_number(10);
        crate::configs::apply_finality_transition(false);
        assert_eq!(FinalityRule::announced(&System::digest()), Ok(Some(FinalityRule::Single)));
        assert_eq!(crate::Grandpa::grandpa_authorities().len(), 1);
        crate::Grandpa::on_finalize(10);
        assert_eq!(crate::Grandpa::grandpa_authorities().len(), 44);
        let old_id = crate::Grandpa::current_set_id();
        System::initialize(&11, &Default::default(), &Default::default());
        crate::configs::apply_finality_transition(true);
        assert_eq!(FinalityRule::announced(&System::digest()), Ok(Some(FinalityRule::Operation)));
        assert_eq!(crate::Genesis::phase(), genesis::chain::ChainPhase::Operation);
        assert!(!crate::Genesis::developer_upgrade_enabled());
        assert_eq!(crate::Grandpa::current_set_id(), old_id + 1);
        crate::Grandpa::on_finalize(11);
        assert_eq!(crate::Grandpa::grandpa_authorities().len(), 44);
    });
}

#[cfg(feature = "std")]
#[test]
#[ignore = "requires two locally built Wasm candidates and isolated finalized state"]
fn candidate_wasm_switches_genesis_and_operation_rules() {
    use codec::DecodeAll;
    use genesis::core_const::FinalityRule;
    use sp_core::traits::{CallContext, CodeExecutor, RuntimeCode, WrappedRuntimeCode};
    use sp_runtime::traits::Header as _;
    use std::path::PathBuf;

    let stage = PathBuf::from(std::env::var_os("CITIZENCHAIN_TEST_FINALITY_WASM").unwrap());
    let file = PathBuf::from(std::env::var_os("CITIZENCHAIN_TEST_REGISTRAR_SNAPSHOT").unwrap());
    let document: serde_json::Value = serde_json::from_reader(std::fs::File::open(&file).unwrap()).unwrap();
    let parent: serde_json::Value = serde_json::from_reader(
        std::fs::File::open(file.with_file_name("header.json")).unwrap(),
    ).unwrap();
    let mut parent: crate::Header = serde_json::from_value(
        parent.get("header").unwrap_or(&parent["block"]["header"]).clone(),
    ).unwrap();
    let decode = |data: &str| hex::decode(data.trim_start_matches("0x")).unwrap();
    let storage = sp_runtime::Storage {
        top: document["genesis"]["raw"]["top"].as_object().unwrap().iter()
            .map(|(key, value)| (decode(key), decode(value.as_str().unwrap()))).collect(),
        ..Default::default()
    };
    let prior = storage.top[b":code".as_slice()].clone();
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::builder().build();
    let state_version = sc_chain_spec::resolve_state_version_from_wasm::<_, sp_runtime::traits::BlakeTwo256>(
        &storage, &executor,
    ).unwrap();
    let mut ext = sp_io::TestExternalities::new_with_code_and_state(&prior, storage, state_version);
    assert_eq!(ext.backend.root(), parent.state_root());

    let (sr, _) = sr25519::Pair::generate();
    let pq_seed = [0x5c; 32];
    for (file, rule, spec, format) in [
        ("genesis.wasm", FinalityRule::Single, 14, 13),
        ("operation.wasm", FinalityRule::Operation, 15, 14),
    ] {
        let candidate = std::fs::read(stage.join(file)).unwrap();
        ext.execute_with(|| sp_io::storage::set(b":code", &candidate));
        let wrapped = WrappedRuntimeCode(candidate.as_slice().into());
        let code = RuntimeCode {
            code_fetcher: &wrapped,
            heap_pages: None,
            hash: sp_io::hashing::blake2_256(&candidate).to_vec(),
        };
        let mut digest = sp_runtime::Digest::default();
        digest.push(sp_runtime::DigestItem::PreRuntime(sp_consensus_pow::POW_ENGINE_ID, sr.public().encode()));
        let next = crate::Header::new(parent.number() + 1, Default::default(), Default::default(), parent.hash(), digest);
        let call = |ext: &mut sp_io::TestExternalities, name: &str, data: &[u8]| {
            let (result, _) = executor.call(&mut ext.ext(), &code, name, data, CallContext::Onchain { import: true });
            result.unwrap_or_else(|error| panic!("{name} failed: {error}"))
        };
        call(&mut ext, "Core_initialize_block", &next.encode());
        let timestamp = ext.execute_with(|| crate::Timestamp::get() + 6_000);
        let inherent = UncheckedExtrinsic::from(generic::UncheckedExtrinsic::new_bare(
            RuntimeCall::Timestamp(pallet_timestamp::Call::set { now: timestamp }),
        ));
        let apply = |ext: &mut sp_io::TestExternalities, raw: &[u8]| {
            let output = call(ext, "BlockBuilder_apply_extrinsic", raw);
            let result = sp_runtime::ApplyExtrinsicResult::decode_all(&mut output.as_slice()).unwrap();
            assert!(matches!(result, Ok(Ok(_))), "{result:?}");
        };
        apply(&mut ext, &inherent.encode());
        let encoded = ext.execute_with(|| {
            let call = RuntimeCall::System(frame_system::Call::remark { remark: b"isolated finality".to_vec() });
            let who = if rule == FinalityRule::Single {
                AccountId::new(sr.public().0)
            } else {
                AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&pq_seed)))
            };
            assert_ok!(Balances::force_set_balance(RuntimeOrigin::root(), who.clone().into(), 1_000_000_000));
            let nonce = System::account_nonce(&who);
            let genesis = System::block_hash(0);
            if rule == FinalityRule::Single {
                crate::Transaction::build_signed_extrinsic_with_pair(call, genesis, nonce, spec, format, &sr).encode()
            } else {
                let material = crate::Transaction::build_signing_material_from_call(call, genesis, nonce, spec, format);
                crate::extrinsic::sign_transaction(
                    &pq_seed, &material.payload, false, &material.tx_ext.encode(), &material.call.encode(),
                ).unwrap()
            }
        });
        apply(&mut ext, &encoded);
        let upgraded = call(&mut ext, "BlockBuilder_finalize_block", &[]);
        parent = crate::Header::decode_all(&mut upgraded.as_slice()).unwrap();
        assert_eq!(FinalityRule::announced(parent.digest()), Ok(Some(rule)));
        ext.execute_with(|| {
            assert_eq!(crate::Grandpa::grandpa_authorities().len(), 44);
            assert_eq!(crate::Genesis::phase() == genesis::chain::ChainPhase::Operation, rule == FinalityRule::Operation);
        });
        println!("completed isolated block {} with {rule:?}, root={:#x}", parent.number(), parent.state_root());
    }
}
