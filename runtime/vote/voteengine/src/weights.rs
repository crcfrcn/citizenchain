//! 定义投票核心执行和维护的执行及数据库读写权重。 / Define the execution and database reading and writing weight of the core execution and maintenance of voting.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use frame_support::{traits::Get, weights::{constants::RocksDbWeight, Weight}};
use core::marker::PhantomData;

/// FRAME实测权重接口。 / FRAME actual measurement weight interface.
pub trait WeightInfo {
    fn finalize_proposal() -> Weight;
    fn retry_passed_proposal() -> Weight;
    fn cancel_passed_proposal() -> Weight;
    fn process_pending_execution() -> Weight;
    fn terminal_base() -> Weight;
    fn terminal_item() -> Weight;
    fn scheduled_base() -> Weight;
    fn scheduled_item() -> Weight;
    fn cleanup_base() -> Weight;
    fn cleanup_item() -> Weight;
    fn cleanup_step(n: u32,) -> Weight;
    fn cleanup_object() -> Weight;
    fn cleanup_final(n: u32,) -> Weight;
    fn expiry_bucket() -> Weight;
    fn retry_bucket(n: u32,) -> Weight;
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn finalize_proposal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `1203`
		//  Estimated: `105893`
		// Minimum execution time: 50_000_000 picoseconds.
		Weight::from_parts(52_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 200))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(T::DbWeight::get().reads(9))
			.saturating_add(T::DbWeight::get().writes(13))
	}
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `System::Account` (r:3 w:3)
	/// Proof: `System::Account` (`max_values`: None, `max_size`: Some(128), added: 2603, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::AccountRegisteredCid` (r:1 w:0)
	/// Proof: `PublicManage::AccountRegisteredCid` (`max_values`: None, `max_size`: Some(211), added: 2686, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PrivateManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn retry_passed_proposal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `8843`
		//  Estimated: `649945`
		// Minimum execution time: 143_000_000 picoseconds.
		Weight::from_parts(147_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 120))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(19))
			.saturating_add(T::DbWeight::get().writes(12))
	}
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::ActiveEmergencyRecoveryByInstitution` (r:1 w:1)
	/// Proof: `GrandpaKey::ActiveEmergencyRecoveryByInstitution` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::ReservedGrandpaKeys` (r:1 w:1)
	/// Proof: `GrandpaKey::ReservedGrandpaKeys` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::PendingGrandpaKeyChange` (r:1 w:0)
	/// Proof: `GrandpaKey::PendingGrandpaKeyChange` (`max_values`: Some(1), `max_size`: Some(163), added: 658, mode: `MaxEncodedLen`)
	/// Storage: `Grandpa::PendingChange` (r:1 w:0)
	/// Proof: `Grandpa::PendingChange` (`max_values`: Some(1), `max_size`: Some(2575), added: 3070, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::CurrentGrandpaKeys` (r:1 w:0)
	/// Proof: `GrandpaKey::CurrentGrandpaKeys` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::GrandpaKeyOwnerByKey` (r:1 w:0)
	/// Proof: `GrandpaKey::GrandpaKeyOwnerByKey` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Grandpa::Authorities` (r:1 w:0)
	/// Proof: `Grandpa::Authorities` (`max_values`: Some(1), `max_size`: Some(2562), added: 3057, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn cancel_passed_proposal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `7428`
		//  Estimated: `649945`
		// Minimum execution time: 116_000_000 picoseconds.
		Weight::from_parts(120_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 136))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(20))
			.saturating_add(T::DbWeight::get().writes(12))
	}
	/// Storage: `VoteEngine::PendingProposalExecutions` (r:2 w:1)
	/// Proof: `VoteEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObjectMeta` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalObjectMeta` (`max_values`: None, `max_size`: Some(61), added: 2536, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `System::Account` (r:3 w:3)
	/// Proof: `System::Account` (`max_values`: None, `max_size`: Some(128), added: 2603, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::AccountRegisteredCid` (r:1 w:0)
	/// Proof: `PublicManage::AccountRegisteredCid` (`max_values`: None, `max_size`: Some(211), added: 2686, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PrivateManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn process_pending_execution() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `6462`
		//  Estimated: `105893`
		// Minimum execution time: 129_000_000 picoseconds.
		Weight::from_parts(133_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 128))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(T::DbWeight::get().reads(17))
			.saturating_add(T::DbWeight::get().writes(13))
	}
	/// Storage: `VoteEngine::CleanupCursor` (r:1 w:1)
	/// Proof: `VoteEngine::CleanupCursor` (`max_values`: Some(1), `max_size`: Some(66), added: 561, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:2 w:0)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn terminal_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `125`
		//  Estimated: `5988`
		// Minimum execution time: 5_000_000 picoseconds.
		Weight::from_parts(6_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16))
			.saturating_add(Weight::from_parts(0, 5988))
			.saturating_add(T::DbWeight::get().reads(3))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	/// Storage: `VoteEngine::CleanupCursor` (r:1 w:1)
	/// Proof: `VoteEngine::CleanupCursor` (`max_values`: Some(1), `max_size`: Some(66), added: 561, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:2 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:0)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn terminal_item() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `102677`
		//  Estimated: `105893`
		// Minimum execution time: 94_000_000 picoseconds.
		Weight::from_parts(95_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 56))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(T::DbWeight::get().reads(5))
			.saturating_add(T::DbWeight::get().writes(4))
	}
	/// Storage: `VoteEngine::ScheduledCleanupHead` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:0)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn scheduled_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `42`
		//  Estimated: `1493`
		// Minimum execution time: 1_000_000 picoseconds.
		Weight::from_parts(2_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1493))
			.saturating_add(T::DbWeight::get().reads(2))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	/// Storage: `VoteEngine::ScheduledCleanupHead` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:0)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:0)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalCleanups` (r:1 w:1)
	/// Proof: `VoteEngine::PendingProposalCleanups` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueueTail` (r:1 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueueTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueue` (r:0 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueue` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn scheduled_item() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `8398`
		//  Estimated: `12022`
		// Minimum execution time: 44_000_000 picoseconds.
		Weight::from_parts(47_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 112))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(T::DbWeight::get().reads(7))
			.saturating_add(T::DbWeight::get().writes(6))
	}
	/// Storage: `VoteEngine::PendingCleanupQueueHead` (r:1 w:0)
	/// Proof: `VoteEngine::PendingCleanupQueueHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueueTail` (r:1 w:0)
	/// Proof: `VoteEngine::PendingCleanupQueueTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn cleanup_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `42`
		//  Estimated: `1493`
		// Minimum execution time: 1_000_000 picoseconds.
		Weight::from_parts(2_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1493))
			.saturating_add(T::DbWeight::get().reads(2))
	}
	/// Storage: `VoteEngine::PendingCleanupQueueHead` (r:1 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueueHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueueTail` (r:1 w:0)
	/// Proof: `VoteEngine::PendingCleanupQueueTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueue` (r:1 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueue` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalCleanups` (r:1 w:1)
	/// Proof: `VoteEngine::PendingProposalCleanups` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VoteEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalFinalizations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalFinalizations` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::TerminalFinalizationDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::TerminalFinalizationDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalPopulationSnapshots` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalThresholds` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalAdminChangeThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalAdminChangeThresholds` (`max_values`: None, `max_size`: Some(64), added: 2539, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:0 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn cleanup_item() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `347`
		//  Estimated: `12451`
		// Minimum execution time: 30_000_000 picoseconds.
		Weight::from_parts(30_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 190))
			.saturating_add(Weight::from_parts(0, 12451))
			.saturating_add(T::DbWeight::get().reads(8))
			.saturating_add(T::DbWeight::get().writes(23))
	}
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_step(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `255 + n * (153 ±0)`
		//  Estimated: `67255 + n * (66265 ±0)`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 67255))
			// Standard Error: 2_158
			.saturating_add(Weight::from_parts(633_286, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 66265).saturating_mul(n.into()))
	}
	/// Storage: `VoteEngine::ProposalObjectMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObjectMeta` (`max_values`: None, `max_size`: Some(61), added: 2536, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObject` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObject` (`max_values`: None, `max_size`: Some(10485788), added: 10488263, mode: `MaxEncodedLen`)
	fn cleanup_object() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `0`
		//  Estimated: `0`
		// Minimum execution time: 2_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16))
			.saturating_add(Weight::from_parts(0, 0))
			.saturating_add(T::DbWeight::get().writes(2))
	}
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:256 w:256)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VoteEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalFinalizations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalFinalizations` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::TerminalFinalizationDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::TerminalFinalizationDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalPopulationSnapshots` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:257)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalThresholds` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalAdminChangeThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalAdminChangeThresholds` (`max_values`: None, `max_size`: Some(64), added: 2539, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:0 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[0, 256]`.
	fn cleanup_final(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `7286 + n * (93 ±0)`
		//  Estimated: `12451 + n * (2538 ±0)`
		// Minimum execution time: 316_000_000 picoseconds.
		Weight::from_parts(324_956_478, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 4270))
			.saturating_add(Weight::from_parts(0, 12451))
			// Standard Error: 19_328
			.saturating_add(Weight::from_parts(2_509_218, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(4))
			.saturating_add(T::DbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(T::DbWeight::get().writes(277))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2538).saturating_mul(n.into()))
	}
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	fn expiry_bucket() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `16478`
		//  Estimated: `19871`
		// Minimum execution time: 9_000_000 picoseconds.
		Weight::from_parts(10_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16384))
			.saturating_add(Weight::from_parts(0, 19871))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	/// Storage: `VoteEngine::ExecutionRetryDeadlines` (r:1 w:1)
	/// Proof: `VoteEngine::ExecutionRetryDeadlines` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:2048)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[0, 2048]`.
	fn retry_bucket(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `92 + n * (8 ±0)`
		//  Estimated: `19871`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 32768))
			.saturating_add(Weight::from_parts(0, 19871))
			// Standard Error: 1_498
			.saturating_add(Weight::from_parts(802_267, 0).saturating_mul(n.into()))
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
			.saturating_add(T::DbWeight::get().writes((1_u64).saturating_mul(n.into())))
	}
}
impl WeightInfo for () {
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn finalize_proposal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `1203`
		//  Estimated: `105893`
		// Minimum execution time: 50_000_000 picoseconds.
		Weight::from_parts(52_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 200))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(RocksDbWeight::get().reads(9))
			.saturating_add(RocksDbWeight::get().writes(13))
	}
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `System::Account` (r:3 w:3)
	/// Proof: `System::Account` (`max_values`: None, `max_size`: Some(128), added: 2603, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::AccountRegisteredCid` (r:1 w:0)
	/// Proof: `PublicManage::AccountRegisteredCid` (`max_values`: None, `max_size`: Some(211), added: 2686, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PrivateManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn retry_passed_proposal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `8843`
		//  Estimated: `649945`
		// Minimum execution time: 143_000_000 picoseconds.
		Weight::from_parts(147_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 120))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(19))
			.saturating_add(RocksDbWeight::get().writes(12))
	}
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::ActiveEmergencyRecoveryByInstitution` (r:1 w:1)
	/// Proof: `GrandpaKey::ActiveEmergencyRecoveryByInstitution` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::ReservedGrandpaKeys` (r:1 w:1)
	/// Proof: `GrandpaKey::ReservedGrandpaKeys` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::PendingGrandpaKeyChange` (r:1 w:0)
	/// Proof: `GrandpaKey::PendingGrandpaKeyChange` (`max_values`: Some(1), `max_size`: Some(163), added: 658, mode: `MaxEncodedLen`)
	/// Storage: `Grandpa::PendingChange` (r:1 w:0)
	/// Proof: `Grandpa::PendingChange` (`max_values`: Some(1), `max_size`: Some(2575), added: 3070, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::CurrentGrandpaKeys` (r:1 w:0)
	/// Proof: `GrandpaKey::CurrentGrandpaKeys` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `GrandpaKey::GrandpaKeyOwnerByKey` (r:1 w:0)
	/// Proof: `GrandpaKey::GrandpaKeyOwnerByKey` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Grandpa::Authorities` (r:1 w:0)
	/// Proof: `Grandpa::Authorities` (`max_values`: Some(1), `max_size`: Some(2562), added: 3057, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn cancel_passed_proposal() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `7428`
		//  Estimated: `649945`
		// Minimum execution time: 116_000_000 picoseconds.
		Weight::from_parts(120_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 136))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(20))
			.saturating_add(RocksDbWeight::get().writes(12))
	}
	/// Storage: `VoteEngine::PendingProposalExecutions` (r:2 w:1)
	/// Proof: `VoteEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObjectMeta` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalObjectMeta` (`max_values`: None, `max_size`: Some(61), added: 2536, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `System::Account` (r:3 w:3)
	/// Proof: `System::Account` (`max_values`: None, `max_size`: Some(128), added: 2603, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::AccountRegisteredCid` (r:1 w:0)
	/// Proof: `PublicManage::AccountRegisteredCid` (`max_values`: None, `max_size`: Some(211), added: 2686, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::InstitutionAccounts` (r:1 w:0)
	/// Proof: `PrivateManage::InstitutionAccounts` (`max_values`: None, `max_size`: Some(247), added: 2722, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:1 w:0)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:1 w:1)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn process_pending_execution() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `6462`
		//  Estimated: `105893`
		// Minimum execution time: 129_000_000 picoseconds.
		Weight::from_parts(133_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 128))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(RocksDbWeight::get().reads(17))
			.saturating_add(RocksDbWeight::get().writes(13))
	}
	/// Storage: `VoteEngine::CleanupCursor` (r:1 w:1)
	/// Proof: `VoteEngine::CleanupCursor` (`max_values`: Some(1), `max_size`: Some(66), added: 561, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:2 w:0)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn terminal_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `125`
		//  Estimated: `5988`
		// Minimum execution time: 5_000_000 picoseconds.
		Weight::from_parts(6_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16))
			.saturating_add(Weight::from_parts(0, 5988))
			.saturating_add(RocksDbWeight::get().reads(3))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	/// Storage: `VoteEngine::CleanupCursor` (r:1 w:1)
	/// Proof: `VoteEngine::CleanupCursor` (`max_values`: Some(1), `max_size`: Some(66), added: 561, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalCleanups` (r:2 w:1)
	/// Proof: `VoteEngine::PendingTerminalCleanups` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:0)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::CallbackExecutionScopes` (r:0 w:1)
	/// Proof: `VoteEngine::CallbackExecutionScopes` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn terminal_item() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `102677`
		//  Estimated: `105893`
		// Minimum execution time: 94_000_000 picoseconds.
		Weight::from_parts(95_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 56))
			.saturating_add(Weight::from_parts(0, 105893))
			.saturating_add(RocksDbWeight::get().reads(5))
			.saturating_add(RocksDbWeight::get().writes(4))
	}
	/// Storage: `VoteEngine::ScheduledCleanupHead` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:0)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn scheduled_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `42`
		//  Estimated: `1493`
		// Minimum execution time: 1_000_000 picoseconds.
		Weight::from_parts(2_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1493))
			.saturating_add(RocksDbWeight::get().reads(2))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	/// Storage: `VoteEngine::ScheduledCleanupHead` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanupHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanupTail` (r:1 w:0)
	/// Proof: `VoteEngine::ScheduledCleanupTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ScheduledCleanups` (r:1 w:1)
	/// Proof: `VoteEngine::ScheduledCleanups` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:0)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ActiveProposalsBySubject` (r:1 w:1)
	/// Proof: `VoteEngine::ActiveProposalsBySubject` (`max_values`: None, `max_size`: Some(131), added: 2606, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalCleanups` (r:1 w:1)
	/// Proof: `VoteEngine::PendingProposalCleanups` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueueTail` (r:1 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueueTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueue` (r:0 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueue` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	fn scheduled_item() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `8398`
		//  Estimated: `12022`
		// Minimum execution time: 44_000_000 picoseconds.
		Weight::from_parts(47_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 112))
			.saturating_add(Weight::from_parts(0, 12022))
			.saturating_add(RocksDbWeight::get().reads(7))
			.saturating_add(RocksDbWeight::get().writes(6))
	}
	/// Storage: `VoteEngine::PendingCleanupQueueHead` (r:1 w:0)
	/// Proof: `VoteEngine::PendingCleanupQueueHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueueTail` (r:1 w:0)
	/// Proof: `VoteEngine::PendingCleanupQueueTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn cleanup_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `42`
		//  Estimated: `1493`
		// Minimum execution time: 1_000_000 picoseconds.
		Weight::from_parts(2_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1493))
			.saturating_add(RocksDbWeight::get().reads(2))
	}
	/// Storage: `VoteEngine::PendingCleanupQueueHead` (r:1 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueueHead` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueueTail` (r:1 w:0)
	/// Proof: `VoteEngine::PendingCleanupQueueTail` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingCleanupQueue` (r:1 w:1)
	/// Proof: `VoteEngine::PendingCleanupQueue` (`max_values`: None, `max_size`: Some(24), added: 2499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalCleanups` (r:1 w:1)
	/// Proof: `VoteEngine::PendingProposalCleanups` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:0)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VoteEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalFinalizations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalFinalizations` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::TerminalFinalizationDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::TerminalFinalizationDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalPopulationSnapshots` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalThresholds` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalAdminChangeThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalAdminChangeThresholds` (`max_values`: None, `max_size`: Some(64), added: 2539, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:0 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	fn cleanup_item() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `347`
		//  Estimated: `12451`
		// Minimum execution time: 30_000_000 picoseconds.
		Weight::from_parts(30_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 190))
			.saturating_add(Weight::from_parts(0, 12451))
			.saturating_add(RocksDbWeight::get().reads(8))
			.saturating_add(RocksDbWeight::get().writes(23))
	}
	/// The range of component `n` is `[1, 256]`.
	fn cleanup_step(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `255 + n * (153 ±0)`
		//  Estimated: `67255 + n * (66265 ±0)`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 2056))
			.saturating_add(Weight::from_parts(0, 67255))
			// Standard Error: 2_158
			.saturating_add(Weight::from_parts(633_286, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 66265).saturating_mul(n.into()))
	}
	/// Storage: `VoteEngine::ProposalObjectMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObjectMeta` (`max_values`: None, `max_size`: Some(61), added: 2536, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObject` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObject` (`max_values`: None, `max_size`: Some(10485788), added: 10488263, mode: `MaxEncodedLen`)
	fn cleanup_object() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `0`
		//  Estimated: `0`
		// Minimum execution time: 2_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16))
			.saturating_add(Weight::from_parts(0, 0))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	/// Storage: `VoteEngine::Proposals` (r:1 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMutexBindings` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalMutexBindings` (`max_values`: None, `max_size`: Some(8986), added: 11461, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::InternalProposalMutexes` (r:256 w:256)
	/// Proof: `VoteEngine::InternalProposalMutexes` (`max_values`: None, `max_size`: Some(63), added: 2538, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingProposalExecutions` (r:0 w:1)
	/// Proof: `VoteEngine::PendingProposalExecutions` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeRetryStates` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingTerminalFinalizations` (r:0 w:1)
	/// Proof: `VoteEngine::PendingTerminalFinalizations` (`max_values`: None, `max_size`: Some(29), added: 2504, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::TerminalFinalizationDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::TerminalFinalizationDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalPopulationSnapshots` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::AutoFinalizeDeadLetters` (r:0 w:1)
	/// Proof: `VoteEngine::AutoFinalizeDeadLetters` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCode` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByCode` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:257)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalExecutionRetryStates` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalExecutionRetryStates` (`max_values`: None, `max_size`: Some(38), added: 2513, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalThresholds` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalThresholdSnapshot` (r:0 w:1)
	/// Proof: `InternalVote::InternalThresholdSnapshot` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::PendingPersonalAdminChangeThresholds` (r:0 w:1)
	/// Proof: `InternalVote::PendingPersonalAdminChangeThresholds` (`max_values`: None, `max_size`: Some(64), added: 2539, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalTallies` (r:0 w:1)
	/// Proof: `InternalVote::InternalTallies` (`max_values`: None, `max_size`: Some(32), added: 2507, mode: `MaxEncodedLen`)
	/// Storage: `InternalVote::InternalProposalRoles` (r:0 w:1)
	/// Proof: `InternalVote::InternalProposalRoles` (`max_values`: None, `max_size`: Some(25), added: 2500, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[0, 256]`.
	fn cleanup_final(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `7286 + n * (93 ±0)`
		//  Estimated: `12451 + n * (2538 ±0)`
		// Minimum execution time: 316_000_000 picoseconds.
		Weight::from_parts(324_956_478, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 4270))
			.saturating_add(Weight::from_parts(0, 12451))
			// Standard Error: 19_328
			.saturating_add(Weight::from_parts(2_509_218, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(4))
			.saturating_add(RocksDbWeight::get().reads((1_u64).saturating_mul(n.into())))
			.saturating_add(RocksDbWeight::get().writes(277))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
			.saturating_add(Weight::from_parts(0, 2538).saturating_mul(n.into()))
	}
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	fn expiry_bucket() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `16478`
		//  Estimated: `19871`
		// Minimum execution time: 9_000_000 picoseconds.
		Weight::from_parts(10_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 16384))
			.saturating_add(Weight::from_parts(0, 19871))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	/// Storage: `VoteEngine::ExecutionRetryDeadlines` (r:1 w:1)
	/// Proof: `VoteEngine::ExecutionRetryDeadlines` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::PendingExecutionRetryExpirations` (r:0 w:2048)
	/// Proof: `VoteEngine::PendingExecutionRetryExpirations` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// The range of component `n` is `[0, 2048]`.
	fn retry_bucket(n: u32, ) -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `92 + n * (8 ±0)`
		//  Estimated: `19871`
		// Minimum execution time: 3_000_000 picoseconds.
		Weight::from_parts(3_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 32768))
			.saturating_add(Weight::from_parts(0, 19871))
			// Standard Error: 1_498
			.saturating_add(Weight::from_parts(802_267, 0).saturating_mul(n.into()))
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
			.saturating_add(RocksDbWeight::get().writes((1_u64).saturating_mul(n.into())))
	}
}
