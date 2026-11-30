//! 装配GRANDPA密钥治理测试Runtime、机构岗位及身份夹具。 / Assemble GRANDPA key governance test Runtime, institutional position and identity fixtures.

#![cfg(test)]

use super::*;
use engingcore::types::{AuthorizationSubject, VotingEngineKind};
use engingcore::InstitutionRoleProvider as _;
use frame_support::{
    assert_noop, assert_ok, derive_impl, parameter_types,
    traits::{ConstU32, Hooks},
};
use frame_system as system;
use primitives::cid::country::country_cb::COUNTRY_CB;
use sp_consensus_grandpa::AuthorityId as GrandpaAuthorityId;
use sp_core::{ed25519, Pair, Void};
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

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
    pub type Grandpa = pallet_grandpa;

    #[runtime::pallet_index(2)]
    pub type VotingEngine = engingcore;

    #[runtime::pallet_index(99)]
    pub type InternalVote = internalvote;

    #[runtime::pallet_index(3)]
    pub type GrandpaKey = super;
}

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl system::Config for Test {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = IdentityLookup<Self::AccountId>;
}

parameter_types! {
    pub const MaxGrandpaAuthorities: u32 = 64;
    pub const MaxGrandpaNominators: u32 = 0;
    pub const MaxSetIdSessionEntries: u64 = 16;
    pub const GrandpaChangeDelay: u64 = 30;
}

impl pallet_grandpa::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type WeightInfo = ();
    type MaxAuthorities = MaxGrandpaAuthorities;
    type MaxNominators = MaxGrandpaNominators;
    type MaxSetIdSessionEntries = MaxSetIdSessionEntries;
    type KeyOwnerProof = Void;
    type EquivocationReportSystem = ();
}

pub struct TestCitizenIdentityReader;
impl engingcore::CitizenIdentityReader<AccountId32> for TestCitizenIdentityReader {
    fn person_cid(who: &AccountId32) -> Option<engingcore::CidNumber> {
        codec::Encode::encode(who).try_into().ok()
    }

    fn person_account(cid: &engingcore::CidNumber) -> Option<AccountId32> {
        let bytes: [u8; 32] = cid.as_slice().try_into().ok()?;
        Some(AccountId32::new(bytes))
    }

    fn voting_subject(
        _who: &AccountId32,
        _scope: &engingcore::PopulationScope,
    ) -> Option<engingcore::CitizenSubject<AccountId32>> {
        None
    }

    fn candidate_subject(
        _who: &AccountId32,
        _scope: &engingcore::PopulationScope,
    ) -> Option<engingcore::CitizenSubject<AccountId32>> {
        None
    }
}

pub struct TestInternalVoteProvider;

impl TestInternalVoteProvider {
    fn institution_admins(
        institution_code: InstitutionCode,
        cid_number: &[u8],
    ) -> Option<sp_std::vec::Vec<AccountId32>> {
        match institution_code {
            NRC | PRC => COUNTRY_CB
                .iter()
                .find(|node| node.cid_number.as_bytes() == cid_number)
                .map(|node| {
                    seat_wallets(node.cid_number)
                }),
            _ => None,
        }
    }
}

impl engingcore::InternalVoteProvider<AccountId32> for TestInternalVoteProvider {




    fn institution_threshold(institution_code: InstitutionCode, cid_number: &[u8]) -> Option<u32> {
        Self::institution_admins(institution_code, cid_number)?;
        primitives::cid::code::fixed_governance_pass_threshold(&institution_code)
    }
}

pub struct TestInstitutionRoleProvider;

fn committee_role() -> engingcore::types::RoleCode {
    primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
        .to_vec()
        .try_into()
        .expect("committee role fits protocol bound")
}

impl engingcore::InstitutionRoleProvider<AccountId32> for TestInstitutionRoleProvider {
    fn is_active_assignment(cid_number: &[u8], who: &AccountId32, role_code: &[u8]) -> bool {
        Self::fixture_wallets_for_role(cid_number, role_code).contains(who)
    }

    fn active_persons_for_role(cid: &[u8], role: &[u8]) -> Vec<Vec<u8>> {
        Self::fixture_wallets_for_role(cid, role).iter().map(codec::Encode::encode).collect()
    }

}
impl TestInstitutionRoleProvider {
    fn fixture_wallets_for_role(cid_number: &[u8], role_code: &[u8]) -> Vec<AccountId32> {
        if role_code != primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER {
            return Vec::new();
        }
        let Some(code) = core::str::from_utf8(cid_number)
            .ok()
            .and_then(engingcore::types::institution_code_from_cid_number)
        else {
            return Vec::new();
        };
        TestInternalVoteProvider::institution_admins(code, cid_number).unwrap_or_default()
    }
}


impl entitybase::InstitutionRoleAuthorizationQuery<AccountId32> for TestInstitutionRoleProvider {
    fn role_has_permission(
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: entitybase::RolePermissionOperation,
    ) -> bool {
        role_subject.role_code.as_slice()
            == primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
            && business_action_id.module_tag.as_slice() == crate::MODULE_TAG
            && match business_action_id.action_code {
                entitybase::business_action::ACTION_GRANDPA_KEY_EMERGENCY_RECOVERY => true,
                entitybase::business_action::ACTION_GRANDPA_KEY_ROTATION => {
                    operation == entitybase::RolePermissionOperation::Propose
                }
                _ => false,
            }
    }

    fn is_authorized(
        admin: &AccountId32,
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: entitybase::RolePermissionOperation,
    ) -> bool {
        Self::role_has_permission(role_subject, business_action_id, operation)
            && Self::is_active_assignment(
                role_subject.cid_number.as_slice(),
                admin,
                role_subject.role_code.as_slice(),
            )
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
    type CleanupKeysPerStep = ConstU32<64>;
    type MaxProposalDataLen = ConstU32<256>;
    type MaxProposalObjectLen = ConstU32<{ 10 * 1024 }>;
    type MaxModuleTagLen = ConstU32<32>;
    type MaxManualExecutionAttempts = ConstU32<3>;
    type ExecutionRetryGraceBlocks = frame_support::traits::ConstU64<216>;
    type MaxExecutionRetryDeadlinesPerBlock = ConstU32<128>;
    type MaxCleanupActivationsPerBlock = ConstU32<50>;
    type MaxPendingRetryExpirationsPerBlock = ConstU32<16>;
    type CitizenIdentityReader = TestCitizenIdentityReader;
    type JointVoteResultCallback = ();
    type InternalVoteResultCallback = crate::InternalVoteExecutor<Test>;
    type InternalVoteProvider = TestInternalVoteProvider;
    type MaxSnapshotVoters = ConstU32<32>;
    type TimeProvider = TestTimeProvider;
    type WeightInfo = ();
    type TrackHandlers = (InternalVote, ());
    type LegislationVoteResultCallback = ();
    type ElectionVoteResultCallback = ();
}

impl internalvote::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = TestInstitutionRoleProvider;
    type WeightInfo = ();
}

impl Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type GrandpaChangeDelay = GrandpaChangeDelay;
    type InternalVoteEngine = internalvote::Pallet<Test>;
    type InstitutionRoleAuthorization = TestInstitutionRoleProvider;
    type WeightInfo = ();
}

fn grandpa_pair(node_index: usize) -> ed25519::Pair {
    let mut seed = [0u8; 32];
    seed[0] = (node_index + 1) as u8;
    seed[1] = 1; // 与待轮换的合成密钥使用不同种子域。 / The synthetic key to be rotated uses a different seed domain.
    ed25519::Pair::from_seed(&seed)
}

fn grandpa_public_key(node_index: usize) -> [u8; 32] {
    grandpa_pair(node_index).public().0
}

fn grandpa_authorities() -> sp_consensus_grandpa::AuthorityList {
    (0..3)
        .map(|index| (authority_id_from_key(grandpa_public_key(index)), 1))
        .collect()
}

fn new_test_ext() -> sp_io::TestExternalities {
    let mut storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("test storage should build");
    pallet_grandpa::GenesisConfig::<Test> {
        authorities: grandpa_authorities(),
        _config: Default::default(),
    }
    .assimilate_storage(&mut storage)
    .expect("grandpa genesis should assimilate");
    GenesisConfig::<Test> {
        registered_keys: (0..COUNTRY_CB.len())
            .map(|index| (cb_cid(index), grandpa_public_key(index)))
            .collect(),
        ..Default::default()
    }.assimilate_storage(&mut storage).expect("测试公钥登记已初始化");

    let mut ext = sp_io::TestExternalities::new(storage);
    ext.execute_with(|| System::set_block_number(1));
    ext
}

fn cb_admin(node_index: usize, admin_index: usize) -> AccountId32 {
    seat_wallet(COUNTRY_CB[node_index].cid_number, admin_index)
}

fn cb_cid(node_index: usize) -> CidNumber {
    COUNTRY_CB[node_index]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("COUNTRY_CB CID fits")
}

fn prc_admin(index: usize) -> AccountId32 {
    cb_admin(1, index)
}

fn prc_cid() -> CidNumber {
    cb_cid(1)
}

fn key_pair(seed: u8) -> ed25519::Pair {
    let mut seed_bytes = [0u8; 32];
    seed_bytes[0] = seed;
    ed25519::Pair::from_seed(&seed_bytes)
}

fn identity_public_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    key[0] = 1;
    key
}

fn authority_id_from_key(key: [u8; 32]) -> GrandpaAuthorityId {
    GrandpaAuthorityId::from(ed25519::Public::from_raw(key))
}

fn pass_prc_proposal(node_index: usize, proposal_id: u128) {
    // 提案发起人已经由投票引擎自动记一票，这里只补足剩余固定阈值票。 / The sponsor of the proposal has been automatically recorded by the voting engine, and only the remaining fixed threshold votes are replenished here.
    for admin_index in 1..6 {
        assert_ok!(cast_vote(
            cb_admin(node_index, admin_index),
            proposal_id,
            true
        ));
    }
    // 通过判定只负责入执行队列；业务回调统一由维护管线按权重预算异步执行。 / Through judgment, it is only responsible for entering the execution queue; the business callback is uniformly executed asynchronously by the maintenance pipeline according to the weighted budget.
    <VotingEngine as Hooks<u64>>::on_initialize(System::block_number());
}

fn finalize_grandpa_at(block: u64) {
    System::set_block_number(block);
    <Grandpa as Hooks<u64>>::on_finalize(block);
    System::set_block_number(block + 1);
    <GrandpaKey as Hooks<u64>>::on_initialize(block + 1);
}

/// 获取最近一次 create_internal_proposal 分配的 proposal_id。 / Get the proposal_id assigned by the latest create_internal_proposal.
fn last_proposal_id() -> u128 {
    engingcore::Pallet::<Test>::next_proposal_id().saturating_sub(1)
}

/// 测试辅助:走投票引擎公开 `internal_vote` extrinsic 投票(统一入口)。 / Test assistance: go to the voting engine to open `internal_vote` extrinsic voting (unified entrance).
fn cast_vote(who: AccountId32, proposal_id: u128, approve: bool) -> DispatchResult {
    frame_support::storage::with_transaction(
        || -> frame_support::storage::TransactionOutcome<DispatchResult> {
            match internalvote::Pallet::<Test>::do_internal_vote(
                who,
                proposal_id,
                internalvote::InternalVoteTicketClaim::InstitutionRole(committee_role()),
                approve,
            ) {
                Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(())),
                Err(e) => frame_support::storage::TransactionOutcome::Rollback(Err(e)),
            }
        },
    )
}

mod unit;

// 合成账户由机构与席位得出，普通测试和可选的 FRAME 基准用同一输入。 / The composite account is derived by the institution and the seat, and the general test and the optional FRAME benchmark use the same input.
fn seat_wallet(cid: &'static str, index: usize) -> AccountId32 {
    AccountId32::new(sp_io::hashing::blake2_256(&codec::Encode::encode(&(cid, index as u32, 0u32))))
}

fn seat_wallets(cid: &'static str) -> Vec<AccountId32> {
    let seats = primitives::governance_skeleton::fixed_institution_by_cid(cid.as_bytes())
        .expect("测试机构存在固定席位").expected_len;
    (0..seats as usize).map(|index| seat_wallet(cid, index)).collect()
}
