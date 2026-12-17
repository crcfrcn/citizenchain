//! 定义CID登记和身份维护的执行及数据库读写权重。 / Define the execution of CID registration and identity maintenance and the weight of database reading and writing.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

// 权重保留既有基准数值，旧机构权限存储的读集合不代表当前身份流程。 / Keep the measured weights. The retired institution-permission storage trace does not describe the current identity flow.
use core::marker::PhantomData;
use frame_support::{
	traits::Get,
	weights::{constants::RocksDbWeight, Weight},
};

pub fn occupancy_overhead<T: frame_system::Config>() -> Weight {
	Weight::from_parts(350_000_000, 32_768)
		.saturating_add(T::DbWeight::get().reads_writes(8, 3))
}

pub fn rebind_overhead<T: frame_system::Config>() -> Weight {
	Weight::from_parts(100_000_000, 32_768)
		.saturating_add(T::DbWeight::get().reads_writes(8, 2))
}

/// Weight functions for `identity`.
pub trait WeightInfo {





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `CitizenIssue::IdentityRewardClaimed` (r:1 w:0)
	/// Proof: `CitizenIssue::IdentityRewardClaimed` (`max_values`: None, `max_size`: Some(49), added: 2524, mode: `MaxEncodedLen`)
	/// Storage: `CitizenIssue::PendingIdentityRewardClaimed` (r:1 w:1)
	/// Proof: `CitizenIssue::PendingIdentityRewardClaimed` (`max_values`: None, `max_size`: Some(49), added: 2524, mode: `MaxEncodedLen`)
	/// Storage: `CitizenIssue::AccountRewarded` (r:1 w:0)
	/// Proof: `CitizenIssue::AccountRewarded` (`max_values`: None, `max_size`: Some(48), added: 2523, mode: `MaxEncodedLen`)
	/// Storage: `CitizenIssue::PendingAccountRewarded` (r:1 w:1)
	/// Proof: `CitizenIssue::PendingAccountRewarded` (`max_values`: None, `max_size`: Some(48), added: 2523, mode: `MaxEncodedLen`)
	/// Storage: `CitizenIssue::RewardedCount` (r:1 w:0)
	/// Proof: `CitizenIssue::RewardedCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `CitizenIssue::PendingRewardCount` (r:1 w:1)
	/// Proof: `CitizenIssue::PendingRewardCount` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:0 w:1)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	/// Storage: `CitizenIssue::PendingRewards` (r:0 w:1)
	/// Proof: `CitizenIssue::PendingRewards` (`max_values`: None, `max_size`: Some(77), added: 2552, mode: `MaxEncodedLen`)
	fn register_voting_identity() -> Weight;
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	fn upgrade_to_candidate_identity() -> Weight;





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:2 w:2)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	fn update_voting_identity() -> Weight;
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:2 w:2)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	fn update_candidate_identity() -> Weight;
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:0 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	fn revoke_identity() -> Weight;





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:1)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn occupy_cid() -> Weight;
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:1)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn self_occupy_cid() -> Weight;
	fn bind_backups() -> Weight {
		Self::self_occupy_cid()
	}
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:2)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	fn self_rebind_cid_account_id() -> Weight;
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:2)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	fn registrar_rebind_cid() -> Weight;
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:0 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	fn revoke_cid() -> Weight;
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	fn population_maintenance_base() -> Weight;
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	fn initialize_population_date() -> Weight;
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCursorByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCursorByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	fn advance_population_day() -> Weight;
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCursorByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCursorByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	fn process_population_transition() -> Weight;
}

pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// FRAME compiled Wasm, Apple M5 Pro, 2026-12-06, 30 runs per profile.
	/// City registrar with 1,989 assignments and the third bound wallet signing.
	/// Peak: 22.374 ms, raw ML-DSA. Reference time adds 10% and rounds up to a millisecond.
	/// PoV uses MaxEncodedLen. Storage counts cover the registration profiles.
	fn register_voting_identity() -> Weight {
		Weight::from_parts(25_000_000_000, 544_606)
			.saturating_add(T::DbWeight::get().reads(37))
			.saturating_add(T::DbWeight::get().writes(17))
	}
	/// FRAME compiled Wasm, Apple M5 Pro, 2026-12-06, 30 runs per profile.
	/// City registrar with 1,989 assignments and the third bound wallet signing.
	/// Peak: 20.532 ms, ML-DSA envelope. Reference time adds 10% and rounds up to a millisecond.
	/// PoV uses MaxEncodedLen. Storage counts cover the registration profiles.
	fn upgrade_to_candidate_identity() -> Weight {
		Weight::from_parts(23_000_000_000, 544_606)
			.saturating_add(T::DbWeight::get().reads(38))
			.saturating_add(T::DbWeight::get().writes(18))
	}





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:2 w:2)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	fn update_voting_identity() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22057`
		//  Estimated: `649945`
		// Minimum execution time: 168_000_000 picoseconds.
		Weight::from_parts(169_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(23))
			.saturating_add(T::DbWeight::get().writes(12))
	}
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:2 w:2)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	fn update_candidate_identity() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22200`
		//  Estimated: `649945`
		// Minimum execution time: 174_000_000 picoseconds.
		Weight::from_parts(177_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(24))
			.saturating_add(T::DbWeight::get().writes(13))
	}
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:0 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	fn revoke_identity() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22089`
		//  Estimated: `649945`
		// Minimum execution time: 138_000_000 picoseconds.
		Weight::from_parts(140_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(22))
			.saturating_add(T::DbWeight::get().writes(13))
	}





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:1)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn occupy_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21346`
		//  Estimated: `649945`
		// Minimum execution time: 136_000_000 picoseconds.
		Weight::from_parts(138_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(14))
			.saturating_add(T::DbWeight::get().writes(5))
	}
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:1)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn self_occupy_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `400`
		//  Estimated: `3623`
		// Minimum execution time: 20_000_000 picoseconds.
		Weight::from_parts(21_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3623))
			.saturating_add(T::DbWeight::get().reads(5))
			.saturating_add(T::DbWeight::get().writes(5))
	}
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:2)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	fn self_rebind_cid_account_id() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `643`
		//  Estimated: `3623`
		// Minimum execution time: 47_000_000 picoseconds.
		Weight::from_parts(48_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3623))
			.saturating_add(T::DbWeight::get().reads(7))
			.saturating_add(T::DbWeight::get().writes(4))
	}
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:2)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	fn registrar_rebind_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21465`
		//  Estimated: `649945`
		// Minimum execution time: 135_000_000 picoseconds.
		Weight::from_parts(138_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(14))
			.saturating_add(T::DbWeight::get().writes(4))
	}
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:0 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	fn revoke_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22018`
		//  Estimated: `649945`
		// Minimum execution time: 139_000_000 picoseconds.
		Weight::from_parts(141_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(22))
			.saturating_add(T::DbWeight::get().writes(13))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	fn population_maintenance_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `160`
		//  Estimated: `1486`
		// Minimum execution time: 1_000_000 picoseconds.
		Weight::from_parts(2_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1486))
			.saturating_add(T::DbWeight::get().reads(1))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	fn initialize_population_date() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `274`
		//  Estimated: `1493`
		// Minimum execution time: 6_000_000 picoseconds.
		Weight::from_parts(7_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1493))
			.saturating_add(T::DbWeight::get().reads(3))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCursorByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCursorByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	fn advance_population_day() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `292`
		//  Estimated: `3493`
		// Minimum execution time: 11_000_000 picoseconds.
		Weight::from_parts(11_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3493))
			.saturating_add(T::DbWeight::get().reads(5))
			.saturating_add(T::DbWeight::get().writes(3))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCursorByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCursorByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	fn process_population_transition() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `1304`
		//  Estimated: `3623`
		// Minimum execution time: 45_000_000 picoseconds.
		Weight::from_parts(46_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3623))
			.saturating_add(T::DbWeight::get().reads(16))
			.saturating_add(T::DbWeight::get().writes(8))
	}
}

impl WeightInfo for () {
	/// FRAME compiled Wasm, Apple M5 Pro, 2026-12-06, 30 runs per profile.
	/// City registrar with 1,989 assignments and the third bound wallet signing.
	/// Peak: 22.374 ms, raw ML-DSA. Reference time adds 10% and rounds up to a millisecond.
	/// PoV uses MaxEncodedLen. Storage counts cover the registration profiles.
	fn register_voting_identity() -> Weight {
		Weight::from_parts(25_000_000_000, 544_606)
			.saturating_add(RocksDbWeight::get().reads(37))
			.saturating_add(RocksDbWeight::get().writes(17))
	}
	/// FRAME compiled Wasm, Apple M5 Pro, 2026-12-06, 30 runs per profile.
	/// City registrar with 1,989 assignments and the third bound wallet signing.
	/// Peak: 20.532 ms, ML-DSA envelope. Reference time adds 10% and rounds up to a millisecond.
	/// PoV uses MaxEncodedLen. Storage counts cover the registration profiles.
	fn upgrade_to_candidate_identity() -> Weight {
		Weight::from_parts(23_000_000_000, 544_606)
			.saturating_add(RocksDbWeight::get().reads(38))
			.saturating_add(RocksDbWeight::get().writes(18))
	}





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:2 w:2)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	fn update_voting_identity() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22057`
		//  Estimated: `649945`
		// Minimum execution time: 168_000_000 picoseconds.
		Weight::from_parts(169_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(23))
			.saturating_add(RocksDbWeight::get().writes(12))
	}
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:2 w:2)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:0 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	fn update_candidate_identity() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22200`
		//  Estimated: `649945`
		// Minimum execution time: 174_000_000 picoseconds.
		Weight::from_parts(177_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(24))
			.saturating_add(RocksDbWeight::get().writes(13))
	}
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:0 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	fn revoke_identity() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22089`
		//  Estimated: `649945`
		// Minimum execution time: 138_000_000 picoseconds.
		Weight::from_parts(140_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(22))
			.saturating_add(RocksDbWeight::get().writes(13))
	}





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:1)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn occupy_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21346`
		//  Estimated: `649945`
		// Minimum execution time: 136_000_000 picoseconds.
		Weight::from_parts(138_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(14))
			.saturating_add(RocksDbWeight::get().writes(5))
	}
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:1)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	fn self_occupy_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `400`
		//  Estimated: `3623`
		// Minimum execution time: 20_000_000 picoseconds.
		Weight::from_parts(21_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3623))
			.saturating_add(RocksDbWeight::get().reads(5))
			.saturating_add(RocksDbWeight::get().writes(5))
	}
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:2)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	fn self_rebind_cid_account_id() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `643`
		//  Estimated: `3623`
		// Minimum execution time: 47_000_000 picoseconds.
		Weight::from_parts(48_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3623))
			.saturating_add(RocksDbWeight::get().reads(7))
			.saturating_add(RocksDbWeight::get().writes(4))
	}
	/// Storage: `Identity::AccountIdByCid` (r:1 w:1)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `System::BlockHash` (r:1 w:0)
	/// Proof: `System::BlockHash` (`max_values`: None, `max_size`: Some(44), added: 2519, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:2)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	fn registrar_rebind_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21465`
		//  Estimated: `649945`
		// Minimum execution time: 135_000_000 picoseconds.
		Weight::from_parts(138_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(14))
			.saturating_add(RocksDbWeight::get().writes(4))
	}
	/// Storage: `Identity::CidRegistry` (r:1 w:1)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:1)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)





	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)





	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:0)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::NextEligibilityRevision` (r:1 w:1)
	/// Proof: `Identity::NextEligibilityRevision` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:1)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:2)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidCount` (r:1 w:1)
	/// Proof: `Identity::CidCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CandidateIdentityByCid` (r:0 w:1)
	/// Proof: `Identity::CandidateIdentityByCid` (`max_values`: None, `max_size`: Some(369), added: 2844, mode: `MaxEncodedLen`)
	fn revoke_cid() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `22018`
		//  Estimated: `649945`
		// Minimum execution time: 139_000_000 picoseconds.
		Weight::from_parts(141_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(22))
			.saturating_add(RocksDbWeight::get().writes(13))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	fn population_maintenance_base() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `160`
		//  Estimated: `1486`
		// Minimum execution time: 1_000_000 picoseconds.
		Weight::from_parts(2_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1486))
			.saturating_add(RocksDbWeight::get().reads(1))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	fn initialize_population_date() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `274`
		//  Estimated: `1493`
		// Minimum execution time: 6_000_000 picoseconds.
		Weight::from_parts(7_000_000, 0)
			.saturating_add(Weight::from_parts(0, 1493))
			.saturating_add(RocksDbWeight::get().reads(3))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCursorByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCursorByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	fn advance_population_day() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `292`
		//  Estimated: `3493`
		// Minimum execution time: 11_000_000 picoseconds.
		Weight::from_parts(11_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3493))
			.saturating_add(RocksDbWeight::get().reads(5))
			.saturating_add(RocksDbWeight::get().writes(3))
	}
	/// Storage: `Identity::PopulationMaintenanceFault` (r:1 w:0)
	/// Proof: `Identity::PopulationMaintenanceFault` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `Timestamp::Now` (r:1 w:0)
	/// Proof: `Timestamp::Now` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationReadyDate` (r:1 w:1)
	/// Proof: `Identity::PopulationReadyDate` (`max_values`: Some(1), `max_size`: Some(4), added: 499, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCountByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCountByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitionCursorByDate` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitionCursorByDate` (`max_values`: None, `max_size`: Some(28), added: 2503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::PopulationTransitions` (r:1 w:1)
	/// Proof: `Identity::PopulationTransitions` (`max_values`: None, `max_size`: Some(86), added: 2561, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersionCount` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersionCount` (`max_values`: None, `max_size`: Some(57), added: 2532, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingEligibilityVersions` (r:1 w:0)
	/// Proof: `Identity::VotingEligibilityVersions` (`max_values`: None, `max_size`: Some(154), added: 2629, mode: `MaxEncodedLen`)
	/// Storage: `Identity::VotingIdentityByCid` (r:1 w:0)
	/// Proof: `Identity::VotingIdentityByCid` (`max_values`: None, `max_size`: Some(113), added: 2588, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidRegistry` (r:1 w:0)
	/// Proof: `Identity::CidRegistry` (`max_values`: None, `max_size`: Some(158), added: 2633, mode: `MaxEncodedLen`)
	/// Storage: `Identity::AccountIdByCid` (r:1 w:0)
	/// Proof: `Identity::AccountIdByCid` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CidByAccountId` (r:1 w:0)
	/// Proof: `Identity::CidByAccountId` (`max_values`: None, `max_size`: Some(81), added: 2556, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CountryVotingCount` (r:1 w:1)
	/// Proof: `Identity::CountryVotingCount` (`max_values`: Some(1), `max_size`: Some(8), added: 503, mode: `MaxEncodedLen`)
	/// Storage: `Identity::ProvinceVotingCount` (r:1 w:1)
	/// Proof: `Identity::ProvinceVotingCount` (`max_values`: None, `max_size`: Some(41), added: 2516, mode: `MaxEncodedLen`)
	/// Storage: `Identity::CityVotingCount` (r:1 w:1)
	/// Proof: `Identity::CityVotingCount` (`max_values`: None, `max_size`: Some(58), added: 2533, mode: `MaxEncodedLen`)
	/// Storage: `Identity::TownVotingCount` (r:1 w:1)
	/// Proof: `Identity::TownVotingCount` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	fn process_population_transition() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `1304`
		//  Estimated: `3623`
		// Minimum execution time: 45_000_000 picoseconds.
		Weight::from_parts(46_000_000, 0)
			.saturating_add(Weight::from_parts(0, 3623))
			.saturating_add(RocksDbWeight::get().reads(16))
			.saturating_add(RocksDbWeight::get().writes(8))
	}
}
