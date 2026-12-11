//! 装配清算测试Runtime、银行账户及签名和存款夹具。 / Assembly clearing test Runtime, bank account and signature and deposit fixtures.

#![cfg(test)]

use crate as offchain;
use crate::{
    batch_item::OffchainBatchItem, pallet::*, BankTotalDeposits, DepositBalance, L2FeeRateBp,
    L3PaymentNonce, LastClearingBatchSeq, UserBank,
};
use codec::Encode;
use frame_support::{
    assert_noop, assert_ok, construct_runtime, derive_impl, parameter_types,
    traits::{ConstU32, Currency},
    BoundedVec,
};
use sp_core::{sr25519, Pair, H256};
use sp_io::TestExternalities;
use sp_runtime::{AccountId32, BuildStorage};

type Block = frame_system::mocking::MockBlock<Test>;

construct_runtime!(
    pub enum Test {
        System: frame_system,
        Balances: pallet_balances,
        OffchainTx: offchain,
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

// ─── 清算行 fixture ─────────────────────────────────────────────────────── / ─── Clearing line fixture ──────────────────────────────────────────────

const BANK_MAIN_BYTES: [u8; 32] = [0xAA; 32];
const BANK_FEE_BYTES: [u8; 32] = [0xAB; 32];
const BANK_ADMIN_SEED: [u8; 32] = [0xAC; 32];
const BANK_CLEARING_BYTES: [u8; 32] = [0xAD; 32];
const BANK_CID: &[u8] = b"GD001-SCB05-000000001-2026";

// 第二家清算行(跨行结算 fixture):独立 CID(省码 AH≠GD)+ 独立主/费/清算账户。 / The second clearing bank (interbank settlement fixture): independent CID (provincial code AH≠GD) + independent owner/fee/clearing account.
const BANK2_MAIN_BYTES: [u8; 32] = [0x2A; 32];
const BANK2_FEE_BYTES: [u8; 32] = [0x2B; 32];
const BANK2_CLEARING_BYTES: [u8; 32] = [0x2D; 32];
const BANK2_CID: &[u8] = b"AH001-SCB05-000000002-2026";

fn bank_main() -> AccountId32 {
    AccountId32::new(BANK_MAIN_BYTES)
}
fn bank_fee() -> AccountId32 {
    AccountId32::new(BANK_FEE_BYTES)
}
/// 清算账户:L2 存款准备金池,充值/提现/结算/偿付的资金落点。 / Clearing account: L2 deposit reserve pool, top-up/withdrawal/settlement/repayment fund landing point.
fn bank_clearing() -> AccountId32 {
    AccountId32::new(BANK_CLEARING_BYTES)
}
fn bank_admin_pair() -> sr25519::Pair {
    sr25519::Pair::from_seed(&BANK_ADMIN_SEED)
}
fn bank_admin() -> AccountId32 {
    AccountId32::new(bank_admin_pair().public().0)
}
fn bank_cid() -> crate::InstitutionCidNumber {
    BANK_CID.to_vec().try_into().expect("测试 CID 长度合法")
}
/// 第二家清算行的主/费/清算账户与 CID(跨行结算用)。 / The owner/feit/clearing account and CID (for cross-bank settlement) of the second clearing bank.
fn bank2_main() -> AccountId32 {
    AccountId32::new(BANK2_MAIN_BYTES)
}
fn bank2_fee() -> AccountId32 {
    AccountId32::new(BANK2_FEE_BYTES)
}
fn bank2_clearing() -> AccountId32 {
    AccountId32::new(BANK2_CLEARING_BYTES)
}
fn bank2_cid() -> crate::InstitutionCidNumber {
    BANK2_CID.to_vec().try_into().expect("测试 CID 长度合法")
}

fn bank_role_code() -> crate::ActorRoleCode {
    b"CLEARING_OPERATOR"
        .to_vec()
        .try_into()
        .expect("测试岗位码长度合法")
}

thread_local! {
    static PROPERTY_CID: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
}
const PROPERTY_ACCOUNT: [u8; 32] = [0xef; 32];

/// Mock `CidAccountQuery`:把 `BANK_MAIN_BYTES` 注册为 K1=S 的主账户， / Mock `CidAccountQuery`: Register `BANK_MAIN_BYTES` as the main account of K1=S,
/// `BANK_FEE_BYTES` 注册为 K1=S 的公民付账户,`BANK_CLEARING_BYTES` 注册为清算账户; / `BANK_FEE_BYTES` is registered as a Citizen Pay account of K1=S, and `BANK_CLEARING_BYTES` is registered as a clearing account;
/// `bank_admin()` 是 `BANK_CID` 的管理员。未注册的 CID / 地址走负路径拒绝。 / `bank_admin()` is the administrator of `BANK_CID`. Unregistered CID/address rejects the negative path.
pub struct MockCid;

impl crate::bank_check::CidAccountQuery<AccountId32> for MockCid {
    fn account_info(addr: &AccountId32) -> Option<(sp_std::vec::Vec<u8>, sp_std::vec::Vec<u8>)> {
        let bytes: &[u8; 32] = addr.as_ref();
        if *bytes == PROPERTY_ACCOUNT {
            return PROPERTY_CID.with(|cid| {
                cid.borrow()
                    .clone()
                    .map(|cid| (cid, crate::bank_check::ACCOUNT_NAME_MAIN.to_vec()))
            });
        }
        if *bytes == BANK_MAIN_BYTES {
            Some((BANK_CID.to_vec(), "主账户".as_bytes().to_vec()))
        } else if *bytes == BANK_FEE_BYTES {
            Some((BANK_CID.to_vec(), "公民付账户".as_bytes().to_vec()))
        } else if *bytes == BANK_CLEARING_BYTES {
            Some((BANK_CID.to_vec(), "清算账户".as_bytes().to_vec()))
        } else if *bytes == BANK2_MAIN_BYTES {
            Some((BANK2_CID.to_vec(), "主账户".as_bytes().to_vec()))
        } else if *bytes == BANK2_FEE_BYTES {
            Some((BANK2_CID.to_vec(), "公民付账户".as_bytes().to_vec()))
        } else if *bytes == BANK2_CLEARING_BYTES {
            Some((BANK2_CID.to_vec(), "清算账户".as_bytes().to_vec()))
        } else {
            None
        }
    }

    fn find_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId32> {
        let (main, fee, clearing) = if cid_number == BANK_CID {
            (BANK_MAIN_BYTES, BANK_FEE_BYTES, BANK_CLEARING_BYTES)
        } else if cid_number == BANK2_CID {
            (BANK2_MAIN_BYTES, BANK2_FEE_BYTES, BANK2_CLEARING_BYTES)
        } else {
            return None;
        };
        if account_name == "主账户".as_bytes() {
            Some(AccountId32::new(main))
        } else if account_name == "公民付账户".as_bytes() {
            Some(AccountId32::new(fee))
        } else if account_name == "清算账户".as_bytes() {
            Some(AccountId32::new(clearing))
        } else {
            None
        }
    }

    fn account_exists(addr: &AccountId32) -> bool {
        let bytes: &[u8; 32] = addr.as_ref();
        if *bytes == PROPERTY_ACCOUNT {
            return PROPERTY_CID.with(|cid| cid.borrow().is_some());
        }
        *bytes == BANK_MAIN_BYTES
            || *bytes == BANK_FEE_BYTES
            || *bytes == BANK_CLEARING_BYTES
            || *bytes == BANK2_MAIN_BYTES
            || *bytes == BANK2_FEE_BYTES
            || *bytes == BANK2_CLEARING_BYTES
    }

    fn is_institution_role_authorized(
        cid_number: &[u8],
        role_code: &[u8],
        who: &AccountId32,
        _action_code: u32,
    ) -> bool {
        cid_number == BANK_CID && role_code == bank_role_code().as_slice() && who == &bank_admin()
    }

    /// 测试 mock:BANK_MAIN / BANK2_MAIN 满足资格白名单,负路径单测自行覆盖。 / Test mock: BANK_MAIN / BANK2_MAIN meets the qualification white list, and the negative path single test covers itself.
    fn is_clearing_bank_eligible(addr: &AccountId32) -> bool {
        let bytes: &[u8; 32] = addr.as_ref();
        *bytes == BANK_MAIN_BYTES || *bytes == BANK2_MAIN_BYTES
    }

    /// 测试 mock:BANK_MAIN / BANK2_MAIN 已声明清算行节点。 / Test mock:BANK_MAIN / BANK2_MAIN has declared the liquidation line node.
    fn is_registered_clearing_node(bank: &AccountId32) -> bool {
        let bytes: &[u8; 32] = bank.as_ref();
        *bytes == BANK_MAIN_BYTES || *bytes == BANK2_MAIN_BYTES
    }
}

/// 测试用链上费执行器:真取整(`calculate_onchain_fee`)+ 从公民付账户扣款; / Test on-chain fee actuator: real whole (`calculate_onchain_fee`) + deduct money from Citizen Pay account;
/// 把公民付账户 seed 成不足即可验证 fail-closed 整批回滚。 / If the Citizen Pay account seed is insufficient, you can verify the fail-closed whole batch of rollback.
pub struct MockOnchainFeeCharger;
impl primitives::fee_policy::OnchainFeeCharger<AccountId32, u128> for MockOnchainFeeCharger {
    fn charge(
        payer_account_id: &AccountId32,
        transaction_amount: u128,
        has_remark: bool,
    ) -> Result<u128, sp_runtime::DispatchError> {
        let fee = primitives::fee_policy::calculate_onchain_fee(transaction_amount)
            .saturating_add(if has_remark { primitives::fee_policy::FLAT_FEE } else { 0 });
        // 扣下的 NegativeImbalance 直接丢弃(等额销毁);真实分账由 runtime 的 / The deducted NegativeImbalance is directly discarded (eval destruction); the real account is divided by runtime
        // OnchainExecutionFeeCharger 走 80/10/10,测试桩只验证公民付账户被扣。 / OnchainExecutionFeeCharger goes 80/10/10, and the test pile only verifies that the Citizen Pay account is deducted.
        let _imbalance = <Balances as Currency<AccountId32>>::withdraw(
            payer_account_id,
            fee,
            frame_support::traits::WithdrawReasons::FEE,
            frame_support::traits::ExistenceRequirement::KeepAlive,
        )?;
        Ok(fee)
    }
}

impl offchain::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type MaxBatchSize = ConstU32<256>;
    type MaxBatchSignatureLength = ConstU32<128>;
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
    t.execute_with(|| {
        // L2 资金池在清算账户;主账户仅身份锚,给少量余额即可。 / L2 The fund pool is in the liquidation account; the main account is only an identity anchor, and a small amount of balance is enough.
        Balances::make_free_balance_be(&bank_clearing(), 10_000_000_000u128);
        Balances::make_free_balance_be(&bank_main(), 1_000_000u128);
        Balances::make_free_balance_be(&bank_fee(), 1_000_000u128);
        // 第二家清算行(跨行结算 fixture)。 / The second clearing bank (interbank settlement fixture).
        Balances::make_free_balance_be(&bank2_clearing(), 10_000_000_000u128);
        Balances::make_free_balance_be(&bank2_main(), 1_000_000u128);
        Balances::make_free_balance_be(&bank2_fee(), 1_000_000u128);
        System::set_block_number(1);
    });
    t
}

/// 从 sr25519 种子生成 `(AccountId32, Pair)`,并给该账户预置余额。 / Generate `(AccountId32, Pair)` from sr25519 seed and preset the balance for the account.
fn new_l3_user(seed: &[u8; 32], balance: u128) -> (AccountId32, sr25519::Pair) {
    let pair = sr25519::Pair::from_seed(seed);
    let acc = AccountId32::new(pair.public().0);
    Balances::make_free_balance_be(&acc, balance);
    (acc, pair)
}

mod cases;
