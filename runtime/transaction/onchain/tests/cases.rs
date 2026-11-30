//! 验证转账及备注事件、费用路由、指定付款人和输入边界。 / Verify transfer and note events, fee routing, designated payer and input boundaries.

#![cfg(test)]

use super::*;

#[test]
fn transfer_with_remark_moves_balance_and_emits_bound_remark() {
    new_test_ext().execute_with(|| {
        let from = account(1);
        let beneficiary_account_id = account(2);
        let remark = crate::pallet::TransferRemarkOf::<Test>::try_from(
            "美西已深夜，美东在庆国庆，中华联邦创世！"
                .as_bytes()
                .to_vec(),
        )
        .expect("remark should fit 99 bytes");

        assert_ok!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(from.clone()),
            beneficiary_account_id.clone(),
            123,
            remark.clone(),
        ));

        assert_eq!(Balances::free_balance(&from), 767);
        assert_eq!(Balances::free_balance(&beneficiary_account_id), 1_123);
        assert!(System::events().iter().any(|record| matches!(
            &record.event,
            RuntimeEvent::Onchain(pallet::Event::TransferWithRemark {
                from_account_id: event_from,
                beneficiary_account_id: event_beneficiary,
                amount,
                remark: event_remark,
            }) if event_from == &from
                && event_beneficiary == &beneficiary_account_id
                && *amount == 123
                && event_remark == &remark
        )));
    });
}

#[test]
fn transfer_with_remark_rejects_invalid_transfer_and_caps_remark_bytes() {
    new_test_ext().execute_with(|| {
        let remark = crate::pallet::TransferRemarkOf::<Test>::try_from(b"ok".to_vec())
            .expect("short remark should fit");

        assert_noop!(
            Onchain::transfer_with_remark(
                RuntimeOrigin::signed(account(1)),
                account(2),
                0,
                remark.clone(),
            ),
            pallet::Error::<Test>::ZeroAmount
        );
        assert_noop!(
            Onchain::transfer_with_remark(
                RuntimeOrigin::signed(account(1)),
                account(1),
                1,
                remark,
            ),
            pallet::Error::<Test>::SelfTransferNotAllowed
        );
        assert!(
            crate::pallet::TransferRemarkOf::<Test>::try_from(vec![b'a'; 100]).is_err(),
            "ordinary transfer remark must be capped at 99 bytes",
        );
    });
}

#[test]
fn charge_details_handles_all_fee_routes() {
    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();

        let (payer_account_id, fee) =
            charge_details::<Test, Balances, FeeRouteOnchain>(&who, &call, &info, 0)
                .expect("onchain route")
                .expect("onchain route must charge");
        assert_eq!(payer_account_id, who);
        assert_eq!(fee, 50);

        let (_, vote_fee) =
            charge_details::<Test, Balances, FeeRouteVote>(&account(1), &call, &info, 0)
                .expect("vote route")
                .expect("vote route must charge");
        assert_eq!(vote_fee, 100);

        assert!(
            charge_details::<Test, Balances, FeeRouteOffchain>(&account(1), &call, &info, 0,)
                .expect("offchain route")
                .is_none()
        );
        assert!(
            charge_details::<Test, Balances, FeeRouteFree>(&account(1), &call, &info, 0,)
                .expect("free route")
                .is_none()
        );

        let reject_err =
            charge_details::<Test, Balances, FeeRouteReject>(&account(1), &call, &info, 0)
                .expect_err("reject route must fail");
        assert_eq!(reject_err, InvalidTransaction::Call.into());

        let tip_err =
            charge_details::<Test, Balances, FeeRouteOnchain>(&account(1), &call, &info, 1)
                .expect_err("non-zero tip must fail before charging");
        assert_eq!(tip_err, InvalidTransaction::Payment.into());
    });
}

#[test]
fn withdraw_and_can_withdraw_use_explicit_signer_payer_and_min_fee() {
    type Adapter = OnchainChargeAdapter<Balances, (), FeeRouteTinyOnchain>;

    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();

        assert_ok!(<Adapter as OnChargeTransaction<Test>>::can_withdraw_fee(
            &who, &call, &info, 0, 0
        ));

        let liq = <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, 0, 0)
            .expect("withdraw should succeed")
            .expect("non-zero fee must return liquidity info");

        assert_eq!(Balances::free_balance(who), 990);
        assert_eq!(liq.peek(), 10);
    });
}

#[test]
fn ordinary_transfer_remark_charges_once_in_quote_precheck_and_withdrawal() {
    type Adapter = OnchainChargeAdapter<Balances, (), FeeRouteTinyOnchain>;
    for remark in [
        vec![],
        b"a".to_vec(),
        "中".as_bytes().to_vec(),
        b" ".to_vec(),
        b"\n".to_vec(),
        vec![b'a'; 99],
    ] {
        new_test_ext().execute_with(|| {
            let who = account(1);
            let extra = if remark.is_empty() { 0 } else { primitives::fee_policy::FLAT_FEE };
            let expected = primitives::fee_policy::ONCHAIN_MIN_FEE + extra;
            let call = RuntimeCall::Onchain(pallet::Call::transfer_with_remark {
                beneficiary_account_id: account(2), amount: 1,
                remark: remark.try_into().unwrap(),
            });
            let info = call.get_dispatch_info();
            for _ in 0..2 {
                assert_eq!(charge_details::<Test, Balances, FeeRouteTinyOnchain>(&who, &call, &info, 0).unwrap(), Some((who.clone(), expected)));
                assert_ok!(<Adapter as OnChargeTransaction<Test>>::can_withdraw_fee(&who, &call, &info, 0, 0));
                assert_eq!(Balances::free_balance(&who), 1_000);
            }
            let credit = <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, 0, 0).unwrap().unwrap();
            assert_eq!(credit.peek(), expected);
            assert_eq!(Balances::free_balance(&who), 1_000 - expected);
            assert!(System::events().iter().any(|event| matches!(&event.event,
                RuntimeEvent::Onchain(pallet::Event::FeePaid { account_id, fee }) if account_id == &who && *fee == expected)));
            // 差一分必须拒绝，恰好留下 ED 时可支付；报价与预检不扣款。 / One point shorter must be rejected, and it can be paid when ED is left; no deduction will be deducted for quotation and pre-inspection.
            drop(credit);
            use frame_support::traits::fungible::Mutate;
            <Balances as Mutate<AccountId32>>::set_balance(&who, expected);
            assert!(<Adapter as OnChargeTransaction<Test>>::can_withdraw_fee(&who, &call, &info, 0, 0).is_err());
            <Balances as Mutate<AccountId32>>::set_balance(&who, expected + 1);
            assert_ok!(<Adapter as OnChargeTransaction<Test>>::can_withdraw_fee(&who, &call, &info, 0, 0));
        });
    }
}

#[test]
fn withdraw_uses_explicit_route_payer() {
    type Adapter = OnchainChargeAdapter<Balances, (), FeeRouteTinyAccount2>;

    new_test_ext().execute_with(|| {
        let who = account(1);
        let payer_account_id = account(2);
        let call = sample_call();
        let info = call.get_dispatch_info();

        let _ = <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, 0, 0)
            .expect("withdraw should succeed")
            .expect("non-zero fee must return liquidity info");

        assert_eq!(Balances::free_balance(who), 1_000);
        assert_eq!(Balances::free_balance(payer_account_id), 990);
    });
}

#[test]
fn execution_charger_uses_same_formula_exact_payer_and_ed_rule() {
    use primitives::fee_policy::OnchainFeeCharger;
    type Charger = OnchainExecutionFeeCharger<Test, Balances, ()>;

    for (has_remark, expected) in [(false, 50), (true, 150)] {
        new_test_ext().execute_with(|| {
            let payer_account_id = account(1);
            let unrelated_signer = account(2);
            let payer_before = Balances::free_balance(&payer_account_id);
            let signer_before = Balances::free_balance(&unrelated_signer);

            let fee = Charger::charge(&payer_account_id, 50_000, has_remark)
                .expect("explicit payer_account_id can pay execution fee");
            assert_eq!(fee, expected);
            assert_eq!(
                Balances::free_balance(&payer_account_id),
                payer_before - fee
            );
            assert_eq!(Balances::free_balance(&unrelated_signer), signer_before);
            assert!(System::events().iter().any(|record| matches!(
                &record.event,
                RuntimeEvent::Onchain(pallet::Event::FeePaid {
                    account_id,
                    fee: actual_fee
                }) if account_id == &payer_account_id && *actual_fee == expected
            )));

            let poor = account(3);
            let poor_before = Balances::free_balance(&poor);
            assert!(Charger::charge(&poor, 1, has_remark).is_err());
            // 扣款失败必须保持原账户余额不变，也绝不能转向无关签名者代付。 / If the deduction fails, the balance of the original account must be kept unchanged, and it must not turn to the unrelated signatory to pay.
            assert_eq!(Balances::free_balance(&poor), poor_before);
            assert_eq!(Balances::free_balance(&unrelated_signer), signer_before);
        });
    }
}

#[test]
fn withdraw_no_amount_without_tip_returns_none_and_no_fee_paid_event() {
    type Adapter = OnchainChargeAdapter<Balances, (), FeeRouteFree>;

    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let issuance_before = Balances::total_issuance();

        let liquidity =
            <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, 0, 0)
                .expect("zero-fee withdraw should succeed");

        assert!(liquidity.is_none());
        assert_eq!(Balances::free_balance(who), 1_000);
        assert_eq!(Balances::total_issuance(), issuance_before);
        assert!(!has_fee_paid_event());
    });
}

#[test]
fn can_withdraw_and_withdraw_fail_when_insufficient_balance() {
    type Adapter = OnchainChargeAdapter<Balances, (), FeeRouteTinyOnchain>;

    new_test_ext().execute_with(|| {
        let poor = account(3);
        let call = sample_call();
        let info = call.get_dispatch_info();

        assert!(<Adapter as OnChargeTransaction<Test>>::can_withdraw_fee(
            &poor, &call, &info, 0, 0
        )
        .is_err());

        assert!(
            <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&poor, &call, &info, 0, 0)
                .is_err()
        );
    });
}

#[test]
fn fee_router_distributes_to_bound_author_reward_account_and_nrc_and_safety_fund() {
    new_test_ext().execute_with(|| {
        let payer_account_id = account(1);
        let miner = account(9);
        let reward_account_id = account(8);
        let nrc = MockNrcAccountProvider::nrc_account().expect("nrc account must exist");
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let issuance_before = Balances::total_issuance();
        let total_fee = 100u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc = if nrc_percent.saturating_add(safety_fund_percent) == 0 {
            0
        } else {
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent)
        };
        let expected_safety_fund = remainder.saturating_sub(expected_nrc);

        fullnodeissue::RewardAccountIdByMiner::<Test>::insert(&miner, &reward_account_id);
        MOCK_AUTHOR.with(|v| *v.borrow_mut() = Some(miner.clone()));

        let credit = <Balances as Balanced<AccountId32>>::withdraw(
            &payer_account_id,
            100,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .expect("payer_account_id should have enough balance");

        OnchainFeeRouter::<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >::on_nonzero_unbalanced(credit);

        assert_eq!(Balances::free_balance(payer_account_id), 900);
        assert_eq!(
            Balances::free_balance(&reward_account_id),
            expected_fullnode
        );
        assert_eq!(Balances::free_balance(&nrc), expected_nrc);
        assert_eq!(Balances::free_balance(&safety_fund), expected_safety_fund);
        // 所有手续费都已分配到各账户，无销毁。 / All handling fees have been allocated to each account, and there is no destruction.
        assert_eq!(Balances::total_issuance(), issuance_before);
    });
}

#[test]
fn fee_router_burns_fullnode_share_when_author_not_bound() {
    new_test_ext().execute_with(|| {
        let payer_account_id = account(1);
        let miner = account(7);
        let missing_reward_account_id = account(6);
        let nrc = MockNrcAccountProvider::nrc_account().expect("nrc account must exist");
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let issuance_before = Balances::total_issuance();
        let total_fee = 100u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc = if nrc_percent.saturating_add(safety_fund_percent) == 0 {
            0
        } else {
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent)
        };
        let expected_safety_fund = remainder.saturating_sub(expected_nrc);
        // 无作者奖励账户时：全节点分成销毁，NRC 和安全基金正常分配。 / When there is no author's reward account: the whole node is divided and destroyed, and NRC and safety fund are distributed normally.
        let expected_burn = expected_fullnode;

        MOCK_AUTHOR.with(|v| *v.borrow_mut() = Some(miner.clone()));
        assert_eq!(
            fullnodeissue::RewardAccountIdByMiner::<Test>::get(&miner),
            None
        );

        let credit = <Balances as Balanced<AccountId32>>::withdraw(
            &payer_account_id,
            100,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .expect("payer_account_id should have enough balance");

        OnchainFeeRouter::<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >::on_nonzero_unbalanced(credit);

        assert_eq!(Balances::free_balance(payer_account_id), 900);
        assert_eq!(Balances::free_balance(missing_reward_account_id), 0);
        assert_eq!(Balances::free_balance(&nrc), expected_nrc);
        assert_eq!(Balances::free_balance(&safety_fund), expected_safety_fund);
        assert_eq!(Balances::total_issuance(), issuance_before - expected_burn);
        assert!(has_fee_share_burn_event(
            pallet::BurnReason::RewardAccountUnbound,
            expected_burn
        ));
    });
}

#[test]
fn fee_router_burns_fullnode_share_when_author_not_found() {
    new_test_ext().execute_with(|| {
        let payer_account_id = account(1);
        let nrc = MockNrcAccountProvider::nrc_account().expect("nrc account must exist");
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let issuance_before = Balances::total_issuance();
        let total_fee = 100u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc = if nrc_percent.saturating_add(safety_fund_percent) == 0 {
            0
        } else {
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent)
        };
        let expected_safety_fund = remainder.saturating_sub(expected_nrc);
        // 无作者时：全节点分成销毁，NRC 和安全基金正常分配。 / When there is no author: the whole node is divided into destruction, and NRC and safety fund are distributed normally.
        let expected_burn = expected_fullnode;

        MOCK_AUTHOR.with(|v| *v.borrow_mut() = None);
        let credit = <Balances as Balanced<AccountId32>>::withdraw(
            &payer_account_id,
            total_fee,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .expect("payer_account_id should have enough balance");

        OnchainFeeRouter::<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >::on_nonzero_unbalanced(credit);

        assert_eq!(Balances::free_balance(payer_account_id), 900);
        assert_eq!(Balances::free_balance(&nrc), expected_nrc);
        assert_eq!(Balances::free_balance(&safety_fund), expected_safety_fund);
        assert_eq!(Balances::total_issuance(), issuance_before - expected_burn);
        assert!(has_fee_share_burn_event(
            pallet::BurnReason::AuthorMissing,
            expected_burn
        ));
    });
}

#[test]
fn fee_router_burns_nrc_share_when_nrc_account_missing() {
    new_test_ext().execute_with(|| {
        let payer_account_id = account(1);
        let miner = account(9);
        let reward_account_id = account(8);
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let issuance_before = Balances::total_issuance();
        let total_fee = 100u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        // NRC 账户缺失时：NRC 份额的 nrc_credit 被 drop（销毁），安全基金正常分配。 / When the NRC account is missing: the nrc_credit of the NRC share is dropped (destroyed), and the safety fund is distributed normally.
        let expected_nrc_for_split = if nrc_percent.saturating_add(safety_fund_percent) == 0 {
            0
        } else {
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent)
        };
        let expected_safety_fund = remainder.saturating_sub(expected_nrc_for_split);
        let expected_burn = expected_nrc_for_split;

        fullnodeissue::RewardAccountIdByMiner::<Test>::insert(&miner, &reward_account_id);
        MOCK_AUTHOR.with(|v| *v.borrow_mut() = Some(miner.clone()));
        let credit = <Balances as Balanced<AccountId32>>::withdraw(
            &payer_account_id,
            total_fee,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .expect("payer_account_id should have enough balance");

        OnchainFeeRouter::<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProviderNone,
            MockSafetyFundAccountProvider,
        >::on_nonzero_unbalanced(credit);

        assert_eq!(Balances::free_balance(payer_account_id), 900);
        assert_eq!(
            Balances::free_balance(&reward_account_id),
            expected_fullnode
        );
        assert_eq!(Balances::free_balance(&safety_fund), expected_safety_fund);
        assert_eq!(Balances::total_issuance(), issuance_before - expected_burn);
        assert!(has_fee_share_burn_event(
            pallet::BurnReason::NrcMissing,
            expected_burn
        ));
    });
}

#[test]
fn fee_router_burns_fullnode_share_when_reward_account_id_resolve_fails() {
    new_test_ext().execute_with(|| {
        let payer_account_id = account(1);
        let miner = account(9);
        let reward_account_id = account(8);
        let nrc = MockNrcAccountProvider::nrc_account().expect("nrc account must exist");
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let total_fee = 50u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc =
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent);
        let expected_safety_fund = remainder.saturating_sub(expected_nrc);

        TestExistentialDeposit::set(100);
        // 只让全节点奖励账户保持未创建状态，确保本用例命中 fullnode resolve 失败。 / Only keep the full node reward account uncreated to ensure that this use case fails to hit the fullnode resolve.
        let _ = Balances::deposit_creating(&nrc, 100);
        let _ = Balances::deposit_creating(&safety_fund, 100);
        let issuance_before = Balances::total_issuance();
        fullnodeissue::RewardAccountIdByMiner::<Test>::insert(&miner, &reward_account_id);
        MOCK_AUTHOR.with(|v| *v.borrow_mut() = Some(miner));
        let credit = <Balances as Balanced<AccountId32>>::withdraw(
            &payer_account_id,
            total_fee,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .expect("payer_account_id should have enough balance");

        OnchainFeeRouter::<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >::on_nonzero_unbalanced(credit);

        assert_eq!(Balances::free_balance(payer_account_id), 950);
        assert_eq!(Balances::free_balance(&reward_account_id), 0);
        assert_eq!(Balances::free_balance(&nrc), 100 + expected_nrc);
        assert_eq!(
            Balances::free_balance(&safety_fund),
            100 + expected_safety_fund
        );
        assert_eq!(
            Balances::total_issuance(),
            issuance_before - expected_fullnode
        );
        assert!(has_fee_share_burn_event(
            pallet::BurnReason::FullnodeResolveFailed,
            expected_fullnode
        ));
        TestExistentialDeposit::set(1);
    });
}

struct MockNrcAccountProviderResolveFail;
impl NrcAccountProvider<AccountId32> for MockNrcAccountProviderResolveFail {
    fn nrc_account() -> Option<AccountId32> {
        Some(account(42))
    }
}

#[test]
fn fee_router_burns_nrc_share_when_resolve_fails() {
    new_test_ext().execute_with(|| {
        let payer_account_id = account(1);
        let miner = account(9);
        let reward_account_id = account(8);
        let nrc = MockNrcAccountProviderResolveFail::nrc_account()
            .expect("nrc account must exist for resolve failure test");
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let total_fee = 500u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc =
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent);
        let expected_safety_fund = remainder.saturating_sub(expected_nrc);
        // NRC resolve 失败（ED 过高），NRC 份额销毁；安全基金正常分配。 / NRC resolve failed (ED is too high), NRC share is destroyed; safety fund is distributed normally.
        let expected_burn = expected_nrc;

        TestExistentialDeposit::set(100);
        // 本用例只验证 NRC 新账户低于 ED 时被销毁； / This use case only verifies that the new NRC account is destroyed when it is lower than ED;
        // 安全基金账户先置为已存在账户，避免同样低于 ED 的份额也被销毁。 / The safety fund account is set up as an existing account first to avoid the destruction of the share that is also lower than ED.
        let safety_fund_initial = 100;
        let _ = Balances::deposit_creating(&safety_fund, safety_fund_initial);
        let issuance_before = Balances::total_issuance();
        fullnodeissue::RewardAccountIdByMiner::<Test>::insert(&miner, &reward_account_id);
        MOCK_AUTHOR.with(|v| *v.borrow_mut() = Some(miner));
        let credit = <Balances as Balanced<AccountId32>>::withdraw(
            &payer_account_id,
            total_fee,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .expect("payer_account_id should have enough balance");

        OnchainFeeRouter::<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProviderResolveFail,
            MockSafetyFundAccountProvider,
        >::on_nonzero_unbalanced(credit);

        assert_eq!(Balances::free_balance(payer_account_id), 500);
        assert_eq!(
            Balances::free_balance(&reward_account_id),
            expected_fullnode
        );
        assert_eq!(Balances::free_balance(&nrc), 0);
        assert_eq!(
            Balances::free_balance(&safety_fund),
            safety_fund_initial + expected_safety_fund
        );
        assert_eq!(Balances::total_issuance(), issuance_before - expected_burn);
        assert!(has_fee_share_burn_event(
            pallet::BurnReason::NrcResolveFailed,
            expected_burn
        ));
        assert!(expected_nrc < 100, "nrc share should stay below high ED");
        TestExistentialDeposit::set(1);
    });
}

#[test]
fn fee_router_burns_safety_fund_share_when_resolve_fails() {
    new_test_ext().execute_with(|| {
        let payer_account_id = account(1);
        let miner = account(9);
        let reward_account_id = account(8);
        let nrc = MockNrcAccountProvider::nrc_account().expect("nrc account must exist");
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let total_fee = 500u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc =
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent);
        let expected_safety_fund = remainder.saturating_sub(expected_nrc);

        TestExistentialDeposit::set(100);
        // 全节点奖励账户与 NRC 账户先置为已存在账户，只让安全基金新账户低于 ED。 / The full-node reward account and NRC account are set as existing accounts first, and only the safety fund new account is lower than ED.
        let _ = Balances::deposit_creating(&reward_account_id, 100);
        let _ = Balances::deposit_creating(&nrc, 100);
        let issuance_before = Balances::total_issuance();
        fullnodeissue::RewardAccountIdByMiner::<Test>::insert(&miner, &reward_account_id);
        MOCK_AUTHOR.with(|v| *v.borrow_mut() = Some(miner));
        let credit = <Balances as Balanced<AccountId32>>::withdraw(
            &payer_account_id,
            total_fee,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .expect("payer_account_id should have enough balance");

        OnchainFeeRouter::<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >::on_nonzero_unbalanced(credit);

        assert_eq!(Balances::free_balance(payer_account_id), 500);
        assert_eq!(
            Balances::free_balance(&reward_account_id),
            100 + expected_fullnode
        );
        assert_eq!(Balances::free_balance(&nrc), 100 + expected_nrc);
        assert_eq!(Balances::free_balance(&safety_fund), 0);
        assert_eq!(
            Balances::total_issuance(),
            issuance_before - expected_safety_fund
        );
        assert!(has_fee_share_burn_event(
            pallet::BurnReason::SafetyFundResolveFailed,
            expected_safety_fund
        ));
        TestExistentialDeposit::set(1);
    });
}

#[test]
fn correct_and_deposit_does_not_refund_overpayment() {
    type Adapter = OnchainChargeAdapter<
        Balances,
        OnchainFeeRouter<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProviderNone,
            MockSafetyFundAccountProvider,
        >,
        FeeRouteOnchain,
    >;

    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let issuance_before = Balances::total_issuance();
        let total_fee = 50u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc_split = if nrc_percent.saturating_add(safety_fund_percent) == 0 {
            0
        } else {
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent)
        };
        let expected_safety_fund = remainder.saturating_sub(expected_nrc_split);
        // 无作者 + 无 NRC 账户：全节点分成和 NRC 分成销毁，安全基金正常分配。 / No author + no NRC account: full node share and NRC share are destroyed, and the safety fund is distributed normally.
        let expected_burn = total_fee.saturating_sub(expected_safety_fund);

        MOCK_AUTHOR.with(|v| *v.borrow_mut() = None);
        let liquidity =
            <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, 0, 0)
                .expect("withdraw should succeed");
        assert_eq!(Balances::free_balance(&who), 950);

        assert_ok!(
            <Adapter as OnChargeTransaction<Test>>::correct_and_deposit_fee(
                &who,
                &info,
                &Default::default(),
                1, // 假设修正后的费用极低；适配器有意忽略该值。 / pretend corrected fee is tiny; adapter intentionally ignores it
                0,
                liquidity,
            )
        );

        assert_eq!(Balances::free_balance(&who), 950);
        assert_eq!(Balances::free_balance(&safety_fund), expected_safety_fund);
        assert_eq!(Balances::total_issuance(), issuance_before - expected_burn);
        assert_eq!(
            fee_share_burn_event_count(pallet::BurnReason::AuthorMissing, expected_fullnode),
            1
        );
        assert_eq!(
            fee_share_burn_event_count(pallet::BurnReason::NrcMissing, expected_nrc_split),
            1
        );
    });
}

#[test]
fn correct_and_deposit_fee_none_is_noop() {
    type Adapter = OnchainChargeAdapter<
        Balances,
        OnchainFeeRouter<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >,
        FeeRouteOnchain,
    >;

    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let issuance_before = Balances::total_issuance();
        let balance_before = Balances::free_balance(&who);

        assert_ok!(
            <Adapter as OnChargeTransaction<Test>>::correct_and_deposit_fee(
                &who,
                &info,
                &Default::default(),
                0,
                0,
                None,
            )
        );

        assert_eq!(Balances::free_balance(&who), balance_before);
        assert_eq!(Balances::total_issuance(), issuance_before);
        assert!(!has_fee_paid_event());
    });
}

#[test]
fn nonzero_tip_is_rejected_without_deducting_or_distributing() {
    type Adapter = OnchainChargeAdapter<
        Balances,
        OnchainFeeRouter<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >,
        FeeRouteTinyOnchain,
    >;

    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let balance_before = Balances::free_balance(&who);
        let result = <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, 0, 5);
        assert_eq!(
            result.expect_err("non-zero tip must fail"),
            InvalidTransaction::Payment.into()
        );
        assert_eq!(Balances::free_balance(who), balance_before);
        assert_eq!(fee_share_burn_event_total(), 0);
    });
}

#[test]
fn charge_transaction_amount_path_routes_fee_to_all_accounts() {
    type Adapter = OnchainChargeAdapter<
        Balances,
        OnchainFeeRouter<
            Test,
            Balances,
            MockFindAuthor,
            MockNrcAccountProvider,
            MockSafetyFundAccountProvider,
        >,
        FeeRouteOnchain,
    >;

    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let miner = account(9);
        let reward_account_id = account(8);
        let nrc = MockNrcAccountProvider::nrc_account().expect("nrc account must exist");
        let safety_fund = AccountId32::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);

        fullnodeissue::RewardAccountIdByMiner::<Test>::insert(&miner, &reward_account_id);
        MOCK_AUTHOR.with(|v| *v.borrow_mut() = Some(miner));

        // FeeRouteOnchain 固定返回 50_000 分,链上资金交易费率 0.1%,应扣 50 分。 / FeeRouteOnchain returns 50_000 points, and the on-chain fund transaction rate is 0.1%, and 50 points should be deducted.
        let total_fee = 50u128;
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT as u128;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT as u128;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT as u128;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        let expected_fullnode = total_fee.saturating_mul(fullnode_percent) / total_percent;
        let remainder = total_fee.saturating_sub(expected_fullnode);
        let expected_nrc = if nrc_percent.saturating_add(safety_fund_percent) == 0 {
            0
        } else {
            remainder.saturating_mul(nrc_percent) / nrc_percent.saturating_add(safety_fund_percent)
        };
        let expected_safety_fund = remainder.saturating_sub(expected_nrc);

        let liquidity =
            <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, 0, 0)
                .expect("withdraw should succeed");
        assert_eq!(Balances::free_balance(&who), 950);

        assert_ok!(
            <Adapter as OnChargeTransaction<Test>>::correct_and_deposit_fee(
                &who,
                &info,
                &Default::default(),
                total_fee,
                0,
                liquidity,
            )
        );

        assert_eq!(Balances::free_balance(&who), 950);
        assert_eq!(
            Balances::free_balance(&reward_account_id),
            expected_fullnode
        );
        assert_eq!(Balances::free_balance(&nrc), expected_nrc);
        assert_eq!(Balances::free_balance(&safety_fund), expected_safety_fund);
        assert_eq!(fee_share_burn_event_total(), 0);
        assert!(has_fee_paid_event());
    });
}

/// 下发到 metadata 的三项收费参数必须逐字等于费率库真源。 / The three charging parameters sent to metadata must be verbally equal to the true source of the rate library.
///
/// 这三个常量只为把链上收费口径带给客户端（客户端据此预估费用、做余额预检）， / These three constants are only to bring the on-chain charge caliber to the client (the client estimates the cost and pre-checks the balance accordingly),
/// 本 pallet 与任何客户端都不得另立交易费常量；本用例即是「只转发、不另立」的守卫： / This pallet and any client shall not set up a separate transaction fee constant; this use case is the guard of "forwarding only, not separately":
/// 一旦有人在 runtime 绑定处改写数字，这里立刻红。 / Once someone rewrites the number at the runtime binding, it will be popular immediately.
#[test]
fn exposed_fee_constants_forward_fee_policy_exactly() {
    use frame_support::traits::Get;

    let min_fee: u128 = <<Test as crate::pallet::Config>::OnchainMinFee as Get<u128>>::get();
    let fee_rate: sp_runtime::Perbill =
        <<Test as crate::pallet::Config>::OnchainFeeRate as Get<sp_runtime::Perbill>>::get();
    let vote_fee: u128 = <<Test as crate::pallet::Config>::FLAT_FEE as Get<u128>>::get();

    assert_eq!(min_fee, primitives::fee_policy::ONCHAIN_MIN_FEE);
    assert_eq!(fee_rate, primitives::fee_policy::ONCHAIN_FEE_RATE);
    assert_eq!(vote_fee, primitives::fee_policy::FLAT_FEE);
}

/// 多次报价必须保持整个链上状态不变，五类路由仍由原制度决定。 / Multiple quotations must keep the status of the whole chain unchanged, and the five types of routes are still determined by the original system.
#[test]
fn charge_details_is_read_only_for_existing_fee_routes() {
    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let state_before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        for _ in 0..2 {
            assert_eq!(
                charge_details::<Test, Balances, FeeRouteOnchain>(&who, &call, &info, 0),
                Ok(Some((
                    who.clone(),
                    primitives::fee_policy::calculate_onchain_fee(50_000)
                )))
            );
            assert_eq!(
                charge_details::<Test, Balances, FeeRouteVote>(&who, &call, &info, 0),
                Ok(Some((who.clone(), primitives::fee_policy::FLAT_FEE)))
            );
            assert_eq!(
                charge_details::<Test, Balances, FeeRouteTinyAccount2>(&who, &call, &info, 0),
                Ok(Some((account(2), primitives::fee_policy::ONCHAIN_MIN_FEE)))
            );
            assert_eq!(
                charge_details::<Test, Balances, FeeRouteFree>(&who, &call, &info, 0),
                Ok(None)
            );
            assert_eq!(
                charge_details::<Test, Balances, FeeRouteOffchain>(&who, &call, &info, 0),
                Ok(None)
            );
            assert_eq!(
                charge_details::<Test, Balances, FeeRouteReject>(&who, &call, &info, 0),
                Err(InvalidTransaction::Call.into())
            );
        }
        assert_eq!(
            sp_io::storage::root(sp_runtime::StateVersion::V1),
            state_before
        );
        assert!(!has_fee_paid_event());
    });
}

/// 零金额调用复用现有最低费；报价拒绝非零 tip，不能产生第二套费用规则。 / Zero amount call reuses the existing minimum fee; the quotation rejects non-zero tip, and the second set of fee rules cannot be generated.
#[test]
fn charge_details_zero_amount_keeps_minimum_fee_and_rejects_tip() {
    struct ZeroAmountFeeRoute;
    impl CallFeeRoute<AccountId32, RuntimeCall, Balance> for ZeroAmountFeeRoute {
        fn fee_route(
            who: &AccountId32,
            _call: &RuntimeCall,
        ) -> primitives::fee_policy::FeeRoute<AccountId32, Balance> {
            primitives::fee_policy::FeeRoute::Onchain {
                fee_amount: primitives::fee_policy::calculate_onchain_fee(0),
            timing: primitives::fee_policy::FeeTiming::Outer,
                payer_account_id: who.clone(),
            }
        }
    }
    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let state_before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_eq!(
            charge_details::<Test, Balances, ZeroAmountFeeRoute>(&who, &call, &info, 0),
            Ok(Some((who.clone(), primitives::fee_policy::ONCHAIN_MIN_FEE)))
        );
        assert_eq!(
            charge_details::<Test, Balances, ZeroAmountFeeRoute>(&who, &call, &info, 1),
            Err(InvalidTransaction::Payment.into())
        );
        assert_eq!(
            sp_io::storage::root(sp_runtime::StateVersion::V1),
            state_before
        );
    });
}

/// 报价中的实际付款账户和金额必须与实扣一致，签名者不能成为备用付款人。 / The actual payment account and amount in the quotation must be consistent with the actual deduction, and the signatory cannot be a backup payer.
#[test]
fn charge_details_matches_actual_payer_and_single_withdrawal() {
    type Adapter = OnchainChargeAdapter<Balances, (), FeeRouteTinyAccount2>;
    new_test_ext().execute_with(|| {
        let who = account(1);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let payer = account(2);
        let quoted = charge_details::<Test, Balances, FeeRouteTinyAccount2>(
            &who,
            &call,
            &info,
            primitives::fee_policy::TRANSACTION_TIP,
        )
        .expect("已归类调用必须能够报价")
        .expect("链上操作必须携带收费明细");
        assert_eq!(quoted.0, payer);
        let signer_before = Balances::free_balance(&who);
        let payer_before = Balances::free_balance(&payer);
        let liquidity =
            <Adapter as OnChargeTransaction<Test>>::withdraw_fee(&who, &call, &info, u128::MAX, 0)
                .expect("必须从路由中的付款账户完整扣款");
        assert_eq!(Balances::free_balance(&who), signer_before);
        assert_eq!(Balances::free_balance(&payer), payer_before - quoted.1);
        assert_ok!(
            <Adapter as OnChargeTransaction<Test>>::correct_and_deposit_fee(
                &who,
                &info,
                &Default::default(),
                0,
                0,
                liquidity,
            )
        );
        assert_eq!(Balances::free_balance(&who), signer_before);
        assert_eq!(Balances::free_balance(&payer), payer_before - quoted.1);
        let paid_count = System::events()
            .iter()
            .filter(|record| {
                matches!(
                    &record.event,
                    RuntimeEvent::Onchain(pallet::Event::FeePaid { account_id, fee })
                        if account_id == &payer && *fee == quoted.1
                )
            })
            .count();
        assert_eq!(paid_count, 1);
    });
}

/// 只读报价不是余额许可：余额不足仍由原收费器拒绝，预检不得留下扣款或事件。 / The read-only quotation is not a balance permission: if the balance is insufficient, it will still be rejected by the original charger, and the pre-inspection shall not leave deductions or events.
#[test]
fn charge_details_does_not_bypass_existing_balance_validation() {
    type Adapter = OnchainChargeAdapter<Balances, (), FeeRouteOnchain>;
    new_test_ext().execute_with(|| {
        let who = account(3);
        let call = sample_call();
        let info = call.get_dispatch_info();
        let state_before = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_eq!(
            charge_details::<Test, Balances, FeeRouteOnchain>(&who, &call, &info, 0),
            Ok(Some((
                who.clone(),
                primitives::fee_policy::calculate_onchain_fee(50_000)
            )))
        );
        assert_eq!(
            <Adapter as OnChargeTransaction<Test>>::can_withdraw_fee(&who, &call, &info, 0, 0,),
            Err(InvalidTransaction::Payment.into())
        );
        assert_eq!(
            sp_io::storage::root(sp_runtime::StateVersion::V1),
            state_before
        );
    });
}
