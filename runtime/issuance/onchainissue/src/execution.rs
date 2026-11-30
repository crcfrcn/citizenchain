//! 声明代币发行业务执行入口，当前未开放的动作明确拒绝。 / It is declared that the token issuance business is executed at the entrance, and the currently unopened action is clearly rejected.

use crate::pallet::{Config, Error, OnchainAssetId};
use crate::proposal::{BurnProposal, CloseProposal, IssueProposal, MintProposal, TransferProposal};
use frame_support::pallet_prelude::*;

use crate::pallet::BalanceOf;

/// 创建用户代币（写入 storage + 调 pallet_assets::create）。 / Create user tokens (write storage + adjust pallet_assets::create).
///
/// 框架阶段占位,业务实装时步骤(callback 通过分支): / The framework stage occupies the place, and the steps when the business is installed (callback through the branch):
/// 1. `validation::ensure_institution_context` / `ensure_decimals_in_range` / `ensure_class_supported`
/// 2. 字段过黑名单(`validation::contains_blacklisted_word`) / 2. The field is blacklisted (`validation::contains_blacklisted_word`)
/// 3. 按全链机构费用协议从 actor CID 费用账户执行收费，不得使用管理员账户押金 / 3. Charges are carried out from the actor CID fee account according to the whole chain institution fee agreement, and the administrator account deposit shall not be used.
/// 4. 分配 AssetId(NextAssetId) / 4. Assign AssetId(NextAssetId)
/// 5. 调 `T::Assets::create(asset_id, owner, ...)` + `mint_into` 注入 initial_supply / 5. Call T::Assets::create(asset_id, owner, ...) and mint_into to allocate initial_supply.
/// 6. 写 Assets storage,emit AssetIssued 事件 / 6. Write Assets storage,emit AssetIssued event
///
pub fn execute_issue<T: Config>(
    _proposal: IssueProposal<T::AccountId, BalanceOf<T>>,
) -> DispatchResult
where
    BalanceOf<T>: From<u128>,
{
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// 增发(调 pallet_assets::mint_into + emit Minted)。 / Increase (to pallet_assets::mint_into + emit Minted).
pub fn execute_mint<T: Config>(
    _proposal: MintProposal<T::AccountId, BalanceOf<T>>,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// 销毁(调 pallet_assets::burn_from + emit Burned)。 / Destroy (to pallet_assets::burn_from + emit Burned).
pub fn execute_burn<T: Config>(
    _proposal: BurnProposal<T::AccountId, BalanceOf<T>>,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// 转账(调 pallet_assets::transfer + emit Transferred)。 / Transfer (transfer pallet_assets::transfer + emit Transferred).
pub fn execute_transfer<T: Config>(
    _proposal: TransferProposal<T::AccountId, BalanceOf<T>>,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// 关闭资产(调 pallet_assets::start_destroy + 销毁余额 + emit AssetClosed)。 / Close assets (adon pallet_assets::start_destroy + destroy balance + emit AssetClosed).
///
/// 链上资产发行：必须由 with_transaction 包裹，保证 OnchainIssue::Assets.state 与 / On-chain asset issuance: must be wrapped by with_transaction to ensure OnchainIssue::Assets.state and
/// pallet_assets::Asset.status 原子同步。 / pallet_assets::Asset.status Atomic synchronization.
pub fn execute_close<T: Config>(_proposal: CloseProposal) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// 业务 callback 入口:VotingEngine InternalVote 通过后路由到对应 execute_*。 / Business callback entrance: VotingEngine InternalVote is routed to the corresponding execute_* after passing.
///
/// 实装时按 proposal_data[0..7] = MODULE_TAG, [7..11] = ACTION 解码。 / When installed, decode according to proposal_data[0..7] = MODULE_TAG, [7..11] = ACTION.
/// propose origin 校验在 propose 阶段(`validate_proposer_origin`)已完成,callback 此处不再校验。 / The propose origin verification has been completed in the propose stage (`validate_proposer_origin`), and the callback will no longer be verified here.
pub fn dispatch_internal_callback<T: Config>(
    _action: [u8; 4],
    _proposal_data: &[u8],
) -> DispatchResult {
    // ACTION 路由未实装(链上资产发行):目标为 execute_issue / execute_mint / ...。 / ACTION routing is not installed (on-chain asset issuance): the target is execute_issue / execute_mint / ....
    // 未实装期间一律 fail-closed,禁止静默返回成功。 / During the non-installation period, it will be fail-closed, and it is forbidden to return to success silently.
    Err(Error::<T>::NotImplemented.into())
}

/// AssetId 自增辅助(NextAssetId 单调递增,从 1 开始)。 / AssetId self-increment assistance (NextAssetId monotonous increment, starting from 1).
pub fn allocate_asset_id<T: Config>() -> Result<OnchainAssetId, crate::pallet::Error<T>> {
    let next = crate::pallet::NextAssetId::<T>::get();
    let allocated = next;
    let new_next = next
        .checked_add(1)
        .ok_or(crate::pallet::Error::<T>::AssetIdOverflow)?;
    crate::pallet::NextAssetId::<T>::put(new_next);
    Ok(allocated)
}
