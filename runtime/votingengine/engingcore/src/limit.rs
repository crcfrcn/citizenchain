//! 按提案主体统一限制活跃提案数量，释放终态占用。 / Limit the number of active proposals according to the subject of the proposal, and release the final occupation.

use crate::pallet::{self, Config, Error};
use crate::ProposalSubject;
use frame_support::pallet_prelude::*;

/// 尝试为主体新增一个活跃提案。 / Try to add an active proposal to the subject.
/// 成功返回 Ok(())，达到上限返回 Err。 / Successfully return Ok(()), and return Err when the upper limit is reached.
pub fn try_add_active_proposal<T: Config>(
    subject: ProposalSubject<T::AccountId>,
    proposal_id: u128,
) -> DispatchResult {
    pallet::ActiveProposalsBySubject::<T>::try_mutate(subject, |ids| {
        ensure!(
            (ids.len() as u32) < T::MaxActiveProposals::get(),
            Error::<T>::ActiveProposalLimitReached
        );
        ids.try_push(proposal_id)
            .map_err(|_| Error::<T>::ActiveProposalLimitReached)?;
        Ok(())
    })
}

/// 尝试为多个主体新增同一个活跃提案。 / Try to add the same active proposal to multiple subjects.
///
/// 多机构提案会关联多个 CID,在创建事务中逐个写入; / Multi-institutional proposals will be associated with multiple CIDs and written one by one in the creation transaction;
/// 任一主体达到上限时事务回滚,不会留下部分写入。 / When any subject reaches the upper limit, the transaction rolls back, leaving no partial writing.
pub fn try_add_active_proposals<T: Config>(
    subjects: sp_std::vec::Vec<ProposalSubject<T::AccountId>>,
    proposal_id: u128,
) -> DispatchResult {
    for subject in subjects {
        try_add_active_proposal::<T>(subject, proposal_id)?;
    }
    Ok(())
}

/// 从主体的活跃提案列表中移除指定提案。 / Remove the specified proposal from the list of active proposals of the subject.
pub fn remove_active_proposal<T: Config>(subject: ProposalSubject<T::AccountId>, proposal_id: u128) {
    pallet::ActiveProposalsBySubject::<T>::mutate(subject, |ids| {
        ids.retain(|&id| id != proposal_id);
    });
}

/// 查询主体当前活跃提案数量。 / Check the number of current active proposals of the subject.
pub fn active_proposal_count<T: Config>(subject: ProposalSubject<T::AccountId>) -> u32 {
    pallet::ActiveProposalsBySubject::<T>::get(subject).len() as u32
}
