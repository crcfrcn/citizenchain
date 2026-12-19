//! 实测付款、签约、终止和区块续扣入口。
use crate::{
    agreement_id, AccountPolicy, Agreements, Call, Config, Due, Interval, Pallet, Party, Payments,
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
    fn orgout_single_role() {
        let (who, actor, payout) = T::AccountPolicy::benchmark_orgout(1);
        let id = T::AccountPolicy::benchmark_orgout_id();
        #[extrinsic_call]
        citizenpay_orgout(RawOrigin::Signed(who), actor, payout);
        T::AccountPolicy::benchmark_verify_orgout(id);
    }

    #[benchmark]
    fn orgout_many_roles() {
        let (who, actor, payout) = T::AccountPolicy::benchmark_orgout(65);
        let id = T::AccountPolicy::benchmark_orgout_id();
        #[extrinsic_call]
        citizenpay_orgout(RawOrigin::Signed(who), actor, payout);
        T::AccountPolicy::benchmark_verify_orgout(id);
    }

    #[benchmark]
    fn pay_once() {
        let (cid, payer) = T::AccountPolicy::benchmark_personal_payer();
        let (subject, recipient) = T::AccountPolicy::benchmark_personal_recipient();
        drop(T::Currency::make_free_balance_be(&payer, u128::MAX / 4));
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
}
