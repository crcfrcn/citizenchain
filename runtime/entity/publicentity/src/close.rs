//! 发起并执行公权机构自定义账户关闭，保护永久协议账户。 / Initiate and execute the closure of the custom account of the public authority to protect the permanent agreement account.

extern crate alloc;

use codec::Encode;
use engingcore::InternalVoteEngine;
use frame_support::{
    ensure,
    traits::{Currency, ReservableCurrency},
};
use primitives::institution_asset::{InstitutionAsset, InstitutionAssetAction};
use primitives::{account_derive::RESERVED_NAME_PAY, fee_policy::OnchainFeeCharger};
use sp_runtime::{traits::Zero, DispatchResult};

use crate::institution::types::CloseInstitutionAction;
use crate::pallet::{
    AccountRegisteredCid, CidNumberOf, Config, Error, Event, InstitutionAccounts,
    InstitutionPendingClose, Pallet, ACTION_CLOSE,
};
use crate::traits::{AccountValidator, ProtectedSourceChecker, ReservedAccountGuard};
use crate::{BalanceOf, RoleCodeOf};

pub(crate) fn do_propose_institution_close<T: Config>(
    who: T::AccountId,
    actor_cid_number: CidNumberOf<T>,
    proposer_role_code: RoleCodeOf,
    institution_account_id: T::AccountId,
    beneficiary_account_id: T::AccountId,
) -> DispatchResult {
    let registered = AccountRegisteredCid::<T>::get(&institution_account_id)
        .ok_or(Error::<T>::NotInstitutionAccount)?;
    ensure!(
        registered.cid_number == actor_cid_number,
        Error::<T>::NotInstitutionAccount
    );
    let account_info = InstitutionAccounts::<T>::get(&actor_cid_number, &registered.account_name)
        .ok_or(Error::<T>::AccountNotFound)?;
    ensure!(
        account_info.account_id == institution_account_id,
        Error::<T>::AccountNotFound
    );
    let (derived, kind) = Pallet::<T>::derive_institution_account(
        actor_cid_number.as_slice(),
        registered.account_name.as_slice(),
    )?;
    ensure!(
        kind.is_closable_institution_account() && derived == institution_account_id,
        Error::<T>::CannotCloseProtectedInstitution
    );

    let institution_code =
        Pallet::<T>::resolve_institution_code_for_account(&institution_account_id)
            .ok_or(Error::<T>::AccountNotFound)?;
    ensure!(
        !T::ProtectedSourceChecker::is_protected(&institution_account_id)
            && T::InstitutionAsset::can_spend(
                &institution_account_id,
                InstitutionAssetAction::MultisigCloseExecute,
            ),
        Error::<T>::ProtectedSource
    );
    ensure!(
        beneficiary_account_id != institution_account_id,
        Error::<T>::InvalidBeneficiary
    );
    ensure!(
        !T::ReservedAccountChecker::is_reserved(&beneficiary_account_id)
            && T::AccountValidator::is_valid(&beneficiary_account_id)
            && !T::ProtectedSourceChecker::is_protected(&beneficiary_account_id),
        Error::<T>::InvalidBeneficiary
    );

    ensure!(
        !InstitutionPendingClose::<T>::contains_key(&institution_account_id),
        Error::<T>::CloseAlreadyPending
    );
    ensure!(
        T::Currency::reserved_balance(&institution_account_id).is_zero(),
        Error::<T>::ReservedBalanceRemaining
    );

    ensure!(
        T::Currency::free_balance(&institution_account_id).is_zero(),
        Error::<T>::TransferFailed
    );

    let action = CloseInstitutionAction {
        actor_cid_number: actor_cid_number.clone(),
        institution_account_id: institution_account_id.clone(),
        beneficiary_account_id: beneficiary_account_id.clone(),
        proposer_account_id: who.clone(),
    };
    let mut data = alloc::vec::Vec::from(crate::MODULE_TAG);
    data.push(ACTION_CLOSE);
    data.extend_from_slice(&action.encode());
    let vote_plan = Pallet::<T>::build_institution_vote_plan(
        &who,
        actor_cid_number.as_slice(),
        proposer_role_code.as_slice(),
        entitybase::business_action::ACTION_INSTITUTION_CLOSE,
        &data,
    )?;
    let proposal_id = T::InternalVoteEngine::create_institution_proposal_with_data(
        who.clone(),
        institution_code,
        actor_cid_number.to_vec(),
        Some(institution_account_id.clone()),
        alloc::vec![actor_cid_number.to_vec()],
        vote_plan,
        data,
    )?;
    InstitutionPendingClose::<T>::insert(&institution_account_id, proposal_id);

    Pallet::<T>::deposit_event(Event::<T>::InstitutionCloseProposed {
        proposal_id,
        account_id: institution_account_id,
        proposer_account_id: who,
        beneficiary_account_id,
    });
    Ok(())
}

pub(crate) fn execute_institution_close_with_finalizer<T: Config>(
    proposal_id: u128,
    action: &CloseInstitutionAction<T::AccountId, CidNumberOf<T>>,
) -> DispatchResult {
    let institution_code =
        Pallet::<T>::resolve_institution_code_for_account(&action.institution_account_id)
            .ok_or(Error::<T>::AccountNotFound)?;
    let proposal = engingcore::Pallet::<T>::proposals(proposal_id)
        .ok_or(Error::<T>::ProposalActionNotFound)?;
    ensure!(
        engingcore::Pallet::<T>::is_callback_execution_scope(proposal_id)
            && engingcore::Pallet::<T>::is_proposal_owner(proposal_id, crate::MODULE_TAG)
            && proposal.kind == engingcore::PROPOSAL_KIND_INTERNAL
            && proposal.stage == engingcore::STAGE_INTERNAL
            && proposal.status == engingcore::STATUS_PASSED
            && proposal.internal_code == Some(institution_code)
            && proposal.actor_cid_number.as_ref().map(|cid| cid.as_slice())
                == Some(action.actor_cid_number.as_slice())
            && proposal.execution_account_id.as_ref() == Some(&action.institution_account_id)
            && InstitutionPendingClose::<T>::get(&action.institution_account_id)
                == Some(proposal_id),
        Error::<T>::ProposalActionNotFound
    );
    // 空账户仍可使用生命周期治理；投票回调不得转移资金。
    let amount = BalanceOf::<T>::zero();
    settle_close::<T>(
        proposal_id,
        &action.actor_cid_number,
        &action.institution_account_id,
        &action.beneficiary_account_id,
        amount,
    )
    .map(|_| ())
}

fn closable_account<T: Config>(
    cid: &CidNumberOf<T>,
    source: &T::AccountId,
    recipient: &T::AccountId,
    amount: BalanceOf<T>,
) -> Result<crate::AccountNameOf<T>, sp_runtime::DispatchError> {
    let registered = AccountRegisteredCid::<T>::get(source).ok_or(Error::<T>::AccountNotFound)?;
    ensure!(registered.cid_number == *cid, Error::<T>::AccountNotFound);
    let account_info = InstitutionAccounts::<T>::get(&*cid, &registered.account_name)
        .ok_or(Error::<T>::AccountNotFound)?;
    ensure!(
        account_info.account_id == *source,
        Error::<T>::AccountNotFound
    );
    let (derived, kind) = Pallet::<T>::derive_institution_account(
        cid.as_slice(),
        registered.account_name.as_slice(),
    )?;
    ensure!(
        kind.is_closable_institution_account() && derived == *source,
        Error::<T>::CannotCloseProtectedInstitution
    );
    ensure!(
        T::InstitutionAsset::can_spend(source, InstitutionAssetAction::MultisigCloseExecute,),
        Error::<T>::ProtectedSource
    );

    use entitybase::InstitutionMultisigQuery;
    let own_main = T::InstitutionQuery::lookup_institution_account(
        cid,
        primitives::account_derive::RESERVED_NAME_MAIN,
    )
    .as_ref()
        == Some(recipient);
    ensure!(
        source != recipient
            && !T::ProtectedSourceChecker::is_protected(source)
            && (own_main || !T::ReservedAccountChecker::is_reserved(recipient))
            && T::AccountValidator::is_valid(recipient)
            && !T::ProtectedSourceChecker::is_protected(recipient),
        Error::<T>::InvalidBeneficiary
    );
    ensure!(
        T::Currency::reserved_balance(source).is_zero(),
        Error::<T>::ReservedBalanceRemaining
    );
    ensure!(
        T::Currency::free_balance(source) == amount,
        Error::<T>::TransferFailed
    );
    Ok(registered.account_name)
}

pub fn check_signed_close<T: Config>(
    cid: &CidNumberOf<T>,
    source: &T::AccountId,
    recipient: &T::AccountId,
    amount: BalanceOf<T>,
) -> DispatchResult {
    ensure!(!amount.is_zero(), Error::<T>::TransferFailed);
    closable_account::<T>(cid, source, recipient, amount).map(|_| ())
}

pub fn settle_signed_close<T: Config>(
    payment_id: u128,
    cid: &CidNumberOf<T>,
    source: &T::AccountId,
    recipient: &T::AccountId,
    amount: BalanceOf<T>,
) -> Result<(T::AccountId, BalanceOf<T>), sp_runtime::DispatchError> {
    ensure!(!amount.is_zero(), Error::<T>::TransferFailed);
    settle_close::<T>(payment_id, cid, source, recipient, amount)
}

fn settle_close<T: Config>(
    id: u128,
    cid: &CidNumberOf<T>,
    source: &T::AccountId,
    recipient: &T::AccountId,
    amount: BalanceOf<T>,
) -> Result<(T::AccountId, BalanceOf<T>), sp_runtime::DispatchError> {
    use entitybase::InstitutionMultisigQuery;
    use frame_support::traits::ExistenceRequirement;
    frame_support::storage::with_storage_layer(|| {
        let name = closable_account::<T>(cid, source, recipient, amount)?;
        let pay_account = T::InstitutionQuery::lookup_institution_account(cid, RESERVED_NAME_PAY)
            .ok_or(Error::<T>::FeeWithdrawFailed)?;
        let fee = if amount.is_zero() {
            BalanceOf::<T>::zero()
        } else {
            let fee = T::OnchainFeeCharger::charge(&pay_account, amount, false)
                .map_err(|_| Error::<T>::FeeWithdrawFailed)?;
            T::Currency::transfer(source, recipient, amount, ExistenceRequirement::AllowDeath)
                .map_err(|_| Error::<T>::TransferFailed)?;
            fee
        };
        InstitutionAccounts::<T>::remove(cid, name);
        AccountRegisteredCid::<T>::remove(source);
        T::InstitutionAsset::on_account_closed(source);
        InstitutionPendingClose::<T>::remove(source);
        Pallet::<T>::deposit_event(Event::<T>::InstitutionClosed {
            proposal_id: id,
            account_id: source.clone(),
            fee_payer: pay_account.clone(),
            beneficiary_account_id: recipient.clone(),
            amount,
            fee,
        });
        Ok((pay_account, fee))
    })
}
