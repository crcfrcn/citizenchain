//! 机构公民付出款的业务检查、提案和结算。投票及执行调度由内部投票引擎负责。

use alloc::vec::Vec;
use codec::{DecodeAll, Encode};
use engingcore::{
    types::{AuthorizationSubject, CidNumber, RoleSubject, VotePlanOf, VotingEngineKind},
    InstitutionRoleProvider, InternalVoteEngine, InternalVoteResultCallback,
    ProposalExecutionOutcome,
};
use entitybase::{
    business_action::{ACTION_CITIZENPAY_ORGOUT, MODULE_CITIZENPAY},
    InstitutionRoleAuthorizationQuery, RolePermissionOperation,
};
use frame_support::{ensure, storage::with_storage_layer, traits::Time, weights::Weight};
use sp_runtime::{DispatchError, DispatchResult};

use crate::{
    weights::WeightInfo, AccountPolicy, Config, Error, Event, OrgPayoutActor, OrgPayoutOf,
    OrgPayoutReceipt, OrgPayouts, Pallet, RecipientSubject,
};

fn action() -> entitybase::BusinessActionId<Vec<u8>> {
    entitybase::BusinessActionId {
        module_tag: MODULE_CITIZENPAY.to_vec(),
        action_code: ACTION_CITIZENPAY_ORGOUT,
    }
}

fn voter_roles<T: Config>(cid: &[u8]) -> Vec<entitybase::RoleSubject<Vec<u8>, Vec<u8>>> {
    T::InstitutionRoleAuthorization::role_subjects_with_permission(
        cid,
        &action(),
        RolePermissionOperation::Vote,
    )
}

pub(crate) fn proposal_weight<T: Config>(cid: &[u8]) -> Weight {
    let roles = voter_roles::<T>(cid);
    let voters = roles.iter().fold(0u32, |count, role| {
        count.saturating_add(
            T::InstitutionRoleProvider::active_persons_for_role(cid, &role.role_code).len() as u32,
        )
    });
    T::WeightInfo::orgout(roles.len() as u32, voters)
}

fn validate<T: Config>(cid: crate::RecipientCid, payout: &OrgPayoutOf<T>) -> DispatchResult {
    ensure!(T::AccountPolicy::ready(), Error::<T>::Unavailable);
    ensure!(payout.amount > 0, Error::<T>::ZeroAmount);
    ensure!(
        payout.source_account_id != payout.recipient_account_id,
        Error::<T>::SelfPayment
    );
    ensure!(
        T::Clock::now() < payout.valid_until_ms,
        Error::<T>::AuthorizationExpired
    );
    ensure!(
        T::AccountPolicy::eligible_recipient(
            &RecipientSubject::Institution(cid),
            &payout.source_account_id
        ),
        Error::<T>::AccountMismatch
    );
    ensure!(
        primitives::fee_policy::calculate_onchain_fee(payout.amount) <= payout.max_fee,
        Error::<T>::PayoutFeeLimit
    );
    Ok(())
}

pub(crate) fn propose<T: Config>(
    who: T::AccountId,
    actor: OrgPayoutActor,
    payout: OrgPayoutOf<T>,
) -> DispatchResult {
    validate::<T>(actor.cid.clone(), &payout)?;
    let proposer = entitybase::RoleSubject {
        cid_number: actor.cid.to_vec(),
        role_code: actor.role.to_vec(),
    };
    ensure!(
        T::InstitutionRoleAuthorization::is_authorized(
            &who,
            &proposer,
            &action(),
            RolePermissionOperation::Propose
        ),
        Error::<T>::Unauthorized
    );
    let code = primitives::cid::number::parse_cid_number_parts_bytes(&actor.cid)
        .map_err(|_| Error::<T>::InvalidInstitutionProposal)?
        .institution;
    let cid = CidNumber::try_from(actor.cid.to_vec())
        .map_err(|_| Error::<T>::InvalidInstitutionProposal)?;
    let roles = voter_roles::<T>(&cid)
        .into_iter()
        .filter(|role| {
            !T::InstitutionRoleProvider::active_persons_for_role(&cid, &role.role_code).is_empty()
        })
        .map(|role| {
            Ok(AuthorizationSubject::Institution(RoleSubject {
                cid_number: role
                    .cid_number
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidInstitutionProposal)?,
                role_code: role
                    .role_code
                    .try_into()
                    .map_err(|_| Error::<T>::InvalidInstitutionProposal)?,
            }))
        })
        .collect::<Result<Vec<_>, Error<T>>>()?;
    let owner: frame_support::BoundedVec<
        u8,
        frame_support::traits::ConstU32<{ entitybase::BUSINESS_MODULE_TAG_MAX_BYTES }>,
    > = MODULE_CITIZENPAY
        .to_vec()
        .try_into()
        .map_err(|_| Error::<T>::InvalidInstitutionProposal)?;
    let data = payout.encode();
    let plan = VotePlanOf::<T::AccountId>::try_new(
        engingcore::types::BusinessActionId {
            module_tag: owner.clone(),
            action_code: ACTION_CITIZENPAY_ORGOUT,
        },
        owner,
        AuthorizationSubject::Institution(RoleSubject {
            cid_number: cid.clone(),
            role_code: actor.role,
        }),
        roles,
        VotingEngineKind::Internal,
        sp_io::hashing::blake2_256(&data),
    )
    .map_err(|_| Error::<T>::InvalidInstitutionProposal)?;
    let proposal_id = T::InternalVoteEngine::create_institution_proposal_with_data(
        who,
        code,
        cid.to_vec(),
        Some(payout.source_account_id),
        alloc::vec![cid.into_inner()],
        plan,
        data,
    )?;
    Pallet::<T>::deposit_event(Event::OrgPayoutProposed { proposal_id });
    Ok(())
}

/// 只处理由内部投票引擎授权执行的 CitizenPay 提案。
pub struct InternalVoteExecutor<T>(core::marker::PhantomData<T>);

impl<T: Config + engingcore::Config> InternalVoteResultCallback for InternalVoteExecutor<T> {
    fn execution_weight() -> Weight {
        <T as Config>::WeightInfo::execute_orgout()
    }

    fn on_internal_vote_finalized(
        proposal_id: u128,
        approved: bool,
    ) -> Result<ProposalExecutionOutcome, DispatchError> {
        use ProposalExecutionOutcome::*;
        type Engine<T> = engingcore::Pallet<T>;
        if !Engine::<T>::is_proposal_owner(proposal_id, MODULE_CITIZENPAY) {
            return Ok(Ignored);
        }
        ensure!(
            Engine::<T>::is_callback_execution_scope(proposal_id),
            DispatchError::BadOrigin
        );
        if !approved || OrgPayouts::<T>::contains_key(proposal_id) {
            return Ok(Executed);
        }
        let Some(proposal) = Engine::<T>::proposals(proposal_id) else {
            return Ok(FatalFailed);
        };
        let Some(plan) = Engine::<T>::proposal_vote_plan(proposal_id) else {
            return Ok(FatalFailed);
        };
        let Some(data) = Engine::<T>::get_proposal_data(proposal_id) else {
            return Ok(FatalFailed);
        };
        let Ok(payout) = OrgPayoutOf::<T>::decode_all(&mut data.as_slice()) else {
            return Ok(FatalFailed);
        };
        let Some(cid) = proposal
            .actor_cid_number
            .and_then(|cid| cid.into_inner().try_into().ok())
        else {
            return Ok(FatalFailed);
        };
        if proposal.status != engingcore::STATUS_PASSED
            || proposal.kind != engingcore::PROPOSAL_KIND_INTERNAL
            || proposal.execution_account_id.as_ref() != Some(&payout.source_account_id)
            || plan.business_action_id.action_code != ACTION_CITIZENPAY_ORGOUT
            || plan.business_object_hash != sp_io::hashing::blake2_256(&data)
            || validate::<T>(cid, &payout).is_err()
        {
            return Ok(FatalFailed);
        }

        let result: DispatchResult = with_storage_layer(|| {
            let receipt = Pallet::<T>::settle_payout(
                &payout.source_account_id,
                payout.recipient_account_id,
                payout.amount,
                payout.max_fee,
            )?;
            let receipt = OrgPayoutReceipt {
                source_account_id: payout.source_account_id,
                payout: receipt,
            };
            OrgPayouts::<T>::insert(proposal_id, &receipt);
            Pallet::<T>::deposit_event(Event::OrgPayoutExecuted {
                proposal_id,
                receipt,
            });
            Ok(())
        });
        Ok(match result {
            Ok(()) => Executed,
            Err(_) => RetryableFailed,
        })
    }
}
