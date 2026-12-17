//! 以太坊账户映射、交易扩展与费用适配。 / Ethereum mapping, extensions and fee adapters.

use crate::configs::*;
use crate::{
    AccountId, Balance, Balances, CheckNonStakeSender, NativeTxExtension, Nonce, Runtime,
    RuntimeCall, RuntimeEvent, RuntimeHoldReason, RuntimeOrigin, TxExtension,
};
use frame_support::{
    parameter_types,
    traits::{ConstBool, ConstU128, ConstU32, ConstU64},
};
use frame_support::{
    traits::{Get, OnNewAccount},
    weights::{constants::RocksDbWeight, Weight},
};
use pallet_revive::{AccountId32Mapper, AddressMapper};
use sp_runtime::{generic, Perbill};

/// 检查 System 建户与业务登记共用的幂等映射状态。 / Check the idempotent mapping state shared by System account creation and business registration.
/// 仅已有反向映射指向其他账户时判定冲突；回退账户收到资金不获得以太坊别名绑定权。 / Conflicts are judged only when there is a reverse mapping to other accounts; the return account does not have the right to bind Ethereum alias when receiving funds.
fn mapping_exists(account: &AccountId) -> Result<bool, &'static str> {
    type Mapper = AccountId32Mapper<Runtime>;
    if Mapper::is_eth_derived(account) {
        return Ok(true);
    }
    let address = Mapper::to_address(account);
    if Mapper::is_mapped(account) {
        return if Mapper::to_account_id(&address) == *account {
            Ok(true)
        } else {
            Err("Ethereum address already maps to another AccountId")
        };
    }
    Ok(false)
}

pub(crate) fn ensure_mapping(account: &AccountId) -> Result<(), &'static str> {
    if mapping_exists(account)? {
        return Ok(());
    }
    // 可信调用方仅包括 System 建户以及权威业务账户登记（含零余额账户）。 / The trusted callers are System account creation and authoritative business account registration, including zero-balance accounts.
    // 此处不开放外部登记交易。map() 即使押金为零，也会在 System 写入新账户前检查冻结条件， / External registration transactions are not open here. Map() Even if the deposit is zero, it will check the freezing conditions before the System writes to the new account.
    // 因而不能用于 OnNewAccount 回调或尚未入金的已登记业务账户。 / Therefore, it cannot be used for OnNewAccount callback or registered business accounts that have not been deposited.
    AccountId32Mapper::<Runtime>::map_no_deposit_unchecked(account)
        .map_err(|_| "Ethereum account mapping failed")
}

pub struct EvmAccountMapping;

impl OnNewAccount<AccountId> for EvmAccountMapping {
    fn on_new_account(account: &AccountId) {
        if let Err(error) = ensure_mapping(account) {
            // FRAME 建户回调无法返回错误；保留已有映射，由收款地址查询报告冲突。 / FRAME account callback cannot return an error; keep the existing mapping, and report the conflict by the collection address query.
            sp_runtime::print(error);
        }
    }
}

impl Get<Weight> for EvmAccountMapping {
    fn get() -> Weight {
        // 为哈希计算、映射检查及一次索引写入预留保守资源上界。 / Reserve a conservative resource upper boundary for hash calculation, mapping check and first-time index writing.
        Weight::from_parts(250_000_000, 12_000)
            .saturating_add(RocksDbWeight::get().reads_writes(12, 1))
    }
}

/// 每笔普通转账的本金和执行期手续费均在调用内，预留四个接收账户的建户成本。 / The principal and execution period handling fee of each ordinary transfer are in the call, and the establishment cost of four receiving accounts is reserved.
pub struct EvmOnchainWeight;
impl onchain::weights::WeightInfo for EvmOnchainWeight {
    fn transfer_with_remark() -> Weight {
        <onchain::weights::SubstrateWeight<Runtime> as onchain::weights::WeightInfo>::transfer_with_remark()
            .saturating_add(EvmAccountMapping::get().saturating_mul(4))
    }
}

// 以下适配器保留既有基准权重表达式，仅追加建户回调的保守预算， / The following adapter retains the existing benchmark weight expression, and only adds the conservative budget of the household callback.
// 不改变手续费金额或转账逻辑。 / Do not change the handling fee amount or transfer logic.
pub struct EvmPaymentWeight;
impl pallet_transaction_payment::WeightInfo for EvmPaymentWeight {
    fn charge_transaction_payment() -> Weight {
        <pallet_transaction_payment::weights::SubstrateWeight<Runtime> as pallet_transaction_payment::WeightInfo>::charge_transaction_payment()
            .saturating_add(EvmAccountMapping::get().saturating_mul(3))
    }
}

pub struct EvmFullnodeWeight;
impl fullnodeissue::weights::WeightInfo for EvmFullnodeWeight {
    fn bind_reward_account() -> Weight {
        <fullnodeissue::weights::SubstrateWeight<Runtime> as fullnodeissue::weights::WeightInfo>::bind_reward_account()
    }
    fn rebind_reward_account() -> Weight {
        <fullnodeissue::weights::SubstrateWeight<Runtime> as fullnodeissue::weights::WeightInfo>::rebind_reward_account()
    }
    fn on_finalize_reward() -> Weight {
        <fullnodeissue::weights::SubstrateWeight<Runtime> as fullnodeissue::weights::WeightInfo>::on_finalize_reward()
            .saturating_add(EvmAccountMapping::get())
    }
}

pub struct EvmCitizenWeight;
impl citizenissue::weights::WeightInfo for EvmCitizenWeight {
    fn on_voting_identity_registered() -> Weight {
        // 身份模块提前预留本回调对应的延迟奖励发放预算。 / The identity module reserves the delayed reward distribution budget corresponding to this callback in advance.
        <citizenissue::weights::SubstrateWeight<Runtime> as citizenissue::weights::WeightInfo>::on_voting_identity_registered()
            .saturating_add(EvmAccountMapping::get())
    }
}

pub struct EvmProvincialWeight;
impl prbbankissue::weights::WeightInfo for EvmProvincialWeight {
    fn on_finalize_settlement() -> Weight {
        <prbbankissue::weights::SubstrateWeight<Runtime> as prbbankissue::weights::WeightInfo>::on_finalize_settlement()
            .saturating_add(EvmAccountMapping::get().saturating_mul(genesis::cid::country::country_ch::COUNTRY_CH.len() as u64))
    }
}

pub struct EvmPersonalWeight;
impl personal::weights::WeightInfo for EvmPersonalWeight {
    fn propose_create(n: u32) -> Weight {
        // 既有方法同时提供异步执行上界：一个本金收款方及最多三个内部分账收款方。 / The existing method provides asynchronous execution upper bounds at the same time: one principal payee and up to three internal partial account recipients.
        <personal::weights::SubstrateWeight<Runtime> as personal::weights::WeightInfo>::propose_create(n)
            .saturating_add(EvmAccountMapping::get().saturating_mul(4))
    }
    fn propose_close() -> Weight {
        <personal::weights::SubstrateWeight<Runtime> as personal::weights::WeightInfo>::propose_close()
            .saturating_add(EvmAccountMapping::get().saturating_mul(4))
    }
    fn propose_admin_set_change(n: u32) -> Weight {
        <personal::weights::SubstrateWeight<Runtime> as personal::weights::WeightInfo>::propose_admin_set_change(n)
    }
    fn terminal_callback_ignored() -> Weight {
        <personal::weights::SubstrateWeight<Runtime> as personal::weights::WeightInfo>::terminal_callback_ignored()
    }
    fn terminal_callback() -> Weight {
        <personal::weights::SubstrateWeight<Runtime> as personal::weights::WeightInfo>::terminal_callback()
    }
}

/// Ethereum 验签转换复用全部既有交易扩展，不引入另一套收费规则。 / Ethereum signature verification converts and reuses all existing transaction extensions without introducing another set of charging rules.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EthExtraImpl;

impl pallet_revive::evm::runtime::EthExtra for EthExtraImpl {
    type Config = Runtime;
    type ExtensionV0 = TxExtension;
    type ExtensionOtherVersions = sp_runtime::traits::PipelineAtVers<1, NativeTxExtension>;

    fn get_eth_extension(nonce: Nonce, tip: Balance) -> TxExtension {
        (
            frame_system::AuthorizeCall::<Runtime>::new(),
            frame_system::CheckNonZeroSender::<Runtime>::new(),
            CheckNonStakeSender,
            frame_system::CheckSpecVersion::<Runtime>::new(),
            frame_system::CheckTxVersion::<Runtime>::new(),
            frame_system::CheckGenesis::<Runtime>::new(),
            frame_system::CheckEra::<Runtime>::from(generic::Era::Immortal),
            frame_system::CheckNonce::<Runtime>::from(nonce),
            frame_system::CheckWeight::<Runtime>::new(),
            // SDK 严格原生模式在调用本函数前拒绝非零 tip。 / The SDK strict native mode rejects non-zero tip before calling this function.
            pallet_transaction_payment::ChargeTransactionPayment::<Runtime>::from(tip),
            frame_metadata_hash_extension::CheckMetadataHash::<Runtime>::new(false),
            (
                pallet_revive::evm::tx_extension::SetOrigin::<Runtime>::new_from_eth_transaction(),
                frame_system::WeightReclaim::<Runtime>::new(),
            ),
        )
    }
}

parameter_types! {
    /// 零存储押金，不增设任何收费或退款规则。 / Zero storage deposit, no additional charges or refund rules.
    pub const ReviveCodeHashLockupDepositPercent: Perbill = Perbill::zero();
    /// 资源上限固定取正常单笔预算的一半，与手续费无关。 / The upper limit of resources is fixed at half of the normal single budget, which has nothing to do with the handling fee.
    pub const ReviveMaxEthExtrinsicWeight: sp_runtime::FixedU128 =
        sp_runtime::FixedU128::from_rational(1, 2);
}

/// 只读报价与付款预检复用当前交易支付配置；实际扣款由同一收费器执行一次。 / Read-only quotation and payment pre-checking reuse the current transaction payment configuration; the actual deduction is executed once by the same toll collector.
pub struct RuntimeNativeFee;

fn native_fee_error(
    error: sp_runtime::transaction_validity::TransactionValidityError,
) -> sp_runtime::transaction_validity::InvalidTransaction {
    match error {
        sp_runtime::transaction_validity::TransactionValidityError::Invalid(reason) => reason,
        _ => sp_runtime::transaction_validity::InvalidTransaction::Payment,
    }
}

impl pallet_revive::evm::fees::NativeFee<Runtime> for RuntimeNativeFee {
    type Charger = <Runtime as pallet_transaction_payment::Config>::OnChargeTransaction;

    fn quote(
        who: &AccountId,
        call: &RuntimeCall,
    ) -> Result<Balance, sp_runtime::transaction_validity::InvalidTransaction> {
        // Ethereum原生分发不得绕过同账户兑换入口。 / Ethereum native dispatch cannot bypass the same-account exchange entry.
        if matches!(
            call,
            RuntimeCall::AssetConversion(_) | RuntimeCall::PoolAssets(_)
        ) {
            return Err(sp_runtime::transaction_validity::InvalidTransaction::Call);
        }
        use frame_support::dispatch::GetDispatchInfo;
        onchain::charge_details::<Runtime, Balances, RuntimeFeeRouter>(
            who,
            call,
            &call.get_dispatch_info(),
            0,
        )
        .map(|details| details.map_or(0, |(_, fee)| fee))
        .map_err(native_fee_error)
    }

    fn validate(
        who: &AccountId,
        call: &RuntimeCall,
    ) -> Result<(), sp_runtime::transaction_validity::InvalidTransaction> {
        // Ethereum原生分发不得绕过同账户兑换入口。 / Ethereum native dispatch cannot bypass the same-account exchange entry.
        if matches!(
            call,
            RuntimeCall::AssetConversion(_) | RuntimeCall::PoolAssets(_)
        ) {
            return Err(sp_runtime::transaction_validity::InvalidTransaction::Call);
        }
        use frame_support::dispatch::GetDispatchInfo;
        use pallet_transaction_payment::OnChargeTransaction;
        <Self::Charger as OnChargeTransaction<Runtime>>::can_withdraw_fee(
            who,
            call,
            &call.get_dispatch_info(),
            0,
            0,
        )
        .map_err(native_fee_error)
    }
}

/// Ethereum 使用同一个整分余额账本；gas 仅约束执行资源，费用仍完全归原有制度。 / Ethereum uses the same whole-point balance ledger; gas only constrains the execution resources, and the cost is still completely under the original system.
impl pallet_revive::Config for Runtime {
    type Time = crate::Timestamp;
    type Balance = Balance;
    type Currency = Balances;
    type OnBurn = RuntimeDustHandler;
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type RuntimeOrigin = RuntimeOrigin;
    type RuntimeHoldReason = RuntimeHoldReason;
    type WeightInfo = pallet_revive::weights::SubstrateWeight<Runtime>;
    type Precompiles = ();
    type FindAuthor = PowDigestAuthor;
    type DepositPerByte = ConstU128<0>;
    type DepositPerItem = ConstU128<0>;
    type DepositPerChildTrieItem = ConstU128<0>;
    type CodeHashLockupDepositPercent = ReviveCodeHashLockupDepositPercent;
    type AddressMapper = pallet_revive::AccountId32Mapper<Runtime>;
    type AllowEVMBytecode = ConstBool<true>;
    type UploadOrigin = frame_system::EnsureSigned<AccountId>;
    type InstantiateOrigin = frame_system::EnsureSigned<AccountId>;
    type RuntimeMemory = ConstU32<{ 128 * 1024 * 1024 }>;
    type PVFMemory = ConstU32<{ 512 * 1024 * 1024 }>;
    type ChainId = ConstU64<{ genesis::core_const::ETHEREUM_CHAIN_ID }>;
    type NativeToEthRatio = ConstU64<{ genesis::core_const::NATIVE_TO_ETH_RATIO }>;
    type StrictNativeBalance = ConstBool<true>;
    type FeeInfo = pallet_revive::evm::fees::NativeInfo<
        crate::TransactionAddress,
        crate::Signature,
        crate::EthExtraImpl,
        RuntimeNativeFee,
    >;
    type Deposit = ();
    type MaxEthExtrinsicWeight = ReviveMaxEthExtrinsicWeight;
    type DebugEnabled = ConstBool<false>;
    type AutoMap = ConstBool<true>;
    type GasScale = ConstU32<10>;
}
