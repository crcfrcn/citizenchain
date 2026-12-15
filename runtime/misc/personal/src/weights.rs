//! 个人多签暂用旧基准权重作为额度估算。 / Personal multisig temporarily uses the previous benchmark weights as estimates.
//! 当前操作与存储路径以新 Wasm 基准重新测量前的实际实现为准。 / The current implementation determines call and storage paths until the new Wasm benchmarks are measured.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]
use core::marker::PhantomData;
use frame_support::{traits::Get, weights::{constants::RocksDbWeight, Weight}};
pub trait WeightInfo {
    fn propose_create(n: u32) -> Weight;
    fn propose_close() -> Weight;
    fn propose_admin_set_change(n: u32) -> Weight;
    fn terminal_callback_ignored() -> Weight;
    fn terminal_callback() -> Weight;
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {

	/// The range of component `n` is `[2, 64]`.
	fn propose_create(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `52`
		//  Estimated: `105901`
		// Minimum execution time: 80_000_000 picoseconds.
		Weight::from_parts(80_755_102, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			// Standard Error: 1_836
			.saturating_add(Weight::from_parts(824_882, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(17))
			.saturating_add(T::DbWeight::get().writes(25))
	}

	fn propose_close() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `19031`
		//  Estimated: `105901`
		// Minimum execution time: 129_000_000 picoseconds.
		Weight::from_parts(133_000_000, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			.saturating_add(T::DbWeight::get().reads(20))
			.saturating_add(T::DbWeight::get().writes(21))
	}

	/// The range of component `n` is `[2, 64]`.
	fn propose_admin_set_change(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `103 + n * (292 ±0)`
		//  Estimated: `105901`
		// Minimum execution time: 66_000_000 picoseconds.
		Weight::from_parts(63_448_275, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			// Standard Error: 2_221
			.saturating_add(Weight::from_parts(2_286_686, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(14))
			.saturating_add(T::DbWeight::get().writes(21))
	}


	fn terminal_callback_ignored() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `102517`
		//  Estimated: `105901`
		// Minimum execution time: 29_000_000 picoseconds.
		Weight::from_parts(35_000_000, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			.saturating_add(T::DbWeight::get().reads(1))
	}

	fn terminal_callback() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `19685`
		//  Estimated: `105901`
		// Minimum execution time: 45_000_000 picoseconds.
		Weight::from_parts(50_000_000, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			.saturating_add(T::DbWeight::get().reads(6))
			.saturating_add(T::DbWeight::get().writes(4))
	}

}
impl WeightInfo for () {

	/// The range of component `n` is `[2, 64]`.
	fn propose_create(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `52`
		//  Estimated: `105901`
		// Minimum execution time: 80_000_000 picoseconds.
		Weight::from_parts(80_755_102, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			// Standard Error: 1_836
			.saturating_add(Weight::from_parts(824_882, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(17))
			.saturating_add(RocksDbWeight::get().writes(25))
	}

	fn propose_close() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `19031`
		//  Estimated: `105901`
		// Minimum execution time: 129_000_000 picoseconds.
		Weight::from_parts(133_000_000, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			.saturating_add(RocksDbWeight::get().reads(20))
			.saturating_add(RocksDbWeight::get().writes(21))
	}

	/// The range of component `n` is `[2, 64]`.
	fn propose_admin_set_change(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `103 + n * (292 ±0)`
		//  Estimated: `105901`
		// Minimum execution time: 66_000_000 picoseconds.
		Weight::from_parts(63_448_275, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			// Standard Error: 2_221
			.saturating_add(Weight::from_parts(2_286_686, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(14))
			.saturating_add(RocksDbWeight::get().writes(21))
	}


	fn terminal_callback_ignored() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `102517`
		//  Estimated: `105901`
		// Minimum execution time: 29_000_000 picoseconds.
		Weight::from_parts(35_000_000, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			.saturating_add(RocksDbWeight::get().reads(1))
	}

	fn terminal_callback() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `19685`
		//  Estimated: `105901`
		// Minimum execution time: 45_000_000 picoseconds.
		Weight::from_parts(50_000_000, 0)
			.saturating_add(Weight::from_parts(0, 105901))
			.saturating_add(RocksDbWeight::get().reads(6))
			.saturating_add(RocksDbWeight::get().writes(4))
	}

}
