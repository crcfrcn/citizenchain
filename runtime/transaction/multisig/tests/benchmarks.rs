//! Benchmarks for opening and settling the same immutable institution payment.
use crate::{
    BenchmarkSetup, Call, Config, TransferRequests, NextTransferId,
    Pallet, FIRST_PAYMENT_ID,
};
use frame_benchmarking::v2::*;
use frame_system::RawOrigin;

#[benchmarks]
mod benchmarks {
    use super::*;

    #[benchmark]
    fn start_payment() {
        let (wallets, payment) = T::BenchmarkSetup::payment();
        let institution = payment.institution.clone();
        let id = NextTransferId::<T>::get().unwrap_or(FIRST_PAYMENT_ID);
        #[extrinsic_call]
        _(RawOrigin::Signed(wallets[0].clone()), payment);
        assert_eq!(
            TransferRequests::<T>::get(institution, id)
                .unwrap()
                .signers
                .len(),
            1
        );
    }

    #[benchmark]
    fn sign_payment() {
        let (wallets, payment) = T::BenchmarkSetup::payment();
        let institution = payment.institution.clone();
        let id = {
            let id = NextTransferId::<T>::get().unwrap_or(FIRST_PAYMENT_ID);
            Pallet::<T>::start_payment(RawOrigin::Signed(wallets[0].clone()).into(), payment.clone()).unwrap();
            id
        };
        let final_index = TransferRequests::<T>::get(&institution, id)
            .unwrap()
            .required as usize
            - 1;
        for who in &wallets[1..final_index] {
            Pallet::<T>::sign_payment(RawOrigin::Signed(who.clone()).into(), id, payment.clone())
                .unwrap();
        }
        #[extrinsic_call]
        _(RawOrigin::Signed(wallets[final_index].clone()), id, payment);
        assert!(TransferRequests::<T>::get(institution, id)
            .unwrap()
            .executed_at
            .is_some());
    }
}
