//! 组装已签名清算批次交易，并通过交易池提交。 / Assemble the signed liquidation batch transactions and submit them through the trading pool.

use crate::keystore::SigningKey;
use crate::packer::BatchSubmitter;
use codec::Decode;
use codec::Encode;
use frame_system_rpc_runtime_api::AccountNonceApi;
use nodeclient::types::FullClient;
use offchain::batch_item::OffchainBatchItem;
use sc_client_api::BlockBackend;
use sc_transaction_pool_api::TransactionPool;
use sc_transaction_pool_api::TransactionSource;
use sp_api::ProvideRuntimeApi;
use sp_blockchain::HeaderBackend;
use sp_core::sr25519;
use sp_core::Pair;
use sp_core::H256;
use sp_runtime::AccountId32;
use sp_runtime::OpaqueExtrinsic;
use std::sync::Arc;
use std::sync::RwLock;

/// 具体 pool 别名。与 `service.rs` 里 `Service` 第 5 项严格对齐: / Specific pool alias. Strictly align with item 5 of `Service` in `service.rs`:
/// `TransactionPoolHandle<opaque::Block, FullClient>`。
/// 注意:pool 约束的 Block 是 **opaque::Block**(OpaqueExtrinsic 版), / Note: The block constrained by pool is **opaque::Block** (OpaqueExtrinsic version),
/// 而不是 `runtime::Block`(带具体 UncheckedExtrinsic 版)。 / Instead of `runtime::Block` (with specific UncheckedExtrinsic version).
pub(crate) type TxPool =
    sc_transaction_pool::TransactionPoolHandle<runtime::opaque::Block, FullClient>;

/// 真正走 `TransactionPool` 提交 extrinsic 的 submitter。 / Really go to `TransactionPool` to submit extrinsic submitter.
pub(crate) struct PoolBatchSubmitter {
    client: Arc<FullClient>,
    /// substrate TransactionPool,调 `submit_one` 提交 extrinsic。 / Substrate TransactionPool, adjust `submit_one` to submit extrinsic.
    pool: Arc<TxPool>,
    /// 同一把清算行管理员 sr25519 私钥:既是 batch 内部 `batch_signature` 的 / The same clearing bank administrator sr25519 private key: both batch internal `batch_signature`
    /// 签名者,也是 V5 交易账户绑定摘要的签名者。 / The signer is also the signer of the V5 trading account binding summary.
    signing_key: Arc<RwLock<Option<SigningKey>>>,
}

impl PoolBatchSubmitter {
    pub fn new(
        client: Arc<FullClient>,
        pool: Arc<TxPool>,
        signing_key: Arc<RwLock<Option<SigningKey>>>,
    ) -> Self {
        Self {
            client,
            pool,
            signing_key,
        }
    }
}

impl BatchSubmitter for PoolBatchSubmitter {
    fn submit(
        &self,
        actor_cid_number: Vec<u8>,
        actor_role_code: Vec<u8>,
        institution_account_id: AccountId32,
        batch_seq: u64,
        batch_bytes: Vec<u8>,
        batch_signature: [u8; 64],
    ) -> Result<H256, String> {
        // 1. 解回 Vec<OffchainBatchItem> / 1. Resolve Vec<OffchainBatchItem>
        let batch = decode_batch_items(&batch_bytes)?;

        // 2. 构造 CID 与 batch_signature 的 runtime 有界类型。 / 2. Construct the runtime bounded type of CID and batch_signature.
        let actor_cid_number: offchain::InstitutionCidNumber = actor_cid_number
            .try_into()
            .map_err(|_| "actor_cid_number 超出 CID_NUMBER_MAX_BYTES".to_string())?;
        let actor_role_code: offchain::ActorRoleCode = actor_role_code
            .try_into()
            .map_err(|_| "actor_role_code 超出 64 字节".to_string())?;
        let sig_bounded =
            crate::submitter::encode_bounded_sig::<runtime::Runtime>(&batch_signature)?;

        // 3. 构造 BoundedVec<OffchainBatchItem, MaxBatchSize> / 3. Construct BoundedVec<OffchainBatchItem, MaxBatchSize>
        let batch_bounded = crate::submitter::encode_bounded_batch::<runtime::Runtime>(batch)?;

        // 4. 拼 RuntimeCall / 4. Pin RuntimeCall
        let call = runtime::RuntimeCall::Offchain(offchain::pallet::Call::submit_offchain_batch {
            actor_cid_number: actor_cid_number.clone(),
            actor_role_code,
            institution_account_id: institution_account_id.clone(),
            batch_seq,
            batch: batch_bounded,
            batch_signature: sig_bounded,
        });

        // 5. 从 signing_key 拿 sr25519 pair / Five. Take sr25519 pair from signing_key
        let guard = self
            .signing_key
            .read()
            .map_err(|e| format!("签名密钥锁读取失败:{e}"))?;
        let key = guard
            .as_ref()
            .ok_or_else(|| "清算行签名管理员密钥未加载".to_string())?;
        let sender_pair = key.pair.clone();
        drop(guard);

        // 6. 查链上 nonce(对 sender_pair 对应账户) / 6. Check the nonce on the chain (the corresponding account to sender_pair)
        let sender_account_id = AccountId32::from(sender_pair.public());
        let nonce = lookup_nonce(&self.client, &sender_account_id)?;

        // 7. 构造签名过的 extrinsic / Seven. Construct the signed extrinsic
        let extrinsic = build_signed_extrinsic(&self.client, &sender_pair, call, nonce)?;

        // 8. 真实提交到 TransactionPool。 / 8. Submit it to TransactionPool for real.
        //    `pool.submit_one` 返回 Future,packer 侧已经是 async 环境,但本 / `pool.submit_one` returns to Future, the packer side is already an async environment, but this
        //    trait `BatchSubmitter::submit` 保持 sync,因此用 `block_on`。 / Trait `BatchSubmitter::submit` keeps sync, so use `block_on`.
        //    若未来并发度上升,可把 trait 改 async + packer 内 .await。 / If the degree of cocurrency increases in the future, you can change the trait to .await in async + packer.
        let best_hash = self.client.info().best_hash;
        let opaque: OpaqueExtrinsic = extrinsic.into();
        let fut = self
            .pool
            .submit_one(best_hash, TransactionSource::Local, opaque);
        let tx_hash =
            futures::executor::block_on(fut).map_err(|e| format!("pool.submit_one 失败:{e:?}"))?;

        log::info!(
            "[PoolBatchSubmitter] extrinsic submitted, actor_cid_number={}, institution_account_id={institution_account_id:?} \
             batch_seq={batch_seq} nonce={nonce}"
            , String::from_utf8_lossy(actor_cid_number.as_slice())
        );

        // `TxPool::Hash` 实际是 `H256`。用 SCALE 编解码做稳妥的跨类型转换。 / `TxPool::Hash` is actually `H256`. Use SCALE coding and decoding for safe cross-type conversion.
        let hash_bytes = tx_hash.encode();
        H256::decode(&mut &hash_bytes[..]).map_err(|e| format!("TxHash 转 H256 失败:{e}"))
    }
}

/// 查询链上某账户最新 nonce。 / Check the latest nonce of an account on the chain.
///
/// runtime api 失败时绝不回退 0——nonce=0 会让整批交易被池以 / Never go back when runtime api fails. 0-nonce=0 will make the whole batch of transactions be pooled.
/// Stale 拒掉,而提交方只看到"提交失败"却不知道根因是 nonce 查询失败, / Stale rejects, and the submitter only sees "submission failure" but does not know that the root cause is the nonce query failure.
/// 必须把错误如实上抛。 / Mistakes must be thrown away truthfully.
fn lookup_nonce(client: &FullClient, account: &AccountId32) -> Result<u32, String> {
    let best_hash = client.info().best_hash;
    let api = client.runtime_api();
    api.account_nonce(best_hash, account.clone())
        .map_err(|e| format!("账户 nonce 查询失败: {e}"))
}

// ---------------- 纯函数工具(便于单测) ---------------- / ---------------- Pure function tool (convenient for single test) ----------------

/// 解 SCALE 字节为 `Vec<OffchainBatchItem>`(字段顺序与 runtime 严格一致)。 / Solve the SCALE byte as `Vec<OffchainBatchItem>` (the field order is strictly consistent with the runtime).
pub fn decode_batch_items(
    batch_bytes: &[u8],
) -> Result<Vec<OffchainBatchItem<AccountId32, u32>>, String> {
    <Vec<OffchainBatchItem<AccountId32, u32>>>::decode(&mut &batch_bytes[..])
        .map_err(|e| format!("batch_bytes 解码失败:{e}"))
}

/// 把 64 字节签名包装为 runtime `BatchSignatureOf<Runtime>`(`BoundedVec<u8, MaxBatchSignatureLength>`)。 / Package the 64-byte signature as runtime `BatchSignatureOf<Runtime>`(`BoundedVec<u8, MaxBatchSignatureLength>`).
pub fn encode_bounded_sig<T: offchain::pallet::Config>(
    sig: &[u8; 64],
) -> Result<
    frame_support::BoundedVec<u8, <T as offchain::pallet::Config>::MaxBatchSignatureLength>,
    String,
> {
    sig.to_vec()
        .try_into()
        .map_err(|_| "batch_signature 超出 MaxBatchSignatureLength".to_string())
}

/// 把 Vec<OffchainBatchItem> 包装为 `BoundedVec<_, MaxBatchSize>`。 / Package Vec<OffchainBatchItem> as `BoundedVec<_, MaxBatchSize>`.
type RuntimeBatch<T> = frame_support::BoundedVec<
    OffchainBatchItem<
        <T as frame_system::Config>::AccountId,
        frame_system::pallet_prelude::BlockNumberFor<T>,
    >,
    <T as offchain::pallet::Config>::MaxBatchSize,
>;

pub fn encode_bounded_batch<T: offchain::pallet::Config>(
    items: Vec<OffchainBatchItem<AccountId32, u32>>,
) -> Result<RuntimeBatch<T>, String>
where
    <T as frame_system::Config>::AccountId: From<AccountId32>,
    frame_system::pallet_prelude::BlockNumberFor<T>: From<u32>,
{
    let converted: Vec<_> = items
        .into_iter()
        .map(|it| {
            Ok(OffchainBatchItem {
                tx_id: it.tx_id,
                payer_account_id: it.payer_account_id,
                payer_bank_cid: it.payer_bank_cid,
                recipient_account_id: it.recipient_account_id,
                recipient_bank_cid: it.recipient_bank_cid,
                transfer_amount: it.transfer_amount,
                fee_amount: it.fee_amount,
                payer_sig: it.payer_sig,
                payer_nonce: it.payer_nonce,
                expires_at: it.expires_at.into(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    converted
        .try_into()
        .map_err(|_| "batch 超出 MaxBatchSize".to_string())
}

/// 构造签名 extrinsic（与 `node/src/benchmarks.rs::create_benchmark_extrinsic` 严格对齐）。 / Construct a signed extrinsic, aligned exactly with node/src/benchmarks.rs::create_benchmark_extrinsic.
///
/// 本函数是 **本步单测的重点**: / This function is **the key point of this step single test**:
/// - 参数确定性输入 → extrinsic 可 SCALE roundtrip / - Parameter deterministic input → extrinsic can SCALE roundtrip
/// - V5 账户绑定摘要可被 `sr25519_verify` 验证 / - V5 account binding summary can be verified by `sr25519_verify`
/// - TxExtension 顺序由 `runtime::TxExtension` 统一维护 / - TxExtension order is uniformly maintained by `runtime::TxExtension`
pub fn build_signed_extrinsic(
    client: &FullClient,
    sender: &sr25519::Pair,
    call: runtime::RuntimeCall,
    nonce: u32,
) -> Result<runtime::UncheckedExtrinsic, String> {
    let genesis_hash = client
        .block_hash(0)
        .map_err(|e| format!("读取 genesis_hash 失败:{e}"))?
        .ok_or_else(|| "Genesis block 尚未可用".to_string())?;

    Ok(runtime::Transaction::build_signed_extrinsic_local(
        call,
        genesis_hash,
        nonce,
        sender,
    ))
}
#[cfg(test)]
#[path = "../tests/submitter.rs"]
mod tests;
