//! 定义地址目录和地址变更的执行及数据库读写权重。 / Define the execution of address directory and address change and the database read and write weight.

#![cfg_attr(rustfmt, rustfmt_skip)]
#![allow(unused_parens)]
#![allow(unused_imports)]
#![allow(missing_docs)]

use frame_support::{traits::Get, weights::{constants::RocksDbWeight, Weight}};
use core::marker::PhantomData;

/// FRAME实测权重接口。 / FRAME actual measurement weight interface.
pub trait WeightInfo {
    fn set_catalog_version() -> Weight;
    fn set_address_name() -> Weight;
    fn remove_address_name() -> Weight;
    fn set_address() -> Weight;
    fn remove_address() -> Weight;
}
pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:0 w:1)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogHash` (r:0 w:1)
	/// Proof: `Address::CatalogHash` (`max_values`: Some(1), `max_size`: Some(32), added: 527, mode: `MaxEncodedLen`)
	fn set_catalog_version() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20853`
		//  Estimated: `649945`
		// Minimum execution time: 85_000_000 picoseconds.
		Weight::from_parts(88_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(7))
			.saturating_add(T::DbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameVersions` (r:1 w:1)
	/// Proof: `Address::AddressNameVersions` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameHashes` (r:0 w:1)
	/// Proof: `Address::AddressNameHashes` (`max_values`: None, `max_size`: Some(103), added: 2578, mode: `MaxEncodedLen`)
	fn set_address_name() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20929`
		//  Estimated: `649945`
		// Minimum execution time: 90_000_000 picoseconds.
		Weight::from_parts(91_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(9))
			.saturating_add(T::DbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameVersions` (r:1 w:1)
	/// Proof: `Address::AddressNameVersions` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameHashes` (r:0 w:1)
	/// Proof: `Address::AddressNameHashes` (`max_values`: None, `max_size`: Some(103), added: 2578, mode: `MaxEncodedLen`)
	fn remove_address_name() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21024`
		//  Estimated: `649945`
		// Minimum execution time: 90_000_000 picoseconds.
		Weight::from_parts(92_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(9))
			.saturating_add(T::DbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressVersions` (r:1 w:1)
	/// Proof: `Address::AddressVersions` (`max_values`: None, `max_size`: Some(210), added: 2685, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressHashes` (r:0 w:1)
	/// Proof: `Address::AddressHashes` (`max_values`: None, `max_size`: Some(238), added: 2713, mode: `MaxEncodedLen`)
	fn set_address() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20929`
		//  Estimated: `649945`
		// Minimum execution time: 90_000_000 picoseconds.
		Weight::from_parts(92_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(9))
			.saturating_add(T::DbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressVersions` (r:1 w:1)
	/// Proof: `Address::AddressVersions` (`max_values`: None, `max_size`: Some(210), added: 2685, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressHashes` (r:0 w:1)
	/// Proof: `Address::AddressHashes` (`max_values`: None, `max_size`: Some(238), added: 2713, mode: `MaxEncodedLen`)
	fn remove_address() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21161`
		//  Estimated: `649945`
		// Minimum execution time: 92_000_000 picoseconds.
		Weight::from_parts(95_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(T::DbWeight::get().reads(9))
			.saturating_add(T::DbWeight::get().writes(2))
	}
}
impl WeightInfo for () {
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:0 w:1)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogHash` (r:0 w:1)
	/// Proof: `Address::CatalogHash` (`max_values`: Some(1), `max_size`: Some(32), added: 527, mode: `MaxEncodedLen`)
	fn set_catalog_version() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20853`
		//  Estimated: `649945`
		// Minimum execution time: 85_000_000 picoseconds.
		Weight::from_parts(88_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(7))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameVersions` (r:1 w:1)
	/// Proof: `Address::AddressNameVersions` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameHashes` (r:0 w:1)
	/// Proof: `Address::AddressNameHashes` (`max_values`: None, `max_size`: Some(103), added: 2578, mode: `MaxEncodedLen`)
	fn set_address_name() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20929`
		//  Estimated: `649945`
		// Minimum execution time: 90_000_000 picoseconds.
		Weight::from_parts(91_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(9))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameVersions` (r:1 w:1)
	/// Proof: `Address::AddressNameVersions` (`max_values`: None, `max_size`: Some(75), added: 2550, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressNameHashes` (r:0 w:1)
	/// Proof: `Address::AddressNameHashes` (`max_values`: None, `max_size`: Some(103), added: 2578, mode: `MaxEncodedLen`)
	fn remove_address_name() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21024`
		//  Estimated: `649945`
		// Minimum execution time: 90_000_000 picoseconds.
		Weight::from_parts(92_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(9))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressVersions` (r:1 w:1)
	/// Proof: `Address::AddressVersions` (`max_values`: None, `max_size`: Some(210), added: 2685, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressHashes` (r:0 w:1)
	/// Proof: `Address::AddressHashes` (`max_values`: None, `max_size`: Some(238), added: 2713, mode: `MaxEncodedLen`)
	fn set_address() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `20929`
		//  Estimated: `649945`
		// Minimum execution time: 90_000_000 picoseconds.
		Weight::from_parts(92_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(9))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
	/// Storage: `PublicManage::Institutions` (r:1 w:0)
	/// Proof: `PublicManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PrivateManage::Institutions` (r:1 w:0)
	/// Proof: `PrivateManage::Institutions` (`max_values`: None, `max_size`: Some(773), added: 3248, mode: `MaxEncodedLen`)
	/// Storage: `PublicAdmins::AdminAccounts` (r:1 w:0)
	/// Proof: `PublicAdmins::AdminAccounts` (`max_values`: None, `max_size`: Some(646480), added: 648955, mode: `MaxEncodedLen`)
	/// Storage: `Genesis::Phase` (r:1 w:0)
	/// Proof: `Genesis::Phase` (`max_values`: Some(1), `max_size`: Some(1), added: 496, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoles` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoles` (`max_values`: None, `max_size`: Some(362), added: 2837, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRoleAssignments` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRoleAssignments` (`max_values`: None, `max_size`: Some(539152), added: 541627, mode: `MaxEncodedLen`)
	/// Storage: `PublicManage::InstitutionRolePermissions` (r:1 w:0)
	/// Proof: `PublicManage::InstitutionRolePermissions` (`max_values`: None, `max_size`: Some(35205), added: 37680, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressVersions` (r:1 w:1)
	/// Proof: `Address::AddressVersions` (`max_values`: None, `max_size`: Some(210), added: 2685, mode: `MaxEncodedLen`)
	/// Storage: `Address::CatalogVersion` (r:1 w:0)
	/// Proof: `Address::CatalogVersion` (`max_values`: Some(1), `max_size`: Some(33), added: 528, mode: `MaxEncodedLen`)
	/// Storage: `Address::AddressHashes` (r:0 w:1)
	/// Proof: `Address::AddressHashes` (`max_values`: None, `max_size`: Some(238), added: 2713, mode: `MaxEncodedLen`)
	fn remove_address() -> Weight {
		// Proof Size summary in bytes:
		//  Measured:  `21161`
		//  Estimated: `649945`
		// Minimum execution time: 92_000_000 picoseconds.
		Weight::from_parts(95_000_000, 0)
			.saturating_add(Weight::from_parts(0, 649945))
			.saturating_add(RocksDbWeight::get().reads(9))
			.saturating_add(RocksDbWeight::get().writes(2))
	}
}
