//! 维护创世与运行阶段、开发者升级开关及创世常量，并执行创世播种。 / Maintain the creation and operation stage, developer upgrade switches and creation constants, and execute creation sowing.

pub use pallet::*;

// 开发者直升检查接口 DeveloperUpgradeCheck。 / ─── DeveloperUpgradeCheck trait ────────────────────────────────────────────
// 供 upgrade 通过关联类型读取开发者直升开关，不硬耦合。 / For upgrade to read the developer's helicopter switch through the associated type, without hard coupling.
pub trait DeveloperUpgradeCheck {
    /// 开发者直升是否启用。 / Whether the developer helicopter is enabled.
    fn is_enabled() -> bool;
}

/// Build institution records through their owning pallets after identity initialization.
pub trait GenesisInstitutionSeeder {
    /// 执行创世机构/管理员 seeding。 / Execute the creation agency/administrator seeding.
    fn seed();
}

#[frame_support::pallet]
pub mod pallet {
    use alloc::vec::Vec;
    use frame_support::pallet_prelude::*;

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::config]
    pub trait Config: frame_system::Config {
        type WeightInfo: super::WeightInfo;

        /// 创世宣言和国名宣言的最大字节长度。 / The maximum byte length of the Creation Manifesto and the National Declaration.
        #[pallet::constant]
        type MaxDeclarationLen: Get<u32>;

        /// 创世机构/管理员 seeding 注入(治理存储写入从本 Config 解耦,由 runtime 提供实现)。 / Genesis agency/administrator seeding injection (governance storage writing is decoupled from this Config and implemented by runtime).
        type InstitutionSeeder: super::GenesisInstitutionSeeder;
    }

    // ─── 类型 ────────────────────────────────────────────────────────────── / ─── Type ──────────────────────────────────────────────────

    /// 链运行阶段：Genesis（创世期）或 Operation（运行期）。 / Chain operation stage: Genesis or Operation.
    #[derive(
        Encode,
        Decode,
        DecodeWithMemTracking,
        Clone,
        PartialEq,
        Eq,
        Debug,
        TypeInfo,
        MaxEncodedLen,
        Default,
    )]
    pub enum ChainPhase {
        /// 创世期：开发者可直接升级 runtime。 / Creation period: Developers can directly upgrade runtime.
        #[default]
        Genesis,
        /// 运行期：开发者直升永久关闭，升级必须走治理授权。 / Running period: The developer helicopter is permanently closed, and the upgrade must be authorized by governance.
        Operation,
    }

    // ─── Storage: 链阶段 ───────────────────────────────────────────────── / ─── Storage: Chain stage ────────────────────────────────────────

    /// 当前链阶段。创世默认 Genesis。 / The current chain stage. Genesis defaults to Genesis.
    #[pallet::storage]
    #[pallet::getter(fn phase)]
    pub type Phase<T> = StorageValue<_, ChainPhase, ValueQuery>;

    /// 开发者直升 runtime 开关。创世默认 true（开启）。 / Developer helicopter runtime switch. Genesis defaults to true (on).
    #[pallet::storage]
    #[pallet::getter(fn developer_upgrade_enabled)]
    pub type DeveloperUpgradeEnabled<T> = StorageValue<_, bool, ValueQuery, DefaultDevUpgrade>;

    /// 开发者直升默认值。 / The developer helicopter upgrades the default value.
    pub struct DefaultDevUpgrade;
    impl Get<bool> for DefaultDevUpgrade {
        fn get() -> bool {
            true
        }
    }

    // ─── Storage: 创世常量 ─────────────────────────────────────────────── / ─── Storage: Genesis constant ──────────────────────────────────────────

    /// 创世宣言。 / Creation Manifesto.
    #[pallet::storage]
    #[pallet::getter(fn citizens_declaration)]
    pub type CitizensDeclaration<T: Config> =
        StorageValue<_, BoundedVec<u8, T::MaxDeclarationLen>, ValueQuery>;

    /// 公民宣言。 / Civil Declaration.
    #[pallet::storage]
    #[pallet::getter(fn country_declaration)]
    pub type CountryDeclaration<T: Config> =
        StorageValue<_, BoundedVec<u8, T::MaxDeclarationLen>, ValueQuery>;

    /// 创世人口。 / Genesis population.
    #[pallet::storage]
    #[pallet::getter(fn citizen_max)]
    pub type CitizenMax<T> = StorageValue<_, u64, ValueQuery>;

    // 创世配置。 / ─── Genesis Config ─────────────────────────────────────────────────

    #[pallet::genesis_config]
    #[derive(frame_support::DefaultNoBound)]
    pub struct GenesisConfig<T: Config> {
        /// 创世宣言（UTF-8 字节）。 / Creation Manifesto (UTF-8 bytes).
        pub citizens_declaration: Vec<u8>,
        /// 公民宣言（UTF-8 字节）。 / Civil Declaration (UTF-8 bytes).
        pub country_declaration: Vec<u8>,
        /// 创世人口。 / Genesis population.
        pub citizen_max: u64,
        #[serde(skip)]
        pub _phantom: core::marker::PhantomData<T>,
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            let citizens: BoundedVec<u8, T::MaxDeclarationLen> = self
                .citizens_declaration
                .clone()
                .try_into()
                .expect("创世宣言超出 MaxDeclarationLen");
            let country: BoundedVec<u8, T::MaxDeclarationLen> = self
                .country_declaration
                .clone()
                .try_into()
                .expect("公民宣言超出 MaxDeclarationLen");
            CitizensDeclaration::<T>::put(citizens);
            CountryDeclaration::<T>::put(country);
            CitizenMax::<T>::put(self.citizen_max);
            <T::InstitutionSeeder as super::GenesisInstitutionSeeder>::seed();
        }
    }

    // 本 pallet 无公开调用，链阶段由 Runtime 的最终性切换逻辑更新。 / This pallet has no dispatchable calls. The Runtime finality transition updates the chain phase.
}

// ─── DeveloperUpgradeCheck 实现 ──────────────────────────────────────────── / ─── DeveloperUpgradeCheck Realization ────────────────────────────────────
impl<T: pallet::Config> DeveloperUpgradeCheck for pallet::Pallet<T> {
    fn is_enabled() -> bool {
        // 开发者直升是创世/开发期专属能力。硬连线到链阶段:一旦进入 Operation / Developer helicopter is the exclusive ability of the creation/development period. Hard connection to the chain stage: once entering Operation
        // (由正式上线那次 runtime 升级的迁移把 Phase 翻到 Operation)即自动拒绝, / (The migration of the runtime upgrade of the official launch turns Phase to Operation) is automatically rejected,
        // 不依赖任何人记得同步翻 DeveloperUpgradeEnabled 开关(fail-safe)。 / Don't rely on anyone to remember to turn the DeveloperUpgradeEnabled switch synchronously (fail-safe).
        pallet::DeveloperUpgradeEnabled::<T>::get()
            && pallet::Phase::<T>::get() != pallet::ChainPhase::Operation
    }
}

// genesis 无 extrinsic，WeightInfo 为空实现。 / Genesis has no extrinsic, and WeightInfo is empty implementation.

pub trait WeightInfo {}

pub struct SubstrateWeight<T>(core::marker::PhantomData<T>);

impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {}

impl WeightInfo for () {}

// 下面的创世预设代码沿用上游许可。 / The genesis preset code below retains its upstream license.
// This file is part of Substrate.

// Copyright (C) Parity Technologies (UK) Ltd.
// SPDX-License-Identifier: Apache-2.0

// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
// 	http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use alloc::vec;
use alloc::vec::Vec;
use frame_support::traits::BuildGenesisConfig;
use sp_genesis_builder::PresetId;

#[cfg(feature = "chain-spec")]
use codec::{DecodeAll, Encode};
#[cfg(feature = "chain-spec")]
use crate::{
    cid::country::country_cb::COUNTRY_CB,
    core_const::CC58_FORMAT,
    genesis::{CITIZENS, COUNTRY, GENESIS_CITIZEN_MAX},
};
#[cfg(feature = "chain-spec")]
use sc_chain_spec::{ChainSpec as _, GenericChainSpec, NoExtension};
#[cfg(feature = "chain-spec")]
use serde_json::{json, Value};
#[cfg(feature = "chain-spec")]
use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};

/// 冻结链规是历史拨付、初始绑定和公钥的唯一宿主资料来源。 / The frozen chain is the only host source of historical allocation, initial binding and public key.
#[cfg(feature = "chain-spec")]
pub fn frozen_chain_spec() -> &'static [u8] {
    include_bytes!("../../../chains/citizenchain-cn.json")
}

#[cfg(feature = "chain-spec")]
struct FrozenInputs {
    patch: Value,
    registered_keys: Vec<(Vec<u8>, [u8; 32])>,
}

#[cfg(feature = "chain-spec")]
fn frozen_inputs() -> &'static FrozenInputs {
    static DATA: std::sync::OnceLock<FrozenInputs> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let document: Value =
            serde_json::from_slice(frozen_chain_spec()).expect("冻结链规 JSON 可解析");
        let patch = document
            .pointer("/genesis/runtimeGenesis/patch")
            .expect("冻结链规包含创世配置")
            .clone();
        // 使用冻结文件内原始 WASM 的存储读取，与节点加载同一份历史资料。 / Use the storage reading of the original WASM in the frozen file to load the same historical data as the node.
        let spec = GenericChainSpec::<NoExtension>::from_json_bytes(frozen_chain_spec())
            .expect("冻结链规可解析");
        let storage = spec
            .as_storage_builder()
            .build_storage()
            .expect("读取冻结原始状态");
        let current =
            frame_support::storage::storage_prefix(b"GrandpaKeyChange", b"CurrentGrandpaKeys");
        let reverse =
            frame_support::storage::storage_prefix(b"GrandpaKeyChange", b"GrandpaKeyOwnerByKey");
        let mut registered_keys = Vec::with_capacity(COUNTRY_CB.len());
        for entry in COUNTRY_CB {
            let cid = entry.cid_number.as_bytes().to_vec();
            let encoded_cid = cid.encode();
            let mut key = current.to_vec();
            key.extend_from_slice(&sp_io::hashing::blake2_128(&encoded_cid));
            key.extend_from_slice(&encoded_cid);
            let value = storage.top.get(&key).expect("冻结机构公钥索引完整");
            let public =
                <[u8; 32]>::decode_all(&mut value.as_slice()).expect("冻结公钥 SCALE 正确");
            let mut owner = reverse.to_vec();
            owner.extend_from_slice(&sp_io::hashing::blake2_128(&public));
            owner.extend_from_slice(&public);
            assert_eq!(
                storage.top.get(&owner),
                Some(&encoded_cid),
                "冻结公钥反向索引一致"
            );
            registered_keys.push((cid, public));
        }
        FrozenInputs {
            patch,
            registered_keys,
        }
    })
}

/// 组装宿主预设。历史分配及身份保留冻结值，候选元数据使用现行注册名。 / Assemble the host preset. Historical allocation and identity retention freeze value, and the candidate metadata uses the current registration name.
#[cfg(feature = "chain-spec")]
pub fn genesis_config<G: BuildGenesisConfig + Default>() -> Value {
    let frozen = frozen_inputs();
    let allowed_recipients: Vec<_> = COUNTRY_CB
        .iter()
        .skip(1)
        .map(|entry| {
            sp_runtime::AccountId32::new(entry.main_account)
                .to_cc58check_with_version(Cc58AddressFormat::custom(CC58_FORMAT))
        })
        .collect();
    let mut genesis = serde_json::to_value(G::default()).expect("汇总预设可序列化");
    let root = genesis.as_object_mut().expect("汇总预设是 JSON 对象");
    for (target, source) in [
        ("balances", "balances"),
        ("grandpa", "grandpa"),
        ("identity", "citizenIdentity"),
    ] {
        let value = frozen.patch.get(source).expect("冻结预设字段完整");
        root.insert(target.into(), value.clone());
    }
    root.get_mut("manage")
        .and_then(Value::as_object_mut)
        .expect("现行预设包含 GRANDPA 公钥登记")
        .insert("registeredKeys".into(), json!(frozen.registered_keys));
    root.insert(
        "resolutionIssue".into(),
        json!({ "allowedRecipients": allowed_recipients }),
    );
    root.insert(
        "genesis".into(),
        json!({
            "citizensDeclaration": CITIZENS.as_bytes(),
            "countryDeclaration": COUNTRY.as_bytes(),
            "citizenMax": GENESIS_CITIZEN_MAX,
        }),
    );
    genesis
}

/// 返回指定预设的 JSON 字节；未知预设及未启用链规功能时保持返回 None。 / Returns the specified preset JSON byte; the unknown preset and builds without chain-spec support keeps returning None.
pub fn get_preset<G: BuildGenesisConfig + Default>(id: &PresetId) -> Option<Vec<u8>> {
    #[cfg(not(feature = "chain-spec"))]
    {
        let _ = id;
        return None;
    }

    #[cfg(feature = "chain-spec")]
    {
        let patch = match id.as_ref() {
            sp_genesis_builder::LOCAL_TESTNET_RUNTIME_PRESET => genesis_config::<G>(),
            _ => return None,
        };
        Some(
            serde_json::to_string(&patch)
                .unwrap_or_else(|error| {
                    panic!("serialization to json is expected to work: {error}")
                })
                .into_bytes(),
        )
    }
}

/// 列出支持的创世预设。 / List the supported creation presets.
pub fn preset_names() -> Vec<PresetId> {
    vec![PresetId::from(
        sp_genesis_builder::LOCAL_TESTNET_RUNTIME_PRESET,
    )]
}
