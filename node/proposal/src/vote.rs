//! 核验链上冻结票据并构造机构投票调用，由链上中国统一签名与提交。
use crate::types::{FrozenVoteBinding, FrozenVoteView, FrozenVoter};
use codec::Encode;
#[cfg(test)]
use codec::DecodeAll;

pub(crate) fn frozen_ticket<'a>(
    view: &'a FrozenVoteView,
    binding: &FrozenVoteBinding,
) -> Result<&'a FrozenVoter, String> {
    if view.proposal_id != binding.proposal_id {
        return Err("原签名会话不属于当前提案".into());
    }
    if view.genesis_hash != binding.genesis_hash {
        return Err("原签名会话不属于当前链".into());
    }
    if let Some(error) = &view.scope_error {
        return Err(error.clone());
    }
    if view.kind == 0 && view.actor_cid_number.as_deref() != Some(&binding.cid_number) {
        return Err("机构身份CID号与原提案不匹配".into());
    }
    let role = view
        .roles
        .iter()
        .find(|r| r.cid_number == binding.cid_number && r.role_code == binding.role_code)
        .ok_or("原提案没有此岗位票据")?;
    if let Some(error) = &role.error {
        return Err(error.clone());
    }
    let voter = role
        .voters
        .iter()
        .find(|v| v.person_cid.as_deref() == Some(binding.person_cid.as_str()))
        .ok_or("该人员不在原提案冻结岗位票据中")?;
    if let Some(error) = &voter.vote_error {
        return Err(error.clone());
    }
    Ok(voter)
}
pub(crate) fn current_binding(
    voter: &FrozenVoter,
    binding: &FrozenVoteBinding,
) -> Result<(), String> {
    if voter.account_id.as_deref() != Some(binding.account_id.as_str())
    {
        return Err("人员当前绑定已变化，原签名不能重提".into());
    }
    Ok(())
}
pub(crate) fn ensure_open(view: &FrozenVoteView) -> Result<(), String> {
    if view.status != 0 || !matches!((view.kind, view.stage), (0, 0) | (1, 1)) {
        return Err("本提案当前不处于机构投票阶段".into());
    }
    let height = view
        .block_number
        .parse::<u64>()
        .map_err(|_| "最终块高度损坏")?;
    let end = view.end_block.parse::<u64>().map_err(|_| "投票期限损坏")?;
    if height > end {
        return Err("原提案投票已到期".into());
    }
    Ok(())
}
/// 仅以冻结席位和当前人员绑定验证历史票据，现任岗位不参与此判断。
pub fn validate_historical_vote(pid: u128, binding: &FrozenVoteBinding) -> Result<(), String> {
    let view = crate::query::load_frozen_vote_view(pid)?;
    ensure_open(&view)?;
    let voter = frozen_ticket(&view, binding)?;
    current_binding(voter, binding)?;
    if voter.vote.is_some() {
        return Err("该冻结票据已经投票".into());
    }
    Ok(())
}

/// 按当前绑定核对原冻结人员、机构和岗位，返回原 Runtime 的投票调用。
pub fn governance_vote(
    pid: u128, cid: &str, person: &str, account: &str, role: &str, approve: bool,
) -> Result<(FrozenVoteBinding, Vec<u8>), String> {
    let view = crate::query::load_frozen_vote_view(pid)?;
    ensure_open(&view)?;
    let binding = FrozenVoteBinding {
        genesis_hash: view.genesis_hash.clone(),
        proposal_id: pid.to_string(),
        cid_number: cid.into(),
        person_cid: person.into(),
        account_id: account.into(),
        role_code: role.into(),
    };
    let voter = frozen_ticket(&view, &binding)?;
    current_binding(voter, &binding)?;
    if voter.vote.is_some() {
        return Err("该冻结票据已经投票".into());
    }
    Ok((binding, institution_vote_call(pid, view.kind, cid, role, approve)))
}

fn institution_vote_call(pid: u128, kind: u8, cid: &str, role: &str, approve: bool) -> Vec<u8> {
    let mut call = if kind == 0 { vec![20, 0] } else { vec![21, 0] };
    call.extend(pid.to_le_bytes());
    if kind == 0 { call.push(1); } else { call.extend(cid.as_bytes().encode()); }
    call.extend(role.as_bytes().encode());
    call.push(u8::from(approve));
    call
}

#[cfg(test)]
pub(crate) fn decode_vote_call(
    call: &[u8],
) -> Result<(u128, Option<String>, Option<String>, bool), String> {
    if call.get(1) != Some(&0) {
        return Err("不是原投票调用".into());
    }
    match call.first() {
        Some(20) => {
            let (pid, claim, approve): (u128, VoteClaim, bool) =
                DecodeAll::decode_all(&mut &call[2..])
                    .map_err(|e| format!("原内部票据损坏: {e}"))?;
            Ok((
                pid,
                None,
                match claim {
                    VoteClaim::Personal => None,
                    VoteClaim::InstitutionRole(role) => {
                        Some(String::from_utf8(role).map_err(|_| "岗位标识损坏")?)
                    }
                },
                approve,
            ))
        }
        Some(21) => {
            let (pid, cid, role, approve): (u128, Vec<u8>, Vec<u8>, bool) =
                DecodeAll::decode_all(&mut &call[2..]).map_err(|e| e.to_string())?;
            Ok((
                pid,
                Some(String::from_utf8(cid).map_err(|_| "机构CID损坏")?),
                Some(String::from_utf8(role).map_err(|_| "岗位损坏")?),
                approve,
            ))
        }
        _ => Err("投票入口不接受其他业务交易".into()),
    }
}
#[cfg(test)]
#[derive(codec::Decode)]
enum VoteClaim {
    Personal,
    InstitutionRole(Vec<u8>),
}
