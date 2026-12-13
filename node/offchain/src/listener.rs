//! 监听链上充值、提现和批次事件并更新所属清算行账本。 / Monitor the top-up, withdrawal and batch events on the chain and update the account book of the clearing bank.

use crate::ledger::OffchainLedger;
use codec::Decode;
use futures::StreamExt;
use nodeclient::types::FullClient;
use sc_client_api::BlockchainEvents;
use sc_client_api::StorageProvider;
use sp_core::H256;
use sp_runtime::AccountId32;
use sp_storage::StorageKey;
use std::sync::Arc;

/// 抽象的链上事件。 / Abstract on-chain events.
#[derive(Clone, Debug)]
pub(crate) enum OffchainChainEvent {
    /// `offchain::Event::Deposited`
    Deposited {
        user: AccountId32,
        bank_cid: Vec<u8>,
        amount: u128,
    },
    /// `offchain::Event::Withdrawn`
    Withdrawn {
        user: AccountId32,
        bank_cid: Vec<u8>,
        amount: u128,
        fee: u128,
    },
    /// `offchain::Event::PaymentSettled`
    PaymentSettled {
        tx_id: H256,
        payer: AccountId32,
        payer_bank_cid: Vec<u8>,
        recipient: AccountId32,
        recipient_bank_cid: Vec<u8>,
        amount: u128,
        fee: u128,
    },
    /// 账户绑定 / 切换(仅日志) / Account binding / switching (log only)
    BankBound {
        user: AccountId32,
        bank_cid: Vec<u8>,
    },
    BankSwitched {
        user: AccountId32,
        old_bank_cid: Vec<u8>,
        new_bank_cid: Vec<u8>,
    },
}

/// 事件分发器:把解码后的链上事件喂给本地 ledger。 / Event distributor: feed the decoded on-chain events to the local ledger.
pub(crate) struct EventListener {
    ledger: Arc<OffchainLedger>,
    /// 本节点负责的清算行 CID(用于过滤:只处理与本清算行相关的事件)。 / The clearing line CID that this node is responsible for (for filtering: only handle events related to this clearing line).
    my_bank_cid: Vec<u8>,
}

impl EventListener {
    pub fn new(ledger: Arc<OffchainLedger>, my_bank_cid: Vec<u8>) -> Self {
        Self {
            ledger,
            my_bank_cid,
        }
    }

    /// 单条事件处理入口。 / Single event processing entrance.
    pub fn handle(&self, ev: OffchainChainEvent) {
        match ev {
            crate::listener::OffchainChainEvent::Deposited {
                user,
                bank_cid,
                amount,
            } => {
                if bank_cid == self.my_bank_cid {
                    self.ledger.on_deposited(&user, amount);
                }
            }
            crate::listener::OffchainChainEvent::Withdrawn {
                user,
                bank_cid,
                amount,
                fee,
            } => {
                if bank_cid == self.my_bank_cid {
                    if let Some(debit) = amount.checked_add(fee) {
                        self.ledger.on_withdrawn(&user, debit);
                    } else {
                        log::warn!("[EventListener] 提现金额与手续费合计溢出");
                    }
                }
            }
            crate::listener::OffchainChainEvent::PaymentSettled {
                tx_id,
                payer,
                payer_bank_cid,
                recipient,
                recipient_bank_cid,
                amount,
                fee,
            } => {
                // 付款方 / 收款方任意一方在本清算行就要处理(跨行时只动其中一侧)。 / Either party of the payer/recipient shall be handled in this clearing bank (only one side is moved when crossing the bank).
                // ledger.on_payment_settled 内部用 `my_bank_cid` 过滤,避免跨行 ghost / Ledger.on_payment_settled filtered internally with `my_bank_cid` to avoid cross-bank ghost
                // account。
                if payer_bank_cid == self.my_bank_cid || recipient_bank_cid == self.my_bank_cid {
                    self.ledger.on_payment_settled(
                        tx_id,
                        &payer,
                        &payer_bank_cid,
                        &recipient,
                        &recipient_bank_cid,
                        &self.my_bank_cid,
                        amount,
                        fee,
                    );
                }
            }
            crate::listener::OffchainChainEvent::BankBound { user, bank_cid } => {
                if bank_cid == self.my_bank_cid {
                    log::info!("[OffchainListener] 新 L3 绑定本清算行:user={user:?}");
                }
            }
            crate::listener::OffchainChainEvent::BankSwitched {
                user,
                old_bank_cid,
                new_bank_cid,
            } => {
                if old_bank_cid == self.my_bank_cid {
                    log::info!("[OffchainListener] L3 从本清算行切走:user={user:?}");
                } else if new_bank_cid == self.my_bank_cid {
                    log::info!("[OffchainListener] L3 切到本清算行:user={user:?}");
                }
            }
        }
    }

    /// 订阅链上 import 通知,每个新块读 `System::Events` 解码分发。 / Subscribe to import notifications on the chain, and each new block reads `System::Events` decodes and distributes.
    ///
    /// 本函数为 `async` 长循环,调用方应 `task_manager.spawn_handle().spawn(...)` / This function is `async` long loop, and the caller should `task_manager.spawn_handle().spawn(...) `
    /// 启动。订阅 `import_notification_stream`(而非 finality)以降低扫码支付 / Start. Subscribe to `import_notification_stream` (not finality) to reduce scanning payment
    /// 的端到端延迟;runtime 已通过防重放机制避免 reorg 时重复处理。 / End-to-end delay; runtime has been passed through the anti-replay mechanism to avoid repeated processing during reorg.
    pub async fn run(self: Arc<Self>, client: Arc<FullClient>) {
        let mut stream = client.import_notification_stream();
        log::info!("[EventListener] 开始订阅 offchain_transaction 事件");
        while let Some(notification) = stream.next().await {
            // 只处理"被纳入主链"的块(避免 re-import 重复分发) / Only handle blocks that are "incorporated into the main chain" (avoid re-import and duplicate distribution)
            if !notification.is_new_best {
                continue;
            }
            if let Err(e) = self.process_block(client.as_ref(), notification.hash) {
                log::warn!("[EventListener] 处理块 {:?} 失败:{e}", notification.hash);
            }
        }
        log::warn!("[EventListener] import notification 订阅已结束");
    }

    /// 读取指定块的 `System::Events` storage → 解码 → 过滤分发。 / Read the `System::Events` storage → decode → filter distribution of the specified block.
    fn process_block(&self, client: &FullClient, block_hash: H256) -> Result<(), String> {
        let raw = client
            .storage(block_hash, &system_events_storage_key())
            .map_err(|e| format!("storage 读取失败:{e}"))?;
        let Some(data) = raw else {
            return Ok(());
        };

        type EventRecord = frame_system::EventRecord<runtime::RuntimeEvent, H256>;
        let records: Vec<EventRecord> =
            Decode::decode(&mut &data.0[..]).map_err(|e| format!("events 解码失败:{e}"))?;

        for record in records {
            if let Some(ev) = convert_event(record.event) {
                self.handle(ev);
            }
        }
        Ok(())
    }
}

/// 构造 `System::Events` 的 storage key:`twox_128("System") ++ twox_128("Events")`。 / Construct the storage key of `System::Events`:`twox_128("System") ++ twox_128("Events")`.
fn system_events_storage_key() -> StorageKey {
    let mut k = Vec::with_capacity(32);
    k.extend_from_slice(&sp_io::hashing::twox_128(b"System"));
    k.extend_from_slice(&sp_io::hashing::twox_128(b"Events"));
    StorageKey(k)
}

/// 从 `runtime::RuntimeEvent` 过滤出 `Offchain` 的本地事件。 / Filter local Offchain events from runtime::RuntimeEvent.
///
/// 返回 `None` 表示该事件不是本 pallet 的事件(或是本 pallet 的其他事件: / Returning `None` means that the event is not the event of this pallet (or other events of this pallet:
/// 费率治理 / 批次级别等在本步不触发 ledger 分发的事件)。 / Rate governance / batch level, etc. do not trigger the event of ledger distribution in this step).
pub fn convert_event(ev: runtime::RuntimeEvent) -> Option<OffchainChainEvent> {
    use offchain::pallet::Event as OffchainEvent;
    match ev {
        runtime::RuntimeEvent::Offchain(inner) => match inner {
            OffchainEvent::Deposited {
                user,
                bank_cid,
                amount,
            } => Some(crate::listener::OffchainChainEvent::Deposited {
                user,
                bank_cid: bank_cid.into_inner(),
                amount,
            }),
            OffchainEvent::Withdrawn {
                user,
                bank_cid,
                amount,
                fee,
            } => Some(crate::listener::OffchainChainEvent::Withdrawn {
                user,
                bank_cid: bank_cid.into_inner(),
                amount,
                fee,
            }),
            OffchainEvent::PaymentSettled {
                tx_id,
                payer_account_id: payer,
                payer_bank_cid,
                recipient_account_id: recipient,
                recipient_bank_cid,
                transfer_amount,
                fee_amount,
            } => Some(crate::listener::OffchainChainEvent::PaymentSettled {
                tx_id,
                payer,
                payer_bank_cid: payer_bank_cid.into_inner(),
                recipient,
                recipient_bank_cid: recipient_bank_cid.into_inner(),
                amount: transfer_amount,
                fee: fee_amount,
            }),
            OffchainEvent::BankBound { user, bank_cid } => {
                Some(crate::listener::OffchainChainEvent::BankBound {
                    user,
                    bank_cid: bank_cid.into_inner(),
                })
            }
            OffchainEvent::BankSwitched {
                user,
                old_bank_cid,
                new_bank_cid,
            } => Some(crate::listener::OffchainChainEvent::BankSwitched {
                user,
                old_bank_cid: old_bank_cid.into_inner(),
                new_bank_cid: new_bank_cid.into_inner(),
            }),
            // 其他 Offchain 事件（费率治理、批次级别等）。 / Other Offchain events, including fee governance and batch-level events.
            // 与本地 ledger 同步无关,忽略。 / It has nothing to do with local ledger synchronization, ignore it.
            _ => None,
        },
        _ => None,
    }
}
#[cfg(test)]
#[path = "../tests/listener.rs"]
mod tests;
