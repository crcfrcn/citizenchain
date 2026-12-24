//! 定义私权机构账户和治理登记的执行及数据库读写权重。 / Define the execution of private authority accounts and governance registration and the weight of database reading and writing.

// 历史测量值用于计费，现行存储声明以本模块 lib.rs 为准。 / Historical weights use the current pallet bindings in lib.rs.
#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use frame_support::{traits::Get, weights::{constants::RocksDbWeight, Weight}};
use core::marker::PhantomData;

/// FRAME实测权重接口。 / FRAME actual measurement weight interface.
pub trait WeightInfo {
    /// 普通政策的有界扫描、身份核验和写入预算；不是替代原基准的回归拟合。 / Bounded scanning, identity checks, and write budgets for ordinary policies; this is not a regression fit replacing the original benchmarks.
    fn policy_state(r: u32, p: u32, a: u32, n: u32) -> Weight {
        Weight::from_parts(1_000_000_000_000, 8192)
            .saturating_add(Weight::from_parts(20_000_000_000, 8192).saturating_mul(r.into()))
            .saturating_add(Weight::from_parts(500_000_000, 512).saturating_mul(p.into()))
            .saturating_add(Weight::from_parts(1_100_000_000, 4096).saturating_mul(a.into()))
            .saturating_add(Weight::from_parts(10_000_000, 256).saturating_mul(n.into()))
            .saturating_add(RocksDbWeight::get().reads_writes(u64::from(r)*7 + u64::from(a)*5 + 8, u64::from(r)*2 + u64::from(a)*2 + 2))
    }

    /// Conservative bound for actual-wallet roster replacement, old/new address histories,
    /// role signing-reference transfer, System sufficient references, acceptance verification and entity nonce update.
    /// No legacy initialization path exists. This is a safety envelope, not a new benchmark.


    fn register_institution() -> Weight;
    /// 登记读写、逐岗验签和任职预算。 / Registration, role approval verification and assignment budget.
    fn self_registration(administrators: u32) -> Weight {
        Self::register_institution()
            .saturating_add(Weight::from_parts(6_000_000_000, 120_000))
            .saturating_add(Weight::from_parts(3_000_000_000, 24_000).saturating_mul(administrators.into()))
            // 逐个岗位验签时，每条签名都包含完整名册。
            .saturating_add(Weight::from_parts(25_000, 0).saturating_mul(u64::from(administrators).pow(2)))
    }

    fn update_institution() -> Weight;
    fn add_institution_account() -> Weight;
    fn institution_governance() -> Weight;
    fn governance_names() -> Weight;
    fn close_institution_account() -> Weight;
    fn terminal_callback_ignored() -> Weight;
    fn terminal_callback() -> Weight;
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
    /// Measured direct registration envelope for FRG, CREG and a subordinate branch.
    /// See `runtime/src/gold/registration.json` for the profiles.
    fn register_institution() -> Weight {
        Weight::from_parts(25_000_000_000, 544_606)
            .saturating_add(T::DbWeight::get().reads_writes(35, 19))
    }
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	fn update_institution() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20887`
		//  Estimated: `649945`
		// Minimum execution time: 92_000_000 picoseconds.
		Weight::from_parts(97_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(8))
			.saturating_add(T::DbWeight::get().writes(1))
	}

	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn add_institution_account() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `777385`
		//  Estimated: `649945`
		// Minimum execution time: 1_109_087_000_000 picoseconds.
		Weight::from_parts(1_128_357_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16638))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(72))
			.saturating_add(T::DbWeight::get().writes(24))
	}
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn institution_governance() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `755351`
		//  Estimated: `649945`
		// Minimum execution time: 1_106_644_000_000 picoseconds.
		Weight::from_parts(1_118_521_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16630))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(23))
			.saturating_add(T::DbWeight::get().writes(23))
	}
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn governance_names() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `755351`
		//  Estimated: `649945`
		// Minimum execution time: 1_107_820_000_000 picoseconds.
		Weight::from_parts(1_115_684_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16630))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(23))
			.saturating_add(T::DbWeight::get().writes(23))
	}
	/// Storage: `System::Account` (r:1 w:0)
	/// Proof: `System::Account` (`max_values`: None, `max_size`: Some(128), added: 2603, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn close_institution_account() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `759371`
		//  Estimated: `649945`
		// Minimum execution time: 1_110_989_000_000 picoseconds.
		Weight::from_parts(1_116_190_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16638))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(30))
			.saturating_add(T::DbWeight::get().writes(24))
	}
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	fn terminal_callback_ignored() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `102567`
		//  Estimated: `105893`
		// Minimum execution time: 32_000_000 picoseconds.
		Weight::from_parts(32_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(T::DbWeight::get().reads(1))
	}
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	fn terminal_callback() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `3048`
		//  Estimated: `105893`
		// Minimum execution time: 10_000_000 picoseconds.
		Weight::from_parts(11_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
            // 管理员写入新增现有nonce的读写。 / The administrator writes the read and write of adding the existing nonce.
            .saturating_add(T::DbWeight::get().reads_writes(1, 1))
	}
}
impl WeightInfo for () {
    /// Measured direct registration envelope for FRG, CREG and a subordinate branch.
    /// See `runtime/src/gold/registration.json` for the profiles.
    fn register_institution() -> Weight {
        Weight::from_parts(25_000_000_000, 544_606)
            .saturating_add(RocksDbWeight::get().reads_writes(35, 19))
    }
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	fn update_institution() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20887`
		//  Estimated: `649945`
		// Minimum execution time: 92_000_000 picoseconds.
		Weight::from_parts(97_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(8))
			.saturating_add(RocksDbWeight::get().writes(1))
	}

	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn add_institution_account() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `777385`
		//  Estimated: `649945`
		// Minimum execution time: 1_109_087_000_000 picoseconds.
		Weight::from_parts(1_128_357_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16638))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(72))
			.saturating_add(RocksDbWeight::get().writes(24))
	}
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn institution_governance() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `755351`
		//  Estimated: `649945`
		// Minimum execution time: 1_106_644_000_000 picoseconds.
		Weight::from_parts(1_118_521_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16630))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(23))
			.saturating_add(RocksDbWeight::get().writes(23))
	}
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn governance_names() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `755351`
		//  Estimated: `649945`
		// Minimum execution time: 1_107_820_000_000 picoseconds.
		Weight::from_parts(1_115_684_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16630))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(23))
			.saturating_add(RocksDbWeight::get().writes(23))
	}
	/// Storage: `System::Account` (r:1 w:0)
	/// Proof: `System::Account` (`max_values`: None, `max_size`: Some(128), added: 2603, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::NextProposalId` (r:1 w:1)
	/// Proof: `VoteEngine::NextProposalId` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CurrentProposalYear` (r:1 w:1)
	/// Proof: `VoteEngine::CurrentProposalYear` (`max_values`: Some(1), `max_size`: Some(2), added: 497, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:1 w:1)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalVotesByTicket` (r:1 w:1)
	/// Proof: `InternalVote::InternalVotesByTicket` (`max_values`: None, `max_size`: Some(173), added: 2648, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:1 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn close_institution_account() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `759371`
		//  Estimated: `649945`
		// Minimum execution time: 1_110_989_000_000 picoseconds.
		Weight::from_parts(1_116_190_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16638))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(30))
			.saturating_add(RocksDbWeight::get().writes(24))
	}
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	fn terminal_callback_ignored() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `102567`
		//  Estimated: `105893`
		// Minimum execution time: 32_000_000 picoseconds.
		Weight::from_parts(32_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(RocksDbWeight::get().reads(1))
	}
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	fn terminal_callback() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `3048`
		//  Estimated: `105893`
		// Minimum execution time: 10_000_000 picoseconds.
		Weight::from_parts(11_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
            // 管理员写入新增现有nonce的读写。 / The administrator writes the read and write of adding the existing nonce.
            .saturating_add(RocksDbWeight::get().reads_writes(1, 1))
	}
}
