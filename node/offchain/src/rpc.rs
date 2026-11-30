//! 向用户提供清算余额、nonce和待处理数量查询及签名支付提交。 / Provide users with liquidation balance, nonce and pending quantity inquiry and signature payment submission.

use crate::ledger::OffchainLedger;
use crate::packer::BatchSigner;
use codec::Decode;
use codec::DecodeAll;
use codec::Encode;
use jsonrpsee::core::RpcResult;
use jsonrpsee::proc_macros::rpc;
use jsonrpsee::types::ErrorCode;
use jsonrpsee::types::ErrorObjectOwned;
use nodeclient::types::FullClient;
use offchain::batch_item::PaymentIntent;
use sc_client_api::StorageProvider;
use serde::Deserialize;
use serde::Serialize;
use sp_blockchain::HeaderBackend;
use sp_runtime::traits::SaturatedConversion;
use sp_runtime::AccountId32;
use sp_storage::StorageKey;
use std::sync::Arc;

/// 扫码支付 pallet 在 runtime `construct_runtime!` 中的实例名。与 / Scan the code to pay pallet in runtime `construct_runtime! The instance name in `. Give
/// `reserve.rs` 保持一致,storage key 前缀计算 `twox_128(PALLET_NAME)` 依赖它。 / `reserve.rs` is consistent, and the storage key prefix calculation `twox_128(PALLET_NAME)` depends on it.
const PALLET_NAME: &[u8] = b"Offchain";

/// 清算行节点暴露给 citizenapp 的查询 RPC。 / The query RPC exposed to citizenapp by the clearing line node.
///
/// 命名空间 `offchain`,方法名与扫码支付协议保持一致。 / The namespace `offchain`, the method name is consistent with the scanning payment protocol.
#[rpc(server, namespace = "offchain")]
pub trait OffchainClearingRpc {
    /// 查询 L3 在本清算行的**可用存款余额**(分)。 / Check the **available deposit balance**(points) of L3 in this clearing bank.
    ///
    /// 可用余额 = 链上 `DepositBalance` 同步值 - 本地已接受未上链扣款。 / Available balance = on-chain `DepositBalance` synchronous value - non-on-chain deductions have been accepted locally.
    #[method(name = "queryBalance")]
    fn query_balance(&self, user: AccountId32) -> RpcResult<u128>;

    /// 查询 L3 下一个应使用的 `nonce`。 / Query the `nonce` that should be used next in L3.
    ///
    /// citizenapp 本地保管 nonce 的同时,每次签名前问一次以防错位。 / While citizenapp keeps nonce locally, ask once before each signature to prevent misalignmance.
    #[method(name = "queryNextNonce")]
    fn query_next_nonce(&self, user: AccountId32) -> RpcResult<u64>;

    /// 查询本清算行待上链笔数(运维查看)。 / Query the number of pending links in this clearing line (operation and maintenance check).
    #[method(name = "queryPendingCount")]
    fn query_pending_count(&self) -> RpcResult<u64>;

    // ─── 扫码支付提交入口 ─── / ─── Scan the code to pay and submit the entrance ───

    /// 扫码支付提交入口。citizenapp 本地对 `PaymentIntent` 做 SCALE 编码后 / Scan the code to pay and submit the entrance. After citizenapp does SCALE coding for `PaymentIntent` locally
    /// 用 L3 sr25519 私钥签名,把 hex 形式的 intent 和 64 字节签名一起提交。 / Sign with L3 sr25519 private key and submit the intent in hex form together with the 64-byte signature.
    ///
    /// 节点侧: / Node side:
    /// - 反序列化 intent / - Deserialization intent
    /// - 验证 L3 sr25519 签名 / - Verify the signature of L3 sr25519
    /// - 校验绑定清算行 / 费率 / nonce / 可用余额 / - Check the binding clearing bank / rate / nonce / available balance
    /// - 入账到本地 pending 列表 / - Enter the account to the local pending list
    /// - 返回 tx_id + 清算行 ACK 签名 / - Return tx_id + clearing line ACK signature
    #[method(name = "submitPayment")]
    fn submit_payment(
        &self,
        intent_hex: String,
        payer_sig_hex: String,
    ) -> RpcResult<SubmitPaymentResp>;

    // ─── citizenapp 扫码前置查询 ─── / ─── citizenapp scan the code before query ───

    /// 查询 L3 当前绑定的清算行 CID 文本(对应链上 `UserBank[user]` 的值)。 / Query the CID text of the clearing line currently bound by L3 (corresponding to the value of `UserBank[user]` on the chain).
    ///
    /// citizenapp 在扫码付款前调用,以确定"本人付款方清算行"(`payer_bank_cid`)。 / The citizenapp is called before scanning the code to pay to determine the "payer's clearing bank" (`payer_bank_cid`).
    /// 未绑定返回 `None`,调用方据此提示用户先完成绑定流程。 / If it is not bound, it will return `None`, and the caller will prompt the user to complete the binding process first.
    #[method(name = "queryUserBank")]
    fn query_user_bank(&self, user: AccountId32) -> RpcResult<Option<String>>;

    /// 查询指定清算行当前生效费率(对应链上 `L2FeeRateBp[bank]`)。 / Query the current effective rate of the designated clearing bank (corresponding to `L2FeeRateBp[bank]` on the chain).
    ///
    /// 返回 `rate_bp`(万分之一)与 `min_fee_fen`(最低手续费,分)。 / Return `rate_bp` (one in ten thousand) and `min_fee_fen` (minimum handling fee, points).
    /// citizenapp 据此在 UI 上展示费率与预计扣费,并本地预计算 `fee_amount` / Accordingly, citizenapp displays the rate and expected deduction on the UI, and calculates `fee_amount` locally.
    /// 以便构造 `PaymentIntent`。runtime `ValueQuery` 默认 0,本 RPC 同步 / In order to construct `PaymentIntent`. Runtime `ValueQuery` default 0, this RPC synchronization
    /// 把 0 映射为"费率未设置"提示,调用方应拒绝提交。 / Map 0 to the prompt "rate not set", and the caller should refuse to submit.
    #[method(name = "queryFeeRate")]
    fn query_fee_rate(&self, bank_cid: String) -> RpcResult<FeeRateResp>;
}

/// 扫码支付提交响应。 / Scan the code to pay and submit the response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitPaymentResp {
    /// 本笔支付 tx_id 的 hex(含 `0x` 前缀)。 / This payment is the hex of tx_id (including the prefix `0x`).
    pub tx_id: String,
    /// 清算行 ACK 签名的 hex(64 字节 = 128 hex,含 `0x` 前缀)。 / The hex of the ACK signature of the clearing line (64 bytes = 128 hex, including the prefix `0x`).
    pub l2_ack_sig: String,
    /// 节点接受本笔的 UNIX 秒时间戳。 / The node accepts the UNIX second timestamp of this pen.
    pub accepted_at: u64,
}

/// 清算行费率查询响应(`offchain_queryFeeRate`)。 / Clearing bank rate inquiry response (`offchain_queryFeeRate`).
///
/// 与 runtime `fee_config::calc_fee` 口径对齐:fee = `max(amount * rate_bp / 10_000, min_fee_fen)`, / Align with runtime `fee_config::calc_fee` caliber: fee = `max(amount * rate_bp / 10_000, min_fee_fen)`,
/// 四舍五入规则同 runtime。 / The rounding rule is the same as runtime.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeeRateResp {
    /// 清算行当前生效费率(万分之一)。runtime 未配置时为 0,调用方应拒绝提交。 / The current effective rate of the clearing bank (one in ten thousand). When the runtime is not configured, it is 0, and the caller should refuse to submit.
    pub rate_bp: u32,
    /// 最低手续费(分),= `primitives::fee_policy::OFFCHAIN_MIN_FEE`(当前 1 分 = 0.01 元)。 / Minimum handling fee (points), = `primitives::fee_policy::OFFCHAIN_MIN_FEE` (current 1 point = 0.01 yuan).
    pub min_fee_fen: u128,
}

/// 清算行 RPC 的具体实现。`derive(Clone)` 让 service.rs 能把 `Arc<Self>` 里 / The specific implementation of the RPC of the clearing line. `derive(Clone)` allows service.rs to put in `Arc<Self>`
/// 的内容 owned 地传给 `into_rpc`;内部字段只有 Arc,clone 廉价。 / The content is passed to `into_rpc`; the internal field is only Arc, clone is cheap.
#[derive(Clone)]
pub struct OffchainClearingRpcImpl {
    ledger: Arc<OffchainLedger>,
    /// 用于读取链上 storage(`UserBank` / `DepositBalance` / `L3PaymentNonce` / `L2FeeRateBp`)。 / Used to read on-chain storage(`UserBank` / `DepositBalance` / `L3PaymentNonce` / `L2FeeRateBp`).
    client: Arc<FullClient>,
    /// 当前节点归属的清算行 **CID**(机构唯一永久主键),用于拒绝错路由支付。 / The clearing line **CID** (the only permanent primary key of the institution) to which the current node belongs is used to reject the wrong route payment.
    bank_cid: Vec<u8>,
    /// 复用清算行管理员签名器生成 L2 ACK。 / Reuse the clearing line administrator signer to generate L2 ACK.
    ack_signer: Arc<dyn BatchSigner>,
}

impl OffchainClearingRpcImpl {
    pub fn new(
        ledger: Arc<OffchainLedger>,
        client: Arc<FullClient>,
        bank_cid: Vec<u8>,
        ack_signer: Arc<dyn BatchSigner>,
    ) -> Self {
        Self {
            ledger,
            client,
            bank_cid,
            ack_signer,
        }
    }

    fn read_user_bank(&self, user: &AccountId32) -> RpcResult<Option<Vec<u8>>> {
        let best = self.client.info().best_hash;
        let key = user_bank_storage_key(user);
        let raw = self
            .client
            .storage(best, &key)
            .map_err(|e| rpc_err(ErrorCode::InternalError, format!("storage 读取失败:{e}")))?;
        match raw {
            None => Ok(None),
            // 值为 InstitutionCidNumber(BoundedVec<u8>),SCALE 与 Vec<u8> 等价。 / The value is InstitutionCidNumber(BoundedVec<u8>), SCALE is equivalent to Vec<u8>.
            Some(data) => Vec::<u8>::decode(&mut &data.0[..])
                .map(Some)
                .map_err(|e| rpc_err(ErrorCode::InternalError, format!("CID 解码失败:{e}"))),
        }
    }

    fn read_fee_rate(&self, bank_cid: &[u8]) -> RpcResult<u32> {
        let best = self.client.info().best_hash;
        let key = l2_fee_rate_bp_storage_key(bank_cid);
        let raw = self
            .client
            .storage(best, &key)
            .map_err(|e| rpc_err(ErrorCode::InternalError, format!("storage 读取失败:{e}")))?;
        match raw {
            None => Ok(0),
            Some(data) => u32::decode(&mut &data.0[..])
                .map_err(|e| rpc_err(ErrorCode::InternalError, format!("u32 解码失败:{e}"))),
        }
    }

    fn read_l3_payment_nonce(&self, user: &AccountId32) -> RpcResult<u64> {
        let best = self.client.info().best_hash;
        let key = l3_payment_nonce_storage_key(user);
        let raw = self
            .client
            .storage(best, &key)
            .map_err(|e| rpc_err(ErrorCode::InternalError, format!("storage 读取失败:{e}")))?;
        match raw {
            None => Ok(0),
            Some(data) => u64::decode(&mut &data.0[..])
                .map_err(|e| rpc_err(ErrorCode::InternalError, format!("u64 解码失败:{e}"))),
        }
    }

    fn read_deposit_balance(&self, bank_cid: &[u8], user: &AccountId32) -> RpcResult<u128> {
        let best = self.client.info().best_hash;
        let key = deposit_balance_storage_key(bank_cid, user);
        let raw = self
            .client
            .storage(best, &key)
            .map_err(|e| rpc_err(ErrorCode::InternalError, format!("storage 读取失败:{e}")))?;
        match raw {
            None => Ok(0),
            Some(data) => u128::decode(&mut &data.0[..])
                .map_err(|e| rpc_err(ErrorCode::InternalError, format!("u128 解码失败:{e}"))),
        }
    }
}

impl OffchainClearingRpcServer for OffchainClearingRpcImpl {
    fn query_balance(&self, user: AccountId32) -> RpcResult<u128> {
        Ok(self.ledger.available_balance(&user))
    }

    fn query_next_nonce(&self, user: AccountId32) -> RpcResult<u64> {
        let chain_next = self.read_l3_payment_nonce(&user)?.saturating_add(1);
        Ok(chain_next.max(self.ledger.next_nonce(&user)))
    }

    fn query_pending_count(&self) -> RpcResult<u64> {
        Ok(self.ledger.pending_count() as u64)
    }

    fn submit_payment(
        &self,
        intent_hex: String,
        payer_sig_hex: String,
    ) -> RpcResult<SubmitPaymentResp> {
        // 1. 解析 intent SCALE hex → PaymentIntent / 1. Analyze intent SCALE hex → PaymentIntent
        let intent_bytes = decode_hex(&intent_hex)
            .map_err(|e| rpc_err(ErrorCode::InvalidParams, format!("intent_hex 解析失败:{e}")))?;
        let intent = PaymentIntent::<AccountId32, u32>::decode_all(&mut &intent_bytes[..])
            .map_err(|e| {
                rpc_err(
                    ErrorCode::InvalidParams,
                    format!("PaymentIntent SCALE 反序列化失败:{e}"),
                )
            })?;

        // 2. 解析签名 hex → 64 字节 / 2. Parse signature hex → 64 bytes
        let sig_bytes = decode_hex(&payer_sig_hex)
            .map_err(|e| rpc_err(ErrorCode::InvalidParams, format!("sig_hex 解析失败:{e}")))?;
        if sig_bytes.len() != 64 {
            return Err(rpc_err(
                ErrorCode::InvalidParams,
                format!("payer_sig 必须 64 字节,实际 {}", sig_bytes.len()),
            ));
        }
        let mut payer_sig = [0u8; 64];
        payer_sig.copy_from_slice(&sig_bytes);

        // 3. 链上状态早拒:错路由、绑定漂移、费率不一致都不进入 pending。 / 3. On-chain status early rejection: wrong routing, binding drift, and inconsistent rates will not enter pending.
        if intent.recipient_bank_cid != self.bank_cid {
            return Err(rpc_err(
                ErrorCode::InvalidParams,
                "recipient_bank_cid 不属于当前清算行节点",
            ));
        }
        let payer_bank = self.read_user_bank(&intent.payer_account_id)?;
        if payer_bank.as_ref() != Some(&intent.payer_bank_cid) {
            return Err(rpc_err(
                ErrorCode::InvalidParams,
                "payer_bank_cid 与链上 UserBank[payer] 不一致",
            ));
        }
        let recipient_bank = self.read_user_bank(&intent.recipient_account_id)?;
        if recipient_bank.as_ref() != Some(&intent.recipient_bank_cid) {
            return Err(rpc_err(
                ErrorCode::InvalidParams,
                "recipient_bank_cid 与链上 UserBank[recipient] 不一致",
            ));
        }
        let rate_bp = self.read_fee_rate(&intent.recipient_bank_cid)?;
        if rate_bp == 0 {
            return Err(rpc_err(ErrorCode::InvalidParams, "收款方清算行费率未配置"));
        }
        let expected_fee = calc_fee(intent.amount, rate_bp)
            .map_err(|e| rpc_err(ErrorCode::InvalidParams, format!("手续费计算失败:{e}")))?;
        if intent.fee != expected_fee {
            return Err(rpc_err(
                ErrorCode::InvalidParams,
                format!(
                    "手续费不匹配:expected={expected_fee}, actual={}",
                    intent.fee
                ),
            ));
        }

        let current_block: u32 = self.client.info().best_number.saturated_into();
        let accepted_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let ack_message = l2_ack_signing_message(&self.bank_cid, &intent, &payer_sig, accepted_at);
        let l2_ack = self
            .ack_signer
            .sign_batch(&ack_message)
            .map_err(|e| rpc_err(ErrorCode::InternalError, format!("L2 ACK 签名失败:{e}")))?;

        // 4. 调 ledger 执行 L3 签名、nonce、余额校验并写入 pending。 / 4. Adjust ledger to execute L3 signature, nonce, balance check and write pending.
        //
        // 收款方主导清算后,跨行支付会提交到收款方清算节点。此时付款方 / After the payee leads the liquidation, the interbank payment will be submitted to the payee's liquidation node. At this time, the payer
        // 不属于本地 ledger,必须读取链上权威 `DepositBalance/L3PaymentNonce` / It does not belong to the local ledger and must read the authoritative `DepositBalance/L3PaymentNonce` on the chain.
        // 做校验,不能把付款方写成本地 ghost 账户。 / For verification, the payer can't write the cost of ghost account.
        let cross_bank = intent.payer_bank_cid != self.bank_cid;
        let (chain_confirmed, chain_nonce) = if cross_bank {
            (
                Some(self.read_deposit_balance(&intent.payer_bank_cid, &intent.payer_account_id)?),
                Some(self.read_l3_payment_nonce(&intent.payer_account_id)?),
            )
        } else {
            (None, None)
        };
        let (tx_id, l2_ack) = self
            .ledger
            .accept_payment_with_chain_state(
                intent,
                payer_sig,
                Some(current_block),
                l2_ack,
                accepted_at,
                &self.bank_cid,
                chain_confirmed,
                chain_nonce,
            )
            .map_err(|e| rpc_err(ErrorCode::InvalidParams, e))?;

        Ok(SubmitPaymentResp {
            tx_id: format!("0x{}", encode_hex(tx_id.as_bytes())),
            l2_ack_sig: format!("0x{}", encode_hex(&l2_ack)),
            accepted_at,
        })
    }

    fn query_user_bank(&self, user: AccountId32) -> RpcResult<Option<String>> {
        // 返回该用户绑定清算行的 CID 文本(CID 为 ASCII);未绑定返回 None。 / Returns the CID text of the user's binding clearing line (CID is ASCII); None is returned if it is not bound.
        Ok(self
            .read_user_bank(&user)?
            .map(|c| String::from_utf8_lossy(&c).into_owned()))
    }

    fn query_fee_rate(&self, bank_cid: String) -> RpcResult<FeeRateResp> {
        let rate_bp = self.read_fee_rate(bank_cid.as_bytes())?;
        Ok(FeeRateResp {
            rate_bp,
            min_fee_fen: primitives::fee_policy::OFFCHAIN_MIN_FEE,
        })
    }
}

/// 与 runtime `settlement::calc_fee` 保持一致:按万分比四舍五入,最低取 `primitives::fee_policy::OFFCHAIN_MIN_FEE`。 / Be consistent with runtime `settlement::calc_fee`: round by ten thousand, and take the lowest `primitives::fee_policy::OFFCHAIN_MIN_FEE`.
fn calc_fee(transfer_amount: u128, rate_bp: u32) -> Result<u128, &'static str> {
    let numerator = transfer_amount
        .checked_mul(rate_bp as u128)
        .ok_or("fee overflow")?;
    let quotient = numerator / 10_000;
    let remainder = numerator % 10_000;
    let rounded = if remainder >= 5_000 {
        quotient + 1
    } else {
        quotient
    };
    Ok(std::cmp::max(
        rounded,
        primitives::fee_policy::OFFCHAIN_MIN_FEE,
    ))
}

/// 构造 L2 ACK 签名消息(唯一原语): / Construct L2 ACK signature message (unique original language):
/// `signing_message(OP_SIGN_L2_ACK, SCALE(bank_cid) || SCALE(intent) || payer_sig || accepted_at_le)`。
/// 变长 `bank_cid` 用 `Compact(len)||bytes` 自定界(与 `batch_signing_hash` 一致), / Change the length `bank_cid` with `Compact(len)||bytes` custom boundary (consistent with `batch_signing_hash`),
/// 与后随的 `SCALE(intent)` 之间无边界歧义。 / There is no boundary ambiguity between it and the following `SCALE(intent)`.
/// 注:citizenapp 侧 ACK 验签为 Step 3 待启用;启用时须按同一布局补跨语言金标。 / Note: ACK signature verification on the citizenapp side is to be enabled for Step 3; when enabled, you must make up the cross-language golden fixtures according to the same layout.
fn l2_ack_signing_message(
    bank_cid: &[u8],
    intent: &PaymentIntent<AccountId32, u32>,
    payer_sig: &[u8; 64],
    accepted_at: u64,
) -> [u8; 32] {
    let bank_cid_scale = bank_cid.to_vec().encode();
    let intent_bytes = intent.encode();
    let mut scale_payload = Vec::with_capacity(bank_cid_scale.len() + intent_bytes.len() + 64 + 8);
    scale_payload.extend_from_slice(&bank_cid_scale);
    scale_payload.extend_from_slice(&intent_bytes);
    scale_payload.extend_from_slice(payer_sig);
    scale_payload.extend_from_slice(&accepted_at.to_le_bytes());
    primitives::sign::signing_message(primitives::sign::OP_SIGN_L2_ACK, &scale_payload)
}

/// 构造 `UserBank[user]` 的 storage key(键 = AccountId,值 = InstitutionCidNumber CID)。 / Construct the storage key of `UserBank[user]` (key = AccountId, value = InstitutionCidNumber CID).
fn user_bank_storage_key(user: &AccountId32) -> StorageKey {
    let encoded = user.encode();
    let mut k = Vec::with_capacity(16 + 16 + 16 + encoded.len());
    k.extend_from_slice(&sp_io::hashing::twox_128(PALLET_NAME));
    k.extend_from_slice(&sp_io::hashing::twox_128(b"UserBank"));
    k.extend_from_slice(&sp_io::hashing::blake2_128(&encoded));
    k.extend_from_slice(&encoded);
    StorageKey(k)
}

/// 构造 `L2FeeRateBp[bank]` 的 storage key(键 = InstitutionCidNumber CID,值 = u32)。 / Construct the storage key of `L2FeeRateBp[bank]` (key = InstitutionCidNumber CID, value = u32).
fn l2_fee_rate_bp_storage_key(bank_cid: &[u8]) -> StorageKey {
    // CID 键 = InstitutionCidNumber(BoundedVec<u8>),SCALE = Compact(len) || bytes。 / CID key = InstitutionCidNumber(BoundedVec<u8>),SCALE = Compact(len) || bytes.
    let encoded = bank_cid.encode();
    let mut k = Vec::with_capacity(16 + 16 + 16 + encoded.len());
    k.extend_from_slice(&sp_io::hashing::twox_128(PALLET_NAME));
    k.extend_from_slice(&sp_io::hashing::twox_128(b"L2FeeRateBp"));
    k.extend_from_slice(&sp_io::hashing::blake2_128(&encoded));
    k.extend_from_slice(&encoded);
    StorageKey(k)
}

/// 构造 `L3PaymentNonce[user]` 的 storage key(`StorageMap<_, Blake2_128Concat, AccountId, u64, ValueQuery>`)。 / Construct the storage key(`StorageMap<_, Blake2_128Concat, AccountId, u64, ValueQuery>`) of `L3PaymentNonce[user]`.
fn l3_payment_nonce_storage_key(user: &AccountId32) -> StorageKey {
    let encoded = user.encode();
    let mut k = Vec::with_capacity(16 + 16 + 16 + encoded.len());
    k.extend_from_slice(&sp_io::hashing::twox_128(PALLET_NAME));
    k.extend_from_slice(&sp_io::hashing::twox_128(b"L3PaymentNonce"));
    k.extend_from_slice(&sp_io::hashing::blake2_128(&encoded));
    k.extend_from_slice(&encoded);
    StorageKey(k)
}

/// 构造 `DepositBalance[bank][user]` 的 storage key。 / Construct the storage key of `DepositBalance[bank][user]`.
///
/// runtime 定义为 `StorageDoubleMap<_, Blake2_128Concat, InstitutionCidNumber,
/// Blake2_128Concat, AccountId, u128>`:一级键 = CID(Compact(len)||bytes 变长),
/// 二级键 = AccountId(定长 32B),各自 `blake2_128(编码) || 编码`。
/// The runtime uses StorageDoubleMap<_, Blake2_128Concat, InstitutionCidNumber, Blake2_128Concat, AccountId, u128>. The first key is the variable-length SCALE-encoded CID (Compact(len) || bytes), and the second is the fixed 32-byte AccountId. Each contributes blake2_128(encoded) || encoded.
fn deposit_balance_storage_key(bank_cid: &[u8], user: &AccountId32) -> StorageKey {
    // 一级键 CID = BoundedVec<u8> SCALE = Compact(len) || bytes;二级键 user = AccountId32(32B)。 / First-level key CID = BoundedVec<u8> SCALE = Compact(len) || bytes; second-level key user = AccountId32(32B).
    let bank_encoded = bank_cid.encode();
    let user_encoded = user.encode();
    let mut k = Vec::with_capacity(16 + 16 + 16 + bank_encoded.len() + 16 + user_encoded.len());
    k.extend_from_slice(&sp_io::hashing::twox_128(PALLET_NAME));
    k.extend_from_slice(&sp_io::hashing::twox_128(b"DepositBalance"));
    k.extend_from_slice(&sp_io::hashing::blake2_128(&bank_encoded));
    k.extend_from_slice(&bank_encoded);
    k.extend_from_slice(&sp_io::hashing::blake2_128(&user_encoded));
    k.extend_from_slice(&user_encoded);
    StorageKey(k)
}

// ─── 内部工具 ─── / ─── Internal tools ───

/// 解析 hex(支持 `0x` 前缀),与现有 citizenapp / offchain 客户端风格一致。 / Parse hex (supports `0x` prefix), which is consistent with the existing citizenapp / offchain client style.
fn decode_hex(input: &str) -> Result<Vec<u8>, String> {
    let text = input.strip_prefix("0x").unwrap_or(input);
    if text.is_empty() {
        return Ok(Vec::new());
    }
    if !text.len().is_multiple_of(2) {
        return Err("hex 长度必须偶数".to_string());
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for i in (0..text.len()).step_by(2) {
        let byte =
            u8::from_str_radix(&text[i..i + 2], 16).map_err(|e| format!("非法 hex 字节: {e}"))?;
        out.push(byte);
    }
    Ok(out)
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>()
}

/// 通用错误构造器。 / General error constructor.
pub(crate) fn rpc_err<T: Into<String>>(code: ErrorCode, msg: T) -> ErrorObjectOwned {
    ErrorObjectOwned::owned::<()>(code.code(), msg.into(), None)
}
#[cfg(test)]
#[path = "../tests/rpc.rs"]
mod tests;
