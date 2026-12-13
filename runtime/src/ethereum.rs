//! 维护原生账户与以太坊收款地址的稳定反向映射。 / Maintain the stable reverse mapping between the native account and the Ethereum collection address.

use crate::{AccountId, Runtime};
use frame_support::{
    traits::{Get, OnNewAccount},
    weights::{constants::RocksDbWeight, Weight},
};
use pallet_revive::{AccountId32Mapper, AddressMapper};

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
            .saturating_add(EvmAccountMapping::get().saturating_mul(primitives::cid::country::country_ch::COUNTRY_CH.len() as u64))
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
