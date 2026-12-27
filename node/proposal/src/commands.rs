//! 提供提案分页、详情和机构提案查询的桌面命令。 / Desktop commands that provide proposal paging, details and institutional proposal inquiries.

#![allow(clippy::too_many_arguments)]
use tauri::AppHandle;

/// 获取提案分页列表（需要节点运行）。 / Get the page list of proposals (requires node execution).
#[tauri::command]
pub async fn get_proposal_page(
    app: AppHandle,
    start_id: String,
    count: u32,
) -> Result<crate::types::ProposalPageResult, String> {
    let start_id = start_id
        .parse::<u128>()
        .map_err(|_| "提案 ID 超出 u128 范围")?;
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法查询提案".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || crate::query::fetch_proposal_page(start_id, count))
        .await
        .map_err(|e| format!("proposal page task failed: {e}"))?
}

/// 获取单个提案完整信息（需要节点运行）。 / Get the complete information of a single proposal (requires node execution).
#[tauri::command]
pub async fn get_proposal_detail(
    app: AppHandle,
    proposal_id: String,
) -> Result<crate::types::ProposalFullInfo, String> {
    let proposal_id = proposal_id
        .parse::<u128>()
        .map_err(|_| "提案 ID 超出 u128 范围")?;
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法查询提案".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || crate::query::fetch_proposal_full(proposal_id))
        .await
        .map_err(|e| format!("proposal detail task failed: {e}"))?
}

/// 获取 NextProposalId（需要节点运行）。 / Get NextProposalId (requires node execution).
#[tauri::command]
pub async fn get_next_proposal_id(app: AppHandle) -> Result<String, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法查询提案 ID".to_string());
    }
    tauri::async_runtime::spawn_blocking(|| {
        crate::query::fetch_next_proposal_id().map(|id| id.to_string())
    })
    .await
    .map_err(|e| format!("next proposal id task failed: {e}"))?
}

/// 获取机构活跃提案 ID 列表（需要节点运行）。 / Get the list of active proposal IDs of the institution (requires node execution).
#[tauri::command]
pub async fn get_institution_proposals(
    app: AppHandle,
    cid_number: String,
) -> Result<Vec<crate::types::ProposalListItem>, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法查询提案".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || crate::query::fetch_active_institution_proposals(&cid_number))
    .await
    .map_err(|e| format!("institution proposals task failed: {e}"))?
}

/// 分页查询指定机构的所有提案（需要节点运行）。 / Paging queries all the proposals of the designated institution (requires node operation).
///
/// 从 start_id 倒序遍历，过滤属于该机构的提案，返回分页结果。 / Reverse traversal from start_id, filter the proposals belonging to the institution, and return the paging results.
#[tauri::command]
pub async fn get_institution_proposal_page(
    app: AppHandle,
    cid_number: String,
    start_id: String,
    count: u32,
) -> Result<crate::types::ProposalPageResult, String> {
    let start_id = start_id
        .parse::<u128>()
        .map_err(|_| "提案 ID 超出 u128 范围")?;
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法查询提案".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::query::fetch_institution_proposal_page(&cid_number, start_id, count)
    })
    .await
    .map_err(|e| format!("institution proposal page task failed: {e}"))?
}

/// 清算行旧命令继续使用原入参，查询由机构提案分页统一处理。
#[tauri::command]
pub async fn fetch_offbank_institution_proposals(
    app: AppHandle,
    cid_number: String,
    start_id: String,
    page_size: u32,
) -> Result<crate::types::ProposalPageResult, String> {
    get_institution_proposal_page(app, cid_number, start_id, page_size).await
}

// ──── 双层 ID 与反向索引 ──── / ──── Double-layer ID and reverse index ────

/// 查询提案展示号 `ProposalDisplayId[id] = ProposalDisplayMeta { year, seq_in_year }`。 / Query the proposal display number `ProposalDisplayId[id] = ProposalDisplayMeta { year, seq_in_year }`.
#[tauri::command]
pub async fn get_proposal_display(
    app: AppHandle,
    proposal_id: String,
) -> Result<Option<crate::types::ProposalDisplayMeta>, String> {
    let proposal_id = proposal_id
        .parse::<u128>()
        .map_err(|_| "提案 ID 超出 u128 范围")?;
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询展示号".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::query::fetch_proposal_display_id(proposal_id)
    })
    .await
    .map_err(|e| format!("proposal display task failed: {e}"))?
}

/// 反向索引:列出 `ProposalsByCode[institutionCode]` 下所有 proposal_id。 / Reverse index: List all proposal_id under `ProposalsByCode[institutionCode]`.
#[tauri::command]
pub async fn list_proposals_by_institution(
    app: AppHandle,
    institution_code: String,
) -> Result<Vec<String>, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询反向索引".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::query::fetch_proposals_by_institution_code(&institution_code)
            .map(|ids| ids.into_iter().map(|id| id.to_string()).collect())
    })
    .await
    .map_err(|e| format!("proposals by org task failed: {e}"))?
}

/// 反向索引:列出 `ProposalsByCid[cidNumber]` 下所有 proposal_id。 / Reverse index: List all proposal_id under `ProposalsByCid[cidNumber]`.
#[tauri::command]
pub async fn list_proposals_by_cid(
    app: AppHandle,
    cid_number: String,
) -> Result<Vec<String>, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询反向索引".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::query::fetch_proposals_by_cid(&cid_number)
            .map(|ids| ids.into_iter().map(|id| id.to_string()).collect())
    })
    .await
    .map_err(|e| format!("proposals by cid task failed: {e}"))?
}

/// 反向索引:列出 `ProposalsByOwner[module_tag]` 下所有 proposal_id。 / Reverse index: List all proposal_id under `ProposalsByOwner[module_tag]`.
/// `module_tag` 是 BoundedVec<u8> 的 SCALE 编码字节(Compact<len> + bytes)。 / `module_tag` is the SCALE encoding byte (Compact<len> + bytes) of BoundedVec<u8>.
#[tauri::command]
pub async fn list_proposals_by_owner(
    app: AppHandle,
    module_tag_hex: String,
) -> Result<Vec<String>, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询反向索引".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = hex::decode(module_tag_hex.trim_start_matches("0x"))
            .map_err(|e| format!("module_tag hex 解析失败: {e}"))?;
        crate::query::fetch_proposals_by_owner(&bytes)
            .map(|ids| ids.into_iter().map(|id| id.to_string()).collect())
    })
    .await
    .map_err(|e| format!("proposals by owner task failed: {e}"))?
}
