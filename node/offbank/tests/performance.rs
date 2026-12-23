//! 测量清算存款写入和快照的固定工作量预算。

use super::*;

#[test]
#[ignore = "第5步固定机器显式账本预算"]
fn ledger_deposit_and_snapshot_fixed_workload_budget() {
    let budget: u128 = std::env::var("CITIZENCHAIN_LEDGER_PERF_MS")
        .expect("缺少账本性能预算")
        .parse()
        .expect("性能预算必须为正整数毫秒");
    assert!(budget > 0);
    // 每批一千笔最终充值，共十万笔；建库时间不计入业务预算。
    tests::isolated(|_, ledger| {
        tests::deposit(ledger, 0);
        let start = std::time::Instant::now();
        for n in 0..100u32 {
            let events: Vec<_> = (1..=1000u64)
                .map(|i| Event::Deposited {
                    offbank_cid: ledger.offbank.clone(),
                    user: tests::user(),
                    amount: 1,
                    deposit_id: n as u64 * 1000 + i,
                })
                .collect();
            ledger
                .finalize(tests::head(n + 2), tests::head(n + 1).hash, &events)
                .unwrap();
        }
        assert_eq!(ledger.total(tests::head(101)).unwrap(), 100_000);
        assert_eq!(
            ledger
                .balance(tests::head(101), &tests::user())
                .unwrap()
                .available,
            100_000
        );
        println!(
            "十万笔隔离充值和负债核对耗时 {} ms",
            start.elapsed().as_millis()
        );
        assert!(
            start.elapsed().as_millis() <= budget,
            "固定账本工作量超过显式预算"
        );
    })
}
