//! 装配清算测试Runtime、银行账户及签名和存款夹具。

#![cfg(test)]

use crate as offbank;
use crate::{pallet::*, Approval, Item, Recipient};
use frame_support::{
    assert_noop, assert_ok, construct_runtime, derive_impl, parameter_types,
    traits::{ConstU32, Currency},
};
use sp_core::{sr25519, Pair, H256};
use sp_io::TestExternalities;
use sp_runtime::{AccountId32, BuildStorage};

type Block = frame_system::mocking::MockBlock<Test>;

construct_runtime!(
    pub enum Test {
        System: frame_system,
        Balances: pallet_balances,
        OffbankTx: offbank,
    }
);

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = sp_runtime::traits::IdentityLookup<AccountId32>;
    type AccountData = pallet_balances::AccountData<u128>;
}

parameter_types! {
    pub const ExistentialDeposit: u128 = 1;
}

#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type Balance = u128;
    type AccountStore = System;
    type ExistentialDeposit = ExistentialDeposit;
}

// ─── 清算行 fixture ───────────────────────────────────────────────────────

const OFFBANK_MAIN_BYTES: [u8; 32] = [0xAA; 32];
const OFFBANK_PAY_BYTES: [u8; 32] = [0xAB; 32];
const OFFBANK_ADMIN_SEED: [u8; 32] = [0xAC; 32];
const OFFBANK_RESERVE_BYTES: [u8; 32] = [0xAD; 32];
const OFFBANK_CID: &[u8] = b"GD001-SFGF5-000000001-2026";

// 第二家清算行(跨行结算 fixture):独立 CID(省码 AH≠GD)+ 独立主/费/清算账户。
const OFFBANK2_MAIN_BYTES: [u8; 32] = [0x2A; 32];
const OFFBANK2_PAY_BYTES: [u8; 32] = [0x2B; 32];
const OFFBANK2_OFFBANK_BYTES: [u8; 32] = [0x2D; 32];
const OFFBANK2_CID: &[u8] = b"AH001-SFGF5-000000002-2026";

fn offbank_main() -> AccountId32 {
    AccountId32::new(OFFBANK_MAIN_BYTES)
}
fn offbank_pay() -> AccountId32 {
    AccountId32::new(OFFBANK_PAY_BYTES)
}
/// 清算账户:L2 存款准备金池,充值/提现/结算/偿付的资金落点。
fn offbank_reserve() -> AccountId32 {
    AccountId32::new(OFFBANK_RESERVE_BYTES)
}
fn offbank_admin_pair() -> sr25519::Pair {
    sr25519::Pair::from_seed(&OFFBANK_ADMIN_SEED)
}
fn offbank_admin() -> AccountId32 {
    AccountId32::new(offbank_admin_pair().public().0)
}
fn offbank2_admin_pair() -> sr25519::Pair {
    sr25519::Pair::from_seed(&[28;32])
}
fn offbank_cid() -> crate::InstitutionCidNumber {
    OFFBANK_CID.to_vec().try_into().expect("测试 CID 长度合法")
}
/// 第二家清算行的主/费/清算账户与 CID(跨行结算用)。
fn offbank2_main() -> AccountId32 {
    AccountId32::new(OFFBANK2_MAIN_BYTES)
}
fn offbank2_pay() -> AccountId32 {
    AccountId32::new(OFFBANK2_PAY_BYTES)
}
fn offbank2_offbank() -> AccountId32 {
    AccountId32::new(OFFBANK2_OFFBANK_BYTES)
}
fn offbank2_cid() -> crate::InstitutionCidNumber {
    OFFBANK2_CID.to_vec().try_into().expect("测试 CID 长度合法")
}

fn offbank_role_code() -> crate::ActorRoleCode {
    b"OFFBANK_OPERATOR"
        .to_vec()
        .try_into()
        .expect("测试岗位码长度合法")
}

thread_local! {
    static PROPERTY_CID: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
}
const PROPERTY_ACCOUNT: [u8; 32] = [0xef; 32];

/// Mock `CidAccountQuery`:把 `OFFBANK_MAIN_BYTES` 注册为 K1=S 的主账户， / Mock `CidAccountQuery`: Register `OFFBANK_MAIN_BYTES` as the main account of K1=S,
/// 本行只登记主账户及清算账户。保留未登记的公民付地址用于检查误扣、误收。
/// `offbank_admin()` 是 `OFFBANK_CID` 的管理员。未注册的 CID / 地址走负路径拒绝。 / `offbank_admin()` is the administrator of `OFFBANK_CID`. Unregistered CID/address rejects the negative path.
pub struct MockCid;

fn registration_proofs(payload: &[u8]) -> Vec<crate::RoleApproval<AccountId32>> {
    [offbank_admin(), AccountId32::new([23; 32])]
        .into_iter()
        .enumerate()
        .map(|(i, signer)| {
            let seat = crate::ConfigurationSigner {
                role: offbank_role_code().to_vec(),
                person: vec![i as u8],
            };
            let message = crate::batch_item::approval_message(payload, &seat);
            crate::RoleApproval {
                role: seat.role,
                signer,
                signature: crate::batch_item::management_digest(&message).to_vec(),
            }
        })
        .collect()
}

impl crate::offbank_check::CidAccountQuery<AccountId32> for MockCid {
    fn person_cid(_: &AccountId32) -> Option<crate::InstitutionCidNumber> {
        Some(b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap())
    }
    // 隔离夹具验证登记原文及两个不同的签署席位。门槛算法由 manage 自有测试覆盖。
    fn management_approved(cid: &[u8], who: &AccountId32, role: &[u8], expected: [u8;32],
        expires_at: u64, payload: &[u8], approvals: &[crate::RoleApproval<AccountId32>]) -> bool {
        cid == OFFBANK_CID && who == &offbank_admin() && role == offbank_role_code().as_slice()
            && expected == [1;32] && expires_at > 1 && approvals.len() == 2
            && approvals.iter().zip(registration_proofs(payload)).all(|(a,b)| *a == b)
    }

    fn accept_pay_account(subject: &Recipient, account: &AccountId32) -> bool {
        matches!(subject,Recipient::Institution(cid) if cid==&offbank2_cid() && account==&offbank2_pay())
            || matches!(subject,Recipient::Person(cid) if cid.as_slice()==b"CN220-CTZN2-198805200-2026" && account==&AccountId32::new([33;32]))
    }
    fn account_info(addr: &AccountId32) -> Option<(sp_std::vec::Vec<u8>, sp_std::vec::Vec<u8>)> {
        let bytes: &[u8; 32] = addr.as_ref();
        if *bytes == PROPERTY_ACCOUNT {
            return PROPERTY_CID.with(|cid| {
                cid.borrow()
                    .clone()
                    .map(|cid| (cid, crate::offbank_check::ACCOUNT_NAME_MAIN.to_vec()))
            });
        }
        if *bytes == OFFBANK_MAIN_BYTES {
            Some((OFFBANK_CID.to_vec(), "主账户".as_bytes().to_vec()))
        } else if *bytes == OFFBANK_RESERVE_BYTES {
            Some((OFFBANK_CID.to_vec(), "清算账户".as_bytes().to_vec()))
        } else if *bytes == OFFBANK2_MAIN_BYTES {
            Some((OFFBANK2_CID.to_vec(), "主账户".as_bytes().to_vec()))
        } else if *bytes == OFFBANK2_PAY_BYTES {
            Some((OFFBANK2_CID.to_vec(), "公民付账户".as_bytes().to_vec()))
        } else if *bytes == OFFBANK2_OFFBANK_BYTES {
            Some((OFFBANK2_CID.to_vec(), "清算账户".as_bytes().to_vec()))
        } else {
            None
        }
    }

    fn find_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId32> {
        let (main, pay, offbank) = if cid_number == OFFBANK_CID {
            (OFFBANK_MAIN_BYTES, OFFBANK_PAY_BYTES, OFFBANK_RESERVE_BYTES)
        } else if cid_number == OFFBANK2_CID {
            (OFFBANK2_MAIN_BYTES, OFFBANK2_PAY_BYTES, OFFBANK2_OFFBANK_BYTES)
        } else {
            return None;
        };
        if account_name == "主账户".as_bytes() {
            Some(AccountId32::new(main))
        } else if cid_number == OFFBANK2_CID && account_name == "公民付账户".as_bytes() {
            Some(AccountId32::new(pay))
        } else if account_name == "清算账户".as_bytes() {
            Some(AccountId32::new(offbank))
        } else {
            None
        }
    }

    fn account_exists(addr: &AccountId32) -> bool {
        let bytes: &[u8; 32] = addr.as_ref();
        if *bytes == PROPERTY_ACCOUNT {
            return PROPERTY_CID.with(|cid| cid.borrow().is_some());
        }
        *bytes == OFFBANK_MAIN_BYTES
            || *bytes == OFFBANK_RESERVE_BYTES
            || *bytes == OFFBANK2_MAIN_BYTES
            || *bytes == OFFBANK2_PAY_BYTES
            || *bytes == OFFBANK2_OFFBANK_BYTES
    }

    fn is_institution_role_authorized(
        cid_number: &[u8],
        role_code: &[u8],
        who: &AccountId32,
        _action_code: u32,
    ) -> bool {
        role_code == offbank_role_code().as_slice()
            && ((cid_number == OFFBANK_CID && who == &offbank_admin())
                || (cid_number == OFFBANK2_CID && who == &AccountId32::from(offbank2_admin_pair().public())))
    }

    /// 测试 mock:OFFBANK_MAIN / OFFBANK2_MAIN 满足资格白名单,负路径单测自行覆盖。 / Test mock: OFFBANK_MAIN / OFFBANK2_MAIN meets the qualification white list, and the negative path single test covers itself.
    fn is_offbank_eligible(addr: &AccountId32) -> bool {
        let bytes: &[u8; 32] = addr.as_ref();
        *bytes == OFFBANK_MAIN_BYTES || *bytes == OFFBANK2_MAIN_BYTES
    }

    /// 测试 mock:OFFBANK_MAIN
    fn is_registered_offbank_node(offbank: &AccountId32) -> bool {
        let bytes: &[u8; 32] = offbank.as_ref();
        *bytes == OFFBANK_MAIN_BYTES || *bytes == OFFBANK2_MAIN_BYTES
    }
}

/// 复用链上整分报价，从传入的清算账户实际扣款，允许注入扣费失败验证整批回滚。
pub struct MockOnchainFeeCharger;
thread_local! {
    static CHARGES: std::cell::RefCell<Vec<(AccountId32,u128,u128)>> = const { std::cell::RefCell::new(Vec::new()) };
    static FAIL_CHARGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
impl genesis::core_const::OnchainFeeCharger<AccountId32, u128> for MockOnchainFeeCharger {
    fn charge(
        payer_account_id: &AccountId32,
        transaction_amount: u128,
        has_remark: bool,
    ) -> Result<u128, sp_runtime::DispatchError> {
        let fee = genesis::core_const::calculate_transfer_fee(transaction_amount, has_remark);
        // 记录实际付款人、计费基数及实扣额。正式分账由 Runtime 统一处理。
        if FAIL_CHARGE.get() { return Err(sp_runtime::DispatchError::Other("合成扣款失败")); }
        let _imbalance = <Balances as Currency<AccountId32>>::withdraw(
            payer_account_id,
            fee,
            frame_support::traits::WithdrawReasons::FEE,
            frame_support::traits::ExistenceRequirement::KeepAlive,
        )?;
        CHARGES.with_borrow_mut(|v| v.push((payer_account_id.clone(), transaction_amount, fee)));
        Ok(fee)
    }
}

impl offbank::OperatorVerifier for Test {
    fn verify(account: &AccountId32, digest: &[u8; 32], proof: &[u8]) -> bool {
        sr25519::Signature::try_from(proof).is_ok_and(|sig|
            sr25519::Pair::verify(&sig, digest, &sr25519::Public::from_raw(account.clone().into())))
    }
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_proof(digest: &[u8;32]) -> (AccountId32, offbank::OperatorProof) {
        (offbank_admin(),offbank_admin_pair().sign(digest).0.to_vec().try_into().unwrap())
    }
}

pub struct TestClock;
impl frame_support::traits::Time for TestClock {
    type Moment = u64;
    fn now() -> u64 { 1_800_000_000_000 }
}

impl offbank::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type Clock = TestClock;
    type MaxBatchSize = ConstU32<256>;
    type MaxBatchSignatureLength = ConstU32<{ crate::MAX_OPERATOR_PROOF }>;
    type OperatorVerifier = Test;
    type InstitutionAsset = (); // fail-open,测试白名单放行 / Fail-open, test whitelist release
    type CidAccountQuery = MockCid;
    type OnchainFeeCharger = MockOnchainFeeCharger;
    type WeightInfo = ();
}

// ─── 公共 setup ─────────────────────────────────────────────────────────── / ─── Public setup ────────────────────────────────────────────────

pub(crate) fn new_test_ext() -> TestExternalities {
    let mut t: TestExternalities = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .unwrap()
        .into();
    CHARGES.with_borrow_mut(Vec::clear);
    FAIL_CHARGE.set(false);
    t.execute_with(|| {
        // L2 资金池在清算账户;主账户仅身份锚,给少量余额即可。
        Balances::make_free_balance_be(&offbank_reserve(), 10_000_000_000u128);
        Balances::make_free_balance_be(&offbank_main(), 1_000_000u128);
        Balances::make_free_balance_be(&offbank_pay(), 1_000_000u128);
        // 第二家清算行(跨行结算 fixture)。
        Balances::make_free_balance_be(&offbank2_offbank(), 10_000_000_000u128);
        Balances::make_free_balance_be(&offbank2_main(), 1_000_000u128);
        Balances::make_free_balance_be(&offbank2_pay(), 1_000_000u128);
        Balances::make_free_balance_be(&offbank_admin(), 3 * crate::solvency::MIN_CAPITAL);
        System::set_block_number(1);
    });
    t
}

mod cases;
