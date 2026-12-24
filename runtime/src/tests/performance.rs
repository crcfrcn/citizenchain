//! 验证权重和资源预算。 / Verify weights and resource budgets.

use super::*;

#[test]
#[ignore = "第5步固定性能环境并交付CITIZENCHAIN_PERF_TRANSFER_NS阈值后执行"]
fn native_transfer_dispatch_meets_declared_budget_and_preserves_balances() {
    let budget = std::env::var("CITIZENCHAIN_PERF_TRANSFER_NS")
        .expect("必须显式提供性能阈值")
        .parse::<u128>()
        .expect("阈值必须是纳秒整数");
    assert!(budget > 0);
    new_test_ext().execute_with(|| {
        let from = AccountId::new([37; 32]);
        let to = AccountId::new([38; 32]);
        let _ = Balances::make_free_balance_be(&from, 1_000_000);
        let _ = Balances::make_free_balance_be(&to, 1_000_000);
        let issuance = Balances::total_issuance();
        let remark =
            onchain::pallet::TransferRemarkOf::<Runtime>::try_from(b"performance".to_vec())
                .unwrap();
        let count = 1_000u128;
        let started = std::time::Instant::now();
        for _ in 0..count {
            assert_ok!(Onchain::transfer_with_remark(
                RuntimeOrigin::signed(from.clone()),
                to.clone(),
                1,
                remark.clone()
            ));
        }
        let average = started.elapsed().as_nanos() / count;
        assert_eq!(Balances::free_balance(from), 889_000);
        assert_eq!(Balances::free_balance(to), 1_001_000);
        let burnt = System::events()
            .iter()
            .filter_map(|e| match e.event {
                RuntimeEvent::Onchain(onchain::pallet::Event::FeeShareBurnt { amount, .. }) => {
                    Some(amount)
                }
                _ => None,
            })
            .sum::<u128>();
        assert_eq!(Balances::total_issuance(), issuance - burnt);
        eprintln!("原生Runtime直接派发：{count}次，平均{average}ns，上限{budget}ns");
        assert!(average <= budget, "原生转账派发超过已声明性能预算");
    });
}

/// 实际整链默认配置的内存初始化成本；不写冻结链规格、不创建磁盘链数据。 / The memory initialization cost of the actual default configuration of the whole chain; do not write freeze chain specifications and do not create disk chain data.
#[test]
#[ignore = "第5步固定环境并提供CITIZENCHAIN_PERF_GENESIS_NS阈值后执行"]
fn full_genesis_initialization_meets_budget_and_preserves_fixed_catalog() {
    let budget = std::env::var("CITIZENCHAIN_PERF_GENESIS_NS")
        .expect("必须交付性能阈值")
        .parse::<u128>()
        .expect("阈值必须为纳秒整数");
    assert!(budget > 0);
    let start = std::time::Instant::now();
    let storage = RuntimeGenesisConfig::default()
        .build_storage()
        .expect("完整默认配置可初始化");
    let elapsed = start.elapsed().as_nanos();
    sp_io::TestExternalities::new(storage).execute_with(|| {
        assert_eq!(
            publicentity::Institutions::<Runtime>::iter().count(),
            EXPECTED_PUBLIC_INSTITUTIONS
        );
        assert_eq!(Genesis::phase(), ::genesis::chain::ChainPhase::Genesis);
    });
    eprintln!("完整内存初始化：{elapsed}ns，上限{budget}ns");
    assert!(elapsed <= budget, "完整内存初始化超过声明预算");
}

/// 不替代上面的预算门禁：只交付原始实测，预算未提供时绝不伪称性能通过。 / Do not replace the above budget access control: only deliver the original actual measurement, and never falsely claim that the performance is passed when the budget is not provided.
#[test]
#[ignore = "显式执行原生内存实测；没有预算时仅报告，不判定预算通过"]
fn report_native_measurements_without_invented_budget() {
    let mut transfer = Vec::new();
    let mut genesis_times = Vec::new();
    for sample in 0..3 {
        let started = std::time::Instant::now();
        let storage = RuntimeGenesisConfig::default()
            .build_storage()
            .expect("完整创世可初始化");
        let genesis_ns = started.elapsed().as_nanos();
        sp_io::TestExternalities::new(storage).execute_with(|| {
            assert_eq!(
                publicentity::Institutions::<Runtime>::iter().count(),
                EXPECTED_PUBLIC_INSTITUTIONS
            );
            assert_eq!(Genesis::phase(), ::genesis::chain::ChainPhase::Genesis);
        });
        genesis_times.push(genesis_ns);
        new_test_ext().execute_with(|| {
            let from = AccountId::new([37;32]); let to = AccountId::new([38;32]);
            let _ = Balances::make_free_balance_be(&from, 1_000_000);
            let _ = Balances::make_free_balance_be(&to, 1_000_000);
            let issuance = Balances::total_issuance();
            let remark = onchain::pallet::TransferRemarkOf::<Runtime>::try_from(b"performance".to_vec()).unwrap();
            let started = std::time::Instant::now();
            for _ in 0..1000 { assert_ok!(Onchain::transfer_with_remark(RuntimeOrigin::signed(from.clone()),to.clone(),1,remark.clone())); }
            let average = started.elapsed().as_nanos()/1000;
            assert_eq!(Balances::free_balance(from),889_000); assert_eq!(Balances::free_balance(to),1_001_000); let burnt=System::events().iter().filter_map(|e|match e.event {RuntimeEvent::Onchain(onchain::pallet::Event::FeeShareBurnt {amount,..})=>Some(amount),_=>None}).sum::<u128>();
            assert_eq!(Balances::total_issuance(),issuance-burnt);
            transfer.push(average);
            eprintln!("MEASUREMENT_ONLY sample={sample} transfer_avg_ns={average} genesis_build_ns={genesis_ns} debug_assertions={}",cfg!(debug_assertions));
        });
    }
    transfer.sort_unstable();
    genesis_times.sort_unstable();
    eprintln!("MEASUREMENT_SUMMARY transfer_ns={transfer:?} genesis_ns={genesis_times:?} budget_gate=NOT_EVALUATED");
}







#[test]
fn policy_execution_and_maximum_creation_weights_fit_existing_runtime_budgets() {
    let budget = RuntimeBlockWeights::get().max_block;
    for weight in [
        <publicentity::InternalVoteExecutor<Runtime> as voteengine::InternalVoteResultCallback>::execution_weight(),
        <privateentity::InternalVoteExecutor<Runtime> as voteengine::InternalVoteResultCallback>::execution_weight(),
    ] {assert!(weight.all_lte(VotingMaintenanceBudget::get()));}
    let state=<publicentity::weights::SubstrateWeight<Runtime> as publicentity::weights::WeightInfo>::policy_state(64,256,1989,400);
    let creation=<publicentity::weights::SubstrateWeight<Runtime> as publicentity::weights::WeightInfo>::institution_governance()
        .saturating_add(frame_support::weights::Weight::from_parts(state.ref_time()*3,state.proof_size()));
    assert!(creation.all_lte(budget));
    let normal = RuntimeBlockWeights::get()
        .get(frame_support::dispatch::DispatchClass::Normal)
        .max_total
        .unwrap();
    assert!(creation.all_lte(normal));
}

#[test]
fn direct_institution_registration_weights_cover_benchmarks_and_fit_normal_dispatch() {
    use frame_support::{dispatch::GetDispatchInfo, weights::Weight};

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../gold/registration.json"))
            .expect("valid registration benchmark fixture");
    let number = |value: &serde_json::Value, field: &str| {
        value[field].as_u64().expect("numeric benchmark field")
    };
    let db = <Runtime as frame_system::Config>::DbWeight::get();
    let blocks = crate::configs::RuntimeBlockWeights::get();
    for (pallet, action) in [
        ("publicentity", "register_public_institution"),
        ("privateentity", "register_private_institution"),
    ] {
        let call = super::metadata::call_for(action);
        let dispatch = call.get_dispatch_info();
        let bounds = &fixture[pallet]["charged"];
        let guard = &fixture["registration_guard_surcharge"][pallet];
        let expected =
            Weight::from_parts(number(bounds, "ref_time_ps"), number(bounds, "proof_bytes"))
                .saturating_add(db.reads_writes(number(bounds, "reads"), number(bounds, "writes")))
                .saturating_add(Weight::from_parts(
                    number(guard, "ref_time_ps"),
                    number(guard, "proof_bytes"),
                ))
                .saturating_add(db.reads_writes(number(guard, "reads"), number(guard, "writes")));

        let profiles = fixture[pallet]["profiles"]
            .as_array()
            .expect("benchmark profiles");
        assert_eq!(
            profiles.len(),
            3,
            "FRG, CREG and branch profiles for {pallet}"
        );
        for sample in profiles {
            assert!(number(bounds, "ref_time_ps") >= number(sample, "ref_time_ps"));
            assert!(number(bounds, "proof_bytes") >= number(sample, "estimated_proof_bytes"));
            assert!(number(bounds, "reads") >= number(sample, "reads"));
            assert!(number(bounds, "writes") >= number(sample, "writes"));
        }
        let initial_work = match &call {
            RuntimeCall::PublicEntity(publicentity::Call::register_institution {registration, ..}) => registration.initial.work(),
            RuntimeCall::PrivateEntity(privateentity::Call::register_institution {registration, ..}) => registration.initial.work(),
            _ => unreachable!(),
        };
        let index = &fixture["assignment_index_surcharge"];
        let index_weight = Weight::from_parts(number(index, "ref_time_ps_per_work"), number(index, "proof_bytes_per_work"))
            .saturating_mul(initial_work)
            .saturating_add(db.reads_writes(number(index, "reads_per_work").saturating_mul(initial_work), number(index, "writes_per_work").saturating_mul(initial_work)));
        assert_eq!(dispatch.call_weight, expected
            .saturating_add(Weight::from_parts(1_000_000_000, 85_000).saturating_mul(initial_work))
            .saturating_add(index_weight), "{action}");
        assert!(
            dispatch.total_weight().all_lte(
                blocks
                    .get(dispatch.class)
                    .max_extrinsic
                    .expect("normal limit")
            ),
            "{action} must fit the normal dispatch class"
        );
    }
}

#[cfg(all(test, feature = "runtime-benchmarks"))]
fn benchmark_orgout_signed_call(seed: &[u8; 32], call: RuntimeCall) -> crate::UncheckedExtrinsic {
    use codec::{DecodeAll, Encode};
    use sp_runtime::traits::TransactionExtension;
    let checks: crate::TxExtension = (
        frame_system::AuthorizeCall::<Runtime>::new(),
        frame_system::CheckNonZeroSender::<Runtime>::new(),
        crate::CheckNonStakeSender,
        frame_system::CheckSpecVersion::<Runtime>::new(),
        frame_system::CheckTxVersion::<Runtime>::new(),
        frame_system::CheckGenesis::<Runtime>::new(),
        frame_system::CheckEra::<Runtime>::from(sp_runtime::generic::Era::Immortal),
        frame_system::CheckNonce::<Runtime>::from(0),
        frame_system::CheckWeight::<Runtime>::new(),
        pallet_transaction_payment::ChargeTransactionPayment::<Runtime>::from(0),
        frame_metadata_hash_extension::CheckMetadataHash::<Runtime>::new(false),
        (
            Default::default(),
            frame_system::WeightReclaim::<Runtime>::new(),
        ),
    );
    let implicit =
        <crate::TxExtension as TransactionExtension<RuntimeCall>>::implicit(&checks).unwrap();
    let review = (&call, &checks, implicit).encode();
    let bytes =
        crate::extrinsic::sign_transaction(seed, &review, false, &checks.encode(), &call.encode()).unwrap();
    crate::UncheckedExtrinsic::decode_all(&mut bytes.as_slice()).unwrap()
}

#[cfg(all(test, feature = "runtime-benchmarks"))]
#[test]
fn citizenpay_full_roster_signed_request_fits_normal_extrinsic_budget() {
    use citizenpay::AccountPolicy;
    use codec::Encode;
    use frame_support::dispatch::{DispatchClass, GetDispatchInfo};
    // 初始化系统区块哈希，供交易扩展验证签名。 / Seed system block hashes for signed extensions.
    let storage = frame_system::GenesisConfig::<Runtime>::default()
        .build_storage()
        .unwrap();
    sp_io::TestExternalities::new(storage).execute_with(|| {
        let (_, actor, payout) = RuntimeCitizenPayAccounts::benchmark_orgout();
        let tx = benchmark_orgout_signed_call(
            &[0x4a; 32],
            RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_orgout { actor, payout }),
        );
        let budget = RuntimeBlockWeights::get();
        let cap = budget.get(DispatchClass::Normal).max_extrinsic.unwrap();
        assert!(tx
            .get_dispatch_info()
            .total_weight()
            .saturating_add_proof_size(tx.encoded_size() as u64)
            .all_lte(cap));
        assert!(crate::Executive::validate_transaction(
            sp_runtime::transaction_validity::TransactionSource::External,
            tx,
            System::block_hash(System::block_number()),
        )
        .is_ok());
    });
}
