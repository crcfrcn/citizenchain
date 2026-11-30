//! 装配Runtime升级测试环境及联合投票授权夹具。 / Assemble Runtime upgrade test environment and joint voting authorization fixtures.

#![cfg(test)]

use super::*;
use codec::Decode;
use core::cell::RefCell;
use frame_support::{assert_noop, assert_ok, derive_impl, traits::ConstU32};
use frame_system as system;
use sp_runtime::{
    traits::{Hash, IdentityLookup},
    AccountId32, BuildStorage, DispatchError,
};

type Block = frame_system::mocking::MockBlock<Test>;

#[frame_support::runtime]
mod runtime {
    #[runtime::runtime]
    #[runtime::derive(
        RuntimeCall,
        RuntimeEvent,
        RuntimeError,
        RuntimeOrigin,
        RuntimeFreezeReason,
        RuntimeHoldReason,
        RuntimeSlashReason,
        RuntimeLockId,
        RuntimeTask,
        RuntimeViewFunction
    )]
    pub struct Test;

    #[runtime::pallet_index(0)]
    pub type System = frame_system;

    #[runtime::pallet_index(1)]
    pub type VotingEngine = engingcore;

    #[runtime::pallet_index(99)]
    pub type InternalVote = internalvote;

    #[runtime::pallet_index(2)]
    pub type Upgrade = super;

    #[runtime::pallet_index(3)]
    pub type Timestamp = pallet_timestamp;

    #[runtime::pallet_index(4)]
    pub type Difficulty = difficulty;
}

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl system::Config for Test {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = IdentityLookup<Self::AccountId>;
}

impl pallet_timestamp::Config for Test {
    type Moment = u64;
    type OnTimestampSet = ();
    type MinimumPeriod = frame_support::traits::ConstU64<1>;
    type WeightInfo = ();
}

impl difficulty::Config for Test {
    type WeightInfo = ();
}

pub struct EnsureJointProposerForTest;
impl frame_support::traits::EnsureOrigin<RuntimeOrigin> for EnsureJointProposerForTest {
    type Success = AccountId32;

    fn try_origin(o: RuntimeOrigin) -> Result<Self::Success, RuntimeOrigin> {
        let who = frame_system::EnsureSigned::<AccountId32>::try_origin(o)?;
        if who == nrc_admin() || who == prc_admin() || who == ordinary_staff_admin() {
            Ok(who)
        } else {
            Err(RuntimeOrigin::from(frame_system::RawOrigin::Signed(who)))
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn try_successful_origin() -> Result<RuntimeOrigin, ()> {
        Err(())
    }
}

pub struct EnsureNrcAdminForTest;
impl frame_support::traits::EnsureOrigin<RuntimeOrigin> for EnsureNrcAdminForTest {
    type Success = AccountId32;

    fn try_origin(o: RuntimeOrigin) -> Result<Self::Success, RuntimeOrigin> {
        let who = frame_system::EnsureSigned::<AccountId32>::try_origin(o)?;
        if who == nrc_admin() {
            Ok(who)
        } else {
            Err(RuntimeOrigin::from(frame_system::RawOrigin::Signed(who)))
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn try_successful_origin() -> Result<RuntimeOrigin, ()> {
        Err(())
    }
}

thread_local! {
    static NEXT_JOINT_ID: RefCell<u128> = const { RefCell::new(100) };
}
thread_local! {
    static EXEC_SHOULD_FAIL: RefCell<bool> = const { RefCell::new(false) };
}

pub struct TestJointVoteEngine;
impl TestJointVoteEngine {
    fn allocate_id() -> u128 {
        NEXT_JOINT_ID.with(|id| {
            let mut id = id.borrow_mut();
            let proposal_id = *id;
            *id = id.saturating_add(1);
            proposal_id
        })
    }

    fn store_data(
        proposal_id: u128,
        vote_plan: engingcore::types::VotePlanOf<AccountId32>,
        data: Vec<u8>,
    ) -> Result<(), DispatchError> {
        let bounded_data: frame_support::BoundedVec<
            u8,
            <Test as engingcore::Config>::MaxProposalDataLen,
        > = data
            .try_into()
            .map_err(|_| DispatchError::Other("proposal data too large"))?;
        let owner: frame_support::BoundedVec<u8, <Test as engingcore::Config>::MaxModuleTagLen> =
            vote_plan
                .proposal_owner
                .to_vec()
                .try_into()
                .map_err(|_| DispatchError::Other("module tag too large"))?;
        engingcore::ProposalData::<Test>::insert(proposal_id, bounded_data);
        engingcore::ProposalOwner::<Test>::insert(proposal_id, owner);
        engingcore::ProposalVotePlans::<Test>::insert(proposal_id, vote_plan);
        Ok(())
    }
}

impl engingcore::JointVoteEngine<AccountId32> for TestJointVoteEngine {
    // 测试 mock 模拟投票引擎“已准备好投票上下文”的创建入口， / Test the creation entrance of mock voting engine "ready voting context",
    // upgrade 测试不再传入人口快照或联合签名材料。 / The upgrade test no longer transmits population snapshots or joint signature materials.
    fn create_joint_proposal_with_data(
        _who: AccountId32,
        _actor_cid_number: Vec<u8>,
        vote_plan: engingcore::types::VotePlanOf<AccountId32>,
        data: Vec<u8>,
    ) -> Result<u128, DispatchError> {
        let hash = <Test as frame_system::Config>::Hashing::hash(data.as_slice());
        if hash.as_ref() != vote_plan.business_object_hash.as_slice() {
            return Err(DispatchError::Other("business object hash mismatch"));
        }
        let proposal_id = Self::allocate_id();
        Self::store_data(proposal_id, vote_plan, data)?;
        Ok(proposal_id)
    }

    fn create_joint_proposal_with_data_and_object(
        who: AccountId32,
        actor_cid_number: Vec<u8>,
        vote_plan: engingcore::types::VotePlanOf<AccountId32>,
        data: Vec<u8>,
        object_kind: u8,
        object_data: Vec<u8>,
    ) -> Result<u128, DispatchError> {
        let object_hash = <Test as frame_system::Config>::Hashing::hash(&object_data);
        if object_hash.as_ref() != vote_plan.business_object_hash.as_slice() {
            return Err(DispatchError::Other("business object hash mismatch"));
        }
        let _ = (who, actor_cid_number);
        let proposal_id = Self::allocate_id();
        Self::store_data(proposal_id, vote_plan, data)?;
        let object_len = u32::try_from(object_data.len())
            .map_err(|_| DispatchError::Other("proposal object too large"))?;
        let object_hash = <Test as frame_system::Config>::Hashing::hash(&object_data);
        let bounded_object: frame_support::BoundedVec<
            u8,
            <Test as engingcore::Config>::MaxProposalObjectLen,
        > = object_data
            .try_into()
            .map_err(|_| DispatchError::Other("proposal object too large"))?;
        engingcore::ProposalObject::<Test>::insert(proposal_id, bounded_object);
        engingcore::ProposalObjectMeta::<Test>::insert(
            proposal_id,
            engingcore::ProposalObjectMetadata {
                kind: object_kind,
                object_len,
                object_hash,
            },
        );
        Ok(proposal_id)
    }
}

pub struct TestTimeProvider;
impl frame_support::traits::UnixTime for TestTimeProvider {
    fn now() -> core::time::Duration {
        core::time::Duration::from_secs(1_782_864_000) // 2026-07-01
    }
}

// 本模块验证业务状态转换；有界预算由engingcore专用测试与Runtime预算测试覆盖。 / This module validates business-state transitions; dedicated engingcore tests and Runtime budget tests cover the bounded budget.
frame_support::parameter_types! { pub const LogicBudget: frame_support::weights::Weight = frame_support::weights::Weight::MAX; }

impl engingcore::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type MaxVoteNonceLength = ConstU32<64>;
    type MaxVoteSignatureLength = ConstU32<64>;
    type MaxAutoFinalizePerBlock = ConstU32<64>;
    type MaxAutoFinalizeWeightPerBlock = LogicBudget;
    type MaxExecutionWeightPerBlock = LogicBudget;
    type MaxCleanupWeightPerBlock = LogicBudget;
    type MaxProposalsPerExpiry = ConstU32<128>;
    type MaxInternalProposalMutexBindings = ConstU32<256>;
    type MaxActiveProposals = ConstU32<10>;
    type MaxCleanupStepsPerBlock = ConstU32<8>;
    type MaxCleanupActivationsPerBlock = ConstU32<50>;
    type CleanupKeysPerStep = ConstU32<64>;
    type MaxProposalDataLen = ConstU32<{ 100 * 1024 }>;
    type MaxProposalObjectLen = ConstU32<{ 10 * 1024 }>;
    type MaxModuleTagLen = ConstU32<32>;
    type MaxManualExecutionAttempts = ConstU32<3>;
    type ExecutionRetryGraceBlocks = frame_support::traits::ConstU64<216>;
    type MaxExecutionRetryDeadlinesPerBlock = ConstU32<128>;
    type MaxPendingRetryExpirationsPerBlock = ConstU32<16>;
    type CitizenIdentityReader = TestPersonIdentity;
    type JointVoteResultCallback = ();
    type InternalVoteResultCallback = ();
    type InternalVoteProvider = TestInternalVoteProvider;
    type MaxSnapshotVoters = ConstU32<32>;
    type TimeProvider = TestTimeProvider;
    type WeightInfo = ();
    type TrackHandlers = (InternalVote, ());
    type LegislationVoteResultCallback = ();
    type ElectionVoteResultCallback = ();
}

pub struct TestInternalVoteProvider;
impl engingcore::InternalVoteProvider<AccountId32> for TestInternalVoteProvider {



}
impl TestInternalVoteProvider {
    fn fixture_is_appointed(
        institution_code: engingcore::InstitutionCode,
        cid_number: &[u8],
        who: &AccountId32,
    ) -> bool {
        (institution_code == engingcore::types::NRC
            && cid_number == nrc_cid().as_slice()
            && *who == nrc_admin())
            || (institution_code == engingcore::types::PRC
                && cid_number == prc_cid().as_slice()
                && *who == prc_admin())
    }
}


pub struct TestInstitutionRoleAuthorization;
impl entitybase::InstitutionRoleAuthorizationQuery<AccountId32>
    for TestInstitutionRoleAuthorization
{
    fn role_has_permission(
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: entitybase::RolePermissionOperation,
    ) -> bool {
        role_subject.role_code == primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
            && business_action_id.module_tag == crate::MODULE_TAG
            && business_action_id.action_code == entitybase::business_action::ACTION_RUNTIME_UPGRADE
            && operation == entitybase::RolePermissionOperation::Propose
    }

    fn is_authorized(
        admin: &AccountId32,
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: entitybase::RolePermissionOperation,
    ) -> bool {
        let valid_actor = (role_subject.cid_number == nrc_cid().to_vec() && admin == &nrc_admin())
            || (role_subject.cid_number == prc_cid().to_vec() && admin == &prc_admin());
        valid_actor && Self::role_has_permission(role_subject, business_action_id, operation)
    }

    fn role_subjects_with_permission(
        cid_number: &[u8],
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: entitybase::RolePermissionOperation,
    ) -> Vec<entitybase::RoleSubject<Vec<u8>, Vec<u8>>> {
        let role_subject = entitybase::RoleSubject {
            cid_number: cid_number.to_vec(),
            role_code: primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER.to_vec(),
        };
        Self::role_has_permission(&role_subject, business_action_id, operation)
            .then_some(role_subject)
            .into_iter()
            .collect()
    }
}

impl engingcore::InstitutionRoleProvider<AccountId32> for TestInstitutionRoleAuthorization {
    fn is_active_assignment(cid_number: &[u8], who: &AccountId32, role_code: &[u8]) -> bool {
        role_code == primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
            && [engingcore::types::NRC, engingcore::types::PRC]
                .into_iter()
                .any(|code| {
                    TestInternalVoteProvider::fixture_is_appointed(code, cid_number, who)
                })
    }

    fn active_persons_for_role(cid: &[u8], role: &[u8]) -> Vec<Vec<u8>> {
        Self::fixture_wallets_for_role(cid, role).iter().map(codec::Encode::encode).collect()
    }

}
impl TestInstitutionRoleAuthorization {
    fn fixture_wallets_for_role(cid_number: &[u8], role_code: &[u8]) -> Vec<AccountId32> {
        [nrc_admin(), prc_admin()]
            .into_iter()
            .filter(|admin| <Self as engingcore::InstitutionRoleProvider<AccountId32>>::is_active_assignment(cid_number, admin, role_code))
            .collect()
    }
}


impl internalvote::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = TestInstitutionRoleAuthorization;
    type WeightInfo = ();
}

// 测试用开发者直升开关：默认开启，可通过 thread_local 控制。 / Test developer helicopter switch: turned on by default, which can be controlled by thread_local.
thread_local! {
    static DEV_UPGRADE_ENABLED: RefCell<bool> = const { RefCell::new(true) };
}
pub struct TestDeveloperUpgradeCheck;
impl ::genesis::DeveloperUpgradeCheck for TestDeveloperUpgradeCheck {
    fn is_enabled() -> bool {
        DEV_UPGRADE_ENABLED.with(|v| *v.borrow())
    }
}

impl pallet::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type ProposeOrigin = EnsureJointProposerForTest;
    type DeveloperUpgradeOrigin = EnsureNrcAdminForTest;
    type JointVoteEngine = TestJointVoteEngine;
    type InstitutionRoleAuthorization = TestInstitutionRoleAuthorization;
    type RuntimeCodeExecutor = TestRuntimeCodeExecutor;
    type DeveloperUpgradeCheck = TestDeveloperUpgradeCheck;
    type MaxReasonLen = ConstU32<64>;
    type MaxRuntimeCodeSize = ConstU32<1024>;
    type WeightInfo = ();
}

thread_local! {
    static RUNTIME_CODE_EXECUTED: RefCell<bool> = const { RefCell::new(false) };
}

pub struct TestRuntimeCodeExecutor;
impl RuntimeCodeExecutor for TestRuntimeCodeExecutor {
    fn execute_runtime_code(
        _code: &[u8],
        params: difficulty::PowDifficultyParams,
        activate_at: u32,
    ) -> DispatchResult {
        let should_fail = EXEC_SHOULD_FAIL.with(|v| *v.borrow());
        if should_fail {
            return Err(DispatchError::Other("set_code failed"));
        }
        difficulty::Pallet::<Test>::stage_params(params, activate_at)?;
        RUNTIME_CODE_EXECUTED.with(|v| *v.borrow_mut() = true);
        Ok(())
    }
}

fn new_test_ext() -> sp_io::TestExternalities {
    let storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("test storage should build");
    let mut ext: sp_io::TestExternalities = storage.into();
    ext.execute_with(|| {
        RUNTIME_CODE_EXECUTED.with(|v| *v.borrow_mut() = false);
        EXEC_SHOULD_FAIL.with(|v| *v.borrow_mut() = false);
        NEXT_JOINT_ID.with(|id| *id.borrow_mut() = 100);
        DEV_UPGRADE_ENABLED.with(|v| *v.borrow_mut() = true);
    });
    ext
}

fn nrc_admin() -> AccountId32 {
    AccountId32::new([1u8; 32])
}

fn outsider() -> AccountId32 {
    AccountId32::new([2u8; 32])
}

fn ordinary_staff_admin() -> AccountId32 {
    AccountId32::new([4u8; 32])
}

fn prc_admin() -> AccountId32 {
    AccountId32::new([3u8; 32])
}

fn nrc_cid() -> engingcore::types::CidNumber {
    primitives::cid::country::country_cb::COUNTRY_CB[0]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("NRC CID fits runtime bound")
}

fn prc_cid() -> engingcore::types::CidNumber {
    primitives::cid::country::country_cb::COUNTRY_CB[1]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("PRC CID fits runtime bound")
}

fn committee_role() -> engingcore::types::RoleCode {
    primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
        .to_vec()
        .try_into()
        .expect("committee role fits runtime bound")
}

fn reason_ok() -> pallet::ReasonOf<Test> {
    b"upgrade reason"
        .to_vec()
        .try_into()
        .expect("reason should fit")
}

fn code_ok() -> pallet::CodeOf<Test> {
    vec![1, 2, 3, 4, 5]
        .try_into()
        .expect("runtime code should fit")
}

/// 从 ProposalData 读取并跳过 MODULE_TAG 后 decode 提案摘要。 / Decode the proposal summary after reading and skipping MODULE_TAG from ProposalData.
fn decode_proposal(proposal_id: u128) -> pallet::Proposal<Test> {
    let raw = engingcore::Pallet::<Test>::get_proposal_data(proposal_id)
        .expect("proposal data should exist");
    let tag = crate::MODULE_TAG;
    assert!(
        raw.len() >= tag.len() && &raw[..tag.len()] == tag,
        "MODULE_TAG mismatch"
    );
    pallet::Proposal::<Test>::decode(&mut &raw[tag.len()..]).expect("should decode proposal")
}

fn propose_ok() {
    assert_ok!(Upgrade::propose_runtime_upgrade(
        RuntimeOrigin::signed(nrc_admin()),
        nrc_cid(),
        committee_role(),
        reason_ok(),
        code_ok(),
        difficulty::PowDifficultyParams::genesis_default()
    ));
}

/// 在投票引擎中插入一个 PASSED 状态的 Proposal，使回调执行结果写入可用。 / Insert a Proposal with PASSED status into the voting engine to make the callback execution result available.
/// 测试 mock 的 TestJointVoteEngine 不创建真实 Proposals 条目， / TestJointVoteEngine of test mock does not create real Proposals entries,
/// 需手工补一个以模拟真实回调上下文。 / You need to make up one manually to simulate the real callback context.
fn insert_engine_proposal(proposal_id: u128) {
    insert_engine_proposal_with_status(proposal_id, engingcore::STATUS_PASSED);
}

fn insert_engine_proposal_with_status(proposal_id: u128, status: u8) {
    insert_engine_proposal_with_stage_and_status(proposal_id, engingcore::STAGE_JOINT, status);
}

fn insert_engine_proposal_with_stage_and_status(proposal_id: u128, stage: u8, status: u8) {
    engingcore::pallet::Proposals::<Test>::insert(
        proposal_id,
        engingcore::Proposal {
            kind: engingcore::PROPOSAL_KIND_JOINT,
            stage,
            status,
            internal_code: None,
            actor_cid_number: Some(
                primitives::cid::country::country_cb::COUNTRY_CB[0]
                    .cid_number
                    .as_bytes()
                    .to_vec()
                    .try_into()
                    .expect("NRC CID fits runtime bound"),
            ),
            execution_account_id: None,
            subject_cid_numbers: Default::default(),
            start: 0u64,
            end: 100u64,
            // 这是 engingcore::Proposal 的固定字段，非 upgrade 入参。 / This is a fixed field of engingcore::Proposal, not upgrade input.
        },
    );
}

fn call_joint_callback(
    proposal_id: u128,
    approved: bool,
) -> Result<engingcore::ProposalExecutionOutcome, DispatchError> {
    engingcore::pallet::CallbackExecutionScopes::<Test>::insert(proposal_id, ());
    let result = Upgrade::on_joint_vote_finalized(proposal_id, approved);
    engingcore::pallet::CallbackExecutionScopes::<Test>::remove(proposal_id);
    match result {
        Ok(outcome) => {
            if approved {
                engingcore::pallet::Proposals::<Test>::mutate(proposal_id, |maybe| {
                    if let Some(proposal) = maybe {
                        proposal.status = match outcome {
                            engingcore::ProposalExecutionOutcome::Executed => {
                                engingcore::STATUS_EXECUTED
                            }
                            engingcore::ProposalExecutionOutcome::FatalFailed => {
                                engingcore::STATUS_EXECUTION_FAILED
                            }
                            _ => proposal.status,
                        };
                    }
                });
            }
            Ok(outcome)
        }
        Err(err) => Err(err),
    }
}

mod unit;

pub struct TestPersonIdentity;
impl engingcore::CitizenIdentityReader<AccountId32> for TestPersonIdentity {

    fn person_cid(who: &AccountId32) -> Option<engingcore::CidNumber> {
        codec::Encode::encode(who).try_into().ok()
    }

    fn person_account(cid: &engingcore::CidNumber) -> Option<AccountId32> {
        let bytes: [u8; 32] = cid.as_slice().try_into().ok()?;
        Some(AccountId32::new(bytes))
    }
    fn voting_subject(_: &AccountId32, _: &engingcore::PopulationScope) -> Option<engingcore::CitizenSubject<AccountId32>> { None }
    fn candidate_subject(_: &AccountId32, _: &engingcore::PopulationScope) -> Option<engingcore::CitizenSubject<AccountId32>> { None }
}
