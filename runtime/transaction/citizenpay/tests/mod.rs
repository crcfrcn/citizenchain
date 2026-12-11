//! 公民付的隔离 Runtime、账本及账户权限夹具。
use crate as citizenpay;
use crate::{AccountPolicy, InstitutionActor, RecipientSubject};
use frame_support::{
    construct_runtime, derive_impl,
    traits::{ConstU128, ConstU32, Currency, ExistenceRequirement, Get, Time},
    weights::Weight,
};
use primitives::fee_policy::{calculate_onchain_fee, OnchainFeeCharger};
use sp_runtime::{BuildStorage, DispatchError};
use std::cell::Cell;

construct_runtime!(
    pub enum Test {
        System: frame_system,
        Balances: pallet_balances,
        CitizenPay: citizenpay,
    }
);

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = frame_system::mocking::MockBlock<Test>;
    type AccountData = pallet_balances::AccountData<u128>;
}
#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type Balance = u128;
    type AccountStore = System;
    type ExistentialDeposit = ConstU128<1>;
}
thread_local! {
    static NOW: Cell<u64> = const { Cell::new(1_706_659_200_000) };
    static READY: Cell<bool> = const { Cell::new(true) };
    static MAIN: Cell<u64> = const { Cell::new(1) };
    static PAYEE: Cell<bool> = const { Cell::new(true) };
}
pub struct Clock;
impl Time for Clock {
    type Moment = u64;
    fn now() -> u64 {
        NOW.with(Cell::get)
    }
}
pub struct Access;
impl AccountPolicy<u64> for Access {
    fn ready() -> bool {
        READY.with(Cell::get)
    }
    fn eligible_recipient(subject: &RecipientSubject, account: &u64) -> bool {
        PAYEE.with(Cell::get)
            && match subject {
                RecipientSubject::Institution(cid) => *account == 2 && cid.as_slice() == b"org",
                RecipientSubject::Person(cid) => *account == 5 && cid.as_slice() == b"person",
            }
    }
    fn can_manage(who: &u64, account: &u64, actor: Option<&InstitutionActor>) -> bool {
        match account {
            2 | 3 => {
                actor.is_some_and(|actor| {
                    actor.cid.as_slice() == b"org" && actor.role.as_slice() == b"pay"
                }) && *who == 9
            }
            _ => who == account && actor.is_none(),
        }
    }
    fn can_spend(account: &u64) -> bool {
        !matches!(account, 2 | 4)
    }
    fn person_cid(wallet: &u64) -> Option<crate::PayerCid> {
        (MAIN.with(Cell::get) == *wallet || *wallet == 6).then(cid)
    }

    fn person_account(payer: &crate::PayerCid) -> Option<u64> {
        (payer == &cid()).then(|| MAIN.with(Cell::get))
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_recipient() -> (RecipientSubject, u64) {
        (institution(), 2)
    }
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_recipient() -> (RecipientSubject, u64) {
        (person(), 5)
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_cid_payer() -> (crate::PayerCid, u64) { (cid(), MAIN.with(Cell::get)) }
}
pub struct Fees;
impl OnchainFeeCharger<u64, u128> for Fees {
    fn charge(payer: &u64, amount: u128, _: bool) -> Result<u128, DispatchError> {
        let fee = calculate_onchain_fee(amount);
        let fullnode = fee * 8 / 10;
        let reserve = (fee - fullnode) / 2;
        for (recipient, amount) in [
            (10, fullnode),
            (11, reserve),
            (12, fee - fullnode - reserve),
        ] {
            Balances::transfer(payer, &recipient, amount, ExistenceRequirement::KeepAlive)?;
        }
        Ok(fee)
    }
}
pub struct Budget;
impl Get<Weight> for Budget {
    fn get() -> Weight {
        Weight::from_parts(50_000_000_000, 2_000_000)
    }
}
impl crate::Config for Test {
    type Currency = Balances;
    type Clock = Clock;
    type AccountPolicy = Access;
    type FeeCharger = Fees;
    type WeightInfo = crate::weights::SubstrateWeight<Test>;
    type MaxWorkPerBlock = ConstU32<1>;
    type MaintenanceBudget = Budget;
}

pub(crate) fn test_ext() -> sp_io::TestExternalities {
    let mut ext: sp_io::TestExternalities = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .unwrap()
        .into();
    ext.execute_with(|| {
        NOW.with(|clock| clock.set(1_706_659_200_000));
        READY.with(|ready| ready.set(true));
        PAYEE.with(|payee| payee.set(true));
        MAIN.with(|main| main.set(1));
        System::set_block_number(1);
        drop(Balances::make_free_balance_be(&1, 10_000));
        drop(Balances::make_free_balance_be(&3, 10_000));
    });
    ext
}
fn institution() -> RecipientSubject {
    RecipientSubject::Institution(b"org".to_vec().try_into().unwrap())
}

fn person() -> RecipientSubject {
    RecipientSubject::Person(b"person".to_vec().try_into().unwrap())
}

fn cid() -> crate::PayerCid {
    b"payer".to_vec().try_into().unwrap()
}

mod cases;
