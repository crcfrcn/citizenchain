//! 装配决议销毁测试Runtime、机构管理员和投票夹具。 / Assembly resolution destroys test Runtime, institutional administrators and voting fixtures.

#![cfg(test)]

use super::*;
use engingcore::InstitutionRoleProvider as _;
use engingcore::{STATUS_PASSED, STATUS_REJECTED};
use frame_support::{
    assert_noop, assert_ok, derive_impl,
    traits::{ConstU128, ConstU32, Currency, ExistenceRequirement, Hooks, WithdrawReasons},
};
use frame_system as system;
use primitives::cid::country::{country_cb::COUNTRY_CB, country_ch::COUNTRY_CH};
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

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

    #[runtime::pallet_index(99)]
    pub type InternalVote = internalvote;

    #[runtime::pallet_index(3)]
    pub type Destroy = super;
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
        who: &AccountId32,
        _scope: &engingcore::PopulationScope,
    ) -> Option<engingcore::CitizenSubject<AccountId32>> {
        Some(test_citizen_subject(who))
    }

    fn candidate_subject(
        who: &AccountId32,
        _scope: &engingcore::PopulationScope,
    ) -> Option<engingcore::CitizenSubject<AccountId32>> {
        Some(test_citizen_subject(who))
    }
}

fn test_citizen_subject(who: &AccountId32) -> engingcore::CitizenSubject<AccountId32> {
    engingcore::CitizenSubject {
        cid_number: <AccountId32 as AsRef<[u8]>>::as_ref(who)
            .to_vec()
            .try_into()
            .expect("account fits CID"),
        account_id: who.clone(),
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
                .find(|n| n.cid_number.as_bytes() == cid_number)
                .map(|n| seat_wallets(n.cid_number)),
            PRB => COUNTRY_CH
                .iter()
                .find(|n| n.cid_number.as_bytes() == cid_number)
                .map(|n| seat_wallets(n.cid_number)),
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

fn test_role_code(institution_code: InstitutionCode) -> Option<&'static [u8]> {
    match institution_code {
        NRC | PRC => Some(primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER),
        PRB => Some(primitives::governance_skeleton::ROLE_CODE_DIRECTOR),
        _ => None,
    }
}

fn bounded_test_role(institution_code: InstitutionCode) -> engingcore::types::RoleCode {
    test_role_code(institution_code)
        .unwrap_or(primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER)
        .to_vec()
        .try_into()
        .expect("test role fits protocol bound")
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
        let Some(code) = core::str::from_utf8(cid_number)
            .ok()
            .and_then(engingcore::types::institution_code_from_cid_number)
        else {
            return Vec::new();
        };
        if test_role_code(code) != Some(role_code) {
            return Vec::new();
        }
        TestInternalVoteProvider::institution_admins(code, cid_number).unwrap_or_default()
    }
}


impl entitybase::InstitutionRoleAuthorizationQuery<AccountId32> for TestInstitutionRoleProvider {
    fn role_has_permission(
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        _operation: entitybase::RolePermissionOperation,
    ) -> bool {
        let Some(code) = core::str::from_utf8(role_subject.cid_number.as_slice())
            .ok()
            .and_then(engingcore::types::institution_code_from_cid_number)
        else {
            return false;
        };
        test_role_code(code) == Some(role_subject.role_code.as_slice())
            && business_action_id.module_tag.as_slice() == crate::MODULE_TAG
            && business_action_id.action_code
                == entitybase::business_action::ACTION_RESOLUTION_DESTROY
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
        let Some(code) = core::str::from_utf8(cid_number)
            .ok()
            .and_then(engingcore::types::institution_code_from_cid_number)
        else {
            return Vec::new();
        };
        let Some(role_code) = test_role_code(code) else {
            return Vec::new();
        };
        let role_subject = entitybase::RoleSubject {
            cid_number: cid_number.to_vec(),
            role_code: role_code.to_vec(),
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
    type MaxSnapshotVoters = ConstU32<32>;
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
    // 挂上本模块 Executor,让提案通过后自动触发销毁执行。 / Hang the Executor of this module, and let the proposal automatically trigger the destruction execution after it is passed.
    type InternalVoteResultCallback = crate::InternalVoteExecutor<Test>;
    type InternalVoteProvider = TestInternalVoteProvider;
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

impl pallet::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type InternalVoteEngine = internalvote::Pallet<Test>;
    type InstitutionRoleAuthorization = TestInstitutionRoleProvider;
    type InstitutionQuery = TestInstitutionQuery;
    type OnchainFeeCharger = TestOnchainFeeCharger;
    type WeightInfo = ();
}

/// 销毁执行测试真实按统一公式从机构公民付账户扣除链上交易费。 / The on-chain transaction fee is deducted from the institutional Citizen Pay account according to the unified formula of the destruction execution test.
pub struct TestOnchainFeeCharger;
impl primitives::fee_policy::OnchainFeeCharger<AccountId32, Balance> for TestOnchainFeeCharger {
    fn charge(
        payer_account_id: &AccountId32,
        transaction_amount: Balance,
        has_remark: bool,
    ) -> Result<Balance, sp_runtime::DispatchError> {
        let fee = primitives::fee_policy::calculate_onchain_fee(transaction_amount)
            .saturating_add(if has_remark { primitives::fee_policy::FLAT_FEE } else { 0 },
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

pub struct TestInstitutionQuery;
impl entitybase::InstitutionMultisigQuery<AccountId32> for TestInstitutionQuery {
    fn lookup_institution_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId32> {
        if account_name == primitives::account_derive::RESERVED_NAME_MAIN {
            return test_institution_by_cid(cid_number).map(|(_, main_account, _)| main_account);
        }
        if account_name == primitives::account_derive::RESERVED_NAME_PAY {
            return test_institution_by_cid(cid_number).map(|(_, _, pay_account)| pay_account);
        }
        None
    }

    fn lookup_cid(addr: &AccountId32) -> Option<Vec<u8>> {
        test_institution(addr).map(|(cid_number, _, _)| cid_number)
    }

    fn lookup_org(addr: &AccountId32) -> Option<InstitutionCode> {
        test_institution(addr).map(|(_, institution_code, _)| institution_code)
    }



    fn account_exists(addr: &AccountId32) -> bool {
        test_institution(addr).is_some()
    }
}

fn test_institution_by_cid(
    cid_number: &[u8],
) -> Option<(InstitutionCode, AccountId32, AccountId32)> {
    COUNTRY_CB
        .iter()
        .find_map(|institution| {
            (institution.cid_number.as_bytes() == cid_number).then(|| {
                (
                    engingcore::types::institution_code_from_cid_number(institution.cid_number)
                        .expect("储委会 CID 必须包含有效机构码"),
                    AccountId32::new(institution.main_account),
                    AccountId32::new(institution.pay_account),
                )
            })
        })
        .or_else(|| {
            COUNTRY_CH.iter().find_map(|institution| {
                (institution.cid_number.as_bytes() == cid_number).then(|| {
                    (
                        engingcore::types::institution_code_from_cid_number(institution.cid_number)
                            .expect("省储行 CID 必须包含有效机构码"),
                        AccountId32::new(institution.main_account),
                        AccountId32::new(institution.pay_account),
                    )
                })
            })
        })
}

fn test_institution(addr: &AccountId32) -> Option<(Vec<u8>, InstitutionCode, Vec<AccountId32>)> {
    COUNTRY_CB
        .iter()
        .filter_map(|institution| {
            let institution_code =
                engingcore::types::institution_code_from_cid_number(institution.cid_number)?;
            matches!(institution_code, NRC | PRC)
                .then(|| {
                    (
                        institution.cid_number.as_bytes().to_vec(),
                        institution_code,
                        seat_wallets(institution.cid_number),
                    )
                })
                .filter(|_| AccountId32::new(institution.main_account) == *addr)
        })
        .next()
        .or_else(|| {
            COUNTRY_CH.iter().find_map(|institution| {
                let institution_code =
                    engingcore::types::institution_code_from_cid_number(institution.cid_number)?;
                (institution_code == PRB && AccountId32::new(institution.main_account) == *addr)
                    .then(|| {
                        (
                            institution.cid_number.as_bytes().to_vec(),
                            institution_code,
                            seat_wallets(institution.cid_number),
                        )
                    })
            })
        })
}

fn nrc_admin(index: usize) -> AccountId32 {
    seat_wallet(COUNTRY_CB[0].cid_number, index)
}

fn prc_admin(index: usize) -> AccountId32 {
    seat_wallet(COUNTRY_CB[1].cid_number, index)
}

fn prb_admin(index: usize) -> AccountId32 {
    seat_wallet(COUNTRY_CH[0].cid_number, index)
}

fn nrc_cid() -> CidNumber {
    COUNTRY_CB[0]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("NRC CID fits runtime bound")
}

fn prc_cid() -> CidNumber {
    COUNTRY_CB[1]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("PRC CID fits runtime bound")
}

fn prb_cid() -> CidNumber {
    COUNTRY_CH[0]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("PRB CID fits runtime bound")
}

fn nrc_pallet_id() -> AccountId32 {
    AccountId32::new(COUNTRY_CB[0].main_account)
}

fn prc_pallet_id() -> AccountId32 {
    AccountId32::new(COUNTRY_CB[1].main_account)
}

fn prb_pallet_id() -> AccountId32 {
    AccountId32::new(COUNTRY_CH[0].main_account)
}

fn institution_account_id(institution: &AccountId32) -> AccountId32 {
    institution.clone()
}

/// 获取最近一次 create_internal_proposal 分配的 proposal_id。 / Get the proposal_id assigned by the latest create_internal_proposal.
fn last_proposal_id() -> u128 {
    engingcore::Pallet::<Test>::next_proposal_id().saturating_sub(1)
}

/// 测试辅助:走投票引擎公开 `internal_vote` extrinsic 投票(统一入口)。 / Test assistance: go to the voting engine to open `internal_vote` extrinsic voting (unified entrance).
fn cast_vote(who: AccountId32, proposal_id: u128, approve: bool) -> DispatchResult {
    let proposal =
        VotingEngine::proposals(proposal_id).ok_or(engingcore::Error::<Test>::ProposalNotFound)?;
    let actor_cid_number = proposal
        .actor_cid_number
        .ok_or(engingcore::Error::<Test>::InvalidInstitution)?;
    let institution_code = core::str::from_utf8(actor_cid_number.as_slice())
        .ok()
        .and_then(engingcore::types::institution_code_from_cid_number)
        .ok_or(engingcore::Error::<Test>::InvalidInstitution)?;
    let ticket_claim =
        internalvote::InternalVoteTicketClaim::InstitutionRole(bounded_test_role(institution_code));
    let result = frame_support::storage::with_transaction(
        || -> frame_support::storage::TransactionOutcome<DispatchResult> {
            match internalvote::Pallet::<Test>::do_internal_vote(
                who,
                proposal_id,
                ticket_claim,
                approve,
            ) {
                Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(())),
                Err(e) => frame_support::storage::TransactionOutcome::Rollback(Err(e)),
            }
        },
    );
    if result.is_ok()
        && VotingEngine::proposals(proposal_id)
            .map(|proposal| proposal.status != engingcore::STATUS_VOTING)
            .unwrap_or(false)
    {
        <VotingEngine as Hooks<u64>>::on_initialize(System::block_number());
    }
    result
}

fn new_test_ext() -> sp_io::TestExternalities {
    let mut storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("test storage should build");

    let balances = vec![
        (institution_account_id(&nrc_pallet_id()), 1_000),
        (institution_account_id(&prc_pallet_id()), 1_000),
        (institution_account_id(&prb_pallet_id()), 1_000),
        (AccountId32::new(COUNTRY_CB[0].pay_account), 1_000),
        (AccountId32::new(COUNTRY_CB[1].pay_account), 1_000),
        (AccountId32::new(COUNTRY_CH[0].pay_account), 1_000),
    ];
    pallet_balances::GenesisConfig::<Test> {
        balances,
        ..Default::default()
    }
    .assimilate_storage(&mut storage)
    .expect("balances should assimilate");

    storage.into()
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
