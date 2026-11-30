//! 定义清算业务各调用的非零保守权重预算。 / Define the non-zero conservative weighted budget for each call of the liquidation business.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use core::marker::PhantomData;
use frame_support::{
    traits::Get,
    weights::{constants::RocksDbWeight, Weight},
};

/// Weight functions for `offchain`.
pub trait WeightInfo {
	fn bind_clearing_bank() -> Weight;
	fn deposit() -> Weight;
	fn withdraw() -> Weight;
	fn switch_bank() -> Weight;
	fn submit_offchain_batch(items: u32) -> Weight;
	fn propose_l2_fee_rate() -> Weight;
	fn set_max_l2_fee_rate() -> Weight;
	fn register_clearing_bank() -> Weight;
	fn update_clearing_bank_endpoint() -> Weight;
	fn unregister_clearing_bank() -> Weight;
}

pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// L3 绑定清算行:CID/机构合法性查询 + UserBank/DepositBalance 初始化。 / L3 Binding Clearing Line: CID/Institutional Legality Inquiry + UserBank/DepositBalance Initialization.
	fn bind_clearing_bank() -> Weight {
		Weight::from_parts(60_000_000, 0)
			.saturating_add(Weight::from_parts(0, 6_000))
			.saturating_add(T::DbWeight::get().reads(8))
			.saturating_add(T::DbWeight::get().writes(2))
	}

	/// L3 充值:读取绑定关系、偿付快照、转账并更新 DepositBalance/BankTotalDeposits。 / L3 Recharge: Read the binding relationship, pay snapshot, transfer and update DepositBalance/BankTotalDeposits.
	fn deposit() -> Weight {
		Weight::from_parts(75_000_000, 0)
			.saturating_add(Weight::from_parts(0, 7_000))
			.saturating_add(T::DbWeight::get().reads(6))
			.saturating_add(T::DbWeight::get().writes(5))
	}

	/// L3 提现:余额校验、Currency transfer、DepositBalance/BankTotalDeposits 同步。 / L3 Cash withdrawal: balance verification, Currency transfer, DepositBalance/BankTotalDeposits synchronization.
	fn withdraw() -> Weight {
		Weight::from_parts(75_000_000, 0)
			.saturating_add(Weight::from_parts(0, 7_000))
			.saturating_add(T::DbWeight::get().reads(6))
			.saturating_add(T::DbWeight::get().writes(5))
	}

	/// L3 切换清算行:旧行余额清零校验 + 新行合法性校验 + 双索引改写。 / L3 Switching the clearing line: zero verification of the balance of the old bank + legality verification of the new bank + double index rewriting.
	fn switch_bank() -> Weight {
		Weight::from_parts(70_000_000, 0)
			.saturating_add(Weight::from_parts(0, 7_000))
			.saturating_add(T::DbWeight::get().reads(8))
			.saturating_add(T::DbWeight::get().writes(4))
	}

	/// 清算行批次上链:批次级签名 + 每 item L3 签名、nonce、防重、费率、偿付与转账。 / Clearing bank batch on-chain: batch-level signature + L3 signature per item, nonce, anti-weight, rate, reimbursement and transfer.
	fn submit_offchain_batch(items: u32) -> Weight {
		Weight::from_parts(120_000_000, 0)
			.saturating_add(Weight::from_parts(0, 12_000))
			.saturating_add(T::DbWeight::get().reads(10))
			.saturating_add(T::DbWeight::get().writes(2))
			.saturating_add(
				Weight::from_parts(90_000_000, 0)
					.saturating_add(Weight::from_parts(0, 8_000))
					.saturating_add(T::DbWeight::get().reads(12))
					.saturating_add(T::DbWeight::get().writes(10))
					.saturating_mul(items.into()),
			)
	}

	/// 清算行管理员提案新费率,写入待生效提案。 / The administrator of the clearing bank proposes a new rate and writes it into the proposal to take effect.
	fn propose_l2_fee_rate() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(T::DbWeight::get().reads(7))
			.saturating_add(T::DbWeight::get().writes(2))
	}

	/// 设置全局费率上限。 / Set the global rate ceiling.
	fn set_max_l2_fee_rate() -> Weight {
		Weight::from_parts(20_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1_500))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}

	/// 清算行节点声明:CID 反查、管理员/资格/PeerId 唯一性校验与双索引写入。 / Clearing line node declaration: CID reverse check, administrator/qualification/PeerId uniqueness verification and double index writing.
	fn register_clearing_bank() -> Weight {
		Weight::from_parts(95_000_000, 0)
			.saturating_add(Weight::from_parts(0, 9_000))
			.saturating_add(T::DbWeight::get().reads(10))
			.saturating_add(T::DbWeight::get().writes(3))
	}

	/// 更新清算行节点 RPC 端点。 / Update the RPC endpoint of the clearing line node.
	fn update_clearing_bank_endpoint() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(T::DbWeight::get().reads(5))
			.saturating_add(T::DbWeight::get().writes(1))
	}

	/// 注销清算行节点声明,删除主索引和 PeerId 反向索引。 / Cancel the clearing row node declaration and delete the main index and PeerId reverse index.
	fn unregister_clearing_bank() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(T::DbWeight::get().reads(5))
			.saturating_add(T::DbWeight::get().writes(2))
	}
}

impl WeightInfo for () {
	fn bind_clearing_bank() -> Weight {
		Weight::from_parts(60_000_000, 0)
			.saturating_add(Weight::from_parts(0, 6_000))
			.saturating_add(RocksDbWeight::get().reads(8))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	fn deposit() -> Weight {
		Weight::from_parts(75_000_000, 0)
			.saturating_add(Weight::from_parts(0, 7_000))
			.saturating_add(RocksDbWeight::get().reads(6))
			.saturating_add(RocksDbWeight::get().writes(5))
	}
	fn withdraw() -> Weight {
		Weight::from_parts(75_000_000, 0)
			.saturating_add(Weight::from_parts(0, 7_000))
			.saturating_add(RocksDbWeight::get().reads(6))
			.saturating_add(RocksDbWeight::get().writes(5))
	}
	fn switch_bank() -> Weight {
		Weight::from_parts(70_000_000, 0)
			.saturating_add(Weight::from_parts(0, 7_000))
			.saturating_add(RocksDbWeight::get().reads(8))
			.saturating_add(RocksDbWeight::get().writes(4))
	}
	fn submit_offchain_batch(items: u32) -> Weight {
		Weight::from_parts(120_000_000, 0)
			.saturating_add(Weight::from_parts(0, 12_000))
			.saturating_add(RocksDbWeight::get().reads(10))
			.saturating_add(RocksDbWeight::get().writes(2))
			.saturating_add(
				Weight::from_parts(90_000_000, 0)
					.saturating_add(Weight::from_parts(0, 8_000))
					.saturating_add(RocksDbWeight::get().reads(12))
					.saturating_add(RocksDbWeight::get().writes(10))
					.saturating_mul(items.into()),
			)
	}
	fn propose_l2_fee_rate() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(RocksDbWeight::get().reads(7))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	fn set_max_l2_fee_rate() -> Weight {
		Weight::from_parts(20_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1_500))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn register_clearing_bank() -> Weight {
		Weight::from_parts(95_000_000, 0)
			.saturating_add(Weight::from_parts(0, 9_000))
			.saturating_add(RocksDbWeight::get().reads(10))
			.saturating_add(RocksDbWeight::get().writes(3))
	}
	fn update_clearing_bank_endpoint() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(RocksDbWeight::get().reads(5))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn unregister_clearing_bank() -> Weight {
		Weight::from_parts(55_000_000, 0)
			.saturating_add(Weight::from_parts(0, 5_000))
			.saturating_add(RocksDbWeight::get().reads(5))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
}
