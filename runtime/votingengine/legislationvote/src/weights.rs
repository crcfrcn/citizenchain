//! 定义立法表决和签署的执行及数据库读写权重。 / Define the execution of legislative voting and signing and the weight of database reading and writing.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use frame_support::{traits::Get, weights::{constants::RocksDbWeight, Weight}};
use core::marker::PhantomData;

/// FRAME实测权重接口。 / FRAME actual measurement weight interface.
pub trait WeightInfo {
    fn cast_representative_vote() -> Weight;
    fn cast_referendum_vote() -> Weight;
    fn executive_sign() -> Weight;
    fn override_sign() -> Weight;
    fn guard_vote() -> Weight;
    fn cleanup_representative(n: u32,) -> Weight;
    fn cleanup_referendum(n: u32,) -> Weight;
    fn cleanup_terminal() -> Weight;
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeMetas` (r:1 w:0)
	/// Proof: `LegislationVote::RepresentativeMetas` (`max_values`: None, `max_size`: Some(428), added: 2903, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeVotesByTicket` (r:1 w:1)
	/// Proof: `LegislationVote::RepresentativeVotesByTicket` (`max_values`: None, `max_size`: Some(176), added: 2651, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::VoterSnapshot` (r:1 w:0)
	/// Proof: `VotingEngine::VoterSnapshot` (`max_values`: None, `max_size`: Some(63790), added: 66265, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeTallies` (r:1 w:1)
	/// Proof: `LegislationVote::RepresentativeTallies` (`max_values`: None, `max_size`: Some(52), added: 2527, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn cast_representative_vote() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `7183`
		//  Estimated: `649945`
		// Minimum execution time: 110_000_000 picoseconds.
		Weight::from_parts(115_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 152))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(9))
			.saturating_add(T::DbWeight::get().writes(8))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:0)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalPopulationSnapshots` (r:1 w:0)
	/// Proof: `VotingEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegReferendumVotesByCid` (r:1 w:1)
	/// Proof: `LegislationVote::LegReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegReferendumTally` (r:1 w:1)
	/// Proof: `LegislationVote::LegReferendumTally` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
	fn cast_referendum_vote() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `1000`
		//  Estimated: `12022`
		// Minimum execution time: 29_000_000 picoseconds.
		Weight::from_parts(31_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 32))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(T::DbWeight::get().reads(8))
			.saturating_add(T::DbWeight::get().writes(2))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn executive_sign() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `135`
		//  Estimated: `12022`
		// Minimum execution time: 13_000_000 picoseconds.
		Weight::from_parts(14_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 120))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(T::DbWeight::get().reads(3))
			.saturating_add(T::DbWeight::get().writes(6))
	}
	/// Storage: `LegislationVote::LegOverrideSigns` (r:1 w:1)
	/// Proof: `LegislationVote::LegOverrideSigns` (`max_values`: None, `max_size`: Some(124), added: 2599, mode: `MaxEncodedLen`)
	fn override_sign() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `147`
		//  Estimated: `3589`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 3589))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	/// Storage: `LegislationVote::LegGuardSigns` (r:1 w:1)
	/// Proof: `LegislationVote::LegGuardSigns` (`max_values`: None, `max_size`: Some(256), added: 2731, mode: `MaxEncodedLen`)
	fn guard_vote() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `76`
		//  Estimated: `3721`
		// Minimum execution time: 2_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 3721))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	/// Storage: `LegislationVote::RepresentativeVotesByTicket` (r:257 w:256)
	/// Proof: `LegislationVote::RepresentativeVotesByTicket` (`max_values`: None, `max_size`: Some(176), added: 2651, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_representative(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `266 + n * (158 ±0)`
		//  Estimated: `3641 + n * (2651 ±0)`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3641))
			// Standard Error: 1_003
			.saturating_add(Weight::from_parts(577_777, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2651).saturating_mul(n.into()))
	}
	/// Storage: `LegislationVote::LegReferendumVotesByCid` (r:257 w:256)
	/// Proof: `LegislationVote::LegReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_referendum(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `199 + n * (86 ±0)`
		//  Estimated: `3604 + n * (2614 ±0)`
		// Minimum execution time: 5_000_000 picoseconds.
		Weight::from_parts(2_625_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3604))
			// Standard Error: 1_345
			.saturating_add(Weight::from_parts(568_154, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2614).saturating_mul(n.into()))
	}
	/// Storage: `LegislationVote::RepresentativeTallies` (r:4 w:4)
	/// Proof: `LegislationVote::RepresentativeTallies` (`max_values`: None, `max_size`: Some(52), added: 2527, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegReferendumTally` (r:0 w:1)
	/// Proof: `LegislationVote::LegReferendumTally` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeMetas` (r:0 w:1)
	/// Proof: `LegislationVote::RepresentativeMetas` (`max_values`: None, `max_size`: Some(428), added: 2903, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegOverrideSigns` (r:0 w:1)
	/// Proof: `LegislationVote::LegOverrideSigns` (`max_values`: None, `max_size`: Some(124), added: 2599, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegislationMetas` (r:0 w:1)
	/// Proof: `LegislationVote::LegislationMetas` (`max_values`: None, `max_size`: Some(523), added: 2998, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegGuardSigns` (r:0 w:1)
	/// Proof: `LegislationVote::LegGuardSigns` (`max_values`: None, `max_size`: Some(256), added: 2731, mode: `MaxEncodedLen`)
	fn cleanup_terminal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `387`
		//  Estimated: `11098`
		// Minimum execution time: 7_000_000 picoseconds.
		Weight::from_parts(8_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 72))
			.saturating_add(Weight::from_parts(0, 11098))
			.saturating_add(T::DbWeight::get().reads(4))
			.saturating_add(T::DbWeight::get().writes(9))
	}
}
impl WeightInfo for () {
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeMetas` (r:1 w:0)
	/// Proof: `LegislationVote::RepresentativeMetas` (`max_values`: None, `max_size`: Some(428), added: 2903, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeVotesByTicket` (r:1 w:1)
	/// Proof: `LegislationVote::RepresentativeVotesByTicket` (`max_values`: None, `max_size`: Some(176), added: 2651, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::VoterSnapshot` (r:1 w:0)
	/// Proof: `VotingEngine::VoterSnapshot` (`max_values`: None, `max_size`: Some(63790), added: 66265, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeTallies` (r:1 w:1)
	/// Proof: `LegislationVote::RepresentativeTallies` (`max_values`: None, `max_size`: Some(52), added: 2527, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn cast_representative_vote() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `7183`
		//  Estimated: `649945`
		// Minimum execution time: 110_000_000 picoseconds.
		Weight::from_parts(115_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 152))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(9))
			.saturating_add(RocksDbWeight::get().writes(8))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:0)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalPopulationSnapshots` (r:1 w:0)
	/// Proof: `VotingEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegReferendumVotesByCid` (r:1 w:1)
	/// Proof: `LegislationVote::LegReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegReferendumTally` (r:1 w:1)
	/// Proof: `LegislationVote::LegReferendumTally` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
	fn cast_referendum_vote() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `1000`
		//  Estimated: `12022`
		// Minimum execution time: 29_000_000 picoseconds.
		Weight::from_parts(31_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 32))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(RocksDbWeight::get().reads(8))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn executive_sign() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `135`
		//  Estimated: `12022`
		// Minimum execution time: 13_000_000 picoseconds.
		Weight::from_parts(14_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 120))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(RocksDbWeight::get().reads(3))
			.saturating_add(RocksDbWeight::get().writes(6))
	}
	/// Storage: `LegislationVote::LegOverrideSigns` (r:1 w:1)
	/// Proof: `LegislationVote::LegOverrideSigns` (`max_values`: None, `max_size`: Some(124), added: 2599, mode: `MaxEncodedLen`)
	fn override_sign() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `147`
		//  Estimated: `3589`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 3589))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	/// Storage: `LegislationVote::LegGuardSigns` (r:1 w:1)
	/// Proof: `LegislationVote::LegGuardSigns` (`max_values`: None, `max_size`: Some(256), added: 2731, mode: `MaxEncodedLen`)
	fn guard_vote() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `76`
		//  Estimated: `3721`
		// Minimum execution time: 2_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 3721))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	/// Storage: `LegislationVote::RepresentativeVotesByTicket` (r:257 w:256)
	/// Proof: `LegislationVote::RepresentativeVotesByTicket` (`max_values`: None, `max_size`: Some(176), added: 2651, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_representative(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `266 + n * (158 ±0)`
		//  Estimated: `3641 + n * (2651 ±0)`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3641))
			// Standard Error: 1_003
			.saturating_add(Weight::from_parts(577_777, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2651).saturating_mul(n.into()))
	}
	/// Storage: `LegislationVote::LegReferendumVotesByCid` (r:257 w:256)
	/// Proof: `LegislationVote::LegReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_referendum(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `199 + n * (86 ±0)`
		//  Estimated: `3604 + n * (2614 ±0)`
		// Minimum execution time: 5_000_000 picoseconds.
		Weight::from_parts(2_625_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3604))
			// Standard Error: 1_345
			.saturating_add(Weight::from_parts(568_154, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2614).saturating_mul(n.into()))
	}
	/// Storage: `LegislationVote::RepresentativeTallies` (r:4 w:4)
	/// Proof: `LegislationVote::RepresentativeTallies` (`max_values`: None, `max_size`: Some(52), added: 2527, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegReferendumTally` (r:0 w:1)
	/// Proof: `LegislationVote::LegReferendumTally` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::RepresentativeMetas` (r:0 w:1)
	/// Proof: `LegislationVote::RepresentativeMetas` (`max_values`: None, `max_size`: Some(428), added: 2903, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegOverrideSigns` (r:0 w:1)
	/// Proof: `LegislationVote::LegOverrideSigns` (`max_values`: None, `max_size`: Some(124), added: 2599, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegislationMetas` (r:0 w:1)
	/// Proof: `LegislationVote::LegislationMetas` (`max_values`: None, `max_size`: Some(523), added: 2998, mode: `MaxEncodedLen`)
	/// Storage: `LegislationVote::LegGuardSigns` (r:0 w:1)
	/// Proof: `LegislationVote::LegGuardSigns` (`max_values`: None, `max_size`: Some(256), added: 2731, mode: `MaxEncodedLen`)
	fn cleanup_terminal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `387`
		//  Estimated: `11098`
		// Minimum execution time: 7_000_000 picoseconds.
		Weight::from_parts(8_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 72))
			.saturating_add(Weight::from_parts(0, 11098))
			.saturating_add(RocksDbWeight::get().reads(4))
			.saturating_add(RocksDbWeight::get().writes(9))
	}
}
