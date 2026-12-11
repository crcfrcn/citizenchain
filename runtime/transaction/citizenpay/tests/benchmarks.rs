//! 实测付款、签约、终止和区块续扣入口。
use crate::{
    agreement_id, AccountPolicy, Agreements, Call, CidAgreements, CidAuthorizationResults,
    CidPayments, Config, Due, Interval, MembershipOrder, MembershipTerms, Pallet, Party, Payments,
    RecipientSubject,
};
use frame_benchmarking::v2::*;
use frame_support::traits::{Currency, Hooks, Time};
use frame_system::RawOrigin;

#[benchmarks]
mod benchmarks {
    use super::*;

    fn parties<T: Config>(personal: bool) -> (T::AccountId, RecipientSubject, T::AccountId) {
        let payer = whitelisted_caller();
        let (subject, recipient) = if personal {
            T::AccountPolicy::benchmark_personal_recipient()
        } else {
            T::AccountPolicy::benchmark_recipient()
        };
        drop(T::Currency::make_free_balance_be(&payer, u128::MAX / 4));
        (payer, subject, recipient)
    }

    #[benchmark]
    fn pay_once() {
        let (payer, subject, recipient) = parties::<T>(true);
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
        );
    }

    #[benchmark]
    fn start_recurring() {
        let (payer, subject, recipient) = parties::<T>(true);
        let signer = payer.clone();
        #[extrinsic_call]
        _(
            RawOrigin::Signed(signer),
            payer,
            recipient,
            subject,
            1_000,
            Interval::Monthly,
            [1; 32],
            T::Clock::now() + 1,
            None,
        );
    }

    #[benchmark]
    fn terminate() {
        let (payer, subject, recipient) = parties::<T>(false);
        let id = agreement_id(&payer, [1; 32]);
        Pallet::<T>::start_recurring(
            RawOrigin::Signed(payer.clone()).into(),
            payer.clone(),
            recipient.clone(),
            subject,
            1_000,
            Interval::Yearly,
            [1; 32],
            T::Clock::now() + 1,
            None,
        )
        .unwrap();
        let signer = payer.clone();
        #[extrinsic_call]
        _(
            RawOrigin::Signed(signer),
            id,
            payer,
            recipient,
            Party::Payer,
            None,
        );
    }

    #[benchmark]
    fn process() {
        let (payer, subject, recipient) = parties::<T>(true);
        let id = agreement_id(&payer, [1; 32]);
        let now = T::Clock::now();
        Pallet::<T>::start_recurring(
            RawOrigin::Signed(payer.clone()).into(),
            payer,
            recipient,
            subject,
            1_000,
            Interval::Monthly,
            [1; 32],
            now + 1,
            None,
        )
        .unwrap();
        let mut agreement = Agreements::<T>::get(id).unwrap();
        Due::<T>::remove(agreement.next_attempt_ms.to_be_bytes(), id);
        agreement.next_attempt_ms = now;
        Agreements::<T>::insert(id, agreement);
        Due::<T>::insert(now.to_be_bytes(), id, ());
        #[block]
        {
            Pallet::<T>::on_initialize(frame_system::Pallet::<T>::block_number());
        }
        assert!(Payments::<T>::contains_key(id, 1));
    }
    fn membership<T: Config>() -> (T::AccountId, MembershipOrder<T::AccountId>) {
        let (payer_cid, payer) = T::AccountPolicy::benchmark_cid_payer();
        let (RecipientSubject::Institution(recipient_cid), recipient_account_id) =
            T::AccountPolicy::benchmark_recipient()
        else {
            panic!("institution benchmark merchant");
        };
        drop(T::Currency::make_free_balance_be(&payer, u128::MAX / 4));
        let now = T::Clock::now();
        (
            payer,
            MembershipOrder {
                payer_cid,
                recipient_cid,
                recipient_account_id,
                amount: 100_000,
                renewal_amount: 110_000,
                authorization_id: [1; 32],
                quote_digest: [2; 32],
                quoted_at: now,
                expires_at: now + 60_000,
            },
        )
    }

    fn started<T: Config>(
        payer: &T::AccountId,
        order: &MembershipOrder<T::AccountId>,
    ) -> MembershipTerms {
        Pallet::<T>::citizen_app_subscribe(RawOrigin::Signed(payer.clone()).into(), order.clone())
            .unwrap();
        let first =
            CidAuthorizationResults::<T>::get(&order.payer_cid, order.authorization_id).unwrap();
        MembershipTerms {
            agreement_id: first.agreement_id,
            terms_revision: first.terms_revision,
            next_period: first.next_period,
            next_due: first.next_due,
        }
    }

    #[benchmark]
    fn citizen_app_subscribe() {
        let (payer, order) = membership::<T>();
        let cid = order.payer_cid.clone();
        #[extrinsic_call]
        _(RawOrigin::Signed(payer), order);
        assert!(CidAuthorizationResults::<T>::contains_key(cid, [1; 32]));
    }

    #[benchmark]
    fn citizen_app_change_subscription() {
        let (payer, mut order) = membership::<T>();
        let previous = started::<T>(&payer, &order);
        let id = previous.agreement_id;
        let next_due = previous.next_due + 10_000;
        order.authorization_id = [3; 32];
        #[extrinsic_call]
        _(RawOrigin::Signed(payer), order, previous, next_due);
        assert_eq!(CidAgreements::<T>::get(id).unwrap().terms_revision, 2);
    }

    #[benchmark]
    fn citizen_app_cancel_subscription() {
        let (payer, mut order) = membership::<T>();
        let previous = started::<T>(&payer, &order);
        let id = previous.agreement_id;
        order.authorization_id = [4; 32];
        order.amount = 0;
        #[extrinsic_call]
        _(RawOrigin::Signed(payer), order, previous);
        assert!(CidAgreements::<T>::get(id).unwrap().termination.is_some());
    }

    #[benchmark]
    fn process_cid() {
        let (payer, order) = membership::<T>();
        let previous = started::<T>(&payer, &order);
        let id = previous.agreement_id;
        let now = T::Clock::now();
        let mut agreement = CidAgreements::<T>::get(id).unwrap();
        Due::<T>::remove(agreement.next_due.to_be_bytes(), id);
        agreement.next_due = now;
        CidAgreements::<T>::insert(id, agreement);
        Due::<T>::insert(now.to_be_bytes(), id, ());
        #[block]
        {
            Pallet::<T>::on_initialize(frame_system::Pallet::<T>::block_number());
        }
        assert!(CidPayments::<T>::contains_key(id, 1));
    }

    #[cfg(test)]
    impl_benchmark_test_suite!(Pallet, crate::tests::test_ext(), crate::tests::Test);
}
