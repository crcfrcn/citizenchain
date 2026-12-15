//! 机构治理、注册局授权、任职和投票执行。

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

#[test]
fn jointly_appointed_account_administrators_pay_without_governance_thresholds() {
    use entitybase::{
        business_action::*, InstitutionCapabilityPolicy, RolePermissionOperation as Op,
    };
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
        use sp_core::{sr25519, Pair as _};
        use entitybase::institution_governance::{
            configuration_message, ConfigurationRequest, ConfigurationSigner, InstitutionConfiguration,
            RoleApproval,
        };
        use primitives::institution_constraints::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
        let keys = (31..34).map(|n| sr25519::Pair::from_seed(&[n; 32])).collect::<Vec<_>>();
        let wallets = keys.iter().map(|key| AccountId::new(key.public().0)).collect::<Vec<_>>();
        let people = wallets.iter().map(fixture_candidate).collect::<Vec<_>>();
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
            ("Treasury", MODULE_PRIVATE_MANAGE, ACTION_INSTITUTION_CLOSE),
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
            primitives::account_derive::RESERVED_NAME_PAY,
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
            assert!(!RuntimeInstitutionCapabilityPolicy::allows(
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
        privateentity::Institutions::<Runtime>::mutate(&cid, |info| {
            info.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                family_name: b"Test".to_vec().try_into().unwrap(),
                given_name: b"Representative".to_vec().try_into().unwrap(),
                person_cid: people[0].clone(),
            });
        });
        let fourth_admin = sr25519::Pair::from_seed(&[34; 32]);
        let fourth_admin_cid = fixture_candidate(&AccountId::new(fourth_admin.public().0));
        let administrators = people.iter().cloned().chain([fourth_admin_cid]).collect::<Vec<_>>();
        for (role, occupants) in [(LR, people[0..1].to_vec()), (ADMIN, administrators)] {
            let code = privateentity::RoleCodeOf::try_from(role.to_vec()).unwrap();
            let rows: privateentity::institution::role::RoleAssignmentsOf<Runtime> = occupants.into_iter()
                .map(|person_cid| entitybase::InstitutionAssignment {
                    cid_number: cid.clone(), person_cid, role_code: code.clone(),
                    term_start: 0, term_end: 0, assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    assignment_source: entitybase::InstitutionAssignmentSource::NominationAppointment,
                    assignment_source_ref: vec![1].try_into().unwrap(),
                }).collect::<Vec<_>>().try_into().unwrap();
            privateentity::InstitutionRoleAssignments::<Runtime>::insert(&cid, code, rows);
        }
        // 钱包往返验证始终使用本测试内的合成身份和独立状态。 / Wallet round trip uses only synthetic identities and isolated state.
        let wallet_exchange = std::env::var_os("INSTITUTION_CONFIGURATION_WALLET_TEST");
        if wallet_exchange.is_some() {
            let genesis = hex::decode("18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd").unwrap();
            frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::from_slice(&genesis));
        }
        let request = |policy| ConfigurationRequest {
            change: InstitutionConfiguration {
                role_mutations: vec![entitybase::InstitutionRoleMutation::Configure {
                    role_code: treasury.to_vec(), term_required: false, seats: 4,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                }],
                assignment_changes: vec![],
                policy,
            },
            expected: PrivateEntity::configuration_state(&cid).unwrap().hash,
            expires_at: 2_000_000_000,
        };
        // 配置签名按岗位和人员计数；另外两名管理员在任但本次不签。
        // Count approvals by role and person; two other active administrators do not sign.
        let approval_roles = [(LR, 0), (ADMIN, 0), (ADMIN, 1)];
        let synthetic_approvals = |request: &ConfigurationRequest| {
            approval_roles.into_iter().map(|(role, index)| {
                let signer = ConfigurationSigner { role: role.to_vec(), person: people[index].to_vec() };
                let digest = configuration_message(&System::block_hash(0), &cid, request, &signer);
                RoleApproval {
                    role: role.to_vec(), signer: wallets[index].clone(), signature: keys[index].sign(&digest).0.to_vec(),
                }
            }).collect::<Vec<_>>()
        };
        let run = |request: ConfigurationRequest, approvals| {
            PrivateEntity::configure_institution(
                RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), LR.to_vec().try_into().unwrap(),
                request, approvals,
            )
        };
        let action = entitybase::InstitutionPolicyAction {
            permission_changes: vec![entitybase::RolePermissionChange {
                role_code: treasury.to_vec(), permissions: specifications(MODULE_PRIVATE_MANAGE, ACTION_INSTITUTION_CLOSE),
            }],
            threshold: Some(3),
        };
        let review = request(Some(action.clone()));
        let configuration = PrivateEntity::configuration_state(&cid).unwrap();
        assert_eq!(configuration.signers.len(), 5);
        assert_eq!(entitybase::institution_governance::configuration_threshold(&configuration.signers), Some(3));
        assert_noop!(
            run(review.clone(), synthetic_approvals(&review)[..2].to_vec()),
            privateentity::Error::<Runtime>::PermissionDenied
        );
        let policy = RuntimeCall::PrivateEntity(privateentity::Call::configure_institution {
            cid_number: cid.clone(), request: review.clone(), role_code: LR.to_vec().try_into().unwrap(), approvals: vec![],
        });
        assert_eq!(&codec::Encode::encode(&policy)[..2], &[31, 14]);
        let wrong_role = RuntimeCall::PrivateEntity(privateentity::Call::configure_institution {
            cid_number: cid.clone(), request: review.clone(), role_code: gov.clone(), approvals: vec![],
        });
        assert_eq!(
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(&wallets[0], &wrong_role),
            primitives::fee_policy::FeeRoute::Reject
        );
        assert_eq!(
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(&wallets[0], &policy),
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
                timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: fee.clone()
            }
        );
        let mut invalid_policy = action;
        invalid_policy.threshold = Some(0);
        let invalid = request(Some(invalid_policy));
        let invalid_approvals = synthetic_approvals(&invalid);
        assert!(run(invalid, invalid_approvals).is_err());
        assert_eq!(privateentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid), Some(2));
        assert_eq!(privateentity::InstitutionRoles::<Runtime>::get(&cid, &treasury).unwrap().seats, 3);
        let mut approvals = synthetic_approvals(&review);
        if let Some(exchange) = wallet_exchange {
            let exchange = std::path::PathBuf::from(exchange);
            let requests = approval_roles.into_iter().map(|(role, index)| {
                let signer = ConfigurationSigner { role: role.to_vec(), person: people[index].to_vec() };
                let payload = codec::Encode::encode(&(System::block_hash(0), cid.as_slice(), &review, signer));
                serde_json::json!({
                    "account": hex::encode(AsRef::<[u8]>::as_ref(&wallets[index])),
                    "roleCode": core::str::from_utf8(role).unwrap(),
                    "payload": hex::encode(payload)
                })
            }).collect::<Vec<_>>();
            let vector = serde_json::json!({ "requests": requests });
            if !exchange.exists() {
                std::fs::write(&exchange, serde_json::to_vec(&vector).unwrap()).unwrap();
            } else {
                let response: serde_json::Value = serde_json::from_slice(&std::fs::read(&exchange).unwrap()).unwrap();
                assert_eq!(response["requests"], vector["requests"]);
                let signatures = response["signatures"].as_array().unwrap();
                assert_eq!(signatures.len(), approvals.len());
                for (proof, signature) in approvals.iter_mut().zip(signatures) {
                    proof.signature = hex::decode(signature.as_str().unwrap()).unwrap();
                }
                eprintln!("机构配置使用钱包测试进程返回的三份逐岗签名");
            }
        }
        assert_ok!(run(review, approvals));
        assert_eq!(privateentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid), Some(3));
        assert_eq!(privateentity::InstitutionRoles::<Runtime>::get(&cid, &treasury).unwrap().seats, 4);
        assert!(System::events().iter().any(|event| matches!(
            &event.event,
            RuntimeEvent::PrivateEntity(privateentity::Event::InstitutionConfigured { cid_number, .. })
                if cid_number == &cid
        )));

        use entitybase::payment::{InstitutionPayment, InstitutionPaymentKind};
        let administrator_role: privateentity::RoleCodeOf =
            primitives::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR.to_vec().try_into().unwrap();
        let mut appointment = request(None);
        appointment.change.role_mutations.clear();
        appointment.change.assignment_changes = vec![entitybase::InstitutionRoleAssignmentChange {
            role_code: administrator_role.to_vec(),
            assignments: people.iter().map(|person_cid| entitybase::InstitutionAssignmentTarget {
                person_cid: person_cid.to_vec(), term_start: 0, term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                assignment_source_ref: vec![1], assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            }).collect(),
        }];
        let approvals = synthetic_approvals(&appointment);
        assert_ok!(run(appointment, approvals));
        let destination = AccountId::new([99; 32]);
        let old_next = VotingEngine::next_proposal_id();
        assert_noop!(Multisig::propose_transfer(
            RuntimeOrigin::signed(wallets[0].clone()), Some(cid.clone()), Some(treasury.clone()),
            main.clone(), destination.clone(), 500, Default::default(),
        ), multisig::Error::<Runtime>::UnauthorizedAdmin);
        let payment = InstitutionPayment { kind: InstitutionPaymentKind::Native, institution: cid.clone(),
            source: main.clone(), recipient: destination.clone(), amount: 500, remark: Default::default() };
        assert_ok!(Multisig::start_payment(RuntimeOrigin::signed(wallets[0].clone()), payment.clone()));
        assert_eq!(VotingEngine::next_proposal_id(), old_next);
        assert_eq!(Balances::free_balance(&main), 10_000);
        let id = multisig::NextPaymentId::<Runtime>::get().unwrap() - 1;
        assert_ok!(Multisig::sign_payment(RuntimeOrigin::signed(wallets[1].clone()), id, payment));
        assert_eq!(Balances::free_balance(&main), 9_490);
        assert_eq!(Balances::free_balance(&destination), 500);
        assert_eq!(Balances::free_balance(&fee), 1_000);

        let name: privateentity::AccountNameOf<Runtime> = b"close through payment".to_vec().try_into().unwrap();
        let (closing, _) = PrivateEntity::derive_institution_account(&cid, &name).unwrap();
        privateentity::InstitutionAccounts::<Runtime>::insert(&cid, &name, privateentity::InstitutionAccountInfo {
            account_id: closing.clone(), initial_balance: 0, created_at: 1,
        });
        privateentity::AccountRegisteredCid::<Runtime>::insert(&closing, privateentity::RegisteredInstitution {
            cid_number: cid.clone(), account_name: name.clone(),
        });
        let _ = Balances::deposit_creating(&closing, 700);
        let payment = InstitutionPayment { kind: InstitutionPaymentKind::CloseAccount, institution: cid.clone(),
            source: closing.clone(), recipient: destination.clone(), amount: 700, remark: Default::default() };
        assert_ok!(Multisig::start_payment(RuntimeOrigin::signed(wallets[0].clone()), payment.clone()));
        let id = multisig::NextPaymentId::<Runtime>::get().unwrap() - 1;
        assert!(privateentity::InstitutionAccounts::<Runtime>::contains_key(&cid, &name));
        assert_eq!(Balances::free_balance(&closing), 700);
        assert_ok!(Multisig::sign_payment(RuntimeOrigin::signed(wallets[1].clone()), id, payment));
        assert!(!privateentity::InstitutionAccounts::<Runtime>::contains_key(&cid, &name));
        assert!(!privateentity::AccountRegisteredCid::<Runtime>::contains_key(&closing));
        assert!(citizenpay::RetiredInstitutionPayers::<Runtime>::contains_key(&closing));
        assert_eq!(Balances::free_balance(&destination), 1_200);

        let invalid = entitybase::InstitutionPolicyAction {
            permission_changes: vec![entitybase::RolePermissionChange {
                role_code: treasury.to_vec(),
                permissions: specifications(MODULE_RUNTIME_UPGRADE, 0),
            }],
            threshold: None,
        };
        let invalid = request(Some(invalid));
        let invalid_approvals = synthetic_approvals(&invalid);
        assert_noop!(
            run(invalid, invalid_approvals),
            privateentity::Error::<Runtime>::InstitutionCapabilityDenied
        );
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
        let commissioner = primitives::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER;
        fixture_public_role_people(
            &nrc,
            primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER,
            &[wallet.clone()],
        );
        fixture_public_role_people(&frg, commissioner, &[wallet.clone()]);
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
fn fsc_genesis_offices_cannot_authorize_safety_fund_payments() {
    use entitybase::{
        BusinessActionId, InstitutionRoleAuthorizationQuery, RolePermissionOperation, RoleSubject,
    };
    use primitives::account_derive::AccountKind;
    use primitives::cid::code::{institution_code_from_cid_number, FSC};
    use primitives::cid::country::{
        citizenchain::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER, country_zf::COUNTRY_ZF,
    };
    use primitives::institution_asset::{InstitutionAsset, InstitutionAssetAction};
    use primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE;
    use primitives::roles::ROLE_CODE_BUREAU_DIRECTOR;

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
        for role in [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_BUREAU_DIRECTOR] {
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
        for role in [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_BUREAU_DIRECTOR] {
            let subject = RoleSubject {
                cid_number: fsc.cid_number.as_bytes().to_vec(),
                role_code: role.to_vec(),
            };
            assert!(!PublicEntity::is_authorized(
                &chengwei,
                &subject,
                &action,
                RolePermissionOperation::Propose
            ));
            assert!(!PublicEntity::is_authorized(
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
    use primitives::account_derive::{RESERVED_NAME_PAY, RESERVED_NAME_MAIN};

    new_test_ext().execute_with(|| {
        let cid = test_cid_number(b"NX013-CREGN-937676656-2026");
        let main = RuntimeInstitutionQuery::lookup_institution_account(&cid, RESERVED_NAME_MAIN)
            .expect("city registry genesis main account");
        let fee = RuntimeInstitutionQuery::lookup_institution_account(&cid, RESERVED_NAME_PAY)
            .expect("city registry genesis Citizen Pay account");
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
            multisig::Error::<Runtime>::UnauthorizedAdmin
        );

        identity::CityRegistryProgress::<Runtime>::mutate(&cid, |progress| {
            progress.registered = 1_001;
            progress.rank = Some(1);
        });
        assert!(RuntimeInstitutionAsset::can_spend(&main, action));
    });
}

/// 参众两院按实际任职名单人数校验法定区间。
#[test]
fn national_member_body_first_composition_and_permanent_range_are_enforced() {
    check_legislative_assignment_range(*b"NSN\0", 105, 120, 155);
    check_legislative_assignment_range(*b"NRP\0", 305, 330, 355);
}

fn check_legislative_assignment_range(code: [u8; 4], min: u32, interior: u32, max: u32) {
    new_test_ext().execute_with(|| {
        let spec = primitives::roles::member_composition_specs()
            .into_iter()
            .find(|spec| spec.institution.code == code)
            .expect("legislative body must be in the shared catalogue");
        assert_eq!((spec.min_members, spec.max_members), (min, max));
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
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid_number, &member_role_code)
                .len() as u32,
            spec.min_members
        );
        for count in [interior, max] {
            assert_ok!(publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                members(count),
            )));
            assert_eq!(
                publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid_number, &member_role_code)
                    .len() as u32,
                count
            );
        }
        let over_capacity = result(members(spec.max_members + 1));
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(over_capacity),
            publicentity::Error::<Runtime>::RequiredMemberCountOutOfRange
        );
        assert_eq!(
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid_number, &member_role_code)
                .len() as u32,
            spec.max_members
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
        fixture_public_role_people(
            &cid,
            primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE,
            &[representative_account_id],
        );
        publicentity::Institutions::<Runtime>::mutate(&cid, |info| {
            info.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                family_name: "法定".as_bytes().to_vec().try_into().unwrap(),
                given_name: "代表人".as_bytes().to_vec().try_into().unwrap(),
                person_cid: person_cid.clone(),
            });
        });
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
            publicentity::Error::<Runtime>::RegistrationRoleChangeDenied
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
            publicentity::Error::<Runtime>::RegistrationRoleChangeDenied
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
fn creg_commissioner_business_uses_effective_appointment_and_local_scope() {
    use address::AddressUpdateAuthority;
    use entitybase::{business_action::*, RegistryAuthority};
    use identity::CitizenIdentityAuthority;
    use primitives::institution_constraints::ROLE_CODE_CITY_REGISTRY_COMMISSIONER;
    new_test_ext().execute_with(|| {
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        let (_, registrar, federal, federal_role) = setup_frg_citizen_identity_admin();
        publicentity::InstitutionRolePermissions::<Runtime>::remove(&federal, &federal_role);
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&city, &federal);
        let officer = AccountId::new([61; 32]);
        let person_cid = fixture_candidate(&officer);
        let role: publicentity::RoleCodeOf = ROLE_CODE_CITY_REGISTRY_COMMISSIONER.to_vec().try_into().unwrap();
        let scope = |p, c, level, action| RuntimeCitizenIdentityAuthority::can_manage_voting_identity(
            &officer, &city, &role, p, c, level, action);
        assert!(!scope(b"NX", b"013", identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY));
        let appointment = entitybase::InstitutionRoleRegistration {
            assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: role.to_vec(),
                assignments: vec![entitybase::InstitutionAssignmentTarget {
                    person_cid: person_cid.to_vec(), term_start: 1, term_end: u32::MAX,
                    assignment_source: entitybase::InstitutionAssignmentSource::Registry,
                    assignment_source_ref: vec![], assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                }],
            }],
        };
        let state = PublicEntity::registration_state_hash(&city).unwrap();
        assert_noop!(PublicEntity::register_institution_roles(
            RuntimeOrigin::signed(registrar.clone()), city.clone(), appointment.clone(), federal.to_vec(),
            federal_role.to_vec(), state,
        ), publicentity::Error::<Runtime>::RegistrationRoleChangeDenied);

        use entitybase::institution_governance::{
            configuration_message, AppointmentRequest, ConfigurationRequest, ConfigurationSigner,
            InstitutionAppointment, InstitutionConfiguration, RoleApproval,
        };
        use primitives::institution_constraints::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
        use sp_core::Pair as _;
        let pairs: Vec<_> = (51..=54).map(|index| sp_core::sr25519::Pair::from_seed(&[index; 32])).collect();
        let wallets: Vec<_> = pairs.iter().map(|pair| AccountId::new(pair.public().0)).collect();
        let people: Vec<_> = wallets.iter().map(fixture_candidate).collect();
        fixture_public_role_people(&federal, LR, &wallets[..1]);
        fixture_public_role_people(&federal, ADMIN, &wallets);
        publicentity::Institutions::<Runtime>::mutate(&federal, |info| {
            info.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                family_name: b"Test".to_vec().try_into().unwrap(),
                given_name: b"Registrar".to_vec().try_into().unwrap(),
                person_cid: people[0].clone(),
            });
        });
        let representative = InstitutionAppointment::Representative(
            entitybase::InstitutionLegalRepresentativeChange::Set {
                person_cid: people[0].to_vec(), family_name: b"Test".to_vec(), given_name: b"Registrar".to_vec(),
            },
        );
        let expected = PublicEntity::appointment_state_hash(&city, &representative).unwrap();
        assert_noop!(PublicEntity::appoint_institution(
            RuntimeOrigin::signed(registrar.clone()), city.clone(), federal.clone(), federal_role.clone(),
            AppointmentRequest { change: representative.clone(), expected, expires_at: u64::MAX }, vec![],
        ), publicentity::Error::<Runtime>::RegistryAuthorityDenied);
        use entitybase::institution_governance::{appointment_review_hash, appointment_message};
        let admin_role = publicentity::RoleCodeOf::try_from(ADMIN.to_vec()).unwrap();
        let submit_assignment = |change| {
            let signers = PublicEntity::appointment_signers(&wallets[0], &city, &federal, &admin_role, &change).unwrap();
            let expected = appointment_review_hash(PublicEntity::appointment_state_hash(&city, &change).unwrap(), &federal, &signers);
            let request = AppointmentRequest { change, expected, expires_at: u64::MAX };
            let approvals = pairs.iter().enumerate().map(|(index, pair)| RoleApproval {
                role: ADMIN.to_vec(), signer: wallets[index].clone(),
                signature: pair.sign(&appointment_message(&System::block_hash(0), &city, &request, ADMIN, &people[index])).0.to_vec(),
            }).collect();
            PublicEntity::appoint_institution(
                RuntimeOrigin::signed(wallets[0].clone()), city.clone(), federal.clone(), admin_role.clone(),
                request, approvals,
            )
        };
        assert_ok!(submit_assignment(representative));
        for person in &people {
            assert_ok!(submit_assignment(InstitutionAppointment::Administrator { previous: None, person: Some(person.to_vec()) }));
        }
        let request = ConfigurationRequest {
            change: InstitutionConfiguration { role_mutations: vec![], assignment_changes: appointment.assignment_changes, policy:None },
            expected: PublicEntity::configuration_state(&city).unwrap().hash, expires_at: u64::MAX,
        };
        let approvals = [(0, LR), (0, ADMIN), (1, ADMIN)].into_iter().map(|(index, role)| {
            let identity = ConfigurationSigner { role: role.to_vec(), person: people[index].to_vec() };
            let message = configuration_message(&System::block_hash(0), &city, &request, &identity);
            RoleApproval { role: role.to_vec(), signer: wallets[index].clone(), signature: pairs[index].sign(&message).0.to_vec() }
        }).collect();
        assert_ok!(PublicEntity::configure_institution(
            RuntimeOrigin::signed(wallets[0].clone()), city.clone(), LR.to_vec().try_into().unwrap(), request, approvals,
        ));
        assert!(publicentity::InstitutionRolePermissions::<Runtime>::get(&city, &role).is_empty());
        for (level, action) in [
            (identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY),
            (identity::CitizenIdentityLevel::Candidate, ACTION_UPGRADE_CANDIDATE_IDENTITY),
            (identity::CitizenIdentityLevel::RealName, ACTION_REGISTER_REAL_NAME_IDENTITY),
        ] {
            assert!(scope(b"NX", b"013", level, action));
            assert!(!scope(b"NX", b"014", level, action));
        }
        for action in [ACTION_OCCUPY_CID, ACTION_REGISTRAR_REBIND_CID, ACTION_REVOKE_CID] {
            assert!(RuntimeCitizenIdentityAuthority::can_manage_anonymous_cid(&officer, &city, &role, action));
            assert!(!RuntimeCitizenIdentityAuthority::can_manage_anonymous_cid(&officer, &city, b"LR", action));
        }
        let target_checksum = primitives::cid::number::checksum_char_m1("NX013CLEG0000000012026", false);
        let target = format!("NX013-CLEG{target_checksum}-000000001-2026");
        assert!(RuntimeRegistryAuthority::can_register_institution_origin(&officer, &city, &role, target.as_bytes(), *b"CLEG"));
        let target_cid = test_cid_number(target.as_bytes());
        let mut target_record = PublicEntity::institution_of(&city).unwrap();
        target_record.institution_code = *b"CLEG";
        publicentity::Institutions::<Runtime>::insert(&target_cid, target_record);
        assert!(!RuntimeRegistryAuthority::can_appoint(&officer, &city, &role, &target_cid, *b"CLEG"));
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&target_cid, &federal);
        assert!(!RuntimeRegistryAuthority::can_appoint(&officer, &city, &role, &target_cid, *b"CLEG"));
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&target_cid, &city);
        assert!(RuntimeRegistryAuthority::can_appoint(&officer, &city, &role, &target_cid, *b"CLEG"));
        assert!(!RuntimeRegistryAuthority::can_register_institution_origin(&officer, &city, &role, &city, *b"CREG"));
        assert!(!RuntimeAddressAuthority::can_update_address(&officer, &city, &role, b"NX", b"013", ACTION_SET_ADDRESS));
        publicentity::InstitutionRoleAssignments::<Runtime>::mutate(&city, &role, |rows| rows[0].term_end = 1);
        assert!(!scope(b"NX", b"013", identity::CitizenIdentityLevel::Voting, ACTION_REGISTER_VOTING_IDENTITY));
    });
}

#[test]
fn runtime_fixed_system_administrator_is_read_only_for_existing_registries() {
    new_test_ext().execute_with(|| {
        use crate::apis::runtime_decl_for_institution_api::InstitutionApi;
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        let (_, _, federal, _) = setup_frg_citizen_identity_admin();
        for cid in [city.to_vec(), federal.to_vec()] {
            let role = <Runtime as InstitutionApi<Block>>::system_administrator(cid.clone()).unwrap();
            assert_eq!(role.cid_number, cid);
            assert_eq!(role.role_code, b"SYSTEM_ADINISTRATOR");
            assert_eq!(role.seats, crate::configs::MaxSnapshotVoters::get());
        }
        assert!(<Runtime as InstitutionApi<Block>>::system_administrator(b"unknown".to_vec()).is_none());
    });
}

#[test]
fn presidential_office_initializes_both_roles_and_requires_distinct_role_approvals() {
    use entitybase::institution_governance::{appointment_message, appointment_review_hash, AppointmentRequest, InstitutionAppointment, RoleApproval};
    use sp_core::Pair as _;
    use entitybase::InstitutionRoleQuery;
    use primitives::institution_constraints::{
        presidential_office_cid, ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT,
    };
    new_test_ext().execute_with(|| {
        let prs = test_cid_number(presidential_office_cid());
        let frg = test_cid_number(primitives::governance_skeleton::federal_registry_institution().cid_number.as_bytes());
        let cheng = test_cid_number(primitives::cid::country::citizenchain::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes());
        // Establish the known permanent CID in this isolated fixture before adding qualifications.
        let pair = sp_core::sr25519::Pair::from_seed(&[96; 32]);
        let wallet = AccountId::new(pair.public().0);
        if let Some(previous) = identity::AccountIdByCid::<Runtime>::get(&cheng) {
            identity::CidByAccountId::<Runtime>::remove(previous);
        }
        identity::AccountIdByCid::<Runtime>::insert(&cheng, &wallet);
        identity::CidByAccountId::<Runtime>::insert(&wallet, &cheng);
        identity::CidRegistry::<Runtime>::insert(&cheng, identity::CidRecord {
            registrar_cid_number: Default::default(), commitment: [0; 32],
            residence_province_code: Default::default(), residence_city_code: Default::default(),
            status: identity::CidRecordStatus::Active, registered_at: 1, revoked_at: None,
        });
        assert_eq!(Identity::person_account(&cheng), Some(wallet.clone()));
        assert_ok!(PublicEntity::initialize_presidential_office());
        assert!(PublicEntity::institution_of(&prs).unwrap().legal_representative.is_none());

        assert_eq!(fixture_candidate(&wallet), cheng);
        assert_ok!(PublicEntity::initialize_presidential_office());
        assert_ok!(PublicEntity::initialize_presidential_office());
        assert!(PublicEntity::is_active_assignment(&prs, &wallet, ROLE_CODE_LEGAL_REPRESENTATIVE));
        assert!(PublicEntity::is_active_assignment(&prs, &wallet, ROLE_CODE_PRESIDENT));

        let change = InstitutionAppointment::Representative(entitybase::InstitutionLegalRepresentativeChange::Set {
            family_name:b"Cheng".to_vec(), given_name:b"Wei".to_vec(), person_cid:cheng.to_vec(),
        });
        let lr = publicentity::RoleCodeOf::try_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()).unwrap();
        let reviewed = |change: &InstitutionAppointment| {
            let signers = PublicEntity::appointment_signers(&wallet, &frg, &prs, &lr, change).unwrap();
            appointment_review_hash(PublicEntity::appointment_state_hash(&frg, change).unwrap(), &prs, &signers)
        };
        let expected = reviewed(&change);
        let request = AppointmentRequest { change, expected, expires_at: u64::MAX };
        let proof = |role: &[u8]| RoleApproval {
            role: role.to_vec(), signer: wallet.clone(),
            signature: pair.sign(&appointment_message(&System::block_hash(0), &frg, &request, role, &cheng)).0.to_vec(),
        };
        let representative = proof(ROLE_CODE_LEGAL_REPRESENTATIVE);
        let president = proof(ROLE_CODE_PRESIDENT);
        let submit = |approvals| PublicEntity::appoint_institution(
            RuntimeOrigin::signed(wallet.clone()), frg.clone(), prs.clone(), lr.clone(), request.clone(), approvals,
        );
        assert_noop!(submit(vec![representative.clone()]), publicentity::Error::<Runtime>::PermissionDenied);
        assert_noop!(submit(vec![representative.clone(), representative.clone()]), publicentity::Error::<Runtime>::PermissionDenied);
        assert_ok!(submit(vec![representative.clone(), president.clone()]));
        assert!(PublicEntity::is_active_assignment(&frg, &wallet, ROLE_CODE_LEGAL_REPRESENTATIVE));
        assert_noop!(submit(vec![representative, president]), publicentity::Error::<Runtime>::StaleRegistrationState);
        let municipality = test_cid_number(b"NX013-CREGN-937676656-2026");
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&municipality, &frg);
        let administrator_change = InstitutionAppointment::Administrator { previous: None, person: Some(cheng.to_vec()) };
        assert!(PublicEntity::appointment_signers(&wallet, &municipality, &prs, &lr, &administrator_change).is_none());
        let city_code = "NX013CGOV0000000012026";
        let checksum = primitives::cid::number::checksum_char_m1(city_code, false);
        let government = test_cid_number(format!("NX013-CGOV{checksum}-000000001-2026").as_bytes());
        let mut record = publicentity::Institutions::<Runtime>::get(&municipality).unwrap();
        record.institution_code = *b"CGOV";
        publicentity::Institutions::<Runtime>::insert(&government, record);
        assert!(PublicEntity::appointment_signers(&wallet, &government, &prs, &lr, &administrator_change).is_none());
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&government, &municipality);
        assert!(PublicEntity::appointment_signers(&wallet, &government, &prs, &lr, &administrator_change).is_none());
        publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&government, &frg);
        assert_eq!(PublicEntity::appointment_signers(&wallet, &government, &prs, &lr, &administrator_change).unwrap().len(), 2);

        use entitybase::institution_governance::{CommissionerAppointment, GovernmentOfficeAction, GovernmentOfficeChange};
        let office = |role: &[u8]| InstitutionAppointment::GovernmentOffice {
            change: GovernmentOfficeChange {
                role: role.to_vec(), previous: None,
                member: Some(CommissionerAppointment { person: cheng.to_vec(), term_start: 0, term_end: 0 }),
            },
            action: GovernmentOfficeAction::Apply,
        };
        let federal_institution = |code| {
            let entry = primitives::cid::country::country_zf::COUNTRY_ZF.iter().find(|entry| {
                primitives::cid::code::institution_code_from_cid_number(entry.cid_number) == Some(code)
            }).unwrap();
            test_cid_number(entry.cid_number.as_bytes())
        };
        let bureau = federal_institution(*b"FIB\0");
        let minister = federal_institution(*b"MFA\0");
        assert!(PublicEntity::appointment_signers(&wallet, &minister, &prs, &lr, &office(b"SECRETARY")).is_none());
        assert!(PublicEntity::appointment_signers(&wallet, &bureau, &prs, &lr, &office(b"ACCOUNT_ADMINISTRATOR")).is_none());
        let office_change = office(primitives::roles::ROLE_CODE_BUREAU_DIRECTOR);
        let signers = PublicEntity::appointment_signers(&wallet, &bureau, &prs, &lr, &office_change).unwrap();
        let expected = appointment_review_hash(
            PublicEntity::appointment_state_hash(&bureau, &office_change).unwrap(), &prs, &signers,
        );
        let appointment = AppointmentRequest { change: office_change, expected, expires_at: u64::MAX };
        let approvals = [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT].map(|role| RoleApproval {
            role: role.to_vec(), signer: wallet.clone(),
            signature: pair.sign(&appointment_message(&System::block_hash(0), &bureau, &appointment, role, &cheng)).0.to_vec(),
        });
        let submit = |approvals| PublicEntity::appoint_institution(
            RuntimeOrigin::signed(wallet.clone()), bureau.clone(), prs.clone(), lr.clone(), appointment.clone(), approvals,
        );
        assert_noop!(submit(approvals[..1].to_vec()), publicentity::Error::<Runtime>::PermissionDenied);
        assert_ok!(submit(approvals.to_vec()));
        assert!(PublicEntity::is_active_assignment(&bureau, &wallet, primitives::roles::ROLE_CODE_BUREAU_DIRECTOR));

        let permission = entitybase::BusinessActionId {
            module_tag: entitybase::business_action::MODULE_CITIZENPAY.to_vec(),
            action_code: entitybase::business_action::ACTION_CITIZENPAY_ORGOUT,
        };
        let change = InstitutionAppointment::Government {
            role: ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(),
            members: None,
            permissions: Some(vec![entitybase::institution_governance::RolePermissionSpec {
                business_action_id: permission.clone(), operation: entitybase::RolePermissionOperation::Propose,
            }]),
        };
        assert!(PublicEntity::appointment_signers(&wallet, &frg, &prs, &lr, &change).is_none());
        let request = AppointmentRequest { change, expected: [0; 32], expires_at: u64::MAX };
        let proofs = [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT].into_iter().map(|role| RoleApproval {
            role: role.to_vec(), signer: wallet.clone(),
            signature: pair.sign(&appointment_message(&System::block_hash(0), &frg, &request, role, &cheng)).0.to_vec(),
        }).collect();
        assert_noop!(PublicEntity::appoint_institution(
            RuntimeOrigin::signed(wallet.clone()), frg.clone(), prs, lr, request, proofs,
        ), publicentity::Error::<Runtime>::RegistryAuthorityDenied);
        let role = entitybase::RoleSubject { cid_number: frg.to_vec(), role_code: ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec() };
        assert!(!<PublicEntity as entitybase::InstitutionRoleAuthorizationQuery<AccountId>>::is_authorized(
            &wallet, &role, &permission, entitybase::RolePermissionOperation::Propose,
        ));

    });
}


#[test]
fn protected_appointments_use_commissioner_jurisdiction() {
    use primitives::institution_constraints::{appointment_in_scope, ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_SYSTEM_ADMINISTRATOR};
    use primitives::governance_skeleton::federal_registry_institution;
    use primitives::roles::{registry_role_in_scope, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER};
    let frg = federal_registry_institution().cid_number.as_bytes();
    let city = b"NX013-CREGN-937676656-2026";
    assert!(registry_role_in_scope(frg, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER, city, *b"CREG"));
    assert!(!appointment_in_scope(frg, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER, city, *b"CREG"));
    assert!(!appointment_in_scope(frg, ROLE_CODE_SYSTEM_ADMINISTRATOR, city, *b"CREG"));
    assert!(!appointment_in_scope(city, ROLE_CODE_CITY_REGISTRY_COMMISSIONER, city, *b"CREG"));
    assert!(!appointment_in_scope(city, ROLE_CODE_CITY_REGISTRY_COMMISSIONER, frg, primitives::cid::code::FRG));
}
