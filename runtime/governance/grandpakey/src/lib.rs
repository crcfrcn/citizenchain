//! 管理机构GRANDPA密钥正常轮换和内部投票紧急恢复。 / The management agency GRANDPA key is normally rotated and internal voting is urgently restored.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{ensure, pallet_prelude::*, traits::StorageVersion, Blake2_128Concat};
use frame_system::pallet_prelude::*;
#[cfg(feature = "runtime-benchmarks")]
use primitives::cid::country::country_cb::COUNTRY_CB;
use scale_info::TypeInfo;
use engingcore::{
    types::{CidNumber, InstitutionCode, RoleCode, NRC, PRC},
    InternalVoteResultCallback, ProposalCancelDecision, ProposalExecutionOutcome,
    PROPOSAL_KIND_INTERNAL, STAGE_INTERNAL, STATUS_PASSED,
};

pub const MODULE_TAG: &[u8] = b"gra-key";

pub use pallet::*;
pub use proof::signing_digest as proof_signing_digest;
pub use proof::{GrandpaKeyChangeKind, GrandpaKeyProofPayload};

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
mod proof;
mod recovery;
mod rotation;
pub mod weights;

const STORAGE_VERSION: StorageVersion = StorageVersion::new(1);

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
/// 紧急恢复内部投票绑定的业务动作；不保存私钥或重复保存签名。 / Urgently restore the business action of internal voting binding; do not save the private key or save the signature repeatedly.
pub struct EmergencyGrandpaKeyRecoveryAction<AccountId, BlockNumber> {
    pub actor_cid_number: CidNumber,
    pub actor_role_code: RoleCode,
    pub initiator_account_id: AccountId,
    pub old_public_key: [u8; 32],
    pub new_public_key: [u8; 32],
    pub proof_nonce: u64,
    pub proof_expires_at: BlockNumber,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
/// 已由 `pallet-grandpa` 接受调度、等待 authority set 实际生效的变更。 / The changes that have been scheduled by `pallet-grandpa` and wait for the authority set to take effect.
pub struct PendingGrandpaKeyChangeState<AccountId, BlockNumber> {
    pub actor_cid_number: CidNumber,
    pub initiator_account_id: AccountId,
    pub old_public_key: [u8; 32],
    pub new_public_key: [u8; 32],
    pub proof_nonce: u64,
    pub change_kind: GrandpaKeyChangeKind,
    pub proposal_id: Option<u128>,
    pub expected_set_id: u64,
    pub scheduled_at: BlockNumber,
    pub activate_at: BlockNumber,
}

/// 只允许 NRC 与 PRC 使用本模块；PRB 没有 GRANDPA authority。 / Only NRC and PRC are allowed to use this module; PRB does not have GRANDPA authority.
fn cid_org(actor_cid_number: &[u8]) -> Option<InstitutionCode> {
    let actor_text = core::str::from_utf8(actor_cid_number).ok()?;
    match engingcore::types::institution_code_from_cid_number(actor_text)? {
        NRC => Some(NRC),
        PRC => Some(PRC),
        _ => None,
    }
}

// 两条外部调用的参数数量由固定 SCALE 协议决定；不得把签名或证明字段藏入不透明字节。 / THE NUMBER OF PARAMETERS FOR TWO EXTERNAL CALLS IS DETERMINED BY THE FIXED SCALE PROTOCOL; THE SIGNATURE OR PROOF FIELD SHALL NOT BE HIDDEN IN OPAQUE BYTES.
#[allow(clippy::too_many_arguments)]
#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::{proof, weights::WeightInfo};
    use sp_std::vec::Vec;
    use engingcore::InternalVoteEngine;

    #[pallet::config]
    pub trait Config: frame_system::Config + engingcore::Config + pallet_grandpa::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        #[pallet::constant]
        type GrandpaChangeDelay: Get<BlockNumberFor<Self>>;

        /// 紧急恢复只调用现有内部投票引擎创建提案，不在业务模块复制投票流程。 / Emergency recovery only calls the existing internal voting engine to create proposals, and does not copy the voting process in the business module.
        type InternalVoteEngine: engingcore::InternalVoteEngine<Self::AccountId>;

        /// `CID + 岗位码 + account_id` 机构岗位授权唯一真源。 / `CID + job code + account_id` The only true source of institutional position authorization.
        type InstitutionRoleAuthorization: entitybase::InstitutionRoleAuthorizationQuery<
            Self::AccountId,
        >;

        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 各机构最后一次已经实际生效的 GRANDPA 公钥。 / The last GRANDPA public key of each institution has actually taken effect.
    #[pallet::storage]
    #[pallet::getter(fn current_grandpa_key)]
    pub type CurrentGrandpaKeys<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumber, [u8; 32], OptionQuery>;

    /// 已生效公钥到机构 CID 的唯一反向索引。 / The unique reverse index of the effective public key to the institution CID.
    #[pallet::storage]
    #[pallet::getter(fn key_owner)]
    pub type GrandpaKeyOwnerByKey<T: Config> =
        StorageMap<_, Blake2_128Concat, [u8; 32], CidNumber, OptionQuery>;

    /// 正在投票或等待生效的新公钥占用，防止并发提案复用同一公钥。 / The new public key is being voted on or waiting for it to take effect to prevent the concurrent proposal from reuse the same public key.
    #[pallet::storage]
    #[pallet::getter(fn reserved_key_owner)]
    pub type ReservedGrandpaKeys<T: Config> =
        StorageMap<_, Blake2_128Concat, [u8; 32], CidNumber, OptionQuery>;

    /// 每个机构下一份持钥证明必须使用的 nonce。 / The nonce that each institution must use for the next key certificate.
    #[pallet::storage]
    #[pallet::getter(fn next_proof_nonce)]
    pub type NextGrandpaKeyProofNonce<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumber, u64, ValueQuery>;

    /// 每个机构尚未终态的紧急恢复提案；正常更换不能越过它。 / Each institution has not yet finalized the emergency recovery proposal; normal replacement cannot go beyond it.
    #[pallet::storage]
    #[pallet::getter(fn active_emergency_recovery)]
    pub type ActiveEmergencyRecoveryByInstitution<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumber, u128, OptionQuery>;

    /// 全链唯一的已调度 GRANDPA 变更，与 `pallet-grandpa` 单 pending 限制一致。 / The only scheduled GRANDPA change in the whole chain is consistent with the `pallet-grandpa` pending limit.
    #[pallet::storage]
    #[pallet::getter(fn pending_grandpa_key_change)]
    pub type PendingGrandpaKeyChange<T: Config> =
        StorageValue<_, PendingGrandpaKeyChangeState<T::AccountId, BlockNumberFor<T>>, OptionQuery>;

    #[pallet::genesis_config]
    pub struct GenesisConfig<T: Config> {
        /// 宿主预设从冻结链规传入登记，测试提供显式夹具。 / The host presets the registration from the frozen chain gauge, and the test provides explicit fixtures.
        pub registered_keys: Vec<(CidNumber, [u8; 32])>,
        pub _phantom: core::marker::PhantomData<T>,
    }

    impl<T: Config> Default for GenesisConfig<T> {
        fn default() -> Self {
            Self { registered_keys: Vec::new(), _phantom: Default::default() }
        }
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            for (cid, key) in &self.registered_keys {
                assert!(
                    !CurrentGrandpaKeys::<T>::contains_key(cid)
                        && !GrandpaKeyOwnerByKey::<T>::contains_key(key),
                    "GRANDPA 初始登记重复"
                );
                Pallet::<T>::validate_public_key(*key).expect("GRANDPA 初始登记公钥有效");
                CurrentGrandpaKeys::<T>::insert(cid, key);
                GrandpaKeyOwnerByKey::<T>::insert(key, cid);
            }
        }
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_initialize(_now: BlockNumberFor<T>) -> Weight {
            if Self::reconcile_pending_change() {
                T::DbWeight::get().reads_writes(7, 5)
            } else {
                T::DbWeight::get().reads(4)
            }
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 已创建目标机构自己的委员内部投票紧急恢复提案。 / An emergency recovery proposal has been created for the internal voting of the members of the target institution.
        EmergencyRecoveryProposed {
            proposal_id: u128,
            institution_code: InstitutionCode,
            actor_cid_number: CidNumber,
            initiator_account_id: T::AccountId,
            old_public_key: [u8; 32],
            new_public_key: [u8; 32],
            proof_nonce: u64,
        },
        /// 正常更换已通过双密钥证明并调度延迟生效。 / The normal replacement has been certified by the double key and delayed scheduling.
        RoutineRotationScheduled {
            actor_cid_number: CidNumber,
            initiator_account_id: T::AccountId,
            old_public_key: [u8; 32],
            new_public_key: [u8; 32],
            proof_nonce: u64,
            expected_set_id: u64,
            activate_at: BlockNumberFor<T>,
        },
        /// 紧急恢复内部投票通过，authority set 变更已调度。 / The internal vote was approved for emergency recovery, and the authority set change has been scheduled.
        EmergencyRecoveryScheduled {
            proposal_id: u128,
            actor_cid_number: CidNumber,
            old_public_key: [u8; 32],
            new_public_key: [u8; 32],
            expected_set_id: u64,
            activate_at: BlockNumberFor<T>,
        },
        /// 新 authority 已在链上实际生效；节点可在该事件 finalized 后删除旧私钥。 / The new authority has actually taken effect on the chain; the node can delete the old private key after the event is finalized.
        GrandpaKeyActivated {
            actor_cid_number: CidNumber,
            old_public_key: [u8; 32],
            new_public_key: [u8; 32],
            change_kind: GrandpaKeyChangeKind,
            expected_set_id: u64,
        },
        /// 紧急恢复提案已通过，但调度暂时失败，可由投票引擎重试。 / The emergency recovery proposal has been approved, but the dispatch has failed temporarily and can be retried by the voting engine.
        EmergencyRecoveryExecutionFailed { proposal_id: u128 },
        /// 被否决或确定不可执行的紧急恢复已释放公钥占用。 / The public key has been released for emergency recovery that has been rejected or determined to be unenforceable.
        EmergencyRecoveryClosed {
            proposal_id: u128,
            actor_cid_number: CidNumber,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        InvalidInstitution,
        UnauthorizedAdmin,
        ProposalActionNotFound,
        ProposalNotPassed,
        CurrentGrandpaKeyNotFound,
        NewKeyIsZero,
        InvalidEd25519Key,
        NewKeyUnchanged,
        NewKeyAlreadyUsed,
        NewKeyAlreadyReserved,
        OldAuthorityNotFound,
        GrandpaChangePending,
        EmergencyRecoveryAlreadyActive,
        EmergencyRecoveryNotActive,
        InvalidProofNonce,
        ProofExpired,
        InvalidOldKeySignature,
        InvalidNewKeySignature,
        ProofNonceOverflow,
        SetIdOverflow,
        ProposalStillExecutable,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 旧私钥不可用时，由目标机构委员发起本机构内部投票恢复。 / When the old private key is not available, the members of the target institution shall initiate the internal voting of the institution to restore.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_emergency_grandpa_key_recovery())]
        pub fn propose_emergency_grandpa_key_recovery(
            origin: OriginFor<T>,
            actor_cid_number: CidNumber,
            actor_role_code: RoleCode,
            new_public_key: [u8; 32],
            proof_nonce: u64,
            proof_expires_at: BlockNumberFor<T>,
            new_public_key_signature: [u8; 64],
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let institution_code =
                cid_org(actor_cid_number.as_slice()).ok_or(Error::<T>::InvalidInstitution)?;
            ensure!(
                ActiveEmergencyRecoveryByInstitution::<T>::get(actor_cid_number.clone()).is_none(),
                Error::<T>::EmergencyRecoveryAlreadyActive
            );
            Self::ensure_proof_window(&actor_cid_number, proof_nonce, proof_expires_at)?;
            let (old_public_key, _) =
                Self::current_key_and_next_authorities(&actor_cid_number, new_public_key, false)?;

            let proof_payload = proof::payload::<T>(
                actor_cid_number.clone(),
                actor_role_code.clone(),
                who.clone(),
                old_public_key,
                new_public_key,
                proof_nonce,
                proof_expires_at,
                GrandpaKeyChangeKind::EmergencyRecovery,
            );
            ensure!(
                proof::verify_signature(new_public_key, new_public_key_signature, &proof_payload),
                Error::<T>::InvalidNewKeySignature
            );

            let action = EmergencyGrandpaKeyRecoveryAction {
                actor_cid_number: actor_cid_number.clone(),
                actor_role_code: actor_role_code.clone(),
                initiator_account_id: who.clone(),
                old_public_key,
                new_public_key,
                proof_nonce,
                proof_expires_at,
            };
            let mut encoded_action = Vec::from(crate::MODULE_TAG);
            encoded_action.extend_from_slice(&action.encode());
            let vote_plan = Self::build_emergency_vote_plan(
                &who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                &encoded_action,
            )?;
            let proposal_id = T::InternalVoteEngine::create_institution_proposal_with_data(
                who.clone(),
                institution_code,
                actor_cid_number.to_vec(),
                None,
                Vec::from([actor_cid_number.to_vec()]),
                vote_plan,
                encoded_action,
            )?;

            ActiveEmergencyRecoveryByInstitution::<T>::insert(
                actor_cid_number.clone(),
                proposal_id,
            );
            ReservedGrandpaKeys::<T>::insert(new_public_key, actor_cid_number.clone());
            Self::consume_proof_nonce(&actor_cid_number, proof_nonce)?;
            Self::deposit_event(Event::<T>::EmergencyRecoveryProposed {
                proposal_id,
                institution_code,
                actor_cid_number,
                initiator_account_id: who,
                old_public_key,
                new_public_key,
                proof_nonce,
            });
            Ok(())
        }

        /// 旧、新 GRANDPA 私钥都可用时，由目标机构单个委员直接调度正常更换。 / When the old and new GRANDPA private keys are available, a single member of the target institution will directly dispatch the normal replacement.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::schedule_grandpa_key_rotation())]
        pub fn schedule_grandpa_key_rotation(
            origin: OriginFor<T>,
            actor_cid_number: CidNumber,
            actor_role_code: RoleCode,
            new_public_key: [u8; 32],
            proof_nonce: u64,
            proof_expires_at: BlockNumberFor<T>,
            old_public_key_signature: [u8; 64],
            new_public_key_signature: [u8; 64],
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            cid_org(actor_cid_number.as_slice()).ok_or(Error::<T>::InvalidInstitution)?;
            ensure!(
                ActiveEmergencyRecoveryByInstitution::<T>::get(actor_cid_number.clone()).is_none(),
                Error::<T>::EmergencyRecoveryAlreadyActive
            );
            Self::authorize_routine_rotation(
                &who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
            )?;
            Self::ensure_proof_window(&actor_cid_number, proof_nonce, proof_expires_at)?;
            let (old_public_key, next_authorities) =
                Self::current_key_and_next_authorities(&actor_cid_number, new_public_key, false)?;
            let proof_payload = proof::payload::<T>(
                actor_cid_number.clone(),
                actor_role_code,
                who.clone(),
                old_public_key,
                new_public_key,
                proof_nonce,
                proof_expires_at,
                GrandpaKeyChangeKind::RoutineRotation,
            );
            ensure!(
                proof::verify_signature(old_public_key, old_public_key_signature, &proof_payload),
                Error::<T>::InvalidOldKeySignature
            );
            ensure!(
                proof::verify_signature(new_public_key, new_public_key_signature, &proof_payload),
                Error::<T>::InvalidNewKeySignature
            );

            let pending = Self::schedule_replacement(
                actor_cid_number.clone(),
                who.clone(),
                old_public_key,
                new_public_key,
                proof_nonce,
                GrandpaKeyChangeKind::RoutineRotation,
                None,
                next_authorities,
            )?;
            Self::consume_proof_nonce(&actor_cid_number, proof_nonce)?;
            Self::deposit_event(Event::<T>::RoutineRotationScheduled {
                actor_cid_number,
                initiator_account_id: who,
                old_public_key,
                new_public_key,
                proof_nonce,
                expected_set_id: pending.expected_set_id,
                activate_at: pending.activate_at,
            });
            Ok(())
        }
    }

    impl<T: Config> Pallet<T> {
        fn ensure_proof_window(
            actor_cid_number: &CidNumber,
            proof_nonce: u64,
            proof_expires_at: BlockNumberFor<T>,
        ) -> Result<(), Error<T>> {
            ensure!(
                NextGrandpaKeyProofNonce::<T>::get(actor_cid_number.clone()) == proof_nonce,
                Error::<T>::InvalidProofNonce
            );
            ensure!(
                frame_system::Pallet::<T>::block_number() <= proof_expires_at,
                Error::<T>::ProofExpired
            );
            ensure!(
                proof_nonce.checked_add(1).is_some(),
                Error::<T>::ProofNonceOverflow
            );
            Ok(())
        }

        fn consume_proof_nonce(
            actor_cid_number: &CidNumber,
            proof_nonce: u64,
        ) -> Result<(), Error<T>> {
            let next = proof_nonce
                .checked_add(1)
                .ok_or(Error::<T>::ProofNonceOverflow)?;
            NextGrandpaKeyProofNonce::<T>::insert(actor_cid_number.clone(), next);
            Ok(())
        }

        pub(crate) fn cleanup_recovery(
            proposal_id: u128,
            action: &EmergencyGrandpaKeyRecoveryAction<T::AccountId, BlockNumberFor<T>>,
        ) {
            if ActiveEmergencyRecoveryByInstitution::<T>::get(action.actor_cid_number.clone())
                == Some(proposal_id)
            {
                ActiveEmergencyRecoveryByInstitution::<T>::remove(action.actor_cid_number.clone());
            }
            if ReservedGrandpaKeys::<T>::get(action.new_public_key)
                == Some(action.actor_cid_number.clone())
            {
                ReservedGrandpaKeys::<T>::remove(action.new_public_key);
            }
        }

        pub(crate) fn validate_emergency_action(
            proposal_id: u128,
            action: &EmergencyGrandpaKeyRecoveryAction<T::AccountId, BlockNumberFor<T>>,
        ) -> Result<Vec<(sp_consensus_grandpa::AuthorityId, u64)>, Error<T>> {
            ensure!(
                ActiveEmergencyRecoveryByInstitution::<T>::get(action.actor_cid_number.clone())
                    == Some(proposal_id),
                Error::<T>::EmergencyRecoveryNotActive
            );
            ensure!(
                ReservedGrandpaKeys::<T>::get(action.new_public_key)
                    == Some(action.actor_cid_number.clone()),
                Error::<T>::EmergencyRecoveryNotActive
            );
            let (current_public_key, next_authorities) = Self::current_key_and_next_authorities(
                &action.actor_cid_number,
                action.new_public_key,
                true,
            )?;
            ensure!(
                current_public_key == action.old_public_key,
                Error::<T>::OldAuthorityNotFound
            );
            use entitybase::{InstitutionRoleAuthorizationQuery, RolePermissionOperation};
            let subject = entitybase::RoleSubject {
                cid_number: action.actor_cid_number.to_vec(),
                role_code: action.actor_role_code.to_vec(),
            };
            let action_id = entitybase::BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec(),
                action_code:
                    entitybase::business_action::ACTION_GRANDPA_KEY_EMERGENCY_RECOVERY,
            };
            ensure!(
                T::InstitutionRoleAuthorization::is_authorized(
                    &action.initiator_account_id,
                    &subject,
                    &action_id,
                    RolePermissionOperation::Propose,
                ),
                Error::<T>::UnauthorizedAdmin
            );
            Ok(next_authorities)
        }

        pub(crate) fn try_execute_emergency_action(
            proposal_id: u128,
            action: EmergencyGrandpaKeyRecoveryAction<T::AccountId, BlockNumberFor<T>>,
        ) -> DispatchResult {
            let proposal = engingcore::Pallet::<T>::proposals(proposal_id)
                .ok_or(Error::<T>::ProposalActionNotFound)?;
            let institution_code = cid_org(action.actor_cid_number.as_slice())
                .ok_or(Error::<T>::InvalidInstitution)?;
            ensure!(
                engingcore::Pallet::<T>::is_callback_execution_scope(proposal_id)
                    && engingcore::Pallet::<T>::is_proposal_owner(proposal_id, crate::MODULE_TAG,)
                    && proposal.kind == PROPOSAL_KIND_INTERNAL
                    && proposal.stage == STAGE_INTERNAL
                    && proposal.status == STATUS_PASSED
                    && proposal.internal_code == Some(institution_code)
                    && proposal
                        .actor_cid_number
                        .as_ref()
                        .map(|value| value.as_slice())
                        == Some(action.actor_cid_number.as_slice())
                    && proposal.execution_account_id.is_none(),
                Error::<T>::ProposalNotPassed
            );

            let next_authorities = Self::validate_emergency_action(proposal_id, &action)?;
            let pending = Self::schedule_replacement(
                action.actor_cid_number.clone(),
                action.initiator_account_id,
                action.old_public_key,
                action.new_public_key,
                action.proof_nonce,
                GrandpaKeyChangeKind::EmergencyRecovery,
                Some(proposal_id),
                next_authorities,
            )?;
            ActiveEmergencyRecoveryByInstitution::<T>::remove(action.actor_cid_number.clone());
            Self::deposit_event(Event::<T>::EmergencyRecoveryScheduled {
                proposal_id,
                actor_cid_number: action.actor_cid_number,
                old_public_key: action.old_public_key,
                new_public_key: action.new_public_key,
                expected_set_id: pending.expected_set_id,
                activate_at: pending.activate_at,
            });
            Ok(())
        }
    }
}

/// 紧急恢复内部投票终态回调；投票本身全部由 votingengine/internalvote 负责。 / Urgently resume the internal voting final state callback; the voting itself is all responsible for votingengine/internalvote.
pub struct InternalVoteExecutor<T>(core::marker::PhantomData<T>);

impl<T: pallet::Config> InternalVoteResultCallback for InternalVoteExecutor<T> {
    fn on_internal_vote_finalized(
        proposal_id: u128,
        approved: bool,
    ) -> Result<ProposalExecutionOutcome, sp_runtime::DispatchError> {
        let raw = match engingcore::Pallet::<T>::get_proposal_data(proposal_id) {
            Some(raw)
                if engingcore::Pallet::<T>::is_proposal_owner(proposal_id, crate::MODULE_TAG)
                    && raw.starts_with(crate::MODULE_TAG) =>
            {
                raw
            }
            _ => return Ok(ProposalExecutionOutcome::Ignored),
        };
        let action = EmergencyGrandpaKeyRecoveryAction::<T::AccountId, BlockNumberFor<T>>::decode(
            &mut &raw[crate::MODULE_TAG.len()..],
        )
        .map_err(|_| pallet::Error::<T>::ProposalActionNotFound)?;

        if !approved {
            pallet::Pallet::<T>::cleanup_recovery(proposal_id, &action);
            pallet::Pallet::<T>::deposit_event(pallet::Event::<T>::EmergencyRecoveryClosed {
                proposal_id,
                actor_cid_number: action.actor_cid_number,
            });
            return Ok(ProposalExecutionOutcome::Executed);
        }

        match pallet::Pallet::<T>::try_execute_emergency_action(proposal_id, action.clone()) {
            Ok(()) => Ok(ProposalExecutionOutcome::Executed),
            Err(error) if error == pallet::Error::<T>::GrandpaChangePending.into() => {
                pallet::Pallet::<T>::deposit_event(
                    pallet::Event::<T>::EmergencyRecoveryExecutionFailed { proposal_id },
                );
                Ok(ProposalExecutionOutcome::RetryableFailed)
            }
            Err(_) => {
                pallet::Pallet::<T>::cleanup_recovery(proposal_id, &action);
                pallet::Pallet::<T>::deposit_event(
                    pallet::Event::<T>::EmergencyRecoveryExecutionFailed { proposal_id },
                );
                Ok(ProposalExecutionOutcome::FatalFailed)
            }
        }
    }

    fn can_cancel_passed_proposal(
        proposal_id: u128,
    ) -> Result<ProposalCancelDecision, sp_runtime::DispatchError> {
        let raw = match engingcore::Pallet::<T>::get_proposal_data(proposal_id) {
            Some(raw)
                if engingcore::Pallet::<T>::is_proposal_owner(proposal_id, crate::MODULE_TAG)
                    && raw.starts_with(crate::MODULE_TAG) =>
            {
                raw
            }
            _ => return Ok(ProposalCancelDecision::Ignored),
        };
        let action = EmergencyGrandpaKeyRecoveryAction::<T::AccountId, BlockNumberFor<T>>::decode(
            &mut &raw[crate::MODULE_TAG.len()..],
        )
        .map_err(|_| pallet::Error::<T>::ProposalActionNotFound)?;
        match pallet::Pallet::<T>::validate_emergency_action(proposal_id, &action) {
            Ok(_) => Err(pallet::Error::<T>::ProposalStillExecutable.into()),
            Err(pallet::Error::<T>::GrandpaChangePending) => {
                Err(pallet::Error::<T>::GrandpaChangePending.into())
            }
            Err(_) => {
                pallet::Pallet::<T>::cleanup_recovery(proposal_id, &action);
                pallet::Pallet::<T>::deposit_event(pallet::Event::<T>::EmergencyRecoveryClosed {
                    proposal_id,
                    actor_cid_number: action.actor_cid_number,
                });
                Ok(ProposalCancelDecision::Allow)
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
