//! 保存地址目录版本和变更摘要，授权执行地址更新并发出事件。 / Save the address directory version and change summary, authorize the address update and issue the event.

#![cfg_attr(not(feature = "std"), no_std)]
//! 地址变更上链模块。 / Address change on-chain module.
//!
//! 本 pallet 不保存完整行政区地址库,只保存当前地址目录版本、当前地址哈希 / This pallet does not save the complete address library of the administrative region, only the current address directory version and the current address hash.
//! 和地址变更事件。完整地址库仍由 OnChina 本地 `china.sqlite` 保存,节点通过链上事件 / And the address change event. The complete address database is still saved by OnChina's local `china.sqlite`, and the node passes through on-chain events.
//! 对单条地址做增删改同步。 / Add, delete, modify and synchronize a single address.

pub use pallet::*;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
pub mod benchmarks;
pub mod weights;

/// 地址变更发起注册局的机构唯一 CID。 / The address change is the only CID of the institution that initiated the registry.
pub type ActorCidNumber =
    frame_support::BoundedVec<u8, frame_support::pallet_prelude::ConstU32<32>>;
pub type ActorRoleCode = frame_support::BoundedVec<u8, frame_support::pallet_prelude::ConstU32<64>>;

/// 地址更新权限抽象。 / Abstract of address update permissions.
///
/// FRG/CREG 的省市授权规则由 runtime 统一实现,本 pallet 不直接依赖 / The provincial and municipal authorization rules of FRG/CREG are unified by runtime, and this pallet does not directly depend on
/// 由 Runtime 统一核验机构岗位和身份绑定，地址模块复用该权限入口。 / The position and identity of the verification agency are bound by Runtime, and the address module reuses the permission entrance.
pub trait AddressUpdateAuthority<AccountId> {
    fn can_update_catalog(
        who: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        action_code: u32,
    ) -> bool;

    // 链上授权接口必须逐字段接收行为主体和行政区范围，不能为通过 lint 改变协议形状。 / The on-chain authorization interface must receive the subject of the behavior and the scope of the administrative region by field, and cannot change the shape of the protocol through lint.
    fn can_update_address(
        who: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        province_code: &[u8],
        city_code: &[u8],
        action_code: u32,
    ) -> bool;

    /// 仅为基准临时环境准备真实授权主体；原调用仍执行上述权限检查。 / Only prepare the real authorized subject for the benchmark temporary environment; the original call still performs the above permission check.
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_authority(action_code: u32) -> Option<benchmarks::Authority<AccountId>>;
}

impl<AccountId> AddressUpdateAuthority<AccountId> for () {
    fn can_update_catalog(
        _who: &AccountId,
        _actor_cid_number: &[u8],
        _actor_role_code: &[u8],
        _action_code: u32,
    ) -> bool {
        false
    }

    fn can_update_address(
        _who: &AccountId,
        _actor_cid_number: &[u8],
        _actor_role_code: &[u8],
        _province_code: &[u8],
        _city_code: &[u8],
        _action_code: u32,
    ) -> bool {
        false
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_authority(_action_code: u32) -> Option<benchmarks::Authority<AccountId>> {
        // 无授权实现始终拒绝，不能提供可成功执行调用的基准主体。 / Unauthorized implementation is always rejected, and the reference subject that can successfully execute the call cannot be provided.
        None
    }
}

#[frame_support::pallet]
pub mod pallet {
    // FRAME 宏在本模块层生成 Call 分发代码,其参数数由 extrinsic 载荷决定; / The FRAME macro generates a Call distribution code at this module layer, and the number of parameters is determined by the extrinsic load;
    // per-fn 与 call 块级 allow 都够不到那段生成代码,故放宽范围收敛到本 pallet 模块, / Both per-fn and call block-level allow can't reach the generated code, so the range of relaxation converges to this pallet module.
    // 不扩到整个 crate —— 模块外的辅助函数参数过多仍会被 lint 抓出。 / Do not expand to the whole crate - too many auxiliary function parameters outside the module will still be caught by lint.
    #![allow(clippy::too_many_arguments)]
    use super::{ActorCidNumber, ActorRoleCode, AddressUpdateAuthority};
    use crate::weights::WeightInfo;
    use frame_support::{ensure, pallet_prelude::*};
    use frame_system::pallet_prelude::*;
    use sp_runtime::traits::Hash;
    use sp_std::vec::Vec;

    const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    pub type CodeOf<T> = BoundedVec<u8, <T as Config>::MaxCodeLen>;
    pub type VersionOf<T> = BoundedVec<u8, <T as Config>::MaxVersionLen>;
    pub type AddressNameCodeOf<T> = BoundedVec<u8, <T as Config>::MaxAddressNameCodeLen>;
    pub type AddressLocalNoOf<T> = BoundedVec<u8, <T as Config>::MaxAddressLocalNoLen>;
    pub type AddressNameOf<T> = BoundedVec<u8, <T as Config>::MaxAddressNameLen>;
    pub type AddressDetailOf<T> = BoundedVec<u8, <T as Config>::MaxAddressDetailLen>;
    pub type AddressNameKeyOf<T> = (CodeOf<T>, CodeOf<T>, CodeOf<T>, AddressNameCodeOf<T>);
    pub type AddressKeyOf<T> = (
        CodeOf<T>,
        CodeOf<T>,
        CodeOf<T>,
        AddressNameCodeOf<T>,
        AddressLocalNoOf<T>,
        AddressDetailOf<T>,
    );

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        /// 注册局地址更新权限判断入口。 / Registry address update permission judgment entrance.
        type AddressAuthority: AddressUpdateAuthority<Self::AccountId>;
        /// 权重只归本pallet，授权读取包括在真实调用中测量。 / The weight is only attributed to the pallet, and the authorized reading includes measurement in the real call.
        type WeightInfo: crate::weights::WeightInfo;

        /// 省/市/镇编码最大字节长度。 / The maximum byte length of the province/city/town code.
        #[pallet::constant]
        type MaxCodeLen: Get<u32>;
        /// 行政区数据库版本号最大字节长度,例如 `v1.0.1`。 / The maximum byte length of the administrative database version number, such as `v1.0.1`.
        #[pallet::constant]
        type MaxVersionLen: Get<u32>;
        /// 地址名称编号固定 3 位。 / The address name number is fixed to 3 digits.
        #[pallet::constant]
        type MaxAddressNameCodeLen: Get<u32>;
        /// 地址局部编号固定 4 位,也允许为空。 / The partial number of the address is fixed to 4 digits, and it is also allowed to be empty.
        #[pallet::constant]
        type MaxAddressLocalNoLen: Get<u32>;
        /// 镇下地址名称最大字节长度。 / The maximum byte length of the address name under the town.
        #[pallet::constant]
        type MaxAddressNameLen: Get<u32>;
        /// 详细地址最大字节长度。 / The maximum byte length of the detailed address.
        #[pallet::constant]
        type MaxAddressDetailLen: Get<u32>;
    }

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 当前行政区地址库版本号。 / The version number of the address library of the current administrative region.
    #[pallet::storage]
    pub type CatalogVersion<T: Config> = StorageValue<_, VersionOf<T>, OptionQuery>;

    /// 当前行政区地址库整体哈希。 / The overall hash of the current administrative district address library.
    #[pallet::storage]
    pub type CatalogHash<T: Config> = StorageValue<_, T::Hash, OptionQuery>;

    /// 地址名称当前版本。 / The current version of the address name.
    #[pallet::storage]
    pub type AddressNameVersions<T: Config> =
        StorageMap<_, Blake2_128Concat, AddressNameKeyOf<T>, u32, ValueQuery>;

    /// 地址名称当前内容哈希。 / Address name current content hash.
    #[pallet::storage]
    pub type AddressNameHashes<T: Config> =
        StorageMap<_, Blake2_128Concat, AddressNameKeyOf<T>, T::Hash, OptionQuery>;

    /// 完整地址当前版本。 / The current version of the full address.
    #[pallet::storage]
    pub type AddressVersions<T: Config> =
        StorageMap<_, Blake2_128Concat, AddressKeyOf<T>, u32, ValueQuery>;

    /// 完整地址当前内容哈希。 / The current content hash of the full address.
    #[pallet::storage]
    pub type AddressHashes<T: Config> =
        StorageMap<_, Blake2_128Concat, AddressKeyOf<T>, T::Hash, OptionQuery>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        CatalogVersionSet {
            actor_cid_number: ActorCidNumber,
            catalog_version: VersionOf<T>,
            catalog_hash: T::Hash,
        },
        AddressNameSet {
            actor_cid_number: ActorCidNumber,
            province_code: CodeOf<T>,
            city_code: CodeOf<T>,
            town_code: CodeOf<T>,
            address_name_code: AddressNameCodeOf<T>,
            address_name: AddressNameOf<T>,
            catalog_version: Option<VersionOf<T>>,
            address_version: u32,
            address_hash: T::Hash,
        },
        AddressNameRemoved {
            actor_cid_number: ActorCidNumber,
            province_code: CodeOf<T>,
            city_code: CodeOf<T>,
            town_code: CodeOf<T>,
            address_name_code: AddressNameCodeOf<T>,
            catalog_version: Option<VersionOf<T>>,
            address_version: u32,
        },
        AddressSet {
            actor_cid_number: ActorCidNumber,
            province_code: CodeOf<T>,
            city_code: CodeOf<T>,
            town_code: CodeOf<T>,
            address_name_code: AddressNameCodeOf<T>,
            address_local_no: AddressLocalNoOf<T>,
            address_detail: AddressDetailOf<T>,
            catalog_version: Option<VersionOf<T>>,
            address_version: u32,
            address_hash: T::Hash,
        },
        AddressRemoved {
            actor_cid_number: ActorCidNumber,
            province_code: CodeOf<T>,
            city_code: CodeOf<T>,
            town_code: CodeOf<T>,
            address_name_code: AddressNameCodeOf<T>,
            address_local_no: AddressLocalNoOf<T>,
            address_detail: AddressDetailOf<T>,
            catalog_version: Option<VersionOf<T>>,
            address_version: u32,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        Unauthorized,
        EmptyCode,
        FieldTooLong,
        EmptyCatalogVersion,
        InvalidAddressNameCode,
        InvalidAddressLocalNo,
        EmptyAddressName,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 设置行政区地址库版本号和整体哈希。 / Set the version number and overall hash of the administrative district address library.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::set_catalog_version())]
        pub fn set_catalog_version(
            origin: OriginFor<T>,
            actor_cid_number: ActorCidNumber,
            actor_role_code: ActorRoleCode,
            catalog_version: Vec<u8>,
            catalog_hash: T::Hash,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let catalog_version = Self::bounded_version(catalog_version)?;
            ensure!(
                T::AddressAuthority::can_update_catalog(
                    &who,
                    actor_cid_number.as_slice(),
                    actor_role_code.as_slice(),
                    0,
                ),
                Error::<T>::Unauthorized
            );

            CatalogVersion::<T>::put(&catalog_version);
            CatalogHash::<T>::put(catalog_hash);
            Self::deposit_event(Event::CatalogVersionSet {
                actor_cid_number,
                catalog_version,
                catalog_hash,
            });
            Ok(())
        }

        /// 新增或修改镇下地址名称。 / Add or modify the address name under the town.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::set_address_name())]
        pub fn set_address_name(
            origin: OriginFor<T>,
            actor_cid_number: ActorCidNumber,
            actor_role_code: ActorRoleCode,
            province_code: Vec<u8>,
            city_code: Vec<u8>,
            town_code: Vec<u8>,
            address_name_code: Vec<u8>,
            address_name: Vec<u8>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let (province_code, city_code, town_code, address_name_code) =
                Self::name_key_parts(province_code, city_code, town_code, address_name_code)?;
            let address_name = Self::bounded_address_name(address_name)?;
            Self::ensure_authority(
                &who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                &province_code,
                &city_code,
                1,
            )?;

            let key = (
                province_code.clone(),
                city_code.clone(),
                town_code.clone(),
                address_name_code.clone(),
            );
            let address_version = AddressNameVersions::<T>::get(&key).saturating_add(1);
            let address_hash = T::Hashing::hash_of(&(
                b"address-name".as_slice(),
                &key,
                &address_name,
                address_version,
            ));
            AddressNameVersions::<T>::insert(&key, address_version);
            AddressNameHashes::<T>::insert(&key, address_hash);
            Self::deposit_event(Event::AddressNameSet {
                actor_cid_number,
                province_code,
                city_code,
                town_code,
                address_name_code,
                address_name,
                catalog_version: CatalogVersion::<T>::get(),
                address_version,
                address_hash,
            });
            Ok(())
        }

        /// 删除镇下地址名称。 / Delete the address name under the town.
        #[pallet::call_index(2)]
        #[pallet::weight(<T as Config>::WeightInfo::remove_address_name())]
        pub fn remove_address_name(
            origin: OriginFor<T>,
            actor_cid_number: ActorCidNumber,
            actor_role_code: ActorRoleCode,
            province_code: Vec<u8>,
            city_code: Vec<u8>,
            town_code: Vec<u8>,
            address_name_code: Vec<u8>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let (province_code, city_code, town_code, address_name_code) =
                Self::name_key_parts(province_code, city_code, town_code, address_name_code)?;
            Self::ensure_authority(
                &who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                &province_code,
                &city_code,
                2,
            )?;

            let key = (
                province_code.clone(),
                city_code.clone(),
                town_code.clone(),
                address_name_code.clone(),
            );
            let address_version = AddressNameVersions::<T>::get(&key).saturating_add(1);
            AddressNameVersions::<T>::insert(&key, address_version);
            AddressNameHashes::<T>::remove(&key);
            Self::deposit_event(Event::AddressNameRemoved {
                actor_cid_number,
                province_code,
                city_code,
                town_code,
                address_name_code,
                catalog_version: CatalogVersion::<T>::get(),
                address_version,
            });
            Ok(())
        }

        /// 新增或修改完整地址。 / Add or modify the full address.
        #[pallet::call_index(3)]
        #[pallet::weight(<T as Config>::WeightInfo::set_address())]
        // extrinsic 参数顺序属于链上编码契约，不能为通过 lint 合并成另一种载荷。 / The extrinsic parameter order belongs to the on-chain coding contract and cannot be combined into another load through lint.
        pub fn set_address(
            origin: OriginFor<T>,
            actor_cid_number: ActorCidNumber,
            actor_role_code: ActorRoleCode,
            province_code: Vec<u8>,
            city_code: Vec<u8>,
            town_code: Vec<u8>,
            address_name_code: Vec<u8>,
            address_local_no: Vec<u8>,
            address_detail: Vec<u8>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let key = Self::address_key(
                province_code,
                city_code,
                town_code,
                address_name_code,
                address_local_no,
                address_detail,
            )?;
            Self::ensure_authority(
                &who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                &key.0,
                &key.1,
                3,
            )?;

            let address_version = AddressVersions::<T>::get(&key).saturating_add(1);
            let address_hash = T::Hashing::hash_of(&(b"address".as_slice(), &key, address_version));
            AddressVersions::<T>::insert(&key, address_version);
            AddressHashes::<T>::insert(&key, address_hash);
            Self::deposit_event(Event::AddressSet {
                actor_cid_number,
                province_code: key.0,
                city_code: key.1,
                town_code: key.2,
                address_name_code: key.3,
                address_local_no: key.4,
                address_detail: key.5,
                catalog_version: CatalogVersion::<T>::get(),
                address_version,
                address_hash,
            });
            Ok(())
        }

        /// 删除完整地址。 / Delete the full address.
        #[pallet::call_index(4)]
        #[pallet::weight(<T as Config>::WeightInfo::remove_address())]
        pub fn remove_address(
            origin: OriginFor<T>,
            actor_cid_number: ActorCidNumber,
            actor_role_code: ActorRoleCode,
            province_code: Vec<u8>,
            city_code: Vec<u8>,
            town_code: Vec<u8>,
            address_name_code: Vec<u8>,
            address_local_no: Vec<u8>,
            address_detail: Vec<u8>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let key = Self::address_key(
                province_code,
                city_code,
                town_code,
                address_name_code,
                address_local_no,
                address_detail,
            )?;
            Self::ensure_authority(
                &who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                &key.0,
                &key.1,
                4,
            )?;

            let address_version = AddressVersions::<T>::get(&key).saturating_add(1);
            AddressVersions::<T>::insert(&key, address_version);
            AddressHashes::<T>::remove(&key);
            Self::deposit_event(Event::AddressRemoved {
                actor_cid_number,
                province_code: key.0,
                city_code: key.1,
                town_code: key.2,
                address_name_code: key.3,
                address_local_no: key.4,
                address_detail: key.5,
                catalog_version: CatalogVersion::<T>::get(),
                address_version,
            });
            Ok(())
        }
    }

    impl<T: Config> Pallet<T> {
        fn ensure_authority(
            who: &T::AccountId,
            actor_cid_number: &[u8],
            actor_role_code: &[u8],
            province_code: &[u8],
            city_code: &[u8],
            action_code: u32,
        ) -> DispatchResult {
            ensure!(
                T::AddressAuthority::can_update_address(
                    who,
                    actor_cid_number,
                    actor_role_code,
                    province_code,
                    city_code,
                    action_code,
                ),
                Error::<T>::Unauthorized
            );
            Ok(())
        }

        fn bounded_code(raw: Vec<u8>) -> Result<CodeOf<T>, Error<T>> {
            ensure!(!raw.is_empty(), Error::<T>::EmptyCode);
            raw.try_into().map_err(|_| Error::<T>::FieldTooLong)
        }

        fn bounded_version(raw: Vec<u8>) -> Result<VersionOf<T>, Error<T>> {
            ensure!(!raw.is_empty(), Error::<T>::EmptyCatalogVersion);
            raw.try_into().map_err(|_| Error::<T>::FieldTooLong)
        }

        fn bounded_address_name(raw: Vec<u8>) -> Result<AddressNameOf<T>, Error<T>> {
            ensure!(!raw.is_empty(), Error::<T>::EmptyAddressName);
            raw.try_into().map_err(|_| Error::<T>::FieldTooLong)
        }

        fn is_ascii_digits(raw: &[u8]) -> bool {
            raw.iter().all(|b| b.is_ascii_digit())
        }

        fn bounded_address_name_code(raw: Vec<u8>) -> Result<AddressNameCodeOf<T>, Error<T>> {
            ensure!(
                raw.len() == 3 && raw.as_slice() != b"000" && Self::is_ascii_digits(&raw),
                Error::<T>::InvalidAddressNameCode
            );
            raw.try_into().map_err(|_| Error::<T>::FieldTooLong)
        }

        fn bounded_address_local_no(raw: Vec<u8>) -> Result<AddressLocalNoOf<T>, Error<T>> {
            ensure!(
                raw.is_empty()
                    || (raw.len() == 4 && raw.as_slice() != b"0000" && Self::is_ascii_digits(&raw)),
                Error::<T>::InvalidAddressLocalNo
            );
            raw.try_into().map_err(|_| Error::<T>::FieldTooLong)
        }

        fn bounded_address_detail(raw: Vec<u8>) -> Result<AddressDetailOf<T>, Error<T>> {
            raw.try_into().map_err(|_| Error::<T>::FieldTooLong)
        }

        fn name_key_parts(
            province_code: Vec<u8>,
            city_code: Vec<u8>,
            town_code: Vec<u8>,
            address_name_code: Vec<u8>,
        ) -> Result<AddressNameKeyOf<T>, Error<T>> {
            Ok((
                Self::bounded_code(province_code)?,
                Self::bounded_code(city_code)?,
                Self::bounded_code(town_code)?,
                Self::bounded_address_name_code(address_name_code)?,
            ))
        }

        fn address_key(
            province_code: Vec<u8>,
            city_code: Vec<u8>,
            town_code: Vec<u8>,
            address_name_code: Vec<u8>,
            address_local_no: Vec<u8>,
            address_detail: Vec<u8>,
        ) -> Result<AddressKeyOf<T>, Error<T>> {
            let (province_code, city_code, town_code, address_name_code) =
                Self::name_key_parts(province_code, city_code, town_code, address_name_code)?;
            Ok((
                province_code,
                city_code,
                town_code,
                address_name_code,
                Self::bounded_address_local_no(address_local_no)?,
                Self::bounded_address_detail(address_detail)?,
            ))
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
