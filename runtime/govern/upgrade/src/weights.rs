//! 定义运行时升级提案的执行及数据库读写权重。 / Define the execution of the runtime upgrade proposal and the database read and write weight.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use frame_support::{traits::Get, weights::{constants::RocksDbWeight, Weight}};
use core::marker::PhantomData;

/// FRAME实测权重接口。 / FRAME actual measurement weight interface.
pub trait WeightInfo {
    fn propose_runtime_upgrade() -> Weight;
    fn developer_overhead() -> Weight;
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// Storage: `Difficulty::ActiveParams` (r:1 w:0)
	/// Proof: `Difficulty::ActiveParams` (`max_values`: Some(1), `max_size`: Some(34), added: 529, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::Institutions` (r:87 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:87 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `Measured`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:87 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:87 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `Measured`)
	/// Storage: `PrivateManage::Institutions` (r:87 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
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
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:87 w:87)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalPopulationSnapshots` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:0)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:0)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObjectMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObjectMeta` (`max_values`: None, `max_size`: Some(61), added: 2536, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:87)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObject` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObject` (`max_values`: None, `max_size`: Some(10485788), added: 10488263, mode: `MaxEncodedLen`)
	fn propose_runtime_upgrade() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `659279`
		//  Estimated: `875594`
		// Minimum execution time: 16_892_000_000 picoseconds.
		Weight::from_parts(17_174_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 18678))
			.saturating_add(Weight::from_parts(0, 875594))
			.saturating_add(T::DbWeight::get().reads(627))
			.saturating_add(T::DbWeight::get().writes(279))
	}
	/// Storage: `Difficulty::ActiveParams` (r:1 w:0)
	/// Proof: `Difficulty::ActiveParams` (`max_values`: Some(1), `max_size`: Some(34), added: 529, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::DeveloperUpgradeEnabled` (r:1 w:0)
	/// Proof: `Genesis::DeveloperUpgradeEnabled` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Difficulty::PendingParams` (r:1 w:0)
	/// Proof: `Difficulty::PendingParams` (`max_values`: Some(1), `max_size`: Some(38), added: 533, mode: `MaxEncodedLen`)
	/// Storage: `Upgrade::LastRuntimeUpgradeAudit` (r:0 w:1)
	/// Proof: `Upgrade::LastRuntimeUpgradeAudit` (`max_values`: Some(1), `max_size`: Some(147), added: 642, mode: `MaxEncodedLen`)
	fn developer_overhead() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20674`
		//  Estimated: `649945`
		// Minimum execution time: 6_364_000_000 picoseconds.
		Weight::from_parts(6_430_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(10))
			.saturating_add(T::DbWeight::get().writes(1))
	}
}
impl WeightInfo for () {
	/// Storage: `Difficulty::ActiveParams` (r:1 w:0)
	/// Proof: `Difficulty::ActiveParams` (`max_values`: Some(1), `max_size`: Some(34), added: 529, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::Institutions` (r:87 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:87 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `Measured`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:87 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:87 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `Measured`)
	/// Storage: `PrivateManage::Institutions` (r:87 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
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
	/// Storage: `VoteEngine::InstitutionTicketCountSnapshot` (r:87 w:87)
	/// Proof: `VoteEngine::InstitutionTicketCountSnapshot` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalVotePlans` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalVotePlans` (`max_values`: None, `max_size`: Some(25829), added: 28304, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalOwner` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalPopulationSnapshots` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalPopulationSnapshots` (`max_values`: None, `max_size`: Some(100), added: 2575, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:0)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:0)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByExpiry` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalsByExpiry` (`max_values`: None, `max_size`: Some(16406), added: 18881, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalData` (r:1 w:1)
	/// Proof: `VoteEngine::ProposalData` (`max_values`: None, `max_size`: Some(102428), added: 104903, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObjectMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObjectMeta` (`max_values`: None, `max_size`: Some(61), added: 2536, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByOwner` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByOwner` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalMeta` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalMeta` (`max_values`: None, `max_size`: Some(33), added: 2508, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByYear` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalsByYear` (`max_values`: None, `max_size`: Some(26), added: 2501, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::Proposals` (r:0 w:1)
	/// Proof: `VoteEngine::Proposals` (`max_values`: None, `max_size`: Some(8557), added: 11032, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalsByCid` (r:0 w:87)
	/// Proof: `VoteEngine::ProposalsByCid` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalDisplayId` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalDisplayId` (`max_values`: None, `max_size`: Some(30), added: 2505, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::YearProposalCounter` (r:0 w:1)
	/// Proof: `VoteEngine::YearProposalCounter` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `VoteEngine::ProposalObject` (r:0 w:1)
	/// Proof: `VoteEngine::ProposalObject` (`max_values`: None, `max_size`: Some(10485788), added: 10488263, mode: `MaxEncodedLen`)
	fn propose_runtime_upgrade() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `659279`
		//  Estimated: `875594`
		// Minimum execution time: 16_892_000_000 picoseconds.
		Weight::from_parts(17_174_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 18678))
			.saturating_add(Weight::from_parts(0, 875594))
			.saturating_add(RocksDbWeight::get().reads(627))
			.saturating_add(RocksDbWeight::get().writes(279))
	}
	/// Storage: `Difficulty::ActiveParams` (r:1 w:0)
	/// Proof: `Difficulty::ActiveParams` (`max_values`: Some(1), `max_size`: Some(34), added: 529, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::DeveloperUpgradeEnabled` (r:1 w:0)
	/// Proof: `Genesis::DeveloperUpgradeEnabled` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Difficulty::PendingParams` (r:1 w:0)
	/// Proof: `Difficulty::PendingParams` (`max_values`: Some(1), `max_size`: Some(38), added: 533, mode: `MaxEncodedLen`)
	/// Storage: `Upgrade::LastRuntimeUpgradeAudit` (r:0 w:1)
	/// Proof: `Upgrade::LastRuntimeUpgradeAudit` (`max_values`: Some(1), `max_size`: Some(147), added: 642, mode: `MaxEncodedLen`)
	fn developer_overhead() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20674`
		//  Estimated: `649945`
		// Minimum execution time: 6_364_000_000 picoseconds.
		Weight::from_parts(6_430_000_000, 0)
            // 提案 ID 扩宽的存储证明补差；保留原基准耗时及读写次数。 / The expansion of the proposal ID expands the storage certificate to make up for the difference; retain the time consumption and number of readings and writings of the original benchmark.
            .saturating_add(Weight::from_parts(0, 8))
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(10))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
}
