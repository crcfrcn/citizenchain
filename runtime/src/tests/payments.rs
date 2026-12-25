//! 机构逐笔多签与公民付回归。 / Institution multisig and Citizen Pay tests.

use super::*;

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
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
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
            genesis::accounts::RESERVED_NAME_MAIN,
            genesis::accounts::RESERVED_NAME_PAY,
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
            let rows: privateentity::roles::RoleAssignmentsOf<Runtime> = occupants.into_iter()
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
        assert_eq!(::manage::approval::configuration_threshold(&configuration.signers), Some(3));
        assert_noop!(
            run(review.clone(), synthetic_approvals(&review)[..2].to_vec()),
            privateentity::Error::<Runtime>::PermissionDenied
        );
        let policy = RuntimeCall::PrivateEntity(privateentity::Call::configure_institution {
            cid_number: cid.clone(), request: review.clone(), role_code: LR.to_vec().try_into().unwrap(), approvals: vec![],
        });
        assert_eq!(&codec::Encode::encode(&policy)[..2], &[31, 3]);
        let wrong_role = RuntimeCall::PrivateEntity(privateentity::Call::configure_institution {
            cid_number: cid.clone(), request: review.clone(), role_code: gov.clone(), approvals: vec![],
        });
        assert_eq!(
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(&wallets[0], &wrong_role),
            genesis::core_const::FeeRoute::Reject
        );
        assert_eq!(
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(&wallets[0], &policy),
            genesis::core_const::FeeRoute::Onchain {
                fee_amount: genesis::core_const::calculate_onchain_fee(0),
                timing: genesis::core_const::FeeTiming::Outer,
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
        use entitybase::appointments::{system_appointment_message, SystemAppointment, SystemAppointmentRequest};
        use entitybase::configuration::GovernanceMode;
        let appointment = SystemAppointmentRequest {
            change: SystemAppointment::AccountAdministrators(people.iter().map(|person| person.to_vec()).collect()),
            expected: crate::Manage::governance_state(&cid).unwrap().hash,
            expires_at: 2_000_000_000,
        };
        let approvals = approval_roles.into_iter().map(|(role, index)| {
            let signer = ConfigurationSigner { role: role.to_vec(), person: people[index].to_vec() };
            let digest = system_appointment_message(&System::block_hash(0), GovernanceMode::LrAdministrators, &cid, &appointment, &signer);
            RoleApproval { role: role.to_vec(), signer: wallets[index].clone(), signature: keys[index].sign(&digest).0.to_vec() }
        }).collect();
        assert_ok!(crate::Manage::lr_administrators(RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), LR.to_vec().try_into().unwrap(), appointment, approvals));
        let destination = AccountId::new([99; 32]);
        let old_next = VoteEngine::next_proposal_id();
        let payment = InstitutionPayment { kind: InstitutionPaymentKind::Native, institution: cid.clone(),
            source: main.clone(), recipient: destination.clone(), amount: 500, remark: Default::default() };
        assert_ok!(Multisig::start_payment(RuntimeOrigin::signed(wallets[0].clone()), payment.clone()));
        assert_eq!(VoteEngine::next_proposal_id(), old_next);
        assert_eq!(Balances::free_balance(&main), 10_000);
        let id = multisig::NextTransferId::<Runtime>::get().unwrap() - 1;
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
        let payment = InstitutionPayment { kind: InstitutionPaymentKind::SweepNamedAccount { gross: 700 }, institution: cid.clone(),
            source: closing.clone(), recipient: destination.clone(), amount: 690, remark: Default::default() };
        assert_ok!(Multisig::start_payment(RuntimeOrigin::signed(wallets[0].clone()), payment.clone()));
        let id = multisig::NextTransferId::<Runtime>::get().unwrap() - 1;
        assert!(privateentity::InstitutionAccounts::<Runtime>::contains_key(&cid, &name));
        assert_eq!(Balances::free_balance(&closing), 700);
        assert_ok!(Multisig::sign_payment(RuntimeOrigin::signed(wallets[1].clone()), id, payment));
        assert!(privateentity::InstitutionAccounts::<Runtime>::contains_key(&cid, &name));
        assert_eq!(Balances::free_balance(&closing), 0);
        assert_eq!(Balances::free_balance(&destination), 1190);
        assert_ok!(PrivateEntity::close_institution_account(
            RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), None, closing.clone()));
        assert!(privateentity::AccountRegisteredCid::<Runtime>::contains_key(&closing));
        assert_ok!(PrivateEntity::close_institution_account(
            RuntimeOrigin::signed(wallets[1].clone()), cid.clone(), Some(0), closing.clone()));
        assert!(!privateentity::AccountRegisteredCid::<Runtime>::contains_key(&closing));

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
fn fsc_genesis_offices_cannot_authorize_safety_fund_payments() {
    use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
    use entitybase::roles::ROLE_CODE_BUREAU_DIRECTOR;
    use entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE;
    use entitybase::{
        BusinessActionId, InstitutionRoleAuthorizationQuery, RolePermissionOperation, RoleSubject,
    };
    use genesis::accounts::AccountKind;
    use genesis::cid::code::{institution_code_from_cid_number, FSC};
    use genesis::cid::country::country_zf::COUNTRY_ZF;
    use genesis::genesis::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER;

    let person_cid = test_cid_number(LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes());
    let chengwei = AccountId::new(foundation_fixture_wallet());
    let mut cfg = RuntimeGenesisConfig::default();
    cfg.identity.initial_cid_bindings = vec![(
        person_cid.clone(),
        chengwei.clone(),
        test_cid_number(
            entitybase::institution::federal_registry_institution()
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
            .derive(genesis::core_const::CC58_FORMAT),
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
fn nrc_he_fund_transfer_debits_principal_and_execution_fee_from_he() {
    use entitybase::InstitutionMultisigQuery;
    use genesis::accounts::RESERVED_NAME_HE;
    use genesis::cid::country::country_cb::NRC_HE_ACCOUNT;

    new_test_ext().execute_with(|| {
        let nrc = &COUNTRY_CB[0];
        let cid = test_cid_number(nrc.cid_number.as_bytes());
        let role: publicentity::RoleCodeOf = entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR
            .to_vec()
            .try_into()
            .unwrap();
        let wallets = [21, 22, 23].map(|value| AccountId::new([value; 32]));
        publicentity::InstitutionRoles::<Runtime>::insert(
            &cid,
            &role,
            entitybase::InstitutionRole {
                cid_number: cid.clone(),
                role_code: role.clone(),
                role_name: "账户管理员".as_bytes().to_vec().try_into().unwrap(),
                term_required: false,
                role_status: entitybase::InstitutionRoleStatus::Active,
                seats: 3,
            },
        );
        fixture_public_role_people(&cid, &role, &wallets);
        let he = AccountId::new(NRC_HE_ACCOUNT);
        let main = AccountId::new(nrc.main_account);
        let pay_account = AccountId::new(nrc.pay_account);
        let receiver = AccountId::new([99; 32]);
        let amount = 100_000;
        let _ = Balances::deposit_creating(&he, amount * 2);
        let _ = Balances::deposit_creating(&pay_account, amount);
        let he_before = Balances::free_balance(&he);
        let main_before = Balances::free_balance(&main);
        let fee_before = Balances::free_balance(&pay_account);
        let receiver_before = Balances::free_balance(&receiver);
        assert_eq!(
            RuntimeInstitutionQuery::lookup_institution_account(cid.as_slice(), RESERVED_NAME_HE),
            Some(he.clone())
        );

        let payment = entitybase::payment::InstitutionPayment {
            kind: entitybase::payment::InstitutionPaymentKind::Native,
            institution: cid.clone(),
            source: he.clone(),
            recipient: receiver.clone(),
            amount,
            remark: Default::default(),
        };
        let proposal_before = VoteEngine::next_proposal_id();
        assert_ok!(Multisig::start_payment(
            RuntimeOrigin::signed(wallets[0].clone()),
            payment.clone()
        ));
        let id = multisig::NextTransferId::<Runtime>::get().unwrap() - 1;
        assert_eq!(Balances::free_balance(&he), he_before);
        assert_ok!(Multisig::sign_payment(
            RuntimeOrigin::signed(wallets[1].clone()),
            id,
            payment
        ));
        assert_eq!(VoteEngine::next_proposal_id(), proposal_before);

        let fee = genesis::core_const::calculate_onchain_fee(amount);
        let nrc_share = fee * Balance::from(genesis::core_const::ONCHAIN_FEE_NRC_PERCENT) / 100;
        assert_eq!(Balances::free_balance(&he), he_before - amount - fee);
        assert!(System::events().iter().any(|record| matches!(
            &record.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { account_id, fee: charged })
                if account_id == &he && *charged == fee
        )));
        assert_eq!(Balances::free_balance(&main), main_before);
        assert_eq!(Balances::free_balance(&receiver), receiver_before + amount);
        assert_eq!(Balances::free_balance(&pay_account), fee_before + nrc_share);
    });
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

mod payouts {
    // 公民付扣款、授权与出款 / Citizen Pay debits, authorizations and payouts

    use super::*;
    use codec::DecodeAll;

    #[test]
    fn citizenpay_public_orgout_requires_individual_signatures_and_enforces_expiry() {
        new_test_ext().execute_with(|| {
            let institution = &COUNTRY_CB[0];
            let cid = test_cid_number(institution.cid_number.as_bytes());
            let role: publicentity::RoleCodeOf = entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR
                .to_vec()
                .try_into()
                .unwrap();
            publicentity::InstitutionRoles::<Runtime>::insert(
                &cid,
                &role,
                entitybase::InstitutionRole {
                    cid_number: cid.clone(),
                    role_code: role.clone(),
                    role_name: "账户管理员".as_bytes().to_vec().try_into().unwrap(),
                    term_required: false,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                    seats: 4,
                },
            );
            let wallets = [0xca, 0xcb, 0xcc, 0xcd].map(|value| AccountId::new([value; 32]));
            fixture_public_role_people(&cid, &role, &wallets);
            let source = AccountId::new(institution.pay_account);
            let target = AccountId::new([0xc8; 32]);
            drop(Balances::deposit_creating(&source, 10_000));
            let start = Balances::free_balance(&source);
            let actor = citizenpay::OrgPayoutActor {
                cid: cid.clone(),
                role,
            };
            let old_next = VoteEngine::next_proposal_id();

            for expire in [false, true] {
                let deadline = Timestamp::get() + 1_000;
                let payout = citizenpay::OrgPayout {
                    source_account_id: source.clone(),
                    recipient_account_id: target.clone(),
                    amount: 500,
                    max_fee: 10,
                    valid_until_ms: deadline,
                };
                let outsider = AccountId::new([0xce; 32]);
                fixture_candidate(&outsider);
                assert_noop!(
                    CitizenPay::citizenpay_orgout(
                        RuntimeOrigin::signed(outsider.clone()), actor.clone(), payout.clone()
                    ),
                    citizenpay::Error::<Runtime>::Unauthorized
                );
                let mut other_role = actor.clone();
                other_role.role = entitybase::roles::ROLE_CODE_DIRECTOR.to_vec().try_into().unwrap();
                assert_noop!(
                    CitizenPay::citizenpay_orgout(
                        RuntimeOrigin::signed(wallets[0].clone()), other_role, payout.clone()
                    ),
                    citizenpay::Error::<Runtime>::Unauthorized
                );
                assert_ok!(CitizenPay::citizenpay_orgout(
                    RuntimeOrigin::signed(wallets[0].clone()),
                    actor.clone(),
                    payout.clone()
                ));
                let id = citizenpay::NextOrgPayoutId::<Runtime>::get() - 1;
                let request = citizenpay::OrgPayoutRequests::<Runtime>::get(&cid, id).unwrap();
                assert_eq!(request.required, 3);
                assert_eq!(request.signers.len(), 1);
                assert_noop!(
                    CitizenPay::sign_org_payout(
                        RuntimeOrigin::signed(outsider.clone()), cid.clone(), id, payout.clone()
                    ),
                    citizenpay::Error::<Runtime>::Unauthorized
                );
                assert_eq!(VoteEngine::next_proposal_id(), old_next);
                assert!(multisig::NextTransferId::<Runtime>::get().is_none());
                assert_noop!(
                    CitizenPay::sign_org_payout(
                        RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), id, payout.clone(),
                    ),
                    citizenpay::Error::<Runtime>::DuplicateApproval
                );
                let mut changed = payout.clone();
                changed.amount += 1;
                assert_noop!(
                    CitizenPay::sign_org_payout(
                        RuntimeOrigin::signed(wallets[1].clone()), cid.clone(), id, changed,
                    ),
                    citizenpay::Error::<Runtime>::OrgPayoutMismatch
                );
                // 名单中的账户管理员发生替换，即使门槛不变，原请求也不能继续签署。
                let mut changed_roster = wallets.clone();
                changed_roster[3] = outsider;
                fixture_public_role_people(&cid, &actor.role, &changed_roster);
                assert_noop!(
                    CitizenPay::sign_org_payout(
                        RuntimeOrigin::signed(wallets[1].clone()), cid.clone(), id, payout.clone()
                    ),
                    citizenpay::Error::<Runtime>::AdministratorRosterChanged
                );
                fixture_public_role_people(&cid, &actor.role, &wallets);
                // 发起人和第二人合计正好一半，尚未过半。
                let before = Balances::free_balance(&source);
                assert_ok!(CitizenPay::sign_org_payout(
                    RuntimeOrigin::signed(wallets[1].clone()), cid.clone(), id, payout.clone()
                ));
                assert_eq!(Balances::free_balance(&source), before);
                assert!(!citizenpay::OrgPayoutReceipts::<Runtime>::contains_key(&cid, id));
                if expire {
                    Timestamp::set_timestamp(deadline);
                    assert_noop!(
                        CitizenPay::sign_org_payout(RuntimeOrigin::signed(wallets[2].clone()), cid.clone(), id, payout),
                        citizenpay::Error::<Runtime>::AuthorizationExpired
                    );
                    assert!(citizenpay::OrgPayoutReceipts::<Runtime>::get(&cid, id).is_none());
                } else {
                    assert_ok!(CitizenPay::sign_org_payout(
                        RuntimeOrigin::signed(wallets[2].clone()), cid.clone(), id, payout.clone()
                    ));
                    assert_noop!(
                        CitizenPay::sign_org_payout(
                            RuntimeOrigin::signed(wallets[3].clone()), cid.clone(), id, payout
                        ),
                        citizenpay::Error::<Runtime>::OrgPayoutAlreadyExecuted
                    );
                    let receipt = citizenpay::OrgPayoutReceipts::<Runtime>::get(&cid, id).unwrap();
                    assert_eq!(receipt.payout.amount, 500);
                    assert_eq!(receipt.payout.fee, 10);
                }
                assert_eq!(VoteEngine::next_proposal_id(), old_next);
                assert!(multisig::NextTransferId::<Runtime>::get().is_none());
                let nrc_share =
                    10 * Balance::from(genesis::core_const::ONCHAIN_FEE_NRC_PERCENT) / 100;
                assert_eq!(Balances::free_balance(&source), start - 510 + nrc_share);
                assert_eq!(Balances::free_balance(&target), 500);
            }
        });
    }

    #[test]
    fn unregistered_pallet_cannot_decode_calls() {
        let metadata = Runtime::metadata_ir();
        let index = (0..=u8::MAX)
            .find(|index| metadata.pallets.iter().all(|p| p.index != *index))
            .expect("unregistered pallet");
        assert!(RuntimeCall::decode_all(&mut [index, 0].as_slice()).is_err());
    }

    #[test]
    fn citizenpay_single_payment_never_repeats_across_blocks() {
        use citizenpay::{AccountPolicy, RecipientSubject};
        use frame_support::{traits::{fungible::Mutate, Hooks}, weights::Weight};
        use genesis::cid::country::country_cb::COUNTRY_CB;
        let payer = AccountId::new([0xb4; 32]);
        let payee = AccountId::new(COUNTRY_CB[0].pay_account);
        let subject = RecipientSubject::Institution(
            COUNTRY_CB[0]
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .unwrap(),
        );
        new_test_ext().execute_with(|| {
            assert!(crate::configs::RuntimeCitizenPayAccounts::eligible_recipient(&subject, &payee));
            let amount = 100_000;
            let fee = genesis::core_const::calculate_onchain_fee(amount);
            let now = 1_706_659_200_000;
            Timestamp::set_timestamp(now);
            let before = amount * 4;
            Balances::set_balance(&payer, before);
            let auth = [0x5a; 32];
            let id = citizenpay::payment_id(&payer, auth);
            let old_payee = Balances::free_balance(&payee);
            assert_ok!(CitizenPay::pay_once(
                RuntimeOrigin::signed(payer.clone()), payer.clone(), payee.clone(),
                subject, amount, auth, now + 1, None, None,
            ));
            assert_eq!(citizenpay::Payments::<Runtime>::get(id).unwrap().fee, fee);
            for block in [100, 101] {
                System::set_block_number(block);
                Timestamp::set_timestamp(now + u64::from(block));
                assert_eq!(CitizenPay::on_initialize(block), Weight::zero());
                assert_eq!(CitizenPay::on_idle(block, Weight::MAX), Weight::zero());
                assert_eq!(Balances::free_balance(&payer), before - amount - fee);
                assert_eq!(Balances::free_balance(&payee), old_payee + amount + fee / 10);
                assert_eq!(citizenpay::Payments::<Runtime>::iter().count(), 1);
            }
        });
    }

    #[test]
    fn citizenpay_personal_receipts_keep_the_same_address_after_wallet_rebind() {
        use citizenpay::{AccountPolicy, RecipientSubject};
        use frame_support::traits::fungible::Mutate;
        use identity::{AccountIdByCid, CidByAccountId, CidRegistry};
        let payer = AccountId::new([0xb4; 32]);
        let resident_cid = b"CN220-NATP5-198805200-2026";
        let citizen_cid = b"CN220-CTZN2-198805200-2026";
        new_test_ext().execute_with(|| {
            let citizen: identity::CidNumberBound = citizen_cid.to_vec().try_into().unwrap();
            let resident: identity::CidNumberBound = resident_cid.to_vec().try_into().unwrap();
            let citizen_wallet = AccountId::new([0xb6; 32]);
            let resident_wallet = AccountId::new([0xb5; 32]);
            for (cid, wallet) in [(&citizen, &citizen_wallet), (&resident, &resident_wallet)] {
                CidRegistry::<Runtime>::insert(
                    cid,
                    identity::CidRecord {
                        registrar_cid_number: Default::default(),
                        commitment: [0; 32],
                        residence_province_code: Default::default(),
                        residence_city_code: Default::default(),
                        status: identity::CidRecordStatus::Active,
                        registered_at: 1,
                        revoked_at: None,
                    },
                );
                AccountIdByCid::<Runtime>::insert(cid, wallet);
                CidByAccountId::<Runtime>::insert(wallet, cid);
            }
            let now = 1_706_659_200_000;
            Timestamp::set_timestamp(now);
            Balances::set_balance(&payer, 1_000_000);
            for (index, (cid, linked_wallet)) in
                [(citizen, citizen_wallet), (resident, resident_wallet)]
                    .into_iter()
                    .enumerate()
            {
                let subject = RecipientSubject::Person(cid.clone());
                let payee = AccountId::new(
                    genesis::accounts::derive_personal_pay_account(
                        &cid,
                        genesis::core_const::CC58_FORMAT,
                    )
                    .unwrap(),
                );
                let id = citizenpay::payment_id(&payer, [index as u8; 32]);
                assert!(
                    !crate::configs::RuntimeCitizenPayAccounts::eligible_recipient(
                        &subject,
                        &linked_wallet
                    )
                );
                assert_ok!(CitizenPay::pay_once(
                    RuntimeOrigin::signed(payer.clone()), payer.clone(), payee.clone(),
                    subject.clone(), 100_000, [index as u8; 32], now + 10, None, None,
                ));
                assert_eq!(
                    citizenpay::PersonalRecipientsByAccount::<Runtime>::get(&payee),
                    Some(cid.clone())
                );
                assert!(citizenpay::PaymentsByRecipientSubject::<Runtime>::contains_key(&subject, id));
                assert_eq!(Balances::free_balance(&payee), 100_000);
                let new_wallet = AccountId::new([0xc1 + index as u8; 32]);
                CidByAccountId::<Runtime>::remove(linked_wallet);
                AccountIdByCid::<Runtime>::insert(&cid, &new_wallet);
                CidByAccountId::<Runtime>::insert(&new_wallet, &cid);
                let receipt = citizenpay::Payments::<Runtime>::get(id).unwrap();
                assert_eq!(receipt.recipient_subject, subject);
                assert_eq!(receipt.recipient_account_id, payee);
                assert_eq!(Balances::free_balance(&payee), 100_000);
                let once_auth = [0x10 + index as u8; 32];
                let once_id = citizenpay::payment_id(&payer, once_auth);
                assert_ok!(CitizenPay::pay_once(
                    RuntimeOrigin::signed(payer.clone()),
                    payer.clone(),
                    payee.clone(),
                    subject.clone(),
                    100_000,
                    once_auth,
                    now + 10,
                    None,
                    None
                ));
                assert_eq!(Balances::free_balance(&payee), 200_000);
                assert!(citizenpay::PaymentsByRecipientSubject::<Runtime>::contains_key(&subject, once_id));
            }
        });
    }

    #[test]
    fn citizenpay_cid_v5_pays_only_from_the_current_bound_signer() {
        use citizenpay::{Call, Error, RecipientSubject};
        use codec::Encode;
        use frame_support::{
            storage::transactional::with_transaction_unchecked, traits::fungible::Mutate,
        };
        use identity::{AccountIdByCid, BackupAccountsByCid, CidByAccountId, CidRegistry};
        use pallet_revive::evm::runtime::EthExtra;
        use genesis::{cid::country::country_cb::COUNTRY_CB, core_const::calculate_onchain_fee};
        use sp_runtime::{
            traits::{Header as _, TransactionExtension},
            transaction_validity::{InvalidTransaction, TransactionValidityError},
            TransactionOutcome,
        };

        new_test_ext().execute_with(|| {
            let proof_dir = std::env::var_os("CITIZENPAY_CID_PROOF_DIR").map(std::path::PathBuf::from);
            let cid = test_cid_number(b"CN220-CTZN2-198805200-2026");
            let other_cid = test_cid_number(b"CN220-NATP5-198805200-2026");
            let seeds = [[0xe1; 32], [0xe2; 32], [0xe3; 32], [0xe4; 32]];
            let wallets = seeds.map(|seed| AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&seed))));
            CidRegistry::<Runtime>::insert(&cid, identity::CidRecord {
                registrar_cid_number: Default::default(),
                commitment: [0; 32],
                residence_province_code: Default::default(),
                residence_city_code: Default::default(),
                status: identity::CidRecordStatus::Active,
                registered_at: 1,
                revoked_at: None,
            });
            AccountIdByCid::<Runtime>::insert(&cid, &wallets[0]);
            BackupAccountsByCid::<Runtime>::insert(&cid, [wallets[1].clone(), wallets[2].clone()]);
            for wallet in &wallets[..3] {
                CidByAccountId::<Runtime>::insert(wallet, &cid);
            }
            let now = 1_706_659_200_000u64;
            Timestamp::set_timestamp(now);
            Executive::initialize_block(&Header::new(2, Default::default(), Default::default(), Default::default(), Default::default()));
            let merchant = &COUNTRY_CB[0];
            let recipient = AccountId::new(merchant.pay_account);
            let amount = 100_000;
            let fee = calculate_onchain_fee(amount);
            let build = |signer: usize, payer: usize, authorization: u8, end, payer_cid: &identity::CidNumberBound| {
                let call = RuntimeCall::CitizenPay(Call::pay_once {
                    payer_account_id: wallets[payer].clone(),
                    recipient_account_id: recipient.clone(),
                    recipient_subject: RecipientSubject::Institution(test_cid_number(merchant.cid_number.as_bytes())),
                    amount,
                    authorization_id: [authorization; 32],
                    valid_until_ms: end,
                    actor: None,
                    payer_cid: Some(payer_cid.clone()),
                });
                let nonce = System::account_nonce(&wallets[signer]);
                let mut checks: TxExtension = EthExtraImpl::get_eth_extension(nonce, 0);
                (checks.11).0 = Default::default();
                let implicit = TransactionExtension::<RuntimeCall>::implicit(&checks).unwrap();
                let review = (call.clone(), checks.clone(), implicit).encode();
                let explicit = checks.encode();
                let call = call.encode();
                let raw = crate::extrinsic::sign_transaction(&seeds[signer], &review, nonce != 0, &explicit, &call).unwrap();
                if let Some(dir) = proof_dir.as_ref().filter(|_| (signer, authorization, nonce) == (0, 1, 0)) {
                    let implication = crate::extrinsic::transaction_implication(&call, &explicit, &implicit.encode());
                    let account: &[u8; 32] = wallets[signer].as_ref();
                    let digest = crate::extrinsic::transaction_message(account, &implication);
                    let mut body = raw.as_slice();
                    let _: codec::Compact<u32> = codec::Decode::decode(&mut body).unwrap();
                    assert_eq!(body[..2], [0x45, crate::extrinsic::EXTENSION_VERSION]);
                    let proof = &body[2..body.len() - explicit.len() - call.len()];
                    let vector = serde_json::json!({
                        "call_hex": format!("0x{}", hex::encode(&call)),
                        "explicit_hex": format!("0x{}", hex::encode(&explicit)),
                        "implicit_hex": format!("0x{}", hex::encode(implicit.encode())),
                        "proof_hex": format!("0x{}", hex::encode(proof)),
                        "review_hex": format!("0x{}", hex::encode(&review)),
                        "implication_hex": format!("0x{}", hex::encode(&implication)),
                        "signing_message_hex": format!("0x{}", hex::encode(digest)),
                        "extrinsic_hex": format!("0x{}", hex::encode(&raw)),
                        "tx_hash": format!("0x{}", hex::encode(sp_io::hashing::blake2_256(&raw))),
                        "signer": format!("0x{}", hex::encode(account)),
                        "payer_cid": core::str::from_utf8(&cid).unwrap(),
                        "payment_id": format!("0x{}", hex::encode(citizenpay::cid_payment_id(&cid, [1; 32]))),
                        "genesis_hash": format!("{:#x}", System::block_hash(0)),
                        "spec_version": crate::VERSION.spec_version,
                        "transaction_version": crate::VERSION.transaction_version,
                        "nonce": nonce,
                        "era": "immortal",
                        "tip": 0,
                        "metadata_hash_mode": 0
                    });
                    std::fs::write(dir.join("v5.json"), serde_json::to_vec_pretty(&vector).unwrap()).unwrap();
                }
                raw
            };
            let apply = |raw: &[u8]| with_transaction_unchecked(|| {
                let xt = UncheckedExtrinsic::decode_all(&mut &raw[..]).unwrap();
                let result = Executive::apply_extrinsic(xt);
                if result.is_ok() { TransactionOutcome::Commit(result) } else { TransactionOutcome::Rollback(result) }
            });

            let first = build(0, 0, 1, now + 60_000, &cid);
            // 原生交易认证先拒绝零余额发送人；复用现行认证错误码。
            assert_eq!(apply(&first), Err(TransactionValidityError::Invalid(InvalidTransaction::Custom(crate::extrinsic::SENDER_BALANCE_ZERO))));
            for wallet in &wallets {
                Balances::set_balance(wallet, 1_000_000);
            }
            for (index, wallet) in wallets[..3].iter().enumerate() {
                let id = index as u8 + 1;
                let raw = build(index, index, id, now + 60_000, &cid);
                assert_eq!(apply(&raw).unwrap(), Ok(()));
                let paid = citizenpay::Payments::<Runtime>::get(citizenpay::cid_payment_id(&cid, [id; 32])).unwrap();
                assert_eq!(paid.payer_account_id, *wallet);
                assert_eq!(paid.recipient_account_id, recipient);
                assert_eq!(paid.fee, fee);
                if let Some(dir) = proof_dir.as_ref().filter(|_| id == 1) {
                    let payment_id = citizenpay::cid_payment_id(&cid, [1; 32]);
                    let event = System::events().into_iter().find(|record| matches!(
                        &record.event,
                        RuntimeEvent::CitizenPay(citizenpay::Event::PaymentUpdated {
                            payment_id: id, fee: paid_fee
                        }) if *id == payment_id && *paid_fee == fee
                    )).unwrap();
                    std::fs::write(dir.join("paid.scale"), paid.encode()).unwrap();
                    std::fs::write(dir.join("payment.key"), format!("0x{}\n",
                        hex::encode(citizenpay::Payments::<Runtime>::hashed_key_for(payment_id)))).unwrap();
                    std::fs::write(dir.join("event.scale"), event.encode()).unwrap();
                    let metadata = Runtime::metadata_at_version(15).unwrap();
                    std::fs::write(dir.join("metadata.hex"), format!("0x{}\n", hex::encode(metadata.as_slice()))).unwrap();
                }

                assert_eq!(Balances::free_balance(wallet), 1_000_000 - amount - fee);
            }
            let before_swap = build(1, 1, 4, now + 60_000, &cid);
            BackupAccountsByCid::<Runtime>::insert(&cid, [wallets[3].clone(), wallets[2].clone()]);
            CidByAccountId::<Runtime>::remove(&wallets[1]);
            CidByAccountId::<Runtime>::insert(&wallets[3], &cid);
            assert_eq!(apply(&before_swap).unwrap(), Err(Error::<Runtime>::Unauthorized.into()));
            assert_eq!(apply(&build(3, 0, 4, now + 60_000, &cid)).unwrap(), Err(Error::<Runtime>::Unauthorized.into()));
            assert_eq!(apply(&build(3, 3, 4, now + 60_000, &other_cid)).unwrap(), Err(Error::<Runtime>::Unauthorized.into()));
            assert_eq!(apply(&build(3, 3, 2, now + 60_000, &cid)).unwrap(), Err(Error::<Runtime>::DuplicateAuthorization.into()));
            assert_eq!(apply(&build(3, 3, 4, now, &cid)).unwrap(), Err(Error::<Runtime>::AuthorizationExpired.into()));
            assert_eq!(Balances::free_balance(&wallets[3]), 1_000_000);
            assert_eq!(apply(&build(3, 3, 4, now + 60_000, &cid)).unwrap(), Ok(()));
            assert_eq!(Balances::free_balance(&wallets[3]), 1_000_000 - amount - fee);
            assert_eq!(Balances::free_balance(&wallets[0]), 1_000_000 - amount - fee);
            assert_eq!(citizenpay::Payments::<Runtime>::get(citizenpay::cid_payment_id(&cid, [4; 32]))
                .unwrap().payer_account_id, wallets[3]);
        });
    }

    mod citizenpay_payout_tests {
        use super::*;
        use frame_support::{assert_noop, assert_ok, traits::Currency};
        use onchain::CallFeeRoute;

        #[test]
        fn current_backup_wallets_can_payout_with_fresh_pq_proofs() {
            sp_io::TestExternalities::default().execute_with(|| {
                System::set_block_number(1);
                let cid: citizenpay::RecipientCid =
                    b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap();
                let main = AccountId::new([0x81; 32]);
                let first = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&[0x82; 32])));
                let second = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&[0x83; 32])));
                let recipient = AccountId::new([0x84; 32]);
                let submitter = AccountId::new([0x86; 32]);

                // 写入隔离夹具，生产路径通过身份查询获取当下绑定。
                identity::CidRegistry::<Runtime>::insert(
                    &cid,
                    identity::CidRecord {
                        registrar_cid_number: Default::default(),
                        commitment: [0; 32],
                        residence_province_code: Default::default(),
                        residence_city_code: Default::default(),
                        status: identity::CidRecordStatus::Active,
                        registered_at: 1,
                        revoked_at: None,
                    },
                );
                identity::AccountIdByCid::<Runtime>::insert(&cid, &main);
                identity::BackupAccountsByCid::<Runtime>::insert(&cid, [first.clone(), second.clone()]);
                for wallet in [&main, &first, &second] {
                    identity::CidByAccountId::<Runtime>::insert(wallet, &cid);
                }

                let source = AccountId::new(
                    genesis::accounts::derive_personal_pay_account(&cid, CC58Prefix::get()).unwrap(),
                );
                drop(Balances::make_free_balance_be(&source, 10_000));
                drop(Balances::make_free_balance_be(
                    &submitter,
                    EXISTENTIAL_DEPOSIT,
                ));
                assert!(
                    frame_system::CheckNonce::<Runtime>::validate_nonce_for_account(&submitter, 0)
                        .is_ok()
                );
                assert_eq!(Balances::free_balance(&first), 0);
                assert_eq!(Balances::free_balance(&second), 0);
                let payout = citizenpay::Payout {
                    genesis_hash: System::block_hash(0),
                    source: citizenpay::PayoutSource::Person(cid),
                    source_account_id: source.clone(),
                    recipient_account_id: recipient.clone(),
                    amount: 1_000,
                    max_fee: 10,
                    valid_until_ms: 1,
                    payout_id: [0x85; 32],
                };
                let mut approvals: citizenpay::PayoutApprovalsOf<Runtime> = Default::default();
                let message = crate::CitizenPay::payout_message(&payout);
                for (wallet, fixture) in [(&first, 0x82), (&second, 0x83)] {
                    assert!(!crate::extrinsic::PqPublicKey::contains_key(wallet));
                    let (public, signature) =
                        crate::mldsa::sign_with_public(&[fixture; 32], &message).unwrap();
                    approvals
                        .try_push(citizenpay::PayoutApproval {
                            account_id: wallet.clone(),
                            signature: crate::mldsa::encode_pq_signature(&public, &signature)
                                .try_into()
                                .unwrap(),
                        })
                        .unwrap();
                }
                let mut swapped = approvals.clone();
                swapped[0].signature = approvals[1].signature.clone();
                assert_noop!(
                    crate::CitizenPay::citizenpay_perout(
                        RuntimeOrigin::signed(submitter.clone()),
                        payout.clone(),
                        swapped
                    ),
                    citizenpay::Error::<Runtime>::InvalidPayoutSignature
                );

                let call = RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout {
                    payout: payout.clone(),
                    approvals: approvals.clone(),
                });
                assert!(RuntimeCallFilter::contains(&call));
                assert_eq!(
                    RuntimeFeeRouter::fee_route(&submitter, &call),
                    genesis::core_const::FeeRoute::Onchain {
                        fee_amount: 10,
                        payer_account_id: source.clone(),
                        timing: genesis::core_const::FeeTiming::Execution,
                    },
                );
                assert_ok!(crate::CitizenPay::citizenpay_perout(
                    RuntimeOrigin::signed(submitter.clone()),
                    payout.clone(),
                    approvals
                ));
                assert_eq!(Balances::free_balance(&submitter), EXISTENTIAL_DEPOSIT);
                assert_eq!(Balances::free_balance(&source), 8_990);
                assert_eq!(Balances::free_balance(&recipient), 1_000);
                assert_eq!(
                    citizenpay::Payouts::<Runtime>::get(source, payout.payout_id)
                        .unwrap()
                        .fee,
                    10
                );
                assert!(!crate::extrinsic::PqPublicKey::contains_key(second));
            });
        }
    }
}


/// 使用真实 Runtime 的机构身份、共同签署、提款和注销，不预置本行公民付账户。
#[test]
fn offbank_full_lifecycle_separates_roles_and_settles_atomically() {
    use entitybase::payment::{InstitutionPayment, InstitutionPaymentKind};
    use entitybase::roles::{
        ROLE_CODE_ACCOUNT_ADMINISTRATOR as CASH, ROLE_CODE_LEGAL_REPRESENTATIVE as LR,
        ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN,
    };
    use frame_support::traits::fungible::Mutate;
    use offbank::batch_item::{approval_message, management_digest};
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(&real_cid_number("offbank-test", "SFGF", "1"));
        let keys = (0..6)
            .map(|_| sr25519::Pair::generate().0)
            .collect::<Vec<_>>();
        let wallets = keys
            .iter()
            .map(|k| AccountId::new(k.public().0))
            .collect::<Vec<_>>();
        let people = wallets.iter().map(fixture_candidate).collect::<Vec<_>>();
        let office: privateentity::CidNumberOf<Runtime> =
            b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        privateentity::InstitutionRegistrarByCid::<Runtime>::insert(&cid, office);
        privateentity::Institutions::<Runtime>::insert(
            &cid,
            privateentity::InstitutionInfoOf::<Runtime> {
                institution_code: *b"SFGF",
                created_at: 1,
                full_name: Default::default(),
                short_name: Default::default(),
                full_name_zh: Default::default(),
                short_name_zh: Default::default(),
                full_name_en: Default::default(),
                short_name_en: Default::default(),
                town_code: Default::default(),
                legal_representative: Some(entitybase::LegalRepresentative {
                    family_name: b"Test".to_vec().try_into().unwrap(),
                    given_name: b"Offbank".to_vec().try_into().unwrap(),
                    person_cid: people[0].clone(),
                }),
            },
        );
        assert_ok!(PrivateEntity::store_default_legal_representative_role(&cid));
        let base = privateentity::InstitutionRoles::<Runtime>::get(
            &cid,
            privateentity::RoleCodeOf::truncate_from(LR.to_vec()),
        )
        .unwrap();
        for (role, range) in [(LR, 0..1), (ADMIN, 1..3), (CASH, 3..6)] {
            let code = privateentity::RoleCodeOf::truncate_from(role.to_vec());
            let mut info = base.clone();
            info.role_code = code.clone();
            info.seats = range.len() as u32;
            privateentity::InstitutionRoles::<Runtime>::insert(&cid, &code, info);
            let rows: privateentity::roles::RoleAssignmentsOf<Runtime> = range
                .map(|i| entitybase::InstitutionAssignment {
                    cid_number: cid.clone(),
                    person_cid: people[i].clone(),
                    role_code: code.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    assignment_source:
                        entitybase::InstitutionAssignmentSource::NominationAppointment,
                    assignment_source_ref: vec![1].try_into().unwrap(),
                })
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            privateentity::InstitutionRoleAssignments::<Runtime>::insert(&cid, code, rows);
        }
        let register_account = |name: &[u8]| {
            let (id, _) = PrivateEntity::derive_institution_account(&cid, name).unwrap();
            let account_name: privateentity::AccountNameOf<Runtime> =
                name.to_vec().try_into().unwrap();
            privateentity::InstitutionAccounts::<Runtime>::insert(
                &cid,
                &account_name,
                privateentity::InstitutionAccountInfo {
                    account_id: id.clone(),
                    initial_balance: 0,
                    created_at: 1,
                },
            );
            privateentity::AccountRegisteredCid::<Runtime>::insert(
                &id,
                privateentity::RegisteredInstitution {
                    cid_number: cid.clone(),
                    account_name,
                },
            );
            id
        };
        let main = register_account(genesis::accounts::RESERVED_NAME_MAIN);
        let source = register_account(genesis::accounts::RESERVED_NAME_CLEARING);
        let cap = offbank::solvency::MIN_CAPITAL;
        let _ = Balances::set_balance(&main, 1000);
        let _ = Balances::set_balance(&wallets[0], 3 * cap);
        let peer: offbank::OffbankPeerId = b"12D3KooW12345678901234567890123456789012345678"
            .to_vec()
            .try_into()
            .unwrap();
        let state = crate::Manage::governance_state(&cid).unwrap();
        let expiry = Timestamp::get() / 1000 + 600;
        let sign = |payload: &[u8], indices: &[usize]| {
            indices
                .iter()
                .map(|&i| {
                    let seat = state
                        .signers
                        .iter()
                        .find(|s| s.person == people[i].as_slice())
                        .unwrap();
                    offbank::RoleApproval {
                        role: seat.role.clone(),
                        signer: wallets[i].clone(),
                        signature: keys[i]
                            .sign(&management_digest(&approval_message(payload, seat)))
                            .0
                            .to_vec(),
                    }
                })
                .collect::<Vec<_>>()
        };
        let origin = |i: usize| RuntimeOrigin::signed(wallets[i].clone());
        let register = || {
            let data = offbank::batch_item::registration_payload(
                System::block_hash(0),
                &cid,
                LR,
                &wallets[0],
                &peer,
                b"offbank.example",
                9944,
                cap,
                state.hash,
                expiry,
                System::account_nonce(&wallets[0]),
            );
            Offbank::register_offbank(
                origin(0),
                cid.clone(),
                LR.to_vec().try_into().unwrap(),
                peer.clone(),
                b"offbank.example".to_vec().try_into().unwrap(),
                9944,
                cap,
                state.hash,
                expiry,
                sign(&data, &[0, 1]),
            )
        };
        assert_ok!(register());
        // 初次登记后，所有现任管理员钱包都可用，其他机构岗位不得签批次。
        use offbank::offbank_check::CidAccountQuery;
        let can_batch=|wallet:&AccountId,role:&[u8]| MultisigCidAccountQuery::is_institution_role_authorized(
            &cid,role,wallet,entitybase::business_action::ACTION_OFFBANK_SUBMIT_BATCH);
        assert!(can_batch(&wallets[1],ADMIN) && can_batch(&wallets[2],ADMIN));
        assert!(!can_batch(&wallets[0],LR) && !can_batch(&wallets[3],CASH));
        let backup=AccountId::new([91;32]);
        let backup2=AccountId::new([92;32]);
        identity::BackupAccountsByCid::<Runtime>::insert(&people[1],[backup.clone(),backup2.clone()]);
        identity::CidByAccountId::<Runtime>::insert(&backup,&people[1]);
        identity::CidByAccountId::<Runtime>::insert(&backup2,&people[1]);
        assert!(can_batch(&backup,ADMIN));
        identity::CidByAccountId::<Runtime>::remove(&backup);
        assert!(!can_batch(&backup,ADMIN));
        identity::CidByAccountId::<Runtime>::remove(&backup2);
        identity::BackupAccountsByCid::<Runtime>::remove(&people[1]);
        assert_eq!(Balances::free_balance(&wallets[0]), 2 * cap);
        assert_eq!(Balances::free_balance(&source), cap);
        let node = offbank::OffbankNodes::<Runtime>::get(&cid).unwrap();
        let dest = AccountId::new([77; 32]);
        let payment = InstitutionPayment {
            kind: InstitutionPaymentKind::OffbankWithdrawal {
                registration_id: offbank::RegistrationId::<Runtime>::get(&cid).unwrap(),
            },
            institution: cid.clone(),
            source: source.clone(),
            recipient: dest.clone(),
            amount: 500,
            remark: Default::default(),
        };
        let start = |i| Multisig::start_payment(origin(i), payment.clone());
        assert!(start(0).is_err());
        assert!(start(3).is_err());
        offbank::OffbankTotalDeposits::<Runtime>::insert(&cid, 1000);
        let _ = Balances::set_balance(&source, cap + 1510);
        assert!(
            Multisig::start_payment(
                origin(3),
                InstitutionPayment {
                    kind: InstitutionPaymentKind::Native,
                    ..payment.clone()
                }
            )
            .is_err()
        );
        assert_ok!(start(3));
        let id = multisig::NextTransferId::<Runtime>::get().unwrap() - 1;
        let _ = Balances::set_balance(&source, cap + 1509);
        assert!(!Multisig::can_sign_payment(&wallets[4], &cid, id));
        assert!(Multisig::sign_payment(origin(4), id, payment.clone()).is_err());
        assert_eq!(
            multisig::TransferRequests::<Runtime>::get(&cid, id)
                .unwrap()
                .signers
                .len(),
            1
        );
        let _ = Balances::set_balance(&source, cap + 1510);
        assert_ok!(Multisig::sign_payment(origin(4), id, payment.clone()));
        assert_eq!(Balances::free_balance(&source), cap + 1000);
        assert_eq!(Balances::free_balance(&dest), 500);
        assert_eq!(offbank::OffbankTotalDeposits::<Runtime>::get(&cid), 1000);
        offbank::OffbankTotalDeposits::<Runtime>::remove(&cid);
        assert_ok!(start(3));
        let stale = multisig::NextTransferId::<Runtime>::get().unwrap() - 1;
        let amount = cap + 1000;
        let data = offbank::batch_item::exit_payload(
            System::block_hash(0),
            &cid,
            ADMIN,
            &wallets[1],
            &node,
            offbank::RegistrationId::<Runtime>::get(&cid).unwrap(),
            &source,
            &main,
            amount,
            state.hash,
            expiry,
            System::account_nonce(&wallets[1]),
        );
        let exit = |indices: &[usize]| {
            Offbank::unregister_offbank(
                origin(1),
                cid.clone(),
                ADMIN.to_vec().try_into().unwrap(),
                amount,
                state.hash,
                expiry,
                sign(&data, indices),
            )
        };
        assert!(exit(&[1]).is_err());
        assert_ok!(exit(&[1, 2]));
        assert_eq!(Balances::free_balance(&source), 0);
        assert_eq!(Balances::free_balance(&main), 1000 + amount);
        assert!(!offbank::OffbankNodes::<Runtime>::contains_key(&cid));
        assert!(!Multisig::can_sign_payment(&wallets[4], &cid, stale));
        System::set_block_number(2);
        assert_ok!(register());
        let _ = Balances::set_balance(&source, cap + 1000);
        assert!(!Multisig::can_sign_payment(&wallets[4], &cid, stale));
        assert!(exit(&[1, 2]).is_err());
    });
}
