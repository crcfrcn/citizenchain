//! 仅在最终块按真实本金划转记收款。普通转账只影响余额。

use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    response::Response,
};
use codec::{DecodeAll, Encode};
use std::collections::{BTreeMap, BTreeSet};
use subxt::{config::{substrate::BlakeTwo256, Hasher}, events::Phase};
use onpsql::db::SqlConnection;
use nodeon::{
    api_error, authentication::personal::RecipientSession, chain_runtime::FinalizedChainView,
    AppState,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

use crate::{
    access::{self, Merchant},
    chain::{self, Anchor, Hash},
    ok,
};

const INDEX_VERSION: i32 = 6;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub payment_id: String,
    pub source: &'static str,
    pub event_index: u32,
    pub payer: String,
    pub recipient: String,
    pub amount: String,
    pub status: String,
    pub fee: Option<String>,
    pub block_height: u32,
}

pub fn receipt(id: Hash, event_index: u32, payment: citizenpay::Payment<Hash>) -> Result<Receipt, String> {
    if payment.amount == 0 {
        return Err("单笔付款回执无效".into());
    }
    personal_owner(&payment)?;
    Ok(Receipt {
        payment_id: chain::hex_id(&id),
        source: "payment",
        event_index,
        payer: chain::hex_id(&payment.payer_account_id),
        recipient: chain::hex_id(&payment.recipient_account_id),
        amount: payment.amount.to_string(),
        status: "paid".into(),
        fee: Some(payment.fee.to_string()),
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
        None | Some((_, 1..=5)) => Ok(0),
        Some((height, INDEX_VERSION)) => height.checked_add(1).ok_or("公民付索引高度溢出".into()),
        Some(_) => Err("公民付回执索引版本无效".into()),
    }
}

fn checkpoint(state: &AppState, genesis: &str) -> Result<Option<Checkpoint>, String> {
    state.db.with_client(|conn| {
        let row = conn
            .read_optional(nodeon::sql::receipts::CHECKPOINT_SELECT, &[&genesis])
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
        let rows = conn
            .read_rows(
                nodeon::sql::receipts::INDEXED_OWNER_SELECT,
                &[&genesis, &id, &recipient, &i64::from(height)],
            )
            .map_err(|e| e.to_string())?;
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
    std::str::from_utf8(cid.as_slice())
        .map(Some)
        .map_err(|error| error.to_string())
}

async fn receipt_owner(
    state: &AppState,
    view: &FinalizedChainView,
    id: Hash,
    payment: &citizenpay::Payment<Hash>,
) -> Result<String, String> {
    if let Some(cid) = personal_owner(payment)? {
        if chain::credited_personal_recipient(view, payment.recipient_account_id)
            .await?
            .as_deref()
            != Some(cid.as_bytes())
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
                state,
                &chain::hex_id(&view.genesis()),
                id,
                payment.recipient_account_id,
                view.block_height(),
            )? {
                Some(cid) => cid,
                None => {
                    let height = view
                        .block_height()
                        .checked_sub(1)
                        .ok_or("创世区块缺少机构收款归属")?;
                    let previous = view.at_height(height).await?;
                    chain::verified_institution_owner(&previous, payment.recipient_account_id)
                        .await?
                        .ok_or("最终付款回执缺少可核验的机构归属")?
                }
            }
        }
    };
    if matches!(&payment.recipient_subject, citizenpay::RecipientSubject::Institution(subject) if subject.as_slice() == owner.as_bytes())
    {
        Ok(owner)
    } else {
        Err("机构公民付回执与登记归属不一致".into())
    }
}

// 事件位置使用全块序号。同额、同地址甚至同交易的两次划转仍是两笔。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Transfer {
    index: u32,
    tx: u32,
    from: Hash,
    to: Hash,
    amount: u128,
}

impl Transfer {
    fn decode(index: u32, tx: u32, mut bytes: &[u8]) -> Result<Self, String> {
        let (from, to, amount) = <(Hash, Hash, u128)>::decode_all(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(Self { index, tx, from, to, amount })
    }

    fn is_principal(&self) -> bool {
        self.amount > 0 && self.from != self.to
    }

    fn credit(self, genesis: Hash, block: Hash, height: u32) -> Receipt {
        let id = BlakeTwo256.hash(&(b"citizenpay/credit", genesis, block, self.index).encode());
        Receipt {
            payment_id: chain::hex_id(&id.0),
            source: "settlement",
            event_index: self.index,
            payer: chain::hex_id(&self.from),
            recipient: chain::hex_id(&self.to),
            amount: self.amount.to_string(),
            status: "paid".into(),
            fee: None,
            block_height: height,
        }
    }
}

// 只消费同一执行中、回执之前的本金事件一次。手续费、其他交易和失败交易不能补位。
fn take_principal(
    transfers: &mut BTreeMap<u32, Transfer>, tx: u32, payment: &citizenpay::Payment<Hash>,
) -> Result<u32, String> {
    let index = transfers.values().find(|t| t.tx == tx && t.from == payment.payer_account_id
        && t.to == payment.recipient_account_id && t.amount == payment.amount)
        .ok_or("单笔付款缺少匹配的本金划转")?.index;
    transfers.remove(&index);
    Ok(index)
}

// 账户管理员通过 17:1 执行的提款不属于商户结算。只消费同笔中最近的匹配转账。
fn exclude_withdrawal(
    transfers: &mut BTreeMap<u32, Transfer>,
    seen: &mut BTreeSet<u128>,
    target: Hash,
    tx: u32,
    bytes: &[u8],
) -> Result<(), String> {
    let (id, source, _, recipient, amount, _) =
        <(u128, Hash, Hash, Hash, u128, u128)>::decode_all(&mut &bytes[..])
            .map_err(|_| "机构付款执行事件无效")?;
    if recipient != target { return Ok(()); }
    let index = transfers
        .values()
        .rev()
        .find(|t| t.tx == tx && t.from == source && t.to == recipient && t.amount == amount)
        .map(|t| t.index)
        .ok_or("机构付款缺少对应划转")?;
    if !seen.insert(id) {
        return Err("机构付款执行事件重复".into());
    }
    transfers.remove(&index);
    Ok(())
}

fn merchant_owner(
    account: Hash, personal: Option<Vec<u8>>, institution: Option<String>,
) -> Result<Option<String>, String> {
    match (personal, institution) {
        (Some(_), Some(_)) => Err("公民付账户归属冲突".into()),
        (Some(cid), None) => {
            if access::personal_pay_account(&cid) != Some(account) {
                return Err("个人公民付账户派生地址不符".into());
            }
            String::from_utf8(cid).map(Some).map_err(|e| e.to_string())
        }
        // 账户类型与业务用途分别核验。管理员提款已按执行事件排除，同主体也可以取得商户本金。
        (None, cid) => Ok(cid),
    }
}

// 历史上收款账户自身还可能在同一执行中承担费用。此时仅凭划转无法辨认本金，停止核验。
fn verify_credit(source: &str, owner: &str, recipient_paid_fee: bool) -> Result<(), String> {
    if source == owner && recipient_paid_fee {
        return Err("同主体收款账户在同笔交易付费，无法独立核实商户本金".into());
    }
    Ok(())
}

// 明确失败的交易忽略；缺失终态时不能推进游标。
fn successful(outcomes: &BTreeMap<u32, bool>, tx: u32) -> Result<bool, String> {
    outcomes.get(&tx).copied().ok_or_else(|| "划转缺少执行结果".into())
}

// 工作器由宿主绑定。先按统一派生地址筛选，再对本主体核对最终块登记和回执。
struct Payee<'a> {
    cid: &'a str,
    account: Hash,
}

impl<'a> Payee<'a> {
    fn bound(subject: Option<&'a str>) -> Result<Self, String> {
        let cid = subject.ok_or("公民付索引缺少收款主体")?;
        onpsql::institution::Application::CitizenPay.database(cid)?;
        let account = access::personal_pay_account(cid.as_bytes()).unwrap_or_else(|| {
            genesis::accounts::AccountKind::InstitutionPay { cid_number: cid.as_bytes() }
                .derive(genesis::core_const::CC58_FORMAT)
        });
        Ok(Self { cid, account })
    }

    // 地址与 CID 必须同时匹配或同时无关，二者矛盾不能当作空块跳过。
    fn accepts(&self, payment: &citizenpay::Payment<Hash>) -> Result<bool, String> {
        let cid = match &payment.recipient_subject {
            citizenpay::RecipientSubject::Person(cid) | citizenpay::RecipientSubject::Institution(cid) => cid,
        };
        let mine = self.account == payment.recipient_account_id;
        if mine != (cid.as_slice() == self.cid.as_bytes()) {
            return Err("公民付回执主体与工作器账户不一致".into());
        }
        Ok(mine)
    }
}

async fn read_block(
    state: &AppState,
    payee: &Payee<'_>,
    view: &FinalizedChainView,
) -> Result<Vec<(String, Receipt)>, String> {
    if view.block_height() == 0 { return Ok(vec![]); }
    // 视图已绑定执行块元数据。无法核验事件时停止推进，不把缺失证据当空块。
    let metadata = view.metadata();
    if !chain::transfers_available(&metadata) {
        return Err("缺少余额划转事件定义".into());
    }
    let events = view.events().await?.iter().collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut outcomes = BTreeMap::new();
    for event in &events {
        if let Phase::ApplyExtrinsic(tx) = event.phase() {
            let ok = match (event.pallet_name(), event.variant_name()) {
                ("System", "ExtrinsicSuccess") => true,
                ("System", "ExtrinsicFailed") => false,
                _ => continue,
            };
            if outcomes.insert(tx, ok).is_some() { return Err("交易执行结果重复".into()); }
        }
    }
    let mut transfers = BTreeMap::new();
    let mut fee_payers = BTreeSet::new();
    let mut withdrawals = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut payments = Vec::new();
    for event in &events {
        let Phase::ApplyExtrinsic(tx) = event.phase() else { continue };
        match (event.pallet_name(), event.variant_name()) {
            ("Balances", "Transfer") if successful(&outcomes, tx)? => {
                let t = Transfer::decode(event.index(), tx, event.field_bytes())?;
                if t.to == payee.account && t.is_principal() { transfers.insert(t.index, t); }
            }
            ("Onchain", "FeePaid") if successful(&outcomes, tx)? => {
                let (payer, _) = <(Hash, u128)>::decode_all(&mut event.field_bytes())
                    .map_err(|e| e.to_string())?;
                if payer == payee.account { fee_payers.insert(tx); }
            }
            ("Multisig", "TransferExecuted") if successful(&outcomes, tx)? => {
                exclude_withdrawal(&mut transfers, &mut withdrawals, payee.account, tx, event.field_bytes())?;
            }
            ("CitizenPay", "PaymentUpdated") if successful(&outcomes, tx)? => {
                if !chain::receipts_available(&metadata) { return Err("付款回执接口不完整".into()); }
                let (id, fee) = <(Hash, u128)>::decode_all(&mut event.field_bytes())
                    .map_err(|e| e.to_string())?;
                let payment = chain::payment(view, id).await?.ok_or("最终付款事件缺少回执")?;
                if !payee.accepts(&payment)? { continue; }
                if !ids.insert(id) { return Err("区块内付款编号重复".into()); }
                if payment.fee != fee { return Err("付款事件与回执手续费不符".into()); }
                let index = take_principal(&mut transfers, tx, &payment)?;
                let cid = receipt_owner(state, view, id, &payment).await?;
                let row = receipt(id, index, payment)?;
                if row.block_height != view.block_height() {
                    return Err("付款回执与最终事件区块不一致".into());
                }
                payments.push((cid, row));
            }
            _ => {}
        }
    }
    // 来源必须是正反登记一致的协议清算账户。普通钱包向固定地址转账只增加余额。
    // 同一来源每块只核验一次，不读取批次、调用参数或清算账本。
    let mut sources = BTreeMap::new();
    for t in transfers.into_values() {
        let owner = match sources.entry(t.from) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) =>
                entry.insert(chain::clearing_owner(view, t.from).await?),
        };
        let Some(source) = owner.as_deref() else { continue };
        let institution = chain::verified_institution_owner(view, t.to).await?;
        let personal = if chain::personal_index_available(&metadata) {
            chain::credited_personal_recipient(view, t.to).await?
        } else if institution.is_some() {
            None
        } else {
            return Err("无法核验个人公民付账户登记".into());
        };
        if let Some(cid) = merchant_owner(t.to, personal, institution)? {
            if cid != payee.cid { return Err("到账登记与工作器主体不符".into()); }
            verify_credit(source, &cid, fee_payers.contains(&t.tx))?;
            payments.push((cid, t.credit(view.genesis(), view.hash(), view.block_height())));
        }
    }
    Ok(payments)
}

fn record_block(
    conn: &mut impl SqlConnection,
    anchor: Anchor,
    payments: Vec<(String, Receipt)>,
) -> Result<bool, String> {
    let height = i64::from(anchor.block_height);
    let mut tx = conn.begin().map_err(|e| e.to_string())?;
    // 同一链的并发写入先锁定游标，到账回执与游标同事务提交。
    tx.read_one(
        nodeon::sql::receipts::RECORD_BLOCK_SELECT,
        &[&anchor.genesis_hash],
    )
    .map_err(|e| e.to_string())?;
    let last = tx
        .read_optional(
            nodeon::sql::receipts::CHECKPOINT_SELECT,
            &[&anchor.genesis_hash],
        )
        .map_err(|e| e.to_string())?
        .map(|row| {
            let height = u32::try_from(row.get::<_, i64>(0)).map_err(|e| e.to_string())?;
            Ok::<_, String>(Checkpoint { height, hash: row.get(1), version: row.get(2) })
        })
        .transpose()?;
    let cursor = last.as_ref().map(|c| (c.height, c.version));
    // 并发提交同一最终块时，整组回执必须完全一致，不能仅凭高度跳过冲突。
    if cursor == Some((anchor.block_height, INDEX_VERSION)) {
        if last.as_ref().is_none_or(|c| c.hash != anchor.block_hash) {
            return Err("同高度公民付区块哈希冲突".into());
        }
        let rows = tx.read_rows(nodeon::sql::receipts::REPLAY_SELECT, &[&anchor.genesis_hash, &height])
            .map_err(|e| e.to_string())?;
        let mut expected = BTreeMap::new();
        for (cid, item) in payments {
            let data = serde_json::to_value(&item).map_err(|e| e.to_string())?;
            if expected.insert((cid, item.payment_id), (item.recipient, data)).is_some() {
                return Err("重放区块包含重复付款编号".into());
            }
        }
        for row in rows {
            if row.get::<_, String>(3) != anchor.block_hash ||
                expected.remove(&(row.get(0), row.get(1))) != Some((row.get(2), row.get(4))) {
                return Err("公民付重放回执冲突".into());
            }
        }
        if !expected.is_empty() { return Err("公民付重放回执不完整".into()); }
        return Ok(false);
    }
    if next_height(cursor)? != anchor.block_height {
        return Ok(false);
    }
    let mut seen = BTreeSet::new();
    for (cid, item) in payments {
        if !seen.insert(item.payment_id.clone()) {
            return Err("区块内公民付回执编号重复".into());
        }
        if item.block_height != anchor.block_height {
            return Err("公民付到账高度与写入锚点不一致".into());
        }
        let data = serde_json::to_value(&item).map_err(|e| e.to_string())?;
        // 一致重放可确认；不同归属、金额、区块或事件不得覆盖原记录。
        let written = tx.write_rows(
            nodeon::sql::receipts::RECORD_BLOCK_INSERT,
            &[
                &anchor.genesis_hash,
                &cid,
                &item.payment_id,
                &item.recipient,
                &height,
                &anchor.block_hash,
                &data,
            ],
        )
        .map_err(|e| e.to_string())?;
        if written != 1 {
            return Err("公民付回执与已有记录冲突，已停止推进索引".into());
        }
    }
    tx.write_rows(
        nodeon::sql::receipts::RECORD_BLOCK_INSERT_2,
        &[
            &anchor.genesis_hash,
            &height,
            &anchor.block_hash,
            &INDEX_VERSION,
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

fn retain_owner(payments: &mut Vec<(String, Receipt)>, owner: &str) {
    payments.retain(|(cid, _)| cid == owner);
}

async fn catch_up(state: &AppState) -> Result<bool, String> {
    let payee = Payee::bound(state.db.worker_subject())?;
    let head = FinalizedChainView::connect().await?;
    if !chain::transfers_available(&head.metadata()) {
        return Ok(false);
    }
    let genesis = chain::hex_id(&head.genesis());
    let cursor = checkpoint(state, &genesis)?;
    if let Some(cursor) = &cursor {
        verified_anchor(&head, cursor.height, &cursor.hash).await?;
    }
    let start = next_height(cursor.map(|cursor| (cursor.height, cursor.version)))?;
    if start > head.block_height() {
        return Ok(false);
    }
    let end = start.saturating_add(23).min(head.block_height());
    for height in start..=end {
        let view = head.at_height(height).await?;
        // 收款主体以已验证的工作器绑定为准。没有本主体到账的区块也要推进游标。
        let mut payments = read_block(state, &payee, &view).await?;
        retain_owner(&mut payments, payee.cid);
        if !state.db.with_client(|conn| record_block(conn, Anchor::from_view(&view), payments))? {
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

fn page_cursor(value: Option<&str>) -> Result<Option<(i64, &str)>, &'static str> {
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
    if parts.next().is_some() {
        return Err("回执游标无效");
    }
    Ok(Some((height.into(), id)))
}

// 后台恢复、首页及续页都以同一条最终链为准，不能只比较高度。
fn check_anchor(anchor: Anchor, height: u32, hash: &str) -> Result<Anchor, String> {
    if anchor.block_height != height || anchor.block_hash != hash {
        return Err("公民付索引锚点与最终区块不一致".into());
    }
    Ok(anchor)
}

async fn verified_anchor(
    head: &FinalizedChainView, height: u32, hash: &str,
) -> Result<Anchor, String> {
    let anchor = if height == head.block_height() {
        Anchor::from_view(head)
    } else {
        Anchor::from_view(&head.at_height(height).await?)
    };
    check_anchor(anchor, height, hash)
}

fn page_height(head: u32, page: &Page, cursor: Option<i64>) -> Result<u32, &'static str> {
    match (page.block_hash.as_deref(), page.block_height, cursor) {
        (None, None, None) => Ok(head),
        (Some(hash), Some(height), Some(position))
            if height <= head && (0..=i64::from(height)).contains(&position)
                && chain::parse_id(hash).is_ok() => Ok(height),
        _ => Err("回执分页游标或最终块锚点无效"),
    }
}

async fn chosen_anchor(
    merchant: &Merchant, head: Checkpoint, page: &Page, cursor: Option<i64>,
) -> Result<Anchor, Response> {
    let height = page_height(head.height, page, cursor)
        .map_err(|e| api_error(StatusCode::BAD_REQUEST, 1001, e))?;
    let current = verified_anchor(&merchant.view, head.height, &head.hash)
        .await.map_err(access::chain_error)?;
    let Some(hash) = &page.block_hash else { return Ok(current) };
    let anchor = if height == head.height {
        current
    } else {
        Anchor::from_view(&merchant.view.at_height(height).await.map_err(access::chain_error)?)
    };
    check_anchor(anchor, height, hash)
        .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "回执分页锚点与最终区块不一致"))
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
    if !chain::transfers_available(&merchant.view.metadata()) {
        return ok(json!({"items":[],"anchor":null,"cursor":null,"state":"protocol_pending"}));
    }
    let genesis = chain::hex_id(&merchant.view.genesis());
    let head = match checkpoint(&state, &genesis) {
        Ok(Some(head))
            if head.version == INDEX_VERSION && head.height <= merchant.view.block_height() =>
        {
            head
        }
        Ok(_) => return ok(json!({"items":[],"anchor":null,"cursor":null,"state":"indexing"})),
        Err(error) => return access::storage_error(error),
    };
    let caught_up = head.height == merchant.view.block_height();
    let anchor = match chosen_anchor(&merchant, head, &page, cursor.map(|row| row.0)).await {
        Ok(anchor) => anchor,
        Err(response) => return response,
    };
    let (cursor_height, cursor_id) = match cursor {
        Some((height, id)) => (Some(height), Some(id)),
        None => (None, None),
    };
    let size = page.page_size.unwrap_or(50).clamp(1, 100);
    let limit = (size + 1) as i64;
    let keyword = page.q.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    if keyword.len() > 128 {
        return api_error(StatusCode::BAD_REQUEST, 1001, "回执搜索内容过长");
    }
    let recipient = chain::hex_id(&merchant.account);
    let result = state.db.with_client(|conn| {
        conn.read_rows(
            nodeon::sql::receipts::LIST_SELECT,
            &[
                &genesis,
                &merchant.cid,
                &i64::from(anchor.block_height),
                &cursor_height,
                &cursor_id,
                &recipient,
                &keyword,
                &limit,
            ],
        )
        .map_err(|e| e.to_string())
    });
    let mut rows = match result {
        Ok(rows) => rows,
        Err(error) => return access::storage_error(error),
    };
    let next = if rows.len() > size {
        rows.truncate(size);
        rows.last().map(|row| {
            format!(
                "{}:{}",
                row.get::<_, i64>(1),
                row.get::<_, String>(2)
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
#[path = "../tests/receipts.rs"]
mod tests;
