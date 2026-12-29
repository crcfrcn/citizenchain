//! 读取提案编号、分页索引及机构管理提案的链状态。 / Read the chain status of the proposal number, paging index and institutional management proposal.

use nodeupgrade::types::RuntimeUpgradeDetail;

use nodeissuance::types::ResolutionIssuanceDetail;

use nodedestroy::types::ResolutionDestroyDetail;

use nodeclient::codec::decode_hex_storage;

use nodeupgrade::decode::decode_runtime_upgrade_action;

use nodeissuance::decode::decode_resolution_issuance_action;

use nodedestroy::decode::decode_resolution_destroy_action;

use nodeclient::codec::decode_u128_vec;

use nodeclient::codec::decode_cid_number;

use nodeclient::codec::decode_subject_cid_numbers;

use genesis::cid::code::InstitutionCode;

use codec::{DecodeAll, Encode};
use std::collections::BTreeMap;
use voteengine::{ProposalPublication, ScheduledCleanup, has_institutional_announcement, institutional_announcement_end};

use crate::display::proposal_display;
use crate::display::format_proposal_id;
use crate::display::kind_label;
use crate::display::resolve_full_name_by_subjects;
use crate::display::stage_label;
use crate::display::status_label;
use crate::display::ProposalDisplayInfo;
use crate::types::FeeRateProposalDetail;
use crate::types::ProposalAction;
use crate::types::ProposalDisplayMeta;
use crate::types::ProposalFullInfo;
use crate::types::ProposalListItem;
use crate::types::ProposalMeta;
use crate::types::ProposalPageResult;
use crate::types::VoterRoleSubject;
use entitybase::AuthorizationSubject;

/// 机构管理提案 TAG — 不属于治理提案，在治理列表中过滤掉。 / Institutional management proposal TAG - not a governance proposal, filtered out in the governance list.
/// 机构管理已拆分公权/私权两 pallet,各自 MODULE_TAG:publicentity=`pub-mgmt`、privateentity=`pri-mgmt`。 / Institutional management has split two pallets of public rights/private rights, respectively MODULE_TAG:publicentity=`pub-mgmt`, privateentity=`pri-mgmt`.
const TAG_PUBLIC_MANAGE: &[u8] = b"pub-mgmt";

const TAG_PRIVATE_MANAGE: &[u8] = b"pri-mgmt";

// ──── 公开查询函数 ──── / ──── Public query function ────

/// 查询 NextProposalId（VoteEngine 全局递增 ID）。 / Query NextProposalId (VoteEngine Global Incremental ID).
pub(crate) fn fetch_next_proposal_id() -> Result<u128, String> {
    let key = nodeclient::query::value_key("VoteEngine", "NextProposalId");
    // (最终确认块读取):业务读取统一经 chain_query 钉 finalized,禁止 best。 / (Final confirmation block reading): Business reading is unified through chain_query nail finalized, and best is prohibited.
    match nodeclient::query::fetch_finalized_storage(&key)? {
        None => Ok(0),
        Some(hex_data) => {
            let data = decode_hex_storage(&hex_data)?;
            decode_next_proposal_id(&data)
        }
    }
}

/// 已存在的计数器必须恰好为 u128；坏数据不能冒充未分配过的零值。 / The existing counter must be exactly u128; bad data cannot pretend to be an unassigned zero value.
fn decode_next_proposal_id(data: &[u8]) -> Result<u128, String> {
    let encoded = <[u8; 16]>::try_from(data)
        .map_err(|_| "NextProposalId 长度无效，必须为16字节".to_string())?;
    Ok(u128::from_le_bytes(encoded))
}

/// 倒序分页包含零号，checked_sub 同时处理接近零和 u128 上限的边界。 / Reverse paging contains zeros, and checked_sub also handles boundaries close to zero and the upper limit of u128.
fn proposal_page_ids(start_id: u128, count: u32) -> (impl Iterator<Item = u128>, bool) {
    let has_more = count > 0 && start_id.checked_sub(u128::from(count)).is_some();
    (
        (0..count).map_while(move |offset| start_id.checked_sub(u128::from(offset))),
        has_more,
    )
}

pub(crate) const ANNOUNCEMENT_EXPIRED: &str = "提案公告期已结束";

fn finalized_height(at: &str) -> Result<u32, String> {
    let header = nodeclient::signing::rpc_post("chain_getHeader", serde_json::json!([at]))?;
    u32::from_str_radix(
        header["number"].as_str().ok_or("最终块高度缺失")?.trim_start_matches("0x"),
        16,
    ).map_err(|_| "最终块高度损坏".into())
}

fn legacy_cleanup_deadlines(at: &str) -> Result<BTreeMap<u128, u32>, String> {
    let prefix = nodedesktop::storage::to_hex(&nodedesktop::storage::prefix(
        b"VoteEngine", b"ScheduledCleanups",
    ));
    let mut cursor = None;
    let mut deadlines = BTreeMap::<u128, u32>::new();
    loop {
        let keys = nodeclient::query::fetch_keys_paged_at(&prefix, 256, cursor.as_deref(), at)?;
        if keys.is_empty() {
            return Ok(deadlines);
        }
        for key in &keys {
            let raw = nodeclient::query::fetch_storage_at(key, at)?.ok_or("旧清理任务缺失")?;
            let task = ScheduledCleanup::<u32>::decode_all(&mut decode_hex_storage(&raw)?.as_slice())
                .map_err(|error| format!("旧清理任务损坏: {error}"))?;
            deadlines.entry(task.proposal_id)
                .and_modify(|end| *end = (*end).min(task.cleanup_at))
                .or_insert(task.cleanup_at);
        }
        cursor = keys.into_iter().last();
    }
}

fn legacy_deadline_reader(at: &str) -> impl FnMut(u128) -> Result<Option<u32>, String> + '_ {
    // 同一列表只按需读取一次旧队列，且与提案使用同一个最终块。
    let mut deadlines = None;
    move |id| deadlines.get_or_insert_with(|| legacy_cleanup_deadlines(at))
        .as_ref().map(|map| map.get(&id).copied()).map_err(Clone::clone)
}

fn read_announcement_end(
    meta: &ProposalMeta,
    mut read: impl FnMut(&str) -> Result<Option<String>, String>,
    legacy_deadline: &mut impl FnMut(u128) -> Result<Option<u32>, String>,
) -> Result<Option<u32>, String> {
    let actor = meta.actor_cid_number.is_some();
    if !has_institutional_announcement::<u32>(meta.kind, meta.stage, meta.status, actor, None) {
        return Ok(None);
    }
    fn decode_optional<V: DecodeAll>(raw: Option<String>) -> Result<Option<V>, String> {
        raw.map(|hex| {
            V::decode_all(&mut decode_hex_storage(&hex)?.as_slice())
                .map_err(|error| format!("机构公告状态损坏: {error}"))
        }).transpose()
    }
    let id = meta.proposal_id.to_le_bytes();
    let publication = decode_optional::<ProposalPublication<u32>>(
        read(&nodeclient::query::map_key("VoteEngine", "ProposalPublications", &id))?,
    )?;
    if matches!(publication, Some(ProposalPublication::CitizenReferendum)) {
        return Ok(None);
    }
    let deadline = decode_optional::<u32>(
        read(&nodeclient::query::map_key("VoteEngine", "InstitutionCleanupDeadline", &id))?,
    )?;
    let end = institutional_announcement_end(meta.kind, meta.stage, meta.status, actor, deadline, publication);
    if end.is_some() {
        return Ok(end);
    }
    if read(&nodeclient::query::map_key("VoteEngine", "PendingProposalCleanups", &id))?.is_some() {
        // 旧分块清理任务已激活，提案已经到期。
        return Ok(Some(0));
    }
    legacy_deadline(meta.proposal_id)
}

fn visible_announcement_end(
    meta: &ProposalMeta,
    height: u32,
    read: impl FnMut(&str) -> Result<Option<String>, String>,
    legacy_deadline: &mut impl FnMut(u128) -> Result<Option<u32>, String>,
) -> Result<Option<u32>, String> {
    let deadline = read_announcement_end(meta, read, legacy_deadline)?;
    if deadline.is_some_and(|end| height >= end) {
        return Err(ANNOUNCEMENT_EXPIRED.into());
    }
    Ok(deadline)
}

pub(crate) fn visible_announcement_end_at(meta: &ProposalMeta, at: &str) -> Result<Option<u32>, String> {
    visible_announcement_end(
        meta, finalized_height(at)?, |key| nodeclient::query::fetch_storage_at(key, at),
        &mut legacy_deadline_reader(at),
    )
}

/// 分页查询提案列表(从 start_id 往前 count 个,按 ID 倒序)。 / Page query the list of proposals (count from start_id to the front, in reverse order by ID).
/// 自动过滤多签管理提案(创建/关闭多签账户),这些在多签账户详情页单独展示。 / Automatically filter multi-sign management proposals (create/close multi-sign accounts), which are displayed separately on the multi-sign account details page.
///
/// 双层 ID：主键从 0 起单调累加，所以下界用 0（不再按年份切）。 / Double-layer ID: The primary key is monotonously accumulated from 0, so 0 is used in the lower bound (no longer cut by year).
pub(crate) fn fetch_proposal_page(
    start_id: u128,
    count: u32,
) -> Result<ProposalPageResult, String> {
    let (ids, has_more) = proposal_page_ids(start_id, count);
    let next_start_id = if has_more { start_id.checked_sub(u128::from(count)) } else { None };
    read_proposal_list(ids, next_start_id)
}

fn read_proposal_list(
    ids: impl IntoIterator<Item = u128>,
    next_start_id: Option<u128>,
) -> Result<ProposalPageResult, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    let height = finalized_height(&at)?;
    read_proposal_list_at(ids, next_start_id, height, &at)
}

fn read_proposal_list_at(
    ids: impl IntoIterator<Item = u128>,
    next_start_id: Option<u128>,
    height: u32,
    at: &str,
) -> Result<ProposalPageResult, String> {
    read_proposal_list_snapshot(
        ids, next_start_id, height, |key| nodeclient::query::fetch_storage_at(key, at),
        legacy_deadline_reader(at),
    )
}

pub(crate) fn read_proposal_list_snapshot(
    ids: impl IntoIterator<Item = u128>,
    next_start_id: Option<u128>,
    height: u32,
    mut read: impl FnMut(&str) -> Result<Option<String>, String>,
    mut legacy_deadline: impl FnMut(u128) -> Result<Option<u32>, String>,
) -> Result<ProposalPageResult, String> {
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    for id in ids {
        let row = (|| -> Result<Option<ProposalListItem>, String> {
            let key = |table| nodeclient::query::map_key("VoteEngine", table, &id.to_le_bytes());
            let Some(raw) = read(&key("Proposals"))? else { return Ok(None) };
            let meta = decode_proposal_meta(id, &decode_hex_storage(&raw)?).ok_or("提案元数据损坏")?;
            let announcement_end = match visible_announcement_end(&meta, height, &mut read, &mut legacy_deadline) {
                Err(error) if error == ANNOUNCEMENT_EXPIRED => return Ok(None),
                result => result?,
            };
            let action = read(&key("ProposalData")).and_then(decode_optional_payload);
            if action.as_ref().ok().and_then(Option::as_deref)
                .is_some_and(|data| data.starts_with(TAG_PUBLIC_MANAGE) || data.starts_with(TAG_PRIVATE_MANAGE)) {
                return Ok(None);
            }
            let display = match action {
                Ok(Some(data)) => proposal_display(&meta, decode_proposal_action(id, &meta, &data)),
                Ok(None) => proposal_display(&meta, ProposalAction::Unknown),
                Err(_) => ProposalDisplayInfo {
                    summary: "(详情查询失败)".into(), card: None, status: meta.status,
                    status_label: status_label(meta.status).into(),
                },
            };
            let display_meta = read(&key("ProposalDisplayId")).and_then(decode_display_meta).ok().flatten();
            Ok(Some(ProposalListItem {
                proposal_id: id,
                display_id: format_proposal_id(id, display_meta.as_ref()),
                kind: meta.kind,
                kind_label: kind_label(meta.kind).into(),
                stage: meta.stage,
                stage_label: stage_label(meta.stage).into(),
                status: display.status,
                status_label: display.status_label,
                announcement_end,
                full_name: resolve_full_name_by_subjects(&meta.subject_cid_numbers),
                summary: display.summary,
                card: display.card,
            }))
        })();
        match row {
            Ok(Some(item)) => items.push(item),
            Ok(None) => {},
            Err(error) => warnings.push(format!("查询提案 {id} 失败: {error}")),
        }
    }
    Ok(ProposalPageResult {
        items,
        has_more: next_start_id.is_some(),
        next_start_id: next_start_id.map(|id| id.to_string()),
        warning: (!warnings.is_empty()).then(|| warnings.join("；")),
    })
}

/// 查询单个提案完整信息。 / Query the complete information of a single proposal.
///
/// 业务动作统一走 [`resolve_proposal_action`] 解析,再按变体填入对应 `*_detail` 字段; / The business action is unified [`resolve_proposal_action`] parsed, and then fills in the corresponding `*_detail` field according to the variant;
/// 投票计数按 kind/stage 独立查询(保留原有条件)。 / The vote count is independently queried by kind/stage (retain the original conditions).
pub(crate) fn fetch_proposal_full(proposal_id: u128) -> Result<ProposalFullInfo, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    fetch_proposal_full_at(proposal_id, &at, false)
}

/// 只返回本机构参与的提案，身份归属按提案原计划确定。
pub fn institution_proposal(cid: &str, proposal_id: u128) -> Result<ProposalFullInfo, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    let info = fetch_proposal_full_at(proposal_id, &at, true)?;
    if info.meta.actor_cid_number.as_deref() != Some(cid)
        && !info.meta.subject_cid_numbers.iter().any(|subject| subject == cid)
        && !info.voter_role_subjects.iter().any(|subject| subject.cid_number == cid)
    {
        return Err("提案不属于当前机构或其表决范围".into());
    }
    Ok(info)
}

fn fetch_proposal_full_at(proposal_id: u128, at: &str, include_ballot: bool) -> Result<ProposalFullInfo, String> {
    let meta = fetch_proposal_meta_at(proposal_id, at)?
        .ok_or_else(|| format!("提案 {proposal_id} 不存在"))?;

    let announcement_end = visible_announcement_end_at(&meta, at)?;
    // 业务动作:一次性解析,按变体分发到 7 个 *_detail 字段。 / Business action: one-time analysis, distributed to 7 *_detail fields by variant.
    let action = resolve_proposal_action(proposal_id, &meta, at)?;
    let (
        business_details,
        runtime_upgrade_detail,
        resolution_issuance_detail,
        resolution_destroy_detail,
        fee_rate_detail,
    ) = split_action_into_details(action);

    let internal_tally = if meta.kind == 0 || meta.stage == 0 {
        Some(crate::tally::fetch_internal_tally_at(proposal_id, at)?)
    } else {
        None
    };
    let joint_tally = if meta.kind == 1 && meta.stage >= 1 {
        Some(crate::tally::fetch_joint_tally_at(proposal_id, at)?)
    } else {
        None
    };
    let referendum_tally = if meta.kind == 1 && meta.stage >= 2 {
        Some(crate::tally::fetch_referendum_tally_at(proposal_id, at)?)
    } else {
        None
    };
    let full_name = resolve_full_name_by_subjects(&meta.subject_cid_numbers);
    let plan = read_plan_at(proposal_id, at)?;
    let voter_role_subjects = plan
        .voter_subjects
        .iter()
        .filter_map(|s| match s {
            AuthorizationSubject::Institution(r) => Some(VoterRoleSubject {
                cid_number: String::from_utf8_lossy(&r.cid_number).into_owned(),
                role_code: String::from_utf8_lossy(&r.role_code).into_owned(),
            }),
            _ => None,
        })
        .collect::<Vec<_>>();
    let frozen_vote_view = if !include_ballot || voter_role_subjects.is_empty() {
        None
    } else {
        Some(load_frozen_vote_view_at(proposal_id, at)?)
    };

    Ok(ProposalFullInfo {
        meta,
        announcement_end,
        business_details,
        runtime_upgrade_detail,
        fee_rate_detail,
        resolution_issuance_detail,
        resolution_destroy_detail,
        internal_tally,
        joint_tally,
        referendum_tally,
        voter_role_subjects,
        frozen_vote_view,
        full_name,
    })
}

/// 把 [`ProposalAction`] 展开成 `ProposalFullInfo` 的业务详情字段。 / Expand [`ProposalAction`] into the business details field of `ProposalFullInfo`.
///
/// 业务模块详情由共享适配层承载，再 flatten 到接口返回值中； / The details of the business module are supported by the shared adaptation layer, and then flatten to the interface return value;
/// 其它治理详情仍保留在本聚合层。 / Other governance details are still retained in this aggregation layer.
#[allow(clippy::type_complexity)]
fn split_action_into_details(
    action: ProposalAction,
) -> (
    nodemultisig::types::ProposalDetails,
    Option<RuntimeUpgradeDetail>,
    Option<ResolutionIssuanceDetail>,
    Option<ResolutionDestroyDetail>,
    Option<FeeRateProposalDetail>,
) {
    match action {
        crate::types::ProposalAction::RuntimeUpgrade(d) => (
            nodemultisig::types::ProposalDetails::default(),
            Some(*d),
            None,
            None,
            None,
        ),
        crate::types::ProposalAction::ResolutionIssuance(d) => (
            nodemultisig::types::ProposalDetails::default(),
            None,
            Some(*d),
            None,
            None,
        ),
        crate::types::ProposalAction::ResolutionDestroy(d) => (
            nodemultisig::types::ProposalDetails::default(),
            None,
            None,
            Some(*d),
            None,
        ),
        crate::types::ProposalAction::FeeRate(d) => (
            nodemultisig::types::ProposalDetails::default(),
            None,
            None,
            None,
            Some(*d),
        ),
        ProposalAction::LegacyTransfer(detail) => (
            nodemultisig::types::ProposalDetails { transfer_detail: Some(*detail), safety_fund_detail: None },
            None, None, None, None,
        ),
        crate::types::ProposalAction::Unknown => (
            nodemultisig::types::ProposalDetails::default(),
            None,
            None,
            None,
            None,
        ),
    }
}

/// 分页查询指定机构的所有存在提案（从 start_id 往前，按 ID 倒序）。 / Page query all existing proposals of the designated institution (from start_id forward, in reverse order by ID).
///
/// 通过机构 CID 反向索引读取本机构提案。 / Read the proposal of the institution through the reverse index of the institution CID.
/// 每页最多返回 count 条，has_more 表示是否还有更早的提案。 / Each page returns a maximum of count bars, and has_more indicates whether there are any earlier proposals.
/// 读取指定机构索引中的已确认提案页。
pub fn fetch_institution_proposal_page(
    cid_number: &str,
    start_id: u128,
    count: u32,
) -> Result<ProposalPageResult, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    // 枚举索引、公告截止和列表字段固定在同一最终确认块。
    let cid_key = cid_number_key(cid_number)?;
    let mut ids = fetch_proposal_ids_by_index_at("ProposalsByCid", &cid_key, &at)?;
    ids.retain(|id| *id <= start_id);
    ids.sort_unstable_by(|a, b| b.cmp(a));
    let count = count as usize;
    let next_start_id = if count > 0 && ids.len() > count {
        ids[count - 1].checked_sub(1)
    } else {
        None
    };
    read_proposal_list_at(ids.into_iter().take(count), next_start_id, finalized_height(&at)?, &at)
}

/// 机构活跃列表使用同一个最终块的索引和提案数据。
pub(crate) fn fetch_active_institution_proposals(cid_number: &str) -> Result<Vec<ProposalListItem>, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    let subject_key = proposal_subject_institution_cid_key(cid_number)?;
    let key = nodeclient::query::map_key("VoteEngine", "ActiveProposalsBySubject", &subject_key);
    let Some(raw) = nodeclient::query::fetch_storage_at(&key, &at)? else { return Ok(Vec::new()) };
    let ids = decode_u128_vec(&decode_hex_storage(&raw)?)?;
    Ok(read_proposal_list_at(ids.into_iter().rev(), None, finalized_height(&at)?, &at)?.items)
}

// ──── 内部查询 ──── / ──── Internal inquiry ────

pub(crate) fn fetch_proposal_meta_at(
    proposal_id: u128,
    at: &str,
) -> Result<Option<ProposalMeta>, String> {
    let key = nodeclient::query::map_key("VoteEngine", "Proposals", &proposal_id.to_le_bytes());
    nodeclient::query::fetch_storage_at(&key, at)?
        .map(|raw| {
            let data = decode_hex_storage(&raw)?;
            decode_proposal_meta(proposal_id, &data).ok_or_else(|| "提案元数据损坏".into())
        })
        .transpose()
}

fn decode_optional_payload(raw: Option<String>) -> Result<Option<Vec<u8>>, String> {
    raw.map(|raw| {
        Vec::<u8>::decode_all(&mut decode_hex_storage(&raw)?.as_slice())
            .map_err(|error| format!("提案载荷损坏: {error}"))
    }).transpose()
}

/// 列表和详情共用同块载荷解码。历史转账只作为只读业务明细。
pub(crate) fn resolve_proposal_action(
    proposal_id: u128,
    meta: &ProposalMeta,
    at: &str,
) -> Result<ProposalAction, String> {
    let key = nodeclient::query::map_key("VoteEngine", "ProposalData", &proposal_id.to_le_bytes());
    Ok(decode_optional_payload(nodeclient::query::fetch_storage_at(&key, at)?)?
        .map_or(ProposalAction::Unknown, |data| decode_proposal_action(proposal_id, meta, &data)))
}

pub(crate) fn decode_proposal_action(proposal_id: u128, meta: &ProposalMeta, data: &[u8]) -> ProposalAction {
    if meta.kind == 1 {
        if let Some(detail) = decode_runtime_upgrade_action(proposal_id, data) {
            return ProposalAction::RuntimeUpgrade(Box::new(detail));
        }
        if let Some(detail) = decode_resolution_issuance_action(proposal_id, data) {
            return ProposalAction::ResolutionIssuance(Box::new(detail));
        }
    } else {
        if meta.kind == 0 && matches!(meta.status, 2 | 3 | 4) {
            if let Some(detail) = nodemultisig::proposal::decode_legacy_transfer(proposal_id, data)
                .filter(|detail| detail.actor_cid_number == meta.actor_cid_number)
            {
                return ProposalAction::LegacyTransfer(Box::new(detail));
            }
        }
        if let Some(detail) = decode_resolution_destroy_action(proposal_id, data) {
            return ProposalAction::ResolutionDestroy(Box::new(detail));
        }
    }
    ProposalAction::Unknown
}

fn decode_proposal_meta(proposal_id: u128, data: &[u8]) -> Option<ProposalMeta> {
    if data.len() < 3 {
        return None;
    }
    let kind = data[0];
    let stage = data[1];
    let status = data[2];

    let mut offset = 3;

    // internal_code: Option<InstitutionCode>([u8;4])
    let internal_code = if offset < data.len() && data[offset] == 1 {
        offset += 1;
        if offset + 4 <= data.len() {
            let code: InstitutionCode = data[offset..offset + 4].try_into().ok()?;
            offset += 4;
            Some(code)
        } else {
            None
        }
    } else {
        offset += 1; // 跳过 0x00，即 None。 / skip 0x00 (None)
        None
    };

    // actor_cid_number: Option<CidNumber>
    let actor_cid_number = if offset < data.len() && data[offset] == 1 {
        offset += 1;
        Some(decode_cid_number(data, &mut offset)?)
    } else {
        offset += 1; // 跳过 0x00，即 None。 / skip 0x00 (None)
        None
    };
    // execution_account_id: Option<AccountId32>
    let execution_account_id = if offset < data.len() && data[offset] == 1 {
        offset += 1;
        let end = offset.checked_add(32)?;
        if end > data.len() {
            return None;
        }
        let value = Some(format!("0x{}", hex::encode(&data[offset..end])));
        offset = end;
        value
    } else {
        offset += 1;
        None
    };
    let (subject_cid_numbers, _offset) = decode_subject_cid_numbers(data, offset)?;

    Some(ProposalMeta {
        proposal_id,
        kind,
        stage,
        status,
        internal_code,
        actor_cid_number,
        execution_account_id,
        subject_cid_numbers,
    })
}

pub(crate) fn encode_compact_u32(value: u32) -> Vec<u8> {
    if value < (1 << 6) {
        vec![(value as u8) << 2]
    } else if value < (1 << 14) {
        (((value << 2) | 0b01) as u16).to_le_bytes().to_vec()
    } else {
        ((value << 2) | 0b10).to_le_bytes().to_vec()
    }
}

fn scale_bounded_bytes(raw: &[u8]) -> Vec<u8> {
    let mut out = encode_compact_u32(raw.len() as u32);
    out.extend_from_slice(raw);
    out
}

pub(crate) fn cid_number_key(cid_number: &str) -> Result<Vec<u8>, String> {
    let trimmed = cid_number.trim();
    if trimmed.is_empty() {
        return Err("机构 CID 不能为空".to_string());
    }
    Ok(scale_bounded_bytes(trimmed.as_bytes()))
}

fn proposal_subject_institution_cid_key(cid_number: &str) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8]; // ProposalSubject::InstitutionCid(CidNumber)
    out.extend(cid_number_key(cid_number)?);
    Ok(out)
}

/// 查询 `VoteEngine::ProposalDisplayId[id]` → `ProposalDisplayMeta { year:u32, seq_in_year:u64 }`。 / Query `VoteEngine::ProposalDisplayId[id]` → `ProposalDisplayMeta { year:u32, seq_in_year:u64 }`.
/// 12 字节 SCALE:u32 LE + u64 LE。 / 12-byte SCALE: u32 LE + u64 LE.
pub(crate) fn fetch_proposal_display_id(
    proposal_id: u128,
) -> Result<Option<ProposalDisplayMeta>, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    let Some(meta) = fetch_proposal_meta_at(proposal_id, &at)? else { return Ok(None) };
    match visible_announcement_end_at(&meta, &at) {
        Err(error) if error == ANNOUNCEMENT_EXPIRED => return Ok(None),
        result => { result?; }
    }
    let key = nodeclient::query::map_key(
        "VoteEngine",
        "ProposalDisplayId",
        &proposal_id.to_le_bytes(),
    );
    // (最终确认块读取):展示号反查按 finalized 口径读取,禁止 best。 / (Final confirmation block reading): The display number is reversed and read according to the finalized caliber, and best is prohibited.
    decode_display_meta(nodeclient::query::fetch_storage_at(&key, &at)?)
}

fn decode_display_meta(value: Option<String>) -> Result<Option<ProposalDisplayMeta>, String> {
    let Some(hex_value) = value else { return Ok(None) };
    let raw = hex::decode(hex_value.trim_start_matches("0x"))
        .map_err(|e| format!("解析 ProposalDisplayId hex 失败: {e}"))?;
    if raw.len() != 12 {
        return Ok(None);
    }
    let year = u32::from_le_bytes(raw[..4].try_into().map_err(|_| "展示年份长度错误")?);
    let seq_in_year = u64::from_le_bytes(raw[4..12].try_into().map_err(|_| "年内序号长度错误")?);
    Ok(Some(ProposalDisplayMeta { year, seq_in_year }))
}

/// 通用反向索引迭代器:列举 `StorageDoubleMap<_, Twox64Concat, K1, Twox64Concat, u128, ()>` / Universal reverse index iterator: enumerate `StorageDoubleMap<_, Twox64Concat, K1, Twox64Concat, u128, ()>`
/// 在指定 K1 下的所有 proposal_id。每条 key 末 16 字节 = u128 LE = proposal_id。 / All proposal_id under the specified K1. 16 bytes at the end of each key = u128 LE = proposal_id.
fn fetch_proposal_ids_by_index(storage_name: &str, key1: &[u8]) -> Result<Vec<u128>, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    let height = finalized_height(&at)?;
    let mut legacy_deadline = legacy_deadline_reader(&at);
    let mut visible_ids = Vec::new();
    for id in fetch_proposal_ids_by_index_at(storage_name, key1, &at)? {
        let Some(meta) = fetch_proposal_meta_at(id, &at)? else { continue };
        match visible_announcement_end(
            &meta, height, |key| nodeclient::query::fetch_storage_at(key, &at), &mut legacy_deadline,
        ) {
            Ok(_) => visible_ids.push(id),
            Err(error) if error == ANNOUNCEMENT_EXPIRED => {}
            Err(error) => return Err(error),
        }
    }
    Ok(visible_ids)
}

fn fetch_proposal_ids_by_index_at(storage_name: &str, key1: &[u8], at: &str) -> Result<Vec<u128>, String> {
    let prefix = nodeclient::query::twox64_concat_prefix("VoteEngine", storage_name, key1);
    read_proposal_index(|cursor| nodeclient::query::fetch_keys_paged_at(&prefix, 1000, cursor, at))
}

/// 原始键顺序取决于哈希，须读取全部页后再按提案主键排序或过滤。
pub(crate) fn read_proposal_index(
    mut fetch: impl FnMut(Option<&str>) -> Result<Vec<String>, String>,
) -> Result<Vec<u128>, String> {
    let mut ids = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let keys = fetch(cursor.as_deref())?;
        let Some(last) = keys.last() else { return Ok(ids) };
        if cursor.as_ref().is_some_and(|previous| last <= previous) {
            return Err("提案反向索引游标未推进".into());
        }
        for key in &keys {
            if let Ok(bytes) = hex::decode(key.trim_start_matches("0x")) {
                if let Some(id) = bytes.last_chunk::<16>() {
                    ids.push(u128::from_le_bytes(*id));
                }
            }
        }
        cursor = Some(last.clone());
    }
}

/// 反向索引:`ProposalsByCode[institution_code]` → 该机构码下所有 proposal_id。 / Reverse index: `ProposalsByCode[institution_code]` → All proposals_id under the institution code.
///
/// 链上第一腿 key 已从 `org: u8`(1 字节)改为 `InstitutionCode`([u8;4]), / The first leg key on the chain has been changed from `org: u8` (1 byte) to `InstitutionCode`([u8;4]),
/// `institution_code` 入参是 4 字符机构码字符串(如 "NRC"/"CGOV")。 / The `institution_code` input is a 4-character institution code string (such as "NRC"/"CGOV").
pub(crate) fn fetch_proposals_by_institution_code(
    institution_code: &str,
) -> Result<Vec<u128>, String> {
    let code = genesis::cid::code::code_bytes(institution_code.trim());
    fetch_proposal_ids_by_index("ProposalsByCode", &code)
}

/// 反向索引:`ProposalsByCid[cid_number]` → 本机构主体所有关联 proposal_id。 / Reverse index: `ProposalsByCid[cid_number]` → All related proposal_id of the main body of this institution.
pub(crate) fn fetch_proposals_by_cid(cid_number: &str) -> Result<Vec<u128>, String> {
    let cid_key = cid_number_key(cid_number)?;
    fetch_proposal_ids_by_index("ProposalsByCid", &cid_key)
}

/// 反向索引:`ProposalsByOwner[module_tag]` → 该业务模块所有 proposal_id。 / Reverse index: `ProposalsByOwner[module_tag]` → All proposal_id of this business module.
/// `module_tag` 入参为 BoundedVec<u8> 的 SCALE 编码体(Compact<len> + bytes)。 / `module_tag` is the SCALE code of BoundedVec<u8> (Compact<len> + bytes).
pub(crate) fn fetch_proposals_by_owner(module_tag_scale: &[u8]) -> Result<Vec<u128>, String> {
    fetch_proposal_ids_by_index("ProposalsByOwner", module_tag_scale)
}

#[cfg(test)]
#[path = "../tests/display.rs"]
mod format_summary_tests;

pub(crate) fn read_plan_at(
    pid: u128,
    at: &str,
) -> Result<voteengine::types::VotePlanOf<sp_runtime::AccountId32>, String> {
    let key = nodeclient::query::map_key("VoteEngine", "ProposalVotePlans", &pid.to_le_bytes());
    let value = nodeclient::query::fetch_storage_at(&key, at)?.ok_or("原投票计划缺失")?;
    voteengine::types::VotePlanOf::decode_all(&mut &decode_hex_storage(&value)?[..])
        .map_err(|e| format!("原投票计划损坏: {e}"))
}

pub(crate) fn load_frozen_vote_view(pid: u128) -> Result<crate::types::FrozenVoteView, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    load_frozen_vote_view_at(pid, &at)
}
pub(crate) fn load_frozen_vote_view_at(
    pid: u128,
    at: &str,
) -> Result<crate::types::FrozenVoteView, String> {
    let height = u64::from(finalized_height(at)?);
    let genesis = format!(
        "0x{}",
        hex::encode(nodeclient::signing::fetch_genesis_hash()?)
    );
    read_frozen_vote_view(pid, at, height, &genesis, |key| {
        nodeclient::query::fetch_storage_at(key, at)
    })
}

/// 归档的首键保留提案主键，次键保留旧的机构授权主体编码。
pub(crate) fn historical_wallet_snapshot_key(
    pid: u128,
    role: &voteengine::RoleSubject<voteengine::CidNumber, voteengine::RoleCode>,
) -> String {
    let mut subject = vec![0];
    role.encode_to(&mut subject);
    nodeclient::query::double_map_key(
        "RuntimeMigrations", "VoterSnapshot", &pid.to_le_bytes(), &subject,
    )
}

fn read_historical_internal_voters(
    pid: u128,
    role: &voteengine::RoleSubject<voteengine::CidNumber, voteengine::RoleCode>,
    read: &mut impl FnMut(&str) -> Result<Option<String>, String>,
) -> Result<Option<Vec<crate::types::FrozenVoter>>, String> {
    let Some(raw) = read(&historical_wallet_snapshot_key(pid, role))? else { return Ok(None) };
    let wallets = Vec::<[u8; 32]>::decode_all(&mut decode_hex_storage(&raw)?.as_slice())
        .map_err(|error| format!("历史钱包快照损坏: {error}"))?;
    if wallets.is_empty() || wallets.len() > 1989 {
        return Err("历史钱包快照数目无效".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut voters = Vec::with_capacity(wallets.len());
    for wallet in wallets {
        if !seen.insert(wallet) { return Err("历史钱包快照包含重复账户".into()); }
        let key = crate::tally::historical_internal_vote_key(pid, role, &wallet);
        let (vote, vote_error) = match read(&key)
            .and_then(|raw| crate::tally::decode_option_vote(raw.as_deref()))
        {
            Ok(vote) => (vote, None),
            Err(error) => (None, Some(error)),
        };
        voters.push(crate::types::FrozenVoter {
            person_cid: None,
            account_id: Some(format!("0x{}", hex::encode(wallet))),
            vote,
            vote_error,
        });
    }
    // A legacy cleanup may have removed some tickets before removing the proposal.
    // Compare against the frozen tally before interpreting absent keys as abstentions.
    let tally_key = nodeclient::query::map_key("InternalVote", "InternalTallies", &pid.to_le_bytes());
    let tally = read(&tally_key)?.ok_or("历史计票已不可读")?;
    let (yes, no) = <(u32, u32)>::decode_all(&mut decode_hex_storage(&tally)?.as_slice())
        .map_err(|error| format!("历史计票损坏: {error}"))?;
    let observed = |approve| voters.iter().filter(|voter| voter.vote == Some(approve)).count() as u32;
    if (yes, no) != (observed(true), observed(false)) {
        for voter in voters.iter_mut().filter(|voter| voter.vote.is_none() && voter.vote_error.is_none()) {
            voter.vote_error = Some("历史票据与计票不完整，无法确认是否投票".into());
        }
    }
    Ok(Some(voters))
}

/// 从注入的读取器读取同一最终块的快照和票据。
pub(crate) fn read_frozen_vote_view(
    pid: u128,
    at: &str,
    height: u64,
    genesis: &str,
    mut read: impl FnMut(&str) -> Result<Option<String>, String>,
) -> Result<crate::types::FrozenVoteView, String> {
    use crate::types::{FrozenRoleSnapshot, FrozenVoteView, FrozenVoter};
    let proposal_key = nodeclient::query::map_key("VoteEngine", "Proposals", &pid.to_le_bytes());
    let raw = read(&proposal_key)?.ok_or("原提案不存在")?;
    let proposal = voteengine::types::Proposal::<u32, sp_runtime::AccountId32>::decode_all(
        &mut &decode_hex_storage(&raw)?[..],
    )
    .map_err(|e| format!("原提案损坏: {e}"))?;
    let key = nodeclient::query::map_key("VoteEngine", "ProposalVotePlans", &pid.to_le_bytes());
    let raw = read(&key)?.ok_or("原投票计划缺失")?;
    let plan = voteengine::types::VotePlanOf::<sp_runtime::AccountId32>::decode_all(
        &mut &decode_hex_storage(&raw)?[..],
    )
    .map_err(|e| format!("原投票计划损坏: {e}"))?;
    let data_key = nodeclient::query::map_key("VoteEngine", "ProposalData", &pid.to_le_bytes());
    let data = read(&data_key)?
        .map(|v| {
            Vec::<u8>::decode_all(&mut &decode_hex_storage(&v)?[..]).map_err(|e| e.to_string())
        })
        .transpose()?;
    let mut scope_error = if data
        .as_ref()
        .is_some_and(|v| v.starts_with(TAG_PUBLIC_MANAGE) || v.starts_with(TAG_PRIVATE_MANAGE))
    {
        Some("机构管理提案不属于节点原治理投票范围".to_string())
    } else {
        None
    };
    let mut roles = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for subject in plan.voter_subjects {
        let AuthorizationSubject::Institution(ref role) = subject else {
            continue;
        };
        if !seen.insert(subject.encode()) {
            return Err("原投票主体重复".into());
        }
        let cid = String::from_utf8(role.cid_number.to_vec()).map_err(|_| "机构身份CID号损坏")?;
        let code = String::from_utf8(role.role_code.to_vec()).map_err(|_| "原岗位标识损坏")?;
        if !genesis::cid::code::institution_code_from_cid_number(&cid)
            .is_some_and(|c| genesis::cid::code::is_fixed_governance_code(&c))
        {
            scope_error = Some("不属于节点原治理机构投票范围".into());
        }
        let key = nodeclient::query::double_map_key(
            "VoteEngine",
            "RoleVoters",
            &pid.to_le_bytes(),
            &role.encode(),
        );
        let mut voters = Vec::new();
        let mut historical_wallets = false;
        let mut error = None;
        if let Some(raw) = read(&key)? {
            let persons = Vec::<Vec<u8>>::decode_all(&mut decode_hex_storage(&raw)?.as_slice())
                .map_err(|e| format!("冻结人员CID损坏:{e}"))?;
            if persons.is_empty()
                || persons.len() > 1989
                || persons.windows(2).any(|pair| pair[0] >= pair[1])
            {
                return Err("冻结人员集合为空、重复、未排序或超限".into());
            }
            for person in persons {
                if !nodeinstitution::storage::person_allowed(
                    &person,
                    nodeinstitution::storage::EntityPallet::Public,
                ) {
                    return Err("公权冻结人员CID无效".into());
                }
                let person = String::from_utf8(person).map_err(|_| "人员CID损坏")?;
                let binding = nodeinstitution::storage::person_binding(&person, &mut read)?;
                let key = crate::tally::institution_vote_key(
                    pid,
                    proposal.kind,
                    &cid,
                    &code,
                    person.as_bytes(),
                )?;
                let (vote, vote_error) = match read(&key)
                    .and_then(|raw| crate::tally::decode_option_vote(raw.as_deref()))
                {
                    Ok(v) => (v, None),
                    Err(e) => (None, Some(e)),
                };
                voters.push(FrozenVoter {
                    person_cid: Some(person),
                    account_id: binding,
                    vote,
                    vote_error,
                });
            }
        } else if matches!(proposal.status, 2 | 3 | 4) {
            if proposal.kind == 0 && proposal.actor_cid_number.as_ref() == Some(&role.cid_number) {
                match read_historical_internal_voters(pid, role, &mut read) {
                    Ok(Some(historical)) => {
                        historical_wallets = true;
                        voters = historical;
                    }
                    Ok(None) => {},
                    Err(reason) => error = Some(reason),
                }
            }
            if voters.is_empty() && error.is_none() {
                error = Some("终态提案的冻结人员快照缺失或已清理".into());
            }
        } else {
            error = Some("冻结人员快照缺失，不能取得机构投票资格".into())
        }
        roles.push(FrozenRoleSnapshot {
            historical_wallets,
            cid_number: cid,
            role_code: code,
            error,
            voters,
        });
    }
    Ok(FrozenVoteView {
        proposal_id: pid.to_string(),
        genesis_hash: genesis.into(),
        block_hash: at.into(),
        block_number: height.to_string(),
        end_block: proposal.end.to_string(),
        kind: proposal.kind,
        stage: proposal.stage,
        status: proposal.status,
        actor_cid_number: proposal
            .actor_cid_number
            .map(|c| String::from_utf8_lossy(&c).into_owned()),
        scope_error,
        roles,
    })
}
