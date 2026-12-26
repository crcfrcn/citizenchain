//! 记录机构表决期限和公民公投移交；公告截止高度供机构提案到期索引使用。

use crate::{
    pallet::{Config, Pallet, ProposalPublications},
    ProposalPublication,
};
use frame_support::{traits::Get, weights::Weight};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::traits::Saturating;

impl<T: Config> Pallet<T> {
    /// 一次公告状态读取或更新的保守上界，包含小值的 Trie 证明与数据库读写。
    pub fn proposal_publication_weight() -> Weight {
        Weight::from_parts(0, 3_500).saturating_add(T::DbWeight::get().reads_writes(1, 1))
    }

    /// 在机构提案建案的同一事务内登记首轮预定截止高度。
    pub fn begin_institution_publication(proposal_id: u128, last_vote_end: BlockNumberFor<T>) {
        ProposalPublications::<T>::mutate_exists(proposal_id, |value| {
            value.get_or_insert(ProposalPublication::Institution {
                last_vote_end,
                announcement_end: None,
            });
        });
    }

    /// 仅推进仍属机构投票的已登记提案；存量缺省记录留给后续迁移。
    pub fn update_institution_vote_end(proposal_id: u128, end: BlockNumberFor<T>) {
        ProposalPublications::<T>::mutate_exists(proposal_id, |value| {
            if let Some(ProposalPublication::Institution {
                last_vote_end,
                announcement_end: None,
            }) = value
            {
                *last_vote_end = end;
            }
        });
    }

    /// 与开启公投一起提交；即使存量提案缺少公告状态，转段时也要写入标记。
    pub fn hand_off_publication_to_referendum(proposal_id: u128) {
        ProposalPublications::<T>::insert(proposal_id, ProposalPublication::CitizenReferendum);
    }

    pub(crate) fn record_institution_announcement(
        proposal_id: u128,
        terminal_at: BlockNumberFor<T>,
    ) {
        ProposalPublications::<T>::mutate_exists(proposal_id, |value| {
            if let Some(ProposalPublication::Institution {
                last_vote_end,
                announcement_end,
            }) = value
            {
                let start = terminal_at.max(*last_vote_end);
                announcement_end
                    .get_or_insert(start.saturating_add(crate::cleanup::retention_blocks::<T>()));
            }
        });
    }
}
