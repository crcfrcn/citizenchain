//! 四个调用分别测量，机构审批按达到过半并实际出款的路径执行。
use crate::{
    AccountPolicy, Call, Config, NextOrgPayoutId, OrgPayoutReceipts, OrgPayoutRequests, Pallet,
    Payments, Payout, PayoutApproval, PayoutApprovalsOf, PayoutSource, Payouts, RecipientSubject,
};
use frame_benchmarking::v2::*;
use frame_support::traits::{Currency, Time};
use frame_system::{pallet_prelude::BlockNumberFor, RawOrigin};

#[benchmarks]
mod benchmarks {
    use super::*;

    #[benchmark]
    fn pay_once() {
        let (cid, payer) = T::AccountPolicy::benchmark_personal_payer();
        let (subject, recipient) = T::AccountPolicy::benchmark_personal_recipient();
        drop(T::Currency::make_free_balance_be(&payer, u128::MAX / 4));
        let id = crate::cid_payment_id(&cid, [1; 32]);
        let signer = payer.clone();
        #[extrinsic_call]
        _(
            RawOrigin::Signed(signer),
            payer,
            recipient,
            subject,
            1_000,
            [1; 32],
            T::Clock::now() + 1,
            None,
            Some(cid),
        );
        assert_eq!(Payments::<T>::get(id).unwrap().amount, 1_000);
    }

    #[benchmark]
    fn citizenpay_perout() {
        let (subject, source) = T::AccountPolicy::benchmark_personal_recipient();
        let RecipientSubject::Person(cid) = subject else {
            panic!("personal recipient")
        };
        drop(T::Currency::make_free_balance_be(&source, 10_000));
        let payout = Payout {
            genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
            source: PayoutSource::Person(cid.clone()),
            source_account_id: source.clone(),
            recipient_account_id: whitelisted_caller(),
            amount: 1_000,
            max_fee: 10,
            valid_until_ms: T::Clock::now() + 1,
            payout_id: [2; 32],
        };
        let message = Pallet::<T>::payout_message(&payout);
        let mut approvals = PayoutApprovalsOf::<T>::default();
        for (account_id, signature) in T::AccountPolicy::benchmark_approvals(&cid, &message) {
            approvals
                .try_push(PayoutApproval {
                    account_id,
                    signature: signature.try_into().unwrap(),
                })
                .unwrap();
        }
        let signer = approvals[0].account_id.clone();
        #[extrinsic_call]
        _(RawOrigin::Signed(signer), payout, approvals);
        assert_eq!(Payouts::<T>::get(source, [2; 32]).unwrap().amount, 1_000);
    }

    #[benchmark]
    fn citizenpay_orgout() {
        let (wallets, actor, payout) = T::AccountPolicy::benchmark_orgout();
        let institution = actor.cid.clone();
        let id = NextOrgPayoutId::<T>::get();
        #[extrinsic_call]
        _(RawOrigin::Signed(wallets[0].clone()), actor, payout);
        let request = OrgPayoutRequests::<T>::get(institution, id).unwrap();
        assert_eq!(request.required as usize, wallets.len() / 2 + 1);
        assert_eq!(request.signers.len(), 1);
    }

    #[benchmark]
    fn sign_org_payout() {
        let (wallets, actor, payout) = T::AccountPolicy::benchmark_orgout();
        let institution = actor.cid.clone();
        let id = NextOrgPayoutId::<T>::get();
        Pallet::<T>::citizenpay_orgout(
            RawOrigin::Signed(wallets[0].clone()).into(),
            actor,
            payout.clone(),
        )
        .unwrap();
        // 在计时前准备好未过半的有效签名名单，最后一签走完整审批流程。
        let half = wallets.len() / 2;
        OrgPayoutRequests::<T>::mutate(&institution, id, |entry| {
            let request = entry.as_mut().unwrap();
            for wallet in &wallets[1..half] {
                request
                    .signers
                    .try_push(T::AccountPolicy::person_cid(wallet).unwrap())
                    .unwrap();
            }
        });
        #[extrinsic_call]
        _(
            RawOrigin::Signed(wallets[half].clone()),
            institution.clone(),
            id,
            payout,
        );
        assert!(OrgPayoutReceipts::<T>::contains_key(institution, id));
    }

    impl_benchmark_test_suite!(Pallet, crate::tests::test_ext(), crate::tests::Test);
}
