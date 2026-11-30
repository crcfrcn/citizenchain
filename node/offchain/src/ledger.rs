//! 维护用户清算存款缓存、待处理支付及可用余额。 / Maintain the user's liquidation deposit cache, pending payment and available balance.

#![allow(clippy::too_many_arguments)]
use codec::Decode;
use codec::DecodeAll;
use codec::Encode;
use offchain::batch_item::PaymentIntent;
use sp_core::sr25519::Public as Sr25519Public;
use sp_core::sr25519::Signature as Sr25519Signature;
use sp_core::H256;
use sp_io::crypto::sr25519_verify;
use sp_runtime::AccountId32;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::RwLock;

/// 节点层 blake2b-256 工具函数。 / Node layer blake2b-256 tool function.
fn blake2_256(data: &[u8]) -> [u8; 32] {
    let hash = blake2b_simd::Params::new().hash_length(32).hash(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(hash.as_bytes());
    out
}

/// L3 用户在本清算行的账户缓存。 / L3 user's account cache in this clearing bank.
#[derive(Clone, Debug, Default, Encode, Decode)]
pub(crate) struct L3AccountState {
    /// 从链上 `DepositBalance` 同步的已确认余额(分)。 / The confirmed balance (points) synchronized from `DepositBalance` on the chain.
    pub confirmed: u128,
    /// 本地已接受未上链的扣款(扫码付出方向)。 / The local deduction has been accepted for non-chain (scan the code to pay the direction).
    pub pending_debit: u128,
    /// 本地已接受未上链的入账(扫码收方向)。 / The local account has been accepted for non-chain entry (scan the code to receive the direction).
    pub pending_credit: u128,
    /// 从链上 `L3PaymentNonce` 同步的 nonce(重放防护)。 / Synchronized nonce (replay protection) from `L3PaymentNonce` on the chain.
    pub cached_nonce: u64,
}

impl L3AccountState {
    /// 可用余额 = confirmed - pending_debit。 / Available balance = confirmed - pending_debit.
    pub fn available(&self) -> u128 {
        self.confirmed.saturating_sub(self.pending_debit)
    }
}

/// 一笔本地已接受但未上链的扫码支付。 / A local scanning payment that has been accepted but not on the chain.
#[derive(Clone, Debug, Encode, Decode)]
pub(crate) struct PendingPayment {
    /// 直接保存所属链端意图，嵌入结构不增加 SCALE 编码层。 / Directly save the intention of the affiliated chain, and the embedded structure does not increase the SCALE coding layer.
    pub intent: PaymentIntent<AccountId32, u32>,
    /// L3 原始签名(sr25519),上链时作为 batch item 的 payer_sig 附带。 / L3 original signature (sr25519), attached as payer_sig of batch item when chained.
    pub payer_sig: [u8; 64],
    /// 节点接受时的 UNIX 秒时间戳(日志用)。 / The UNIX second timestamp when the node receives it (for log use).
    pub accepted_at: u64,
}

#[derive(Default)]
pub(crate) struct LedgerInner {
    /// L3 账户缓存(key = L3 公钥)。 / L3 account cache (key = L3 public key).
    pub(super) accounts: HashMap<AccountId32, L3AccountState>,
    /// 已接受未上链的支付列表。 / The list of payments that have not been on the chain has been accepted.
    pub(super) pending: Vec<PendingPayment>,
    /// 已接受的 tx_id(快速防重)。 / Accepted tx_id (fast weight prevention).
    pub(super) accepted_tx_ids: HashSet<H256>,
}

/// 清算行本地账本。 / The local account book of the clearing bank.
#[derive(Clone)]
pub(crate) struct OffchainLedger {
    /// 共享内部状态。`pub(super)` 暴露给所属 `tests/packer.rs` 单测用于 / Share the internal status. `pub(super)` is exposed to the `tests/packer.rs` single test for
    /// 直接注入 pending(绕过 `accept_payment` 的 L3 签名校验)。生产代码应 / Directly inject pending (bypass the L3 signature check of `accept_payment`). The production code should
    /// 走 `accept_payment` / `on_deposited` / `on_withdrawn` / `on_payment_settled` / Go `accept_payment` / `on_deposited` / `on_withdrawn` / `on_payment_settled`
    /// 等公开接口,不要直接写 `inner`。 / Wait for the public interface, don't write `inner` directly.
    pub(super) inner: Arc<RwLock<LedgerInner>>,
    /// 加密持久化文件路径。 / Encrypt the persistent file path.
    file_path: PathBuf,
}

impl OffchainLedger {
    /// 创建实例。`base_path` 为节点 base-path,实际文件落在 `base_path/offchain_step1/`。 / Create an instance. `base_path` is the node base-path, and the actual file is in `base_path/offchain_step1/`.
    pub fn new(base_path: &Path) -> Self {
        let dir = base_path.join("offchain_step1");
        Self {
            inner: Arc::new(RwLock::new(crate::ledger::LedgerInner::default())),
            file_path: dir.join("ledger.enc"),
        }
    }

    // ---------------- 查询 ---------------- / ---------------- Inquiry ----------------

    /// 查某 L3 的完整账户状态。 / Check the complete account status of an L3.
    pub fn get_state(&self, user: &AccountId32) -> L3AccountState {
        let ledger = self.inner.read().unwrap_or_else(|e| e.into_inner());
        ledger.accounts.get(user).cloned().unwrap_or_default()
    }

    /// 查可用余额(扫码付款用)。 / Check the available balance (for payment by scanning the code).
    pub fn available_balance(&self, user: &AccountId32) -> u128 {
        self.get_state(user).available()
    }

    /// 查下一个应提交的 nonce(citizenapp RPC 调用)。 / Check the next nonce (citizenapp RPC call) that should be submitted.
    ///
    /// 跨行收款方节点不会把付款方写入本地 `accounts`,因此这里必须把 / The cross-bank payee node will not write the payer into the local `accounts`, so it must be
    /// 已接受的 cross-bank pending 也纳入计算,避免连续两笔跨行支付都拿到同一个 / The accepted cross-bank pending is also included in the calculation to avoid getting the same two consecutive cross-bank payments.
    /// `chain_nonce + 1`。
    pub fn next_nonce(&self, user: &AccountId32) -> u64 {
        let ledger = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let account_next = ledger
            .accounts
            .get(user)
            .map(|s| s.cached_nonce.saturating_add(1))
            .unwrap_or(1);
        let pending_next = ledger
            .pending
            .iter()
            .filter(|p| &p.intent.payer_account_id == user)
            .map(|p| p.intent.nonce.saturating_add(1))
            .max()
            .unwrap_or(1);
        account_next.max(pending_next)
    }

    /// 待上链笔数。 / The number of strokes to be chained.
    pub fn pending_count(&self) -> usize {
        let ledger = self.inner.read().unwrap_or_else(|e| e.into_inner());
        ledger.pending.len()
    }

    /// 本地 `Σ accounts[*].confirmed`(分)。 / Local `Σ accounts[*].confirmed`(points).
    ///
    /// 用于 `settlement::reserve` 与链上 `BankTotalDeposits[my_bank]` / Used for `settlement::reserve` and `BankTotalDeposits[my_bank]` on the chain
    /// 主账对账。pending_debit / pending_credit 不计入:扫码支付在 pending 期间 / Reconciliation of the main account. pending_debit / pending_credit not included: scan the code to pay during the pending period
    /// 链上 `DepositBalance` 和本地 `confirmed` 同时保持"未扣"状态,settlement / On-chain `DepositBalance` and local `confirmed` maintain the "undeducted" state at the same time, settlement
    /// 上链后由 listener 同步扣减,两边始终保持相等。 / After the chain, it is deducted synchronously by the listener, and the two sides are always equal.
    pub fn confirmed_sum_snapshot(&self) -> u128 {
        let ledger = self.inner.read().unwrap_or_else(|e| e.into_inner());
        ledger
            .accounts
            .values()
            .fold(0u128, |acc, s| acc.saturating_add(s.confirmed))
    }

    // ---------------- 链上事件同步 ---------------- / ---------------- On-chain event synchronization ----------------

    /// 同步 `Deposited` 事件:L3 充值确认。 / Synchronize `Deposited` event: L3 recharge confirmation.
    pub fn on_deposited(&self, user: &AccountId32, amount: u128) {
        let mut ledger = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let state = ledger.accounts.entry(user.clone()).or_default();
        state.confirmed = state.confirmed.saturating_add(amount);
    }

    /// 同步 `Withdrawn` 事件:L3 提现确认。 / Synchronize the `Withdrawn` event: L3 withdrawal confirmation.
    pub fn on_withdrawn(&self, user: &AccountId32, amount: u128) {
        let mut ledger = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = ledger.accounts.get_mut(user) {
            state.confirmed = state.confirmed.saturating_sub(amount);
        }
    }

    /// 同步 `PaymentSettled` 事件:把 pending 落地到 confirmed。 / Synchronize the `PaymentSettled` event: put pending landing to confirmed.
    ///
    /// 传入 `(payer_bank_cid, recipient_bank_cid)` 与**本清算行** `my_bank_cid`,只对 / Enter `(payer_bank_cid, recipient_bank_cid)` and **this clearing bank** `my_bank_cid`, only for
    /// 属于本行的一侧动账(避免给不在本行的对手方新建 ghost 账户使 / Move the account on one side that belongs to the bank (avoid creating a new ghost account for the counterparty that is not in the bank
    /// `confirmed_sum_snapshot` 与链上 `BankTotalDeposits[my_bank_cid]` 虚高): / `confirmed_sum_snapshot` and `BankTotalDeposits[my_bank_cid]` on the chain):
    /// - `payer_bank_cid == my_bank_cid`:扣 payer(pending_debit / confirmed) / - `payer_bank_cid == my_bank_cid`: deduct payer(pending_debit / confirmed)
    /// - `recipient_bank_cid == my_bank_cid`:加 recipient(pending_credit / confirmed) / - `recipient_bank_cid == my_bank_cid`: plus recipient(pending_credit / confirmed)
    /// - 两者皆同(同行):两侧都动 / - Both are the same (the same): both sides move
    /// - 两者皆不同(跨行但 my_bank_cid 是第三方清算行):`listener.handle` 不会 / - Both are different (cross-bank but my_bank_cid is a third-party clearing bank): `listener.handle` will not
    ///   进来调用本方法(上游已过滤);兜底:不动任何账户 / call this method because upstream filtering excludes it; as a defensive fallback, leave every account unchanged.
    ///
    /// `tx_id` 仍从本地 pending 列表和 `accepted_tx_ids` 中清除(即使本行不是 / `tx_id` is still removed from the local pending list and `accepted_tx_ids` (even if this line is not
    /// payer_bank_cid,也可能是 citizenapp 误路由的 accept_payment,留着会导致 pending / payer_bank_cid, it may also be the accept_payment misrouted by citizenapp, which will lead to pending.
    /// 永远不消)。 / Never disappear).
    pub fn on_payment_settled(
        &self,
        tx_id: H256,
        payer: &AccountId32,
        payer_bank_cid: &[u8],
        recipient: &AccountId32,
        recipient_bank_cid: &[u8],
        my_bank_cid: &[u8],
        amount: u128,
        fee: u128,
    ) {
        let mut ledger = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let total = amount.saturating_add(fee);

        // 付款方属于本行:扣 pending_debit + confirmed / The payer belongs to the bank: deduct pending_debit + confirmed
        if payer_bank_cid == my_bank_cid {
            if let Some(state) = ledger.accounts.get_mut(payer) {
                state.pending_debit = state.pending_debit.saturating_sub(total);
                state.confirmed = state.confirmed.saturating_sub(total);
            }
        }
        // 收款方属于本行:清 pending_credit + 加 confirmed(新建或已有) / The payee belongs to the bank: clear pending_credit + plus confirmed (new or existing)
        if recipient_bank_cid == my_bank_cid {
            if let Some(state) = ledger.accounts.get_mut(recipient) {
                state.pending_credit = state.pending_credit.saturating_sub(amount);
                state.confirmed = state.confirmed.saturating_add(amount);
            } else {
                let s = L3AccountState {
                    confirmed: amount,
                    ..crate::ledger::L3AccountState::default()
                };
                ledger.accounts.insert(recipient.clone(), s);
            }
        }
        // 从 pending 列表移除(不论付/收任一侧 accept 时写入的) / Remove from the pending list (written when accept on either side of the payment/receive)
        ledger.pending.retain(|p| p.intent.tx_id != tx_id);
        ledger.accepted_tx_ids.remove(&tx_id);
    }

    // ---------------- 持久化 ---------------- / ---------------- Persistence ----------------

    /// 加密持久化到磁盘。 / Encryption persists to the disk.
    ///
    /// 当前恢复路径已接好,周期性落盘会在清算行 graceful shutdown / 运维任务中启用。 / At present, the recovery path has been connected, and the periodic drop will be enabled in the graceful shutdown / operation and maintenance task of the clearing line.
    #[allow(dead_code)]
    pub fn save_to_disk(&self, password: &str) -> Result<(), String> {
        let ledger = self.inner.read().map_err(|e| format!("账本锁错误:{e}"))?;
        // 简化持久化:只序列化 accounts 和 pending(accepted_tx_ids 可从 pending 重建) / Simplify persistence: only serialize accounts and pending (accepted_tx_ids can be rebuilt from pending)
        let accounts_enc = ledger
            .accounts
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<Vec<_>>()
            .encode();
        let pending_enc = ledger.pending.encode();

        let a_len = (accounts_enc.len() as u32).to_le_bytes();
        let p_len = (pending_enc.len() as u32).to_le_bytes();
        let mut plaintext = Vec::new();
        plaintext.extend_from_slice(&a_len);
        plaintext.extend_from_slice(&accounts_enc);
        plaintext.extend_from_slice(&p_len);
        plaintext.extend_from_slice(&pending_enc);

        let key = blake2_256(password.as_bytes());
        let encrypted: Vec<u8> = plaintext
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ key[i % 32])
            .collect();
        let tag = blake2_256(&[&key[..], &encrypted].concat());

        let mut data = Vec::new();
        data.extend_from_slice(&encrypted);
        data.extend_from_slice(&tag);

        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败:{e}"))?;
        }
        fs::write(&self.file_path, &data).map_err(|e| format!("写入账本失败:{e}"))?;
        Ok(())
    }

    /// 从磁盘解密恢复。 / Decryption and recovery from disk.
    pub fn load_from_disk(&self, password: &str) -> Result<usize, String> {
        if !self.file_path.exists() {
            return Ok(0);
        }
        let data = fs::read(&self.file_path).map_err(|e| format!("读取账本失败:{e}"))?;
        if data.len() < 32 {
            return Err("账本文件格式错误".to_string());
        }
        let (encrypted, tag) = data.split_at(data.len() - 32);
        let key = blake2_256(password.as_bytes());
        let expected = blake2_256(&[&key[..], encrypted].concat());
        if tag != expected {
            return Err("密码错误或账本损坏".to_string());
        }
        let plaintext: Vec<u8> = encrypted
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ key[i % 32])
            .collect();

        if plaintext.len() < 4 {
            return Err("账本数据不完整".to_string());
        }
        let a_len = u32::from_le_bytes(
            plaintext[..4]
                .try_into()
                .map_err(|_| "账本账户区长度字段损坏".to_string())?,
        ) as usize;
        if plaintext.len() < 4 + a_len + 4 {
            return Err("账本数据不完整".to_string());
        }
        let a_data = &plaintext[4..4 + a_len];
        let p_len = u32::from_le_bytes(
            plaintext[4 + a_len..4 + a_len + 4]
                .try_into()
                .map_err(|_| "账本待处理区长度字段损坏".to_string())?,
        ) as usize;
        let p_start = 4 + a_len + 4;
        let p_end = p_start.checked_add(p_len).ok_or("账本待处理区长度溢出")?;
        if p_end != plaintext.len() {
            return Err("账本待处理区长度不匹配".into());
        }
        let p_data = plaintext.get(p_start..p_end).ok_or("账本待处理区损坏")?;

        let accounts_vec: Vec<(AccountId32, L3AccountState)> =
            DecodeAll::decode_all(&mut &a_data[..])
                .map_err(|e| format!("解码 accounts 失败:{e}"))?;
        let pending: Vec<PendingPayment> = DecodeAll::decode_all(&mut &p_data[..])
            .map_err(|e| format!("解码 pending 失败:{e}"))?;

        let mut ledger = self.inner.write().map_err(|e| format!("账本锁错误:{e}"))?;
        ledger.accounts = accounts_vec.into_iter().collect();
        ledger.accepted_tx_ids = pending.iter().map(|p| p.intent.tx_id).collect();
        let count = pending.len();
        ledger.pending = pending;
        Ok(count)
    }

    // ---------------- 扫码支付核心业务逻辑 ---------------- / ---------------- Scan the code to pay the core business logic ----------------

    /// 接收 citizenapp 通过 RPC 提交的签名支付意图,执行完整本地校验 + 入账。 / Receive the signature payment intention submitted by citizenapp through RPC, and perform complete local verification + entry.
    ///
    /// 语义: / Semantic:
    /// 1. sr25519 验签(对 `intent.signing_hash()` 重算,与链上逻辑一致) / 1. sr25519 signature verification (recalculated for `intent.signing_hash()`, consistent with the on-chain logic)
    /// 2. tx_id 防重(`accepted_tx_ids` 不命中) / 2. tx_id heavy protection (`accepted_tx_ids` missed)
    /// 3. nonce 必须严格等于 `cached_nonce[payer] + 1` / 3. Nonce must be strictly equal to `cached_nonce[payer] + 1`
    /// 4. `current_block`(如果提供)必须 `<= intent.expires_at` / 4. `current_block` (if provided) must `<= intent.expires_at`
    /// 5. 可用余额 `confirmed - pending_debit` 必须 `>= amount + fee` / Five. Available balance `confirmed - pending_debit` must `>= amount + fee`
    /// 6. 成功 → `pending_debit += total`;`cached_nonce = intent.nonce`; / 6. Success → `pending_debit += total`;`cached_nonce = intent.nonce`;
    ///    `pending.push(PendingPayment{..})`;返回 `(tx_id, l2_ack_sig)`。 / `pending.push(PendingPayment{..}) `; Return `(tx_id, l2_ack_sig)`.
    ///
    /// [`current_block`] 本地已知最新区块高度。传 `None` 则跳过 `expires_at` 校验。 / [`current_block`] The latest local known block height. If you pass `None`, you will skip the `expires_at` check.
    ///
    /// [`l2_ack_sig_provider`] 清算行对"我承认这笔意图"的 64 字节签名。 / [`l2_ack_sig_provider`] The 64-byte signature of the clearing bank for "I acknowledge this intention".
    /// [`accepted_at`] RPC 层生成 ACK 前确定的 UNIX 秒时间戳,本地 pending 与响应共用。 / [`accepted_at`] The RPC layer generates the UNIX second timestamp determined before ACK, and the local pending is shared with the response.
    /// 直接验签入账入口,当前生产路径走链上批次提交。 / Directly enter the signature verification account entrance, and the current production path is submitted in batches on the chain.
    #[allow(dead_code)]
    pub fn accept_payment(
        &self,
        intent: PaymentIntent<AccountId32, u32>,
        payer_sig: [u8; 64],
        current_block: Option<u32>,
        l2_ack_sig_provider: [u8; 64],
        accepted_at: u64,
    ) -> Result<(H256, [u8; 64]), String> {
        let my_bank = intent.payer_bank_cid.clone();
        self.accept_payment_with_chain_state(
            intent,
            payer_sig,
            current_block,
            l2_ack_sig_provider,
            accepted_at,
            &my_bank,
            None,
            None,
        )
    }

    /// 接收支付意图并允许 RPC 层注入链上余额 / nonce。 / Receive payment intentions and allow the RPC layer to inject on-chain balance / nonce.
    ///
    ///
    /// - 本行付款(`intent.payer_bank_cid == my_bank_cid`)继续走本地 `accounts` 缓存,保持 / - Bank's payment (`intent.payer_bank_cid == my_bank_cid`) Continue to go to the local `accounts` cache, keep
    ///   已有充值/提现/同行扫码的行为。 / There has been the behavior of top-up/cash withdrawal/peer scanning code.
    /// - 跨行收款(`intent.recipient_bank_cid == my_bank_cid && intent.payer_bank_cid != my_bank_cid`) / - Incoming interbank payments (`intent.recipient_bank_cid == my_bank_cid && intent.payer_bank_cid != my_bank_cid`).
    ///   不创建付款方本地账户,而是使用链上 `DepositBalance[payer_bank_cid][payer]` / Instead of creating a local account for the payer, use `DepositBalance[payer_bank_cid][payer]` on the chain
    ///   与 `L3PaymentNonce[payer]`,再叠加本节点已接受未上链 pending 做早拒。 / With `L3PaymentNonce[payer]`, and then superimpose that this node has accepted the unchain pending as an early rejection.
    /// - 这样收款方清算节点可以主导跨行批次,同时不会污染本地主账对账快照。 / - In this way, the payee's settlement node can dominate the cross-bank batch without polluting the local master account reconciliation snapshot.
    pub fn accept_payment_with_chain_state(
        &self,
        intent: PaymentIntent<AccountId32, u32>,
        payer_sig: [u8; 64],
        current_block: Option<u32>,
        l2_ack_sig_provider: [u8; 64],
        accepted_at: u64,
        my_bank: &[u8],
        chain_confirmed: Option<u128>,
        chain_nonce: Option<u64>,
    ) -> Result<(H256, [u8; 64]), String> {
        // 1. sr25519 验签 / 1. sr25519 signature verification
        let msg = intent.signing_hash();
        let pub_bytes: [u8; 32] = intent.payer_account_id.clone().into();
        let public = Sr25519Public::from_raw(pub_bytes);
        let signature = Sr25519Signature::from_raw(payer_sig);
        if !sr25519_verify(&signature, &msg, &public) {
            return Err("L3 sr25519 签名验证失败".to_string());
        }

        // 2. expires_at(仅当提供 current_block 时校验) / 2. expires_at (check only when current_block is provided)
        if let Some(now_block) = current_block {
            if now_block > intent.expires_at {
                return Err(format!(
                    "支付意图已过期:current={now_block}, expires_at={}",
                    intent.expires_at
                ));
            }
        }

        // 3~6 写锁内一并处理(保证事务性) / 3~6 Write and process together in the lock (to ensure transactionality)
        let mut ledger = self.inner.write().map_err(|e| format!("账本锁错误:{e}"))?;

        if ledger.accepted_tx_ids.contains(&intent.tx_id) {
            return Err("tx_id 已被本地接受过,拒绝重复".to_string());
        }

        let total_debit = intent.amount.saturating_add(intent.fee);
        if intent.payer_bank_cid.as_slice() == my_bank {
            let state = ledger
                .accounts
                .entry(intent.payer_account_id.clone())
                .or_default();
            let expected_nonce = state.cached_nonce.saturating_add(1);
            if intent.nonce != expected_nonce {
                return Err(format!(
                    "L3 nonce 错位:expected={expected_nonce}, actual={}",
                    intent.nonce
                ));
            }

            let available = state.confirmed.saturating_sub(state.pending_debit);
            if available < total_debit {
                return Err(format!(
                    "清算行存款余额不足:需 {total_debit}, 可用 {available}"
                ));
            }

            // 本行付款才更新本地账户缓存;跨行收款方节点不能生成付款方 ghost 账户。 / The bank's payment only updates the local account cache; the cross-bank recipient node cannot generate the payer's ghost account.
            state.pending_debit = state.pending_debit.saturating_add(total_debit);
            state.cached_nonce = intent.nonce;
        } else if intent.recipient_bank_cid.as_slice() == my_bank {
            let base_nonce = chain_nonce.unwrap_or(0);
            let local_max_nonce = ledger
                .pending
                .iter()
                .filter(|p| p.intent.payer_account_id == intent.payer_account_id)
                .map(|p| p.intent.nonce)
                .max()
                .unwrap_or(base_nonce);
            let expected_nonce = base_nonce.max(local_max_nonce).saturating_add(1);
            if intent.nonce != expected_nonce {
                return Err(format!(
                    "L3 nonce 错位:expected={expected_nonce}, actual={}",
                    intent.nonce
                ));
            }

            let local_pending_debit = ledger
                .pending
                .iter()
                .filter(|p| p.intent.payer_account_id == intent.payer_account_id)
                .fold(0u128, |acc, p| {
                    acc.saturating_add(p.intent.amount.saturating_add(p.intent.fee))
                });
            let confirmed = chain_confirmed.unwrap_or(0);
            let available = confirmed.saturating_sub(local_pending_debit);
            if available < total_debit {
                return Err(format!(
                    "清算行存款余额不足:需 {total_debit}, 可用 {available}"
                ));
            }
        } else {
            return Err("支付意图不属于当前清算行节点".to_string());
        }

        ledger.accepted_tx_ids.insert(intent.tx_id);

        let tx_id = intent.tx_id;
        ledger.pending.push(PendingPayment {
            intent,
            payer_sig,
            accepted_at,
        });

        Ok((tx_id, l2_ack_sig_provider))
    }

    /// 回滚本地 pending(packer 提交 extrinsic 失败时调用)。 / Roll back the local pending (called when the packer submits extrinsic fails).
    ///
    /// 只有当回滚的 tx 正好是 payer 的最后一笔(nonce 为最大)时才回滚 nonce, / Roll back the nonce only when the reverted transaction is the payer's most recent one, with the highest nonce,
    /// 否则仅做 `pending_debit` 和列表剔除,避免破坏其他未提交笔的 nonce 链。 / Otherwise, only do `pending_debit` and list elimination to avoid destroying other unsubmitted nonce chains.
    pub fn reject_pending(&self, tx_id: H256) -> Result<(), String> {
        let mut ledger = self.inner.write().map_err(|e| format!("账本锁错误:{e}"))?;
        let Some(pos) = ledger.pending.iter().position(|p| p.intent.tx_id == tx_id) else {
            return Err("未找到对应 pending".to_string());
        };
        let p = ledger.pending.remove(pos);
        let total = p.intent.amount.saturating_add(p.intent.fee);
        if let Some(state) = ledger.accounts.get_mut(&p.intent.payer_account_id) {
            let had_local_debit = total > 0 && state.pending_debit >= total;
            if had_local_debit {
                state.pending_debit = state.pending_debit.saturating_sub(total);
            }
            if had_local_debit && state.cached_nonce == p.intent.nonce {
                state.cached_nonce = state.cached_nonce.saturating_sub(1);
            }
        }
        ledger.accepted_tx_ids.remove(&tx_id);
        Ok(())
    }

    /// 取出至多 `max_items` 笔 pending,用于 packer 组批次。 / Take out up to `max_items` pending and use it for packer group batch.
    /// 按 `accepted_at` 升序,保证上链顺序可预测。 / Follow the ascending order of `accepted_at` to ensure that the on-chain order is predictable.
    pub fn take_pending_for_batch(&self, max_items: usize) -> Vec<PendingPayment> {
        let ledger = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let mut items = ledger.pending.to_vec();
        items.sort_by_key(|p| p.accepted_at);
        items.into_iter().take(max_items).collect()
    }
}
#[cfg(test)]
#[path = "../tests/ledger.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/performance.rs"]
mod performance_tests;
