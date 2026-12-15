//! 校验名称、资金和管理员集合，派生个人多签账户并发起创建提案。 / Check the name, funds and administrator collection, derive personal multi-sign accounts and initiate creation proposals.

extern crate alloc;

use frame_support::{
    ensure,
    storage::with_storage_layer,
    traits::{Get, ReservableCurrency},
};
use sp_runtime::DispatchResult;

use crate::pallet::{
    AccountNameOf, AdminsOf, Config, Error, Event, Pallet, PendingPersonalCreate, PersonalAccounts, Call, Operations,
};
use crate::types::{Action, AdminAccountKind, PersonalAccount, PersonalCreateAction, PersonalStatus};
use crate::BalanceOf;
use primitives::multisig::{AccountValidator, ProtectedSourceChecker, ReservedAccountGuard};

pub(crate) fn do_propose_create<T: Config>(
    who: T::AccountId,
    account_name: AccountNameOf<T>,
    admins: AdminsOf<T>,
    regular_threshold: u32,
    amount: BalanceOf<T>,
) -> DispatchResult {
    let review = Pallet::<T>::review(Call::create { account_name: account_name.clone(), admins: admins.clone(), regular_threshold, amount })?;
    let admins = Pallet::<T>::normalize_admins(admins);
    ensure!(
        !T::ProtectedSourceChecker::is_protected(&who),
        Error::<T>::ProtectedSource
    );
    ensure!(!account_name.is_empty(), Error::<T>::EmptyPersonalName);
    ensure!(
        amount >= T::MinCreateAmount::get(),
        Error::<T>::CreateAmountBelowMinimum
    );
    Pallet::<T>::ensure_admin_config(&who, &admins, regular_threshold)?;
    let admins_len = admins.len() as u32;

    let (reserve_total, fee) = Pallet::<T>::ensure_proposer_can_afford(&who, amount)?;

    let account_id = Pallet::<T>::derive_personal_account(&who, account_name.as_slice())?;
    ensure!(
        !PersonalAccounts::<T>::contains_key(&account_id),
        Error::<T>::PersonalAlreadyExists
    );
    ensure!(
        !T::ReservedAccountChecker::is_reserved(&account_id),
        Error::<T>::AccountReserved
    );
    ensure!(
        T::AccountValidator::is_valid(&account_id),
        Error::<T>::InvalidAccount
    );
    ensure!(
        !T::ProtectedSourceChecker::is_protected(&account_id),
        Error::<T>::ProtectedSource
    );

    let now = <frame_system::Pallet<T>>::block_number();
    let action = PersonalCreateAction {
        account_id: account_id.clone(),
        proposer_account_id: who.clone(),
        amount,
        fee,
    };
    let proposal_id = with_storage_layer(|| {
        T::Currency::reserve(&who, reserve_total).map_err(|_| Error::<T>::ReserveFailed)?;
        PersonalAccounts::<T>::insert(&account_id, PersonalAccount {
            creator_account_id: who.clone(), account_name: account_name.clone(),
            created_at: now, status: PersonalStatus::Pending,
        });
        Pallet::<T>::do_create_pending_admin_account(
            account_id.clone(), AdminAccountKind::PersonalMultisig,
            admins.iter().cloned().collect(), who.clone(),
        )?;
        let id = Pallet::<T>::start_operation(
            &who, &account_id, admins.iter().map(|admin| admin.account_id.clone()).collect(),
            admins_len, Action::Create(action.clone(), regular_threshold), review,
        )?;
        PendingPersonalCreate::<T>::insert(id, &action);
        Ok::<_, sp_runtime::DispatchError>(id)
    })?;
    let expires_at = Operations::<T>::get(proposal_id).ok_or(Error::<T>::ProposalActionNotFound)?.expires_at;

    Pallet::<T>::deposit_event(Event::<T>::PersonalCreateProposed {
        proposal_id,
        account_id,
        proposer_account_id: who,
        account_name,
        admins,
        admins_len,
        threshold: regular_threshold,
        amount,
        fee,
        expires_at,
    });

    Ok(())
}
