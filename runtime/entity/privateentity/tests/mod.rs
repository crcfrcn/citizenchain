//! 私权测试环境与共用数据。 / Private institution test environment and fixtures.

#![cfg(test)]

extern crate alloc;

use super::*;
use voteengine::types::code_bytes;
use voteengine::types::InstitutionCode;
use frame_support::{assert_noop, assert_ok};
use frame_support::{
    derive_impl,
    traits::{ConstU128, ConstU32, Currency, ExistenceRequirement, WithdrawReasons},
    BoundedVec,
};
use frame_system as system;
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
    pub type VoteEngine = voteengine;

    #[runtime::pallet_index(3)]
    pub type InternalVote = internalvote;

    #[runtime::pallet_index(5)]
    pub type PrivateEntity = super;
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
    type ExistentialDeposit = ConstU128<100>;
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
impl genesis::accounts::AccountValidator<AccountId32> for TestAccountValidator {
    fn is_valid(account_id: &AccountId32) -> bool {
        account_id != &AccountId32::new([0u8; 32])
    }
}

pub struct TestReservedAccountChecker;
impl genesis::accounts::ReservedAccountGuard<AccountId32> for TestReservedAccountChecker {
    fn is_reserved(account_id: &AccountId32) -> bool {
        *account_id == AccountId32::new([0xAA; 32])
    }
}

pub struct TestProtectedSourceChecker;
impl genesis::accounts::ProtectedSourceChecker<AccountId32> for TestProtectedSourceChecker {
    fn is_protected(_address: &AccountId32) -> bool {
        false
    }
}

pub struct TestInstitutionAsset;
impl entitybase::accounts::InstitutionAsset<AccountId32> for TestInstitutionAsset {
    fn can_spend(
        _source: &AccountId32,
        _action: entitybase::accounts::InstitutionAssetAction,
    ) -> bool {
        true
    }
}

/// 测试查询仍委托 privateentity 的 CID/账户双索引；只注入创世注册局的 / The test query still entrusts the CID/account double index of privateentity; only injected into the Genesis Registry
/// 出资账户归属，避免把管理员账户误当成生产机构账户真源。 / The ownership of the capital account, avoid misunderstanding the administrator account as the real source of the production institution account.
pub struct TestInstitutionQuery;
impl entitybase::InstitutionMultisigQuery<AccountId32> for TestInstitutionQuery {
    fn lookup_institution_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId32> {
        <PrivateEntity as entitybase::InstitutionMultisigQuery<AccountId32>>::lookup_institution_account(
            cid_number,
            account_name,
        )
    }

    fn account_belongs_to(cid_number: &[u8], addr: &AccountId32) -> bool {
        (cid_number == b"GD001-FRG00-000000001-2026" && addr == &registry_funding_account())
            || <PrivateEntity as entitybase::InstitutionMultisigQuery<AccountId32>>::account_belongs_to(
                cid_number,
                addr,
            )
    }

    fn lookup_cid(addr: &AccountId32) -> Option<alloc::vec::Vec<u8>> {
        (addr == &registry_funding_account())
            .then(|| b"GD001-FRG00-000000001-2026".to_vec())
            .or_else(|| {
                <PrivateEntity as entitybase::InstitutionMultisigQuery<AccountId32>>::lookup_cid(
                    addr,
                )
            })
    }

    fn lookup_org(addr: &AccountId32) -> Option<InstitutionCode> {
        <PrivateEntity as entitybase::InstitutionMultisigQuery<AccountId32>>::lookup_org(addr)
    }

    fn account_exists(addr: &AccountId32) -> bool {
        addr == &registry_funding_account()
            || <PrivateEntity as entitybase::InstitutionMultisigQuery<AccountId32>>::account_exists(
                addr,
            )
    }
}

/// 回调执行测试按生产链上费公式从明确的机构公民付账户扣款。 / The callback execution test deducts money from the clear institutional Citizen Pay account according to the production chain fee formula.
pub struct TestOnchainFeeCharger;
impl genesis::core_const::OnchainFeeCharger<AccountId32, Balance> for TestOnchainFeeCharger {
    fn charge(
        payer_account_id: &AccountId32,
        transaction_amount: Balance,
        has_remark: bool,
    ) -> Result<Balance, sp_runtime::DispatchError> {
        let fee = genesis::core_const::calculate_onchain_fee(transaction_amount).saturating_add(
            if has_remark {
                genesis::core_const::FLAT_FEE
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

/// 这里只验证 pallet 边界；注册局辖区规则由 runtime 配置层测试负责。 / Only the pallet boundary is verified here; the rules under the jurisdiction of the registry are the responsibility of the runtime configuration layer test.
pub struct TestRegistryAuthority;
impl entitybase::RegistryAuthority<AccountId32> for TestRegistryAuthority {
    fn wallet_binding_state(signer: &AccountId32) -> Option<[u8; 32]> {
        use voteengine::CitizenIdentityReader;
        TestCitizenIdentityReader::person_cid(signer)
            .map(|cid| sp_io::hashing::blake2_256(&cid))
    }

    fn can_change_registration(
        who: &AccountId32, source: &[u8], role: &[u8], destination: &[u8], area: &[u8; 5],
    ) -> bool {
        who == &registrar() && source == b"GD001-FRG00-000000001-2026"
            && role == b"REGISTRY-ROLE"
            && (destination == source || genesis::cid::official::city_registry_cid(area)
                .is_some_and(|cid| cid.as_bytes() == destination))
            && genesis::cid::country::area::city_area(area).is_some()
    }

    fn can_register_institution_origin(
        registrar_account_id: &AccountId32,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        target_cid_number: &[u8],
        _target_institution_code: InstitutionCode,
    ) -> bool {
        registrar_account_id == &registrar()
            && actor_cid_number == b"GD001-FRG00-000000001-2026"
            && actor_role_code == b"REGISTRY-ROLE"
            && !target_cid_number.is_empty()
    }


    fn can_initialize_registration_roles(_actor: &[u8]) -> bool { true }

    fn settle_registry_registration(
        _: &AccountId32, _: &[u8], _: &[u8], _: &[u8],
        _: &entitybase::registration::NewInstitutionRegistration, _: bool,
    ) -> frame_support::dispatch::DispatchResult { Ok(()) }

    fn settle_self_registration(_: &AccountId32, _: &[u8], _: &[u8; 32]) -> frame_support::dispatch::DispatchResult { Ok(()) }

    fn verify_role_signature(_who: &AccountId32, message: &[u8; 32], signature: &[u8]) -> bool {
        signature == message
    }
}

pub struct TestCitizenIdentityReader;
impl voteengine::CitizenIdentityReader<AccountId32> for TestCitizenIdentityReader {
    fn person_cid(who: &AccountId32) -> Option<voteengine::CidNumber> {
        PEOPLE.with(|people| {
            people
                .borrow()
                .iter()
                .find(|(_, wallet)| *wallet == who)
                .map(|(cid, _)| cid.clone())
        })
    }
    fn person_account(cid: &voteengine::CidNumber) -> Option<AccountId32> {
        PEOPLE.with(|people| people.borrow().get(cid).cloned())
    }
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_seed_identity(who: &AccountId32, _: &voteengine::PopulationScope) {
        fixture_person(who, "CTZN");
    }
    fn voting_subject(
        who: &AccountId32,
        _scope: &voteengine::PopulationScope,
    ) -> Option<voteengine::CitizenSubject<AccountId32>> {
        Some(test_citizen_subject(who))
    }

    fn candidate_subject(
        who: &AccountId32,
        _scope: &voteengine::PopulationScope,
    ) -> Option<voteengine::CitizenSubject<AccountId32>> {
        Some(test_citizen_subject(who))
    }
}

fn test_citizen_subject(who: &AccountId32) -> voteengine::CitizenSubject<AccountId32> {
    voteengine::CitizenSubject {
        cid_number: <AccountId32 as AsRef<[u8]>>::as_ref(who)
            .to_vec()
            .try_into()
            .expect("account_id fits CID"),
        account_id: who.clone(),
    }
}

/// 投票引擎只按机构 CID 查询管理员；机构账户不参与授权寻址。 / The voting engine only queries the administrator according to the institutional CID; the institutional account does not participate in authorized addressing.
pub struct TestInternalVoteProvider;
impl voteengine::InternalVoteProvider<AccountId32> for TestInternalVoteProvider {
    fn institution_threshold(_institution_code: InstitutionCode, cid_number: &[u8]) -> Option<u32> {
        let cid = pallet::CidNumberOf::<Test>::try_from(cid_number.to_vec()).ok()?;
        pallet::InstitutionGovernanceThresholds::<Test>::get(cid)
    }
}

pub struct TestTimeProvider;
impl frame_support::traits::UnixTime for TestTimeProvider {
    fn now() -> core::time::Duration {
        core::time::Duration::from_secs(1_782_864_000)
    }
}

// 本模块验证业务状态转换；有界预算由voteengine专用测试与Runtime预算测试覆盖。 / This module validates business-state transitions; dedicated voteengine tests and Runtime budget tests cover the bounded budget.
frame_support::parameter_types! { pub const LogicBudget: frame_support::weights::Weight = frame_support::weights::Weight::MAX; }

impl voteengine::Config for Test {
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
    type PopulationProvider = ();
    type JointVoteResultCallback = ();
    type InternalVoteResultCallback = crate::InternalVoteExecutor<Test>;
    type InternalVoteProvider = TestInternalVoteProvider;
    type MaxSnapshotVoters = ConstU32<1989>;
    type MaxProposalDataLen = ConstU32<2048>;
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
    type LegislateVoteResultCallback = ();
    type CitizenVoteResultCallback = ();
}

impl internalvote::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = TestInstitutionRoleProvider;
    type WeightInfo = ();
}

pub struct TestInstitutionRoleProvider;

impl voteengine::InstitutionRoleProvider<AccountId32> for TestInstitutionRoleProvider {
    fn is_active_assignment(cid_number: &[u8], who: &AccountId32, role_code: &[u8]) -> bool {
        <crate::Pallet<Test> as entitybase::InstitutionRoleQuery<AccountId32>>::is_active_assignment(
            cid_number, who, role_code,
        )
    }

    fn active_persons_for_role(cid_number: &[u8], role_code: &[u8]) -> Vec<Vec<u8>> {
        crate::Pallet::<Test>::snapshot_role_persons(cid_number, role_code)
    }
}

pub fn grant_close_role(cid_number: &pallet::CidNumberOf<Test>) -> crate::RoleCodeOf {
    let role_code: crate::RoleCodeOf = b"TEST_CLOSE_ROLE".to_vec().try_into().expect("role fits");
    pallet::InstitutionRoles::<Test>::insert(
        cid_number,
        &role_code,
        entitybase::InstitutionRole {
            cid_number: cid_number.clone(),
            role_code: role_code.clone(),
            role_name: account_name("关闭账户岗位".as_bytes()),
            term_required: false,
            role_status: entitybase::InstitutionRoleStatus::Active,
            seats: 2,
        },
    );
    let assignments = [admin(1), admin(2)]
        .into_iter()
        .map(|account_id| entitybase::InstitutionAssignment {
            cid_number: cid_number.clone(),
            person_cid: fixture_person(&account_id, "CTZN"),
            role_code: role_code.clone(),
            term_start: 0,
            term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
            assignment_source_ref: BoundedVec::default(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        })
        .collect::<Vec<_>>();
    Pallet::<Test>::put_role_assignments(
        cid_number,
        &role_code,
        crate::roles::RoleAssignmentsOf::<Test>::try_from(assignments).expect("assignments fit"),
    );
    let permissions = [
        entitybase::business_action::ACTION_INSTITUTION_CLOSE,
        entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE,
    ]
    .into_iter()
    .flat_map(|action| {
        let role_code = &role_code;
        [
            entitybase::RolePermissionOperation::Propose,
            entitybase::RolePermissionOperation::Vote,
        ]
        .into_iter()
        .map(move |operation| entitybase::RoleBusinessPermission {
            role_subject: entitybase::RoleSubject {
                cid_number: cid_number.clone(),
                role_code: role_code.clone(),
            },
            business_action_id: entitybase::BusinessActionId {
                module_tag: crate::MODULE_TAG
                    .to_vec()
                    .try_into()
                    .expect("module tag fits"),
                action_code: action,
            },
            operation,
        })
    })
    .collect::<Vec<_>>();
    pallet::InstitutionRolePermissions::<Test>::insert(
        cid_number,
        &role_code,
        BoundedVec::try_from(permissions).expect("permissions fit"),
    );
    role_code
}

/// 岗位生命周期单测只验证 entity 约束，允许测试 CID 持有提交的业务动作权限。 / The single test of the position lifecycle only verifies the entity constraint, and allows the test CID to hold the submitted business action authority.
pub struct TestInstitutionCapabilityPolicy;
impl entitybase::InstitutionCapabilityPolicy for TestInstitutionCapabilityPolicy {
    fn allows(
        _cid_number: &[u8],
        _business_action_id: &entitybase::BusinessActionId<alloc::vec::Vec<u8>>,
        _operation: entitybase::RolePermissionOperation,
    ) -> bool {
        true
    }
}

thread_local! {
    /// 测试相位开关;默认 Genesis(false),每个测试经 new_test_ext 复位。 / Test phase switch; default Genesis(false), each test is reset by new_test_ext.
    static IS_OPERATION: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };

}

/// 可切换的相位 mock:Genesis(默认)放行、Operation 强制 LR 岗四要素完整。 / Switchable phase mock: Genesis (default) release, Operation forced LR post four elements are complete.
pub struct TestChainPhase;
impl entitybase::ChainPhaseCheck for TestChainPhase {
    fn is_operation() -> bool {
        IS_OPERATION.with(|cell| cell.get())
    }
}

pub fn set_operation_phase(is_operation: bool) {
    IS_OPERATION.with(|cell| cell.set(is_operation));
}

/// 通过真实 Pallet 执行观察生产登记回调。 / Observe the production registration callback through real pallet execution.
pub struct RecordAccountRegistration;
impl frame_support::traits::OnNewAccount<AccountId32> for RecordAccountRegistration {
    fn on_new_account(account: &AccountId32) {
        sp_io::storage::set(
            &codec::Encode::encode(&(b"evm-receive-registration", account)),
            &[1],
        );
    }
}
impl frame_support::traits::Get<frame_support::weights::Weight> for RecordAccountRegistration {
    fn get() -> frame_support::weights::Weight {
        frame_support::weights::Weight::zero()
    }
}

pub struct TestSelfRegistration;
impl crate::self_registration::Identity<CidNumberOf<Test>, AccountNameOf<Test>>
    for TestSelfRegistration
{
    fn city_registry_exists(cid: &[u8]) -> bool {
        sp_io::storage::exists(&[b"self-registration-test-city:", cid].concat())
    }

    fn eligible_name(
        representative: &entitybase::LegalRepresentative<AccountNameOf<Test>, CidNumberOf<Test>>,
    ) -> bool {
        matches!(
            (representative.family_name.as_slice(), representative.given_name.as_slice()),
            (b"Family", b"Given") | (b"benchmark", b"citizen")
        )
    }
}

impl pallet::Config for Test {
    type OnAccountRegistered = RecordAccountRegistration;
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type InternalVoteEngine = internalvote::Pallet<Test>;
    type ChainPhase = TestChainPhase;
    type SiblingInstitutionQuery = ();
    type InstitutionCapabilityPolicy = TestInstitutionCapabilityPolicy;
    type AccountValidator = TestAccountValidator;
    type ReservedAccountChecker = TestReservedAccountChecker;
    type ProtectedSourceChecker = TestProtectedSourceChecker;
    type InstitutionAsset = TestInstitutionAsset;
    type InstitutionQuery = TestInstitutionQuery;
    type OnchainFeeCharger = TestOnchainFeeCharger;
    type RegistryAuthority = TestRegistryAuthority;
    type SelfRegistrationIdentity = TestSelfRegistration;
    type MaxRoleEntries = ConstU32<10>;
    type MaxCidNumberLength = ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>;
    type MaxAccountNameLength = ConstU32<128>;
    type MaxInstitutionAccounts = ConstU32<8>;
    type WeightInfo = ();
}

pub fn admin(index: u8) -> AccountId32 {
    let mut bytes = [0u8; 32];
    bytes[0] = 2;
    bytes[1] = index;
    bytes[2] = 0xAB;
    AccountId32::new(bytes)
}

pub fn registrar() -> AccountId32 {
    admin(0)
}

/// 注册局无私钥机构账户；管理员只签名，机构创建本金从此账户支出。 / The registrar's institution account has no private key; the administrator only signs, while this account pays the initial institution-creation funds.
pub fn registry_funding_account() -> AccountId32 {
    AccountId32::new([0x32; 32])
}

pub fn beneficiary_account_id() -> AccountId32 {
    AccountId32::new([99u8; 32])
}

pub fn generated_cid(tag: &str, institution: &str) -> pallet::CidNumberOf<Test> {
    let number = genesis::cid::generator::generate_cid_number(
        genesis::cid::generator::GenerateCidNumberInput {
            public_key: tag,
            p1: "0",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution,
        },
    )
    .expect("CID 夹具必须符合真实生成规则");
    number.into_bytes().try_into().expect("CID 长度必须受界")
}

pub fn account_name(value: &[u8]) -> pallet::AccountNameOf<Test> {
    value.to_vec().try_into().expect("账户名必须受界")
}

// 测试余额仅在登记后设置，不进入机构交易载荷。 / Seed test balances only after registration.
pub fn initial_accounts(items: &[(&[u8], Balance)]) -> Vec<(pallet::AccountNameOf<Test>, Balance)> {
    items
        .iter()
        .map(|(name, amount)| (account_name(name), *amount))
        .collect()
}

pub fn create_institution(
    cid_number: pallet::CidNumberOf<Test>,
    institution_code: InstitutionCode,
    accounts: Vec<(pallet::AccountNameOf<Test>, Balance)>,
) -> sp_runtime::DispatchResult {
    accounts::register(&cid_number)?;
    assert_eq!(
        pallet::Institutions::<Test>::get(&cid_number)
            .unwrap()
            .institution_code,
        institution_code
    );
    // 后续任免和治理场景需要空缺的法代席位。 / Appointment and governance scenarios start with a vacant seat.
    PrivateEntity::appoint_representative(
        &cid_number,
        entitybase::InstitutionLegalRepresentativeChange::Clear,
        [1; 32],
    )?;
    pallet::InstitutionGovernanceThresholds::<Test>::insert(&cid_number, 2);
    grant_close_role(&cid_number);

    use entitybase::accounts::AccountRegistry;
    for (name, amount) in accounts {
        if !pallet::InstitutionAccounts::<Test>::contains_key(&cid_number, &name) {
            let (id, _) = PrivateEntity::derive_institution_account(&cid_number, &name)?;
            PrivateEntity::record_account(&cid_number, name.clone(), &id, System::block_number());
        }
        if amount > 0 {
            let _ = Balances::deposit_creating(&account_of(&cid_number, &name), amount);
        }
    }
    Ok(())
}

pub fn account_of(cid_number: &pallet::CidNumberOf<Test>, name: &[u8]) -> AccountId32 {
    PrivateEntity::derive_institution_account(cid_number.as_slice(), name)
        .expect("机构账户必须可派生")
        .0
}

pub fn new_test_ext() -> sp_io::TestExternalities {
    PEOPLE.with(|people| people.borrow_mut().clear());
    set_operation_phase(false); // 每个测试默认 Genesis 期。 / Each test defaults the Genesis period.
    let mut storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("测试存储必须构建成功");
    pallet_balances::GenesisConfig::<Test> {
        balances: alloc::vec![
            (registry_funding_account(), 1_000_000),
            (beneficiary_account_id(), 100)
        ],
        dev_accounts: None,
    }
    .assimilate_storage(&mut storage)
    .expect("测试余额必须写入创世");
    let mut ext: sp_io::TestExternalities = storage.into();
    ext.execute_with(|| {
        System::set_block_number(1);
        pallet::InstitutionNameIndex::<Test>::put(entitybase::institution_name::IndexProgress {
            cursor: None,
            ready: true,
        });
    });
    ext
}

mod appointments;
mod configuration;
mod registration;
mod roles;

mod accounts;

thread_local! {
    static PEOPLE: core::cell::RefCell<std::collections::BTreeMap<voteengine::CidNumber, AccountId32>> =
        const { core::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

fn fixture_person(wallet: &AccountId32, kind: &str) -> voteengine::CidNumber {
    use voteengine::CitizenIdentityReader as _;
    if let Some(person_cid) = TestCitizenIdentityReader::person_cid(wallet) {
        return person_cid;
    }
    let person_cid = generated_cid(&alloc::format!("fixture-person-{wallet:?}"), kind);
    bind_test_wallet(&person_cid, wallet.clone());
    person_cid
}

fn submit_registration_names(
    cid: &pallet::CidNumberOf<Test>, names: [pallet::AccountNameOf<Test>; 6],
) -> sp_runtime::DispatchResult {
    use frame_support::traits::UnixTime;
    use voteengine::CitizenIdentityReader;
    let source = pallet::InstitutionRegistrarByCid::<Test>::get(cid).unwrap();
    let rep = pallet::Institutions::<Test>::get(cid).unwrap().legal_representative.unwrap();
    let signer = TestCitizenIdentityReader::person_account(&rep.person_cid).unwrap();
    let change = crate::RegistrationChange {
        registrar: source.clone(),
        area: PrivateEntity::registration_area(cid).unwrap(),
        names: Some(names),
        trade: None,
        signer_binding: <TestRegistryAuthority as entitybase::RegistryAuthority<_>>::wallet_binding_state(&signer).unwrap(),
        signer,
        role: b"LR".to_vec().try_into().unwrap(),
        expected: PrivateEntity::registration_change_state(cid).unwrap(),
        expires_at: TestTimeProvider::now().as_secs() + 60,
    };
    let signature = change.authorization(&System::block_hash(0), cid, &source).to_vec().try_into().unwrap();
    PrivateEntity::update_institution(
        RuntimeOrigin::signed(registrar()), cid.clone(), source,
        b"REGISTRY-ROLE".to_vec().try_into().unwrap(), change, signature,
    )
}

fn bind_test_wallet(person_cid: &voteengine::CidNumber, wallet: AccountId32) {
    PEOPLE.with(|people| {
        let mut people = people.borrow_mut();
        people.retain(|_, bound| *bound != wallet);
        people.insert(person_cid.clone(), wallet);
    });
}

fn governance_assignment(account_id: AccountId32) -> entitybase::InstitutionAssignmentTarget {
    entitybase::InstitutionAssignmentTarget {
        person_cid: fixture_person(&account_id, "CTZN").to_vec(),
        term_start: 0,
        term_end: 0,
        assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
        assignment_source_ref: b"proposal-result".to_vec(),
        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
    }
}

// 原生政策回归：真实建案、原阈值投票、回调执行和失败终态。 / Native policy regression testing: real case construction, original threshold voting, callback execution and failure final state.
fn policy_fixture(tag: &str) -> (pallet::CidNumberOf<Test>, crate::RoleCodeOf) {
    let cid = generated_cid(tag, "SFLP");
    assert_ok!(create_institution(
        cid.clone(),
        code_bytes("SFLP"),
        initial_accounts(&[
            (crate::RESERVED_NAME_MAIN, 0),
            (crate::RESERVED_NAME_PAY, 0)
        ])
    ));
    for (existing, mut permissions) in pallet::InstitutionRolePermissions::<Test>::iter_prefix(&cid)
    {
        permissions.retain(|permission| {
            permission.business_action_id.module_tag.as_slice() != crate::MODULE_TAG
                || permission.business_action_id.action_code
                    != entitybase::business_action::ACTION_INSTITUTION_CLOSE
        });
        pallet::InstitutionRolePermissions::<Test>::insert(&cid, existing, permissions);
    }
    let nonce = pallet::InstitutionRoleNonce::<Test>::get(&cid);
    let raw = entitybase::generate_dynamic_role_code(crate::MODULE_TAG, &cid, nonce, 900);
    let role: crate::RoleCodeOf = raw.clone().try_into().unwrap();
    assert_ok!(PrivateEntity::apply_institution_governance_result(
        entitybase::InstitutionGovernanceResult {
            institution_code: code_bytes("SFLP"),
            cid_number: cid.to_vec(),
            proposal_id: 900,
            role_mutations: vec![entitybase::InstitutionRoleMutation::Create {
                role_name: b"Native treasury".to_vec(),
                term_required: false,
                seats: 5,
                permissions: policy_permissions(false),
                assignments: (0..3).map(|n| policy_assignment(admin(n))).collect(),
            }],
            assignment_changes: vec![],
            legal_representative_change: None,
            result_source_ref: b"proposal-900".to_vec(),
        }
    ));
    (cid, role)
}

fn policy_assignment(wallet: AccountId32) -> entitybase::InstitutionAssignmentTarget {
    entitybase::InstitutionAssignmentTarget {
        person_cid: fixture_person(&wallet, "CTZN").to_vec(),
        term_start: 0,
        term_end: 0,
        assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
        assignment_source_ref: b"policy-result".to_vec(),
        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
    }
}

fn policy_permissions(propose_governance: bool) -> Vec<entitybase::RolePermissionSpec> {
    let mut permissions = [
        entitybase::RolePermissionOperation::Propose,
        entitybase::RolePermissionOperation::Vote,
    ]
    .into_iter()
    .map(|operation| entitybase::RolePermissionSpec {
        business_action_id: entitybase::BusinessActionId {
            module_tag: crate::MODULE_TAG.to_vec(),
            action_code: entitybase::business_action::ACTION_INSTITUTION_CLOSE,
        },
        operation,
    })
    .collect::<Vec<_>>();
    if propose_governance {
        permissions.push(entitybase::RolePermissionSpec {
            business_action_id: entitybase::BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec(),
                action_code: 3,
            },
            operation: entitybase::RolePermissionOperation::Propose,
        });
    }
    permissions
}

fn policy_action(role: &crate::RoleCodeOf) -> entitybase::InstitutionPolicyAction {
    entitybase::InstitutionPolicyAction {
        permission_changes: vec![entitybase::RolePermissionChange {
            role_code: role.to_vec(),
            permissions: policy_permissions(true),
        }],
        threshold: None,
    }
}

fn configuration_signers(cid: &pallet::CidNumberOf<Test>) {
    use entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
    let legal = fixture_person(&admin(1), "CTZN");

    assert_ok!(PrivateEntity::appoint_representative(
        cid,
        entitybase::InstitutionLegalRepresentativeChange::Set {
            family_name: b"Li".to_vec(),
            given_name: b"Ming".to_vec(),
            person_cid: legal.to_vec(),
        },
        [1; 32]
    ));
    let role = crate::RoleCodeOf::try_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec()).unwrap();
    let rows: crate::roles::RoleAssignmentsOf<Test> = [
        legal,
        fixture_person(&admin(2), "CTZN"),
        fixture_person(&admin(3), "CTZN"),
        fixture_person(&admin(4), "CTZN"),
    ]
    .into_iter()
    .map(|person_cid| InstitutionAssignment {
        cid_number: cid.clone(),
        person_cid,
        role_code: role.clone(),
        term_start: 0,
        term_end: 0,
        assignment_status: InstitutionAssignmentStatus::Active,
        assignment_source: InstitutionAssignmentSource::NominationAppointment,
        assignment_source_ref: vec![1].try_into().unwrap(),
    })
    .collect::<Vec<_>>()
    .try_into()
    .unwrap();
    Pallet::<Test>::put_role_assignments(cid, role, rows);
}

fn configuration_request(
    cid: &pallet::CidNumberOf<Test>,
    policy: entitybase::InstitutionPolicyAction,
) -> entitybase::institution_governance::ConfigurationRequest {
    use entitybase::institution_governance::{ConfigurationRequest, InstitutionConfiguration};
    ConfigurationRequest {
        change: InstitutionConfiguration {
            role_mutations: vec![],
            assignment_changes: vec![],
            policy: Some(policy),
        },
        expected: PrivateEntity::configuration_state(cid).unwrap().hash,
        expires_at: u64::MAX,
    }
}

fn configuration_proof(
    cid: &pallet::CidNumberOf<Test>,
    request: &entitybase::institution_governance::ConfigurationRequest,
    index: u8,
    role: &[u8],
) -> entitybase::institution_governance::RoleApproval<AccountId32> {
    use entitybase::institution_governance::{
        configuration_message, ConfigurationSigner, RoleApproval,
    };
    let signer = admin(index);
    let occupant = ConfigurationSigner {
        role: role.to_vec(),
        person: fixture_person(&signer, "CTZN").to_vec(),
    };
    let digest = configuration_message(&System::block_hash(0), cid, request, &occupant);
    let signature = { digest.to_vec() };
    RoleApproval {
        role: role.to_vec(),
        signer,
        signature,
    }
}

fn configure_policy(
    cid: &pallet::CidNumberOf<Test>,
    policy: entitybase::InstitutionPolicyAction,
) -> sp_runtime::DispatchResult {
    let request = configuration_request(cid, policy);
    let approvals = vec![
        configuration_proof(cid, &request, 1, b"LR"),
        configuration_proof(
            cid,
            &request,
            1,
            entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR,
        ),
        configuration_proof(
            cid,
            &request,
            2,
            entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR,
        ),
    ];
    PrivateEntity::configure_institution(
        RuntimeOrigin::signed(admin(1)),
        cid.clone(),
        b"LR".to_vec().try_into().unwrap(),
        request,
        approvals,
    )
}

// 人员索引与任职原记录必须在同一事务保持一致。
#[test]
fn person_assignment_index_updates_replaces_and_rolls_back() {
    new_test_ext().execute_with(|| {
        let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        let role: crate::roles::RoleCodeOf = b"SYSTEM_ADMINISTRATOR".to_vec().try_into().unwrap();
        let person = fixture_person(&admin(1), "CTZN");
        let second = fixture_person(&admin(2), "CTZN");
        let make = |person_cid| entitybase::InstitutionAssignment {
            cid_number: cid.clone(), person_cid, role_code: role.clone(), term_start: 0, term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::Registry,
            assignment_source_ref: BoundedVec::default(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        };
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![make(person.clone())].try_into().unwrap();
        Pallet::<Test>::put_role_assignments(&cid, &role, rows);
        assert!(pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let failed: Result<(), ()> = Pallet::<Test>::change_role_assignments(&cid, &role, |rows| { rows.clear(); Err(()) });
        assert!(failed.is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![make(second.clone())].try_into().unwrap();
        Pallet::<Test>::put_role_assignments(&cid, &role, rows);
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        assert!(pallet::PersonAssignments::<Test>::contains_key(&second, (&cid, &role)));
        let mut revoked = make(second.clone());
        revoked.assignment_status = entitybase::InstitutionAssignmentStatus::Ended;
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![revoked].try_into().unwrap();
        Pallet::<Test>::put_role_assignments(&cid, &role, rows);
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&second, (&cid, &role)));
        Pallet::<Test>::remove_role_assignments(&cid, &role);
        assert!(!pallet::InstitutionRoleAssignments::<Test>::contains_key(&cid, &role));
    });
}

#[test]
fn person_assignment_index_backfill_is_bounded_and_idempotent() {
    new_test_ext().execute_with(|| {
        let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        let role: crate::roles::RoleCodeOf = b"SYSTEM_ADMINISTRATOR".to_vec().try_into().unwrap();
        let person = fixture_person(&admin(1), "CTZN");
        let row = entitybase::InstitutionAssignment {
            cid_number: cid.clone(), person_cid: person.clone(), role_code: role.clone(), term_start: 0, term_end: 0,
            assignment_source: entitybase::InstitutionAssignmentSource::Registry,
            assignment_source_ref: BoundedVec::default(),
            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
        };
        // 旧最终状态有任职而没有反向索引，回填不得改写该原始值。
        let rows: crate::roles::RoleAssignmentsOf<Test> = vec![row].try_into().unwrap();
        pallet::InstitutionRoleAssignments::<Test>::insert(&cid, &role, &rows);
        pallet::AssignmentIndexReady::<Test>::kill();
        Pallet::<Test>::start_assignment_index();
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::zero());
        assert!(!pallet::AssignmentIndexReady::<Test>::get());
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::MAX);
        assert!(pallet::AssignmentIndexReady::<Test>::get());
        assert!(pallet::AssignmentIndexCursor::<Test>::get().is_empty());
        assert!(pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, &role)));
        assert_eq!(pallet::InstitutionRoleAssignments::<Test>::get(&cid, &role), rows);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        Pallet::<Test>::start_assignment_index();
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::MAX);
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}

// 只验证存储编码合同的非敏感字节向量，不用于身份注册或签名。
#[test]
fn person_assignment_storage_key_golden() {
    let person: pallet::CidNumberOf<Test> = b"ZS001-CTZN0-000000001-2026".to_vec().try_into().unwrap();
    let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
    let role: crate::roles::RoleCodeOf = b"SYSTEM_ADMINISTRATOR".to_vec().try_into().unwrap();
    let actual = pallet::PersonAssignments::<Test>::hashed_key_for(&person, (&cid, &role));
    assert_eq!(actual.iter().map(|byte| format!("{byte:02x}")).collect::<String>(), "8c2af005d5ef53afe0f670ec471ad47b89e7c41184909a9ef4dc92957c6185102b754b8d1f31a9835ee7a8bb195dc639685a533030312d43545a4e302d3030303030303030312d32303236cb04aec159e439248c2a3438c164e4a0685a533030312d46524730372d3234393437343530332d323032365053595354454d5f41444d494e4953545241544f52");
}

#[test]
fn person_assignment_index_resumes_with_concurrent_membership_changes() {
    new_test_ext().execute_with(|| {
        let cid: pallet::CidNumberOf<Test> = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
        let person = fixture_person(&admin(1), "CTZN");
        let second = fixture_person(&admin(2), "CTZN");
        for i in 0..20 {
            let role: crate::roles::RoleCodeOf = format!("INDEX_ROLE_{i}").into_bytes().try_into().unwrap();
            let row = entitybase::InstitutionAssignment {
                cid_number: cid.clone(), person_cid: person.clone(), role_code: role.clone(), term_start: 0, term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::Registry,
                assignment_source_ref: BoundedVec::default(),
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            };
            let rows: crate::roles::RoleAssignmentsOf<Test> = vec![row].try_into().unwrap();
            pallet::InstitutionRoleAssignments::<Test>::insert(&cid, &role, rows);
        }
        pallet::AssignmentIndexReady::<Test>::kill();
        Pallet::<Test>::start_assignment_index();
        let budget = frame_support::weights::Weight::from_parts(1_000_000_000, 65_536);
        let used = Pallet::<Test>::backfill_assignment_index(budget);
        assert!(used.all_lte(budget));
        let first: Vec<_> = pallet::PersonAssignments::<Test>::iter_prefix(&person).collect();
        assert!(!first.is_empty() && first.len() < 20);
        assert!(!pallet::AssignmentIndexReady::<Test>::get());
        let ((_, role), ()) = &first[0];
        // 已经越过的记录发生正常成员替换，回填恢复不得把旧人员重新加入。
        Pallet::<Test>::change_role_assignments(&cid, role, |rows| -> Result<(), ()> {
            rows[0].person_cid = second.clone(); Ok(())
        }).unwrap();
        Pallet::<Test>::backfill_assignment_index(frame_support::weights::Weight::MAX);
        assert!(pallet::AssignmentIndexReady::<Test>::get());
        assert_eq!(pallet::PersonAssignments::<Test>::iter_prefix(&person).count(), 19);
        assert!(pallet::PersonAssignments::<Test>::contains_key(&second, (&cid, role)));
        assert!(!pallet::PersonAssignments::<Test>::contains_key(&person, (&cid, role)));
    });
}
