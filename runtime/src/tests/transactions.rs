//! 交易过滤、费路由、扣费和账户限制。

use super::*;

#[test]
fn institution_transfer_route_charges_the_signing_wallet() {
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
                payer_account_id: signer,
            }
        );
    });
}

#[test]
fn nrc_he_fund_transfer_debits_principal_and_execution_fee_from_he() {
    use entitybase::InstitutionMultisigQuery;
    use primitives::account_derive::RESERVED_NAME_HE;
    use primitives::cid::country::country_cb::NRC_HE_ACCOUNT;

    new_test_ext().execute_with(|| {
        let nrc = &COUNTRY_CB[0];
        let cid = test_cid_number(nrc.cid_number.as_bytes());
        let role: publicentity::RoleCodeOf =
            primitives::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR.to_vec().try_into().unwrap();
        let wallets = [21, 22, 23].map(|value| AccountId::new([value; 32]));
        publicentity::InstitutionRoles::<Runtime>::insert(&cid, &role, entitybase::InstitutionRole {
            cid_number: cid.clone(), role_code: role.clone(), role_name: "账户管理员".as_bytes().to_vec().try_into().unwrap(),
            term_required: false, role_status: entitybase::InstitutionRoleStatus::Active, seats: 3,
        });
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
            institution: cid.clone(), source: he.clone(), recipient: receiver.clone(), amount, remark: Default::default(),
        };
        let proposal_before = VotingEngine::next_proposal_id();
        assert_ok!(Multisig::start_payment(RuntimeOrigin::signed(wallets[0].clone()), payment.clone()));
        let id = multisig::NextPaymentId::<Runtime>::get().unwrap() - 1;
        assert_eq!(Balances::free_balance(&he), he_before);
        assert_ok!(Multisig::sign_payment(RuntimeOrigin::signed(wallets[1].clone()), id, payment));
        assert_eq!(VotingEngine::next_proposal_id(), proposal_before);

        let fee = primitives::fee_policy::calculate_onchain_fee(amount);
        let nrc_share = fee * Balance::from(primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT) / 100;
        assert_eq!(Balances::free_balance(&he), he_before - amount - fee);
        assert!(System::events().iter().any(|record| matches!(
            &record.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { account_id, fee: charged })
                if account_id == &he && *charged == fee
        )));
        assert_eq!(Balances::free_balance(&main), main_before);
        assert_eq!(Balances::free_balance(&receiver), receiver_before + amount);
        assert_eq!(
            Balances::free_balance(&pay_account),
            fee_before + nrc_share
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
        let fee = AccountId::new(nrc.pay_account);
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
        assert!(matches!(apply(sign(remark.clone(), 0, false)), Ok(Ok(_))));
        assert_eq!(Balances::free_balance(&fee), fee_before);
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
fn institution_operation_debits_only_exact_pay_account_without_signer_fallback() {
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
        let pay_account = AccountId::new(COUNTRY_CB[0].pay_account);
        // 存量登记键按原字节保留，公民付必须通过派生地址与原正反索引读取。
        let pay_name: publicentity::AccountNameOf<Runtime> =
            primitives::account_derive::RESERVED_NAME_PAY.to_vec().try_into().unwrap();
        let registered_name: publicentity::AccountNameOf<Runtime> =
            b"registered account".to_vec().try_into().unwrap();
        let record = publicentity::InstitutionAccounts::<Runtime>::take(&actor_cid_number, &pay_name).unwrap();
        publicentity::InstitutionAccounts::<Runtime>::insert(&actor_cid_number, &registered_name, record);
        publicentity::AccountRegisteredCid::<Runtime>::mutate(&pay_account, |reverse| {
            reverse.as_mut().unwrap().account_name = registered_name.clone();
        });
        let call = RuntimeCall::PublicEntity(publicentity::Call::propose_add_institution_account {
            cid_number: actor_cid_number.clone(),
            proposer_role_code: primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER.to_vec().try_into().unwrap(),
            account_names: vec![b"test named account".to_vec().try_into().unwrap()].try_into().unwrap(),
        });
        let dispatch_info = call.get_dispatch_info();

        let _ = Balances::deposit_creating(&signer, 1_000);
        let _ = Balances::deposit_creating(&pay_account, 1_000);
        let signer_before = Balances::free_balance(&signer);
        let fee_before = Balances::free_balance(&pay_account);

        let liquidity = <RuntimeCharge as OnChargeTransaction<Runtime>>::withdraw_fee(
            &signer,
            &call,
            &dispatch_info,
            primitives::fee_policy::ONCHAIN_MIN_FEE,
            primitives::fee_policy::TRANSACTION_TIP,
        )
        .expect("authorized institution operation must debit its exact Citizen Pay account");
        assert!(liquidity.is_some());
        assert_eq!(Balances::free_balance(&signer), signer_before);
        assert_eq!(
            Balances::free_balance(&pay_account),
            fee_before - primitives::fee_policy::ONCHAIN_MIN_FEE
        );

        // 删除唯一公民付账户映射后必须直接拒绝；即使管理员账户有钱也不允许改扣管理员。 / After deleting the unique Citizen Pay account mapping, you must reject it directly; even if the administrator account has money, the administrator is not allowed to be deducted.
        publicentity::InstitutionAccounts::<Runtime>::remove(&actor_cid_number, &registered_name);
        publicentity::AccountRegisteredCid::<Runtime>::remove(&pay_account);
        let signer_before_reject = Balances::free_balance(&signer);
        let error = <RuntimeCharge as OnChargeTransaction<Runtime>>::can_withdraw_fee(
            &signer,
            &call,
            &dispatch_info,
            primitives::fee_policy::ONCHAIN_MIN_FEE,
            primitives::fee_policy::TRANSACTION_TIP,
        )
        .expect_err("missing exact Citizen Pay account must reject instead of falling back");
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

        let internal_vote_call = RuntimeCall::InternalVote(internalvote::Call::cast {
            proposal_id: 1,
            ticket_claim: internalvote::InternalVoteTicketClaim::InstitutionRole(
                b"LR".to_vec().try_into().unwrap(),
            ),
            approve: true,
        });
        assert_eq!(
            <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &who, &internal_vote_call,
            ),
            primitives::fee_policy::FeeRoute::Vote { payer_account_id: who.clone() },
        );

        let beneficiary = AccountId::new([8u8; 32]);
        let calls = [
            personal::Call::create {
                account_name: Default::default(), admins: Default::default(), regular_threshold: 1, amount: 500,
            },
            personal::Call::change_members { account: beneficiary.clone(), admins: Default::default(), new_threshold: 1 },
            personal::Call::transfer {
                account_id: beneficiary.clone(), beneficiary_account_id: who.clone(), amount: 500, remark: Default::default(),
            },
            personal::Call::close { account_id: beneficiary, beneficiary_account_id: who.clone() },
            personal::Call::confirm { proposal_id: 1, review: Default::default(), approve: true },
            personal::Call::confirm { proposal_id: 1, review: Default::default(), approve: false },
            personal::Call::finalize_expired { proposal_id: 1 },
            personal::Call::retry_execution { proposal_id: 1, review: Default::default() },
            personal::Call::cancel_execution { proposal_id: 1, reason: Default::default() },
        ];
        for call in calls {
            assert_eq!(
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                    &who, &RuntimeCall::Personal(call),
                ),
                primitives::fee_policy::FeeRoute::Onchain {
                    fee_amount: primitives::fee_policy::ONCHAIN_MIN_FEE,
                    timing: primitives::fee_policy::FeeTiming::Outer,
                    payer_account_id: who.clone(),
                },
            );
        }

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
                payer_account_id: AccountId::new(COUNTRY_CB[0].pay_account),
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

/// 联合提案的对方机构人员不能从发起机构的公民付账户支付重试费用。 / The personnel of the other institution of the joint proposal cannot pay the retry fee from the Citizen Pay account of the sponsoring institution.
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
                payer_account_id: AccountId::new(nrc.pay_account),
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

        let create_call = RuntimeCall::Personal(personal::pallet::Call::create {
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
                payer_account_id: AccountId::new(COUNTRY_CB[0].pay_account),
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
                payer_account_id: nrc_admin.clone(),
            }
        );
    });
}

#[test]
fn multisig_reserved_checker_rejects_stake_and_pay_accounts() {
    new_test_ext().execute_with(|| {
        assert!(RuntimeReservedAccountGuard::is_reserved(&stake_account()));
        assert!(RuntimeReservedAccountGuard::is_reserved(&reserved_pay_account()));
    });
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
fn clearing_withdraw_quotes_the_reserve_at_execution_without_enabling_dispatch() {
    use onchain::CallFeeRoute;
    use primitives::fee_policy::{FeeRoute, FeeTiming};

    new_test_ext().execute_with(|| {
        let signer = ordinary_account();
        let call = RuntimeCall::Offchain(offchain::pallet::Call::withdraw { amount: 1_000 });
        assert_eq!(RuntimeFeeRouter::fee_route(&signer, &call), FeeRoute::Reject);

        let bank: offchain::InstitutionCidNumber = b"GD001-SCB05-000000002-2026"
            .to_vec()
            .try_into()
            .unwrap();
        let name: privateentity::AccountNameOf<Runtime> = offchain::bank_check::ACCOUNT_NAME_CLEARING
            .to_vec()
            .try_into()
            .unwrap();
        let source = clearing_account();
        privateentity::InstitutionAccounts::<Runtime>::insert(
            &bank,
            &name,
            privateentity::InstitutionAccountInfo {
                account_id: source.clone(),
                initial_balance: 0,
                created_at: 1,
            },
        );
        offchain::UserBank::<Runtime>::insert(&signer, bank);
        assert_eq!(
            RuntimeFeeRouter::fee_route(&signer, &call),
            FeeRoute::Onchain {
                fee_amount: 10,
                payer_account_id: source,
                timing: FeeTiming::Execution,
            }
        );
        assert!(!RuntimeCallFilter::contains(&call));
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
    let source = include_str!("../configs.rs");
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
}

#[test]
fn reserved_main_account_allows_transfer_and_close_and_rejects_clearing_debit() {
    new_test_ext().execute_with(|| {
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
    });
}

#[test]
fn reserved_pay_account_rejects_asset_spending() {
    new_test_ext().execute_with(|| {
        let account = reserved_pay_account();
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
    });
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
                let multisig = RuntimeCall::Personal(personal::Call::transfer {
                    account_id: who.clone(),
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
    type Charger = crate::institution_payments::ExecutionFee;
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
fn registered_pay_and_protected_accounts_reject_general_spending() {
    use primitives::institution_asset::{InstitutionAssetAction as A, InstitutionAsset};
    use primitives::account_derive::{RESERVED_NAME_PAY, RESERVED_NAME_CLEARING};
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(&real_cid_number("funds-protection", "SFLP", "0"));
        for (name, account) in [
            (RESERVED_NAME_PAY, AccountId::new(primitives::account_derive::AccountKind::InstitutionPay { cid_number: &cid }.derive(primitives::core_const::CC58_FORMAT))),
            (RESERVED_NAME_CLEARING, AccountId::new([72;32])),
        ] {
            privateentity::AccountRegisteredCid::<Runtime>::insert(&account,privateentity::RegisteredInstitution {cid_number:cid.clone(),account_name:name.to_vec().try_into().unwrap()});
            assert!(!RuntimeInstitutionAsset::can_spend(&account,A::MultisigTransferExecute));
            assert!(!RuntimeInstitutionAsset::can_spend(&account,A::MultisigCloseExecute));
        }
        let account = AccountId::new(primitives::account_derive::AccountKind::InstitutionPay { cid_number: &cid }.derive(primitives::core_const::CC58_FORMAT));
        publicentity::AccountRegisteredCid::<Runtime>::insert(&account,publicentity::RegisteredInstitution {cid_number:cid,account_name:RESERVED_NAME_PAY.to_vec().try_into().unwrap()});
        assert!(!RuntimeInstitutionAsset::can_spend(&account,A::MultisigTransferExecute));
        let stake=AccountId::new(primitives::cid::country::country_ch::COUNTRY_CH[0].stake_account);
        assert!(!RuntimeInstitutionAsset::can_spend(&stake,A::MultisigTransferExecute));
    });
}

/// 复用交易扩展实际使用的nonce校验/准备实现，旧nonce不得再次接纳或改写状态。 / Reuse the transaction extension actually used nonce verification/preparation to realize, and the old nonce shall not accept or rewrite the state again.
#[test]
fn unified_transaction_nonce_rejects_repeated_execution() {
    use sp_runtime::transaction_validity::{InvalidTransaction, TransactionValidityError};
    new_test_ext().execute_with(|| {
        let who = AccountId::new([0x57; 32]);
        System::inc_providers(&who);
        assert!(frame_system::CheckNonce::<Runtime>::validate_nonce_for_account(&who, 0).is_ok());
        assert_ok!(frame_system::CheckNonce::<Runtime>::prepare_nonce_for_account(&who, 0));
        assert_eq!(System::account_nonce(&who), 1);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(matches!(
            frame_system::CheckNonce::<Runtime>::validate_nonce_for_account(&who, 0),
            Err(TransactionValidityError::Invalid(InvalidTransaction::Stale))
        ));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}
