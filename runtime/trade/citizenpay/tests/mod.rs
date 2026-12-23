//! 公民付的隔离 Runtime、账本及账户权限夹具。
use crate as citizenpay;
use crate::{AccountPolicy, InstitutionActor, RecipientSubject};
use frame_support::{
    construct_runtime, derive_impl,
    traits::{ConstU128, ConstU32, Currency, ExistenceRequirement, Time},
    weights::Weight,
};
use genesis::core_const::{calculate_onchain_fee, OnchainFeeCharger};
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
    static WALLETS: Cell<[u64; 3]> = const { Cell::new([1, 6, 7]) };
    static PAYEE: Cell<bool> = const { Cell::new(true) };
    // 20、21 两个钱包属于同一管理员。名单与钱包独立变化。
    static ADMINS: Cell<&'static [u8]> = const { Cell::new(b"ABCDE") };
    static FEE_FAILS: Cell<bool> = const { Cell::new(false) };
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
                RecipientSubject::Person(cid) => {
                    *account == 5 && (cid.as_slice() == b"person" || *cid == payer_cid())
                }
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
    fn person_cid(wallet: &u64) -> Option<crate::RecipientCid> {
        if WALLETS.with(Cell::get).contains(wallet) {
            return Some(payer_cid());
        }
        Some(member(match *wallet {
            20 | 21 => b'A',
            22 => b'B',
            23 => b'C',
            24 => b'D',
            25 => b'E',
            _ => return None,
        }))
    }

    fn person_wallets(cid: &crate::RecipientCid) -> Option<[u64; 3]> {
        (*cid == payer_cid()).then(|| WALLETS.with(Cell::get))
    }

    fn verify_payout_signature(wallet: &u64, message: &[u8; 32], signature: &[u8]) -> bool {
        test_payout_signature(*wallet, message).as_slice() == signature
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_payer() -> (crate::RecipientCid, u64) {
        (payer_cid(), 1)
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_recipient() -> (RecipientSubject, u64) {
        (RecipientSubject::Person(payer_cid()), 5)
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_approvals(_: &crate::RecipientCid, message: &[u8; 32]) -> [(u64, Vec<u8>); 2] {
        [6, 7].map(|wallet| (wallet, test_payout_signature(wallet, message).to_vec()))
    }

    fn account_administrator_roster(
        cid: &crate::RecipientCid,
    ) -> Vec<(crate::RecipientCid, [u8; 32])> {
        if cid.as_slice() != b"org" { return Vec::new(); }
        ADMINS.with(|members| members.get().iter().map(|&id| (member(id), [id; 32])).collect())
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_orgout() -> (Vec<u64>, crate::OrgPayoutActor, crate::OrgPayout<u64>) {
        let (actor, payout) = org_payout();
        drop(Balances::make_free_balance_be(&2, 10_000));
        (vec![20, 22, 23, 24, 25], actor, payout)
    }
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
            if FEE_FAILS.with(Cell::get) {
                return Err(DispatchError::Other("fixture fee distribution failed"));
            }
        }
        Ok(fee)
    }
}
impl crate::Config for Test {
    type Currency = Balances;
    type Clock = Clock;
    type AccountPolicy = Access;
    type FeeCharger = Fees;
    type WeightInfo = crate::weights::SubstrateWeight<Test>;
    type MaxPayoutApprovals = ConstU32<16>;
    type MaxPayoutSignatureLength = ConstU32<64>;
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
        WALLETS.with(|wallets| wallets.set([1, 6, 7]));
        ADMINS.with(|members| members.set(b"ABCDE"));
        FEE_FAILS.with(|fails| fails.set(false));
        System::set_block_number(1);
        drop(Balances::make_free_balance_be(&1, 10_000));
        drop(Balances::make_free_balance_be(&3, 10_000));
    });
    ext
}
fn payout_ext() -> sp_io::TestExternalities {
    let mut ext = test_ext();
    ext.execute_with(|| {
        drop(Balances::make_free_balance_be(&2, 10_000));
        drop(Balances::make_free_balance_be(&5, 10_000));
    });
    ext
}

fn org_payout() -> (crate::OrgPayoutActor, crate::OrgPayout<u64>) {
    let actor = crate::OrgPayoutActor {
        cid: b"org".to_vec().try_into().unwrap(),
        role: entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR
            .to_vec()
            .try_into()
            .unwrap(),
    };
    let payout = crate::OrgPayout {
        source_account_id: 2,
        recipient_account_id: 8,
        amount: 500,
        max_fee: 10,
        valid_until_ms: Clock::now() + 1,
    };
    (actor, payout)
}

fn institution() -> RecipientSubject {
    RecipientSubject::Institution(b"org".to_vec().try_into().unwrap())
}

fn person() -> RecipientSubject {
    RecipientSubject::Person(b"person".to_vec().try_into().unwrap())
}

fn payer_cid() -> crate::RecipientCid {
    b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap()
}

fn member(label: u8) -> crate::RecipientCid {
    vec![label].try_into().unwrap()
}

// 夹具将签名者与摘要绑定，真实验签由 Runtime 的账户验签适配器执行。
fn test_payout_signature(wallet: u64, message: &[u8; 32]) -> [u8; 32] {
    use codec::Encode;
    sp_io::hashing::blake2_256(&(wallet, message).encode())
}

mod cases;
