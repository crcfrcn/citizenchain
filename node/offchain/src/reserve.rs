//! 核对链上清算余额与本地存款，监视偿付准备金。 / Check the liquidation balance on the chain with local deposits, and monitor the repayment reserve.

use crate::ledger::OffchainLedger;
use codec::Decode;
use codec::Encode;
use nodeclient::types::FullClient;
use sc_client_api::StorageProvider;
use sp_blockchain::HeaderBackend;
use sp_core::H256;
use sp_runtime::AccountId32;
use sp_storage::StorageKey;
use std::sync::Arc;
use std::time::Duration;

/// 链上 `offchain` pallet 在 `construct_runtime!` 中注册为 `Offchain`。 / The on-chain offchain pallet is registered as offchain in construct_runtime!.
///
/// Storage key 前缀 `twox_128(PALLET_NAME)` 必须与 runtime 一致,否则读不到值。 / The Storage key prefix `twox_128(PALLET_NAME)` must be consistent with runtime, otherwise the value cannot be read.
const PALLET_NAME: &[u8] = b"Offchain";

/// `BankTotalDeposits` Storage 名称(pallet 内 `#[pallet::storage]` 项名)。 / `BankTotalDeposits` Storage name (`#[pallet::storage]` item name in pallet).
const STORAGE_BANK_TOTAL_DEPOSITS: &[u8] = b"BankTotalDeposits";

/// 定期对账本地 `Σ confirmed` 与链上 `BankTotalDeposits[my_bank]` 是否一致。 / Regular reconciliation of whether the local `Σ confirmed` is consistent with the `BankTotalDeposits[my_bank]` on the chain.
pub(crate) struct ReserveMonitor {
    ledger: Arc<OffchainLedger>,
    my_bank: AccountId32,
}

impl ReserveMonitor {
    pub fn new(ledger: Arc<OffchainLedger>, my_bank: AccountId32) -> Self {
        Self { ledger, my_bank }
    }

    /// 后台长循环:每 `interval` 触发一次对账。 / Background long loop: trigger reconciliation every `interval`.
    ///
    /// 调用方应 `task_manager.spawn_handle().spawn(...)` 启动;`interval` 通过 / The caller should `task_manager.spawn_handle().spawn(...) `Start;`interval` pass
    /// CLI `--clearing-reserve-monitor-interval-secs` 配置,默认 300 秒。 / CLI `--clearing-reserve-monitor-interval-secs` configuration, default 300 seconds.
    pub async fn run(self: Arc<Self>, client: Arc<FullClient>, interval: Duration) {
        log::info!(
            "[ReserveMonitor] 启动主账对账 interval={}s bank={:?}",
            interval.as_secs(),
            self.my_bank,
        );
        let mut ticker = tokio::time::interval(interval);
        // 首 tick 立即返回,跳过它以免节点启动瞬间、listener 还没追完 chain 头就 / The first tick returns immediately and skips it to avoid the moment the node starts, and the listener has not finished chasing the chain head.
        // 误报偏差。第二 tick 起才是"已稳定运行一个 interval"的真实对账时点。 / Misreport deviation. The second tick is the real reconciliation time of "an interval has been run stably".
        ticker.tick().await;
        loop {
            ticker.tick().await;
            match self.check_once(client.as_ref()) {
                Ok(()) => {}
                Err(e) => log::warn!("[ReserveMonitor] 对账失败:{e}"),
            }
        }
    }

    /// 单次对账;成功返回 `Ok(())`,链上读取 / 解码错误返回 `Err`。 / Single reconciliation; successfully return `Ok(())`, and return `Err` for on-chain reading/decoding error.
    ///
    /// 偏差本身走 `log::error!`,**不**返回 `Err`,避免 run loop 出现"偏差→ / The deviation itself goes `log::error! `,**not**returns `Err`, to avoid the occurrence of "deviation" in run loop→
    /// warning"的双重打印。 / Double printing of "warning".
    pub fn check_once(&self, client: &FullClient) -> Result<(), String> {
        let best_hash = client.info().best_hash;
        let local = self.ledger.confirmed_sum_snapshot();
        let chain = read_bank_total_deposits(client, best_hash, &self.my_bank)?;
        if local == chain {
            log::debug!("[ReserveMonitor] ok local=chain={local} block={best_hash:?}");
        } else {
            let diff = (local as i128) - (chain as i128);
            log::error!(
                "[ReserveMonitor] 对账偏差! local={local} chain={chain} diff={diff} \
                 block={best_hash:?}"
            );
        }
        Ok(())
    }
}

/// 构造 `BankTotalDeposits[bank]` 的 storage key。 / Construct the storage key of `BankTotalDeposits[bank]`.
///
/// Substrate `StorageMap<_, Blake2_128Concat, AccountId, _>` 布局: / Substrate `StorageMap<_, Blake2_128Concat, AccountId, _>` Layout:
/// ```text
/// twox_128(PALLET_NAME) ++ twox_128(STORAGE_NAME) ++ blake2_128(bank) ++ bank_scale
/// ```
/// `Blake2_128Concat` 哈希器末尾附带原 key,用于运行时迭代反向解码,节点侧 / `Blake2_128Concat` hash with the original key at the end, which is used for runtime iterative reverse decoding, node side
/// 构造时要一并拼上。 / When constructing, it should be put together.
fn bank_total_deposits_key(bank: &AccountId32) -> StorageKey {
    let encoded = bank.encode();
    let mut k = Vec::with_capacity(16 + 16 + 16 + encoded.len());
    k.extend_from_slice(&sp_io::hashing::twox_128(PALLET_NAME));
    k.extend_from_slice(&sp_io::hashing::twox_128(STORAGE_BANK_TOTAL_DEPOSITS));
    k.extend_from_slice(&sp_io::hashing::blake2_128(&encoded));
    k.extend_from_slice(&encoded);
    StorageKey(k)
}

/// 从 `best_hash` 块读 `BankTotalDeposits[bank]` 并 SCALE decode 为 `u128`。 / Read `BankTotalDeposits[bank]` from the `best_hash` block and SCALE decode to `u128`.
///
/// `ValueQuery` 的 storage 在 key 不存在时,runtime 侧返回 `Default::default()` / When the storage of `ValueQuery` does not exist, the runtime side returns `Default::default()`
/// (`u128` 默认 0),节点侧 `client.storage()` 返回 `Ok(None)`,本函数同样映射为 0。 / (`u128` default 0), node-side `client.storage()` returns `Ok(None)`, and this function is also mapped to 0.
fn read_bank_total_deposits(
    client: &FullClient,
    block: H256,
    bank: &AccountId32,
) -> Result<u128, String> {
    let raw = client
        .storage(block, &bank_total_deposits_key(bank))
        .map_err(|e| format!("storage 读取失败:{e}"))?;
    match raw {
        Some(data) => u128::decode(&mut &data.0[..]).map_err(|e| format!("u128 解码失败:{e}")),
        None => Ok(0),
    }
}
#[cfg(test)]
#[path = "../tests/reserve.rs"]
mod tests;
