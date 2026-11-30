//! 维护创世与运行阶段、开发者升级开关及创世常量，并执行创世播种。 / Maintain the creation and operation stage, developer upgrade switches and creation constants, and execute creation sowing.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod config;
pub mod institution;
mod roles;
pub mod weights;

pub use pallet::*;

// 开发者直升检查接口 DeveloperUpgradeCheck。 / ─── DeveloperUpgradeCheck trait ────────────────────────────────────────────
// 供 upgrade 通过关联类型读取开发者直升开关，不硬耦合。 / For upgrade to read the developer's helicopter switch through the associated type, without hard coupling.
pub trait DeveloperUpgradeCheck {
    /// 开发者直升是否启用。 / Whether the developer helicopter is enabled.
    fn is_enabled() -> bool;
}

// 创世机构播种接口 GenesisInstitutionSeeder。 / ─── GenesisInstitutionSeeder trait ─────────────────────────────────────────
// 创世机构播种注入口。把「写入公私实体的机构与岗位定义」这件事 / The sowing injection of the creation body. The matter of "writing the definition of institutions and positions written into public and private entities"
// 从本 pallet 的 Config supertrait 解耦成 runtime 注入,消费者与本 pallet 单测因此 / From the Config supertrait of this pallet to runtime injection, consumers and this pallet are singlely tested, so
// 不必 mock 整套治理栈;seeding 逻辑仍在 institution::build,由 runtime 的实现调用。 / There is no need to mock the whole set of governance stacks; the seeding logic is still in institution::build, which is called by the implementation of runtime.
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
        type WeightInfo: crate::weights::WeightInfo;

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
            // 创世机构 seeding 通过注入执行(治理存储写入的宿主是 institution::build, / Genesis institution seeding executes through injection (the host of governance storage writing is institution::build,
            // 由 runtime 的 InstitutionSeeder 实现调用)。 / Called by the institutionSeeder of runtime).
            <T::InstitutionSeeder as super::GenesisInstitutionSeeder>::seed();
        }
    }

    // 本 pallet 不暴露 extrinsic。阶段切换仅通过 OnRuntimeUpgrade 迁移执行。 / This pallet does not expose extrinsic. Stage switching can only be performed through OnRuntimeUpgrade migration.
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

// ─── ChainPhaseCheck 实现 ─────────────────────────────────────────────────── / ─── ChainPhaseCheck Realization ─────────────────────────────────────────
// 供 admin/entity 层读运行期强制门控:管理员字段强制仅在 Operation 期生效。 / For admin/entity layer to read the mandatory gate during the runtime: the administrator field is mandatory and only effective during the Operation period.
// 阶段接口由 entitybase 定义，私权实体通过它保留既有运行期资料校验。 / The stage interface is defined by entitybase, through which the private right entity retains the existing running period data verification.
impl<T: pallet::Config> entitybase::ChainPhaseCheck for pallet::Pallet<T> {
    fn is_operation() -> bool {
        pallet::Phase::<T>::get() == pallet::ChainPhase::Operation
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
