//! 声明代币监管执行入口，当前未实现的监管操作明确拒绝。 / It is declared that the token regulatory execution entrance, and the regulatory operations that have not been realized at present are clearly rejected.

use crate::pallet::{BalanceOf, Config, Error};
use crate::proposal::{
    MonitorConfiscateProposal, MonitorForceCloseProposal, MonitorForceTransferProposal,
    MonitorFreezeProposal,
};
use frame_support::pallet_prelude::*;
use frame_system::pallet_prelude::BlockNumberFor;

/// NRC 监管:冻结特定持仓(调 pallet_assets::freeze + emit MonitorFrozen)。 / NRC supervision: freeze specific positions (pallet_assets::freeze + emit MonitorFrozen).
pub fn execute_monitor_freeze<T: Config>(
    _proposal: MonitorFreezeProposal<T::AccountId>,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// NRC 监管:解冻持仓(调 pallet_assets::thaw + emit MonitorUnfrozen)。 / NRC supervision: unfreeze the position (pallet_assets::thaw + emit MonitorUnfrozen).
pub fn execute_monitor_unfreeze<T: Config>(
    _proposal: MonitorFreezeProposal<T::AccountId>,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// NRC 监管:强制 burn(扣押,调 pallet_assets::burn_from + emit MonitorConfiscated)。 / NRC supervision: forced burn (seized, adjust pallet_assets::burn_from + emit MonitorConfiscated).
pub fn execute_monitor_confiscate<T: Config>(
    _proposal: MonitorConfiscateProposal<T::AccountId, BalanceOf<T>>,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// NRC 监管:强制划转(追赃,调 pallet_assets::transfer 跳过 from_account_id 同意)。 / NRC supervision: forced transfer (recovery, adjust pallet_assets::transfer skip from_account_id consent).
pub fn execute_monitor_force_transfer<T: Config>(
    _proposal: MonitorForceTransferProposal<T::AccountId, BalanceOf<T>>,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// NRC 监管:整币封禁入调度队列(30 天后由 on_finalize 销毁余额)。 / NRC supervision: The whole coin is blocked from entering the dispatch queue (the balance will be destroyed by on_finalize after 30 days).
///
/// 实装时 `expire_block = current_block + 30 * DAYS`, / When installed, `expire_block = current_block + 30 * DAYS`,
/// `ForceCloseSchedule::mutate(expire_block, |list| list.try_push(asset_id))`,
/// `Assets[asset_id].state = ForceClosed { close_block: expire_block }`(同事务)。 / `Assets[asset_id].state = ForceClosed { close_block: expire_block }`(same transaction).
/// 30 天后 `on_finalize(expire_block)` 取出 list 逐一执行 `pallet_assets::start_destroy`。 / After 30 days, `on_finalize(expire_block)` take out the list and execute `pallet_assets::start_destroy` one by one.
pub fn execute_monitor_force_close<T: Config>(
    _proposal: MonitorForceCloseProposal,
) -> DispatchResult {
    // 业务未实装(链上资产发行)。返回 Err 而非 Ok:执行入口必须 fail-closed, / The business is not installed (on-chain asset issuance). Return Err instead of Ok: the execution entrance must fail-closed,
    // 否则将来先接回调后写业务时,投票会"通过且无任何链上副作用"形成假成功。 / Otherwise, when receiving the callback first and then writing the business in the future, the vote will "pass without any on-chain side effects" to form a false success.
    Err(Error::<T>::NotImplemented.into())
}

/// `on_finalize(n)` 处理到期 ForceClose 队列。 / `on_finalize(n)` handles the expired ForceClose queue.
///
/// O(1) `take(n)` 取出当前块到期的 asset_id 列表 → 逐一 destroy。 / O(1) `take(n)` Take out the asset_id list of the current block expiration → destroy one by one.
/// 不扫主 Assets 表。 / Don't scan the main Assets table.
///
/// 本函数在 `on_finalize` 中执行,返回 `()` 且不得 panic(否则整链停止出块), / This function is executed in `on_finalize`, returns `()` and must not panic (otherwise the whole chain will stop blocking),
/// 故不能像其它执行入口那样 fail-closed。安全性由上游保证: / Therefore, it cannot fail-closed like other execution entrances. Security is guaranteed by the upstream:
/// `execute_monitor_force_close` 未实装期间一律返回 `NotImplemented`, / `execute_monitor_force_close` returns to `NotImplemented` during non-implementation periods,
/// `ForceCloseSchedule` 永远为空,本函数实际是无副作用空转。 / `ForceCloseSchedule` is always empty, and this function is actually idle without side effects.
pub fn process_force_close_schedule_on_finalize<T: Config>(_block: BlockNumberFor<T>) {
    // 队列消费未实装(链上资产发行);实装后按下面注释展开。 / Queue consumption is not installed (on-chain asset issuance); after installation, follow the comments below to expand.
    // let scheduled = ForceCloseSchedule::<T>::take(_block);
    // for asset_id in scheduled.iter() { pallet_assets::start_destroy(asset_id); ... }
}

/// 监管 callback 入口:VotingEngine JointVote 通过后路由到对应 execute_monitor_*。 / Supervision callback entrance: VotingEngine JointVote is routed to the corresponding execute_monitor_* after passing.
///
/// propose origin 校验(proposer_account_id ∈ NRC admins)已在 propose 阶段完成,callback 不再校验。 / The propose origin verification (proposer_account_id ∈ NRC admins) has been completed in the propose stage, and the callback is no longer verified.
pub fn dispatch_joint_callback<T: Config>(
    _action: [u8; 4],
    _proposal_data: &[u8],
) -> DispatchResult {
    // ACTION 路由未实装(链上资产发行):目标为 execute_monitor_freeze / unfreeze / ...。 / ACTION routing is not installed (on-chain asset issuance): the target is execute_monitor_freeze / unfreeze / ....
    // 未实装期间一律 fail-closed,禁止静默返回成功。 / During the non-installation period, it will be fail-closed, and it is forbidden to return to success silently.
    Err(Error::<T>::NotImplemented.into())
}
