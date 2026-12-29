//! 账户、资产与手续费回归。 / Account, asset and fee tests.

use super::*;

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
        let public = crate::mldsa::public_key(&child);
        let wallet = AccountId::new(crate::mldsa::account_id(&public));
        let person = test_cid_number(&real_cid_number("runtime-nonce", "CTZN", "1"));
        assert_ok!(self_occupy(wallet.clone(), person.clone()));
        assert_eq!(Identity::person_account(&person), Some(wallet.clone()));
        assert_eq!(System::sufficients(&wallet), 0);
        assert!(!frame_system::Account::<Runtime>::contains_key(&wallet));

        let nrc = &COUNTRY_CB[0];
        let institution = test_cid_number(nrc.cid_number.as_bytes());
        let code = entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER;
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
        let sponsor = RuntimeCall::Multisig(multisig::Call::start_payment {
            payment: entitybase::payment::InstitutionPayment {
            kind: entitybase::payment::InstitutionPaymentKind::Native,
            institution: institution,
            source: main.clone(),
            recipient: AccountId::new([99; 32]),
            amount: 1_000,
            remark: Default::default(),
            }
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
            let encoded = crate::extrinsic::sign_transaction(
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
        // 真实认证扩展先拒绝零余额发送人，再进入付款检查；断言专用错误码。
        let zero_balance_error = TransactionValidityError::Invalid(InvalidTransaction::Custom(crate::extrinsic::SENDER_BALANCE_ZERO));
        let payment_error = TransactionValidityError::Invalid(InvalidTransaction::Payment);
        let fee_before = Balances::set_balance(&fee, 2_000);
        assert_eq!(Balances::free_balance(&wallet), 0);
        assert_eq!(apply(tx.clone()), Err(zero_balance_error));
        assert_eq!(Balances::free_balance(&fee), fee_before);

        // 模拟旧机构已写入的引用，证明零余额限制独立于 CheckNonce 的账户存在检查。 / Simulate the reference written by the old institution to prove that the zero balance limit is independent of the account existence check of CheckNonce.
        System::inc_sufficients(&wallet);
        assert!(
            frame_system::CheckNonce::<Runtime>::validate_nonce_for_account(&wallet, 0).is_ok()
        );
        assert_eq!(apply(tx.clone()), Err(zero_balance_error));
        assert_eq!(apply(sign(remark.clone(), 0, false)), Err(zero_balance_error));
        assert_eq!(Balances::free_balance(&fee), fee_before);
        System::dec_sufficients(&wallet);

        Balances::set_balance(&wallet, EXISTENTIAL_DEPOSIT);
        Balances::set_balance(&fee, 0);
        assert_eq!(apply(tx.clone()), Err(payment_error));
        assert_eq!(System::account_nonce(&wallet), 0);
        assert!(crate::extrinsic::PqPublicKey::get(&wallet).is_none());

        let fee_before = Balances::set_balance(&fee, 2_000);
        assert!(matches!(apply(sign(remark.clone(), 0, false)), Ok(Ok(_))));
        assert_eq!(Balances::free_balance(&fee), fee_before);
        assert_eq!(Balances::free_balance(&wallet), EXISTENTIAL_DEPOSIT);
        assert_eq!(System::account_nonce(&wallet), 1);
        assert_eq!(crate::extrinsic::PqPublicKey::get(&wallet), Some(public));

        Balances::set_balance(&wallet, 0);
        assert!(!frame_system::Account::<Runtime>::contains_key(&wallet));
        assert_eq!(Identity::person_account(&person), Some(wallet.clone()));
        assert_eq!(apply(tx.clone()), Err(zero_balance_error));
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
fn multisig_reserved_checker_rejects_stake_and_pay_accounts() {
    new_test_ext().execute_with(|| {
        assert!(RuntimeReservedAccountGuard::is_reserved(&stake_account()));
        assert!(RuntimeReservedAccountGuard::is_reserved(
            &reserved_pay_account()
        ));
    });
}

// 簇 3:机构资金白名单允许矩阵(4 个用例) / Cluster 3: Institutional fund whitelist allows matrix (4 use cases)
#[test]
fn stake_account_is_completely_blocked() {
    new_test_ext().execute_with(|| {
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
    });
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

#[test]
fn registered_pay_and_protected_accounts_reject_general_spending() {
    use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction as A};
    use genesis::accounts::{RESERVED_NAME_CLEARING, RESERVED_NAME_PAY};
    new_test_ext().execute_with(|| {
        let cid = test_cid_number(&real_cid_number("funds-protection", "SFLP", "0"));
        for (name, account) in [
            (
                RESERVED_NAME_PAY,
                AccountId::new(
                    genesis::accounts::AccountKind::InstitutionPay { cid_number: &cid }
                        .derive(genesis::core_const::CC58_FORMAT),
                ),
            ),
            (RESERVED_NAME_CLEARING, AccountId::new([72; 32])),
        ] {
            privateentity::AccountRegisteredCid::<Runtime>::insert(
                &account,
                privateentity::RegisteredInstitution {
                    cid_number: cid.clone(),
                    account_name: name.to_vec().try_into().unwrap(),
                },
            );
            assert!(!RuntimeInstitutionAsset::can_spend(
                &account,
                A::MultisigTransferExecute
            ));
            assert!(!RuntimeInstitutionAsset::can_spend(
                &account,
                A::MultisigCloseExecute
            ));
        }
        let account = AccountId::new(
            genesis::accounts::AccountKind::InstitutionPay { cid_number: &cid }
                .derive(genesis::core_const::CC58_FORMAT),
        );
        publicentity::AccountRegisteredCid::<Runtime>::insert(
            &account,
            publicentity::RegisteredInstitution {
                cid_number: cid,
                account_name: RESERVED_NAME_PAY.to_vec().try_into().unwrap(),
            },
        );
        assert!(!RuntimeInstitutionAsset::can_spend(
            &account,
            A::MultisigTransferExecute
        ));
        let stake =
            AccountId::new(genesis::cid::country::country_ch::COUNTRY_CH[0].stake_account);
        assert!(!RuntimeInstitutionAsset::can_spend(
            &stake,
            A::MultisigTransferExecute
        ));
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

mod fees {
    // 费用路由和分账 / Fee routing and distribution

    use super::*;

    #[test]
    fn institution_transfer_route_charges_the_signing_wallet() {
        use frame_support::BoundedVec;
        use onchain::CallFeeRoute;
        use genesis::cid::country::country_cb::COUNTRY_CB;

        new_test_ext().execute_with(|| {
            fixture_fixed_role_wallets(
                COUNTRY_CB[0].cid_number,
                entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
                &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
            );
            let institution = AccountId::new(COUNTRY_CB[0].main_account);
            let beneficiary_account_id = AccountId::new([99u8; 32]);
            let call = RuntimeCall::Multisig(multisig::Call::start_payment {
                payment: entitybase::payment::InstitutionPayment {
                kind: entitybase::payment::InstitutionPaymentKind::Native,
                institution: COUNTRY_CB[0]
                        .cid_number
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .expect("NRC CID fits"),
                source: institution,
                recipient: beneficiary_account_id,
                amount: 10000,
                remark: BoundedVec::default(),
                }
            });
            let signer = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
            let route = <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &signer, &call,
            );
            assert_eq!(
                route,
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: genesis::core_const::calculate_onchain_fee(0),
                    timing: genesis::core_const::FeeTiming::Outer,
                    payer_account_id: signer,
                }
            );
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
                entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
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
            let pay_name: publicentity::AccountNameOf<Runtime> =
                genesis::accounts::RESERVED_NAME_PAY.to_vec().try_into().unwrap();
            let call = RuntimeCall::PublicEntity(publicentity::Call::institution_governance {
                cid_number: actor_cid_number.clone(),
                actor_cid_number: actor_cid_number.to_vec(),
                proposer_role_code: entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER.to_vec().try_into().unwrap(),
                action: entitybase::InstitutionGovernanceAction {
                    assignment_changes: vec![], role_mutations: vec![], legal_representative_change: None,
                },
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
                genesis::core_const::ONCHAIN_MIN_FEE,
                genesis::core_const::TRANSACTION_TIP,
            )
            .expect("authorized institution operation must debit its exact Citizen Pay account");
            assert!(liquidity.is_some());
            assert_eq!(Balances::free_balance(&signer), signer_before);
            assert_eq!(
                Balances::free_balance(&pay_account),
                fee_before - genesis::core_const::ONCHAIN_MIN_FEE
            );

            // 删除唯一公民付账户映射后必须直接拒绝；即使管理员账户有钱也不允许改扣管理员。 / After deleting the unique Citizen Pay account mapping, you must reject it directly; even if the administrator account has money, the administrator is not allowed to be deducted.
            publicentity::InstitutionAccounts::<Runtime>::remove(&actor_cid_number, &pay_name);
            publicentity::AccountRegisteredCid::<Runtime>::remove(&pay_account);
            let signer_before_reject = Balances::free_balance(&signer);
            let error = <RuntimeCharge as OnChargeTransaction<Runtime>>::can_withdraw_fee(
                &signer,
                &call,
                &dispatch_info,
                genesis::core_const::ONCHAIN_MIN_FEE,
                genesis::core_const::TRANSACTION_TIP,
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
                entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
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
            assert_eq!(free, genesis::core_const::FeeRoute::Free);

            let transfer_call = RuntimeCall::Balances(pallet_balances::Call::transfer_allow_death {
                dest: sp_runtime::MultiAddress::Id(recipient_account_id.clone()),
                value: 123,
            });
            let amount = <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                &who,
                &transfer_call,
            );
            assert_eq!(amount, genesis::core_const::FeeRoute::Reject);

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
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: genesis::core_const::calculate_transfer_fee(456, true),
                    timing: genesis::core_const::FeeTiming::Execution,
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
                    &who,
                    &internal_vote_call,
                ),
                genesis::core_const::FeeRoute::Vote {
                    payer_account_id: who.clone()
                },
            );

            let beneficiary = AccountId::new([8u8; 32]);
            let calls = [
                personal::Call::create {
                    account_name: Default::default(),
                    admins: Default::default(),
                    regular_threshold: 1,
                    amount: 500,
                },
                personal::Call::change_members {
                    account: beneficiary.clone(),
                    admins: Default::default(),
                    new_threshold: 1,
                },
                personal::Call::transfer {
                    account_id: beneficiary.clone(),
                    beneficiary_account_id: who.clone(),
                    amount: 500,
                    remark: Default::default(),
                },
                personal::Call::close {
                    account_id: beneficiary,
                    beneficiary_account_id: who.clone(),
                },
                personal::Call::confirm {
                    proposal_id: 1,
                    review: Default::default(),
                    approve: true,
                },
                personal::Call::confirm {
                    proposal_id: 1,
                    review: Default::default(),
                    approve: false,
                },
                personal::Call::finalize_expired { proposal_id: 1 },
                personal::Call::retry_execution {
                    proposal_id: 1,
                    review: Default::default(),
                },
                personal::Call::cancel_execution {
                    proposal_id: 1,
                    reason: Default::default(),
                },
            ];
            for call in calls {
                assert_eq!(
                    <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                        &who,
                        &RuntimeCall::Personal(call),
                    ),
                    genesis::core_const::FeeRoute::Onchain {
                        fee_amount: genesis::core_const::ONCHAIN_MIN_FEE,
                        timing: genesis::core_const::FeeTiming::Outer,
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
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: genesis::core_const::calculate_onchain_fee(0),
                    timing: genesis::core_const::FeeTiming::Outer,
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
                proposer_role_code: entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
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
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: genesis::core_const::calculate_onchain_fee(0),
                    timing: genesis::core_const::FeeTiming::Outer,
                    payer_account_id: AccountId::new(COUNTRY_CB[0].pay_account),
                }
            );
            let unauthorized =
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                    &who,
                    &resolution_destro_call,
                );
            assert_eq!(unauthorized, genesis::core_const::FeeRoute::Reject);

            let offbank_fixture = &genesis::cid::country::country_ch::COUNTRY_CH[0];
            fixture_fixed_role_wallets(
                offbank_fixture.cid_number,
                entitybase::roles::ROLE_CODE_DIRECTOR,
                &fixture_seat_wallets(offbank_fixture.cid_number),
            );
            let offbank_admin = AccountId::new(fixture_seat_wallets(offbank_fixture.cid_number)[0]);
            let offbank_call = RuntimeCall::Offbank(offbank::Call::settle {
                actor_cid_number: offbank_fixture
                    .cid_number
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .expect("offbank CID fits"),
                actor_role_code: entitybase::roles::ROLE_CODE_DIRECTOR
                    .to_vec()
                    .try_into()
                    .expect("director role fits"),
                institution_account_id: AccountId::new(offbank_fixture.main_account),
                batch_seq: 1, batch_hash: Default::default(),
                batch: Default::default(),
                debits: Default::default(),
                proofs: Default::default(),
                batch_signature: Default::default(),
            });
            let offbank_kind =
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                    &offbank_admin,
                    &offbank_call,
                );
            assert_eq!(
                offbank_kind,
                genesis::core_const::FeeRoute::Offbank {
                    fee_amount: 0,
                    payer_account_id: genesis::core_const::OffbankFeePayer::BatchItemPayers,
                }
            );

            // 费用路由只报告链下收入，不产生第二次外层扣费。
            let mut nonempty = offbank_call.clone();
            let item = offbank::Item {
                recipient_subject: offbank::Recipient::Institution(test_cid_number(COUNTRY_CB[0].cid_number.as_bytes())),
                recipient_account_id: AccountId::new(COUNTRY_CB[0].pay_account),
                amount: 700_000,
                fee: 12_000,
            };
            if let RuntimeCall::Offbank(offbank::Call::settle { batch, .. }) = &mut nonempty {
                batch.try_push(item.clone()).unwrap();
            }
            let quote = |call: &RuntimeCall| <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(&offbank_admin, call);
            assert_eq!(quote(&nonempty), genesis::core_const::FeeRoute::Offbank {
                fee_amount: 12_000,
                payer_account_id: genesis::core_const::OffbankFeePayer::BatchItemPayers,
            });
            if let RuntimeCall::Offbank(offbank::Call::settle { batch, .. }) = &mut nonempty {
                batch.try_push(offbank::Item {fee:u128::MAX,..item}).unwrap();
            }
            assert_eq!(quote(&nonempty),genesis::core_const::FeeRoute::Reject);

            let unknown_balances_call =
                RuntimeCall::Balances(pallet_balances::Call::upgrade_accounts {
                    who: vec![AccountId::new([9u8; 32])],
                });
            let unknown =
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                    &who,
                    &unknown_balances_call,
                );
            assert_eq!(unknown, genesis::core_const::FeeRoute::Reject);
        });
    }

    /// 联合提案的对方机构人员不能从发起机构的公民付账户支付重试费用。 / The personnel of the other institution of the joint proposal cannot pay the retry fee from the Citizen Pay account of the sponsoring institution.
    #[test]
    fn institution_retry_fee_requires_current_frozen_role_of_paying_institution() {
        use onchain::CallFeeRoute;
        use genesis::core_const::FeeRoute;

        new_test_ext().execute_with(|| {
            let nrc = &COUNTRY_CB[0];
            let prb = &genesis::cid::country::country_ch::COUNTRY_CH[0];
            let committee = entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER;
            let director = entitybase::roles::ROLE_CODE_DIRECTOR;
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
            let nrc_role = voteengine::RoleSubject {
                cid_number: nrc_cid.clone(),
                role_code: committee.to_vec().try_into().unwrap(),
            };
            let prb_role = voteengine::RoleSubject {
                cid_number: prb_cid,
                role_code: director.to_vec().try_into().unwrap(),
            };
            let nrc_wallet = AccountId::new(fixture_seat_wallets(nrc.cid_number)[0]);
            let prb_wallet = AccountId::new(fixture_seat_wallets(prb.cid_number)[0]);
            let nrc_subject = voteengine::AuthorizationSubject::Institution(nrc_role.clone());
            let prb_subject = voteengine::AuthorizationSubject::Institution(prb_role);
            let proposal_id = 41;
            let plan = voteengine::VotePlanOf::<AccountId>::try_new(
                voteengine::BusinessActionId {
                    module_tag: b"fee-test".to_vec().try_into().unwrap(),
                    action_code: 0,
                },
                b"fee-test".to_vec().try_into().unwrap(),
                nrc_subject.clone(),
                vec![nrc_subject.clone(), prb_subject.clone()],
                voteengine::VotingEngineKind::Joint,
                [0u8; 32],
            )
            .unwrap();
            voteengine::ProposalVotePlans::<Runtime>::insert(proposal_id, plan);
            voteengine::Proposals::<Runtime>::insert(
                proposal_id,
                voteengine::Proposal {
                    kind: voteengine::PROPOSAL_KIND_JOINT,
                    stage: voteengine::STAGE_INTERNAL,
                    status: voteengine::STATUS_VOTING,
                    internal_code: Some(genesis::cid::code::NRC),
                    actor_cid_number: Some(nrc_cid.clone()),
                    execution_account_id: None,
                    subject_cid_numbers: Default::default(),
                    start: 1,
                    end: 2,
                },
            );
            assert_ok!(VoteEngine::snapshot_role_voters(
                proposal_id,
                nrc_subject,
                vec![fixture_person(&nrc_wallet, "CTZN").to_vec()],
            ));
            assert_ok!(VoteEngine::snapshot_role_voters(
                proposal_id,
                prb_subject,
                vec![fixture_person(&prb_wallet, "CTZN").to_vec()],
            ));
            let call =
                RuntimeCall::VoteEngine(voteengine::Call::retry_passed_proposal { proposal_id });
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
                    fee_amount: genesis::core_const::calculate_onchain_fee(0),
                    timing: genesis::core_const::FeeTiming::Outer,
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
                entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
                &fixture_seat_wallets(COUNTRY_CB[0].cid_number),
            );
            use onchain::CallFeeRoute;

            let (p1, _) = sr25519::Pair::generate();
            let (p2, _) = sr25519::Pair::generate();
            let signer1 = MultiSigner::from(p1.public());
            let who: AccountId = signer1.into_account();
            let admin2: AccountId = MultiSigner::from(p2.public()).into_account();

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
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: genesis::core_const::calculate_onchain_fee(0),
                    timing: genesis::core_const::FeeTiming::Outer,
                    payer_account_id: who.clone(),
                }
            );

            let nrc_admin = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
            let close_call = RuntimeCall::PublicEntity(
                publicentity::pallet::Call::close_institution_account {
                    cid_number: COUNTRY_CB[0].cid_number.as_bytes().to_vec().try_into().expect("NRC CID fits"),
                    request_id: None,
                    institution_account_id: AccountId::new(COUNTRY_CB[0].main_account),
                },
            );
            let close_kind =
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                    &nrc_admin,
                    &close_call,
                );
            assert_eq!(
                close_kind,
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: genesis::core_const::calculate_onchain_fee(0),
                    timing: genesis::core_const::FeeTiming::Outer,
                    payer_account_id: nrc_admin.clone(),
                }
            );

            let institution =
                AccountId::new(genesis::cid::country::country_cb::COUNTRY_CB[0].main_account);
            let transfer_call = RuntimeCall::Multisig(multisig::Call::start_payment {
                payment: entitybase::payment::InstitutionPayment {
                kind: entitybase::payment::InstitutionPaymentKind::Native,
                institution: COUNTRY_CB[0]
                        .cid_number
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .expect("NRC CID fits"),
                source: institution,
                recipient: AccountId::new([79u8; 32]),
                amount: 88_888,
                remark: frame_support::BoundedVec::default(),
                }
            });
            let transfer_kind =
                <RuntimeFeeRouter as CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(
                    &nrc_admin,
                    &transfer_call,
                );
            assert_eq!(
                transfer_kind,
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: genesis::core_const::calculate_onchain_fee(0),
                    timing: genesis::core_const::FeeTiming::Outer,
                    payer_account_id: nrc_admin.clone(),
                }
            );
        });
    }

    #[test]
    fn offbank_withdraw_requires_open_account() {
        use onchain::CallFeeRoute;
        use genesis::core_const::{FeeRoute, FeeTiming};
        new_test_ext().execute_with(|| {
            let signer = ordinary_account();
            let offbank: offbank::InstitutionCidNumber =
                b"GD001-SCB05-000000002-2026".to_vec().try_into().unwrap();
            let call = RuntimeCall::Offbank(offbank::Call::withdraw {
                offbank_cid: offbank.clone(), amount: 1_000,
                approval: offbank::Approval {
                    deposit_id: 1, withdraw_id: 1, max_fee: 10, expires_at: 10,
                    actor_role_code: Default::default(), signer: signer.clone(), debits: Default::default(), signature: vec![0; 64].try_into().unwrap(),
                },
            });
            assert_eq!(RuntimeFeeRouter::fee_route(&signer, &call), FeeRoute::Reject);
            let name: privateentity::AccountNameOf<Runtime> =
                offbank::offbank_check::ACCOUNT_NAME_CLEARING
                    .to_vec()
                    .try_into()
                    .unwrap();
            let source = clearing_account();
            privateentity::InstitutionAccounts::<Runtime>::insert(
                &offbank,
                &name,
                privateentity::InstitutionAccountInfo {
                    account_id: source.clone(),
                    initial_balance: 0,
                    created_at: 1,
                },
            );
            offbank::Accounts::<Runtime>::insert(offbank, &signer, offbank::Account::default());
            assert_eq!(
                RuntimeFeeRouter::fee_route(&signer, &call),
                FeeRoute::Onchain {
                    fee_amount: 10,
                    payer_account_id: source,
                    timing: FeeTiming::Execution,
                }
            );
            assert!(RuntimeCallFilter::contains(&call));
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
                    let expected = genesis::core_const::calculate_onchain_fee(amount)
                        + if remark.is_empty() {
                            0
                        } else {
                            genesis::core_const::FLAT_FEE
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
                        Some((who.clone(), genesis::core_const::ONCHAIN_MIN_FEE))
                    );
                }
            }
        });
    }

    #[test]
    fn multisig_execution_charger_uses_existing_payer_and_shared_remark_fee() {
        use genesis::core_const::OnchainFeeCharger;
        type Charger = onchain::OnchainExecutionFeeCharger<
            Runtime,
            Balances,
            crate::configs::OnchainExecutionFeeDistributor,
        >;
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

    /// 跨链费用API、外层路由和原链上公式必须完全一致，报价不扣款。 / Cross-chain API quotes and the outer route must match the existing fee formula without charging.
    #[test]
    fn crosschain_fee_api_reuses_native_transfer_policy_and_execution_timing() {
        use onchain::CallFeeRoute;
        new_test_ext().execute_with(|| {
            let local = Hash::from(genesis::genesis::GENESIS_HASH);
            frame_system::BlockHash::<Runtime>::insert(0u32, local);
            let who = AccountId::new([63; 32]);
            let _ = Balances::deposit_creating(&who, 1_000_000);
            let before = Balances::free_balance(&who);
            let call = RuntimeCall::CrossChain(crosschain::Call::send {
                destination: Hash::repeat_byte(4),
                asset_origin: local,
                recipient: AccountId::new([64; 32]),
                amount: 100_000,
                expires_at: u64::MAX,
            });
            assert_eq!(CrossChain::quote_fee(local, 100_000).unwrap(), 100);
            assert!(matches!(
                RuntimeFeeRouter::fee_route(&who, &call),
                genesis::core_const::FeeRoute::Onchain {
                    fee_amount: 100,
                    timing: genesis::core_const::FeeTiming::Execution,
                    ..
                }
            ));
            let bytes = crate::apis::api::dispatch(
                "CrossChainFeeApi_quote_fee",
                &(local, 100_000u128).encode(),
            )
            .unwrap();
            assert_eq!(
                Result::<u128, sp_runtime::DispatchError>::decode(&mut bytes.as_slice()).unwrap(),
                Ok(100)
            );
            assert!(CrossChain::quote_fee(local, 0).is_err());
            assert_eq!(Balances::free_balance(&who), before);
            assert!(!System::events().iter().any(|e| matches!(
                e.event,
                RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { .. })
            )));
        });
    }
}

#[test]
fn offbank_protects_first_personal_credit_and_checks_institution_destination() {
    use offbank::offbank_check::CidAccountQuery;
    new_test_ext().execute_with(|| {
        let wallet = AccountId::new([0xce; 32]);
        let cid = fixture_person(&wallet, "CTZN");
        let pay = AccountId::new(genesis::accounts::derive_personal_pay_account(&cid, CC58Prefix::get()).unwrap());
        let subject = offbank::Recipient::Person(cid.clone());
        assert!(!MultisigCidAccountQuery::accept_pay_account(&subject, &wallet));
        assert!(MultisigCidAccountQuery::accept_pay_account(&subject, &pay));
        assert_eq!(citizenpay::PersonalRecipientsByAccount::<Runtime>::get(&pay), Some(cid));
        assert!(!RuntimeInstitutionAsset::can_spend(&pay, InstitutionAssetAction::L3DepositIn));
        let offbank = &COUNTRY_CB[0];
        let institution = offbank::Recipient::Institution(test_cid_number(offbank.cid_number.as_bytes()));
        assert!(MultisigCidAccountQuery::accept_pay_account(&institution, &AccountId::new(offbank.pay_account)));
        assert!(!MultisigCidAccountQuery::accept_pay_account(&institution, &AccountId::new(offbank.main_account)));
    });
}

#[test]
fn offbank_requires_registered_joint_stock_or_direct_branch() {
    use offbank::offbank_check::{CidAccountQuery, ACCOUNT_NAME_MAIN, ACCOUNT_NAME_CLEARING};
    use privateentity::{AccountNameOf, CidNumberOf, Institutions, InstitutionRegistrarByCid,
        InstitutionAccounts, AccountRegisteredCid, RegisteredParent, SelfRegistrations};
    new_test_ext().execute_with(|| {
        let office: CidNumberOf<Runtime> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        let offbank = |kind: &str, id: u8| {
            let cid: CidNumberOf<Runtime> = real_cid_number(kind, kind, "1").try_into().unwrap();
            let info: privateentity::InstitutionInfoOf<Runtime> = entitybase::InstitutionInfo {
                institution_code: kind.as_bytes().try_into().unwrap(), created_at: 1,
                full_name: Default::default(), short_name: Default::default(),
                full_name_zh: Default::default(), short_name_zh: Default::default(),
                full_name_en: Default::default(), short_name_en: Default::default(),
                town_code: Default::default(), legal_representative: None,
            };
            Institutions::<Runtime>::insert(&cid, info);
            InstitutionRegistrarByCid::<Runtime>::insert(&cid, &office);
            for (i, name) in [ACCOUNT_NAME_MAIN, ACCOUNT_NAME_CLEARING].into_iter().enumerate() {
                let account_id = AccountId::new([id+i as u8;32]);
                let name: AccountNameOf<Runtime> = name.to_vec().try_into().unwrap();
                InstitutionAccounts::<Runtime>::insert(&cid, &name, entitybase::InstitutionAccountInfo {
                    account_id: account_id.clone(), initial_balance: 0, created_at: 1,
                });
                AccountRegisteredCid::<Runtime>::insert(account_id, entitybase::RegisteredInstitution {
                    cid_number: cid.clone(), account_name: name,
                });
            }
            (cid, AccountId::new([id;32]))
        };
        let eligible = MultisigCidAccountQuery::is_offbank_eligible;
        let (company, main) = offbank("SFGF", 101);
        let (branch, sub) = offbank("UNIN", 103);
        let (other, ordinary) = offbank("SFLP", 105);
        assert!(eligible(&main));
        assert!(!eligible(&ordinary));
        assert!(!eligible(&sub));
        RegisteredParent::<Runtime>::insert(&branch, other);
        assert!(!eligible(&sub));
        RegisteredParent::<Runtime>::insert(&branch, &company);
        assert!(eligible(&sub));
        SelfRegistrations::<Runtime>::insert(&company, None::<CidNumberOf<Runtime>>);
        assert!(!eligible(&main) && !eligible(&sub));
        SelfRegistrations::<Runtime>::remove(&company);
        SelfRegistrations::<Runtime>::insert(&branch, Some(company.clone()));
        assert!(!eligible(&sub));
        AccountRegisteredCid::<Runtime>::remove(AccountId::new([102;32]));
        assert!(!eligible(&main));
    });
}

#[test]
fn offbank_operating_fee_charges_only_the_reserve() {
    use frame_support::traits::fungible::Mutate;
    use genesis::core_const::OnchainFeeCharger;
    new_test_ext().execute_with(|| {
        register_clearing_account();
        let source = clearing_account();
        let pay = reserved_pay_account();
        let before = Balances::set_balance(&source, offbank::solvency::MIN_CAPITAL);
        let untouched = Balances::free_balance(&pay);
        let charged =
            <Runtime as offbank::Config>::OnchainFeeCharger::charge(&source, 1, false).unwrap();
        assert_eq!(charged, 10);
        assert_eq!(Balances::free_balance(&source), before - charged);
        assert_eq!(Balances::free_balance(&pay), untouched);
        assert_eq!(
            System::events()
                .iter()
                .filter(|record| matches!(&record.event,
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {account_id,fee})
                if account_id == &source && *fee == charged))
                .count(),
            1
        );
        assert!(!offbank::solvency::can_withdraw(before - charged, 0, 1));
    });
}
