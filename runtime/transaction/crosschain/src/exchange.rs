//! 同钱包兑换的薄校验层；报价、资金池和执行继续复用上游。 / Thin same-wallet swap policy; upstream owns quotes, pools and execution.

use crate::{Config, ForeignOrigins, VerifiedRegistrations};
use frame_support::traits::fungible::NativeOrWithId;

/// 当前链本币或已验收外来资产的本地编号。 / The current chain's native asset or a verified foreign asset's local ID.
pub type Asset = NativeOrWithId<u32>;

/// 只开放本币与已验收外来国家资产，不创建资产或发送跨链消息。 / Admit native/verified-foreign pairs without creating assets or sending messages.
pub fn pair_allowed<T: Config>(a: &Asset, b: &Asset) -> bool {
    let id = match (a, b) {
        (Asset::Native, Asset::WithId(id)) | (Asset::WithId(id), Asset::Native) => *id,
        _ => return false,
    };
    ForeignOrigins::<T>::get(id)
        .is_some_and(|issuer| VerifiedRegistrations::<T>::contains_key(issuer))
}

/// 兑换、建池和流动性操作共用同一资产对限制。 / Swaps and liquidity operations share one pair policy.
pub fn call_assets_allowed<T>(call: &pallet_asset_conversion::Call<T>) -> bool
where
    T: Config + pallet_asset_conversion::Config<AssetKind = Asset>,
{
    use pallet_asset_conversion::Call;
    match call {
        Call::create_pool { asset1, asset2 }
        | Call::add_liquidity { asset1, asset2, .. }
        | Call::remove_liquidity { asset1, asset2, .. }
        | Call::touch { asset1, asset2 } => pair_allowed::<T>(asset1, asset2),
        Call::swap_exact_tokens_for_tokens { path, .. }
        | Call::swap_tokens_for_exact_tokens { path, .. } => {
            path.len() == 2 && pair_allowed::<T>(&path[0], &path[1])
        }
        _ => false,
    }
}

/// 收款或LP份额只能归本次签名账户。 / Swap proceeds and LP shares belong to the signer.
pub fn same_account<T: pallet_asset_conversion::Config>(
    who: &T::AccountId,
    call: &pallet_asset_conversion::Call<T>,
) -> bool {
    use pallet_asset_conversion::Call;
    match call {
        Call::swap_exact_tokens_for_tokens { send_to, .. }
        | Call::swap_tokens_for_exact_tokens { send_to, .. } => send_to == who,
        Call::add_liquidity { mint_to, .. } => mint_to == who,
        Call::remove_liquidity { withdraw_to, .. } => withdraw_to == who,
        Call::create_pool { .. } | Call::touch { .. } => true,
        _ => false,
    }
}
