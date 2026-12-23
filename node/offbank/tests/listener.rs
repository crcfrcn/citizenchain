//! 最终块连续性、断档、并发和重放。
use crate::ledger::{tests::*, Event};

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn finalized_only_idempotent_and_atomic() {
    isolated(|_, l| {
        deposit(l, 100);
        let credit = |n| Event::Deposited {
            offbank_cid: l.offbank.clone(),
            user: user(),
            deposit_id: n,
            amount: 3,
        };
        assert!(l.finalize(head(3), head(1).hash, &[credit(2)]).is_err());
        assert!(l
            .finalize(head(2), head(1).hash, &[credit(2), credit(4)])
            .is_err());
        assert_eq!(l.total(head(1)).unwrap(), 100);
        let unrelated = Event::Deposited {
            offbank_cid: offbank(b"GZ001"),
            user: user(),
            deposit_id: 2,
            amount: 10,
        };
        l.finalize(head(2), head(1).hash, &[unrelated, credit(2)])
            .unwrap();
        l.finalize(head(2), head(1).hash, &[credit(2)]).unwrap();
        assert_eq!(l.total(head(2)).unwrap(), 103);
    })
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn hold_survives_timeout_until_final_expiry() {
    isolated(|_, l| {
        deposit(l, 100);
        l.freeze(head(1), &user(), Some(90), &proof(5, 1), &[1; 32])
            .unwrap();
        for n in 2..=5 {
            l.finalize(head(n), head(n - 1).hash, &[]).unwrap();
            assert_eq!(
                l.balance(head(n), &user()).unwrap().available,
                if n < 5 { 5 } else { 100 }
            );
        }
    })
}
