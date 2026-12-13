//! 装配多签转账测试Runtime、机构账户及身份和投票夹具。 / Assemble multi-sign transfer test Runtime, institutional account and identity and voting fixtures.

#![cfg(test)]

use super::*;
use engingcore::types::{
    code_bytes, institution_code_from_cid_number, InstitutionCode, FRG, NJD, PRB, PRC,
};
use engingcore::InstitutionRoleProvider as _;
use engingcore::{STATUS_EXECUTED, STATUS_REJECTED, STATUS_VOTING};
use frame_support::{
    assert_noop, assert_ok, derive_impl,
    traits::{ConstU128, ConstU32, Currency, ExistenceRequirement, Hooks, WithdrawReasons},
};
use frame_system as system;
use primitives::cid::country::country_ch::COUNTRY_CH;
use primitives::cid::country::country_sf::COUNTRY_SF;
use primitives::cid::country::country_zf::COUNTRY_ZF;
use sp_core::{sr25519, Pair as PairT};
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

// 测试用机构码:个人多签 / 私权法人,均属"注册多签动态账户"。 / Test institution code: individual multi-sign / private legal person, both belong to "registered multi-sign dynamic account".
const PERSONAL_CODE: InstitutionCode = PMUL;
const PRIVATE_CODE: InstitutionCode = code_bytes("SFLP");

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

    #[runtime::pallet_index(4)]
    pub type Multisig = super;

    #[runtime::pallet_index(7)]
    pub type Personal = personal;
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

pub struct TestAccountValidator;
impl entitybase::AccountValidator<AccountId32> for TestAccountValidator {
    fn is_valid(address: &AccountId32) -> bool {
        address != &AccountId32::new([0u8; 32])
    }
}

pub struct TestReservedAccountChecker;
impl entitybase::ReservedAccountGuard<AccountId32> for TestReservedAccountChecker {
    fn is_reserved(address: &AccountId32) -> bool {
        *address == AccountId32::new([0xAA; 32])
    }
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
impl engingcore::InternalVoteProvider<AccountId32> for TestInternalVoteProvider {




    fn institution_threshold(institution_code: InstitutionCode, cid_number: &[u8]) -> Option<u32> {
        primitives::cid::code::fixed_governance_pass_threshold(&institution_code).or_else(|| {
            INSTITUTION_THRESHOLDS.with(|thresholds| {
                thresholds
                    .borrow()
                    .get(&(institution_code, cid_number.to_vec()))
                    .copied()
            })
        })
    }

    fn is_personal_admin(personal_account_id: AccountId32, who: &AccountId32) -> bool {
        personal::Pallet::<Test>::is_active_account_admin(
            PMUL,
            personal_account_id,
            who,
        )
    }

    fn get_personal_admins(personal_account_id: AccountId32) -> Option<Vec<AccountId32>> {
        personal::Pallet::<Test>::active_account_admins(
            PMUL,
            personal_account_id,
        )
    }
}

pub struct TestInstitutionRoleProvider;

fn test_role_code(institution_code: InstitutionCode) -> &'static [u8] {
    if institution_code == PRB {
        primitives::governance_skeleton::ROLE_CODE_DIRECTOR
    } else {
        primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
    }
}

fn propose_transfer(
    origin: RuntimeOrigin,
    actor_cid_number: Option<CidNumber>,
    funding_account_id: AccountId32,
    beneficiary_account_id: AccountId32,
    amount: Balance,
    remark: BoundedVec<u8, ConstU32<256>>,
) -> sp_runtime::DispatchResult {
    let proposer_role_code = actor_cid_number.as_ref().map(|cid_number| {
        let cid_text = core::str::from_utf8(cid_number.as_slice()).expect("valid test CID");
        let code = engingcore::types::institution_code_from_cid_number(cid_text)
            .expect("known test institution");
        test_role_code(code)
            .to_vec()
            .try_into()
            .expect("test role fits")
    });
    Multisig::propose_transfer(
        origin,
        actor_cid_number,
        proposer_role_code,
        funding_account_id,
        beneficiary_account_id,
        amount,
        remark,
    )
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
        if test_role_code(code) != role_code {
            return Vec::new();
        }
        get_institution_admins(code, cid_number).unwrap_or_default()
    }
}


impl entitybase::InstitutionRoleAuthorizationQuery<AccountId32> for TestInstitutionRoleProvider {
    fn role_has_permission(
        role_subject: &entitybase::RoleSubject<Vec<u8>, Vec<u8>>,
        business_action_id: &entitybase::BusinessActionId<Vec<u8>>,
        operation: entitybase::RolePermissionOperation,
    ) -> bool {
        let Some(code) = core::str::from_utf8(role_subject.cid_number.as_slice())
            .ok()
            .and_then(engingcore::types::institution_code_from_cid_number)
        else {
            return false;
        };
        if role_subject.role_code.as_slice() == b"VACANT" {
            return VACANT_ROLE.with(|flag| *flag.borrow())
                && entitybase::business_action::is_ordinary_institution(
                    code,
                    &role_subject.cid_number,
                )
                && business_action_id.module_tag.as_slice() == crate::MODULE_TAG
                && business_action_id.action_code
                    == entitybase::business_action::ACTION_MULTISIG_TRANSFER
                && operation == entitybase::RolePermissionOperation::Vote;
        }
        role_subject.role_code.as_slice() == test_role_code(code)
            && business_action_id.module_tag.as_slice() == crate::MODULE_TAG
            && matches!(
                business_action_id.action_code,
                entitybase::business_action::ACTION_MULTISIG_TRANSFER
                    | entitybase::business_action::ACTION_SAFETY_FUND_TRANSFER
            )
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
        let role_subject = entitybase::RoleSubject {
            cid_number: cid_number.to_vec(),
            role_code: test_role_code(code).to_vec(),
        };
        let mut roles: Vec<_> =
            Self::role_has_permission(&role_subject, business_action_id, operation)
                .then_some(role_subject)
                .into_iter()
                .collect();
        let vacant = entitybase::RoleSubject {
            cid_number: cid_number.to_vec(),
            role_code: b"VACANT".to_vec(),
        };
        if Self::role_has_permission(&vacant, business_action_id, operation) {
            roles.push(vacant);
        }
        roles
    }
}

type ExtraAdminsByInstitution =
    std::collections::BTreeMap<(InstitutionCode, Vec<u8>), Vec<AccountId32>>;
type NamedAccountByInstitution = std::collections::BTreeMap<(Vec<u8>, Vec<u8>), AccountId32>;

thread_local! {
    static VACANT_ROLE: core::cell::RefCell<bool> = const { core::cell::RefCell::new(false) };
    static PROTECTED_ACCOUNT: core::cell::RefCell<Option<AccountId32>> = const { core::cell::RefCell::new(None) };
    static DENIED_SPEND_SOURCE: core::cell::RefCell<Option<AccountId32>> = const { core::cell::RefCell::new(None) };
    static EXTRA_ADMINS: core::cell::RefCell<ExtraAdminsByInstitution> =
        const { core::cell::RefCell::new(std::collections::BTreeMap::new()) };
    static INSTITUTION_THRESHOLDS: core::cell::RefCell<
        std::collections::BTreeMap<(InstitutionCode, Vec<u8>), u32>,
    > = const { core::cell::RefCell::new(std::collections::BTreeMap::new()) };
    static INSTITUTION_ACCOUNTS: core::cell::RefCell<
        std::collections::BTreeMap<AccountId32, (Vec<u8>, InstitutionCode)>,
    > = const { core::cell::RefCell::new(std::collections::BTreeMap::new()) };
    static INSTITUTION_NAMED_ACCOUNTS: core::cell::RefCell<NamedAccountByInstitution> =
        const { core::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// 测试注入：机构管理员只按 `(institution_code, cid_number)` 寻址。 / Test injection: The institutional administrator only addresses by `(institution_code, cid_number)`.
fn set_institution_admins(code: InstitutionCode, cid_number: &[u8], admins: Vec<AccountId32>) {
    EXTRA_ADMINS.with(|m| {
        m.borrow_mut().insert((code, cid_number.to_vec()), admins);
    });
}

fn set_institution_threshold(code: InstitutionCode, cid_number: &[u8], threshold: u32) {
    INSTITUTION_THRESHOLDS.with(|thresholds| {
        thresholds
            .borrow_mut()
            .insert((code, cid_number.to_vec()), threshold);
    });
}

fn get_institution_admins(code: InstitutionCode, cid_number: &[u8]) -> Option<Vec<AccountId32>> {
    EXTRA_ADMINS.with(|m| m.borrow().get(&(code, cid_number.to_vec())).cloned())
}

fn register_institution_account(
    account: AccountId32,
    cid_number: &[u8],
    institution_code: InstitutionCode,
) {
    INSTITUTION_ACCOUNTS.with(|accounts| {
        accounts
            .borrow_mut()
            .insert(account, (cid_number.to_vec(), institution_code));
    });
}

fn register_named_institution_account(
    account: AccountId32,
    cid_number: &[u8],
    institution_code: InstitutionCode,
    account_name: &[u8],
) {
    register_institution_account(account.clone(), cid_number, institution_code);
    INSTITUTION_NAMED_ACCOUNTS.with(|accounts| {
        accounts
            .borrow_mut()
            .insert((cid_number.to_vec(), account_name.to_vec()), account);
    });
}

pub struct TestInstitutionQuery;
impl entitybase::InstitutionMultisigQuery<AccountId32> for TestInstitutionQuery {
    fn lookup_institution_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId32> {
        INSTITUTION_NAMED_ACCOUNTS.with(|accounts| {
            accounts
                .borrow()
                .get(&(cid_number.to_vec(), account_name.to_vec()))
                .cloned()
        })
    }

    fn lookup_cid(addr: &AccountId32) -> Option<Vec<u8>> {
        INSTITUTION_ACCOUNTS.with(|accounts| {
            accounts
                .borrow()
                .get(addr)
                .map(|(cid_number, _)| cid_number.clone())
        })
    }

    fn lookup_org(addr: &AccountId32) -> Option<InstitutionCode> {
        INSTITUTION_ACCOUNTS.with(|accounts| accounts.borrow().get(addr).map(|(_, code)| *code))
    }



    fn account_exists(addr: &AccountId32) -> bool {
        INSTITUTION_ACCOUNTS.with(|accounts| accounts.borrow().contains_key(addr))
    }
}

/// 测试回调与生产逻辑使用同一链上费公式，并真实从明确付款账户扣费。 / The test callback and production logic use the same on-chain fee formula, and the fee is actually deducted from the clear payment account.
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

pub struct TestProtectedSourceChecker;
impl entitybase::ProtectedSourceChecker<AccountId32> for TestProtectedSourceChecker {
    fn is_protected(address: &AccountId32) -> bool {
        PROTECTED_ACCOUNT.with(|pa| pa.borrow().as_ref() == Some(address))
    }
}

pub struct TestInstitutionAsset;
impl primitives::institution_asset::InstitutionAsset<AccountId32> for TestInstitutionAsset {
    fn can_spend(
        source: &AccountId32,
        _action: primitives::institution_asset::InstitutionAssetAction,
    ) -> bool {
        DENIED_SPEND_SOURCE.with(|blocked| blocked.borrow().as_ref() != Some(source))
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
    type CitizenIdentityReader = TestCitizenIdentityReader;
    type JointVoteResultCallback = ();
    // 挂上本模块 Executor,3 组业务提案通过后自动走 callback 执行。 / Hang this module Executor, and the callback will be automatically executed after the 3 groups of business proposals are approved.
    type InternalVoteResultCallback = crate::InternalVoteExecutor<Test>;
    type InternalVoteProvider = TestInternalVoteProvider;
    // 与真实 runtime 一致(1989)。联邦注册局创世内置 215 管理员,mock 上限须覆盖。 / Consistent with the real runtime (1989). The Federal Registry Genesis has a built-in 215 administrator, and the upper limit of mock must be covered.
    type MaxSnapshotVoters = ConstU32<1989>;
    type MaxProposalDataLen = ConstU32<1024>;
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
    type InstitutionRoleProvider = TestInstitutionRoleProvider;
    type WeightInfo = ();
}

impl personal::pallet::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type InternalVoteEngine = internalvote::Pallet<Test>;
    type AccountValidator = TestAccountValidator;
    type ReservedAccountChecker = TestReservedAccountChecker;
    type ProtectedSourceChecker = TestProtectedSourceChecker;
    type InstitutionAsset = TestInstitutionAsset;
    type OnchainFeeCharger = TestOnchainFeeCharger;
    type MaxAccountNameLength = ConstU32<128>;
    type MaxPersonalAccountAdmins = ConstU32<64>;
    type MinCreateAmount = ConstU128<111>;
    type WeightInfo = ();
}

impl pallet::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type InternalVoteEngine = internalvote::Pallet<Test>;
    type InstitutionRoleAuthorization = TestInstitutionRoleProvider;
    type InstitutionRoleProvider = TestInstitutionRoleProvider;
    type InstitutionAsset = TestInstitutionAsset;
    type ProtectedSourceChecker = TestProtectedSourceChecker;
    type MaxRemarkLen = ConstU32<256>;
    type OnchainFeeCharger = TestOnchainFeeCharger;
    // 测试 mock 把个人生命周期和成员集合灌进 personal，动态阈值灌进 internalvote。 / Test mock pours personal lifecycle and member collection into personal, and pours dynamic threshold into internalvote.
    // InstitutionQuery 使用 CID 唯一主键的测试聚合查询。 / InstitutionQuery uses the test aggregate query of the CID unique primary key.
    type PersonalQuery = personal::Pallet<Test>;
    type InstitutionQuery = TestInstitutionQuery;
    type WeightInfo = ();
}

/// 测试 helper：从 `(institution_code, seed_context, index)` 派生 sr25519 keypair。 / Test helper: derive sr25519 keypair from `(institution_code, seed_context, index)`.
///
/// `seed_context` 只保证测试密钥确定性，不承担机构身份或管理员寻址语义。 / `seed_context` only guarantees the certainty of the test key and does not assume the semantics of institutional identity or administrator addressing.
/// 公钥的 32 字节直接作为 AccountId32,满足 `pubkey_from_accountid` 的铁律。 / The 32 bytes of public key directly act as AccountId32, satisfying the iron rule of `pubkey_from_accountid`.
fn derive_admin_pair(
    institution_code: InstitutionCode,
    seed_context: &AccountId32,
    index: u8,
) -> (AccountId32, sr25519::Pair) {
    let mut seed_bytes = [0u8; 32];
    seed_bytes[0] = institution_code[0];
    seed_bytes[1] = index;
    // 后 30 字节由机构 AccountId 前 30 字节填充,保证不同机构的 seed 不同。 / The last 30 bytes are filled with the first 30 bytes of the institution's AccountId to ensure that the seeds of different institutions are different.
    let context_bytes: &[u8] = seed_context.as_ref();
    seed_bytes[2..32].copy_from_slice(&context_bytes[..30]);
    let pair = sr25519::Pair::from_seed(&seed_bytes);
    let account = AccountId32::new(pair.public().0);
    (account, pair)
}

fn nrc_admin(index: usize) -> AccountId32 {
    derive_admin_pair(NRC, &nrc_main_account(), index as u8).0
}

fn prc_admin(index: usize) -> AccountId32 {
    derive_admin_pair(PRC, &prc_main_account(), index as u8).0
}

fn prb_admin(index: usize) -> AccountId32 {
    derive_admin_pair(PRB, &prb_main_account(), index as u8).0
}

fn frg_admin(index: usize) -> AccountId32 {
    derive_admin_pair(FRG, &frg_main_account(), index as u8).0
}

fn njd_admin(index: usize) -> AccountId32 {
    derive_admin_pair(NJD, &njd_main_account(), index as u8).0
}

// 统一状态机整改:业务模块不再持有独立 vote/finalize call,投票统一走 / Unified status machine rectification: the business module no longer holds an independent vote/finalize call, and the vote is unified.
// `InternalVote::cast`;`cast_transfer_votes_n` 直接用 admin 账户逐个投票。 / `InternalVote::cast`;`cast_transfer_votes_n` directly use the admin account to vote one by one.

fn nrc_main_account() -> AccountId32 {
    AccountId32::new(COUNTRY_CB[0].main_account)
}

fn nrc_pay_account() -> AccountId32 {
    AccountId32::new(COUNTRY_CB[0].pay_account)
}

fn prc_main_account() -> AccountId32 {
    AccountId32::new(COUNTRY_CB[1].main_account)
}

fn prc_pay_account() -> AccountId32 {
    AccountId32::new(COUNTRY_CB[1].pay_account)
}

fn prb_main_account() -> AccountId32 {
    AccountId32::new(COUNTRY_CH[0].main_account)
}

fn prb_pay_account() -> AccountId32 {
    AccountId32::new(COUNTRY_CH[0].pay_account)
}

fn frg_node() -> &'static primitives::cid::country::country_zf::CountryZf {
    COUNTRY_ZF
        .iter()
        .find(|node| institution_code_from_cid_number(node.cid_number) == Some(FRG))
        .expect("FRG must exist in COUNTRY_ZF")
}

fn frg_main_account() -> AccountId32 {
    AccountId32::new(frg_node().main_account)
}

fn frg_pay_account() -> AccountId32 {
    AccountId32::new(frg_node().pay_account)
}

fn njd_node() -> &'static primitives::cid::country::country_sf::CountrySf {
    COUNTRY_SF
        .iter()
        .find(|node| institution_code_from_cid_number(node.cid_number) == Some(NJD))
        .expect("NJD must exist in COUNTRY_SF")
}

fn njd_main_account() -> AccountId32 {
    AccountId32::new(njd_node().main_account)
}

fn njd_pay_account() -> AccountId32 {
    AccountId32::new(njd_node().pay_account)
}

fn nrc_actor_cid() -> CidNumber {
    protocol_cid_number(COUNTRY_CB[0].cid_number.as_bytes())
}

fn prc_actor_cid() -> CidNumber {
    protocol_cid_number(COUNTRY_CB[1].cid_number.as_bytes())
}

fn prb_actor_cid() -> CidNumber {
    protocol_cid_number(COUNTRY_CH[0].cid_number.as_bytes())
}

fn frg_actor_cid() -> CidNumber {
    protocol_cid_number(frg_node().cid_number.as_bytes())
}

fn njd_actor_cid() -> CidNumber {
    protocol_cid_number(njd_node().cid_number.as_bytes())
}

fn personal_account_id() -> AccountId32 {
    AccountId32::new([0x55; 32])
}

fn personal_account_admin(index: usize) -> AccountId32 {
    personal_account_pair(index).0
}

/// 注册个人账户(PERSONAL_CODE)的 admin sr25519 keypair helper。 / Register the admin sr25519 keypair helper of the personal account (PERSONAL_CODE).
/// seed 按 (PERSONAL_CODE, personal_account_id, index) 派生,保证确定性。 / Seed is derived according to (PERSONAL_CODE, personal_account_id, index) to ensure certainty.
fn personal_account_pair(index: usize) -> (AccountId32, sr25519::Pair) {
    derive_admin_pair(PERSONAL_CODE, &personal_account_id(), index as u8)
}

fn personal_account_pairs(count: u8) -> Vec<(AccountId32, sr25519::Pair)> {
    (0..count)
        .map(|i| personal_account_pair(i as usize))
        .collect()
}

fn institution_account_id() -> AccountId32 {
    AccountId32::new([0x66; 32])
}

fn institution_pay_account() -> AccountId32 {
    AccountId32::new([0x67; 32])
}

fn institution_admin(index: usize) -> AccountId32 {
    institution_pair(index).0
}

/// 机构账户(PRIVATE_CODE / 0x05)的 admin sr25519 keypair helper。 / The admin sr25519 keypair helper of the institutional account (PRIVATE_CODE / 0x05).
fn institution_pair(index: usize) -> (AccountId32, sr25519::Pair) {
    derive_admin_pair(PRIVATE_CODE, &institution_account_id(), index as u8)
}

fn institution_pairs(count: u8) -> Vec<(AccountId32, sr25519::Pair)> {
    (0..count).map(|i| institution_pair(i as usize)).collect()
}

fn test_cid_number() -> CidNumber {
    primitives::cid::generator::generate_cid_number(
        primitives::cid::generator::GenerateCidNumberInput {
            public_key: "multisig-institution",
            p1: "0",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution: "SFLP",
        },
    )
    .expect("test institution CID should generate")
    .into_bytes()
    .try_into()
    .expect("cid number should fit")
}

fn protocol_cid_number(raw: &[u8]) -> CidNumber {
    raw.to_vec().try_into().expect("protocol CID should fit")
}

fn insert_active_institution_account(
    account: &AccountId32,
    admins: BoundedVec<AccountId32, ConstU32<1989>>,
) {
    let cid_number = test_cid_number();
    register_named_institution_account(
        account.clone(),
        cid_number.as_slice(),
        PRIVATE_CODE,
        primitives::account_derive::RESERVED_NAME_MAIN,
    );
    let pay_account = institution_pay_account();
    register_named_institution_account(
        pay_account.clone(),
        cid_number.as_slice(),
        PRIVATE_CODE,
        primitives::account_derive::RESERVED_NAME_PAY,
    );
    let _ = Balances::deposit_creating(&pay_account, 10_000);
    set_institution_admins(PRIVATE_CODE, cid_number.as_slice(), admins.to_vec());
    set_institution_threshold(PRIVATE_CODE, cid_number.as_slice(), 2);
}

/// 为固定治理机构登记 CID、账户归属、岗位权限与任职，供 `VotePlan` 建立快照。 / Register CID, account ownership, post authority and position for fixed governance institutions to establish snapshots for `VotePlan`.
fn insert_active_fixed_institution_account(
    institution_code: InstitutionCode,
    account: &AccountId32,
    cid_number_raw: &[u8],
) {
    register_named_institution_account(
        account.clone(),
        cid_number_raw,
        institution_code,
        primitives::account_derive::RESERVED_NAME_MAIN,
    );
    let pay_account = match institution_code {
        NRC => nrc_pay_account(),
        PRC => prc_pay_account(),
        PRB => prb_pay_account(),
        FRG => frg_pay_account(),
        NJD => njd_pay_account(),
        _ => return,
    };
    register_named_institution_account(
        pay_account,
        cid_number_raw,
        institution_code,
        primitives::account_derive::RESERVED_NAME_PAY,
    );
}

/// 收款人：使用一个不是管理员也不是机构的普通地址 / Receiver: Use an ordinary address that is neither an administrator nor an institution
fn beneficiary_account_id() -> AccountId32 {
    AccountId32::new([99u8; 32])
}

/// 获取最近一次 create_internal_proposal 分配的 proposal_id。 / Get the proposal_id assigned by the latest create_internal_proposal.
fn last_proposal_id() -> u128 {
    engingcore::Pallet::<Test>::next_proposal_id().saturating_sub(1)
}

/// 返回 `(institution_code, seed_context)` 对应的前 `count` 个 sr25519 测试 keypair。 / Return the first `count` sr25519 test keypair corresponding to `(institution_code, seed_context)`.
fn admin_pairs(
    institution_code: InstitutionCode,
    seed_context: AccountId32,
    count: u8,
) -> Vec<(AccountId32, sr25519::Pair)> {
    (0..count)
        .map(|i| derive_admin_pair(institution_code, &seed_context, i))
        .collect()
}

fn nrc_pairs(count: u8) -> Vec<(AccountId32, sr25519::Pair)> {
    admin_pairs(NRC, nrc_main_account(), count)
}

fn prc_pairs(count: u8) -> Vec<(AccountId32, sr25519::Pair)> {
    admin_pairs(PRC, prc_main_account(), count)
}

fn prb_pairs(count: u8) -> Vec<(AccountId32, sr25519::Pair)> {
    admin_pairs(PRB, prb_main_account(), count)
}

fn nrc_pass_count() -> usize {
    primitives::count_const::NRC_INTERNAL_THRESHOLD as usize
}

fn prc_pass_count() -> usize {
    primitives::count_const::PRC_INTERNAL_THRESHOLD as usize
}

fn prb_pass_count() -> usize {
    primitives::count_const::PRB_INTERNAL_THRESHOLD as usize
}

fn nrc_pass_pairs() -> Vec<(AccountId32, sr25519::Pair)> {
    nrc_pairs(primitives::count_const::NRC_INTERNAL_THRESHOLD as u8)
}

fn prc_pass_pairs() -> Vec<(AccountId32, sr25519::Pair)> {
    prc_pairs(primitives::count_const::PRC_INTERNAL_THRESHOLD as u8)
}

fn prb_pass_pairs() -> Vec<(AccountId32, sr25519::Pair)> {
    prb_pairs(primitives::count_const::PRB_INTERNAL_THRESHOLD as u8)
}

/// 测试辅助:走投票引擎公开 `internal_vote` extrinsic, / Test assistance: go to the voting engine public `internal_vote` extrinsic,
/// 让 `pairs` 前 `n` 个成员各投一张赞成票。 / Let the previous `n` members of `pairs` cast one vote in favor.
///
/// 发起人已在创建提案事务中自动赞成，调用方只传剩余补票人。 / The promoter has automatically approved in the creation of the proposal transaction, and the caller only transmits the remaining supplementary ballot.
fn cast_transfer_votes_n(
    pairs: &[(AccountId32, sr25519::Pair)],
    n: usize,
    pid: u128,
) -> frame_support::dispatch::DispatchResult {
    let proposal = VotingEngine::proposals(pid).ok_or(engingcore::Error::<Test>::ProposalNotFound)?;
    let ticket_claim = match proposal.actor_cid_number {
        None => internalvote::InternalVoteTicketClaim::Personal,
        Some(actor_cid_number) => {
            let institution_code = core::str::from_utf8(actor_cid_number.as_slice())
                .ok()
                .and_then(engingcore::types::institution_code_from_cid_number)
                .ok_or(engingcore::Error::<Test>::InvalidInstitution)?;
            internalvote::InternalVoteTicketClaim::InstitutionRole(
                test_role_code(institution_code)
                    .to_vec()
                    .try_into()
                    .expect("test role fits protocol bound"),
            )
        }
    };
    for (admin, _pair) in pairs.iter().take(n) {
        <internalvote::Pallet<Test>>::do_internal_vote(
            admin.clone(),
            pid,
            ticket_claim.clone(),
            true,
        )?;
        if VotingEngine::proposals(pid)
            .map(|proposal| proposal.status != STATUS_VOTING)
            .unwrap_or(true)
        {
            break;
        }
    }
    if VotingEngine::proposals(pid)
        .map(|proposal| proposal.status != STATUS_VOTING)
        .unwrap_or(false)
    {
        // 通过判定只入队；转账回调由 engingcore 维护管线异步执行。 / Only enter the team through the judgment; the transfer callback is performed asynchronously by the engingcore maintenance pipeline.
        <VotingEngine as Hooks<u64>>::on_initialize(System::block_number());
    }
    Ok(())
}

fn new_test_ext() -> sp_io::TestExternalities {
    let mut storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("test storage should build");

    let balances = vec![
        (nrc_main_account(), 10_000),
        (prc_main_account(), 10_000),
        (prb_main_account(), 10_000),
        (frg_main_account(), 10_000),
        (njd_main_account(), 10_000),
        (nrc_pay_account(), 10_000),
        (prc_pay_account(), 10_000),
        (prb_pay_account(), 10_000),
        (frg_pay_account(), 10_000),
        (njd_pay_account(), 10_000),
    ];
    pallet_balances::GenesisConfig::<Test> {
        balances,
        ..Default::default()
    }
    .assimilate_storage(&mut storage)
    .expect("balances should assimilate");
    let mut ext: sp_io::TestExternalities = storage.into();
    ext.execute_with(|| {
        VACANT_ROLE.with(|flag| *flag.borrow_mut() = false);
        EXTRA_ADMINS.with(|admins| admins.borrow_mut().clear());
        INSTITUTION_THRESHOLDS.with(|thresholds| thresholds.borrow_mut().clear());
        INSTITUTION_ACCOUNTS.with(|accounts| accounts.borrow_mut().clear());
        INSTITUTION_NAMED_ACCOUNTS.with(|accounts| accounts.borrow_mut().clear());
        // 为储备治理三档注入 sr25519 派生 admin。 / Inject sr25519 derived admin into the third gear of reserve governance.
        // 注入数量必须覆盖 engingcore 的固定制度阈值,保证投票测试走真实状态机。 / The injection quantity must cover the fixed system threshold of engingcore to ensure that the voting test goes through the real state machine.
        // 管理员提供器只按 `(institution_code, actor_cid_number)` 读取本测试注入值。 / The administrator provider only reads the injection value of this test by pressing `(institution_code, actor_cid_number)`.
        let frg = frg_main_account();
        let njd = njd_main_account();
        let dq = personal_account_id();
        let nrc_accts: Vec<AccountId32> = nrc_pass_pairs().into_iter().map(|(a, _)| a).collect();
        let prc_accts: Vec<AccountId32> = prc_pass_pairs().into_iter().map(|(a, _)| a).collect();
        let prb_accts: Vec<AccountId32> = prb_pass_pairs().into_iter().map(|(a, _)| a).collect();
        let frg_accts: Vec<AccountId32> = (0..primitives::count_const::FRG_INTERNAL_THRESHOLD)
            .map(|index| frg_admin(index as usize))
            .collect();
        let njd_accts: Vec<AccountId32> = (0..primitives::count_const::NJD_INTERNAL_THRESHOLD)
            .map(|index| njd_admin(index as usize))
            .collect();
        set_institution_admins(NRC, COUNTRY_CB[0].cid_number.as_bytes(), nrc_accts);
        set_institution_admins(PRC, COUNTRY_CB[1].cid_number.as_bytes(), prc_accts);
        set_institution_admins(PRB, COUNTRY_CH[0].cid_number.as_bytes(), prb_accts);
        set_institution_admins(FRG, frg_node().cid_number.as_bytes(), frg_accts);
        set_institution_admins(NJD, njd_node().cid_number.as_bytes(), njd_accts);
        insert_active_fixed_institution_account(
            NRC,
            &nrc_main_account(),
            COUNTRY_CB[0].cid_number.as_bytes(),
        );
        insert_active_fixed_institution_account(
            PRC,
            &prc_main_account(),
            COUNTRY_CB[1].cid_number.as_bytes(),
        );
        insert_active_fixed_institution_account(
            PRB,
            &prb_main_account(),
            COUNTRY_CH[0].cid_number.as_bytes(),
        );
        insert_active_fixed_institution_account(FRG, &frg, frg_node().cid_number.as_bytes());
        insert_active_fixed_institution_account(NJD, &njd, njd_node().cid_number.as_bytes());
        // 个人多签管理员由 personal 提供；机构管理员统一按 CID 注入。 / Individual multi-signature administrators are provided by personal; institutional administrators are uniformly injected according to CID.
        let _ = dq;
    });
    ext
}

/// 普通机构基准和回归共用真实建案、投票及执行，不为计时复制转账实现。 / General institutional benchmarks and regression testing share real case construction, voting and execution, which is not realized for timed copying and transfer.
pub(crate) fn measure_ordinary_snapshot(count: u8) -> (u128, frame_support::weights::Weight) {
    new_test_ext().execute_with(|| {
        use entitybase::InstitutionRoleAuthorizationQuery;
        VACANT_ROLE.with(|flag| *flag.borrow_mut() = true);
        let account = institution_account_id();
        let cid = test_cid_number();
        let pairs = institution_pairs(count);
        insert_active_institution_account(
            &account,
            pairs
                .iter()
                .map(|pair| pair.0.clone())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        );
        let threshold = u32::from(count) / 2 + 1;
        set_institution_threshold(PRIVATE_CODE, &cid, threshold);
        let _ = Balances::deposit_creating(&account, 10_000);
        let action = entitybase::BusinessActionId {
            module_tag: crate::MODULE_TAG.to_vec(),
            action_code: 0,
        };
        assert_eq!(
            TestInstitutionRoleProvider::role_subjects_with_permission(
                &cid,
                &action,
                entitybase::RolePermissionOperation::Vote
            )
            .len(),
            2
        );
        let declared = Multisig::transfer_weight(&Some(cid.clone()));
        let start = std::time::Instant::now();
        assert_ok!(propose_transfer(
            RuntimeOrigin::signed(pairs[0].0.clone()),
            Some(cid.clone()),
            account.clone(),
            beneficiary_account_id(),
            111,
            Default::default()
        ));
        let elapsed = start.elapsed().as_nanos();
        let id = last_proposal_id();
        assert!(elapsed.saturating_mul(1000) <= u128::from(declared.ref_time()));
        assert_eq!(
            engingcore::ProposalVotePlans::<Test>::get(id)
                .unwrap()
                .voter_subjects
                .len(),
            1
        );
        assert_eq!(
            engingcore::InstitutionTicketCountSnapshot::<Test>::get(id, &cid),
            Some(u32::from(count))
        );
        assert_noop!(
            Multisig::propose_transfer(
                RuntimeOrigin::signed(pairs[0].0.clone()),
                Some(cid),
                Some(b"VACANT".to_vec().try_into().unwrap()),
                account.clone(),
                beneficiary_account_id(),
                111,
                Default::default()
            ),
            Error::<Test>::UnauthorizedAdmin
        );
        assert_ok!(cast_transfer_votes_n(
            &pairs[1..],
            threshold as usize - 1,
            id
        ));
        assert_eq!(VotingEngine::proposals(id).unwrap().status, STATUS_EXECUTED);
        assert_eq!(Balances::free_balance(account), 9_879);
        assert_eq!(Balances::free_balance(institution_pay_account()), 10_000);
        (elapsed, declared)
    })
}

mod cases;
