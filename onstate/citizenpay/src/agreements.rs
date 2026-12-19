//! Scoped agreement lookup and receiving-side termination.

use axum::{
    extract::{Extension, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use codec::{DecodeAll, Encode};
use onstate::{
    api_error,
    authentication::{
        login::AdminAuthContext, passkey::require_passkey_assertion, personal::RecipientSession,
    },
    institutions::{build_chain_sign_output, InstitutionChainSignRequest},
    transactions::session::ChainSignSession,
    AppState,
};
use serde::Deserialize;
use serde_json::json;
use subxt::dynamic::{storage, Value};

use crate::{
    access::{self, Merchant},
    chain::{self, Anchor, Hash},
    projects::ok,
};

pub const TERMINATE: &str = "CITIZENPAY_TERMINATE_RECIPIENT";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Page {
    payer: Option<String>,
    cursor: Option<String>,
    block_height: Option<u32>,
    block_hash: Option<String>,
}

fn agreement_json(id: Hash, row: citizenpay::Agreement<Hash>) -> serde_json::Value {
    let termination = row.termination.map(|reason| match reason {
        citizenpay::Termination::ByParty(citizenpay::Party::Payer) => "payer".to_owned(),
        citizenpay::Termination::ByParty(citizenpay::Party::Recipient) => "recipient".to_owned(),
        citizenpay::Termination::RetryExhausted(reason) => format!("retry_exhausted:{reason:?}"),
        citizenpay::Termination::ScheduleExhausted => "schedule_exhausted".into(),
    });
    let state = if termination.is_some() {
        "terminated"
    } else if row.next_attempt_block.is_some() {
        "retrying"
    } else {
        "active"
    };
    json!({
        "id": chain::hex_id(&id),
        "payer": chain::hex_id(&row.payer_account_id),
        "recipient": chain::hex_id(&row.recipient_account_id),
        "amount": row.amount.to_string(),
        "mode": match row.interval { citizenpay::Interval::Monthly => "monthly", citizenpay::Interval::Yearly => "yearly" },
        "nextPeriod": row.next_period.to_string(),
        "nextAttemptMs": row.next_attempt_ms,
        "nextAttemptBlock": row.next_attempt_block.map(|block| block.to_string()),
        "state": state,
        "termination": termination,
    })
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
    if !merchant.compatible() {
        return ok(json!({"items":[],"anchor":null,"cursor":null,"state":"protocol_pending"}));
    }
    let payer = match page
        .payer
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(chain::parse_id)
        .transpose()
    {
        Ok(payer) => payer,
        Err(_) => return api_error(StatusCode::BAD_REQUEST, 1001, "付款账户格式无效"),
    };
    let historical;
    let (view, after) = match (&page.cursor, page.block_height, &page.block_hash) {
        (None, None, None) => (&merchant.view, None),
        (Some(cursor), Some(height), Some(hash)) => {
            let Ok(cursor) = chain::parse_id(cursor) else {
                return api_error(StatusCode::BAD_REQUEST, 1001, "合约游标格式无效");
            };
            historical = match merchant.view.at_height(height).await {
                Ok(view) if chain::hex_id(&view.hash()) == *hash => view,
                _ => {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        "合约分页锚点与最终区块不一致",
                    )
                }
            };
            (&historical, Some(cursor))
        }
        _ => return api_error(StatusCode::BAD_REQUEST, 1001, "合约分页缺少最终区块锚点"),
    };
    match list_at(view, merchant.account, payer, after).await {
        Ok((items, cursor)) => ok(
            json!({"items":items,"cursor":cursor,"anchor":Anchor::from_view(view),"state":"ready"}),
        ),
        Err(error) => access::chain_error(error),
    }
}

async fn list_at(
    view: &onstate::chain_runtime::FinalizedChainView,
    recipient: Hash,
    payer: Option<Hash>,
    after: Option<Hash>,
) -> Result<(Vec<serde_json::Value>, Option<String>), String> {
    chain::ensure_legacy(view)?;
    let index = storage(
        "CitizenPay",
        "AgreementsByRecipient",
        vec![Value::from_bytes(recipient)],
    );
    let storage = view.storage();
    let prefix = subxt::ext::subxt_core::storage::get_address_root_bytes(&index);
    let mut iter = storage.iter(index).await.map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    let mut last = None;
    let mut scanned = 0;
    while let Some(entry) = iter.next().await {
        let entry = entry.map_err(|e| e.to_string())?;
        let key = entry
            .key_bytes
            .strip_prefix(prefix.as_slice())
            .ok_or("收款合约索引前缀无效")?;
        if key.len() != 80 || key.get(16..48) != Some(recipient.as_slice()) {
            return Err("收款合约索引与收款账户不一致".into());
        }
        let id = Hash::try_from(&key[48..]).map_err(|_| "收款合约索引无效")?;
        if after.is_some_and(|past| id <= past) {
            continue;
        }
        if scanned == 50 {
            return Ok((items, last.map(|id| chain::hex_id(&id))));
        }
        scanned += 1;
        last = Some(id);
        let row = chain::agreement(view, id)
            .await?
            .ok_or("收款索引缺少对应合约")?;
        if row.recipient_account_id != recipient {
            return Err("合约不属于当前收款账户".into());
        }
        if payer.is_none_or(|selected| row.payer_account_id == selected) {
            items.push(agreement_json(id, row));
        }
    }
    Ok((items, None))
}

async fn owned_agreement(
    merchant: &Merchant,
    id: Hash,
) -> Result<citizenpay::Agreement<Hash>, Response> {
    merchant.require_adapter()?;
    chain::agreement(&merchant.view, id)
        .await
        .map_err(access::chain_error)?
        .filter(|row| row.recipient_account_id == merchant.account)
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "当前收款方没有这份合约"))
}

pub async fn detail(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
    Path(id): Path<String>,
) -> Response {
    let Ok(id) = chain::parse_id(&id) else {
        return api_error(StatusCode::BAD_REQUEST, 1001, "合约编号无效");
    };
    let merchant = match access::merchant(&state, &session).await {
        Ok(merchant) => merchant,
        Err(response) => return response,
    };
    match owned_agreement(&merchant, id).await {
        Ok(row) => ok(json!({"agreement":agreement_json(id,row),"anchor":merchant.anchor()})),
        Err(response) => response,
    }
}

pub async fn terminate(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let Ok(id) = chain::parse_id(&id) else {
        return api_error(StatusCode::BAD_REQUEST, 1001, "合约编号无效");
    };
    let RecipientSession::Institution(actor) = session else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            1503,
            "个人收款方终止接口待协议联调",
        );
    };
    let actor = match access::operator(&state, &actor).await {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    let merchant = match access::merchant(&state, &RecipientSession::Institution(actor.clone())).await {
        Ok(merchant) => merchant,
        Err(response) => return response,
    };
    let row = match owned_agreement(&merchant, id).await {
        Ok(row) => row,
        Err(response) => return response,
    };
    let Some(role) = actor.role() else {
        return api_error(StatusCode::FORBIDDEN, 2002, "当前岗位已失效");
    };
    if row.termination.is_some() {
        return api_error(StatusCode::CONFLICT, 1007, "合约已终止，请刷新最终状态");
    }
    let (Ok(cid), Ok(role_code)) = (
        actor.institution_cid_number.as_bytes().to_vec().try_into(),
        role.code.as_bytes().to_vec().try_into(),
    ) else {
        return api_error(StatusCode::BAD_REQUEST, 1001, "机构 CID 或岗位超出链上长度");
    };
    let call = runtime::RuntimeCall::CitizenPay(citizenpay::Call::terminate {
        agreement_id: id,
        payer_account_id: runtime::AccountId::new(row.payer_account_id),
        recipient_account_id: runtime::AccountId::new(row.recipient_account_id),
        party: citizenpay::Party::Recipient,
        actor: Some(citizenpay::InstitutionActor { cid, role: role_code }),
    });
    let proof = match require_passkey_assertion(&state, &headers, &actor.account_id) {
        Ok(proof) => proof,
        Err(response) => return response,
    };
    match build_chain_sign_output(
        &state,
        InstitutionChainSignRequest {
            account_id: &actor.account_id,
            cid_number: &actor.institution_cid_number,
            purpose: TERMINATE,
            call_data: call.encode(),
            chain_action: 0x1702,
            context: json!({"agreement_id": chain::hex_id(&id), "actor_role_code": role.code}),
        },
        &proof,
    )
    .await
    {
        Ok(data) => ok(data),
        Err(response) => response,
    }
}

fn session_call(
    session: &ChainSignSession,
) -> Result<(Hash, Hash, Hash, citizenpay::InstitutionActor), String> {
    if session.purpose != TERMINATE {
        return Err("公民付会话用途无效".into());
    }
    match runtime::RuntimeCall::decode_all(&mut session.call_data.as_slice())
        .map_err(|e| e.to_string())?
    {
        runtime::RuntimeCall::CitizenPay(citizenpay::Call::terminate {
            agreement_id,
            payer_account_id,
            recipient_account_id,
            party: citizenpay::Party::Recipient,
            actor: Some(actor),
        }) => Ok((
            agreement_id,
            *AsRef::<Hash>::as_ref(&payer_account_id),
            *AsRef::<Hash>::as_ref(&recipient_account_id),
            actor,
        )),
        _ => Err("公民付终止会话与签名条款不一致".into()),
    }
}

pub fn validate_session(session: &ChainSignSession) -> Result<(), String> {
    let (id, _, _, _) = session_call(session)?;
    if session.context["agreement_id"].as_str() != Some(chain::hex_id(&id).as_str()) {
        return Err("公民付终止会话合约不一致".into());
    }
    Ok(())
}

pub async fn recheck(
    state: &AppState,
    actor: &AdminAuthContext,
    session: &ChainSignSession,
) -> Result<(), Response> {
    let (id, payer, recipient, subject) = session_call(session)
        .map_err(|message| api_error(StatusCode::FORBIDDEN, 2002, &message))?;
    if subject.cid.as_slice() != actor.institution_cid_number.as_bytes()
        || actor.role().is_none_or(|role| subject.role.as_slice() != role.code.as_bytes())
    {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            2002,
            "当前岗位与终止会话不一致",
        ));
    }
    let merchant = access::write_merchant(state, &RecipientSession::Institution(actor.clone())).await?;
    let row = owned_agreement(&merchant, id).await?;
    if row.payer_account_id != payer || row.recipient_account_id != recipient {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            2002,
            "合约账户与终止会话不一致",
        ));
    }
    Ok(())
}

pub async fn target_pending(session: &ChainSignSession) -> bool {
    let Ok((id, payer, recipient, _)) = session_call(session) else {
        return false;
    };
    let Ok(view) = onstate::chain_runtime::FinalizedChainView::connect().await else {
        return false;
    };
    matches!(chain::agreement(&view, id).await, Ok(Some(row))
        if row.termination.is_none() && row.payer_account_id == payer && row.recipient_account_id == recipient)
}

#[cfg(test)]
#[path = "../tests/agreements.rs"]
mod tests;
