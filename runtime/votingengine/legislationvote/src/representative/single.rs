//! 单个代表机构表决完成后的状态推进。 / The status of the progress after the completion of the voting of a single representative body.

use crate::{pallet::Config, Pallet};
use frame_support::dispatch::DispatchResult;

impl<T: Config> Pallet<T> {
    /// 单机构路线完成后进入提案配置的终局或法律专属程序。 / After the completion of the single institution route, enter the final or legal exclusive procedure of the proposal configuration.
    pub(crate) fn finish_single_representative_vote(proposal_id: u128) -> DispatchResult {
        Self::finish_representative_route(proposal_id)
    }
}
