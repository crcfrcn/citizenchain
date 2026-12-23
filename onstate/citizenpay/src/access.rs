//! 仅按已认证会话和最终块登记解析公民付主体。

use axum::{http::StatusCode, response::Response};
use nodeon::{
    api_error,
    authentication::personal::RecipientSession,
    chain_identity::PersonalWallets,
    chain_runtime::FinalizedChainView,
    AppState,
};
use serde::Serialize;

use crate::chain::{self, Anchor, Hash};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Personal,
    Institution,
}

pub struct Merchant {
    pub cid: String,
    pub kind: Kind,
    pub account: Hash,
    pub wallets: Option<PersonalWallets>,
    pub view: FinalizedChainView,
}

impl Merchant {
    pub fn anchor(&self) -> Anchor {
        Anchor::from_view(&self.view)
    }

    pub fn compatible(&self) -> bool {
        chain::pay_available(&self.view.metadata())
    }
}

pub fn chain_error(error: String) -> Response {
    tracing::warn!(%error, "citizenpay chain read failed");
    api_error(StatusCode::BAD_GATEWAY, 5002, "暂无法核验链上公民付记录")
}

pub fn storage_error(error: String) -> Response {
    tracing::error!(%error, "citizenpay storage operation failed");
    api_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        5001,
        "公民付账户数据读写失败",
    )
}

pub fn personal_pay_account(cid: &[u8]) -> Option<Hash> {
    genesis::accounts::derive_personal_pay_account(cid, genesis::core_const::CC58_FORMAT)
}

fn verified_personal_recipient(
    person: &nodeon::authentication::personal::PersonalIdentity,
    binding: Option<(String, PersonalWallets)>,
) -> Option<(Hash, PersonalWallets)> {
    let (cid, wallets) = binding?;
    if cid != person.cid || chain::hex_id(&wallets.main) != person.main_wallet {
        return None;
    }
    Some((personal_pay_account(cid.as_bytes())?, wallets))
}

pub async fn merchant(_state: &AppState, session: &RecipientSession) -> Result<Merchant, Response> {
    let view = FinalizedChainView::connect().await.map_err(chain_error)?;
    let (cid, kind, account, wallets) = match session {
        RecipientSession::Personal(person) => {
            if person.genesis_hash != chain::hex_id(&view.genesis()) {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    2002,
                    "个人会话与当前登记链不一致",
                ));
            }
            let wallet = chain::parse_id(&person.wallet).map_err(chain_error)?;
            let current = nodeon::chain_identity::read_personal_wallets_at(&view.storage(), wallet)
                .await
                .map_err(chain_error)?;
            let Some((account, wallets)) = verified_personal_recipient(person, current) else {
                return Err(api_error(
                    StatusCode::UNAUTHORIZED,
                    2002,
                    "个人钱包绑定已变更或失效，请重新登录",
                ));
            };
            (person.cid.clone(), Kind::Personal, account, Some(wallets))
        }
        RecipientSession::Institution(actor) => {
            let account = chain::institution_account(
                &view,
                &actor.institution_cid_number,
                &actor.institution_code,
            )
            .await
            .map_err(chain_error)?;
            (
                actor.institution_cid_number.clone(),
                Kind::Institution,
                account,
                None,
            )
        }
    };
    Ok(Merchant {
        cid,
        kind,
        account,
        wallets,
        view,
    })
}

#[cfg(test)]
#[path = "../tests/access.rs"]
mod tests;
