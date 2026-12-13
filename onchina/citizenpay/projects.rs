//! Receipt projects and immutable payment request terms.

use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use codec::DecodeAll;
use onchina::{api_error, authentication::personal::RecipientSession, ApiResponse, AppState};
use serde::{Deserialize, Serialize};
use serde_json::json;
use subxt::dynamic::storage;
use uuid::Uuid;

use crate::{
    access::{self, Merchant},
    chain,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    id: String,
    name: String,
    amount: String,
    mode: String,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveProject {
    id: Option<String>,
    name: String,
    amount: String,
    mode: String,
    revision: Option<i64>,
}

fn valid_project(name: &str, amount: &str, mode: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 120
        && !name.chars().any(char::is_control)
        && !amount.is_empty()
        && amount.len() <= 39
        && amount.bytes().all(|byte| byte.is_ascii_digit())
        && amount.parse::<u128>().is_ok_and(|value| value > 0)
        && matches!(mode, "once" | "monthly" | "yearly")
}

fn project(row: postgres::Row) -> Project {
    Project {
        id: row.get(0),
        name: row.get(1),
        amount: row.get(2),
        mode: row.get(3),
        revision: row.get(4),
    }
}

#[derive(Deserialize)]
pub struct ContextQuery {
    view: Option<String>,
}

pub(crate) fn ok<T: Serialize>(data: T) -> Response {
    Json(ApiResponse {
        code: 0,
        message: "ok".into(),
        data,
    })
    .into_response()
}

pub async fn context(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
    Query(query): Query<ContextQuery>,
) -> Response {
    match access::merchant(&state, &session).await {
        Ok(merchant) => {
            let can_operate = match &session {
                RecipientSession::Personal(_) => true,
                RecipientSession::Institution(actor) => access::operator(&state, actor).await.is_ok(),
            };
            let mut context = json!({
                "cid": merchant.cid, "kind": merchant.kind, "account": chain::hex_id(&merchant.account),
                "compatible": merchant.compatible(), "anchor": merchant.anchor(), "canOperate": can_operate,
            });
            if let Some(wallets) = merchant.wallets {
                context["mainWallet"] = json!(chain::hex_id(&wallets.main));
                context["backupWallets"] = json!(wallets.backups.map(|accounts| accounts.map(|account| chain::hex_id(&account))));
                if query.view.as_deref() == Some("account") {
                    // 使用已核验的 CID 和钱包集合，在同一最终块读取姓名和余额。
                    let user_name = match onchina::chain_identity::read_candidate_name_at(&merchant.view.storage(), &merchant.cid).await {
                        Ok((family, given)) if !family.trim().is_empty() && !given.trim().is_empty() => {
                            Some(format!("{}{}", family.trim(), given.trim()))
                        }
                        Ok(_) => None,
                        Err(_) => {
                            tracing::warn!("personal citizenpay chain name unavailable");
                            None
                        }
                    };
                    let accounts = [merchant.account, wallets.main].into_iter().chain(wallets.backups.into_iter().flatten());
                    let mut balances = serde_json::Map::new();
                    for account in accounts {
                        match onchina::chain_runtime::account_free_balance_at(&merchant.view, &account).await {
                            Ok(fen) => { balances.insert(chain::hex_id(&account), json!(fen.to_string())); }
                            Err(_) => tracing::warn!("personal citizenpay chain balance unavailable"),
                        }
                    }
                    context["userName"] = json!(user_name);
                    context["balances"] = json!(balances);
                    return ([(header::CACHE_CONTROL, "no-store")], ok(context)).into_response();
                }
            }
            ok(context)
        }
        Err(response) => response,
    }
}

pub async fn list(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
) -> Response {
    let merchant = match access::merchant(&state, &session).await {
        Ok(merchant) => merchant,
        Err(response) => return response,
    };
    let genesis = chain::hex_id(&merchant.view.genesis());
    let result = state.db.with_client(|conn| {
        conn.query(
            "SELECT project_id,project_name,amount_fen,payment_mode,revision_no FROM payproject WHERE chain_genesis=$1 AND owner_cid=$2 ORDER BY project_name,project_id",
            &[&genesis, &merchant.cid],
        ).map(|rows| rows.into_iter().map(project).collect::<Vec<_>>()).map_err(|e| e.to_string())
    });
    match result {
        Ok(data) => ok(data),
        Err(error) => access::storage_error(error),
    }
}

pub async fn save(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
    Json(input): Json<SaveProject>,
) -> Response {
    let name = input.name.trim();
    if !valid_project(name, &input.amount, &input.mode)
        || input.id.is_some() != input.revision.is_some()
    {
        return api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "请填写项目名称、正整数金额（分）和有效的付款方式",
        );
    }
    let merchant = match access::write_merchant(&state, &session).await {
        Ok(merchant) => merchant,
        Err(response) => return response,
    };
    let genesis = chain::hex_id(&merchant.view.genesis());
    let result = state.db.with_client(|conn| {
        match (input.id, input.revision) {
            (Some(id), Some(revision)) => conn.query_opt(
                "UPDATE payproject SET project_name=$4,amount_fen=$5,payment_mode=$6,revision_no=revision_no+1 WHERE chain_genesis=$1 AND owner_cid=$2 AND project_id=$3 AND revision_no=$7 RETURNING project_id,project_name,amount_fen,payment_mode,revision_no",
                &[&genesis, &merchant.cid, &id, &name, &input.amount, &input.mode, &revision],
            ),
            _ => conn.query_opt(
                "INSERT INTO payproject(chain_genesis,owner_cid,project_id,project_name,amount_fen,payment_mode,revision_no) VALUES($1,$2,$3,$4,$5,$6,1) RETURNING project_id,project_name,amount_fen,payment_mode,revision_no",
                &[&genesis,&merchant.cid,&Uuid::new_v4().to_string(),&name,&input.amount,&input.mode],
            ),
        }.map(|row| row.map(project)).map_err(|e| e.to_string())
    });
    match result {
        Ok(Some(data)) => ok(data),
        Ok(None) => api_error(
            StatusCode::CONFLICT,
            1007,
            "收款项目已变化或不属于当前收款方，请刷新",
        ),
        Err(error) => access::storage_error(error),
    }
}

async fn snapshot(merchant: &Merchant, project: Project) -> Result<serde_json::Value, String> {
    let now = merchant
        .view
        .storage()
        .fetch(&storage("Timestamp", "Now", Vec::new()))
        .await
        .map_err(|e| e.to_string())?
        .ok_or("最终块时间不可用")?;
    let clock = u64::decode_all(&mut now.encoded()).map_err(|e| e.to_string())?;
    let deadline = clock
        .checked_add(15 * 60 * 1_000)
        .ok_or("无效的请求有效期")?;
    let mut authorization = [0u8; 32];
    authorization[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    authorization[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    Ok(json!({
        "genesisHash": chain::hex_id(&merchant.view.genesis()),
        "recipientCid": merchant.cid, "recipient": chain::hex_id(&merchant.account),
        "project": project, "authorizationId": chain::hex_id(&authorization),
        "validUntilMs": deadline,
    }))
}

pub async fn request(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
    Path(id): Path<String>,
) -> Response {
    let merchant = match access::write_merchant(&state, &session).await {
        Ok(merchant) => merchant,
        Err(response) => return response,
    };
    if let Err(response) = merchant.require_adapter() {
        return response;
    }
    let genesis = chain::hex_id(&merchant.view.genesis());
    let result = state.db.with_client(|conn| {
        conn.query_opt(
            "SELECT project_id,project_name,amount_fen,payment_mode,revision_no FROM payproject WHERE chain_genesis=$1 AND owner_cid=$2 AND project_id=$3",
            &[&genesis,&merchant.cid,&id],
        ).map(|row| row.map(project)).map_err(|e| e.to_string())
    });
    match result {
        Ok(Some(data)) => match snapshot(&merchant, data).await {
            Ok(data) => ok(data),
            Err(error) => access::chain_error(error),
        },
        Ok(None) => api_error(StatusCode::NOT_FOUND, 1004, "收款项目不存在"),
        Err(error) => access::storage_error(error),
    }
}

#[cfg(test)]
#[path = "tests/projects.rs"]
mod tests;
