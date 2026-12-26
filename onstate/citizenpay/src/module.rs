//! 个人及机构共用的公民付收款后台。

use axum::{
    routing::{get, post},
};
use nodeon::modules::{
    self,
    model::{ModuleBusiness, ModuleDescription, ModuleRoute},
};
use nodeon::AppState;
use std::sync::Arc;

mod access;
mod chain;
mod receipts;

use axum::{extract::{Extension, Query, State}, http::header, response::{IntoResponse, Response}, Json};
use nodeon::{authentication::personal::RecipientSession, ApiResponse};
use serde::{Deserialize, Serialize};
use serde_json::json;

struct CitizenPay;

#[derive(Deserialize)]
struct ContextQuery {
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

async fn context(
    State(state): State<AppState>,
    Extension(session): Extension<RecipientSession>,
    Query(query): Query<ContextQuery>,
) -> Response {
    match access::merchant(&state, &session).await {
        Ok(merchant) => {
            let mut context = json!({
                "cid": merchant.cid, "kind": merchant.kind, "account": chain::hex_id(&merchant.account),
                "compatible": merchant.compatible(), "anchor": merchant.anchor(), "qr": nodeon::qr::pay_account_code(&chain::hex_id(&merchant.view.genesis()), &merchant.cid, &chain::hex_id(&merchant.account), merchant.kind == access::Kind::Personal),
            });
            if let Some(wallets) = merchant.wallets {
                context["mainWallet"] = json!(chain::hex_id(&wallets.main));
                context["backupWallets"] = json!(wallets
                    .backups
                    .map(|accounts| accounts.map(|account| chain::hex_id(&account))));
                if query.view.as_deref() == Some("account") {
                    // 使用已核验的 CID 和钱包集合，在同一最终块读取姓名和余额。
                    let user_name = match nodeon::chain_identity::read_candidate_name_at(
                        &merchant.view.storage(),
                        &merchant.cid,
                    )
                    .await
                    {
                        Ok((family, given))
                            if !family.trim().is_empty() && !given.trim().is_empty() =>
                        {
                            Some(format!("{}{}", family.trim(), given.trim()))
                        }
                        Ok(_) => None,
                        Err(_) => {
                            tracing::warn!("personal citizenpay chain name unavailable");
                            None
                        }
                    };
                    let mut accounts = vec![merchant.account, wallets.main];
                    accounts.extend(wallets.backups.into_iter().flatten());
                    accounts.sort();
                    accounts.dedup();
                    let mut balances = serde_json::Map::new();
                    // 最多四个账户在同一最终块并发读取，并去除重复账户。
                    let read = |index: usize| {
                        let account = accounts.get(index).copied();
                        let view = &merchant.view;
                        async move {
                            match account {
                                Some(account) => Some((account, nodeon::chain_runtime::account_free_balance_at(view, &account).await)),
                                None => None,
                            }
                        }
                    };
                    let (a, b, c, d) = tokio::join!(read(0), read(1), read(2), read(3));
                    for (account, result) in [a, b, c, d].into_iter().flatten() {
                        match result {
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

#[async_trait::async_trait]
impl ModuleBusiness for CitizenPay {
    fn describe(&self) -> ModuleDescription {
        modules::describe_module(
            "citizenpay",
            env!("CARGO_PKG_VERSION"),
            "frontend/panel.tsx",
            &["CitizenPayPanel"],
            self.routes(),
            vec![],
            vec![],
            |_| None,
        )
    }

    fn routes(&self) -> Vec<ModuleRoute> {
        vec![
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/payout/quote",
                &["POST"],
                post(chain::payout_quote),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/payout/review",
                &["POST"],
                post(chain::payout_review),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/payout/prepare",
                &["POST"],
                post(chain::payout_prepare),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/payout/pack",
                &["POST"],
                post(chain::payout_pack),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/payout/submit",
                &["POST"],
                post(chain::payout_submit),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/payout/status",
                &["POST"],
                post(chain::payout_status),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/orgout/prepare",
                &["POST"],
                post(chain::orgout_prepare),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/orgout/pack",
                &["POST"],
                post(chain::orgout_pack),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/orgout/submit",
                &["POST"],
                post(chain::orgout_submit),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/orgout/status",
                &["POST"],
                post(chain::orgout_status),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/orgout/proposal",
                &["POST"],
                post(chain::orgout_proposal),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/context",
                &["GET"],
                get(context),
            ),
            ModuleRoute::new(
                "recipient",
                "/api/onstate/citizenpay/receipts",
                &["GET"],
                get(receipts::list),
            ),
        ]
    }

    fn spawn_workers(&self, state: &AppState) {
        receipts::start(state.clone());
    }
}

fn main() {
    onstate::serve_modules(Some(Arc::new(CitizenPay)), Vec::new);
}

#[cfg(test)]
#[path = "../tests/module.rs"]
mod tests;
