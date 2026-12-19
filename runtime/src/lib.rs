//! 装配 Runtime、模块编号和原生版本。 / Assemble the Runtime, pallet indices and version.

#![cfg_attr(any(target_os = "none", not(any(feature = "std", feature = "host"))), no_std)]
#![recursion_limit = "256"]

extern crate alloc;

pub mod extrinsic;
pub mod mldsa;

macro_rules! chain_runtime {
    ($($item:item)*) => { $(#[cfg(feature = "chain-runtime")] $item )* };
}

chain_runtime! {
#[cfg(feature = "std")]
include!(concat!(env!("OUT_DIR"), "/wasm_binary.rs"));

pub mod apis;
#[cfg(feature = "runtime-benchmarks")]
mod benchmarks;
pub mod configs;
pub use multisig::PaymentRequest as InstitutionPaymentRequest;
mod ethereum;
mod migrations;
#[cfg(feature = "std")]
pub use migrations::guard_vote_engine_migration_target;
#[cfg(feature = "std")]
pub use migrations::history::{
    guard_assignments, guard_entity_names, guard_entity_versions, guard_institution,
    guard_institution_layout, guard_institution_state_layout, guard_entity_migration_state,
    guard_member_conversion, guard_migration_state,
    guard_migration_target, guard_migration_transition, guard_partial_assignments,
    guard_retired_key, guard_role, InstitutionLayout, MigrationPerson, MigrationState,
};

extern crate manage as manage_pallet;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;


use sp_runtime::{generic, traits::BlakeTwo256, MultiAddress};

/// SDK 外层类型参数；原生交易的认证只由 V5 认证扩展执行。 / SDK outer type parameters; the authentication of native transactions is only performed by V5 authentication extension.
pub type Signature = sp_runtime::MultiSignature;

/// 唯一链上账户标识：sr 公钥、PQ 公钥域隔离哈希或协议派生标识均为 32 字节。 / Unique on-chain account identification: sr public key, PQ public key domain isolation hash or protocol derived identification are all 32 bytes.
pub type AccountId = sp_runtime::AccountId32;

/// 账户余额。 / Balance of an account.
pub type Balance = u128;

/// 链中交易的索引。 / Index of a transaction in the chain.
pub type Nonce = u32;

/// 链使用的数据哈希。 / A hash of some data used by the chain.
pub type Hash = sp_core::H256;

/// 区块索引。 / An index to a block.
pub type BlockNumber = u32;

/// 描述账户的地址格式。 / The address format for describing accounts.
pub type TransactionAddress = MultiAddress<AccountId, ()>;

/// 此 Runtime 使用的区块头类型。 / Block header type as expected by this runtime.
pub type Header = generic::Header<BlockNumber, BlakeTwo256>;

/// 此 Runtime 使用的区块类型。 / Block type as expected by this runtime.
pub type Block = generic::Block<Header, UncheckedExtrinsic>;

/// 携带 Justification 最终性证明的签名区块。 / A Block signed with a Justification
pub type SignedBlock = generic::SignedBlock<Block>;

/// 此 Runtime 使用的 BlockId 类型。 / BlockId type as expected by this runtime.
pub type BlockId = generic::BlockId<Block>;

pub mod opaque {
    //! 节点使用的不透明区块与会话密钥。 / Opaque node blocks and session keys.

    use crate::BlockNumber;
    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;
    use sp_consensus_grandpa::AuthorityId as GrandpaId;
    use sp_runtime::impl_opaque_keys;
    use sp_runtime::{
        generic,
        traits::{BlakeTwo256, Hash as HashT},
    };

    pub use sp_runtime::OpaqueExtrinsic as UncheckedExtrinsic;

    /// 不透明区块头类型。 / Opaque block header type.
    pub type Header = generic::Header<BlockNumber, BlakeTwo256>;
    /// 不透明区块类型。 / Opaque block type.
    pub type Block = generic::Block<Header, UncheckedExtrinsic>;
    /// 不透明区块标识符类型。 / Opaque block identifier type.
    pub type BlockId = generic::BlockId<Block>;
    /// 不透明区块哈希类型。 / Opaque block hash type.
    pub type Hash = <BlakeTwo256 as HashT>::Output;

    impl_opaque_keys! {
        pub struct SessionKeys {
            pub grandpa: GrandpaId,
        }
    }
}

pub use ethereum::EthExtraImpl;
pub use extrinsic::{CheckNonStakeSender, NativeTxExtension, TxExtension, UncheckedExtrinsic};
#[cfg(feature = "std")]
pub use extrinsic::{Transaction, SigningMaterial};
#[cfg(feature = "std")]
pub use privateentity::self_registration as self_registration_contract;

#[cfg(feature = "std")]
use sp_version::NativeVersion;
use sp_version::RuntimeVersion;

pub use crosschain;
pub use pallet_asset_conversion;
pub use frame_system::Call as SystemCall;
pub use pallet_balances::Call as BalancesCall;
pub use pallet_timestamp::Call as TimestampCall;
#[cfg(any(feature = "std", test))]
pub use sp_runtime::BuildStorage;

// 有关 Runtime 版本管理的更多说明，请参见下方链接。
// To learn more about runtime versioning, see:
// https://docs.substrate.io/main-docs/build/upgrade#runtime-versioning
#[sp_version::runtime_version]
pub const VERSION: RuntimeVersion = RuntimeVersion {
    spec_name: alloc::borrow::Cow::Borrowed("citizenchain"),
    impl_name: alloc::borrow::Cow::Borrowed("citizenchain"),
    authoring_version: 0,
    // 运行时规范版本。只有原生 Runtime 与链上 Wasm 的 spec_name、spec_version 和 authoring_version 全部一致，全节点才会尝试以原生 Runtime 替代链上 Wasm 执行。
    // The version of the runtime specification. A full node will not attempt to use its native
    //   runtime in substitute for the on-chain Wasm runtime unless all of `spec_name`,
    //   `spec_version`, and `authoring_version` are the same between Wasm and native.
    // 当前 runtime 采用统一模块命名： / The current runtime adopts a unified module naming:
    // genesis /
    // publicentity / privateentity / personal / voteengine /
    // multisig / offchain / onchain /
    // 公民链版本政策：每次正式 Runtime 升级，spec_version 与 transaction_version / CitizenChain version policy: each official Runtime upgrade, spec_version and transaction_version
    // 分别在此前实际部署值上加1，钱包同步支持该次交易版本。 / Add 1 to the previous actual deployment value respectively, and the wallet supports the transaction version synchronously.
    // 编辑、测试或重复编译不递增；源码值不能替代升级前核对的实际链上版本。 / Editing, testing or repeated compilation is not incremental; the source code value cannot replace the actual on-chain version checked before upgrading.
    spec_version: 0,
    impl_version: 0,
    apis: apis::RUNTIME_API_VERSIONS,
    transaction_version: 0,
    system_version: 0,
};

pub const BLOCK_HASH_COUNT: BlockNumber = genesis::core_const::BLOCK_HASH_COUNT;

// 货币单位统一为“分”体系：1 表示 1 分，100 分 = 1 元。 / The monetary unit is unified as a "point" system: 1 means 1 point, and 100 points = 1 yuan.
pub const FEN: Balance = 1;
pub const YUAN: Balance = 100 * FEN;

// UNIT 别名指向 1 元（100 分）。 / The alias of UNIT points to 1 yuan (100 points).
pub const UNIT: Balance = YUAN;

/// 账户存在最小余额（单位：分），统一采用 genesis 制度常量。 / There is a minimum balance in the account (unit: points), and the genesis system constant is uniformly adopted.
pub const EXISTENTIAL_DEPOSIT: Balance = genesis::core_const::ACCOUNT_EXISTENTIAL_DEPOSIT;

/// 原生编译时用于标识此 Runtime 的版本信息。 / The version information used to identify this runtime when compiled natively.
#[cfg(feature = "std")]
pub fn native_version() -> NativeVersion {
    NativeVersion {
        runtime_version: VERSION,
        can_author_with: Default::default(),
    }
}

/// Executive 负责向各模块派发调用。 / Executive: handles dispatch to the various modules.
pub type Executive = frame_executive::Executive<
    Runtime,
    Block,
    frame_system::ChainContext<Runtime>,
    Runtime,
    AllPalletsWithSystem,
    (),
>;

// 组合先前已配置的 FRAME Pallet，构建 Runtime。 / Create the runtime by composing the FRAME pallets that were previously configured.
#[frame_support::runtime]
mod runtime {
    use pallet_assets::Instance1;

    #[runtime::runtime]
    #[runtime::derive(
        RuntimeCall,
        RuntimeEvent,
        RuntimeError,
        RuntimeOrigin,
        RuntimeFreezeReason,
        RuntimeHoldReason,
        RuntimeSlashReason,
        RuntimeLockId,
        RuntimeTask,
        RuntimeViewFunction
    )]
    pub struct Runtime;

    #[runtime::pallet_index(0)]
    pub type System = frame_system;

    #[runtime::pallet_index(1)]
    pub type Timestamp = pallet_timestamp;

    // 纯 PoW 出块 + GRANDPA 最终性。 / Pure PoW block + GRANDPA finality.
    #[runtime::pallet_index(2)]
    pub type Balances = pallet_balances;

    #[runtime::pallet_index(3)]
    pub type TransactionPayment = pallet_transaction_payment;

    #[runtime::pallet_index(14)]
    pub type Grandpa = pallet_grandpa;

    // 链上交易手续费模块：发出 FeePaid 事件，供客户端读取真实手续费 / On-chain transaction fee module: send a FeePaid event for the client to read the real handling fee
    #[runtime::pallet_index(4)]
    pub type Onchain = onchain::pallet;

    // 省储行利息模块：按年度给固定省储行账户发放质押利息 / Provincial Reserve Bank Interest Module: Issue pledge interest to fixed Provincial Reserve Bank accounts on an annual basis
    #[runtime::pallet_index(5)]
    pub type PrbBankIssue = prbbankissue;

    // 全节点发行模块：出块成功后发放固定铸块奖励 / Full-node distribution module: issue fixed casting rewards after the block is successfully issued
    #[runtime::pallet_index(6)]
    pub type FullnodeIssue = fullnodeissue;

    // 决议发行模块：完整承载提案、联合投票回调、发行执行与维护审计 / Resolution issuance module: complete carrying proposal, joint voting callback, issuance execution and maintenance audit
    #[runtime::pallet_index(8)]
    pub type ResolutionIssue = resolutionissue;

    // 投票引擎核心:Proposals/反向索引/状态机/快照/锁/清理共用基础设施 / Voting engine core: Proposals/reverse index/state machine/snapshot/lock/clean up shared infrastructure
    #[runtime::pallet_index(9)]
    pub type VoteEngine = voteengine;

    // 内部投票 sub-pallet：个人多签按管理员账户投票；机构按 VotePlan 岗位快照投票。 / Internal voting sub-pallet: individuals vote according to the administrator account; institutions vote according to the post snapshot of VotePlan.
    #[runtime::pallet_index(20)]
    pub type InternalVote = internalvote;

    // 联合投票：汇总机构岗位票并判定是否转交公民投票。 / Joint voting tallies institutional roles and decides whether to hand off to citizen voting.
    #[runtime::pallet_index(21)]
    pub type JointVote = jointvote;

    // 公民投票：承接联合提案转段及既有普选、互选。 / Citizen voting handles transferred joint proposals and existing popular and mutual elections.
    #[runtime::pallet_index(22)]
    pub type CitizenVote = citizenvote;

    // 链上公民身份：登记投票身份、参选身份并提供人口快照读取 / On-chain citizenship: register voting status, candidate status and provide population snapshot reading
    #[runtime::pallet_index(10)]
    pub type Identity = identity;

    // 公民发行：仅负责认证奖励发放 / Citizen issuance: only responsible for the issuance of certification rewards
    #[runtime::pallet_index(11)]
    pub type CitizenIssue = citizenissue;

    // 运行时升级治理模块：提案与联合投票通过后触发 set_code。 / Runtime upgrade governance module: trigger set_code after the proposal and joint vote are passed.
    #[runtime::pallet_index(12)]
    pub type Upgrade = upgrade;

    // 决议销毁治理模块：本机构内部投票通过后销毁本机构交易地址余额 / Resolution to destroy the governance module: destroy the balance of the transaction address of the institution after the internal vote of the institution
    #[runtime::pallet_index(13)]
    pub type Destroy = destroy;

    // GRANDPA 密钥治理模块：国家储委会/省储委会内部投票通过后替换 GRANDPA 投票公钥 / GRANDPA key governance module: replace GRANDPA voting public key after the internal vote of the National Reserve Board/Provincial Reserve Committee is passed
    #[runtime::pallet_index(15)]
    pub type manage = crate::manage_pallet;

    // 个人多签模块:创建/关闭及成员治理，用户自定义多签账户(无 CID 归属,creator_account_id+account_name 派生)。 / Personal multi-sign module: create/close and member governance, user-custom multi-sign account (no CID attribution, creator_account_id+account_name derived).
    #[runtime::pallet_index(7)]
    pub type Personal = personal;

    // 29号复用上游兑换模块；历史调用按所属父Runtime元数据解释。 / Use index 29 for upstream exchange; interpret historical calls with their parent Runtime metadata.
    #[runtime::pallet_index(29)]
    pub type AssetConversion = pallet_asset_conversion;

    // PoW 动态难度调整模块：每 600 块根据实际出块速度自动调整挖矿难度 / PoW dynamic difficulty adjustment module: every 600 blocks automatically adjust the mining difficulty according to the actual block speed
    #[runtime::pallet_index(16)]
    pub type Difficulty = difficulty;

    // 机构转账由账户管理员按人员 CID 逐笔签署。 / Account administrators sign each payment by person CID.
    #[runtime::pallet_index(17)]
    pub type Multisig = multisig;

    // 创世模块：存储创世期/运行期阶段、出块目标时间、开发者直升开关、创世常量 / Genesis module: storage creation period/running period, block target time, developer helicopter switch, creation constant
    #[runtime::pallet_index(18)]
    pub type Genesis = genesis::chain;

    // 链下交易清算模块：省储行即时清算、批量上链、绑定清算行、费率治理 / Under-chain transaction clearing module: Provincial Reserve Bank instant clearing, bulk on-chain, binding clearing line, rate governance
    #[runtime::pallet_index(19)]
    pub type Offchain = offchain::pallet;

    // 公民付。历史交易按执行区块父 Runtime 元数据解码。
    #[runtime::pallet_index(23)]
    pub type CitizenPay = citizenpay;

    // 多资产内核用于跨链资产映射。 / The asset ledger supports cross-chain asset representations.
    #[runtime::pallet_index(24)]
    pub type Assets = pallet_assets;

    // LP份额与外来货币使用独立实例，不混用资产编号。 / Keep LP shares in a separate instance from foreign currencies.
    #[runtime::pallet_index(37)]
    pub type PoolAssets = pallet_assets::Pallet<Runtime, Instance1>;

    // 立法院模块:法律结构化上链 + 修法走立法投票(立法与宪法协议)。业务壳,只承载法律数据与提案入口; / Legislative Yuan Module: Legal Structured On-Chain + Law Amendment Legislative Voting (Legislation And Constitutional Agreement). The business shell only carries legal data and proposal entrance;
    // 表决/计票/公投归属 legislatevote sub-pallet。 / Voting/counting/recommination belongs to legislatevote sub-pallet.
    #[runtime::pallet_index(25)]
    pub type Legislation = legislation;

    // 立法投票 sub-pallet:立法机构专属投票(单院/两院/特别案强制公投,立法与宪法协议)。 / Legislative voting sub-pallet: exclusive voting of the legislative body (single house/binal house/special case compulsory referendum, legislative and constitutional agreement).
    // 投票引擎「头等模式」PROPOSAL_KIND_LEGISLATION,共享核心共享基础,只本地存计票账本。 / VOTING ENGINE "FINAL MODE" PROPOSAL_KIND_LEGISLATION, SHARE THE CORE SHARING FOUNDATION, ONLY DEPOSIT THE VOTE LEDGER LOCALLY.
    #[runtime::pallet_index(26)]
    pub type LegislateVote = legislatevote;

    // 公民选举模块：用于公民选举公职人员，当前仅占位。 / Citizen Election Module: It is used for citizens to elect public officials, and it is currently only occupied.
    #[runtime::pallet_index(32)]
    pub type Election = election;

    // 经批准复用已退役27号；历史调用必须按执行父Runtime metadata解释。 / Approved reuse has been retired No. 27; the historical call must be interpreted according to the execution parent Runtime metadata.
    #[runtime::pallet_index(27)]
    pub type Utility = pallet_utility;

    // 复用退役28号；历史调用按所属父Runtime元数据解释。 / Reuse retired No. 28; the historical call is interpreted according to the parent Runtime metadata.
    #[runtime::pallet_index(28)]
    pub type CrossChain = crosschain;

    // 公权机构登记、账户、岗位、任免与治理。 / Public institution registration, accounts, roles, appointments and governance.
    #[runtime::pallet_index(30)]
    pub type PublicEntity = publicentity;

    // 私权机构登记、账户、岗位、任免与治理。 / Private institution registration, accounts, roles, appointments and governance.
    #[runtime::pallet_index(31)]
    pub type PrivateEntity = privateentity;

    // 索引 33 已随链上地址模块退役，保留空位。 / Index 33 remains reserved after address retirement.

    // 索引 34 已随 Square 退役，保留空位。 / Pallet index 34 is reserved after retiring Square.

    // 官方 Ethereum 执行模块。 / Official Ethereum execution module.
    #[runtime::pallet_index(35)]
    pub type Revive = pallet_revive;
}

#[cfg(test)]
mod tests;
}
