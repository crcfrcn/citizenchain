//! 维护按机构码、机构、阶段和主体查询提案的反向索引。 / Maintain the reverse index of the query proposal by institution code, institution, stage and subject.

use frame_support::pallet_prelude::BoundedVec;

use crate::pallet::{
    self, ProposalDisplayId, ProposalOwner, Proposals, ProposalsByCid, ProposalsByCode,
    ProposalsByOwner, ProposalsByYear,
};
use crate::types::{InstitutionCode, ProposalSubjectCidNumbers};
impl<T: pallet::Config> pallet::Pallet<T> {
    /// 写入四张反向索引。 / Write in four reverse indexes.
    ///
    /// 由 `register_proposal_data` 在创建阶段同事务调用,保证: / Called by `register_proposal_data` at the creation stage with the transaction, to ensure:
    /// - 任一提案写入 `ProposalData` 后,4 张反向索引立即可查 / - After any proposal is written to `ProposalData`, 4 reverse indexes can be checked immediately.
    /// - 不写 `ProposalData` 的占位提案(仅创建阶段失败回滚的)不会污染索引 / - Do not write the placeholding proposal of `ProposalData` (only the failed rollback in the creation stage) will not pollute the index.
    pub fn register_proposal_indexes(
        proposal_id: u128,
        institution_code: Option<InstitutionCode>,
        actor_cid_number: Option<crate::types::CidNumber>,
        subject_cid_numbers: ProposalSubjectCidNumbers,
        module_tag: BoundedVec<u8, T::MaxModuleTagLen>,
        year: u32,
    ) {
        if let Some(institution_code) = institution_code {
            ProposalsByCode::<T>::insert(institution_code, proposal_id, ());
        }
        if let Some(cid_number) = actor_cid_number {
            ProposalsByCid::<T>::insert(cid_number, proposal_id, ());
        }
        for cid_number in subject_cid_numbers {
            ProposalsByCid::<T>::insert(cid_number, proposal_id, ());
        }
        ProposalsByOwner::<T>::insert(module_tag, proposal_id, ());
        ProposalsByYear::<T>::insert(year, proposal_id, ());
    }

    /// 释放该提案在 4 张反向索引中的所有条目 + ProposalDisplayId。 / Release all entries of the proposal in the 4 reverse index + ProposalDisplayId.
    ///
    /// 由清理路径(`cleanup` / 90 天保留期)调用。需要从 `Proposals` / / Called by the cleaning path (`cleanup` / 90-day retention period). Need from `Proposals` /
    /// `ProposalOwner` / `ProposalDisplayId` 反查 (institution_code, subject CID, owner, year), / `ProposalOwner` / `ProposalDisplayId` reverse check (institution_code, subject CID, owner, year),
    /// 顺序无关紧要,所有 4 张索引 + 展示号表一次清干净。 / The order is irrelevant. All 4 indexes + display numbers are cleaned at once.
    ///
    /// **必须在 `Proposals[id]` / `ProposalOwner[id]` / `ProposalDisplayId[id]` / **It must be `Proposals[id]` / `ProposalOwner[id]` / `ProposalDisplayId[id]`
    /// 自身被删除之前调用**(否则反查不到分类键无法清索引)。 / Call ** before it is deleted (otherwise, the classification key cannot be found and the index cannot be cleared).
    pub fn cleanup_proposal_indexes(proposal_id: u128) {
        if let Some(proposal) = Proposals::<T>::get(proposal_id) {
            if let Some(institution_code) = proposal.internal_code {
                ProposalsByCode::<T>::remove(institution_code, proposal_id);
            }
            if let Some(cid_number) = proposal.actor_cid_number {
                ProposalsByCid::<T>::remove(cid_number, proposal_id);
            }
            for cid_number in proposal.subject_cid_numbers {
                ProposalsByCid::<T>::remove(cid_number, proposal_id);
            }
        }
        if let Some(owner) = ProposalOwner::<T>::get(proposal_id) {
            ProposalsByOwner::<T>::remove(owner, proposal_id);
        }
        if let Some(meta) = ProposalDisplayId::<T>::get(proposal_id) {
            ProposalsByYear::<T>::remove(meta.year, proposal_id);
        }
        ProposalDisplayId::<T>::remove(proposal_id);
    }
}
