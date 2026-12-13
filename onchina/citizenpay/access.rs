//! Resolve the merchant exclusively from a platform-verified session.

use axum::{http::StatusCode, response::Response};
use onchina::{
    api_error,
    authentication::{login::{AdminAuthContext, select_permission_role}, personal::RecipientSession},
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
        self.kind == Kind::Institution && chain::legacy_available(&self.view)
    }

    pub fn require_adapter(&self) -> Result<(), Response> {
        if self.compatible() {
            return Ok(());
        }
        Err(api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "当前收款方暂不支持该公民付操作"))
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
        "公民付业务数据读写失败",
    )
}

pub fn personal_pay_account(cid: &[u8]) -> Option<Hash> {
    primitives::account_derive::derive_personal_pay_account(cid, primitives::core_const::CC58_FORMAT)
}

fn verified_personal_recipient(
    person: &onchina::authentication::personal::PersonalIdentity,
    binding: Option<(String, PersonalWallets)>,
) -> Option<(Hash, PersonalWallets)> {
    let (cid, wallets) = binding?;
    if cid != person.cid || chain::hex_id(&wallets.main) != person.main_wallet {
        return None;
    }
    Some((personal_pay_account(cid.as_bytes())?, wallets))
}

pub async fn merchant(state: &AppState, session: &RecipientSession) -> Result<Merchant, Response> {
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
            let current = onchina::chain_identity::read_personal_wallets_at(&view.storage(), wallet)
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

/// 先核验操作权限，再解析该会话所属收款主体。 / Authorize the operation before resolving the session's merchant.
pub async fn write_merchant(state: &AppState, session: &RecipientSession) -> Result<Merchant, Response> {
    if let RecipientSession::Institution(actor) = session {
        operator(state, actor).await?;
    }
    merchant(state, session).await
}

pub async fn operator(state: &AppState, actor: &AdminAuthContext) -> Result<AdminAuthContext, Response> {
    select_permission_role(
        state,
        actor,
        Some(entitybase::business_action::MODULE_CITIZENPAY),
        Some(entitybase::business_action::ACTION_CITIZENPAY_OPERATE),
        None,
    ).await
}

#[cfg(test)]
#[path = "tests/access.rs"]
mod tests;
