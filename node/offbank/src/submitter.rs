//! 组装已签名清算批次交易，并通过交易池提交。

use crate::keystore::SigningKey;
use crate::{ledger::OffbankLedger, Operator};
use codec::Encode;
use frame_support::traits::Get;
use frame_system_rpc_runtime_api::AccountNonceApi;
use nodeclient::types::FullClient;
use offbank::Item;
use sc_client_api::BlockBackend;
use sc_transaction_pool_api::TransactionPool;
use sc_transaction_pool_api::TransactionSource;
use sp_api::ProvideRuntimeApi;
use sp_blockchain::HeaderBackend;
use sp_core::H256;
use sp_runtime::AccountId32;
use sp_runtime::OpaqueExtrinsic;

/// 具体 pool 别名。与 `service.rs` 里 `Service` 第 5 项严格对齐: / Specific pool alias. Strictly align with item 5 of `Service` in `service.rs`:
/// `TransactionPoolHandle<opaque::Block, FullClient>`。
/// 注意:pool 约束的 Block 是 **opaque::Block**(OpaqueExtrinsic 版), / Note: The block constrained by pool is **opaque::Block** (OpaqueExtrinsic version),
/// 而不是 `runtime::Block`(带具体 UncheckedExtrinsic 版)。 / Instead of `runtime::Block` (with specific UncheckedExtrinsic version).
pub(crate) type TxPool = sc_transaction_pool::TransactionPoolHandle<runtime::opaque::Block, FullClient>;

// 交易含内层签名和外层首次公钥证明。交付为十六进制 JSON，按每行最坏开销先分批。
const PROOF_BYTES: usize = runtime::mldsa::SIGNATURE_ENVELOPE_BYTES;
pub(crate) const DELIVERY_BYTES: usize = 65_536;
pub(crate) fn delivery_limit() -> usize {
    use codec::MaxEncodedLen;
    let row = Item::max_encoded_len()
        + offbank::batch_item::AllocationIndex::max_encoded_len()
        + offbank::batch_item::Allocation::max_encoded_len();
    // 预留 JSON 字段、链、双方 CID、账户、岗位、摘要和三个向量的长度前缀。
    ((DELIVERY_BYTES - 2048 - 2 * PROOF_BYTES) / (2 * row)).min(128)
}

pub(crate) fn batch_limit() -> usize {
    use offbank::weights::WeightInfo;
    type Weights = <runtime::Runtime as offbank::Config>::WeightInfo;
    let limits = <<runtime::Runtime as frame_system::Config>::BlockWeights as Get<
        frame_system::limits::BlockWeights,
    >>::get();
    let limit = limits
        .get(frame_support::dispatch::DispatchClass::Normal)
        .max_extrinsic
        .unwrap_or(limits.max_block);
    let lengths = <<runtime::Runtime as frame_system::Config>::BlockLength as Get<
        frame_system::limits::BlockLength,
    >>::get();
    let bytes = *lengths.max.get(frame_support::dispatch::DispatchClass::Normal) as usize;
    let mut low = 0u32;
    let mut high = <<runtime::Runtime as offbank::Config>::MaxBatchSize as Get<u32>>::get();
    while low < high {
        let n = low + (high - low).div_ceil(2);
        if Weights::settle(n).saturating_mul(2).all_lte(limit)
            && (n as usize)
                .saturating_mul(<Item as codec::MaxEncodedLen>::max_encoded_len())
                .saturating_add(2 * PROOF_BYTES + 8192)
                <= bytes
        {
            low = n;
        } else {
            high = n - 1;
        }
    }
    low as usize
}

pub(crate) fn settle(operator: &Operator, ledger: &OffbankLedger, pool: &TxPool) -> Result<(), String> {
    let head = operator.head();
    let main = operator.authorize(head)?;
    let limit = batch_limit();
    if limit == 0 {
        return Err("当前区块预算不足".into());
    }
    let capital = crate::check_reserve(operator, ledger, head)?;
    let Some(batch) = ledger.prepare_batch(head, limit, capital)? else {
        return Ok(());
    };
    let digest = offbank::batch_item::batch_signing_hash::<runtime::Runtime>(
        ledger.genesis,
        &operator.offbank,
        &operator.role,
        &main,
        batch.seq,
        &batch.hash,
        &batch.items,
    );
    // 先保存原交付并等待每一家收款行持久预留。任何超时只能重投同一份清单。
    let signature = if batch.groups.is_empty() {
        SigningKey::sign_batch(&operator.key, &digest)?
    } else {
        let stored = ledger.original_delivery(batch.seq, batch.hash)?;
        let bytes = if let Some(bytes) = stored {
            bytes
        } else {
            let raw = SigningKey::sign_batch(&operator.key, &digest)?;
            let deliveries = batch
                .groups
                .keys()
                .map(|target| batch.delivery(ledger, target, &operator.role, &main, &operator.signer, &raw))
                .collect::<Result<Vec<_>, _>>()?;
            ledger.save_delivery(
                batch.seq,
                batch.hash,
                &serde_json::to_vec(&deliveries).map_err(|_| "交付编码失败")?,
            )?
        };
        let records: Vec<crate::ledger::Delivery> =
            serde_json::from_slice(&bytes).map_err(|_| "交付存档损坏")?;
        if records.len() != batch.groups.len() {
            return Err("交付目标不完整".into());
        }
        let mut signature: Option<Vec<u8>> = None;
        for (target, d) in batch.groups.keys().zip(records) {
            let v = d.verify(ledger.genesis, target)?;
            if v.payer != operator.offbank
                || v.main != main
                || v.role != operator.role
                || v.signer != operator.signer
                || v.hash != batch.hash
                || v.seq != batch.seq
                || v.items != batch.items
            {
                return Err("原交付权限或内容变化".into());
            }
            if signature.as_ref().is_some_and(|old| old != &v.signature) {
                return Err("批次签名不一致".into());
            }
            signature = Some(v.signature);
            operator.deliver(target, &d)?;
        }
        signature.ok_or("交付签名缺失")?
    };
    if operator.head() != head || operator.authorize(head)? != main {
        return Err("最终块或岗位变更".into());
    }
    // 批次确认和外层交易由同一岗位密钥签署，提交前释放读锁。
    let client = &*operator.client;
    let nonce = lookup_nonce(client, &operator.signer)?;
    let extrinsic = SigningKey::with_key(&operator.key, |key| {
        if key.account() != operator.signer {
            return Err("结算签名人已变更".into());
        }

        let call = runtime::RuntimeCall::Offbank(offbank::Call::settle {
            actor_cid_number: operator.offbank.clone(),
            actor_role_code: operator.role.clone(),
            institution_account_id: main,
            batch_seq: batch.seq,
            batch_hash: batch.hash,
            batch: encode_bounded_batch::<runtime::Runtime>(batch.items)?,
            batch_signature: encode_bounded_sig::<runtime::Runtime>(&signature)?,
        });
        build_signed_extrinsic(client, key, call, nonce)
    })?;
    let opaque: OpaqueExtrinsic = extrinsic.into();
    // 先持久化原哈希，拒绝与未知状态均不释放资金或生成新批次。
    let encoded = opaque.encode();
    let lengths = <<runtime::Runtime as frame_system::Config>::BlockLength as Get<
        frame_system::limits::BlockLength,
    >>::get();
    if encoded.len() > *lengths.max.get(frame_support::dispatch::DispatchClass::Normal) as usize {
        return Err("完整结算交易超过区块普通交易长度".into());
    }
    let hash = H256::from(sp_io::hashing::blake2_256(&encoded));
    if operator.head() != head {
        return Err("结算前最终块已变化".into());
    }
    ledger.submitted(head, batch.seq, batch.hash, hash)?;
    let returned = futures::executor::block_on(pool.submit_one(
        client.info().best_hash,
        TransactionSource::Local,
        opaque,
    ))
    .map_err(|_| "结算交易未确认，保留原哈希等待核对")?;
    if returned != hash {
        return Err("原交易哈希不一致".into());
    }
    Ok(())
}

fn lookup_nonce(client: &FullClient, account: &AccountId32) -> Result<u32, String> {
    let best_hash = client.info().best_hash;
    let api = client.runtime_api();
    api.account_nonce(best_hash, account.clone())
        .map_err(|e| format!("账户 nonce 查询失败: {e}"))
}

// ---------------- 纯函数工具(便于单测) ---------------- / ---------------- Pure function tool (convenient for single test) ----------------

pub fn encode_bounded_sig<T: offbank::pallet::Config>(
    sig: &[u8],
) -> Result<frame_support::BoundedVec<u8, <T as offbank::pallet::Config>::MaxBatchSignatureLength>, String> {
    runtime::extrinsic::signature_parts(sig).map_err(str::to_owned)?;
    sig.to_vec()
        .try_into()
        .map_err(|_| "batch_signature 超出 MaxBatchSignatureLength".to_string())
}

pub fn encode_bounded_batch<T: offbank::Config>(
    items: Vec<Item>,
) -> Result<frame_support::BoundedVec<Item, T::MaxBatchSize>, String> {
    items.try_into().map_err(|_| "批次数量越界".into())
}

pub(crate) fn build_signed_extrinsic(
    client: &FullClient,
    sender: &SigningKey,
    call: runtime::RuntimeCall,
    nonce: u32,
) -> Result<runtime::UncheckedExtrinsic, String> {
    let genesis_hash = client
        .block_hash(0)
        .map_err(|e| format!("读取 genesis_hash 失败:{e}"))?
        .ok_or_else(|| "Genesis block 尚未可用".to_string())?;

    let registered = crate::account_state(client, client.info().best_hash, sender)?;
    Ok(match sender {
        SigningKey::Sr(pair) => {
            runtime::Transaction::build_signed_extrinsic_local(call, genesis_hash, nonce, pair)
        }
        SigningKey::Ml { child, .. } => runtime::Transaction::build_pq_signed_extrinsic(
            call,
            genesis_hash,
            nonce,
            runtime::VERSION.spec_version,
            runtime::VERSION.transaction_version,
            child,
            !registered,
        ),
    })
}
#[cfg(test)]
#[path = "../tests/submitter.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/packer.rs"]
mod packer_tests;
