//! 读取并消费单调支付nonce，防止支付意图重放。 / Read and consume monotonous payment nonce to prevent the payment intention from being replayed.

use crate::{Config, Error, L3PaymentNonce};

/// 消费 L3 的下一个 nonce。 / The next nonce of consumption L3.
///
/// 语义:`submitted_nonce` 必须严格等于链上当前值 + 1,否则拒绝。 / Semantic: `submitted_nonce` must be strictly equal to the current value on the chain + 1, otherwise it will be rejected.
/// 成功时把 `L3PaymentNonce[payer_account_id]` 更新为 `submitted_nonce`。 / When successful, update `L3PaymentNonce[payer_account_id]` to `submitted_nonce`.
pub fn consume_nonce<T: Config>(
    payer_account_id: &T::AccountId,
    submitted_nonce: u64,
) -> Result<(), Error<T>> {
    let current = L3PaymentNonce::<T>::get(payer_account_id);
    let expected = current.checked_add(1).ok_or(Error::<T>::L3NonceOverflow)?;
    if submitted_nonce != expected {
        return Err(Error::<T>::InvalidL3Nonce);
    }
    L3PaymentNonce::<T>::insert(payer_account_id, submitted_nonce);
    Ok(())
}

/// 查询 L3 的"下一个应该使用的 nonce"(供 citizenapp RPC 查询)。 / Query L3's "next nonce should be used" (for citizenapp RPC query).
///
/// citizenapp 在签名前先问清算行节点拿这个值,避免本地 nonce 与链上错位。 / Citizenapp asks the clearing line node to take this value before signing to avoid misaligning between the local nonce and the chain.
pub fn next_nonce<T: Config>(payer_account_id: &T::AccountId) -> u64 {
    L3PaymentNonce::<T>::get(payer_account_id).saturating_add(1)
}
