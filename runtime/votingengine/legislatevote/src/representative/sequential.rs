//! 多个代表机构顺序表决的阶段推进。 / The stage of sequential voting by multiple representative bodies is advanced.

use crate::{pallet::Config, Pallet};
use frame_support::dispatch::DispatchResult;

impl<T: Config> Pallet<T> {
    /// 当前机构通过后进入下一个机构；全部机构通过后进入终局或法律专属程序。 / After the current institution passes, it will enter the next institution; all institutions will enter the final or legal exclusive procedures after passing.
    pub(crate) fn advance_sequential_representative_vote(proposal_id: u128) -> DispatchResult {
        Self::advance_representative_body_or_finish(proposal_id)
    }
}
