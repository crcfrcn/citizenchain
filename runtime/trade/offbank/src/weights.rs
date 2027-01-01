//! 定义清算业务各调用的非零保守权重预算。

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use core::marker::PhantomData;
use frame_support::{
    traits::Get,
    weights::{constants::RocksDbWeight, Weight},
};

/// 每个付款钱包都可能需要一次完整 ML-DSA 验签，并读取或更新各资金来源。
pub fn proof_weight<T: frame_system::Config>(proofs: &[crate::PaymentProof]) -> Weight {
    use codec::Encode;
    let db = T::DbWeight::get();
    proofs.iter().fold(Weight::zero(), |weight, proof| {
        weight.saturating_add(operator_signature(db))
            .saturating_add(db.reads_writes(8, 4))
            .saturating_add(Weight::from_parts(30_000_000, 10_000 + proof.encoded_size() as u64))
            .saturating_add(reserve_funds(db, (proof.debits.len() as u32).saturating_mul(3)))
    })
}

pub fn closing<T: frame_system::Config>(signatures: u32) -> Weight {
    let db = T::DbWeight::get();
    Weight::from_parts(100_000_000, 131_072)
        .saturating_add(db.reads_writes(26, 4))
        .saturating_add(operator_signature(db).saturating_mul(signatures.into()))
}

/// Weight functions for `offbank`.
pub trait WeightInfo {
	fn open() -> Weight;
	fn deposit() -> Weight;
	fn withdraw(debits: u32) -> Weight;
	fn close() -> Weight;
    fn revoke() -> Weight {
        Weight::from_parts(25_000_000, 8_192).saturating_add(RocksDbWeight::get().reads_writes(2,1))
    }
	fn settle(items: u32, debits: u32) -> Weight;
	fn fee_rate() -> Weight;
	fn max_fee() -> Weight;
	fn register_offbank(administrators: u64, approvals: u32) -> Weight;
	fn update_offbank(administrators: u64, approvals: u32) -> Weight;
	fn unregister_offbank(administrators: u64, approvals: u32) -> Weight;
}

// 分支最坏路径另计主账户和清算账户双向查询、两级机构、登记来源及上级关系。
// 按每次 16 次读、64 KiB 证明保守预留。开户含充值走两次，跨行结算逐项核验。
fn qualification(db: frame_support::weights::RuntimeDbWeight) -> Weight {
    db.reads(16).saturating_add(Weight::from_parts(0, 65_536))
}

// 按现有 ML-DSA 身份验签保守预留，另含阶段和公钥登记查询。待清算专项基准复核。
fn operator_signature(db: frame_support::weights::RuntimeDbWeight) -> Weight {
    Weight::from_parts(25_000_000_000, 8_000).saturating_add(db.reads(2))
}

pub fn reserve_funds(db: frame_support::weights::RuntimeDbWeight, rows: u32) -> Weight {
    db.reads_writes(2, 2)
        .saturating_add(Weight::from_parts(5_000_000, 8_192))
        .saturating_mul(u64::from(rows))
}

pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {

	fn open() -> Weight {
		Weight::from_parts(240_000_000, 0)
			.saturating_add(Weight::from_parts(0, 36_000))
			.saturating_add(T::DbWeight::get().reads(27))
			.saturating_add(T::DbWeight::get().writes(8))
			.saturating_add(qualification(T::DbWeight::get()).saturating_mul(2))
            .saturating_add(reserve_funds(T::DbWeight::get(), 1))
	}

	fn deposit() -> Weight {
		Weight::from_parts(75_000_000, 0)
			.saturating_add(Weight::from_parts(0, 37_000))
			.saturating_add(T::DbWeight::get().reads(33))
			.saturating_add(T::DbWeight::get().writes(5))
			.saturating_add(qualification(T::DbWeight::get()))
            .saturating_add(reserve_funds(T::DbWeight::get(), 1))
	}

	fn withdraw(debits: u32) -> Weight {
		Weight::from_parts(2_000_000_000, 0)
			.saturating_add(operator_signature(T::DbWeight::get()))
			.saturating_add(Weight::from_parts(0, 61_000))
			.saturating_add(T::DbWeight::get().reads(32))
			.saturating_add(T::DbWeight::get().writes(13))
			.saturating_add(qualification(T::DbWeight::get()))
            .saturating_add(reserve_funds(T::DbWeight::get(), debits))
	}

	fn close() -> Weight {
		Weight::from_parts(1_500_000_000, 0)
			.saturating_add(operator_signature(T::DbWeight::get()))
			.saturating_add(Weight::from_parts(0, 37_000))
			.saturating_add(T::DbWeight::get().reads(27))
			.saturating_add(T::DbWeight::get().writes(6))
			.saturating_add(qualification(T::DbWeight::get()))
	}

	/// 批次验签一次，按每项账户核验、负债更新和转账计重。
	fn settle(items: u32, debits: u32) -> Weight {
		Weight::from_parts(1_500_000_000, 0)
			.saturating_add(operator_signature(T::DbWeight::get()))
			.saturating_add(Weight::from_parts(0, 52_000))
			.saturating_add(T::DbWeight::get().reads(30))
			.saturating_add(T::DbWeight::get().writes(8))
			.saturating_add(
				Weight::from_parts(650_000_000, 0)
					.saturating_add(Weight::from_parts(0, 38_000))
					.saturating_add(T::DbWeight::get().reads(24))
					.saturating_add(T::DbWeight::get().writes(10))
					.saturating_mul(items.into()),
			)
			.saturating_add(qualification(T::DbWeight::get()).saturating_mul(1u64.saturating_add(items as u64)))
            .saturating_add(reserve_funds(T::DbWeight::get(), items.saturating_add(debits).saturating_add(crate::batch_item::MAX_DEBITS)))
	}

	/// 清算行管理员提案新费率,写入待生效提案。
	fn fee_rate() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(T::DbWeight::get().reads(7))
			.saturating_add(T::DbWeight::get().writes(8))
			.saturating_add(qualification(T::DbWeight::get()))
	}

	/// 设置全局费率上限。 / Set the global rate ceiling.
	fn max_fee() -> Weight {
		Weight::from_parts(20_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1_500))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}

	/// 清算行节点声明:CID 反查、管理员/资格/PeerId 唯一性校验与双索引写入。
	fn register_offbank(administrators: u64, approvals: u32) -> Weight {
        // 按系统联署已有名册和验签预算，另计资金转移及双索引。
        Weight::from_parts(95_000_000, 0)
            .saturating_add(Weight::from_parts(90_000_000, 9_000).saturating_mul(administrators))
            .saturating_add(Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals.into()))
			.saturating_add(Weight::from_parts(0, 9_000))
			.saturating_add(T::DbWeight::get().reads(50 + administrators.saturating_mul(4) + u64::from(approvals) * 4))
			.saturating_add(T::DbWeight::get().writes(7))
			.saturating_add(qualification(T::DbWeight::get()))
            .saturating_add(reserve_funds(T::DbWeight::get(), 1))
	}

	/// 更新清算行节点 RPC 端点。
	fn update_offbank(administrators: u64, approvals: u32) -> Weight {
		Weight::from_parts(55_000_000, 5_000)
            .saturating_add(Weight::from_parts(90_000_000, 9_000).saturating_mul(administrators))
            .saturating_add(Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals.into()))
			.saturating_add(T::DbWeight::get().reads(5 + administrators.saturating_mul(4) + u64::from(approvals) * 4))
			.saturating_add(T::DbWeight::get().writes(1))
	}

	/// 注销与全额转账同笔完成，按本机构联署名册及实际回执数量计重。
	fn unregister_offbank(administrators: u64, approvals: u32) -> Weight {
        // 复用登记的名册、逐席验签及划转预算，另计余额复验和清理。
        Self::register_offbank(administrators, approvals)
            .saturating_add(T::DbWeight::get().reads_writes(10, 8))
            .saturating_add(reserve_funds(T::DbWeight::get(), crate::batch_item::MAX_DEBITS))
    }
}

impl WeightInfo for () {
	fn open() -> Weight {
		Weight::from_parts(240_000_000, 0)
			.saturating_add(Weight::from_parts(0, 36_000))
			.saturating_add(RocksDbWeight::get().reads(27))
			.saturating_add(RocksDbWeight::get().writes(8))
			.saturating_add(qualification(RocksDbWeight::get()).saturating_mul(2))
            .saturating_add(reserve_funds(RocksDbWeight::get(), 1))
	}
	fn deposit() -> Weight {
		Weight::from_parts(75_000_000, 0)
			.saturating_add(Weight::from_parts(0, 37_000))
			.saturating_add(RocksDbWeight::get().reads(33))
			.saturating_add(RocksDbWeight::get().writes(5))
			.saturating_add(qualification(RocksDbWeight::get()))
            .saturating_add(reserve_funds(RocksDbWeight::get(), 1))
	}
	fn withdraw(debits: u32) -> Weight {
		Weight::from_parts(2_000_000_000, 0)
			.saturating_add(operator_signature(RocksDbWeight::get()))
			.saturating_add(Weight::from_parts(0, 61_000))
			.saturating_add(RocksDbWeight::get().reads(32))
			.saturating_add(RocksDbWeight::get().writes(13))
			.saturating_add(qualification(RocksDbWeight::get()))
            .saturating_add(reserve_funds(RocksDbWeight::get(), debits))
	}
	fn close() -> Weight {
		Weight::from_parts(1_500_000_000, 0)
			.saturating_add(operator_signature(RocksDbWeight::get()))
			.saturating_add(Weight::from_parts(0, 37_000))
			.saturating_add(RocksDbWeight::get().reads(27))
			.saturating_add(RocksDbWeight::get().writes(6))
			.saturating_add(qualification(RocksDbWeight::get()))
	}
	fn settle(items: u32, debits: u32) -> Weight {
		Weight::from_parts(1_500_000_000, 0)
			.saturating_add(operator_signature(RocksDbWeight::get()))
			.saturating_add(Weight::from_parts(0, 52_000))
			.saturating_add(RocksDbWeight::get().reads(30))
			.saturating_add(RocksDbWeight::get().writes(8))
			.saturating_add(
				Weight::from_parts(650_000_000, 0)
					.saturating_add(Weight::from_parts(0, 38_000))
					.saturating_add(RocksDbWeight::get().reads(24))
					.saturating_add(RocksDbWeight::get().writes(10))
					.saturating_mul(items.into()),
			)
			.saturating_add(qualification(RocksDbWeight::get()).saturating_mul(1u64.saturating_add(items as u64)))
            .saturating_add(reserve_funds(RocksDbWeight::get(), items.saturating_add(debits).saturating_add(crate::batch_item::MAX_DEBITS)))
	}
	fn fee_rate() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(RocksDbWeight::get().reads(7))
			.saturating_add(RocksDbWeight::get().writes(8))
			.saturating_add(qualification(RocksDbWeight::get()))
	}
	fn max_fee() -> Weight {
		Weight::from_parts(20_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1_500))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn register_offbank(administrators: u64, approvals: u32) -> Weight {
        // 按系统联署已有名册和验签预算，另计资金转移及双索引。
        Weight::from_parts(95_000_000, 0)
            .saturating_add(Weight::from_parts(90_000_000, 9_000).saturating_mul(administrators))
            .saturating_add(Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals.into()))
			.saturating_add(Weight::from_parts(0, 9_000))
			.saturating_add(RocksDbWeight::get().reads(50 + administrators.saturating_mul(4) + u64::from(approvals) * 4))
			.saturating_add(RocksDbWeight::get().writes(7))
			.saturating_add(qualification(RocksDbWeight::get()))
            .saturating_add(reserve_funds(RocksDbWeight::get(), 1))
	}
	fn update_offbank(administrators: u64, approvals: u32) -> Weight {
		Weight::from_parts(55_000_000, 5_000)
            .saturating_add(Weight::from_parts(90_000_000, 9_000).saturating_mul(administrators))
            .saturating_add(Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals.into()))
			.saturating_add(RocksDbWeight::get().reads(5 + administrators.saturating_mul(4) + u64::from(approvals) * 4))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn unregister_offbank(administrators: u64, approvals: u32) -> Weight {
        // 复用登记的名册、逐席验签及划转预算，另计余额复验和清理。
        Self::register_offbank(administrators, approvals)
            .saturating_add(RocksDbWeight::get().reads_writes(10, 8))
            .saturating_add(reserve_funds(RocksDbWeight::get(), crate::batch_item::MAX_DEBITS))
    }
}
