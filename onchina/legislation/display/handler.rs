//! 按节点绑定机构提供免登录立法大屏快照及短期缓存。 / By node binding agency provides login-free legislative large-screen snapshots and short-term caches.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use tokio::sync::Mutex;

use crate::{api_error, AppState};
use onchina::authentication::repo;
use onchina::chain_runtime::identity_from_binding_parts;
use onchina::response::ApiResponse;

use super::model::DisplayBoard;
use super::service;

/// 大屏看板缓存 TTL:远短于前端 12s 轮询,主要用于合并并发请求为单次链读扇出。 / Dashboard cache TTL: much shorter than the frontend's 12-second polling interval, primarily to coalesce concurrent requests into one chain-read fan-out.
const BOARD_CACHE_TTL: Duration = Duration::from_secs(3);

struct CachedBoard {
    at: Instant,
    board: DisplayBoard,
}

/// 节点级单例看板缓存(每节点仅一个绑定机构,故全局单例即可,无需按机构分键)。 / Node-level single instance Kanban cache (there is only one binding institution for each node, so the global single instance is fine, and there is no need to divide the keys by mechanism).
fn board_cache() -> &'static Mutex<Option<CachedBoard>> {
    static CACHE: OnceLock<Mutex<Option<CachedBoard>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// 辖区文案:省·市;皆空(国家级)为「全国」。 / Jurisdictional copywriting: provinces and cities; all empty (national level) is "national".
fn scope_label(province: Option<&str>, city: Option<&str>) -> String {
    let parts: Vec<&str> = [province, city]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        "全国".to_string()
    } else {
        parts.join(" · ")
    }
}

/// 大屏看板快照(本节点绑定机构:名册 × 活跃立法提案 × 逐席投票)。 / Large-screen Kanban Snapshot (This Node Binding Organization: Roster × Active Legislative Proposal × Vote One-By-Seat).
pub(crate) async fn display_board(State(state): State<AppState>) -> Response {
    match cached_board(&state).await {
        Ok(board) => Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: board,
        })
        .into_response(),
        Err(resp) => resp,
    }
}

/// 单飞 + TTL 缓存:持异步锁串行化构建,新鲜期内并发/高频请求直接复用快照, / Single flight + TTL cache: serialized construction with asynchronous lock, direct reuse of snapshots for concurrent/high-frequency requests during the fresh period,
/// 链读扇出每 TTL 窗口至多一次(对无鉴权端点是链读放大的主要抑制手段)。 / Chain reading fans out of each TTL window at most once (the main means of inhibiting chain reading amplification for uncensored endpoints).
async fn cached_board(state: &AppState) -> Result<DisplayBoard, Response> {
    let mut guard = board_cache().lock().await;
    if let Some(cached) = guard.as_ref() {
        if cached.at.elapsed() < BOARD_CACHE_TTL {
            return Ok(cached.board.clone());
        }
    }
    let board = build_board_uncached(state).await?;
    *guard = Some(CachedBoard {
        at: Instant::now(),
        board: board.clone(),
    });
    Ok(board)
}

/// 冷路径:解析节点绑定 → 身份 → 装配看板。错误细节仅落日志,对外回固定文案。 / Cold path: parse node binding → identity → assembly board. The details of the error are only in the log, and the fixed copy is returned to the outside.
async fn build_board_uncached(state: &AppState) -> Result<DisplayBoard, Response> {
    let binding = match repo::active_node_binding(&state.db) {
        Ok(Some(binding)) => binding,
        Ok(None) => {
            return Err(api_error(
                StatusCode::NOT_FOUND,
                1004,
                "node is not bound to any institution",
            ));
        }
        Err(err) => {
            tracing::error!(error = %err, "display board: read node binding failed");
            return Err(api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                5001,
                "service temporarily unavailable",
            ));
        }
    };
    // 绑定表只存链上身份键；名称与授权作用域在使用点从各自真源临时派生。 / The binding table only stores the identity key on the chain; the name and authorization scope are temporarily derived from their respective true sources at the point of use.
    let candidate = match state
        .db
        .with_client(move |conn| repo::candidate_for_binding_conn(conn, &binding))
    {
        Ok(candidate) => candidate,
        Err(err) => {
            tracing::warn!(error = %err, "display board: binding metadata derivation failed");
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "node configuration error",
            ));
        }
    };
    let identity = match identity_from_binding_parts(
        &candidate.institution_code,
        candidate.institution_cid_number.as_deref(),
    ) {
        Ok(identity) => identity,
        Err(err) => {
            tracing::warn!(error = %err, "display board: node binding is misconfigured");
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "node configuration error",
            ));
        }
    };
    let label = scope_label(
        candidate.scope_province_name.as_deref(),
        candidate.scope_city_name.as_deref(),
    );
    service::build_display_board(
        &identity,
        candidate.institution_code.clone(),
        candidate.cid_short_name.clone(),
        label,
    )
    .await
    .map_err(|err| {
        tracing::warn!(error = %err, "display board: assemble from chain failed");
        api_error(
            StatusCode::BAD_GATEWAY,
            5002,
            "upstream chain data unavailable",
        )
    })
}

#[cfg(test)]
#[path = "../tests/display_handler.rs"]
mod tests;
