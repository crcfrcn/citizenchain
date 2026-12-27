//! 从同一最终块读取原机构票据；未投、反对及读取失败必须分别处理。 / Read the original institutional bill from the same final block; non-vot, objection and reading failure must be handled separately.
use crate::types::{JointVoteTally, ReferendumVoteTally, VoteTally};
use codec::Encode;
use nodeclient::codec::decode_hex_storage;

fn count_at(pid: u128, pallet: &str, item: &str, at: &str) -> Result<(u32, u32), String> {
    let key = nodeclient::query::map_key(pallet, item, &pid.to_le_bytes());
    let Some(raw) = nodeclient::query::fetch_storage_at(&key, at)? else {
        return Ok((0, 0));
    };
    let bytes = decode_hex_storage(&raw)?;
    if bytes.len() != 8 {
        return Err(format!("{item}计票数据损坏"));
    }
    Ok((
        u32::from_le_bytes(bytes[..4].try_into().unwrap()),
        u32::from_le_bytes(bytes[4..].try_into().unwrap()),
    ))
}
pub(crate) fn fetch_internal_tally_at(pid: u128, at: &str) -> Result<VoteTally, String> {
    let (yes, no) = count_at(pid, "InternalVote", "InternalTallies", at)?;
    Ok(VoteTally { yes, no })
}
pub(crate) fn fetch_joint_tally_at(pid: u128, at: &str) -> Result<JointVoteTally, String> {
    let (yes, no) = count_at(pid, "JointVote", "JointTallies", at)?;
    Ok(JointVoteTally { yes, no })
}
pub(crate) fn fetch_referendum_tally_at(
    pid: u128,
    at: &str,
) -> Result<ReferendumVoteTally, String> {
    let key = nodeclient::query::map_key("CitizenVote", "ReferendumTallies", &pid.to_le_bytes());
    let Some(raw) = nodeclient::query::fetch_storage_at(&key, at)? else {
        return Ok(ReferendumVoteTally { yes: 0, no: 0 });
    };
    let bytes = decode_hex_storage(&raw)?;
    if bytes.len() != 16 {
        return Err("公投计票数据损坏".into());
    }
    Ok(ReferendumVoteTally {
        yes: u64::from_le_bytes(bytes[..8].try_into().unwrap()),
        no: u64::from_le_bytes(bytes[8..].try_into().unwrap()),
    })
}
pub(crate) fn decode_option_vote(raw: Option<&str>) -> Result<Option<bool>, String> {
    match raw {
        None => Ok(None),
        Some(raw) => match decode_hex_storage(raw)?.as_slice() {
            [0] => Ok(Some(false)),
            [1] => Ok(Some(true)),
            _ => Err("原投票记录损坏，不能当作未投票".into()),
        },
    }
}
pub(crate) fn institution_vote_key(
    pid: u128,
    kind: u8,
    cid: &str,
    role: &str,
    person_cid: &[u8],
) -> Result<String, String> {
    let role_subject = voteengine::types::RoleSubject {
        cid_number: cid
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| "机构身份CID号超限")?,
        role_code: role
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| "岗位标识超限")?,
    };
    let ticket = voteengine::types::InstitutionVoteTicket {
        role_subject,
        person_cid: person_cid.to_vec().try_into().map_err(|_| "人员CID超限")?,
    };
    let (mut key, pallet, item) = match kind {
        0 => (vec![2], "InternalVote", "InternalVotesByTicket"),
        1 => (vec![], "JointVote", "JointVotesByTicket"),
        _ => return Err("节点机构治理投票类型不支持".into()),
    };
    key.extend(ticket.encode());
    Ok(nodeclient::query::double_map_key(
        pallet,
        item,
        &pid.to_le_bytes(),
        &key,
    ))
}

/// 旧版 InternalVote 以 (机构岗位、历史钱包) 为票据。仅供终态展示。
pub(crate) fn historical_internal_vote_key(
    pid: u128,
    role: &voteengine::types::RoleSubject<voteengine::CidNumber, voteengine::RoleCode>,
    wallet: &[u8; 32],
) -> String {
    let mut ticket = vec![1];
    role.encode_to(&mut ticket);
    ticket.extend(wallet);
    nodeclient::query::double_map_key(
        "InternalVote", "InternalVotesByTicket", &pid.to_le_bytes(), &ticket,
    )
}
