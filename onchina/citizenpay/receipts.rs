//! Index finalized payment events and read receipts at an indexed checkpoint.

use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    response::Response,
};
use codec::DecodeAll;
use onchina::{
    api_error, authentication::personal::RecipientSession, chain_runtime::FinalizedChainView,
    AppState,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

use crate::{
    access::{self, Kind, Merchant},
    chain::{self, Anchor, Hash},
    projects::ok,
};

const INDEX_VERSION: i32 = 2;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub payment_id: String,
    pub payer: String,
    pub recipient: String,
    pub period: String,
    pub amount: String,
    pub status: String,
    pub fee: Option<String>,
    pub reason: Option<String>,
    pub next_attempt_block: Option<String>,
    pub block_height: u32,
}

pub fn receipt(
    id: Hash,
    period: u64,
    payment: citizenpay::Payment<Hash>,
) -> Result<Receipt, String> {
    use citizenpay::PaymentStatus::*;
    let credited = matches!(payment.status, Paid { .. }).then_some(payment.recipient_account_id);
    if payment.credited_account_id != credited {
        return Err("付款状态与实际入账地址不一致".into());
    }
    let (status, fee, reason, next_attempt_block) = match payment.status {
        Paid { fee } => ("paid", Some(fee.to_string()), None, None),
        Retrying {
            reason,
            next_attempt_block,
        } => (
            "retrying",
            None,
            Some(format!("{reason:?}")),
            Some(next_attempt_block.to_string()),
        ),
        Failed { reason } => ("failed", None, Some(format!("{reason:?}")), None),
        Cancelled => ("cancelled", None, None, None),
    };
    Ok(Receipt {
        payment_id: chain::hex_id(&id),
        payer: chain::hex_id(&payment.payer_account_id),
        recipient: chain::hex_id(&payment.recipient_account_id),
        period: period.to_string(),
        amount: payment.amount.to_string(),
        status: status.into(),
        fee,
        reason,
        next_attempt_block,
        block_height: u32::try_from(payment.block_number).map_err(|e| e.to_string())?,
    })
}

#[derive(Clone)]
struct Checkpoint {
    height: u32,
    hash: String,
    version: i32,
}

fn next_height(cursor: Option<(u32, i32)>) -> Result<u32, String> {
    match cursor {
        None | Some((_, 1)) => Ok(0),
        Some((height, INDEX_VERSION)) => height.checked_add(1).ok_or("公民付索引高度溢出".into()),
        Some(_) => Err("公民付回执索引版本无效".into()),
    }
}

fn checkpoint(state: &AppState, genesis: &str) -> Result<Option<Checkpoint>, String> {
    state.db.with_client(|conn| {
        let row = conn
            .query_opt(
                "SELECT block_height,block_hash,index_version FROM paycursor WHERE chain_genesis=$1",
                &[&genesis],
            )
            .map_err(|e| e.to_string())?;
        row.map(|row| {
            Ok(Checkpoint {
                height: u32::try_from(row.get::<_, i64>(0)).map_err(|e| e.to_string())?,
                hash: row.get(1),
                version: row.get(2),
            })
        })
        .transpose()
    })
}

fn indexed_owner(
    state: &AppState,
    genesis: &str,
    id: Hash,
    recipient: Hash,
    height: u32,
) -> Result<Option<String>, String> {
    let id = chain::hex_id(&id);
    let recipient = chain::hex_id(&recipient);
    state.db.with_client(|conn| {
        let rows = conn.query("SELECT DISTINCT owner_cid FROM payreceipt WHERE chain_genesis=$1 AND payment_id=$2 AND recipient_account=$3 AND block_height<$4 LIMIT 2",
            &[&genesis,&id,&recipient,&i64::from(height)]).map_err(|e| e.to_string())?;
        match rows.as_slice() {
            [] => Ok(None),
            [row] => Ok(Some(row.get(0))),
            _ => Err("回执索引中存在冲突的收款归属".into()),
        }
    })
}

fn personal_owner(payment: &citizenpay::Payment<Hash>) -> Result<Option<&str>, String> {
    let citizenpay::RecipientSubject::Person(cid) = &payment.recipient_subject else {
        return Ok(None);
    };
    if access::personal_pay_account(cid.as_slice()) != Some(payment.recipient_account_id) {
        return Err("个人回执地址与收款 CID 不一致".into());
    }
    std::str::from_utf8(cid.as_slice()).map(Some).map_err(|error| error.to_string())
}

async fn receipt_owner(
    state: &AppState,
    view: &FinalizedChainView,
    id: Hash,
    payment: &citizenpay::Payment<Hash>,
) -> Result<String, String> {
    if let Some(cid) = personal_owner(payment)? {
        if matches!(payment.status, citizenpay::PaymentStatus::Paid { .. })
            && chain::credited_personal_recipient(view, payment.recipient_account_id)
                .await?.as_deref() != Some(cid.as_bytes())
        {
            return Err("个人公民付入账登记与回执归属不一致".into());
        }
        return Ok(cid.to_owned());
    }

    let owner = match chain::verified_institution_owner(view, payment.recipient_account_id).await? {
        Some(cid) => cid,
        None => {
            // 已关闭的机构账户沿用已有最终回执或上一块的登记。 / A closed institutional account uses prior finalized receipts or the preceding block's registration.
            match indexed_owner(
                state, &chain::hex_id(&view.genesis()), id, payment.recipient_account_id, view.block_height(),
            )? {
                Some(cid) => cid,
                None => {
                    let height = view.block_height().checked_sub(1).ok_or("创世区块缺少机构收款归属")?;
                    let previous = view.at_height(height).await?;
                    chain::verified_institution_owner(&previous, payment.recipient_account_id)
                        .await?.ok_or("最终付款回执缺少可核验的机构归属")?
                }
            }
        }
    };
    if matches!(&payment.recipient_subject, citizenpay::RecipientSubject::Institution(subject) if subject.as_slice() == owner.as_bytes()) {
        Ok(owner)
    } else {
        Err("机构公民付回执与登记归属不一致".into())
    }
}

async fn read_block(
    state: &AppState,
    view: &FinalizedChainView,
) -> Result<Vec<(String, Receipt)>, String> {
    if !chain::receipts_available(&view.metadata()) {
        return Ok(vec![]);
    }
    let mut payments = Vec::new();
    for event in view.events().await?.iter() {
        let event = event.map_err(|e| e.to_string())?;
        if event.pallet_name() != "CitizenPay" || event.variant_name() != "PaymentUpdated" {
            continue;
        }
        let (id, period, _) =
            <(Hash, u64, citizenpay::PaymentStatus)>::decode_all(&mut event.field_bytes())
                .map_err(|e| e.to_string())?;
        let payment = chain::payment(view, id, period)
            .await?
            .ok_or("最终付款事件缺少期次回执")?;
        let cid = receipt_owner(state, view, id, &payment).await?;
        let row = receipt(id, period, payment)?;
        if row.block_height != view.block_height() {
            return Err("付款回执与最终事件区块不一致".into());
        }
        payments.push((cid, row));
    }
    Ok(payments)
}

fn record_block(
    state: &AppState,
    anchor: Anchor,
    payments: Vec<(String, Receipt)>,
) -> Result<bool, String> {
    let height = i64::from(anchor.block_height);
    state.db.with_client(|conn| {
        let mut tx = conn.transaction().map_err(|e| e.to_string())?;
        // Serialize checkpoint writes from concurrently running module instances.
        tx.query_one("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", &[&anchor.genesis_hash])
            .map_err(|e| e.to_string())?;
        let last = tx.query_opt("SELECT block_height,index_version FROM paycursor WHERE chain_genesis=$1", &[&anchor.genesis_hash])
            .map_err(|e| e.to_string())?
            .map(|row| u32::try_from(row.get::<_, i64>(0)).map(|height| (height, row.get::<_, i32>(1))))
            .transpose().map_err(|e| e.to_string())?;
        if next_height(last)? != anchor.block_height {
            return Ok(false);
        }
        for (cid, item) in payments {
            let data = serde_json::to_value(&item).map_err(|e| e.to_string())?;
            tx.execute("INSERT INTO payreceipt(chain_genesis,owner_cid,payment_id,period_index,recipient_account,block_height,block_hash,receipt_data) VALUES($1,$2,$3,($4::text)::numeric,$5,$6,$7,$8) ON CONFLICT (chain_genesis,owner_cid,payment_id,period_index,block_height) DO UPDATE SET receipt_data=EXCLUDED.receipt_data",
                &[&anchor.genesis_hash, &cid, &item.payment_id, &item.period, &item.recipient, &height, &anchor.block_hash, &data],
            ).map_err(|e| e.to_string())?;
        }
        tx.execute("INSERT INTO paycursor(chain_genesis,block_height,block_hash,index_version) VALUES($1,$2,$3,$4)
                    ON CONFLICT (chain_genesis) DO UPDATE SET block_height=EXCLUDED.block_height,
                    block_hash=EXCLUDED.block_hash, index_version=EXCLUDED.index_version",
            &[&anchor.genesis_hash, &height, &anchor.block_hash, &INDEX_VERSION],
        ).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    })
}

async fn catch_up(state: &AppState) -> Result<bool, String> {
    let head = FinalizedChainView::connect().await?;
    if !chain::receipts_available(&head.metadata()) {
        return Ok(false);
    }
    let genesis = chain::hex_id(&head.genesis());
    let cursor = checkpoint(state, &genesis)?;
    if let Some(cursor) = &cursor {
        let previous = head.at_height(cursor.height).await?;
        if chain::hex_id(&previous.hash()) != cursor.hash {
            return Err("公民付回执索引锚点与当前最终链不一致".into());
        }
    }
    let start = next_height(cursor.map(|cursor| (cursor.height, cursor.version)))?;
    if start > head.block_height() {
        return Ok(false);
    }
    let end = start.saturating_add(23).min(head.block_height());
    for height in start..=end {
        let view = head.at_height(height).await?;
        let payments = read_block(state, &view).await?;
        if !record_block(state, Anchor::from_view(&view), payments)? {
            return Ok(true);
        }
    }
    Ok(end < head.block_height())
}

pub fn start(state: AppState) {
    tokio::spawn(async move {
        loop {
            let delay = match catch_up(&state).await {
                Ok(true) => Duration::from_millis(500),
                Ok(false) => Duration::from_secs(6),
                Err(error) => {
                    tracing::warn!(%error, "citizenpay receipt index halted; retrying");
                    Duration::from_secs(15)
                }
            };
            tokio::time::sleep(delay).await;
        }
    });
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Page {
    cursor: Option<String>,
    block_height: Option<u32>,
    block_hash: Option<String>,
    page_size: Option<usize>,
    q: Option<String>,
}

fn page_cursor(value: Option<&str>) -> Result<Option<(i64, &str, &str)>, &'static str> {
    let Some(value) = value else { return Ok(None) };
    let mut parts = value.split(':');
    let height = parts
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or("回执游标无效")?;
    let id = parts
        .next()
        .filter(|id| chain::parse_id(id).is_ok())
        .ok_or("回执游标无效")?;
    let period = parts
        .next()
        .filter(|p| p.parse::<u64>().is_ok())
        .ok_or("回执游标无效")?;
    if parts.next().is_some() {
        return Err("回执游标无效");
    }
    Ok(Some((height.into(), id, period)))
}

async fn chosen_anchor(
    merchant: &Merchant,
    head: Checkpoint,
    page: &Page,
) -> Result<Anchor, Response> {
    match (&page.block_hash, page.block_height, &page.cursor) {
        (None, None, None) => Ok(Anchor {
            genesis_hash: chain::hex_id(&merchant.view.genesis()),
            block_hash: head.hash,
            block_height: head.height,
        }),
        (Some(hash), Some(height), Some(_)) if height <= head.height => {
            let view = merchant
                .view
                .at_height(height)
                .await
                .map_err(access::chain_error)?;
            if chain::hex_id(&view.hash()) != *hash {
                return Err(api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "回执分页锚点与最终区块不一致",
                ));
            }
            Ok(Anchor::from_view(&view))
        }
        _ => Err(api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "回执分页缺少有效的最终区块锚点",
        )),
    }
}

pub async fn list(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
    Query(page): Query<Page>,
) -> Response {
    let merchant = match access::merchant(&state, &session).await {
        Ok(merchant) => merchant,
        Err(response) => return response,
    };
    let cursor = match page_cursor(page.cursor.as_deref()) {
        Ok(cursor) => cursor,
        Err(message) => return api_error(StatusCode::BAD_REQUEST, 1001, message),
    };
    if !chain::receipts_available(&merchant.view.metadata()) {
        return ok(json!({"items":[],"anchor":null,"cursor":null,"state":"protocol_pending"}));
    }
    let genesis = chain::hex_id(&merchant.view.genesis());
    let head = match checkpoint(&state, &genesis) {
        Ok(Some(head)) if head.version == INDEX_VERSION && head.height <= merchant.view.block_height() => head,
        Ok(_) => return ok(json!({"items":[],"anchor":null,"cursor":null,"state":"indexing"})),
        Err(error) => return access::storage_error(error),
    };
    let caught_up = head.height == merchant.view.block_height();
    let anchor = match chosen_anchor(&merchant, head, &page).await {
        Ok(anchor) => anchor,
        Err(response) => return response,
    };
    let (cursor_height, cursor_id, cursor_period) = match cursor {
        Some((height, id, period)) => (Some(height), Some(id), Some(period)),
        None => (None, None, None),
    };
    let size = page.page_size.unwrap_or(50).clamp(1, 100);
    let limit = (size + 1) as i64;
    let keyword = page.q.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    if keyword.len() > 128 {
        return api_error(StatusCode::BAD_REQUEST, 1001, "回执搜索内容过长");
    }
    let recipient = (merchant.kind == Kind::Personal).then(|| chain::hex_id(&merchant.account));
    let result = state.db.with_client(|conn| {
        conn.query(
            "SELECT receipt_data,block_height,payment_id,period_index::text FROM (
                SELECT DISTINCT ON (payment_id,period_index) receipt_data,block_height,payment_id,period_index
                FROM payreceipt WHERE chain_genesis=$1 AND owner_cid=$2 AND block_height <= $3
                    AND ($7::text IS NULL OR recipient_account = $7)
                ORDER BY payment_id,period_index,block_height DESC
            ) AS latest
            WHERE ($4::bigint IS NULL OR (block_height,payment_id,period_index) < ($4,$5,($6::text)::numeric))
            AND ($8::text = '' OR strpos(payment_id, $8) > 0
                OR strpos(COALESCE(receipt_data->>'payer', ''), $8) > 0)
            ORDER BY block_height DESC,payment_id DESC,period_index DESC LIMIT $9",
            &[&genesis,&merchant.cid,&i64::from(anchor.block_height),&cursor_height,&cursor_id,&cursor_period,&recipient,&keyword,&limit],
        ).map_err(|e| e.to_string())
    });
    let mut rows = match result {
        Ok(rows) => rows,
        Err(error) => return access::storage_error(error),
    };
    let next = if rows.len() > size {
        rows.truncate(size);
        rows.last().map(|row| {
            format!(
                "{}:{}:{}",
                row.get::<_, i64>(1),
                row.get::<_, String>(2),
                row.get::<_, String>(3)
            )
        })
    } else {
        None
    };
    let items: Vec<serde_json::Value> = rows.into_iter().map(|row| row.get(0)).collect();
    ok(
        json!({"items":items,"anchor":anchor,"cursor":next,"state":if caught_up {"ready"} else {"indexing"}}),
    )
}

#[cfg(test)]
#[path = "tests/receipts.rs"]
mod tests;
