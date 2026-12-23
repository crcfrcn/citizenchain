//! 总负债必须包含待结算应付和提现冻结。
use crate::ledger::tests::*;
#[test]
fn offbank_total_is_keyed_by_cid() {
    let floor = offbank::solvency::MIN_CAPITAL;
    assert!(!offbank::solvency::solvent(99, 100));
    assert!(offbank::solvency::solvent(100, 100));
    assert!(offbank::solvency::solvent(floor + 99, 100));
    assert!(!offbank::solvency::can_withdraw(floor + 100, 100, 1));
    assert!(offbank::solvency::can_withdraw(floor + 101, 100, 1));
    let a = offbank::OffbankTotalDeposits::<runtime::Runtime>::hashed_key_for(offbank(b"GZ018"));
    let b = offbank::OffbankTotalDeposits::<runtime::Runtime>::hashed_key_for(offbank(b"GZ001"));
    assert_ne!(a, b);
    assert_eq!(
        &a[..32],
        &frame_support::storage::storage_prefix(b"Offbank", b"OffbankTotalDeposits")
    );
}
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn snapshot_does_not_lose_frozen_or_pending_amounts() {
    isolated(|_, l| {
        assert_eq!(l.total(head(0)).unwrap(), 0);
        deposit(l, 100);
        l.reserve_item(head(1), &user(), sp_core::H256::zero(), item(20))
            .unwrap();
        l.freeze(head(1), &user(), Some(50), &proof(5, 1), &[3; 32])
            .unwrap();
        assert_eq!(l.balance(head(1), &user()).unwrap().available, 23);
        assert_eq!(l.total(head(1)).unwrap(), 100);
        assert!(l.total(head(0)).is_err());
    })
}
