//! 定义普选和互选投票的执行及数据库读写权重。 / Define the execution of universal sufrage and mutual voting and the weight of database reading and writing.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use frame_support::{traits::Get, weights::{constants::RocksDbWeight, Weight}};
use core::marker::PhantomData;

/// FRAME实测权重接口。 / FRAME actual measurement weight interface.
pub trait WeightInfo {
    fn cleanup_referendum(n: u32,) -> Weight;
    fn finalize_referendum_timeout() -> Weight;
    fn cast_referendum() -> Weight;
    fn cast_popular_vote(c: u32,) -> Weight;
    fn cast_mutual_vote(c: u32,) -> Weight;
    fn cleanup_popular(n: u32,) -> Weight;
    fn cleanup_mutual(n: u32,) -> Weight;
    fn cleanup_tallies(n: u32,) -> Weight;
    fn cleanup_terminal() -> Weight;
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// Storage: `CitizenVote::ReferendumVotesByCid` (r:257 w:256)
	/// Proof: `CitizenVote::ReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_referendum(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `199 + n * (86 ±0)`
		//  Estimated: `3604 + n * (2614 ±0)`
		// Minimum execution time: 8_000_000 picoseconds.
		Weight::from_parts(5_523_076, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3604))
			// Standard Error: 2_184
			.saturating_add(Weight::from_parts(591_863, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2614).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::ReferendumTallies` (r:1 w:0)
	/// Proof: `CitizenVote::ReferendumTallies` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalPopulationSnapshots` (r:1 w:0)
	/// Proof: `VotingEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VotingEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMutexBindings` (r:1 w:0)
	/// Proof: `VotingEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VotingEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VotingEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VotingEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VotingEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn finalize_referendum_timeout() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `282`
		//  Estimated: `12451`
		// Minimum execution time: 21_000_000 picoseconds.
		Weight::from_parts(22_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 168))
			.saturating_add(Weight::from_parts(0, 12451))
			.saturating_add(T::DbWeight::get().reads(6))
			.saturating_add(T::DbWeight::get().writes(10))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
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
	/// Storage: `CitizenVote::ReferendumVotesByCid` (r:1 w:1)
	/// Proof: `CitizenVote::ReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ReferendumTallies` (r:1 w:1)
	/// Proof: `CitizenVote::ReferendumTallies` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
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
	fn cast_referendum() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `962`
		//  Estimated: `12022`
		// Minimum execution time: 40_000_000 picoseconds.
		Weight::from_parts(41_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 144))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(T::DbWeight::get().reads(10))
			.saturating_add(T::DbWeight::get().writes(8))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidates` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionCandidates` (`max_values`: None, `max_size`: Some(16666), added: 19141, mode: `MaxEncodedLen`)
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
	/// Storage: `CitizenVote::PopularElectionVotesByCid` (r:1 w:1)
	/// Proof: `CitizenVote::PopularElectionVotesByCid` (`max_values`: None, `max_size`: Some(203), added: 2678, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidateTallies` (r:256 w:1)
	/// Proof: `CitizenVote::ElectionCandidateTallies` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionTallyStore` (r:1 w:1)
	/// Proof: `CitizenVote::ElectionTallyStore` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionMetaStore` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionMetaStore` (`max_values`: None, `max_size`: Some(187), added: 2662, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionResults` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionResults` (`max_values`: None, `max_size`: Some(18202), added: 20677, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// The range of component `c` is `[1, 256]`.
	fn cast_popular_vote(c: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `2945 + c * (64 ±0)`
		//  Estimated: `20131 + c * (2552 ±0)`
		// Minimum execution time: 53_000_000 picoseconds.
		Weight::from_parts(57_839_019, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2216))
			.saturating_add(Weight::from_parts(0, 20131))
			// Standard Error: 9_301
			.saturating_add(Weight::from_parts(1_895_555, 0).saturating_mul(c.into()))
			.saturating_add(T::DbWeight::get().reads(12))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(c.into())))
			.saturating_add(T::DbWeight::get().writes(10))
			.saturating_add(Weight::from_parts(0, 2552).saturating_mul(c.into()))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidates` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionCandidates` (`max_values`: None, `max_size`: Some(16666), added: 19141, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionMetaStore` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionMetaStore` (`max_values`: None, `max_size`: Some(187), added: 2662, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::VoterSnapshot` (r:1 w:0)
	/// Proof: `VotingEngine::VoterSnapshot` (`max_values`: None, `max_size`: Some(63790), added: 66265, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::MutualElectionVotesByTicket` (r:1 w:1)
	/// Proof: `CitizenVote::MutualElectionVotesByTicket` (`max_values`: None, `max_size`: Some(236), added: 2711, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidateTallies` (r:256 w:1)
	/// Proof: `CitizenVote::ElectionCandidateTallies` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionTallyStore` (r:1 w:1)
	/// Proof: `CitizenVote::ElectionTallyStore` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::InstitutionTicketCountSnapshot` (r:1 w:0)
	/// Proof: `VotingEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionResults` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionResults` (`max_values`: None, `max_size`: Some(18202), added: 20677, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// The range of component `c` is `[1, 256]`.
	fn cast_mutual_vote(c: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `2217 + c * (59 ±0)`
		//  Estimated: `649945 + c * (2552 ±0)`
		// Minimum execution time: 60_000_000 picoseconds.
		Weight::from_parts(68_272_342, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2224))
			.saturating_add(Weight::from_parts(0, 649945))
			// Standard Error: 10_682
			.saturating_add(Weight::from_parts(1_861_597, 0).saturating_mul(c.into()))
			.saturating_add(T::DbWeight::get().reads(11))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(c.into())))
			.saturating_add(T::DbWeight::get().writes(10))
			.saturating_add(Weight::from_parts(0, 2552).saturating_mul(c.into()))
	}
	/// Storage: `CitizenVote::PopularElectionVotesByCid` (r:257 w:256)
	/// Proof: `CitizenVote::PopularElectionVotesByCid` (`max_values`: None, `max_size`: Some(203), added: 2678, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_popular(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `166 + n * (86 ±0)`
		//  Estimated: `3668 + n * (2678 ±0)`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3668))
			// Standard Error: 910
			.saturating_add(Weight::from_parts(568_965, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2678).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::MutualElectionVotesByTicket` (r:257 w:256)
	/// Proof: `CitizenVote::MutualElectionVotesByTicket` (`max_values`: None, `max_size`: Some(236), added: 2711, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_mutual(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `285 + n * (185 ±0)`
		//  Estimated: `3701 + n * (2711 ±0)`
		// Minimum execution time: 5_000_000 picoseconds.
		Weight::from_parts(4_599_796, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3701))
			// Standard Error: 1_628
			.saturating_add(Weight::from_parts(579_239, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2711).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::ElectionCandidateTallies` (r:257 w:256)
	/// Proof: `CitizenVote::ElectionCandidateTallies` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_tallies(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `138 + n * (58 ±0)`
		//  Estimated: `3542 + n * (2552 ±0)`
		// Minimum execution time: 6_000_000 picoseconds.
		Weight::from_parts(1_540_106, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3542))
			// Standard Error: 2_151
			.saturating_add(Weight::from_parts(597_195, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2552).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::ElectionMetaStore` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionMetaStore` (`max_values`: None, `max_size`: Some(187), added: 2662, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionResults` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionResults` (`max_values`: None, `max_size`: Some(18202), added: 20677, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidates` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionCandidates` (`max_values`: None, `max_size`: Some(16666), added: 19141, mode: `MaxEncodedLen`)
	fn cleanup_terminal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `0`
		//  Estimated: `0`
		// Minimum execution time: 2_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 24))
			.saturating_add(Weight::from_parts(0, 0))
			.saturating_add(T::DbWeight::get().writes(3))
	}
}
impl WeightInfo for () {
	/// Storage: `CitizenVote::ReferendumVotesByCid` (r:257 w:256)
	/// Proof: `CitizenVote::ReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_referendum(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `199 + n * (86 ±0)`
		//  Estimated: `3604 + n * (2614 ±0)`
		// Minimum execution time: 8_000_000 picoseconds.
		Weight::from_parts(5_523_076, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3604))
			// Standard Error: 2_184
			.saturating_add(Weight::from_parts(591_863, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2614).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::ReferendumTallies` (r:1 w:0)
	/// Proof: `CitizenVote::ReferendumTallies` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalPopulationSnapshots` (r:1 w:0)
	/// Proof: `VotingEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VotingEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMutexBindings` (r:1 w:0)
	/// Proof: `VotingEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VotingEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VotingEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VotingEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VotingEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn finalize_referendum_timeout() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `282`
		//  Estimated: `12451`
		// Minimum execution time: 21_000_000 picoseconds.
		Weight::from_parts(22_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 168))
			.saturating_add(Weight::from_parts(0, 12451))
			.saturating_add(RocksDbWeight::get().reads(6))
			.saturating_add(RocksDbWeight::get().writes(10))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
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
	/// Storage: `CitizenVote::ReferendumVotesByCid` (r:1 w:1)
	/// Proof: `CitizenVote::ReferendumVotesByCid` (`max_values`: None, `max_size`: Some(139), added: 2614, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ReferendumTallies` (r:1 w:1)
	/// Proof: `CitizenVote::ReferendumTallies` (`max_values`: None, `max_size`: Some(40), added: 2515, mode: `MaxEncodedLen`)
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
	fn cast_referendum() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `962`
		//  Estimated: `12022`
		// Minimum execution time: 40_000_000 picoseconds.
		Weight::from_parts(41_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 144))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(RocksDbWeight::get().reads(10))
			.saturating_add(RocksDbWeight::get().writes(8))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidates` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionCandidates` (`max_values`: None, `max_size`: Some(16666), added: 19141, mode: `MaxEncodedLen`)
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
	/// Storage: `CitizenVote::PopularElectionVotesByCid` (r:1 w:1)
	/// Proof: `CitizenVote::PopularElectionVotesByCid` (`max_values`: None, `max_size`: Some(203), added: 2678, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidateTallies` (r:256 w:1)
	/// Proof: `CitizenVote::ElectionCandidateTallies` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionTallyStore` (r:1 w:1)
	/// Proof: `CitizenVote::ElectionTallyStore` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionMetaStore` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionMetaStore` (`max_values`: None, `max_size`: Some(187), added: 2662, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionResults` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionResults` (`max_values`: None, `max_size`: Some(18202), added: 20677, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// The range of component `c` is `[1, 256]`.
	fn cast_popular_vote(c: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `2945 + c * (64 ±0)`
		//  Estimated: `20131 + c * (2552 ±0)`
		// Minimum execution time: 53_000_000 picoseconds.
		Weight::from_parts(57_839_019, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2216))
			.saturating_add(Weight::from_parts(0, 20131))
			// Standard Error: 9_301
			.saturating_add(Weight::from_parts(1_895_555, 0).saturating_mul(c.into()))
			.saturating_add(RocksDbWeight::get().reads(12))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(c.into())))
			.saturating_add(RocksDbWeight::get().writes(10))
			.saturating_add(Weight::from_parts(0, 2552).saturating_mul(c.into()))
	}
	/// Storage: `VotingEngine::Proposals` (r:1 w:1)
	/// Proof: `VotingEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidates` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionCandidates` (`max_values`: None, `max_size`: Some(16666), added: 19141, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionMetaStore` (r:1 w:0)
	/// Proof: `CitizenVote::ElectionMetaStore` (`max_values`: None, `max_size`: Some(187), added: 2662, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::VoterSnapshot` (r:1 w:0)
	/// Proof: `VotingEngine::VoterSnapshot` (`max_values`: None, `max_size`: Some(63790), added: 66265, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::MutualElectionVotesByTicket` (r:1 w:1)
	/// Proof: `CitizenVote::MutualElectionVotesByTicket` (`max_values`: None, `max_size`: Some(236), added: 2711, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidateTallies` (r:256 w:1)
	/// Proof: `CitizenVote::ElectionCandidateTallies` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionTallyStore` (r:1 w:1)
	/// Proof: `CitizenVote::ElectionTallyStore` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::InstitutionTicketCountSnapshot` (r:1 w:0)
	/// Proof: `VotingEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ProposalMeta` (r:1 w:1)
	/// Proof: `VotingEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VotingEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionResults` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionResults` (`max_values`: None, `max_size`: Some(18202), added: 20677, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VotingEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VotingEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VotingEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// The range of component `c` is `[1, 256]`.
	fn cast_mutual_vote(c: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `2217 + c * (59 ±0)`
		//  Estimated: `649945 + c * (2552 ±0)`
		// Minimum execution time: 60_000_000 picoseconds.
		Weight::from_parts(68_272_342, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2224))
			.saturating_add(Weight::from_parts(0, 649945))
			// Standard Error: 10_682
			.saturating_add(Weight::from_parts(1_861_597, 0).saturating_mul(c.into()))
			.saturating_add(RocksDbWeight::get().reads(11))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(c.into())))
			.saturating_add(RocksDbWeight::get().writes(10))
			.saturating_add(Weight::from_parts(0, 2552).saturating_mul(c.into()))
	}
	/// Storage: `CitizenVote::PopularElectionVotesByCid` (r:257 w:256)
	/// Proof: `CitizenVote::PopularElectionVotesByCid` (`max_values`: None, `max_size`: Some(203), added: 2678, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_popular(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `166 + n * (86 ±0)`
		//  Estimated: `3668 + n * (2678 ±0)`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3668))
			// Standard Error: 910
			.saturating_add(Weight::from_parts(568_965, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2678).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::MutualElectionVotesByTicket` (r:257 w:256)
	/// Proof: `CitizenVote::MutualElectionVotesByTicket` (`max_values`: None, `max_size`: Some(236), added: 2711, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_mutual(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `285 + n * (185 ±0)`
		//  Estimated: `3701 + n * (2711 ±0)`
		// Minimum execution time: 5_000_000 picoseconds.
		Weight::from_parts(4_599_796, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3701))
			// Standard Error: 1_628
			.saturating_add(Weight::from_parts(579_239, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2711).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::ElectionCandidateTallies` (r:257 w:256)
	/// Proof: `CitizenVote::ElectionCandidateTallies` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_tallies(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `138 + n * (58 ±0)`
		//  Estimated: `3542 + n * (2552 ±0)`
		// Minimum execution time: 6_000_000 picoseconds.
		Weight::from_parts(1_540_106, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 3542))
			// Standard Error: 2_151
			.saturating_add(Weight::from_parts(597_195, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2552).saturating_mul(n.into()))
	}
	/// Storage: `CitizenVote::ElectionMetaStore` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionMetaStore` (`max_values`: None, `max_size`: Some(187), added: 2662, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionResults` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionResults` (`max_values`: None, `max_size`: Some(18202), added: 20677, mode: `MaxEncodedLen`)
	/// Storage: `CitizenVote::ElectionCandidates` (r:0 w:1)
	/// Proof: `CitizenVote::ElectionCandidates` (`max_values`: None, `max_size`: Some(16666), added: 19141, mode: `MaxEncodedLen`)
	fn cleanup_terminal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `0`
		//  Estimated: `0`
		// Minimum execution time: 2_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 24))
			.saturating_add(Weight::from_parts(0, 0))
			.saturating_add(RocksDbWeight::get().writes(3))
	}
}
