//! Resolve the merchant exclusively from a platform-verified session.

use axum::{http::StatusCode, response::Response};
use onchina::{
    api_error,
    authentication::{login::validate_selected_permission, personal::RecipientSession},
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
        let message = if self.kind == Kind::Personal {
            "个人主钱包的付款和终止接口待协议联调"
        } else {
            "当前最终块尚未提供可用的公民付接口"
        };
        Err(api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, message))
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

fn verified_personal_main(
    person: &onchina::authentication::personal::PersonalIdentity,
    binding: Option<(String, Hash)>,
) -> Option<Hash> {
    binding.and_then(|(cid, main)| {
        (cid == person.cid && chain::hex_id(&main) == person.main_wallet).then_some(main)
    })
}

pub async fn merchant(state: &AppState, session: &RecipientSession) -> Result<Merchant, Response> {
    if let RecipientSession::Institution(actor) = session {
        validate_selected_permission(
            state,
            actor,
            Some(entitybase::business_action::MODULE_CITIZENPAY),
            Some(entitybase::business_action::ACTION_CITIZENPAY_OPERATE),
        )
        .await?;
    }

    let view = FinalizedChainView::connect().await.map_err(chain_error)?;
    let (cid, kind, account) = match session {
        RecipientSession::Personal(person) => {
            if person.genesis_hash != chain::hex_id(&view.genesis()) {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    2002,
                    "个人会话与当前登记链不一致",
                ));
            }
            let wallet = chain::parse_id(&person.wallet).map_err(chain_error)?;
            let current = onchina::chain_identity::read_personal_wallet_at(&view.storage(), wallet)
                .await
                .map_err(chain_error)?;
            let Some(main) = verified_personal_main(person, current) else {
                return Err(api_error(
                    StatusCode::UNAUTHORIZED,
                    2002,
                    "个人钱包绑定已变更或失效，请重新登录",
                ));
            };
            (person.cid.clone(), Kind::Personal, main)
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
            )
        }
    };
    Ok(Merchant {
        cid,
        kind,
        account,
        view,
    })
}

#[cfg(test)]
#[path = "tests/access.rs"]
mod tests;
