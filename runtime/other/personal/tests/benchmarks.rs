//! 个人多签调用及到期清理的隔离基准。 / Isolated benchmarks for personal multisig calls and expiry cleanup.
#![cfg(feature = "runtime-benchmarks")]
extern crate alloc;
use crate::{
    pallet::{
        AccountNameOf, AdminAccounts, AdminsOf, PendingCloseProposal, PendingPersonalCreate,
        PersonalAccounts,
    },
    types::{
        Admin, AdminAccount, AdminAccountKind, AdminAccountStatus, PersonalAccount, PersonalStatus,
    },
    Call, Config, Pallet, MAX_PERSONAL_ADMINS,
};
use alloc::vec::Vec;
use frame_benchmarking::v2::*;
use frame_support::traits::{Currency, Get};
use frame_system::RawOrigin;
use sp_runtime::traits::{One, SaturatedConversion, Saturating, Zero};

fn administrators<T: Config>(n: u32) -> AdminsOf<T> {
    (0..n)
        .map(|i| Admin {
            account_id: account("admin", i, 0),

            family_name:
                sp_runtime::sp_std::vec![b'F'; crate::types::ADMIN_PERSON_NAME_MAX_BYTES as usize]
                    .try_into()
                    .unwrap(),
            given_name:
                sp_runtime::sp_std::vec![b'G'; crate::types::ADMIN_PERSON_NAME_MAX_BYTES as usize]
                    .try_into()
                    .unwrap(),
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

fn initialize<T: Config>() {
    crate::pallet::STORAGE_VERSION.put::<Pallet<T>>();
    frame_system::Pallet::<T>::set_block_number(1u32.into());
}

fn active_funding<T: Config>() -> Result<(T::AccountId, AdminsOf<T>), BenchmarkError> {
    initialize::<T>();
    let admins = administrators::<T>(T::MaxPersonalAccountAdmins::get());
    let caller = admins[0].account_id.clone();
    let name: AccountNameOf<T> = b"benchmark-transfer".to_vec().try_into().unwrap();
    let owner = Pallet::<T>::derive_personal_account(&caller, name.as_slice())?;
    let now = frame_system::Pallet::<T>::block_number();
    PersonalAccounts::<T>::insert(&owner, PersonalAccount {
        creator_account_id: caller.clone(), account_name: name, created_at: now,
        status: PersonalStatus::Active,
    });
    AdminAccounts::<T>::insert(&owner, AdminAccount {
        institution_code: genesis::cid::code::PMUL, kind: AdminAccountKind::PersonalMultisig,
        admins: admins.clone(), creator_account_id: caller, created_at: now, updated_at: now,
        status: AdminAccountStatus::Active,
    });
    crate::ActiveThresholds::<T>::insert(&owner, 2);
    fund::<T>(&owner);
    Ok((owner, admins))
}

fn fund<T: Config>(owner: &T::AccountId) {
    drop(T::Currency::make_free_balance_be(owner, 1_000_000_000u128.saturated_into()));
}

fn opening<T: Config>() -> Result<(u128, AdminsOf<T>), BenchmarkError> {
    initialize::<T>();
    let admins = administrators::<T>(T::MaxPersonalAccountAdmins::get());
    let caller = admins[0].account_id.clone();
    let name: AccountNameOf<T> = sp_runtime::sp_std::vec![b'n'; T::MaxAccountNameLength::get() as usize]
        .try_into().unwrap();
    fund::<T>(&caller);
    let id = crate::NextOperation::<T>::get().max(1u128 << 127);
    Pallet::<T>::create(
        RawOrigin::Signed(caller).into(), name, admins.clone(), 2, T::MinCreateAmount::get(),
    )?;
    Ok((id, admins))
}

fn failed_transfer<T: Config>() -> Result<(u128, T::AccountId, T::AccountId, crate::Review), BenchmarkError> {
    let (owner, admins) = active_funding::<T>()?;
    let proposer = admins[0].account_id.clone();
    let signer = admins[1].account_id.clone();
    let beneficiary: T::AccountId = account("beneficiary", 0, 0);
    let id = crate::NextOperation::<T>::get().max(1u128 << 127);
    Pallet::<T>::transfer(
        RawOrigin::Signed(proposer).into(), owner.clone(), beneficiary,
        1_000u32.saturated_into(), Default::default(),
    )?;
    let review = crate::Operations::<T>::get(id).unwrap().review;
    Pallet::<T>::confirm(RawOrigin::Signed(signer.clone()).into(), id, review.clone(), true)?;
    drop(T::Currency::make_free_balance_be(&owner, Zero::zero()));
    let next = frame_system::Pallet::<T>::block_number().saturating_add(One::one());
    frame_system::Pallet::<T>::set_block_number(next);
    Pallet::<T>::service_operations(next);
    assert_eq!(crate::Operations::<T>::get(id).unwrap().status, crate::OperationStatus::Retry);
    Ok((id, owner, signer, review))
}

#[benchmarks]
mod benchmarks {
    use super::*;
    #[benchmark]
    fn create(n: Linear<2, { MAX_PERSONAL_ADMINS }>) -> Result<(), BenchmarkError> {
        initialize::<T>();
        if n > <T as Config>::MaxPersonalAccountAdmins::get() {
            return Err(BenchmarkError::Stop("管理员容量小于基准输入"));
        }
        let admins = administrators::<T>(n);
        let caller = admins[0].account_id.clone();
        let name: AccountNameOf<T> =
            sp_runtime::sp_std::vec![b'n';T::MaxAccountNameLength::get() as usize]
                .try_into()
                .unwrap();
        let owner = Pallet::<T>::derive_personal_account(&caller, name.as_slice())?;
        let _ = T::Currency::make_free_balance_be(&caller, 1_000_000_000u128.saturated_into());
        let amount = <T as Config>::MinCreateAmount::get();
        let id = crate::NextOperation::<T>::get().max(1u128 << 127);
        #[extrinsic_call]
        _(RawOrigin::Signed(caller), name, admins, n / 2 + 1, amount);
        assert!(PendingPersonalCreate::<T>::contains_key(id));
        assert_eq!(
            PersonalAccounts::<T>::get(owner).unwrap().status,
            PersonalStatus::Pending
        );
        Ok(())
    }
    #[benchmark]
    fn close() -> Result<(), BenchmarkError> {
        initialize::<T>();
        let admins = administrators::<T>(<T as Config>::MaxPersonalAccountAdmins::get());
        let caller = admins[0].account_id.clone();
        let name: AccountNameOf<T> = b"benchmark-close".to_vec().try_into().unwrap();
        let owner = Pallet::<T>::derive_personal_account(&caller, name.as_slice())?;
        let beneficiary: T::AccountId = account("beneficiary", 0, 0);
        PersonalAccounts::<T>::insert(
            &owner,
            PersonalAccount {
                creator_account_id: caller.clone(),
                account_name: name,
                created_at: 1u32.into(),
                status: PersonalStatus::Active,
            },
        );
        let records: crate::pallet::AdminsOf<T> = admins
            .into_inner()
            .try_into()
            .map_err(|_| BenchmarkError::Stop("管理员名册容量不匹配"))?;
        crate::AdminAccounts::<T>::insert(
            &owner,
            AdminAccount {
                institution_code: genesis::cid::code::PMUL,
                kind: AdminAccountKind::PersonalMultisig,
                admins: records,
                creator_account_id: caller.clone(),
                created_at: 1u32.into(),
                updated_at: 1u32.into(),
                status: AdminAccountStatus::Active,
            },
        );
        crate::ActiveThresholds::<T>::insert(&owner, 2);
        let _ = T::Currency::make_free_balance_be(&owner, 1_000_000_000u128.saturated_into());
        #[extrinsic_call]
        _(RawOrigin::Signed(caller), owner.clone(), beneficiary);
        assert!(PendingCloseProposal::<T>::contains_key(owner));
        Ok(())
    }
    /// 原成员变更基准，与生命周期共用同一个pallet。 / The original member changes the benchmark and shares the same pallet with lifecycle.
    #[benchmark]
    fn change_members(n: Linear<2, { MAX_PERSONAL_ADMINS }>) -> Result<(), BenchmarkError> {
        initialize::<T>();
        if n > <T as Config>::MaxPersonalAccountAdmins::get() {
            return Err(BenchmarkError::Stop("管理员容量小于基准输入"));
        }
        let owner: T::AccountId = account("personal", 0, 0);
        let make = |label: &'static str, index: u32| Admin {
            account_id: account(label, index, 0),

            family_name:
                sp_runtime::sp_std::vec![b'F'; crate::types::ADMIN_PERSON_NAME_MAX_BYTES as usize]
                    .try_into()
                    .unwrap(),
            given_name:
                sp_runtime::sp_std::vec![b'G'; crate::types::ADMIN_PERSON_NAME_MAX_BYTES as usize]
                    .try_into()
                    .unwrap(),
        };
        let old: AdminsOf<T> = (0..n)
            .map(|i| make("old", i))
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let next: AdminsOf<T> = (0..n)
            .map(|i| make("next", i))
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let caller = old[0].account_id.clone();
        let threshold = n / 2 + 1;
        AdminAccounts::<T>::insert(
            &owner,
            AdminAccount {
                institution_code: genesis::cid::code::PMUL,
                kind: AdminAccountKind::PersonalMultisig,
                admins: old.clone(),
                creator_account_id: caller.clone(),
                created_at: 1u32.into(),
                updated_at: 1u32.into(),
                status: AdminAccountStatus::Active,
            },
        );
        crate::ActiveThresholds::<T>::insert(&owner, threshold);
        let before = crate::NextOperation::<T>::get().max(1u128 << 127);
        #[extrinsic_call]
        _(
            RawOrigin::Signed(caller),
            owner.clone(),
            next,
            threshold,
        );
        assert_eq!(crate::NextOperation::<T>::get().max(1u128 << 127), before + 1);
        assert_eq!(AdminAccounts::<T>::get(&owner).unwrap().admins, old);
        assert_eq!(
            crate::ActiveThresholds::<T>::get(&owner),
            Some(threshold)
        );
        Ok(())
    }
    #[benchmark]
    fn transfer() -> Result<(), BenchmarkError> {
        let (owner, admins) = active_funding::<T>()?;
        let caller = admins[0].account_id.clone();
        let beneficiary: T::AccountId = account("beneficiary", 0, 0);
        let id = crate::NextOperation::<T>::get().max(1u128 << 127);
        let amount: crate::BalanceOf<T> = 1_000u32.saturated_into();
        let remark = crate::Remark::truncate_from(sp_runtime::sp_std::vec![b'x'; crate::Remark::bound()]);
        #[extrinsic_call]
        _(RawOrigin::Signed(caller), owner, beneficiary, amount, remark);
        assert_eq!(crate::Operations::<T>::get(id).unwrap().status, crate::OperationStatus::Signing);
        Ok(())
    }

    #[benchmark]
    fn confirm() -> Result<(), BenchmarkError> {
        let (id, admins) = opening::<T>()?;
        let signer = admins.last().unwrap().account_id.clone();
        let review = crate::Operations::<T>::get(id).unwrap().review;
        #[extrinsic_call]
        _(RawOrigin::Signed(signer), id, review, false);
        assert_eq!(crate::Operations::<T>::get(id).unwrap().status, crate::OperationStatus::Rejected);
        assert!(!PendingPersonalCreate::<T>::contains_key(id));
        Ok(())
    }

    #[benchmark]
    fn finalize_expired() -> Result<(), BenchmarkError> {
        let (id, admins) = opening::<T>()?;
        let expiry = crate::Operations::<T>::get(id).unwrap().expires_at;
        frame_system::Pallet::<T>::set_block_number(expiry.saturating_add(One::one()));
        let caller = admins[0].account_id.clone();
        #[extrinsic_call]
        _(RawOrigin::Signed(caller), id);
        assert_eq!(crate::Operations::<T>::get(id).unwrap().status, crate::OperationStatus::Rejected);
        assert!(!PendingPersonalCreate::<T>::contains_key(id));
        Ok(())
    }

    #[benchmark]
    fn retry_execution() -> Result<(), BenchmarkError> {
        let (id, owner, signer, review) = failed_transfer::<T>()?;
        fund::<T>(&owner);
        #[extrinsic_call]
        _(RawOrigin::Signed(signer), id, review);
        assert_eq!(crate::Operations::<T>::get(id).unwrap().status, crate::OperationStatus::Executed);
        Ok(())
    }

    #[benchmark]
    fn cancel_execution() -> Result<(), BenchmarkError> {
        let (id, owner, signer, _) = failed_transfer::<T>()?;
        #[extrinsic_call]
        _(RawOrigin::Signed(signer), id, crate::Reason::default());
        assert!(crate::ActiveOperations::<T>::get(owner).is_empty());
        assert_eq!(crate::Operations::<T>::get(id).unwrap().status, crate::OperationStatus::Failed);
        Ok(())
    }

    #[benchmark]
    fn terminal_callback() -> Result<(), BenchmarkError> {
        let (id, _) = opening::<T>()?;
        let operation = crate::Operations::<T>::get(id).unwrap();
        let next = operation.expires_at.saturating_add(One::one());
        frame_system::Pallet::<T>::set_block_number(next);
        #[block]
        { Pallet::<T>::service_operations(next); }
        assert!(!PersonalAccounts::<T>::contains_key(operation.account_id));
        Ok(())
    }

    impl_benchmark_test_suite!(Pallet, crate::tests::new_test_ext(), crate::tests::Test);
}
