//! 清算行开户、资金进出及最终结算。个人余额由各行独立维护。
#![cfg_attr(not(feature = "std"), no_std)]

pub use batch_item::{Account, Approval, Debit, Debits, Item, PaymentProof, Recipient};
pub use pallet::*;
pub use entitybase::configuration::{ConfigurationSigner, ConfigurationState, RoleApproval};
use sp_std::vec::Vec;

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod weights;

// 扫码支付清算体系子模块。
pub mod offbank_check;
pub mod batch_item;
pub mod deposit;
pub mod fee_config;
pub mod nonce;
pub mod settlement;
pub mod solvency;

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::{
    pallet_prelude::*, traits::Currency, traits::StorageVersion, Blake2_128Concat,
};
use frame_system::pallet_prelude::*;
use scale_info::TypeInfo;
use sp_runtime::AccountId32;

/// 清算行公网 HTTPS 默认 443，也允许显式指定非特权端口。
pub const fn valid_offbank_port(port: u16) -> bool {
    port == 443 || port >= 1024
}

/// 清算行节点声明信息。
///
/// 一家清算行机构(cid_number)在链上声明其对外服务的全节点身份 + RPC 接入点。
/// 用于: / Used for:
/// - 公民 App 按机构 CID 读取银行 HTTPS 地址。
/// - citizenapp 校验对端 PeerId 防 DNS 劫持 / - citizenapp check the peer-end PeerId to prevent DNS hijacking
/// - node 网络面板统计 offbank_nodes 数量 / - node network panel statistics offbank_nodes number
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct OffbankNodeInfo<AccountId, BlockNumber> {
    /// libp2p PeerId 字符串(以 "12D3KooW" 开头,~52 字节)。 / Libp2p PeerId string (starting with "12D3KooW", ~52 bytes).
    pub peer_id: BoundedVec<u8, sp_core::ConstU32<64>>,
    /// 节点对外可达的 RPC 域名(不含 scheme/port,如 "l2.cmb.com.cn")。 / RPC domain name that the node can reach externally (excluding scheme/port, such as "l2.cmb.com.cn").
    pub rpc_domain: BoundedVec<u8, sp_core::ConstU32<128>>,
    /// 银行公网 HTTPS 端口，默认 443。
    pub rpc_port: u16,
    /// 注册时所在区块高度。 / The height of the block at the time of registration.
    pub registered_at: BlockNumber,
    /// 登记交易的发起钱包，承担注册本金和外层手续费。
    pub registrar_account_id: AccountId,
}

/// 全仓统一的机构 CID 上限；机构身份字段不得复用 PeerId 的 64 字节上限。 / The upper limit of institutional CID is unified for the whole warehouse; the 64-byte upper limit of PeerId shall not be reused in the institutional identity field.
pub type InstitutionCidNumber =
    BoundedVec<u8, sp_core::ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>>;
/// libp2p PeerId 字段上限。 / The upper limit of libp2p PeerId field.
pub type OffbankPeerId = BoundedVec<u8, sp_core::ConstU32<64>>;
/// 机构岗位码上限；岗位码与机构 CID、签名账户共同构成清算业务权限。
pub type ActorRoleCode = BoundedVec<u8, sp_core::ConstU32<64>>;

/// 清算行清算 pallet 的存储版本。全新创世即采用终态布局，不承载历史迁移。
const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

/// 岗位确认仅接受 sr25519 签名或完整 ML-DSA-65 信封。具体账户策略由 Runtime 提供。
pub const MAX_OPERATOR_PROOF: u32 = 5261;
pub type OperatorProof = BoundedVec<u8, sp_core::ConstU32<MAX_OPERATOR_PROOF>>;

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq)]
pub struct ClosingAgreement {
    pub bank: InstitutionCidNumber,
    pub peer: InstitutionCidNumber,
    pub bank_registration: [u8; 32],
    pub peer_registration: [u8; 32],
    pub bank_seq: u64,
    pub peer_seq: u64,
    // 零表示双方开通跨行业务；非零是两行最早停办的区块。
    pub cutoff: u32,
    // 停办期间 Some 准予结算该原批次，None 确认双方已结清。
    pub batch_hash: Option<sp_core::H256>,
}

impl ClosingAgreement {
    pub fn digest(&self, genesis: impl Encode) -> [u8; 32] {
        sp_io::hashing::blake2_256(&(b"offbank/closing/v1", genesis, self).encode())
    }
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq)]
pub struct ClosingSignature {
    pub role: ActorRoleCode,
    pub signer: AccountId32,
    pub signature: OperatorProof,
}

pub trait OperatorVerifier {
    fn verify(account: &AccountId32, digest: &[u8; 32], proof: &[u8]) -> bool;
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_proof(digest: &[u8; 32]) -> (AccountId32, OperatorProof);
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;

    #[pallet::config]
    /// 同一岗位按其账户算法签署确认和结算。
    /// 编译期类型等式禁止未来改成其它账户类型后仍把 SCALE 编码静默解释成公钥。 / The compilation type equation prohibits the SCALE encoding to be silently interpreted as public key after being changed to other account types in the future.
    pub trait Config: frame_system::Config<AccountId = AccountId32> {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        type Currency: Currency<Self::AccountId, Balance = u128>;

        /// 单批次最大 item 数(SCALE 安全上限)。 / The maximum number of items in a single batch (SCALE security limit).
        #[pallet::constant]
        type MaxBatchSize: Get<u32>;

        /// 清算行多签批次签名最大字节(BoundedVec 上限)。
        #[pallet::constant]
        type MaxBatchSignatureLength: Get<u32>;
        type OperatorVerifier: crate::OperatorVerifier;
        type Clock: frame_support::traits::Time<Moment = u64>;

        /// 资金白名单 / 制度保留地址保护,由 runtime 接入 `institution-asset`。 / Fund whitelist/system retention address protection, accessed by runtime `institution-asset`.
        type InstitutionAsset: entitybase::accounts::InstitutionAsset<Self::AccountId>;

        /// CID 机构登记表查询抽象。runtime 层应委托给实体生命周期聚合查询; / CID institutional registration form query abstract. The runtime layer should be entrusted to the entity lifecycle aggregation query;
        /// 测试可用 `()` 的默认空实现(一律返回未登记)。 / The test can use the default empty implementation of `()` (all return unregistered).
        type CidAccountQuery: crate::offbank_check::CidAccountQuery<Self::AccountId>;

        /// 批次上链对累计手续费收一次链上交易费的执行器(与 multisig 同一条 80/10/10 分账路径)。 / The batch on-chain executor that charges a one-chain transaction fee for the cumulative handling fee (the same 80/10/10 accounting path as multisig).
        type OnchainFeeCharger: genesis::core_const::OnchainFeeCharger<
            Self::AccountId,
            <Self::Currency as Currency<Self::AccountId>>::Balance,
        >;

        type WeightInfo: crate::weights::WeightInfo;
    }

    /// 清算行多签批次签名(BoundedVec)。
    pub type BatchSignatureOf<T> = BoundedVec<u8, <T as Config>::MaxBatchSignatureLength>;

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);
    /// 同一钱包在不同清算行独立开户。销户直接删除本行记录。
    #[pallet::storage]
    pub type Accounts<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        InstitutionCidNumber,
        Blake2_128Concat,
        T::AccountId,
        Account,
    >;
    /// 已确认的可支出来源，同时用于验证提现与链下付款结算。
    #[pallet::storage]
    pub type WalletFunds<T: Config> = StorageNMap<_, (
        NMapKey<Blake2_128Concat, InstitutionCidNumber>,
        NMapKey<Blake2_128Concat, AccountId32>,
        NMapKey<Blake2_128Concat, AccountId32>,
    ), u128, ValueQuery>;
    #[pallet::storage]
    pub type UsedPayments<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, InstitutionCidNumber, Blake2_128Concat, (AccountId32, [u8;32]), (), OptionQuery>;
    /// 累计已扣总额、撤销状态和首次使用时的授权摘要。
    #[pallet::storage]
    pub type Mandates<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, InstitutionCidNumber, Blake2_128Concat, (AccountId32, [u8;32]),
        (u128, bool, Option<[u8;32]>), ValueQuery>;
    #[pallet::storage]
    pub type ClearingPeers<T> = StorageDoubleMap<
        _, Blake2_128Concat, InstitutionCidNumber, Blake2_128Concat, InstitutionCidNumber, (), OptionQuery>;
    #[pallet::storage]
    pub type ClosingBatches<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, InstitutionCidNumber, Blake2_128Concat, InstitutionCidNumber, (u64, sp_core::H256), OptionQuery>;
    #[pallet::storage]
    pub type ClosingSeals<T> = StorageMap<_, Blake2_128Concat, InstitutionCidNumber, u32, OptionQuery>;
    #[pallet::storage]
    pub type ManualClosing<T> = StorageMap<_, Blake2_128Concat, InstitutionCidNumber, u32, OptionQuery>;
    #[pallet::storage]
    pub type ClosingDebit<T> = StorageValue<_, AccountId32, OptionQuery>;
    #[pallet::storage]
    pub type OffbankAccountCount<T: Config> =
        StorageMap<_, Blake2_128Concat, InstitutionCidNumber, u64, ValueQuery>;
    /// 用户余额、冻结及未结应付的合计。
    #[pallet::storage]
    #[pallet::getter(fn offbank_total_deposits)]
    pub type OffbankTotalDeposits<T: Config> =
        StorageMap<_, Blake2_128Concat, InstitutionCidNumber, u128, ValueQuery>;
    /// 原始入金地址对应仍在清算账户内的本金与经营资金。
    #[pallet::storage]
    pub type ReserveFunds<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, InstitutionCidNumber, Blake2_128Concat, T::AccountId,
        (u128, u128), ValueQuery,
    >;
    /// 只索引经营资金为正的来源，经营提款无需遍历用户存款。
    #[pallet::storage]
    pub type ReserveCapital<T: Config> = StorageDoubleMap<
        _, Blake2_128Concat, InstitutionCidNumber, Blake2_128Concat, T::AccountId, (), OptionQuery,
    >;
    #[pallet::storage]
    #[pallet::getter(fn l2_fee_rate_bp)]
    pub type L2FeeRateBp<T: Config> =
        StorageMap<_, Blake2_128Concat, crate::InstitutionCidNumber, u32, ValueQuery>;

    /// 清算行**待生效**的费率提案。`on_initialize` 到达 `effective_at` 后
    /// 把 `(offbank, new_rate_bp)` 搬到 `L2FeeRateBp` 并清除本条。 / Move `(offbank, new_rate_bp)` to `L2FeeRateBp` and clear this article.
    #[pallet::storage]
    #[pallet::getter(fn l2_fee_rate_proposed)]
    pub type L2FeeRateProposed<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        crate::InstitutionCidNumber,
        (u32, BlockNumberFor<T>),
        OptionQuery,
    >;

    /// 全局费率上限(bp),由联合投票调整。默认 0 → runtime `fee_config` 兜底 / The global rate cap (bp) will be adjusted by joint voting. Default 0 → runtime `fee_config` bottom
    /// 到 `L2_FEE_RATE_BP_MAX`(10 bp = 0.1%)。 / To `L2_FEE_RATE_BP_MAX`(10 bp = 0.1%).
    #[pallet::storage]
    #[pallet::getter(fn max_l2_fee_rate_bp)]
    pub type MaxL2FeeRateBp<T: Config> = StorageValue<_, u32, ValueQuery>;
    #[pallet::storage]
    #[pallet::getter(fn last_offbank_batch_seq)]
    pub type LastOffbankBatchSeq<T: Config> =
        StorageMap<_, Blake2_128Concat, crate::InstitutionCidNumber, u64, ValueQuery>;

    /// 清算行节点声明 storage。
    ///
    /// `cid_number` → 节点信息(peer_id / rpc_domain / rpc_port / 注册管理员) / `cid_number` → node information (peer_id / rpc_domain / rpc_port / registered administrator)
    ///
    /// 链上自证"哪家机构在哪个全节点上对外提供清算服务"。
    /// 注册及注销由本机构系统联署，经营提款由账户管理员逐笔批准。
    /// 删除/更新:`unregister_offbank` / `update_offbank`。 / Delete/update: `unregister_offbank` / `update_offbank`.
    #[pallet::storage]
    #[pallet::getter(fn offbank_nodes)]
    pub type OffbankNodes<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        crate::InstitutionCidNumber,
        crate::OffbankNodeInfo<T::AccountId, BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 单独保存本次登记的标识，保持公开节点目录编码稳定，注销后旧提款不可续签。
    #[pallet::storage]
    #[pallet::getter(fn registration_id)]
    pub type RegistrationId<T: Config> = StorageMap<_, Blake2_128Concat, crate::InstitutionCidNumber, [u8;32], OptionQuery>;

    /// 节点 PeerId 反向索引(`peer_id → cid_number`), / Node PeerId reverse index (`peer_id → cid_number`),
    /// 防止同一 PeerId 被多个机构占用。 / Prevent the same PeerId from being occupied by multiple institutions.
    #[pallet::storage]
    #[pallet::getter(fn node_peer_to_institution)]
    pub type NodePeerToInstitution<T: Config> =
        StorageMap<_, Blake2_128Concat, OffbankPeerId, InstitutionCidNumber, OptionQuery>;
    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        Opened {
            user: T::AccountId,
            offbank_cid: InstitutionCidNumber,
        },
        Deposited {
            user: T::AccountId,
            offbank_cid: InstitutionCidNumber,
            amount: u128,
            deposit_id: u64,
        },
        Withdrawn {
            user: T::AccountId,
            offbank_cid: InstitutionCidNumber,
            amount: u128,
            fee: u128,
            withdraw_id: u64,
        },
        Closed {
            user: T::AccountId,
            offbank_cid: InstitutionCidNumber,
        },
        OffbankBatchSettled {
            offbank_cid: InstitutionCidNumber,
            submitter: T::AccountId,
            batch_seq: u64,
            batch_hash: T::Hash,
            item_count: u32,
            /// 核销的用户负债（对外本金加清算收入），不含银行支付的链上费。
            total_debit: u128,
        },
        L2FeeRateProposed {
            offbank_cid: crate::InstitutionCidNumber,
            new_rate_bp: u32,
            effective_at: BlockNumberFor<T>,
        },
        /// 费率提案到期自动激活。 / The rate proposal will be automatically activated when it expires.
        L2FeeRateActivated {
            offbank_cid: crate::InstitutionCidNumber,
            rate_bp: u32,
        },
        /// 全局费率上限更新(联合投票)。 / Global rate ceiling update (joint voting).
        MaxL2FeeRateUpdated { new_max: u32 },
        OffbankRegistered {
            cid_number: crate::InstitutionCidNumber,
            peer_id: crate::OffbankPeerId,
            rpc_domain: BoundedVec<u8, sp_core::ConstU32<128>>,
            rpc_port: u16,
            registrar_account_id: T::AccountId,
            amount: u128,
        },
        /// 清算行节点 RPC 端点更新(域名
        OffbankEndpointUpdated {
            cid_number: crate::InstitutionCidNumber,
            new_domain: BoundedVec<u8, sp_core::ConstU32<128>>,
            new_port: u16,
            updated_by: T::AccountId,
        },
        /// 清算行节点声明注销,机构退出清算网络。
        OffbankUnregistered {
            cid_number: crate::InstitutionCidNumber,
            unregistered_by: T::AccountId,
            source: T::AccountId,
            recipient: T::AccountId,
            amount: u128,
        },
        AuthorizationRevoked {
            offbank_cid: InstitutionCidNumber,
            user: T::AccountId,
            authorization_id: [u8; 32],
        },
    }

    // 错误。 / ================== Errors ==================

    #[pallet::error]
    pub enum Error<T> {
        InvalidApproval,
        OutstandingAccounts,
        InvalidSequence,
        DuplicateRecipient,
        InvalidRecipient,
        Overflow,
        ExpiredApproval,
        FeeLimit,
        AlreadyOpen,
        NotOpen,
        InvalidTransferAmount,
        SelfTransferNotAllowed,
        EmptyBatch,
        InstitutionMismatch,
        UnauthorizedAdmin,
        InvalidL2FeeRate,
        SolvencyProtected,
        InvalidBatchSignature,
        InvalidBatchSeq,
        NotRegisteredOffbank,
        NotMainAccount,
        NotPrivateInstitution,
        OffbankReserveMissing,
        // 原本行公民付查询错误 23、24 留空，后续错误编码不变。
        #[codec(index = 25)]
        OffbankAccountNotFound,
        #[codec(index = 26)]
        DepositAmountTooSmall,
        #[codec(index = 27)]
        WithdrawAmountTooSmall,
        #[codec(index = 28)]
        InsufficientOffbankLiquidity,
        #[codec(index = 29)]
        DepositForbidden,
        #[codec(index = 30)]
        WithdrawForbidden,
        #[codec(index = 31)]
        OffbankDebitForbidden,
        #[codec(index = 32)]
        EmptyActorCidNumber,
        #[codec(index = 33)]
        EmptyPeerId,
        #[codec(index = 34)]
        InvalidPeerIdFormat,
        #[codec(index = 35)]
        EmptyRpcDomain,
        #[codec(index = 36)]
        InvalidRpcDomainFormat,
        #[codec(index = 37)]
        InvalidRpcPort,
        #[codec(index = 38)]
        NotEligibleForOffbank,
        #[codec(index = 39)]
        OffbankAlreadyRegistered,
        #[codec(index = 40)]
        OffbankNodeNotFound,
        #[codec(index = 41)]
        PeerIdAlreadyRegistered,
        #[codec(index = 42)]
        OffbankNotRegisteredAsNode,
        #[codec(index = 43)]
        OffbankBatchOnchainFeeUnpaid,
        /// 注册出资低于一百万元。
        #[codec(index = 44)]
        CapitalTooLow,
        #[codec(index = 45)]
        InvalidReserveDebits,
        #[codec(index = 46)]
        RefundIncomplete,
        #[codec(index = 47)]
        InvalidUserProof,
        #[codec(index = 48)]
        PaymentAlreadyUsed,
        #[codec(index = 49)]
        MandateUnavailable,
        #[codec(index = 50)]
        PaymentExpired,
        #[codec(index = 51)]
        InvalidClosingAgreement,
    }
    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 零首充只开户，正首充同一事务完成。
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::open())]
        #[frame_support::transactional]
        pub fn open(
            origin: OriginFor<T>,
            offbank_cid: InstitutionCidNumber,
            amount: u128,
        ) -> DispatchResult {
            deposit::do_open::<T>(ensure_signed(origin)?, offbank_cid, amount)
        }
        #[pallet::call_index(1)]
        #[pallet::weight(T::WeightInfo::deposit())]
        #[frame_support::transactional]
        pub fn deposit(
            origin: OriginFor<T>,
            offbank_cid: InstitutionCidNumber,
            amount: u128,
        ) -> DispatchResult {
            deposit::do_deposit::<T>(ensure_signed(origin)?, offbank_cid, amount)
        }
        #[pallet::call_index(2)]
        #[pallet::weight(T::WeightInfo::withdraw(approval.debits.len() as u32))]
        #[frame_support::transactional]
        pub fn withdraw(
            origin: OriginFor<T>,
            offbank_cid: InstitutionCidNumber,
            amount: u128,
            approval: Approval<BlockNumberFor<T>>,
        ) -> DispatchResult {
            deposit::do_withdraw::<T>(ensure_signed(origin)?, offbank_cid, amount, approval)
        }
        #[pallet::call_index(3)]
        #[pallet::weight(T::WeightInfo::close())]
        #[frame_support::transactional]
        pub fn close(
            origin: OriginFor<T>,
            offbank_cid: InstitutionCidNumber,
            approval: Approval<BlockNumberFor<T>>,
        ) -> DispatchResult {
            deposit::do_close::<T>(ensure_signed(origin)?, offbank_cid, approval)
        }
        #[pallet::call_index(4)]
        #[pallet::weight(T::WeightInfo::settle(batch.len() as u32, debits.len() as u32)
            .saturating_add(crate::weights::proof_weight::<T>(&proofs)))]
        #[frame_support::transactional]
        /// 同行手续费留在本行清算账户，原入金扣减明细与跨行汇总一并签署。
        pub fn settle(
            origin: OriginFor<T>,
            actor_cid_number: InstitutionCidNumber,
            actor_role_code: ActorRoleCode,
            institution_account_id: T::AccountId,
            batch_seq: u64,
            batch_hash: T::Hash,
            batch: BoundedVec<Item, T::MaxBatchSize>,
            debits: Debits,
            proofs: BoundedVec<PaymentProof, sp_core::ConstU32<128>>,
            batch_signature: BatchSignatureOf<T>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            ensure!(!batch.is_empty(), Error::<T>::EmptyBatch);
            offbank_check::ensure_account_binding::<T>(
                &actor_cid_number,
                &institution_account_id,
                offbank_check::ACCOUNT_NAME_MAIN,
            )?;
            Self::validate_settlement_operator(&actor_cid_number, &actor_role_code, &who)?;
            ensure!(
                LastOffbankBatchSeq::<T>::get(&actor_cid_number).checked_add(1) == Some(batch_seq),
                Error::<T>::InvalidBatchSeq
            );
            let message = batch_item::batch_signing_hash::<T>(
                frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
                &actor_cid_number,
                &actor_role_code,
                &institution_account_id,
                batch_seq,
                &batch_hash,
                &batch,
                batch_item::debit_hash(&debits),
            );
            nonce::verify::<T>(&who, &message, &batch_signature)
                .map_err(|_| Error::<T>::InvalidBatchSignature)?;
            let total_debit = settlement::execute::<T>(
                &actor_cid_number, &batch, &debits, &proofs, batch_seq, batch_hash,
            )?;
            LastOffbankBatchSeq::<T>::insert(&actor_cid_number, batch_seq);
            Self::deposit_event(Event::OffbankBatchSettled {
                offbank_cid: actor_cid_number,
                submitter: who,
                batch_hash,
                batch_seq,
                item_count: batch.len() as u32,
                total_debit,
            });
            Ok(())
        }
        /// 清算行管理员提案新费率,延迟 7 天生效。
        #[pallet::call_index(5)]
        #[pallet::weight(T::WeightInfo::fee_rate())]
        pub fn fee_rate(
            origin: OriginFor<T>,
            actor_cid_number: crate::InstitutionCidNumber,
            actor_role_code: crate::ActorRoleCode,
            institution_account_id: T::AccountId,
            new_rate_bp: u32,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            crate::fee_config::do_fee_rate::<T>(
                who,
                &actor_cid_number,
                actor_role_code.as_slice(),
                institution_account_id,
                new_rate_bp,
            )
        }

        /// 设置全局费率上限(Root Origin,联合投票回调)。 / Set the global rate cap (Root Origin, joint voting callback).
        #[pallet::call_index(6)]
        #[pallet::weight(T::WeightInfo::max_fee())]
        pub fn max_fee(origin: OriginFor<T>, new_max: u32) -> DispatchResult {
            ensure_root(origin)?;
            crate::fee_config::do_max_fee::<T>(new_max)
        }

        /// 机构系统岗位联署，发起钱包同笔注资，注册与转账一并回滚。
        #[pallet::call_index(7)]
        #[pallet::weight(T::WeightInfo::register_offbank(
            <T::CidAccountQuery as crate::offbank_check::CidAccountQuery<T::AccountId>>::administrators(actor_cid_number.as_slice()),
            approvals.len() as u32))]
        #[frame_support::transactional]
        pub fn register_offbank(
            origin: OriginFor<T>,
            actor_cid_number: crate::InstitutionCidNumber,
            actor_role_code: crate::ActorRoleCode,
            peer_id: crate::OffbankPeerId,
            rpc_domain: BoundedVec<u8, sp_core::ConstU32<128>>,
            rpc_port: u16,
            amount: u128,
            expected: [u8; 32],
            expires_at: u64,
            approvals: Vec<RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_register_offbank(
                who,
                actor_cid_number,
                actor_role_code,
                peer_id,
                rpc_domain,
                rpc_port, amount, expected, expires_at, approvals,
            )
        }

        /// 与登记共用本机构联署。发起钱包签署更新交易，端点绑定当前登记与节点身份。
        #[pallet::call_index(8)]
        #[pallet::weight(T::WeightInfo::update_offbank(
            <T::CidAccountQuery as crate::offbank_check::CidAccountQuery<T::AccountId>>::administrators(actor_cid_number.as_slice()),
            approvals.len() as u32))]
        pub fn update_offbank(
            origin: OriginFor<T>,
            actor_cid_number: crate::InstitutionCidNumber,
            actor_role_code: crate::ActorRoleCode,
            new_domain: BoundedVec<u8, sp_core::ConstU32<128>>,
            new_port: u16,
            expected: [u8; 32],
            expires_at: u64,
            approvals: Vec<RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            Self::do_update_offbank(who, actor_cid_number, actor_role_code,
                new_domain, new_port, expected, expires_at, approvals)
        }

        /// 法代参与严格过半或全体系统管理员联署。清算余额全额归本机构主账户。
        #[pallet::call_index(9)]
        #[pallet::weight(T::WeightInfo::unregister_offbank(
            <T::CidAccountQuery as crate::offbank_check::CidAccountQuery<T::AccountId>>::administrators(actor_cid_number.as_slice()),
            approvals.len() as u32))]
        #[frame_support::transactional]
        pub fn unregister_offbank(
            origin: OriginFor<T>,
            actor_cid_number: crate::InstitutionCidNumber,
            actor_role_code: crate::ActorRoleCode,
            amount: u128,
            expected: [u8;32],
            expires_at: u64,
            approvals: Vec<RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            Self::do_unregister_offbank(ensure_signed(origin)?, actor_cid_number, actor_role_code,
                amount, expected, expires_at, approvals)
        }

        /// 用户钱包可以直接撤销该钱包在本次银行登记下签发的授权。
        #[pallet::call_index(10)]
        #[pallet::weight(T::WeightInfo::revoke())]
        pub fn revoke(
            origin: OriginFor<T>,
            offbank_cid: InstitutionCidNumber,
            registration_id: [u8; 32],
            authorization_id: [u8; 32],
        ) -> DispatchResult {
            let user = ensure_signed(origin)?;
            ensure!(authorization_id != [0; 32]
                && RegistrationId::<T>::get(&offbank_cid) == Some(registration_id),
                Error::<T>::MandateUnavailable);
            Mandates::<T>::mutate(&offbank_cid, (&user, authorization_id), |entry| entry.1 = true);
            Self::deposit_event(Event::AuthorizationRevoked { offbank_cid, user, authorization_id });
            Ok(())
        }

        #[pallet::call_index(11)]
        #[pallet::weight(crate::weights::closing::<T>(2))]
        pub fn confirm_closing(
            origin: OriginFor<T>,
            agreement: ClosingAgreement,
            bank: ClosingSignature,
            peer: ClosingSignature,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            ensure!((who == bank.signer || who == peer.signer) && bank.signer != peer.signer,
                Error::<T>::UnauthorizedAdmin);
            let a = &agreement;
            ensure!(a.bank != a.peer, Error::<T>::SelfTransferNotAllowed);
            ensure!(
                RegistrationId::<T>::get(&a.bank) == Some(a.bank_registration)
                    && RegistrationId::<T>::get(&a.peer) == Some(a.peer_registration)
                    && LastOffbankBatchSeq::<T>::get(&a.bank) == a.bank_seq
                    && LastOffbankBatchSeq::<T>::get(&a.peer) == a.peer_seq
                    && !ClosingSeals::<T>::contains_key(&a.bank) && !ClosingSeals::<T>::contains_key(&a.peer),
                Error::<T>::InvalidClosingAgreement
            );
            let cutoff = Self::closing_cutoff(&a.bank).into_iter().chain(Self::closing_cutoff(&a.peer)).min();
            ensure!(cutoff.unwrap_or(0) == a.cutoff, Error::<T>::InvalidClosingAgreement);
            Self::validate_settlement_operator(&a.bank, &bank.role, &bank.signer)?;
            Self::validate_settlement_operator(&a.peer, &peer.role, &peer.signer)?;
            let digest = a.digest(frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()));
            nonce::verify::<T>(&bank.signer, &digest, &bank.signature)?;
            nonce::verify::<T>(&peer.signer, &digest, &peer.signature)?;
            if a.cutoff == 0 {
                ensure!(a.batch_hash.is_none(), Error::<T>::InvalidClosingAgreement);
                ClearingPeers::<T>::insert(&a.bank, &a.peer, ());
                ClearingPeers::<T>::insert(&a.peer, &a.bank, ());
            } else if let Some(hash) = a.batch_hash {
                ensure!(ClearingPeers::<T>::contains_key(&a.bank, &a.peer), Error::<T>::InvalidClosingAgreement);
                let seq = a.bank_seq.checked_add(1).ok_or(Error::<T>::InvalidBatchSeq)?;
                ClosingBatches::<T>::insert(&a.bank, &a.peer, (seq,hash));
            } else {
                ClosingBatches::<T>::remove(&a.bank,&a.peer);
                ClosingBatches::<T>::remove(&a.peer,&a.bank);
                ClearingPeers::<T>::remove(&a.bank, &a.peer);
                ClearingPeers::<T>::remove(&a.peer, &a.bank);
            }
            Ok(())
        }

        /// 清算岗位确认本行账本已结清，所有已登记往来方均须先联署。
        #[pallet::call_index(12)]
        #[pallet::weight(crate::weights::closing::<T>(0))]
        pub fn seal_closing(
            origin: OriginFor<T>,
            bank: InstitutionCidNumber,
            role: ActorRoleCode,
            registration: [u8;32],
            seq: u64,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let cutoff = Self::closing_cutoff(&bank).ok_or(Error::<T>::InvalidClosingAgreement)?;
            Self::validate_settlement_operator(&bank, &role, &who)?;
            ensure!(RegistrationId::<T>::get(&bank) == Some(registration)
                && LastOffbankBatchSeq::<T>::get(&bank) == seq
                && ClearingPeers::<T>::iter_key_prefix(&bank).next().is_none(),
                Error::<T>::InvalidClosingAgreement);
            ClosingSeals::<T>::insert(bank, cutoff);
            Ok(())
        }
    }

    // 生命周期钩子。 / ================== Hooks ==================

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        #[cfg(feature = "std")]
        fn integrity_test() {
            assert!(T::MaxBatchSize::get() > 0);
            assert_eq!(T::MaxBatchSignatureLength::get(), MAX_OPERATOR_PROOF);
        }

        /// 每块扫描激活到期的 `L2FeeRateProposed` 提案,搬到 `L2FeeRateBp`。 / Each scan activates the expired `L2FeeRateProposed` proposal and moves it to `L2FeeRateBp`.
        /// 清算行规模较小时成本低;若达万级,可优化为 cursor/分批。
        fn on_initialize(now: BlockNumberFor<T>) -> Weight {
            crate::fee_config::activate_pending_rates::<T>(now)
        }
    }
}

impl<T: Config> Pallet<T> {
    pub fn closing_cutoff(cid: &InstitutionCidNumber) -> Option<u32> {
        use entitybase::institution::closing::{Deadlines, Jobs};
        use sp_runtime::traits::UniqueSaturatedInto;
        let now: u32 = frame_system::Pallet::<T>::block_number().unique_saturated_into();
        Jobs::get(cid).map(|job| job.started)
            .or_else(|| Deadlines::get(cid).filter(|due| *due < now))
            .into_iter().chain(ManualClosing::<T>::get(cid)).min()
    }

    pub fn validate_settlement_operator(
        cid: &InstitutionCidNumber, role: &ActorRoleCode, who: &AccountId32,
    ) -> DispatchResult {
        use offbank_check::CidAccountQuery;
        offbank_check::ensure_registered::<T>(cid)?;
        ensure!(T::CidAccountQuery::is_institution_role_authorized(
            cid, role, who, entitybase::business_action::ACTION_OFFBANK_SUBMIT_BATCH),
            Error::<T>::UnauthorizedAdmin);
        Ok(())
    }
}
impl<T: pallet::Config> pallet::Pallet<T> {
    // ============= 清算行节点声明实现 =============

    /// PeerId 字节串校验:必须以 "12D3KooW" 开头 + 长度 ≥ 46 + 纯 ASCII alphanumeric。 / PeerId byte string verification: must start with "12D3KooW" + length ≥ 46 + pure ASCII alphanumeric.
    /// 对照 `node/mining/src/network.rs::normalize_peer_id` 的前缀与字符约束； / Compare the prefix and character constraints with node/mining/src/network.rs::normalize_peer_id;
    /// 链上仅做上述字节格式校验，不执行节点展示层的 trim 或 128 字符上限检查。 / On-chain validation only applies the byte-format checks above; it does not trim the input or enforce the node display layer’s 128-character limit.
    fn validate_peer_id_bytes(peer_id: &[u8]) -> Result<(), pallet::Error<T>> {
        if peer_id.len() < 46 {
            return Err(pallet::Error::<T>::InvalidPeerIdFormat);
        }
        if !peer_id.starts_with(b"12D3KooW") {
            return Err(pallet::Error::<T>::InvalidPeerIdFormat);
        }
        if !peer_id.iter().all(|c| c.is_ascii_alphanumeric()) {
            return Err(pallet::Error::<T>::InvalidPeerIdFormat);
        }
        Ok(())
    }

    /// RPC 域名字节串校验:仅允许小写字母 / 数字 / 点 / 横杠; / RPC domain name byte string check: only lowercase letters / numbers / dots / horizontal bars are allowed;
    /// 不解析 DNS,真实可达性由桌面节点提交前自测保证。 / Without resolving DNS, the real accessibility is guaranteed by the self-test before the desktop node submits.
    fn validate_rpc_domain_bytes(domain: &[u8]) -> Result<(), pallet::Error<T>> {
        if domain.is_empty() {
            return Err(pallet::Error::<T>::EmptyRpcDomain);
        }
        let valid = domain
            .iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.' || c == b'-');
        if !valid {
            return Err(pallet::Error::<T>::InvalidRpcDomainFormat);
        }
        Ok(())
    }

    /// 反查 cid_number 对应的清算行主账户(用于校验机构合法性)。
    fn lookup_main_account_by_cid(cid_number: &[u8]) -> Result<T::AccountId, pallet::Error<T>> {
        use crate::offbank_check::{CidAccountQuery, ACCOUNT_NAME_MAIN};
        T::CidAccountQuery::find_account(cid_number, ACCOUNT_NAME_MAIN)
            .ok_or(pallet::Error::<T>::NotRegisteredOffbank)
    }

    /// `register_offbank` 完整业务逻辑(供 extrinsic 调用)。 / `register_offbank` complete business logic (for extrinsic call).
    pub(crate) fn do_register_offbank(
        who: T::AccountId,
        actor_cid_number: crate::InstitutionCidNumber,
        actor_role_code: crate::ActorRoleCode,
        peer_id: crate::OffbankPeerId,
        rpc_domain: BoundedVec<u8, sp_core::ConstU32<128>>,
        rpc_port: u16,
        amount: u128,
        expected: [u8; 32],
        expires_at: u64,
        approvals: Vec<RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        use crate::offbank_check::CidAccountQuery;

        // 1-2. 非空 + 端口范围 / 1-2. Non-empty + port range
        ensure!(
            !actor_cid_number.is_empty(),
            pallet::Error::<T>::EmptyActorCidNumber
        );
        ensure!(!peer_id.is_empty(), pallet::Error::<T>::EmptyPeerId);
        ensure!(valid_offbank_port(rpc_port), pallet::Error::<T>::InvalidRpcPort);

        // 3. PeerId 格式 / 3. PeerId format
        Self::validate_peer_id_bytes(peer_id.as_slice())?;

        // 4. 域名字符集 / 4. Domain name character set
        Self::validate_rpc_domain_bytes(rpc_domain.as_slice())?;

        // 5. actor_cid_number → 已登记主账户 / 5. actor_cid_number → registered main account
        let offbank_main = Self::lookup_main_account_by_cid(actor_cid_number.as_slice())?;
        ensure!(
            T::CidAccountQuery::account_exists(&offbank_main),
            pallet::Error::<T>::OffbankReserveMissing
        );

        ensure!(amount >= solvency::MIN_CAPITAL, Error::<T>::CapitalTooLow);
        let payload = batch_item::registration_payload(
            frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
            &actor_cid_number, &actor_role_code, &who, &peer_id, &rpc_domain,
            rpc_port, amount, expected, expires_at, frame_system::Pallet::<T>::account_nonce(&who),
        );
        ensure!(T::CidAccountQuery::management_approved(&actor_cid_number, &who, &actor_role_code,
            expected, expires_at, &payload, &approvals), Error::<T>::InvalidApproval);

        // 7. 由运行时校验登记来源、股份公司或分支关系以及账户归属。
        ensure!(
            T::CidAccountQuery::is_offbank_eligible(&offbank_main),
            pallet::Error::<T>::NotEligibleForOffbank
        );

        // 清算行独立登记，机构主账户仅用于核验资格。
        let reserve = offbank_check::offbank_account_of::<T>(&actor_cid_number)?;
        ensure!(reserve != offbank_main && reserve != who, Error::<T>::InstitutionMismatch);
        // 8. cid_number 未已注册 / 8. cid_number not registered
        ensure!(
            !pallet::OffbankNodes::<T>::contains_key(&actor_cid_number),
            pallet::Error::<T>::OffbankAlreadyRegistered
        );

        // 9. peer_id 未被另一机构占用 / 9. peer_id is not occupied by another institution
        ensure!(
            !pallet::NodePeerToInstitution::<T>::contains_key(&peer_id),
            pallet::Error::<T>::PeerIdAlreadyRegistered
        );

        T::Currency::transfer(&who, &reserve, amount, frame_support::traits::ExistenceRequirement::KeepAlive)?;
        deposit::credit::<T>(&actor_cid_number, &who, 0, amount)?;
        ensure!(solvency::can_withdraw(T::Currency::free_balance(&reserve),
            OffbankTotalDeposits::<T>::get(&actor_cid_number), 0), Error::<T>::SolvencyProtected);
        let now = frame_system::Pallet::<T>::block_number();
        let info = crate::OffbankNodeInfo {
            peer_id: peer_id.clone(),
            rpc_domain: rpc_domain.clone(),
            rpc_port,
            registered_at: now,
            registrar_account_id: who.clone(),
        };

        let registration_id=sp_io::hashing::blake2_256(&(now,frame_system::Pallet::<T>::extrinsic_index(),&payload).encode());
        RegistrationId::<T>::insert(&actor_cid_number,registration_id);
        pallet::OffbankNodes::<T>::insert(&actor_cid_number, &info);
        pallet::NodePeerToInstitution::<T>::insert(&peer_id, &actor_cid_number);

        Self::deposit_event(pallet::Event::OffbankRegistered {
            cid_number: actor_cid_number,
            peer_id,
            rpc_domain,
            rpc_port,
            registrar_account_id: who,
            amount,
        });
        Ok(())
    }

    /// `update_offbank` 完整业务逻辑。 / `update_offbank` complete business logic.
    pub(crate) fn do_update_offbank(
        who: T::AccountId,
        actor_cid_number: crate::InstitutionCidNumber,
        actor_role_code: crate::ActorRoleCode,
        new_domain: BoundedVec<u8, sp_core::ConstU32<128>>,
        new_port: u16,
        expected: [u8; 32],
        expires_at: u64,
        approvals: Vec<RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        use crate::offbank_check::CidAccountQuery;

        ensure!(
            !actor_cid_number.is_empty(),
            pallet::Error::<T>::EmptyActorCidNumber
        );
        ensure!(valid_offbank_port(new_port), pallet::Error::<T>::InvalidRpcPort);
        Self::validate_rpc_domain_bytes(new_domain.as_slice())?;

        let mut info = pallet::OffbankNodes::<T>::get(&actor_cid_number)
            .ok_or(pallet::Error::<T>::OffbankNodeNotFound)?;

        let registration_id = RegistrationId::<T>::get(&actor_cid_number)
            .ok_or(pallet::Error::<T>::OffbankNodeNotFound)?;
        let payload = batch_item::endpoint_payload(
            frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
            &actor_cid_number, &actor_role_code, &who, &info, registration_id,
            &new_domain, new_port, expected, expires_at, frame_system::Pallet::<T>::account_nonce(&who),
        );
        ensure!(T::CidAccountQuery::management_approved(&actor_cid_number, &who, &actor_role_code,
            expected, expires_at, &payload, &approvals), Error::<T>::InvalidApproval);

        info.rpc_domain = new_domain.clone();
        info.rpc_port = new_port;
        pallet::OffbankNodes::<T>::insert(&actor_cid_number, &info);

        Self::deposit_event(pallet::Event::OffbankEndpointUpdated {
            cid_number: actor_cid_number,
            new_domain,
            new_port,
            updated_by: who,
        });
        Ok(())
    }

    /// `unregister_offbank` 完整业务逻辑。 / `unregister_offbank` complete business logic.
    pub(crate) fn do_unregister_offbank(
        who: T::AccountId,
        actor_cid_number: crate::InstitutionCidNumber,
        actor_role_code: crate::ActorRoleCode,
        amount: u128,
        expected: [u8; 32],
        expires_at: u64,
        approvals: Vec<RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        use crate::offbank_check::CidAccountQuery;

        ensure!(
            !actor_cid_number.is_empty(),
            pallet::Error::<T>::EmptyActorCidNumber
        );

        let info = pallet::OffbankNodes::<T>::get(&actor_cid_number)
            .ok_or(pallet::Error::<T>::OffbankNodeNotFound)?;

        ensure!(
            NodePeerToInstitution::<T>::get(&info.peer_id).as_ref() == Some(&actor_cid_number),
            Error::<T>::InstitutionMismatch
        );
        let source = offbank_check::offbank_account_of::<T>(&actor_cid_number)?;
        let recipient = Self::lookup_main_account_by_cid(&actor_cid_number)?;
        offbank_check::ensure_institution_account::<T>(
            &actor_cid_number,
            &source,
            offbank_check::ACCOUNT_NAME_CLEARING,
        )?;
        offbank_check::ensure_institution_account::<T>(
            &actor_cid_number,
            &recipient,
            offbank_check::ACCOUNT_NAME_MAIN,
        )?;
        ensure!(
            source != recipient && source != who,
            Error::<T>::InstitutionMismatch
        );
        let payload = batch_item::exit_payload(
            frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
            &actor_cid_number,
            &actor_role_code,
            &who,
            &info,
            RegistrationId::<T>::get(&actor_cid_number).ok_or(Error::<T>::OffbankNodeNotFound)?,
            &source,
            &recipient,
            amount,
            expected,
            expires_at,
            frame_system::Pallet::<T>::account_nonce(&who),
        );
        ensure!(
            T::CidAccountQuery::management_approved(
                &actor_cid_number,
                &who,
                &actor_role_code,
                expected,
                expires_at,
                &payload,
                &approvals
            ),
            Error::<T>::InvalidApproval
        );
        ensure!(
            OffbankAccountCount::<T>::get(&actor_cid_number) == 0,
            Error::<T>::OutstandingAccounts
        );
        ensure!(
            OffbankTotalDeposits::<T>::get(&actor_cid_number) == 0,
            Error::<T>::SolvencyProtected
        );
        // 外层仅向发起钱包收费。本金不扣执行费，受限余额不得以尾差方式清除。
        ensure!(
            T::Currency::free_balance(&source) == amount
                && T::Currency::total_balance(&source) == amount,
            Error::<T>::SolvencyProtected
        );
        if ClearingPeers::<T>::iter_key_prefix(&actor_cid_number).next().is_some()
            || !deposit::clear_exit_history::<T>(&actor_cid_number, batch_item::MAX_DEBITS)
        {
            use sp_runtime::traits::UniqueSaturatedInto;
            ManualClosing::<T>::mutate(&actor_cid_number, |cutoff| {
                cutoff.get_or_insert_with(|| frame_system::Pallet::<T>::block_number().unique_saturated_into());
            });
            return Ok(());
        }
        let after = T::Currency::free_balance(&recipient)
            .checked_add(amount)
            .ok_or(Error::<T>::Overflow)?;
        if amount != 0 {
            T::Currency::transfer(
                &source,
                &recipient,
                amount,
                frame_support::traits::ExistenceRequirement::AllowDeath,
            )?;
        }
        ensure!(
            T::Currency::total_balance(&source) == 0 && T::Currency::free_balance(&recipient) == after,
            Error::<T>::SolvencyProtected
        );
        // 保留全行批次序号，重新登记不能重放历史批次。
        deposit::discard::<T>(&actor_cid_number, batch_item::MAX_DEBITS)?;
        ClosingSeals::<T>::remove(&actor_cid_number);

        Self::deposit_event(pallet::Event::OffbankUnregistered {
            cid_number: actor_cid_number,
            unregistered_by: who,
            source,
            recipient,
            amount,
        });
        Ok(())
    }


}
