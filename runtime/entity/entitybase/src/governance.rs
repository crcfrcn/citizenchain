//! 治理提案、业务动作及状态摘要。 / Governance proposals, business actions and state digests.

extern crate alloc;

use alloc::vec::Vec;
use codec::{Decode, Encode};
use frame_support::dispatch::DispatchResult;
use frame_support::pallet_prelude::DecodeWithMemTracking;
use genesis::cid::code::InstitutionCode;
use scale_info::TypeInfo;
use sp_runtime::{
    traits::{BlakeTwo256, Hash},
    Debug,
};

use crate::{
    BusinessActionId, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionRoleStatus, RolePermissionOperation,
};

pub use crate::{appointments::*, configuration::*, registration::NewInstitutionRegistration};

/// Runtime与登记客户端共用的授权状态指纹；snapshot只含机构授权事实，余额不参与。 / The authorization status fingerprint shared by Runtime and the registration client; snapshot only contains the fact of institutional authorization, and the balance does not participate.
/// 各方必须使用相同字段顺序和有序岗位集合，不读取或创建任何storage。 / All parties must use the same field sequence and orderly post collection, and do not read or create any storage.
pub fn registration_state_hash<Snapshot: Encode>(
    module_tag: &[u8],
    snapshot: &Snapshot,
) -> [u8; 32] {
    BlakeTwo256::hash_of(&(module_tag, snapshot)).into()
}

/// 来源绑定真实已签名登记内容和origin；Registry与治理提案引用分开解释。 / Bind provenance to the actual signed registration content and origin; interpret Registry references separately from governance-proposal references.
pub fn registration_reference<Payload: Encode>(module_tag: &[u8], payload: &Payload) -> [u8; 32] {
    BlakeTwo256::hash_of(&(module_tag, InstitutionAssignmentSource::Registry, payload)).into()
}

/// 创建动态岗位时提交的权限规格。 / Permission specifications submitted when creating dynamic positions.
///
/// 创建者不知道 runtime 即将生成的岗位码，因此这里只提交业务动作和操作；entity / The creator does not know the job code that runtime is about to generate, so only business actions and operations are submitted here; entity
/// 在执行通过提案时补齐完整 `RoleSubject`，形成 `RoleBusinessPermission`。 / Complete the `RoleSubject` when executing the proposal to form `RoleBusinessPermission`.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct RolePermissionSpec {
    pub business_action_id: BusinessActionId<Vec<u8>>,
    pub operation: RolePermissionOperation,
}

/// 单条目标任职。 / Single target position.
///
/// 每位任职人员独立携带任期和来源，避免整体换届接口把存量成员错误改成同一任期。 / Each staff member carries the term of office and source independently to avoid the overall change interface to mistakenly change the stock members to the same term of office.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionAssignmentTarget {
    pub person_cid: Vec<u8>,
    pub term_start: u32,
    pub term_end: u32,
    pub assignment_source: InstitutionAssignmentSource,
    pub assignment_source_ref: Vec<u8>,
    pub assignment_status: InstitutionAssignmentStatus,
}

/// 一个岗位的完整目标任职集合。 / The complete target position collection of a position.
///
/// 未出现在结果中的岗位保持不变；出现在结果中的岗位按本集合整体替换。动态岗位 / The positions that do not appear in the results remain unchanged; the positions that appear in the results are replaced as a whole according to this collection. Dynamic positions
/// 可以提交空集合表示暂时空缺，固定创世岗位仍必须满足协议席位数。 / An empty collection can be submitted to indicate temporary vacancy, and the fixed creation position must still meet the agreed number of seats.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionRoleAssignmentChange {
    pub role_code: Vec<u8>,
    pub assignments: Vec<InstitutionAssignmentTarget>,
}

/// 动态岗位唯一允许的生命周期操作。 / The only lifecycle operation allowed in dynamic positions.
///
/// 创建时禁止提交岗位码；改名不能夹带权限或任期变化；删除后岗位码由 / It is forbidden to submit the job code when creating; the name change cannot be changed with permission or term of office; after deletion, the job code is
/// `UsedRoleCodes` 永久占用，不存在恢复或复用分支。 / `UsedRoleCodes` is permanently occupied, and there is no recovery or reuse branch.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub enum InstitutionRoleMutation {
    /// 创建新动态岗位，并原子写入非空原生权限与初始任职。 / Create a new dynamic role and atomically write its nonempty native permissions and initial appointments.
    Create {
        role_name: Vec<u8>,
        term_required: bool,
        seats: u32,
        permissions: Vec<RolePermissionSpec>,
        assignments: Vec<InstitutionAssignmentTarget>,
    },
    /// 只修改现有动态岗位的公开名称。 / Only modify the public name of the existing dynamic positions.
    Rename {
        role_code: Vec<u8>,
        role_name: Vec<u8>,
    },
    /// 删除现有动态岗位、权限和当前任职；岗位码永久不释放。 / Delete the existing dynamic positions, permissions and current positions; the job code will not be released forever.
    Delete { role_code: Vec<u8> },
    /// 调整普通动态岗位属性；任职变更必须在同一治理结果中满足目标属性。 / Adjust the attributes of ordinary dynamic positions; job changes must meet the target attributes in the same governance results.
    #[codec(index = 3)]
    Configure {
        role_code: Vec<u8>,
        term_required: bool,
        seats: u32,
        role_status: InstitutionRoleStatus,
    },
}

/// 普通动态岗位的完整目标原生权限，不能以空集合隐式删除链上岗位。 / The complete target native permissions of an ordinary dynamic role; an empty set must not implicitly delete an on-chain role.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct RolePermissionChange {
    pub role_code: Vec<u8>,
    pub permissions: Vec<RolePermissionSpec>,
}

/// 机构自身治理的原生权限和共同阈值，不保存模块业务权限。 / The native permissions and common thresholds of the institution's own governance do not save the module business permissions.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionPolicyAction {
    pub permission_changes: Vec<RolePermissionChange>,
    pub threshold: Option<u32>,
}

/// 业务模块交给 entity 的机构治理最终结果。 / The final result of the institutional governance of the business module handed over to the entity.
///
/// 一个结果可以同时调整多个岗位、多个岗位任职及法定代表人；entity 必须在同一 / One result can adjust multiple positions, multiple positions and legal representatives at the same time; entity must be in the same
/// 存储事务内完成任职和法定代表人一致性校验及写入，任一步失败则全部回滚。 / Validate and write appointments and legal-representative consistency within a storage transaction; any failure rolls back every change.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionGovernanceResult {
    pub institution_code: InstitutionCode,
    /// 被治理机构的唯一身份 CID；不得使用主账户或任意账户代替。 / The governed institution's unique CID; neither its main account nor any arbitrary account may substitute for it.
    pub cid_number: Vec<u8>,
    /// 投票引擎分配的提案 ID，用于从提案结果生成动态岗位码。 / Proposal ID assigned by the voting engine and used to derive dynamic role codes from proposal outcomes.
    pub proposal_id: u128,
    pub role_mutations: Vec<InstitutionRoleMutation>,
    pub assignment_changes: Vec<InstitutionRoleAssignmentChange>,
    pub legal_representative_change: Option<InstitutionLegalRepresentativeChange>,
    /// 指向产生此结果的登记、选举、投票或其他业务记录。 / Reference to the registration, election, vote, or other business record that produced this result.
    pub result_source_ref: Vec<u8>,
}

/// 机构岗位、任职和法定代表人治理载荷。 / Institutional positions, positions and legal representatives govern the load.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionGovernanceAction {
    pub role_mutations: Vec<InstitutionRoleMutation>,
    pub assignment_changes: Vec<InstitutionRoleAssignmentChange>,
    pub legal_representative_change: Option<InstitutionLegalRepresentativeChange>,
}

impl InstitutionGovernanceAction {
    /// 宪制岗位的独立任职流程。 / Independent appointment workflow for constitutional roles.
    pub fn is_independent_appointment(
        &self,
        code: InstitutionCode,
        cid: &[u8],
        private: bool,
    ) -> bool {
        if !self.role_mutations.is_empty()
            || self.legal_representative_change.is_some()
            || self.assignment_changes.is_empty()
        {
            return false;
        }
        self.assignment_changes.iter().all(|change| {
            let role = change.role_code.as_slice();
            if private {
                use crate::roles::fixed_role;
                use genesis::genesis::is_citizenchain_foundation_identity;
                is_citizenchain_foundation_identity(code, cid) && fixed_role(role).is_some()
            } else {
                let reserve_appointment = crate::roles::reserve_appointment_role(code, cid)
                    .is_some_and(|spec| spec.role_code.as_bytes() == role);
                !reserve_appointment
                    && (crate::roles::fixed_role_range_by_identity(code, cid, role).is_some()
                        || crate::roles::member_composition_by_identity(code, cid)
                            .is_some_and(|spec| spec.role_code == role))
            }
        })
    }
}

/// 写入 ProposalData 的机构治理提案载荷。 / The institutional governance proposal load written into ProposalData.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct InstitutionGovernanceProposal {
    pub institution_code: InstitutionCode,
    pub cid_number: Vec<u8>,
    pub action: InstitutionGovernanceAction,
}

/// 已完成业务结果写入 entity 的唯一跨模块入口。 / The only cross-module entrance for the completed business results to be written to entity.
pub trait InstitutionGovernanceResultHandler {
    fn apply_institution_governance_result(result: InstitutionGovernanceResult) -> DispatchResult;
}

impl InstitutionGovernanceResultHandler for () {
    fn apply_institution_governance_result(_result: InstitutionGovernanceResult) -> DispatchResult {
        Err(sp_runtime::DispatchError::Other(
            "InstitutionGovernanceResultHandlerNotConfigured",
        ))
    }
}

/// 根据岗位权限生成投票计划并核算快照权重。 / Build the vote plan and charge for its snapshot.
#[macro_export]
macro_rules! impl_vote_plan {
    () => {
        impl<T: Config> Pallet<T> {
            pub fn governance_weight(cid: &CidNumberOf<T>, action: &InstitutionGovernanceAction) -> Weight {
                if Institutions::<T>::get(cid).is_some_and(|info| {
                    entitybase::business_action::is_ordinary_institution(info.institution_code, cid)
                }) {
                    return <T as Config>::WeightInfo::institution_governance()
                        .saturating_add(Self::policy_state_weight(cid, action.encoded_size() as u32));
                }
                let business = BusinessActionId {
                    module_tag: crate::MODULE_TAG.to_vec(),
                    action_code: entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
                };
                let subjects = <Self as entitybase::InstitutionRoleAuthorizationQuery<T::AccountId>>
                    ::role_subjects_with_permission(cid, &business, RolePermissionOperation::Vote).len() as u32;
                <T as Config>::WeightInfo::institution_governance()
                    .max(<T as Config>::WeightInfo::governance_names())
                    .saturating_add(voteengine::Pallet::<T>::frozen_snapshot_weight(
                        T::MaxRoleEntries::get(),
                        subjects,
                    ))
            }

            fn ensure_governance_action_valid(action: &InstitutionGovernanceAction) -> DispatchResult {
                ensure!(
                    action.encoded_size() <= <T as voteengine::Config>::MaxProposalDataLen::get() as usize,
                    Error::<T>::TooManyGovernanceChanges
                );
                let InstitutionGovernanceAction {
                    role_mutations,
                    assignment_changes,
                    legal_representative_change,
                } = action;
                ensure!(
                    !role_mutations.is_empty()
                        || !assignment_changes.is_empty()
                        || legal_representative_change.is_some(),
                    Error::<T>::GovernanceResultEmpty
                );
                use entitybase::roles::{
                    ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT, ROLE_CODE_SYSTEM_ADMINISTRATOR,
                };
                ensure!(
                    legal_representative_change.is_none()
                        && assignment_changes.iter().all(|change| !matches!(
                            change.role_code.as_slice(),
                            ROLE_CODE_LEGAL_REPRESENTATIVE
                                | ROLE_CODE_PRESIDENT
                                | ROLE_CODE_SYSTEM_ADMINISTRATOR
                        )),
                    Error::<T>::RegistrationRoleChangeDenied
                );
                let people = role_mutations
                    .iter()
                    .filter_map(|mutation| match mutation {
                        InstitutionRoleMutation::Create { assignments, .. } => Some(assignments),
                        _ => None,
                    })
                    .chain(assignment_changes.iter().map(|change| &change.assignments))
                    .flatten();
                for target in people {
                    ensure!(
                        target.assignment_source == InstitutionAssignmentSource::InstitutionGovernance,
                        Error::<T>::InvalidAssignmentSource
                    );
                    ensure!(
                        Self::has_person_binding(&target.person_cid),
                        Error::<T>::InvalidAssignmentPerson
                    );
                }
                Ok(())
            }

            #[allow(clippy::too_many_arguments)]
            #[frame_support::transactional]
            pub(crate) fn build_institution_vote_plan(
                who: &T::AccountId,
                cid_number: &[u8],
                proposer_role_code: &[u8],
                action_code: u32,
                business_data: &[u8],
            ) -> Result<VotePlanOf<T::AccountId>, sp_runtime::DispatchError> {
                let business_action_id = BusinessActionId {
                    module_tag: crate::MODULE_TAG.to_vec(),
                    action_code,
                };
                let proposer_subject = entitybase::RoleSubject {
                    cid_number: cid_number.to_vec(),
                    role_code: proposer_role_code.to_vec(),
                };
                ensure!(
                    <Self as InstitutionRoleAuthorizationQuery<T::AccountId>>::is_authorized(
                        who,
                        &proposer_subject,
                        &business_action_id,
                        RolePermissionOperation::Propose,
                    ),
                    Error::<T>::PermissionDenied
                );
                let voter_roles =
                    <Self as InstitutionRoleAuthorizationQuery<T::AccountId>>::role_subjects_with_permission(
                        cid_number,
                        &business_action_id,
                        RolePermissionOperation::Vote,
                    );
                let voter_roles = if Institutions::<T>::get(
                    CidNumberOf::<T>::try_from(cid_number.to_vec())
                        .map_err(|_| Error::<T>::InvalidCidNumber)?,
                )
                .is_some_and(|info| {
                    entitybase::business_action::is_ordinary_institution(info.institution_code, cid_number)
                }) {
                    voter_roles
                        .into_iter()
                        .filter(|role| !Self::snapshot_role_persons(cid_number, &role.role_code).is_empty())
                        .collect()
                } else {
                    voter_roles
                };

                let owner: BoundedVec<
                    u8,
                    frame_support::traits::ConstU32<{ entitybase::BUSINESS_MODULE_TAG_MAX_BYTES }>,
                > = crate::MODULE_TAG
                    .to_vec()
                    .try_into()
                    .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?;
                let proposer_cid = CidNumber::try_from(cid_number.to_vec())
                    .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?;
                let proposer_role = RoleCode::try_from(proposer_role_code.to_vec())
                    .map_err(|_| voteengine::Error::<T>::InvalidVotePlan)?;
                let voter_subjects = voter_roles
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
                VotePlanOf::<T::AccountId>::try_new(
                    BusinessActionId {
                        module_tag: owner.clone(),
                        action_code,
                    },
                    owner,
                    AuthorizationSubject::Institution(RoleSubject {
                        cid_number: proposer_cid,
                        role_code: proposer_role,
                    }),
                    voter_subjects,
                    VotingEngineKind::Internal,
                    sp_io::hashing::blake2_256(business_data),
                )
                .map_err(|_| voteengine::Error::<T>::InvalidVotePlan.into())
            }
        }
    };
}

/// 按机构模块和业务动作分发专门任职的投票结果。
#[macro_export]
macro_rules! impl_vote_callback {
    () => {
        pub struct InternalVoteExecutor<T>(core::marker::PhantomData<T>);

        impl<T: pallet::Config> InternalVoteResultCallback for InternalVoteExecutor<T> {
            fn on_internal_vote_finalized(
                proposal_id: u128,
                approved: bool,
            ) -> Result<ProposalExecutionOutcome, sp_runtime::DispatchError> {
                use frame_support::storage::{with_transaction, TransactionOutcome};
                let Some(raw) = voteengine::Pallet::<T>::get_proposal_data(proposal_id) else {
                    return Ok(ProposalExecutionOutcome::Ignored);
                };
                let Some(data) = raw.strip_prefix(crate::MODULE_TAG) else {
                    return Ok(ProposalExecutionOutcome::Ignored);
                };
                let Some((&ACTION_GOVERNANCE, payload)) = data.split_first() else {
                    return Ok(ProposalExecutionOutcome::FatalFailed);
                };
                if !approved {
                    return Ok(ProposalExecutionOutcome::Executed);
                }
                let Ok(proposal) = InstitutionGovernanceProposal::decode_all(&mut &payload[..]) else {
                    return Ok(ProposalExecutionOutcome::FatalFailed);
                };
                let result = with_transaction(|| match Pallet::<T>::execute_governance_proposal(proposal_id, proposal) {
                    Ok(()) => TransactionOutcome::Commit(Ok(())),
                    Err(error) => TransactionOutcome::Rollback(Err(error)),
                });
                Ok(match result {
                    Ok(()) => ProposalExecutionOutcome::Executed,
                    Err(error) if error == Error::<T>::InstitutionPolicyDenied.into() => ProposalExecutionOutcome::FatalFailed,
                    Err(_) => ProposalExecutionOutcome::RetryableFailed,
                })
            }

            fn execution_weight() -> frame_support::weights::Weight {
                use crate::weights::WeightInfo;
                <T as crate::pallet::Config>::WeightInfo::policy_state(
                    entitybase::institution_governance::MAX_POLICY_ROLES,
                    entitybase::institution_governance::MAX_POLICY_PERMISSIONS,
                    T::MaxRoleEntries::get(),
                    <T as voteengine::Config>::MaxProposalDataLen::get().saturating_add(255) / 256,
                )
                .max(<T as crate::pallet::Config>::WeightInfo::institution_governance())
                .max(<T as crate::pallet::Config>::WeightInfo::governance_names())
            }
        }
    };
}
