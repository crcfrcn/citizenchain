//! 个人账户创建、关闭和成员变更的真实提案基准；准备阶段只写测试状态。 / The real proposal benchmark for personal account creation, closure and member change; only write the test status in the preparation stage.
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
    Call, Config, Pallet,
};
use alloc::vec::Vec;
use frame_benchmarking::v2::*;
use frame_support::traits::{Currency, Get};
use frame_system::RawOrigin;
use sp_runtime::traits::SaturatedConversion;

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

#[benchmarks(where T: internalvote::Config)]
mod benchmarks {
    use super::*;
    #[benchmark]
    fn propose_create(n: Linear<2, 64>) -> Result<(), BenchmarkError> {
        frame_system::Pallet::<T>::set_block_number(1u32.into());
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
        let id = engingcore::Pallet::<T>::next_proposal_id();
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
    fn propose_close() -> Result<(), BenchmarkError> {
        frame_system::Pallet::<T>::set_block_number(1u32.into());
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
                institution_code: engingcore::types::PMUL,
                kind: AdminAccountKind::PersonalMultisig,
                admins: records,
                creator_account_id: caller.clone(),
                created_at: 1u32.into(),
                updated_at: 1u32.into(),
                status: AdminAccountStatus::Active,
            },
        );
        internalvote::ActivePersonalThresholds::<T>::insert(&owner, 2);
        let _ = T::Currency::make_free_balance_be(&owner, 1_000_000_000u128.saturated_into());
        #[extrinsic_call]
        _(RawOrigin::Signed(caller), owner.clone(), beneficiary);
        assert!(PendingCloseProposal::<T>::contains_key(owner));
        Ok(())
    }
    /// 原成员变更基准，与生命周期共用同一个pallet。 / The original member changes the benchmark and shares the same pallet with lifecycle.
    #[benchmark]
    fn propose_admin_set_change(n: Linear<2, 64>) -> Result<(), BenchmarkError> {
        frame_system::Pallet::<T>::set_block_number(1u32.into());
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
                institution_code: engingcore::types::PMUL,
                kind: AdminAccountKind::PersonalMultisig,
                admins: old.clone(),
                creator_account_id: caller.clone(),
                created_at: 1u32.into(),
                updated_at: 1u32.into(),
                status: AdminAccountStatus::Active,
            },
        );
        internalvote::ActivePersonalThresholds::<T>::insert(&owner, threshold);
        let before = engingcore::Pallet::<T>::next_proposal_id();
        #[extrinsic_call]
        _(
            RawOrigin::Signed(caller),
            engingcore::types::PMUL,
            owner.clone(),
            next,
            threshold,
        );
        assert_eq!(engingcore::Pallet::<T>::next_proposal_id(), before + 1);
        assert_eq!(AdminAccounts::<T>::get(&owner).unwrap().admins, old);
        assert_eq!(
            internalvote::ActivePersonalThresholds::<T>::get(&owner),
            Some(threshold)
        );
        Ok(())
    }
    impl_benchmark_test_suite!(Pallet, crate::tests::new_test_ext(), crate::tests::Test);
    #[benchmark]
    fn terminal_callback_ignored() {
        use frame_support::traits::Get;
        let mut data = sp_runtime::sp_std::vec![0u8;<T as engingcore::Config>::MaxProposalDataLen::get() as usize];
        data[..5].copy_from_slice(b"other");
        engingcore::Pallet::<T>::benchmark_proposal(0, b"other", data);
        #[block]
        {
            <crate::InternalVoteExecutor<T> as engingcore::InternalVoteResultCallback>::on_execution_failed_terminal(0).expect("其它业务数据必须被忽略");
        }
    }

    #[benchmark]
    fn terminal_callback() {
        frame_system::Pallet::<T>::set_block_number(1u32.into());
        let mut admins = administrators::<T>(<T as Config>::MaxPersonalAccountAdmins::get());
        for a in admins.iter_mut() {
            a.family_name =
                sp_runtime::sp_std::vec![b'F';crate::types::ADMIN_PERSON_NAME_MAX_BYTES as usize]
                    .try_into()
                    .unwrap();
            a.given_name =
                sp_runtime::sp_std::vec![b'G';crate::types::ADMIN_PERSON_NAME_MAX_BYTES as usize]
                    .try_into()
                    .unwrap();
        }
        let caller = admins[0].account_id.clone();
        drop(T::Currency::make_free_balance_be(
            &caller,
            1000000000u128.saturated_into(),
        ));
        let name: AccountNameOf<T> =
            sp_runtime::sp_std::vec![b'n';T::MaxAccountNameLength::get() as usize]
                .try_into()
                .unwrap();
        let account = Pallet::<T>::derive_personal_account(&caller, name.as_slice()).unwrap();
        let id = engingcore::Pallet::<T>::next_proposal_id();
        let threshold = admins.len() as u32 / 2 + 1;
        Pallet::<T>::propose_create(
            RawOrigin::Signed(caller).into(),
            name,
            admins,
            threshold,
            <T as Config>::MinCreateAmount::get(),
        )
        .unwrap();
        engingcore::Pallet::<T>::benchmark_terminal(id);
        #[block]
        {
            <crate::InternalVoteExecutor<T> as engingcore::InternalVoteResultCallback>::on_execution_failed_terminal(id).unwrap();
        }
        assert!(!PersonalAccounts::<T>::contains_key(account));
    }
}
