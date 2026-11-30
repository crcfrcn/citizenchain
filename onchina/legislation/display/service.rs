//! 将议员名册、活跃提案和逐席投票装配为只读看板。 / The list of members, active proposals and seat-by-seat voting are assembled into read-only boards.

use std::collections::HashMap;

use crate::chain_read_proposal::{fetch_proposal_state_at, LegProposalState};
use onchina::chain_runtime::NodeInstitutionIdentity;
use onchina::institutions::fetch_active_assignments_onchain;

use super::chain_read::{
    fetch_active_proposal_ids, fetch_frozen_seats, fetch_representative_ballots, BallotKey,
    FrozenSeat,
};
use super::model::{ActiveProposalView, DisplayBoard, SeatView};

/// 立法提案种类判别式(对齐链端 engingcore `PROPOSAL_KIND_LEGISLATION`)。 / Legislative proposal type discrimination (align chain end engingcore `PROPOSAL_KIND_LEGISLATION`).
const PROPOSAL_KIND_LEGISLATION: u8 = 2;

/// 装配本节点机构的大屏看板:名册 + 活跃立法提案(逐席投票)。 / Assemble the large-screen billboard of this node institution: roster + active legislative proposal (voting one-by-seat).
///
/// 活跃提案来自 `ActiveProposalsBySubject[InstitutionCid(cid_number)]`;逐个取进度投影, / Active proposals come from `ActiveProposalsBySubject[InstitutionCid(cid_number)]`; take the progress projection one by one,
/// 非法律提案（无 `LegislationMetas`）或已清理者跳过。 / Non-legal proposals (no `LegislationMetas`) or those who have been cleaned up should skip.
pub(crate) async fn build_display_board(
    identity: &NodeInstitutionIdentity,
    institution_code: String,
    cid_short_name: Option<String>,
    scope_label: String,
) -> Result<DisplayBoard, String> {
    let at = onchina::chain_runtime::finalized_block_hash().await?;
    let roster = fetch_active_assignments_onchain(identity)
        .await?
        .unwrap_or_default();
    // FRG 是唯一机构身份；其任职地域不产生立法提案。 / FRG is the only institutional identity; its area of office does not produce legislative proposals.
    let active_ids = if onchina::chain_runtime::is_tier1_registry(&institution_code) {
        Vec::new()
    } else {
        fetch_active_proposal_ids(&identity.cid_number, at).await?
    };

    let mut active_proposals = Vec::new();
    for proposal_id in active_ids {
        let Some(state) = fetch_proposal_state_at(proposal_id, at).await? else {
            continue;
        };
        if state.kind != PROPOSAL_KIND_LEGISLATION {
            continue;
        }
        let subjects =
            crate::chain_read_proposal::representative_subjects_at(proposal_id, at).await?;
        let mut frozen = Vec::new();
        let mut ballots = HashMap::new();
        for (index, subject) in subjects
            .iter()
            .enumerate()
            .filter(|(_, s)| s.cid_number == identity.cid_number.as_bytes())
        {
            let role = std::str::from_utf8(&subject.role_code).map_err(|_| "代表岗位非UTF-8")?;
            frozen.extend(
                fetch_frozen_seats(proposal_id, index as u32, &identity.cid_number, role, at)
                    .await?,
            );
            ballots.extend(fetch_representative_ballots(proposal_id, index as u32, at).await?);
        }
        active_proposals.push(build_active_proposal_view(
            state,
            &identity.cid_number,
            &frozen,
            &ballots,
        ));
    }

    Ok(DisplayBoard {
        institution_code,
        cid_short_name,
        scope_label,
        roster_total: roster.len() as u32,
        active_proposals,
    })
}

/// 名册左连接逐席投票 → 席位板 + 聚合计数(纯装配,可单测)。 / The left link of the roster is seat-by-seat voting → seat board + aggregate counting (pure assembly, can be tested alone).
fn build_active_proposal_view(
    state: LegProposalState,
    institution_cid: &str,
    roster: &[FrozenSeat],
    ballots: &HashMap<BallotKey, bool>,
) -> ActiveProposalView {
    let mut seen = std::collections::HashSet::new();
    let seats: Vec<SeatView> = roster
        .iter()
        .filter_map(|p| {
            let key = BallotKey {
                proposal_id: state.proposal_id,
                body_index: p.body_index,
                institution_cid_number: institution_cid.to_string(),
                role_code: p.role_code.clone(),
                person_cid: p.person_cid.clone(),
            };
            if !seen.insert(key.clone()) {
                return None;
            }
            Some(SeatView {
                ticket_id: key.seat_id(),
                role_code: p.role_code.clone(),
                account_id: p.account_id.clone(),
                person_cid: p.person_cid.clone(),
                name: p.name.clone(),
                role_name: p.role_name.clone(),
                vote: ballots.get(&key).copied(),
            })
        })
        .collect();
    let approved_count = seats.iter().filter(|s| s.vote == Some(true)).count() as u32;
    let rejected_count = seats.iter().filter(|s| s.vote == Some(false)).count() as u32;
    let pending_count = seats.iter().filter(|s| s.vote.is_none()).count() as u32;
    ActiveProposalView {
        state,
        seats,
        approved_count,
        rejected_count,
        pending_count,
    }
}

#[cfg(test)]
#[path = "../tests/display_service.rs"]
mod tests;
