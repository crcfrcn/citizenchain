//! 投票状态保存、恢复及性能回归。 / Voter persistence, recovery, and performance regression.

// 验证投票状态最新快照覆盖、恢复及损坏拒绝。 / Verify the latest snapshot of the voting status to overwrite, restore and damage rejection.

use super::*;
use sp_keyring::Ed25519Keyring;
use substrate_test_runtime_client::{
    runtime::Block, DefaultTestClientBuilderExt, TestClientBuilder, TestClientBuilderExt,
};

#[test]
fn voter_state_roundtrip_overwrites_latest_snapshot_and_rejects_corruption() {
    let client = TestClientBuilder::new().build();
    let authorities =
        crate::authorities::AuthoritySet::genesis(vec![(Ed25519Keyring::Alice.public().into(), 1)])
            .unwrap();
    let live = VoterSetState::<Block>::live(0, &authorities, (Default::default(), 0));
    write_voter_set_state(&client, &live).unwrap();
    let restored = load_decode::<_, VoterSetState<Block>>(&client, SET_STATE_KEY)
        .unwrap()
        .unwrap();
    assert_eq!(restored.encode(), live.encode());
    let paused = VoterSetState::Paused {
        completed_rounds: live.completed_rounds(),
    };
    write_voter_set_state(&client, &paused).unwrap();
    let restored = load_decode::<_, VoterSetState<Block>>(&client, SET_STATE_KEY)
        .unwrap()
        .unwrap();
    assert_eq!(restored.encode(), paused.encode());
    client
        .insert_aux(&[(SET_STATE_KEY, [255u8].as_slice())], &[])
        .unwrap();
    assert!(load_decode::<_, VoterSetState<Block>>(&client, SET_STATE_KEY).is_err());
}

mod performance {
    use super::super::*;
    // 测量GRANDPA投票快照恢复的固定工作量预算。 / Measure the fixed workload budget for the recovery of GRANDPA voting snapshots.


    use sp_keyring::Ed25519Keyring;
    use substrate_test_runtime_client::{
        runtime::Block, DefaultTestClientBuilderExt, TestClientBuilder, TestClientBuilderExt,
    };

    #[test]
    #[ignore = "第5步固定机器显式voter快照恢复预算"]
    fn voter_snapshot_restore_fixed_workload_budget() {
        let budget: u128 = std::env::var("CITIZENCHAIN_GRANDPA_PERF_MS")
            .expect("缺少voter恢复预算")
            .parse()
            .expect("预算必须是正整数毫秒");
        assert!(budget > 0);
        let client = TestClientBuilder::new().build();
        let authorities =
            crate::authorities::AuthoritySet::genesis(vec![(Ed25519Keyring::Alice.public().into(), 1)])
                .unwrap();
        let state = VoterSetState::<Block>::live(0, &authorities, (Default::default(), 0));
        write_voter_set_state(&client, &state).unwrap();
        let start = std::time::Instant::now();
        for _ in 0..10_000 {
            std::hint::black_box(
                load_decode::<_, VoterSetState<Block>>(&client, SET_STATE_KEY)
                    .unwrap()
                    .unwrap(),
            );
        }
        assert!(
            start.elapsed().as_millis() <= budget,
            "voter快照恢复固定工作量超过预算"
        );
    }
}
