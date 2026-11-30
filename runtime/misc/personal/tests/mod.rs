//! 装配个人多签测试Runtime、余额、保留账户和投票夹具。 / Assemble personal multi-sign test Runtime, balance, reserved account and voting fixtures.

#![cfg(test)]

extern crate alloc;

use super::*;
use engingcore::types::PMUL;
use frame_support::{
    derive_impl,
    traits::{ConstU128, ConstU32, Currency, ExistenceRequirement, Hooks, WithdrawReasons},
    BoundedVec,
};
use frame_system as system;
use sp_core::{sr25519, Pair as PairT};
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};
use std::cell::RefCell;

type Balance = u128;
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
    pub type Balances = pallet_balances;

    #[runtime::pallet_index(2)]
    pub type VotingEngine = engingcore;

    #[runtime::pallet_index(3)]
    pub type InternalVote = internalvote;

    #[runtime::pallet_index(7)]
    pub type Personal = super;
}

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl system::Config for Test {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = IdentityLookup<Self::AccountId>;
    type AccountData = pallet_balances::AccountData<Balance>;
}

impl pallet_balances::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Balance = Balance;
    type DustRemoval = ();
    type ExistentialDeposit = ConstU128<1>;
    type AccountStore = System;
    type MaxLocks = ConstU32<0>;
    type MaxReserves = ();
    type ReserveIdentifier = [u8; 8];
    type FreezeIdentifier = RuntimeFreezeReason;
    type MaxFreezes = ConstU32<0>;
    type RuntimeHoldReason = RuntimeHoldReason;
    type RuntimeFreezeReason = RuntimeFreezeReason;
    type DoneSlashHandler = ();
    type WeightInfo = ();
}

// ─── Trait mock 实现 ───────────────────────────────────────────────────── / ─── Trait mock realization ──────────────────────────────────────────────

pub struct TestAccountValidator;
impl primitives::multisig::AccountValidator<AccountId32> for TestAccountValidator {
    fn is_valid(address: &AccountId32) -> bool {
        address != &AccountId32::new([0u8; 32])
    }
}

pub struct TestReservedAccountChecker;
impl primitives::multisig::ReservedAccountGuard<AccountId32> for TestReservedAccountChecker {
    fn is_reserved(address: &AccountId32) -> bool {
        *address == AccountId32::new([0xAA; 32])
    }
}

pub struct TestProtectedSourceChecker;
thread_local! {
    static PROTECTED_ACCOUNT: RefCell<Option<AccountId32>> = const { RefCell::new(None) };
    static INSTITUTION_CAN_SPEND: RefCell<bool> = const { RefCell::new(true) };
}

impl primitives::multisig::ProtectedSourceChecker<AccountId32> for TestProtectedSourceChecker {
    fn is_protected(address: &AccountId32) -> bool {
        PROTECTED_ACCOUNT.with(|value| value.borrow().as_ref() == Some(address))
    }
}

pub struct TestInstitutionAsset;
impl primitives::institution_asset::InstitutionAsset<AccountId32> for TestInstitutionAsset {
    fn can_spend(
        _source: &AccountId32,
        _action: primitives::institution_asset::InstitutionAssetAction,
    ) -> bool {
        INSTITUTION_CAN_SPEND.with(|value| *value.borrow())
    }
}

/// 个人多签测试按协议统一公式真实扣除执行期链上费。 / Individuals who sign more than one test will actually deduct the on-chain fee during the execution period according to the unified formula of the agreement.
pub struct TestOnchainFeeCharger;
impl primitives::fee_policy::OnchainFeeCharger<AccountId32, Balance> for TestOnchainFeeCharger {
    fn charge(
        payer_account_id: &AccountId32,
        transaction_amount: Balance,
        has_remark: bool,
    ) -> Result<Balance, sp_runtime::DispatchError> {
        let fee = primitives::fee_policy::calculate_onchain_fee(transaction_amount).saturating_add(
            if has_remark {
                primitives::fee_policy::FLAT_FEE
            } else {
                0
            },
        );
        let imbalance = Balances::withdraw(
            payer_account_id,
            fee,
            WithdrawReasons::FEE,
            ExistenceRequirement::KeepAlive,
        )?;
        drop(imbalance);
        Ok(fee)
    }
}

pub struct TestInternalVoteProvider;
impl engingcore::InternalVoteProvider<AccountId32> for TestInternalVoteProvider {
    fn is_personal_admin(personal_account_id: AccountId32, who: &AccountId32) -> bool {
        crate::Pallet::<Test>::is_active_account_admin(PMUL, personal_account_id, who)
    }

    fn get_personal_admins(
        personal_account_id: AccountId32,
    ) -> Option<alloc::vec::Vec<AccountId32>> {
        crate::Pallet::<Test>::active_account_admins(PMUL, personal_account_id)
    }

    fn is_pending_personal_admin(personal_account_id: AccountId32, who: &AccountId32) -> bool {
        crate::Pallet::<Test>::is_pending_account_admin_for_snapshot(PMUL, personal_account_id, who)
    }

    fn get_pending_personal_admins(
        personal_account_id: AccountId32,
    ) -> Option<alloc::vec::Vec<AccountId32>> {
        crate::Pallet::<Test>::pending_account_admins_for_snapshot(PMUL, personal_account_id)
    }
}

pub struct TestTimeProvider;
impl frame_support::traits::UnixTime for TestTimeProvider {
    fn now() -> core::time::Duration {
        core::time::Duration::from_secs(1_782_864_000) // 2026-07-01
    }
}

// ─── Pallet Config 实现 ───────────────────────────────────────────────── / ─── Pallet Config Realization ──────────────────────────────────────────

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
    type CitizenIdentityReader = ();
    type JointVoteResultCallback = ();
    type InternalVoteResultCallback = crate::InternalVoteExecutor<Test>;
    type InternalVoteProvider = TestInternalVoteProvider;
    // 故意将机构岗位快照限制为1，个人64人成员及冻结快照仍必须成功。 / Deliberately limit the snapshot of institutional positions to 1, and 64 individual members and frozen snapshots must still be successful.
    type MaxSnapshotVoters = ConstU32<1>;
    // 与正式Runtime一致，容纳64人及每项128字节姓名备注的合法成员变更。 / Consistent with the official Runtime, it accommodates 64 people and the change of legal members for each 128-byte name note.
    type MaxProposalDataLen = ConstU32<{ 100 * 1024 }>;
    type MaxProposalObjectLen = ConstU32<{ 10 * 1024 }>;
    type MaxModuleTagLen = ConstU32<32>;
    type MaxManualExecutionAttempts = ConstU32<3>;
    type ExecutionRetryGraceBlocks = frame_support::traits::ConstU64<216>;
    type MaxExecutionRetryDeadlinesPerBlock = ConstU32<128>;
    type MaxCleanupActivationsPerBlock = ConstU32<50>;
    type MaxPendingRetryExpirationsPerBlock = ConstU32<16>;
    type TimeProvider = TestTimeProvider;
    type WeightInfo = ();
    type TrackHandlers = (InternalVote, ());
    type LegislationVoteResultCallback = ();
    type ElectionVoteResultCallback = ();
}

impl internalvote::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = ();
    type WeightInfo = ();
}

impl pallet::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type InternalVoteEngine = internalvote::Pallet<Test>;
    type AccountValidator = TestAccountValidator;
    type ReservedAccountChecker = TestReservedAccountChecker;
    type ProtectedSourceChecker = TestProtectedSourceChecker;
    type InstitutionAsset = TestInstitutionAsset;
    type OnchainFeeCharger = TestOnchainFeeCharger;
    type MaxAccountNameLength = ConstU32<128>;
    type MaxPersonalAccountAdmins = ConstU32<{ primitives::multisig::MAX_PERSONAL_ADMINS }>;
    type MinCreateAmount = ConstU128<111>;
    type WeightInfo = ();
}

// ─── 测试 helper ──────────────────────────────────────────────────────── / ─── Test helper ────────────────────────────────────────────

/// 从 (creator_seed, index) 派生 sr25519 keypair。 / Derive sr25519 keypair from (creator_seed, index).
/// 同 (creator_seed, index) 每次返回相同 keypair,保证测试确定性。 / The same (creator_seed, index) returns the same keypair every time to ensure the test certainty.
pub fn derive_admin_pair(creator_seed: u8, index: u8) -> (AccountId32, sr25519::Pair) {
    let mut seed_bytes = [0u8; 32];
    seed_bytes[0] = creator_seed;
    seed_bytes[1] = index;
    seed_bytes[2] = 0xAB; // 区分本测试套和 multisig-transfer 的 seed 命名空间 / Distinguish between the seed namespace of this test set and multisig-transfer
    let pair = sr25519::Pair::from_seed(&seed_bytes);
    let account_id = AccountId32::new(pair.public().0);
    (account_id, pair)
}

pub fn admin(index: u8) -> AccountId32 {
    derive_admin_pair(1, index).0
}

pub fn creator_account_id() -> AccountId32 {
    admin(0)
}

pub fn beneficiary_account_id() -> AccountId32 {
    AccountId32::new([99u8; 32])
}

pub fn account_name(s: &[u8]) -> pallet::AccountNameOf<Test> {
    BoundedVec::try_from(s.to_vec()).expect("account_id name fits")
}

pub fn set_protected_account(address: Option<AccountId32>) {
    PROTECTED_ACCOUNT.with(|value| {
        *value.borrow_mut() = address;
    });
}

pub fn set_institution_can_spend(can_spend: bool) {
    INSTITUTION_CAN_SPEND.with(|value| {
        *value.borrow_mut() = can_spend;
    });
}

pub fn admins_vec(count: u8) -> pallet::AdminsOf<Test> {
    admin_records((0..count).map(admin).collect())
}

pub fn admin_record(account_id: AccountId32) -> crate::types::Admin<AccountId32> {
    crate::types::Admin {
        account_id,

        family_name: "管理".as_bytes().to_vec().try_into().expect("name fits"),
        given_name: "员".as_bytes().to_vec().try_into().expect("name fits"),
    }
}

pub fn admin_records(admin_accounts: alloc::vec::Vec<AccountId32>) -> pallet::AdminsOf<Test> {
    BoundedVec::try_from(
        admin_accounts
            .into_iter()
            .map(admin_record)
            .collect::<alloc::vec::Vec<_>>(),
    )
    .expect("admins fit")
}

pub fn last_proposal_id() -> u128 {
    engingcore::Pallet::<Test>::next_proposal_id().saturating_sub(1)
}

/// 走投票引擎公开 `internal_vote` extrinsic,让前 n 个 admin 各投一张赞成票。 / Go to the voting engine to public `internal_vote` extrinsic, and let the first n admins vote in favor.
pub fn cast_yes_votes(admins: &[AccountId32], n: usize, pid: u128) -> sp_runtime::DispatchResult {
    use engingcore::STATUS_VOTING;
    for who in admins.iter().take(n) {
        <internalvote::Pallet<Test>>::do_internal_vote(
            who.clone(),
            pid,
            internalvote::InternalVoteTicketClaim::Personal,
            true,
        )?;
        if VotingEngine::proposals(pid)
            .map(|p| p.status != STATUS_VOTING)
            .unwrap_or(true)
        {
            break;
        }
    }
    if VotingEngine::proposals(pid)
        .map(|proposal| proposal.status != STATUS_VOTING)
        .unwrap_or(false)
    {
        <VotingEngine as Hooks<u64>>::on_initialize(System::block_number());
    }
    Ok(())
}

/// 走投票引擎让前 n 个 admin 各投一张反对票。 / Go to the voting engine and let the first n admins vote against each.
pub fn cast_no_votes(admins: &[AccountId32], n: usize, pid: u128) -> sp_runtime::DispatchResult {
    use engingcore::STATUS_VOTING;
    for who in admins.iter().take(n) {
        <internalvote::Pallet<Test>>::do_internal_vote(
            who.clone(),
            pid,
            internalvote::InternalVoteTicketClaim::Personal,
            false,
        )?;
        if VotingEngine::proposals(pid)
            .map(|p| p.status != STATUS_VOTING)
            .unwrap_or(true)
        {
            break;
        }
    }
    if VotingEngine::proposals(pid)
        .map(|proposal| proposal.status != STATUS_VOTING)
        .unwrap_or(false)
    {
        <VotingEngine as Hooks<u64>>::on_initialize(System::block_number());
    }
    Ok(())
}

/// 直接灌已激活的个人多签账户 + personal 管理员账户,跳过 propose/vote 链路。 / Directly pour the activated personal multi-sign account + personal administrator account, and skip the propose/vote link.
/// 用于关闭/资金边界测试,避免每个用例都重复一遍创建流程。 / It is used for closing/fund boundary testing to avoid repeating the creation process for each use case.
pub fn seed_active_multisig(
    account_id: &AccountId32,
    creator_account_id: &AccountId32,
    admins: &[AccountId32],
    initial_balance: Balance,
) {
    pallet::PersonalAccounts::<Test>::insert(
        account_id,
        types::PersonalAccount {
            creator_account_id: creator_account_id.clone(),
            account_name: account_name(b"seeded"),
            created_at: 1,
            status: types::PersonalStatus::Active,
        },
    );
    // personal 写 Active 管理员账户,让 propose_close 的 is_active_account_admin 通过。 / Personal write the Active administrator account and let the is_active_account_admin of propose_close pass.
    // 普通业务阈值归 internalvote 管，不再写入管理员主体。 / The general business threshold belongs to the internalvote management and is no longer written to the administrator body.
    let account_id = account_id.clone();
    let admins_ac: crate::AdminsOf<Test> = admin_records(admins.to_vec());
    let threshold = (admins.len() as u32 / 2).saturating_add(1);
    internalvote::ActivePersonalThresholds::<Test>::insert(account_id.clone(), threshold);
    crate::AdminAccounts::<Test>::insert(
        account_id.clone(),
        crate::types::AdminAccount {
            institution_code: PMUL,
            kind: crate::types::AdminAccountKind::PersonalMultisig,
            admins: admins_ac,
            creator_account_id: creator_account_id.clone(),
            created_at: 1,
            updated_at: 1,
            status: crate::types::AdminAccountStatus::Active,
        },
    );
    use frame_support::traits::Currency;
    let _ = Balances::deposit_creating(&account_id, initial_balance);
}

pub(crate) fn new_test_ext() -> sp_io::TestExternalities {
    let storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("test storage should build");

    let mut ext: sp_io::TestExternalities = storage.into();
    ext.execute_with(|| {
        System::set_block_number(1);
        set_protected_account(None);
        set_institution_can_spend(true);
    });
    ext
}

mod cases;

// 原成员变更测试的夹具，保持其原成员状态和阈值构造。 / The original member changes the fixtures of the test to maintain its original member state and threshold structure.
fn personal_account_id() -> AccountId32 {
    AccountId32::new([0x51; 32])
}
fn admins(items: &[AccountId32]) -> pallet::AdminsOf<Test> {
    BoundedVec::try_from(
        items
            .iter()
            .cloned()
            .map(|account_id| crate::types::Admin {
                account_id,

                family_name: "管理".as_bytes().to_vec().try_into().expect("name fits"),
                given_name: "员".as_bytes().to_vec().try_into().expect("name fits"),
            })
            .collect::<Vec<_>>(),
    )
    .expect("admins fit")
}
fn seed_active_admin_account(account: AccountId32, admins: pallet::AdminsOf<Test>, threshold: u32) {
    internalvote::ActivePersonalThresholds::<Test>::insert(account.clone(), threshold);
    pallet::AdminAccounts::<Test>::insert(
        account.clone(),
        crate::types::AdminAccount {
            institution_code: PMUL,
            kind: crate::types::AdminAccountKind::PersonalMultisig,
            admins,
            creator_account_id: admin(0),
            created_at: 1,
            updated_at: 1,
            status: crate::types::AdminAccountStatus::Active,
        },
    );
}
