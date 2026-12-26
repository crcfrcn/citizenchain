//! 发起决议销毁投票，按批准结果及机构费用规则执行销毁。 / Initiate a resolution to vote on destruction, and carry out destruction according to the approval results and institutional fee rules.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

use alloc::vec::Vec;
use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::{ensure, pallet_prelude::*, traits::Currency};
use frame_system::pallet_prelude::*;
use genesis::{accounts::RESERVED_NAME_PAY, core_const::OnchainFeeCharger};
use scale_info::TypeInfo;
use sp_runtime::traits::{CheckedAdd, Zero};

use voteengine::{
    types::{
        AuthorizationSubject, BusinessActionId, CidNumber, InstitutionCode, RoleCode, RoleSubject,
        VotePlanOf, VotingEngineKind, NRC, PRB, PRC,
    },
    InternalVoteResultCallback, ProposalExecutionOutcome, PROPOSAL_KIND_INTERNAL, STAGE_INTERNAL,
    STATUS_PASSED,
};

pub use pallet::*;
#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod weights;

/// 模块标识前缀，用于在 ProposalData 中区分不同业务模块，防止跨模块误解码。 / The module identification prefix is used to distinguish different business modules in ProposalData to prevent cross-module misunderstanding codes.
pub const MODULE_TAG: &[u8] = b"res-dst";

/// 决议销毁是储备治理三档专属业务；内部投票引擎本身不承担这项业务限权。 / Resolution destruction is an exclusive business of the third level of reserve management; the internal voting engine itself does not bear the limitation of this business.
fn can_propose_destroy(institution_code: InstitutionCode) -> bool {
    matches!(institution_code, NRC | PRC | PRB)
}

type BalanceOf<T> =
    <<T as pallet::Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct DestroyAction<AccountId, Balance> {
    /// 发起机构唯一 CID。 / The only CID of the initiating institution.
    pub actor_cid_number: CidNumber,
    /// 执行销毁的具体机构账户。 / The specific institutional account to be destroyed.
    pub institution_account_id: AccountId,
    /// 销毁数量 / The quantity of destruction
    pub amount: Balance,
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;
    use entitybase::InstitutionMultisigQuery;
    use voteengine::InternalVoteEngine;

    #[pallet::config]
    pub trait Config: frame_system::Config + voteengine::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        type Currency: Currency<Self::AccountId>;

        /// 通过统一内部投票引擎创建提案，返回真实 proposal_id。 / Create a proposal through a unified internal voting engine and return the real proposal_id.
        type InternalVoteEngine: voteengine::InternalVoteEngine<Self::AccountId>;

        /// 机构岗位业务授权真源，由 runtime 路由到公权或私权机构目录。 / The real source of the business authorization of the institutional position is routed from runtime to the directory of public or private institutions.
        type InstitutionRoleAuthorization: entitybase::InstitutionRoleAuthorizationQuery<
            Self::AccountId,
        >;

        /// 机构账户归属的唯一查询出口；真实数据来自 entity 正反索引。 / The only query output of the institutional account; the real data comes from the positive and negative index of the entity.
        type InstitutionQuery: entitybase::InstitutionMultisigQuery<Self::AccountId>;

        /// 投票通过后从 actor CID 公民付账户收取金额手续费。 / After the vote is passed, the amount of handling fee will be charged from the actor CID Citizen Pay account.
        type OnchainFeeCharger: genesis::core_const::OnchainFeeCharger<
            Self::AccountId,
            BalanceOf<Self>,
        >;

        /// 该 pallet 的可配置权重实现。 / The configurable weight of this pallet is realized.
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    // 提案数据、元数据、活跃提案列表均已移至 voteengine 统一管控。 / Proposal data, metadata and active proposal list have been moved to voteengine unified control.

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 已发起销毁提案（并已在投票引擎创建内部提案） / The destruction proposal has been initiated (and the internal proposal has been created in the voting engine)
        DestroyProposed {
            proposal_id: u128,
            institution_code: InstitutionCode,
            institution: T::AccountId,
            proposer: T::AccountId,
            amount: BalanceOf<T>,
        },
        /// 提交销毁投票 / Submit the destruction vote
        DestroyVoteSubmitted {
            proposal_id: u128,
            who: T::AccountId,
            approve: bool,
        },
        /// 提案达到通过状态但自动执行失败（投票不回滚） / The proposal has passed, but automatic execution failed; the vote is not rolled back.
        DestroyExecutionFailed { proposal_id: u128 },
        /// 销毁执行完成 / Destruction execution completed
        DestroyExecuted {
            proposal_id: u128,
            institution: T::AccountId,
            fee_payer: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        InvalidInstitution,
        InstitutionCodeMismatch,
        UnauthorizedAdmin,
        ZeroAmount,
        ProposalActionNotFound,
        ProposalNotPassed,
        InstitutionAccountDecodeFailed,
        InsufficientBalance,
        PayAccountMissing,
        FeeWithdrawFailed,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 发起“决议销毁”内部投票提案。 / Launch the internal voting proposal of "resolution destruction".
        #[pallet::call_index(0)]
        #[pallet::weight(<T as pallet::Config>::WeightInfo::propose_destroy().saturating_add(voteengine::Pallet::<T>::proposal_publication_weight()))]
        pub fn propose_destroy(
            origin: OriginFor<T>,
            actor_cid_number: CidNumber,
            proposer_role_code: RoleCode,
            institution_account_id: T::AccountId,
            amount: BalanceOf<T>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;

            ensure!(amount > Zero::zero(), Error::<T>::ZeroAmount);
            let actual_org = T::InstitutionQuery::lookup_org(&institution_account_id)
                .ok_or(Error::<T>::InvalidInstitution)?;
            ensure!(
                can_propose_destroy(actual_org),
                Error::<T>::InvalidInstitution
            );
            ensure!(
                T::InstitutionQuery::lookup_cid(&institution_account_id).as_deref()
                    == Some(actor_cid_number.as_slice()),
                Error::<T>::InstitutionCodeMismatch
            );
            let action = DestroyAction {
                actor_cid_number: actor_cid_number.clone(),
                institution_account_id: institution_account_id.clone(),
                amount,
            };
            let mut encoded = Vec::from(crate::MODULE_TAG);
            encoded.extend_from_slice(&action.encode());
            let vote_plan = Self::build_vote_plan(
                &who,
                actor_cid_number.as_slice(),
                proposer_role_code.as_slice(),
                &encoded,
            )?;
            let proposal_id = T::InternalVoteEngine::create_institution_proposal_with_data(
                who.clone(),
                actual_org,
                actor_cid_number.to_vec(),
                Some(institution_account_id.clone()),
                Vec::from([actor_cid_number.to_vec()]),
                vote_plan,
                encoded,
            )?;

            Self::deposit_event(Event::<T>::DestroyProposed {
                proposal_id,
                institution_code: actual_org,
                institution: institution_account_id,
                proposer: who,
                amount,
            });
            Ok(())
        }

        // call_index = 1 永久保留空位,不复用。 / call_index = 1 Permanently keep the empty space and do not reuse.
    }

    impl<T: Config> Pallet<T> {
        fn build_vote_plan(
            who: &T::AccountId,
            cid_number: &[u8],
            proposer_role_code: &[u8],
            encoded: &[u8],
        ) -> Result<VotePlanOf<T::AccountId>, sp_runtime::DispatchError> {
            use entitybase::{InstitutionRoleAuthorizationQuery, RolePermissionOperation};

            let action_id = BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec(),
                action_code: entitybase::business_action::ACTION_RESOLUTION_DESTROY,
            };
            let proposer = entitybase::RoleSubject {
                cid_number: cid_number.to_vec(),
                role_code: proposer_role_code.to_vec(),
            };
            ensure!(
                T::InstitutionRoleAuthorization::is_authorized(
                    who,
                    &proposer,
                    &action_id,
                    RolePermissionOperation::Propose,
                ),
                Error::<T>::UnauthorizedAdmin
            );
            let voter_subjects = T::InstitutionRoleAuthorization::role_subjects_with_permission(
                cid_number,
                &action_id,
                RolePermissionOperation::Vote,
            )
            .into_iter()
            .map(|role| {
                Ok(AuthorizationSubject::Institution(RoleSubject {
                    cid_number: CidNumber::try_from(role.cid_number)
                        .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?,
                    role_code: RoleCode::try_from(role.role_code)
                        .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?,
                }))
            })
            .collect::<Result<Vec<_>, sp_runtime::DispatchError>>()?;
            let owner: frame_support::BoundedVec<
                u8,
                frame_support::traits::ConstU32<
                    { entitybase::BUSINESS_MODULE_TAG_MAX_BYTES },
                >,
            > = crate::MODULE_TAG
                .to_vec()
                .try_into()
                .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?;
            VotePlanOf::<T::AccountId>::try_new(
                BusinessActionId {
                    module_tag: owner.clone(),
                    action_code: entitybase::business_action::ACTION_RESOLUTION_DESTROY,
                },
                owner,
                AuthorizationSubject::Institution(RoleSubject {
                    cid_number: CidNumber::try_from(cid_number.to_vec())
                        .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?,
                    role_code: RoleCode::try_from(proposer_role_code.to_vec())
                        .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?,
                }),
                voter_subjects,
                VotingEngineKind::Internal,
                sp_io::hashing::blake2_256(encoded),
            )
            .map_err(|_| voteengine::Error::<T>::InvalidVotePlan.into())
        }

        pub(crate) fn try_execute_destroy_from_action(
            proposal_id: u128,
            action: DestroyAction<T::AccountId, BalanceOf<T>>,
        ) -> DispatchResult {
            let proposal = voteengine::Pallet::<T>::proposals(proposal_id)
                .ok_or(Error::<T>::ProposalActionNotFound)?;
            let actual_org = T::InstitutionQuery::lookup_org(&action.institution_account_id)
                .ok_or(Error::<T>::InvalidInstitution)?;
            let cid = T::InstitutionQuery::lookup_cid(&action.institution_account_id)
                .ok_or(Error::<T>::InvalidInstitution)?;
            // PASSED 是可执行/可重试态；每次自动执行和统一重试都重新绑定 / PASSED is an executable/retryable state; each automatic execution and unified retry is rebound.
            // owner、投票模式、机构码、机构账户和 CID，不能只信任业务载荷。 / Owner, voting mode, institution code, institution account and CID cannot only trust the business load.
            ensure!(
                voteengine::Pallet::<T>::is_callback_execution_scope(proposal_id)
                    && voteengine::Pallet::<T>::is_proposal_owner(proposal_id, crate::MODULE_TAG,)
                    && proposal.kind == PROPOSAL_KIND_INTERNAL
                    && proposal.stage == STAGE_INTERNAL
                    && proposal.status == STATUS_PASSED
                    && proposal.internal_code == Some(actual_org)
                    && proposal
                        .actor_cid_number
                        .as_ref()
                        .map(|value| value.as_slice())
                        == Some(action.actor_cid_number.as_slice())
                    && proposal.execution_account_id == Some(action.institution_account_id.clone())
                    && cid.as_slice() == action.actor_cid_number.as_slice(),
                Error::<T>::ProposalNotPassed
            );
            ensure!(
                can_propose_destroy(actual_org),
                Error::<T>::InvalidInstitution
            );

            let free = T::Currency::free_balance(&action.institution_account_id);
            let ed = T::Currency::minimum_balance();
            // 销毁前必须预留 ED，确保机构账户不会因一次销毁被直接 reap。 / ED must be reserved before destruction to ensure that the institutional account will not be directly reaped by one destruction.
            let required = action
                .amount
                .checked_add(&ed)
                .ok_or(Error::<T>::InsufficientBalance)?;
            ensure!(free >= required, Error::<T>::InsufficientBalance);

            let pay_account = T::InstitutionQuery::lookup_institution_account(
                action.actor_cid_number.as_slice(),
                RESERVED_NAME_PAY,
            )
            .ok_or(Error::<T>::PayAccountMissing)?;

            // 金额手续费和本金销毁同属一次执行；任一失败时分账、事件和销毁全部回滚。 / The monetary fee and principal burn belong to one execution; any failure rolls back fee splitting, events, and the burn together.
            let fee_result: Result<BalanceOf<T>, sp_runtime::DispatchError> =
                frame_support::storage::with_transaction(|| {
                    let fee = match T::OnchainFeeCharger::charge(&pay_account, action.amount, false) {
                        Ok(fee) => fee,
                        Err(_) => {
                            return frame_support::storage::TransactionOutcome::Rollback(Err(
                                Error::<T>::FeeWithdrawFailed.into(),
                            ))
                        }
                    };
                    let (negative_imbalance, remaining) =
                        T::Currency::slash(&action.institution_account_id, action.amount);
                    if !remaining.is_zero() {
                        return frame_support::storage::TransactionOutcome::Rollback(Err(
                            Error::<T>::InsufficientBalance.into(),
                        ));
                    }
                    drop(negative_imbalance);
                    frame_support::storage::TransactionOutcome::Commit(Ok(fee))
                });
            let fee = fee_result?;

            Self::deposit_event(Event::<T>::DestroyExecuted {
                proposal_id,
                institution: action.institution_account_id,
                fee_payer: pay_account,
                amount: action.amount,
                fee,
            });
            Ok(())
        }
    }
}

// ──── 投票终态回调:把已通过的销毁提案落地到链上 ──── / ──—— Voting end-state callback: put the approved destruction proposal on the chain ────
//
// 投票统一由投票引擎承担,提案通过(或否决)经 / The voting is unified by the voting engine, and the proposal is approved (or rejected) after
// [`voteengine::InternalVoteResultCallback`] 广播回来。 / [`voteengine::InternalVoteResultCallback`] Broadcast back.
// 本 Executor 按 `MODULE_TAG` 前缀认领本模块的提案,非己方返回 Ignored。 / This Executor Claims The Proposal Of This Module With The Prefix `MODULE_TAG`, And Returns Ignored If It Is Not Your Own.
pub struct InternalVoteExecutor<T>(core::marker::PhantomData<T>);

impl<T: pallet::Config> InternalVoteResultCallback for InternalVoteExecutor<T> {
    fn on_internal_vote_finalized(
        proposal_id: u128,
        approved: bool,
    ) -> Result<ProposalExecutionOutcome, sp_runtime::DispatchError> {
        let raw = match voteengine::Pallet::<T>::get_proposal_data(proposal_id) {
            Some(raw)
                if voteengine::Pallet::<T>::is_proposal_owner(proposal_id, crate::MODULE_TAG)
                    && raw.starts_with(crate::MODULE_TAG) =>
            {
                raw
            }
            _ => return Ok(ProposalExecutionOutcome::Ignored),
        };
        if !approved {
            return Ok(ProposalExecutionOutcome::Executed);
        }
        let action = DestroyAction::<T::AccountId, BalanceOf<T>>::decode(
            &mut &raw[crate::MODULE_TAG.len()..],
        )
        .map_err(|_| pallet::Error::<T>::ProposalActionNotFound)?;

        match pallet::Pallet::<T>::try_execute_destroy_from_action(proposal_id, action) {
            Ok(()) => Ok(ProposalExecutionOutcome::Executed),
            Err(_) => {
                pallet::Pallet::<T>::deposit_event(pallet::Event::<T>::DestroyExecutionFailed {
                    proposal_id,
                });
                Ok(ProposalExecutionOutcome::RetryableFailed)
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
