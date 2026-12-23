//! 清算行现任岗位确认。序号按银行和钱包隔离。
use super::*;
use crate::offbank_check::CidAccountQuery;

pub(crate) fn authorize<T: Config>(
    offbank: &InstitutionCidNumber,
    role: &ActorRoleCode,
    who: &AccountId32,
) -> DispatchResult {
    offbank_check::ensure_can_be_bound::<T>(offbank)?;
    ensure!(
        T::CidAccountQuery::is_institution_role_authorized(
            offbank,
            role,
            who,
            entitybase::business_action::ACTION_OFFBANK_SUBMIT_BATCH
        ),
        Error::<T>::UnauthorizedAdmin
    );
    Ok(())
}
pub(crate) fn verify<T: Config>(who: &AccountId32, message: &[u8; 32], bytes: &[u8]) -> DispatchResult {
    ensure!(
        T::OperatorVerifier::verify(who, message, bytes),
        Error::<T>::InvalidApproval
    );
    Ok(())
}
pub(crate) fn check<T: Config>(
    offbank: &InstitutionCidNumber,
    user: &AccountId32,
    amount: Option<u128>,
    a: &Approval<BlockNumberFor<T>>,
) -> DispatchResult {
    let account = Accounts::<T>::get(offbank, user).ok_or(Error::<T>::NotOpen)?;
    let expected = if amount.is_some() {
        account.withdraw_id.checked_add(1).ok_or(Error::<T>::Overflow)?
    } else {
        account.withdraw_id
    };
    ensure!(
        a.deposit_id == account.deposit_id && a.withdraw_id == expected,
        Error::<T>::InvalidSequence
    );
    ensure!(
        frame_system::Pallet::<T>::block_number() < a.expires_at,
        Error::<T>::ExpiredApproval
    );
    authorize::<T>(offbank, &a.actor_role_code, &a.signer)?;
    verify::<T>(
        &a.signer,
        &batch_item::approval_hash::<T>(
            frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
            frame_system::Pallet::<T>::account_nonce(user),
            offbank,
            user,
            amount,
            a,
        ),
        &a.signature,
    )
}
